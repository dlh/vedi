//! Reads the input on a thread of its own, indexing it as it comes.

use std::fs::File;
use std::io;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::sys::spill;
use crate::text::buffer::{Piece, Progress, ReadError};
use crate::text::index::Indexer;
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

/// Reads `src` to its end, sending `sink` each chunk indexed, each
/// part boundary, and `Done`. Reads that come close together are sent
/// as one chunk, but for the first, which is sent as it comes so the
/// first screen does not wait. `keep` says where the bytes are kept.
/// Stops early once `sink` returns `false`.
/// That is noticed only after a read returns, so the handle must not be
/// joined while a source, such as a tty, may block: the process exits
/// with the thread still waiting.
pub fn spawn(
    mut src: Concat,
    keep: Keep,
    generation: Gen,
    mut sink: impl FnMut(Gen, Progress) -> bool + Send + 'static,
) -> JoinHandle<()> {
    thread::Builder::new()
        .name("vedi-reader".into())
        .spawn(move || {
            let mut ix = Indexer::new();
            let mut spill = match keep {
                Keep::InPlace => None,
                Keep::Pieces { spill: after } => Some(Spill::new(after, spill::create)),
            };
            let mut buf = vec![0; READ_SIZE];
            // The bytes of `buf` read and not sent, and when the first
            // of them came.
            let mut n = 0;
            let mut since = None;
            let mut first = true;
            let mut trailing_newline = false;
            let err = loop {
                let got = src.read(&mut buf[n..]);
                if let Ok(Chunk::Data(m)) = got {
                    n += m;
                    let left =
                        JOIN_FOR.saturating_sub(since.get_or_insert_with(Instant::now).elapsed());
                    if !first && n < buf.len() && !left.is_zero() && src.more(left.min(JOIN_GAP)) {
                        continue;
                    }
                }
                if n > 0 {
                    let data = &buf[..n];
                    trailing_newline = data.last() == Some(&b'\n');
                    let indexed = ix.feed(data);
                    let p = match &mut spill {
                        None => Progress::Data {
                            chunk: None,
                            indexed,
                        },
                        Some(s) => Progress::Pieces {
                            pieces: vec![s.piece(data)],
                            indexed,
                        },
                    };
                    (n, since, first) = (0, None, false);
                    if !sink(generation, p) {
                        return;
                    }
                }
                match got {
                    Ok(Chunk::Data(_)) => {}
                    Ok(Chunk::Part) => {
                        let offset = ix.offset();
                        if !sink(generation, Progress::Part { offset }) {
                            return;
                        }
                    }
                    Ok(Chunk::Eof) => break src.read_error(),
                    Err(e) => break Some(ReadError::Io(Arc::new(e))),
                }
            };
            let indexed = ix.finish();
            if sink(
                generation,
                Progress::Data {
                    chunk: None,
                    indexed,
                },
            ) {
                sink(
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
    use std::sync::mpsc;

    use super::*;
    use crate::text::buffer::tests::{red, temp};
    use crate::text::buffer::{Buffer, PagedPart, Storage};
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

    // SGR state carries from one input into the next.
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
