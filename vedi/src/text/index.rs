//! Finds the input's lines as its bytes arrive, sampling every
//! `BLOCK_LINES` of them, so a line is read back by scanning one block.

use std::collections::HashMap;

use crate::text::ansi::{Link, Parser};
use crate::view::style::Style;

pub const BLOCK_LINES: usize = 64;

/// Where a block starts, and the parser before its first line: SGR and
/// OSC 8 carry across lines, so a block is decoded from it.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Block {
    pub start: u64,
    /// An index into the interned parsers.
    pub parser: u32,
}

/// What one chunk added to the index.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Indexed {
    pub lines: usize,
    /// Just past the last line indexed so far: its `\n`, or the input's
    /// end after `finish`.
    pub end: u64,
    pub blocks: Vec<Block>,
    /// The states this chunk interned first, in numbering order.
    pub parsers: Vec<Parser>,
    /// The lines that set a window title.
    pub titled: Vec<usize>,
    /// The lines that start in another style or link than their
    /// block does: few, in text that ends each line's colors with it.
    pub apart: Vec<usize>,
    /// A line was indexed unread, so `apart` does not tell of each.
    pub unread: bool,
}

impl Indexed {
    /// Takes in what a later chunk added.
    pub fn extend(&mut self, more: Indexed) {
        self.lines += more.lines;
        self.end = more.end;
        self.blocks.extend(more.blocks);
        self.parsers.extend(more.parsers);
        self.titled.extend(more.titled);
        self.apart.extend(more.apart);
        self.unread |= more.unread;
    }
}

#[derive(Default)]
pub struct Indexer {
    parser: Parser,
    ids: HashMap<Parser, u32>,
    lines: usize,
    offset: u64,
    end: u64,
    /// Bytes after the last `\n`.
    pending: Vec<u8>,
    /// The style and link the block being indexed starts in, when
    /// it starts in any: most do in none, which is less to compare
    /// each line with.
    first: Option<(Style, Option<Link>)>,
}

impl Indexer {
    /// The parser runs whatever the view style: a buffer can turn
    /// literal and back.
    pub fn new() -> Indexer {
        Indexer::default()
    }

    /// Indexes the lines `chunk` ends; the rest waits for the next chunk,
    /// or `finish`.
    pub fn feed(&mut self, mut chunk: &[u8]) -> Indexed {
        let mut out = Indexed::default();
        while let Some(i) = memchr::memchr(b'\n', chunk) {
            self.offset += i as u64 + 1;
            if self.pending.is_empty() {
                self.add(&mut out, strip_cr(&chunk[..i]), self.offset);
            } else {
                let mut line = std::mem::take(&mut self.pending);
                line.extend_from_slice(&chunk[..i]);
                self.add(&mut out, strip_cr(&line), self.offset);
                line.clear();
                self.pending = line;
            }
            chunk = &chunk[i + 1..];
        }
        self.offset += chunk.len() as u64;
        self.pending.extend_from_slice(chunk);
        out.end = self.end;
        out
    }

    /// Ends the input: a partial last line becomes a line, `\r` and all.
    pub fn finish(&mut self) -> Indexed {
        let mut out = Indexed::default();
        if !self.pending.is_empty() {
            let line = std::mem::take(&mut self.pending);
            self.add(&mut out, &line, self.offset);
        }
        out.end = self.end;
        out
    }

    /// The bytes fed so far.
    pub fn offset(&self) -> u64 {
        self.offset
    }

    /// The style and link in effect after the last line indexed, or
    /// since set.
    pub fn state(&self) -> (Style, Option<Link>) {
        self.parser.state()
    }

    /// Puts `state` in effect: `line` reads no line, so leaves behind
    /// the one its line ends in.
    pub fn set_state(&mut self, state: (Style, Option<Link>)) {
        self.parser.set_state(state);
    }

