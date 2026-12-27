//! What operators do to the text between two places, and joining, opening and indenting lines.

use crate::Editor;
use crate::motion::Shape;
use crate::register::{Register, RegisterKind};
use crate::text::{
    MAX, Pos, before, blanks, char_at, columns, comment_leads, indent_len, is_blank, len_at, width,
};

/// The text an operator works on.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Span {
    pub start: Pos,
    pub end: Pos,
    pub shape: Shape,
    /// Whether the character at the end is part of it.
    pub inclusive: bool,
    pub big: bool,
    pub empty: bool,
    /// The end was at the start of a line and went back to the line before.
    pub adjusted: bool,
    /// v, V or CTRL-V stood in front of the motion.
    pub forced: bool,
    pub visual: bool,
    /// The first and the last screen column of a block, and whether it goes to the end of every line.
    pub left: usize,
    pub right: usize,
    pub to_line_end: bool,
}

impl Span {
    pub fn lines(&self) -> usize {
        self.end.line - self.start.line + 1
    }

    /// The byte behind it in the last line.
    pub fn stop(&self) -> usize {
        self.end.col + usize::from(self.inclusive)
    }
}

/// The part of one line that is in a block. A tab or a wide character on its edge counts as blanks.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Slice {
    pub col: usize,
    pub len: usize,
    pub before: usize,
    pub after: usize,
    /// The line ends in front of the block. To copy, to append and to replace also if it ends in the block.
    pub short: bool,
    /// The screen column behind the slice, and how wide the characters on its two edges are.
    pub end_column: usize,
    pub start_width: usize,
    pub end_width: usize,
}

/// Finds the slice of a line for an operator. To take it out, the blanks are what stays of a tab on the edge. To copy it (y), they are what
/// is copied of it.
pub(crate) fn slice(tab: usize, line: &str, span: &Span, how: char) -> Slice {
    let mut s = Slice::default();
    let (mut at, mut column, mut last_at) = (0, 0, 0);
    let size = (span.right + 1).saturating_sub(span.left);
    while column < span.left && at < line.len() {
        s.start_width = width(tab, char_at(line, at), column);
        column += s.start_width;
        last_at = at;
        at += len_at(line, at);
    }
    (s.end_width, s.end_column) = (s.start_width, column);
    if column < span.left {
        (s.short, s.col) = (true, at);
        if matches!(how, 'y' | 'A') {
            s.after = size;
        }
        return s;
    }
    let mut end = at;
    let over = column - span.left; // of a character that starts in front of the block
    s.before = if over > 0 && how != 'y' {
        s.start_width - over
    } else {
        over
    };
    if column > span.right {
        // The block is inside one character.
        match how {
            'y' => s.before = size,
            'I' => s.after = over,
            'A' => {
                s.before += size;
                s.after = s.start_width.saturating_sub(s.before);
            }
            _ => s.after = column - span.right - 1,
        }
    } else {
        let mut last_end = end;
        while column <= span.right && end < line.len() {
            last_end = end;
            s.end_width = width(tab, char_at(line, end), column);
            column += s.end_width;
            end += len_at(line, end);
        }
        s.end_column = column;
        if column > span.right {
            s.after = column - span.right - 1;
            if how == 'y' && s.after > 0 {
                s.after = s.end_width - s.after;
                if end != at {
                    end = last_end;
                }
            }
        } else if matches!(how, 'y' | 'A' | 'r') {
            s.short = true;
            if how == 'A' {
                s.after = span.right + 1 - column;
            }
        }
    }
    if how != 'y' && s.before > 0 {
        at = last_at;
    }
    (s.col, s.len) = (at, end - at);
    s
}

impl Editor {
    /// Runs an operator. The cursor is at the start of the span. amount is for a shift of a selection.
    pub(crate) fn apply(
        &mut self,
        operator: char,
        register: Option<char>,
        span: Span,
        amount: usize,
    ) {
        match operator {
            'd' => self.delete(register, span, false),
            'c' => self.change(register, span),
            'y' => {
                if register != Some('_') {
                    let text = self.copy(&span);
                    self.registers.yank(register, text);
                    self.mark_yank(&span);
                }
                self.check_cursor();
            }
            '<' | '>' => self.shift(span, operator == '<', amount),
            how => self.fold(span, how),
        }
    }

