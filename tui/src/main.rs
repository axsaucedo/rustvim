//! A small terminal program around the engine: it opens one file, edits it and saves it. adrs/terminal.md says what it does.

mod file;
mod kept;
mod keys;
mod look;
mod screen;
mod view;

use crossterm::event::{Event, KeyEventKind, poll, read};
use file::File;
use kept::Old;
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
    kept::begin(path);
    let ended = Session::new(file, &text).run();
    kept::flush();
    match ended {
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

/// How long after a change it is asked whether the words could be kept.
const KEPT_BY: Duration = Duration::from_secs(2);

/// Neovim starts behind the indent.
fn editor(text: &str) -> Editor {
    let mut editor = Editor::new(text);
    editor.key(Key::Char('^'));
    editor
}

struct Session {
    editor: Editor,
    file: File,
    message: Option<Message>,
    /// Whether the text is not what is on disk, and whether that has to be looked at again.
    changed: bool,
    stale: bool,
    /// Which page the text began from, as kept words note it.
    base: u64,
    /// The kept words that :recover showed last: where they lie and what they say.
    shown: Option<(PathBuf, Vec<u8>)>,
    /// Whether the text is still exactly those, and they still lie there.
    as_shown: bool,
    /// The one kept text that a line on the screen was about, which is the only one that :forget may delete.
    named: Option<PathBuf>,
    /// Whether words were handed over and nobody asked yet how that went.
    handed: bool,
    done: bool,
}

impl Session {
    fn new(file: File, text: &str) -> Session {
        let (old, live) = kept::others(file.clean());
        let message = match &old[..] {
            [] if live => Some("another rustvim has unsaved words on this page".into()),
            [] => None,
            [one] => Some(format!(
                ":recover shows unsaved words from {}, :forget deletes them",
                one.ago()
            )),
            [newest, ..] => Some(format!(
                ":recover shows {} unsaved texts one by one, the newest from {}",
                old.len(),
                newest.ago()
            )),
        };
        Session {
            editor: editor(text),
            base: kept::mark(file.clean().unwrap_or_default()),
            file,
            message: message.map(Message::Info),
            changed: false,
            stale: false,
            shown: None,
            as_shown: false,
            named: match &old[..] {
                [one] => Some(one.path.clone()),
                _ => None,
            },
            handed: false,
            done: false,
        }
    }

    fn run(mut self) -> io::Result<()> {
        let ended = self.edit();
        if ended.is_err() {
            // The keys since the last picture count too.
            self.changed();
        }
        ended
    }

    fn edit(&mut self) -> io::Result<()> {
        let mut view = View::new();
        let name = self.file.name();
        let mut screen = Screen::open(kept::flush)?;
        // Only from the first poll on is a new size noticed, so the size is asked for after that.
        poll(AT_ONCE)?;
        let mut size = crossterm::terminal::size()?;
        while !self.done {
            let changed = self.changed();
            if changed && self.message.is_none() {
                self.message = kept::failed().map(Message::Error);
            }
            let facts = Facts {
                name: &name,
                changed,
                message: self.message.as_ref(),
            };
            let (grid, cursor) = view.draw((size.0.into(), size.1.into()), &self.editor, &facts);
            screen.show(grid, cursor)?;
            if view.moves() && !poll(FRAME)? {
                continue;
            }
            if self.handed && !poll(KEPT_BY)? {
                // On a busy Mac the thread can be later than that.
                self.handed = !kept::tried();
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

    /// Whether there is something to lose, which is then handed over to be kept. The whole text is compared, so it is asked for once a
    /// picture and not once a key.
    fn changed(&mut self) -> bool {
        let there = |(path, _): &(PathBuf, Vec<u8>)| path.exists();
        let gone = self.as_shown && !self.shown.as_ref().is_some_and(there);
        if std::mem::take(&mut self.stale) || gone {
            let words = self.file.unsaved(&self.editor.text());
            self.changed = words.is_some();
            let shown = self.shown.as_ref().filter(|shown| there(shown));
            self.as_shown = self.changed && words.as_ref() == shown.map(|(_, words)| words);
            // What was shown lies there already.
            kept::give(self.base, words.filter(|_| !self.as_shown));
            self.handed = true;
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
            "q" => self.done = true,
            "q!" => {
                kept::give(self.base, None);
                self.done = true;
            }
            "wq" => self.done = self.save(false),
            "x" => self.done = !self.changed() || self.save(false),
            "recover" => return self.recover(),
            "forget" => return self.forget(),
            _ => return self.error(&format!("no such command here: {line}")),
        }
        self.done
    }

    fn error(&mut self, text: &str) -> bool {
        self.message = Some(Message::Error(text.into()));
        false
    }

    /// Puts kept words on the screen, the newest first and with each call the ones before. Nothing on disk changes.
    fn recover(&mut self) -> bool {
        if self.changed() && !self.as_shown {
            return self.error("not saved, :w or :q! first, since :recover takes another text");
        }
        let (old, _) = kept::others(None);
        let before = old.iter().position(|o| self.is_shown(o));
        let at = before.map_or(0, |at| (at + 1) % old.len());
        let Some(one) = old.get(at) else {
            return self.error("no unsaved words are kept for this page");
        };
        let words = match std::fs::read(&one.path) {
            Ok(words) => words,
            Err(why) => return self.error(&format!("the kept words can't be read: {why}")),
        };
        self.editor = editor(&self.file.text_of(&words));
        self.base = one.base;
        self.file.older = Some(one.base) != self.file.clean().map(kept::mark);
        self.message = Some(if self.file.older {
            Message::Error("the page has changed since, :w! writes these words over it".into())
        } else {
            Message::Info(format!(
                "words from {}, {} of {}, :w saves them",
                one.ago(),
                at + 1,
                old.len()
            ))
        });
        self.named = Some(one.path.clone());
        self.shown = Some((one.path.clone(), words));
        self.stale = true;
        true
    }

    fn is_shown(&self, old: &Old) -> bool {
        self.shown
            .as_ref()
            .is_some_and(|(path, _)| *path == old.path)
    }

    /// Deletes the kept words that were shown last, or those that the line at the start was about. Any other might be unseen.
    fn forget(&mut self) -> bool {
        let (old, _) = kept::others(None);
        let one = old.iter().find(|o| self.named.as_ref() == Some(&o.path));
        let Some(one) = one else {
            return self.error(&match old.len() {
                0 => "no unsaved words are kept for this page".into(),
                n => format!("{n} kept, :recover shows which one goes"),
            });
        };
        let left = old.len() - 1;
        if let Err(why) = one.delete() {
            return self.error(&format!("the kept words are still there: {why}"));
        }
        let more = match left {
            0 => String::new(),
            n if self.changed() => format!(", {n} more, :w or :q! first and then :recover"),
            n => format!(", {n} more, :recover shows the next"),
        };
        self.message = Some(Message::Info(format!("the kept words are deleted{more}")));
        // If they are on the screen, they are unsaved words of this program now.
        self.shown = None;
        self.named = None;
        self.stale = true;
        true
    }

    fn save(&mut self, over_all: bool) -> bool {
        match self.file.save(&self.editor.text(), over_all) {
            Ok(bytes) => {
                self.changed = false;
                self.stale = false;
                self.base = kept::mark(self.file.clean().unwrap_or_default());
                kept::give(self.base, None);
                let (old, _) = kept::others(self.file.clean());
                let more = if old.iter().any(|o| self.is_shown(o)) {
                    ", the kept words are still there, :forget deletes them"
                } else {
                    ""
                };
                self.message = Some(Message::Info(format!("saved, {bytes} bytes{more}")));
                true
            }
            Err(why) => {
                self.stale = true; // it may have cut the file short
                self.error(&why)
            }
        }
    }
}
