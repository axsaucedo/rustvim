//! Changing lines, the marks that move with them, and undo.

use crate::text::{MAX, Pos, head};
use crate::{EACH, Editor, fold_case};

/// The last visual area: its mode, where it began, and where the cursor was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Area {
    pub mode: char,
    pub start: Pos,
    pub end: Pos,
    /// The wanted column, which is MAX after $.
    pub want: usize,
}

/// The marks that move with the text. A mark on line 0 is not set.
#[derive(Clone, Debug, Default)]
pub(crate) struct Marks {
    /// a to z
    pub named: [Pos; 26],
    /// '^, '., '[ and ']
    pub insert: Pos,
    pub change: Pos,
    pub start: Pos,
    pub end: Pos,
    /// '' and what it was before the last command
    pub jump: Pos,
    pub old_jump: Pos,
    pub visual: Option<Area>,
}

/// Lines that a change is about to touch: those between top and bottom, as they were.
struct Block {
    top: usize,
    /// None if the block ends with the text.
    bottom: Option<usize>,
    lines: Vec<String>,
}

/// One step that u takes back.
struct Step {
    /// The newest last.
    blocks: Vec<Block>,
    cursor: Pos,
    named: [Pos; 26],
    visual: Option<Area>,
    was_empty: bool,
}

#[derive(Default)]
pub(crate) struct Undo {
    steps: Vec<Step>,
    /// How many steps are done and not undone.
    done: usize,
    /// Whether the newest step still takes changes.
    open: bool,
    /// The number of lines at the last save, if its block grows with the lines that are added.
    grows_from: Option<usize>,
    /// What U puts back: line number, cursor column and text.
    line: Option<(usize, usize, String)>,
}

/// How many steps are kept, the default of 'undolevels'.
const LEVELS: usize = 1000;

impl Editor {
    pub(crate) fn line(&self, line: usize) -> &str {
        &self.lines[line - 1]
    }

    pub(crate) fn last(&self) -> usize {
        self.lines.len()
    }

    // The ways to change a line. They touch no mark and save nothing for undo.

    pub(crate) fn set_line(&mut self, line: usize, text: String) {
        self.lines[line - 1] = text;
        self.empty = false;
    }

    pub(crate) fn add_line(&mut self, after: usize, text: String) {
        // The lines below move up, which is quick but not free.
        self.charge(text.len() + EACH + (self.last() - after) / 8);
        self.lines.insert(after, text);
        self.empty = false;
    }

    /// Puts text in place of some bytes of a line and notes the change.
    pub(crate) fn splice(&mut self, at: Pos, bytes: usize, text: &str) {
        self.lines[at.line - 1].replace_range(at.col..at.col + bytes, text);
        self.empty = false;
        self.changed(at.line, at.col);
    }

    pub(crate) fn changed(&mut self, line: usize, col: usize) {
        self.old_column = None;
        self.text_changed = true;
        self.marks.change = Pos { line, col };
    }

    /// Moves the marks on lines from first to last by an amount, or takes them away if there is none, and the marks below by another.
    pub(crate) fn move_marks(
        &mut self,
        first: usize,
        last: usize,
        amount: Option<isize>,
        below: isize,
    ) {
        let m = &mut self.marks;
        let gone = |p: &mut Pos, keep: bool| {
            if p.line >= first && p.line <= last {
                match amount {
                    Some(n) => p.line = p.line.saturating_add_signed(n),
                    None => p.line = if keep { first.max(2) - 1 } else { 0 },
                }
            } else if p.line > last {
                p.line = p.line.saturating_add_signed(below);
            }
        };
        for p in
            m.named
                .iter_mut()
                .chain([&mut m.insert, &mut m.change, &mut m.jump, &mut m.old_jump])
        {
            gone(p, false);
        }
        for p in &mut self.jumps {
            gone(p, true);
        }
        if let Some(area) = &mut m.visual {
            // These two stay on the line that takes the place of theirs.
            for p in [&mut area.start, &mut area.end] {
                if amount.is_none() && p.line >= first && p.line <= last {
                    p.line = first;
                } else {
                    gone(p, true);
                }
            }
        }
    }

