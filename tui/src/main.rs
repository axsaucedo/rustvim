//! A small terminal program around the engine: it opens one file, edits it and saves it. adrs/terminal.md says what it does.

mod file;
mod keys;
mod look;
mod screen;
mod view;

use crossterm::event::{Event, KeyEventKind, poll, read};
use file::File;
use rustvim_engine::{Editor, Key};
use screen::Screen;
use std::io::{self, IsTerminal, stdout};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use view::{Facts, Message, View};

const USAGE: &str = "usage: rustvim FILE   edits one file in the terminal, :w saves and :q leaves";

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if args == [PathBuf::from("--help")] {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let ([path], true) = (&args[..], stdout().is_terminal()) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let (file, text) = match File::open(path.clone()) {
        Ok(opened) => opened,
        Err(why) => {
            eprintln!("rustvim: {why}");
            return ExitCode::FAILURE;
        }
    };
    match Session::new(file, &text).run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("rustvim: {why}");
            ExitCode::FAILURE
        }
    }
}

/// How long keys are read in one go. A paste is one picture then, and a long one still shows that something happens.
const TOGETHER: Duration = Duration::from_millis(16);

/// The time between two pictures while something moves.
const FRAME: Duration = Duration::from_millis(16);

/// To see whether more keys are there already. With no time at all crossterm does not look.
const AT_ONCE: Duration = Duration::from_millis(1);

struct Session {
    editor: Editor,
    file: File,
    message: Option<Message>,
    /// Whether the text is not what is on disk, and whether that has to be looked at again.
    changed: bool,
    stale: bool,
    done: bool,
}

impl Session {
    fn new(file: File, text: &str) -> Session {
        let mut editor = Editor::new(text);
        editor.key(Key::Char('^')); // Neovim starts behind the indent
        Session {
            editor,
            file,
            message: None,
            changed: false,
            stale: false,
            done: false,
        }
    }

    fn run(mut self) -> io::Result<()> {
        let mut view = View::new();
        let name = self.file.name();
        let mut screen = Screen::open()?;
        // Only from the first poll on is a new size noticed, so the size is asked for after that.
        poll(AT_ONCE)?;
        let mut size = crossterm::terminal::size()?;
        while !self.done {
            let facts = Facts {
                name: &name,
                changed: self.changed(),
                message: self.message.as_ref(),
            };
            let (grid, cursor) = view.draw((size.0.into(), size.1.into()), &self.editor, &facts);
            screen.show(grid, cursor)?;
            if view.moves() && !poll(FRAME)? {
                continue;
            }
            let start = Instant::now();
            loop {
                match read()? {
                    Event::Key(key) if key.kind != KeyEventKind::Release => {
                        for key in keys::of(key) {
                            self.key(key);
                            view.follow(&self.editor);
                        }
                    }
                    Event::Paste(text) => {
                        for key in self.pasted(&text) {
                            self.key(key);
                            view.follow(&self.editor);
                        }
                    }
                    Event::Resize(width, height) => size = (width, height),
                    _ => {}
                }
                if self.done || start.elapsed() > TOGETHER || !poll(AT_ONCE)? {
                    break;
                }
            }
        }
        Ok(())
    }

    fn key(&mut self, key: Key) {
        self.message = None;
        self.editor.key(key);
        self.stale |= self.editor.text_changed();
        // A macro can hold more than one, and goes on when it hears how the last one went.
        while let Some(line) = self.editor.host_line() {
            let line = line.trim().to_string();
            let worked = self.command(&line);
            if self.done {
                return;
            }
            self.editor.host_done(worked);
            self.stale |= self.editor.text_changed();
        }
    }

    /// The keys that type a pasted text. It is never a command, so where no text is typed there are none and a message says so.
    fn pasted(&mut self, text: &str) -> Vec<Key> {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let text = match self.editor.mode() {
            // While r waits the mode is R too, and only one character would be text.
            "i" | "R" if !self.editor.pending() => text.as_str(),
            // A second line would run the first one.
            "c" => text.lines().next().unwrap_or(""),
            _ => {
                self.error("text is pasted in insert mode only");
                return Vec::new();
            }
        };
        text.chars()
            .filter_map(|c| match c {
                '\n' => Some(Key::Enter),
                '\t' => Some(Key::Tab),
                c => (!c.is_control()).then_some(Key::Char(c)),
            })
            .collect()
    }

    /// Whether there is something to lose. The whole text is compared, so it is asked for once a picture and not once a key.
    fn changed(&mut self) -> bool {
        if std::mem::take(&mut self.stale) {
            self.changed = self.file.differs(&self.editor.text());
        }
        self.changed
    }

    /// Whether it worked.
    fn command(&mut self, line: &str) -> bool {
        match line {
            "w" => return self.save(false),
            "w!" => return self.save(true),
            "q" if self.changed() => {
                return self.error("not saved, :w saves and :q! drops the changes");
            }
            "q" | "q!" => self.done = true,
            "wq" => self.done = self.save(false),
            "x" => self.done = !self.changed() || self.save(false),
            _ => return self.error(&format!("no such command here: {line}")),
        }
        self.done
    }

    fn error(&mut self, text: &str) -> bool {
        self.message = Some(Message::Error(text.into()));
        false
    }

    fn save(&mut self, over_all: bool) -> bool {
        match self.file.save(&self.editor.text(), over_all) {
            Ok(bytes) => {
                self.changed = false;
                self.stale = false;
                self.message = Some(Message::Info(format!("saved, {bytes} bytes")));
                true
            }
            Err(why) => {
                self.stale = true; // it may have cut the file short
                self.error(&why)
            }
        }
    }
}
