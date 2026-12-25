//! Text objects: words, sentences, paragraphs, brackets, tags and quotes. Behind an operator an object says where it starts, and while
//! selecting it moves both ends of the selection.

use crate::motion::{Moved, Shape, Step};
use crate::text::{MAX, Pos, before, char_at, indent_len, is_blank, is_word, len_at};
use crate::{Editor, Key};

impl Editor {
    /// Finds an object from the cursor on. None if there is none, and then the cursor stays wherever the search got to.
    pub(crate) fn object(&mut self, kind: Key, around: bool, count: usize) -> Option<Moved> {
        self.want_cursor = true;
        let Key::Char(kind) = kind else { return None };
        let moved = match kind {
            'w' | 'W' => self.word_object(count, around, kind == 'W'),
            's' => self.sentence_object(count, around),
            'p' => self.paragraph_object(count, around),
            '(' | ')' | 'b' => self.bracket_object(count, around, '(', ')'),
            '{' | '}' | 'B' => self.bracket_object(count, around, '{', '}'),
            '[' | ']' => self.bracket_object(count, around, '[', ']'),
            '<' | '>' => self.bracket_object(count, around, '<', '>'),
            't' => self.tag_object(count, around),
            '"' | '\'' | '`' => self.quote_object(count, around, kind as u8),
            _ => None,
        };
        if self.visual.is_none() && self.cursor.col > 0 && self.at_line_end() {
            self.cursor.col = before(self.line(self.cursor.line), self.cursor.col);
        }
        moved
    }

    /// Where the selection starts, if it is more than the character under the cursor.
    fn selected_from(&self) -> Option<Pos> {
        self.visual.map(|(_, p)| p).filter(|p| *p != self.cursor)
    }

    /// The object goes from start to the cursor. A selection takes it over in the given mode.
    fn found(&mut self, start: Pos, inclusive: bool, mode: Option<char>) -> Option<Moved> {
        if let Some((old, _)) = self.visual {
            self.visual = Some((mode.unwrap_or(old), start));
        }
        Some(Moved {
            start: Some(start),
            inclusive,
            ..Moved::default()
        })
    }

    // --- words ---

    fn word_object(&mut self, count: usize, around: bool, big: bool) -> Option<Moved> {
        let on_blank = |e: &Self| e.class_at(e.cursor, big) == 0;
        let mut left = count;
        let mut inclusive = true;
        let mut start = None;
        let mut blanks_after = false;
        if self.selected_from().is_none() {
            self.back_in_line(big);
            start = Some(self.cursor);
            if on_blank(self) == around {
                self.word_end(1, big, true, true).then_some(())?;
            } else {
                self.word_forward(1, big, true);
                if self.cursor.col == 0 {
                    self.cursor_back();
                } else {
                    self.cursor.col = before(self.line(self.cursor.line), self.cursor.col);
                }
                blanks_after = around;
            }
            if let Some((mode, _)) = self.visual {
                self.visual = Some((mode, start.unwrap_or(self.cursor)));
            }
            left -= 1;
        }
        while left > 0 {
            inclusive = true;
            if self.selected_from().is_some_and(|p| self.cursor < p) {
                (self.cursor_back() != Step::Stop).then_some(())?;
                if around == on_blank(self) {
                    self.word_back(1, big, true).then_some(())?;
                } else {
                    self.word_end_back(1, big, true).then_some(())?;
                    self.cursor_on();
                }
            } else {
                (self.cursor_on() != Step::Stop).then_some(())?;
                if around != on_blank(self) {
                    if !self.word_forward(1, big, true) && left > 1 {
                        return None;
                    }
                    if self.cursor.col == 0 {
                        inclusive = false;
                    } else {
                        self.cursor.col = before(self.line(self.cursor.line), self.cursor.col);
                    }
                } else {
                    self.word_end(1, big, true, true).then_some(())?;
                }
            }
            left -= 1;
        }
        // Without blanks behind the word it takes those in front, but not an indent.
        if blanks_after
            && (!on_blank(self) || (self.cursor.col == 0 && !inclusive))
            && let Some(first) = start
            && first.col > 0
        {
            let end = self.cursor;
            self.cursor = Pos {
                col: before(self.line(first.line), first.col),
                ..first
            };
            self.back_in_line(big);
            if on_blank(self) && self.cursor.col > 0 {
                start = Some(self.cursor);
                if let Some((mode, _)) = self.visual {
                    self.visual = Some((mode, self.cursor));
                }
            }
            self.cursor = end;
        }
        let start = self.visual.map(|(_, p)| p).or(start)?;
        let by_char = self.visual.filter(|(mode, _)| *mode == 'V').map(|_| 'v');
        self.found(start, inclusive, by_char)
    }

