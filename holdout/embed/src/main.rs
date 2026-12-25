//! A text box in another program, written from the public documentation of the engine alone. With --brief it prints only the counts.
//! Each check names its source: "nvim" for an answer taken from live Neovim 0.11.5 with the same text and keys, "adr" for a rule of ADR-002,
//! "doc" for what only the public documentation promises.
use engine::{Editor, Key, RegisterKind, cells};
use std::time::{Duration, Instant};

/// What a host builds around the engine: it turns its own events into keys, keeps what is handed over, and draws.
struct TextBox {
    editor: Editor,
    handed: Vec<String>,
    changed: bool,
}

impl TextBox {
    fn new(text: &str) -> TextBox {
        TextBox {
            editor: Editor::new(text),
            handed: vec![],
            changed: false,
        }
    }

    /// Keys in Neovim's notation. Everything that lasts only until the next key is collected here.
    fn press(&mut self, mut keys: &str) -> &mut TextBox {
        self.changed = false;
        while let Some(c) = keys.chars().next() {
            let name = keys.strip_prefix('<').and_then(|k| k.split_once('>'));
            let key = match name {
                Some((name, rest)) => {
                    keys = rest;
                    match name {
                        "Esc" => Key::Esc,
                        "CR" => Key::Enter,
                        "BS" => Key::Backspace,
                        "Left" => Key::Left,
                        "lt" => Key::Char('<'),
                        _ => Key::Ctrl(
                            name.strip_prefix("C-")
                                .and_then(|k| k.chars().next())
                                .expect("a key name"),
                        ),
                    }
                }
                None => {
                    keys = &keys[c.len_utf8()..];
                    Key::Char(c)
                }
            };
            self.editor.key(key);
            self.changed |= self.editor.text_changed();
            self.handed
                .extend(self.editor.host_line().map(str::to_string));
        }
        self
    }

    /// The line with the cursor, and its screen column.
    fn place(&self) -> (usize, usize) {
        let (line, byte) = self.editor.cursor();
        let text = &self.editor.lines()[line - 1];
        let column = cells(text).find(|c| c.0 == byte).map_or(0, |c| c.1);
        (line, column)
    }

    /// The selected part of the text, for a selection by character. A cursor behind the last character takes the line end too.
    fn selected(&self) -> Option<String> {
        let s = self.editor.selection()?;
        let (from, to) = (s.start.min(s.cursor), s.start.max(s.cursor));
        let lines = self.editor.lines();
        // The end is where the last character starts, so its length has to be found.
        let end = cells(&lines[to.0 - 1])
            .map(|c| c.0)
            .find(|&b| b > to.1)
            .unwrap_or(lines[to.0 - 1].len());
        if from.0 == to.0 {
            return Some(lines[from.0 - 1][from.1..end].to_string());
        }
        let mut parts = vec![&lines[from.0 - 1][from.1..]];
        parts.extend(lines[from.0..to.0 - 1].iter().map(String::as_str));
        parts.push(&lines[to.0 - 1][..end]);
        let line_end = if to.1 >= lines[to.0 - 1].len() {
            "\n"
        } else {
            ""
        };
        Some(parts.join("\n") + line_end)
    }

    fn register(&self, name: char) -> Option<(RegisterKind, String)> {
        self.editor
            .registers()
            .into_iter()
            .find(|r| r.0 == name)
            .map(|r| (r.1, r.2.join("\n")))
    }

    fn state(&self) -> (String, (usize, usize), &'static str) {
        (self.editor.text(), self.editor.cursor(), self.editor.mode())
    }
}

struct Checks {
    brief: bool,
    good: usize,
    bad: usize,
}

impl Checks {
    fn check<T: PartialEq + std::fmt::Debug>(&mut self, source: &str, name: &str, got: T, want: T) {
        let ok = got == want;
        *(if ok { &mut self.good } else { &mut self.bad }) += 1;
        if !ok && !self.brief {
            println!("FAIL 15 {name} [{source}] expected {want:?} got {got:?}");
        }
    }
}

fn state(
    text: &str,
    cursor: (usize, usize),
    mode: &'static str,
) -> (String, (usize, usize), &'static str) {
    (text.to_string(), cursor, mode)
}

