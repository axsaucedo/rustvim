//! Typing text: insert and replace mode, and the keys that correct what was typed.

use crate::command::{Command, char_of, literal};
use crate::register::{Paste, RegisterKind};
use crate::text::{
    MAX, Pos, before, char_at, class, columns, indent_len, is_blank, is_word, len_at, width,
};
use crate::visual::Fill;
use crate::{Editor, Key};

/// What CTRL-O goes back to after one command.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Back {
    pub replace: bool,
    /// The line whose end the cursor was behind.
    end_of: Option<usize>,
    /// The cursor was not moved since the insert began. Then . does the change before the insert.
    pub steady: bool,
}

#[derive(Default)]
pub(crate) struct Insert {
    pub replace: bool,
    /// Where the text that was typed starts. A backspace may go before it.
    pub start: Pos,
    /// Where CTRL-W and CTRL-U stop once.
    pub stop: Pos,
    /// Whether stop goes along with start.
    stop_follows: bool,
    /// The cursor was moved, so the next text is a new insert.
    pub moved: bool,
    /// The line is not yet saved for undo.
    unsaved: bool,
    /// The line has an indent that nobody typed, which goes away if nothing follows.
    pub auto_indent: bool,
    /// How often the text is typed in the end.
    pub count: usize,
    /// The count is being worked off, so nothing is recorded.
    again: bool,
    /// The command that started it is o or O, which repeat with a new line.
    opened: bool,
    /// The command that started it is r with a line end, which is not recorded with an Esc.
    replaced_one: bool,
    /// What replace mode typed over, one entry for each character.
    pub replaced: Vec<String>,
    /// The indent that ^ CTRL-D left out of one line.
    left_out: Option<usize>,
    last_key: Option<Key>,
    /// CTRL-O led here, and nothing was recorded since.
    resumed: bool,
    /// CTRL-G U: the next left or right does not split the insert.
    joins_move: bool,
    /// A block that gets the typed text on each of its lines.
    block: Option<Fill>,
    /// CTRL-C ended it, so the other lines of a block get nothing.
    interrupted: bool,
    pub back: Option<Back>,
}

/// How far a backspace goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    Char,
    Word,
    Line,
}

/// The way ". and a macro spell a key without a character: as Neovim does, with U+10FF00 added to each byte over 127.
pub(crate) fn special_name(key: Key) -> &'static str {
    match key {
        Key::Backspace => "\u{10ff80}kb",
        Key::Delete => "\u{10ff80}kD",
        Key::Insert => "\u{10ff80}kI",
        Key::Left => "\u{10ff80}kl",
        Key::Right => "\u{10ff80}kr",
        Key::Up => "\u{10ff80}ku",
        Key::Down => "\u{10ff80}kd",
        Key::Home => "\u{10ff80}kh",
        Key::End => "\u{10ff80}@7",
        Key::ShiftLeft => "\u{10ff80}#4",
        Key::ShiftRight => "\u{10ff80}%i",
        Key::CtrlLeft => "\u{10ff80}\u{10fffd}U",
        Key::CtrlRight => "\u{10ff80}\u{10fffd}V",
        Key::CtrlHome => "\u{10ff80}\u{10fffd}W",
        Key::CtrlEnd => "\u{10ff80}\u{10fffd}X",
        _ => "",
    }
}

/// How a command that is not finished shows a key.
pub(crate) fn name_of(key: Key) -> String {
    match (key, char_of(key)) {
        (Key::Char(c), _) if !c.is_ascii_control() => c.to_string(),
        (_, Some(c)) => format!("^{}", (c as u8 ^ 64) as char),
        _ => typed_name(key).into(),
    }
}

/// What CTRL-V puts into the text for a key without a character.
pub(crate) fn typed_name(key: Key) -> &'static str {
    match key {
        Key::Backspace => "<BS>",
        Key::Delete => "<Del>",
        Key::Insert => "<Insert>",
        Key::Up => "<Up>",
        Key::Down => "<Down>",
        Key::Left => "<Left>",
        Key::Right => "<Right>",
        Key::Home => "<Home>",
        Key::End => "<End>",
        Key::ShiftLeft => "<S-Left>",
        Key::ShiftRight => "<S-Right>",
        Key::CtrlLeft => "<C-Left>",
        Key::CtrlRight => "<C-Right>",
        Key::CtrlHome => "<C-Home>",
        Key::CtrlEnd => "<C-End>",
        _ => "",
    }
}

