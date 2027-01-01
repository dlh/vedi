//! The rows of the text as the screen shows them: a line's segments
//! and, with several inputs, the row naming each, or the cursor's
//! input's rows alone when each has the screen to itself.

use std::collections::HashMap;
use std::rc::Rc;

use crate::app::text_view::{Separators, TextView};
use crate::text::buffer::Pos;
use crate::view::layout::{Laid, Layout, Mode, Segment};

/// Whether a top stops at the last screenful.
#[derive(Copy, Clone)]
pub(super) enum Clamp {
    Always,
    /// Unless `scroll_past_end`: a top the user scrolled to.
    UnlessPastEnd,
}

/// How many lines are kept laid out before starting over.
const LAID_LINES: usize = 1024;
/// How many cells are kept laid out before starting over, eight bytes
/// each: long lines can take megabytes apiece. The line just laid out
/// always stays.
const LAID_CELLS: usize = 1 << 21;

/// A row start: a line's separator row, which orders before the
/// line's own rows, the start of one of its segments, or the end row,
/// at the column past the last line's newline.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Row {
    pub line: usize,
    /// `None` for the row naming the line's input.
    pub col: Option<usize>,
}

impl Row {
    pub fn sep(line: usize) -> Row {
        Row { line, col: None }
    }

    pub fn text(p: Pos) -> Row {
        Row {
            line: p.line,
            col: Some(p.col),
        }
    }

    /// The text position; a separator row's is its line's start.
    pub fn pos(self) -> Pos {
        Pos {
            line: self.line,
            col: self.col.unwrap_or(0),
        }
    }
}

/// The cursor's glyph on a screen row.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct CursorCell {
    /// Cells from the row's left edge; negative, scrolled off to the
    /// left.
    pub x: isize,
    pub width: usize,
    /// On screen and clear of the < and > marking text off either
    /// side: they take a cell only where there is text beyond them, and
    /// hide a cursor under them. With no > a glyph cut off at the right
    /// edge shows the cursor on its first cell, as does one wider than
    /// the room between the markers.
    pub shown: bool,
}

/// What a screen row shows.
pub enum Shown {
    Text(TextRow),
    /// The row naming line `.0`'s input.
    Separator(usize),
    /// The end row, and the cursor's glyph when it rests there.
    End(Option<CursorCell>),
    /// The row under the pinned lines.
    Rule,
}

/// A row of a line's text: one segment of its layout.
pub struct TextRow {
    pub line: usize,
    pub ln: Rc<Laid>,
    /// The segment's index in `ln`.
    pub seg: usize,
    /// The line's cell at the row's left edge: the segment's first,
    /// plus the horizontal scroll.
    pub x0: usize,
    /// The pinned columns held in place.
    pub held: HeldCols,
    /// The cursor's glyph, when it starts on this row.
    pub cursor: Option<CursorCell>,
}

/// The pinned columns of an unwrapped row held in place, where the
/// text is scrolled so that they would not all show: at the left edge
/// once it is scrolled past their first, at the right while their last
/// is off that edge. A rule takes the column between them and the
/// text.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct HeldCols {
    /// The first held cell of the line, and how many; 0 for none held.
    pub from: usize,
    pub cols: usize,
    /// The screen column of the first.
    pub at: usize,
    /// The rule's screen column.
    pub rule: usize,
    /// The screen columns the scrolling text keeps, from the first up
    /// to the second.
    pub text: (usize, usize),
}

impl HeldCols {
    pub fn on(&self) -> bool {
        self.cols > 0
    }

    /// Whether the text beside held columns has room for edge markers:
    /// under three columns they would leave the cursor none.
    pub fn marks(&self) -> bool {
        !self.on() || self.text.1 - self.text.0 > 2
    }

    /// Whether the line's cell `x` is one held.
    pub fn holds(&self, x: usize) -> bool {
        (self.from..self.from + self.cols).contains(&x)
    }

