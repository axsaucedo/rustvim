//! Commands of normal mode: reading them from keys, running them, and running the last one again.

use crate::motion::{Moved, Shape};
use crate::operator::Span;
use crate::register::{Paste, is_register};
use crate::text::{MAX, Pos, before, char_at, head, is_blank, len_at};
use crate::undo::Area;
use crate::visual::Size;
use crate::{Editor, Key};

/// A whole command. dw, "a3dd, gg and fx all fit in here.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Command {
    pub register: Option<char>,
    /// 0 if none was given. 2d3w has 6.
    pub count: usize,
    /// d c y < >, ~ u U for the three that change case, = for all that do nothing, and on a selection also J, j for gJ, r, I and A
    pub operator: Option<char>,
    /// v, V or CTRL-V between an operator and its motion
    pub force: Option<char>,
    /// g z [ or ], or i or a for a text object
    pub prefix: Option<char>,
    pub key: Key,
    /// dd, yy and the like, or an operator on a selection: there is no motion.
    pub whole: bool,
    /// The character behind f, t, r and the like
    pub arg: Option<char>,
    /// The character was typed with CTRL-V.
    pub literal: bool,
}

impl Command {
    pub fn of(key: Key) -> Command {
        Command {
            register: None,
            count: 0,
            operator: None,
            force: None,
            prefix: None,
            key,
            whole: false,
            arg: None,
            literal: false,
        }
    }
}

/// What . does again: a command and the keys that were typed into the text after it.
#[derive(Clone, Debug)]
pub(crate) struct Repeat {
    pub command: Command,
    pub keys: Vec<Key>,
    /// The line behind / ? or : if the motion is one of these
    pub line: String,
    /// How much was selected, if it was a selection
    pub size: Option<Size>,
}

/// The last f, F, t or T.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Find {
    pub to: char,
    pub forward: bool,
    /// t and T stop one character before.
    pub short: bool,
}

/// What an unfinished command looks like from outside.
pub(crate) struct Waiting {
    /// The operator, or what forces its motion to be by character, line or block. r waits in a mode of its own as well.
    pub operator: Option<char>,
    /// Whether it is in the middle of a key sequence.
    pub blocks: bool,
}

enum Parsed {
    Waiting(Waiting),
    Wrong,
    Command(Command),
}

/// The character a key stands for in a text.
pub(crate) fn char_of(key: Key) -> Option<char> {
    Some(match key {
        Key::Char(c) => c,
        Key::Ctrl(c) if c.is_ascii() => (c as u8 & 31) as char,
        Key::Esc => '\x1b',
        Key::Enter => '\r',
        Key::Tab => '\t',
        Key::NewLine => '\n',
        _ => return None,
    })
}

/// Reads the character that CTRL-V stands for from the keys behind it: up to three digits, x with two, o with three, u with four or U with
/// eight, or any other key as it is. The number is how many keys it took. None if more have to come.
pub(crate) fn literal(keys: &[Key]) -> Option<(Result<char, Key>, usize)> {
    let (mut base, mut most, mut wide) = (10, 3, false);
    let (mut digits, mut value) = (0, 0u32);
    // A line end in a line is kept as a NUL.
    let char_from = |value| match char::from_u32(value) {
        Some('\n') => '\0',
        c => c.unwrap_or('\u{fffd}'),
    };
    for (i, key) in keys.iter().enumerate() {
        match key {
            // These may also come late or more than once, as in x4oo, where only x counts.
            Key::Char('x' | 'X') => (base, most) = (16, 2),
            Key::Char('o' | 'O') if base == 10 => base = 8,
            Key::Char('o' | 'O') => {}
            Key::Char(u @ ('u' | 'U')) if base != 16 || wide => {
                (base, most, wide) = (16, if *u == 'u' { 4 } else { 8 }, true);
            }
            Key::Char('u' | 'U') => wide = true,
            _ => match char_of(*key)
                .filter(|_| matches!(key, Key::Char(_)))
                .and_then(|c| c.to_digit(base))
            {
                Some(d) => {
                    digits += 1;
                    value = value.saturating_mul(base).saturating_add(d);
                    if !wide {
                        value = value.min(255);
                    }
                }
                None if digits == 0 => {
                    let c = char_of(*key).map(|c| char_from(c as u32));
                    return Some((c.ok_or(*key), i + 1));
                }
                None => return Some((Ok(char_from(value)), i)),
            },
        }
        if digits >= most {
            return Some((Ok(char_from(value)), i + 1));
        }
    }
    None
}

