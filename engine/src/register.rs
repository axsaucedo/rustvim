//! Registers, and pasting from them.

use crate::command::char_of;
use crate::insert::special_name;
use crate::macros::keys_of;
use crate::text::{KEY_BYTE, Pos, at_column, before, cells, char_at, columns, len_at, width};
use crate::{EACH, Editor, Key};
use std::collections::BTreeMap;

/// How the text of a register is put back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RegisterKind {
    #[default]
    Chars,
    Lines,
    /// A block with its width in screen columns
    Block(usize),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Register {
    pub kind: RegisterKind,
    pub lines: Vec<String>,
}

#[derive(Default)]
pub(crate) struct Registers {
    named: BTreeMap<char, Register>,
    /// The register that "" means: the last one that was written.
    last: Option<char>,
    /// What "" gives when that is one of the clipboard. A yank keeps the width of its block there, which the clipboard forgets.
    own: Option<Register>,
    /// The keys typed in the last insert without the Esc at its end, for ". and CTRL-A.
    pub inserted: Option<Vec<Key>>,
}

/// A register that can be named behind a double quote.
pub(crate) fn is_register(name: char) -> bool {
    name.is_ascii_alphanumeric() || "\"-_.:/+*".contains(name)
}

/// The name a register is kept under. The two of the clipboard are one, as on a Mac.
fn kept_as(name: char) -> char {
    match name {
        '*' => '+',
        name => name.to_ascii_lowercase(),
    }
}

impl Registers {
    /// The register that a delete or a yank writes to.
    fn write(&mut self, name: char, mut text: Register) {
        let small = kept_as(name);
        self.last = Some(if name == '*' { name } else { small });
        if small == '+' {
            self.own = Some(text.clone());
            // A clipboard has no width for a block, so it is as wide as its longest line. A tab counts as one column there.
            if let RegisterKind::Block(_) = text.kind {
                let wide = |l: &String| {
                    let one = |(at, _, size)| if l.as_bytes()[at] < 128 { 1 } else { size };
                    cells(1, l).map(one).sum()
                };
                let most = text.lines.iter().map(wide).max().unwrap_or(0);
                text.kind = RegisterKind::Block(most.max(1));
            }
        }
        let old = self
            .named
            .get_mut(&small)
            .filter(|_| name.is_ascii_uppercase());
        let Some(old) = old else {
            self.named.insert(small, text);
            return;
        };
        let mut lines = text.lines.into_iter();
        if text.kind == RegisterKind::Lines {
            old.kind = RegisterKind::Lines;
        }
        if old.kind == RegisterKind::Chars
            && let Some(last) = old.lines.last_mut()
        {
            last.push_str(&lines.next().unwrap_or_default());
        }
        old.lines.extend(lines);
    }

    pub fn yank(&mut self, name: Option<char>, text: Register) {
        self.write(
            name.filter(|n| n.is_ascii_alphanumeric() || "-+*".contains(*n))
                .unwrap_or('0'),
            text,
        );
    }

    /// big text goes to "1 and moves the others on, small text without a register to "-.
    pub fn delete(&mut self, name: Option<char>, text: Register, big: bool) {
        let small = text.lines.len() == 1 && text.kind != RegisterKind::Lines;
        if name.is_some() {
            self.yank(name, text.clone());
        }
        if big {
            for n in ('1'..='8').rev() {
                if let Some(r) = self.named.remove(&n) {
                    self.named.insert((n as u8 + 1) as char, r);
                } else {
                    self.named.remove(&((n as u8 + 1) as char));
                }
            }
            self.named.insert('1', text.clone());
            if !name.is_some_and(|n| n.is_ascii_uppercase()) {
                self.last = Some('1');
            }
        }
        if name.is_none() && small {
            self.write('-', text);
        }
    }

    /// Sets a register that nobody can write to by hand.
    pub fn set(&mut self, name: char, text: String) {
        self.named.insert(
            name,
            Register {
                kind: RegisterKind::Chars,
                lines: vec![text],
            },
        );
    }

    /// Writes a macro, which "" does not follow. Recorded to " it goes to 0. It goes on behind the last line of whole lines.
    pub fn record(&mut self, name: char, text: String) {
        let name = if name == '"' { '0' } else { name };
        if name.is_ascii_uppercase()
            && let Some(old) = self.named.get_mut(&name.to_ascii_lowercase())
            && let Some(line) = old.lines.last_mut()
        {
            return line.push_str(&text);
        }
        let (kind, last) = (RegisterKind::Chars, self.last);
        let lines = vec![text];
        self.write(name, Register { kind, lines });
        self.last = last;
    }

