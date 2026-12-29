//! Visual mode: selecting, what an operator does to a selection, and typing into a block.

use crate::command::Command;
use crate::insert::Insert;
use crate::motion::Shape;
use crate::operator::{Slice, Span, slice};
use crate::register::Paste;
use crate::text::{MAX, Pos, char_at, columns, indent_len, len_at, width};
use crate::undo::Area;
use crate::{Editor, Key};

/// How large a selection was, for . and for a count in front of v.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Size {
    pub mode: char,
    pub lines: usize,
    /// How many columns, or the last one if it is by character over more than one line. MAX after $.
    pub columns: usize,
    pub count: usize,
}

/// A block that gets the text typed in its first line on the others too.
pub(crate) struct Fill {
    span: Span,
    /// c, I or A
    how: char,
    /// The block in the first line, before anything was typed.
    first: Slice,
    /// How many bytes were behind the place where the typing starts, or in the whole line for c.
    old_len: usize,
    old_indent: usize,
    cursor: Pos,
}

impl Editor {
    // --- selecting ---

    /// v, V and CTRL-V. A count takes that many times what was selected last.
    pub(crate) fn start_visual(&mut self, mode: char, count: usize) {
        let Some(size) = self.last_size.filter(|_| count > 0) else {
            self.visual = Some((mode, self.cursor));
            if count > 1 {
                let key = Key::Char(if mode == 'V' { 'j' } else { 'l' });
                let more = Command {
                    count: count - 1,
                    ..Command::of(key)
                };
                if self.motion(&more, false).is_none() {
                    self.fail();
                }
            }
            return;
        };
        let start = self.cursor;
        let column = self.cursor_column();
        self.visual = Some((size.mode, start));
        if size.mode != 'v' || size.lines > 1 {
            let down = size.lines.saturating_mul(count) - 1;
            self.cursor.line = self.cursor.line.saturating_add(down).min(self.last());
            self.check_cursor();
        }
        let wide = size.columns.saturating_mul(count);
        let want = match size.mode {
            _ if size.columns == MAX => MAX,
            'v' if size.lines > 1 => size.columns,
            'V' => {
                self.want_cursor = true;
                return;
            }
            _ => (column + wide).saturating_sub(1).min(MAX - 1),
        };
        self.want = want;
        self.go_to_column(want);
        self.want_cursor = size.mode == 'v' && size.columns != MAX;
    }

    pub(crate) fn leave_visual(&mut self) {
        if let Some((mode, start)) = self.visual.take() {
            self.marks.visual = Some(self.area(mode, start));
        }
    }

    fn area(&self, mode: char, start: Pos) -> Area {
        Area {
            mode,
            start,
            end: self.cursor,
            want: self.want,
        }
    }

    /// gv, which while selecting trades places with the selection before.
    pub(crate) fn select_again(&mut self) {
        let Some(area) = self
            .marks
            .visual
            .filter(|a| a.start.line > 0 && a.start.line <= self.last() && a.end.line > 0)
        else {
            return self.fail();
        };
        if let Some((mode, start)) = self.visual {
            self.marks.visual = Some(self.area(mode, start));
        }
        self.want = area.want;
        self.visual = Some((area.mode, area.start));
        self.cursor = area.start;
        self.check_cursor();
        self.visual = Some((area.mode, self.cursor));
        self.cursor = area.end;
        self.check_cursor();
    }

    /// o, and O in a block, which goes to the other end of the same line.
    fn swap_ends(&mut self, mode: char, start: Pos, in_line: bool) {
        let old = self.cursor;
        // The screen column of the cursor is not worked out again while it stays.
        let stays = start == old && (!in_line || mode != '\x16');
        self.seen_column = self.seen_column.filter(|_| stays);
        if !in_line || mode != '\x16' {
            self.visual = Some((mode, old));
            self.cursor = start;
            self.want_cursor = true;
            return;
        }
        let (a, b) = (self.block_edges(old), self.block_edges(start));
        let (left, right) = (a.0.min(b.0), a.1.max(b.1));
        let at = |e: &mut Self, line, column| {
            e.cursor.line = line;
            e.go_to_column(column);
            e.cursor
        };
        let mut other = at(self, start.line, left);
        self.want = right;
        if at(self, old.line, right).col == old.col {
            other = at(self, start.line, right);
            self.want = left;
            at(self, old.line, left);
        }
        self.visual = Some((mode, other));
    }

