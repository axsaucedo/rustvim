//! Changing lines, the marks that move with them, and undo.

use crate::register::{Register, RegisterKind};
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
    /// A to Z. They stay when their line goes, and undo leaves them alone.
    pub kept: [Pos; 26],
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

/// A text cut in two at the place that was changed last, so that a change close to it moves few lines. A step can hold a change for each
/// line of a long text.
struct Cut {
    above: Vec<String>,
    /// From the last line up.
    below: Vec<String>,
}

impl Cut {
    fn len(&self) -> usize {
        self.above.len() + self.below.len()
    }

    /// Cuts it behind so many lines.
    fn go(&mut self, top: usize) {
        while self.above.len() > top {
            self.below.extend(self.above.pop());
        }
        while self.above.len() < top {
            self.above.extend(self.below.pop());
        }
    }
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
        if self.cursor >= (Pos { line, col }) {
            self.seen_column = None;
        }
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
        self.each_mark(|line, stays| {
            if (first..=last).contains(line) {
                *line = match amount {
                    Some(n) => line.saturating_add_signed(n),
                    None if stays => first,
                    None => 0,
                };
            } else if *line > last {
                *line = line.saturating_add_signed(below);
            }
        });
    }

    /// Changes the line of every mark that moves with the text. to also learns whether the mark stays when its line goes, and is then on
    /// the line that takes its place.
    fn each_mark(&mut self, to: impl Fn(&mut usize, bool)) {
        let m = &mut self.marks;
        let area = m.visual.iter_mut().flat_map(|a| [&mut a.start, &mut a.end]);
        for p in m.kept.iter_mut().chain(&mut self.jumps).chain(area) {
            to(&mut p.line, true);
        }
        let others = [&mut m.insert, &mut m.change, &mut m.jump, &mut m.old_jump];
        for p in m.named.iter_mut().chain(others) {
            to(&mut p.line, false);
        }
        for line in self.global.iter_mut().flatten() {
            to(line, false);
        }
    }

    /// Takes out the lines that a :g still has to visit, all but the last one, and leaves what a :d on each in turn would leave. One by one
    /// each would move all the lines below it. The first and the last go through :d itself, which sets the cursor and what else it touches.
    pub(crate) fn remove_marked(&mut self, register: Option<char>) {
        let Some(marked) = self.global.as_mut().filter(|m| m.len() > 1) else {
            return;
        };
        let mut last = marked.split_off(marked.len() - 1);
        let mut marked = std::mem::take(marked);
        // The same work as one by one. When it is used up, the :g stops at the next line that is left to it.
        let work = |line: &usize| 2 * EACH + self.lines[*line - 1].len();
        let costs: Vec<usize> = marked.iter().map(work).collect();
        let enough = costs.into_iter().take_while(|cost| self.charge(*cost));
        let mut left = marked.split_off(enough.count());
        left.append(&mut last);
        self.global = Some(left);
        let (mut line, mut gone) = (0, Vec::with_capacity(marked.len()));
        self.lines.retain_mut(|text| {
            line += 1;
            let stays = marked.get(gone.len()) != Some(&line);
            if !stays {
                gone.push(std::mem::take(text));
            }
            stays
        });
        for (i, text) in gone.into_iter().enumerate() {
            let lines = vec![text];
            if register != Some('_') {
                let (kind, lines) = (RegisterKind::Lines, lines.clone());
                self.registers
                    .delete(register, Register { kind, lines }, true);
            }
            let top = marked[i] - i - 1;
            let bottom = Some(top + 1);
            self.undo.steps[self.undo.done - 1]
                .blocks
                .push(Block { top, bottom, lines });
        }
        self.each_mark(|line, stays| {
            let above = marked.partition_point(|m| m < line);
            *line = match marked.get(above) == Some(line) && !stays {
                true => 0,
                false => *line - above,
            };
        });
    }

    /// Moves the marks of a line that a join puts behind another one. removed is how many blanks went from its start.
    pub(crate) fn move_marks_in_line(&mut self, line: usize, to: usize, by: isize, removed: isize) {
        let m = &mut self.marks;
        let area = m.visual.iter_mut().flat_map(|a| [&mut a.start, &mut a.end]);
        let all = m
            .named
            .iter_mut()
            .chain(&mut m.kept)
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
        if top + 2 == bottom {
            self.keep_line(bottom - 1);
        }
        self.save_lines(top, bottom, None);
    }

    /// Keeps a line for U, unless it is the one that is kept already.
    pub(crate) fn keep_line(&mut self, line: usize) {
        if self.undo.line.as_ref().is_none_or(|(old, ..)| *old != line) {
            let col = if self.cursor.line == line {
                self.cursor.col
            } else {
                0
            };
            self.undo.line = Some((line, col, self.line(line).to_string()));
        }
    }

    pub(crate) fn save_cursor_line(&mut self) {
        self.save(self.cursor.line - 1, self.cursor.line + 1);
    }

    /// U cannot take back a line any more.
    pub(crate) fn forget_line(&mut self) {
        self.undo.line = None;
    }

    /// Bottom is where the block ends after the change, if that is known.
    pub(crate) fn save_lines(&mut self, top: usize, bottom: usize, new_bottom: Option<usize>) {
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
        let count = if self.undo.open { 1 } else { count };
        self.close_step();
        for left in (0..count).rev() {
            if self.undo.done == 0 {
                return self.fail();
            }
            self.undo.done -= 1;
            self.swap_step(self.undo.done, left == 0 || self.undo.done == 0);
        }
    }

    pub(crate) fn redo(&mut self, count: usize) {
        self.close_step();
        for left in (0..count).rev() {
            let steps = self.undo.steps.len();
            if self.undo.done == steps {
                return self.fail();
            }
            self.undo.done += 1;
            self.swap_step(self.undo.done - 1, left == 0 || self.undo.done == steps);
        }
    }

    /// Where the cursor goes for a block that takes the place of the old lines: the saved place if it is in it, else the first line that
    /// differs.
    fn place_of_change(block: &Block, old: &[String], saved: Pos, only: bool) -> Option<Pos> {
        let (top, new) = (block.top, block.lines.len());
        if (top..=top + new + 1).contains(&saved.line) {
            return Some(saved);
        }
        let pairs = block.lines.iter().zip(old);
        let same = pairs.take_while(|(a, b)| a == b).count();
        let line = match same < new {
            true => top + same + 1,
            false if only => top + 1,
            false => return None,
        };
        Some(Pos { line, col: 0 })
    }

    /// Puts the text of a step in place and keeps what was there, so that doing it again goes back.
    fn swap_step(&mut self, n: usize, final_step: bool) {
        self.set_jump();
        let blocks = std::mem::take(&mut self.undo.steps[n].blocks);
        let (saved_cursor, was_empty) = (self.undo.steps[n].cursor, self.undo.steps[n].was_empty);
        let (named, visual) = (self.marks.named, self.marks.visual);
        let empty_before = self.empty;
        let mut swapped = Vec::with_capacity(blocks.len());
        let mut target: Option<Pos> = None; // where the cursor goes: the topmost line that changed
        self.marks.start = Pos {
            line: self.last(),
            col: 0,
        };
        self.marks.end = Pos::default();
        let block_count = blocks.len();
        let mut text = Cut {
            above: std::mem::take(&mut self.lines),
            below: Vec::new(),
        };
        for (i, block) in blocks.into_iter().rev().enumerate() {
            let (top, last) = (block.top, text.len());
            let bottom = block.bottom.unwrap_or(last + 1);
            if top > last || top >= bottom || bottom > last + 1 {
                break;
            }
            let (old, new) = (bottom - top - 1, block.lines.len());
            text.go(top);
            let taken: Vec<String> = (0..old).filter_map(|_| text.below.pop()).collect();
            if target.is_none_or(|t| top < t.line - 1) {
                let only = target.is_none() && i + 1 == block_count;
                target = Self::place_of_change(&block, &taken, saved_cursor, only).or(target);
            }
            // The cursor leaves lines that go at the end of the text, and then the change is below it.
            self.cursor.line = self.cursor.line.min((last - old).max(1));
            text.above.extend(block.lines);
            if text.len() == 0 {
                text.above.push(String::new());
                self.empty = true;
            } else if old + new > 0 {
                self.empty = false;
            }
            let by = new as isize - old as isize;
            if by != 0 {
                self.move_marks(top + 1, top + old, None, by);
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
        text.go(text.len());
        self.lines = text.above;
        let last = self.last();
        self.marks.start.line = self.marks.start.line.min(last);
        self.marks.end.line = self.marks.end.line.min(last);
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
