//! The & filter: the lines that match a query, listed in the text's
//! place as a text view of their own, so they scroll, select and copy
//! as the text does; Enter goes to one. The list reads its lines where
//! the text keeps them: it holds no copy of them. At the prompt a large
//! text is listed a step at a time, the first with the key and the
//! rest between keys, as its matches are counted; Enter lists the rest.

use std::collections::VecDeque;
use std::mem;
use std::ops::Range;

use crate::app::prompt::Edit;
use crate::app::text_view::{Motion, Paging, Selection, Start, TextView};
use crate::app::views::{Aside, Role};
use crate::app::{App, Flow, Focus, Kind};
use crate::input::key::Key;
use crate::text::ansi::{Link, Parser, ViewStyle};
use crate::text::buffer::{self, Buffer, Numbers, Piece, Pos, Progress, Storage};
use crate::text::index::{BLOCK_LINES, Indexed, Indexer};
use crate::text::jobs::{Slot, Step};
use crate::text::search::{self, Matcher, Mode, Query, Span};
use crate::view::charset::Charset;
use crate::view::render::{osc8, sgr};
use crate::view::screen::Terminal;
use crate::view::style::Style;

pub(super) struct Filter {
    state: State,
    /// The list, after Enter went to a line in the text.
    parked: Option<TextView>,
    /// The pointer was moved at this prompt, so is drawn with no query.
    moved: bool,
    /// The pointer's motions to lines not yet listed, made once they
    /// are, each with the rows it moves by: a page as the screen had
    /// it when its key came.
    late: VecDeque<(Motion, isize)>,
    /// Enter left the list still being made: until it is whole it is
    /// the prompt's, whose first line has the pointer.
    unmade: bool,
    /// The list was scrolled at this prompt, so Esc leaves the text
    /// there.
    pub(super) scrolled: bool,
}

/// The query and what it found.
struct State {
    matcher: Matcher,
    /// The text's line each listed line is.
    lines: Vec<usize>,
    /// How many of the text's lines were looked at: those after are
    /// yet to be, or came since, and are listed a step at a time.
    scanned: usize,
    /// The lines the query before listed, and how many of them were
    /// looked at, while some are left: this query matches none of the
    /// first `scanned` lines but among them.
    among: Option<(Vec<usize>, usize)>,
    /// Indexes the list as it is fed.
    ix: Indexer,
    /// The last line fed, when its bytes went as they came: the list
    /// is then in the state the text is in after it.
    last: Option<usize>,
    /// `last` was indexed unread, so `ix` is in the state before it,
    /// not after.
    behind: bool,
    /// The list is in another state than the text after `last`: the
    /// bytes written where its run began could not hold the state
    /// there, a link with no URL. The lines that follow are read.
    apart: bool,
    /// How many of the text's inputs the list has begun: each begins
    /// in the list where its first listed line is, so the list's parts
    /// are the text's.
    parts: usize,
    /// A list made whole that ran out of time: made here between keys,
    /// it takes the shown one's place once whole.
    next: Option<Next>,
    /// How the text the list on show lists numbered its lines, while
    /// another text has its place and its list is yet to be shown.
    was: Option<Numbers>,
    /// The pointer's line, when its match was not found in time: looked
    /// for again between keys.
    unpointed: Option<usize>,
    /// The regex search the list is waiting on, when out of time.
    job: Slot,
}

/// A list in the making while the one before it is still shown.
struct Next {
    buf: Buffer,
    /// The list's search is put back in it, read this way.
    resume: Option<Mode>,
    /// The text's line each line of the list still shown is: `lines`
    /// are this list's.
    listed: Vec<usize>,
}

/// How much of the text a step looks at: what a key lists before it
/// is drawn. A text of no more is listed whole with the key.
pub(crate) const STEP_BYTES: u64 = 1 << 20;

/// The most bytes of the text a run of lines holds before it is given
/// to the list, and the most pieces given at once: a text read a line
/// at a time is kept in as many chunks, and a list of them all would
/// be built twice over.
const RUN_BYTES: usize = 1 << 20;
const FED_PIECES: usize = 1 << 12;

/// What a feed has for the list: the text's bytes where they are kept,
/// and between them the few written for the list.
#[derive(Default)]
struct Fed {
    /// The list's bytes in order, but for `run`.
    pieces: Vec<Piece>,
    /// Lines of the text that follow one another, not yet in `pieces`:
    /// where their bytes begin in the text, and how many.
    run: Option<(u64, usize)>,
    indexed: Indexed,
}

impl Fed {
    /// Ends the run of lines: what follows does not follow them in
    /// the text, or is not the text's.
    fn end_run(&mut self, text: &Buffer) {
        if let Some((off, len)) = self.run.take() {
            text.share(off, len, &mut self.pieces);
        }
    }

    /// Takes the `len` bytes of the text at `off`: lines of it.
    #[inline]
    fn run(&mut self, text: &Buffer, off: u64, len: usize) {
        match &mut self.run {
            Some((start, n)) if *start + *n as u64 == off && *n < RUN_BYTES => *n += len,
            _ => {
                self.end_run(text);
                self.run = Some((off, len));
            }
        }
    }

    /// Takes `bytes`, written for the list: a state a line starts in,
    /// or a line that cannot be read.
    fn write(&mut self, text: &Buffer, ix: &mut Indexer, bytes: &[u8]) {
        self.end_run(text);
        self.indexed.extend(ix.feed(bytes));
        self.pieces.push(Piece::own(bytes));
    }
}