impl Editor {
    // --- in and out ---

    /// Starts to type at the cursor, for a command that . can do again.
    pub(crate) fn enter_insert(&mut self, c: Command) {
        self.remember(c);
        let opened = matches!(c.key, Key::Char('o' | 'O'));
        // Only a command that types by itself, such as . and r, goes back to the insert that CTRL-O left.
        let back = self.back.take().filter(|_| !self.pushed.is_empty());
        let one = c.key == Key::Char('r');
        self.seen_column = None;
        self.insert = Some(Insert {
            replace: c.key == Key::Char('R'),
            start: if opened {
                Pos {
                    col: 0,
                    ..self.cursor
                }
            } else {
                self.cursor
            },
            stop_follows: true,
            unsaved: true,
            auto_indent: opened,
            count: if one { 1 } else { c.count.max(1) },
            opened,
            replaced_one: one,
            back,
            ..Insert::default()
        });
    }

    /// Starts to type after an operator took something out. The command is recorded already.
    pub(crate) fn enter_insert_after(
        &mut self,
        block: Option<Fill>,
        auto_indent: bool,
        count: usize,
    ) {
        let (recorded, old) = (self.repeat.take(), self.old_repeat.take());
        let Some(command) = recorded.as_ref().map(|r| r.command) else {
            return;
        };
        self.enter_insert(Command {
            key: Key::Char('i'),
            ..command
        });
        (self.repeat, self.old_repeat) = (recorded, old);
        if let Some(insert) = &mut self.insert {
            insert.count = count;
            insert.auto_indent = auto_indent;
            insert.block = block;
        }
    }

    /// 0 and ^ after CTRL-O stay where they go, also in a line of one character.
    pub(crate) fn forget_line_end(&mut self) {
        if let Some(back) = &mut self.back {
            back.end_of = None;
        }
    }

    pub(crate) fn continue_insert(&mut self, back: Back) {
        let fresh = self.want_cursor;
        self.settle_wanted_column();
        let line = self.line(self.cursor.line);
        let start = self.cursor;
        let next = self.cursor.col + len_at(line, self.cursor.col);
        let mut col = self.cursor.col;
        // CTRL-O at the end of the line comes back to the end, and so does $.
        if (back.end_of == Some(self.cursor.line) || self.want > self.cursor_column())
            && col < line.len()
            && next == line.len()
        {
            col = next;
        }
        self.cursor.col = col;
        self.insert = Some(Insert {
            replace: back.replace,
            start,
            stop_follows: true,
            moved: true,
            unsaved: true,
            count: 1,
            resumed: true,
            ..Insert::default()
        });
        if fresh && col == start.col {
            // A tab counts from its first column again.
            (self.want_cursor, self.seen_column) = (true, None);
        }
    }

    /// Records a key for . and for ".
    fn record(&mut self, key: Key) {
        if self.insert.as_ref().is_some_and(|i| !i.again)
            && let Some(repeat) = &mut self.repeat
        {
            repeat.keys.push(key);
        }
    }