    pub(crate) fn run_visual(&mut self, c: Command, mode: char, start: Pos) {
        if let Some(operator) = c.operator {
            return self.operate_visual(c, operator, mode, start);
        }
        match (c.prefix, c.key) {
            (None, Key::Esc | Key::Ctrl('c')) => {
                self.leave_visual();
                self.check_cursor();
                self.want_cursor = true;
            }
            (None, Key::Char('o' | 'O')) => {
                self.swap_ends(mode, start, c.key == Key::Char('O'));
            }
            (None, Key::Char(new @ ('v' | 'V'))) => self.change_mode(mode, new, start),
            (None, Key::Ctrl('v' | 'q')) => self.change_mode(mode, '\x16', start),
            (Some('g'), Key::Char('v')) => self.select_again(),
            (Some('g'), Key::Char('n' | 'N')) => {
                self.select_match(&c);
            }
            (None, Key::Char('m')) => self.set_mark(c.arg),
            (None, Key::Char('q')) => self.record_macro(c.arg),
            (None, Key::Char('@')) if mode == 'V' => self.play_on_lines(c.arg, start),
            (None, Key::Char('Q')) if mode == 'V' => {
                self.play_on_lines(self.macros.recorded, start);
            }
            (None, Key::Char('@')) => self.play(c.arg, c.count.max(1)),
            (None, Key::Char('Q')) => self.play_recorded(c.count.max(1)),
            (None, Key::Char(key @ ('*' | '#'))) => {
                self.search_selected(key == '*', c.count.max(1), mode, start);
            }
            (None | Some('g' | 'z' | '[' | ']'), Key::Char('p' | 'P')) => {
                self.paste_over(c, mode);
            }
            _ => {
                if self.motion(&c, false).is_none() {
                    self.fail();
                }
            }
        }
    }

    fn change_mode(&mut self, old: char, new: char, start: Pos) {
        if new == old {
            self.leave_visual();
            self.check_cursor();
        } else {
            self.visual = Some((new, start));
        }
    }

    // --- operators ---

    fn operate_visual(&mut self, c: Command, operator: char, mode: char, start: Pos) {
        if operator == '=' {
            self.leave_visual();
            self.check_cursor();
            self.want_cursor = true;
            return self.fail();
        }
        let old_want = self.want;
        // An upper-case key takes whole lines, but in a block only the end of each line.
        let mut wide = mode;
        match c.key {
            Key::Char('C' | 'D') if mode == '\x16' && c.prefix.is_none() => {
                (self.want, self.want_cursor) = (MAX, false);
            }
            Key::Char('S' | 'R') if c.prefix.is_none() => wide = 'V',
            Key::Char('C' | 'D' | 'X' | 'Y' | 'A' | 'I')
                if c.prefix.is_none() && mode != '\x16' =>
            {
                wide = 'V';
            }
            _ => {}
        }
        self.leave_visual();
        // Whole lines start at the line start if that is the end that did not move.
        let start = if wide == 'V' {
            Pos { col: 0, ..start }
        } else {
            start
        };
        let (from, to) = (start.min(self.cursor), start.max(self.cursor));
        let span = self.selected(wide, from, to, None);
        let columns = if self.want == MAX {
            MAX
        } else if wide == '\x16' {
            span.right + 1 - span.left
        } else {
            self.edges.1 = self.block_edges(to).1;
            if from.line == to.line {
                self.edges.0 = self.block_edges(from).0;
                self.edges.1 + 1 - self.edges.0
            } else {
                self.edges.1
            }
        };
        let size = Size {
            mode: wide,
            lines: to.line - from.line + 1,
            columns,
            count: c.count,
        };
        self.last_size = Some(size);
        if operator != 'y' && operator != 'z' {
            self.remember_sized(c, Some(size));
        }
        self.run_on(c, operator, span, to, old_want);
    }

