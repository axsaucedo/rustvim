//! Replays keys from standard input and prints the state, as check/PROTOCOL.md says.

use rustvim_engine::{Editor, Key, RegisterKind};
use std::fmt::Write as _;
use std::io::{self, BufRead, Write};

fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    let mut editor = Editor::new("");
    let mut hosts = Vec::new();
    // What the state says about matches: the pattern, if it is not the last one, and the lines.
    let mut asked: Option<(Option<String>, usize, usize)> = None;
    for line in io::stdin().lock().lines() {
        let line = line?;
        let (command, rest) = line.split_once(' ').unwrap_or((&line, ""));
        let problem = match command {
            "text" => match unescape(rest) {
                Some(text) => {
                    editor = Editor::new(&text);
                    hosts.clear();
                    asked = None;
                    continue;
                }
                None => "the text is not UTF-8 or has an unknown escape",
            },
            "key" => match key(rest) {
                Some(key) => {
                    editor.key(key);
                    hosts.clear();
                    while let Some(line) = editor.host_line() {
                        hosts.push(line.to_string());
                        editor.host_done(true);
                    }
                    continue;
                }
                None => "unknown key",
            },
            "indent" => match rest.split_once(' ') {
                Some((columns, blanks)) if columns.parse::<usize>().is_ok() => {
                    editor.set_indent_step(columns.parse().unwrap_or(8), blanks == "1");
                    continue;
                }
                _ => "indent wants the columns and 0 or 1",
            },
            "register" => match rest
                .split_once(' ')
                .map(|(name, text)| (name.chars().next(), unescape(text)))
            {
                Some((Some(name), Some(text))) => {
                    editor.set_register(name, &text);
                    continue;
                }
                _ => "register wants a name and a text",
            },
            "cursor" => {
                let mut parts = rest.split(' ').map(str::parse::<usize>);
                match (parts.next(), parts.next()) {
                    (Some(Ok(line)), Some(Ok(col))) => {
                        editor.set_cursor(line, col);
                        continue;
                    }
                    _ => "cursor wants a line and a byte",
                }
            }
            "matches" => {
                let mut parts = rest.splitn(3, ' ');
                let mut number = || parts.next().and_then(|n| n.parse().ok());
                match (number(), number(), parts.next().map(unescape)) {
                    (Some(first), Some(last), pattern @ (None | Some(Some(_)))) => {
                        asked = Some((pattern.flatten(), first, last));
                        continue;
                    }
                    _ => "matches wants two lines and maybe a pattern",
                }
            }
            "state" => {
                let mut text = state(&editor, &hosts);
                if let Some((pattern, first, last)) = &asked {
                    let found = editor.matches(pattern.as_deref(), *first, *last);
                    let found: Vec<String> = found
                        .iter()
                        .map(|(line, from, to)| format!("{line} {from} {to}"))
                        .collect();
                    text.insert_str(text.len() - 4, &format!("matches {}\n", found.join(",")));
                }
                out.write_all(text.as_bytes())?;
                out.flush()?;
                continue;
            }
            _ => "unknown command",
        };
        writeln!(out, "error {problem}")?;
        out.flush()?;
    }
    Ok(())
}

