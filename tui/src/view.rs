//! What the screen shows: the text, the status line, and the line of messages.

use crate::look::{Look, Part};
use crate::screen::{Grid, Style};
use rustvim_engine::{Editor, cells};
use std::ops::Range;
use std::time::Instant;

const BLOCK: u8 = 2;
const UNDERLINE: u8 = 4;
const BAR: u8 = 6;
/// The wanted column after $.
const TO_THE_END: usize = 2147483647;

pub enum Message {
    Info(String),
    Error(String),
}

/// What is drawn beside the editor itself.
pub struct Facts<'a> {
    pub name: &'a str,
    pub changed: bool,
    pub message: Option<&'a Message>,
}

/// How long the piece of the mode takes to its new width and colour.
const MOVE: f64 = 0.2;

pub struct View {
    look: Look,
    /// The first line and the first column that are seen, from 0.
    top: usize,
    left: usize,
    /// Both from before a line after a colon, since a :s shows its match elsewhere while it is typed.
    before: Option<(usize, usize)>,
    width: usize,
    mode: &'static str,
    /// The width and the colour of its piece: at the start of the motion, now, and at its end.
    from: [f64; 4],
    piece: [f64; 4],
    to: [f64; 4],
    since: Instant,
}

impl View {
    pub fn new() -> View {
        let look = Look::new();
        let piece = shape_of(look, "NORMAL");
        View {
            look,
            from: piece,
            piece,
            to: piece,
            since: Instant::now(),
            top: 0,
            left: 0,
            before: None,
            width: 0,
            mode: "NORMAL",
        }
    }

    /// Call it after every key, since what a mode is called can depend on the one before.
    pub fn follow(&mut self, editor: &Editor) {
        let selected = editor.selection().map(|s| s.mode);
        self.mode = match (editor.mode(), selected) {
            ("c", _) => "COMMAND",
            (_, Some('v')) => "VISUAL",
            (_, Some('V')) => "V-LINE",
            (_, Some(_)) => "V-BLOCK",
            ("i", _) => "INSERT",
            // The engine says R while r waits too. Only that waits for a key without having read a control key.
            ("R", _) => match editor.unfinished_command() {
                keys if keys.is_empty() || keys.starts_with('^') => "REPLACE",
                _ => self.mode,
            },
            ("niI", _) => "(INSERT)",
            ("niR", _) => "(REPLACE)",
            _ => "NORMAL",
        };
    }

    pub fn moves(&self) -> bool {
        self.piece != self.to
    }

    /// Fast at first, then settling. The mode has changed already, only its piece is on the way.
    fn step(&mut self) {
        let to = shape_of(self.look, self.mode);
        if to != self.to {
            (self.from, self.to, self.since) = (self.piece, to, Instant::now());
        }
        let left = (1.0 - self.since.elapsed().as_secs_f64() / MOVE).max(0.0);
        self.piece = match left {
            0.0 => to, // exactly, or it would never be there
            _ => std::array::from_fn(|i| to[i] - (to[i] - self.from[i]) * left.powi(4)),
        };
    }

    /// The picture, and the cursor in it with its shape.
    pub fn draw(
        &mut self,
        (width, height): (usize, usize),
        editor: &Editor,
        facts: &Facts,
    ) -> (Grid, (usize, usize, u8)) {
        self.step();
        let mut grid = Grid::new(width, height);
        let rows = height.saturating_sub(2);
        let (line, byte) = editor.cursor();
        let text = &editor.lines()[line - 1];
        let (first, size) = place(text, byte);
        // On a tab the cursor stands on its last column, and on the first while typing, or while selecting to the left.
        let ahead = editor.selection().is_none_or(|s| s.start < s.cursor);
        let at_end =
            text[byte..].starts_with('\t') && !matches!(self.mode, "INSERT" | "REPLACE") && ahead;
        let column = if at_end { first + size - 1 } else { first };
        (self.top, self.left) = self.before.take().unwrap_or((self.top, self.left));
        if editor.command_line().is_some() {
            self.before = Some((self.top, self.left));
        }
        if self.top.abs_diff(line - 1) >= 2 * rows {
            self.top = (line - 1).saturating_sub(rows / 2); // after a jump the lines around are of use
        }
        self.top = scrolled(self.top, rows, line - 1, 1);
        self.top = self.top.min(editor.lines().len().saturating_sub(rows)); // no empty rows for nothing
        if self.width != width {
            (self.width, self.left) = (width, 0);
        }
        self.left = scrolled(self.left, width, column, if at_end { 1 } else { size });
        self.lines(&mut grid, rows, editor);
        if height > 1 {
            let command = editor.unfinished_command();
            self.status(
                &mut grid,
                height - 2,
                (line, column + 1),
                &command,
                editor,
                facts,
            );
        }
        let y = height.saturating_sub(1);
        if let Some(typed) = editor.command_line() {
            let skip = (columns(&typed) + 1).saturating_sub(width);
            let x = grid.text(y, 0..width, skip, &typed, |at, _| match at {
                0 => self.look.of(Part::Sign),
                _ => Style::default(),
            });
            return (grid, (x.min(width.saturating_sub(1)), y, BAR));
        }
        let (text, part) = match (editor.message(), facts.message) {
            (Some(text), _) => (text, Part::Error),
            (_, Some(Message::Error(text))) => (text.as_str(), Part::Error),
            (_, Some(Message::Info(text))) => (text.as_str(), Part::Info),
            _ => ("", Part::Info),
        };
        grid.text(y, 0..width, 0, text, |_, _| self.look.of(part));
        let shape = match self.mode {
            "INSERT" => BAR,
            "REPLACE" => UNDERLINE,
            _ => BLOCK,
        };
        let y = (line - 1 - self.top).min(y);
        (grid, (column - self.left, y, shape))
    }

