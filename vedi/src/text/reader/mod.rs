//! Reads the input on a thread of its own, indexing it as it comes.
//!
//! - `lines` indexes what is read: there, or on several threads when
//!   it comes in bulk.
//! - `file` indexes a file where it is, each thread reading its own
//!   part of it.
//! - `pool` is those threads.

mod file;
mod lines;
mod pool;

use std::fs::File;
use std::io;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use self::file::{FILE_MIN, rest};
use self::lines::Lines;
use self::pool::Pool;
use crate::sys::spill;
use crate::text::buffer::{Piece, Progress, ReadError};
use crate::text::index::Indexed;
use crate::text::source::{Chunk, Concat};

/// Which read a message belongs to: a reopened input starts a new one,
/// and messages from the old are dropped.
pub type Gen = u32;

// An `Arc`'d chunk carries two counts; with them it fills 64 KiB
// exactly, where macOS's malloc would round 64 KiB and more up to 80.
const READ_SIZE: usize = 64 * 1024 - 2 * size_of::<usize>();

/// How long the reader waits for more after a read that did not fill
/// the chunk, and for how long in all before it sends what it has. A
/// pipe written a line at a time is read a line at a time; sent so,
/// each line is kept in an allocation of its own.
const JOIN_GAP: Duration = Duration::from_millis(1);
const JOIN_FOR: Duration = Duration::from_millis(5);

/// How much input read once is kept in memory: the rest is written to
/// a temporary file and read back from it, as a file opened is read in
/// place. Most text piped in is smaller, and is never written.
pub const SPILL_AFTER: u64 = 32 << 20;

/// Where the bytes read are kept.
pub enum Keep {
    /// In their files, read back in place: none are sent.
    InPlace,
    /// Each chunk is sent as a piece for a `Pieces` buffer: in memory
    /// until one would pass `spill` bytes, in a temporary file from
    /// then on.
    Pieces { spill: u64 },
}

/// Turns the chunks read into pieces: the first in memory, the rest in
/// a file made by `create` when the first of them comes. A chunk small
/// enough to fit in memory after that still goes to the file.
pub(crate) struct Spill {
    /// How many bytes stay in memory.
    after: u64,
    kept: u64,
    file: Option<Arc<File>>,
    written: u64,
    create: fn() -> io::Result<File>,
    /// The file could not be made or written, as on a full disk: the
    /// bytes from there on are kept in memory.
    failed: bool,
}

impl Spill {
    pub(crate) fn new(after: u64, create: fn() -> io::Result<File>) -> Spill {
        Spill {
            after,
            kept: 0,
            file: None,
            written: 0,
            create,
            failed: false,
        }
    }

    pub(crate) fn piece(&mut self, data: &[u8]) -> Piece {
        let begun = self.file.is_some();
        if (begun || self.kept + data.len() as u64 > self.after) && !self.failed {
            match self.write(data) {
                Ok(piece) => return piece,
                Err(_) => self.failed = true,
            }
        }
        self.kept += data.len() as u64;
        Piece::own(data)
    }

    fn write(&mut self, data: &[u8]) -> io::Result<Piece> {
        let file = match &self.file {
            Some(f) => f,
            None => self.file.insert(Arc::new((self.create)()?)),
        };
        crate::sys::write_all_at(file, data, self.written)?;
        let start = self.written;
        self.written += data.len() as u64;
        Ok(Piece::File {
            file: Arc::clone(file),
            start,
            len: data.len(),
        })
    }
}

/// Where what is read goes: the bytes kept as `Keep` says, and sent
/// with the next lines indexed.
struct Out<F> {
    sink: F,
    generation: Gen,
    spill: Option<Spill>,
    pieces: Vec<Piece>,
}

impl<F: FnMut(Gen, Progress) -> bool> Out<F> {
    fn hold(&mut self, data: &[u8]) {
        if let Some(s) = &mut self.spill {
            self.pieces.push(s.piece(data));
        }
    }

    fn send(&mut self, indexed: Indexed) -> bool {
        let p = match self.spill {
            None => Progress::Data {
                chunk: None,
                indexed,
            },
            Some(_) => Progress::Pieces {
                pieces: std::mem::take(&mut self.pieces),
                indexed,
            },
        };
        (self.sink)(self.generation, p)
    }
}