/// The text's bytes a block at a time, for reading lines undecoded.
pub(super) struct Blocks<'a> {
    buf: &'a Buffer,
    k: Option<usize>,
    bytes: Vec<u8>,
    /// Where each line of the block starts, and the end of the last.
    starts: Vec<usize>,
    /// The parser before one of the block's lines, and which: `state`
    /// reads on from it.
    parser: Option<(Parser, usize)>,
    /// The text is as it was indexed, so what the index holds of a
    /// line's state is the line's.
    indexed: bool,
}

impl<'a> Blocks<'a> {
    pub(super) fn new(buf: &'a Buffer) -> Blocks<'a> {
        Blocks {
            buf,
            k: None,
            bytes: Vec::new(),
            starts: Vec::new(),
            parser: None,
            indexed: !buf.touched(),
        }
    }

    /// Where line `li`'s bytes are in the text, when they can be read.
    fn span(&mut self, li: usize) -> Option<Span> {
        let line = self.line(li)?;
        let (len, newline) = (line.len(), line.ends_with(b"\n"));
        let k = li / BLOCK_LINES;
        let start = self.buf.block_start(k)? + self.starts[li - k * BLOCK_LINES] as u64;
        Some(Span {
            start,
            len,
            newline,
        })
    }

    /// The style and link line `li` starts in, when its block can be
    /// read. Lines asked for in order are each read once, and none for
    /// a line that starts as its block does, whose state the index
    /// holds: in most texts, every line.
    fn state(&mut self, li: usize) -> Option<(Style, Option<Link>)> {
        let k = li / BLOCK_LINES;
        let j = li - k * BLOCK_LINES;
        if j == 0 || self.indexed && self.buf.starts_as_block(li) {
            return self.buf.block_state(k);
        }
        self.line(li)?;
        if !self.parser.as_ref().is_some_and(|(_, at)| *at <= j) {
            self.parser = Some((self.buf.block_parser(k)?.clone(), 0));
        }
        let (parser, at) = self.parser.as_mut()?;
        while *at < j {
            parser.skip(buffer::body(
                &self.bytes[self.starts[*at]..self.starts[*at + 1]],
            ));
            *at += 1;
        }
        Some(parser.state())
    }

    /// `line`, or `None` when its block holds another count of lines
    /// than the index has for it: a file changed in place, where the
    /// bytes at `li` may be another line's.
    pub(super) fn indexed_line(&mut self, li: usize) -> Option<&[u8]> {
        self.line(li)?;
        let before = li / BLOCK_LINES * BLOCK_LINES;
        if self.starts.len() - 1 != (self.buf.len() - before).min(BLOCK_LINES) {
            return None;
        }
        self.line(li)
    }

    /// The style and link line `li`, the last read, ends in: those the
    /// text's next line starts in.
    fn state_after(&mut self, li: usize) -> Option<(Style, Option<Link>)> {
        self.state(li + 1)
    }

    /// Line `li`'s bytes, its `\n` included, or `None` when they cannot
    /// be read.
    pub(super) fn line(&mut self, li: usize) -> Option<&[u8]> {
        let k = li / BLOCK_LINES;
        if self.k != Some(k) {
            // A read that fails leaves nothing of the block before.
            self.k = None;
            self.parser = None;
            self.starts.clear();
            self.buf.read_block(k, &mut self.bytes).ok()?;
            self.k = Some(k);
            self.starts.push(0);
            let mut at = 0;
            while at < self.bytes.len() {
                at += memchr::memchr(b'\n', &self.bytes[at..])
                    .map_or(self.bytes.len() - at, |i| i + 1);
                self.starts.push(at);
            }
        }
        let j = li - k * BLOCK_LINES;
        let (s, e) = (*self.starts.get(j)?, *self.starts.get(j + 1)?);
        Some(&self.bytes[s..e])
    }
}

/// The ranges of the text that hold `lines`, ascending, each from the
/// first to the last of those in blocks that follow one another: a
/// search of them reads a block once, however its lines are spread,
/// and no block without one.
fn block_runs(lines: &[usize]) -> impl Iterator<Item = Range<usize>> + '_ {
    lines
        .chunk_by(|a, b| b / BLOCK_LINES <= a / BLOCK_LINES + 1)
        .map(|run| run[0]..run[run.len() - 1] + 1)
}

impl Filter {
    pub(super) fn query(&self) -> &Query {
        self.state.matcher.query()
    }

    /// The query as the status line names it.
    pub(super) fn said(&self) -> String {
        self.state.matcher.said("&")
    }

    /// How many lines are listed.
    pub(super) fn listed(&self) -> usize {
        self.state.listed().len()
    }

    /// Why the query, a regex, does not compile.
    pub(super) fn error(&self) -> Option<&str> {
        self.state.matcher.error()
    }

    /// Whether the & prompt draws the pointed line: with no query the
    /// list is the text, and a reverse line would read as a selection.
    pub(super) fn pointer_shown(&self) -> bool {
        self.moved || !self.query().pattern.is_empty()
    }

    /// The text's line listed line `i` is.
    pub(super) fn line(&self, i: usize) -> Option<usize> {
        self.state.listed().get(i).copied()
    }
}

impl State {
    /// The text's line each line of the list on show is.
    fn listed(&self) -> &[usize] {
        match &self.next {
            Some(next) => &next.listed,
            None => &self.lines,
        }
    }

    /// Whether lines of `text` are yet to be looked at.
    fn pending(&self, text: &Buffer) -> bool {
        self.among.is_some() || self.scanned < text.len()
    }