    fn status(
        &self,
        grid: &mut Grid,
        y: usize,
        (line, column): (usize, usize),
        command: &str,
        editor: &Editor,
        facts: &Facts,
    ) {
        let width = grid.width;
        let look = self.look;
        let ground = look.of(Part::Ground);
        grid.fill(y, 0..width, ground);
        let place = format!("  {line}:{column} ");
        let changed = if facts.changed { " [+]" } else { "" };
        let recording = editor.recording();
        let recording = recording.map_or(String::new(), |name| format!("  recording @{name}"));
        let [end, r, g, b] = self.piece.map(|n| n.round());
        let end = (end as usize).max(columns(self.mode) + 1); // the word is whole at once
        let piece = look.piece((r as u8, g as u8, b as u8));
        grid.fill(y, 0..end, piece);
        grid.text(y, 1..end, 0, self.mode, |_, _| piece);
        let right = width.saturating_sub(place.len()).max(end);
        grid.text(y, right..width, 0, &place, |_, _| look.of(Part::Place));
        let command_end = right;
        let right = right.saturating_sub(columns(command)).max(end);
        grid.text(y, right..command_end, 0, command, |_, _| ground);
        // The name gives way first, from its front, since its end says more.
        let room = right.saturating_sub(end + 4 + changed.len() + recording.len());
        let (mut x, size) = (end + 2, columns(facts.name));
        let skip = if size > room { size - room + 1 } else { 0 };
        let base = facts.name.rfind('/').map_or(0, |at| at + 1);
        let name = |at, _| look.of(if at < base { Part::Less } else { Part::Name });
        if skip > 0 {
            x = grid.text(y, x..right, 0, "\u{2026}", |_, _| look.of(Part::Less));
        }
        if room > 0 {
            x = grid.text(y, x..right, skip, facts.name, name);
        }
        x = grid.text(y, x..right, 0, changed, |_, _| look.of(Part::Changed));
        x = grid.text(y, x..right, 0, &recording, |_, _| look.of(Part::Recording));
        let lines = match editor.lines().len() {
            1 => "  1 line".to_string(),
            n => format!("  {n} lines"),
        };
        if x + lines.len() < right && command.is_empty() {
            let from = right - lines.len();
            grid.text(y, from..right, 0, &lines, |_, _| look.of(Part::Less));
        }
    }

    /// The text that is seen, with what is selected on its own ground.
    fn lines(&self, grid: &mut Grid, rows: usize, editor: &Editor) {
        let width = grid.width;
        let selection = editor.selection();
        let mode = selection.map_or(' ', |s| s.mode);
        let (first, last) = selection.map_or(((0, 0), (0, 0)), |s| {
            (s.start.min(s.cursor), s.start.max(s.cursor))
        });
        let side = |(line, byte): (usize, usize)| {
            let line = editor.lines().get(line.wrapping_sub(1));
            line.map_or((0, 0), |line| place(line, byte))
        };
        let (a, b) = (side(first), side(last));
        let block = a.0.min(b.0)..match editor.wanted_column() {
            TO_THE_END => usize::MAX,
            _ => (a.0 + a.1).max(b.0 + b.1),
        };
        for (y, text) in editor.lines().iter().skip(self.top).take(rows).enumerate() {
            let line = self.top + y + 1;
            let style = |byte: usize, columns: Range<usize>| {
                let selected = (first.0..=last.0).contains(&line)
                    && match mode {
                        ' ' => false,
                        'V' => true,
                        'v' => (first..=last).contains(&(line, byte)),
                        _ => {
                            byte < text.len()
                                && columns.start < block.end
                                && block.start < columns.end
                        }
                    };
                if selected {
                    self.look.of(Part::Selected)
                } else {
                    Style::default()
                }
            };
            grid.text(y, 0..width, self.left, text, style);
            // The end of a line is selected too, which shows in an empty one.
            let end = columns(text);
            if mode != ' ' && end >= self.left {
                let x = end - self.left;
                grid.fill(y, x..x + 1, style(text.len(), end..end + 1));
            }
        }
    }
}

/// The width of the piece of a mode and its colour, as numbers that can be on the way to others.
fn shape_of(look: Look, mode: &str) -> [f64; 4] {
    let (r, g, b) = look.lead(mode);
    [columns(mode) as f64 + 2.0, r.into(), g.into(), b.into()]
}

fn columns(text: &str) -> usize {
    cells(text).map(|c| c.2).sum()
}

/// The first column of the character at a byte, and how many it takes. Behind the last one there is room for the cursor.
fn place(line: &str, byte: usize) -> (usize, usize) {
    let mut end = 0;
    for (at, first, size) in cells(line) {
        if at >= byte {
            return (first, size);
        }
        end = first + size;
    }
    (end, 1)
}

/// The first line or column to show, so that the one at a place is seen, with the least that it takes.
fn scrolled(first: usize, room: usize, at: usize, size: usize) -> usize {
    first.clamp((at + size).saturating_sub(room).min(at), at)
}