/// The count that keys start with, and how many keys it takes. <Del> takes back a digit.
fn read_count(keys: &[Key]) -> (usize, usize) {
    let mut count = 0;
    for (i, key) in keys.iter().enumerate() {
        count = match key {
            Key::Char(d @ '0'..='9') if *d != '0' || count > 0 => {
                (count * 10 + *d as usize - '0' as usize).min(99_999_999)
            }
            Key::Delete if count > 0 => count / 10,
            _ => return (count, i),
        };
    }
    (count, keys.len())
}

/// The operator that a key stands for behind what was typed of the command.
fn operator_of(c: &Command, k: char, selecting: bool) -> Option<char> {
    match (c.prefix, k) {
        (None, 'd' | 'c' | 'y' | '<' | '>') => Some(k),
        (None, 'x' | 'X' | 'D') if selecting => Some('d'),
        (None, 's' | 'S' | 'C' | 'R') if selecting => Some('c'),
        (None, 'Y') if selecting => Some('y'),
        (None, 'J' | 'I' | 'A') if selecting => Some(k),
        (Some('g'), 'J') if selecting => Some('j'),
        (None, '~' | 'u' | 'U') if selecting || c.operator == Some(k) => Some(k),
        (Some('g'), '~' | 'u' | 'U') => Some(k),
        (Some('z'), 'y') => Some('z'),
        // = gq gw and zf are not built. They still take the keys that belong to them, and then do nothing.
        (None, '=') | (Some('g'), 'q' | 'w') | (Some('z'), 'f') => Some('='),
        _ => None,
    }
}