    /// The line's cell under screen column `s`, the text scrolled
    /// `xoff`.
    pub fn cell(&self, s: usize, xoff: usize) -> usize {
        match (self.at..self.at + self.cols).contains(&s) {
            true => self.from + s - self.at,
            false => s + xoff,
        }
    }
}

impl TextRow {
    pub fn segment(&self) -> Segment {
        self.ln.segments()[self.seg]
    }
}

/// The rows shown, top down. Stepped rather than iterated, so a row is
/// drawn as it is reached: the buffer keeps one block decoded, and a
/// second pass over rows spanning two blocks decodes both again.
pub struct ShownRows {
    /// The pinned lines' next row, and their rows left.
    pinned: Option<Row>,
    pinned_left: usize,
    rule: bool,
    next: Option<Row>,
    left: usize,
}

impl ShownRows {
    /// The next row of `v`, the view the walk began on; `None` past the
    /// last row the screen has or the text does.
    pub fn next(&mut self, v: &mut TextView) -> Option<Shown> {
        if self.pinned_left > 0 {
            self.pinned_left -= 1;
            let p = self.pinned.take()?;
            let (shown, next) = v.shown_at(p);
            self.pinned = next;
            return Some(shown);
        }
        if self.rule {
            self.rule = false;
            return Some(Shown::Rule);
        }
        let p = self
            .next
            .take()
            .filter(|p| self.left > 0 && p.line < v.buf.len())?;
        self.left -= 1;
        let (shown, next) = v.shown_at(p);
        self.next = next;
        Some(shown)
    }
}

impl TextView {
    /// What row `p` shows, and the row after it, if any.
    fn shown_at(&mut self, p: Row) -> (Shown, Option<Row>) {
        let Some(col) = p.col else {
            return (Shown::Separator(p.line), Some(self.next_row(p)));
        };
        // Laid out once for the row and the step past it.
        let ln = self.line_layout(p.line);
        let next = self.row_after(p, col, &ln);
        let next = Some(next).filter(|&n| n != p);
        if self.last_newline(p.line) && col >= ln.cells().len() {
            return (Shown::End(self.cursor_on(p)), next);
        }
        let seg = ln.segment_at(col);
        let x0 = ln.cells()[ln.segments()[seg].start] + self.xoff;
        let row = TextRow {
            line: p.line,
            ln,
            seg,
            x0,
            held: self.held(),
            cursor: self.cursor_on(p),
        };
        (Shown::Text(row), next)
    }
}

/// Where the view is: a line, or the end row past it.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct At {
    pub line: usize,
    /// The end row: one past `line`, and no line.
    pub past: bool,
}

/// Lines laid out for one `Layout`, by index.
pub(super) struct LaidCache {
    layout: Layout,
    lines: HashMap<usize, Rc<Laid>>,
    /// The cells `lines` holds.
    cells: usize,
    /// The cursor's line with its newline row, and the layout it was
    /// made from, so the row is not laid again while nothing changed.
    /// Its layout is kept apart from the lines': a resize that drops
    /// the edge markers' column can leave the lines' unchanged.
    newline: Option<(usize, Rc<Laid>, Layout, Rc<Laid>)>,
}

impl LaidCache {
    pub fn new(layout: Layout) -> LaidCache {
        LaidCache {
            layout,
            lines: HashMap::new(),
            cells: 0,
            newline: None,
        }
    }

    /// Forgets every layout: the text changed under them.
    pub fn clear(&mut self) {
        self.lines.clear();
        self.cells = 0;
        self.newline = None;
    }

    fn newline_row(&mut self, i: usize, src: Rc<Laid>, l: Layout) -> Rc<Laid> {
        if let Some((line, s, nl, d)) = &self.newline
            && *line == i
            && Rc::ptr_eq(s, &src)
            && *nl == l
        {
            return Rc::clone(d);
        }
        let d = Rc::new(l.newline_row((*src).clone()));
        self.newline = Some((i, src, l, Rc::clone(&d)));
        d
    }
}

