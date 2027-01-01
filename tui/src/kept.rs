//! Unsaved words in a second file, so that they are there again when the terminal closes or the program is killed. A thread of its own writes
//! them, and no key waits for it. adrs/terminal.md says where the files lie and when one goes.

use std::ffi::OsString;
use std::fs::{self, DirBuilder, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf, absolute};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The time between two writes, so what a kill can take.
const PAUSE: Duration = Duration::from_secs(1);

/// What is to be kept now: which page the words began from, and None when there are no unsaved ones.
type Next = (u64, Option<Vec<u8>>);

static NEXT: Mutex<Option<Next>> = Mutex::new(None);
static GIVEN: Condvar = Condvar::new();
static FAILED: Mutex<Option<String>> = Mutex::new(None);
/// Whoever wants both this and NEXT takes this one first.
static OWN: Mutex<Own> = Mutex::new(Own {
    start: None,
    file: None,
    failing: None,
});

struct Own {
    /// How the path of each file for this page starts. None without a home folder.
    start: Option<PathBuf>,
    /// The file of this program, which page its words began from, and the open file, since that holds the lock.
    file: Option<(PathBuf, u64, fs::File)>,
    /// The page whose words had no room at the last try.
    failing: Option<u64>,
}

/// Also after a panic elsewhere, since the words matter most then.
fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A number for some bytes that is the same in every version of the program (FNV-1a).
pub fn mark(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |sum, b| {
        (sum ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}

fn with(path: &Path, end: &str) -> PathBuf {
    let mut path = OsString::from(path);
    path.push(end);
    path.into()
}

/// The page's name, for a person who looks into the folder, and a number for its whole path.
fn start(page: &Path) -> Option<PathBuf> {
    let set = |name| std::env::var_os(name).map(PathBuf::from);
    let state = set("XDG_STATE_HOME")
        .filter(|p| p.is_absolute())
        .or_else(|| {
            Some(
                set("HOME")
                    .filter(|p| p.is_absolute())?
                    .join(".local/state"),
            )
        })?;
    let page = absolute(page).ok()?;
    let name = page.file_name()?;
    // A page that is not there yet has a folder, and that has one true path too.
    let whole = page.canonicalize().or_else(|_| {
        let folder = page.parent().unwrap_or(Path::new("/"));
        folder.canonicalize().map(|f| f.join(name))
    });
    let whole = whole.unwrap_or_else(|_| page.clone());
    let sum = mark(whole.as_os_str().as_encoded_bytes());
    let name = whole.file_name()?.to_string_lossy().into_owned();
    let short = &name[..name.floor_char_boundary(100)];
    Some(state.join("rustvim").join(format!("{short}.{sum:016x}.")))
}

/// Says which page it is about and starts the thread that writes.
pub fn begin(page: &Path) {
    lock(&OWN).start = start(page);
    spawn(|| {
        loop {
            let next = GIVEN.wait_while(lock(&NEXT), |next| next.is_none());
            drop(next);
            let start = Instant::now();
            flush();
            // A long text on a slow disk gets a longer pause.
            sleep(PAUSE.max(start.elapsed() * 10));
        }
    });
}

/// Hands over what is to be kept. It never waits for the disk.
pub fn give(base: u64, words: Option<Vec<u8>>) {
    *lock(&NEXT) = Some((base, words));
    GIVEN.notify_one();
}

/// Writes what was handed over last, if that is still to be done.
pub fn flush() {
    let mut own = lock(&OWN);
    let Some((base, words)) = lock(&NEXT).take() else {
        return;
    };
    let Some(words) = words else {
        if let Some((path, ..)) = own.file.take() {
            let _ = fs::remove_file(path);
        }
        own.failing = None;
        *lock(&FAILED) = None;
        return;
    };
    let failed = own.write(base, &words).err();
    own.failing = failed.as_ref().map(|_| base);
    *lock(&FAILED) = failed
        .as_ref()
        .map(|why| format!("unsaved words are not kept: {why}"));
    if failed.is_none() {
        return;
    }
    // There can be room again before the next key, so they are tried again unless newer ones wait.
    lock(&NEXT).get_or_insert((base, Some(words)));
}

/// Whether the words that were handed over last have been tried. It never waits for the disk.
pub fn tried() -> bool {
    let Ok(own) = OWN.try_lock() else {
        return false;
    };
    let next = lock(&NEXT);
    next.as_ref()
        .is_none_or(|(base, _)| own.failing == Some(*base))
}

/// Why the unsaved words are not kept, for as long as that is so.
pub fn failed() -> Option<String> {
    lock(&FAILED).clone()
}

impl Own {
    /// Writes beside the last words and puts the new ones in their place when they are whole.
    fn write(&mut self, base: u64, words: &[u8]) -> io::Result<()> {
        let Some(start) = &self.start else {
            return Err(io::Error::other("there is no home folder"));
        };
        let path = match &self.file {
            Some((path, same, _)) if *same == base => path.clone(),
            _ => {
                let now = SystemTime::now().duration_since(UNIX_EPOCH);
                let now = now.unwrap_or_default().as_nanos();
                with(start, &format!("{now}.{base:016x}"))
            }
        };
        if let Some(folder) = path.parent() {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(folder)?;
        }
        let new = with(&path, ".new");
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&new)?;
        // The system lets go of it when the program ends, however it ends. Where there are no locks, words are still worth keeping.
        // Another rustvim that looks at it holds the lock for a moment only.
        let _ = file.lock();
        let written = file.write_all(words).and_then(|()| fs::rename(&new, &path));
        if written.is_err() {
            let _ = fs::remove_file(&new);
            return written;
        }
        if let Some((old, ..)) = self.file.replace((path.clone(), base, file))
            && old != path
        {
            let _ = fs::remove_file(old);
        }
        Ok(())
    }
}

/// Words that a program left behind when it was ended.
pub struct Old {
    pub path: PathBuf,
    /// Which page they began from, by its mark.
    pub base: u64,
    at: u128,
    written: SystemTime,
}

/// The words for this page that no running program holds, the newest first, and whether one that runs has some too. With the page
/// as it is on disk right now, words that say the same go, since they are no second copy worth having.
pub fn others(page: Option<&[u8]>) -> (Vec<Old>, bool) {
    let own = lock(&OWN);
    let (mut old, mut live) = (Vec::new(), false);
    let Some((folder, first)) = own
        .start
        .as_ref()
        .and_then(|s| Some((s.parent()?, s.file_name()?.to_str()?)))
    else {
        return (old, live);
    };
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let (path, name) = (entry.path(), entry.file_name());
        let parts = name
            .to_str()
            .and_then(|n| n.strip_prefix(first)?.split_once('.'));
        let Some((at, base)) = parts else { continue };
        // A kill in the middle of a first write leaves only the file that was to take its place.
        let base = match base.strip_suffix(".new") {
            Some(_) if path.with_extension("").exists() => continue,
            Some(base) => base,
            None => base,
        };
        let (Ok(at), Ok(base)) = (at.parse(), u64::from_str_radix(base, 16)) else {
            continue;
        };
        if own.file.as_ref().is_some_and(|(own, ..)| *own == path) {
            continue;
        }
        let Ok(file) = fs::File::open(&path) else {
            continue;
        };
        // Between the two lines a running program can have put a new file there and let go of this one.
        let locked = matches!(file.try_lock(), Err(TryLockError::WouldBlock));
        let number = |m: io::Result<fs::Metadata>| m.map(|m| m.ino()).ok();
        if locked || number(file.metadata()) != number(fs::metadata(&path)) {
            live = true;
            continue;
        }
        if page.is_some() && fs::read(&path).ok().as_deref() == page {
            let _ = fs::remove_file(with(&path, ".new"));
            let _ = fs::remove_file(&path);
            continue;
        }
        let written = entry.metadata().and_then(|m| m.modified());
        old.push(Old {
            path,
            base,
            at,
            written: written.unwrap_or(UNIX_EPOCH),
        });
    }
    old.sort_by_key(|o| std::cmp::Reverse((o.written, o.at)));
    (old, live)
}

impl Old {
    /// How long ago they were written, in words.
    pub fn ago(&self) -> String {
        let minutes = self.written.elapsed().unwrap_or_default().as_secs() / 60;
        let (n, what) = match minutes {
            0 => return "less than a minute ago".into(),
            1..60 => (minutes, "minute"),
            60..1440 => (minutes / 60, "hour"),
            _ => (minutes / 1440, "day"),
        };
        format!("{n} {what}{} ago", if n == 1 { "" } else { "s" })
    }

    pub fn delete(&self) -> io::Result<()> {
        // A program that was killed while it wrote leaves this one too.
        let _ = fs::remove_file(with(&self.path, ".new"));
        fs::remove_file(&self.path)
    }
}