    /// Lists the matches in the next `STEP_BYTES` of `text` not looked
    /// at, as progress for the list, which ends once the text has and
    /// none of it is left. `done` is the list's: progress after its end
    /// would be dropped.
    fn step(
        &mut self,
        text: &Buffer,
        style: ViewStyle,
        done: bool,
        time: &Step,
        apply: &mut impl FnMut(Progress),
    ) {
        let n = text.len();
        // Each line found, and where the search read its bytes.
        let mut found = Vec::new();
        let mut find = |li, span| found.push((li, span));
        if let Some((among, at)) = &mut self.among {
            // Searched by their bytes, as the text is. A line the
            // narrower query matches is one of these, so the ranges
            // hold every match.
            let end = among.get(*at).map_or(0, |&l| text.scan_end(l, STEP_BYTES));
            let mut to = *at + among[*at..].partition_point(|&l| l < end);
            for range in block_runs(&among[*at..to]) {
                let (m, job) = (&self.matcher, &mut self.job);
                let stop = search::lines(text, m, range.clone(), time, job, &mut find);
                if stop < range.end {
                    to = *at + among[*at..].partition_point(|&l| l < stop);
                    break;
                }
            }
            *at = to;
            if to == among.len() {
                self.among = None;
            }
        } else {
            let end = text.scan_end(self.scanned, STEP_BYTES);
            let all = self.scanned..end;
            self.scanned = end;
            if self.matcher.is_empty() {
                let lines = all.clone().map(|li| (li, None));
                self.feed(text, style, lines, all.clone(), apply);
                self.lines.extend(all);
            } else {
                let (m, job) = (&self.matcher, &mut self.job);
                self.scanned = search::lines(text, m, all, time, job, &mut find);
            }
        }
        self.feed(text, style, found.iter().copied(), 0..0, apply);
        self.lines.extend(found.iter().map(|&(li, _)| li));
        if let Some(end) = text.finished()
            && !done
            && !self.pending(text)
        {
            apply(Progress::Data {
                chunk: None,
                indexed: self.ix.finish(),
            });
            // The text's last line, unterminated, is listed as it is.
            let cut = !text.trailing_newline() && self.lines.last() == n.checked_sub(1).as_ref();
            apply(Progress::Done {
                err: end.err(),
                trailing_newline: !cut,
            });
        }
    }