    /// The text of a register with its line ends.
    pub fn text(&self, name: char) -> String {
        self.get(Some(name)).map_or(String::new(), |r| {
            let end = if r.kind == RegisterKind::Lines {
                "\n"
            } else {
                ""
            };
            r.lines.join("\n") + end
        })
    }

    pub fn get(&self, name: Option<char>) -> Option<&Register> {
        let name = name.filter(|n| *n != '"');
        if name.is_none() && matches!(self.last, Some('+' | '*')) {
            return self.own.as_ref();
        }
        let name = name.or(self.last).unwrap_or('0');
        self.named.get(&kept_as(name))
    }

    /// Called when a command is about to use a register. As in Neovim, what the clipboard holds then takes the place of the last yank to
    /// it, also for "".
    pub fn fetch(&mut self, name: Option<char>) {
        if matches!(name, Some('+' | '*')) && name == self.last {
            self.own = self.named.get(&'+').cloned();
        }
    }

    /// Sets a register from outside, which "" does not follow. A text that ends with a line end is whole lines.
    pub fn put(&mut self, name: char, text: &str) {
        let to_last = name == '"';
        let name = Some(name).filter(|_| !to_last).or(self.last).unwrap_or('0');
        let (kind, text) = match text.strip_suffix('\n') {
            Some(text) => (RegisterKind::Lines, text),
            None => (RegisterKind::Chars, text),
        };
        let lines = text.split('\n').map(String::from).collect();
        self.named.insert(kept_as(name), Register { kind, lines });
        if to_last {
            self.fetch(Some(name));
        }
    }

    pub fn set_inserted(&mut self, keys: &[Key]) {
        self.inserted = Some(keys.strip_suffix(&[Key::Esc]).unwrap_or(keys).to_vec());
    }

    pub fn all(&self) -> Vec<(char, RegisterKind, Vec<String>)> {
        let one = |name: char, r: &Register| (name, r.kind, r.lines.clone());
        let mut all: Vec<_> = self.named.iter().map(|(name, r)| one(*name, r)).collect();
        all.extend(self.get(None).map(|r| one('"', r)));
        if let Some(keys) = &self.inserted {
            let text = keys.iter().map(|k| match (k, char_of(*k)) {
                (Key::NewLine, _) => "\0".to_string(),
                (_, Some(c)) => c.to_string(),
                _ => special_name(*k).to_string(),
            });
            all.push(('.', RegisterKind::Chars, vec![text.collect()]));
        }
        all
    }
}

/// How a register is put into the text.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Paste {
    pub before: bool,
    /// The cursor goes behind the new text.
    pub cursor_after: bool,
    /// The lines get the indent of the cursor line.
    pub fix_indent: bool,
    /// The lines of a block are not filled up with blanks.
    pub no_padding: bool,
    /// It takes the place of a selection of this mode.
    pub over: Option<char>,
    /// Whole lines go below the block that was selected.
    pub below_block: bool,
}

/// The first byte of the last character of what was pasted, less what the indent of the line lost.
fn last_byte(text: &str, cut: isize) -> usize {
    let byte = before(text, text.len()) as isize - cut - isize::from(text.is_empty());
    byte.max(0) as usize
}

impl Editor {
    pub(crate) fn paste(&mut self, name: Option<char>, count: usize, how: Paste) {
        self.registers.fetch(name);
        let register = self.registers.get(name).cloned();
        self.paste_text(name, register, count, how);
    }

    /// Puts in the text of a register that was read before.
    pub(crate) fn paste_text(
        &mut self,
        name: Option<char>,
        register: Option<Register>,
        count: usize,
        mut how: Paste,
    ) {
        (self.marks.start, self.marks.end) = (self.cursor, self.cursor);
        if name == Some('.') {
            return self.paste_inserted(count, how);
        }
        self.save(self.cursor.line, self.cursor.line + 1);
        // The black hole gives a text without characters, which is not the same as nothing.
        let nothing = Register {
            kind: RegisterKind::Chars,
            lines: vec![String::new()],
        };
        let register = if name == Some('_') {
            Some(nothing)
        } else {
            register
        };
        let Some(register) = register.filter(|r| !r.lines.is_empty()) else {
            return self.error(&format!("Nothing in register {}", name.unwrap_or('"')));
        };
        let size: usize = register.lines.iter().map(|l| l.len() + EACH).sum();
        if !self.charge(size.saturating_mul(count)) && count > 1 {
            return self.stop();
        }
        match register.kind {
            _ if how.over == Some('V') => self.paste_lines(&register.lines, count, how),
            RegisterKind::Block(wide) => self.paste_block(&register.lines, wide, count, how),
            RegisterKind::Lines => {
                if how.over.is_some() {
                    how.before = self.split_for_lines(how);
                }
                self.paste_lines(&register.lines, count, how);
            }
            RegisterKind::Chars => self.paste_chars(&register.lines, count, how),
        }
        self.want_cursor = true;
        self.check_cursor();
    }