    /// Ends the insert: keeps the text for ". and drops an indent that nothing followed. by_esc is false for a cursor key.
    fn stop_insert(&mut self, end: Pos, by_esc: bool) {
        let keys = self
            .repeat
            .as_ref()
            .map(|r| r.keys.clone())
            .unwrap_or_default();
        let Some(insert) = &mut self.insert else {
            return;
        };
        insert.again = false;
        insert.replaced.clear();
        if !insert.resumed || !keys.is_empty() {
            self.registers.set_inserted(&keys);
        }
        let start = insert.start;
        let mut end = end;
        if std::mem::take(&mut insert.auto_indent) && (by_esc || self.cursor.line != end.line) {
            let cursor = self.cursor;
            let at = end.col;
            let mut col = at.min(self.line(end.line).len());
            // The blanks around the cursor go, from the right.
            loop {
                let line = self.line(end.line);
                if col == line.len() && col > 0 {
                    col = before(line, col);
                }
                if !is_blank(char_at(line, col)) {
                    break;
                }
                self.splice(
                    Pos {
                        line: end.line,
                        col,
                    },
                    1,
                    "",
                );
            }
            if cursor.line == end.line {
                let line = self.line(end.line);
                if col < at && col + len_at(line, col) == line.len() {
                    col = line.len();
                }
                self.cursor.col = col;
                end = self.cursor;
            }
        }
        (self.marks.start, self.marks.end) = (start, end);
    }

    /// Esc. With back it is CTRL-O, which returns after one command.
    fn leave_insert(&mut self, back: Option<Back>) {
        let col = self.cursor.col;
        let Some(insert) = &mut self.insert else {
            return;
        };
        let steady = insert.count == 1 && !insert.moved;
        if !insert.moved {
            insert.count -= 1;
            let (one, more, opened) = (insert.replaced_one, insert.count > 0, insert.opened);
            if !one {
                self.record(Key::Esc);
            }
            if more && back.is_none() {
                if let Some(insert) = &mut self.insert {
                    insert.again = true;
                }
                let keys = self
                    .repeat
                    .as_ref()
                    .map(|r| r.keys.clone())
                    .unwrap_or_default();
                self.push_keys(&keys, 1);
                if opened {
                    self.push_keys(&[Key::NewLine], 1);
                }
                return;
            }
            self.stop_insert(self.cursor, true);
        }
        // CTRL-O behind the end of the line steps back onto it, but j and k still aim for where it was.
        if col == self.cursor.col && (back.is_none() || !steady) {
            self.want_cursor = true;
        }
        self.marks.insert = self.cursor;
        // A tab counts from its first column while typing, and from its last again now.
        self.seen_column = self.seen_column.filter(|_| back.is_some());
        if self.cursor.col > 0 && (back.is_none() || self.at_line_end()) {
            self.cursor.col = before(self.line(self.cursor.line), self.cursor.col);
        }
        let insert = self.insert.take();
        self.back = back;
        if let Some(mut insert) = insert {
            if let Some(fill) = insert.block.take().filter(|_| !insert.interrupted) {
                self.fill_block(fill, &insert);
            }
            if back.is_none() && !insert.interrupted {
                self.back = insert.back;
                self.returns = self.back.is_some();
            }
        }
    }

    // --- one key ---

    pub(crate) fn insert_key(&mut self) {
        let Some(insert) = &mut self.insert else {
            return;
        };
        if insert.stop_follows {
            insert.stop = insert.start;
        }
        let insert_moved = insert.moved;
        if insert.moved {
            insert.count = 1;
        } else if insert.count == 1 {
            self.want_cursor = true;
        }
        // A character does not need the column, and finding it for each of many in a long line is slow.
        if !matches!(self.typed[0], Key::Char(_)) {
            self.settle_wanted_column();
        }
        // With a count the first j or k still goes by the column from before the insert.
        let settle_late = !insert_moved && self.insert.as_ref().is_some_and(|i| i.count > 1);
        let keys = self.typed.clone();
        let more = &keys[1..];
        match (keys[0], more) {
            (Key::Ctrl('v' | 'q'), _) => {
                let Some((value, used)) = literal(more) else {
                    return;
                };
                self.typed.clear();
                self.push_keys(&more[used..], 1);
                self.type_literal(value);
            }
            (Key::Ctrl('r'), [] | [Key::Ctrl('r' | 'o' | 'p')]) | (Key::Ctrl('g'), []) => return,
            (Key::Ctrl('r'), [.., Key::Ctrl('c')]) => {
                self.typed.clear();
                self.plain_key(Key::Ctrl('c'));
            }
            (Key::Ctrl('r'), [how, .., name]) | (Key::Ctrl('r'), [how @ name]) => {
                self.typed.clear();
                let how = if more.len() == 2 { *how } else { Key::Esc };
                self.type_register(char_of(*name), how);
            }
            (Key::Ctrl('g'), [key, ..]) => {
                self.typed.clear();
                match key {
                    Key::Char('u') => {
                        self.close_step();
                        let cursor = self.cursor;
                        if let Some(insert) = &mut self.insert {
                            (insert.unsaved, insert.stop_follows, insert.start) =
                                (true, false, cursor);
                        }
                    }
                    Key::Char('U') => {
                        if let Some(insert) = &mut self.insert {
                            insert.joins_move = true;
                        }
                        return;
                    }
                    Key::Up | Key::Char('k') | Key::Ctrl('k') => self.move_line(false, true),
                    Key::Down | Key::Char('j') | Key::NewLine => self.move_line(true, true),
                    _ => {}
                }
            }
            (key, _) => {
                self.typed.clear();
                self.plain_key(key);
            }
        }
        if let Some(insert) = &mut self.insert {
            self.want_cursor |= settle_late && insert.moved;
            insert.last_key = Some(keys[0]);
            insert.joins_move = false;
        }
    }