    /// Appends `lines` of `text` to the list, each as its bytes came
    /// and read where the text keeps them: each comes with where the
    /// search that found it read them, so a block is read again only
    /// for a state in it, or for a line the index reads. A line the last one fed does
    /// not come before in the text may start in another style or link
    /// than the list is left in: the state it starts in is then written
    /// first. Raw, a line is its bytes and no more. A line that cannot
    /// be read is written as the view shows it, empty. A line without a
    /// newline in the text, its last after EOF, gets none here either.
    ///
    /// A line is indexed without its escapes being read again: the
    /// state it starts in is the text's there, asked for only where the
    /// list needs it, at a line that does not follow the last and at a
    /// block's first. One that sets a title is read, for the title, and
    /// every line of a file written to since it was indexed: its lines
    /// and titles may be others.
    ///
    /// Every line of `whole` is among `lines`. A block of the text
    /// they hold all of is the list's block as the text indexed it,
    /// none of it read: a list of every line reads the text only at
    /// its ends.
    fn feed(
        &mut self,
        text: &Buffer,
        style: ViewStyle,
        lines: impl Iterator<Item = (usize, Option<Span>)>,
        whole: Range<usize>,
        apply: &mut impl FnMut(Progress),
    ) {
        let mut lines = lines.peekable();
        if lines.peek().is_none() {
            return;
        }
        let mut fed = Fed::default();
        let mut blocks = Blocks::new(text);
        let mut own = Vec::new();
        let literal = style == ViewStyle::Raw;
        let changed = !blocks.indexed;
        let titles = text.titles();
        let mut titled = 0;
        while let Some((li, span)) = lines.next() {
            if text.parts().get(self.parts).is_some_and(|&s| s <= li) {
                self.flush(text, &mut fed, apply);
                while text.parts().get(self.parts).is_some_and(|&s| s <= li) {
                    apply(Progress::Part {
                        offset: self.ix.offset(),
                    });
                    self.parts += 1;
                }
            }
            let follows = self.last.is_some_and(|l| l + 1 == li);
            // The state the list is left in, asked while the block of
            // the last line is the one read.
            if self.behind
                && !follows
                && let Some(st) = self.last.and_then(|l| blocks.state_after(l))
            {
                self.ix.set_state(st);
                self.behind = false;
            }
            titled += titles[titled..].partition_point(|&t| t < li);
            let next_title = titles.get(titled).copied();
            if whole.contains(&li)
                && li.is_multiple_of(BLOCK_LINES)
                && li + BLOCK_LINES <= whole.end
                && !literal
                && !changed
                && self.whole_block(text, &mut fed, li, follows, next_title)
            {
                lines.nth(BLOCK_LINES - 2);
                if fed.pieces.len() >= FED_PIECES {
                    self.flush(text, &mut fed, apply);
                }
                continue;
            }
            // Read, a line leaves the index in the state it ends in: one
            // that sets a title, one with no newline, the text's last,
            // and one after bytes that begin its line.
            let must = literal
                || changed
                || self.apart && follows
                || self.ix.mid_line()
                || titles.get(titled) == Some(&li);
            // The bytes the index reads must be those the list shares,
            // which a file written to between two reads would not be: a
            // line's place is the search's only when it stays unread.
            let given = span.filter(|s| !must && s.newline);
            self.apart &= follows;
            let placed = 'placed: {
                let Some(mut at) = given.or_else(|| blocks.span(li)) else {
                    break 'placed None;
                };
                let mut read = must || !at.newline;
                if literal || follows && !(self.behind && (read || self.ix.samples())) {
                    break 'placed Some((at, read));
                }
                match blocks.state(li) {
                    // Unknown, the list's state is taken for another.
                    Some((st, link))
                        if !follows && (self.behind || (st, link.clone()) != self.ix.state()) =>
                    {
                        // Read after the bytes written for it.
                        if given.is_some() {
                            let Some(read) = blocks.span(li) else {
                                break 'placed None;
                            };
                            at = read;
                        }
                        own.clear();
                        own.extend_from_slice(b"\x1b]8;;\x1b\\");
                        sgr(&mut own, st);
                        osc8(&mut own, None, link.as_ref(), Charset::Utf8);
                        fed.write(text, &mut self.ix, &own);
                        (self.behind, read) = (false, true);
                        let mut written = Parser::default();
                        written.skip(&own);
                        self.apart = written.state() != (st, link);
                    }
                    Some(start) if follows => {
                        self.ix.set_state(start);
                        self.behind = false;
                    }
                    _ => {}
                }
                Some((at, read))
            };
            let Some((
                Span {
                    start: off, len, ..
                },
                read,
            )) = placed
            else {
                self.shown(text, style, li, &mut own);
                fed.write(text, &mut self.ix, &own);
                (self.behind, self.apart) = (false, false);
                continue;
            };
            if !read {
                self.ix.line(&mut fed.indexed, len);
                self.behind = true;
            } else if let Some(b) = blocks.line(li) {
                fed.indexed.extend(self.ix.feed(b));
                self.behind = false;
            }
            fed.run(text, off, len);
            self.last = Some(li);
            if fed.pieces.len() >= FED_PIECES {
                self.flush(text, &mut fed, apply);
            }
        }
        self.flush(text, &mut fed, apply);
    }

    /// Lists the block of the text that begins at line `li` as the
    /// text indexed it, none of it read, and says whether it could: as
    /// when each of its lines would be indexed unread, where the list
    /// begins a block of its own, and where the list's state is the
    /// text's with nothing written for it. `next_title` is the first
    /// line from `li` on to set a title; `follows`, whether `li` comes
    /// after the last line listed.
    #[inline(never)]
    fn whole_block(
        &mut self,
        text: &Buffer,
        fed: &mut Fed,
        li: usize,
        follows: bool,
        next_title: Option<usize>,
    ) -> bool {
        let (k, end) = (li / BLOCK_LINES, li + BLOCK_LINES);
        // A line after the block: the block's last ends in a newline.
        if end >= text.len()
            || self.ix.mid_line()
            || !self.ix.samples()
            || self.apart && follows
            || next_title.is_some_and(|t| t < end)
            || (text.parts().get(self.parts)).is_some_and(|&s| s < end)
        {
            return false;
        }
        let Some(state) = text.block_state(k) else {
            return false;
        };
        if !follows && (self.behind || state != self.ix.state()) {
            return false;
        }
        let (Some(off), Some(next)) = (text.block_start(k), text.block_start(k + 1)) else {
            return false;
        };
        if self.behind {
            self.ix.set_state(state);
        }
        let len = (next - off) as usize;
        self.ix.block(&mut fed.indexed, len);
        (self.behind, self.apart) = (true, false);
        fed.run(text, off, len);
        self.last = Some(end - 1);
        true
    }

    /// Replaces `out` with line `li`, which cannot be read, as the view
    /// shows it: empty, after a reset for what the line before left.
    fn shown(&mut self, text: &Buffer, style: ViewStyle, li: usize, out: &mut Vec<u8>) {
        out.clear();
        if self.last.is_some() && style != ViewStyle::Raw {
            out.extend_from_slice(b"\x1b]8;;\x1b\\\x1b[0m");
        }
        let n = text.line(li).text.len();
        let line = Selection {
            start: Pos { line: li, col: 0 },
            end: Pos { line: li, col: n },
            newline: false,
            block: None,
        };
        line.shown(text, style, out);
        // Unread, the last line's ending is the input's, known once it
        // is done.
        if li + 1 < text.len() || text.finished().is_none() || text.trailing_newline() {
            // A \r the text ends with would be taken with the \n, as
            // one is from the input.
            if out.last() == Some(&b'\r') {
                out.push(b'\r');
            }
            out.push(b'\n');
        }
        self.last = None;
    }

    /// Gives the list what `fed` holds.
    fn flush(&mut self, text: &Buffer, fed: &mut Fed, apply: &mut impl FnMut(Progress)) {
        fed.end_run(text);
        if fed.pieces.is_empty() {
            return;
        }
        apply(Progress::Pieces {
            pieces: mem::take(&mut fed.pieces),
            indexed: mem::take(&mut fed.indexed),
        });
    }

    /// Starts the list over for the matcher as it is: from the text's
    /// first line, or with `among`, the lines the query before listed,
    /// when it matches no others of those looked at. `whole` lists all
    /// the text before the list shows, which keeps its place as a view
    /// does over a reload, out of time in `next`; else a step of it, the
    /// rest left to `step`.
    fn relist(
        &mut self,
        text: &Buffer,
        list: &mut TextView,
        style: ViewStyle,
        among: Option<Vec<usize>>,
        whole: bool,
        time: &Step,
    ) {
        // The list on show keeps its lines until this one takes its
        // place: they number its rows and count them.
        let listed = match self.next.take() {
            Some(next) => next.listed,
            None => mem::take(&mut self.lines),
        };
        self.lines.clear();
        if among.is_none() {
            self.scanned = 0;
        }
        self.among = among.map(|lines| (lines, 0));
        self.ix = Indexer::new();
        self.last = None;
        (self.behind, self.apart) = (false, false);
        self.parts = 0;
        self.unpointed = None;
        self.job.clear();
        let mut buf = Buffer::new(Storage::Pieces(Vec::new()), style == ViewStyle::Raw);
        loop {
            self.step(text, style, false, time, &mut |p| buf.apply(p));
            if !whole || !self.pending(text) {
                break;
            }
            if time.out_of_time() || time.left() {
                let resume = None;
                self.next = Some(Next {
                    buf,
                    resume,
                    listed,
                });
                return;
            }
        }
        self.show(list, buf, time);
    }

    fn show(&mut self, list: &mut TextView, buf: Buffer, time: &Step) {
        list.change_text(|b| *b = buf, time);
        list.set_matcher(self.matcher.clone());
        self.was = None;
    }

    /// Puts the cursor on listed line `line`, at its first match; out
    /// of time, at its start until `repoint` finds the match.
    fn point(&mut self, list: &mut TextView, line: usize, scratch: &mut Vec<char>, time: &Step) {
        self.unpointed = None;
        let n = list.buf().len();
        if n == 0 {
            return;
        }
        let line = line.min(n - 1);
        list.buf().text(line, scratch);
        let col = match list.hay_for(&self.matcher, line, scratch, time) {
            Ok(hay) => self.matcher.find_in(&hay, 0).unwrap_or(0),
            Err(_) => {
                self.unpointed = Some(line);
                0
            }
        };
        list.go(Motion::To(Pos { line, col }), false);
    }

    /// Looks again for the pointer's match, unless the pointer has left
    /// its line.
    fn repoint(&mut self, list: &mut TextView, scratch: &mut Vec<char>, time: &Step) {
        if let Some(line) = self.unpointed.take()
            && list.cursor().line == line
        {
            self.point(list, line, scratch, time);
        }
    }
}

