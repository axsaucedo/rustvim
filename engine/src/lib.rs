//! The editing engine of a Vim-like editor. It knows nothing about a terminal, a file or a test.

/// One key as a person types it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    /// CTRL and a small letter or one of @ [ ] ^ _. CTRL-M is not told apart from Enter by a terminal, but it is here.
    Ctrl(char),
    Esc,
    Enter,
    Backspace,
    Delete,
    Tab,
    NewLine,
    Insert,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    ShiftLeft,
    ShiftRight,
    CtrlLeft,
    CtrlRight,
    CtrlHome,
    CtrlEnd,
}

/// An editor that holds one text.
pub struct Editor {
    /// Never empty: an empty text is one empty line without a final newline.
    lines: Vec<String>,
    final_newline: bool,
}

impl Editor {
    pub fn new(text: &str) -> Editor {
        let final_newline = text.ends_with('\n');
        let body = text.strip_suffix('\n').unwrap_or(text);
        Editor {
            lines: body.split('\n').map(String::from).collect(),
            final_newline,
        }
    }

    /// Types one key. Nothing edits yet, so every key is taken and does nothing.
    pub fn key(&mut self, _key: Key) {}

    /// The whole text, with its final newline if it has one.
    pub fn text(&self) -> String {
        let mut text = self.lines.join("\n");
        if self.final_newline {
            text.push('\n');
        }
        text
    }

    /// The mode in the short form that Neovim uses, such as "n" for normal mode.
    pub fn mode(&self) -> &'static str {
        "n"
    }

    /// Whether an unfinished command waits for more keys.
    pub fn pending(&self) -> bool {
        false
    }

    /// Line from 1 and byte offset in it from 0.
    pub fn cursor(&self) -> (usize, usize) {
        (1, 0)
    }
}
