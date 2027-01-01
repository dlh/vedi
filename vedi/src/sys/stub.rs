//! Stand-ins where there is no Unix: nothing runs, nothing is saved.

use std::fs::{File, Metadata};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

pub fn read_at(mut file: &File, buf: &mut [u8], pos: u64) -> io::Result<usize> {
    file.seek(SeekFrom::Start(pos))?;
    file.read(buf)
}

pub fn write_all_at(mut file: &File, buf: &[u8], pos: u64) -> io::Result<()> {
    file.seek(SeekFrom::Start(pos))?;
    file.write_all(buf)
}

pub fn changed(_: &Metadata) -> (i64, i64) {
    (0, 0)
}

pub fn read_regular(path: &Path) -> io::Result<Vec<u8>> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    std::fs::read(path)
}

pub mod proc {
    #[derive(Clone)]
    pub struct Killer;

    impl Killer {
        pub fn kill(&self) {}
        pub fn reaped(&self) -> bool {
            true
        }
    }

    #[derive(Clone, Default)]
    pub struct Killers;

    impl Killers {
        pub fn add(&self, _: Killer) {}
        pub fn kill_all(&self) {}
        pub fn close(&self) {}
    }
}

pub mod spill {
    use std::fs::File;
    use std::io;

    pub fn create() -> io::Result<File> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn pass_over_tmpdir() {}
}

pub mod poll {
    use std::time::Duration;

    pub fn readable<T>(_: &T, _: Duration) -> bool {
        false
    }
}

pub mod opencmd {
    use std::ffi::OsStr;
    use std::fs::File;
    use std::io;

    use super::proc::Killer;
    use crate::text::source::Source;

    pub struct Cmd;

    impl Cmd {
        pub fn killer(&self) -> Killer {
            Killer
        }
    }

    impl Source for Cmd {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Ok(0)
        }
    }

    pub fn filter(_: &[String], _: &OsStr, _: File) -> io::Result<Cmd> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

pub mod save {
    use std::io;
    use std::path::Path;

    use crate::app::Sink;

    pub struct Saving;

    impl io::Write for Saving {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Sink for Saving {
        fn done(self: Box<Self>) -> io::Result<()> {
            Ok(())
        }
    }

    pub fn open(_: &Path, _: bool) -> io::Result<Saving> {
        Err(io::ErrorKind::Unsupported.into())
    }
}