impl<T: Terminal> App<T> {
    /// The text's buffer, the list's view and the filter's state.
    fn filter_parts(&mut self) -> Option<(&Buffer, &mut TextView, &mut State)> {
        let f = self.filter.as_mut()?;
        Some(match &mut f.parked {
            Some(list) => (self.views.text().buf(), list, &mut f.state),
            None => {
                let (text, list) = self.views.text_and(Role::List);
                (text.buf(), list, &mut f.state)
            }
        })
    }

    /// Opens the & prompt over the list: the one Enter left, with its
    /// query and its place, or a new one, over every line, on `start`
    /// if given.
    pub(super) fn open_filter(&mut self, start: Option<Query>) {
        if self.views.role() == Role::Index {
            return self.open_index_filter();
        }
        if self.views.role().is_own_text() {
            return;
        }
        self.end_drag();
        let query = match &mut self.filter {
            None => {
                // A search being looked at is what the list starts from.
                let v = &self.views.shown;
                let seed = v.highlight() && !v.matcher().is_empty();
                let query = start.or_else(|| seed.then(|| v.matcher().query().clone()));
                let literal = self.settings.view_style == ViewStyle::Raw;
                let buf = Buffer::new(Storage::Pieces(Vec::new()), literal);
                let list = TextView::new(buf, Start::default(), self.geometry_for(Role::List));
                self.views.raise(Aside::List, list);
                self.filter = Some(Filter {
                    state: State {
                        matcher: Matcher::default(),
                        lines: Vec::new(),
                        scanned: 0,
                        among: None,
                        ix: Indexer::new(),
                        last: None,
                        behind: false,
                        apart: false,
                        parts: 0,
                        next: None,
                        was: None,
                        unpointed: None,
                        job: Slot::default(),
                    },
                    parked: None,
                    moved: false,
                    late: VecDeque::new(),
                    unmade: false,
                    scrolled: false,
                });
                self.relist(None, false);
                self.point(0);
                query.unwrap_or_default()
            }
            Some(f) => {
                f.moved = false;
                f.late.clear();
                f.scrolled = false;
                if let Some(list) = f.parked.take() {
                    self.views.raise(Aside::List, list);
                }
                f.query().clone()
            }
        };
        self.query.open_with('&', &query);
        self.focus(Focus::Prompting(Kind::Filter));
        self.query_changed();
    }

    /// Leaves the filter: the text as it was, the query forgotten.
    pub(super) fn close_filter(&mut self) {
        if self.views.role() == Role::List {
            self.views.lower(Role::List);
        }
        self.filter = None;
    }

    /// Enter on a listed line: the text, with the cursor at the line's
    /// place in it, in the middle of the screen, and the query
    /// highlighted as a search that found it there; n and N go on from
    /// it.
    pub(super) fn jump(&mut self) {
        let (Some(f), Some(p)) = (&self.filter, self.listed_pos()) else {
            return;
        };
        let m = f.state.matcher.clone();
        self.park_list();
        self.views.shown.land(m, p, &self.step);
    }

    /// Shows the text, the list set aside for & to bring back.
    pub(super) fn park_list(&mut self) {
        let list = self.views.lower(Role::List);
        if let Some(f) = &mut self.filter {
            f.parked = Some(list);
        }
        // The screen may have changed while the list was up.
        self.sync_view();
    }

    /// The text's place the list's cursor is on.
    pub(super) fn listed_pos(&self) -> Option<Pos> {
        let p = self.views.shown.cursor();
        let line = self.filter.as_ref()?.line(p.line)?;
        Some(Pos { line, col: p.col })
    }