    /// Moves the marks of a line that a join puts behind another one. removed is how many blanks went from its start.
    pub(crate) fn move_marks_in_line(&mut self, line: usize, to: usize, by: isize, removed: isize) {
        let m = &mut self.marks;
        let area = m.visual.iter_mut().flat_map(|a| [&mut a.start, &mut a.end]);
        let all = m
            .named
            .iter_mut()
            .chain([&mut m.insert, &mut m.change, &mut m.jump, &mut m.old_jump])
            .chain(area);
        for p in all.filter(|p| p.line == line) {
            p.line = to;
            if p.col >= MAX {
                continue;
            }
            p.col = if by < 0 && p.col as isize <= -by {
                0
            } else if (p.col as isize) < removed {
                (by + removed).max(0) as usize
            } else {
                p.col.saturating_add_signed(by)
            };
        }
    }

    /// Takes lines out, with their marks. The cursor ends on the line that takes their place.
    pub(crate) fn remove_lines(&mut self, count: usize, save: bool) {
        let first = self.cursor.line;
        if count == 0 {
            return;
        }
        if save {
            let after = if count == self.last() { 2 } else { first };
            self.save_lines(first - 1, first + count, Some(after));
        }
        let mut gone = 0;
        if !self.empty {
            gone = count.min(self.last() + 1 - first);
            self.lines.drain(first - 1..first - 1 + gone);
            if self.lines.is_empty() {
                self.lines.push(String::new());
                self.empty = true;
            }
        }
        self.cursor = Pos {
            line: first.min(self.last()),
            col: 0,
        };
        self.move_marks(first, (first + gone).max(1) - 1, None, -(gone as isize));
        self.changed(first, 0);
    }

    // --- undo ---

    /// Saves the lines between top and bottom, which are about to change, also for U if it is one line.
    pub(crate) fn save(&mut self, top: usize, bottom: usize) {
        if top + 2 == bottom
            && self
                .undo
                .line
                .as_ref()
                .is_none_or(|(line, ..)| *line != bottom - 1)
        {
            let line = bottom - 1;
            let col = if self.cursor.line == line {
                self.cursor.col
            } else {
                0
            };
            self.undo.line = Some((line, col, self.line(line).to_string()));
        }
        self.save_lines(top, bottom, None);
    }

    pub(crate) fn save_cursor_line(&mut self) {
        self.save(self.cursor.line - 1, self.cursor.line + 1);
    }

    /// U cannot take back a line any more.
    pub(crate) fn forget_line(&mut self) {
        self.undo.line = None;
    }

    /// Bottom is where the block ends after the change, if that is known.
    fn save_lines(&mut self, top: usize, bottom: usize, new_bottom: Option<usize>) {
        let count = self.last();
        if !self.undo.open {
            self.undo.steps.truncate(self.undo.done);
            if self.undo.steps.len() == LEVELS {
                self.undo.steps.remove(0);
            }
            self.undo.steps.push(Step {
                blocks: Vec::new(),
                cursor: self.cursor,
                named: self.marks.named,
                visual: self.marks.visual,
                was_empty: self.empty,
            });
            self.undo.done = self.undo.steps.len();
            self.undo.open = true;
            self.undo.grows_from = None;
        } else if bottom - top == 2 {
            // Typing saves the same line again and again. One copy is enough while no line came or went.
            if let Some(found) = self.saved_already(top) {
                if found + 1 < self.undo.steps[self.undo.done - 1].blocks.len() {
                    self.settle_block();
                }
                let blocks = &mut self.undo.steps[self.undo.done - 1].blocks;
                let mut block = blocks.remove(found);
                block.bottom = new_bottom
                    .or(Some(bottom))
                    .filter(|_| new_bottom.is_some() || bottom <= count);
                self.undo.grows_from = (new_bottom.is_none() && bottom <= count).then_some(count);
                blocks.push(block);
                return;
            }
        }
        self.settle_block();
        let lines = self.lines[top..bottom - 1].to_vec();
        self.charge(lines.iter().map(|l| l.len() + EACH).sum());
        self.undo.grows_from = (new_bottom.is_none() && bottom <= count).then_some(count);
        let bottom = new_bottom.or((bottom <= count).then_some(bottom));
        self.undo.steps[self.undo.done - 1]
            .blocks
            .push(Block { top, bottom, lines });
    }