    pub(crate) fn plain_key(&mut self, key: Key) {
        match key {
            Key::Esc => self.leave_insert(None),
            Key::Ctrl('c') => {
                if let Some(insert) = &mut self.insert {
                    (insert.count, insert.interrupted) = (1, true);
                }
                self.leave_insert(None);
            }
            Key::Ctrl('o') => {
                let end_of = self.at_line_end().then_some(self.cursor.line);
                let Some(insert) = &self.insert else { return };
                let (replace, steady) = (insert.replace, !insert.moved);
                self.leave_insert(Some(Back {
                    replace,
                    end_of,
                    steady,
                }));
            }
            Key::Char(c) => self.type_char(c, false),
            Key::Tab => self.type_tab(),
            Key::Enter | Key::NewLine => self.type_line_end(),
            Key::Backspace | Key::Ctrl('h') => self.backspace(key, Reach::Char),
            Key::Ctrl('w' | 'u') => {
                // By the default mappings they are an undo step of their own, but not when . does them.
                if self.macros.mapped {
                    self.close_step();
                    let cursor = self.cursor;
                    if let Some(insert) = &mut self.insert {
                        (insert.unsaved, insert.stop_follows, insert.start) = (true, false, cursor);
                    }
                }
                self.backspace(
                    key,
                    if key == Key::Ctrl('w') {
                        Reach::Word
                    } else {
                        Reach::Line
                    },
                );
            }
            Key::Delete => self.delete_key(),
            Key::Insert => {
                if let Some(insert) = &mut self.insert {
                    insert.replace = !insert.replace;
                }
                self.record(key);
            }
            Key::Ctrl('t' | 'd') => self.change_indent(key),
            Key::Ctrl('e' | 'y') => {
                if let Some(c) = self.char_beside(key == Key::Ctrl('e')) {
                    if !c.is_alphanumeric() && (c as u32) < 256 {
                        self.record_quote();
                    }
                    self.type_char(c, false);
                }
            }
            Key::Ctrl('a' | '@') => {
                let Some(typed) = self.registers.inserted.clone() else {
                    return self.error("No inserted text yet");
                };
                if key == Key::Ctrl('@') {
                    self.push_keys(&[Key::Esc], 1);
                }
                self.push_keys(&typed, 1);
            }
            Key::Left | Key::Right => self.move_char(key),
            Key::Up => self.move_line(false, false),
            Key::Down => self.move_line(true, false),
            Key::Home | Key::CtrlHome => {
                let from = self.cursor;
                self.cursor = Pos {
                    line: if key == Key::Home { from.line } else { 1 },
                    col: 0,
                };
                (self.want, self.want_cursor) = (0, false);
                self.moved(from);
            }
            Key::End | Key::CtrlEnd => {
                let from = self.cursor;
                if key == Key::CtrlEnd {
                    self.cursor.line = self.last();
                }
                self.cursor.col = self.line(self.cursor.line).len();
                (self.want, self.want_cursor) = (MAX, false);
                self.moved(from);
            }
            Key::ShiftLeft | Key::CtrlLeft => {
                if self.cursor > (Pos { line: 1, col: 0 }) {
                    self.moved(self.cursor);
                    self.word_back(1, false, false);
                    self.want_cursor = true;
                }
            }
            Key::ShiftRight | Key::CtrlRight => {
                if self.cursor.line < self.last() || !self.at_line_end() {
                    self.moved(self.cursor);
                    self.word_forward(1, false, false);
                    self.want_cursor = true;
                }
            }
            Key::Ctrl(_) => {}
        }
    }

