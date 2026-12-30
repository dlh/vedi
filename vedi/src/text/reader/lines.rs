//! Indexes what the reader reads as it comes: on the reader's thread,
//! or on the pool's when it comes in bulk.

use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender};

use super::file::FILE_UNIT;
use super::pool::{Job, Pool, Unit};
use super::{Gen, Out, READ_SIZE};
use crate::text::ansi::Parser;
use crate::text::buffer::Progress;
use crate::text::index::{BLOCK_LINES, Indexed, Indexer};

/// The fewest bytes whose lines are indexed apart from the rest.
pub(super) const UNIT_MIN: usize = READ_SIZE / 2;

/// As many workers as index what one thread reads as fast as it
/// reads: more units out than twice these only wait their turn.
const STREAM_WORKERS: usize = 8;

/// Once this many bytes are held back for their block's end, they are
/// indexed as they come: their lines are too long for a block to end
/// soon. A read may take the bytes held up to its own size past this.
pub(super) const HELD_MAX: usize = 4 * READ_SIZE;

/// Indexes what the reader reads: as it comes, or, when it comes in
/// bulk, on the pool's threads. Then whole blocks of lines go to the
/// workers as units, each indexed from the style and link the last
/// lines known ended in, and `Indexer::join` takes the units in, in
/// order. `flush` ends that: the reader calls it before a read that
/// may wait, which would keep back what the workers finish meanwhile.
pub(super) struct Lines {
    pub(super) ix: Indexer,
    pub(super) pool: Option<&'static Pool>,
    /// The lines held back for their block's end, `held` bytes with
    /// `lines` line ends, then room for a read.
    pub(super) buf: Vec<u8>,
    pub(super) held: usize,
    pub(super) lines: usize,
    /// Units sent, and those of them joined; the rest, from the
    /// oldest, as they come `back`.
    pub(super) sent: usize,
    pub(super) joined: usize,
    pub(super) back: VecDeque<Option<Unit>>,
    pub(super) done: (Sender<Unit>, Receiver<Unit>),
    pub(super) spare: Vec<Vec<u8>>,
    /// A unit came back unread: it and those after it are dropped.
    pub(super) lost: bool,
    /// The last byte `file` indexed.
    pub(super) tail: u8,
}

impl Lines {
    pub(super) fn new(pool: Option<&'static Pool>) -> Lines {
        Lines {
            ix: Indexer::new(),
            pool,
            buf: vec![0; READ_SIZE],
            held: 0,
            lines: 0,
            sent: 0,
            joined: 0,
            back: VecDeque::new(),
            done: mpsc::channel(),
            spare: Vec::new(),
            lost: false,
            tail: b'\n',
        }
    }

    /// Whether lines read are yet to be sent: held back, or with a
    /// worker.
    pub(super) fn busy(&self) -> bool {
        self.held > 0 || self.sent > self.joined
    }

    /// Where the next read goes, after `n` bytes read there already.
    pub(super) fn space(&mut self, n: usize) -> &mut [u8] {
        let end = self.held + READ_SIZE;
        if self.buf.len() < end {
            self.buf.resize(end, 0);
        }
        &mut self.buf[self.held + n..end]
    }

    /// The last of `n` bytes read.
    pub(super) fn last(&self, n: usize) -> u8 {
        self.buf[self.held + n - 1]
    }

    /// Indexes the `n` bytes read: by the workers when `bulk`, a read
    /// that filled its space, says more comes as fast as it is read.
    /// False once `out` takes no more.
    pub(super) fn take<F: FnMut(Gen, Progress) -> bool>(
        &mut self,
        n: usize,
        bulk: bool,
        out: &mut Out<F>,
    ) -> bool {
        out.hold(&self.buf[self.held..self.held + n]);
        let Some(pool) = self.pool.filter(|_| bulk) else {
            self.held += n;
            return self.flush(out);
        };
        if self.busy() {
            let new = &self.buf[self.held..self.held + n];
            self.lines += memchr::memchr_iter(b'\n', new).count();
            self.held += n;
        } else {
            // The workers' lines start a block: those before it are
            // indexed here.
            let new = &self.buf[..n];
            let cut = self.ix.block_end(new).unwrap_or(n);
            if !out.send(self.ix.feed(&new[..cut])) {
                return false;
            }
            self.buf.copy_within(cut..n, 0);
            self.held = n - cut;
            self.lines = memchr::memchr_iter(b'\n', &self.buf[..self.held]).count();
        }
        if self.held >= UNIT_MIN && self.lines >= BLOCK_LINES {
            self.send(pool);
        } else if self.held >= HELD_MAX {
            return self.flush(out);
        }
        self.settle(2 * pool.workers.min(STREAM_WORKERS), out)
    }