    fn saved_already(&self, top: usize) -> Option<usize> {
        let blocks = &self.undo.steps[self.undo.done - 1].blocks;
        for (i, b) in blocks.iter().enumerate().rev().take(10) {
            let newest = i + 1 == blocks.len();
            let grown = match self.undo.grows_from {
                Some(count) if newest => count != self.last(),
                _ => b.top + b.lines.len() + 1 != b.bottom.unwrap_or(self.last() + 1),
            };
            if grown || (b.lines.len() > 1 && top >= b.top && top + 2 <= b.top + b.lines.len() + 1)
            {
                return None;
            }
            if b.lines.len() == 1 && b.top == top {
                return Some(i);
            }
        }
        None
    }

    /// Works out where the newest block ends now, from the lines that came or went since it was saved.
    fn settle_block(&mut self) {
        let last = self.last();
        if let Some(count) = self.undo.grows_from.take()
            && let Some(b) = self.undo.steps[self.undo.done - 1].blocks.last_mut()
        {
            let bottom = (b.top + b.lines.len() + 1 + last).saturating_sub(count);
            b.bottom = Some(if bottom < 1 || bottom > last {
                b.top + 1
            } else {
                bottom
            });
        }
    }

    /// Ends the step, so that u stops here.
    pub(crate) fn close_step(&mut self) {
        if self.undo.open {
            self.settle_block();
            self.undo.open = false;
        }
    }

    pub(crate) fn undo(&mut self, count: usize) {
        let old_column = (self.cursor, self.cursor_column());
        let count = if self.undo.open { 1 } else { count };
        self.close_step();
        for left in (0..count).rev() {
            if self.undo.done == 0 {
                return self.fail();
            }
            self.undo.done -= 1;
            self.swap_step(self.undo.done, left == 0 || self.undo.done == 0, old_column);
        }
    }

    pub(crate) fn redo(&mut self, count: usize) {
        let old_column = (self.cursor, self.cursor_column());
        self.close_step();
        for left in (0..count).rev() {
            let steps = self.undo.steps.len();
            if self.undo.done == steps {
                return self.fail();
            }
            self.undo.done += 1;
            self.swap_step(
                self.undo.done - 1,
                left == 0 || self.undo.done == steps,
                old_column,
            );
        }
    }

