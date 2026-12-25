//! Setting marks and going to them.

use crate::Editor;
use crate::motion::{BIG, LINES, Moved};
use crate::text::{MAX, Pos};
use crate::undo::Area;

impl Editor {
    /// m and a letter, or one of the marks that commands set.
    pub(crate) fn set_mark(&mut self, name: Option<char>) {
        let here = self.cursor;
        match name {
            Some(c @ 'a'..='z') => self.marks.named[c as usize - 'a' as usize] = here,
            Some(c @ 'A'..='Z') => self.marks.kept[c as usize - 'A' as usize] = here,
            Some('\'' | '`') => {
                self.set_jump();
                // It counts although the cursor has not moved.
                self.marks.old_jump = Pos::default();
            }
            Some('[') => self.marks.start = here,
            Some(']') => self.marks.end = here,
            Some(side @ ('<' | '>')) => {
                let area = self.marks.visual.get_or_insert(Area {
                    mode: 'v',
                    start: Pos::default(),
                    end: Pos::default(),
                    want: 0,
                });
                *(if side == '<' {
                    &mut area.start
                } else {
                    &mut area.end
                }) = here;
            }
            _ => self.fail(),
        }
    }

    /// Goes to a mark, or to the first text of its line. jumps says whether '' comes back.
    pub(crate) fn go_to_mark(
        &mut self,
        name: Option<char>,
        whole: bool,
        jumps: bool,
    ) -> Option<Moved> {
        let name = name.map(|n| if n == '`' { '\'' } else { n });
        self.want_cursor = true;
        let found = match name {
            Some(c @ ('(' | ')')) => self.sentence(c == ')', 1).map(|p| (p.line, p.col)),
            Some(c @ ('{' | '}')) => {
                let from = self.cursor;
                let (jump, old_jump) = (self.marks.jump, self.marks.old_jump);
                self.paragraph(c == '}', 1);
                (self.marks.jump, self.marks.old_jump) = (jump, old_jump);
                let to = std::mem::replace(&mut self.cursor, from);
                Some((to.line, to.col))
            }
            _ => {
                let mut marks = self.marks().into_iter();
                marks.find(|(n, _)| Some(*n) == name).map(|(_, at)| at)
            }
        };
        let Some((line, col)) = found else {
            self.error("Mark not set");
            return None;
        };
        if line > self.last() {
            self.error("Mark has invalid line number");
            return None;
        }
        Some(self.move_to_mark(Pos { line, col }, whole, jumps))
    }

    fn move_to_mark(&mut self, to: Pos, whole: bool, jumps: bool) -> Moved {
        if jumps {
            self.set_jump();
        }
        self.cursor = to;
        self.want_cursor = true;
        if whole {
            self.go_to_text(false);
            return LINES;
        }
        self.check_cursor();
        Moved { big: jumps, ..BIG }
    }

    /// [' and its kind go to the next line with a letter as its mark, and [` to the mark.
    pub(crate) fn next_mark(&mut self, count: usize, forward: bool, whole: bool) -> Option<Moved> {
        let mut at = self.cursor;
        for _ in 0..count {
            let from = match (whole, forward) {
                (false, _) => at,
                (true, forward) => Pos {
                    col: if forward { MAX } else { 0 },
                    ..at
                },
            };
            let marks = self.marks.named.iter().filter(|p| p.line > 0).copied();
            let next = if forward {
                marks.filter(|p| *p > from).min()
            } else {
                marks.filter(|p| *p < from).max()
            };
            let Some(next) = next else { break };
            at = next;
        }
        // Unlike a plain mark, a delete to it is small.
        let moved = self.move_to_mark(at, whole, true);
        Some(Moved {
            big: false,
            ..moved
        })
    }
}