    /// Does an operator again on as much text from the cursor on.
    pub(crate) fn repeat_visual(&mut self, mut c: Command, size: Size) {
        let Some(operator) = c.operator else { return };
        let (from, old_want) = (self.cursor, self.want);
        let column = self.cursor_column();
        self.remember_sized(c, Some(size));
        self.visual = Some((size.mode, from));
        self.cursor.line = (from.line + size.lines - 1).min(self.last());
        if size.columns == MAX || size.mode == 'v' {
            self.want = match size.mode {
                // Past the second column Neovim's sum overflows, and it goes to the line start.
                'v' if size.columns == MAX && size.lines == 1 && column > 1 => 0,
                _ if size.columns == MAX => MAX,
                _ if size.lines > 1 => size.columns,
                _ => column + size.columns - 1,
            };
            self.go_to_wanted_column();
        }
        self.check_cursor();
        self.seen_column = self.seen_column.filter(|(at, _)| *at == self.cursor);
        let to = self.cursor;
        c.count = size.count;
        let span = self.selected(size.mode, from.min(to), from.max(to), Some(size.columns));
        self.visual = None;
        self.run_on(c, operator, span, from.max(to), old_want);
    }

    /// The span of a selection between two places. columns is the width of a block that . takes again.
    pub(crate) fn selected(
        &mut self,
        mode: char,
        from: Pos,
        to: Pos,
        columns: Option<usize>,
    ) -> Span {
        let mut span = Span {
            start: from,
            end: to,
            inclusive: true,
            visual: true,
            ..Span::default()
        };
        self.cursor = from;
        match mode {
            'v' => {
                let line = self.line(to.line);
                if to.col >= line.len() {
                    span.inclusive = false;
                    if to.line < self.last() {
                        span.end = Pos {
                            line: to.line + 1,
                            col: 0,
                        };
                    }
                } else {
                    span.end.col += len_at(line, to.col) - 1;
                }
            }
            'V' => {
                span.shape = Shape::Lines;
                span.end.col = self.line(to.line).len();
            }
            _ => {
                span.shape = Shape::Block;
                self.square(&mut span, columns);
                span.end.col += len_at(self.line(span.end.line), span.end.col).max(1) - 1;
            }
        }
        span
    }

    /// last is the end of the selection as it was, and old_want the wanted column.
    fn run_on(&mut self, c: Command, operator: char, mut span: Span, last: Pos, old_want: usize) {
        if matches!(operator, '<' | '>' | 'J' | 'j') && span.shape == Shape::Chars {
            // For whole lines the line end does not count as the next line.
            (span.end, span.inclusive) = (last, true);
        }
        let same = span.start == span.end;
        span.empty = span.shape != Shape::Lines
            && same
            && (!span.inclusive
                || matches!(operator, 'y' | 'z')
                    && self.at(span.end) == '\0'
                    && self.at_line_end());
        let yanks = matches!(operator, 'y' | 'z');
        if yanks {
            self.trims = operator == 'z';
        }
        // Neovim says so when it takes more than two lines, and looks at the cursor while that is still behind the end of the line.
        let seen = (yanks && span.lines() > 2 && self.at_line_end()).then(|| self.cursor_column());
        self.last_inclusive = true;
        let count = c.count.max(1);
        match operator {
            'z' => self.apply('y', c.register, span, count),
            'J' | 'j' => {
                let lines = span.lines().max(2);
                if span.start.line + lines - 1 > self.last() {
                    self.fail();
                } else {
                    self.join(lines, operator == 'J', true, true);
                }
            }
            'r' => self.replace_selected(span, c),
            '+' => self.add_selected(span, last.line, c),
            'I' | 'A' => self.insert_beside(operator, span, last, count),
            _ => self.apply(operator, c.register, span, count),
        }
        self.last_shape = span.shape;
        if span.shape == Shape::Lines && matches!(operator, 'd' | '<' | '>') {
            self.go_to_column(old_want);
        }
        self.want_cursor = seen.is_none();
        self.want = seen.unwrap_or(self.want);
    }

    // --- r ---

    fn replace_selected(&mut self, mut span: Span, c: Command) {
        let Some(new) = c.arg.filter(|_| !self.empty && !span.empty) else {
            return;
        };
        self.save(span.start.line - 1, span.end.line + 1);
        if span.shape == Shape::Lines {
            span.start.col = 0;
        }
        // The line end is not a character that it replaces.
        let to_line_end = !span.inclusive && span.end.col == 0;
        if span.shape == Shape::Chars && to_line_end {
            span.end.line -= 1;
            span.end.col = self.line(span.end.line).len();
        }
        let mut end = span.end;
        if span.shape == Shape::Block {
            end.line = self.replace_block(&span, new, c.literal);
        } else {
            for line in span.start.line..=span.end.line {
                let len = self.line(line).len();
                let from = if line == span.start.line {
                    span.start.col
                } else {
                    0
                };
                let to = if line == span.end.line {
                    span.stop().min(len)
                } else {
                    len
                };
                let mut text = self.line(line)[..from.min(len)].to_string();
                let mut at = from;
                while at < to {
                    at += len_at(self.line(line), at);
                    text.push(new);
                }
                if line == span.end.line {
                    end.col = text.len().saturating_sub(usize::from(!to_line_end));
                }
                text.push_str(&self.line(line)[at.min(len)..]);
                self.set_line(line, text);
            }
        }
        self.cursor = span.start;
        self.check_cursor();
        self.changed(span.start.line, span.start.col);
        (self.marks.start, self.marks.end) = (span.start, end);
    }

