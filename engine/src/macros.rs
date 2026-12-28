//! Recording what is typed, and typing it again.

use crate::command::char_of;
use crate::insert::{Back, special_name};
use crate::register::key_of;
use crate::text::Pos;
use crate::{Editor, Key};
use std::collections::VecDeque;

/// The keys that have no character of their own, but a name in a register.
const NAMED: [Key; 15] = [
    Key::Backspace,
    Key::Delete,
    Key::Insert,
    Key::Up,
    Key::Down,
    Key::Left,
    Key::Right,
    Key::Home,
    Key::End,
    Key::ShiftLeft,
    Key::ShiftRight,
    Key::CtrlLeft,
    Key::CtrlRight,
    Key::CtrlHome,
    Key::CtrlEnd,
];

#[derive(Default)]
pub(crate) struct Macros {
    /// The register that is recorded to and the text so far
    pub recording: Option<(char, String)>,
    /// Whether the last key was the character of an f, F, t, T or r.
    after_char: bool,
    /// Whether the key at hand came after such a character.
    waited: bool,
    /// Keys that wait to be typed again. What a command puts in comes before them.
    pub playing: VecDeque<Key>,
    /// Whether one of them was typed since the last key by hand.
    pub runs: bool,
    /// Whether the default mappings of Neovim see the key at hand: it is typed by hand or by a macro.
    pub mapped: bool,
    /// The macros on selected lines that run, each inside the one before.
    pub lines: Vec<OnLines>,
    pub recorded: Option<char>,
    played: Option<char>,
}

/// A macro that is played in each selected line. It is kept here and not on the stack, so that it can wait for the host.
pub(crate) struct OnLines {
    name: Option<char>,
    next: usize,
    last: usize,
    /// What waits behind all of the lines.
    pushed: VecDeque<Key>,
    playing: VecDeque<Key>,
    back: Option<Back>,
}

/// Neovim records this in front of the key that comes after the character of f, F, t, T and r. Played, it does nothing.
const NOTHING: &str = "\u{10ff80}\u{10fffd}5";

/// How CTRL-@ is recorded
const NUL: &str = "\u{10ff80}\u{10ffff}X";

/// The keys that a text in a register stands for.
pub(crate) fn keys_of(text: &str) -> Vec<Key> {
    let mut keys = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(tail) = rest.strip_prefix(NOTHING) {
            rest = tail;
            continue;
        }
        let named = NAMED.iter().find(|k| rest.starts_with(special_name(**k)));
        let (key, len) = match named {
            Some(key) => (*key, special_name(*key).len()),
            None if rest.starts_with(NUL) => (Key::Ctrl('@'), NUL.len()),
            None if c == '\0' => (Key::NewLine, 1),
            None => (key_of(c), c.len_utf8()),
        };
        keys.push(key);
        rest = &rest[len..];
    }
    keys
}

impl Editor {
    /// Adds a typed key to the macro, before the key does anything.
    pub(crate) fn record_key(&mut self, key: Key) {
        let is_command = self.insert.is_none() && self.cmdline.is_none();
        let waits = matches!(
            self.typed.last(),
            Some(Key::Char('f' | 'F' | 't' | 'T' | 'r'))
        );
        let is_char = is_command && waits && self.pending();
        self.macros.waited = self.macros.after_char;
        self.record_nothing();
        self.macros.after_char = is_char;
        let quoted = matches!(self.typed.last(), Some(Key::Ctrl('v' | 'q')));
        if let Some((_, text)) = &mut self.macros.recording {
            // Neovim records a CTRL-C that interrupts twice.
            if key == Key::Ctrl('c') && self.cmdline.is_none() && !quoted && !is_char {
                text.push('\x03');
            }
            match char_of(key) {
                // As everywhere in a text, a NUL stands for a line end.
                Some('\n') => text.push('\0'),
                Some('\0') => text.push_str(NUL),
                Some(c) => text.push(c),
                None => text.push_str(special_name(key)),
            }
        }
    }

    /// Neovim does it with the key after the character. After an r that goes through insert mode, it does it at once.
    pub(crate) fn record_nothing(&mut self) {
        if std::mem::take(&mut self.macros.after_char)
            && let Some((_, text)) = &mut self.macros.recording
        {
            text.push_str(NOTHING);
        }
    }

