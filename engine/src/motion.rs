//! Moving the cursor. Every motion moves it in place and says what an operator may take from there.

use crate::Editor;
use crate::command::{Command, Find};
use crate::text::{
    MAX, Pos, at_column, before, char_at, class, columns, indent_len, is_blank, len_at,
};
use crate::{Key, text};

/// How much an operator takes of the lines between two places.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Shape {
    #[default]
    Chars,
    Lines,
    Block,
}

/// What a motion says to the operator in front of it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Moved {
    pub shape: Shape,
    /// Whether the character at the far end is taken too.
    pub inclusive: bool,
    /// Where a text object starts. A motion starts at the cursor.
    pub start: Option<Pos>,
    /// These motions put what a delete takes into "1 even if it is short.
    pub big: bool,
    /// The end is where it is, also at the start of a line.
    pub fixed_end: bool,
}

/// How many jumps are kept.
const JUMPS: usize = 100;

pub(crate) const CHARS: Moved = Moved {
    start: None,
    shape: Shape::Chars,
    inclusive: false,
    big: false,
    fixed_end: false,
};
const ONTO: Moved = Moved {
    inclusive: true,
    ..CHARS
};
pub(crate) const LINES: Moved = Moved {
    shape: Shape::Lines,
    ..CHARS
};
pub(crate) const BIG: Moved = Moved { big: true, ..CHARS };

/// What one step over the text met.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Inside,
    /// It stands on the end of the line now.
    LineEnd,
    NextLine,
    /// It cannot go on.
    Stop,
}

impl Editor {
    // --- helpers ---

    /// Takes the wanted column from the cursor, if the last command was one that sets it.
    pub(crate) fn settle_wanted_column(&mut self) {
        if self.want_cursor {
            self.want = self.cursor_column();
            self.seen_column = Some((self.cursor, self.want));
            self.want_cursor = false;
        }
    }

    pub(crate) fn go_to_column(&mut self, column: usize) {
        self.cursor.col = self.find_column(self.cursor.line, column, self.past_end());
    }

    /// Where a screen column is in a line. As in Neovim, what it knows of the cursor's own column goes wrong here if there is no tab.
    pub(crate) fn find_column(&mut self, line: usize, column: usize, past_end: bool) -> usize {
        let text = self.line(line);
        let col = at_column(text, column, past_end);
        if column >= MAX || columns(text, col).0 != column {
            self.seen_column = None;
        } else if char_at(text, col) != '\t'
            && let Some((_, seen)) = &mut self.seen_column
        {
            *seen = column;
        }
        col
    }

    pub(crate) fn go_to_wanted_column(&mut self) {
        self.go_to_column(self.want);
    }

    /// The first character that is not blank. In a line of blanks that is the last one, or the end of the line if past.
    pub(crate) fn go_to_text(&mut self, past: bool) {
        let line = self.line(self.cursor.line);
        let col = indent_len(line);
        self.cursor.col = if col == line.len() && !past {
            before(line, col)
        } else {
            col
        };
        self.want_cursor = true;
    }

    pub(crate) fn at(&self, p: Pos) -> char {
        char_at(self.line(p.line), p.col)
    }

    pub(crate) fn at_line_end(&self) -> bool {
        self.cursor.col >= self.line(self.cursor.line).len()
    }

    fn line_is_empty(&self, line: usize) -> bool {
        self.line(line).is_empty()
    }

    /// The next place, where the end of a line is one too.
    pub(crate) fn step(&self, p: &mut Pos) -> Step {
        let line = self.line(p.line);
        if p.col < line.len() {
            p.col += len_at(line, p.col);
            return if p.col < line.len() {
                Step::Inside
            } else {
                Step::LineEnd
            };
        }
        if p.line == self.last() {
            return Step::Stop;
        }
        *p = Pos {
            line: p.line + 1,
            col: 0,
        };
        Step::NextLine
    }

    /// The next character. The end of a line counts only if the line is empty.
    pub(crate) fn step_char(&self, p: &mut Pos) -> Step {
        match self.step(p) {
            Step::Inside => Step::Inside,
            Step::Stop => Step::Stop,
            other if p.col > 0 => {
                let next = self.step(p);
                if next == Step::Stop { next } else { other }
            }
            other => other,
        }
    }

    pub(crate) fn step_back(&self, p: &mut Pos) -> Step {
        if p.col > 0 {
            p.col = before(self.line(p.line), p.col);
            return Step::Inside;
        }
        if p.line == 1 {
            return Step::Stop;
        }
        *p = Pos {
            line: p.line - 1,
            col: self.line(p.line - 1).len(),
        };
        Step::NextLine
    }

    pub(crate) fn step_char_back(&self, p: &mut Pos) -> bool {
        match self.step_back(p) {
            Step::Stop => false,
            Step::NextLine if p.col > 0 => self.step_back(p) != Step::Stop,
            _ => true,
        }
    }

