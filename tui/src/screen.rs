//! The terminal: it is taken over and put back here, and a picture of cells goes out as the difference to the one before.

use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use rustvim_engine::Editor;
use signal_hook::{consts::SIGHUP, consts::SIGTERM, iterator::Signals};
use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::AsFd;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The program never changes how wide a tab is, so any editor counts the columns of a text as the one on the screen does.
static COUNTS: LazyLock<Editor> = LazyLock::new(|| Editor::new(""));

/// Each character of a text: its byte offset, its first column and how many columns it takes.
pub fn cells(text: &str) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
    COUNTS.cells(text)
}

pub type Rgb = (u8, u8, u8);

/// None is the terminal's own colour.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Style {
    pub letters: Option<Rgb>,
    pub ground: Option<Rgb>,
    pub bold: bool,
    pub reversed: bool,
}

/// What stands in one column. The second one of a wide character is empty.
#[derive(Clone, PartialEq)]
struct Cell(String, Style);

pub struct Grid {
    pub width: usize,
    pub height: usize,
    cells: Vec<Cell>,
}

impl Grid {
    pub fn new(width: usize, height: usize) -> Grid {
        let cells = vec![Cell(" ".into(), Style::default()); width * height];
        Grid {
            width,
            height,
            cells,
        }
    }

    pub fn fill(&mut self, y: usize, xs: std::ops::Range<usize>, style: Style) {
        for x in xs.start..xs.end.min(self.width) {
            self.set(x, y, " ", style);
        }
    }

    fn set(&mut self, x: usize, y: usize, what: &str, style: Style) {
        if x < self.width && y < self.height {
            self.cells[y * self.width + x] = Cell(what.into(), style);
        }
    }

    /// Draws a line of text in the columns xs, without its first columns. The style is asked for by byte and by the columns that must look
    /// alike. Gives the column behind the text.
    pub fn text(
        &mut self,
        y: usize,
        xs: std::ops::Range<usize>,
        skip: usize,
        text: &str,
        style: impl Fn(usize, std::ops::Range<usize>) -> Style,
    ) -> usize {
        let right = xs.end.min(self.width);
        let mut end = xs.start;
        let mut characters = cells(text).peekable();
        while let Some((at, first, size)) = characters.next() {
            let next = characters.peek().map_or(text.len(), |c| c.0);
            // Where a column of the text stands on the screen, if it does.
            let place = |column: usize| {
                let x = (column + xs.start).checked_sub(skip)?;
                (xs.start..right).contains(&x).then_some(x)
            };
            if first >= skip + right.saturating_sub(xs.start) {
                break;
            }
            if first + size <= skip {
                continue;
            }
            let shown = shown(&text[at..next], size);
            let whole = place(first).is_some() && place(first + size - 1).is_some();
            for i in 0..size {
                let Some(x) = place(first + i) else {
                    continue;
                };
                let columns = if text[at..].starts_with('\t') {
                    first + i..first + i + 1
                } else {
                    first..first + size
                };
                let what = match i {
                    _ if shown.is_ascii() => &shown[i..i + 1],
                    _ if !whole => " ", // half of a wide character
                    0 => &shown,
                    _ => "",
                };
                self.set(x, y, what, style(at, columns));
                end = x + 1;
            }
        }
        end
    }
}

/// A character as it may go to a terminal, in as many columns as the engine counts.
fn shown(character: &str, columns: usize) -> String {
    let c = character.chars().next().unwrap_or(' ');
    match c as u32 {
        9 => " ".repeat(columns),
        n @ (0..32 | 127) => format!("^{}", (n as u8 ^ 64) as char),
        // The engine has the characters from 10ff80 on for bytes that are not UTF-8.
        n @ (0x80..0xa0 | 0x10ff80..) => format!("<{:02x}>", n as u8),
        // The terminal gives them no column of their own, and some turn the direction of what follows.
        0x200b..=0x200f | 0x2028..=0x202e | 0x2060..=0x206f | 0xfeff => "\u{b7}".into(),
        _ => {
            let alone = format!(" {character}");
            // A line can start with a mark that has no letter to stand on.
            if !c.is_ascii() && cells(&alone).count() == 1 {
                alone
            } else {
                character.into()
            }
        }
    }
}