    /// q starts to record, and ends it. While a macro runs it does nothing.
    pub(crate) fn record_macro(&mut self, name: Option<char>) {
        if self.macros.runs {
            return;
        }
        let Some((name, mut text)) = self.macros.recording.take() else {
            match name.filter(|n| n.is_ascii_alphanumeric() || *n == '"') {
                Some(name) => self.macros.recording = Some((name, String::new())),
                None => self.fail(),
            }
            return;
        };
        // The q that ends it is no part of it.
        text.pop();
        if self.macros.waited {
            text.truncate(text.len() - NOTHING.len());
        }
        let mut text = text.as_str();
        if self.back.is_some() {
            text = text.strip_suffix('\x0f').unwrap_or(text);
        }
        self.registers.record(name, text.into());
        self.macros.recorded = Some(name.to_ascii_lowercase());
    }

    /// @ and a register, or @@ for the one before.
    pub(crate) fn play(&mut self, name: Option<char>, count: usize) {
        let name = if name == Some('@') {
            self.macros.played
        } else {
            name
        };
        let Some(name) = name else {
            return self.error("No previously used register");
        };
        self.registers.fetch(Some(name));
        let keys = match (name, self.registers.get(Some(name))) {
            ('.', _) => self.registers.inserted.clone(),
            (':', Some(line)) => Some(keys_of(&format!(":{}\r", line.lines.concat()))),
            (_, Some(_)) => {
                let keys = self.registers.text(name);
                Some(keys_of(&keys))
            }
            _ => None,
        };
        let Some(keys) = keys else { return self.fail() };
        self.macros.played = Some(name);
        // It is worked on as keys, so it counts as such before it is copied.
        let size = keys.len().saturating_mul(count);
        if !self.charge(size.saturating_mul(size_of::<Key>())) {
            return self.stop();
        }
        for _ in 0..count {
            for key in keys.iter().rev() {
                self.macros.playing.push_front(*key);
            }
        }
    }

    /// @ and Q on whole selected lines play the macro in each line. A line where it fails does not end the others.
    pub(crate) fn play_on_lines(&mut self, name: Option<char>, start: Pos) {
        self.typed.clear();
        self.leave_visual();
        self.want_cursor = true;
        let (first, last) = (start.min(self.cursor).line, start.max(self.cursor).line);
        // The mapping of Neovim types a line. ESC ends that, and its <CR> is a command then.
        if name == Some('\x1b') {
            self.cursor = Pos { line: last, col: 0 };
            self.push_keys(&[Key::Enter], 1);
            return;
        }
        if name == Some('\x03') {
            return;
        }
        let lines = OnLines {
            name,
            next: first,
            last,
            pushed: std::mem::take(&mut self.pushed),
            playing: std::mem::take(&mut self.macros.playing),
            back: self.back.take(),
        };
        self.macros.lines.push(lines);
        self.play_next_line();
    }

    /// What the macro leaves unfinished ends with the line.
    pub(crate) fn end_line(&mut self) {
        self.typed.clear();
        self.cmdline = None;
        if self.insert.is_some() {
            self.plain_key(Key::Esc);
        }
    }

    /// Starts the macro in the next selected line, or goes on with what waits behind them all.
    pub(crate) fn play_next_line(&mut self) {
        let Some(lines) = self.macros.lines.last_mut() else {
            return;
        };
        if lines.next <= lines.last {
            let (name, line) = (lines.name, lines.next);
            lines.next += 1;
            self.cursor = Pos { line, col: 0 };
            self.check_cursor();
            self.play(name, 1);
        } else if let Some(lines) = self.macros.lines.pop() {
            self.pushed = lines.pushed;
            self.macros.playing = lines.playing;
            self.back = lines.back;
            self.returns = self.back.is_some();
            self.end_command();
        }
    }

    /// Q types the last recorded macro again.
    pub(crate) fn play_recorded(&mut self, count: usize) {
        match self.macros.recorded {
            Some(name) => self.play(Some(name), count),
            None => self.error("No recorded register"),
        }
    }
}
