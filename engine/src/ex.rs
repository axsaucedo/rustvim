//! Lines after a colon: ranges and the substitute command. Any other line is for the host.

use crate::pattern::{Match, Pattern};
use crate::search::{User, number, read_until};
use crate::text::{MAX, Pos, is_blank, len_at};
use crate::{Editor, HOST, fold_case};

/// What the last substitute did, for those that repeat it.
#[derive(Default)]
pub(crate) struct Substitute {
    /// The replacement as it was typed
    text: Option<String>,
    flags: Flags,
}

#[derive(Clone, Copy, Default)]
struct Flags {
    all: bool,
    /// No match is no error.
    quiet: bool,
    only_count: bool,
    ignore_case: bool,
}

/// The lines a command works on, and how many addresses said so.
struct Range {
    first: isize,
    last: isize,
    given: usize,
}

/// The length of the range in front of a command, without looking at the text.
fn range_len(line: &str) -> usize {
    let bytes = line.as_bytes();
    let mut at = 0;
    while let Some(b) = bytes.get(at) {
        match b {
            b'\'' => at += 1 + line[at + 1..].chars().next().map_or(0, char::len_utf8),
            b'\\' if matches!(bytes.get(at + 1), Some(b'/' | b'?' | b'&')) => at += 2,
            b'/' | b'?' => {
                let close = *b as char;
                at += 1 + read_until(&line[at + 1..], close).1;
                at += usize::from(at < bytes.len());
            }
            b' ' | b'\t' | b'0'..=b'9' | b'.' | b'$' | b'%' | b'-' | b'+' | b',' | b';' => at += 1,
            _ => break,
        }
    }
    at
}

/// What stands behind :s if a line is that command or repeats it, with the letter of the command: s & or ~.
fn substitute_of(line: &str) -> Option<(char, &str)> {
    let name = line.len()
        - line
            .trim_start_matches(|c: char| c.is_ascii_alphabetic())
            .len();
    match line.chars().next()? {
        c @ ('&' | '~') => Some((c, &line[1..])),
        's' if "substitute".starts_with(&line[..name]) => Some(('s', &line[name..])),
        // The flags may follow at once, but :sil and the like are other commands.
        's' => {
            let mut next = line[1..].chars();
            let (a, b) = (next.next()?, next.next().unwrap_or(' '));
            let flags = match a {
                'g' | 'I' => true,
                'i' => !matches!(b, 'm' | 'l' | 'g'),
                _ => false,
            };
            flags.then_some(('s', &line[1..]))
        }
        _ => None,
    }
}

impl Editor {
    /// Runs a line without its colon. None if it fails.
    pub(crate) fn run_line(&mut self, line: &str) -> Option<()> {
        let start = |s: &str| s.len() - s.trim_start_matches(|c| is_blank(c) || c == ':').len();
        let body = &line[start(line)..];
        let command = &body[range_len(body)..];
        let command = &command[start(command)..];
        let substitute = substitute_of(command);
        // Neovim shows the first match while a pattern is typed.
        if substitute.is_some_and(|(name, rest)| name == 's' && rest.starts_with('/')) {
            self.see_column();
        }
        if !command.is_empty() && substitute.is_none() {
            if !self.charge(HOST) {
                self.stop();
                return None;
            }
            self.host = Some(line.to_string());
            return Some(());
        }
        let (range, _) = self.range(body)?;
        let last = self.last() as isize;
        let Some((name, rest)) = substitute else {
            if range.given == 0 {
                return Some(());
            }
            if range.last < 0 {
                self.error("Invalid range");
                return None;
            }
            self.cursor.line = range.last.clamp(1, last) as usize;
            self.go_to_wanted_column();
            return Some(());
        };
        if range.first > range.last {
            self.error("Backwards range");
            return None;
        }
        if range.first < 0 || range.last > last {
            self.error("Invalid range");
            return None;
        }
        let lines = (range.first.max(1) as usize, range.last.max(1) as usize);
        self.substitute_command(name, rest, lines)
    }

    // --- ranges ---