fn main() {
    let mut c = Checks {
        brief: std::env::args().any(|a| a == "--brief"),
        good: 0,
        bad: 0,
    };

    let mut b = TextBox::new("");
    c.check(
        "nvim",
        "type into an empty box",
        b.press("ihello wrold").state(),
        state("hello wrold\n", (1, 11), "i"),
    );
    c.check(
        "nvim",
        "correct a word and leave insert mode",
        b.press("<Esc>bcwworld<Esc>").state(),
        state("hello world\n", (1, 10), "n"),
    );
    c.check(
        "nvim",
        "take the correction back",
        b.press("u").state(),
        state("hello wrold\n", (1, 6), "n"),
    );

    let mut b = TextBox::new("send this");
    c.check(
        "nvim",
        "a text without a final newline gets none",
        b.press("A now<CR>ok<Esc>").state(),
        state("send this now\nok", (2, 1), "n"),
    );

    let mut b = TextBox::new("é日x\n");
    b.press("$");
    c.check(
        "nvim",
        "the cursor behind wide letters, in bytes and on the screen",
        (b.editor.cursor(), b.place()),
        ((1, 5), (1, 3)),
    );

    let mut b = TextBox::new("one né two\nthree\n");
    b.press("wve");
    c.check(
        "nvim",
        "the text of a selection",
        b.selected(),
        Some("né".to_string()),
    );
    c.check(
        "nvim",
        "a selection over a line end, from its other end",
        b.press("jo").selected(),
        Some("né two\nthree\n".to_string()),
    );
    let s = b
        .press("<Esc>gg0<C-v>j")
        .editor
        .selection()
        .map(|s| (s.mode, s.start, s.cursor));
    c.check(
        "nvim",
        "a block has CTRL-V as its kind",
        s,
        Some(('\u{16}', (1, 0), (2, 0))),
    );

    let mut b = TextBox::new("ab cd\nx\n");
    c.check(
        "nvim",
        "a copied word",
        b.press("yiw").register('0'),
        Some((RegisterKind::Chars, "ab".to_string())),
    );
    c.check(
        "nvim",
        "a copied line in a named register",
        b.press("\"qyy").register('q'),
        Some((RegisterKind::Lines, "ab cd".to_string())),
    );
    c.check(
        "nvim",
        "a copied block",
        b.press("<C-v>jly").register('0'),
        Some((RegisterKind::Block(2), "ab\nx".to_string())),
    );

    let mut b = TextBox::new("a a\n");
    c.check(
        "nvim",
        "the line being typed",
        b.press(":s/a/b").editor.command_line(),
        Some(":s/a/b".to_string()),
    );
    b.press("<CR>");
    c.check(
        "nvim",
        "the line is gone and has run",
        (b.editor.command_line(), b.editor.text()),
        (None, "b a\n".to_string()),
    );
    c.check(
        "nvim",
        "a search that fails gives a message",
        b.press("/zz<CR>").editor.message().is_some(),
        true,
    );
    c.check(
        "doc",
        "the message goes with the next key",
        b.press("l").editor.message().is_some(),
        false,
    );

    let mut b = TextBox::new("abcdef\n");
    let on = b.press("qqx").editor.recording();
    let off = b.press("q").editor.recording();
    c.check(
        "nvim",
        "recording is seen and ends",
        (on, off, b.press("2@q").editor.text()),
        (Some('q'), None, "def\n".to_string()),
    );

    let mut b = TextBox::new("a b\n");
    let half = (
        b.press("\"q2d").editor.unfinished_command(),
        b.editor.mode(),
    );
    c.check(
        "adr",
        "an unfinished command can be shown",
        half,
        ("\"q2d".to_string(), "no"),
    );
    c.check(
        "adr",
        "Esc drops it",
        b.press("<Esc>").editor.unfinished_command(),
        String::new(),
    );

    let mut b = TextBox::new("a b\n");
    let told: Vec<bool> = ["x", "l", "yy", "u", "u"]
        .iter()
        .map(|k| b.press(k).changed)
        .collect();
    c.check(
        "doc",
        "the box knows when the text changed",
        told,
        vec![true, false, false, true, false],
    );

    let mut b = TextBox::new("a b\n");
    b.press(":w<CR>x:wq out.txt<CR>");
    c.check(
        "adr",
        "unknown lines are handed over and change nothing",
        (
            b.handed.clone(),
            b.editor.text(),
            b.editor.message().is_some(),
        ),
        (
            vec!["w".to_string(), "wq out.txt".to_string()],
            " b\n".to_string(),
            false,
        ),
    );
    c.check(
        "doc",
        "the line is there until the next key",
        b.press("l").editor.host_line().is_some(),
        false,
    );

    // The lines are a macro as a person writes one in the text: copy them into a register and play it.
    let mut b = TextBox::new(":w\n:q\n");
    b.press("\"ayj@a");
    c.check(
        "adr",
        "a macro with :w and :q hands both over",
        b.handed.clone(),
        vec!["w".to_string(), "q".to_string()],
    );

    let start = Instant::now();
    let mut b = TextBox::new("abc\n");
    b.press("qaqqa~@aq@a");
    let ended = (
        start.elapsed() < Duration::from_secs(5),
        b.editor.message().is_some(),
        b.editor.mode(),
    );
    c.check(
        "adr",
        "an endless macro ends with a message",
        ended,
        (true, true, "n"),
    );
    c.check(
        "adr",
        "the box is usable after it",
        b.press("0Dix<Esc>").editor.text(),
        "x\n".to_string(),
    );

    // A box that lives on another thread of the host, with nothing shared.
    let other = std::thread::spawn(|| TextBox::new("other\n").press("yy").register('0'))
        .join()
        .unwrap();
    c.check(
        "adr",
        "two boxes share nothing",
        (
            other.is_some(),
            TextBox::new("this\n").press("p").editor.text(),
        ),
        (true, "this\n".to_string()),
    );

    println!("intent 15 passed {:3} failed {:3}", c.good, c.bad);
    std::process::exit((c.bad > 0) as i32);
}