impl TextView {
    /// How far into the text `p` is, in lines: its line, and the share
    /// of the line's chars before it.
    pub fn lines_to(&mut self, p: Pos) -> f64 {
        if p.col == 0 {
            return p.line as f64;
        }
        let n = self.line_len(p.line).max(1);
        p.line as f64 + p.col.min(n) as f64 / n as f64
    }

    pub fn line_len(&mut self, i: usize) -> usize {
        self.buf.line(i).text.len()
    }

    /// Line `i` laid out for the current width and mode. Layouts are
    /// kept until the width or mode changes, or `LAID_LINES` of them
    /// or `LAID_CELLS` of their cells are held. A kept layout is used only while it fits the text: a
    /// line past the end may appear later, and a file may shrink. The
    /// cursor's line gets a row for its newline while the cursor is on
    /// it, drawn, and the line's last row is full. With wrap markers the
    /// newline has the marker's column, unless a tab wider than the
    /// screen fills that too.
    pub(super) fn line_layout(&mut self, i: usize) -> Rc<Laid> {
        let l = self.geom.layout();
        if self.laid.layout != l || self.laid.lines.len() >= LAID_LINES {
            self.laid = LaidCache::new(l);
        }
        let line = self.buf.line(i);
        let n = line.text.len();
        let ln = match self.laid.lines.get(&i) {
            Some(ln) if ln.cells().len() == n + 1 => Rc::clone(ln),
            _ => {
                // Checked here, not on a hit: a line over the limit
                // alone would be laid out again each time it is asked for.
                // A layout the text outgrew goes first, not counted.
                if let Some(old) = self.laid.lines.remove(&i) {
                    self.laid.cells -= old.cells().len();
                }
                if self.laid.cells + n + 1 > LAID_CELLS {
                    self.laid = LaidCache::new(l);
                }
                let ln = Rc::new(l.line(&line.text));
                self.laid.lines.insert(i, Rc::clone(&ln));
                self.laid.cells += n + 1;
                ln
            }
        };
        drop(line);
        if i != self.cur.line || self.cur.col != n || self.hidden {
            return ln;
        }
        let mut l = l;
        if self.geom.wrap_marks() {
            l.width = self.geom.wrap_cols();
        }
        self.laid.newline_row(i, ln, l)
    }

    /// Whether line `i` ends in the last newline of the lines shown
    /// with it, after which comes the end row: an empty row where the
    /// cursor rests past the text, as it rests on the next line's
    /// start past any other newline. The row is no line: the count
    /// stays what wc says.
    pub(super) fn last_newline(&self, i: usize) -> bool {
        let end = self.span_of(i).end;
        // An input is given a newline before the next begins.
        i + 1 == end && (end < self.buf.len() || self.buf.trailing_newline())
    }

    /// The last cursor column on line `i`: its newline, or the end row
    /// past it, one more.
    pub(super) fn end_col(&mut self, i: usize) -> usize {
        self.line_len(i) + usize::from(self.last_newline(i))
    }

    /// Whether `p` is the end row.
    pub(super) fn is_end_row(&mut self, p: Row) -> bool {
        p.col
            .is_some_and(|c| self.last_newline(p.line) && c > self.line_len(p.line))
    }

    /// Whether the cursor is on the end row.
    pub(super) fn at_end_row(&mut self) -> bool {
        self.is_end_row(Row::text(self.cur))
    }

    /// The line the view is at: the cursor's, or the top row's while
    /// the cursor is scrolled off screen, so it says where the view is.
    pub fn at(&mut self) -> At {
        if self.cursor_visible() {
            return At {
                line: self.cur.line,
                past: self.at_end_row(),
            };
        }
        let top = self.top();
        At {
            line: top.line,
            past: self.is_end_row(top),
        }
    }

    /// The end of the lines shown, past the last newline if there is
    /// one.
    pub(super) fn end_pos(&mut self) -> Pos {
        self.end_of(self.cur.line)
    }

