//! A file for input too large to keep in memory.

use std::env;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::sync::Once;
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};

use signal_hook::consts::SIGXFSZ;

/// A new file to read and write, with no name: unlinked as it is made,
/// it is gone when vedi is, however vedi ends. It is made in `TMPDIR`,
/// else in /var/tmp, which unlike /tmp is on disk wherever /tmp is
/// kept in memory, else in /tmp.
///
/// A write past the limit on a file's size then fails, as on a full
/// disk: left alone, the signal sent with that error ends vedi.
pub fn create() -> io::Result<File> {
    static CAUGHT: Once = Once::new();
    // Caught, not ignored: a command vedi starts would inherit that.
    CAUGHT.call_once(|| {
        let _ = signal_hook::flag::register(SIGXFSZ, Arc::new(AtomicBool::new(false)));
    });
    let named = env::var_os("TMPDIR").filter(|d| !d.is_empty());
    let dirs = [
        named.map(PathBuf::from),
        Some("/var/tmp".into()),
        Some("/tmp".into()),
    ];
    let mut err = io::Error::other("no directory for a temporary file");
    for dir in dirs.into_iter().flatten() {
        match create_in(&dir) {
            Ok(f) => return Ok(f),
            Err(e) => err = e,
        }
    }
    Err(err)
}

/// Only its owner reads the file in the moment it has a name, and no
/// file or link already of that name is opened.
fn create_in(dir: &Path) -> io::Result<File> {
    let salt = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    for n in 0..16 {
        let path = dir.join(format!(
            "vedi-{}-{:08x}",
            process::id(),
            salt.wrapping_add(n)
        ));
        let made = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path);
        match made {
            Ok(f) => {
                fs::remove_file(&path)?;
                return Ok(f);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("no free name for a temporary file"))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{FileExt, MetadataExt};

    use super::*;

    #[test]
    fn file_has_no_name_and_reads_what_is_written() {
        let dir = env::temp_dir().join(format!("vedi-spill-{}", process::id()));
        fs::create_dir_all(&dir).unwrap();
        let f = create_in(&dir).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let md = f.metadata().unwrap();
        assert_eq!((md.nlink(), md.mode() & 0o777), (0, 0o600));
        f.write_all_at(b"spilled", 0).unwrap();
        let mut got = [0; 7];
        f.read_exact_at(&mut got, 0).unwrap();
        assert_eq!(&got, b"spilled");
        fs::remove_dir(&dir).unwrap();
    }

    /// Run again with no file allowed a byte, the write fails and the
    /// test goes on to pass: the signal sent with the error would
    /// otherwise end it.
    #[test]
    fn write_past_the_size_limit_fails() {
        const LIMITED: &str = "VEDI_TEST_SIZE_LIMITED";
        if env::var_os(LIMITED).is_some() {
            let err = create().unwrap().write_all_at(b"spilled", 0).unwrap_err();
            assert_eq!(err.raw_os_error(), Some(libc::EFBIG));
            return;
        }
        let name = "sys::spill::tests::write_past_the_size_limit_fails";
        let again = process::Command::new("sh")
            .args(["-c", "ulimit -f 0 && exec \"$0\" \"$@\""])
            .arg(env::current_exe().unwrap())
            .args(["--exact", name])
            .env(LIMITED, "1")
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&again.stdout);
        assert!(again.status.success(), "{}: {out}", again.status);
        assert!(out.contains("1 passed"), "{out}");
    }

    #[test]
    fn no_file_where_none_can_be_made() {
        assert!(create_in(Path::new("/nonexistent/vedi")).is_err());
    }
}