/// names says whether q is followed by the name of a register, as it is when it starts to record.
fn parse(keys: &[Key], selecting: bool, names: bool) -> Parsed {
    let mut c = Command::of(Key::Esc);
    let mut at = 0;
    loop {
        let wait = |c: &Command, blocks| {
            Parsed::Waiting(Waiting {
                operator: c.force.or(c.operator),
                blocks,
            })
        };
        let (count, used) = read_count(&keys[at..]);
        at += used;
        let Some(&key) = keys.get(at) else {
            return wait(&c, used > 0);
        };
        at += 1;
        if count > 0 {
            c.count = (c.count.max(1) * count).min(99_999_999);
        }
        let Key::Char(k) = key else {
            if key == Key::Ctrl('v') && c.operator.is_some() {
                c.force = Some('\x16');
                continue;
            }
            if key == Key::Ctrl('w') && c.operator.is_none() {
                // Windows are not built. A count, a g and the key behind them still belong to it.
                at += read_count(&keys[at..]).1;
                at += (keys.get(at) == Some(&Key::Char('g'))) as usize;
                return match keys.get(at) {
                    None => wait(&c, true),
                    Some(_) => Parsed::Wrong,
                };
            }
            let short = if key == Key::Delete { Some('x') } else { None };
            c.key = key;
            if selecting && matches!(key, Key::Ctrl('a' | 'x')) {
                (c.operator, c.whole) = (Some('+'), true);
            }
            return match short {
                Some(k) if !selecting => shorthand(c, k),
                Some(_) => Parsed::Command(Command {
                    operator: Some('d'),
                    whole: true,
                    ..c
                }),
                None => Parsed::Command(c),
            };
        };
        c.key = key;
        if k == '"' {
            if c.operator.is_some() {
                return Parsed::Wrong;
            }
            let Some(name) = keys.get(at) else {
                return wait(&c, true);
            };
            at += 1;
            match name {
                Key::Char(name) if is_register(*name) => c.register = Some(*name),
                _ => return Parsed::Wrong,
            }
            continue;
        }
        let k = if "gz[]".contains(k) {
            let Some(next) = keys.get(at) else {
                return wait(&c, true);
            };
            at += 1;
            let Key::Char(next) = *next else {
                if k == 'g' && selecting && matches!(next, Key::Ctrl('a' | 'x')) {
                    (c.prefix, c.key) = (Some('g'), *next);
                    (c.operator, c.whole) = (Some('+'), true);
                    return Parsed::Command(c);
                }
                return Parsed::Wrong;
            };
            (c.prefix, c.key) = (Some(k), Key::Char(next));
            next
        } else {
            k
        };
        if matches!(k, 'i' | 'a') && c.prefix.is_none() && (selecting || c.operator.is_some()) {
            return match keys.get(at) {
                None => wait(&c, true),
                Some(kind) => {
                    (c.prefix, c.key) = (Some(k), *kind);
                    Parsed::Command(c)
                }
            };
        }
        if let Some(operator) = operator_of(&c, k, selecting) {
            let same = |o: char| if o == 'z' { 'y' } else { o };
            if selecting || c.operator.map(same) == Some(same(operator)) {
                (c.operator, c.prefix, c.whole) = (Some(operator), None, true);
                return Parsed::Command(c);
            } else if c.operator.is_some() {
                return Parsed::Wrong;
            }
            (c.operator, c.prefix) = (Some(operator), None);
            continue;
        }
        if c.operator.is_some() && c.prefix.is_none() && matches!(k, 'v' | 'V') {
            c.force = Some(k);
            continue;
        }
        let by_mark = matches!(k, '\'' | '`') && matches!(c.prefix, None | Some('g'));
        if by_mark
            || c.prefix.is_none() && matches!(k, 'f' | 'F' | 't' | 'T' | 'r' | 'm' | '@')
            || k == 'q' && names && c.operator.is_none()
        {
            // These take no operator, so they do not wait for their character then.
            if c.operator.is_some() && matches!(k, 'r' | 'm' | '@') {
                return Parsed::Wrong;
            }
            let Some(arg) = keys.get(at) else {
                return Parsed::Waiting(Waiting {
                    operator: c.force.or(c.operator).or((k == 'r').then_some(k)),
                    blocks: true,
                });
            };
            if k == 'r' && matches!(arg, Key::Ctrl('v' | 'q')) {
                let Some((value, _)) = literal(&keys[at + 1..]) else {
                    return wait(&c, true);
                };
                c.literal = true;
                c.arg = value.ok();
            } else {
                c.arg = char_of(*arg).filter(|_| *arg != Key::Esc);
            }
            if selecting && k == '@' {
                c.arg = char_of(*arg);
                return Parsed::Command(c);
            }
            if selecting && k == 'r' {
                (c.operator, c.whole) = (Some('r'), true);
            }
            return if c.arg.is_some() {
                Parsed::Command(c)
            } else {
                Parsed::Wrong
            };
        }
        return if c.prefix.is_none() && !selecting {
            shorthand(c, k)
        } else {
            Parsed::Command(c)
        };
    }
}

/// The keys that stand for an operator with a motion.
fn shorthand(mut c: Command, k: char) -> Parsed {
    let (operator, key) = match k {
        'x' => ('d', Key::Char('l')),
        'X' => ('d', Key::Char('h')),
        'D' => ('d', Key::Char('$')),
        'C' => ('c', Key::Char('$')),
        's' => ('c', Key::Char('l')),
        'S' => ('c', c.key),
        'Y' => ('y', Key::Char('$')),
        _ => return Parsed::Command(c),
    };
    if c.operator.is_some() {
        return Parsed::Wrong;
    }
    (c.operator, c.key, c.whole) = (Some(operator), key, k == 'S');
    Parsed::Command(c)
}

impl Editor {
    fn parse(&self) -> Parsed {
        let names = self.macros.recording.is_none() && !self.macros.runs;
        parse(&self.typed, self.visual.is_some(), names)
    }

    /// The command that is not finished, if there is one.
    pub(crate) fn unfinished(&self) -> Option<Waiting> {
        match self.parse() {
            Parsed::Waiting(w) if !self.typed.is_empty() => Some(w),
            _ => None,
        }
    }

