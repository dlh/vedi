//! Saves the prompt history, one vedi at a time.

#![allow(unsafe_code)]

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::time::{Duration, Instant};

use crate::sys::history::{History, merged};

/// How long `save` waits for another vedi's save to finish.
const LOCK_WAIT: Duration = Duration::from_secs(1);

/// Saves `added` to the file as `merged` says, read again first: another
/// vedi may have saved its own since this one loaded. Written beside
/// and renamed over, so a reader never sees half a file.
pub fn save(path: &Path, added: &History, size: usize) -> io::Result<()> {
    if size == 0 || added.is_empty() {
        return Ok(());
    }
    // Queries can say what was looked at: the user's alone.
    if let Some(dir) = path.parent() {
        DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    }
    // Two saves at once would each merge without the other's lines.
    // The lock is a file of its own: the history is renamed over, and a
    // lock on the file replaced locks nothing.
    let _lock = lock(&path.with_file_name("history.lock"))?;
    let text = match fs::read(path) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let Some(out) = merged(&text, added, size) else {
        return Err(io::Error::other("written by a newer vedi"));
    };
    let tmp = path.with_file_name(format!("history.{}.tmp", std::process::id()));
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .and_then(|mut f| f.write_all(out.as_bytes()))
        .and_then(|()| fs::rename(&tmp, path));
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// Holds an exclusive lock on `path` until dropped. An error when none
/// came within `LOCK_WAIT`: a vedi stopped mid-save then delays the
/// quit by that long, not for good, and this run's lines go unsaved
/// rather than overwrite its.
fn lock(path: &Path) -> io::Result<File> {
    let f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?;
    let until = Instant::now() + LOCK_WAIT;
    loop {
        // The lock goes with the descriptor, when the file closes.
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(f);
        }
        if Instant::now() >= until {
            return Err(io::Error::other("another vedi is saving it"));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::history::load;
    use crate::text::search::Query;

    fn q(p: &str, negate: bool) -> Query {
        Query {
            pattern: p.into(),
            negate,
        }
    }

    #[test]
    fn save_merges_with_the_file_and_trims() {
        let dir = std::env::temp_dir().join(format!("vedi-history-{}", std::process::id()));
        let path = dir.join("vedi").join("history");
        let _ = fs::remove_dir_all(&dir);
        let added = History {
            search: vec![q("a", false), q("b", true)],
            ..History::default()
        };
        save(&path, &added, 2).unwrap();
        let other = History {
            search: vec![q("c", false)],
            command: vec![q("wrap no", false)],
            ..History::default()
        };
        save(&path, &other, 2).unwrap();
        let got = fs::read_to_string(&path).unwrap();
        assert_eq!(
            got,
            "# vedi history 1\n.search\n!\"b\n\"c\n.command\n\"wrap no\n.filter\n"
        );
        assert_eq!(load(&path, 1).search, vec![q("c", false)]);
        assert_eq!(load(&path, 0), History::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_held_off_by_a_lock_fails() {
        let dir = std::env::temp_dir().join(format!("vedi-history-held-{}", std::process::id()));
        let path = dir.join("history");
        let _ = fs::remove_dir_all(&dir);
        let first = History {
            search: vec![q("a", false)],
            ..History::default()
        };
        save(&path, &first, 100).unwrap();
        let held = lock(&dir.join("history.lock")).unwrap();
        let second = History {
            search: vec![q("b", false)],
            ..History::default()
        };
        assert!(save(&path, &second, 100).is_err());
        drop(held);
        assert_eq!(load(&path, 100), first);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_at_once_keep_every_line() {
        let dir = std::env::temp_dir().join(format!("vedi-history-lock-{}", std::process::id()));
        let path = dir.join("history");
        let _ = fs::remove_dir_all(&dir);
        let saves: Vec<_> = (0..16)
            .map(|i| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let added = History {
                        search: vec![q(&i.to_string(), false)],
                        ..History::default()
                    };
                    save(&path, &added, 100).unwrap();
                })
            })
            .collect();
        for s in saves {
            s.join().unwrap();
        }
        assert_eq!(load(&path, 100).search.len(), 16);
        let _ = fs::remove_dir_all(&dir);
    }
}