    /// Sends the workers the whole blocks held back.
    pub(super) fn send(&mut self, pool: &Pool) {
        let over = self.lines % BLOCK_LINES;
        let cut = memchr::memrchr_iter(b'\n', &self.buf[..self.held])
            .nth(over)
            .expect("a line counted")
            + 1;
        let mut next = self.spare.pop().unwrap_or_default();
        next.resize(next.len().max(self.held - cut + READ_SIZE), 0);
        next[..self.held - cut].copy_from_slice(&self.buf[cut..self.held]);
        // The lines before it may leave any style on: the last known
        // is the likeliest, and right of one left on throughout.
        let mut after = Parser::default();
        after.set_state(self.ix.state());
        let unit = Unit {
            seq: self.sent,
            buf: std::mem::replace(&mut self.buf, next),
            len: cut,
            from: None,
            indexed: Indexed::default(),
            after,
        };
        match pool.jobs.send(Job::Index(unit, self.done.0.clone())) {
            Ok(()) => self.sent += 1,
            // No worker is left: the lines are held back as before.
            Err(mpsc::SendError(job)) => {
                if let Job::Index(unit, _) = job {
                    self.spare.push(std::mem::replace(&mut self.buf, unit.buf));
                }
                self.pool = None;
                return;
            }
        }
        (self.held, self.lines) = (self.held - cut, over);
    }

    /// Joins the units that are back, in order, and waits for more
    /// while over `most` are out. False once `out` takes no more.
    pub(super) fn settle<F: FnMut(Gen, Progress) -> bool>(
        &mut self,
        most: usize,
        out: &mut Out<F>,
    ) -> bool {
        loop {
            let unit = match self.sent - self.joined > most {
                true => self.done.1.recv().ok(),
                false => self.done.1.try_recv().ok(),
            };
            let Some(unit) = unit else { return true };
            let at = unit.seq - self.joined;
            if self.back.len() <= at {
                self.back.resize_with(at + 1, || None);
            }
            self.back[at] = Some(unit);
            while let Some(Some(_)) = self.back.front() {
                let unit = self.back.pop_front().flatten().expect("a unit");
                self.joined += 1;
                self.lost |= unit.len == 0;
                let indexed = match self.lost {
                    true => None,
                    false => Some(
                        self.ix
                            .join(&unit.buf[..unit.len], &unit.indexed, &unit.after),
                    ),
                };
                self.spared(unit.buf);
                self.tail = b'\n';
                if let Some(indexed) = indexed
                    && !out.send(indexed)
                {
                    return false;
                }
            }
        }
    }

    /// Keeps `buf` for the next to need one, unless it grew large.
    pub(super) fn spared(&mut self, buf: Vec<u8>) {
        if buf.len() <= 2 * FILE_UNIT {
            self.spare.push(buf);
        }
    }

    /// Indexes and sends every line read: the workers' as they come
    /// back, then those held back. False once `out` takes no more.
    pub(super) fn flush<F: FnMut(Gen, Progress) -> bool>(&mut self, out: &mut Out<F>) -> bool {
        if !self.settle(0, out) {
            return false;
        }
        if self.held == 0 && out.pieces.is_empty() {
            return true;
        }
        let indexed = self.ix.feed(&self.buf[..self.held]);
        (self.held, self.lines) = (0, 0);
        out.send(indexed)
    }
}