    pub(crate) fn command_key(&mut self) {
        let command = match self.parse() {
            Parsed::Waiting(_) => return,
            Parsed::Wrong => None,
            Parsed::Command(c) => Some(c),
        };
        if self.typed.last() == Some(&Key::Ctrl('c')) && command.is_none_or(|c| !c.literal) {
            // It also ends the insert that CTRL-O left for one command.
            self.back = None;
        }
        self.typed.clear();
        self.settle_wanted_column();
        match command {
            Some(c) if c.prefix.is_none() && matches!(c.key, Key::Char('/' | '?' | ':')) => {
                return self.open_cmdline(c);
            }
            Some(c) => self.run(c, false),
            None => self.fail(),
        }
        self.operator_from = None;
        // One command after CTRL-O is over once the keys it put in are done.
        self.returns = self.back.is_some();
    }

    /// Runs a command. While repeating it does not change what ; does.
    pub(crate) fn run(&mut self, c: Command, repeating: bool) {
        if let Some((mode, start)) = self.visual {
            return self.run_visual(c, mode, start);
        }
        let after_mark = std::mem::take(&mut self.after_mark);
        if c.operator.is_some() {
            return self.operate(c, repeating, after_mark);
        }
        let n = c.count.max(1);
        match (c.prefix, c.key) {
            (None, Key::Esc | Key::Ctrl('c')) => {}
            (None, Key::Char('i' | 'I' | 'a' | 'A' | 'R') | Key::Insert)
            | (Some('g'), Key::Char('i' | 'I')) => self.start_insert(c),
            (None, Key::Char('o' | 'O')) => self.open_line_command(c),
            (None, Key::Char('r')) => self.replace(c),
            (None, Key::Char('~')) => self.toggle_case(c),
            (None, Key::Ctrl('a' | 'x')) => self.add_command(c),
            (None | Some('g'), Key::Char('J')) => self.join_command(c),
            (None | Some('g' | 'z'), Key::Char('p' | 'P'))
            | (Some('[' | ']'), Key::Char('p' | 'P')) => {
                self.remember(c);
                self.paste(c.register, n, paste_of(c));
            }
            (None, Key::Char('u')) => {
                self.want_cursor = true;
                self.undo(n);
            }
            (None, Key::Ctrl('r')) => {
                self.want_cursor = true;
                self.redo(n);
            }
            (None, Key::Char('U')) => {
                self.undo_line();
                self.want_cursor = true;
            }
            (None, Key::Ctrl('o') | Key::Tab) => {
                let by = if c.key == Key::Tab {
                    n as isize
                } else {
                    -(n as isize)
                };
                if self.go_through_jumps(by).is_none() {
                    self.fail();
                }
            }
            (None, Key::Char('.')) => self.repeat_last(c.count),
            (None, Key::Char('&')) => {
                let line = match c.count {
                    0 | 1 => "&&".to_string(),
                    n => format!(".,.+{}&&", n - 1),
                };
                self.run_line(&line);
            }
            (Some('g'), Key::Char('&')) => {
                self.substitute_everywhere();
            }
            (Some('g'), Key::Char('n' | 'N')) => {
                self.select_match(&c);
            }
            (None, Key::Char(mode @ ('v' | 'V'))) => self.start_visual(mode, c.count),
            (None, Key::Ctrl('v' | 'q')) => self.start_visual('\x16', c.count),
            (Some('g'), Key::Char('v')) => self.select_again(),
            (None, Key::Char('m')) => self.set_mark(c.arg),
            (None, Key::Char('q')) => self.record_macro(c.arg),
            (None, Key::Char('@')) => self.play(c.arg, n),
            (None, Key::Char('Q')) => self.play_recorded(n),
            _ => {
                if self.motion(&c, repeating).is_none() {
                    self.fail();
                }
            }
        }
    }

    pub(crate) fn remember(&mut self, command: Command) {
        self.remember_sized(command, None);
    }

    pub(crate) fn remember_sized(&mut self, command: Command, size: Option<Size>) {
        let repeat = Repeat {
            command,
            keys: Vec::new(),
            line: self.line.clone(),
            size,
        };
        self.old_repeat = self.repeat.replace(repeat);
    }

