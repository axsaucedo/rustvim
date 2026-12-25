//! What the screen shows: the text, the status line, and the line of messages.

use crate::screen::{Grid, Style};
use engine::{Editor, cells};

const BLOCK: u8 = 2;
const UNDERLINE: u8 = 4;
const BAR: u8 = 6;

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

pub struct View {
    /// The first line and the first column that are seen, from 0.
    top: usize,
    left: usize,
    width: usize,
    mode: &'static str,
}

impl View {
    pub fn new() -> View {
        View {
            top: 0,
            left: 0,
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

    /// The picture, and the cursor in it with its shape.
    pub fn draw(
        &mut self,
        (width, height): (usize, usize),
        editor: &Editor,
        facts: &Facts,
    ) -> (Grid, (usize, usize, u8)) {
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
        if self.top.abs_diff(line - 1) >= 2 * rows {
            self.top = (line - 1).saturating_sub(rows / 2); // after a jump the lines around are of use
        }
        self.top = scrolled(self.top, rows, line - 1, 1);
        self.top = self.top.min(editor.lines().len().saturating_sub(rows)); // no empty rows for nothing
        if self.width != width {
            (self.width, self.left) = (width, 0);
        }
        self.left = scrolled(self.left, width, column, if at_end { 1 } else { size });
        for (y, text) in editor.lines().iter().skip(self.top).take(rows).enumerate() {
            grid.text(y, 0..width, self.left, text, |_, _| Style::default());
        }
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
            let x = grid.text(y, 0..width, skip, &typed, |_, _| Style::default());
            return (grid, (x.min(width.saturating_sub(1)), y, BAR));
        }
        let failed = editor.message().map(|m| Message::Error(m.into()));
        if let Some(Message::Info(text) | Message::Error(text)) = failed.as_ref().or(facts.message)
        {
            grid.text(y, 0..width, 0, text, |_, _| Style::default());
        }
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
        let plain = |_: usize, _: std::ops::Range<usize>| Style::default();
        let place = format!("  {line}:{column} ");
        let changed = if facts.changed { " [+]" } else { "" };
        let recording = editor.recording();
        let recording = recording.map_or(String::new(), |name| format!("  recording @{name}"));
        let mode = grid.text(y, 1..width, 0, self.mode, plain) + 1;
        let right = width.saturating_sub(place.len()).max(mode);
        grid.text(y, right..width, 0, &place, plain);
        let right = right.saturating_sub(columns(command)).max(mode);
        grid.text(y, right..width - place.len().min(width), 0, command, plain);
        // The name gives way first, from its front, since its end says more.
        let room = right.saturating_sub(mode + 4 + changed.len() + recording.len());
        let (mut x, size) = (mode + 2, columns(facts.name));
        let skip = if size > room { size - room + 1 } else { 0 };
        if skip > 0 {
            x = grid.text(y, x..right, 0, "\u{2026}", plain);
        }
        if room > 0 {
            x = grid.text(y, x..right, skip, facts.name, plain);
        }
        x = grid.text(y, x..right, 0, changed, plain);
        grid.text(y, x..right, 0, &recording, plain);
    }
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