    // --- moving while typing ---

    /// A cursor key ends the insert that was going on. from is where that ended.
    fn moved(&mut self, from: Pos) {
        if self.insert.as_ref().is_some_and(|i| !i.moved) {
            self.record(Key::Esc);
            self.stop_insert(from, false);
            if let Some(insert) = &mut self.insert {
                insert.moved = true;
            }
        }
    }

    fn move_char(&mut self, key: Key) {
        let from = self.cursor;
        let line = self.line(from.line);
        self.cursor.col = if key == Key::Left {
            before(line, from.col)
        } else {
            from.col + len_at(line, from.col)
        };
        if self.cursor == from {
            return;
        }
        self.want_cursor = true;
        if self.insert.as_ref().is_some_and(|i| i.joins_move) {
            for key in [Key::Ctrl('g'), Key::Char('U'), key] {
                self.record(key);
            }
        } else {
            self.moved(from);
        }
    }

    /// to_start goes to the column where the insert started.
    fn move_line(&mut self, down: bool, to_start: bool) {
        let from = self.cursor;
        if if down { self.down(1) } else { self.up(1) } {
            if let Some(insert) = self.insert.as_ref().filter(|_| to_start) {
                let start = insert.start;
                let column = columns(self.tab, self.line(start.line.min(self.last())), start.col).0;
                self.go_to_column(column);
            }
            self.moved(from);
        }
    }

    // --- changing the text ---

    /// Saves the line for undo, and begins a new insert if the cursor was moved.
    fn begin_change(&mut self) {
        let cursor = self.cursor;
        let Some(insert) = &mut self.insert else {
            return;
        };
        if insert.moved {
            if cursor.col > insert.stop.col && !insert.unsaved {
                insert.stop_follows = false;
            }
            insert.start = cursor;
            insert.moved = false;
            insert.unsaved = false;
            self.save_cursor_line();
            self.remember(Command::of(Key::Char('i')));
        } else if insert.unsaved {
            insert.unsaved = false;
            self.save_cursor_line();
        }
        if let Some(insert) = &mut self.insert
            && insert.stop_follows
        {
            insert.stop = insert.start;
        }
    }

    /// Puts a character at the cursor, over another one in replace mode.
    fn put(&mut self, text: &str) {
        let at = self.cursor;
        let line = &self.lines[at.line - 1];
        let mut over = 0;
        if let Some(insert) = &mut self.insert
            && insert.replace
        {
            over = len_at(line, at.col);
            insert
                .replaced
                .push(line[at.col..at.col + over].to_string());
        }
        self.splice(at, over, text);
        self.cursor.col += text.len();
    }

    fn type_char(&mut self, c: char, quoted: bool) {
        self.begin_change();
        let Some(insert) = &mut self.insert else {
            return;
        };
        insert.auto_indent = false;
        let replace = insert.replace;
        // Characters that wait already go in as one change, which shows in the mark of the last change.
        let simple = |c: char| (' '..'\x7f').contains(&c) && c != '0' && c != '^';
        let mut text = String::from(c);
        while simple(c) && !replace && text.len() < 100 {
            let waiting = if self.pushed.is_empty() {
                &mut self.macros.playing
            } else {
                &mut self.pushed
            };
            match waiting.front() {
                Some(Key::Char(next)) if simple(*next) => text.push(*next),
                _ => break,
            }
            waiting.pop_front();
        }
        if quoted && c.is_ascii_digit() {
            // Three digits, so that a digit behind them is not taken for a part of the number.
            for digit in format!("{:03}", c as u32).chars() {
                self.record(Key::Char(digit));
            }
        } else {
            self.record(crate::register::key_of(c));
        }
        for c in text.chars().skip(1) {
            self.record(Key::Char(c));
        }
        self.put(&text);
    }