    /// Fills a block with a character, or cuts its lines there for a line end. Returns the last line of it.
    fn replace_block(&mut self, span: &Span, new: char, literal: bool) -> usize {
        let cuts = matches!(new, '\r' | '\n') && !literal;
        let (mut line, mut last) = (span.start.line, span.end.line);
        while line <= last {
            let mut s = slice(self.tab, self.line(line), span, 'r');
            if s.len > 0 {
                let text = self.line(line);
                let mut size = span.right + 1 - span.left;
                if s.short {
                    size = size.saturating_sub(span.right + 1 - s.end_column);
                }
                if width(self.tab, new, 0) > 1 && !new.is_ascii_control() {
                    s.after += usize::from(size % 2 == 1 && !s.short);
                    size /= 2;
                }
                let head = text[..s.col].to_string() + &" ".repeat(s.before);
                let tail = text[s.col + s.len..].to_string();
                if cuts {
                    self.set_line(line, head);
                    self.add_line(line, tail);
                    // As in Neovim, the marks of the next line stay.
                    self.move_marks(line + 2, MAX, Some(1), 0);
                    line += 1;
                    last += 1;
                } else {
                    let after = if s.short { 0 } else { s.after };
                    let fill = new.to_string().repeat(size) + &" ".repeat(after);
                    self.set_line(line, head + &fill + if s.short { "" } else { &tail });
                }
            }
            line += 1;
        }
        last
    }

    // --- p ---

    /// Deletes the selection and puts a register in its place. . does only the delete again.
    fn paste_over(&mut self, c: Command, mode: char) {
        let name = c.register;
        // The delete may write to the register, so it is read first.
        self.registers.fetch(name);
        let register = self.registers.get(name).cloned();
        let delete = Command {
            operator: Some('d'),
            whole: true,
            prefix: None,
            key: Key::Char('d'),
            // Only the plain P leaves the registers alone.
            register: (c.key == Key::Char('P') && c.prefix.is_none()).then_some('_'),
            ..c
        };
        let start = self.visual.map_or(self.cursor, |(_, p)| p);
        self.run_visual(delete, mode, start);
        let empty = self.empty;
        let by_line = mode == 'V';
        if by_line {
            self.go_to_column(0);
        }
        let mut how = crate::command::paste_of(c);
        let below = !how.before;
        // Behind the end of the line or of the text there is nothing to put it in front of.
        how.before = if by_line {
            self.cursor.line >= self.marks.start.line
        } else {
            self.cursor.col >= self.marks.start.col
        };
        how.over = Some(mode);
        how.below_block = mode == '\x16' && below;
        if name == Some('.') {
            self.visual = Some((mode, start));
        }
        self.paste_text(name, register, c.count.max(1), how);
        if self.message.is_some() {
            self.visual = None;
        }
        if let Some(area) = &mut self.marks.visual {
            (area.start, area.end) = (self.marks.start, self.marks.end);
        }
        if empty && self.line(self.last()).is_empty() {
            // Neovim does not save this line for undo.
            let (cursor, last) = (self.cursor, self.last());
            if last > 1 {
                self.cursor.line = last;
                self.remove_lines(1, false);
                self.cursor = cursor;
                if cursor.line == last {
                    self.cursor.line -= 1;
                    self.go_to_column(MAX);
                }
            }
            self.changed(self.last() + 1, 0);
        }
    }

    /// The lines that a text of one line goes to when it takes the place of a selection.
    pub(crate) fn lines_pasted_over(&self, how: Paste) -> usize {
        let last = self
            .marks
            .visual
            .map_or(0, |a| a.start.line.max(a.end.line));
        if how.over.is_some() {
            last.min(self.last()).max(self.cursor.line)
        } else {
            self.cursor.line
        }
    }

