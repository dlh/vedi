//! The input as bytes, in memory or on disk, with lines decoded on
//! demand from the index.

use std::cell::{Cell, Ref, RefCell};
use std::fmt;
use std::fs::File;
use std::io::{self, Write};
use std::ops::Range;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::sync::Arc;
use std::time::SystemTime;

use crate::text::ansi::{self, Link, Parser, Run};
use crate::text::index::{BLOCK_LINES, Block, Indexed};
use crate::view::style::Style;

/// A line index and a char index within it. `col` may equal the line's
/// length, meaning after its last char.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

/// One line, decoded. `title` is the window title in effect once the
/// line is drawn: set on it, or carried from a line before.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Line {
    pub text: Vec<char>,
    pub runs: Vec<Run>,
    pub title: Option<Arc<str>>,
}

/// Gives `line` the colors of `theirs`, only where the two read the
/// same, and only a line with no style or link of its own. Whether it
/// did.
fn paint(line: &mut Line, theirs: &Line) -> bool {
    let same = line.unstyled() && theirs.text == line.text;
    if same {
        line.runs = theirs.runs.clone();
        line.runs.iter_mut().for_each(|r| r.link = None);
    }
    same
}

impl Line {
    /// Whether no char of the line has a style or a link.
    pub fn unstyled(&self) -> bool {
        (self.runs.iter()).all(|r| r.style == Style::default() && r.link.is_none())
    }
}

#[derive(Clone, Debug)]
pub enum ReadError {
    Io(Arc<io::Error>),
    /// Indexed bytes are gone: the file shrank.
    Truncated,
    /// What a command source reported.
    Command(String),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ReadError::Io(e) => e.fmt(f),
            ReadError::Truncated => f.write_str("input truncated"),
            ReadError::Command(s) => f.write_str(s),
        }
    }
}

impl std::error::Error for ReadError {}

pub enum Storage {
    /// Files read back in place, one per input.
    Paged(Vec<PagedPart>),
    /// Bytes in pieces, in the order they are read, each in memory or
    /// in a file. Input read once, a pipe or a command's output: its
    /// first bytes in memory and the rest in a temporary file. Text
    /// made here, as the help is, all in memory. And the lines of a
    /// text, listed: bytes the text's storage keeps, and between them
    /// the few kept for the list.
    Pieces(Vec<Piece>),
}

/// Bytes read where they are kept: in a chunk in memory, or in a file.
#[derive(Clone)]
pub enum Piece {
    Bytes {
        chunk: Arc<[u8]>,
        start: usize,
        len: usize,
    },
    File {
        file: Arc<File>,
        start: u64,
        len: usize,
    },
}

impl Piece {
    /// A piece of its own bytes.
    pub fn own(bytes: &[u8]) -> Piece {
        Piece::Bytes {
            chunk: bytes.into(),
            start: 0,
            len: bytes.len(),
        }
    }

    fn len(&self) -> usize {
        match self {
            Piece::Bytes { len, .. } | Piece::File { len, .. } => *len,
        }
    }

    /// Takes `next` in when it goes on where this ends, in the same
    /// chunk or file: lines that follow one another stay one piece.
    fn join(&mut self, next: &Piece) -> bool {
        match (self, next) {
            (
                Piece::Bytes { chunk, start, len },
                Piece::Bytes {
                    chunk: c,
                    start: s,
                    len: n,
                },
            ) if Arc::ptr_eq(chunk, c) && *start + *len == *s => *len += n,
            (
                Piece::File { file, start, len },
                Piece::File {
                    file: f,
                    start: s,
                    len: n,
                },
            ) if Arc::ptr_eq(file, f) && *start + *len as u64 == *s => *len += n,
            _ => return false,
        }
        true
    }
}

pub struct PagedPart {
    pub file: Arc<File>,
    /// Where the file's bytes begin in the input: its `Progress::Part`'s
    /// offset, which is 0 for the first.
    pub start: u64,
    /// The file as it was opened, before any of it was read.
    stamp: Option<Stamp>,
}

/// A file's size and when it was last written: a write to it changes
/// one or the other. Then when its inode last changed, which a write
/// sets too, and nobody can set back.
#[derive(PartialEq, Eq)]
struct Stamp(u64, Option<SystemTime>, (i64, i64));

impl Stamp {
    fn of(file: &File) -> Option<Stamp> {
        let m = file.metadata().ok()?;
        let changed = (m.ctime(), m.ctime_nsec());
        Some(Stamp(m.len(), m.modified().ok(), changed))
    }

    /// Whether the two are of one size and time of writing.
    fn written_as(&self, other: &Stamp) -> bool {
        (self.0, self.1) == (other.0, other.1)
    }
}

impl PagedPart {
    /// Whether `differs` of the file as it was opened and as it is; one
    /// that cannot be asked differs.
    fn differs(&self, differs: impl Fn(&Stamp, &Stamp) -> bool) -> bool {
        match (&self.stamp, Stamp::of(&self.file)) {
            (Some(was), Some(now)) => differs(was, &now),
            (None, None) => false,
            _ => true,
        }
    }

    /// `file`, just opened, as the input's first part.
    pub fn new(file: File) -> PagedPart {
        PagedPart {
            stamp: Stamp::of(&file),
            file: Arc::new(file),
            start: 0,
        }
    }
}

/// What the reader thread sends the buffer.
pub enum Progress {
    /// `chunk` is the bytes indexed, kept in memory by a `Pieces`
    /// buffer.
    Data {
        chunk: Option<Arc<[u8]>>,
        indexed: Indexed,
    },
    /// `pieces` are the bytes indexed, kept by a `Pieces` buffer.
    Pieces {
        pieces: Vec<Piece>,
        indexed: Indexed,
    },
    /// The next input begins at `offset`.
    Part { offset: u64 },
    Done {
        err: Option<ReadError>,
        trailing_newline: bool,
    },
}

/// Blocks kept decoded: a screen across a block edge holds two, and
/// pinned lines a third.
pub const CACHED_BLOCKS: usize = 4;
/// Decoded bytes past which older blocks go: a block of long lines can
/// take megabytes. The block just decoded always stays.
const CACHED_BYTES: usize = 1 << 20;

/// Block `block`, decoded when it ended at `end`. A block cut short by
/// a read holds fewer lines than it should, and `err` says why.
struct Decoded {
    block: usize,
    end: u64,
    /// How many lines the colors had, while a line here waits for its
    /// own; `None` once no more colors can change it.
    awaits: Option<usize>,
    lines: Vec<Line>,
    err: Option<ReadError>,
    size: usize,
    /// The `tick` it was last read at.
    used: Cell<u64>,
}

/// How a text numbers its lines: where each input begins, and how
/// many lines it has. Kept for a list of a text that is gone.
pub struct Numbers {
    parts: Vec<usize>,
    n: usize,
}

impl Numbers {
    pub fn lines(&self) -> usize {
        self.n
    }

    /// The input line `i` came from, and the lines it holds, as
    /// `Buffer::part` has them.
    pub fn part(&self, i: usize) -> (usize, Range<usize>) {
        part(&self.parts, self.n, i)
    }
}

fn part(parts: &[usize], n: usize, i: usize) -> (usize, Range<usize>) {
    match parts.partition_point(|&s| s <= i) {
        0 => (0, 0..n),
        k => {
            let end = parts.get(k).copied().unwrap_or(n);
            (k - 1, parts[k - 1]..end)
        }
    }
}

/// What a `--highlight` command printed of an input, for its colors alone: the
/// text, search and every byte written stay the input's.
struct FileColors {
    new: Buffer,
    /// The colors of the text this one replaced, for the lines `new`
    /// has yet to reach.
    old: Option<Buffer>,
    /// Whether `Buffer::take_colors_differ` has told of `new`.
    judged: Cell<bool>,
}

impl FileColors {
    /// Whether `new`, all read, is worth keeping in place of `old`. Far
    /// fewer lines are a file caught while it is rewritten, whose colors
    /// would leave the whole one plain.
    fn replaces(new: &Buffer, old: &Buffer) -> bool {
        new.done.is_some() && new.n >= old.n - old.n / 10
    }

    /// Colors line `at` of the input, of `len` lines so far, from `old`:
    /// the line at its place, or as many lines off as the input grew or
    /// shrank, as one below lines added or removed is.
    fn paint_as_before(&self, at: usize, len: usize, line: &mut Line) {
        let Some(old) = &self.old else {
            return;
        };
        let moved = (at + old.n).checked_sub(len);
        for at in [Some(at), moved].into_iter().flatten() {
            if at < old.n && paint(line, &old.line(at)) {
                return;
            }
        }
    }
}

pub struct Buffer {
    storage: Storage,
    /// Where each piece of `Pieces` begins.
    chunk_starts: Vec<u64>,
    held: u64,
    /// The `Paged` parts begun, whose `start` is known.
    started: usize,
    literal: bool,
    /// The colors of each input that takes them, at its place.
    colors: Vec<Option<Box<FileColors>>>,
    n: usize,
    end: u64,
    blocks: Vec<Block>,
    parsers: Vec<Parser>,
    titles: Vec<usize>,
    /// A bit for each line of each block, set where the line starts
    /// in another style or link than the block: as many blocks as hold
    /// such a line, so none for most texts.
    apart: Vec<u64>,
    /// Lines were indexed unread, so `apart` does not tell of each.
    unread: bool,
    parts: Vec<usize>,
    done: Option<Result<(), ReadError>>,
    trailing_newline: bool,
    cache: RefCell<Vec<Decoded>>,
    tick: Cell<u64>,
    read_err: RefCell<Option<ReadError>>,
    #[cfg(test)]
    decodes: std::cell::Cell<usize>,
    #[cfg(test)]
    reads: std::cell::Cell<usize>,
    #[cfg(test)]
    read_bytes: std::cell::Cell<u64>,
}

impl Buffer {
    /// A literal buffer decodes lines as their bytes: escapes and
    /// controls are text, with no runs and no titles.
    pub fn new(storage: Storage, literal: bool) -> Buffer {
        let (mut chunk_starts, mut held) = (Vec::new(), 0);
        let lens: Vec<usize> = match &storage {
            Storage::Pieces(pieces) => pieces.iter().map(Piece::len).collect(),
            Storage::Paged(_) => Vec::new(),
        };
        for len in lens {
            chunk_starts.push(held);
            held += len as u64;
        }
        Buffer {
            storage,
            chunk_starts,
            held,
            started: 0,
            literal,
            colors: Vec::new(),
            n: 0,
            end: 0,
            blocks: Vec::new(),
            parsers: Vec::new(),
            titles: Vec::new(),
            apart: Vec::new(),
            unread: false,
            parts: Vec::new(),
            done: None,
            trailing_newline: true,
            cache: RefCell::new(Vec::new()),
            tick: Cell::new(0),
            read_err: RefCell::new(None),
            #[cfg(test)]
            decodes: std::cell::Cell::new(0),
            #[cfg(test)]
            reads: std::cell::Cell::new(0),
            #[cfg(test)]
            read_bytes: std::cell::Cell::new(0),
        }
    }

