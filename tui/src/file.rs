//! One file on disk: how its bytes become a text, and how a text becomes its bytes again.

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

const MARK: &str = "\u{feff}";

pub struct File {
    path: PathBuf,
    /// The bytes that were last read or saved. None while there is no file.
    disk: Option<Vec<u8>>,
    /// What a save would write if nothing had changed since.
    clean: Vec<u8>,
    mark: bool,
    crlf: bool,
    /// Whether the text began from an older page than the one on disk, as kept words can.
    pub older: bool,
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
            clean: Vec::new(),
            mark,
            crlf,
            older: false,
        };
        file.clean = file.bytes(&text);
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

    /// The text that bytes() made these bytes of.
    pub fn text_of(&self, bytes: &[u8]) -> String {
        let mut text = String::new();
        for part in bytes.utf8_chunks() {
            text.push_str(part.valid());
            let stray = |b: &u8| char::from_u32(0x10ff00 + u32::from(*b));
            text.extend(part.invalid().iter().filter_map(stray));
        }
        // Only what bytes() puts in is taken out, since any other of these was typed.
        if self.mark && text.starts_with(MARK) {
            text.drain(..MARK.len());
        }
        if self.crlf {
            text = text.replace("\r\n", "\n");
        }
        text
    }

    /// What a save would write, if that is something else than the file said when it was last read or saved.
    pub fn unsaved(&self, text: &str) -> Option<Vec<u8>> {
        Some(self.bytes(text)).filter(|bytes| *bytes != self.clean)
    }

    /// What a save would write if nothing had changed since.
    pub fn clean(&self) -> &[u8] {
        &self.clean
    }

    /// Writes into the same file, so that its permissions and the links to it stay. Gives the number of bytes, or why it did not.
    pub fn save(&mut self, text: &str, over_all: bool) -> Result<usize, String> {
        // A file that is gone holds nobody's work.
        let theirs = || self.older || fs::read(&self.path).ok() != self.disk;
        if !over_all && self.path.exists() && theirs() {
            return Err("the file changed on disk, :w! writes over it".into());
        }
        let bytes = self.bytes(text);
        fs::write(&self.path, &bytes).map_err(|e| format!("not saved: {e}"))?;
        self.clean.clone_from(&bytes);
        self.disk = Some(bytes);
        self.older = false;
        Ok(self.clean.len())
    }
}