    /// The text's marks on listed lines, as the list's lines, ascending.
    pub(super) fn listed_marks(&self) -> Vec<(usize, char)> {
        let Some(f) = &self.filter else {
            return Vec::new();
        };
        let lines = f.state.listed();
        (self.views.text().mark_lines().into_iter())
            .filter_map(|(l, c)| Some((lines.binary_search(&l).ok()?, c)))
            .collect()
    }

    /// A key the map does not bind at the & prompt. Enter closes the
    /// prompt and leaves the list up; Esc, Ctrl+g and Ctrl+c leave the
    /// filter, the text from the list's top line if the list was
    /// scrolled; any other key edits the query, and the list follows
    /// it.
    pub(super) fn filter_key(&mut self, key: Key, text: Option<&str>) -> Flow {
        if self.views.role() == Role::Index {
            return self.index_filter_key(key, text);
        }
        match self.query.key(key, text) {
            Edit::Editing => self.query_changed(),
            Edit::Unused => {}
            Edit::Submit(_) => self.focus(Focus::Viewing),
            Edit::Cancel => {
                let top = self.views.shown.top();
                let at = self.filter.as_ref().filter(|f| f.scrolled);
                let line = at.and_then(|f| f.line(top.line));
                self.close_filter();
                self.focus(Focus::Viewing);
                if let Some(line) = line {
                    // The screen may have changed while the list was up.
                    self.sync_view();
                    self.views.shown.show_from(line, top.col.is_none());
                }
            }
        }
        Flow::Continue
    }

    /// Moves the pointer a line, a page or half by `m`, so it shows
    /// even with no query. A list still being made is first made as
    /// far as the pointer goes: a line or a page down is where it
    /// would be in the list whole. Out of time, the motion waits for
    /// its lines, and those after it wait behind it.
    pub(super) fn move_pointer(&mut self, m: Motion) {
        if self.views.role() == Role::Index {
            self.views.shown.go(m, false);
            return;
        }
        let v = &mut self.views.shown;
        let rows = match m {
            Motion::PageUp => -(v.page_rows(Paging::Cursor) as isize),
            Motion::PageDown => v.page_rows(Paging::Cursor) as isize,
            Motion::HalfPageUp => -(v.half_page_rows(Paging::Cursor) as isize),
            Motion::HalfPageDown => v.half_page_rows(Paging::Cursor) as isize,
            _ => 0,
        };
        while self.listing()
            && !self.reaches(m, rows)
            && !self.step.out_of_time()
            && !self.step.left()
        {
            self.list_step();
        }
        let reaches = self.reaches(m, rows);
        let Some(f) = &mut self.filter else {
            return;
        };
        f.moved = true;
        if !f.late.is_empty() || !reaches {
            f.late.push_back((m, rows));
            return;
        }
        self.move_pointer_now(m, rows);
    }

    /// Whether the lines `m` moves the pointer to, `rows` away for a
    /// page or half of one, are listed: all are in a list made whole.
    fn reaches(&self, m: Motion, rows: isize) -> bool {
        // A line fills a row or more, so as many lines reach as far.
        let ahead = match m {
            Motion::Down => 1,
            _ => rows.max(0) as usize,
        };
        let v = &self.views.shown;
        !self.listing() || v.buf().len() > v.cursor().line + ahead
    }

    fn move_pointer_now(&mut self, m: Motion, rows: isize) {
        let v = &mut self.views.shown;
        let at = v.cursor().line;
        let line = match m {
            Motion::Up => at.saturating_sub(1),
            Motion::Down => at + 1,
            _ if rows != 0 => v.line_rows_from(at, rows),
            _ => return,
        };
        self.scroll_view(|a| a.point(line));
    }

    /// Makes the pointer's motions that waited, as far as their lines
    /// are listed.
    fn move_pointer_late(&mut self) {
        while let Some((m, rows)) = self.filter.as_ref().and_then(|f| f.late.front().copied())
            && self.reaches(m, rows)
        {
            if let Some(f) = &mut self.filter {
                f.late.pop_front();
            }
            self.move_pointer_now(m, rows);
        }
    }

    /// Lists for the query as the prompt has it, if it changed, the
    /// pointer back at the top. A query that grew around the last one
    /// narrows the lines listed rather than search the text again: the
    /// lines listed so far, and those the last one had yet to look at.
    pub(super) fn query_changed(&mut self) {
        if self.views.role() == Role::Index {
            return self.narrow_index();
        }
        let mode = self.settings.search_mode();
        let Some(f) = &mut self.filter else {
            return;
        };
        let q = self.query.query();
        let old = f.state.matcher.clone();
        if q == *old.query() && mode == old.mode() {
            return;
        }
        f.moved = false;
        f.late.clear();
        f.scrolled = false;
        let style = self.settings.view_style;
        let step = self.step.clone();
        let Some((text, list, state)) = self.filter_parts() else {
            return;
        };
        state.matcher = Matcher::new(&q, mode);
        let among = state.matcher.narrows(&old).then(|| {
            let mut lines = mem::take(&mut state.lines);
            if let Some((rest, at)) = state.among.take() {
                lines.extend_from_slice(&rest[at..]);
            }
            lines
        });
        state.relist(text, list, style, among, false, &step);
        self.point(0);
        self.pending |= self.listing();
    }

    fn relist(&mut self, among: Option<Vec<usize>>, whole: bool) {
        let (style, step) = (self.settings.view_style, self.step.clone());
        if let Some((text, list, state)) = self.filter_parts() {
            state.relist(text, list, style, among, whole, &step);
        }
        // Drawn with the clock read, for the list's next draw to wait
        // on.
        self.pending |= self.listing();
    }