    /// Makes room for whole lines in place of a selection. Returns whether they go in front of the cursor line.
    pub(crate) fn split_for_lines(&mut self, how: Paste) -> bool {
        let mut before = how.before;
        if how.over == Some('v') {
            self.save_cursor_line();
            let line = self.cursor.line;
            let text = self.line(line);
            let mut col = self.cursor.col;
            if !before {
                col += len_at(text, col);
            }
            let (head, tail) = (text[..col].to_string(), text[col..].to_string());
            self.add_line(line, tail);
            self.set_line(line, head);
            self.move_marks(line + 1, MAX, Some(1), 0);
            before = false;
        }
        if how.below_block {
            if let Some(area) = self.marks.visual {
                self.cursor = area.end;
                self.cursor.line = self.cursor.line.min(self.last());
            }
            before = false;
        }
        (self.marks.start, self.marks.end) = (self.cursor, self.cursor);
        before
    }

    // --- typing into a block ---

    /// I and A: types in front of the selection or behind it, and in a block on every line.
    fn insert_beside(&mut self, how: char, span: Span, last: Pos, count: usize) {
        self.cursor = span.start;
        if span.shape != Shape::Block {
            if how == 'A' {
                self.cursor = last;
                self.check_cursor();
                let line = self.line(self.cursor.line);
                // Neovim goes behind the character only if the two ends are in different columns, as far as it knows them.
                if self.edges.0 != self.edges.1 {
                    self.cursor.col += len_at(line, self.cursor.col);
                }
            }
            return self.enter_insert_beside(None, count);
        }
        let line = span.start.line;
        let mut first = slice(self.tab, self.line(line), &span, how);
        let text = self.line(line);
        let behind = first.col + if how == 'A' { first.len } else { 0 };
        let mut fill = Fill {
            span,
            how,
            first,
            old_len: text.len() - behind.min(text.len()),
            old_indent: indent_len(text),
            cursor: self.cursor,
        };
        if how == 'A' {
            self.cursor.col = self.cursor.col.max(behind.min(text.len()));
            if first.short && !span.to_line_end {
                self.save_cursor_line();
                self.splice(self.cursor, 0, &" ".repeat(first.after));
                self.cursor.col += first.after;
                first.len += first.after;
                fill.first = first;
            }
        }
        fill.cursor = self.cursor;
        self.enter_insert_beside(Some(fill), count);
    }

    /// Unlike other commands that type, these go back to the insert that CTRL-O left.
    fn enter_insert_beside(&mut self, fill: Option<Fill>, count: usize) {
        let back = self.back.take();
        self.enter_insert_after(fill, false, count);
        if let Some(insert) = &mut self.insert {
            insert.back = back;
        }
    }

    /// Notes a block whose text c took out, before the new text is typed.
    pub(crate) fn fill_for_change(&self, span: Span) -> Fill {
        let text = self.line(span.start.line);
        Fill {
            span,
            how: 'c',
            first: Slice {
                col: self.cursor.col,
                ..Slice::default()
            },
            old_len: text.len(),
            old_indent: indent_len(text),
            cursor: self.cursor,
        }
    }

    /// Puts what was typed in the first line of a block into the others.
    pub(crate) fn fill_block(&mut self, fill: Fill, insert: &Insert) {
        if fill.how == 'c' {
            self.fill_changed(&fill);
        } else {
            self.fill_beside(fill, insert);
        }
    }

    fn fill_changed(&mut self, fill: &Fill) {
        let span = fill.span;
        let line = span.start.line;
        if span.end.line == line {
            return;
        }
        let text = self.line(line);
        let (mut col, mut old_len) = (fill.first.col, fill.old_len);
        if col > fill.old_indent {
            // An indent that was typed is not part of it.
            let indent = indent_len(text);
            col = (col + indent).saturating_sub(fill.old_indent);
            old_len = (old_len + indent).saturating_sub(fill.old_indent);
        }
        let len = text.len().saturating_sub(old_len);
        let Some(typed) = text.get(col..col + len).filter(|t| !t.is_empty()) else {
            return;
        };
        let typed = typed.to_string();
        let last = span.end.line.min(self.last());
        if !self.charge(typed.len().saturating_mul(last - line)) {
            return self.stop();
        }
        for other in line + 1..=last {
            let s = slice(self.tab, self.line(other), &span, 'c');
            if !s.short {
                self.lines[other - 1].insert_str(s.col, &typed);
            }
        }
        self.check_cursor();
        self.changed(line + 1, 0);
    }