/// Reads `src` to its end, sending `sink` each chunk indexed, each
/// part boundary, and `Done`. Reads that come close together are sent
/// as one chunk, but for the first, which is sent as it comes so the
/// first screen does not wait. `keep` says where the bytes are kept.
/// Stops early once `sink` returns `false`.
/// That is noticed only after a read returns, so the handle must not be
/// joined while a source, such as a tty, may block: the process exits
/// with the thread still waiting.
pub fn spawn(
    src: Concat,
    keep: Keep,
    generation: Gen,
    sink: impl FnMut(Gen, Progress) -> bool + Send + 'static,
) -> JoinHandle<()> {
    spawn_on(Pool::shared, src, keep, generation, sink)
}

/// `spawn`, with the threads `pool` gives to index beside it, asked
/// for when input first comes in bulk.
fn spawn_on(
    pool: fn() -> Option<&'static Pool>,
    mut src: Concat,
    keep: Keep,
    generation: Gen,
    sink: impl FnMut(Gen, Progress) -> bool + Send + 'static,
) -> JoinHandle<()> {
    thread::Builder::new()
        .name("vedi-reader".into())
        .spawn(move || {
            let mut out = Out {
                sink,
                generation,
                spill: match keep {
                    Keep::InPlace => None,
                    Keep::Pieces { spill: after } => Some(Spill::new(after, spill::create)),
                },
                pieces: Vec::new(),
            };
            let mut lines = Lines::new(None);
            // The bytes read and not taken, and when the first of
            // them came.
            let mut n = 0;
            let mut since = None;
            let mut first = true;
            // Whether the part being read was looked at for a file.
            let mut asked = false;
            let mut trailing_newline = false;
            let err = loop {
                if n == 0 && lines.busy() && !src.more(Duration::ZERO) && !lines.flush(&mut out) {
                    return;
                }
                // After the first chunk, which the first screen is
                // drawn from, and where no byte read is to be kept.
                if n == 0 && !first && !asked && out.spill.is_none() && !lines.busy() {
                    asked = true;
                    if let Some((file, at, end)) = rest(&mut src)
                        && end.saturating_sub(at) >= FILE_MIN
                        && let Some(pool) = lines.pool.or_else(pool)
                    {
                        lines.pool = Some(pool);
                        let Some(to) = lines.file(pool, &file, at, end, &mut out) else {
                            return;
                        };
                        if to > at {
                            trailing_newline = lines.tail == b'\n';
                            if let Err(e) = src.skip(to, lines.tail) {
                                break Some(ReadError::Io(Arc::new(e)));
                            }
                        }
                    }
                }
                let got = src.read(lines.space(n));
                if let Ok(Chunk::Data(m)) = got {
                    n += m;
                    let left =
                        JOIN_FOR.saturating_sub(since.get_or_insert_with(Instant::now).elapsed());
                    if !first
                        && n < READ_SIZE
                        && !left.is_zero()
                        && !lines.busy()
                        && src.more(left.min(JOIN_GAP))
                    {
                        continue;
                    }
                }
                if n > 0 {
                    trailing_newline = lines.last(n) == b'\n';
                    // Once the workers have lines, a read that did not
                    // fill its space only adds to them: no read waits
                    // while they do.
                    let bulk = !first && (n == READ_SIZE || lines.busy());
                    if bulk && lines.pool.is_none() && !lines.busy() {
                        lines.pool = pool();
                    }
                    if !lines.take(n, bulk, &mut out) {
                        return;
                    }
                    (n, since, first) = (0, None, false);
                }
                match got {
                    Ok(Chunk::Data(_)) => {}
                    Ok(Chunk::Part) => {
                        asked = false;
                        if !lines.flush(&mut out) {
                            return;
                        }
                        let offset = lines.ix.offset();
                        if !(out.sink)(generation, Progress::Part { offset }) {
                            return;
                        }
                    }
                    Ok(Chunk::Eof) => break src.read_error(),
                    Err(e) => break Some(ReadError::Io(Arc::new(e))),
                }
            };
            if !lines.flush(&mut out) {
                return;
            }
            let indexed = lines.ix.finish();
            if (out.sink)(
                generation,
                Progress::Data {
                    chunk: None,
                    indexed,
                },
            ) {
                (out.sink)(
                    generation,
                    Progress::Done {
                        err,
                        trailing_newline,
                    },
                );
            }
        })
        .expect("spawn reader thread")
}