    fn cursor_on(&mut self) -> Step {
        let mut p = self.cursor;
        let step = self.step_char(&mut p);
        self.cursor = p;
        step
    }

    /// Goes back one character. It says NextLine only for an empty line.
    fn cursor_back(&mut self) -> Step {
        let mut p = self.cursor;
        let step = self.step_back(&mut p);
        self.cursor = p;
        if step == Step::NextLine && p.col > 0 {
            self.cursor.col = before(self.line(p.line), p.col);
            return Step::Inside;
        }
        step
    }

    /// Goes to the start of the word or the blanks under the cursor.
    fn back_in_line(&mut self, big: bool) {
        let class = self.class_at(self.cursor, big);
        while self.cursor.col > 0 {
            let col = before(self.line(self.cursor.line), self.cursor.col);
            if self.class_at(Pos { col, ..self.cursor }, big) != class {
                break;
            }
            self.cursor.col = col;
        }
    }

    // --- sentences ---

    /// Goes to a sentence if there is one.
    fn go_sentence(&mut self, forward: bool) {
        if let Some(to) = self.sentence(forward, 1) {
            self.set_jump();
            self.cursor = to;
        }
    }

    /// The first of the blanks in front of a place.
    fn first_blank(&self, mut p: Pos) -> Pos {
        loop {
            let last = p;
            if !self.step_char_back(&mut p) {
                return p;
            }
            if !is_blank(self.at(p)) {
                self.step_char(&mut p);
                return if p > last { last } else { p };
            }
        }
    }

    /// Whether everything between two places is blank.
    fn blank_between(&self, mut from: Pos, to: Pos) -> bool {
        while from < to {
            if !is_blank(self.at(from)) {
                return false;
            }
            if self.step_char(&mut from) == Step::Stop {
                break;
            }
        }
        true
    }

    /// Goes over sentences and the blanks between them in turn, each of which counts as one.
    fn sentences_forward(&mut self, count: usize, mut at_start: bool) {
        let mut left = count;
        let mut last = None;
        while left > 0 {
            left -= 1;
            self.go_sentence(true);
            if at_start {
                self.cursor = self.first_blank(self.cursor);
            }
            if left == 0 || at_start {
                self.cursor_back();
            }
            // At the end of the text a huge count goes nowhere.
            if at_start {
                if last == Some(self.cursor) {
                    left %= 2;
                }
                last = Some(self.cursor);
            }
            at_start = !at_start;
        }
    }

    fn sentence_object(&mut self, count: usize, around: bool) -> Option<Moved> {
        let from = self.cursor;
        self.go_sentence(true);
        if let Some((_, other)) = self.visual.filter(|(_, p)| *p != from) {
            return self.more_sentences(from, from, other, count, around);
        }
        let mut p = from;
        while is_blank(self.at(p)) && self.step_char(&mut p) != Step::Stop {}
        let on_blanks = p == self.cursor;
        let mut start;
        if on_blanks {
            start = self.first_blank(from);
        } else {
            self.go_sentence(false);
            start = self.cursor;
        }
        let parts = if around {
            count.saturating_mul(2)
        } else {
            count - usize::from(on_blanks)
        };
        if parts > 0 {
            self.sentences_forward(parts, true);
        } else {
            self.cursor_back();
        }
        if around && on_blanks {
            // The blanks in front are part of it, so those behind are not.
            self.cursor = self.first_blank(self.cursor);
            if is_blank(self.at(self.cursor)) {
                self.cursor_back();
            }
        } else if around && !is_blank(self.at(self.cursor)) {
            start = self.first_blank(start);
        }
        if self.visual.is_some() {
            if start == self.cursor {
                // A single blank in front of a sentence would stay selected for ever.
                return self.more_sentences(p, start, from, count, around);
            }
            return self.found(start, true, Some('v'));
        }
        // The line end behind the sentence goes too.
        let at_end = self.cursor_on() == Step::Stop;
        self.found(start, at_end, None)
    }

