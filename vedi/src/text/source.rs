//! The inputs, read one after another as one.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Stdin};
use std::time::Duration;

use crate::sys::poll;
use crate::text::buffer::ReadError;

/// One input: stdin, a file, or a command's output.
pub trait Source: Send {
    /// `Ok(0)` is the end.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize>;

    /// Whether bytes come within `within`, so a read returns at once.
    /// `false` from a source that cannot tell, and at an end a read
    /// may wait at: the reader sends what it holds before such a read.
    fn more(&mut self, _within: Duration) -> bool {
        false
    }

    /// What went wrong, learned only at the end: a command's exit
    /// status.
    fn read_error(&mut self) -> Option<ReadError> {
        None
    }

    /// The file a read reads on in, when the bytes read are the
    /// file's as they are: they can then be read at any place, by any
    /// thread.
    fn file(&mut self) -> Option<&mut File> {
        None
    }
}

impl Source for Stdin {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        Read::read(self, buf)
    }

    fn more(&mut self, within: Duration) -> bool {
        poll::readable(self, within)
    }
}

impl Source for File {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        Read::read(self, buf)
    }

    fn more(&mut self, within: Duration) -> bool {
        poll::readable(self, within)
    }

    fn file(&mut self) -> Option<&mut File> {
        Some(self)
    }
}

impl Source for io::Empty {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Ok(0)
    }
}

/// Cuts each run of blank lines to its first, over reads that end
/// anywhere: a line is blank when it has no bytes, or only the `\r` of
/// a CRLF.
#[derive(Default)]
pub struct Squeezer {
    /// The bytes read are inside a line.
    mid: bool,
    /// A `\r` at a line's start, kept back until the next byte tells
    /// whether its line is blank.
    cr: bool,
    /// The line before was blank.
    blank: bool,
}

impl Squeezer {
    /// Adds what stays of `data` to `out`.
    pub fn feed(&mut self, data: &[u8], out: &mut Vec<u8>) {
        let start = out.len();
        out.push(0);
        out.extend_from_slice(data);
        let kept = self.keep(&mut out[start..], 1, 1 + data.len());
        out.truncate(start + kept);
    }

    /// The `\r` kept back, at the input's end: it is text after all.
    pub fn finish(&mut self) -> Option<u8> {
        let cr = std::mem::take(&mut self.cr);
        if cr {
            (self.blank, self.mid) = (false, true);
        }
        cr.then_some(b'\r')
    }

    /// Moves the bytes of `buf[from..to]` that stay to its start, and
    /// returns how many. A `\r` kept back by the read before has
    /// `buf[0]` left for it, so no byte is written past where it is read.
    fn keep(&mut self, buf: &mut [u8], from: usize, to: usize) -> usize {
        let (mut r, mut w) = (from, 0);
        while r < to {
            if self.mid {
                let end = memchr::memchr(b'\n', &buf[r..to]).map_or(to, |i| r + i + 1);
                buf.copy_within(r..end, w);
                w += end - r;
                self.mid = buf[end - 1] != b'\n';
                r = end;
                continue;
            }
            let b = buf[r];
            r += 1;
            match b {
                b'\n' => {
                    if !self.blank {
                        if self.cr {
                            buf[w] = b'\r';
                            w += 1;
                        }
                        buf[w] = b'\n';
                        w += 1;
                    }
                    (self.cr, self.blank) = (false, true);
                }
                b'\r' if !self.cr => self.cr = true,
                _ => {
                    if self.cr {
                        buf[w] = b'\r';
                        w += 1;
                    }
                    buf[w] = b;
                    w += 1;
                    (self.cr, self.blank, self.mid) = (false, false, true);
                }
            }
        }
        w
    }
}

/// A source read through a `Squeezer`.
pub struct Squeeze<S> {
    src: S,
    state: Squeezer,
    done: bool,
}

impl<S: Source> Squeeze<S> {
    pub fn new(src: S) -> Squeeze<S> {
        Squeeze {
            src,
            state: Squeezer::default(),
            done: false,
        }
    }
}

impl<S: Source> Source for Squeeze<S> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.done || buf.is_empty() {
            return Ok(0);
        }
        loop {
            let held = usize::from(self.state.cr);
            // No room to read the byte after it: the `\r` goes as text.
            let n = match buf.len() == held {
                true => 0,
                false => self.src.read(&mut buf[held..])?,
            };
            if n == 0 {
                self.done = buf.len() > held;
                return Ok(match self.state.finish() {
                    Some(cr) => {
                        buf[0] = cr;
                        1
                    }
                    None => 0,
                });
            }
            // Every byte read may have been of blank lines; a 0 would
            // read as the end.
            match self.state.keep(buf, held, held + n) {
                0 => {}
                kept => return Ok(kept),
            }
        }
    }

    fn more(&mut self, within: Duration) -> bool {
        self.src.more(within)
    }

    fn read_error(&mut self) -> Option<ReadError> {
        self.src.read_error()
    }
}