    fn repeat_last(&mut self, count: usize) {
        let old = self.back.is_some_and(|b| b.steady);
        if old && self.old_repeat.is_some() {
            std::mem::swap(&mut self.repeat, &mut self.old_repeat);
        } else if old {
            return self.fail();
        }
        let Some(mut last) = self.repeat.clone() else {
            return self.fail();
        };
        if count > 0 {
            last.command.count = count;
        }
        // "1p..." goes through the numbered registers.
        if let Some(c @ '1'..='8') = last.command.register {
            last.command.register = Some((c as u8 + 1) as char);
        }
        // r pushes the keys it needs itself.
        if last.command.key != Key::Char('r') {
            self.push_keys(&last.keys, 1);
        }
        self.line = last.line;
        match last.size {
            Some(size) => self.repeat_visual(last.command, size),
            None => self.run(last.command, true),
        }
        self.line.clear();
    }

    // --- operators ---

    fn operate(&mut self, c: Command, repeating: bool, after_mark: bool) {
        let Some(mut operator) = c.operator else {
            return;
        };
        if operator == '=' {
            return self.fail();
        }
        if c.prefix == Some('g') && matches!(c.key, Key::Char('n' | 'N')) {
            if self.select_match(&c)
                && let Some((mode, start)) = self.visual
            {
                self.run_visual(Command { count: 0, ..c }, mode, start);
                if operator != 'y' {
                    self.remember(c);
                }
            }
            return;
        }
        if operator == 'd' && c.prefix.is_none() && matches!(c.key, Key::Char('o' | 'p')) {
            // dp and do carry changes between two windows.
            return self.error("There is nothing to compare with");
        }
        if matches!(operator, 'y' | 'z') {
            self.trims = operator == 'z';
            operator = 'y';
        }
        let old_want = self.want;
        let from = self.operator_from.take().unwrap_or(self.cursor);
        let moved = if c.whole {
            let moved = self.lines_down(&c);
            self.last_shape = Shape::Lines;
            moved
        } else {
            self.motion(&c, repeating)
        };

        let Some(mut moved) = moved else {
            self.after_mark = c.key == Key::Char('`') && c.prefix.is_none();
            return self.fail();
        };
        moved.big |= after_mark;
        // A line after : may have changed the text around the place.
        let mut from = moved.start.unwrap_or(from);
        from.line = from.line.min(self.last());
        let text = self.line(from.line);
        from.col = head(text, from.col.min(text.len()));
        match c.force {
            Some('v') => {
                moved.inclusive = moved.shape != Shape::Lines && !moved.inclusive;
                moved.shape = Shape::Chars;
                self.last_inclusive = moved.inclusive;
            }
            Some('V') => moved.shape = Shape::Lines,
            Some(_) => {
                if moved.shape == Shape::Lines {
                    moved.inclusive = self.last_inclusive;
                }
                moved.shape = Shape::Block;
            }
            None => {}
        }
        if operator != 'y' {
            self.remember(c);
        }
        let (start, end) = (from.min(self.cursor), from.max(self.cursor));
        if c.force == Some('\x16') {
            self.marks.visual = Some(Area {
                mode: '\x16',
                start: from,
                end: self.cursor,
                want: self.want,
            });
        }
        self.cursor = start;
        let span = self.span(&c, operator, moved, start, end);
        self.apply(operator, c.register, span, 1);
        self.last_shape = span.shape;
        if span.shape == Shape::Lines && !span.adjusted && matches!(operator, 'd' | '<' | '>') {
            self.go_to_column(old_want);
        }
        self.want_cursor = true;
    }

