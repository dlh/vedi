//! The search in the text: its pattern, direction and highlight.

use std::rc::Rc;

use crate::app::text_view::{Jump, Row, Spot, TextView};
use crate::text::buffer::Pos;
use crate::text::search::{self, Matcher};

/// What a search found.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Outcome {
    NoPattern,
    NotFound,
    Found,
    /// Found, past the end or the start.
    Wrapped,
}

/// Where a view was when a search prompt opened: searched from as the
/// line is typed, and gone back to.
pub struct Origin {
    /// The cursor and the view.
    at: Jump,
    /// The anchor's line, kept in its input, and its column.
    anchor: Option<(Spot, usize)>,
    /// The selection was a word or line selected whole.
    whole: bool,
    matcher: Matcher,
    backward: bool,
    highlight: bool,
    count: Option<Count>,
    jumped: Option<Jump>,
    /// The text's edition then: a count from another is made again.
    edition: usize,
}

/// The bytes of text a count reads at a time: a few milliseconds'
/// worth, so a key is never kept waiting by a count of a large text.
/// Bytes, not time, so a text under it is always counted at once.
pub(crate) const COUNT_BYTES: u64 = 1 << 20;

/// The pattern's matches, counted from when a search lands.
#[derive(Clone, Debug)]
pub(super) struct Count {
    /// Matches up to `from`: the one landed on, from 1.
    at: usize,
    of: usize,
    /// The lines holding one, ascending; shared with the `Origin`s
    /// holding the count.
    lines: Rc<Vec<usize>>,
    /// Lines counted. The count is shown once it has every line read;
    /// lines read since hide it until they are counted too.
    scanned: usize,
    /// Where `at` counts to: the cursor when the count began, then
    /// each match n or N stepped to.
    from: Pos,
    /// Where the search landed: n and N step `at` while the cursor is
    /// still there.
    landed: Option<Pos>,
}

/// A search's count, taken from the view for `search` to keep when the
/// search is made again.
pub struct Counted {
    matcher: Matcher,
    edition: usize,
    count: Count,
}

/// A search made and what it found, kept while the text is as it was:
/// made again, it finds the same.
pub(super) struct Sought {
    matcher: Matcher,
    from: Pos,
    backward: bool,
    skip: bool,
    /// The text's edition and lines.
    text: (usize, usize),
    found: Option<search::Found>,
}

impl TextView {
    pub fn matcher(&self) -> &Matcher {
        &self.matcher
    }

    pub fn highlight(&self) -> bool {
        self.highlight
    }

    /// The match the cursor landed on, from 1, and how many there are,
    /// while the highlight is on and every line is counted.
    pub fn count(&self) -> Option<(usize, usize)> {
        self.counted().map(|c| (c.at, c.of))
    }

    /// The count, while the highlight is on and it has every line.
    fn counted(&self) -> Option<&Count> {
        (self.count.as_ref()).filter(|c| self.highlight && c.scanned >= self.buf.len())
    }

    /// Whether the matches are counted, or being counted, while the
    /// highlight is on.
    pub fn counts(&self) -> bool {
        self.highlight && self.count.is_some()
    }

    /// Whether lines are still to be counted, which `count_more` does.
    pub fn counting(&self) -> bool {
        (self.count.as_ref()).is_some_and(|c| c.scanned < self.buf.len())
    }

    /// The lines holding a match, ascending, while the highlight is on
    /// and every line is counted.
    pub fn match_lines(&self) -> Option<&[usize]> {
        self.counted().map(|c| c.lines.as_slice())
    }

    pub fn backward(&self) -> bool {
        self.backward
    }

    /// Counts the matches, the cursor's place among them; on a match,
    /// n and N step from here. A text of more than `COUNT_BYTES` is
    /// counted as far as that, and `count_more` counts the rest.
    pub fn recount(&mut self) {
        let cur = self.cur;
        self.buf.text(cur.line, &mut self.scratch);
        let on_match = self.matcher.find(&self.scratch, cur.col) == Some(cur.col);
        self.count = Some(Count {
            at: 0,
            of: 0,
            lines: Rc::default(),
            scanned: 0,
            from: cur,
            landed: on_match.then_some(cur),
        });
        self.count_more();
    }

    /// Counts `COUNT_BYTES` more of the lines not yet counted: the rest
    /// of a count begun, or lines read since.
    pub fn count_more(&mut self) {
        let n = self.buf.len();
        let Some(c) = (self.count.as_mut()).filter(|c| c.scanned < n) else {
            return;
        };
        let end = self.buf.scan_end(c.scanned, COUNT_BYTES);
        let lines = Rc::make_mut(&mut c.lines);
        let (at, of) = search::position(&self.buf, &self.matcher, c.from, c.scanned..end, lines);
        c.at += at;
        c.of += of;
        c.scanned = end;
    }