    fn fill_beside(&mut self, fill: Fill, insert: &Insert) {
        let Fill {
            mut span,
            mut how,
            mut first,
            ..
        } = fill;
        let line = span.start.line;
        // Where the typing started, also if a backspace went before that or a cursor key started it again.
        let from = insert.stop;
        if from.line != line {
            return;
        }
        let text = self.line(line);
        let mut old_len = fill.old_len as isize;
        let indent = indent_len(text);
        let indented = insert.start.col > fill.old_indent && indent > fill.old_indent;
        if indented {
            first.col += indent - fill.old_indent;
        }
        if !span.to_line_end && !indented {
            let column = columns(self.tab, text, from.col).0;
            let shift = column as isize - span.left as isize;
            if how == 'I' && span.start.col != from.col {
                (span.start.col, span.left) = (from.col, column);
                old_len -= shift;
            } else if how == 'A' && span.start.col >= from.col {
                (span.start.col, span.left) = (from.col, column);
                old_len += first.len as isize - shift;
                how = 'I';
            }
        }
        span.right = span.right.max(span.left);
        let mut now = slice(self.tab, text, &span, how);
        if !span.to_line_end || now.len < first.len {
            if how == 'A' {
                old_len += now.len as isize - first.len as isize;
                if now.after > 0 {
                    now.len = now.len.saturating_sub(1);
                }
            }
            (first.col, first.len) = (now.col, now.len);
        }
        let mut at = first.col;
        let mut moved = 0;
        if how == 'A' {
            at += first.len;
            if span.to_line_end
                && fill.cursor.line == insert.start.line
                && fill.cursor.col > insert.start.col
            {
                moved = fill.cursor.col - insert.start.col;
                at = at.saturating_sub(moved);
                if span.right <= moved {
                    return;
                }
                span.right -= moved + 1;
            }
        }
        let rest = text.get(at.min(text.len())..).unwrap_or("");
        let len = rest.len() as isize - old_len - moved as isize;
        if old_len < 0 || len <= 0 {
            return;
        }
        let Some(typed) = rest.get(..len as usize).map(String::from) else {
            return;
        };
        self.insert_in_block(&span, how, &typed);
        self.cursor.col = span.start.col;
        self.check_cursor();
    }

    /// Puts text in front of a block or behind it, in all its lines but the first.
    fn insert_in_block(&mut self, span: &Span, how: char, typed: &str) {
        let (first, last) = (span.start.line, span.end.line.min(self.last()));
        let each = typed.len() + span.right;
        if !self.charge(each.saturating_mul(last - first)) {
            return self.stop();
        }
        self.save(first, last + 1);
        for line in first + 1..=last {
            let s = slice(self.tab, self.line(line), span, how);
            if s.short && how == 'I' {
                continue;
            }
            // The blanks in front, how wide the tab is that the edge of the block cuts, and where the text goes.
            let (mut spaces, tab, mut at) = if how == 'I' {
                (s.before, s.start_width, s.col)
            } else if s.short {
                let to_edge = (span.right + 1).saturating_sub(s.end_column);
                (if span.to_line_end { 0 } else { to_edge }, 0, s.col + s.len)
            } else {
                let spaces = if s.after > 0 {
                    s.end_width.saturating_sub(s.after)
                } else {
                    0
                };
                (
                    spaces,
                    s.end_width,
                    (s.col + s.len).saturating_sub(usize::from(spaces > 0)),
                )
            };
            let text = self.line(line);
            if spaces > 0 {
                at = crate::text::head(text, at);
            }
            let mut new = text[..at].to_string() + &" ".repeat(spaces) + typed;
            let mut end = new.len();
            let mut rest = at;
            if spaces > 0 && !s.short {
                if char_at(text, at) == '\t' {
                    new.push_str(&" ".repeat(tab.saturating_sub(spaces)));
                    end = at + typed.len() + tab;
                    rest += 1;
                } else {
                    spaces += spaces;
                    end = at + typed.len() + spaces;
                }
            }
            new.push_str(&text[rest..]);
            self.set_line(line, new);
            if line == last {
                self.marks.end = Pos { line, col: end };
            }
        }
        self.changed(first + 1, 0);
    }
}