    /// Remembers the cursor for ''.
    pub(crate) fn set_jump(&mut self) {
        self.marks.old_jump = self.marks.jump;
        self.marks.jump = self.cursor;
        if self.jumps.len() == JUMPS {
            self.jumps.remove(0);
        }
        self.jumps.push(self.cursor);
        self.jump_at = self.jumps.len();
    }

    /// CTRL-O and CTRL-I. Of the jumps on one line only the latest counts.
    pub(crate) fn go_through_jumps(&mut self, by: isize) -> Option<()> {
        let at_end = |e: &Self| e.jump_at == e.jumps.len();
        let was_at_end = at_end(self);
        self.thin_jumps();
        // A jump to the line of the cursor would go nowhere.
        if was_at_end
            && self
                .jumps
                .last()
                .is_some_and(|p| p.line == self.cursor.line)
        {
            self.jumps.pop();
            self.jump_at -= 1;
        }
        let to = self.jump_at.checked_add_signed(by)?;
        if to >= self.jumps.len() {
            return None;
        }
        if was_at_end {
            self.set_jump();
            self.jump_at -= 1;
        }
        self.jump_at = self.jump_at.checked_add_signed(by)?;
        self.cursor = *self.jumps.get(self.jump_at)?;
        self.cursor.line = self.cursor.line.min(self.last());
        self.check_cursor();
        self.want_cursor = true;
        Some(())
    }

    fn thin_jumps(&mut self) {
        let was_at_end = self.jump_at == self.jumps.len();
        let old = std::mem::take(&mut self.jumps);
        for (i, p) in old.iter().enumerate() {
            if i == self.jump_at {
                self.jump_at = self.jumps.len();
            }
            if !old[i + 1..].iter().any(|later| later.line == p.line) {
                self.jumps.push(*p);
            }
        }
        if was_at_end {
            self.jump_at = self.jumps.len();
        }
    }

    /// A jump that went nowhere leaves '' as it was.
    pub(crate) fn check_jump(&mut self) {
        let m = &mut self.marks;
        if m.old_jump.line != 0 && (m.jump == self.cursor || m.jump.line == 0) {
            m.jump = m.old_jump;
        }
        m.old_jump = Pos::default();
    }

    // --- the table of motions ---