    /// Puts the text of a step in place and keeps what was there, so that doing it again goes back.
    fn swap_step(&mut self, n: usize, final_step: bool, old_column: (Pos, usize)) {
        self.set_jump();
        let blocks = std::mem::take(&mut self.undo.steps[n].blocks);
        let (saved_cursor, was_empty) = (self.undo.steps[n].cursor, self.undo.steps[n].was_empty);
        let (named, visual) = (self.marks.named, self.marks.visual);
        let empty_before = self.empty;
        let mut to_last = false;
        let mut swapped = Vec::with_capacity(blocks.len());
        let mut target: Option<Pos> = None; // where the cursor goes: the topmost line that changed
        self.marks.start = Pos {
            line: self.last(),
            col: 0,
        };
        self.marks.end = Pos::default();
        let block_count = blocks.len();
        for (i, block) in blocks.into_iter().rev().enumerate() {
            let top = block.top;
            let bottom = block.bottom.unwrap_or(self.last() + 1);
            if top > self.last() || top >= bottom || bottom > self.last() + 1 {
                break;
            }
            let (old, new) = (bottom - top - 1, block.lines.len());
            to_last |= bottom > self.last() && old == new && old > 0;
            if target.is_none_or(|t| top < t.line - 1) {
                if (top..=top + new + 1).contains(&saved_cursor.line) {
                    target = Some(saved_cursor);
                } else {
                    let same = block
                        .lines
                        .iter()
                        .zip(&self.lines[top..top + old])
                        .take_while(|(a, b)| a == b)
                        .count();
                    if same == new && target.is_none() && i + 1 == block_count {
                        target = Some(Pos {
                            line: top + 1,
                            col: 0,
                        });
                    } else if same < new {
                        target = Some(Pos {
                            line: top + same + 1,
                            col: 0,
                        });
                    }
                }
            }
            let taken: Vec<String> = self.lines.splice(top..top + old, block.lines).collect();
            if self.lines.is_empty() {
                self.lines.push(String::new());
                self.empty = true;
            } else if old + new > 0 {
                self.empty = false;
            }
            let by = new as isize - old as isize;
            if by != 0 {
                // The marks of the last selection stay on lines that go, other than after a delete.
                let area = self.marks.visual;
                self.move_marks(top + 1, top + old, None, by);
                if let (Some(old_area), Some(new_area)) = (area, &mut self.marks.visual) {
                    let gone = top + 1..=top + old;
                    if gone.contains(&old_area.start.line) {
                        new_area.start.line = old_area.start.line;
                    }
                    if gone.contains(&old_area.end.line) {
                        new_area.end.line = old_area.end.line;
                    }
                }
                for p in [&mut self.marks.start, &mut self.marks.end] {
                    if p.line > top + old {
                        p.line = p.line.saturating_add_signed(by);
                    }
                }
            }
            if old + new > 0 {
                self.changed(top + 1, 0);
            }
            self.marks.start.line = self.marks.start.line.min(top + 1);
            self.marks.end.line =
                self.marks
                    .end
                    .line
                    .max(if new == 0 { top + 1 } else { top + new });
            swapped.push(Block {
                top,
                bottom: Some(top + new + 1),
                lines: taken,
            });
        }
        let last = self.last();
        self.marks.start.line = self.marks.start.line.min(last);
        self.marks.end.line = self.marks.end.line.min(last);
        if let Some(area) = &mut self.marks.visual {
            area.start.line = area.start.line.min(last);
            area.end.line = area.end.line.min(last);
        }

        self.cursor = target.unwrap_or(Pos { line: MAX, col: 0 });
        self.cursor.line = self.cursor.line.min(last);
        if was_empty && self.lines == [""] {
            self.empty = true;
        }
        let step = &mut self.undo.steps[n];
        step.blocks = swapped;
        step.was_empty = empty_before;
        for (i, old) in named.into_iter().enumerate() {
            if step.named[i].line != 0 {
                self.marks.named[i] = step.named[i];
            }
            step.named[i] = old;
        }
        if step.visual.is_some() {
            self.marks.visual = step.visual;
            step.visual = visual;
        }
        if saved_cursor.line + 1 == self.cursor.line {
            self.cursor.line -= 1;
        }
        if saved_cursor.line == self.cursor.line {
            self.cursor.col = saved_cursor.col;
        } else {
            self.go_to_wanted_column();
        }
        // Neovim compares before it moves the cursor from the middle of a character to its start.
        if final_step && self.cursor.col < self.line(self.cursor.line).len() {
            self.check_jump();
        }
        self.check_cursor();
        if to_last && self.cursor == old_column.0 && self.cursor.line > 1 {
            // Neovim forgets to count the columns again here, and the next j or k goes by the old one.
            self.old_column = Some(old_column);
        }
        self.want_cursor = true;
    }

    /// U: puts the line back as it was before the latest changes in it, and is a change itself.
    pub(crate) fn undo_line(&mut self) {
        let Some((line, col, text)) = self
            .undo
            .line
            .take()
            .filter(|(line, ..)| *line <= self.last())
        else {
            return self.fail();
        };
        self.save_lines(line - 1, line + 1, None);
        let old = std::mem::replace(&mut self.lines[line - 1], text);
        self.empty = false;
        self.changed(line, 0);
        let old_col = if self.cursor.line == line {
            self.cursor.col
        } else {
            col
        };
        self.undo.line = Some((line, old_col, old));
        self.cursor = Pos { line, col };
        self.check_cursor();
    }

    /// Puts the cursor on a character, or behind the last one while typing.
    pub(crate) fn check_cursor(&mut self) {
        self.cursor.line = self.cursor.line.clamp(1, self.last());
        let line = &self.lines[self.cursor.line - 1];
        self.cursor.col = if self.cursor.col < line.len() {
            head(line, self.cursor.col)
        } else if self.past_end() || line.is_empty() {
            line.len()
        } else {
            crate::text::before(line, line.len())
        };
    }

    // --- case ---

    /// Changes the case of the characters in some bytes of a line. Says whether anything changed.
    pub(crate) fn change_case(&mut self, line: usize, from: usize, to: usize, how: char) -> bool {
        let text = self.line(line);
        let to = to.min(text.len());
        let new: String = text[from.min(to)..to]
            .chars()
            .map(|c| fold_case(c, how))
            .collect();
        let differs = text[from.min(to)..to] != new;
        if differs {
            self.lines[line - 1].replace_range(from..to, &new);
        }
        differs
    }
}
