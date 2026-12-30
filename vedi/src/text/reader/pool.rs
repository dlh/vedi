//! The threads that index beside the one that reads, and their work.

use std::fs::File;
use std::io;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

use crate::sys;
use crate::text::ansi::Parser;
use crate::text::index::{Indexed, Indexer};

/// The most threads that index beside the ones that read.
pub(super) const WORKERS_MAX: usize = 16;

/// Whole lines for a worker to index from the style and link in
/// `after`, and what it made of them.
pub(super) struct Unit {
    pub(super) seq: usize,
    pub(super) buf: Vec<u8>,
    pub(super) len: usize,
    /// Where the worker reads the lines from, when `buf` does not
    /// hold them yet, and how many they are.
    pub(super) from: Option<(Arc<File>, u64, usize)>,
    pub(super) indexed: Indexed,
    pub(super) after: Parser,
}

impl Unit {
    /// Reads and indexes the lines. False when they are not the lines
    /// there were: the file has changed.
    pub(super) fn index(&mut self) -> bool {
        let mut lines = None;
        if let Some((file, at, n)) = self.from.take() {
            self.buf.resize(self.buf.len().max(self.len), 0);
            let whole = &mut self.buf[..self.len];
            if !read_whole(&file, whole, at) || whole.last() != Some(&b'\n') {
                return false;
            }
            lines = Some(n);
        }
        let mut ix = Indexer::new();
        ix.set_state(self.after.state());
        self.indexed = ix.feed(&self.buf[..self.len]);
        self.after = ix.into_parser();
        lines.is_none_or(|n| n == self.indexed.lines)
    }
}

/// Fills `buf` with the bytes of `file` at `at`. False when the file
/// ends before, or cannot be read.
pub(super) fn read_whole(file: &File, buf: &mut [u8], at: u64) -> bool {
    let mut n = 0;
    while n < buf.len() {
        match sys::read_at(file, &mut buf[n..], at + n as u64) {
            Ok(0) => return false,
            Ok(m) => n += m,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
    true
}

/// Part of a file for a worker to find the line ends in.
pub(super) struct Count {
    pub(super) seq: usize,
    pub(super) file: Arc<File>,
    pub(super) at: u64,
    pub(super) len: usize,
    pub(super) buf: Vec<u8>,
    /// How far past `at` each line ends; `None` when the bytes could
    /// not be read.
    pub(super) ends: Option<Vec<u32>>,
}

impl Count {
    pub(super) fn count(&mut self) {
        self.buf.resize(self.buf.len().max(self.len), 0);
        let part = &mut self.buf[..self.len];
        self.ends = read_whole(&self.file, part, self.at).then(|| {
            memchr::memchr_iter(b'\n', part)
                .map(|i| i as u32 + 1)
                .collect()
        });
    }
}

/// Work, and where its reader takes it back.
pub(super) enum Job {
    Index(Unit, Sender<Unit>),
    Count(Count, Sender<Count>),
}

/// The threads that index, for every reader there is.
pub(super) struct Pool {
    pub(super) jobs: Sender<Job>,
    pub(super) workers: usize,
}

impl Pool {
    /// With as many of `workers` threads as start; `None` when none
    /// does.
    pub(super) fn new(workers: usize) -> Option<Pool> {
        let (jobs, todo) = mpsc::channel::<Job>();
        let todo = Arc::new(Mutex::new(todo));
        let work = move |todo: Arc<Mutex<Receiver<Job>>>| {
            loop {
                let job = todo.lock().expect("a worker panicked").recv();
                // A reader that is gone wants no more.
                match job {
                    Ok(Job::Index(mut unit, done)) => {
                        if !unit.index() {
                            unit.len = 0;
                        }
                        let _ = done.send(unit);
                    }
                    Ok(Job::Count(mut count, done)) => {
                        count.count();
                        let _ = done.send(count);
                    }
                    Err(_) => return,
                }
            }
        };
        let workers = (0..workers)
            .filter(|_| {
                let todo = Arc::clone(&todo);
                thread::Builder::new()
                    .name("vedi-index".into())
                    .spawn(move || work(todo))
                    .is_ok()
            })
            .count();
        (workers > 0).then_some(Pool { jobs, workers })
    }

    /// The one every reader shares, started when first asked for:
    /// input that comes slower than it is indexed starts no thread.
    pub(super) fn shared() -> Option<&'static Pool> {
        static POOL: OnceLock<Option<Pool>> = OnceLock::new();
        POOL.get_or_init(|| {
            let cores = thread::available_parallelism().map_or(1, |n| n.get());
            Pool::new((cores - 1).min(WORKERS_MAX))
        })
        .as_ref()
    }
}