    /// Moves the cursor if the command is a motion. None if it fails, or if it is no motion.
    pub(crate) fn motion(&mut self, c: &Command, repeating: bool) -> Option<Moved> {
        let n = c.count.max(1);
        let operator = c.operator.is_some();
        if let Some(which @ ('i' | 'a')) = c.prefix {
            let moved = self.object(c.key, which == 'a', n)?;
            self.last_shape = moved.shape;
            if moved.shape != Shape::Lines {
                self.last_inclusive = moved.inclusive;
            }
            return Some(moved);
        }
        let key = match c.key {
            Key::Char(k) => k,
            Key::Left => 'h',
            Key::Right => 'l',
            Key::Up | Key::Ctrl('p') => 'k',
            Key::Down | Key::Ctrl('n') | Key::NewLine => 'j',
            Key::Backspace | Key::Ctrl('h') => return self.left(n, operator, c.operator, true),
            Key::Enter => '+',
            Key::End => '$',
            Key::ShiftLeft => 'b',
            Key::CtrlLeft => 'B',
            Key::ShiftRight => 'w',
            Key::CtrlRight => 'W',
            Key::Home => {
                self.cursor.col = 0;
                self.want = 0;
                self.want_cursor = false;
                return Some(CHARS);
            }
            Key::CtrlHome => return self.go_to_line(if c.count > 0 { c.count } else { 1 }),
            Key::CtrlEnd => {
                self.go_to_line(if c.count > 0 { c.count } else { self.last() });
                self.want = MAX;
                self.want_cursor = false;
                self.go_to_wanted_column();
                return Some(ONTO);
            }
            _ => return None,
        };
        let moved = match (c.prefix, key) {
            (None, 'h') => self.left(n, operator, c.operator, false),
            (None, 'l') => self.right(n, operator, false),
            (None, ' ') => self.right(n, operator, true),
            (None, 'j') => self.down(n).then_some(LINES),
            (None, 'k') => self.up(n).then_some(LINES),
            (None, '+') => self.down(n).then(|| self.go_to_text(false)).map(|_| LINES),
            (None, '-') => self.up(n).then(|| self.go_to_text(false)).map(|_| LINES),
            (None, '_') => self.lines_down(c),
            (None, '0') => {
                self.forget_line_end();
                self.cursor.col = 0;
                self.want_cursor = true;
                Some(CHARS)
            }
            (None, '^') => {
                self.forget_line_end();
                self.go_to_text(false);
                Some(CHARS)
            }
            (None, '$') => {
                self.want = MAX;
                self.want_cursor = false;
                self.down(n - 1).then_some(ONTO)
            }
            (Some('g'), '_') => {
                self.want = MAX;
                self.want_cursor = false;
                if !self.down(n - 1) {
                    return None;
                }
                let line = self.line(self.cursor.line);
                let end = line.trim_end_matches(is_blank).len();
                self.cursor.col = before(line, end);
                self.want_cursor = true;
                Some(ONTO)
            }
            (None, '|') => {
                self.want = n - 1;
                self.want_cursor = false;
                self.cursor.col = 0;
                self.go_to_wanted_column();
                self.seen_column = None;
                Some(CHARS)
            }
            (Some('g'), 'M') => {
                let (_, all) = columns(self.line(self.cursor.line), MAX);
                self.go_to_column(if c.count > 0 && c.count <= 100 {
                    all * c.count / 100
                } else {
                    all / 2
                });
                (self.want_cursor, self.seen_column) = (true, None);
                Some(CHARS)
            }
            (Some('g'), 'o') => {
                self.go_to_byte(c.count);
                Some(Moved {
                    shape: self.last_shape,
                    ..CHARS
                })
            }
            (Some('g'), 'g') => self.go_to_line(n),
            (None, 'G') => self.go_to_line(if c.count > 0 { c.count } else { self.last() }),
            (None, '%') if c.count > 100 => None,
            (None, '%') if c.count > 0 => self.go_to_line((self.last() * c.count).div_ceil(100)),
            (None, '%') => {
                let (to, lines) = self.matching()?;
                self.jump_to(to);
                Some(Moved {
                    shape: if lines { Shape::Lines } else { Shape::Chars },
                    big: true,
                    ..ONTO
                })
            }
            (None, 'w' | 'W' | 'e' | 'E') => self.word(c, key, n),
            (None, 'b' | 'B') => {
                self.want_cursor = true;
                self.word_back(n, key == 'B', false).then_some(CHARS)
            }
            (Some('g'), 'e' | 'E') => {
                self.want_cursor = true;
                self.word_end_back(n, key == 'E', false).then_some(ONTO)
            }
            (None, '{' | '}') => {
                self.want_cursor = true;
                let inclusive = self.paragraph(key == '}', n)?;
                Some(Moved { inclusive, ..BIG })
            }
            (None, '(' | ')') => {
                self.want_cursor = true;
                let to = self.sentence(key == ')', n)?;
                self.set_jump();
                self.cursor = to;
                let inclusive = self.leave_line_end();
                Some(Moved { inclusive, ..BIG })
            }
            (Some('['), '(' | '{') | (Some(']'), ')' | '}') => {
                let mut to = None;
                for _ in 0..n {
                    match self.enclosing(to.unwrap_or(self.cursor), key) {
                        Some(p) => to = Some(p),
                        None => break,
                    }
                }
                self.jump_to(to?);
                Some(CHARS)
            }
            (None, 'f' | 'F' | 't' | 'T' | ';' | ',') => self.find_char(c, key, n, repeating),
            (None | Some('g'), '\'' | '`') => {
                self.go_to_mark(c.arg, key == '\'', c.prefix.is_none())
            }
            (Some('[' | ']'), '\'' | '`') => self.next_mark(n, c.prefix == Some(']'), key == '\''),
            (None, '/' | '?' | 'n' | 'N') => self.search_motion(key, n),
            (None | Some('g'), '*' | '#') => self.search_word(key, c.prefix.is_some(), n),
            (None, ':') => {
                let line = std::mem::take(&mut self.line);
                self.run_line(&line).map(|_| CHARS)
            }
            _ => return None,
        };
        if let Some(m) = moved.filter(|m| m.shape != Shape::Lines) {
            self.last_inclusive = m.inclusive;
        }
        // These say it before they know whether they get anywhere.
        match key {
            'f' | 't' | '%' => self.last_inclusive = true,
            'F' | 'T' => self.last_inclusive = false,
            _ => {}
        }
        self.last_shape = moved.map_or(
            match key {
                'j' | 'k' | '+' | '-' | '_' => Shape::Lines,
                _ => Shape::Chars,
            },
            |m| m.shape,
        );
        moved
    }

    fn jump_to(&mut self, to: Pos) {
        self.set_jump();
        self.cursor = to;
        self.want_cursor = true;
    }

    // --- lines and columns ---

    pub(crate) fn down(&mut self, n: usize) -> bool {
        if n > 0 && self.cursor.line == self.last() {
            return false;
        }
        self.cursor.line = (self.cursor.line + n).min(self.last());
        self.go_to_wanted_column();
        true
    }

    pub(crate) fn up(&mut self, n: usize) -> bool {
        if n > 0 && self.cursor.line == 1 {
            return false;
        }
        self.cursor.line = self.cursor.line.saturating_sub(n).max(1);
        self.go_to_wanted_column();
        true
    }