    /// Grows a selection whose other end is not the cursor. The cursor is at the next sentence, from is where it was, and p is behind the
    /// blanks there if they were looked at.
    fn more_sentences(
        &mut self,
        mut p: Pos,
        from: Pos,
        other: Pos,
        count: usize,
        around: bool,
    ) -> Option<Moved> {
        let parts = if around {
            count.saturating_mul(2)
        } else {
            count
        };
        if from < other {
            self.step_char_back(&mut p);
            let mut at_start = self.blank_between(p, self.cursor);
            if !at_start {
                self.go_sentence(false);
                if self.cursor == from {
                    at_start = true;
                } else {
                    self.go_sentence(true);
                }
            }
            let mut last = None;
            let mut left = parts;
            while left > 0 {
                left -= 1;
                if at_start {
                    self.cursor = self.first_blank(self.cursor);
                }
                if !at_start || (!around && !is_blank(self.at(self.cursor))) {
                    self.go_sentence(false);
                }
                if at_start {
                    if last == Some(self.cursor) {
                        left %= 2;
                    }
                    last = Some(self.cursor);
                }
                at_start = !at_start;
            }
        } else {
            self.step_char(&mut p);
            let mut at_start = true;
            if p != self.cursor {
                at_start = !self.blank_between(p, self.cursor);
                if at_start {
                    self.go_sentence(false);
                } else {
                    self.cursor = from;
                }
            }
            self.sentences_forward(parts, at_start);
        }
        Some(Moved {
            inclusive: true,
            ..Moved::default()
        })
    }

    // --- paragraphs ---

    fn blank_line(&self, line: usize) -> bool {
        self.line(line).chars().all(is_blank)
    }

    /// Whether a paragraph ends between a line and the one below it.
    fn paragraph_ends(&self, line: usize) -> bool {
        self.blank_line(line + 1) || self.starts_paragraph(line + 1)
    }

    fn paragraph_object(&mut self, count: usize, around: bool) -> Option<Moved> {
        if self.visual.is_some_and(|(_, p)| p.line != self.cursor.line) {
            return self.more_paragraphs(count, around);
        }
        let last = self.last();
        let mut start = self.cursor.line;
        let blank = self.blank_line(start);
        while start > 1
            && if blank {
                self.blank_line(start - 1)
            } else {
                !self.blank_line(start - 1) && !self.starts_paragraph(start)
            }
        {
            start -= 1;
        }
        let mut end = start;
        while end <= last && self.blank_line(end) {
            end += 1;
        }
        end -= 1;
        // On one line that is selected already it goes on with the next.
        let one_line = start < last
            && if blank {
                start == end
            } else {
                self.paragraph_ends(start)
            };
        if one_line && self.visual.is_some_and(|(mode, _)| mode == 'V') {
            return self.more_paragraphs(count, around);
        }
        let mut left = count - usize::from(!around && blank);
        while left > 0 {
            left -= 1;
            if end == last {
                return None;
            }
            let blanks = !around && self.blank_line(end + 1);
            if !blanks {
                end += 1;
                while end < last && !self.paragraph_ends(end) {
                    end += 1;
                }
            }
            if left == 0 && blank && around {
                break;
            }
            while (around || blanks) && end < last && self.blank_line(end + 1) {
                end += 1;
            }
        }
        if !blank && around && !self.blank_line(end) {
            while start > 1 && self.blank_line(start - 1) {
                start -= 1;
            }
        }
        self.cursor = Pos { line: end, col: 0 };
        let start = Pos {
            line: start,
            col: self
                .visual
                .filter(|(_, p)| p.line == start)
                .map_or(0, |(_, p)| p.col),
        };
        self.found(start, self.last_inclusive, Some('V'))
            .map(|m| Moved {
                shape: Shape::Lines,
                ..m
            })
    }

    /// Grows a selection by paragraphs at the end where the cursor is.
    fn more_paragraphs(&mut self, count: usize, around: bool) -> Option<Moved> {
        let mut line = self.cursor.line;
        let up = self.visual.is_some_and(|(_, p)| line < p.line);
        let end = if up { 1 } else { self.last() };
        let next = |line: usize| if up { line - 1 } else { line + 1 };
        let mut ok = true;
        for _ in 0..count {
            if line == end {
                ok = false;
                break;
            }
            let mut last_blank = None;
            for _ in 0..2 {
                let blank = self.blank_line(next(line));
                if last_blank == Some(blank) {
                    break;
                }
                line = next(line);
                while line != end
                    && blank == self.blank_line(next(line))
                    && (blank || !self.starts_paragraph(if up { line } else { line + 1 }))
                {
                    line = next(line);
                }
                if !around || line == end {
                    break;
                }
                last_blank = Some(blank);
            }
        }
        self.cursor = Pos { line, col: 0 };
        ok.then_some(Moved::default())
    }