    /// Takes the count of the search in effect, for `search` to keep
    /// if it makes that search again.
    pub fn take_count(&mut self) -> Option<Counted> {
        Some(Counted {
            count: self.count.take()?,
            matcher: self.matcher.clone(),
            edition: self.edition,
        })
    }

    pub fn origin(&mut self) -> Origin {
        Origin {
            at: self.here(),
            anchor: self.anchor.map(|a| (self.spot(a.line), a.col)),
            whole: self
                .anchor
                .is_some_and(|a| self.whole_unit == Some((a, self.cur))),
            matcher: self.matcher.clone(),
            backward: self.backward,
            highlight: self.highlight,
            count: self.count.clone(),
            jumped: self.jumped,
            edition: self.edition,
        }
    }

    /// Has `o` go back to the view as scrolled since, the cursor off
    /// screen or not.
    pub fn keep_scroll(&mut self, o: &mut Origin) {
        let top = self.top();
        (o.at.top, o.at.top_col) = (self.spot(top.line), top.col);
        o.at.xoff = self.xoff;
        o.at.shown = false;
    }

    /// Puts the view back where `o` was. The text may have grown or
    /// been reloaded since: the cursor and the anchor are clamped to
    /// it, the count caught up or made again, and the top row is
    /// snapped when next read.
    pub fn back_to(&mut self, o: &Origin) {
        self.xoff = o.at.xoff;
        self.matcher = o.matcher.clone();
        self.backward = o.backward;
        self.highlight = o.highlight;
        self.count = o.count.clone();
        self.jumped = o.jumped;
        if self.buf.is_empty() {
            self.cur = Pos::default();
            self.anchor = None;
            self.top = Row::sep(0);
        } else {
            let line = self.jump_line(&o.at);
            self.cur = self.clamped(Pos {
                line,
                col: o.at.col,
            });
            // Set as it was, not placed: a scroll past the end stays.
            self.top = Row {
                line: o.at.top.kept(&self.buf),
                col: o.at.top_col,
            };
            self.anchor = o.anchor.map(|(spot, col)| {
                let line = spot.kept(&self.buf);
                self.clamped(Pos { line, col })
            });
            self.whole_unit = (self.anchor.filter(|_| o.whole)).map(|a| (a, self.cur));
        }
        if self.edition != o.edition {
            if self.count.is_some() {
                self.recount();
            }
        } else {
            self.count_more();
        }
        if o.at.shown {
            self.scroll_to_cursor();
        }
    }

    /// `p` within the text, which is not empty.
    pub(super) fn clamped(&mut self, p: Pos) -> Pos {
        let line = p.line.min(self.buf.len() - 1);
        Pos {
            line,
            col: p.col.min(self.end_col(line)),
        }
    }

    /// Searches for `m` from where `o` was, as `search` does from the
    /// cursor.
    pub fn search_from(&mut self, o: &Origin, m: Matcher, backward: bool) -> Outcome {
        let counted = self.take_count();
        self.back_to(o);
        self.search(Some(m), backward, counted)
    }

    /// Searches for `pattern`, or for the last one again, from the
    /// cursor, `backward` or not; n and N then follow that direction.
    /// `counted` is kept when it is `pattern`'s count in this text and
    /// the search lands where it began: Enter makes the search typed
    /// once more.
    pub fn search(
        &mut self,
        pattern: Option<Matcher>,
        backward: bool,
        counted: Option<Counted>,
    ) -> Outcome {
        self.backward = backward;
        match pattern {
            Some(m) => {
                let kept = counted
                    .filter(|c| c.edition == self.edition && c.matcher.same(&m))
                    .map(|c| c.count);
                self.matcher = m;
                self.count = None;
                self.find(backward, false, kept)
            }
            None => self.find(backward, true, None),
        }
    }

    /// Reads the query as `mode` says, counting its matches again if
    /// they were.
    pub fn rematch(&mut self, mode: search::Mode) {
        if self.matcher.mode() != mode {
            self.reread(self.matcher.query().clone(), mode);
        }
    }

    /// Reads the query negated or not, counting its matches again if
    /// they were.
    pub fn renegate(&mut self, negate: bool) {
        let q = self.matcher.query();
        if q.negate != negate {
            let q = search::Query {
                negate,
                ..q.clone()
            };
            self.reread(q, self.matcher.mode());
        }
    }

    fn reread(&mut self, query: search::Query, mode: search::Mode) {
        if self.matcher.is_empty() {
            return;
        }
        self.matcher = Matcher::new(&query, mode);
        if self.count.is_some() {
            self.recount();
        }
    }

