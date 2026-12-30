//! Indexes a file where it is: the workers find its line ends, then
//! each reads and indexes whole blocks of its own.

use std::collections::VecDeque;
use std::fs::File;
use std::io::Seek;
use std::sync::Arc;
use std::sync::mpsc;

use super::lines::Lines;
use super::pool::{Count, Job, Pool, Unit, read_whole};
use super::{Gen, Out, READ_SIZE};
use crate::text::ansi::Parser;
use crate::text::buffer::Progress;
use crate::text::index::{BLOCK_LINES, Indexed};
use crate::text::source::Concat;

/// The fewest bytes left of a file for the workers to read them
/// there: fewer are read as fast in order.
pub(super) const FILE_MIN: u64 = 16 * READ_SIZE as u64;

/// How much of a file a worker reads at a time, or little more: to
/// find its line ends, and to index whole blocks of it.
pub(super) const FILE_UNIT: usize = READ_SIZE;

/// The longest run of blocks a worker reads whole. A longer block,
/// of lines far longer than most, is read in order, a read at a time.
pub(super) const UNIT_MAX: usize = 64 * READ_SIZE;

/// The lines found in part of a file, ahead of reading them.
pub(super) struct Found {
    /// Where the part starts, and the input's offset there less the
    /// file's.
    pub(super) at: u64,
    pub(super) base: u64,
    /// Where in the file each block that starts there does, and where
    /// the last line ends.
    pub(super) blocks: Vec<u64>,
    pub(super) end: u64,
    /// The line the first of `blocks` starts with, and how many lines
    /// there are with these.
    pub(super) first: usize,
    pub(super) lines: usize,
}

impl Lines {
    /// Finds the line ends of `file` from `at` to `end`, on the
    /// workers; `None` when there are none, or the file cannot be read
    /// so.
    pub(super) fn find(
        &mut self,
        pool: &Pool,
        file: &Arc<File>,
        at: u64,
        end: u64,
    ) -> Option<Found> {
        // The input's offsets are the file's and this more.
        let base = self.ix.offset() - at;
        let parts = (end - at).div_ceil(FILE_UNIT as u64) as usize;
        let (done, back) = mpsc::channel();
        let mut held: VecDeque<Option<Count>> = VecDeque::new();
        let (mut sent, mut taken, mut lines) = (0, 0, 0);
        // A line a block starts with ends after it: the last start
        // may be of a line that never ends.
        let mut starts = Vec::new();
        if self.ix.samples() {
            starts.push(self.ix.line_start());
        }
        let mut last = at;
        while taken < parts {
            while sent < parts && sent - taken < 2 * pool.workers {
                let from = at + (sent * FILE_UNIT) as u64;
                let count = Count {
                    seq: sent,
                    file: Arc::clone(file),
                    at: from,
                    len: (end - from).min(FILE_UNIT as u64) as usize,
                    buf: self.spare.pop().unwrap_or_default(),
                    ends: None,
                };
                pool.jobs.send(Job::Count(count, done.clone())).ok()?;
                sent += 1;
            }
            let count = back.recv().ok()?;
            let i = count.seq - taken;
            if held.len() <= i {
                held.resize_with(i + 1, || None);
            }
            held[i] = Some(count);
            while let Some(Some(_)) = held.front() {
                let count = held.pop_front().flatten().expect("a count");
                taken += 1;
                let ends = count.ends?;
                let before = self.ix.lines() + lines;
                let first = (BLOCK_LINES - (before + 1) % BLOCK_LINES) % BLOCK_LINES;
                let start = |&e: &u32| base + count.at + u64::from(e);
                starts.extend(ends.iter().skip(first).step_by(BLOCK_LINES).map(start));
                lines += ends.len();
                last = ends.last().map_or(last, |&e| count.at + u64::from(e));
                self.spared(count.buf);
            }
        }
        if starts.last() == Some(&(base + last)) {
            starts.pop();
        }
        if lines == 0 {
            return None;
        }
        let blocks: Vec<u64> = (starts.iter())
            .filter(|&&start| start >= base + at)
            .map(|start| start - base)
            .collect();
        let after = self.ix.lines() + lines;
        Some(Found {
            at,
            base,
            // `starts` are of the blocks after those indexed, each
            // `BLOCK_LINES` on.
            first: (self.ix.lines().div_ceil(BLOCK_LINES) + starts.len() - blocks.len())
                * BLOCK_LINES,
            blocks,
            end: last,
            lines: after,
        })
    }