    /// The Tab key: a tab, or spaces up to the next step if indents are made of spaces. It is the key that . types again.
    fn type_tab(&mut self) {
        if !self.spaces {
            return self.type_char('\t', false);
        }
        self.begin_change();
        self.record(Key::Tab);
        if let Some(insert) = &mut self.insert {
            insert.auto_indent = false;
        }
        let column = columns(self.tab, self.line(self.cursor.line), self.cursor.col).0;
        // One at a time, so the mark of the last change is on the last of them.
        for _ in 0..self.tab - column % self.tab {
            self.put(" ");
        }
    }

    /// Records a CTRL-V for the character that comes now. After a cursor key Neovim forgets it.
    fn record_quote(&mut self) {
        let moved = self.insert.as_ref().is_some_and(|i| i.moved);
        self.begin_change();
        if !moved {
            self.record(Key::Ctrl('v'));
        }
    }

    /// The key behind CTRL-V.
    fn type_literal(&mut self, value: Result<char, Key>) {
        self.record_quote();
        match value {
            Ok('\n') => self.type_char('\0', true),
            Ok(c) => self.type_char(c, true),
            Err(key) => {
                let Some((last, name)) = typed_name(key)
                    .char_indices()
                    .next_back()
                    .map(|(n, c)| (c, &typed_name(key)[..n]))
                else {
                    return;
                };
                for c in name.chars() {
                    self.record(Key::Char(c));
                }
                self.splice(self.cursor, 0, name);
                self.cursor.col += name.len();
                self.type_char(last, false);
            }
        }
    }

    fn type_line_end(&mut self) {
        self.begin_change();
        self.record(Key::NewLine);
        let indent = self.insert.as_mut().and_then(|i| i.left_out.take());
        self.open_line(true, indent);
    }

    fn type_register(&mut self, name: Option<char>, how: Key) {
        let Some(name) = name.filter(|n| crate::register::is_register(*n) && *n != '_') else {
            return;
        };
        if name == '.' {
            match self.registers.inserted.clone() {
                Some(typed) => {
                    self.push_keys(&typed, 1);
                }
                None => self.error("No inserted text yet"),
            }
            return;
        }
        self.registers.fetch(Some(name));
        let inline = matches!(how, Key::Ctrl('o' | 'p'));
        if name == '-' || inline {
            if self.registers.get(Some(name)).is_none() && !inline {
                return;
            }
            // Without CTRL-O or CTRL-P Neovim puts in the whole register once for each of its lines, and then types the line ends.
            let (times, ends) = match self.registers.get(Some(name)) {
                Some(r) if !inline => {
                    let lines = r.lines.len();
                    (lines, lines - usize::from(r.kind != RegisterKind::Lines))
                }
                _ => (1, 0),
            };
            let paste = Paste {
                before: true,
                cursor_after: true,
                fix_indent: how == Key::Ctrl('p'),
                ..Paste::default()
            };
            for _ in 0..times {
                if self.insert.is_none() {
                    return; // it took too long
                }
                // The register is recorded and not its text, so that . puts in what is there then.
                self.record(Key::Ctrl('r'));
                if inline {
                    self.record(how);
                }
                self.record(Key::Char(name));
                self.paste(Some(name), 1, paste);
            }
            self.push_keys(&[Key::NewLine], ends);
            return;
        }
        let literal = how == Key::Ctrl('r');
        let Some(typed) = self.typed_register(name, literal) else {
            return;
        };
        let mut keys = Vec::with_capacity(typed.len());
        for key in typed {
            if literal && matches!(key, Key::Ctrl(_) | Key::Esc | Key::Enter) {
                keys.push(Key::Ctrl('v'));
            }
            keys.push(key);
        }
        self.push_keys(&keys, 1);
    }

