//! The editing engine of a Vim-like editor. It knows nothing about a terminal, a file or a test.
//!
//! Make an [`Editor`] from a text, send it one [`Key`] at a time, and read what became of the text, the cursor and the rest after any of them.

mod cmdline;
mod command;
mod ex;
mod insert;
mod macros;
mod marks;
mod motion;
mod object;
mod operator;
mod pattern;
mod register;
mod search;
mod text;
mod undo;
mod visual;

use command::{Find, Repeat};
use insert::Insert;
use register::{Registers, key_of};
use std::collections::VecDeque;
use text::{MAX, Pos, columns};
use undo::{Marks, Undo};

pub use register::RegisterKind;
pub use text::cells;

/// One key as a person types it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    /// CTRL and a small letter or one of @ [ ] ^ _. CTRL-M is Enter, CTRL-I is Tab, CTRL-J is NewLine and CTRL-[ is Esc.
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

/// Where a visual selection starts and where the cursor is, each as a line from 1 and a byte offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// v by character, V by line, CTRL-V (U+0016) by block
    pub mode: char,
    pub start: (usize, usize),
    pub cursor: (usize, usize),
}

/// How much work one typed key may set off, in bytes that are written, so that nothing hangs the caller or fills its memory.
const STEPS: usize = 30_000_000;
/// What a line and a key cost beside their bytes.
const EACH: usize = 50;

/// An editor that holds one text.
pub struct Editor {
    /// Never empty: a text without lines is one empty line.
    lines: Vec<String>,
    final_newline: bool,
    /// Whether that one empty line stands for no line at all.
    empty: bool,
    cursor: Pos,
    /// The screen column that j and k aim for. MAX after $.
    want: usize,
    /// Whether the wanted column is wherever the cursor is.
    want_cursor: bool,
    /// The column that Neovim worked out for a cursor. It goes on with that until the cursor moves or the text in front of it changes, also if
    /// a tab counts otherwise by then.
    seen_column: Option<(Pos, usize)>,
    /// Where CTRL-O and CTRL-I go, the oldest first, and the place in it, which is behind the end after a new jump.
    jumps: Vec<Pos>,
    jump_at: usize,
    /// How much the last motion would have taken. go forgets to say its own.
    last_shape: motion::Shape,
    /// Whether the last motion took the character under its end. Motions by line forget to say it.
    last_inclusive: bool,
    marks: Marks,
    undo: Undo,
    registers: Registers,
    /// The keys of a command that is not finished.
    typed: Vec<Key>,
    /// Keys that a command puts in, which come before the next typed one.
    pushed: VecDeque<Key>,
    /// Work left for the key that was typed last.
    steps: usize,
    /// Whether the key that runs now was typed, and not put in by a command.
    by_hand: bool,
    /// Whether the last typed key changed the text.
    text_changed: bool,
    /// While text is typed.
    insert: Option<Insert>,
    /// Insert or replace mode, which CTRL-O left for one command.
    back: Option<insert::Back>,
    /// Whether that command ran.
    returns: bool,
    /// The mode and the start of a visual selection.
    visual: Option<(char, Pos)>,
    /// How much was selected last, for a count in front of v.
    last_size: Option<visual::Size>,
    /// The screen columns where the last selection that an operator took began and ended. It is not worked out again after $ and for .
    edges: (usize, usize),
    /// Blocks go to a register without the blanks at the end of each line. zy starts it, and in Neovim it lasts until the next y.
    trims: bool,
    find: Option<Find>,
    repeat: Option<Repeat>,
    /// While a line is typed after : / or ?
    cmdline: Option<cmdline::CmdLine>,
    /// That line once it is done, for the command that wanted it.
    line: String,
    search: search::Search,
    macros: macros::Macros,
    substitute: ex::Substitute,
    /// A line for the host.
    host: Option<String>,
    message: Option<String>,
}

impl Editor {
    /// A text without a final newline keeps that, and an empty one has no line at all.
    pub fn new(text: &str) -> Editor {
        let body = text.strip_suffix('\n').unwrap_or(text);
        let lines: Vec<String> = body.split('\n').map(String::from).collect();
        let first = Pos { line: 1, col: 0 };
        let end = Pos {
            line: if text.is_empty() { 0 } else { lines.len() },
            col: 0,
        };
        Editor {
            lines,
            final_newline: text.is_empty() || text.ends_with('\n'),
            empty: text.is_empty(),
            cursor: first,
            want: 0,
            want_cursor: true,
            seen_column: None,
            jumps: Vec::new(),
            jump_at: 0,
            last_shape: motion::Shape::Chars,
            last_inclusive: false,
            marks: Marks {
                start: first,
                end,
                jump: first,
                ..Marks::default()
            },
            undo: Undo::default(),
            registers: Registers::default(),
            typed: Vec::new(),
            pushed: VecDeque::new(),
            steps: 0,
            by_hand: false,
            text_changed: false,
            insert: None,
            back: None,
            returns: false,
            visual: None,
            last_size: None,
            edges: (0, 0),
            trims: false,
            find: None,
            repeat: None,
            cmdline: None,
            line: String::new(),
            search: search::Search::default(),
            macros: macros::Macros::default(),
            substitute: ex::Substitute::default(),
            host: None,
            message: None,
        }
    }