    /// Whether bytes fed wait for their line's end.
    pub fn mid_line(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Whether the next line starts a block, whose parser is sampled.
    pub fn samples(&self) -> bool {
        self.lines.is_multiple_of(BLOCK_LINES)
    }

    /// Indexes a line of `len` bytes, its `\n` included, without
    /// reading it: one known to set no title, fed after a whole line.
    /// The state it starts in is set first where it `samples`, and the
    /// state it ends in before a line is fed or `state` asked.
    pub fn line(&mut self, out: &mut Indexed, len: usize) {
        debug_assert!(self.pending.is_empty());
        if self.samples() {
            self.sample(out);
        }
        out.unread = true;
        out.lines += 1;
        self.lines += 1;
        self.offset += len as u64;
        self.end = self.offset;
        out.end = self.end;
    }

    /// Indexes a whole block's lines, `len` bytes in all, as `line`
    /// does each: for where the next line `samples`, so the block is
    /// one here too.
    pub fn block(&mut self, out: &mut Indexed, len: usize) {
        debug_assert!(self.pending.is_empty() && self.samples());
        self.sample(out);
        out.unread = true;
        out.lines += BLOCK_LINES;
        self.lines += BLOCK_LINES;
        self.offset += len as u64;
        self.end = self.offset;
        out.end = self.end;
    }

    fn add(&mut self, out: &mut Indexed, line: &[u8], end: u64) {
        if self.samples() {
            self.sample(out);
        } else if !match &self.first {
            None => self.parser.plain(),
            Some(first) => self.parser.in_state(first),
        } {
            out.apart.push(self.lines);
        }
        if self.parser.skip(line) {
            out.titled.push(self.lines);
        }
        out.lines += 1;
        self.lines += 1;
        self.end = end;
    }

    /// Starts a block at the next line.
    fn sample(&mut self, out: &mut Indexed) {
        let parser = self.intern(out);
        out.blocks.push(Block {
            start: self.end,
            parser,
        });
        self.first = (!self.parser.plain()).then(|| self.parser.state());
    }

    fn intern(&mut self, out: &mut Indexed) -> u32 {
        if let Some(&id) = self.ids.get(&self.parser) {
            return id;
        }
        self.number(self.parser.clone(), out)
    }

    fn number(&mut self, parser: Parser, out: &mut Indexed) -> u32 {
        let id = self.ids.len() as u32;
        self.ids.insert(parser.clone(), id);
        out.parsers.push(parser);
        id
    }

    /// How many lines are indexed.
    pub fn lines(&self) -> usize {
        self.lines
    }

    /// Where the line being fed starts: the next, between lines.
    pub fn line_start(&self) -> u64 {
        self.end
    }

    /// How many bytes of `chunk`, fed next, end the block being
    /// indexed, so the line after them starts one: `None` when the
    /// block ends past the chunk.
    pub fn block_end(&self, chunk: &[u8]) -> Option<usize> {
        let left = match (self.lines % BLOCK_LINES, self.mid_line()) {
            (0, false) => return Some(0),
            (n, _) => BLOCK_LINES - n,
        };
        let at = memchr::memchr_iter(b'\n', chunk).nth(left - 1)?;
        Some(at + 1)
    }

    /// The parser after the last line indexed.
    pub fn into_parser(self) -> Parser {
        self.parser
    }

    /// Indexes `lines`, whole lines that start a block here, from what
    /// an indexer of their own made of them: `theirs`, which left its
    /// parser as `after`. That one started in a style and link guessed
    /// and in no title, where these lines may start in any, so:
    ///
    /// - The blocks up to one that starts in the style and link theirs
    ///   took it to start in are read again: none, when the guess was
    ///   right.
    /// - A title set before the lines stays until they set one.
    pub fn join(&mut self, lines: &[u8], theirs: &Indexed, after: &Parser) -> Indexed {
        debug_assert!(self.pending.is_empty() && self.samples());
        debug_assert_eq!(theirs.blocks.len(), theirs.lines.div_ceil(BLOCK_LINES));
        let mut out = Indexed::default();
        let state = |b: &Block| &theirs.parsers[b.parser as usize];
        let mut from = 0;
        while let Some(b) = theirs.blocks.get(from)
            && !self.parser.styled_as(state(b))
        {
            let end = (theirs.blocks.get(from + 1)).map_or(lines.len(), |b| b.start as usize);
            out.extend(self.feed(&lines[b.start as usize..end]));
            from += 1;
        }
        let Some(first) = theirs.blocks.get(from) else {
            return out;
        };
        let skipped = from * BLOCK_LINES;
        let (line, offset) = (self.lines - skipped, self.offset - first.start);
        // Their lines before the first to set a title have the one in
        // effect here.
        let untitled = theirs.titled.first().map_or(theirs.lines, |&li| li + 1);
        // What each of their states is numbered here, with their title
        // and with this one.
        let mut ids = vec![[None; 2]; theirs.parsers.len()];
        for (k, b) in theirs.blocks[from..].iter().enumerate() {
            let ours = skipped + k * BLOCK_LINES < untitled;
            let id = *ids[b.parser as usize][usize::from(ours)].get_or_insert_with(|| {
                let mut p = state(b).clone();
                if ours {
                    p.title_from(&self.parser);
                }
                match self.ids.get(&p) {
                    Some(&id) => id,
                    None => self.number(p, &mut out),
                }
            });
            out.blocks.push(Block {
                start: offset + b.start,
                parser: id,
            });
        }
        let rest = |lines: &[usize]| {
            let at = lines.partition_point(|&li| li < skipped);
            lines[at..]
                .iter()
                .map(move |li| line + li)
                .collect::<Vec<_>>()
        };
        out.apart.extend(rest(&theirs.apart));
        out.titled.extend(rest(&theirs.titled));
        out.lines += theirs.lines - skipped;
        self.lines = line + theirs.lines;
        self.offset = offset + lines.len() as u64;
        self.end = self.offset;
        out.end = self.end;
        let mut parser = after.clone();
        if theirs.titled.is_empty() {
            parser.title_from(&self.parser);
        }
        self.parser = parser;
        // Of the block the last line is in, should the next be too.
        let last = state(&theirs.blocks[theirs.blocks.len() - 1]);
        self.first = (!last.plain()).then(|| last.state());
        out
    }
}

fn strip_cr(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\r").unwrap_or(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed_all(ix: &mut Indexer, chunks: &[&[u8]]) -> Indexed {
        let mut all = Indexed::default();
        let mut fed: Vec<Indexed> = chunks.iter().map(|c| ix.feed(c)).collect();
        fed.push(ix.finish());
        for c in fed {
            all.extend(c);
        }
        all
    }

