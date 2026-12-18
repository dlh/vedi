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

/// The pattern's matches, counted when a search lands.
#[derive(Clone, Debug)]
pub(super) struct Count {
    /// Matches up to the cursor: the one landed on, from 1.
    at: usize,
    of: usize,
    /// The lines holding one, ascending; shared with the `Origin`s
    /// holding the count.
    lines: Rc<Vec<usize>>,
    /// Lines counted; those after join as they come.
    scanned: usize,
    /// Where the search landed: n and N step `at` while the cursor is
    /// still there.
    landed: Option<Pos>,
}

impl TextView {
    pub fn matcher(&self) -> &Matcher {
        &self.matcher
    }

    pub fn highlight(&self) -> bool {
        self.highlight
    }

    /// The match the cursor landed on, from 1, and how many there are,
    /// while the highlight is on.
    pub fn count(&self) -> Option<(usize, usize)> {
        self.count
            .as_ref()
            .filter(|_| self.highlight)
            .map(|c| (c.at, c.of))
    }

    /// The lines holding a match, ascending, while the highlight is on.
    pub fn match_lines(&self) -> Option<&[usize]> {
        self.count
            .as_ref()
            .filter(|_| self.highlight)
            .map(|c| c.lines.as_slice())
    }

    pub fn backward(&self) -> bool {
        self.backward
    }

    /// Counts the matches, the cursor's place among them; on a match,
    /// n and N step from here.
    pub fn recount(&mut self) {
        let cur = self.cur;
        let mut lines = Vec::new();
        let (at, of) = search::position(&self.buf, &self.matcher, cur, &mut lines);
        self.buf.text(cur.line, &mut self.scratch);
        let on_match = self.matcher.find(&self.scratch, cur.col) == Some(cur.col);
        self.count = Some(Count {
            at,
            of,
            lines: Rc::new(lines),
            scanned: self.buf.len(),
            landed: on_match.then_some(cur),
        });
    }

    /// Counts the lines read since the count was made.
    pub(super) fn extend_count(&mut self) {
        let n = self.buf.len();
        if let Some(c) = &mut self.count
            && c.scanned < n
        {
            let lines = Rc::make_mut(&mut c.lines);
            c.of += search::count(&self.buf, &self.matcher, c.scanned..n, lines);
            c.scanned = n;
        }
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
            self.extend_count();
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
        self.back_to(o);
        self.search(Some(m), backward)
    }

    /// Searches for `pattern`, or for the last one again, from the
    /// cursor, `backward` or not; n and N then follow that direction.
    pub fn search(&mut self, pattern: Option<Matcher>, backward: bool) -> Outcome {
        self.backward = backward;
        match pattern {
            Some(m) => {
                self.matcher = m;
                self.count = None;
                self.find(backward, false)
            }
            None => self.find(backward, true),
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
        self.find(self.backward, true)
    }

    pub fn find_prev(&mut self) -> Outcome {
        self.find(!self.backward, true)
    }

    /// Goes to the next match before or after the cursor. A match at
    /// the cursor counts going forward unless `skip`; backward always
    /// skips. A match off the screen comes in on the top row. A search
    /// that finds nothing still turns the highlight on, with nothing
    /// to draw, so the status line counts it as 0/0.
    fn find(&mut self, backward: bool, skip: bool) -> Outcome {
        if self.matcher.is_empty() {
            return Outcome::NoPattern;
        }
        let found = if backward {
            search::prev(&self.buf, &self.matcher, self.cur)
        } else {
            search::next(&self.buf, &self.matcher, self.cur, skip)
        };
        self.reach(found, backward)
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
        )
    }

    /// Goes to `found`, the match a search found, if it found one.
    fn reach(&mut self, found: Option<search::Found>, backward: bool) -> Outcome {
        let from = self.cur;
        self.highlight = true;
        let Some(f) = found else {
            self.count = Some(Count {
                at: 0,
                of: 0,
                lines: Rc::default(),
                scanned: self.buf.len(),
                landed: None,
            });
            return Outcome::NotFound;
        };
        let was = self.here();
        self.cur = f.pos;
        self.drop();
        // Stepping from the match landed on spares a pass over the text.
        match &mut self.count {
            Some(c) if c.landed == Some(from) && c.of > 0 && f.pos != from => {
                c.at = if backward {
                    if c.at <= 1 { c.of } else { c.at - 1 }
                } else {
                    c.at % c.of + 1
                };
                c.landed = Some(f.pos);
            }
            Some(c) if c.landed == Some(from) && f.pos == from => {}
            _ => self.recount(),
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