    /// Types one key.
    pub fn key(&mut self, key: Key) {
        // A step of undo ends when a person types the next command, so that all that one key sets off is one step.
        if self.insert.as_ref().is_none_or(|i| i.moved) {
            self.close_step();
        }
        self.message = None;
        self.host = None;
        self.text_changed = false;
        self.steps = STEPS;
        self.by_hand = true;
        self.macros.mapped = true;
        self.record_key(key);
        self.take(key);
        self.by_hand = false;
        self.play_waiting();
        self.macros.runs = false;
        self.seen_column = Some((self.cursor, self.cursor_column()));
    }

    /// Types the keys that wait.
    fn play_waiting(&mut self) {
        loop {
            let key = if let Some(key) = self.pushed.pop_front() {
                self.macros.mapped = false;
                key
            } else if let Some(key) = self.macros.playing.pop_front() {
                (self.macros.runs, self.macros.mapped) = (true, true);
                key
            } else {
                break;
            };
            // Most keys walk over their line once.
            if !self.charge(EACH + self.line(self.cursor.line).len() / 8) {
                self.stop();
                break;
            }
            self.take(key);
        }
    }

    /// Takes work off what the typed key may set off. False if that is used up. Called before anything is written, and the answer matters
    /// where a count makes more than the text and the registers hold already.
    fn charge(&mut self, bytes: usize) -> bool {
        let enough = bytes <= self.steps;
        self.steps = self.steps.saturating_sub(bytes);
        enough
    }

    /// Ends everything as CTRL-C does, since the command takes too long.
    fn stop(&mut self) {
        self.typed.clear();
        self.fail();
        if self.insert.is_some() {
            self.plain_key(Key::Ctrl('c'));
        }
        self.back = None;
        self.cmdline = None;
        self.leave_visual();
        self.check_cursor();
        self.error("The command takes too long");
    }

    /// Puts keys in front of those that wait, so many times. False if a count makes too many of them.
    fn push_keys(&mut self, keys: &[Key], times: usize) -> bool {
        let size = keys.len().saturating_mul(times);
        if !self.charge(size.saturating_mul(size_of::<Key>())) && times > 1 {
            self.stop();
            return false;
        }
        for _ in 0..times {
            for key in keys.iter().rev() {
                self.pushed.push_front(*key);
            }
        }
        true
    }

    fn take(&mut self, key: Key) {
        // Every key has one form here, so that a character is never a line end.
        self.typed.push(match key {
            Key::Ctrl(c) if c.is_ascii() => key_of((c as u8 & 31) as char),
            Key::Char(c) => key_of(c),
            key => key,
        });
        if self.cmdline.is_some() {
            self.cmdline_key();
        } else if self.insert.is_some() {
            self.insert_key();
        } else {
            self.command_key();
        }
        if self.insert.is_none() && self.typed.is_empty() {
            self.check_jump();
        }
        if self.returns
            && self.insert.is_none()
            && self.typed.is_empty()
            && self.pushed.is_empty()
            && self.visual.is_none()
        {
            self.returns = false;
            self.resume_insert();
        }
    }

    /// The command failed, so what was to come after it does not.
    fn fail(&mut self) {
        if !self.pushed.is_empty()
            && let Some(insert) = &mut self.insert
        {
            // The lost keys end with an Escape. Neovim then wants one Escape from the person for each time that is left, we want three at most.
            insert.count = insert.count.min(3);
        }
        self.pushed.clear();
        self.macros.playing.clear();
    }

    fn error(&mut self, message: &str) {
        self.message = Some(message.into());
        self.fail();
    }

    /// The whole text, with its final newline if it has one.
    pub fn text(&self) -> String {
        let mut text = self.lines.join("\n");
        if self.final_newline && !self.empty {
            text.push('\n');
        }
        text
    }

