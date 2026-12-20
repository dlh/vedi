//! Reads the input on a thread of its own, indexing it as it comes.

use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::text::buffer::{Progress, ReadError};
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

/// Reads `src` to its end, sending `sink` each chunk indexed, each
/// part boundary, and `Done`. Reads that come close together are sent
/// as one chunk, but for the first, which is sent as it comes so the
/// first screen does not wait. A paged buffer reads its files in
/// place, so no bytes are sent. Stops early once `sink` returns `false`.
/// That is noticed only after a read returns, so the handle must not be
/// joined while a source, such as a tty, may block: the process exits
/// with the thread still waiting.
pub fn spawn(
    mut src: Concat,
    paged: bool,
    generation: Gen,
    mut sink: impl FnMut(Gen, Progress) -> bool + Send + 'static,
) -> JoinHandle<()> {
    thread::Builder::new()
        .name("vedi-reader".into())
        .spawn(move || {
            let mut ix = Indexer::new();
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
                    let p = Progress::Data {
                        indexed: ix.feed(data),
                        chunk: (!paged).then(|| Arc::from(data)),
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
mod tests {
    use std::fs::File;
    use std::io;
    use std::sync::mpsc;

    use super::*;
    use crate::text::buffer::tests::{red, temp};
    use crate::text::buffer::{Buffer, PagedPart, Storage};
    use crate::text::source::Source;
    use crate::text::source::tests::mem;

    fn run(parts: Vec<Box<dyn Source>>, paged: bool) -> Vec<Progress> {
        let (tx, rx) = mpsc::channel();
        spawn(Concat::new(parts), paged, 7, move |g, p| {
            assert_eq!(g, 7);
            tx.send(p).is_ok()
        })
        .join()
        .unwrap();
        rx.into_iter().collect()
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
                Progress::Data { chunk: Some(c), .. } => {
                    seen.push_str(std::str::from_utf8(c).unwrap())
                }
                Progress::Part { offset } => parts.push((seen.clone(), *offset)),
                _ => {}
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

    fn chunks(ps: &[Progress]) -> Vec<&[u8]> {
        ps.iter()
            .filter_map(|p| match p {
                Progress::Data { chunk, .. } => chunk.as_deref(),
                _ => None,
            })
            .collect()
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
                Progress::Data { indexed, .. } => indexed.lines,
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
                Progress::Data { chunk: Some(c), .. } => {
                    seen.push_str(std::str::from_utf8(c).unwrap())
                }
                Progress::Part { offset } => parts.push((seen.clone(), *offset)),
                _ => {}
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
            false,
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
        let mut b = Buffer::new(Storage::Memory(Vec::new()), false);
        for p in run(vec![mem("\x1b[31mone"), mem("\ntwo\n")], false) {
            b.apply(p);
        }
        assert_eq!(lines(&b), ["one", "", "two"]);
        assert_eq!(b.line(0).runs.len(), 1);
        assert_eq!(b.line(0).runs[0].style, red());
        assert_eq!(b.line(2).runs, b.line(0).runs);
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
