//! Recording what is typed, and typing it again.

use crate::command::char_of;
use crate::insert::special_name;
use crate::register::key_of;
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
    /// The register that is recorded to and the keys so far
    pub recording: Option<(char, Vec<Key>)>,
    /// Keys that wait to be typed again. What a command puts in comes before them.
    pub playing: VecDeque<Key>,
    /// Whether the key at hand is one of them.
    pub runs: bool,
    recorded: Option<char>,
    played: Option<char>,
}

/// The keys that a text in a register stands for.
fn keys_of(text: &str) -> Vec<Key> {
    let mut keys = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let named = NAMED.iter().find(|k| rest.starts_with(special_name(**k)));
        let (key, len) = match named {
            Some(key) => (*key, special_name(*key).len()),
            None => (key_of(c), c.len_utf8()),
        };
        keys.push(key);
        rest = &rest[len..];
    }
    keys
}

impl Editor {
    /// q starts to record, and ends it. While a macro runs it does nothing.
    pub(crate) fn record_macro(&mut self, name: Option<char>) {
        if self.macros.runs {
            return;
        }
        let Some((name, keys)) = self.macros.recording.take() else {
            match name.filter(|n| n.is_ascii_alphanumeric() || *n == '"') {
                Some(name) => self.macros.recording = Some((name, Vec::new())),
                None => self.fail(),
            }
            return;
        };
        // The q that ends it is no part of it.
        let keys = keys[..keys.len() - 1].iter();
        let text = keys.map(|k| char_of(*k).map_or(special_name(*k).into(), String::from));
        self.registers.record(name, text.collect());
        self.macros.recorded = Some(name.to_ascii_lowercase());
    }

    /// @ and a register, or @@ for the one before.
    pub(crate) fn play(&mut self, name: Option<char>, count: usize) {
        let name = if name == Some('@') {
            self.macros.played
        } else {
            name
        };
        let Some(name) = name else { return self.fail() };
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

    /// Q types the last recorded macro again.
    pub(crate) fn play_recorded(&mut self, count: usize) {
        match self.macros.recorded {
            Some(name) => self.play(Some(name), count),
            None => self.fail(),
        }
    }
}
