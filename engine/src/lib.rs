//! The editing engine of a Vim-like editor. It knows nothing about a terminal, a file or a test.
//!
//! Make an [`Editor`] from a text, send it one [`Key`] at a time, and read what became of the text, the cursor and the rest after any of them.
//!
//! ```
//! use rustvim_engine::{Editor, Key};
//!
//! let mut editor = Editor::new("one two\nthree\n");
//! let keys = [Key::Char('d'), Key::Char('w'), Key::Char(':'), Key::Char('w'), Key::Enter];
//! let mut saved = String::new();
//! for key in keys {
//!     editor.key(key);
//!     // Lines such as :w are the host's. A macro can hold several, so ask again after each.
//!     while let Some(line) = editor.host_line().map(str::to_string) {
//!         let known = line == "w";
//!         if known {
//!             saved = editor.text();
//!         } else {
//!             eprintln!("not a command here: {line}");
//!         }
//!         editor.host_done(known);
//!     }
//!     if let Some(message) = editor.message() {
//!         eprintln!("{message}");
//!     }
//! }
//! assert_eq!(saved, "two\nthree\n");
//! assert_eq!((editor.mode(), editor.cursor()), ("n", (1, 0)));
//! ```
//!
//! # After each key
//!
//! [`Editor::host_line`], [`Editor::message`] and [`Editor::text_changed`] tell only of the last typed key, so read them after every one,
//! also in the middle of a paste. Everything else can be read whenever it is needed. A line number is from 1 and a column in a line is a
//! byte offset from 0. For screen columns there is [`Editor::cells`].

mod cmdline;
mod command;
mod ex;
mod insert;
mod macros;
mod marks;
mod motion;
mod number;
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

/// One key as a person types it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A character. A control character is the key that sends it: `\r` is Enter, `\n` NewLine, `\t` Tab, U+001B Esc, NUL CTRL-@ and U+0001
    /// CTRL-A. So a text can be typed as its characters, but an Esc in it ends insert mode, and the indent
    /// that a new line gets by itself comes on top of the text's own.
    Char(char),
    /// CTRL and a letter, large or small, or one of @ [ \ ] ^ _. CTRL-M is Enter, CTRL-I is Tab, CTRL-J is NewLine and CTRL-[ is Esc.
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