    #[test]
    fn lines_end_at_newline_or_finish() {
        let mut ix = Indexer::new();
        let a = ix.feed(b"a\r\nb");
        assert_eq!((a.lines, a.end, ix.offset()), (1, 3, 4));
        let b = ix.feed(b"c\n");
        assert_eq!((b.lines, b.end, ix.offset()), (1, 6, 6));
        let c = ix.feed(b"d");
        assert_eq!((c.lines, c.end), (0, 6));
        let d = ix.finish();
        assert_eq!((d.lines, d.end, ix.offset()), (1, 7, 7));
        assert_eq!(ix.finish().lines, 0, "finish twice adds nothing");
    }

    #[test]
    fn blocks_start_every_block_lines() {
        let mut ix = Indexer::new();
        let mut input = Vec::new();
        for i in 0..2 * BLOCK_LINES + 1 {
            if i == BLOCK_LINES - 1 {
                input.extend_from_slice(b"\x1b[31m");
            }
            input.extend_from_slice(format!("{i}\n").as_bytes());
        }
        let all = feed_all(&mut ix, &[&input[..100], &input[100..]]);
        assert_eq!(all.lines, 2 * BLOCK_LINES + 1);
        let starts: Vec<u64> = all.blocks.iter().map(|b| b.start).collect();
        let want = |line: usize| {
            let text = String::from_utf8_lossy(&input);
            text.split_inclusive('\n')
                .take(line)
                .map(str::len)
                .sum::<usize>() as u64
        };
        assert_eq!(starts, [0, want(BLOCK_LINES), want(2 * BLOCK_LINES)]);
        // Blocks 1 and 2 both start red: one state, interned once.
        let ids: Vec<u32> = all.blocks.iter().map(|b| b.parser).collect();
        assert_eq!(ids, [0, 1, 1]);
        assert_eq!(all.parsers.len(), 2);
        assert_eq!(all.parsers[0], Parser::default());
        let mut red = Parser::default();
        red.skip(b"\x1b[31m");
        assert_eq!(all.parsers[1], red);
    }