    /// Whether lines of the text are yet to be looked at for the list,
    /// or the pointer's match is yet to be found.
    pub(super) fn listing(&self) -> bool {
        let text = self.views.text().buf();
        (self.filter.as_ref()).is_some_and(|f| f.state.pending(text) || f.state.unpointed.is_some())
    }

    /// Lists for the query read as `mode` says, the list keeping its
    /// place and a search made in it, read the same way.
    pub(super) fn rematch_filter(&mut self, mode: Mode) {
        let Some((_, list, state)) = self.filter_parts() else {
            return;
        };
        if state.matcher.mode() == mode {
            return;
        }
        state.matcher = Matcher::new(state.matcher.query(), mode);
        let searched = list.searched();
        self.refilter();
        let step = self.step.clone();
        if let Some((_, list, state)) = self.filter_parts() {
            // A search may land in the list before a late one is shown.
            match &mut state.next {
                Some(next) => next.resume = Some(mode),
                None => list.resume(searched, mode, &step),
            }
        }
    }

    /// Lists the text as it is now, the list keeping its place.
    pub(super) fn refilter(&mut self) {
        self.relist(None, true);
    }

    /// Keeps how the text numbers its lines, before another takes its
    /// place: the list on show lists this one until it is made again.
    pub(super) fn keep_numbers(&mut self) {
        let text = self.views.text().buf();
        if let Some(f) = &mut self.filter
            && f.state.was.is_none()
        {
            f.state.was = Some(text.numbers());
        }
    }

    /// How the shown rows' text numbered its lines, when they are a
    /// list's and that text is gone.
    pub(super) fn numbers_were(&self) -> Option<&Numbers> {
        match &self.filter {
            Some(f) if self.views.role() == Role::List => f.state.was.as_ref(),
            _ => None,
        }
    }

    /// `Views::counted`, for a list as the text it lists had it.
    pub(super) fn counted(&self, line: usize) -> (usize, Range<usize>) {
        match self.numbers_were() {
            Some(was) => was.part(line),
            None => self.views.counted(line),
        }
    }

    /// Lists a step of the text's new lines, the rest between keys.
    pub(super) fn extend_filter(&mut self) {
        self.list_step();
    }

    /// Lists a step more of the text. At the prompt, and until the list
    /// Enter left is whole, a first line listed has the pointer, as a
    /// first list does, unless the list follows its end.
    pub(super) fn list_step(&mut self) {
        let style = self.settings.view_style;
        let prompts = self.focus == Focus::Prompting(Kind::Filter)
            || self.filter.as_ref().is_some_and(|f| f.unmade);
        let step = self.step.clone();
        let mut scratch = mem::take(&mut self.scratch);
        if let Some((text, list, state)) = self.filter_parts() {
            // The pointer's match does not keep the lines waiting: left
            // with a worker, it does not say the step was.
            let time = match state.pending(text) {
                true => step.aside(),
                false => step.clone(),
            };
            state.repoint(list, &mut scratch, &time);
        }
        self.scratch = scratch;
        let Some((text, list, state)) = self.filter_parts() else {
            return;
        };
        if let Some(mut next) = state.next.take() {
            let done = next.buf.finished().is_some();
            state.step(text, style, done, &step, &mut |p| next.buf.apply(p));
            if state.pending(text) {
                state.next = Some(next);
            } else {
                let searched = list.searched();
                state.show(list, next.buf, &step);
                if let Some(mode) = next.resume {
                    list.resume(searched, mode, &step);
                }
            }
            self.pending = true;
            self.move_pointer_late();
            return;
        }
        let (done, had) = (list.buf().finished().is_some(), list.buf().len());
        state.step(text, style, done, &step, &mut |p| list.apply(p));
        list.appended(&step);
        let has = list.buf().len();
        let point = prompts && had == 0 && has > 0 && !list.following();
        if point {
            self.point(0);
        }
        self.move_pointer_late();
        self.pending |= has > had;
        if !self.listing()
            && let Some(f) = &mut self.filter
        {
            f.unmade = false;
        }
    }

    /// The prompt closes with its list as made so far: the rest is made
    /// between keys.
    pub(super) fn leave_filter_prompt(&mut self) {
        let unmade = self.listing();
        if let Some(f) = &mut self.filter {
            f.unmade = unmade;
        }
    }

