//! Searching: the last patterns, offsets, and the commands that look for a match.

use crate::Editor;
use crate::motion::{CHARS, LINES, Moved, Step};
use crate::pattern::{Match, Pattern};
use crate::text::{MAX, Pos, before, char_at, class, is_word, len_at};

/// Who used a pattern. An empty pattern means the last one of either, and some commands want their own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum User {
    Search,
    Substitute,
}

#[derive(Clone)]
pub(crate) struct Search {
    /// The last pattern of each user, and who was last.
    pub patterns: [Option<String>; 2],
    last: User,
    pub forward: bool,
    offset: Offset,
    /// What ~ stands for.
    pub replacement: Option<String>,
}

impl Default for Search {
    fn default() -> Search {
        Search {
            patterns: [None, None],
            last: User::Search,
            forward: true,
            offset: Offset::default(),
            replacement: None,
        }
    }
}

/// What stands behind a pattern, as in /x/e+1.
#[derive(Clone, Copy, Default)]
struct Offset {
    lines: bool,
    from_end: bool,
    by: isize,
}

/// How to look for a match.
#[derive(Clone, Copy)]
struct Way {
    forward: bool,
    /// Go to the last character of the match.
    to_end: bool,
    /// Go on at the other end of the text.
    wrap: bool,
}

/// Where a search ended: the place it goes to, the other end of the match, and whether it went around the end of the text.
struct Hit {
    at: Pos,
    other: Pos,
    wrapped: bool,
}

/// Reads a pattern up to the character that closes it, and says how many bytes that took. In ?x? it spells its own ? with a backslash.
pub(crate) fn read_until(text: &str, close: char) -> (String, usize) {
    let mut out = String::new();
    let mut magic = true;
    let mut at = 0;
    while let Some(c) = text[at..].chars().next().filter(|c| *c != close) {
        let mut set = c == '[' && magic;
        let mut len = c.len_utf8();
        if c == '\\'
            && let Some(next) = text[at + 1..].chars().next()
        {
            len += next.len_utf8();
            match next {
                '?' if close == '?' => at += 1,
                '[' => set = !magic,
                'v' => magic = true,
                'V' => magic = false,
                _ => {}
            }
            len -= usize::from(next == '?' && close == '?');
        }
        if set {
            // The character that closes the pattern may stand in a set.
            len =
                crate::pattern::set_len(&text[at + len..]).map_or(text.len() - at, |n| len + n + 1);
        }
        out.push_str(&text[at..at + len]);
        at += len;
    }
    (out, at)
}

/// A number at the start of a text and what is behind it.
pub(crate) fn number(text: &str) -> Option<(usize, &str)> {
    let len = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    (len > 0).then(|| (text[..len].parse().unwrap_or(MAX).min(MAX), &text[len..]))
}

impl Editor {
    /// Where a pattern matches in the lines first to last: the line from 1, and the bytes of it from and to, for each match in turn. No
    /// pattern, or an empty one, means the one of the last search. A match over several lines gives one entry for each of those lines, and one that
    /// starts above the first line is not looked for. Upper and lower case count as in a search, so \c in the pattern makes them alike.
    /// An empty match is the last one of its line. It changes nothing and has its own budget of work: a pattern that takes too long, or one with an error, gives what was found so far.
    pub fn matches(
        &self,
        pattern: Option<&str>,
        first: usize,
        last: usize,
    ) -> Vec<(usize, usize, usize)> {
        let known = self.search.patterns[self.search.last as usize].as_deref();
        let mut out = Vec::new();
        let Some(Ok(pattern)) = pattern
            .filter(|p| !p.is_empty())
            .or(known)
            .map(|p| Pattern::new(p, self.search.replacement.as_deref()))
        else {
            return out;
        };
        let (mut steps, last) = (crate::STEPS, last.min(self.last()));
        let (mut line, mut col) = (first.max(1), 0);
        while line <= last && steps > crate::EACH {
            steps -= crate::EACH;
            let found = pattern.find(&self.lines, line, col, false, &mut steps);
            let Ok(Some(m)) = found.map(|m| m.filter(|m| m.start.line == line)) else {
                (line, col) = (line + 1, 0);
                continue;
            };
            for at in line..=m.end.line.min(last) {
                let from = if at == line { m.start.col } else { 0 };
                let to = if at == m.end.line {
                    m.end.col
                } else {
                    self.line(at).len()
                };
                out.push((at, from, to));
            }
            // As matchbufline in Neovim, it looks no further in a line once a match is empty or ends with the line.
            (line, col) = (m.end.line, m.end.col);
            if m.end == m.start || line <= last && col >= self.line(line).len() {
                (line, col) = (line + 1, 0);
            }
        }
        out
    }