/// Where a visual selection starts and where the cursor is, each as a line from 1 and a byte offset. Either can be the first one.
///
/// Both ends are selected. An end is where its character starts, so add the length of that character, with its combining marks, to cut the
/// text out. An end can also stand behind the last character of its line, as after `v$` or in an empty line. Then the line end is selected.
/// By line the offsets do not matter. A block goes over the screen columns of both ends, and to the end of every line after `$`, when
/// [`Editor::wanted_column`] is 2147483647.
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
/// What a line for the host costs. It may write a file, so a macro without an end must not come to millions of them.
const HOST: usize = STEPS / 10_000;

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
    /// Where the cursor was when the host moved it in the middle of a command. An operator works from there, as in Neovim.
    operator_from: Option<Pos>,
    /// How wide a tab and one step of the indent are, and whether an indent is made of spaces only.
    tab: usize,
    spaces: bool,
    /// The lines that a :g still has to visit, while one runs. 0 for a line that is gone or done.
    global: Option<VecDeque<usize>>,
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
    /// An operator failed at a mark that is not set. Then the next delete goes to the numbered registers.
    after_mark: bool,
    find: Option<Find>,
    repeat: Option<Repeat>,
    /// The change before that one.
    old_repeat: Option<Repeat>,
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
    /// A text without a final newline keeps that, and an empty one has no line at all. With the first character typed into an empty text it
    /// has one line, with a final newline.
    ///
    /// Only `\n` ends a line. A `\r` stays in the text as a character, so a host takes it out of a file with CRLF and puts it back.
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
            global: None,
            operator_from: None,
            tab: 8,
            spaces: false,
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
            after_mark: false,
            find: None,
            repeat: None,
            old_repeat: None,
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
        // A host that does not answer has nothing against it.
        while self.host.is_some() {
            self.host_done(true);
        }
        // A step of undo ends when a person types the next command, so that all that one key sets off is one step.
        if self.insert.as_ref().is_none_or(|i| i.moved) {
            self.close_step();
        }
        self.message = None;
        self.text_changed = false;
        self.steps = STEPS;
        self.by_hand = true;
        self.macros.mapped = true;
        self.record_key(key);
        self.take(key);
        self.by_hand = false;
        self.play_waiting();
    }

    /// Types the keys that wait, up to a line for the host.
    fn play_waiting(&mut self) {
        while self.host.is_none() {
            let key = if let Some(key) = self.pushed.pop_front() {
                self.macros.mapped = false;
                key
            } else if let Some(key) = self.macros.playing.pop_front() {
                (self.macros.runs, self.macros.mapped) = (true, true);
                key
            } else if self.macros.lines.is_empty() {
                self.macros.runs = false;
                self.seen_column = Some((self.cursor, self.cursor_column()));
                self.show_match();
                break;
            } else {
                self.end_line();
                self.play_next_line();
                continue;
            };
            // Most keys walk over their line once.
            if !self.charge(EACH + self.line(self.cursor.line).len() / 8) {
                self.stop();
                continue;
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
        self.macros.lines.clear();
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
        self.end_command();
    }

    /// Looks whether a command is over, and with it the leave that CTRL-O gave.
    fn end_command(&mut self) {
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

    /// Sets how wide a tab character and one step of the indent are, as tabstop and shiftwidth do in Neovim, and whether indents and the
    /// Tab key give spaces only, as expandtab does. A new editor has 8 and tabs. 0 columns count as 1.
    pub fn set_indent_step(&mut self, columns: usize, blanks: bool) {
        (self.tab, self.spaces) = (columns.max(1), blanks);
        self.seen_column = None;
    }

    /// Puts the cursor on a line, from 1, and a byte of it, from 0, as a click of the mouse does. A place that does not exist becomes the
    /// nearest one that the mode allows: the last line, the last character, or behind it while text is typed or selected, and the start
    /// of a character for a byte inside it. j and k aim for the new column, '' stays, and an unfinished command goes on from there.
    pub fn set_cursor(&mut self, line: usize, col: usize) {
        if !self.typed.is_empty() && self.insert.is_none() && self.cmdline.is_none() {
            self.operator_from.get_or_insert(self.cursor);
        }
        let line = line.clamp(1, self.last());
        let text = self.line(line);
        let most = if self.past_end() {
            text.len()
        } else {
            text::before(text, text.len())
        };
        self.cursor = Pos {
            line,
            col: text::head(text, col.min(most)),
        };
        // While text is typed with a count, the first j or k goes by the column from before the insert, here as after any other key.
        let counted = |i: &Insert| i.count > 1 && !i.moved;
        self.want_cursor |= !self.insert.as_ref().is_some_and(counted);
        self.seen_column = None;
    }

    /// Each character of a line, its combining marks included: its byte offset, its first screen column and how many columns it takes. This is
    /// how the cursor and blocks count columns, with the width of a tab that this editor has, so a host that draws by it agrees with them.
    pub fn cells<'a>(
        &self,
        line: &'a str,
    ) -> impl Iterator<Item = (usize, usize, usize)> + use<'a> {
        text::cells(self.tab, line)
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
        // A message brings a cursor back that a failed command left behind the line.
        self.check_cursor();
        self.fail();
    }

    /// The whole text, with its final newline if it has one.
    ///
    /// A recorded macro can hold bytes that are not UTF-8, as in Neovim, and it can be pasted. Each such byte is one character here, U+10FF80
    /// for 80 and so on up to U+10FFFF for FF. A host that writes bytes turns them back. A real U+10FF80 in a text cannot be told from such a
    /// byte.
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

    /// The mode in the short form that Neovim uses:
    ///
    /// | Mode | Meaning |
    /// |---|---|
    /// | `n` | normal |
    /// | `no` | behind an operator such as `d` |
    /// | `nov` `noV` `no\u{16}` | the same after `v`, `V` or CTRL-V, which force the kind of the motion |
    /// | `niI` `niR` | normal for one command, after CTRL-O in insert or in replace mode |
    /// | `i` | insert |
    /// | `R` | replace, and while `r` waits for its character |
    /// | `v` `V` `\u{16}` | visual by character, by line and by block |
    /// | `c` | while a line is typed after `:`, `/` or `?` |
    ///
    /// `\u{16}` is one character, U+0016, which CTRL-V sends.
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

    /// Line from 1 and byte offset in it from 0. In normal mode it is where a character starts. In insert and visual mode it can also be
    /// behind the last character, where the offset is the length of the line. While the pattern of a :s is typed it is behind the first
    /// match, so that a host can scroll there. After the line it is back.
    pub fn cursor(&self) -> (usize, usize) {
        let shown = self.cmdline.as_ref().and_then(|l| l.shown);
        let at = shown.unwrap_or(self.cursor);
        (at.line, at.col)
    }

    /// The screen column from 0 that j and k aim for, 2147483647 for the end of every line. On a tab it is the last column the tab covers.
    pub fn wanted_column(&self) -> usize {
        if self.cmdline.as_ref().and_then(|l| l.matched) == Some(true) {
            let (line, col) = self.cursor();
            return columns(self.tab, self.line(line), col).0;
        }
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
    /// with U+10FF80, as Backspace does with that and "kb".
    pub fn registers(&self) -> Vec<(char, RegisterKind, Vec<String>)> {
        self.registers.all()
    }

    /// The text of a register with its line ends: whole lines end with one each. Empty if the register holds nothing. + and * are the
    /// one register for a clipboard, which the engine never touches itself: the host reads it here and hands it on.
    pub fn register(&self, name: char) -> String {
        self.registers.text(name)
    }

    /// Sets a register from outside, as for a clipboard that has changed. A text with a line end at its end is whole lines.
    pub fn set_register(&mut self, name: char, text: &str) {
        self.registers.put(name, text);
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

    /// A line typed after : that the engine does not know, such as w or q, without the colon. Every unknown line comes here and is no error
    /// for the engine, so the host itself says that it does not know one.
    ///
    /// A macro waits behind the line until the host calls [`Editor::host_done`], so that :w saves the text as it is now. The next typed key
    /// stands for `host_done(true)`, and what the macro does then comes before the key. A host that closes on :q need not answer.
    ///
    /// This is the only sign that the engine waits: [`Editor::mode`] says `n` and [`Editor::pending`] is false meanwhile.
    pub fn host_line(&self) -> Option<&str> {
        self.host.as_deref()
    }

    /// Says whether the host line worked, and plays on. If it did not, the rest of the macro is dropped, or on selected lines its rest in
    /// that line. There can be another host line after this. Without a line that waits it does nothing.
    ///
    /// After `host_done(false)` the host shows its own error, since [`Editor::message`] stays empty.
    pub fn host_done(&mut self, worked: bool) {
        if self.host.take().is_none() {
            return;
        }
        if !worked {
            self.fail();
        }
        self.play_waiting();
    }

    /// Whether the last typed key changed the text, also if it reads the same again. This and [`Editor::message`] count what
    /// [`Editor::host_done`] played as a part of that key.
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
        let column = columns(self.tab, self.line(self.cursor.line), self.cursor.col).0;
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
        let (first, after) = columns(self.tab, line, self.cursor.col);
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