    /// The lines that dd, cc and _ take.
    pub(crate) fn lines_down(&mut self, c: &Command) -> Option<Moved> {
        if !self.down(c.count.max(1) - 1) {
            return None;
        }
        let keeps_column = match c.operator {
            Some('d') => !matches!(c.force, Some('v' | '\x16')),
            Some('<' | '>') => true,
            _ => false,
        };
        if !keeps_column && c.operator != Some('y') {
            self.go_to_text(false);
        }
        Some(LINES)
    }

    fn go_to_line(&mut self, line: usize) -> Option<Moved> {
        self.set_jump();
        self.cursor.line = line.clamp(1, self.last());
        self.go_to_wanted_column();
        Some(LINES)
    }

    fn go_to_byte(&mut self, n: usize) {
        self.set_jump();
        let mut left = n.max(1) - 1;
        for line in 1..=self.last() {
            let len = self.line(line).len();
            if left <= len {
                self.cursor = Pos { line, col: left };
                self.want_cursor = true;
                return self.check_cursor();
            }
            left -= len + 1;
        }
        self.cursor.line = self.last();
        self.want = MAX;
        self.want_cursor = false;
        self.go_to_wanted_column();
    }

    /// wraps is for the keys that go on in the line before.
    fn left(&mut self, n: usize, operator: bool, op: Option<char>, wraps: bool) -> Option<Moved> {
        let mut moved = CHARS;
        for i in 0..n {
            if self.cursor.col > 0 {
                self.cursor.col = before(self.line(self.cursor.line), self.cursor.col);
            } else if wraps && self.cursor.line > 1 {
                self.cursor.line -= 1;
                self.go_to_column(MAX);
                // A delete takes the line end, so it starts behind the last character.
                if matches!(op, Some('d' | 'c')) && !self.line_is_empty(self.cursor.line) {
                    self.cursor.col = self.line(self.cursor.line).len();
                    moved.fixed_end = true;
                }
            } else if i == 0 && !operator {
                return None;
            } else {
                break;
            }
            self.want_cursor = true;
        }
        Some(moved)
    }

    fn right(&mut self, n: usize, operator: bool, wraps: bool) -> Option<Moved> {
        let mut inclusive = false;
        for i in 0..n {
            let line = self.line(self.cursor.line);
            let next = self.cursor.col + len_at(line, self.cursor.col);
            if next < line.len()
                || (self.visual.is_some() && next <= line.len() && next > self.cursor.col)
            {
                self.cursor.col = next;
            } else if wraps && self.cursor.line < self.last() {
                // With an operator the end of the line is one more place to stop.
                if operator && !inclusive && !line.is_empty() {
                    inclusive = true;
                    continue;
                }
                self.cursor = Pos {
                    line: self.cursor.line + 1,
                    col: 0,
                };
                inclusive = false;
            } else if operator {
                inclusive = !line.is_empty();
                break;
            } else if i == 0 {
                return None;
            } else {
                break;
            }
            self.want_cursor = true;
        }
        Some(Moved { inclusive, ..CHARS })
    }

    /// Steps back from the end of a line. Says whether it did, since an operator then takes that character.
    fn leave_line_end(&mut self) -> bool {
        let line = self.line(self.cursor.line);
        if self.visual.is_some() || self.cursor.col == 0 || self.cursor.col < line.len() {
            return false;
        }
        self.cursor.col = before(line, line.len());
        true
    }

    // --- words ---

    pub(crate) fn class_at(&self, p: Pos, big: bool) -> u32 {
        let class = class(self.at(p));
        if big { class.min(1) } else { class }
    }

    fn word(&mut self, c: &Command, key: char, n: usize) -> Option<Moved> {
        let big = key.is_ascii_uppercase();
        let start = self.cursor;
        let mut to_end = matches!(key, 'e' | 'E');
        let mut inclusive = to_end;
        let mut stay = false;
        // cw on a word changes the word and not the blanks behind it, and one character if it stands on the last.
        if !to_end && c.operator == Some('c') && !self.at_line_end() && !is_blank(self.at(start)) {
            (to_end, inclusive, stay) = (true, true, true);
        }
        self.want_cursor = true;
        let ok = if to_end {
            self.word_end(n, big, stay, false)
        } else {
            self.word_forward(n, big, c.operator.is_some())
        };
        if start < self.cursor {
            inclusive |= self.leave_line_end();
        }
        (ok || c.operator.is_some()).then_some(Moved { inclusive, ..CHARS })
    }

