//! CTRL-A and CTRL-X: adding to a number, as Neovim does with nrformats=bin,hex.

use crate::command::Command;
use crate::motion::Shape;
use crate::operator::{Span, slice};
use crate::text::{MAX, Pos, len_at};
use crate::{Editor, Key};

fn is_bin(b: u8) -> bool {
    matches!(b, b'0' | b'1')
}

impl Editor {
    /// CTRL-A and CTRL-X in normal mode: the number under the cursor or the next one in the line.
    pub(crate) fn add_command(&mut self, c: Command) {
        self.remember(c);
        // Neovim saves the line before it looks for a number, so a failed one is a step of undo too.
        self.save_cursor_line();
        let (at, amount) = (self.cursor, c.count.max(1) as u64);
        match self.add_to_number(at, None, amount, c.key == Key::Ctrl('x')) {
            Some((start, end)) => {
                self.changed(at.line, 0);
                (self.marks.start, self.marks.end, self.cursor) = (start, end, end);
                self.want_cursor = true;
            }
            None => self.fail(),
        }
    }

    /// CTRL-A and CTRL-X on a selection: the first number in each of its lines. With g each line gets more than the one before.
    pub(crate) fn add_selected(&mut self, span: Span, last_line: usize, c: Command) {
        let (step, to_end) = (c.count.max(1) as u64, self.want == MAX);
        // A selection that takes a line end is saved with the next line, which no number is looked for in.
        self.save(span.start.line - 1, span.end.line + 1);
        let (mut amount, mut first, mut last) = (step, None, None);
        for line in span.start.line..=last_line {
            let text = self.line(line);
            let (mut from, mut stop) = (0, text.len());
            match span.shape {
                Shape::Lines => {}
                Shape::Block => {
                    let s = slice(self.tab, text, &span, 'y');
                    (from, stop) = (s.col, s.col + s.len);
                }
                Shape::Chars => {
                    if line == span.start.line {
                        from = span.start.col;
                    }
                    if line == span.end.line && span.end.col < stop && span.inclusive {
                        stop = span.end.col + len_at(text, span.end.col);
                    }
                }
            }
            let most = if to_end || span.shape == Shape::Lines {
                text.len()
            } else {
                stop
            };
            let at = Pos { line, col: from };
            let subtract = c.key == Key::Ctrl('x');
            if let Some((start, end)) = self.add_to_number(at, Some((stop, most)), amount, subtract)
            {
                (first, last) = (first.or(Some(start)), Some(end));
                if c.prefix == Some('g') {
                    amount += step;
                }
            }
        }
        self.cursor = span.start;
        if span.shape == Shape::Lines {
            self.cursor.col = 0;
        }
        self.check_cursor();
        if let (Some(start), Some(end)) = (first, last) {
            self.changed(span.start.line, 0);
            (self.marks.start, self.marks.end) = (start, end);
        }
    }

    /// Adds to the first number from a place on. A selection gives where the search stops and where the number has to end.
    /// Returns the first and the last byte of the new number.
    pub(crate) fn add_to_number(
        &mut self,
        from: Pos,
        selected: Option<(usize, usize)>,
        amount: u64,
        subtract: bool,
    ) -> Option<(Pos, Pos)> {
        let text = self.line(from.line).to_string();
        let at = |i: usize| text.as_bytes().get(i).copied().unwrap_or(0);
        let digit = |b: u8| b.is_ascii_digit();
        let (mut col, mut negative, mut limit) = (from.col, false, text.len());
        if let Some((stop, most)) = selected {
            while col < stop && !digit(at(col)) {
                col += 1;
            }
            if col >= stop {
                return None;
            }
            negative = col > from.col && at(col - 1) == b'-';
            limit = most;
        } else {
            // Inside 0x1f or 0b101 the number starts at its 0, also from a letter of it.
            let back = |mut c: usize, is: fn(u8) -> bool| {
                while c > 0 && is(at(c)) {
                    c -= 1;
                }
                c
            };
            let leads = |c: usize, x: u8, is: fn(u8) -> bool| {
                c > 0 && at(c) | 32 == x && at(c - 1) == b'0' && is(at(c + 1))
            };
            let hex = |b: u8| b.is_ascii_hexdigit();
            col = back(back(col, is_bin), hex);
            if !leads(col, b'x', hex) {
                col = back(from.col, |b| b.is_ascii_digit());
            }
            if leads(col, b'x', hex) || leads(col, b'b', is_bin) {
                col -= 1;
            } else {
                col = from.col;
                while col < text.len() && !digit(at(col)) {
                    col += 1;
                }
                while col > 0 && digit(at(col - 1)) {
                    col -= 1;
                }
            }
        }
        if !digit(at(col)) {
            return None;
        }
        let mut was_negative = negative;
        // The first byte that is replaced. A minus in front belongs to the number, but in a selection it stays where it is.
        let mut start = col;
        if selected.is_none() && col > 0 && at(col - 1) == b'-' {
            (start, negative) = (col - 1, true);
        }
        let mut end = col;
        let mut base = 10;
        if at(col) == b'0' && col + 2 < limit {
            let hex = at(col + 1) | 32 == b'x' && at(col + 2).is_ascii_hexdigit();
            if hex || at(col + 1) | 32 == b'b' && is_bin(at(col + 2)) {
                (base, end) = (if hex { 16 } else { 2 }, col + 2);
            }
        }
        // A number too large for 64 bits becomes the largest one, whatever is added.
        let mut n = Some(0u64);
        while end < limit.min(text.len())
            && let Some(d) = (at(end) as char).to_digit(base)
        {
            n = n.and_then(|n| n.checked_mul(base as u64)?.checked_add(d as u64));
            end += 1;
        }
        let (mut n, amount) = (n.unwrap_or(u64::MAX), n.map_or(0, |_| amount));
        if base != 10 && negative {
            // The minus in front of 0x1f is only a dash.
            (start, negative, was_negative) = (col, false, false);
        }
        let old = n;
        if subtract != negative {
            n = n.wrapping_sub(amount);
            if base == 10 && n > old {
                (n, negative) = (n.wrapping_neg(), !negative);
            }
        } else {
            n = n.wrapping_add(amount);
            if base == 10 && n < old {
                (n, negative) = (!n, !negative);
            }
        }
        negative &= n != 0 || base != 10;
        if selected.is_some() && was_negative && !negative {
            start = col - 1;
        }
        // The letters keep the case of the last one, and a number that began with 0 keeps its length.
        let upper = text[start..end]
            .bytes()
            .rfind(u8::is_ascii_alphabetic)
            .is_some_and(|b| b.is_ascii_uppercase());
        let mut new = String::new();
        if negative && (selected.is_none() || !was_negative) {
            new.push('-');
        }
        let digits = match base {
            2 if n == 0 => String::new(),
            2 => format!("{n:b}"),
            16 if upper => format!("{n:X}"),
            16 => format!("{n:x}"),
            _ => n.to_string(),
        };
        let mut keep = end - col;
        if base != 10 {
            new.push_str(&text[col..col + 2]);
            keep -= 2;
        }
        if at(col) == b'0' {
            new.push_str(&"0".repeat(keep.saturating_sub(digits.len())));
        }
        new.push_str(&digits);
        let start = Pos { col: start, ..from };
        self.splice(start, end - start.col, &new);
        let last = start.col + new.len() - 1;
        Some((start, Pos { col: last, ..from }))
    }
}