    /// How many blocks `line` has decoded.
    #[cfg(test)]
    pub fn decodes(&self) -> usize {
        self.decodes.get()
    }

    /// How many times bytes were copied out of storage.
    #[cfg(test)]
    pub(crate) fn reads(&self) -> usize {
        self.reads.get()
    }

    /// How many bytes were asked of storage.
    #[cfg(test)]
    pub(crate) fn read_bytes(&self) -> u64 {
        self.read_bytes.get()
    }

    /// How many pieces a `Pieces` buffer holds, and how many of its
    /// bytes no other buffer keeps.
    #[cfg(test)]
    pub(crate) fn pieces(&self) -> (usize, usize) {
        let Storage::Pieces(pieces) = &self.storage else {
            return (0, 0);
        };
        let own = |p: &Piece| match p {
            Piece::Bytes { chunk, len, .. } if Arc::strong_count(chunk) == 1 => *len,
            _ => 0,
        };
        (pieces.len(), pieces.iter().map(own).sum())
    }

    /// Keeps `p` after the pieces held, as one with the last when it
    /// goes on where that ends.
    fn hold(&mut self, p: Piece) {
        let Storage::Pieces(held) = &mut self.storage else {
            return;
        };
        if p.len() == 0 {
            return;
        }
        let start = self.held;
        self.held += p.len() as u64;
        if !held.last_mut().is_some_and(|last| last.join(&p)) {
            self.chunk_starts.push(start);
            held.push(p);
        }
    }

    /// Takes input `part`'s colors from what `apply_colors` brings.
    pub fn take_colors(&mut self, part: usize) {
        if self.colors.len() <= part {
            self.colors.resize_with(part + 1, || None);
        }
        let new = Buffer::new(Storage::Pieces(Vec::new()), false);
        let (old, judged) = (None, Cell::new(false));
        self.colors[part] = Some(Box::new(FileColors { new, old, judged }));
    }

    /// The progress of the reader of input `part`'s colors.
    pub fn apply_colors(&mut self, part: usize, p: Progress) {
        let Some(Some(c)) = self.colors.get_mut(part) else {
            return;
        };
        c.new.apply(p);
        if let Some(old) = &c.old
            && FileColors::replaces(&c.new, old)
        {
            c.old = None;
            self.cache.get_mut().clear();
        }
    }

    /// Keeps the colors of `old`, the text this one replaces, until its
    /// own are in: a reload is then not seen plain.
    pub fn keep_colors(&mut self, old: &mut Buffer) {
        for (part, c) in self.colors.iter_mut().enumerate() {
            let Some(c) = c else { continue };
            if c.new.done.is_some() {
                continue;
            }
            if let Some(was) = old.colors.get_mut(part).and_then(Option::take) {
                let FileColors {
                    new, old: whole, ..
                } = *was;
                c.old = match whole {
                    Some(whole) if !FileColors::replaces(&new, &whole) => Some(whole),
                    _ => Some(new),
                };
                self.cache.get_mut().clear();
            }
        }
    }

    fn file_colors(&self) -> impl Iterator<Item = (usize, &FileColors)> {
        let each = self.colors.iter().enumerate();
        each.filter_map(|(part, c)| Some((part, c.as_deref()?)))
    }

    /// Whether the buffer takes colors.
    pub fn colored(&self) -> bool {
        self.file_colors().next().is_some()
    }

    /// Whether colors are still to come.
    pub fn coloring(&self) -> bool {
        self.file_colors().any(|(_, c)| c.new.done.is_none())
    }

    /// Whether the colors for the first `n` lines are in, or none are
    /// to come.
    pub fn colored_through(&self, n: usize) -> bool {
        let n = match self.done {
            Some(_) => n.min(self.n),
            None => n,
        };
        self.file_colors().all(|(part, c)| {
            if c.new.done.is_some() {
                return true;
            }
            let from = self.parts.get(part).copied();
            match from.or((part == 0).then_some(0)) {
                Some(from) => {
                    let end = self.parts.get(part + 1).map_or(n, |&end| n.min(end));
                    c.new.n >= end.saturating_sub(from)
                }
                // Not begun: none of its lines are among the first `n`.
                None => self.done.is_some() || n <= self.n,
            }
        })
    }

    /// Whether line `i`'s colors are still to come: not a line the
    /// command printed, however it read, nor one it will not reach.
    pub fn color_pending(&self, i: usize) -> bool {
        let (part, range) = self.part(i);
        let colors = self.colors.get(part).and_then(Option::as_deref);
        colors.is_some_and(|c| c.new.done.is_none() && i - range.start >= c.new.n)
    }

    /// The bytes of `lines` as the input holds them, when they are at
    /// most `cap` and still the lines indexed: a file read in place may
    /// have been written since. No more than `cap` is read to find
    /// either end, however long the lines beside them.
    pub fn excerpt(&self, lines: Range<usize>, cap: u64) -> Option<Vec<u8>> {
        let start = self.line_start(lines.start, cap)?;
        let k = lines.end / BLOCK_LINES;
        let end = if lines.end >= self.n {
            self.end
        } else {
            // Counted on from the first line when the block is its
            // own, so no byte is read to find both.
            let (line, at) = if k == lines.start / BLOCK_LINES {
                (lines.start, start)
            } else {
                (k * BLOCK_LINES, self.blocks[k].start)
            };
            let stop = self.block_end(k).min(start + cap);
            self.skip_lines(at, lines.end - line, stop)?
        };
        let len = end.checked_sub(start).filter(|&len| len <= cap)?;
        let mut bytes = Vec::new();
        self.read_at(start, len as usize, &mut bytes).ok()?;
        let ended = memchr::memchr_iter(b'\n', &bytes).count();
        let open = usize::from(bytes.last().is_some_and(|&c| c != b'\n'));
        (ended + open == lines.len()).then_some(bytes)
    }

    /// Where line `i` begins, the text's end past its last, reading at
    /// most `budget` bytes of its block to find it.
    fn line_start(&self, i: usize, budget: u64) -> Option<u64> {
        if i >= self.n {
            return Some(self.end);
        }
        let k = i / BLOCK_LINES;
        let at = self.blocks.get(k)?.start;
        let stop = self.block_end(k).min(at + budget);
        self.skip_lines(at, i % BLOCK_LINES, stop)
    }

    /// Where the line `lines` after the one at `off` begins, when it
    /// does by `stop`: bytes past that are not read.
    fn skip_lines(&self, mut off: u64, mut lines: usize, stop: u64) -> Option<u64> {
        const CHUNK: u64 = 64 * 1024;
        let mut chunk = Vec::new();
        while lines > 0 {
            let len = stop.saturating_sub(off).min(CHUNK);
            if len == 0 {
                return None;
            }
            self.read_at(off, len as usize, &mut chunk).ok()?;
            for nl in memchr::memchr_iter(b'\n', &chunk) {
                lines -= 1;
                if lines == 0 {
                    return Some(off + nl as u64 + 1);
                }
            }
            off += len;
        }
        Some(off)
    }

    /// Why each colors' reader that ended early did.
    pub fn colors_errors(&self) -> impl Iterator<Item = ReadError> {
        (self.file_colors()).filter_map(|(_, c)| c.new.done.clone()?.err())
    }

    /// The inputs, by place, whose colors' command printed other text
    /// than theirs, each told of once: when its command has ended and
    /// its first lines are read, whichever comes last. Fewer than half
    /// of those lines then read the same at the same place, so few
    /// lines, if any, took colors.
    pub fn take_colors_differ(&self) -> Vec<usize> {
        let mut differ = Vec::new();
        for (part, c) in self.file_colors() {
            let Some(ended) = c.new.done.as_ref().filter(|_| !c.judged.get()) else {
                continue;
            };
            // An input not begun has no lines yet: those at its place
            // are another's.
            let begun = part == 0 && self.parts.is_empty();
            let Some(start) = self.parts.get(part).copied().or(begun.then_some(0)) else {
                continue;
            };
            let end = self.parts.get(part + 1).copied();
            let n = end.unwrap_or(self.n) - start;
            if n < BLOCK_LINES && end.is_none() && self.done.is_none() {
                continue;
            }
            c.judged.set(true);
            if ended.is_ok() && self.reads_otherwise(start, n.min(BLOCK_LINES), &c.new) {
                differ.push(part);
            }
        }
        differ
    }

    /// Whether fewer than half of lines `start..start + n` read as the
    /// first `n` of `theirs`. Read as `theirs` are, whatever the view:
    /// a literal buffer's escapes are text.
    fn reads_otherwise(&self, start: usize, n: usize, theirs: &Buffer) -> bool {
        let (mut block, mut line) = (Vec::new(), Line::default());
        let (mut at, mut same) = (start, 0);
        while at < start + n {
            let k = at / BLOCK_LINES;
            let Some(mut parser) = self.block_parser(k).cloned() else {
                break;
            };
            if self.read_block(k, &mut block).is_err() {
                return false;
            }
            let lines = block.split_inclusive(|&c| c == b'\n');
            for (i, raw) in (k * BLOCK_LINES..start + n).zip(lines) {
                line.text.clear();
                line.runs.clear();
                parser.parse(body(raw), &mut line.text, &mut line.runs);
                if let Some(j) = i.checked_sub(start) {
                    same += usize::from(j < theirs.n && line.text == theirs.line(j).text);
                }
            }
            at = (k + 1) * BLOCK_LINES;
        }
        same * 2 < n
    }

    /// How many lines of colors have been read.
    fn colors_read(&self) -> usize {
        self.file_colors().map(|(_, c)| c.new.n).sum()
    }

    /// Gives line `i`, decoded from the input, the colors its line has
    /// among its input's, or until that one comes, among those kept from
    /// before. False while it is yet to come.
    fn color(&self, i: usize, line: &mut Line) -> bool {
        let (part, range) = self.part(i);
        let Some(c) = self.colors.get(part).and_then(Option::as_deref) else {
            return true;
        };
        let at = i - range.start;
        if at >= c.new.n {
            c.paint_as_before(at, range.len(), line);
            return c.new.done.is_some();
        }
        paint(line, &c.new.line(at));
        true
    }