    fn point(&mut self, line: usize) {
        let step = self.step.clone();
        let mut scratch = mem::take(&mut self.scratch);
        if let Some((_, list, state)) = self.filter_parts() {
            state.point(list, line, &mut scratch, &step);
        }
        self.scratch = scratch;
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::thread;
    use std::time::Duration;

    use super::*;
    use crate::app::tests::list::reads_as_indexed;
    use crate::text::buffer::tests::{Fill, temp};
    use crate::view::style::Color;

    /// Lines spread over a block are one range, as are those of the
    /// block after it; a block with none between two ends the range.
    #[test]
    fn block_runs_read_each_block_once() {
        let b = BLOCK_LINES;
        let spread: Vec<usize> = (0..2 * b).step_by(2).collect();
        assert_eq!(block_runs(&spread).next(), Some(0..2 * b - 1));
        assert_eq!(block_runs(&spread).count(), 1);
        let apart = [1, 5, b - 1, b, 3 * b + 2, 3 * b + 9, 5 * b];
        assert_eq!(
            block_runs(&apart).collect::<Vec<_>>(),
            [1..b + 1, 3 * b + 2..3 * b + 10, 5 * b..5 * b + 1]
        );
        assert_eq!(block_runs(&[]).count(), 0);
    }

    /// A list of nothing yet, with no query.
    fn state() -> State {
        State {
            matcher: Matcher::new(&"".into(), Mode::default()),
            lines: Vec::new(),
            scanned: 0,
            among: None,
            ix: Indexer::new(),
            last: None,
            behind: false,
            apart: false,
            parts: 0,
            next: None,
            was: None,
            unpointed: None,
            job: Slot::default(),
        }
    }

    /// A whole block that does not follow the last line listed starts
    /// in the text's state there, not the list's: the state is written
    /// before its first line, as before any line listed apart.
    #[test]
    fn feed_starts_a_whole_block_in_its_state() {
        let b = BLOCK_LINES;
        let input: String = (0..3 * b)
            .map(|i| match i {
                3 => "\x1b[31mred from here\n".to_string(),
                _ => format!("line {i}\n"),
            })
            .collect();
        let mut f = Fill::memory(false);
        f.part();
        f.write(input.as_bytes());
        f.finish(None);
        let mut state = state();
        let mut list = Buffer::new(Storage::Pieces(Vec::new()), false);
        let lines = (b..2 * b).map(|li| (li, None));
        state.feed(&f.buf, ViewStyle::Color, lines, b..2 * b, &mut |p| {
            list.apply(p)
        });
        assert_eq!(list.len(), b);
        for i in [0, 1, b - 1] {
            let (want, got) = (f.buf.line(b + i).clone(), list.line(i).clone());
            assert_eq!(got.text, want.text, "line {i}");
            assert_eq!(got.runs, want.runs, "line {i}");
            assert_eq!(got.runs[0].style.fg, Color::Palette(1), "line {i}");
        }
    }

    /// A whole block is the list's block only where the list starts
    /// one: after the five lines before it, it is listed line by line.
    #[test]
    fn feed_lists_a_whole_block_where_its_own_begins() {
        let b = BLOCK_LINES;
        let input: String = (0..3 * b)
            .map(|i| format!("\x1b[3{}mline {i}\n", i % 7))
            .collect();
        let mut f = Fill::memory(false);
        f.part();
        f.write(input.as_bytes());
        f.finish(None);
        let mut state = state();
        let mut list = Buffer::new(Storage::Pieces(Vec::new()), false);
        let first = (b - 5..b).map(|li| (li, None));
        state.feed(&f.buf, ViewStyle::Color, first, 0..0, &mut |p| {
            list.apply(p)
        });
        let block = (b..2 * b).map(|li| (li, None));
        state.feed(&f.buf, ViewStyle::Color, block, b..2 * b, &mut |p| {
            list.apply(p)
        });
        assert_eq!(list.len(), 5 + b);
        for (i, li) in [
            (0, b - 5),
            (4, b - 1),
            (5, b),
            (6, b + 1),
            (4 + b, 2 * b - 1),
        ] {
            let (want, got) = (f.buf.line(li).clone(), list.line(i).clone());
            assert_eq!(got.text, want.text, "line {i}");
            assert_eq!(got.runs, want.runs, "line {i}");
        }
        reads_as_indexed(&list, "five and a block");
    }

    /// A link with an id and no URL is none, and the bytes written
    /// where a run begins hold none: the list is then not in the
    /// text's state, and the whole blocks that follow are read.
    #[test]
    fn feed_reads_whole_blocks_in_a_state_it_cannot_hold() {
        let b = BLOCK_LINES;
        let input: String = (0..4 * b)
            .map(|i| match i {
                3 => "\x1b]8;id=k;\x1b\\a link of no URL\n".to_string(),
                _ => format!("line {i}\n"),
            })
            .collect();
        let mut f = Fill::memory(false);
        f.part();
        f.write(input.as_bytes());
        f.finish(None);
        let mut state = state();
        let mut list = Buffer::new(Storage::Pieces(Vec::new()), false);
        let lines = (b..4 * b).map(|li| (li, None));
        state.feed(&f.buf, ViewStyle::Color, lines, b..4 * b, &mut |p| {
            list.apply(p)
        });
        assert_eq!(list.len(), 3 * b);
        reads_as_indexed(&list, "three blocks");
    }

    /// A line the index reads is shared from where that read found it,
    /// not from where the search did: the file may be written to
    /// between the two, here before both, the places given being those
    /// of the file as it was.
    #[test]
    fn feed_shares_the_bytes_it_reads() {
        let (was, now) = ("aa\nhit!!\nzz\n", "a\nhit!!\nzzz\n");
        let path = temp(was.as_bytes());
        let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
        f.part();
        f.write(was.as_bytes());
        f.finish(None);
        // Past a tick of a coarse clock, which tells the change.
        thread::sleep(Duration::from_millis(20));
        std::fs::write(&path, now).unwrap();
        let mut state = state();
        // Where the first two lines were.
        let stale = [(0, 3), (3, 6)].map(|(start, len)| Span {
            start,
            len,
            newline: true,
        });
        let mut list = Buffer::new(Storage::Pieces(Vec::new()), false);
        let lines = stale.into_iter().map(Some).enumerate();
        state.feed(&f.buf, ViewStyle::Color, lines, 0..0, &mut |p| {
            list.apply(p)
        });
        let mut bytes = Vec::new();
        list.write_to(&mut bytes).unwrap();
        assert_eq!(String::from_utf8_lossy(&bytes), "a\nhit!!\n");
        let text: String = list.line(1).text.iter().collect();
        assert_eq!(text, "hit!!");
    }
}