    /// Reads a range and gives what is behind it.
    fn range<'a>(&mut self, mut text: &'a str) -> Option<(Range, &'a str)> {
        let mut range = Range {
            first: 0,
            last: self.cursor.line as isize,
            given: 0,
        };
        loop {
            range.first = range.last;
            range.last = self.cursor.line as isize;
            text = text.trim_start_matches(is_blank);
            let (line, rest) = self.address(text)?;
            text = rest;
            if let Some(line) = line {
                range.last = line;
            } else if let Some(rest) = text.strip_prefix('%') {
                text = rest;
                (range.first, range.last) = (1, self.last() as isize);
                range.given += 1;
            }
            range.given += 1;
            if let Some(rest) = text.strip_prefix(';') {
                // The next address counts from here.
                self.cursor.line = range.last.clamp(1, self.last() as isize) as usize;
                self.check_cursor();
                text = rest;
            } else if let Some(rest) = text.strip_prefix(',') {
                text = rest;
            } else {
                if range.given == 1 {
                    range.first = range.last;
                    range.given = usize::from(line.is_some());
                }
                return Some((range, text));
            }
        }
    }

    /// One address with what is added to it.
    fn address<'a>(&mut self, mut text: &'a str) -> Option<(Option<isize>, &'a str)> {
        let mut line: Option<isize> = None;
        let here = self.cursor.line as isize;
        loop {
            let c = text.chars().next().unwrap_or(' ');
            match c {
                '.' => (line, text) = (Some(here), &text[1..]),
                '$' => (line, text) = (Some(self.last() as isize), &text[1..]),
                '\'' => {
                    let name = text[1..].chars().next();
                    let marks = self.marks();
                    let Some((name, (at, _))) = marks.into_iter().find(|(n, _)| Some(*n) == name)
                    else {
                        self.error("Mark not set");
                        return None;
                    };
                    (line, text) = (Some(at as isize), &text[1 + name.len_utf8()..]);
                }
                '/' | '?' => {
                    let from = line.unwrap_or(here).max(0) as usize;
                    let (to, used) = self.search_for_range(&text[1..], c == '/', from)?;
                    (line, text) = (Some(to as isize), &text[1 + used..]);
                }
                '\\' => {
                    self.error("This address is not supported");
                    return None;
                }
                _ => {
                    if let Some((n, rest)) = number(text) {
                        (line, text) = (Some(n as isize), rest);
                    }
                }
            }
            loop {
                text = text.trim_start_matches(is_blank);
                let sign = text.chars().next().filter(|c| matches!(c, '+' | '-'));
                let rest = if sign.is_some() { &text[1..] } else { text };
                let (n, rest) = match number(rest) {
                    Some((n, rest)) => (n as isize, rest),
                    None if sign.is_some() => (1, rest),
                    None => break,
                };
                text = rest;
                let by = if sign == Some('-') { -n } else { n };
                line = Some(line.unwrap_or(here) + by);
            }
            if !text.starts_with(['/', '?']) {
                return Some((line, text));
            }
        }
    }

    // --- substitute ---

    /// g& does the last substitute on every line, with the last pattern of a search and the same flags.
    pub(crate) fn substitute_everywhere(&mut self) -> Option<()> {
        // Here the flag e does not hide that there is no pattern.
        if self.search.patterns == [None, None] {
            self.error("No previous pattern");
            return None;
        }
        self.substitute_command('s', "//~/&", (1, self.last()))
    }

    /// name is s & or ~, and text is what stands behind it.
    fn substitute_command(
        &mut self,
        name: char,
        text: &str,
        (mut first, mut last): (usize, usize),
    ) -> Option<()> {
        let close = text.chars().next().unwrap_or(' ');
        let mut rest = text;
        let mut pattern = String::new();
        let mut from = if name == '~' {
            None
        } else {
            Some(User::Substitute)
        };
        let old = self.substitute.text.clone();
        let is_new = name == 's' && !is_blank(close) && !"0123456789cegriIp|\"".contains(close);
        let replacement = if is_new {
            if close.is_alphabetic() || close == '\\' {
                self.error("The pattern must stand between two other characters");
                return None;
            }
            from = None;
            rest = &text[close.len_utf8()..];
            let end;
            (pattern, end) = read_until(rest, close);
            rest = rest[end..].strip_prefix(close).unwrap_or("");
            let end = replacement_end(rest, close);
            let replacement = &rest[..end];
            rest = rest[end..].strip_prefix(close).unwrap_or("");
            if replacement.starts_with("\\=") {
                self.error("An expression as the replacement is not supported");
                return None;
            }
            replacement.to_string()
        } else {
            let Some(old) = old else {
                self.error("No previous substitute");
                return None;
            };
            old
        };
        let joins = pattern == "\\n" && replacement.is_empty() && matches!(rest, "" | "g");
        let flags = self.flags(&mut rest)?;
        rest = rest.trim_start_matches(is_blank);
        if let Some((count, tail)) = number(rest) {
            if count == 0 {
                self.error("The count must be more than 0");
                return None;
            }
            first = last;
            last = (last + count - 1).min(self.last());
            rest = tail.trim_start_matches(is_blank);
        }
        if !rest.is_empty() {
            self.error(&format!("Not supported behind a substitute: {rest}"));
            return None;
        }
        self.substitute.text = Some(replacement.clone());
        if !joins {
            self.substitute.flags = flags;
        }
        if pattern.is_empty() && flags.quiet && self.search.patterns == [None, None] {
            return None;
        }
        let compiled = self.read_pattern(&pattern, User::Substitute, from)?;
        if joins {
            return self.join_range(first, last);
        }
        let replacement = self.fill_in_last(&replacement);
        let to_end = !is_new && self.want == MAX;
        self.substitute_lines(&compiled, &replacement, first, last, flags, to_end)
    }

    fn flags(&mut self, rest: &mut &str) -> Option<Flags> {
        let mut flags = Flags::default();
        if let Some(tail) = rest.strip_prefix('&') {
            flags = self.substitute.flags;
            *rest = tail;
        }
        while let Some(c) = rest.chars().next() {
            match c {
                'g' => flags.all = !flags.all,
                'e' => flags.quiet = !flags.quiet,
                'n' => flags.only_count = true,
                'i' => flags.ignore_case = true,
                'I' => flags.ignore_case = false,
                _ => break,
            }
            *rest = &rest[1..];
        }
        Some(flags)
    }

    /// Puts the last replacement in place of each ~, and remembers what comes out.
    fn fill_in_last(&mut self, text: &str) -> String {
        let last = self.search.replacement.take().unwrap_or_default();
        let mut out = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            match c {
                '~' => {
                    // A long line of them doubles each time.
                    if !self.charge(last.len()) {
                        break;
                    }
                    out.push_str(&last);
                }
                '\\' => {
                    out.push(c);
                    out.extend(chars.next());
                }
                c => out.push(c),
            }
        }
        self.search.replacement = Some(out.clone());
        out
    }

    /// :s/\n// joins the lines of its range, and the line behind them.
    fn join_range(&mut self, first: usize, last: usize) -> Option<()> {
        self.cursor.line = first;
        let count = last - first + 1 + usize::from(last < self.last());
        if count > 1 {
            let start = self.line(first).len();
            self.join(count, false, true, false);
            self.marks.start = Pos {
                line: first,
                col: start,
            };
            self.marks.end = Pos {
                line: first,
                col: self.line(first).len(),
            };
        }
        Some(())
    }

    fn substitute_lines(
        &mut self,
        pattern: &Pattern,
        replacement: &str,
        first: usize,
        mut last: usize,
        flags: Flags,
        to_end: bool,
    ) -> Option<()> {
        let old_cursor = self.cursor;
        let mut matched = false;
        let mut kept = false;
        let mut done = false;
        let mut stopped = false;
        let mut all = flags.all;
        let mut first_changed = 0;
        let mut line = first;
        while line <= last && !stopped {
            let Some(found) = self.find_match(pattern, line, 0, flags.ignore_case) else {
                stopped = true;
                break;
            };
            let Some(mut m) = found else {
                line += 1;
                continue;
            };
            if !matched {
                self.set_jump();
                matched = true;
            }
            // Undo goes back to this place.
            self.cursor.col = 0;
            // The new line grows in front of what is left of the old one.
            let mut new: Option<String> = None;
            let mut old = self.line(line).to_string();
            let mut copied = 0;
            let mut from = 0;
            let mut last_from = None;
            let mut joined = 0; // lines below that went into this one
            loop {
                let ahead = m.start.line - line;
                if ahead > 0 {
                    line = m.start.line;
                    if line > self.last() {
                        break;
                    }
                    old = self.line(line).to_string();
                }
                self.cursor.line = line;
                let mut skip = false;
                let mut again = false;
                if last_from == Some(from) && m.end.line == line && m.end.col == from {
                    // An empty match right behind another match does not count.
                    if from >= old.len() {
                        skip = true;
                    } else {
                        from += len_at(&old, from);
                    }
                } else {
                    from = m.end.col;
                    last_from = Some(from);
                    if flags.only_count {
                        if m.end.line > line {
                            from = old.len();
                            skip = true;
                        }
                        done = true;
                    } else {
                        let mut below = m.end.line - line;
                        if m.end.line > self.last() {
                            below = self.last() - line;
                            skip = true;
                        }
                        let parts = self.expand(replacement, &m);
                        let size: usize = parts.iter().map(|p| p.len() + 1).sum();
                        // The rest of the line stays as it is.
                        stopped |= !self.charge(size + old.len() / 8);
                        let text = new.get_or_insert_default();
                        text.push_str(&old[copied..m.start.col]);
                        copied = m.end.col;
                        if below > 0 {
                            old = self.line(line + below).to_string();
                            joined += below;
                            // What is left of the last of these lines gets its turn, if it is in the range.
                            again = line + below <= last;
                            all &= again;
                        }
                        if skip {
                            old = String::new();
                            (copied, from) = (0, 0);
                        }
                        done = true;
                        let (tail, breaks) = parts.split_last()?;
                        if let [first, more @ ..] = breaks {
                            // All at once, since each line that goes in moves those below it.
                            text.push_str(first);
                            let mut above = vec![std::mem::take(text)];
                            above.extend_from_slice(more);
                            let count = above.len();
                            self.save_lines(line - 1, line, Some(line + count));
                            self.charge((self.last() - line) / 8);
                            self.lines.splice(line - 1..line - 1, above);
                            self.move_marks(line + 1, MAX, Some(count as isize), 0);
                            if first_changed == 0 {
                                first_changed = line;
                            }
                            line += count;
                            last += count;
                            self.cursor.line = line;
                        }
                        text.push_str(tail);
                    }
                }
                let mut is_last = skip
                    || stopped
                    || line > last
                    || !(all || again)
                    || (from >= old.len() && joined == 0 && !pattern.crosses_lines());
                let mut next = None;
                if !is_last && joined == 0 {
                    match self.find_match(pattern, line, from, flags.ignore_case) {
                        Some(found) => next = found,
                        None => (is_last, stopped) = (true, true),
                    }
                    if next.as_ref().is_some_and(|m| m.start.line == line) {
                        m = next?;
                        continue;
                    }
                }
                // The line goes into the text before the next match is looked for behind a line end.
                if let Some(mut text) = new.take() {
                    text.push_str(&old[copied..]);
                    let left = old.len() - from;
                    let last_left = last_from.map(|l| old.len().saturating_sub(l));
                    if !kept {
                        // U takes back the first line that a substitute changed.
                        self.keep_line(line);
                        kept = true;
                    }
                    self.save_lines(line - 1, line + 1, Some(line + 1));
                    self.charge(text.len());
                    self.set_line(line, text.clone());
                    if joined > 0 {
                        let below = line + 1;
                        let after = if joined == self.last() { 2 } else { below };
                        self.save_lines(line, below + joined, Some(after));
                        // The lines below move down, as in add_line.
                        stopped |= !self.charge((self.last() - line) / 8);
                        self.lines.drain(line..line + joined);
                        self.move_marks(below, line + joined, None, -(joined as isize));
                        last = last.saturating_sub(joined);
                    }
                    if first_changed == 0 {
                        first_changed = line;
                    }
                    old = text;
                    from = old.len() - left;
                    last_from = last_left.map(|l| old.len() - l);
                    copied = 0;
                }
                if !is_last && (joined > 0 || next.is_some()) {
                    let found = self.find_match(pattern, line, from, flags.ignore_case);
                    stopped |= found.is_none();
                    next = found.flatten();
                }
                joined = 0;
                match next {
                    Some(found) => m = found,
                    None => {
                        // The next line to look at is the one behind where the search began.
                        line -= if is_last { ahead } else { 0 };
                        break;
                    }
                }
            }
            line += 1;
        }
        if first_changed > 0 {
            self.changed(first_changed, 0);
        }
        if flags.only_count {
            self.cursor = old_cursor;
        }
        if done {
            self.marks.start = Pos {
                line: first,
                col: 0,
            };
            self.marks.end = Pos { line: last, col: 0 };
            if to_end {
                self.go_to_column(MAX);
            } else {
                self.go_to_text(false);
            }
        } else if !matched && !flags.quiet && !stopped {
            let text = self.search.patterns[1].clone().unwrap_or_default();
            self.error(&format!("Pattern not found: {text}"));
            return None;
        }
        self.check_cursor();
        if stopped {
            self.stop();
            return None;
        }
        Some(())
    }

    /// The text for one match, in parts with a line break between them.
    fn expand(&self, replacement: &str, m: &Match) -> Vec<String> {
        let mut out = Expanded {
            parts: vec![String::new()],
            once: None,
            always: None,
        };
        let mut chars = replacement.chars();
        while let Some(c) = chars.next() {
            let group = match c {
                '&' => 0,
                '\\' => match chars.next() {
                    Some(d @ '0'..='9') => d as usize - '0' as usize,
                    Some(c @ ('u' | 'l')) => {
                        out.once = Some(if c == 'u' { 'U' } else { 'u' });
                        continue;
                    }
                    Some('U') => {
                        out.always = Some('U');
                        continue;
                    }
                    Some('L') => {
                        out.always = Some('u');
                        continue;
                    }
                    Some('e' | 'E') => {
                        (out.once, out.always) = (None, None);
                        continue;
                    }
                    Some('r') => {
                        out.once = None;
                        out.line_break();
                        continue;
                    }
                    // A line end in a line is kept as a NUL.
                    Some('n') => {
                        out.push('\0');
                        continue;
                    }
                    Some('t') => {
                        out.push('\t');
                        continue;
                    }
                    Some('b') => {
                        out.push('\x08');
                        continue;
                    }
                    other => {
                        out.push(other.unwrap_or('\\'));
                        continue;
                    }
                },
                '\r' => {
                    out.once = None;
                    out.line_break();
                    continue;
                }
                c => {
                    out.push(c);
                    continue;
                }
            };
            let place = if group == 0 {
                Some((m.start, m.end))
            } else {
                m.groups[group - 1]
            };
            let Some((from, to)) = place else { continue };
            for line in from.line..=to.line {
                let text = self.lines.get(line - 1).map_or("", |l| l);
                let start = if line == from.line { from.col } else { 0 };
                let end = if line == to.line { to.col } else { text.len() };
                for c in text.get(start..end).unwrap_or("").chars() {
                    out.push(c);
                }
                if line < to.line {
                    out.line_break();
                }
            }
        }
        out.parts
    }
}

struct Expanded {
    parts: Vec<String>,
    /// The case of the next character, and of all that follow
    once: Option<char>,
    always: Option<char>,
}

impl Expanded {
    fn push(&mut self, c: char) {
        let c = match self.once.take().or(self.always) {
            Some(how) => fold_case(c, how),
            None => c,
        };
        if let Some(part) = self.parts.last_mut() {
            part.push(c);
        }
    }

    fn line_break(&mut self) {
        self.parts.push(String::new());
    }
}

fn replacement_end(text: &str, close: char) -> usize {
    let mut chars = text.char_indices();
    while let Some((i, c)) = chars.next() {
        if c == close {
            return i;
        }
        if c == '\\' {
            chars.next();
        }
    }
    text.len()
}