    /// The last insert is typed again.
    fn paste_inserted(&mut self, count: usize, how: Paste) {
        let Some(keys) = self.registers.inserted.clone() else {
            return self.error("No inserted text yet");
        };
        let end = [Key::Esc, Key::Char('l')];
        self.push_keys(&end[..1 + usize::from(how.cursor_after)], 1);
        if self.push_keys(&keys, count) {
            self.push_keys(&[Key::Char(if how.before { 'i' } else { 'a' })], 1);
        }
        // The key of its mode ends a selection.
        if let Some((mode, _)) = self.visual {
            self.push_keys(&[key_of(mode)], 1);
        }
    }

    fn paste_chars(&mut self, lines: &[String], count: usize, how: Paste) {
        self.save_cursor_line();
        let line = self.cursor.line;
        let step = if how.before {
            0
        } else {
            len_at(self.line(line), self.cursor.col)
        };
        let col = self.cursor.col + step;
        if !lines[0].is_empty() {
            self.cursor.col = col;
            self.marks.end.col += step;
        }
        self.marks.start = self.cursor;
        let first = self.cursor;
        if let [text] = lines {
            let all = text.repeat(count);
            if all.is_empty() {
                self.marks.end = self.cursor;
                return;
            }
            // Over a selection of more lines it goes into each of them.
            let last_line = self.lines_pasted_over(how);
            if !self.charge(all.len().saturating_mul(last_line - line)) {
                return self.stop();
            }
            let column = columns(self.tab, self.line(line), col).0;
            self.splice(Pos { line, col }, 0, &all);
            for line in line + 1..=last_line {
                let text = self.line(line);
                let col = at_column(self.tab, text, column, true);
                if columns(self.tab, text, col).0 >= column {
                    self.splice(Pos { line, col }, 0, &all);
                }
            }
            let end = col + all.len();
            let last = before(self.line(line), end);
            self.marks.end = Pos { line, col: last };
            self.cursor.col = if how.cursor_after || self.insert.is_some() || self.back.is_some() {
                end
            } else {
                last
            };
            return;
        }
        let added = lines.len() - 1;
        let last = &lines[added];
        let (head, tail) = self.line(line).split_at(col);
        let (head, tail) = (head.to_string() + &lines[0], tail.to_string());
        let mut new = Vec::with_capacity(added * count);
        for i in 0..count {
            new.extend_from_slice(&lines[1..added]);
            new.push(last.clone() + if i + 1 < count { &lines[0] } else { &tail });
        }
        let indent = self.indent(line);
        self.set_line(line, head);
        self.lines.splice(line..line, new);
        let all = added * count;
        self.move_marks(line + 1, usize::MAX, Some(all as isize), 0);
        self.changed(line, col);
        let mut cut = 0;
        if how.fix_indent {
            // As in Neovim, each round of a count goes in above the one before.
            let rounds = (0..count).rev().map(|i| line + 1 + i * added);
            cut = self.fix_indents(indent, rounds.flat_map(|first| first..first + added));
        }
        let end = Pos {
            line: line + all,
            col: last.len().saturating_add_signed(-cut),
        };
        self.marks.end = Pos {
            // As in Neovim, gp leaves it on the last byte, or behind a single one.
            col: if how.cursor_after && end.col > 0 {
                (end.col - 1).max(1)
            } else {
                last_byte(last, cut)
            },
            ..end
        };
        self.cursor = if how.cursor_after { end } else { first };
    }

    /// Gives new lines an indent. The first with text sets by how much, and the others go along. Returns what the last one lost.
    fn fix_indents(&mut self, indent: usize, lines: impl Iterator<Item = usize>) -> isize {
        let (mut difference, mut cut) = (None, 0);
        let cursor = self.cursor;
        for line in lines {
            let (own, old) = (self.indent(line) as isize, self.line(line).len() as isize);
            let new = if old == 0 {
                0
            } else {
                own + *difference.get_or_insert(indent as isize - own)
            };
            self.set_indent(line, new.max(0) as usize);
            cut = old - self.line(line).len() as isize;
        }
        self.cursor = cursor;
        cut
    }