    /// The search, its direction and whether it is highlighted, for
    /// `resume` once the text is made again.
    pub fn searched(&self) -> (Matcher, bool, bool) {
        (self.matcher.clone(), self.backward, self.highlight)
    }

    /// Puts back a search `searched` gave, read as `mode` says and
    /// counted in the text as it is now.
    pub fn resume(&mut self, (m, backward, highlight): (Matcher, bool, bool), mode: search::Mode) {
        self.matcher = m;
        self.backward = backward;
        self.highlight = highlight;
        self.count = None;
        self.rematch(mode);
        if highlight && !self.matcher.is_empty() {
            self.recount();
        }
    }

    /// Highlights `m`'s matches, the cursor where it is; n and N go
    /// forward from it.
    pub fn set_matcher(&mut self, m: Matcher) {
        self.highlight = !m.is_empty();
        self.matcher = m;
        self.backward = false;
        self.count = None;
    }

    /// Lands on `pos`, clamped to the text, its row in the middle of
    /// the screen or as near as the ends allow, with `m` highlighted as
    /// a search for it would leave it.
    pub fn land(&mut self, m: Matcher, pos: Pos) {
        self.set_matcher(m);
        let n = self.buf.len();
        if n == 0 {
            return;
        }
        let from = self.here();
        let line = pos.line.min(n - 1);
        let col = pos.col.min(self.line_len(line));
        self.cur = Pos { line, col };
        self.drop();
        self.center_cursor_row();
        self.scroll_to_cursor();
        self.recount();
        self.jumped_from(from);
    }

    pub fn find_next(&mut self) -> Outcome {
        self.find(self.backward, true, None)
    }

    pub fn find_prev(&mut self) -> Outcome {
        self.find(!self.backward, true, None)
    }

    /// Goes to the next match before or after the cursor. A match at
    /// the cursor counts going forward unless `skip`; backward always
    /// skips. A match off the screen comes in on the top row. A search
    /// that finds nothing still turns the highlight on, with nothing
    /// to draw, so the status line counts it as 0/0. `kept` is a count
    /// to take up if the search lands where it began.
    fn find(&mut self, backward: bool, skip: bool, kept: Option<Count>) -> Outcome {
        if self.matcher.is_empty() {
            return Outcome::NoPattern;
        }
        let found = match self.known(backward, skip) {
            Some(found) => found,
            None => {
                let found = if backward {
                    search::prev(&self.buf, &self.matcher, self.cur)
                } else {
                    search::next(&self.buf, &self.matcher, self.cur, skip)
                };
                self.sought = Some(Sought {
                    matcher: self.matcher.clone(),
                    from: self.cur,
                    backward,
                    skip,
                    text: (self.edition, self.buf.len()),
                    found,
                });
                found
            }
        };
        self.reach(found, backward, kept)
    }

    /// What this search finds, when the last search tells. The same
    /// search from the same place finds the same. One that found
    /// nothing finds nothing from anywhere, and nor does a pattern
    /// that holds its pattern.
    fn known(&self, backward: bool, skip: bool) -> Option<Option<search::Found>> {
        let s = self.sought.as_ref()?;
        if s.text != (self.edition, self.buf.len()) {
            return None;
        }
        let same = self.matcher.same(&s.matcher);
        match s.found {
            None if same || self.matcher.narrows(&s.matcher) => Some(None),
            Some(_) if same && (s.from, s.backward, s.skip) == (self.cur, backward, skip) => {
                Some(s.found)
            }
            _ => None,
        }
    }

    /// Lands as `search(Some(m), false)` would on finding `found`, or,
    /// when `None`, nothing.
    // Run once, at startup: inlined, it would grow `App::handle`.
    #[inline(never)]
    pub(super) fn search_found(&mut self, m: Matcher, found: Option<Pos>) -> Outcome {
        self.backward = false;
        self.matcher = m;
        self.count = None;
        if self.matcher.is_empty() {
            return Outcome::NoPattern;
        }
        self.reach(
            found.map(|pos| search::Found {
                pos,
                wrapped: false,
            }),
            false,
            None,
        )
    }