    pub fn apply(&mut self, p: Progress) {
        match p {
            Progress::Data { chunk, indexed } => {
                if let Some(chunk) = chunk {
                    let len = chunk.len();
                    self.hold(Piece::Bytes {
                        chunk,
                        start: 0,
                        len,
                    });
                }
                self.index(indexed);
            }
            Progress::Pieces { pieces, indexed } => {
                pieces.into_iter().for_each(|p| self.hold(p));
                self.index(indexed);
            }
            Progress::Part { offset } => {
                // A line the last input left open stays with it.
                let start = self.n + usize::from(offset > self.end);
                if self.parts.is_empty() && start > 0 {
                    self.parts.push(0);
                }
                self.parts.push(start);
                if let Storage::Paged(parts) = &mut self.storage
                    && let Some(p) = parts.get_mut(self.started)
                {
                    p.start = offset;
                }
                self.started += 1;
            }
            Progress::Done {
                err,
                trailing_newline,
            } => {
                self.done = Some(err.map_or(Ok(()), Err));
                self.trailing_newline = trailing_newline;
            }
        }
    }

    fn index(&mut self, indexed: Indexed) {
        self.n += indexed.lines;
        self.end = indexed.end;
        self.blocks.extend(indexed.blocks);
        self.parsers.extend(indexed.parsers);
        self.titles.extend(indexed.titled);
        self.unread |= indexed.unread;
        for li in indexed.apart {
            let k = li / BLOCK_LINES;
            if self.apart.len() <= k {
                self.apart.resize(k + 1, 0);
            }
            self.apart[k] |= 1 << (li % BLOCK_LINES);
        }
    }

    pub fn len(&self) -> usize {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    pub fn literal(&self) -> bool {
        self.literal
    }

    pub fn set_literal(&mut self, on: bool) {
        if self.literal != on {
            self.literal = on;
            self.cache.get_mut().clear();
        }
    }

    /// Line `i` decoded; empty when out of range or its bytes cannot be
    /// read. The guard holds the block cache: another block decoded
    /// while it lives panics.
    pub fn line(&self, i: usize) -> Ref<'_, Line> {
        static EMPTY: Line = Line {
            text: Vec::new(),
            runs: Vec::new(),
            title: None,
        };
        self.cached(i)
            .unwrap_or_else(|| Ref::map(self.cache.borrow(), |_| &EMPTY))
    }

    /// Replaces `dst` with line `i`'s chars, as `line` would give them.
    pub fn text(&self, i: usize, dst: &mut Vec<char>) {
        dst.clear();
        if let Some(l) = self.cached(i) {
            dst.extend_from_slice(&l.text);
        }
    }