    // --- brackets ---

    fn bracket_object(
        &mut self,
        count: usize,
        around: bool,
        open: char,
        close: char,
    ) -> Option<Moved> {
        let from = self.cursor;
        let found = self.find_brackets(count, around, open, close);
        if found.is_none() {
            self.cursor = from;
        }
        found
    }

    fn find_brackets(
        &mut self,
        count: usize,
        around: bool,
        open: char,
        close: char,
    ) -> Option<Moved> {
        let (mut old_start, mut old_end) = (self.cursor, self.cursor);
        match self.selected_from() {
            None => {
                self.set_jump();
                if open == '{' {
                    self.skip_indent();
                }
                if self.at(self.cursor) == open {
                    self.cursor.col += 1;
                }
            }
            Some(start) if start < self.cursor => {
                old_start = start;
                self.cursor = start;
            }
            Some(end) => old_end = end,
        }
        // Quotes mean nothing on the way to the start. Without a bracket around the cursor the next one ahead will do.
        let back = |e: &Self, p| e.find_bracket(p, close, open, false, false, false);
        let ahead = |e: &Self, p| e.find_bracket(p, close, open, true, false, false);
        let forward = |e: &Self, p| e.find_bracket(p, open, close, true, false, true);
        let around_cursor = back(self, self.cursor).is_some();
        let mut start = self.cursor;
        for _ in 0..count {
            start = if around_cursor {
                back(self, start)?
            } else {
                ahead(self, start)?
            };
        }
        let mut end = forward(self, start)?;
        let mut whole_lines = false;
        self.cursor = end;
        // Inside: without the brackets, and further out if that is what is selected already.
        if !around {
            loop {
                self.step_char(&mut start);
                whole_lines = end.col == 0;
                let mut p = end;
                self.step_char_back(&mut p);
                self.cursor = p;
                while self.in_blanks() {
                    whole_lines = true;
                    if self.cursor_back() != Step::Inside {
                        break;
                    }
                }
                if self.visual.is_none() {
                    break;
                }
                if start == end {
                    return None;
                }
                // One character is enough, also if it was selected before.
                if start < old_start || old_end < self.cursor || start == self.cursor {
                    break;
                }
                // Nothing was gained, so it is the next bracket further out.
                let mut p = old_start;
                self.step_char_back(&mut p);
                start = back(self, p)?;
                end = forward(self, start)?;
                self.cursor = end;
            }
        }
        if self.visual.is_some() {
            if whole_lines && !self.at_line_end() {
                let mut p = self.cursor;
                self.step(&mut p);
                self.cursor = p;
            }
            return self.found(start, true, Some('v'));
        }
        let mut inclusive = false;
        if whole_lines {
            self.cursor_on();
        } else if start <= self.cursor {
            inclusive = true;
        } else {
            self.cursor = start;
        }
        self.found(start, inclusive, None)
    }

    /// Whether the cursor is in the blanks a line starts with, and not on the text behind them.
    fn in_blanks(&self) -> bool {
        indent_len(self.line(self.cursor.line)) > self.cursor.col
    }

    /// Goes from an indent to the text behind it.
    fn skip_indent(&mut self) {
        while indent_len(self.line(self.cursor.line)) > self.cursor.col {
            let mut p = self.cursor;
            let step = self.step(&mut p);
            self.cursor = p;
            if step != Step::Inside {
                break;
            }
        }
    }

    // --- tags ---

    fn tag_object(&mut self, count: usize, around: bool) -> Option<Moved> {
        let from = self.cursor;
        let found = self.find_tags(count, around);
        if found.is_none() {
            self.cursor = from;
        }
        found
    }