    /// Reads a pattern, or takes the last one if it is empty, and remembers it.
    pub(crate) fn read_pattern(
        &mut self,
        text: &str,
        user: User,
        from: Option<User>,
    ) -> Option<Pattern> {
        let from = from.unwrap_or(self.search.last);
        let known = &self.search.patterns[from as usize];
        let text = match known {
            _ if !text.is_empty() => text.to_string(),
            Some(known) => known.clone(),
            None => {
                self.error("No previous pattern");
                return None;
            }
        };
        if known.as_ref() != Some(&text) || from != user {
            self.search.patterns[user as usize] = Some(text.clone());
            self.search.last = user;
            self.registers.set('/', text.clone());
        }
        match Pattern::new(&text, self.search.replacement.as_deref()) {
            Ok(pattern) => Some(pattern),
            Err(why) => {
                self.error(&why);
                None
            }
        }
    }

    /// The first match in a line. None if it took too long, which has stopped everything then.
    pub(crate) fn find_match(
        &mut self,
        pattern: &Pattern,
        line: usize,
        col: usize,
        ignore_case: bool,
    ) -> Option<Option<Match>> {
        let was_full = pattern.is_full();
        match pattern.find(&self.lines, line, col, ignore_case, &mut self.steps) {
            Ok(found) => {
                if pattern.is_full() && !was_full {
                    self.error("The pattern needs too much memory");
                }
                Some(found)
            }
            Err(_) => {
                self.stop();
                None
            }
        }
    }