    fn cached(&self, i: usize) -> Option<Ref<'_, Line>> {
        if i >= self.n {
            return None;
        }
        let k = i / BLOCK_LINES;
        let end = self.block_end(k);
        let tick = self.tick.get() + 1;
        self.tick.set(tick);
        // The last block is decoded again as lines join it, and one that
        // waits for colors as they come. The hit test borrows shared,
        // so a hit works while a line guard lives. Only a block that
        // waits has the colors counted: the count visits every input.
        let hit = (self.cache.borrow().iter()).position(|d| {
            d.block == k && d.end == end && d.awaits.is_none_or(|n| n == self.colors_read())
        });
        let at = hit.unwrap_or_else(|| self.keep(self.decode(k)));
        let cache = self.cache.borrow();
        cache[at].used.set(tick);
        match Ref::filter_map(cache, |c| c[at].lines.get(i % BLOCK_LINES)) {
            Ok(l) => Some(l),
            Err(c) => {
                let err = c[at].err.clone();
                self.note(err.unwrap_or(ReadError::Truncated));
                None
            }
        }
    }

    /// Caches `d`, in place of an older decode of its block, dropping
    /// the least recently read past the limits; returns its slot.
    fn keep(&self, d: Decoded) -> usize {
        let mut c = self.cache.borrow_mut();
        c.retain(|o| o.block != d.block);
        c.push(d);
        let mut size: usize = c.iter().map(|d| d.size).sum();
        while c.len() > 1 && (c.len() > CACHED_BLOCKS || size > CACHED_BYTES) {
            let old = (0..c.len() - 1).min_by_key(|&j| c[j].used.get());
            size -= c.remove(old.unwrap_or(0)).size;
        }
        c.len() - 1
    }

    fn decode(&self, k: usize) -> Decoded {
        #[cfg(test)]
        self.decodes.set(self.decodes.get() + 1);
        let (start, end) = (self.blocks[k].start, self.block_end(k));
        let mut scratch = Vec::new();
        let (raw, err) = match self.bytes(start, (end - start) as usize, &mut scratch) {
            Ok(raw) => (raw, None),
            Err(e) => (&scratch[..], Some(e)),
        };
        let count = self.block_lines(k).len();
        let mut parser = self.parsers[self.blocks[k].parser as usize].clone();
        let mut title: Option<Arc<str>> = None;
        let mut lines = Vec::with_capacity(count);
        let mut rest = raw;
        while lines.len() < count {
            let line = match rest.iter().position(|&c| c == b'\n') {
                Some(nl) => {
                    let line = body(&rest[..=nl]);
                    rest = &rest[nl + 1..];
                    line
                }
                // The input's last line, unterminated.
                None if err.is_none() && !rest.is_empty() => std::mem::take(&mut rest),
                None => break,
            };
            lines.push(self.decode_line(&mut parser, line, &mut title));
        }
        let mut waits = false;
        if !self.colors.is_empty() && !self.literal {
            for (i, line) in self.block_lines(k).zip(&mut lines) {
                waits |= !self.color(i, line);
            }
        }
        let awaits = waits.then(|| self.colors_read());
        let size = lines
            .iter()
            .map(|l| l.text.capacity() * size_of::<char>() + l.runs.capacity() * size_of::<Run>())
            .sum();
        Decoded {
            block: k,
            end,
            awaits,
            lines,
            err,
            size,
            used: Cell::new(0),
        }
    }

    /// `title` is the last line's, shared while it stays the same.
    fn decode_line(&self, p: &mut Parser, raw: &[u8], title: &mut Option<Arc<str>>) -> Line {
        let mut line = Line::default();
        if self.literal {
            ansi::literal(raw, &mut line.text);
            return line;
        }
        p.parse(raw, &mut line.text, &mut line.runs);
        if p.title().is_empty() {
            *title = None;
        } else if title.as_deref() != Some(p.title()) {
            *title = Some(p.title().into());
        }
        line.title = title.clone();
        line
    }

    /// Block `k`'s bytes, line endings and escapes kept: for scanning
    /// many lines without decoding any. They are borrowed when they lie
    /// in one chunk in memory, else read into `scratch`, which on error
    /// holds the bytes that could be read.
    pub fn raw_block<'a>(
        &'a self,
        k: usize,
        scratch: &'a mut Vec<u8>,
    ) -> Result<&'a [u8], ReadError> {
        let Some(b) = self.blocks.get(k) else {
            return Ok(&[]);
        };
        let r = self.bytes(b.start, (self.block_end(k) - b.start) as usize, scratch);
        if let Err(e) = &r {
            self.note(e.clone());
        }
        r
    }

    /// `raw_block`, always copied into `dst`, for one who keeps it: on
    /// error `dst` holds the bytes that could be read.
    pub fn read_block(&self, k: usize, dst: &mut Vec<u8>) -> Result<(), ReadError> {
        let Some(b) = self.blocks.get(k) else {
            dst.clear();
            return Ok(());
        };
        let r = self.read_at(b.start, (self.block_end(k) - b.start) as usize, dst);
        if let Err(e) = &r {
            self.note(e.clone());
        }
        r
    }

    /// A line's chars from its `body` in `raw_block`, as `text` gives
    /// them without decoding the block: the state a line starts in sets
    /// its colors, never its chars.
    pub fn raw_text(&self, line: &[u8], dst: &mut Vec<char>) {
        if self.literal {
            ansi::literal(line, dst);
        } else {
            Parser::default().text(line, dst);
        }
    }

    pub fn blocks(&self) -> usize {
        self.blocks.len()
    }

    /// The style and link in effect before block `k`'s first line.
    pub fn block_state(&self, k: usize) -> Option<(Style, Option<Link>)> {
        Some(self.block_parser(k)?.state())
    }

    /// Whether line `li` is known to start in the style and link its
    /// block does, as the input was indexed: `block_state` is then the
    /// line's, with none of the block read. Not known of a line after
    /// its block's first in a buffer with lines indexed unread, a
    /// filter's list.
    pub fn starts_as_block(&self, li: usize) -> bool {
        let j = li % BLOCK_LINES;
        let apart = self.apart.get(li / BLOCK_LINES).copied().unwrap_or(0);
        j == 0 || !self.unread && apart >> j & 1 == 0
    }

    /// The parser before block `k`'s first line.
    pub fn block_parser(&self, k: usize) -> Option<&Parser> {
        let b = self.blocks.get(k)?;
        Some(&self.parsers[b.parser as usize])
    }

    /// Where block `k`'s bytes begin in the input.
    pub fn block_start(&self, k: usize) -> Option<u64> {
        Some(self.blocks.get(k)?.start)
    }

    /// Appends to `out` the pieces of storage holding the `len` bytes
    /// at `off`, for a `Pieces` buffer to read them where they are. A
    /// byte only this buffer can tell of is copied: the "\n" the reader
    /// gave a file that ends without one, which is what a byte there
    /// that cannot be read is taken for.
    pub fn share(&self, off: u64, len: usize, out: &mut Vec<Piece>) {
        let want = off + len as u64;
        let mut at = off;
        let mut copied = Vec::new();
        while at < want {
            if let Some(p) = self.piece(at, want) {
                at += p.len() as u64;
                out.push(p);
                continue;
            }
            let n = match &self.storage {
                Storage::Paged(_) => 1,
                _ => (want - at) as usize,
            };
            if let Err(e) = self.read_at(at, n, &mut copied) {
                self.note(e);
                copied.resize(n, b'\n');
            }
            out.push(Piece::own(&copied));
            at += n as u64;
        }
    }

    /// The storage holding the bytes from `at`, as far as one piece of
    /// it goes before `want`; `None` when no file or chunk does.
    fn piece(&self, at: u64, want: u64) -> Option<Piece> {
        match &self.storage {
            Storage::Paged(parts) => {
                let parts = &parts[..self.started.max(1).min(parts.len())];
                let i = parts.partition_point(|p| p.start <= at).checked_sub(1)?;
                let next = parts.get(i + 1).map(|p| p.start);
                let stop = next.map_or(want, |n| n.min(want));
                // A part's last byte may be the reader's, not its file's:
                // only a read here tells.
                let given = stop == next.unwrap_or(self.end);
                let real = stop - u64::from(given);
                (real > at).then(|| Piece::File {
                    file: Arc::clone(&parts[i].file),
                    start: at - parts[i].start,
                    len: (real - at) as usize,
                })
            }
            Storage::Pieces(pieces) => {
                let i = self.chunk_at(at)?;
                let skip = (at - self.chunk_starts[i]) as usize;
                let len = (pieces[i].len() - skip).min((want - at) as usize);
                Some(match &pieces[i] {
                    Piece::Bytes { chunk, start, .. } => Piece::Bytes {
                        chunk: Arc::clone(chunk),
                        start: start + skip,
                        len,
                    },
                    Piece::File { file, start, .. } => Piece::File {
                        file: Arc::clone(file),
                        start: start + skip as u64,
                        len,
                    },
                })
            }
        }
    }

    /// The piece holding the byte at `off`.
    fn chunk_at(&self, off: u64) -> Option<usize> {
        (off < self.held).then(|| self.chunk_starts.partition_point(|&s| s <= off) - 1)
    }

    pub fn block_lines(&self, k: usize) -> Range<usize> {
        let start = (k * BLOCK_LINES).min(self.n);
        start..(start + BLOCK_LINES).min(self.n)
    }

    /// Where a scan from line `i` ends once it has read `bytes`: at the
    /// first line of a block after `i`'s, or the text's end.
    pub fn scan_end(&self, i: usize, bytes: u64) -> usize {
        let k = i / BLOCK_LINES;
        let Some(b) = self.blocks.get(k) else {
            return self.n;
        };
        let stop = b.start.saturating_add(bytes);
        let more = self.blocks[k + 1..].partition_point(|b| b.start < stop);
        ((k + 1 + more) * BLOCK_LINES).min(self.n)
    }

    fn block_end(&self, k: usize) -> u64 {
        self.blocks.get(k + 1).map_or(self.end, |b| b.start)
    }

    /// `len` bytes from `off`, borrowed when one chunk holds them all,
    /// else read into `scratch` as `read_at` would.
    fn bytes<'a>(
        &'a self,
        off: u64,
        len: usize,
        scratch: &'a mut Vec<u8>,
    ) -> Result<&'a [u8], ReadError> {
        if let Some(i) = self.chunk_at(off) {
            let held = match &self.storage {
                Storage::Pieces(pieces) => match &pieces[i] {
                    Piece::Bytes { chunk, start, len } => Some(&chunk[*start..*start + *len]),
                    Piece::File { .. } => None,
                },
                Storage::Paged(_) => None,
            };
            let at = (off - self.chunk_starts[i]) as usize;
            if let Some(b) = held.and_then(|c| c.get(at..at + len)) {
                return Ok(b);
            }
        }
        self.read_at(off, len, scratch)?;
        Ok(scratch)
    }

    /// Replaces `dst` with `len` bytes from `off`, or as many as can be
    /// read.
    fn read_at(&self, off: u64, len: usize, dst: &mut Vec<u8>) -> Result<(), ReadError> {
        #[cfg(test)]
        self.reads.set(self.reads.get() + 1);
        #[cfg(test)]
        self.read_bytes.set(self.read_bytes.get() + len as u64);
        dst.clear();
        let want = off + len as u64;
        let mut off = off;
        match &self.storage {
            Storage::Pieces(pieces) => {
                while off < want {
                    let Some(i) = self.chunk_at(off) else {
                        break;
                    };
                    let at = (off - self.chunk_starts[i]) as usize;
                    let n = (pieces[i].len() - at).min((want - off) as usize);
                    match &pieces[i] {
                        Piece::Bytes { chunk, start, .. } => {
                            dst.extend_from_slice(&chunk[start + at..start + at + n]);
                        }
                        Piece::File { file, start, .. } => {
                            if read_full(file, start + at as u64, n as u64, dst)? < n as u64 {
                                break;
                            }
                        }
                    }
                    off += n as u64;
                }
            }
            Storage::Paged(parts) => {
                // The first part starts at 0 whether or not it was begun.
                let parts = &parts[..self.started.max(1).min(parts.len())];
                while off < want && !parts.is_empty() {
                    let Some(i) = parts.partition_point(|p| p.start <= off).checked_sub(1) else {
                        break;
                    };
                    let next = parts.get(i + 1).map(|p| p.start);
                    let stop = next.map_or(want, |n| n.min(want));
                    off += read_full(&parts[i].file, off - parts[i].start, stop - off, dst)?;
                    if off < stop {
                        // The reader gave a part not ending in "\n" one;
                        // its file has none to read. The last part begun
                        // may be owed it before the next part's offset
                        // arrives, but never once the input is done.
                        let given = match next {
                            Some(n) => n == stop,
                            None => self.done.is_none() && want == self.end,
                        };
                        if given && off + 1 == stop {
                            dst.push(b'\n');
                            off += 1;
                        } else {
                            break;
                        }
                    }
                }
            }
        }
        if off < want {
            return Err(ReadError::Truncated);
        }
        Ok(())
    }

    fn note(&self, e: ReadError) {
        self.read_err.borrow_mut().get_or_insert(e);
    }

    /// Whether a file read in place was written to since it was opened:
    /// its bytes may no longer be the lines indexed, with no read of
    /// them failing. A file replaced by another of its name is not: the
    /// one opened is still read.
    pub fn changed(&self) -> bool {
        self.stamps(|was, now| !was.written_as(now))
    }

    /// `changed`, told also once the file's time of writing is put
    /// back, and of a file renamed, replaced or given another mode,
    /// whose bytes are the same: for one who can read them again.
    pub fn touched(&self) -> bool {
        self.stamps(|was, now| was != now)
    }

    /// `changed`, of input `part` alone.
    pub fn part_changed(&self, part: usize) -> bool {
        let Storage::Paged(parts) = &self.storage else {
            return false;
        };
        (parts.get(part)).is_some_and(|p| p.differs(|was, now| !was.written_as(now)))
    }

    /// Whether `differs` of a file read in place, as it was opened and
    /// as it is.
    fn stamps(&self, differs: impl Fn(&Stamp, &Stamp) -> bool) -> bool {
        let Storage::Paged(parts) = &self.storage else {
            return false;
        };
        parts.iter().any(|p| p.differs(&differs))
    }

    /// Copies the input's bytes to `w` as they came.
    pub fn write_to(&self, w: &mut dyn Write) -> io::Result<()> {
        const PIECE: u64 = 64 * 1024;
        let mut buf = Vec::new();
        let mut off = 0;
        // A line not yet ended is held past the index's end.
        let end = self.end.max(self.held);
        while off < end {
            let len = PIECE.min(end - off);
            self.read_at(off, len as usize, &mut buf)
                .map_err(io::Error::other)?;
            w.write_all(&buf)?;
            off += len;
        }
        Ok(())
    }

    /// Whether the input ended with "\n", which adds no line: tells a
    /// terminated last line from a blank bottom row. True while reading.
    pub fn trailing_newline(&self) -> bool {
        self.trailing_newline
    }

    /// The line each input begins at, ascending: an empty input repeats
    /// the next one's start, and lines before the first input are part 0.
    pub fn parts(&self) -> &[usize] {
        &self.parts
    }

    /// The input line `i` came from, as an index into `parts`.
    pub fn part_at(&self, i: usize) -> usize {
        self.part(i).0
    }

    /// The input line `i` came from, and the lines it holds. An empty
    /// input yields to the next.
    pub fn part(&self, i: usize) -> (usize, Range<usize>) {
        part(&self.parts, self.n, i)
    }

    pub fn numbers(&self) -> Numbers {
        Numbers {
            parts: self.parts.clone(),
            n: self.n,
        }
    }

    pub fn starts_part(&self, i: usize) -> bool {
        self.parts.binary_search(&i).is_ok()
    }

    /// The lines that set a window title, ascending; none when literal.
    pub fn titles(&self) -> &[usize] {
        if self.literal { &[] } else { &self.titles }
    }

    /// `None` while reading; then the reader's error, if any.
    pub fn finished(&self) -> Option<Result<(), ReadError>> {
        self.done.clone()
    }

    /// The first error reading a line hit.
    pub fn read_error(&self) -> Option<ReadError> {
        self.read_err.borrow().clone()
    }
}

/// A line of a `raw_block`, its `\n` included when it has one, without
/// its ending: a final `\r` is text only in a line with no `\n`.
pub fn body(line: &[u8]) -> &[u8] {
    match line.strip_suffix(b"\n") {
        Some(l) => l.strip_suffix(b"\r").unwrap_or(l),
        None => line,
    }
}