    /// The text of a span as a register holds it.
    pub(crate) fn copy(&self, span: &Span) -> Register {
        let (start, end) = (span.start, span.end);
        let lines = &self.lines[start.line - 1..end.line];
        match span.shape {
            Shape::Lines => Register {
                kind: RegisterKind::Lines,
                lines: lines.to_vec(),
            },
            Shape::Block => {
                let mut wide = span.right.saturating_sub(span.left);
                if span.to_line_end {
                    wide = wide.saturating_sub(1);
                }
                let cut = |line: &String| {
                    let s = slice(self.tab, line, span, 'y');
                    let (text, after) = (
                        &line[s.col..s.col + s.len],
                        if self.trims { 0 } else { s.after },
                    );
                    let text = if self.trims {
                        text.trim_end_matches(is_blank)
                    } else {
                        text
                    };
                    " ".repeat(s.before) + text + &" ".repeat(after)
                };
                Register {
                    kind: RegisterKind::Block(wide + 1),
                    lines: lines.iter().map(cut).collect(),
                }
            }
            Shape::Chars
                if start.col == 0
                    && end.col == 0
                    && !span.inclusive
                    && !span.visual
                    && lines.len() > 1 =>
            {
                Register {
                    kind: RegisterKind::Lines,
                    lines: lines[..lines.len() - 1].to_vec(),
                }
            }
            Shape::Chars => {
                let mut lines = lines.to_vec();
                let last = lines.len() - 1;
                let stop = span.stop().min(lines[last].len());
                lines[last].truncate(stop);
                let from = start.col.min(lines[0].len());
                lines[0].drain(..from);
                Register {
                    kind: RegisterKind::Chars,
                    lines,
                }
            }
        }
    }

    fn mark_yank(&mut self, span: &Span) {
        (self.marks.start, self.marks.end) = (span.start, span.end);
        let whole = span.shape == Shape::Chars
            && span.start.col == 0
            && span.end.col == 0
            && !span.inclusive
            && !span.visual;
        if span.shape == Shape::Lines {
            (self.marks.start.col, self.marks.end.col) = (0, MAX);
        } else if whole && span.lines() > 1 {
            self.marks.end = Pos {
                line: span.end.line,
                col: MAX,
            };
        } else if !span.inclusive {
            let mut end = span.end;
            self.step_char_back(&mut end);
            self.marks.end = end;
        }
    }

    /// for_change leaves an empty line where whole lines were, to type into.
    fn delete(&mut self, register: Option<char>, span: Span, for_change: bool) {
        if self.empty {
            return;
        }
        if span.empty {
            return self.save_cursor_line();
        }
        if span.shape != Shape::Lines
            && span.lines() == 1
            && !for_change
            && self.line(span.start.line).is_empty()
        {
            return;
        }
        if register != Some('_') {
            let text = self.copy(&span);
            self.registers.delete(
                register,
                text,
                span.shape == Shape::Lines || span.lines() > 1 || span.big,
            );
        }
        let line = self.cursor.line;
        match span.shape {
            Shape::Block => self.delete_block(&span),
            Shape::Lines if for_change => {
                if span.lines() > 1 {
                    self.cursor.line += 1;
                    self.remove_lines(span.lines() - 1, true);
                    self.cursor.line = line;
                }
                self.save_cursor_line();
                self.go_to_text(true);
                self.cut_line(false);
                if span.lines() > 1 {
                    self.forget_line();
                }
            }
            Shape::Lines => {
                self.remove_lines(span.lines(), true);
                self.go_to_text(false);
                self.forget_line();
            }
            Shape::Chars if span.lines() == 1 => {
                self.save_cursor_line();
                self.delete_bytes(span.stop().saturating_sub(span.start.col), true);
            }
            Shape::Chars => {
                self.save(line - 1, line + span.lines());
                self.cut_line(true);
                let cursor = self.cursor;
                self.cursor.line += 1;
                self.remove_lines(span.lines() - 2, false);
                self.cursor = Pos {
                    line: line + 1,
                    col: 0,
                };
                self.delete_bytes(span.stop(), true);
                self.cursor = cursor;
                self.join(2, false, false, false);
            }
        }
        self.marks.start = span.start;
        self.marks.end = if span.shape == Shape::Block {
            Pos {
                line: span.end.line,
                col: span.start.col,
            }
        } else {
            span.start
        };
    }

