//! One file on disk: how its bytes become a text, and how a text becomes its bytes again.

use std::fs;
use std::io::{Error, ErrorKind, Write};
use std::path::PathBuf;

const MARK: &str = "\u{feff}";

pub struct File {
    path: PathBuf,
    /// The bytes that were last read or saved. None while there is no file.
    disk: Option<Vec<u8>>,
    /// What a save would write if nothing had changed since. None when a save has cut the file short.
    clean: Option<Vec<u8>>,
    mark: bool,
    crlf: bool,
}

/// The engine keeps each byte that is not UTF-8, as a recorded macro can hold, as one of the last 128 characters.
fn stands_for_byte(c: char) -> bool {
    c >= '\u{10ff80}'
}

impl File {
    /// The file and its text, or why it cannot be edited.
    pub fn open(path: PathBuf) -> Result<(File, String), String> {
        let problem = |why: &str| format!("{}: {why}", path.display());
        let disk = match fs::metadata(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(problem(&e.to_string())),
            // Reading a pipe would wait for ever.
            Ok(m) if !m.is_file() => return Err(problem("not a file")),
            Ok(_) => Some(fs::read(&path).map_err(|e| problem(&e.to_string()))?),
        };
        let text = std::str::from_utf8(disk.as_deref().unwrap_or(b""))
            .map_err(|_| problem("not UTF-8"))?;
        if text.contains(stands_for_byte) {
            return Err(problem(
                "it has characters from U+10FF80 on, and a save would change them",
            ));
        }
        let mark = text.starts_with(MARK);
        let text = text.strip_prefix(MARK).unwrap_or(text);
        let ends = text.matches('\n').count();
        let crlf = ends > 0 && text.matches("\r\n").count() == ends;
        let text = if crlf {
            text.replace("\r\n", "\n")
        } else {
            text.to_string()
        };
        let mut file = File {
            path,
            disk,
            clean: None,
            mark,
            crlf,
        };
        file.clean = Some(file.bytes(&text));
        Ok((file, text))
    }

    pub fn name(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }

    fn bytes(&self, text: &str) -> Vec<u8> {
        let mut text = text.to_string();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        if self.crlf {
            text = text.replace('\n', "\r\n");
        }
        if self.mark {
            text.insert_str(0, MARK);
        }
        let mut bytes = Vec::with_capacity(text.len());
        for part in text.split_inclusive(stands_for_byte) {
            match part.chars().next_back().filter(|c| stands_for_byte(*c)) {
                Some(c) => {
                    bytes.extend_from_slice(&part.as_bytes()[..part.len() - c.len_utf8()]);
                    bytes.push(c as u8);
                }
                None => bytes.extend_from_slice(part.as_bytes()),
            }
        }
        bytes
    }

    /// Whether the text says something else than the file did when it was last read or saved.
    pub fn differs(&self, text: &str) -> bool {
        Some(self.bytes(text)) != self.clean
    }

    /// Writes into the same file, so that its permissions and the links to it stay. Gives the number of bytes, or why it did not.
    pub fn save(&mut self, text: &str, over_all: bool) -> Result<usize, String> {
        // A file that is gone holds nobody's work, and one that can't be read may hold somebody's.
        let known = || fs::read(&self.path).is_ok_and(|now| Some(now) == self.disk);
        if !over_all && self.path.exists() && !known() {
            return Err("the file changed on disk, :w! writes over it".into());
        }
        let bytes = self.bytes(text);
        let problem = |e: Error| format!("not saved: {e}");
        let old = fs::read(&self.path);
        // What was there goes only when the new text is in, or a program that is killed in between leaves an empty file.
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.path)
            .map_err(problem)?;
        let written = file.write_all(&bytes);
        if let Err(e) = written.and_then(|()| file.set_len(bytes.len() as u64)) {
            // A full disk stops the write in the middle, when the old text is gone already. So that goes back.
            let back = match old {
                Ok(old) => fs::write(&self.path, old).is_ok(),
                // The file is new, and its name may be a link to it.
                Err(e) if e.kind() == ErrorKind::NotFound => fs::canonicalize(&self.path)
                    .and_then(fs::remove_file)
                    .is_ok(),
                Err(_) => false,
            };
            // After a save that cut the file, what went back is only the part that it had left, unless somebody has repaired it.
            if back && (self.clean.is_some() || !known()) {
                return Err(problem(e));
            }
            self.clean = None;
            self.disk = fs::read(&self.path).ok();
            // What matters most comes first, since a narrow window cuts off the end.
            return Err(format!("not saved, and the file on disk is cut short: {e}"));
        }
        let count = bytes.len();
        self.clean = Some(bytes.clone());
        self.disk = Some(bytes);
        Ok(count)
    }
}