#[cfg(test)]
pub(crate) mod tests {
    use std::os::unix::fs::FileExt;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{OnceLock, mpsc};

    use super::lines::HELD_MAX;
    use super::*;
    use crate::text::buffer::tests::{Temp, red, temp};
    use crate::text::buffer::{Buffer, PagedPart, Storage};
    use crate::text::index::{BLOCK_LINES, Indexer};
    use crate::text::source::Source;
    use crate::text::source::tests::mem;

    /// All in memory, or read in place when `paged`.
    fn run(parts: Vec<Box<dyn Source>>, paged: bool) -> Vec<Progress> {
        let keep = match paged {
            true => Keep::InPlace,
            false => Keep::Pieces { spill: u64::MAX },
        };
        run_keeping(parts, keep)
    }

    fn run_keeping(parts: Vec<Box<dyn Source>>, keep: Keep) -> Vec<Progress> {
        let (tx, rx) = mpsc::channel();
        spawn(Concat::new(parts), keep, 7, move |g, p| {
            assert_eq!(g, 7);
            tx.send(p).is_ok()
        })
        .join()
        .unwrap();
        rx.into_iter().collect()
    }

    /// The bytes a message carries, read where they are kept.
    pub(crate) fn sent(p: &Progress) -> Option<Vec<u8>> {
        let Progress::Pieces { pieces, .. } = p else {
            return None;
        };
        let mut out = Vec::new();
        for piece in pieces {
            match piece {
                Piece::Bytes { chunk, start, len } => {
                    out.extend_from_slice(&chunk[*start..start + len]);
                }
                Piece::File { file, start, len } => {
                    let at = out.len();
                    out.resize(at + len, 0);
                    file.read_exact_at(&mut out[at..], *start).unwrap();
                }
            }
        }
        Some(out)
    }

    fn done(ps: &[Progress]) -> (Option<&ReadError>, bool) {
        match ps.last() {
            Some(Progress::Done {
                err,
                trailing_newline,
            }) => (err.as_ref(), *trailing_newline),
            _ => panic!("last message is not Done"),
        }
    }

    fn lines(b: &Buffer) -> Vec<String> {
        (0..b.len())
            .map(|i| b.line(i).text.iter().collect())
            .collect()
    }

    #[test]
    fn reader_sends_done_with_trailing_newline() {
        assert!(matches!(done(&run(vec![mem("a\n")], false)), (None, true)));
        assert!(matches!(done(&run(vec![mem("a")], false)), (None, false)));
        assert!(matches!(done(&run(vec![mem("")], false)), (None, false)));
    }

    #[test]
    fn reader_paged_sends_no_bytes() {
        let ps = run(vec![mem("a\nb\n")], true);
        let mut lines = 0;
        for p in &ps {
            if let Progress::Data { chunk, indexed } = p {
                assert!(chunk.is_none());
                lines += indexed.lines;
            }
        }
        assert_eq!(lines, 2);
    }

    #[test]
    fn reader_sends_data_before_part_and_never_mixes_parts() {
        let ps = run(vec![mem("a\nb"), mem("c\n")], false);
        let mut seen = String::new();
        let mut parts = Vec::new();
        for p in &ps {
            match p {
                Progress::Part { offset } => parts.push((seen.clone(), *offset)),
                p => seen.push_str(&String::from_utf8(sent(p).unwrap_or_default()).unwrap()),
            }
        }
        // Part 0's bytes, its given newline included, all precede part 1.
        assert_eq!(parts, [(String::new(), 0), ("a\nb\n".into(), 4)]);
        assert_eq!(seen, "a\nb\nc\n");
    }

    /// A source read `step` bytes at a time, as a pipe written so is,
    /// more coming `wait` after each read.
    struct Drip {
        data: Vec<u8>,
        at: usize,
        step: usize,
        wait: Duration,
    }

    impl Source for Drip {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = buf.len().min(self.step).min(self.data.len() - self.at);
            buf[..n].copy_from_slice(&self.data[self.at..self.at + n]);
            self.at += n;
            Ok(n)
        }