    /// `end_pos`, were the cursor on `line`.
    pub(super) fn end_of(&mut self, line: usize) -> Pos {
        let lines = self.span_of(line);
        if lines.is_empty() {
            return Pos::default();
        }
        Pos {
            line: lines.end - 1,
            col: self.end_col(lines.end - 1),
        }
    }

    /// The end of the whole text: where new lines come in.
    pub(super) fn text_end(&mut self) -> Pos {
        self.end_of(self.buf.len().saturating_sub(1))
    }

    /// Whether line `i` has a row above it naming its input: the first
    /// line of an input, as `separators` has it.
    /// An input with no lines starts where the next does and gets none.
    pub(super) fn sep_at(&self, i: usize) -> bool {
        match self.geom.separators {
            Separators::Off => false,
            _ if self.geom.separate => false,
            Separators::Each => self.buf.starts_part(i),
            Separators::Between => i > 0 && self.buf.starts_part(i),
        }
    }

    /// Row `p` with its line's separator in its place when `p` is the
    /// line's first row and the line has one: the row that names an
    /// input comes into view with its first line.
    pub(super) fn with_sep(&self, p: Pos) -> Row {
        if p.col == 0 && self.sep_at(p.line) {
            return Row::sep(p.line);
        }
        Row::text(p)
    }

    /// The cursor's row and cell x on its line `ln`, at the glyph that
    /// shows it: a char inside a cluster has no cell of its own.
    pub(super) fn cursor_pos(&self, ln: &Laid) -> (usize, usize) {
        let (g, _) = ln.glyph(self.cur.col);
        ln.pos(g)
    }

    /// The cursor's glyph as cells of its line: its x, its width and
    /// the line's, for a nowrap view. The glyph is the whole of a
    /// cluster, not its first cell.
    pub(super) fn cursor_span(&mut self) -> (usize, usize, usize) {
        let ln = self.line_layout(self.cur.line);
        let xs = ln.cells();
        if self.cur.col >= xs.len() {
            return (0, 1, xs[xs.len() - 1]);
        }
        let (g, _) = ln.glyph(self.cur.col);
        let (_, x) = ln.pos(g);
        let w = if g + 1 < xs.len() {
            (xs[g + 1] - xs[g]).max(1)
        } else {
            1
        };
        (x, w, xs[xs.len() - 1])
    }

    /// The cursor's glyph on row `p`, when it starts there: where the
    /// frame draws it, and whether. The cursor on any char of a cluster
    /// shows on the cluster, which has no smaller part to show it on.
    /// On the end row it is the first cell. Past the end of a line that
    /// shrank under it, until a motion clamps it, the cursor is nowhere.
    pub(super) fn cursor_on(&mut self, p: Row) -> Option<CursorCell> {
        let col = p.col?;
        if p.line != self.cur.line {
            return None;
        }
        let ln = self.line_layout(p.line);
        let xs = ln.cells();
        let n = xs.len() - 1;
        if self.cur.col > n {
            if col <= n || !self.last_newline(p.line) {
                return None;
            }
            let held = self.held();
            let x = match held.holds(0) {
                true => held.at as isize,
                false => -(self.xoff as isize),
            };
            let shown = x >= 0 && self.geom.cols > 0;
            return Some(CursorCell { x, width: 1, shown });
        }
        if col > n {
            return None;
        }
        let (ci, _) = ln.glyph(self.cur.col);
        let segi = ln.segment_at(col);
        if ln.segment_at(ci) != segi {
            return None;
        }
        let held = self.held();
        // A glyph in the held columns is among them; one scrolled
        // under them or their rule is hidden.
        let pinned = held.holds(xs[ci]);
        let x = match pinned {
            true => (held.at + xs[ci] - held.from) as isize,
            false => xs[ci] as isize - (xs[ln.segments()[segi].start] + self.xoff) as isize,
        };
        // The newline, after the last char, is one cell.
        let width = if ci < n {
            (xs[ci + 1] - xs[ci]).max(1)
        } else {
            1
        };
        let (under, cols) = (held.text.0 as isize, held.text.1);
        let mut shown = pinned || (x >= under && x < cols as isize);
        if self.geom.edge_markers && held.marks() && self.geom.mode == Mode::NoWrap {
            let line_width = xs[n];
            let left = self.xoff > 0 && line_width > 0;
            if left && !pinned {
                shown = shown && x != under;
            }
            if !pinned && line_width > self.xoff + cols {
                // A glyph wider than the room between the markers has no
                // place clear of them.
                let room = (cols - held.text.0).saturating_sub(1 + usize::from(left));
                let end = if width > room {
                    x + 1
                } else {
                    x + width as isize
                };
                shown = shown && end < cols as isize;
            }
        }
        Some(CursorCell { x, width, shown })
    }

