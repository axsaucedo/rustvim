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
        text.into_bytes()
    }

    /// Whether the text says something else than the file did when it was last read or saved.
    pub fn differs(&self, text: &str) -> bool {
        self.bytes(text) != self.clean
    }

    /// Writes into the same file, so that its permissions and the links to it stay. Gives the number of bytes, or why it did not.
    pub fn save(&mut self, text: &str, over_all: bool) -> Result<usize, String> {
        // A file that is gone holds nobody's work.
        if !over_all && self.path.exists() && fs::read(&self.path).ok() != self.disk {
            return Err("the file changed on disk, :w! writes over it".into());
        }
        let bytes = self.bytes(text);
        fs::write(&self.path, &bytes).map_err(|e| format!("not saved: {e}"))?;
        self.clean.clone_from(&bytes);
        self.disk = Some(bytes);
        Ok(self.clean.len())
    }
}
