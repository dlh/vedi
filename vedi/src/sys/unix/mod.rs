//! The Unix side of `sys`.

pub mod clipboard;
pub mod edit;
pub mod history_file;
pub mod link;
pub mod opencmd;
pub mod poll;
pub mod proc;
pub mod save;
pub mod spill;
pub mod term;
pub mod tty;
pub mod watch;

use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};
use std::path::Path;

pub fn read_at(file: &File, buf: &mut [u8], pos: u64) -> io::Result<usize> {
    file.read_at(buf, pos)
}

pub fn write_all_at(file: &File, buf: &[u8], pos: u64) -> io::Result<()> {
    file.write_all_at(buf, pos)
}

/// The bytes of the regular file at `path`; anything else is refused
/// unread. Opened without waiting, as a FIFO would be waited on, and
/// checked once open: by path, another file could take its place before
/// the open.
pub fn read_regular(path: &Path) -> io::Result<Vec<u8>> {
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// When the file's inode last changed, in seconds and nanoseconds.
pub fn changed(m: &Metadata) -> (i64, i64) {
    (m.ctime(), m.ctime_nsec())
}