    fn paste_lines(&mut self, lines: &[String], count: usize, how: Paste) {
        let line = self.cursor.line;
        let after = if how.before { line - 1 } else { line };
        if self.lines == [""] {
            self.save(0, 2)
        } else {
            self.save(after, after + 1)
        }
        let indent = self.indent(line);
        let all = lines.len() * count;
        self.lines
            .splice(after..after, lines.iter().cloned().cycle().take(all));
        self.empty = false;
        let at = after + all;
        let cut = if how.fix_indent {
            self.fix_indents(indent, after + 1..=at)
        } else {
            0
        };
        self.marks.start = Pos {
            line: after + 1,
            col: 0,
        };
        self.move_marks(after + 1, usize::MAX, Some(all as isize), 0);
        self.changed(after + 1, 0);
        let text = &lines[lines.len() - 1];
        let col = last_byte(text, cut);
        self.marks.end = Pos {
            line: after + all,
            col,
        };
        if how.cursor_after {
            self.cursor = Pos {
                line: (at + 1).min(self.last()),
                col: 0,
            };
        } else {
            self.cursor = Pos {
                line: after + 1,
                col: 0,
            };
            self.go_to_text(false);
        }
    }

    fn paste_block(&mut self, lines: &[String], wide: usize, count: usize, how: Paste) {
        let line = self.cursor.line;
        self.save(line - 1, (line + lines.len() + 1).min(self.last() + 1));
        let text = self.line(line);
        let (first, after) = columns(self.tab, text, self.cursor.col);
        let step = len_at(text, self.cursor.col);
        let column = if how.before || step == 0 {
            first
        } else {
            after
        };
        if !how.before {
            self.cursor.col += step;
        }
        let mut end_col = 0;
        for (i, part) in lines.iter().enumerate() {
            if line + i > self.last() {
                self.add_line(self.last(), String::new());
            }
            let old = self.line(line + i);
            let (mut at, mut here, mut last) = (0, 0, 0);
            while here < column && at < old.len() {
                last = width(self.tab, char_at(old, at), here);
                here += last;
                at += len_at(old, at);
            }
            let short = here < column || (here == column && at == old.len());
            let (mut front, mut back, mut taken) = (column.saturating_sub(here), 0, 0);
            if here > column {
                // A tab makes room for the block, and any other wide character goes behind it.
                back = here - column;
                front = last - back;
                at = before(old, at);
                taken = 1;
                if char_at(old, at) != '\t' {
                    (back, taken) = (0, 0);
                }
            }
            // Every tab of the block counts as a whole one, wherever it lands.
            let cells: usize = part.chars().map(|c| width(self.tab, c, 0)).sum();
            let fill = if how.no_padding {
                0
            } else {
                wide.saturating_sub(cells)
            };
            let mut new = " ".repeat(front);
            for n in 0..count {
                new.push_str(part);
                if n + 1 < count || !short {
                    new.push_str(&" ".repeat(fill));
                }
            }
            new.push_str(&" ".repeat(back));
            end_col = (at + new.len()).saturating_sub(1);
            let mut all = old.to_string();
            all.replace_range(at..at + taken, &new);
            self.set_line(line + i, all);
            if i == 0 {
                self.cursor.col += front;
            }
        }
        self.changed(line, 0);
        self.marks.start = Pos {
            line,
            ..self.cursor
        };
        self.marks.end = Pos {
            line: line + lines.len() - 1,
            col: end_col,
        };
        if how.cursor_after {
            self.cursor = Pos {
                col: end_col + 1,
                ..self.marks.end
            };
            self.cursor.col = self.cursor.col.min(self.line(self.cursor.line).len());
        }
    }

    /// The text of a register as it is typed by CTRL-R, or None if there is none. The keys in a macro do what they do, unless it is literal.
    pub(crate) fn typed_register(&self, name: char, literal: bool) -> Option<Vec<Key>> {
        let register = self.registers.get(Some(name))?;
        let mut keys = Vec::new();
        for (i, text) in register.lines.iter().enumerate() {
            if text.contains(KEY_BYTE) {
                if literal {
                    keys.extend(text.chars().map(|c| key_of(byte_to_char(c))));
                } else {
                    // This is how Neovim shows the bytes that name no key.
                    keys.extend(keys_of(&text.replace("\u{10ff80}\u{10fffd}", "<t_ý>")));
                }
            } else {
                keys.extend(text.chars().map(key_of));
            }
            if register.kind == RegisterKind::Lines || i + 1 < register.lines.len() {
                keys.push(Key::NewLine);
            }
        }
        Some(keys)
    }
}

/// A byte of a key becomes the character with its number when it is typed.
pub(crate) fn byte_to_char(c: char) -> char {
    if c >= KEY_BYTE { c as u8 as char } else { c }
}

/// The key that types a character.
pub(crate) fn key_of(c: char) -> Key {
    match c {
        '\t' => Key::Tab,
        '\r' => Key::Enter,
        '\n' => Key::NewLine,
        '\x1b' => Key::Esc,
        '\x01'..='\x1a' => Key::Ctrl((c as u8 | 0x60) as char),
        '\0'..='\x1f' => Key::Ctrl((c as u8 | 0x40) as char),
        c => Key::Char(c),
    }
}