        fn more(&mut self, _: Duration) -> bool {
            thread::sleep(self.wait);
            true
        }
    }

    fn drip(data: &[u8], step: usize, wait: Duration) -> Box<dyn Source> {
        let (data, at) = (data.to_vec(), 0);
        Box::new(Drip {
            data,
            at,
            step,
            wait,
        })
    }

    fn chunks(ps: &[Progress]) -> Vec<Vec<u8>> {
        ps.iter().filter_map(sent).collect()
    }

    // A source without `more` has each read sent as it comes: `mem`'s
    // tests above. One read a few bytes at a time has the first sent
    // so, and the rest in chunks filled to the last byte.
    #[test]
    fn reader_joins_reads_that_come_together() {
        let data: Vec<u8> = (0..3 * READ_SIZE).map(|i| b"ab\n"[i % 3]).collect();
        let ps = run(vec![drip(&data, 4096, Duration::ZERO)], false);
        let chunks = chunks(&ps);
        assert_eq!(chunks.concat(), data);
        assert_eq!(chunks[0].len(), 4096, "the first read");
        assert!(chunks.iter().any(|c| c.len() == READ_SIZE), "a full chunk");
        assert!(chunks.len() < 12, "{} chunks of 48 reads", chunks.len());
        let lines: usize = ps
            .iter()
            .map(|p| match p {
                Progress::Data { indexed, .. } | Progress::Pieces { indexed, .. } => indexed.lines,
                _ => 0,
            })
            .sum();
        assert_eq!(lines, READ_SIZE);
    }

    // Reads that keep coming are not joined for long: what was read
    // is sent, and shows, while the rest comes.
    #[test]
    fn reader_sends_what_it_has_in_time() {
        let wait = Duration::from_millis(2);
        let ps = run(vec![drip(b"0123456789ab", 1, wait)], false);
        let chunks = chunks(&ps);
        assert_eq!(chunks.concat(), b"0123456789ab");
        // A read, then one for each wait begun before the time is up.
        let most = 1 + JOIN_FOR.as_millis().div_ceil(wait.as_millis()) as usize;
        assert!(chunks.iter().all(|c| c.len() <= most), "{chunks:?}");
    }

    // A part's boundary sends what was read before it: no chunk holds
    // bytes of two parts.
    #[test]
    fn reader_joins_no_reads_across_parts() {
        let zero = Duration::ZERO;
        let ps = run(vec![drip(b"a\nb", 1, zero), drip(b"c\n", 1, zero)], false);
        let mut seen = String::new();
        let mut parts = Vec::new();
        for p in &ps {
            match p {
                Progress::Part { offset } => parts.push((seen.clone(), *offset)),
                p => seen.push_str(&String::from_utf8(sent(p).unwrap_or_default()).unwrap()),
            }
        }
        assert_eq!(parts, [(String::new(), 0), ("a\nb\n".into(), 4)]);
        assert_eq!(seen, "a\nb\nc\n");
        assert!(matches!(done(&ps), (None, true)));
    }

    #[test]
    fn reader_reports_a_command_error() {
        struct Failing;
        impl Source for Failing {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Ok(0)
            }
            fn read_error(&mut self) -> Option<ReadError> {
                Some(ReadError::Command("boom".into()))
            }
        }
        let ps = run(vec![Box::new(Failing)], false);
        assert!(matches!(done(&ps), (Some(ReadError::Command(s)), false) if s == "boom"));
    }

    #[test]
    fn reader_stops_when_the_sink_is_gone() {
        struct Endless;
        impl Source for Endless {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                buf.fill(b'\n');
                Ok(buf.len())
            }
        }
        let mut calls = 0;
        spawn(
            Concat::new(vec![Box::new(Endless)]),
            Keep::Pieces { spill: u64::MAX },
            0,
            move |_, _| {
                calls += 1;
                assert_eq!(calls, 1);
                false
            },
        )
        .join()
        .unwrap();
    }

    /// A source that says more waits for as long as it has any, as a
    /// file does.
    struct Ready(Vec<u8>, usize);

    impl Source for Ready {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = buf.len().min(self.0.len() - self.1);
            buf[..n].copy_from_slice(&self.0[self.1..self.1 + n]);
            self.1 += n;
            Ok(n)
        }

        fn more(&mut self, _: Duration) -> bool {
            self.1 < self.0.len()
        }
    }

    fn alone() -> Option<&'static Pool> {
        None
    }

    fn one() -> Option<&'static Pool> {
        static POOL: OnceLock<Option<Pool>> = OnceLock::new();
        POOL.get_or_init(|| Pool::new(1)).as_ref()
    }

    fn three() -> Option<&'static Pool> {
        static POOL: OnceLock<Option<Pool>> = OnceLock::new();
        POOL.get_or_init(|| Pool::new(3)).as_ref()
    }

    /// What a run sent, as one: the lines indexed, the bytes, each
    /// part's offset and the lines sent before it, whether the input
    /// ended in a newline, and the lines of each message.
    type Summed = (Indexed, Vec<u8>, Vec<(u64, usize)>, bool, Vec<usize>);

    fn summed(pool: fn() -> Option<&'static Pool>, parts: &[Vec<u8>], keep: Keep) -> Summed {
        let parts = (parts.iter())
            .map(|p| Box::new(Ready(p.clone(), 0)) as Box<dyn Source>)
            .collect();
        let (tx, rx) = mpsc::channel();
        spawn_on(pool, Concat::new(parts), keep, 0, move |_, p| {
            tx.send(p).is_ok()
        })
        .join()
        .unwrap();
        let ps: Vec<Progress> = rx.into_iter().collect();
        let (mut all, mut bytes, mut starts, mut each) =
            (Indexed::default(), Vec::new(), Vec::new(), Vec::new());
        for p in &ps {
            bytes.extend(sent(p).unwrap_or_default());
            match p {
                Progress::Part { offset } => starts.push((*offset, all.lines)),
                Progress::Data { indexed, .. } | Progress::Pieces { indexed, .. } => {
                    each.push(indexed.lines);
                    all.extend(indexed.clone());
                }
                _ => {}
            }
        }
        (all, bytes, starts, done(&ps).1, each)
    }

    /// How many messages held whole blocks alone, as a unit's does.
    fn whole(each: &[usize]) -> usize {
        let whole = |n: &&usize| **n > 0 && n.is_multiple_of(BLOCK_LINES);
        each.iter().filter(whole).count()
    }

    // Input that comes in bulk is indexed by several threads as it is
    // by one: colors, links and titles left on reach the lines after
    // them, in whichever thread's.
    #[test]
    fn reader_indexes_bulk_as_one_thread_does() {
        let part = |n: usize| {
            let mut out = Vec::new();
            for i in 0..n {
                let line = match i % 700 {
                    7 => format!("{i}\x1b[31mred on\n"),
                    300 => format!("{i}off\x1b[m\n"),
                    450 => format!("\x1b]2;title {i}\x07{i}\n"),
                    500 => "\x1b]8;;http://x\x1b\\link\n".into(),
                    650 => "end\x1b]8;;\x1b\\\r\n".into(),
                    _ => format!("{i}\x1b[32m{}\x1b[m\n", "x".repeat(i % 61)),
                };
                out.extend_from_slice(line.as_bytes());
            }
            out
        };
        let mut parts = vec![part(20_000), part(9_000), b"no newline".to_vec()];
        parts[0].extend_from_slice(b"cut off");
        let spill = |after| Keep::Pieces { spill: after };
        let input = [&parts[0][..], b"\n", &parts[1], &parts[2]].concat();
        let alone = summed(alone, &parts, spill(u64::MAX));
        assert_eq!(alone.0.lines, 29_002);
        assert_eq!(alone.1, input);
        for pool in [one, three] {
            let many = summed(pool, &parts, spill(u64::MAX));
            assert!(whole(&many.4) > whole(&alone.4) + 3, "{:?}", many.4);
            assert_eq!(
                (many.0, many.1, many.2, many.3),
                (alone.0.clone(), alone.1.clone(), alone.2.clone(), alone.3)
            );
        }
        let paged = summed(three, &parts, Keep::InPlace);
        assert_eq!((paged.0, paged.2), (alone.0.clone(), alone.2.clone()));
        assert!(paged.1.is_empty());
        let spilled = summed(three, &parts, spill(100_000));
        assert_eq!((spilled.0, spilled.1), (alone.0, alone.1));
    }

    // A color left on to the end is the workers' guess for the lines
    // after it, and a guess that is wrong costs only time.
    #[test]
    fn reader_indexes_bulk_in_a_color_left_on() {
        let mut text = b"\x1b[1mbold from here\n".to_vec();
        for i in 0..30_000 {
            text.extend_from_slice(format!("{i}\x1b[32mgreen\x1b[39m\n").as_bytes());
        }
        let alone = summed(alone, std::slice::from_ref(&text), Keep::InPlace);
        let many = summed(three, std::slice::from_ref(&text), Keep::InPlace);
        assert!(whole(&many.4) > 3, "{:?}", many.4);
        assert_eq!(many.0, alone.0);
    }

    // Lines too long for a block of them to be held are indexed as
    // they come, not kept back for the block's end.
    #[test]
    fn reader_holds_no_more_than_a_few_reads_back() {
        let line = [&b"x".repeat(HELD_MAX / 8)[..], b"\n"].concat();
        let text = line.repeat(4 * BLOCK_LINES);
        let alone = summed(alone, std::slice::from_ref(&text), Keep::InPlace);
        let many = summed(three, std::slice::from_ref(&text), Keep::InPlace);
        assert_eq!(many.0, alone.0);
        let most = many.4.iter().max().unwrap();
        assert!(*most <= 8 + 2, "{most} lines sent at once");
    }

    // SGR state carries from one input into the next.
    /// A paged buffer over `files`, filled by a reader with `pool`'s
    /// threads, and each progress it sent.
    fn paged(pool: fn() -> Option<&'static Pool>, files: &[&Temp]) -> (Buffer, Vec<Progress>) {
        let open = |t: &&Temp| File::open(t).unwrap();
        let parts = (files.iter())
            .map(|t| Box::new(open(t)) as Box<dyn Source>)
            .collect();
        let storage = Storage::Paged(files.iter().map(|t| PagedPart::new(open(t))).collect());
        let (tx, rx) = mpsc::channel();
        spawn_on(pool, Concat::new(parts), Keep::InPlace, 0, move |_, p| {
            tx.send(p).is_ok()
        })
        .join()
        .unwrap();
        (Buffer::new(storage, false), rx.into_iter().collect())
    }

    /// Whether the two hold the same lines, indexed the same.
    fn same(a: &Buffer, b: &Buffer) {
        assert_eq!(a.len(), b.len());
        assert_eq!((a.titles(), a.parts()), (b.titles(), b.parts()));
        assert_eq!(a.trailing_newline(), b.trailing_newline());
        for k in 0..a.blocks().max(b.blocks()) {
            assert_eq!(a.block_start(k), b.block_start(k), "block {k}");
            assert_eq!(a.block_parser(k), b.block_parser(k), "block {k}");
        }
        for i in 0..a.len() {
            assert_eq!(*a.line(i), *b.line(i), "line {i}");
            assert_eq!(a.starts_as_block(i), b.starts_as_block(i), "line {i}");
        }
    }

    // The workers read a file themselves, each its own part: what they
    // make of it is what one thread reading it in order does.
    #[test]
    fn reader_reads_a_file_on_many_threads_as_on_one() {
        let colored = |n: usize| {
            let mut out = Vec::new();
            for i in 0..n {
                let line = match i % 700 {
                    7 => format!("{i}\x1b[31mred on\n"),
                    300 => format!("{i}off\x1b[m\n"),
                    450 => format!("\x1b]2;title {i}\x07{i}\n"),
                    500 => "\x1b]8;;http://x\x1b\\link\n".into(),
                    650 => "end\x1b]8;;\x1b\\\r\n".into(),
                    _ => format!("{i}\x1b[32m{}\x1b[m\n", "x".repeat(i % 61)),
                };
                out.extend_from_slice(line.as_bytes());
            }
            out
        };
        // Blocks too long for a worker, among ones that are not.
        let long = |n: usize| {
            let mut out = colored(3000);
            for i in 0..n {
                out.extend_from_slice(format!("{i}\x1b[1m").as_bytes());
                out.resize(out.len() + 80_000, b'x');
                out.push(b'\n');
            }
            out.extend(colored(3000));
            out
        };
        let mut first = colored(60_000);
        first.extend_from_slice(b"cut off");
        let files = [
            temp(&first),
            temp(&colored(40_000)),
            temp(&long(150)),
            temp(b"no newline"),
        ];
        let files: Vec<&Temp> = files.iter().collect();
        let (mut alone, sent) = paged(alone, &files);
        sent.into_iter().for_each(|p| alone.apply(p));
        assert_eq!(alone.len(), 60_001 + 40_000 + 6150 + 1);
        for pool in [one, three] {
            let (mut many, sent) = paged(pool, &files);
            sent.into_iter().for_each(|p| many.apply(p));
            same(&many, &alone);
        }
    }

    // The file is read on from wherever the reads before it ended: at
    // a block's first line or inside it, or anywhere else.
    #[test]
    fn file_goes_on_from_where_the_reads_before_ended() {
        let text: Vec<u8> = (0..20_000)
            .flat_map(|i| match i % 900 {
                100 => format!("\x1b[31mred {i}\n").into_bytes(),
                500 => format!("\x1b]2;t{i}\x07off {i}\x1b[m\n").into_bytes(),
                _ => format!("line {i}\n").into_bytes(),
            })
            .collect();
        let file = temp(&text);
        let open = || File::open(&file).unwrap();
        let mut want = Buffer::new(Storage::Paged(vec![PagedPart::new(open())]), false);
        let mut ix = Indexer::new();
        want.apply(Progress::Data {
            chunk: None,
            indexed: ix.feed(&text),
        });
        let line = |n: usize| memchr::memchr_iter(b'\n', &text).nth(n - 1).unwrap() + 1;
        let b = BLOCK_LINES;
        let pool = three().unwrap();
        for at in [
            0,
            line(b),
            line(b) + 3,
            line(b + 9),
            line(b + 9) + 3,
            line(3 * b) - 1,
        ] {
            let mut sent = Vec::new();
            let mut out = Out {
                sink: |_, p| {
                    sent.push(p);
                    true
                },
                generation: 0,
                spill: None,
                pieces: Vec::new(),
            };
            let mut lines = Lines::new(Some(pool));
            let before = lines.ix.feed(&text[..at]);
            assert!(out.send(before));
            let (file, end) = (Arc::new(open()), text.len() as u64);
            assert_eq!(lines.file(pool, &file, at as u64, end, &mut out), Some(end));
            assert!(lines.joined > 0, "at {at}: no worker read any of it");
            let mut buf = Buffer::new(Storage::Paged(vec![PagedPart::new(open())]), false);
            sent.into_iter().for_each(|p| buf.apply(p));
            same(&buf, &want);
        }
    }

    // A file written to after its lines are found is not what was
    // found: from the first line that differs it is read in order, as
    // it is.
    #[test]
    fn file_changed_since_its_lines_were_found_is_read_in_order() {
        let was: Vec<u8> = (0..200_000)
            .flat_map(|i| format!("line {i}\n").into_bytes())
            .collect();
        let half = was.len() / 2;
        // A line end gone: among the lines a worker reads, and among
        // those read in order, before the first block and in the last.
        let without = |from: usize| {
            let end = from + memchr::memchr(b'\n', &was[from..]).unwrap();
            [&was[..end], b" ", &was[end + 1..]].concat()
        };
        let changed = [
            without(half),
            without(READ_SIZE),
            without(was.len() - 30),
            // The file cut short.
            was[..half + 3].to_vec(),
        ];
        let pool = three().unwrap();
        for now in changed {
            let file = temp(&was);
            let open = || File::open(&file).unwrap();
            let mut sent = Vec::new();
            let mut out = Out {
                sink: |_, p| {
                    sent.push(p);
                    true
                },
                generation: 0,
                spill: None,
                pieces: Vec::new(),
            };
            let mut lines = Lines::new(Some(pool));
            let first = lines.ix.feed(&was[..READ_SIZE]);
            assert!(out.send(first));
            let (f, at) = (Arc::new(open()), READ_SIZE as u64);
            let found = lines.find(pool, &f, at, was.len() as u64).unwrap();
            std::fs::write(&file, &now).unwrap();
            let to = lines.read_found(pool, &f, &found, &mut out).unwrap() as usize;
            // As the reader goes on.
            let rest = lines.ix.feed(&now[to..]);
            assert!(out.send(rest) && out.send(lines.ix.finish()));
            let mut buf = Buffer::new(Storage::Paged(vec![PagedPart::new(open())]), false);
            buf.apply(Progress::Part { offset: 0 });
            sent.into_iter().for_each(|p| buf.apply(p));
            buf.apply(Progress::Done {
                err: None,
                trailing_newline: now.ends_with(b"\n"),
            });
            let (mut alone, sent) = paged(alone, &[&file]);
            sent.into_iter().for_each(|p| alone.apply(p));
            let ends = now.iter().filter(|b| **b == b'\n').count();
            assert_eq!(alone.len(), ends + usize::from(!now.ends_with(b"\n")));
            same(&buf, &alone);
        }
    }

    #[test]
    fn reader_fills_a_buffer() {
        let mut b = Buffer::new(Storage::Pieces(Vec::new()), false);
        for p in run(vec![mem("\x1b[31mone"), mem("\ntwo\n")], false) {
            b.apply(p);
        }
        assert_eq!(lines(&b), ["one", "", "two"]);
        assert_eq!(b.line(0).runs.len(), 1);
        assert_eq!(b.line(0).runs[0].style, red());
        assert_eq!(b.line(2).runs, b.line(0).runs);
    }

    fn in_file(p: &Progress) -> bool {
        matches!(p, Progress::Pieces { pieces, .. } if matches!(pieces[..], [Piece::File { .. }]))
    }

    // What is read past the bytes kept in memory is written to a file
    // and read back from it: the buffer's lines, and what it writes
    // out, are the input's.
    #[test]
    fn reader_spills_past_what_it_keeps() {
        let input = ["\x1b[31mone\n", "two\nthree", "\nfour\n"];
        let parts = input.iter().map(|s| drip(s.as_bytes(), 64, Duration::ZERO));
        let ps = run_keeping(parts.collect(), Keep::Pieces { spill: 9 });
        let kinds: Vec<bool> = ps
            .iter()
            .filter(|p| sent(p).is_some())
            .map(in_file)
            .collect();
        assert_eq!(kinds, [false, true, true]);
        let mut b = Buffer::new(Storage::Pieces(Vec::new()), false);
        ps.into_iter().for_each(|p| b.apply(p));
        assert_eq!(lines(&b), ["one", "two", "three", "", "four"]);
        assert_eq!(b.line(4).runs[0].style, red());
        // The chunk in memory, and the file's bytes as one piece.
        assert_eq!(b.pieces().0, 2);
        let mut out = Vec::new();
        b.write_to(&mut out).unwrap();
        assert_eq!(out, b"\x1b[31mone\ntwo\nthree\n\nfour\n");
        assert!(b.read_error().is_none());
    }

    // A chunk that would fit in what memory is left still follows the
    // others into the file.
    #[test]
    fn spill_goes_on_once_begun() {
        let mut s = Spill::new(4, spill::create);
        let pieces = [&b"abc"[..], b"de", b"f", b"gh"].map(|chunk| s.piece(chunk));
        assert!(matches!(pieces[0], Piece::Bytes { .. }));
        let at = |p: &Piece| match p {
            Piece::File { start, len, .. } => Some((*start, *len)),
            Piece::Bytes { .. } => None,
        };
        let placed: Vec<_> = pieces[1..].iter().map(at).collect();
        assert_eq!(placed, [Some((0, 2)), Some((2, 1)), Some((3, 2))]);
    }

    static MADE: AtomicUsize = AtomicUsize::new(0);

    fn no_file() -> io::Result<File> {
        MADE.fetch_add(1, Ordering::Relaxed);
        Err(io::Error::other("no room"))
    }

    fn no_writes() -> io::Result<File> {
        File::open("/dev/null")
    }

    // With no file to write to, or one that takes no more, the bytes
    // stay in memory, and no other file is tried.
    #[test]
    fn spill_keeps_what_it_cannot_write() {
        for create in [no_file as fn() -> io::Result<File>, no_writes] {
            let mut s = Spill::new(2, create);
            for chunk in [&b"ab"[..], b"cd", b"ef"] {
                let piece = s.piece(chunk);
                assert!(matches!(piece, Piece::Bytes { .. }), "{chunk:?}");
            }
        }
        assert_eq!(MADE.load(Ordering::Relaxed), 1);
    }

    // Each file is read back in place, the newline given the first
    // included, and SGR state carries across them.
    #[test]
    fn reader_fills_a_paged_buffer() {
        let (a, c) = (temp(b"\x1b[31mone"), temp(b"\ntwo\n"));
        let open = || [&a, &c].map(|p| File::open(p).unwrap());
        let parts = open().into_iter().map(PagedPart::new).collect();
        let mut b = Buffer::new(Storage::Paged(parts), false);
        let sources = open()
            .into_iter()
            .map(|f| Box::new(f) as Box<dyn Source>)
            .collect();
        for p in run(sources, true) {
            b.apply(p);
        }
        assert_eq!(lines(&b), ["one", "", "two"]);
        assert!(b.read_error().is_none(), "{:?}", b.read_error());
        assert_eq!(b.line(0).runs[0].style, red());
        assert_eq!(b.line(2).runs, b.line(0).runs);
    }
}