    /// Reads `file` from `at` to `end`, where all that was read before
    /// is indexed: the workers find its line ends, then read and index
    /// whole blocks of it, each its own. Returns where the next read
    /// is to go on: before `end`, when the rest is left to be read in
    /// order. `None` once `out` takes no more.
    pub(super) fn file<F: FnMut(Gen, Progress) -> bool>(
        &mut self,
        pool: &Pool,
        file: &Arc<File>,
        at: u64,
        end: u64,
        out: &mut Out<F>,
    ) -> Option<u64> {
        match self.find(pool, file, at, end) {
            Some(found) => self.read_found(pool, file, &found, out),
            None => Some(at),
        }
    }

    /// Reads the lines `found` in `file`, and returns how far: short
    /// of them all once the file is not as it was found.
    pub(super) fn read_found<F: FnMut(Gen, Progress) -> bool>(
        &mut self,
        pool: &Pool,
        file: &Arc<File>,
        found: &Found,
        out: &mut Out<F>,
    ) -> Option<u64> {
        let (at, base) = (found.at, found.base);
        // Runs of whole blocks, each for a worker unless too long for
        // one; the lines before the first block and those of the
        // last, which may be short of its lines, are read here.
        let blocks = &found.blocks;
        let (mut from, mut i) = (at, 0);
        let mut ok = true;
        while ok && from < found.end {
            let mut j = i;
            if blocks.get(i) == Some(&from) {
                while j + 1 < blocks.len()
                    && blocks[j] - from < FILE_UNIT as u64
                    && (blocks[j + 1] - from <= UNIT_MAX as u64 || j == i)
                {
                    j += 1;
                }
            }
            let lines = (j - i) * BLOCK_LINES;
            let to = match (lines, blocks.get(i)) {
                (0, Some(&next)) if next > from => next,
                (0, _) => found.end,
                _ => blocks[j],
            };
            i = blocks.partition_point(|&b| b < to);
            let len = (to - from) as usize;
            if lines > 0 && len <= UNIT_MAX {
                let mut after = Parser::default();
                after.set_state(self.ix.state());
                let unit = Unit {
                    seq: self.sent,
                    buf: self.spare.pop().unwrap_or_default(),
                    len,
                    from: Some((Arc::clone(file), from, lines)),
                    indexed: Indexed::default(),
                    after,
                };
                ok = pool
                    .jobs
                    .send(Job::Index(unit, self.done.0.clone()))
                    .is_ok();
                if ok {
                    self.sent += 1;
                    if !self.settle(2 * pool.workers, out) {
                        return None;
                    }
                }
            } else {
                if !self.settle(0, out) {
                    return None;
                }
                // Lines read here are where they were found only if
                // as many end by `to`, the last of them there.
                let lines = match to == found.end {
                    true => found.lines,
                    false => found.first + i * BLOCK_LINES,
                };
                ok = !self.lost
                    && self.read_here(file, from, to, out)?
                    && self.ix.lines() == lines
                    && !self.ix.mid_line();
            }
            ok &= !self.lost;
            from = to;
        }
        if !self.settle(0, out) {
            return None;
        }
        self.lost = false;
        Some(self.ix.offset() - base)
    }

    /// Indexes `file` from `from` to `to`, a read at a time. False
    /// when the file ends before; `None` once `out` takes no more.
    pub(super) fn read_here<F: FnMut(Gen, Progress) -> bool>(
        &mut self,
        file: &File,
        mut from: u64,
        to: u64,
        out: &mut Out<F>,
    ) -> Option<bool> {
        while from < to {
            let n = (to - from).min(READ_SIZE as u64) as usize;
            if !read_whole(file, &mut self.buf[..n], from) {
                return Some(false);
            }
            self.tail = self.buf[n - 1];
            if !out.send(self.ix.feed(&self.buf[..n])) {
                return None;
            }
            from += n as u64;
        }
        Some(true)
    }
}

/// The file `src` reads on in, where it has read to and where it ends,
/// when it is a file the workers can read.
pub(super) fn rest(src: &mut Concat) -> Option<(Arc<File>, u64, u64)> {
    let file = src.file()?;
    let meta = file.metadata().ok()?;
    let at = file.stream_position().ok()?;
    let file = Arc::new(file.try_clone().ok()?);
    meta.is_file().then_some((file, at, meta.len()))
}