    fn delete_block(&mut self, span: &Span) {
        self.save(span.start.line - 1, span.end.line + 1);
        for line in span.start.line..=span.end.line {
            let s = slice(self.tab, self.line(line), span, 'd');
            if s.len == 0 {
                continue;
            }
            if line == span.start.line {
                self.cursor.col = s.col + s.before;
            }
            let mut text = self.line(line).to_string();
            text.replace_range(s.col..s.col + s.len, &" ".repeat(s.before + s.after));
            self.set_line(line, text);
        }
        self.check_cursor();
        self.changed(self.cursor.line, self.cursor.col);
    }

    /// Takes out bytes at the cursor. on_char keeps the cursor on a character if the line ends there now.
    pub(crate) fn delete_bytes(&mut self, count: usize, on_char: bool) {
        let Pos { line, col } = self.cursor;
        let text = self.line(line);
        if col >= text.len() || count == 0 {
            return;
        }
        let count = count.min(text.len() - col);
        if col + count == text.len() && col > 0 && on_char && self.back.is_none() {
            self.cursor.col = before(text, col);
        }
        self.splice(Pos { line, col }, count, "");
    }

    /// Takes out the rest of the line from the cursor on.
    fn cut_line(&mut self, on_char: bool) {
        let Pos { line, col } = self.cursor;
        let rest = self.line(line).len() - col;
        self.splice(self.cursor, rest, "");
        if on_char && col > 0 {
            self.cursor.col -= 1;
        }
    }

    fn change(&mut self, register: Option<char>, span: Span) {
        let back = self.back.take();
        let col = if span.shape == Shape::Lines {
            0
        } else {
            span.start.col
        };
        if self.empty {
            self.save_cursor_line();
        } else {
            self.delete(register, span, true);
        }
        if col > self.cursor.col && !self.line(self.cursor.line).is_empty() {
            self.cursor.col += len_at(self.line(self.cursor.line), self.cursor.col);
        }
        self.back = back;
        let block = (span.shape == Shape::Block).then(|| self.fill_for_change(span));
        self.enter_insert_after(block, span.shape == Shape::Lines, 1);
    }

    fn fold(&mut self, mut span: Span, how: char) {
        self.save(span.start.line - 1, span.end.line + 1);
        let mut changed = false;
        if span.shape == Shape::Block {
            for line in span.start.line..=span.end.line {
                let s = slice(self.tab, self.line(line), &span, 'y');
                changed |= self.change_case(line, s.col, s.col + s.len, how);
            }
            if changed {
                self.changed(span.start.line, 0);
            }
        } else {
            if span.shape == Shape::Lines {
                span.start.col = 0;
                span.end.col = self.line(span.end.line).len().saturating_sub(1);
            } else if !span.inclusive {
                span.end = self.back_one(span.end);
            }
            for line in span.start.line..=span.end.line.max(span.start.line) {
                let from = if line == span.start.line {
                    span.start.col
                } else {
                    0
                };
                let len = self.line(line).len();
                let to = if line == span.end.line {
                    (span.end.col + 1).max(span.end.col + len_at(self.line(line), span.end.col))
                } else {
                    len
                };
                changed |= self.change_case(line, from, to.min(len), how);
            }
            if changed {
                self.changed(span.start.line, span.start.col);
            }
        }
        (self.marks.start, self.marks.end) = (span.start, span.end);
        self.check_cursor();
    }

    fn back_one(&self, p: Pos) -> Pos {
        if p.col > 0 {
            Pos {
                col: before(self.line(p.line), p.col),
                ..p
            }
        } else if p.line > 1 {
            Pos {
                line: p.line - 1,
                col: self.line(p.line - 1).len(),
            }
        } else {
            p
        }
    }