    /// The lines of the text without their ends, for a host that shows some of them. Never empty.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// The mode in the short form that Neovim uses, such as "n" for normal mode and "no" behind an operator. CTRL-V is U+0016 in it.
    pub fn mode(&self) -> &'static str {
        if self.cmdline.is_some() {
            return "c";
        }
        if let Some(insert) = &self.insert {
            return if insert.replace { "R" } else { "i" };
        }
        let operator = self.unfinished().and_then(|w| w.operator);
        if let Some((mode, _)) = self.visual.filter(|_| operator != Some('r')) {
            return match mode {
                'v' => "v",
                'V' => "V",
                _ => "\x16",
            };
        }
        match operator {
            Some('r') => "R",
            Some('v') => "nov",
            Some('V') => "noV",
            Some('\x16') => "no\x16",
            Some(_) => "no",
            None => match &self.back {
                Some(back) if back.replace => "niR",
                Some(_) => "niI",
                None => "n",
            },
        }
    }

    /// Whether the middle of a command waits for more keys, as after f or a count. After an operator and after a register it does not count.
    pub fn pending(&self) -> bool {
        // On selected lines @ is a mapping, and Neovim can be asked while it waits.
        let is_mapping = self.visual.is_some_and(|(mode, _)| mode == 'V')
            && self.typed.last() == Some(&Key::Char('@'));
        !self.typed.is_empty()
            && !is_mapping
            && (self.insert.is_some()
                || self.cmdline.is_some()
                || self.unfinished().is_some_and(|w| w.blocks))
    }

    /// Line from 1 and byte offset in it from 0.
    pub fn cursor(&self) -> (usize, usize) {
        (self.cursor.line, self.cursor.col)
    }

    /// The screen column from 0 that j and k aim for, 2147483647 for the end of every line. On a tab it is the last column the tab covers.
    pub fn wanted_column(&self) -> usize {
        if self.want_cursor || self.insert.as_ref().is_some_and(|i| !i.moved) {
            self.cursor_column()
        } else {
            self.want
        }
    }

    /// The visual selection.
    pub fn selection(&self) -> Option<Selection> {
        let (mode, start) = self.visual.filter(|_| self.cmdline.is_none())?;
        Some(Selection {
            mode,
            start: (start.line, start.col),
            cursor: self.cursor(),
        })
    }

    /// The marks that are set, each with its line and byte offset.
    pub fn marks(&self) -> Vec<(char, (usize, usize))> {
        let m = &self.marks;
        let mut marks: Vec<(char, Pos)> = ('a'..='z').zip(m.named).collect();
        marks.extend(('A'..='Z').zip(m.kept));
        marks.extend([
            ('^', m.insert),
            ('.', m.change),
            ('[', m.start),
            (']', m.end),
            ('\'', m.jump),
        ]);
        if let Some(area) = m.visual {
            let (first, last) = (area.start.min(area.end), area.start.max(area.end));
            let whole = area.mode == 'V';
            marks.push((
                '<',
                if whole {
                    Pos { col: 0, ..first }
                } else {
                    first
                },
            ));
            marks.push((
                '>',
                if whole {
                    Pos { col: MAX, ..last }
                } else {
                    last
                },
            ));
        }
        let set = marks.into_iter().filter(|(_, p)| p.line > 0);
        set.map(|(name, p)| (name, (p.line, if p.col == MAX { MAX - 1 } else { p.col })))
            .collect()
    }

    /// The registers that hold something, each with its kind and its lines. In ". a line end is a NUL, and a key without a character starts
    /// with U+10FF80, as <BS> does with that and "kb".
    pub fn registers(&self) -> Vec<(char, RegisterKind, Vec<String>)> {
        self.registers.all()
    }

    /// The keys of the command that is not finished, such as "2d for a register, a count and an operator. Empty if none is.
    pub fn unfinished_command(&self) -> String {
        self.typed.iter().map(|key| insert::name_of(*key)).collect()
    }

    /// The register that a macro is recorded to.
    pub fn recording(&self) -> Option<char> {
        Some(self.macros.recording.as_ref()?.0)
    }

    /// The line that is being typed, with the : / or ? in front of it.
    pub fn command_line(&self) -> Option<String> {
        let line = self.cmdline.as_ref()?;
        Some(format!("{}{}", line.kind, line.text))
    }

    /// A line typed after : that the engine does not know, such as w or q, without the colon. It is there until the next key.
    pub fn host_line(&self) -> Option<&str> {
        self.host.as_deref()
    }

    /// Whether the last typed key changed the text, also if it reads the same again.
    pub fn text_changed(&self) -> bool {
        self.text_changed
    }

    /// The error of the last typed key, if there was one.
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// Where the cursor may stand behind the last character.
    fn past_end(&self) -> bool {
        self.insert.is_some() || self.back.is_some() || self.visual.is_some()
    }

    /// While a pattern is typed Neovim sees the cursor at the start of a tab, and it goes on with that until the cursor moves.
    fn see_column(&mut self) {
        let column = columns(self.line(self.cursor.line), self.cursor.col).0;
        self.seen_column = Some((self.cursor, column));
        self.want_cursor = true;
    }

    /// The screen column of the cursor. On a tab it is the last one, but the first while typing or selecting.
    fn cursor_column(&self) -> usize {
        if let Some((at, column)) = self.seen_column
            && at == self.cursor
        {
            return column;
        }
        let line = self.line(self.cursor.line);
        let (first, after) = columns(line, self.cursor.col);
        let on_tab = line.as_bytes().get(self.cursor.col) == Some(&b'\t');
        if on_tab && self.insert.is_none() && self.visual.is_none_or(|(_, p)| p < self.cursor) {
            after - 1
        } else {
            first
        }
    }
}

/// A character in the other case, in lower case (u) or in upper case (U).
fn fold_case(c: char, how: char) -> char {
    let one = |mut i: Box<dyn Iterator<Item = char>>| {
        i.next().filter(|_| i.next().is_none()).unwrap_or(c)
    };
    if c.is_lowercase() && how != 'u' {
        one(Box::new(c.to_uppercase()))
    } else if c.is_uppercase() && how != 'U' {
        one(Box::new(c.to_lowercase()))
    } else {
        c
    }
}