/// Appends up to `len` bytes of `file` from `pos` to `dst`, stopping
/// early at its end; returns how many.
fn read_full(file: &File, pos: u64, len: u64, dst: &mut Vec<u8>) -> Result<u64, ReadError> {
    let base = dst.len();
    dst.resize(base + len as usize, 0);
    let mut n = 0;
    while n < len as usize {
        match file.read_at(&mut dst[base + n..], pos + n as u64) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => {
                dst.truncate(base + n);
                return Err(ReadError::Io(Arc::new(e)));
            }
        }
    }
    dst.truncate(base + n);
    Ok(n as u64)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::sys::spill;
    use crate::text::index::Indexer;
    use crate::text::reader::Spill;
    use crate::view::style::{Color, Style};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A buffer and the indexer feeding it, as the reader thread would.
    pub(crate) struct Fill {
        ix: Indexer,
        pub(crate) buf: Buffer,
        paged: bool,
        /// Makes pieces of what is written, for a `Pieces` buffer.
        spill: Option<Spill>,
        nl: bool,
    }

    impl Fill {
        pub(crate) fn memory(literal: bool) -> Fill {
            Fill::new(Storage::Pieces(Vec::new()), literal)
        }

        pub(crate) fn paged(files: Vec<File>) -> Fill {
            let parts = files.into_iter().map(PagedPart::new).collect();
            Fill::new(Storage::Paged(parts), false)
        }

        /// Input read once, as the reader keeps it: `kept` bytes in
        /// memory and the rest in a temporary file.
        pub(crate) fn spilled(kept: u64) -> Fill {
            let mut f = Fill::new(Storage::Pieces(Vec::new()), false);
            f.spill = Some(Spill::new(kept, spill::create));
            f
        }

        fn new(storage: Storage, literal: bool) -> Fill {
            let paged = matches!(storage, Storage::Paged(_));
            Fill {
                ix: Indexer::new(),
                buf: Buffer::new(storage, literal),
                paged,
                spill: None,
                nl: true,
            }
        }

        pub(crate) fn write(&mut self, p: &[u8]) {
            let indexed = self.ix.feed(p);
            match &mut self.spill {
                Some(s) => {
                    let pieces = vec![s.piece(p)];
                    self.buf.apply(Progress::Pieces { pieces, indexed });
                }
                None => {
                    let chunk = (!self.paged).then(|| Arc::from(p));
                    self.buf.apply(Progress::Data { chunk, indexed });
                }
            }
            if let Some(&c) = p.last() {
                self.nl = c == b'\n';
            }
        }

        pub(crate) fn part(&mut self) {
            let offset = self.ix.offset();
            self.buf.apply(Progress::Part { offset });
        }

        pub(crate) fn finish(&mut self, err: Option<ReadError>) {
            let indexed = self.ix.finish();
            self.buf.apply(Progress::Data {
                chunk: None,
                indexed,
            });
            let trailing_newline = self.nl && self.ix.offset() > 0;
            self.buf.apply(Progress::Done {
                err,
                trailing_newline,
            });
        }
    }

    pub(crate) fn memory(input: &[u8]) -> Buffer {
        let mut f = Fill::memory(false);
        f.write(input);
        f.finish(None);
        f.buf
    }

    fn lines(b: &Buffer) -> Vec<String> {
        (0..b.len())
            .map(|i| b.line(i).text.iter().collect())
            .collect()
    }

    fn text(l: &Line) -> String {
        l.text.iter().collect()
    }

    pub(crate) fn red() -> Style {
        Style::default().fg(Color::Palette(1))
    }

    /// A temp file, removed when dropped; a file open on it stays readable.
    pub(crate) struct Temp(PathBuf);

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    impl AsRef<Path> for Temp {
        fn as_ref(&self) -> &Path {
            &self.0
        }
    }

    pub(crate) fn temp(data: &[u8]) -> Temp {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("vedi-buffer-{}-{n}", std::process::id()));
        fs::write(&path, data).unwrap();
        Temp(path)
    }

    /// A paged buffer over a temp file holding `data`, indexed in full.
    fn paged(data: &[u8]) -> (Buffer, Temp) {
        let path = temp(data);
        let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
        f.part();
        f.write(data);
        f.finish(None);
        (f.buf, path)
    }

    #[test]
    fn fill_splits_lines() {
        let tests: &[(&str, &[u8], &[&str])] = &[
            ("lf", b"a\nb", &["a", "b"]),
            ("crlf", b"a\r\nb\r\n", &["a", "b"]),
            ("trailing lf no extra line", b"a\n", &["a"]),
            ("bare cr kept", b"x\ry\n", &["x\ry"]),
            ("cr at eof kept", b"x\r", &["x\r"]),
            ("empty input", b"", &[]),
            ("blank lines", b"\n\n", &["", ""]),
        ];
        for (name, input, want) in tests {
            let b = memory(input);
            assert_eq!(lines(&b), *want, "{name}");
            assert!(matches!(b.finished(), Some(Ok(()))), "{name}");
            let (b, _) = paged(input);
            assert_eq!(lines(&b), *want, "{name}: paged");
        }
    }

    #[test]
    fn fill_records_trailing_newline() {
        let tests: &[(&[u8], bool)] = &[
            (b"a\n", true),
            (b"a\r\n", true),
            (b"\n", true),
            (b"a", false),
            (b"a\nb", false),
            (b"", false),
        ];
        for &(input, want) in tests {
            assert_eq!(memory(input).trailing_newline(), want, "{input:?}");
        }
        let f = Fill::memory(false);
        assert!(f.buf.trailing_newline(), "true while reading");
    }

    #[test]
    fn fill_style_carries_across_lines() {
        let b = memory(b"\x1b[31ma\nb");
        let runs = b.line(1).runs.clone();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].style, red());
    }

    #[test]
    fn line_title() {
        let mut input = b"none\n\x1b]2;one\x07a\nb\n".to_vec();
        for _ in 0..2 * BLOCK_LINES {
            input.extend_from_slice(b"more\n");
        }
        input.extend_from_slice(b"\x1b]0;two\x07c\n\x1b]2;\x07d\ne\n");
        let b = memory(&input);
        let n = b.len();
        let want = |i: usize| match i {
            1 | 2 => Some("one"),
            i if i == n / 2 => Some("one"),
            i if i == n - 3 => Some("two"),
            _ => None,
        };
        for i in [n - 1, n - 2, n - 3, n / 2, 2, 1, 0] {
            assert_eq!(b.line(i).title.as_deref(), want(i), "line {i}");
        }
        assert_eq!(b.line(n).title, None);
    }

    #[test]
    fn parts() {
        let mut f = Fill::memory(false);
        f.part();
        f.write(b"a1\na2");
        f.part();
        f.write(b"b1\nb2\n");
        f.part();
        f.part();
        f.write(b"d1\n");
        f.finish(None);
        for (line, want) in [0, 0, 1, 3].into_iter().enumerate() {
            assert_eq!(f.buf.part_at(line), want, "part_at({line})");
        }
        assert_eq!(lines(&f.buf), ["a1", "a2b1", "b2", "d1"]);
    }

    #[test]
    fn titles() {
        let mut f = Fill::memory(false);
        f.write(b"intro\n\x1b]2;hunk\x07@@ one\na\n\x1b]2;hu");
        f.write(b"nk\x07@@ two\n\x1b[31mred\n");
        f.write(b"\x1b]2;\x07cleared");
        assert_eq!(f.buf.titles(), [1, 3], "before EOF");
        f.finish(None);
        assert_eq!(f.buf.titles(), [1, 3, 5]);
    }

    #[test]
    fn parts_before_any_line() {
        let mut f = Fill::memory(false);
        assert_eq!(f.buf.part_at(0), 0, "empty");
        f.write(b"x\n");
        f.part();
        f.write(b"y\n");
        assert_eq!(f.buf.part_at(0), 0);
        assert_eq!(f.buf.part_at(1), 1);
    }

    #[test]
    fn fill_reports_read_error() {
        let mut f = Fill::memory(false);
        f.write(b"ok\npartial");
        f.finish(Some(ReadError::Io(Arc::new(io::Error::other("boom")))));
        assert_eq!(lines(&f.buf), ["ok", "partial"]);
        match f.buf.finished() {
            Some(Err(e)) => assert_eq!(e.to_string(), "boom"),
            other => panic!("finished = {other:?}, want boom"),
        }
    }

    #[test]
    fn unfinished_until_done() {
        let mut f = Fill::memory(false);
        f.write(b"a\n");
        assert!(f.buf.finished().is_none());
    }

    #[test]
    fn line_out_of_range() {
        let b = Fill::memory(false).buf;
        assert_eq!(*b.line(0), Line::default());
        assert!(b.is_empty());
    }

    #[test]
    fn pos_order() {
        let p = |line, col| Pos { line, col };
        assert!(p(0, 5) < p(1, 0));
        assert!(p(1, 0) < p(1, 1));
        assert!(p(1, 1) >= p(1, 1));
    }

    #[test]
    fn write_joins_across_writes() {
        let mut f = Fill::memory(false);
        let long = "x".repeat(100_000);
        f.write(b"ab");
        f.write(format!("c\n{}", &long[..50_000]).as_bytes());
        assert_eq!(lines(&f.buf), ["abc"]);
        f.write(format!("{}\nd", &long[50_000..]).as_bytes());
        assert_eq!(lines(&f.buf), ["abc", long.as_str()]);
        f.finish(None);
        assert_eq!(lines(&f.buf), ["abc", long.as_str(), "d"]);
    }

    #[test]
    fn write_crlf_across_writes() {
        let mut f = Fill::memory(false);
        f.write(b"a\r");
        f.write(b"\nb\rc\nd\r");
        f.finish(None);
        assert_eq!(lines(&f.buf), ["a", "b\rc", "d\r"]);
    }

    #[test]
    fn state_carries_out_of_order() {
        let b = memory(b"\x1b[31ma\n\x1b]8;;http://x\x1b\\b\ncut \x1b[3\nc\n\x1b[0md");
        let url = |r: &Run| r.link.as_ref().map(|l| l.url.to_string());
        let runs = b.line(3).runs.clone();
        assert_eq!(runs.len(), 1, "line 3 (read first)");
        assert_eq!(
            (runs[0].style, url(&runs[0])),
            (red(), Some("http://x".into()))
        );
        let runs = b.line(4).runs.clone();
        assert_eq!(runs.len(), 1, "line 4");
        assert_eq!(
            (runs[0].style, url(&runs[0])),
            (Style::default(), Some("http://x".into()))
        );
        let runs = b.line(0).runs.clone();
        assert_eq!(runs.len(), 1, "line 0");
        assert_eq!(runs[0].style, red());
        assert_eq!(text(&b.line(2)), "cut ");
    }

    #[test]
    fn lines_read_right_on_every_pass() {
        let input: String = (0..1024 + 5).map(|i| format!("{i}\n")).collect();
        let b = memory(input.as_bytes());
        for pass in 0..2 {
            for i in 0..b.len() {
                assert_eq!(text(&b.line(i)), i.to_string(), "pass {pass}");
            }
        }
    }

    #[test]
    fn paged_reads_lines_from_the_file() {
        let (b, _) = paged(b"a\n\x1b[1mb\r\nc");
        assert_eq!(lines(&b), ["a", "b", "c"]);
        let runs = b.line(1).runs.clone();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].style, Style::default().bold());
        assert!(!b.trailing_newline());
    }

    #[test]
    fn paged_parts_read_their_files() {
        // The reader gives "a" its newline; the file has none to read.
        let (a, b, c) = (temp(b"a"), temp(b""), temp(b"b\nc"));
        let files = [&a, &b, &c].map(|p| File::open(p).unwrap());
        let mut f = Fill::paged(files.into());
        f.part();
        f.write(b"a\n");
        f.part();
        f.part();
        f.write(b"b\nc");
        f.finish(None);
        assert_eq!(lines(&f.buf), ["a", "b", "c"]);
        assert_eq!(f.buf.parts(), [0, 1, 1]);
        assert_eq!(f.buf.raw_block(0, &mut Vec::new()).unwrap(), b"a\nb\nc");
        assert!(f.buf.read_error().is_none());
    }

    #[test]
    fn text_decodes_into_scratch() {
        let b = memory(b"\x1b[31mab\ncd");
        let mut dst = vec!['x'];
        b.text(1, &mut dst);
        assert_eq!(dst, ['c', 'd']);
        b.text(0, &mut dst);
        assert_eq!(dst, ['a', 'b']);
        b.text(7, &mut dst);
        assert!(dst.is_empty(), "out of range");
    }

    #[test]
    fn read_failure_gives_empty_line() {
        // A directory opens, but reading it fails.
        let mut f = Fill::paged(vec![File::open(std::env::temp_dir()).unwrap()]);
        f.write(b"abc\n");
        f.finish(None);
        assert_eq!(f.buf.len(), 1);
        assert_eq!(*f.buf.line(0), Line::default());
        let mut dst = Vec::new();
        f.buf.text(0, &mut dst);
        assert!(dst.is_empty());
        assert!(
            matches!(f.buf.read_error(), Some(ReadError::Io(_))),
            "the file's error, not truncation: {:?}",
            f.buf.read_error()
        );
    }

    #[test]
    fn short_block_keeps_its_lines() {
        let (b, path) = paged(b"one\ntwo\nthree\n");
        fs::write(&path, b"one\ntwo\n").unwrap();
        assert_eq!(text(&b.line(0)), "one");
        assert!(
            b.read_error().is_none(),
            "after reading a line that is there"
        );
        assert_eq!(*b.line(2), Line::default());
        assert!(matches!(b.read_error(), Some(ReadError::Truncated)));
    }

    #[test]
    fn rewritten_block_is_error() {
        let (b, path) = paged(b"a\nb\n");
        fs::write(&path, b"abcd").unwrap();
        assert_eq!(*b.line(1), Line::default());
        assert!(matches!(b.read_error(), Some(ReadError::Truncated)));
    }

    #[test]
    fn short_block_stays_decoded() {
        let input: String = (0..2 * BLOCK_LINES).map(|i| format!("{i}\n")).collect();
        let (b, path) = paged(input.as_bytes());
        fs::write(&path, &input.as_bytes()[..input.len() / 4]).unwrap();
        let mut dst = Vec::new();
        for i in 0..BLOCK_LINES {
            b.text(i, &mut dst);
            b.line(i);
        }
        // Restored, the block is not read again: the short one stays decoded.
        fs::write(&path, &input).unwrap();
        assert_eq!(*b.line(BLOCK_LINES - 1), Line::default());
    }

    #[test]
    fn truncated_file_reports_error() {
        let input: String = (0..200).map(|i| format!("line {i}\n")).collect();
        let (b, path) = paged(input.as_bytes());
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(10)
            .unwrap();
        assert_eq!(*b.line(150), Line::default());
        assert!(matches!(b.read_error(), Some(ReadError::Truncated)));
        assert_eq!(ReadError::Truncated.to_string(), "input truncated");
    }

    #[test]
    fn write_to_round_trip() {
        let input = b"\x1b[31ma\r\nb\n\nc";
        let (p, _) = paged(input);
        for (name, b) in [("memory", memory(input)), ("paged", p)] {
            let mut out = Vec::new();
            b.write_to(&mut out).unwrap();
            assert_eq!(out, input, "{name}");
        }
    }

    #[test]
    fn lines_across_blocks() {
        let input: String = (0..3 * BLOCK_LINES + 5)
            .map(|i| match i {
                i if i == BLOCK_LINES - 1 => format!("\x1b[31m{i}\n"),
                i => format!("{i}\n"),
            })
            .collect();
        let (p, _) = paged(input.as_bytes());
        for (name, b) in [("memory", memory(input.as_bytes())), ("paged", p)] {
            let order = [
                2 * BLOCK_LINES + 1,
                0,
                BLOCK_LINES,
                3 * BLOCK_LINES + 4,
                BLOCK_LINES - 1,
                2 * BLOCK_LINES - 1,
                BLOCK_LINES + 1,
                3 * BLOCK_LINES,
            ];
            for i in order {
                let l = b.line(i);
                assert_eq!(text(&l), i.to_string(), "{name}: line {i}");
                if i >= BLOCK_LINES - 1 {
                    assert_eq!(l.runs.len(), 1, "{name}: line {i}");
                    assert_eq!(l.runs[0].style, red(), "{name}: line {i}");
                }
            }
        }
    }

    #[test]
    fn last_block_grows() {
        let mut f = Fill::memory(false);
        for i in 0..BLOCK_LINES + 3 {
            f.write(i.to_string().as_bytes());
            assert_eq!(f.buf.len(), i, "before line {i}'s newline");
            f.write(b"\n");
            assert_eq!(f.buf.len(), i + 1, "after line {i}");
            assert_eq!(text(&f.buf.line(i)), i.to_string());
        }
        f.write(b"partial");
        assert_eq!(f.buf.len(), BLOCK_LINES + 3, "partial line pending");
        f.finish(None);
        assert_eq!(text(&f.buf.line(BLOCK_LINES + 3)), "partial");
    }

    #[test]
    fn short_read_is_error() {
        let path = temp(b"one\ntwo\n");
        let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
        f.write(b"one\ntwo\n");
        fs::write(&path, b"one\nt").unwrap();
        assert_eq!(*f.buf.line(1), Line::default());
        assert_eq!(text(&f.buf.line(0)), "one", "its bytes are still there");
        f.finish(None);
        assert!(matches!(f.buf.finished(), Some(Ok(()))));
        assert!(matches!(f.buf.read_error(), Some(ReadError::Truncated)));
    }

    #[test]
    fn parts_and_starts_part() {
        let mut f = Fill::memory(false);
        assert!(f.buf.parts().is_empty());
        f.part();
        f.write(b"a1\na2");
        f.part();
        f.write(b"b1\nb2\n");
        f.part();
        f.part();
        f.write(b"d1\n");
        f.finish(None);
        assert_eq!(f.buf.parts(), [0, 2, 3, 3]);
        for (line, want) in [true, false, true, true, false].into_iter().enumerate() {
            assert_eq!(f.buf.starts_part(line), want, "starts_part({line})");
        }
    }

    #[test]
    fn part() {
        let mut f = Fill::memory(false);
        f.part();
        f.write(b"a1\na2");
        f.part();
        f.write(b"b1\nb2\n");
        f.part();
        f.part();
        f.write(b"d1\n");
        f.finish(None);
        for (line, want) in [
            (0, (0, 0..2)),
            (1, (0, 0..2)),
            (2, (1, 2..3)),
            (3, (3, 3..4)),
        ] {
            assert_eq!(f.buf.part(line), want, "part({line})");
        }
        assert_eq!(memory(b"x\ny\n").part(1), (0, 0..2), "no parts");
        assert_eq!(Fill::memory(false).buf.part(0), (0, 0..0), "empty");
    }

    #[test]
    fn raw_block_is_its_bytes() {
        let first: String = (0..BLOCK_LINES)
            .map(|i| format!("\x1b[31m{i}\r\n"))
            .collect();
        let second = "x\ny";
        let b = memory(format!("{first}{second}").as_bytes());
        assert_eq!(b.blocks(), 2);
        assert_eq!(b.block_lines(1), BLOCK_LINES..BLOCK_LINES + 2);
        let mut dst = Vec::new();
        assert_eq!(b.raw_block(0, &mut dst).unwrap(), first.as_bytes());
        assert_eq!(b.raw_block(1, &mut dst).unwrap(), second.as_bytes());
        assert!(b.raw_block(2, &mut dst).unwrap().is_empty(), "out of range");
    }

    #[test]
    fn scan_end_is_a_block_start() {
        let line = "0123456789\n";
        let b = memory(line.repeat(3 * BLOCK_LINES + 5).as_bytes());
        let block = (line.len() * BLOCK_LINES) as u64;
        for (from, bytes, want) in [
            (0, 0, BLOCK_LINES),
            (0, 1, BLOCK_LINES),
            (0, block, BLOCK_LINES),
            (0, block + 1, 2 * BLOCK_LINES),
            (BLOCK_LINES + 7, block, 2 * BLOCK_LINES),
            (BLOCK_LINES, 2 * block + 1, 3 * BLOCK_LINES + 5),
            (0, u64::MAX, 3 * BLOCK_LINES + 5),
            (3 * BLOCK_LINES + 1, 1, 3 * BLOCK_LINES + 5),
            (3 * BLOCK_LINES + 5, 1, 3 * BLOCK_LINES + 5),
        ] {
            assert_eq!(b.scan_end(from, bytes), want, "from {from}, {bytes} bytes");
        }
        assert_eq!(Fill::memory(false).buf.scan_end(0, 1), 0, "empty");
    }

    #[test]
    fn raw_block_borrows_within_a_chunk() {
        let mut f = Fill::memory(false);
        f.write(b"ab\n");
        f.write(b"cd\n");
        f.finish(None);
        let mut scratch = b"junk".to_vec();
        assert_eq!(f.buf.raw_block(0, &mut scratch).unwrap(), b"ab\ncd\n");
        assert_eq!(scratch, b"ab\ncd\n", "straddling chunks: copied");

        let b = memory(b"ab\ncd\n");
        let mut scratch = b"junk".to_vec();
        assert_eq!(b.raw_block(0, &mut scratch).unwrap(), b"ab\ncd\n");
        assert_eq!(scratch, b"junk", "one chunk: borrowed");

        let (b, _path) = paged(b"ab\ncd\n");
        let mut scratch = b"junk".to_vec();
        assert_eq!(b.raw_block(0, &mut scratch).unwrap(), b"ab\ncd\n");
        assert_eq!(scratch, b"ab\ncd\n", "paged: read");
    }

    #[test]
    fn read_block_copies() {
        let mut f = Fill::memory(false);
        f.write(b"ab\n");
        f.write(b"cd\n");
        f.finish(None);
        let (p, _path) = paged(b"ab\ncd\n");
        for (name, b) in [
            ("straddling", f.buf),
            ("one chunk", memory(b"ab\ncd\n")),
            ("paged", p),
        ] {
            let mut dst = b"junk".to_vec();
            b.read_block(0, &mut dst).unwrap();
            assert_eq!(dst, b"ab\ncd\n", "{name}");
            b.read_block(1, &mut dst).unwrap();
            assert!(dst.is_empty(), "{name}: out of range");
        }
    }

    #[test]
    fn raw_block_of_short_block_is_error() {
        let (b, path) = paged(b"one\ntwo\nthree\n");
        fs::write(&path, b"one\ntwo\n").unwrap();
        let mut dst = Vec::new();
        assert!(matches!(
            b.raw_block(0, &mut dst),
            Err(ReadError::Truncated)
        ));
        assert_eq!(dst, b"one\ntwo\n", "the bytes left");
        assert!(matches!(b.read_error(), Some(ReadError::Truncated)));
        let mut dst = b"junk".to_vec();
        assert!(matches!(
            b.read_block(0, &mut dst),
            Err(ReadError::Truncated)
        ));
        assert_eq!(dst, b"one\ntwo\n", "read_block: the bytes left");
    }

    #[test]
    fn blocks_stay_decoded() {
        let input: String = (0..(CACHED_BLOCKS + 1) * BLOCK_LINES)
            .map(|i| format!("{i}\n"))
            .collect();
        let b = memory(input.as_bytes());
        let first = |k: usize| k * BLOCK_LINES;
        for k in (0..CACHED_BLOCKS).chain((0..CACHED_BLOCKS).rev()) {
            assert_eq!(text(&b.line(first(k))), first(k).to_string());
        }
        assert_eq!(b.decodes(), CACHED_BLOCKS, "each block once");
        b.line(first(CACHED_BLOCKS));
        b.line(first(0));
        assert_eq!(b.decodes(), CACHED_BLOCKS + 1, "block 0, read last, stays");
        b.line(first(CACHED_BLOCKS - 1));
        assert_eq!(b.decodes(), CACHED_BLOCKS + 2, "the least recent went");
    }

    #[test]
    fn long_lines_crowd_out_blocks() {
        let mut input: Vec<u8> = b"x\n".repeat(BLOCK_LINES);
        let long = CACHED_BYTES / size_of::<char>() + 1;
        input.extend(std::iter::repeat_n(b'y', long));
        let b = memory(&input);
        b.line(0);
        assert_eq!(b.line(BLOCK_LINES).text.len(), long);
        assert_eq!(text(&b.line(0)), "x");
        assert_eq!(b.decodes(), 3, "the long line's block dropped the other");
    }

    #[test]
    fn raw_text_is_text() {
        let input =
            b"\x1b[31ma\r\nb\x1b[3C\x1b[2bc\r\n\x1b]2;t\x07d\x1b[0m\re\n\xff\xc2\x9fx\nlast\r";
        for literal in [false, true] {
            let mut f = Fill::memory(literal);
            f.write(input);
            f.finish(None);
            let b = f.buf;
            let raw = b.raw_block(0, &mut Vec::new()).unwrap().to_vec();
            let mut lines = raw.split_inclusive(|&c| c == b'\n').peekable();
            let (mut got, mut want) = (Vec::new(), Vec::new());
            for i in 0..b.len() {
                b.raw_text(body(lines.next().unwrap()), &mut got);
                b.text(i, &mut want);
                assert_eq!(got, want, "literal {literal}, line {i}");
            }
            assert!(lines.peek().is_none());
        }
    }

    #[test]
    fn literal() {
        let input = b"\x1b]2;t\x07\x1b[31mred\nmore\x1b[0m\n";
        let b = memory(input);
        let l = b.line(1);
        assert_eq!(
            (text(&l), l.runs.len(), l.title.as_deref()),
            ("more".into(), 1, Some("t"))
        );
        assert_eq!(b.titles(), [0]);
        assert!(!b.literal());

        let mut f = Fill::memory(true);
        f.write(input);
        f.finish(None);
        let b = f.buf;
        assert!(b.literal());
        for (i, want) in ["\x1b]2;t\x07\x1b[31mred", "more\x1b[0m"]
            .into_iter()
            .enumerate()
        {
            let l = b.line(i);
            assert_eq!(
                (text(&l), l.runs.len(), l.title.clone()),
                (want.into(), 0, None)
            );
            let mut dst = Vec::new();
            b.text(i, &mut dst);
            assert_eq!(dst.iter().collect::<String>(), want);
        }
        assert!(b.titles().is_empty());
    }

    #[test]
    fn paged_given_newline_before_next_part() {
        let (a, b) = (temp(b"a"), temp(b"b\n"));
        let mut f = Fill::paged(vec![File::open(&a).unwrap(), File::open(&b).unwrap()]);
        f.part();
        f.write(b"a\n");
        assert_eq!(text(&f.buf.line(0)), "a");
        assert!(f.buf.read_error().is_none(), "{:?}", f.buf.read_error());
        f.part();
        f.write(b"b\n");
        f.finish(None);
        assert_eq!(lines(&f.buf), ["a", "b"]);
        assert!(f.buf.read_error().is_none());
    }

    /// A buffer of `ranges` of `text`'s bytes, read where `text` keeps
    /// them.
    fn shared(text: &Buffer, ranges: &[(u64, usize)]) -> Buffer {
        let mut b = Buffer::new(Storage::Pieces(Vec::new()), false);
        let mut ix = Indexer::new();
        let mut raw = Vec::new();
        for &(off, len) in ranges {
            let mut pieces = Vec::new();
            text.share(off, len, &mut pieces);
            text.read_at(off, len, &mut raw).unwrap();
            let indexed = ix.feed(&raw);
            b.apply(Progress::Pieces { pieces, indexed });
        }
        b.apply(Progress::Data {
            chunk: None,
            indexed: ix.finish(),
        });
        b.apply(Progress::Done {
            err: None,
            trailing_newline: text.trailing_newline(),
        });
        b
    }

    /// Lines shared from input read once are read where it keeps them,
    /// in memory and in its file, and none is copied.
    #[test]
    fn shared_reads_spilled_input() {
        let mut f = Fill::spilled(4);
        for chunk in [&b"a\nb"[..], b"b\nc\n", b"\x1b[31md\n"] {
            f.write(chunk);
        }
        f.finish(None);
        assert_eq!(lines(&f.buf), ["a", "bb", "c", "d"]);
        assert_eq!(f.buf.pieces().0, 2, "a chunk and the file");
        // "a", "bb" from memory into the file, and "d".
        let b = shared(&f.buf, &[(0, 2), (2, 3), (7, 7)]);
        assert_eq!(lines(&b), ["a", "bb", "d"]);
        assert_eq!(b.line(2).runs[0].style, red());
        assert_eq!(b.pieces(), (3, 0));
        let mut out = Vec::new();
        b.write_to(&mut out).unwrap();
        assert_eq!(out, b"a\nbb\n\x1b[31md\n");
        assert!(b.read_error().is_none());
    }

    /// Lines shared from chunks in memory are read in them: ranges that
    /// follow one another in a chunk are one piece, and none is copied.
    #[test]
    fn shared_reads_chunks_in_memory() {
        let mut f = Fill::memory(false);
        for chunk in [&b"a\nb"[..], b"b\nc\n", b"\x1b[31md\n"] {
            f.write(chunk);
        }
        f.finish(None);
        // "a", "bb" across two chunks, and "d".
        let b = shared(&f.buf, &[(0, 2), (2, 3), (7, 7)]);
        assert_eq!(lines(&b), ["a", "bb", "d"]);
        assert_eq!(b.line(2).runs[0].style, red());
        assert_eq!(b.pieces(), (3, 0));
        assert_eq!(
            b.raw_block(0, &mut Vec::new()).unwrap(),
            b"a\nbb\n\x1b[31md\n"
        );
        let mut out = Vec::new();
        b.write_to(&mut out).unwrap();
        assert_eq!(out, b"a\nbb\n\x1b[31md\n");
        assert!(b.read_error().is_none());
    }

    /// Lines shared from files are read in them. The newline the reader
    /// gave a file is in none, so it is copied, as is the text's last
    /// byte, which may be one.
    #[test]
    fn shared_reads_files() {
        let (a, c) = (temp(b"a"), temp(b"b\nc\nd"));
        let mut f = Fill::paged(vec![File::open(&a).unwrap(), File::open(&c).unwrap()]);
        f.part();
        f.write(b"a\n");
        f.part();
        f.write(b"b\nc\nd");
        f.finish(None);
        let b = shared(&f.buf, &[(0, 2), (2, 2), (4, 2), (6, 1)]);
        assert_eq!(lines(&b), ["a", "b", "c", "d"]);
        // The first file, its newline, the second file, its last byte.
        assert_eq!(b.pieces(), (4, 2));
        assert_eq!(b.raw_block(0, &mut Vec::new()).unwrap(), b"a\nb\nc\nd");
        assert!(b.read_error().is_none(), "{:?}", b.read_error());
        // A file cut short is a read error here as in its own buffer.
        let b = shared(&f.buf, &[(2, 2), (4, 2)]);
        File::options()
            .write(true)
            .open(&c)
            .unwrap()
            .set_len(1)
            .unwrap();
        assert_eq!(*b.line(1), Line::default());
        assert!(matches!(b.read_error(), Some(ReadError::Truncated)));
    }

    #[test]
    fn last_part_owes_no_newline_once_done() {
        let path = temp(b"a\nb");
        let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
        f.part();
        f.write(b"a\nbc");
        f.finish(None);
        assert_eq!(*f.buf.line(1), Line::default());
        assert!(matches!(f.buf.read_error(), Some(ReadError::Truncated)));
    }

    #[test]
    fn set_literal_redecodes() {
        let mut b = memory(b"\x1b[31mred\x1b[0m\n");
        let probe = |b: &Buffer| {
            let l = b.line(0);
            (text(&l), l.runs.len())
        };
        assert_eq!(probe(&b), ("red".into(), 1));
        b.set_literal(true);
        assert_eq!(probe(&b), ("\x1b[31mred\x1b[0m".into(), 0));
        b.set_literal(false);
        assert_eq!(probe(&b), ("red".into(), 1));
    }

    #[test]
    fn memory_reads_span_chunks() {
        let want: Vec<u8> = b"0123456789".repeat(100);
        let mut f = Fill::memory(false);
        f.write(&want[..497]);
        f.write(&want[497..503]);
        f.write(&want[503..]);
        let mut got = Vec::new();
        f.buf.read_at(0, want.len(), &mut got).unwrap();
        assert_eq!(got, want);
        f.buf.read_at(497, 6, &mut got).unwrap();
        assert_eq!(got, &want[497..503]);
        let end = want.len() as u64;
        assert!(matches!(
            f.buf.read_at(end - 2, 6, &mut got),
            Err(ReadError::Truncated)
        ));
        assert_eq!(got, &want[want.len() - 2..]);
        assert!(matches!(
            f.buf.read_at(end + 1, 6, &mut got),
            Err(ReadError::Truncated)
        ));
        assert!(got.is_empty());
    }

    /// Has `colors`, all a command printed, color `b`.
    fn color(b: &mut Buffer, colors: &[u8]) {
        color_part(b, 0, colors);
    }

    fn color_part(b: &mut Buffer, part: usize, colors: &[u8]) {
        let mut ix = Indexer::new();
        b.apply_colors(part, Progress::Part { offset: 0 });
        let indexed = ix.feed(colors);
        let chunk = Some(Arc::from(colors));
        b.apply_colors(part, Progress::Data { chunk, indexed });
        let indexed = ix.finish();
        b.apply_colors(
            part,
            Progress::Data {
                chunk: None,
                indexed,
            },
        );
        b.apply_colors(
            part,
            Progress::Done {
                err: None,
                trailing_newline: true,
            },
        );
    }

    fn reds(b: &Buffer) -> Vec<bool> {
        (0..b.len())
            .map(|i| b.line(i).runs.iter().any(|r| r.style == red()))
            .collect()
    }

    // A line takes its command's colors when the two read the same; the
    // text, its bytes and what a search reads stay the input's.
    #[test]
    fn colors_only_what_reads_the_same() {
        let mut b = memory(b"one\ntwo\nthree\n\x1b[32mfour\x1b[m\n");
        assert!(!b.colored() && !b.coloring());
        b.take_colors(0);
        assert!(b.coloring());
        assert_eq!(reds(&b), [false; 4]);
        color(
            &mut b,
            b"\x1b[31mone\x1b[m\n\x1b[31mMASKED\x1b[m\n\x1b[31mthree\x1b[m\n\x1b[31mfour\x1b[m\n",
        );
        assert!(!b.coloring());
        assert_eq!(reds(&b), [true, false, true, false]);
        assert_eq!(lines(&b), ["one", "two", "three", "four"]);
        let mut got = Vec::new();
        b.write_to(&mut got).unwrap();
        assert_eq!(got, b"one\ntwo\nthree\n\x1b[32mfour\x1b[m\n");
        assert_eq!(b.raw_block(0, &mut Vec::new()).unwrap(), got);
        b.set_literal(true);
        assert_eq!(reds(&b), [false; 4]);
    }

    /// What `take_colors_differ` tells of an input of `text`, shown raw
    /// when `literal`, whose command printed `colors`.
    fn differs(text: &[u8], colors: &[u8], literal: bool) -> Vec<usize> {
        let mut b = memory(text);
        b.set_literal(literal);
        b.take_colors(0);
        assert_eq!(
            b.take_colors_differ(),
            [0usize; 0],
            "before its command ends"
        );
        color(&mut b, colors);
        b.take_colors_differ()
    }

    // A command that printed other text for most of an input's first
    // lines is told from one that changed a few.
    #[test]
    fn colors_of_other_text_differ() {
        let differs = |colors: &[u8]| differs(b"one\ntwo\nthree\n", colors, false);
        assert_eq!(differs(b"\x1b[31mone\x1b[m\ntwo\nTHREE\n"), [0usize; 0]);
        assert_eq!(differs(b"ONE\nTWO\nthree\n"), [0]);
        // A line more at the top puts every line out of place.
        assert_eq!(differs(b"\none\ntwo\nthree\n"), [0]);
        assert_eq!(differs(b""), [0]);
    }

    // A file with escapes of its own reads as its command prints it,
    // shown raw or not.
    #[test]
    fn colors_of_a_file_shown_raw_do_not_differ() {
        let text = b"\x1b[32mone\x1b[m\n\x1b[32mtwo\x1b[m\n";
        for literal in [false, true] {
            assert_eq!(differs(text, text, literal), [0usize; 0], "{literal}");
        }
    }

    // An input is judged once its command has ended and its lines are
    // read, whichever comes last, by its own lines, and once.
    #[test]
    fn colors_differ_once_both_are_in() {
        let mut f = Fill::memory(false);
        f.part();
        f.write(b"one\ntwo\n");
        f.buf.take_colors(0);
        f.buf.take_colors(1);
        // The second input is not begun: the first's lines are not its.
        color_part(&mut f.buf, 1, b"three\nfour\n");
        assert_eq!(f.buf.take_colors_differ(), [0usize; 0]);
        // The first may have more lines to come.
        color_part(&mut f.buf, 0, b"ONE\nTWO\n");
        assert_eq!(f.buf.take_colors_differ(), [0usize; 0]);
        f.part();
        f.write(b"three\nfour\n");
        assert_eq!(f.buf.take_colors_differ(), [0]);
        f.finish(None);
        assert_eq!(f.buf.take_colors_differ(), [0usize; 0]);
    }

    // The first lines of a long input are enough, before it is all read.
    #[test]
    fn colors_differ_by_the_first_lines() {
        let mut f = Fill::memory(false);
        f.part();
        f.buf.take_colors(0);
        color(&mut f.buf, b"other\n");
        for i in 0..BLOCK_LINES - 1 {
            f.write(format!("{i}\n").as_bytes());
        }
        assert_eq!(f.buf.take_colors_differ(), [0usize; 0]);
        f.write(b"last\nand more\n");
        assert_eq!(f.buf.take_colors_differ(), [0]);
    }

    // Each input's colors are its own, however many lines its command
    // printed for the ones before, and it is colored once they are in.
    #[test]
    fn colors_by_input() {
        let mut f = Fill::memory(false);
        f.part();
        f.write(b"a\n");
        f.part();
        f.write(b"b\n");
        f.finish(None);
        f.buf.take_colors(1);
        assert!(f.buf.colored_through(1), "the first takes none");
        assert!(!f.buf.colored_through(2));
        color_part(&mut f.buf, 1, b"\x1b[31mb\x1b[m\nmore\n");
        assert!(f.buf.colored_through(2));
        assert_eq!(reds(&f.buf), [false, true]);
    }

    // Lines below ones added or removed keep the colors they had.
    #[test]
    fn colors_kept_across_a_reload() {
        let colored = || {
            let mut old = memory(b"a\nb\nc\n");
            old.take_colors(0);
            let red = b"\x1b[31ma\x1b[m\n\x1b[31mb\x1b[m\n\x1b[31mc\x1b[m\n";
            color(&mut old, red);
            old
        };
        for (text, want) in [
            (&b"a\nnew\nb\nc\n"[..], &[true, false, true, true][..]),
            (b"a\nc\n", &[true, true]),
            (b"a\nB\nc\n", &[true, false, true]),
        ] {
            let mut b = memory(text);
            b.take_colors(0);
            b.keep_colors(&mut colored());
            assert_eq!(reds(&b), want, "{text:?}");
        }
    }

    // A file caught half rewritten does not cost the colors kept.
    #[test]
    fn colors_kept_past_a_half_written_file() {
        let red = b"\x1b[31ma\x1b[m\n\x1b[31mb\x1b[m\n";
        let mut old = memory(b"a\nb\n");
        old.take_colors(0);
        color(&mut old, red);
        let mut half = memory(b"");
        half.take_colors(0);
        half.keep_colors(&mut old);
        color(&mut half, b"");
        let mut whole = memory(b"a\nb\n");
        whole.take_colors(0);
        whole.keep_colors(&mut half);
        assert_eq!(reds(&whole), [true, true]);
        color(&mut whole, b"a\nb\n");
        assert_eq!(reds(&whole), [false, false], "all read, they replace");
        assert!(whole.file_colors().all(|(_, c)| c.old.is_none()));
    }

    // An excerpt is its lines' bytes, wherever they are kept and across
    // blocks, an unterminated last line among them.
    #[test]
    fn excerpt_is_the_lines_bytes() {
        let b = memory(b"a\nb\nc");
        assert_eq!(b.excerpt(1..3, 9).as_deref(), Some(&b"b\nc"[..]));
        assert_eq!(b.excerpt(0..1, 9).as_deref(), Some(&b"a\n"[..]));
        assert_eq!(b.excerpt(0..3, 4), None, "past the cap");
        let (b, _path) = paged(b"a\nb\nc");
        assert_eq!(b.excerpt(1..3, 9).as_deref(), Some(&b"b\nc"[..]));
        let text: Vec<String> = (0..200).map(|i| format!("l{i}\n")).collect();
        let (b, _path) = paged(text.concat().as_bytes());
        for lines in [60..130, 64..128, 70..80, 0..200] {
            let want = text[lines.clone()].concat();
            assert_eq!(b.excerpt(lines, 1 << 20), Some(want.into_bytes()));
        }
    }

    // A file written in place no longer holds the lines indexed,
    // whichever way their count went: no excerpt of it.
    #[test]
    fn excerpt_of_a_file_rewritten() {
        for new in [&b"a\nbb\n"[..], b"aaaaaaaaa\n"] {
            let old = b"aaaa\n".repeat(200);
            let (b, path) = paged(&old);
            fs::write(&path, new.repeat(old.len() / new.len())).unwrap();
            assert_eq!(b.excerpt(0..100, 1 << 20), None);
            assert_eq!(b.excerpt(10..150, 1 << 20), None);
        }
    }

    // A line longer than the cap, beside the lines wanted or before
    // them in their block, is not read to find them.
    #[test]
    fn excerpt_reads_within_its_cap() {
        let cap = 1 << 20;
        let mut data = b"a\n".repeat(BLOCK_LINES);
        data.extend(std::iter::repeat_n(b'x', 8 << 20));
        data.extend(b"\n".iter().chain(&b"b\n".repeat(BLOCK_LINES - 1)));
        let (b, _path) = paged(&data);
        let before = b.read_bytes();
        assert_eq!(b.excerpt(0..1, cap).as_deref(), Some(&b"a\n"[..]));
        assert_eq!(b.excerpt(63..64, cap).as_deref(), Some(&b"a\n"[..]));
        assert!(
            b.read_bytes() - before < 1024,
            "{}",
            b.read_bytes() - before
        );
        assert_eq!(b.excerpt(64..65, cap), None, "longer than the cap");
        assert_eq!(b.excerpt(65..66, cap), None, "past one longer");
        assert!(
            b.read_bytes() - before < 3 * cap,
            "{}",
            b.read_bytes() - before
        );
    }
}