    /// in_line keeps the last word of an operator from reaching into the next line.
    pub(crate) fn word_forward(&mut self, n: usize, big: bool, in_line: bool) -> bool {
        let mut p = self.cursor;
        let mut ok = true;
        'words: for left in (0..n).rev() {
            let class = self.class_at(p, big);
            let last_line = p.line == self.last();
            let ends = |s: Step| matches!(s, Step::LineEnd | Step::NextLine);
            let mut step = self.step(&mut p);
            if step == Step::Stop || (ends(step) && last_line) {
                ok = false;
                break;
            }
            if ends(step) && in_line && left == 0 {
                break;
            }
            while class != 0 && self.class_at(p, big) == class {
                step = self.step(&mut p);
                if step == Step::Stop || (ends(step) && in_line && left == 0) {
                    break 'words;
                }
            }
            while self.class_at(p, big) == 0 {
                if p.col == 0 && self.line_is_empty(p.line) {
                    break;
                }
                step = self.step(&mut p);
                if step == Step::Stop || (ends(step) && (last_line || in_line && left == 0)) {
                    break 'words;
                }
            }
        }
        self.cursor = p;
        ok
    }

    pub(crate) fn word_back(&mut self, n: usize, big: bool, mut stay: bool) -> bool {
        let mut p = self.cursor;
        let ok = 'words: {
            for _ in 0..n {
                let class = self.class_at(p, big);
                if self.step_back(&mut p) == Step::Stop {
                    break 'words false;
                }
                let mut on_empty_line = false;
                if !stay || class == self.class_at(p, big) || class == 0 {
                    while self.class_at(p, big) == 0 {
                        if p.col == 0 && self.line_is_empty(p.line) {
                            on_empty_line = true;
                            break;
                        }
                        if self.step_back(&mut p) == Step::Stop {
                            break 'words true;
                        }
                    }
                    if !on_empty_line {
                        let class = self.class_at(p, big);
                        while self.class_at(p, big) == class {
                            if self.step_back(&mut p) == Step::Stop {
                                break 'words true;
                            }
                        }
                    }
                }
                if !on_empty_line {
                    self.step(&mut p);
                }
                stay = false;
            }
            true
        };
        self.cursor = p;
        ok
    }

    /// stay lets the first word end where the cursor is, and stop_empty lets an empty line end one.
    pub(crate) fn word_end(
        &mut self,
        n: usize,
        big: bool,
        mut stay: bool,
        stop_empty: bool,
    ) -> bool {
        let mut p = self.cursor;
        let ok = 'words: {
            'word: for _ in 0..n {
                let class = self.class_at(p, big);
                if self.step(&mut p) == Step::Stop {
                    break 'words false;
                }
                if class == 0 || !stay || self.class_at(p, big) == class {
                    while self.class_at(p, big) == 0 {
                        if stop_empty && self.line_is_empty(p.line) {
                            stay = false;
                            continue 'word;
                        }
                        if self.step(&mut p) == Step::Stop {
                            break 'words false;
                        }
                    }
                    let class = self.class_at(p, big);
                    while self.class_at(p, big) == class {
                        if self.step(&mut p) == Step::Stop {
                            break 'words false;
                        }
                    }
                }
                self.step_back(&mut p);
                stay = false;
            }
            true
        };
        self.cursor = p;
        ok
    }

    /// in_line stops at the end of the line before.
    pub(crate) fn word_end_back(&mut self, n: usize, big: bool, in_line: bool) -> bool {
        let mut p = self.cursor;
        let ends = |s: Step| s == Step::Stop || in_line && s == Step::NextLine;
        let ok = 'words: {
            for _ in 0..n {
                let class = self.class_at(p, big);
                let step = self.step_back(&mut p);
                if ends(step) {
                    break 'words step != Step::Stop;
                }
                while class != 0 && self.class_at(p, big) == class {
                    if ends(self.step_back(&mut p)) {
                        break 'words true;
                    }
                }
                while self.class_at(p, big) == 0 {
                    if p.col == 0 && self.line_is_empty(p.line) {
                        break;
                    }
                    if ends(self.step_back(&mut p)) {
                        break 'words true;
                    }
                }
            }
            true
        };
        self.cursor = p;
        ok
    }

    // --- paragraphs and sentences ---

    /// An empty line, or one that starts a paragraph or a section for nroff.
    pub(crate) fn starts_paragraph(&self, line: usize) -> bool {
        const MACROS: &str = "SHNHH HUnhshIPLPPPQPP TPHPLIPpLpItpplpipbp";
        let line = self.line(line);
        let Some(first) = line.chars().next() else {
            return true;
        };
        if first != '.' {
            return first == '\x0c';
        }
        let mut two = line[1..].chars().chain([' ', ' ']);
        let name = [two.next().unwrap_or(' '), two.next().unwrap_or(' ')];
        MACROS
            .as_bytes()
            .chunks(2)
            .any(|m| m[0] as char == name[0] && m[1] as char == name[1])
    }

    /// None if there are not that many. Else whether an operator takes the last character.
    pub(crate) fn paragraph(&mut self, forward: bool, n: usize) -> Option<bool> {
        let mut line = self.cursor.line;
        for left in (0..n).rev() {
            let mut seen_text = false;
            let mut first = true;
            loop {
                seen_text |= !self.line_is_empty(line);
                if !first && seen_text && self.starts_paragraph(line) {
                    break;
                }
                first = false;
                let next = if forward { line + 1 } else { line - 1 };
                if next < 1 || next > self.last() {
                    if left > 0 {
                        return None;
                    }
                    break;
                }
                line = next;
            }
        }
        self.set_jump();
        self.cursor = Pos { line, col: 0 };
        if forward && line == self.last() && !self.line_is_empty(line) {
            self.cursor.col = before(self.line(line), self.line(line).len());
            return Some(true);
        }
        Some(false)
    }

    pub(crate) fn sentence(&self, forward: bool, n: usize) -> Option<Pos> {
        let closing = |c: char| matches!(c, ')' | ']' | '"' | '\'');
        let ending = |c: char| matches!(c, '.' | '!' | '?');
        let go = |p: &mut Pos| {
            if forward {
                self.step_char(p) != Step::Stop
            } else {
                self.step_char_back(p)
            }
        };
        let at_end = |p: Pos| p.col >= self.line(p.line).len();
        let mut p = self.cursor;
        // Back from some places leads to the same one for ever, and no text has more sentences than bytes.
        let mut left = n.min(self.lines.iter().map(|l| l.len() + 1).sum());
        while left > 0 {
            left -= 1;
            let from = p;
            let mut at_text = false; // the place is found, only blanks are left to skip
            let mut stop = false;
            if at_end(p) {
                while at_end(p) && go(&mut p) {}
                at_text = forward;
            } else if forward && p.col == 0 && self.starts_paragraph(p.line) {
                if p.line == self.last() {
                    return None;
                }
                p.line += 1;
                at_text = true;
            } else if !forward {
                self.step_char_back(&mut p);
            }
            if !at_text {
                // Back over blanks and the end of a sentence, to be inside one.
                let mut seen_end = false;
                loop {
                    let c = self.at(p);
                    if !(is_blank(c) || ending(c) || closing(c)) {
                        break;
                    }
                    let mut q = p;
                    if !self.step_char_back(&mut q)
                        || (self.line_is_empty(q.line) && forward)
                        || seen_end
                    {
                        break;
                    }
                    seen_end = ending(c);
                    let before = self.at(q);
                    if closing(c) && !(ending(before) || closing(before)) {
                        break;
                    }
                    self.step_char_back(&mut p);
                }
                let first_line = p.line;
                loop {
                    let c = self.at(p);
                    if at_end(p) || (p.col == 0 && self.starts_paragraph(p.line)) {
                        if !forward && p.line != first_line {
                            p.line += 1;
                        }
                        break;
                    }
                    if ending(c) {
                        let mut q = p;
                        let mut ended = false;
                        loop {
                            if self.step(&mut q) == Step::Stop {
                                ended = true;
                                break;
                            }
                            if !closing(self.at(q)) {
                                break;
                            }
                        }
                        if ended || at_end(q) || is_blank(self.at(q)) {
                            p = q;
                            if at_end(p) {
                                self.step(&mut p);
                            }
                            break;
                        }
                    }
                    if !go(&mut p) {
                        if left > 0 {
                            return None;
                        }
                        stop = true;
                        break;
                    }
                }
            }
            while !stop && is_blank(self.at(p)) && self.step_char(&mut p) != Step::Stop {}
            // It did not move, as on a line that starts with a quote, so it tries again from the next character.
            if p == from {
                if go(&mut p) {
                    left += 1;
                } else if left > 0 {
                    return None;
                }
            }
        }
        Some(p)
    }

    // --- brackets ---

    /// Where % goes, and whether it takes whole lines.
    fn matching(&self) -> Option<(Pos, bool)> {
        let mut p = self.cursor;
        let line = self.line(p.line);
        let bytes = line.as_bytes();
        let byte = |i: usize| bytes.get(i).copied().unwrap_or(0);
        let words = ["if", "endif", "el"];
        let directive = line
            .trim_start_matches(is_blank)
            .strip_prefix('#')
            .map(|d| d.trim_start_matches(is_blank));
        if directive
            .is_some_and(|d| p.col <= indent_len(line) && words.iter().any(|w| d.starts_with(w)))
        {
            return self.matching_directive(p.line).map(|p| (p, true));
        }
        // On a comment mark % goes to the other one.
        let left = p.col.wrapping_sub(1);
        match byte(p.col) {
            b'/' if directive.is_none() && byte(p.col + 1) == b'*' => {
                return self
                    .comment_end(Pos {
                        col: p.col + 1,
                        ..p
                    })
                    .map(|p| (p, false));
            }
            b'/' if directive.is_none() && byte(left) == b'*' => {
                return self
                    .comment_start(Pos { col: left, ..p })
                    .map(|p| (p, false));
            }
            b'*' if directive.is_none() && byte(p.col + 1) == b'/' => {
                return self.comment_start(p).map(|p| (p, false));
            }
            b'*' if directive.is_none() && byte(left) == b'/' => {
                return self.comment_end(p).map(|p| (p, false));
            }
            _ => {}
        }
        if self.at_line_end() && p.col > 0 {
            p.col = before(line, p.col);
        }
        match line[p.col..].find(['(', ')', '[', ']', '{', '}']) {
            Some(n) => p.col += n,
            None if directive.is_some() => {
                return self.matching_directive(p.line).map(|p| (p, true));
            }
            None => return None,
        }
        let escaped = escaped(line, p.col);
        let here = char_at(line, p.col);
        self.find_bracket(p, here, partner(here), "([{".contains(here), escaped, true)
            .map(|p| (p, false))
    }

    /// The bracket that is open at a place, or its end for ) and }.
    fn enclosing(&self, from: Pos, bracket: char) -> Option<Pos> {
        self.find_bracket(
            from,
            partner(bracket),
            bracket,
            ")}".contains(bracket),
            false,
            true,
        )
    }

    /// Looks for a bracket that is not matched by one of the same kind on the way. What is in quotes does not count if the line has an even
    /// number of them, unless with_quotes is false.
    pub(crate) fn find_bracket(
        &self,
        from: Pos,
        same: char,
        wanted: char,
        forward: bool,
        escaped_too: bool,
        with_quotes: bool,
    ) -> Option<Pos> {
        let mut p = from;
        let mut depth = 0;
        let mut quotes: Option<bool> = None; // whether quotes count in this line
        let mut in_quotes = false;
        let mut started_in_quotes: Option<bool> = None;
        loop {
            let mut line = self.line(p.line);
            if forward && p.col >= line.len() {
                if p.line == self.last() {
                    return None;
                }
                p = Pos {
                    line: p.line + 1,
                    col: 0,
                };
                (line, quotes) = (self.line(p.line), None);
            } else if forward {
                p.col += len_at(line, p.col);
            } else if p.col == 0 {
                if p.line == 1 {
                    return None;
                }
                line = self.line(p.line - 1);
                p = Pos {
                    line: p.line - 1,
                    col: line.len(),
                };
                quotes = None;
            } else {
                p.col = before(line, p.col);
            }
            let bytes = line.as_bytes();
            let use_quotes = *quotes.get_or_insert_with(|| {
                let (mut count, mut before_here, mut i) = (0, 0, 0);
                while i < bytes.len() {
                    if i == p.col + usize::from(!forward) {
                        before_here = count;
                    }
                    if bytes[i] == b'"'
                        && !(i > 0 && bytes[i - 1] == b'\'' && bytes.get(i + 1) == Some(&b'\''))
                    {
                        count += 1;
                    }
                    i += if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        2
                    } else {
                        1
                    };
                }
                let mut even = count % 2 == 0;
                if !even {
                    in_quotes = false;
                    if bytes.last() == Some(&b'\\') {
                        even = true;
                        if started_in_quotes.is_none() {
                            in_quotes = true;
                            started_in_quotes = Some(true);
                        } else if !forward {
                            in_quotes = true;
                        }
                    }
                    if p.line > 1 && self.line(p.line - 1).ends_with('\\') {
                        even = true;
                        if started_in_quotes.is_none() {
                            in_quotes = before_here % 2 == 0;
                            if in_quotes {
                                started_in_quotes = Some(true);
                            }
                        } else if forward {
                            in_quotes = true;
                        }
                    }
                }
                even
            });
            let started = *started_in_quotes.get_or_insert(false);
            let byte = |i: usize| bytes.get(i).copied().unwrap_or(0);
            match char_at(line, p.col) {
                '"' | '\'' if !with_quotes => {}
                _ if p.col >= line.len() && !line.ends_with('\\') => {
                    in_quotes = false;
                    started_in_quotes = Some(false);
                }
                '"' if use_quotes && !escaped(line, p.col) => {
                    in_quotes = !in_quotes;
                    started_in_quotes = Some(false);
                }
                // A character in single quotes is skipped, but not the quote of jon's.
                '\'' if !forward && p.col > 1 && byte(p.col - 2) == b'\'' => p.col -= 2,
                '\'' if !forward
                    && p.col > 2
                    && byte(p.col - 2) == b'\\'
                    && byte(p.col - 3) == b'\'' =>
                {
                    p.col -= 3
                }
                '\'' if forward
                    && byte(p.col + 1) == b'\\'
                    && byte(p.col + 2) != 0
                    && byte(p.col + 3) == b'\'' =>
                {
                    p.col += 3
                }
                '\'' if forward && byte(p.col + 1) != 0 && byte(p.col + 2) == b'\'' => p.col += 2,
                c if (c == same || c == wanted)
                    && (!with_quotes || !in_quotes || started)
                    && escaped(line, p.col) == escaped_too =>
                {
                    if c == same {
                        depth += 1;
                    } else if depth == 0 {
                        return Some(p);
                    } else {
                        depth -= 1;
                    }
                }
                _ => {}
            }
        }
    }

    fn comment_end(&self, from: Pos) -> Option<Pos> {
        let rest = |line: usize| if line == from.line { from.col + 1 } else { 0 };
        (from.line..=self.last()).find_map(|line| {
            self.line(line)[rest(line)..].find("*/").map(|n| Pos {
                line,
                col: rest(line) + n + 1,
            })
        })
    }

    /// The first /* since the comment before, looking back from a place in the end mark.
    fn comment_start(&self, from: Pos) -> Option<Pos> {
        let mut found = None;
        for line in (1..=from.line).rev() {
            let text = self.line(line).as_bytes();
            let end = if line == from.line {
                from.col
            } else {
                text.len()
            };
            for i in (1..end).rev() {
                if text[i - 1] == b'/' && text[i] == b'*' && (i == 1 || text[i - 2] != b'*') {
                    found = Some(Pos { line, col: i - 1 });
                } else if text[i - 1] == b'*' && text[i] == b'/' {
                    return found.or_else(|| {
                        (i > 1 && text[i - 2] == b'/').then(|| Pos { line, col: i - 2 })
                    });
                }
            }
        }
        found
    }

    fn matching_directive(&self, from: usize) -> Option<Pos> {
        let word = |line: usize| {
            let rest = self
                .line(line)
                .trim_start_matches(is_blank)
                .strip_prefix('#')?
                .trim_start_matches(is_blank);
            ["if", "el", "endif"]
                .into_iter()
                .find(|w| rest.starts_with(w))
        };
        let forward = word(from)? != "endif";
        let lines: Box<dyn Iterator<Item = usize>> = if forward {
            Box::new(from + 1..=self.last())
        } else {
            Box::new((1..from).rev())
        };
        let (opens, closes) = if forward {
            ("if", "endif")
        } else {
            ("endif", "if")
        };
        let mut depth = 0;
        for line in lines {
            match word(line) {
                Some(w) if w == opens => depth += 1,
                Some("el") if forward && depth == 0 => {
                    return Some(Pos {
                        line,
                        col: indent_len(self.line(line)),
                    });
                }
                Some(w) if w == closes && depth == 0 => {
                    return Some(Pos {
                        line,
                        col: indent_len(self.line(line)),
                    });
                }
                Some(w) if w == closes => depth -= 1,
                _ => {}
            }
        }
        None
    }

    // --- one character in the line ---

    fn find_char(&mut self, c: &Command, key: char, n: usize, repeating: bool) -> Option<Moved> {
        let mut again = false;
        let find = if let Some(to) = c.arg {
            let find = Find {
                to,
                forward: matches!(key, 'f' | 't'),
                short: matches!(key, 't' | 'T'),
            };
            // What . repeats is not what ; repeats, but Neovim looks for the character of ; if that is a long one.
            match self.find {
                Some(last) if repeating && last.to.len_utf8() > 1 => Find {
                    to: last.to,
                    ..find
                },
                _ if repeating => find,
                _ => {
                    self.find = Some(find);
                    find
                }
            }
        } else {
            let last = self.find?;
            again = true;
            Find {
                forward: last.forward == (key == ';'),
                ..last
            }
        };
        let line = self.line(self.cursor.line);
        let mut col = self.cursor.col;
        // ; after t would find the same character again.
        let mut skip = again && find.short && n == 1;
        for _ in 0..n {
            loop {
                if find.forward {
                    col += len_at(line, col);
                    if col >= line.len() {
                        return None;
                    }
                } else if col == 0 {
                    return None;
                } else {
                    col = before(line, col);
                }
                if char_at(line, col) == find.to && !skip {
                    break;
                }
                skip = false;
            }
        }
        if find.short {
            col = if find.forward {
                before(line, col)
            } else {
                col + text::len_at(line, col)
            };
        }
        self.cursor.col = col;
        self.want_cursor = true;
        Some(Moved {
            inclusive: find.forward,
            ..CHARS
        })
    }
}

fn partner(bracket: char) -> char {
    match bracket {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        _ => '{',
    }
}

/// Whether an odd number of backslashes stands in front of a byte.
fn escaped(line: &str, col: usize) -> bool {
    line[..col]
        .bytes()
        .rev()
        .take_while(|b| *b == b'\\')
        .count()
        % 2
        == 1
}