    /// Looks for a match from a place on, so many times. The place may be line 0, or a column MAX behind any line end.
    fn look(&mut self, pattern: &Pattern, mut at: Pos, count: usize, way: Way) -> Option<Hit> {
        let mut hit: Option<Hit> = None;
        let mut wrapped = false;
        for nth in 0..count {
            if !self.charge(crate::EACH) {
                self.stop();
                return None;
            }
            let start = at;
            let step = match self.lines.get(at.line.wrapping_sub(1)) {
                _ if at.col == MAX => 0,
                Some(line) if at.col < line.len() => len_at(line, at.col),
                _ => 1,
            };
            let mut first = at.line > 0;
            let mut line = at.line.max(1);
            if !way.forward && at.col == 0 {
                line -= 1;
                first = false;
            }
            let mut found = None;
            'rounds: for round in 0..2 {
                // Back from the end it goes no further than the line it began in, also if a match that starts above ends up behind it.
                let top = if round == 1 && !way.forward {
                    start.line
                } else {
                    1
                };
                while line >= top.max(1) && line <= self.last() {
                    let m = if way.forward {
                        let after = first.then_some(start.col + step);
                        self.match_after(pattern, line, after, way.to_end && nth == 0)?
                    } else {
                        let until = (round == 0).then_some(start);
                        self.match_before(pattern, line, until, way.to_end)?
                    };
                    if pattern.is_full() {
                        return None;
                    }
                    if m.is_some() {
                        found = m;
                        break 'rounds;
                    }
                    first = false;
                    line = if way.forward { line + 1 } else { line - 1 };
                }
                if !way.wrap {
                    break;
                }
                first = false;
                line = if way.forward { 1 } else { self.last() };
                wrapped |= round == 0;
            }
            let m = found?;
            let mut end = m.end;
            if way.to_end && m.start != m.end {
                if end.col > 0 {
                    if end.line <= self.last() {
                        end.col = before(self.line(end.line), end.col);
                    }
                } else if end.line > 1 {
                    end.line -= 1;
                    end.col = self.line(end.line).len();
                }
                (at, end) = (end, m.start);
            } else {
                at = m.start;
            }
            hit = Some(Hit {
                at,
                other: end,
                wrapped,
            });
        }
        let mut hit = hit?;
        if hit.at.line > self.last() {
            let line = self.last();
            hit.at = Pos {
                line,
                col: self.line(line).len().saturating_sub(1),
            };
        }
        Some(hit)
    }

    /// The first match in a line that starts at a column or behind it, or that ends there.
    fn match_after(
        &mut self,
        pattern: &Pattern,
        line: usize,
        after: Option<usize>,
        by_end: bool,
    ) -> Option<Option<Match>> {
        let mut col = 0;
        loop {
            let Some(m) = self.find_match(pattern, line, col, false)? else {
                return Some(None);
            };
            let Some(after) = after.filter(|_| m.start.line == line) else {
                return Some(Some(m));
            };
            let text = self.line(line);
            let good = if by_end {
                m.end.line > line || m.end.col > after
            } else {
                // The cursor cannot stand on the line end, so /$ would find the same one again.
                m.start.col >= after + usize::from(m.start.col >= text.len())
            };
            if good {
                return Some(Some(m));
            }
            if m.end.line > line {
                return Some(None);
            }
            col = behind(text, &m);
            if col >= text.len() {
                return Some(None);
            }
        }
    }

    /// The last match in a line that starts before a place, or that ends there.
    fn match_before(
        &mut self,
        pattern: &Pattern,
        line: usize,
        until: Option<Pos>,
        by_end: bool,
    ) -> Option<Option<Match>> {
        let (mut col, mut from, mut best) = (0, line, None);
        loop {
            let Some(m) = self.find_match(pattern, from, col, false)? else {
                return Some(best);
            };
            let good = until.is_none_or(|p| {
                if by_end {
                    m.end.line < p.line || (m.end.line == p.line && m.end.col <= p.col)
                } else {
                    m.start < p
                }
            });
            if !good {
                return Some(best);
            }
            if m.end.line > from {
                return Some(Some(m));
            }
            from = m.start.line;
            let text = self.lines.get(from - 1).map_or("", |l| l);
            col = behind(text, &m);
            let at_end = col >= text.len();
            best = Some(m);
            if at_end {
                return Some(best);
            }
        }
    }

    /// / and ? with all that may stand behind them, n and N. Without a line it goes on with the last pattern and its offset.
    /// Says whether it went around the end of the text. The cursor stays if anything fails.
    fn search(
        &mut self,
        line: Option<&str>,
        mut forward: bool,
        count: usize,
        in_range: bool,
    ) -> Option<(Moved, bool, usize)> {
        let mut at = self.cursor;
        let whole = line.unwrap_or("").len();
        let mut rest = line.map(String::from);
        if line.is_some() {
            self.search.forward = forward;
        }
        let mut moved = Moved { big: true, ..CHARS };
        let mut wrapped = false;
        loop {
            let mut text = String::new();
            let mut left = None;
            if let Some(line) = &rest {
                let close = if forward { '/' } else { '?' };
                let end;
                (text, end) = read_until(line, close);
                if !line.is_empty() {
                    let after = line[end..].strip_prefix(close).unwrap_or("");
                    let (offset, tail) = read_offset(after, in_range);
                    self.search.offset = offset;
                    left = Some(tail.to_string());
                }
            }
            if text.is_empty()
                && self.search.patterns[0].is_none()
                && let Some(other) = &self.search.patterns[1]
            {
                text = other.clone();
            }
            let pattern = self.read_pattern(&text, User::Search, None)?;
            let offset = self.search.offset;
            // Starting that much aside keeps ?x?e+2 from finding the same match again.
            if !offset.lines && at.col < MAX {
                at = self.aside(at, -offset.by).unwrap_or(if offset.by > 0 {
                    Pos { line: 0, col: MAX }
                } else {
                    Pos {
                        line: self.last() + 1,
                        col: 0,
                    }
                });
            }
            let way = Way {
                forward,
                to_end: offset.from_end,
                wrap: true,
            };
            let hit = self.look(&pattern, at, count, way);
            let Some(hit) = hit else {
                if self.message.is_none() {
                    self.error(&format!(
                        "Pattern not found: {}",
                        self.search.patterns[0].clone().unwrap_or_default()
                    ));
                }
                return None;
            };
            at = hit.at;
            wrapped |= hit.wrapped;
            moved.inclusive |= offset.from_end;
            moved.shape = CHARS.shape;
            if offset.lines {
                at = Pos {
                    line: at
                        .line
                        .saturating_add_signed(offset.by)
                        .clamp(1, self.last()),
                    col: 0,
                };
                moved.shape = LINES.shape;
            } else {
                at = self.walk(at, offset.by).0;
            }
            match left {
                Some(tail) if !in_range && tail.starts_with(';') => {
                    forward = match tail[1..].chars().next() {
                        Some('/') => true,
                        Some('?') => false,
                        _ => {
                            self.error("Expected ? or / after ;");
                            return None;
                        }
                    };
                    rest = Some(tail[2..].to_string());
                }
                left => {
                    self.cursor = at;
                    self.want_cursor = true;
                    return Some((moved, wrapped, whole - left.map_or(0, |l| l.len())));
                }
            }
        }
    }

    /// So many characters to the right or to the left, as far as the text goes, and whether that was all of them.
    fn walk(&self, mut p: Pos, by: isize) -> (Pos, bool) {
        for _ in 0..by.unsigned_abs() {
            let ok = if by > 0 {
                self.step_char(&mut p) != Step::Stop
            } else {
                self.step_char_back(&mut p)
            };
            if !ok {
                return (p, false);
            }
        }
        (p, true)
    }

    fn aside(&self, p: Pos, by: isize) -> Option<Pos> {
        let (p, all) = self.walk(p, by);
        all.then_some(p)
    }

    /// / ? n and N as motions.
    pub(crate) fn search_motion(&mut self, key: char, count: usize) -> Option<Moved> {
        let from = self.cursor;
        self.want_cursor = true;
        let line = self.line.clone();
        let forward = match key {
            '/' => true,
            '?' => false,
            'n' => self.search.forward,
            _ => !self.search.forward,
        };
        let typed = matches!(key, '/' | '?');
        if typed && !line.is_empty() {
            self.see_column();
        }
        let line = typed.then_some(line.as_str());
        let mut found = self.search(line, forward, count, false)?;
        self.check_cursor();
        if !typed && !found.1 && self.cursor == from && found.0.shape != LINES.shape {
            // An offset at the end of the text can lead back to the same place.
            found = self.search(line, forward, count + 1, false)?;
        }
        let to = std::mem::replace(&mut self.cursor, from);
        self.set_jump();
        self.cursor = to;
        self.check_cursor();
        Some(found.0)
    }

    /// * # g* and g#
    pub(crate) fn search_word(&mut self, key: char, part: bool, count: usize) -> Option<Moved> {
        let Some((col, end)) = self.word_here() else {
            self.error("No string under cursor");
            return None;
        };
        self.set_jump();
        let line = self.line(self.cursor.line);
        let word = &line[col..end];
        let mut text = String::new();
        if !part && is_word(char_at(word, 0)) {
            text.push_str("\\<");
        }
        for c in word.chars() {
            if "/.*~[^$\\".contains(c) || (c == '?' && key == '#') {
                text.push('\\');
            }
            text.push(c);
        }
        if !part && is_word(char_at(word, before(word, word.len()))) {
            text.push_str("\\>");
        }
        self.cursor.col = col;
        let found = self.search(Some(&text), key == '*', count, false)?;
        self.check_cursor();
        Some(found.0)
    }

    /// * and # look for the selected text as it is.
    pub(crate) fn search_selected(&mut self, forward: bool, count: usize, mode: char, start: Pos) {
        let cursor = self.cursor;
        let (from, to) = (start.min(cursor), start.max(cursor));
        // A block goes to the column of the cursor, also after $.
        self.settle_wanted_column();
        let want = std::mem::take(&mut self.want);
        let span = self.selected(mode, from, to, None);
        self.want = want;
        let mut lines = self.copy(&span).lines;
        if span.end.line > to.line {
            // The line end behind the last character does not count.
            lines.pop();
        }
        self.cursor = cursor;
        self.leave_visual();
        self.check_cursor();
        // Neovim still sees the cursor on a tab where it saw it in front of the other end.
        self.seen_column = self.seen_column.filter(|_| cursor < start);
        let text = lines.join("\n").len();
        if text == 0 || !self.charge(text) {
            return;
        }
        self.want_cursor = true;
        let escaped: Vec<String> = lines.iter().map(|l| l.replace('\\', "\\\\")).collect();
        let text = format!("\\V{}", escaped.join("\\n"));
        self.search.patterns[0] = Some(text.clone());
        self.registers.set('/', text);
        (self.search.last, self.search.forward) = (User::Search, forward);
        self.search.offset = Offset::default();
        // Backwards from the end of the selection, the first match is the selection.
        let behind = match mode {
            'V' => cursor.col > 0 || cursor.line > start.line,
            'v' => cursor > start,
            _ => cursor.line > start.line || cursor.col > start.col,
        };
        let count = count + usize::from(!forward && behind);
        if self.search_motion('n', count).is_none() {
            self.fail();
        }
    }

    /// The word under the cursor or behind it, or else anything that is not blank.
    fn word_here(&self) -> Option<(usize, usize)> {
        let line = self.line(self.cursor.line);
        let class_at = |col| class(char_at(line, col));
        for any in [false, true] {
            let mut col = self.cursor.col;
            while col < line.len() && (class_at(col) == 0 || (!any && class_at(col) == 1)) {
                col += len_at(line, col);
            }
            if col >= line.len() {
                continue;
            }
            let here = class_at(col);
            while col > 0 && class_at(before(line, col)) == here {
                col = before(line, col);
            }
            let mut end = col;
            while end < line.len() && (class_at(end) == here || (here == 1 && class_at(end) != 0)) {
                end += len_at(line, end);
            }
            return Some((col, end));
        }
        None
    }

    /// The line that /x/ or ?x? in a range goes to, counted from a line, and how many bytes of the text that took.
    pub(crate) fn search_for_range(
        &mut self,
        line: &str,
        forward: bool,
        from: usize,
    ) -> Option<(usize, usize)> {
        let cursor = self.cursor;
        self.cursor = Pos {
            line: from.min(self.last()),
            col: if forward && from > 0 { MAX } else { 0 },
        };
        let found = self.search(Some(line), forward, 1, true);
        let to = std::mem::replace(&mut self.cursor, cursor);
        found.map(|(_, _, used)| (to.line, used))
    }

    /// gn and gN: the match at the cursor or the next one, as the start of a selection and the cursor in it. While selecting the cursor goes
    /// to the far end of the match behind it.
    pub(crate) fn next_match(&mut self, forward: bool, count: usize) -> Option<(Pos, Pos)> {
        let last = self.search.last as usize;
        let Some(text) = self.search.patterns[last].clone() else {
            self.error("No previous pattern");
            return None;
        };
        let pattern = match Pattern::new(&text, self.search.replacement.as_deref()) {
            Ok(pattern) => pattern,
            Err(why) => {
                self.error(&why);
                return None;
            }
        };
        let mut way = Way {
            forward: true,
            to_end: false,
            wrap: true,
        };
        let first = self.look(&pattern, Pos::default(), 1, way)?;
        let is_empty = first.at == first.other;
        // Once back and once forward finds a match that the cursor is in.
        way = Way {
            forward: !forward,
            to_end: forward && !is_empty,
            wrap: false,
        };
        let (cursor, start) = (self.cursor, self.visual.map(|(_, start)| start));
        let mut near = cursor;
        if start.is_some() && forward {
            self.step_char(&mut near);
        } else if start.is_some() {
            self.step_char_back(&mut near);
        }
        // Before the start of the selection gn goes from match to match.
        let shrinks = forward && start.is_some_and(|start| cursor < start);
        let back = if shrinks {
            None
        } else {
            self.look(&pattern, near, 1, way)
        };
        let from = match back {
            Some(hit) => hit.at,
            None if shrinks => near,
            None if forward => Pos::default(),
            None => Pos {
                line: self.last(),
                col: self.line(self.last()).len(),
            },
        };
        way = Way {
            forward,
            to_end: !forward && !is_empty,
            wrap: true,
        };
        let hit = self.look(&pattern, from, count, way)?;
        let mut end = hit.other;
        let before = start.is_some_and(|start| end < start);
        if shrinks || before {
            end = end.min(hit.at);
        } else if forward && hit.at < end {
            self.step_back(&mut end);
        }
        Some((start.unwrap_or(hit.at), end))
    }
}

/// Where to look for the next match behind one.
fn behind(text: &str, m: &Match) -> usize {
    if m.end == m.start {
        m.end.col + len_at(text, m.end.col)
    } else {
        m.end.col
    }
}

/// Reads e+1, -2 and the like. In a range only a number of lines may stand there.
fn read_offset(text: &str, in_range: bool) -> (Offset, &str) {
    let mut offset = Offset::default();
    let mut rest = text;
    match text.chars().next() {
        Some('+' | '-' | '0'..='9') => offset.lines = true,
        Some(c @ ('e' | 's' | 'b')) if !in_range => {
            offset.from_end = c == 'e';
            rest = &text[1..];
        }
        _ => {}
    }
    let sign = rest.chars().next().filter(|c| matches!(c, '+' | '-'));
    let digits = if sign.is_some() { &rest[1..] } else { rest };
    if let Some((n, tail)) = number(digits) {
        offset.by = n as isize;
        rest = tail;
    } else if sign.is_some() {
        offset.by = 1;
        rest = digits;
    }
    if sign == Some('-') {
        offset.by = -offset.by;
    }
    (offset, rest)
}