/// Undoes whatever a picture and open() turned on. The unfinished picture comes first.
const LEAVE: &str = "\x1b[?2026l\x1b[0m\x1b[0 q\x1b[?25h\x1b[?2004l\x1b[?1049l";
static TAKEN: AtomicBool = AtomicBool::new(false);

/// How often it is asked whether the terminal is still there.
const LOOK: Duration = Duration::from_millis(500);

/// The terminal while the program has it. Dropping it puts the terminal back.
pub struct Screen {
    last: Grid,
    cursor: Option<(usize, usize, u8)>,
}

impl Screen {
    /// What `last` does is done before the program ends in any way but the usual one.
    pub fn open(last: fn()) -> io::Result<Screen> {
        // The message of a panic is for the main screen, so that comes back before it is printed.
        let print = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            // First, since a terminal that takes no more letters holds up the rest.
            last();
            put_back();
            print(panic);
        }));
        let mut signals = Signals::new([SIGTERM, SIGHUP])?;
        std::thread::spawn(move || {
            if signals.forever().next().is_some() {
                leave(last);
            }
        });
        // Without a controlling terminal no signal says that the terminal is gone, and crossterm then reads its end for ever.
        // It still counts as a terminal, but not even an empty write goes through.
        let mut terminal = File::from(io::stdout().as_fd().try_clone_to_owned()?);
        std::thread::spawn(move || {
            while terminal.write(&[]).is_ok() {
                std::thread::sleep(LOOK);
            }
            leave(last);
        });
        enable_raw_mode()?;
        TAKEN.store(true, Ordering::SeqCst);
        let screen = Screen {
            last: Grid::new(0, 0),
            cursor: None,
        };
        // The second one asks the terminal to mark what is pasted.
        send("\x1b[?1049h\x1b[?2004h")?;
        Ok(screen)
    }

    /// Shows a picture and a cursor of the given shape. What stands there already is not sent again.
    pub fn show(&mut self, grid: Grid, cursor: (usize, usize, u8)) -> io::Result<()> {
        let mut out = String::new();
        if (grid.width, grid.height) != (self.last.width, self.last.height) {
            out.push_str("\x1b[0m\x1b[2J");
            self.last = Grid::new(grid.width, grid.height);
        }
        let (mut at, mut style) = (None, None);
        for (i, cell) in grid.cells.iter().enumerate() {
            if *cell == self.last.cells[i] || cell.0.is_empty() {
                continue;
            }
            if at != Some(i) {
                let _ = write!(out, "\x1b[{};{}H", i / grid.width + 1, i % grid.width + 1);
            }
            if style != Some(cell.1) {
                write_style(&mut out, cell.1);
                style = Some(cell.1);
            }
            out.push_str(&cell.0);
            // Behind other letters a terminal may stand in another column than we think, and behind the last column of a row too.
            at = (cell.0.len() == 1 && (i + 1) % grid.width > 0).then_some(i + 1);
        }
        self.last = grid;
        if out.is_empty() && self.cursor == Some(cursor) {
            return Ok(());
        }
        self.cursor = Some(cursor);
        let (x, y, shape) = cursor;
        send(&format!(
            "\x1b[?2026h{out}\x1b[{};{}H\x1b[{shape} q\x1b[?2026l",
            y + 1,
            x + 1
        ))
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        put_back();
    }
}

/// How long the keys that were read already have to become text.
const LAST_KEYS: Duration = Duration::from_millis(50);

/// Ends the program from beside it, with nothing saved.
fn leave(last: fn()) -> ! {
    std::thread::sleep(LAST_KEYS);
    // Before the terminal, which may take no more letters and hold us up.
    last();
    let _no_more_pictures = io::stdout().lock();
    put_back();
    std::process::exit(0);
}

/// Gives the terminal back as it was, once.
pub fn put_back() {
    if TAKEN.swap(false, Ordering::SeqCst) {
        let _ = send(LEAVE);
        let _ = disable_raw_mode();
    }
}

/// In one write, so that no picture is seen half drawn.
fn send(text: &str) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(text.as_bytes())?;
    out.flush()
}

fn write_style(out: &mut String, style: Style) {
    out.push_str("\x1b[0");
    if style.bold {
        out.push_str(";1");
    }
    if style.reversed {
        out.push_str(";7");
    }
    for (kind, colour) in [(38, style.letters), (48, style.ground)] {
        if let Some((r, g, b)) = colour {
            let _ = write!(out, ";{kind};2;{r};{g};{b}");
        }
    }
    out.push('m');
}