impl Source for Box<dyn Source> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (**self).read(buf)
    }

    fn more(&mut self, within: Duration) -> bool {
        (**self).more(within)
    }

    fn read_error(&mut self) -> Option<ReadError> {
        (**self).read_error()
    }

    fn file(&mut self) -> Option<&mut File> {
        (**self).file()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Chunk {
    Data(usize),
    /// The next part begins, the first included.
    Part,
    Eof,
}

/// Parts one after another, each but the last ending in a newline: a
/// part that ends mid-line is given one, so the next part's first line
/// is its own; the last ends as it ends, so a text whose last row was
/// not blank is known not to have been.
pub struct Concat {
    parts: Vec<Box<dyn Source>>,
    cur: usize,
    /// The last byte read from the current part; `\n` before any.
    last: u8,
    /// The next read announces part `cur`.
    part_due: bool,
    /// What the part that ended the input reported.
    err: Option<ReadError>,
}

impl Concat {
    pub fn new(parts: Vec<Box<dyn Source>>) -> Concat {
        Concat {
            part_due: !parts.is_empty(),
            parts,
            cur: 0,
            last: b'\n',
            err: None,
        }
    }

    /// Each part through `Squeeze`: a run of blank lines ends with its
    /// part.
    pub fn squeeze(mut self) -> Concat {
        self.parts = (self.parts.into_iter())
            .map(|p| Box::new(Squeeze::new(p)) as Box<dyn Source>)
            .collect();
        self
    }

    pub fn read(&mut self, buf: &mut [u8]) -> io::Result<Chunk> {
        // A source's 0 for an empty `buf` would read as its end.
        if buf.is_empty() {
            return Ok(Chunk::Data(0));
        }
        loop {
            if self.part_due {
                self.part_due = false;
                return Ok(Chunk::Part);
            }
            let Some(src) = self.parts.get_mut(self.cur) else {
                return Ok(Chunk::Eof);
            };
            let n = match src.read(buf) {
                Ok(n) => n,
                // A signal, such as a resize, is no reason to stop.
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            if n > 0 {
                self.last = buf[n - 1];
                return Ok(Chunk::Data(n));
            }
            if let Some(e) = src.read_error() {
                self.err = Some(e);
                self.cur = self.parts.len();
                return Ok(Chunk::Eof);
            }
            self.cur += 1;
            let last = std::mem::replace(&mut self.last, b'\n');
            if self.cur < self.parts.len() {
                self.part_due = true;
                if last != b'\n' {
                    buf[0] = b'\n';
                    return Ok(Chunk::Data(1));
                }
            }
        }
    }

    /// Whether the part being read has bytes within `within`, as its
    /// source's `more` tells.
    pub fn more(&mut self, within: Duration) -> bool {
        !self.part_due
            && self
                .parts
                .get_mut(self.cur)
                .is_some_and(|src| src.more(within))
    }

    /// The error a part reported at its end, which ended the input.
    pub fn read_error(&mut self) -> Option<ReadError> {
        self.err.take()
    }

    /// The part being read, as its source's `file` tells.
    pub fn file(&mut self) -> Option<&mut File> {
        match self.part_due {
            true => None,
            false => self.parts.get_mut(self.cur)?.file(),
        }
    }

    /// Goes on at `to` in `file`, as after a read that ended there in
    /// `last`.
    pub fn skip(&mut self, to: u64, last: u8) -> io::Result<()> {
        if let Some(f) = self.file() {
            f.seek(SeekFrom::Start(to))?;
            self.last = last;
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A part read `step` bytes at a time.
    pub(crate) struct Mem {
        data: &'static [u8],
        step: usize,
    }

    impl Source for Mem {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = buf.len().min(self.step).min(self.data.len());
            buf[..n].copy_from_slice(&self.data[..n]);
            self.data = &self.data[n..];
            Ok(n)
        }
    }

    pub(crate) fn mem(data: &'static str) -> Box<dyn Source> {
        Box::new(Mem {
            data: data.as_bytes(),
            step: usize::MAX,
        })
    }

    /// Reads `c` with a buffer of `size`, writing `|` for each part
    /// boundary.
    fn read_all(c: &mut Concat, size: usize) -> String {
        let mut buf = vec![0; size];
        let mut out = String::new();
        loop {
            match c.read(&mut buf).unwrap() {
                Chunk::Data(n) => out.push_str(std::str::from_utf8(&buf[..n]).unwrap()),
                Chunk::Part => out.push('|'),
                Chunk::Eof => return out,
            }
        }
    }

    // Each part is announced before its first byte. An unterminated
    // part is given the newline it lacks so the next starts a line of
    // its own; the last is kept as it ended; an empty part adds nothing
    // but its boundary.
    #[test]
    fn concat_joins_parts() {
        let mut c = Concat::new(vec![mem("ab"), mem(""), mem("c\nd")]);
        assert_eq!(read_all(&mut c, 64), "|ab\n||c\nd");
    }

    #[test]
    fn concat_keeps_last_ending() {
        let mut c = Concat::new(vec![mem("ab\ncd")]);
        assert_eq!(read_all(&mut c, 64), "|ab\ncd");
    }

    #[test]
    fn concat_of_nothing_is_eof() {
        let mut c = Concat::new(Vec::new());
        assert_eq!(read_all(&mut c, 64), "");
    }

    #[test]
    fn concat_gives_no_newline_to_a_part_that_has_one() {
        let mut c = Concat::new(vec![mem("a\n"), mem("b\n")]);
        assert_eq!(read_all(&mut c, 64), "|a\n|b\n");
    }

    // A part whose last bytes fill the buffer gets its newline from the
    // next read, before the next part begins.
    #[test]
    fn concat_newline_after_a_full_buffer() {
        let mut c = Concat::new(vec![mem("ab"), mem("c\n")]);
        let mut buf = [0; 2];
        assert_eq!(c.read(&mut buf).unwrap(), Chunk::Part);
        assert_eq!(c.read(&mut buf).unwrap(), Chunk::Data(2));
        assert_eq!(&buf, b"ab");
        assert_eq!(c.read(&mut buf).unwrap(), Chunk::Data(1));
        assert_eq!(buf[0], b'\n');
        assert_eq!(c.read(&mut buf).unwrap(), Chunk::Part);
        assert_eq!(read_all(&mut c, 2), "c\n");
    }

    #[test]
    fn concat_reads_parts_in_small_steps() {
        let one = Box::new(Mem {
            data: b"ab",
            step: 1,
        });
        let mut c = Concat::new(vec![one, mem(""), mem("c\nd")]);
        assert_eq!(read_all(&mut c, 1), "|ab\n||c\nd");
    }

    /// What `Squeeze` leaves of `data`, read `step` bytes at a time
    /// into a buffer of `size`.
    fn squeezed(data: &'static str, step: usize, size: usize) -> String {
        let data = data.as_bytes();
        let mut s = Squeeze::new(Mem { data, step });
        let mut buf = vec![0; size];
        let mut out = Vec::new();
        loop {
            match s.read(&mut buf).unwrap() {
                0 => return String::from_utf8(out).unwrap(),
                n => out.extend_from_slice(&buf[..n]),
            }
        }
    }

    // A run of blank lines is cut to its first, wherever a read ends.
    // A line of spaces is not blank; a CRLF alone is.
    #[test]
    fn squeeze_cuts_blank_runs() {
        for (data, want) in [
            ("a\n\n\n\nb\n", "a\n\nb\n"),
            ("\n\n\na\n\nb\n\n\n", "\na\n\nb\n\n"),
            ("a\nb\n\nc", "a\nb\n\nc"),
            ("a\n \n \n\n\nb", "a\n \n \n\nb"),
            ("a\r\n\r\n\r\n\n\r\nb\r\n", "a\r\n\r\nb\r\n"),
            ("a\n\n\rb\n\r\rc\n\r", "a\n\n\rb\n\r\rc\n\r"),
            ("\n\n\n", "\n"),
            ("", ""),
        ] {
            for (step, size) in [(usize::MAX, 64), (1, 64), (3, 2), (2, 3)] {
                assert_eq!(squeezed(data, step, size), want, "{data:?} {step} {size}");
            }
        }
    }

    // A buffer of one byte has no room to read past a `\r`.
    #[test]
    fn squeeze_into_one_byte() {
        assert_eq!(squeezed("a\n\n\nb\n", 1, 1), "a\n\nb\n");
        assert_eq!(squeezed("a\n\rb", 1, 1), "a\n\rb");
    }

    // Fed in pieces, the cut is the same; the last `\r` is owed at the end.
    #[test]
    fn squeezer_feeds() {
        let mut s = Squeezer::default();
        let mut out = Vec::new();
        for piece in ["a\n", "\n", "\n\r", "\n\nb\n\r"] {
            s.feed(piece.as_bytes(), &mut out);
        }
        assert_eq!(out, b"a\n\nb\n");
        assert_eq!(s.finish(), Some(b'\r'));
        assert_eq!(s.finish(), None);
    }

    // The end is read once: a command's pipe is not read after it.
    #[test]
    fn squeeze_passes_the_read_error_on() {
        let mut s = Squeeze::new(Failing);
        assert_eq!(s.read(&mut [0; 8]).unwrap(), 0);
        assert!(s.read_error().is_some());
    }

    struct Failing;

    impl Source for Failing {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Ok(0)
        }

        fn read_error(&mut self) -> Option<ReadError> {
            Some(ReadError::Command("exit status 1".into()))
        }
    }

    // A command's failure ends the input, as a read error would.
    #[test]
    fn concat_stops_at_a_part_read_error() {
        let mut c = Concat::new(vec![mem("a"), Box::new(Failing), mem("b")]);
        assert_eq!(read_all(&mut c, 64), "|a\n|");
        assert!(matches!(c.read_error(), Some(ReadError::Command(s)) if s == "exit status 1"));
    }
}