    fn find_tags(&mut self, count: usize, mut around: bool) -> Option<Moved> {
        let (mut old_start, mut old_end) = (self.cursor, self.cursor);
        if self.visual.is_none() {
            self.step_char_back(&mut old_end);
        }
        match self.selected_from() {
            None => {
                self.set_jump();
                self.skip_indent();
                if self.in_tag(false) {
                    self.go_to_char('>', true);
                } else if self.in_tag(true) {
                    self.go_to_char('<', false);
                    let mut p = self.cursor;
                    self.step_back(&mut p);
                    self.cursor = p;
                    old_end = p;
                }
            }
            Some(start) if start < self.cursor => {
                old_start = start;
                self.cursor = start;
            }
            Some(end) => old_end = end,
        }
        let mut from = self.cursor;
        let mut wanted = count;
        let (mut start, mut end);
        loop {
            start = from;
            for _ in 0..wanted {
                start = self.open_tag_before(start)?;
            }
            // Each try may read the whole text.
            let name = self.tag_name(start)?.to_string();
            end = self.close_tag_after(start, &name);
            let far = end.map_or(self.last(), |p| p.line) - start.line + 1;
            if !self.charge(far * crate::EACH) {
                return None;
            }
            let Some(at) = end.filter(|p| *p >= old_end) else {
                // A tag without an end, such as <br>.
                (from, wanted) = (start, 1);
                continue;
            };
            self.cursor = at;
            if around {
                self.go_to_char('>', true);
                break;
            }
            let on_line_start = at.col == 0;
            if !on_line_start || self.visual.is_some() {
                let mut p = at;
                self.step_back(&mut p);
                self.cursor = p;
            }
            let last = self.cursor;
            (start, self.cursor) = (self.behind_tag(start), last);
            if self.visual.is_some() && start == old_start && last == old_end {
                (around, from, wanted) = (true, old_start, count);
                continue;
            }
            break;
        }
        let nothing = self.cursor < start;
        let before_line = !around && end.is_some_and(|p| p == self.cursor);
        if nothing {
            self.cursor = start;
        }
        self.found(start, !nothing && !before_line, Some('v'))
            .map(|m| Moved {
                fixed_end: true,
                ..m
            })
    }

    /// The place behind a tag. A > between quotes does not end it, and one that never ends counts as text.
    fn behind_tag(&self, start: Pos) -> Pos {
        let mut p = start;
        let mut in_quotes = false;
        while self.step(&mut p) != Step::Stop {
            match self.at(p) {
                '"' | '\'' => in_quotes = !in_quotes,
                '>' if !in_quotes => {
                    self.step(&mut p);
                    return p;
                }
                _ => {}
            }
        }
        start
    }

    fn go_to_char(&mut self, c: char, forward: bool) {
        while self.at(self.cursor) != c {
            let mut p = self.cursor;
            let step = if forward {
                self.step(&mut p)
            } else {
                self.step_back(&mut p)
            };
            self.cursor = p;
            if step == Step::Stop {
                break;
            }
        }
    }

    /// Whether the cursor is on a tag, one that opens or one that closes.
    fn in_tag(&self, closing: bool) -> bool {
        let line = self.line(self.cursor.line);
        let mut col = self.cursor.col;
        while char_at(line, col) != '<' {
            if col == 0 {
                return false;
            }
            col = before(line, col);
            if char_at(line, col) == '>' {
                return false;
            }
        }
        let mut p = Pos {
            line: self.cursor.line,
            col,
        };
        let slash = char_at(line, col + 1) == '/';
        if closing || slash {
            return closing && slash;
        }
        // <br/> has no inside.
        let mut last = '\0';
        loop {
            if self.step(&mut p) == Step::Stop {
                return false;
            }
            let c = self.at(p);
            if c == '>' {
                return last != '/';
            }
            last = c;
        }
    }

    /// The name of the tag that opens at a place.
    fn tag_name(&self, p: Pos) -> Option<&str> {
        let rest = self.line(p.line).get(p.col + 1..)?;
        let end = rest.find(|c| c == '>' || is_blank(c)).unwrap_or(rest.len());
        (end > 0).then(|| &rest[..end])
    }

    /// Whether a tag that wants an end opens at this <.
    fn opens_tag(&self, p: Pos) -> bool {
        let line = self.line(p.line);
        let rest = &line[p.col + 1..];
        let stops = |c: char| is_blank(c) || matches!(c, '>' | '/' | '!');
        let len = rest.find(stops).unwrap_or(rest.len());
        len > 0
            && match rest[len..].chars().next() {
                None | Some('>') => true,
                Some(c) => {
                    is_blank(c)
                        && self.tag_closes(
                            Pos {
                                col: p.col + 1 + len,
                                ..p
                            },
                            false,
                            &mut None,
                        )
                }
            }
    }