    /// What an operator takes of the text that a motion went over. The cursor is at its start.
    fn span(&mut self, c: &Command, operator: char, moved: Moved, start: Pos, end: Pos) -> Span {
        let mut span = Span {
            start,
            end,
            shape: moved.shape,
            inclusive: moved.inclusive,
            big: moved.big,
            ..Span::default()
        };
        span.forced = c.force.is_some();
        let last = self.line(end.line);
        span.empty = span.shape != Shape::Lines
            && start == end
            && (!span.inclusive || (operator == 'y' && end.col >= last.len()));
        if span.shape == Shape::Block {
            self.square(&mut span, None);
            self.last_size = Some(Size {
                mode: '\x16',
                lines: span.lines(),
                columns: if span.to_line_end {
                    MAX
                } else {
                    span.right + 1 - span.left
                },
                count: c.count,
            });
        } else {
            // The mark at the end stands on the last byte of the last character.
            if span.inclusive && len_at(last, end.col) > 1 {
                span.end.col += len_at(last, end.col) - 1;
            }
            // d} from inside a line leaves the line end, and from its start it takes whole lines.
            if span.shape == Shape::Chars
                && !span.inclusive
                && !moved.fixed_end
                && end.col == 0
                && end.line > start.line
            {
                span.adjusted = true;
                span.end.line -= 1;
                if self.in_indent() {
                    span.shape = Shape::Lines;
                } else {
                    span.end.col = self.line(span.end.line).len();
                    if span.end.col > 0 {
                        span.end.col -= 1;
                        span.inclusive = true;
                    }
                }
            }
        }
        // A delete over lines that leaves a blank line takes that line too.
        if operator == 'd'
            && span.shape == Shape::Chars
            && span.lines() > 1
            && !span.forced
            && !span.empty
        {
            let rest = self.line(span.end.line).get(span.stop()..).unwrap_or("");
            if rest.chars().all(is_blank) && self.in_indent() {
                span.shape = Shape::Lines;
            }
        }
        span
    }

    /// gn and gN select a match.
    pub(crate) fn select_match(&mut self, c: &Command) -> bool {
        let found = self.next_match(c.key == Key::Char('n'), c.count.max(1));
        match found {
            Some((start, end)) => {
                self.visual = Some(('v', start));
                self.cursor = end;
            }
            None => self.fail(),
        }
        found.is_some()
    }

    /// Whether only blanks are in front of the cursor.
    pub(crate) fn in_indent(&self) -> bool {
        self.line(self.cursor.line)[..self.cursor.col]
            .chars()
            .all(is_blank)
    }

    /// The corners and the screen columns of a block between two places, or of one as wide as the last.
    pub(crate) fn square(&mut self, span: &mut Span, columns: Option<usize>) {
        let (first, last) = (self.block_edges(span.start), self.block_edges(span.end));
        span.left = first.0.min(last.0);
        span.right = first.1.max(last.1);
        if let Some(columns) = columns {
            span.left = first.0;
            span.right = (first.0 + columns - 1).min(MAX);
        }
        span.to_line_end = self.want == MAX;
        if span.to_line_end {
            let ends = (span.start.line..=span.end.line)
                .map(|l| crate::text::columns(self.tab, self.line(l), MAX).1);
            span.right = ends.max().unwrap_or(0);
        }
        self.edges = (span.left, span.right);
        span.end.col = self.find_column(span.end.line, span.right, true);
        span.start.col = self.find_column(span.start.line, span.left, true);
        self.cursor = span.start;
    }

    /// The first and the last screen column of the character at a place.
    pub(crate) fn block_edges(&self, p: Pos) -> (usize, usize) {
        let (first, after) = crate::text::columns(self.tab, self.line(p.line), p.col);
        (first, if after > first { after - 1 } else { first })
    }

    // --- commands that need no motion ---

    fn toggle_case(&mut self, c: Command) {
        let start = self.cursor;
        if self.line(start.line).is_empty() {
            return self.fail();
        }
        self.remember(c);
        self.save_cursor_line();
        let mut changed = false;
        for _ in 0..c.count.max(1) {
            let line = self.line(start.line);
            let col = self.cursor.col;
            let first = char_at(line, col).len_utf8();
            let rest = len_at(line, col) - first;
            let before = line.len();
            changed |= self.change_case(start.line, col, col + first, '~');
            let grown = self.line(start.line).len() + first - before;
            self.cursor.col += grown + rest;
            if self.at_line_end() {
                break;
            }
        }
        self.check_cursor();
        self.want_cursor = true;
        if changed {
            self.changed(start.line, start.col);
            self.marks.start = start;
            self.marks.end = Pos {
                col: self.cursor.col.saturating_sub(1),
                ..self.cursor
            };
        }
    }