    fn delete_key(&mut self) {
        self.begin_change();
        let at = self.cursor;
        if !self.at_line_end() {
            let bytes = len_at(self.line(at.line), at.col);
            self.splice(at, bytes, "");
        } else if at.line < self.last() {
            self.join(2, false, true, false);
            self.cursor = at;
        }
        if let Some(insert) = &mut self.insert {
            insert.auto_indent = false;
        }
        self.record(Key::Delete);
    }

    /// A tab that reaches over the column stays behind the cursor, and spaces fill the way to it.
    fn go_to_indent_column(&mut self, column: usize) {
        let (mut at, mut here) = (0, 0);
        let text = self.line(self.cursor.line);
        while at < text.len() {
            let next = here + width(self.tab, char_at(text, at), here);
            if next > column {
                break;
            }
            here = next;
            at += len_at(text, at);
        }
        self.cursor.col = at;
        if here != column {
            let fill = " ".repeat(column - here);
            self.splice(self.cursor, 0, &fill);
            self.cursor.col += fill.len();
        }
    }

    /// CTRL-T and CTRL-D, which move the indent to the next and the last multiple of eight.
    fn change_indent(&mut self, key: Key) {
        self.begin_change();
        self.record(key);
        let line = self.cursor.line;
        let last_key = self.insert.as_ref().and_then(|i| i.last_key);
        let all = key == Key::Ctrl('d')
            && matches!(last_key, Some(Key::Char('0' | '^')))
            && self.cursor.col > 0;
        if all {
            self.cursor.col -= 1;
            self.splice(self.cursor, 1, "");
            let indent = self.indent(line);
            if let Some(insert) = &mut self.insert {
                if insert.replace
                    && let Some(old) = insert.replaced.pop()
                {
                    let at = self.cursor;
                    self.splice(at, 0, &old);
                }
                if last_key == Some(Key::Char('^'))
                    && let Some(insert) = &mut self.insert
                {
                    insert.left_out = Some(indent);
                }
            }
        }
        let from = self.cursor.col;
        let text = self.line(line);
        let old_len = indent_len(text);
        let old = self.indent(line);
        let from_text = from as isize - old_len as isize;
        let left_of_text = old - columns(self.tab, text, from).0.min(old);
        let new = match key {
            _ if all => 0,
            Key::Ctrl('d') => old.saturating_sub(1) / self.tab * self.tab,
            _ => (old / self.tab + 1) * self.tab,
        };
        let before_it = self.line(line).len();
        self.set_indent(line, new);
        if new != old || self.line(line).len() != before_it {
            self.changed(line, 0);
        }
        let new_len = self.cursor.col;
        let mut shift = old_len as isize - new_len as isize;
        if from_text >= 0 {
            self.cursor.col = new_len + from_text as usize;
            if from_text == 0 {
                shift = isize::MAX;
            }
        } else {
            // Inside the indent it stays as many columns away from the text.
            let column = new.saturating_sub(left_of_text);
            self.go_to_indent_column(column);
            shift = isize::MAX;
        }
        let cursor = self.cursor;
        let has_text = indent_len(self.line(line)) < self.line(line).len();
        let Some(insert) = &mut self.insert else {
            return;
        };
        if insert.start.line == cursor.line && insert.start.col != 0 {
            insert.start.col = if insert.start.col as isize <= shift {
                0
            } else {
                (insert.start.col as isize - shift) as usize
            };
        }
        if has_text {
            insert.auto_indent = false;
        }
        if insert.replace && from_text <= 0 {
            for _ in cursor.col..from {
                insert.replaced.pop();
            }
            for _ in from..cursor.col {
                insert.replaced.push(String::new());
            }
        }
    }

    // --- backspace ---

    fn backspace(&mut self, key: Key, reach: Reach) {
        if self.empty || self.cursor == (Pos { line: 1, col: 0 }) {
            return;
        }
        self.begin_change();
        if self.cursor.col == 0 {
            self.backspace_line_end();
        } else {
            self.backspace_chars(reach);
        }
        let cursor = self.cursor;
        let Some(insert) = &mut self.insert else {
            return;
        };
        if cursor.col <= 1 {
            insert.auto_indent = false;
        }
        if cursor.line == insert.stop.line && cursor.col < insert.stop.col {
            insert.stop.col = cursor.col;
        }
        self.record(key);
    }