    /// Whether a tag goes on from the blank behind its name to a > without a / in front. found is the > that an earlier call saw, or MAX
    /// if there was none, so that a text of many tags without one is read once.
    fn tag_closes(&self, blank: Pos, over_lines: bool, found: &mut Option<Pos>) -> bool {
        let end = found.filter(|p| *p > blank).unwrap_or_else(|| {
            let mut lines = (blank.line..=self.last()).filter_map(|line| {
                let from = if line == blank.line { blank.col } else { 0 };
                let col = from + self.line(line).get(from..)?.find('>')?;
                Some(Pos { line, col })
            });
            lines.next().unwrap_or(Pos {
                line: MAX,
                col: MAX,
            })
        });
        *found = Some(end);
        if end.line == MAX {
            return false;
        }
        let mut first = blank;
        self.step(&mut first);
        let line = self.line(end.line);
        let last = line[..end.col].chars().next_back();
        first == end
            || (last != Some('/') && (last.is_some() || over_lines))
            || line[end.col + 1..].starts_with('>')
    }

    /// Whether a tag that closes starts at this <. Its > is in the same line or further down.
    fn closes_tag(&self, p: Pos) -> bool {
        let line = self.line(p.line);
        line[p.col..].starts_with("</") && line[p.col..].contains('>')
    }

    /// The tag before a place that is open there.
    fn open_tag_before(&self, from: Pos) -> Option<Pos> {
        let mut depth = 0;
        let mut end = from.col;
        for line in (1..=from.line).rev() {
            let text = self.line(line);
            if line < from.line {
                end = text.len();
            }
            while let Some(col) = text.get(..end).and_then(|t| t.rfind('<')) {
                let p = Pos { line, col };
                if self.opens_tag(p) {
                    if depth == 0 {
                        return Some(p);
                    }
                    depth -= 1;
                } else if self.closes_tag(p) {
                    depth += 1;
                }
                end = col;
            }
        }
        None
    }

    /// The end of the tag that opens at a place.
    fn close_tag_after(&self, from: Pos, name: &str) -> Option<Pos> {
        let mut depth = 0;
        let mut found = None;
        let whole_word = name.chars().next_back().is_some_and(is_word);
        for line in from.line..=self.last() {
            let text = self.line(line);
            let mut col = if line == from.line { from.col + 1 } else { 0 };
            while let Some(n) = text.get(col..).and_then(|t| t.find('<')) {
                col += n;
                let p = Pos { line, col };
                let rest = &text[col + 1..];
                let behind = |s: &str| {
                    let same = s.get(..name.len())?.to_lowercase() == name.to_lowercase();
                    same.then(|| s[name.len()..].chars().next().unwrap_or('\n'))
                };
                if let Some(rest) = rest.strip_prefix('/') {
                    if behind(rest) == Some('>') {
                        if depth == 0 {
                            return Some(p);
                        }
                        depth -= 1;
                    }
                } else if whole_word
                    && let Some(c) = behind(rest)
                    && (c == '>'
                        || (is_blank(c) || c == '\n')
                            && self.tag_closes(
                                Pos {
                                    line,
                                    col: col + 1 + name.len(),
                                },
                                true,
                                &mut found,
                            ))
                {
                    depth += 1;
                }
                col += 1;
            }
        }
        None
    }

    // --- quotes ---