    /// Goes to `found`, the match a search found, if it found one.
    /// `kept` is a count of the pattern's matches, taken up when it
    /// began at `found`.
    fn reach(
        &mut self,
        found: Option<search::Found>,
        backward: bool,
        kept: Option<Count>,
    ) -> Outcome {
        let from = self.cur;
        self.highlight = true;
        let Some(f) = found else {
            self.count = Some(Count {
                at: 0,
                of: 0,
                lines: Rc::default(),
                scanned: self.buf.len(),
                from,
                landed: None,
            });
            return Outcome::NotFound;
        };
        let was = self.here();
        self.cur = f.pos;
        self.drop();
        let n = self.buf.len();
        // Stepping from the match landed on spares a pass over the text.
        // A count still being made counts on from the step: of the
        // lines counted, `at` has the matches up to the match stepped
        // to, which is next to the one left, or the first or last.
        match &mut self.count {
            Some(c) if c.landed == Some(from) && f.pos != from && (c.of > 0 || c.scanned < n) => {
                let counted = |p: Pos| usize::from(p.line < c.scanned);
                c.at = match (backward, f.wrapped) {
                    (false, false) => c.at + counted(f.pos),
                    (false, true) => counted(f.pos),
                    (true, false) => c.at.saturating_sub(counted(from)),
                    (true, true) => c.of,
                };
                c.from = f.pos;
                c.landed = Some(f.pos);
            }
            Some(c) if c.landed == Some(from) && f.pos == from => {}
            _ => match kept {
                Some(c) if c.from == f.pos => {
                    self.count = Some(c);
                    self.count_more();
                }
                _ => self.recount(),
            },
        }
        self.cursor_row_to_top();
        self.scroll_to_cursor();
        self.jumped_from(was);
        if f.wrapped {
            Outcome::Wrapped
        } else {
            Outcome::Found
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use crate::app::text_view::{Geometry, Start};
    use crate::text::buffer::tests::memory;
    use crate::text::buffer::{Buffer, Progress, Storage};
    use crate::text::index::Indexer;

    fn view(input: &str) -> TextView {
        let geom = Geometry {
            rows: 4,
            height: 5,
            cols: 20,
            ..Geometry::default()
        };
        TextView::new(memory(input.as_bytes()), Start::default(), geom)
    }

    fn plain(pattern: &str) -> Matcher {
        Matcher::new(&pattern.into(), search::Mode::default())
    }

    fn at(line: usize, col: usize) -> Pos {
        Pos { line, col }
    }

    /// Chunks read leave a count as it is; the burst they came in goes
    /// on with it, once.
    #[test]
    fn a_burst_read_counts_once() {
        let geom = Geometry {
            rows: 4,
            height: 5,
            cols: 20,
            ..Geometry::default()
        };
        let buf = Buffer::new(Storage::Pieces(Vec::new()), false);
        let mut v = TextView::new(buf, Start::default(), geom);
        let mut ix = Indexer::new();
        let mut read = |v: &mut TextView, s: &str| {
            let indexed = ix.feed(s.as_bytes());
            let chunk = Some(Arc::from(s.as_bytes()));
            v.apply(Progress::Data { chunk, indexed });
        };
        let filler = format!("{}\n", "a".repeat(63)).repeat(COUNT_BYTES as usize / 64);
        read(&mut v, "x\n");
        for _ in 0..3 {
            read(&mut v, &filler);
        }
        v.appended();
        assert_eq!(v.search(Some(plain("x")), false, None), Outcome::Found);
        let counted = |v: &TextView| v.count.as_ref().unwrap().scanned;
        let first = counted(&v);
        assert!(v.counting());
        for _ in 0..3 {
            read(&mut v, &filler);
        }
        assert_eq!(counted(&v), first, "chunks");
        v.appended();
        assert!(counted(&v) > first, "the burst");
        assert!(v.counting(), "one go, not one for each chunk");
    }

    /// A search that found nothing finds nothing made again, from
    /// anywhere, nor does a pattern that holds its own; one that found
    /// a match finds it again from the same place alone.
    #[test]
    fn last_search_is_known() {
        let mut v = view("abc\nabd\n");
        assert_eq!(v.search(Some(plain("x")), false, None), Outcome::NotFound);
        v.cur = at(1, 2);
        assert_eq!(v.known(true, true), Some(None), "from anywhere");
        v.matcher = plain("axe");
        assert_eq!(v.known(false, false), Some(None), "holds the pattern");
        v.matcher = plain("ab");
        assert_eq!(v.known(false, false), None, "another pattern");

        v.cur = at(0, 0);
        assert_eq!(v.search(Some(plain("bd")), false, None), Outcome::Found);
        let found = search::Found {
            pos: at(1, 1),
            wrapped: false,
        };
        assert_eq!(v.cur, found.pos);
        assert_eq!(v.known(false, false), None, "from the match");
        v.cur = at(0, 0);
        assert_eq!(v.known(false, false), Some(Some(found)));
        assert_eq!(v.known(false, true), None, "skipping");
        assert_eq!(v.known(true, false), None, "backward");
        v.matcher = plain("abd");
        assert_eq!(v.known(false, false), None, "a match may not hold it");

        v.matcher = plain("bd");
        v.change_text(|_| {});
        assert_eq!(v.known(false, false), None, "another text");
    }
}