    // A line is apart that starts in a color or link its block's
    // first line does not: after one that leaves a color or link on,
    // until one ends it; and in a block that starts red, after the
    // reset.
    #[test]
    fn lines_apart_from_their_block() {
        let mut lines: Vec<&[u8]> = vec![b"x\n"; 2 * BLOCK_LINES];
        lines[1] = b"\x1b[31mred\n";
        lines[3] = b"still red\x1b[m\n";
        lines[5] = b"\x1b]8;;http://x\x1b\\link\n";
        lines[7] = b"still a link\x1b]8;;\x1b\\\n";
        lines[BLOCK_LINES - 1] = b"\x1b[31mred into the next block\n";
        lines[BLOCK_LINES + 1] = b"red as the block\x1b[m\n";
        lines[BLOCK_LINES + 3] = b"\x1b[31mred as the block again\n";
        let input = lines.concat();
        let mut ix = Indexer::new();
        let all = feed_all(&mut ix, &[&input[..30], &input[30..]]);
        let b = BLOCK_LINES;
        assert_eq!(all.apart, [2, 3, 6, 7, b + 2, b + 3]);
    }

    // Unread, a line may start in any state.
    #[test]
    fn line_unread_says_so() {
        let mut ix = Indexer::new();
        let mut all = ix.feed(b"\x1b[31mred\n");
        assert!(!all.unread);
        ix.line(&mut all, 2);
        assert!(all.unread && all.apart.is_empty());
        assert_eq!((all.lines, all.end), (2, 11));
    }

    #[test]
    fn parsers_are_new_per_chunk() {
        let mut ix = Indexer::new();
        let block: Vec<u8> = b"x\n".repeat(BLOCK_LINES);
        let first = ix.feed(&block);
        assert_eq!(first.parsers.len(), 1);
        let second = ix.feed(&block);
        assert_eq!(second.blocks.len(), 1);
        assert!(
            second.parsers.is_empty(),
            "the default state is already known"
        );
    }

    #[test]
    fn titled_lines_are_absolute() {
        let mut ix = Indexer::new();
        let all = feed_all(
            &mut ix,
            &[
                b"intro\n\x1b]2;hunk\x07@@ one\na\n\x1b]2;hu",
                b"nk\x07@@ two\n",
                b"\x1b]2;\x07x",
            ],
        );
        assert_eq!(all.titled, [1, 3, 4]);
    }

    /// `lines` indexed `unit` blocks at a time, each by an indexer of
    /// its own, and joined; the lines past the last whole block fed.
    /// Each starts in no style, or when `known`, in the one the lines
    /// before it left.
    fn joined(lines: &[Vec<u8>], unit: usize, known: bool) -> (Indexed, Indexer) {
        let mut ix = Indexer::new();
        let mut all = Indexed::default();
        let whole = lines.len() - lines.len() % BLOCK_LINES;
        for unit in lines[..whole].chunks(unit * BLOCK_LINES) {
            let bytes = unit.concat();
            let mut theirs = Indexer::new();
            if known {
                theirs.set_state(ix.state());
            }
            let indexed = theirs.feed(&bytes);
            all.extend(ix.join(&bytes, &indexed, &theirs.into_parser()));
        }
        all.extend(ix.feed(&lines[whole..].concat()));
        all.extend(ix.finish());
        (all, ix)
    }