    fn backspace_line_end(&mut self) {
        let line = self.cursor.line;
        let above = self.line(line - 1).len();
        let Some(insert) = &mut self.insert else {
            return;
        };
        let first = insert.start.line;
        if line == first {
            insert.start = Pos {
                line: line - 1,
                col: above,
            };
            self.save(line - 2, line + 1);
        }
        let Some(insert) = &mut self.insert else {
            return;
        };
        insert.auto_indent = false;
        let old = if insert.replace {
            insert.replaced.pop()
        } else {
            None
        };
        if insert.replace && line <= first {
            self.cursor = Pos {
                line: line - 1,
                col: above,
            };
            return;
        }
        let at_end = self.at_line_end();
        self.cursor.line -= 1;
        self.join(2, false, false, false);
        if at_end && !self.at_line_end() {
            self.cursor.col += len_at(self.line(self.cursor.line), self.cursor.col);
        }
        if let Some(old) = old {
            self.splice(self.cursor, 0, &old);
        }
    }

    fn backspace_chars(&mut self, reach: Reach) {
        let Pos { line, col } = self.cursor;
        let text = self.line(line);
        let indent = indent_len(text);
        let Some(insert) = &self.insert else { return };
        let stop = insert.stop;
        if reach == Reach::Char && col <= indent {
            return self.backspace_indent();
        }
        // CTRL-U keeps the indent.
        let keep = if reach == Reach::Line && indent < col {
            indent
        } else {
            0
        };
        let mut last_class = class(char_at(text, col));
        let mut in_word = None;
        loop {
            let from = self.cursor.col;
            let text = self.line(line);
            let at = before(text, from);
            let c = char_at(text, at);
            let this_class = class(c);
            match (reach, in_word) {
                (Reach::Word, None) if !is_blank(c) => in_word = Some(is_word(c)),
                (Reach::Word, Some(word))
                    if is_blank(c) || is_word(c) != word || this_class != last_class =>
                {
                    break;
                }
                _ => {}
            }
            last_class = this_class;
            self.cursor.col = at;
            self.take_back_char();
            if reach == Reach::Char {
                break;
            }
            if self.cursor.col <= keep || self.cursor == stop {
                break;
            }
        }
    }

    /// Takes out the character at the cursor, or brings back what replace mode typed over.
    fn take_back_char(&mut self) {
        let at = self.cursor;
        let bytes = len_at(self.line(at.line), at.col);
        match &mut self.insert {
            Some(insert) if insert.replace => {
                if let Some(old) = insert.replaced.pop() {
                    self.splice(at, bytes, &old);
                }
            }
            _ => self.splice(at, bytes, ""),
        }
    }

    /// In the indent a backspace goes to the step of the indent before it.
    fn backspace_indent(&mut self) {
        let Pos { line, col } = self.cursor;
        let text = self.line(line);
        let column = columns(self.tab, text, col).0;
        let want = column.saturating_sub(1) / self.tab * self.tab;
        let (mut at, mut here) = (0, 0);
        while here + width(self.tab, char_at(text, at), here) <= want {
            here += width(self.tab, char_at(text, at), here);
            at += 1;
        }
        while self.cursor.col > at {
            self.cursor.col -= 1;
            let start = self
                .insert
                .as_ref()
                .map(|i| (i.replace, i.start))
                .unwrap_or_default();
            // Replace mode leaves alone what was there before it.
            if !start.0 || start.1.line != line || self.cursor.col >= start.1.col {
                self.take_back_char();
            }
        }
        let fill = " ".repeat(want.saturating_sub(here));
        for _ in fill.chars() {
            self.splice(self.cursor, 0, " ");
            self.cursor.col += 1;
            if let Some(insert) = self.insert.as_mut().filter(|i| i.replace) {
                insert.replaced.push(String::new());
            }
        }
    }
}