    fn shift(&mut self, span: Span, left: bool, amount: usize) {
        // Each step of a shift is one tab.
        if !left && !self.charge(amount.saturating_mul(span.lines())) {
            return self.stop();
        }
        self.save(span.start.line - 1, span.end.line + 1);
        for line in span.start.line..=span.end.line {
            if self.line(line).is_empty() {
                continue;
            }
            if span.shape == Shape::Block {
                self.shift_block(line, &span, left, amount);
            } else {
                let indent = self.indent(line);
                self.set_indent(
                    line,
                    if left {
                        indent.saturating_sub(self.tab * amount)
                    } else {
                        indent + self.tab * amount
                    },
                );
            }
        }
        self.cursor.line = span.start.line;
        if span.shape != Shape::Block {
            self.go_to_wanted_column();
        }
        self.marks.start = span.start;
        self.marks.end = Pos {
            line: span.end.line,
            col: self.line(span.end.line).len().saturating_sub(1),
        };
        self.changed(span.start.line, 0);
    }

    /// Moves what is right of the left edge of a block. Only blanks there can go.
    fn shift_block(&mut self, line: usize, span: &Span, left: bool, amount: usize) {
        let text = self.line(line);
        let s = slice(self.tab, text, span, '>');
        if s.short {
            return;
        }
        let total = self.tab * amount;
        let new = if left {
            let start = s.col;
            let gap = indent_len(&text[start..]);
            let from = columns(self.tab, text, start).0;
            let to = if start + gap < text.len() {
                columns(self.tab, text, start + gap).0
            } else {
                columns(self.tab, text, MAX).1
            };
            // Only the blanks behind the left edge of the block can go.
            let stop = to - total.min(to - from.max(span.left).min(to));
            // Blanks that stay as they are, and then spaces for the rest of a tab.
            let (mut at, mut column) = (start, from);
            while at < start + gap {
                let next = column + width(self.tab, char_at(text, at), column);
                if next > stop {
                    break;
                }
                (at, column) = (at + 1, next);
            }
            text[..at].to_string() + &" ".repeat(stop - column) + &text[start + gap..]
        } else {
            let column = columns(self.tab, text, s.col).0;
            let gap = indent_len(&text[s.col..]);
            let free = columns(self.tab, text, s.col + gap).0.max(column) - column;
            let free = if s.col + gap >= text.len() {
                columns(self.tab, text, MAX).1 - column
            } else {
                free
            };
            let to = column + free + total;
            // Tabs as far as they go, also in place of the blanks in front of the block.
            let start = text[..s.col].trim_end_matches(is_blank).len();

            let mut fill = String::new();
            let mut at = columns(self.tab, text, start).0;
            while at / self.tab < to / self.tab && !self.spaces {
                fill.push('\t');
                at = (at / self.tab + 1) * self.tab;
            }
            text[..start].to_string() + &fill + &" ".repeat(to - at) + &text[s.col + gap..]
        };
        self.set_line(line, new);
    }

    // --- indent ---

    /// The width of the blanks a line starts with.
    pub(crate) fn indent(&self, line: usize) -> usize {
        let text = self.line(line);
        text[..indent_len(text)]
            .chars()
            .fold(0, |at, c| at + width(self.tab, c, at))
    }

    /// Changes the blanks a line starts with and puts the cursor behind them, if it is that line.
    pub(crate) fn set_indent(&mut self, line: usize, columns: usize) {
        let new = blanks(self.tab, self.spaces, columns);
        let old = indent_len(self.line(line));
        if self.line(line)[..old] != new {
            self.lines[line - 1].replace_range(..old, &new);
            self.empty = false;
        }
        if line == self.cursor.line {
            self.cursor.col = new.len();
        }
    }

    // --- joining and opening lines ---