    // Lines indexed apart start in no style or in the one the lines
    // before them left on, and in no title: joined, they are indexed
    // as lines fed in order are.
    #[test]
    fn join_indexes_as_feed_does() {
        let b = BLOCK_LINES;
        let colored = |i: usize| format!("{i}\x1b[32mgreen\x1b[m\n").into_bytes();
        let plain = |i: usize| format!("{i}\n").into_bytes();
        type Case = (
            &'static str,
            fn(usize) -> Vec<u8>,
            Vec<(usize, &'static [u8])>,
        );
        let cases: Vec<Case> = vec![
            ("each line ends its colors", colored, vec![]),
            (
                "a color on over a cut, off blocks later",
                colored,
                vec![(2 * b - 1, b"\x1b[31mon\n"), (3 * b + 6, b"off\x1b[m\n")],
            ),
            (
                "a color on and never off",
                plain,
                vec![(5, b"\x1b[1mbold\n"), (b + 9, b"\x1b[31mred\x1b[39m\n")],
            ),
            (
                "a link over a cut",
                colored,
                vec![
                    (2 * b - 3, b"\x1b]8;;http://x\x1b\\link\n"),
                    (2 * b + 3, b"end\x1b]8;;\x1b\\\n"),
                ],
            ),
            (
                "a title before a cut, and another after",
                colored,
                vec![
                    (3, b"\x1b]2;one\x07a\n"),
                    (4 * b + 5, b"\x1b]2;two\x07b\n"),
                    (4 * b + 70, b"\x1b]2;\x07none\n"),
                ],
            ),
            (
                "a title in lines read again",
                colored,
                vec![
                    (2 * b - 1, b"\x1b[31mon\n"),
                    (2 * b + 4, b"\x1b]2;t\x07\n"),
                    (2 * b + 9, b"off\x1b[m\n"),
                ],
            ),
        ];
        for (name, line, set) in cases {
            let mut lines: Vec<Vec<u8>> = (0..6 * b + 10).map(line).collect();
            for (at, text) in set {
                lines[at] = text.to_vec();
            }
            let mut ix = Indexer::new();
            let fed = feed_all(&mut ix, &[&lines.concat()]);
            for (unit, known) in [(1, false), (2, false), (4, false), (1, true), (2, true)] {
                let (all, theirs) = joined(&lines, unit, known);
                assert_eq!(all, fed, "{name}, {unit} blocks at a time, {known}");
                assert_eq!(theirs.offset(), ix.offset(), "{name}");
                assert_eq!(theirs.parser, ix.parser, "{name}");
            }
        }
    }

    #[test]
    fn block_end_is_where_the_next_block_starts() {
        let mut ix = Indexer::new();
        assert_eq!(ix.block_end(b"a\nb\n"), Some(0));
        ix.feed(b"a\nb");
        let rest = b"\n".repeat(BLOCK_LINES);
        assert_eq!(ix.block_end(&rest), Some(BLOCK_LINES - 1));
        assert_eq!(ix.block_end(&rest[..BLOCK_LINES - 2]), None);
        // A line begun is the next block's first.
        let mut ix = Indexer::new();
        ix.feed(b"a");
        assert_eq!(ix.block_end(&rest), Some(BLOCK_LINES));
    }

    #[test]
    fn crlf_across_chunks() {
        let mut ix = Indexer::new();
        let all = feed_all(&mut ix, &[b"a\r", b"\nb\r"]);
        assert_eq!((all.lines, all.end), (2, 5));
    }
}