    fn quote_object(&mut self, count: usize, around: bool, quote: u8) -> Option<Moved> {
        let line = self.line(self.cursor.line);
        let bytes = line.as_bytes();
        let byte = |i: usize| bytes.get(i).copied().unwrap_or(0);
        let cursor = self.cursor.col;
        let other = self.selected_from();
        if other.is_some_and(|p| p.line != self.cursor.line) {
            return None;
        }
        // The two ends of a selection, and whether it is just what is between two quotes, or holds a quote.
        let (first, last) =
            other.map_or((cursor, cursor), |p| (p.col.min(cursor), p.col.max(cursor)));
        let cursor_last = other.is_some() && cursor == last;
        let inside =
            other.is_some() && first > 0 && byte(first - 1) == quote && byte(last + 1) == quote;
        let holds_quote =
            other.is_some() && bytes[first..(last + 1).min(bytes.len())].contains(&quote);

        let (mut start, mut end) = if other.is_some() && byte(cursor) == quote {
            self.next_quotes(cursor, quote, cursor_last)?
        } else if other.is_some() || byte(cursor) == quote {
            let near = match other {
                None => cursor,
                Some(_) if cursor_last => next_quote(line, cursor, quote, false)?,
                Some(_) => previous_quote(line, cursor, quote, false),
            };
            quotes_around(line, near, quote)?
        } else {
            let mut start = previous_quote(line, cursor, quote, true);
            if byte(start) != quote {
                start = next_quote(line, start, quote, false)?;
            }
            (start, next_quote(line, start + 1, quote, true)?)
        };
        let blank = |i: usize| is_blank(byte(i) as char);
        if around {
            if blank(end + 1) {
                while blank(end + 1) {
                    end += 1;
                }
            } else {
                while start > 0 && blank(start - 1) {
                    start -= 1;
                }
            }
        }
        let with_quotes = around || count > 1 || inside;
        if !with_quotes {
            start += 1;
        }
        // The place behind the last character that is taken.
        let behind = if with_quotes {
            end + len_at(line, end)
        } else {
            end
        };
        let here = |col| Pos { col, ..self.cursor };
        let (start_at, behind_at) = (here(start), here(behind));
        let last_at = here(before(line, behind));
        let Some((mode, old)) = self.visual else {
            let to_line_end = with_quotes && behind >= line.len();
            self.cursor = behind_at;
            return self.found(start_at, to_line_end, None);
        };
        let touches =
            |a: usize, b: Option<usize>| byte(a) == quote || b.is_some_and(|b| byte(b) == quote);
        let mut from = old;
        if other.is_none() || cursor_last {
            if other.is_none()
                || !holds_quote && (inside || !touches(old.col, old.col.checked_sub(1)))
            {
                from = start_at;
            }
            self.cursor = last_at;
        } else {
            if inside || !holds_quote && !touches(old.col, Some(old.col + 1)) {
                from = last_at;
            }
            self.cursor = start_at;
        }
        let by_char = Some(if mode == 'V' { 'v' } else { mode });
        self.found(from, true, by_char)
    }

    /// The string beside a selection whose end is on a quote.
    fn next_quotes(&self, at: usize, quote: u8, forward: bool) -> Option<(usize, usize)> {
        let line = self.line(self.cursor.line);
        let is_quote = |i: usize| line.as_bytes().get(i) == Some(&quote);
        if forward {
            let start = next_quote(line, at + 1, quote, false)?;
            // Or it was on the first quote of one.
            Some(match next_quote(line, start + 1, quote, true) {
                Some(end) => (start, end),
                None => (at, start),
            })
        } else {
            let end = previous_quote(line, at, quote, false);
            if !is_quote(end) {
                return None;
            }
            let start = previous_quote(line, end, quote, true);
            Some(if is_quote(start) {
                (start, end)
            } else {
                (end, at)
            })
        }
    }
}

/// The string around a place, counted from the start of the line.
fn quotes_around(line: &str, at: usize, quote: u8) -> Option<(usize, usize)> {
    let mut from = 0;
    loop {
        let start = next_quote(line, from, quote, false).filter(|s| *s <= at)?;
        let end = next_quote(line, start + 1, quote, true)?;
        if at <= end {
            return Some((start, end));
        }
        from = end + 1;
    }
}

/// The next quote from a byte on. escapes leaves out those behind a backslash.
fn next_quote(line: &str, from: usize, quote: u8, escapes: bool) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut col = from;
    while *bytes.get(col)? != quote {
        if escapes && bytes[col] == b'\\' {
            col += 1;
            if col >= bytes.len() {
                return None;
            }
        }
        col += len_at(line, col);
    }
    Some(col)
}

/// The quote before a byte, or the start of the line if there is none.
fn previous_quote(line: &str, from: usize, quote: u8, escapes: bool) -> usize {
    let bytes = line.as_bytes();
    let mut col = from;
    while col > 0 {
        col = before(line, col);
        let slashes = if escapes {
            bytes[..col]
                .iter()
                .rev()
                .take_while(|b| **b == b'\\')
                .count()
        } else {
            0
        };
        if slashes % 2 == 1 {
            col -= slashes;
        } else if bytes[col] == quote {
            break;
        }
    }
    col
}