    /// A walk down the rows shown, from `top`.
    pub fn shown_rows(&mut self) -> ShownRows {
        let pins = self.shown_pins();
        let top = self.top();
        let n = pins.map_or(0, |h| h.rows);
        let taken = pins.map_or(0, |h| h.screen_rows(top));
        ShownRows {
            pinned: pins.map(|h| h.first),
            pinned_left: n,
            rule: taken > n,
            next: Some(top),
            left: self.geom.rows - taken,
        }
    }

    /// The row `y` rows down the screen: among the pinned rows, the
    /// rule as the last of them, or `y` less theirs down from the top.
    pub(super) fn screen_row_at(&mut self, y: usize) -> Row {
        let top = self.top();
        let (mut p, y) = match self.shown_pins() {
            Some(h) if y < h.screen_rows(top) => (h.first, y.min(h.rows - 1)),
            Some(h) => (top, y - h.screen_rows(top)),
            None => (top, y),
        };
        for _ in 0..y {
            p = self.next_row(p);
        }
        p
    }

    /// Makes row `p` the top one, stopping at the last screenful as
    /// `how` says: each row missing below the text is one more above it.
    pub(super) fn place_top(&mut self, p: Row, how: Clamp) {
        let top = self.below_pins(p);
        self.top = self.settle(top, how);
    }

    /// Top `t`, stopped at the last screenful as `how` says.
    pub(super) fn settle(&mut self, t: Row, how: Clamp) -> Row {
        match how {
            Clamp::UnlessPastEnd if self.geom.scroll_past_end => t,
            Clamp::Always | Clamp::UnlessPastEnd => self.clamp_top(t),
        }
    }

    /// Clamps `p` to the buffer and moves it back to the start of its
    /// segment, so it can serve as a row start.
    pub(super) fn snap(&mut self, p: Row) -> Row {
        let n = self.buf.len();
        let lines = self.span();
        // A row of another input than the cursor's: the view starts
        // over from this one's first.
        if self.geom.separate && !lines.contains(&p.line) && n > 0 {
            return Row::text(Pos {
                line: lines.start,
                col: 0,
            });
        }
        let line = p.line.min(n.saturating_sub(1));
        // A separator row stays one; the first row of an empty buffer
        // waits there for the lines, whose first may have a separator.
        if p.col.is_none() && (n == 0 || self.sep_at(line)) {
            return Row::sep(line);
        }
        if n == 0 {
            return Row::text(Pos::default());
        }
        let ln = self.line_layout(line);
        let n = ln.cells().len() - 1;
        if p.col.is_some_and(|c| c > n) && self.last_newline(line) {
            return Row {
                line,
                col: Some(n + 1),
            };
        }
        let col = ln.segments()[ln.segment_at(p.col.unwrap_or(0))].start;
        Row {
            line,
            col: Some(col),
        }
    }

