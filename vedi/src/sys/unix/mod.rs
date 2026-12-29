//! The Unix side of `sys`.

pub mod clipboard;
pub mod edit;
pub mod history_file;
pub mod opencmd;
pub mod poll;
pub mod proc;
pub mod save;
pub mod spill;
pub mod term;
pub mod tty;
pub mod watch;

use std::fs::{File, Metadata};
use std::io;
use std::os::unix::fs::{FileExt, MetadataExt};

pub fn read_at(file: &File, buf: &mut [u8], pos: u64) -> io::Result<usize> {
    file.read_at(buf, pos)
}

pub fn write_all_at(file: &File, buf: &[u8], pos: u64) -> io::Result<()> {
    file.write_all_at(buf, pos)
}

/// When the file's inode last changed, in seconds and nanoseconds.
pub fn changed(m: &Metadata) -> (i64, i64) {
    (m.ctime(), m.ctime_nsec())
}