    fn replace(&mut self, c: Command) {
        let Some(new) = c.arg else { return self.fail() };
        let n = c.count.max(1);
        let line = self.line(self.cursor.line);
        let mut end = self.cursor.col;
        for _ in 0..n {
            if end >= line.len() {
                return self.fail();
            }
            end += len_at(line, end);
        }
        // A tab may depend on the options, so it goes through replace mode.
        if new == '\t' && !c.literal {
            self.push_keys(&[Key::Tab, Key::Esc], 1);
            self.record_nothing();
            return self.start_insert(Command {
                key: Key::Char('R'),
                arg: None,
                ..c
            });
        }
        self.save_cursor_line();
        if new == '\x03' && !c.literal {
            return; // that is a step of undo all the same
        }
        if matches!(new, '\r' | '\n') && !c.literal {
            let at = self.cursor;
            self.splice(at, end - at.col, "");
            self.push_keys(&[Key::Enter, Key::Esc], 1);
            self.record_nothing();
            return self.start_insert(c);
        }
        self.remember(c);
        self.marks.start = self.cursor;
        let new_text = new.to_string();
        for _ in 0..n {
            // CTRL-E and CTRL-Y take the character below and above.
            let text = match new {
                '\x05' | '\x19' if !c.literal => match self.char_beside(new == '\x05') {
                    Some(c) => c.to_string(),
                    None => {
                        self.cursor.col += 1;
                        continue;
                    }
                },
                _ => new_text.clone(),
            };
            let bytes = len_at(self.line(self.cursor.line), self.cursor.col);
            self.splice(self.cursor, bytes, &text);
            self.cursor.col += text.len();
        }
        self.cursor.col = before(self.line(self.cursor.line), self.cursor.col);
        self.marks.end = self.cursor;
        self.want_cursor = true;
        let quote = (new < ' ').then_some(Key::Ctrl('v'));
        let keys: Vec<Key> = quote.into_iter().chain([Key::Char(new)]).collect();
        self.registers.set_inserted(&keys);
    }

    fn join_command(&mut self, c: Command) {
        let mut n = c.count.max(2);
        let there = self.last() - self.cursor.line + 1;
        if n > there {
            if n == 2 {
                return self.fail();
            }
            n = there;
        }
        self.remember(Command { count: n, ..c });
        self.join(n, c.prefix.is_none(), true, true);
    }

    // --- starting to type ---

    fn start_insert(&mut self, c: Command) {
        match (c.prefix, c.key) {
            (Some('g'), Key::Char('I')) => {
                self.cursor.col = 0;
            }
            (Some(_), _) => {
                if self.marks.insert.line != 0 {
                    self.cursor = self.marks.insert;
                    self.cursor.line = self.cursor.line.min(self.last());
                    self.cursor.col = head(self.line(self.cursor.line), self.cursor.col);
                }
                return self.enter_insert(Command {
                    prefix: None,
                    key: Key::Char('i'),
                    ..c
                });
            }
            (_, Key::Char('A')) => {
                self.cursor.col = self.line(self.cursor.line).len();
            }
            (_, Key::Char('I')) => {
                self.go_to_text(true);
                self.want_cursor = false;
            }
            (_, Key::Char('a')) => {
                self.cursor.col += len_at(self.line(self.cursor.line), self.cursor.col);
            }
            (_, Key::Insert) => {
                return self.enter_insert(Command {
                    key: Key::Char('i'),
                    ..c
                });
            }
            _ => {}
        }
        self.enter_insert(c);
    }

    fn open_line_command(&mut self, c: Command) {
        let below = c.key == Key::Char('o');
        let line = self.cursor.line;
        self.save(line - usize::from(!below), line + usize::from(below));
        self.open_line(below, None);
        self.enter_insert(c);
    }

    /// Goes back to typing after the one command that CTRL-O allows.
    pub(crate) fn resume_insert(&mut self) {
        if let Some(back) = self.back.take() {
            self.continue_insert(back);
        }
    }
}

pub(crate) fn paste_of(c: Command) -> Paste {
    let upper = c.key == Key::Char('P');
    Paste {
        before: if matches!(c.prefix, Some('[' | ']')) {
            c.prefix == Some('[') || upper
        } else {
            upper
        },
        cursor_after: c.prefix == Some('g'),
        fix_indent: matches!(c.prefix, Some('[' | ']')),
        no_padding: c.prefix == Some('z'),
        ..Paste::default()
    }
}
