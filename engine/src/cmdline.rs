//! The line that is typed after : / and ?, and what happens when it ends.

use crate::command::{Command, char_of, literal};
use crate::insert::typed_name;
use crate::register::{byte_to_char, is_register, key_of};
use crate::text::{Pos, before, char_at, class, is_blank, len_at};
use crate::{Editor, Key};

pub(crate) struct CmdLine {
    /// The command that ends with the line. It holds the count and the operator in front of it.
    command: Command,
    pub kind: char,
    pub text: String,
    /// Whether a person typed any of it. Only then it goes to the register ":
    by_hand: bool,
    /// Where Neovim shows the cursor while the pattern of a :s is typed.
    pub shown: Option<Pos>,
    /// Whether there was a match since the line was opened. None if nothing was looked for.
    pub matched: Option<bool>,
}

impl Editor {
    pub(crate) fn open_cmdline(&mut self, mut command: Command) {
        let Key::Char(kind) = command.key else { return };
        let mut text = String::new();
        if kind == ':' {
            if let Some((mode, start)) = self.visual {
                text.push_str("'<,'>");
                self.leave_visual();
                let end = self.cursor;
                self.cursor = start.min(end);
                match mode {
                    'V' if start.line <= end.line => self.cursor.col = 0,
                    '\x16' => {
                        let left = self.block_edges(start).0.min(self.block_edges(end).0);
                        self.go_to_column(left);
                    }
                    _ => {}
                }
                self.want_cursor = true;
            } else if command.operator.is_none() && command.count > 0 {
                text.push('.');
                if command.count > 1 {
                    text.push_str(&format!(",.+{}", command.count - 1));
                }
            }
            command.count = 0;
        }
        self.cmdline = Some(CmdLine {
            command,
            kind,
            text,
            by_hand: false,
            shown: None,
            matched: None,
        });
    }

    pub(crate) fn cmdline_key(&mut self) {
        let Some(line) = &mut self.cmdline else {
            return;
        };
        line.by_hand |= self.by_hand;
        let keys = self.typed.clone();
        let more = &keys[1..];
        match (keys[0], more) {
            (Key::Ctrl('v' | 'q'), _) => {
                let Some((value, used)) = literal(more) else {
                    return;
                };
                match value {
                    Ok(c) => line.text.push(c),
                    Err(key) => line.text.push_str(typed_name(key)),
                }
                self.push_keys(&more[used..], 1);
            }
            (Key::Ctrl('r'), [] | [Key::Ctrl('r' | 'o')]) => return,
            (Key::Ctrl('r'), [.., name]) => self.paste_to_cmdline(char_of(*name), more.len() > 1),
            (key, _) => self.plain_cmdline_key(key),
        }
        self.typed.clear();
    }

    fn plain_cmdline_key(&mut self, key: Key) {
        let Some(line) = &mut self.cmdline else {
            return;
        };
        let text = &mut line.text;
        match key {
            Key::Char(c) => text.push(c),
            Key::Tab if line.kind != ':' => text.push('\t'),
            Key::Enter | Key::NewLine => self.end_cmdline(),
            Key::Esc | Key::Ctrl('c') => self.leave_cmdline(),
            Key::Backspace | Key::Delete | Key::Ctrl('h') => {
                if text.is_empty() {
                    self.leave_cmdline();
                } else {
                    text.truncate(before(text, text.len()));
                }
            }
            Key::Ctrl('u') => text.clear(),
            Key::Ctrl('w') if !text.is_empty() => {
                let mut at = before(text, text.len());
                while at > 0 && is_blank(char_at(text, at)) {
                    at = before(text, at);
                }
                let word = class(char_at(text, at));
                while at > 0 && class(char_at(text, at)) == word {
                    at = before(text, at);
                }
                if class(char_at(text, at)) != word {
                    at += len_at(text, at);
                }
                text.truncate(at);
            }
            _ => {}
        }
    }

    /// CTRL-R. The text of the register is typed, or put in as it is.
    fn paste_to_cmdline(&mut self, name: Option<char>, as_it_is: bool) {
        let Some(name) = name.filter(|n| is_register(*n) && *n != '_') else {
            return;
        };
        self.registers.fetch(Some(name));
        let lines = match (&self.registers.inserted, self.registers.get(Some(name))) {
            (Some(keys), _) if name == '.' => {
                vec![keys.iter().filter_map(|k| char_of(*k)).collect()]
            }
            (_, Some(register)) => register.lines.clone(),
            _ if ".:/".contains(name) => {
                return self.error(&format!("Nothing in register {name}"));
            }
            _ => return,
        };
        let text = lines.join("\r");
        if as_it_is {
            if self.charge(text.len())
                && let Some(line) = &mut self.cmdline
            {
                line.text.push_str(&text);
            }
            return;
        }
        let mut keys = Vec::with_capacity(text.len());
        for c in text.chars() {
            if matches!(c, '\x1b' | '\x03' | '\r' | '\n' | '\x0c') {
                keys.push(Key::Ctrl('v'));
            }
            keys.push(key_of(byte_to_char(c)));
        }
        self.push_keys(&keys, 1);
    }

    fn leave_cmdline(&mut self) {
        if let Some(line) = self.cmdline.take() {
            self.forget_match(&line);
        }
        self.returns = self.back.is_some();
    }

    /// The cursor is back where it was. A tab goes on as its first column, and after a match j and k aim for that.
    fn forget_match(&mut self, line: &CmdLine) {
        self.settle_wanted_column();
        if let Some(matched) = line.matched {
            self.see_column();
            self.want_cursor = matched;
        }
    }

    fn end_cmdline(&mut self) {
        let Some(line) = self.cmdline.take() else {
            return;
        };
        self.line = line.text.clone();
        self.forget_match(&line);
        self.run(line.command, false);
        self.line.clear();
        if line.kind == ':' && line.by_hand {
            self.registers.set(':', line.text);
        }
        self.returns = self.back.is_some();
    }
}
