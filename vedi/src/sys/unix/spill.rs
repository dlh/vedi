//! A file for input too large to keep in memory.

use std::env;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use super::proc;

/// Whether `TMPDIR` is passed over.
static FIXED: AtomicBool = AtomicBool::new(false);

/// Makes every file from here on in /var/tmp or /tmp, whatever `TMPDIR`
/// says: in secure mode another user may have set it, to a directory
/// only vedi's user can fill.
pub fn pass_over_tmpdir() {
    FIXED.store(true, Ordering::Relaxed);
}

/// Where a file is made, in the order tried: `tmpdir`, the value of
/// `TMPDIR`, unless `fixed` or relative, then /var/tmp, which unlike
/// /tmp is on disk wherever /tmp is kept in memory, then /tmp.
fn dirs(tmpdir: Option<OsString>, fixed: bool) -> Vec<PathBuf> {
    let named = crate::sys::env_dir(tmpdir).filter(|_| !fixed);
    let fixed = ["/var/tmp", "/tmp"].map(PathBuf::from);
    named.into_iter().chain(fixed).collect()
}

/// A new file to read and write, with no name: unlinked as it is made,
/// it is gone when vedi is, however vedi ends. It is made in the first
/// of `dirs` that takes it.
///
/// A write past the limit on a file's size then fails, as on a full
/// disk, whoever reads with it: vedi catches the signal at its start,
/// and a reader run elsewhere has no such start.
pub fn create() -> io::Result<File> {
    proc::catch_size_limit();
    let mut err = io::Error::other("no directory for a temporary file");
    for dir in dirs(env::var_os("TMPDIR"), FIXED.load(Ordering::Relaxed)) {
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

    /// `TMPDIR` comes first, unless passed over or relative: a relative
    /// one would be a directory wherever vedi runs.
    #[test]
    fn tmpdir_first_unless_passed_over() {
        let at = |t: Option<&str>, fixed| dirs(t.map(OsString::from), fixed);
        let fixed: Vec<PathBuf> = vec!["/var/tmp".into(), "/tmp".into()];
        let named = [vec!["/t".into()], fixed.clone()].concat();
        assert_eq!(at(Some("/t"), false), named);
        assert_eq!(at(Some("/t"), true), fixed);
        assert_eq!(at(Some("t"), false), fixed);
        assert_eq!(at(Some(""), false), fixed);
        assert_eq!(at(None, false), fixed);
    }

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
        let name = "sys::unix::spill::tests::write_past_the_size_limit_fails";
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