fn state(editor: &Editor, hosts: &[String]) -> String {
    let (line, column) = place(editor, editor.cursor());
    let mut out = String::new();
    let _ = writeln!(out, "text {}", escape(&editor.text()));
    let _ = writeln!(out, "mode {}", control(editor.mode().to_string()));
    let _ = writeln!(out, "pending {}", editor.pending() as u8);
    let _ = writeln!(out, "cursor {line} {column}");
    let _ = writeln!(out, "want {}", editor.wanted_column());
    for (name, at) in editor.marks() {
        let (line, column) = place(editor, at);
        let _ = writeln!(out, "mark {name} {line} {column}");
    }
    for (name, kind, lines) in editor.registers() {
        // "" and ". are not registers of their own for the host, so their lines are taken as they are.
        let own = lines.join("\n")
            + if kind == RegisterKind::Lines {
                "\n"
            } else {
                ""
            };
        let text = escape(&if "\".".contains(name) {
            own
        } else {
            editor.register(name)
        });
        if text.is_empty() {
            continue;
        }
        let kind = match kind {
            RegisterKind::Chars => "v".to_string(),
            RegisterKind::Lines => "V".to_string(),
            RegisterKind::Block(width) => format!("^V{width}"),
        };
        let _ = writeln!(out, "reg {name} {kind} {text}");
    }
    if let Some(s) = editor.selection() {
        let mode = control(s.mode.to_string());
        let (start, cursor) = (place(editor, s.start), place(editor, s.cursor));
        let _ = writeln!(
            out,
            "visual {mode} {} {} {} {}",
            start.0, start.1, cursor.0, cursor.1
        );
    }
    if let Some(name) = editor.recording() {
        let _ = writeln!(out, "recording {name}");
    }
    if let Some(line) = editor.command_line() {
        let _ = writeln!(out, "cmdline {}", escape(&line));
    }
    for line in hosts {
        let _ = writeln!(out, "host {}", escape(line));
    }
    if let Some(message) = editor.message() {
        let _ = writeln!(out, "message {}", escape(message));
    }
    out.push_str("end\n");
    out
}

/// A line and the byte in it as the text above spells it, where a byte of a key takes one and not four.
fn place(editor: &Editor, (line, column): (usize, usize)) -> (usize, usize) {
    let text = editor.lines().get(line - 1).map_or("", |l| l);
    let bytes = text
        .char_indices()
        .take_while(|(at, c)| at + c.len_utf8() <= column)
        .filter(|(_, c)| *c >= '\u{10ff80}')
        .count();
    (line, column - 3 * bytes)
}

fn control(mode: String) -> String {
    mode.replace('\x16', "^V")
}

fn key(name: &str) -> Option<Key> {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return Some(Key::Char(c));
    }
    let inner = name.strip_prefix('<')?.strip_suffix('>')?;
    Some(match inner {
        "Esc" => Key::Esc,
        "CR" => Key::Enter,
        "BS" => Key::Backspace,
        "Del" => Key::Delete,
        "Tab" => Key::Tab,
        "NL" => Key::NewLine,
        "Space" => Key::Char(' '),
        "lt" => Key::Char('<'),
        "Insert" => Key::Insert,
        "Up" => Key::Up,
        "Down" => Key::Down,
        "Left" => Key::Left,
        "Right" => Key::Right,
        "Home" => Key::Home,
        "End" => Key::End,
        "S-Left" => Key::ShiftLeft,
        "S-Right" => Key::ShiftRight,
        "C-Left" => Key::CtrlLeft,
        "C-Right" => Key::CtrlRight,
        "C-Home" => Key::CtrlHome,
        "C-End" => Key::CtrlEnd,
        _ => {
            let mut chars = inner.strip_prefix("C-")?.chars();
            match (chars.next()?, chars.next()) {
                (c, None) if c.is_ascii_alphabetic() || "@[]^_".contains(c) => {
                    Key::Ctrl(c.to_ascii_lowercase())
                }
                _ => return None,
            }
        }
    })
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if c.is_ascii_control() => {
                let _ = write!(out, "\\x{:02x}", c as u32);
            }
            // The engine has these for the bytes that spell a key in a register.
            '\u{10ff80}'..='\u{10ffff}' => {
                let _ = write!(out, "\\x{:02x}", c as u32 & 0xff);
            }
            c => out.push(c),
        }
    }
    out
}

fn unescape(line: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(line.len());
    let mut rest = line.bytes();
    while let Some(b) = rest.next() {
        if b != b'\\' {
            bytes.push(b);
            continue;
        }
        match rest.next()? {
            b'\\' => bytes.push(b'\\'),
            b'n' => bytes.push(b'\n'),
            b'x' => {
                let high = (rest.next()? as char).to_digit(16)?;
                let low = (rest.next()? as char).to_digit(16)?;
                bytes.push((high * 16 + low) as u8);
            }
            _ => return None,
        }
    }
    String::from_utf8(bytes).ok()
}