    /// The line `n` rows from line `i`'s first (negative is up), a
    /// separator row counting as its line's; another line than `i`
    /// when there is one that way, however many rows `i` has.
    pub fn line_rows_from(&mut self, i: usize, n: isize) -> usize {
        let mut p = Row::text(Pos { line: i, col: 0 });
        for _ in 0..n.unsigned_abs() {
            p = if n > 0 {
                self.next_row(p)
            } else {
                self.prev_row(p)
            };
        }
        if p.line != i || n == 0 {
            p.line
        } else if n > 0 {
            (i + 1).min(self.span_of(i).end.saturating_sub(1))
        } else {
            i.saturating_sub(1).max(self.span_of(i).start)
        }
    }

    /// The row start after `p`, or `p` at the end: the next line's
    /// separator, when it has one, comes before the line.
    pub(super) fn next_row(&mut self, p: Row) -> Row {
        let Some(col) = p.col else {
            return Row::text(Pos {
                line: p.line,
                col: 0,
            });
        };
        let ln = self.line_layout(p.line);
        self.row_after(p, col, &ln)
    }

    /// The row start after `p`, at `col` of its line laid out as `ln`.
    fn row_after(&self, p: Row, col: usize, ln: &Laid) -> Row {
        let n = ln.cells().len() - 1;
        if col > n {
            return p;
        }
        let i = ln.segment_at(col);
        if i + 1 < ln.rows() {
            return Row {
                line: p.line,
                col: Some(ln.segments()[i + 1].start),
            };
        }
        if p.line + 1 < self.span_of(p.line).end {
            if self.sep_at(p.line + 1) {
                return Row::sep(p.line + 1);
            }
            return Row::text(Pos {
                line: p.line + 1,
                col: 0,
            });
        }
        if self.last_newline(p.line) {
            return Row {
                line: p.line,
                col: Some(n + 1),
            };
        }
        p
    }

    /// The row start before `p`, or `p` at the beginning: a line's
    /// first row steps back to its separator, when it has one.
    pub(super) fn prev_row(&mut self, p: Row) -> Row {
        if let Some(col) = p.col {
            let ln = self.line_layout(p.line);
            let segs = ln.segments();
            if col >= ln.cells().len() {
                return Row {
                    line: p.line,
                    col: Some(segs[segs.len() - 1].start),
                };
            }
            let i = ln.segment_at(col);
            if i > 0 {
                return Row {
                    line: p.line,
                    col: Some(ln.segments()[i - 1].start),
                };
            }
            if self.sep_at(p.line) {
                return Row::sep(p.line);
            }
        }
        if p.line > self.span_of(p.line).start {
            let prev = self.line_layout(p.line - 1);
            let segs = prev.segments();
            return Row {
                line: p.line - 1,
                col: Some(segs[segs.len() - 1].start),
            };
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::text_view::{Geometry, Start, TextView};
    use crate::text::buffer::tests::memory;

    // Long lines are kept laid out by their cells, not their count; one
    // over the limit alone stays, and is not laid out again.
    #[test]
    fn laid_lines_are_kept_by_their_cells() {
        let long = "x".repeat(LAID_CELLS / 4);
        let huge = "y".repeat(LAID_CELLS + 1);
        let input = format!("{long}\n{long}\n{long}\n{long}\n{long}\n{huge}\nz\n");
        let geom = Geometry {
            rows: 4,
            height: 5,
            cols: 20,
            ..Geometry::default()
        };
        let mut v = TextView::new(memory(input.as_bytes()), Start::default(), geom);
        for i in 0..3 {
            v.line_layout(i);
        }
        assert_eq!(v.laid.lines.len(), 3);
        // Each has a cell past its chars, so a fourth starts over.
        v.line_layout(3);
        assert_eq!(v.laid.lines.len(), 1);
        v.line_layout(4);
        assert_eq!((v.laid.lines.len(), v.laid.cells), (2, LAID_CELLS / 2 + 2));
        let first = v.line_layout(5);
        assert_eq!((v.laid.lines.len(), v.laid.cells), (1, LAID_CELLS + 2));
        assert!(Rc::ptr_eq(&first, &v.line_layout(5)));
        v.line_layout(6);
        assert_eq!((v.laid.lines.len(), v.laid.cells), (1, 2));
    }
}
