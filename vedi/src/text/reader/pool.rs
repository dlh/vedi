//! The threads that index beside the one that reads, and their work.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

use crate::text::ansi::Parser;
use crate::text::index::{Indexed, Indexer};

/// The most threads that index beside the ones that read: one reads
/// about as fast as this many index.
pub(super) const WORKERS_MAX: usize = 8;

/// Whole lines for a worker to index from the style and link in
/// `after`, and what it made of them.
pub(super) struct Unit {
    pub(super) seq: usize,
    pub(super) buf: Vec<u8>,
    pub(super) len: usize,
    pub(super) indexed: Indexed,
    pub(super) after: Parser,
}

/// A unit, and where its reader takes it back.
pub(super) type Job = (Unit, Sender<Unit>);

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
                let Ok((mut unit, done)) = job else { return };
                let mut ix = Indexer::new();
                ix.set_state(unit.after.state());
                unit.indexed = ix.feed(&unit.buf[..unit.len]);
                unit.after = ix.into_parser();
                // A reader that is gone wants no more.
                let _ = done.send(unit);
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