    /// Joins the next lines to the cursor line. blanks puts one between them in place of the indent.
    pub(crate) fn join(&mut self, count: usize, with_blank: bool, save: bool, marks: bool) {
        let line = self.cursor.line;
        if save {
            self.save(line - 1, line + count);
        }
        let texts = self.lines[line - 1..line - 1 + count].to_vec();
        // Only J and gJ know about comments, and they are the ones that set the marks.
        let leads = if marks {
            comment_leads(&texts, with_blank)
        } else {
            vec![0; count]
        };
        let mut all = String::new();
        let mut col = 0;
        let mut moves = Vec::new(); // for the marks: where each line starts and how many blanks it lost
        let mut last = '\0';
        for (i, (text, lead)) in texts.iter().zip(leads).enumerate() {
            let mut part = &text[lead..];
            col = all.len();
            if with_blank && i > 0 {
                part = part.trim_start_matches(is_blank);
                if !part.is_empty() && !part.starts_with(')') && !all.is_empty() && !is_blank(last)
                {
                    all.push(' ');
                }
            }
            moves.push((
                col,
                (text.len() - part.len()) as isize - (all.len() - col) as isize,
            ));
            last = part.chars().next_back().unwrap_or('\0');
            all.push_str(part);
        }
        for (i, (at, removed)) in moves.into_iter().enumerate().rev() {
            self.move_marks_in_line(line + i, line, at as isize - removed, removed);
        }
        if marks {
            self.marks.start = Pos {
                line,
                col: texts[0].len(),
            };
            self.marks.end = Pos {
                line,
                col: all.len(),
            };
        }
        self.set_line(line, all);
        self.changed(line, texts[0].len());
        self.remove_lines_at(line + 1, count - 1);
        self.cursor = Pos { line, col };
        self.check_cursor();
        self.want_cursor = true;
    }

    fn remove_lines_at(&mut self, line: usize, count: usize) {
        if count > 0 {
            self.cursor = Pos { line, col: 0 };
            self.remove_lines(count, false);
        }
    }

    /// Adds a line below or above the cursor line with the same indent, and the text behind the cursor while typing. The cursor goes to it.
    pub(crate) fn open_line(&mut self, below: bool, given_indent: Option<usize>) {
        let line = self.cursor.line;
        self.forget_line();
        let typing = self.insert.is_some();
        let text = self.line(line);
        let cut = if typing { self.cursor.col } else { text.len() };
        let (head, tail) = text.split_at(cut);
        let indent = given_indent.unwrap_or_else(|| {
            head[..indent_len(head)]
                .chars()
                .fold(0, |at, c| at + width(self.tab, c, at))
        });
        let gap = if typing { indent_len(tail) } else { 0 };
        let (head, rest) = (head.to_string(), tail[gap..].to_string());
        let lost: String = tail[..gap].into();
        // An indent that nothing was typed after goes away.
        let drops_indent = below
            && self
                .insert
                .as_mut()
                .is_some_and(|i| std::mem::take(&mut i.auto_indent));
        let indent_text = blanks(self.tab, self.spaces, indent);
        if let Some(insert) = &mut self.insert
            && insert.replace
        {
            insert.replaced.push(lost);
            insert
                .replaced
                .extend(vec![String::new(); indent_text.len()]);
        }
        let new_line = if below { line + 1 } else { line };
        self.add_line(
            new_line - 1,
            indent_text.clone() + if typing { &rest } else { "" },
        );
        self.move_marks(new_line, MAX, Some(1), 0);
        if typing {
            let head = if drops_indent {
                head.trim_end_matches(is_blank).to_string()
            } else {
                head
            };
            self.set_line(line, head);
            self.changed(line, cut);
        } else {
            self.changed(new_line, 0);
        }
        if let Some(insert) = &mut self.insert {
            insert.auto_indent = true;
        }
        self.cursor = Pos {
            line: new_line,
            col: indent_text.len(),
        };
    }

    /// The character in the line below or above that is in the same screen column.
    pub(crate) fn char_beside(&self, below: bool) -> Option<char> {
        let line = if below {
            self.cursor.line + 1
        } else {
            self.cursor.line - 1
        };
        let text = self.lines.get(line.wrapping_sub(1))?;
        let column = self.cursor_column();
        let col = crate::text::at_column(self.tab, text, column, true);
        (col < text.len()).then(|| char_at(text, col))
    }
}
