//! The text, where the cursor and the selection are in it, and the view
//! of it: which rows and columns the screen shows. Only a motion brings
//! a view scrolled off the cursor back; new text, a reload, a resize or
//! a new layout keeps the view where it is and only clamps, unless the
//! cursor was on screen before.

mod matches;
mod motion;
mod rows;
mod search;
mod selection;

use std::collections::BTreeMap;
use std::ops::Range;

use crate::app::{StartLine, StartScreen};
use crate::input::setting::{JumpRow, Side};
use crate::text::buffer::{Buffer, Pos, Progress};
use crate::text::jobs::{Slot, Step};
use crate::text::search::{Matcher, Stopped};
use crate::view::charset::{self, Charset};
use crate::view::layout::{Layout, Mode, TabStops, WrapStyle};
use crate::view::screen::Region;
pub use motion::Motion;
pub(crate) use motion::is_word;
pub use rows::{At, HeldCols, Row, Shown, TextRow};
use rows::{Clamp, LaidCache};
#[cfg(test)]
pub(crate) use search::COUNT_BYTES;
use search::{Count, Seeking, Sought};
pub use search::{Origin, Outcome};
pub use selection::{Block, Selection};

/// Which inputs have a row above them that names them.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum Separators {
    #[default]
    Off,
    Each,
    /// All but the first: a built-in config under the line that selects it.
    Between,
}

/// The screen the view is laid out for.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub struct Geometry {
    /// The rows the text has.
    pub rows: usize,
    /// The screen's rows.
    pub height: usize,
    /// The screen's columns.
    pub width: usize,
    /// The columns the text has: the screen's, less the line numbers'.
    pub cols: usize,
    /// The line numbers' cells, a blank between them and the text
    /// included: zero for none. And the edge they are at.
    pub gutter: usize,
    pub side: Side,
    pub mode: Mode,
    /// Cells wrap mode has on a wider screen; zero is the screen's.
    pub wrap_width: usize,
    /// Cells per tab stop; zero is the default.
    pub tab: usize,
    pub tab_stops: TabStops,
    pub wrap_style: WrapStyle,
    pub charset: Charset,
    pub separators: Separators,
    /// Each input has the screen to itself: the view shows the
    /// cursor's, and ends where it does.
    pub separate: bool,
    /// Text off the sides is marked with < and >, a wrapped row with \.
    pub edge_markers: bool,
    /// A row below the text starts with a ~.
    pub end_markers: bool,
    /// A scroll down may take the last row up off the bottom.
    pub scroll_past_end: bool,
    /// Lines pinned to the top once the text scrolls past them, from
    /// line `pin_line`.
    pub pin_lines: usize,
    pub pin_line: usize,
    /// Columns held at the left while unwrapped text is scrolled
    /// sideways.
    pub pin_cols: usize,
    /// The first of them, as a cell of its line.
    pub pin_col: usize,
    pub jump_row: JumpRow,
}

impl Geometry {
    /// The columns a row may fill: `wrap_width` in wrap mode, when set
    /// and the screen is wider. Spelled, a char is cut by a row narrower
    /// than its spelling, so the width is at least the widest's.
    pub fn wrap_cols(&self) -> usize {
        if self.mode == Mode::Wrap && self.wrap_width > 0 {
            let mut width = self.wrap_width;
            if self.charset == Charset::Ascii {
                width = width.max(charset::SPELLED_MAX + usize::from(self.edge_markers));
            }
            self.cols.min(width)
        } else {
            self.cols
        }
    }

    /// The column of the bar marking where wrap_width ends, when the
    /// screen goes on past it.
    pub fn guide_col(&self) -> Option<usize> {
        Some(self.wrap_cols()).filter(|&c| c < self.cols)
    }

    /// The pinned columns an unwrapped row has room for: a column is
    /// left for their rule and one to scroll.
    pub fn pinned_cols(&self) -> usize {
        match self.mode {
            Mode::NoWrap => self.pin_cols.min(self.cols.saturating_sub(2)),
            Mode::Wrap => 0,
        }
    }

    /// Whether wrap mode marks rows that continue: the last column is
    /// then the marker's, and text wraps a column early. Under three
    /// columns there is no room.
    pub fn wrap_marks(&self) -> bool {
        self.edge_markers && self.mode == Mode::Wrap && self.wrap_cols() > 2
    }

    /// The columns text is drawn in: right of the line numbers on the
    /// left, and short of the wrap_width bar.
    pub fn text_area(&self) -> Region {
        let left = match self.side {
            Side::Left => self.gutter,
            Side::Right => 0,
        };
        Region::new(left, self.wrap_cols())
    }

    /// The screen column of the line numbers' first digit cell. On the
    /// right they follow the wrap_width bar, when there is one, rather
    /// than keep to the screen's edge.
    pub fn numbers_col(&self) -> Option<usize> {
        match self.side {
            _ if self.gutter == 0 => None,
            Side::Left => Some(0),
            Side::Right => Some(self.guide_col().map_or(self.cols, |g| g + 1) + 1),
        }
    }

    /// The geometry a terminal wraps in: at its edge, with every
    /// column the text's.
    pub fn terminal(&self) -> Geometry {
        Geometry {
            mode: Mode::Wrap,
            cols: self.width.max(self.cols),
            gutter: 0,
            wrap_width: 0,
            wrap_style: WrapStyle::Char,
            edge_markers: false,
            ..*self
        }
    }

    pub fn layout(&self) -> Layout {
        let cols = self.wrap_cols();
        let width = if self.wrap_marks() { cols - 1 } else { cols };
        Layout {
            width,
            mode: self.mode,
            tab: self.tab,
            stops: self.tab_stops,
            wrap_style: self.wrap_style,
            charset: self.charset,
        }
    }
}

/// Where the view starts, applied as the text comes in.
#[derive(Clone, Debug, Default)]
pub struct Start {
    pub line: Option<StartLine>,
    /// Keep the cursor on the last line until EOF (+G).
    pub follow: bool,
    /// Applied at EOF; no text is drawn until then.
    pub screen: Option<StartScreen>,
    /// Searched for in each line as it is read (+/).
    pub search: Option<Matcher>,
    /// The search is for the last match (+?), found once all is read.
    pub backward: bool,
    /// Lines searched for `search` so far.
    pub searched: usize,
    /// The search ran out of time before the lines read so far.
    pub stopped: bool,
    /// The regex search it was waiting on then.
    pub job: Slot,
}

/// Which leads: the cursor, the view brought to it; or the view, the
/// cursor dragged along within it, as help's is.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Lead {
    Cursor,
    View,
}

/// A press that may yet prove a long press, which leaves the cursor,
/// the selection and the scroll as it found them.
#[derive(Clone, Debug)]
struct Tentative {
    /// The char pressed, kept through a change as the cursor is.
    pos: Pos,
    /// Where it was in an input since emptied, for the text that comes
    /// back.
    held: Option<Held<Pos>>,
    /// What the press found, to put back.
    cur: Pos,
    anchor: Option<Pos>,
    selecting: bool,
    /// The selection is a block: the same cells of each of its lines.
    block: bool,
    block_cells: Option<(Pos, usize, usize)>,
    whole_unit: Option<(Pos, Pos)>,
    top: Row,
    xoff: usize,
    /// Put back already, before the text or the screen changed: the
    /// change carried the place as it carries any, and a press that
    /// proves short is made again.
    undone: bool,
}

pub struct TextView {
    buf: Buffer,
    lead: Lead,
    cur: Pos,
    /// The selection anchor; `None` when there is no selection.
    anchor: Option<Pos>,
    /// toggle_selection is on: motions extend the selection.
    selecting: bool,
    /// The selection is a block: the same cells of each of its lines.
    block: bool,
    /// A dragged block's cells, the anchor's side and the cursor's,
    /// while its anchor is where the drag left it: either may be past
    /// the end of a line, or inside a tab.
    block_cells: Option<(Pos, usize, usize)>,
    /// Where the cursor was when `block_cells` were set.
    block_at: Pos,
    /// The cell of its line the last press was on.
    press_cell: usize,
    /// The start and end of a word or line selected whole, until a motion
    /// extends it or the selection is cleared or replaced.
    whole_unit: Option<(Pos, Pos)>,
    /// The cursor is not drawn: button 1 is down, and the pointer marks
    /// the selection's end.
    hidden: bool,
    /// The first visible row.
    top: Row,
    /// Horizontal scroll in `NoWrap` mode.
    xoff: usize,
    geom: Geometry,
    start: Start,
    matcher: Matcher,
    /// The last search was backward, and so n goes up and N down.
    backward: bool,
    highlight: bool,
    count: Option<Count>,
    sought: Option<Sought>,
    seeking: Option<Seeking>,
    matches: matches::Matches,
    /// Times the text was changed under the view, as by a reload.
    edition: usize,
    /// Where the cursor and the top were in the cursor's input, since
    /// emptied; where the anchor was in its own.
    held: Option<Held<(Pos, Row)>>,
    held_anchor: Option<Held<Pos>>,
    /// The input the top was in, since emptied, and the line the top
    /// is on for it: the top is that input's again when its text comes
    /// back, unless the view has scrolled since.
    held_top: Option<(usize, usize)>,
    /// Where the last jump left from.
    jumped: Option<Jump>,
    /// The places marked, by letter.
    marks: BTreeMap<char, Jump>,
    laid: LaidCache,
    /// The pinned lines, laid out for what they were laid out for.
    pins_cache: Option<(PinsKey, Pins)>,
    /// A line's chars, decoded into it rather than allocated per call.
    scratch: Vec<char>,
    tentative: Option<Tentative>,
}

impl TextView {
    /// A view of `buf` as read so far, on the screen `geom` describes;
    /// `appended` places it on the text.
    pub fn new(buf: Buffer, start: Start, geom: Geometry) -> TextView {
        TextView {
            buf,
            lead: Lead::Cursor,
            cur: Pos::default(),
            anchor: None,
            selecting: false,
            block: false,
            block_cells: None,
            block_at: Pos::default(),
            press_cell: 0,
            whole_unit: None,
            hidden: false,
            // The first row: line 0's separator, if it has one.
            top: Row::sep(0),
            xoff: 0,
            geom,
            start,
            matcher: Matcher::default(),
            backward: false,
            highlight: false,
            count: None,
            sought: None,
            seeking: None,
            matches: matches::Matches::default(),
            edition: 0,
            held: None,
            held_anchor: None,
            held_top: None,
            jumped: None,
            marks: BTreeMap::new(),
            laid: LaidCache::new(geom.layout()),
            pins_cache: None,
            scratch: Vec::new(),
            tentative: None,
        }
    }

    /// A view `buf` leads: the keys and the wheel scroll it, no further
    /// than its ends, and it never wraps. The cursor is not drawn, and
    /// is dragged along as where a search starts.
    pub fn view_led(buf: Buffer) -> TextView {
        let mut v = TextView::new(buf, Start::default(), Geometry::default());
        v.lead = Lead::View;
        v
    }

    pub fn buf(&self) -> &Buffer {
        &self.buf
    }

    /// The lines the view shows and scrolls through: the cursor's
    /// input's when each has the screen to itself, else the text's.
    pub fn span(&self) -> Range<usize> {
        self.span_of(self.cur.line)
    }

    /// `span`, were the cursor on `line`.
    pub(super) fn span_of(&self, line: usize) -> Range<usize> {
        let n = self.buf.len();
        if !self.geom.separate || n == 0 {
            return 0..n;
        }
        self.buf.part(line.min(n - 1)).1
    }

    /// Whether the cursor is drawn: a view-led view's is not, nor a
    /// hidden one.
    pub fn cursor_shown(&self) -> bool {
        self.lead == Lead::Cursor && !self.hidden
    }

    /// Hides the cursor while button 1 is down: the pointer marks the
    /// selection's end, and the row a full line would open for a cursor
    /// on its newline would move the text under the pointer.
    pub fn hide_cursor(&mut self) {
        self.hidden = true;
    }

    pub fn show_cursor(&mut self) {
        self.hidden = false;
    }

    pub fn cursor(&self) -> Pos {
        self.cur
    }

    pub fn set_cursor(&mut self, p: Pos) {
        self.cur = p;
    }

    /// A first press on the char at `pos`: the cursor goes there, the
    /// selection goes, and the view scrolls to it, all until the press
    /// proves long. `commit_press` or `revoke_press` ends it.
    pub fn press(&mut self, pos: Pos) {
        self.commit_press();
        self.tentative = Some(Tentative {
            pos,
            held: None,
            cur: self.cur,
            anchor: self.anchor,
            selecting: self.selecting,
            block: self.block,
            block_cells: self.block_cells,
            whole_unit: self.whole_unit,
            top: self.top,
            xoff: self.xoff,
            undone: false,
        });
        self.cur = pos;
        self.deselect();
        self.scroll_to_cursor();
    }

    /// The press stands: it was short, or became a drag, or a key or
    /// the wheel came under it. One put back is made again.
    pub fn commit_press(&mut self) {
        let Some(t) = self.tentative.take().filter(|t| t.undone) else {
            return;
        };
        self.cur = t.pos;
        self.deselect();
        self.scroll_to_cursor();
    }

    /// The press was a long one: all is as it found it.
    pub fn revoke_press(&mut self) {
        self.undo_press();
        self.tentative = None;
    }

    /// Puts back what a press that may prove long found, before the
    /// text or the screen changes under it.
    fn undo_press(&mut self) {
        let Some(t) = self.tentative.as_mut().filter(|t| !t.undone) else {
            return;
        };
        t.undone = true;
        (self.cur, self.anchor) = (t.cur, t.anchor);
        (self.selecting, self.whole_unit) = (t.selecting, t.whole_unit);
        (self.block, self.block_cells) = (t.block, t.block_cells);
        (self.top, self.xoff) = (t.top, t.xoff);
    }

    pub fn xoff(&self) -> usize {
        self.xoff
    }

    /// The pinned columns held in place, the text scrolled as it is.
    pub(super) fn held(&self) -> HeldCols {
        self.held_at(self.xoff)
    }

    /// `held`, were the text scrolled `xoff`.
    fn held_at(&self, xoff: usize) -> HeldCols {
        let (from, cols, w) = (self.geom.pin_col, self.geom.pinned_cols(), self.geom.cols);
        let held = |at, rule, text| HeldCols {
            from,
            cols,
            at,
            rule,
            text,
        };
        if cols > 0 && xoff > from {
            held(0, cols, (cols + 1, w))
        } else if cols > 0 && from + cols > xoff + w {
            held(w - cols, w - cols - 1, (0, w - cols - 1))
        } else {
            HeldCols {
                cols: 0,
                ..held(0, 0, (0, w))
            }
        }
    }

    pub fn geometry(&self) -> Geometry {
        self.geom
    }

    /// The rows the text has.
    pub fn rows(&self) -> usize {
        self.geom.rows
    }

    /// The screen's rows, less the pinned lines' while they are on
    /// it: they stay, or come to the top, as the rest pages.
    pub(super) fn page_rows(&mut self, paging: Paging) -> usize {
        let top = self.top();
        let pinned = match self.pins() {
            Some(h) if self.reaches(h.start) => {
                // The view pages from the row after the last shown, but
                // the cursor by rows: the rule still to come takes one.
                let n = h.screen_rows(top);
                n + usize::from(paging == Paging::Cursor && n == h.rows)
            }
            _ => 0,
        };
        self.geom.rows.saturating_sub(pinned).max(1)
    }

    /// Scrolls as `scroll` does on a screen of the `seen` rows a sheet
    /// over the bottom leaves in sight: down until the last row shows
    /// there, by what `by` makes of a page of them, and by no more
    /// than that page, so no row passes unseen. It stops a row short
    /// of where the pinned lines and their rule fill those rows.
    pub(super) fn scroll_seen(&mut self, seen: usize, by: impl FnOnce(isize) -> isize) {
        if seen == 0 {
            return;
        }
        let rows = self.geom.rows;
        self.geom.rows = seen.min(rows);
        let page = self.page_rows(Paging::View) as isize;
        let n = by(page).clamp(-page, page);
        for _ in 0..n.unsigned_abs() {
            let was = self.top();
            self.scroll(n.signum());
            // The pinned lines are drawn as the whole screen has them.
            self.geom.rows = rows;
            let filled = self.shown_pins().is_some_and(|h| seen < h.rows + 2);
            self.geom.rows = seen.min(rows);
            if filled {
                self.top = was;
                break;
            }
        }
        self.geom.rows = rows;
    }

    pub(super) fn half_page_rows(&mut self, paging: Paging) -> usize {
        (self.page_rows(paging) / 2).max(1)
    }

    /// Whether row `p` is at or above the screen's last row.
    fn reaches(&mut self, p: Row) -> bool {
        let mut q = self.top();
        for _ in 1..self.geom.rows {
            if q >= p {
                break;
            }
            q = self.next_row(q);
        }
        q >= p
    }

    /// The rows below the pinned lines.
    fn body_rows(&mut self) -> usize {
        let top = self.top();
        self.geom.rows - self.shown_pins().map_or(0, |h| h.screen_rows(top))
    }

    /// The pinned lines, once a line follows them.
    fn pins(&mut self) -> Option<Pins> {
        let span = self.span();
        let (a, k) = (self.geom.pin_line, self.geom.pin_lines);
        // Another input's lines are not pinned over this one's.
        let here = a >= span.start && a + k < span.end;
        if k == 0 || !here || self.geom.rows < 3 || self.lead == Lead::View {
            return None;
        }
        // The cursor at the end of a pinned line gives it a newline row.
        let key = PinsKey {
            geom: self.geom,
            edition: self.edition,
            lines: span,
            cur: Some(self.cur).filter(|c| (a..a + k).contains(&c.line) && !self.hidden),
        };
        if let Some((k, h)) = &self.pins_cache
            && *k == key
        {
            return Some(*h);
        }
        let start = self.with_sep(Pos { line: a, col: 0 });
        let body = self.with_sep(Pos {
            line: a + k,
            col: 0,
        });
        let (mut end, mut rows) = (start, 0);
        while rows + 2 < self.geom.rows && end < body {
            end = self.next_row(end);
            rows += 1;
        }
        // A cursor on a row cut off shows it last, under the rows above.
        let mut first = start;
        if let Some(c) = key.cur {
            let crow = self.snap(Row::text(c));
            if crow >= end {
                end = self.next_row(crow);
                first = crow;
                for _ in 1..rows {
                    first = self.prev_row(first);
                }
            }
        }
        let h = Pins {
            start,
            first,
            body,
            rows,
            end,
        };
        self.pins_cache = Some((key, h));
        Some(h)
    }

    /// The pinned lines, when the view shows them at the top: from
    /// their first line down.
    fn shown_pins(&mut self) -> Option<Pins> {
        let top = self.top();
        self.pins().filter(|h| top >= h.start)
    }

    /// Whether row `p` is among the pinned rows shown at the top.
    fn in_pins(&mut self, p: Row) -> bool {
        self.shown_pins().is_some_and(|h| p >= h.first && p < h.end)
    }

    /// `p` as a top: a row of the pinned lines gives way to the row
    /// after them, which then shows under them.
    fn below_pins(&mut self, p: Row) -> Row {
        match self.pins() {
            Some(h) if p >= h.start && p < h.body => h.body,
            _ => p,
        }
    }

    /// The top a row up from top `t`: the pinned lines go back in
    /// place, and the row above them comes in.
    pub(super) fn top_up(&mut self, t: Row) -> Row {
        let p = self.prev_row(t);
        match self.pins() {
            Some(h) if p >= h.start && p < h.body => {
                let q = self.prev_row(h.start);
                if q == h.start { t } else { q }
            }
            _ => p,
        }
    }

    /// The top a row down from top `t`.
    pub(super) fn top_down(&mut self, t: Row) -> Row {
        let p = self.next_row(t);
        self.below_pins(p)
    }

    /// Whether the screen from top `t` shows row `r`.
    fn shows(&mut self, t: Row, r: Row) -> bool {
        let mut rows = self.geom.rows;
        if let Some(h) = self.pins().filter(|h| t >= h.start) {
            if r >= h.first && r < h.end {
                return true;
            }
            rows -= h.screen_rows(t);
        }
        let mut p = t;
        for _ in 1..rows {
            if p >= r {
                break;
            }
            p = self.next_row(p);
        }
        t <= r && p >= r
    }

    /// The top that brings row `r` to the screen's last row, or the
    /// first row when the text above it is shorter.
    fn bottom_top(&mut self, r: Row) -> Row {
        // Pinned at the top, the lines take their rows, and a top up
        // steps over them.
        let pins = self.pins().filter(|h| r >= h.body);
        let back = self.geom.rows.saturating_sub(1) - pins.map_or(0, |h| h.rows);
        let p = self.back_rows(r, back, pins);
        let mut p = self.below_pins(p);
        let Some(h) = self.pins() else {
            return p;
        };
        // At the top, a rule takes a row more.
        if p >= h.body {
            if p < r && h.screen_rows(p) > h.rows {
                p = self.top_down(p);
            }
            return p;
        }
        // Back in place, the lines take all their rows, cut off or not.
        for _ in 0..self.geom.rows {
            if p >= r || self.shows(p, r) {
                break;
            }
            p = self.top_down(p);
        }
        p
    }

    /// Row `p` moved up `n` rows, or to the first; with `pins`, a top
    /// up that steps over them.
    fn back_rows(&mut self, mut p: Row, n: usize, pins: Option<Pins>) -> Row {
        for _ in 0..n {
            let q = match pins {
                Some(_) => self.top_up(p),
                None => self.prev_row(p),
            };
            if q == p {
                break;
            }
            p = q;
        }
        p
    }

    /// Top `t`, or if it is past the end, the top that brings the last
    /// row to the screen's last. The end is looked for only a screen
    /// down: a last line far off is not laid out.
    pub(super) fn clamp_top(&mut self, t: Row) -> Row {
        let mut p = t;
        for _ in 0..self.geom.rows {
            let q = self.next_row(p);
            if q <= p {
                return t.min(self.last_top());
            }
            p = q;
        }
        t
    }

    /// The top that brings the text's last row to the screen's last.
    fn last_top(&mut self) -> Row {
        let end = self.end_pos();
        let mut last = self.snap(Row::text(end));
        loop {
            let q = self.next_row(last);
            if q <= last {
                break;
            }
            last = q;
        }
        self.bottom_top(last)
    }

    /// `top`, snapped and kept off the pinned lines.
    fn snap_top(&mut self) -> Row {
        let top = self.snap(self.top);
        self.below_pins(top)
    }

    /// The first visible row below the pinned lines, as a row start: the
    /// text or the layout may have changed under it.
    pub fn top(&mut self) -> Row {
        self.top = self.snap_top();
        self.top
    }

    /// Lays the view out for `geom`. The horizontal scroll starts over
    /// with the mode; a cursor on screen before stays on screen, one
    /// scrolled off stays off. View-led, the screen stays full and the
    /// scroll within the text.
    pub fn resize(&mut self, mut geom: Geometry) {
        if self.lead == Lead::View {
            geom.mode = Mode::NoWrap;
        }
        if geom == self.geom {
            return;
        }
        self.undo_press();
        let shown = self.cursor_visible();
        if geom.mode != self.geom.mode {
            self.xoff = 0;
        }
        let pins = (geom.pin_line, geom.pin_lines) != (self.geom.pin_line, self.geom.pin_lines);
        let joined = self.geom.separate && !geom.separate;
        self.geom = geom;
        if joined {
            // An input's first row was the top: the row naming it now is.
            if self.top.col == Some(0) {
                self.top = self.with_sep(self.top.pos());
            }
            // An input's end row is now the next one's first line: a
            // selection to it still holds the newline.
            self.cur = self.past_old_end(self.cur);
            if let Some(a) = self.anchor {
                self.anchor = Some(self.past_old_end(a));
            }
        }
        // Unpinned at the end, the rows they and the rule took are below it.
        if pins {
            let top = self.top();
            self.place_top(top, Clamp::UnlessPastEnd);
        }
        if shown {
            self.scroll_to_cursor();
        }
        if self.lead == Lead::View {
            self.scroll_within(0);
            // Measuring the widest line lays out every line.
            if self.xoff > 0 {
                self.scroll_sideways_within(0);
            }
        }
    }

    /// Takes the reader's progress; `appended` places the view once a
    /// burst of it is in.
    pub fn apply(&mut self, p: Progress) {
        self.buf.apply(p);
    }

    /// Takes the colors' reader's progress: no line or place changes.
    pub fn apply_colors(&mut self, part: usize, p: Progress) {
        self.buf.apply_colors(part, p);
    }

    /// Runs after the reader appended lines: goes on with a count of
    /// matches, applies a pending +N or +/, follows for +G and applies a
    /// `StartScreen` at EOF. New text
    /// is not a motion: unless one of those moved the cursor, a view
    /// scrolled sideways off it stays put. Returns what a +/ found, once
    /// it is done.
    pub fn appended(&mut self, step: &Step) -> Option<Outcome> {
        // Once for the burst, not for each chunk of it: a count of
        // every chunk would keep the keys waiting behind the reader.
        self.count_more(step);
        self.undo_press();
        if let Some(pos) = self.tentative.as_ref().map(|t| t.pos) {
            let pos = self.past_old_end(pos);
            self.tentative.as_mut().expect("just read").pos = pos;
        }
        let eof = self.buf.finished().is_some();
        let n = self.buf.len();
        self.cur = self.past_old_end(self.cur);
        if let Some(a) = self.anchor {
            self.anchor = Some(self.past_old_end(a));
        }
        let (cur, xoff) = (self.cur, self.xoff);
        let shown = self.cursor_visible();
        let line = match self.start.line {
            Some(StartLine::Line(l)) if n >= l || eof => Some(l.saturating_sub(1)),
            Some(StartLine::Percent(p)) if eof => Some(percent_line(n, p).saturating_sub(1)),
            _ => None,
        };
        if let Some(line) = line {
            self.cur = Pos {
                line: line.min(n.saturating_sub(1)),
                col: 0,
            };
            self.top = self.with_sep(self.cur);
            let above = self.geom.jump_row.above(self.geom.rows);
            if above > 0 {
                let p = self.snap(Row::text(self.cur));
                self.top = self.back_rows(p, above, None);
            }
            self.start.line = None;
        }
        if self.start.follow {
            self.cur = self.text_end();
        }
        if let Some(s) = self.start.screen
            && eof
        {
            self.show_screen(s);
            self.start.screen = None;
        }
        let found = self.start_search(eof, step);
        if shown || self.cur != cur {
            self.scroll_to_cursor();
        }
        if self.cur == cur && self.geom.mode == Mode::NoWrap {
            self.xoff = xoff;
        }
        found
    }

    /// Searches the lines read since for a pending +/, the last one
    /// again while it may grow. On the first line with a match, or at
    /// EOF, the search lands as / would.
    fn start_search(&mut self, eof: bool, step: &Step) -> Option<Outcome> {
        let m = self.start.search.as_ref()?;
        if self.start.backward {
            if !eof {
                return None;
            }
            let m = self.start.search.take()?;
            // From past the end, the match before the cursor is the
            // last: one at the end itself too.
            let (was, origin) = (self.cur, self.here());
            self.cur = self.text_end();
            self.cur.col += 1;
            let found = self.search(Some(m), true, None, step);
            match found {
                Outcome::Found | Outcome::Wrapped => self.jumped_from(origin),
                _ => self.cur = was,
            }
            return Some(found);
        }
        let n = self.buf.len();
        let lines = self.start.searched..n;
        let hit = crate::text::search::first(&self.buf, m, lines, step, &mut self.start.job);
        self.start.stopped = false;
        let hit = match hit {
            Ok(hit) => hit,
            Err(Stopped(line)) => {
                (self.start.searched, self.start.stopped) = (line, true);
                return None;
            }
        };
        if hit.is_none() && !eof {
            self.start.searched = n.saturating_sub(1);
            return None;
        }
        let m = self.start.search.take()?;
        // Every line was searched: at EOF without a hit there is none.
        Some(self.search_found(m, hit, step))
    }

    /// `p`, or the start of the line after it when `p` was on the end
    /// row before more lines came in: that is where they start.
    fn past_old_end(&mut self, p: Pos) -> Pos {
        if p.col > 0 && p.line + 1 < self.span_of(p.line).end && p.col > self.line_len(p.line) {
            return Pos {
                line: p.line + 1,
                col: 0,
            };
        }
        p
    }

    /// The user did something: a place held for an emptied input is
    /// no longer where the view goes back to.
    pub fn release(&mut self) {
        (self.held, self.held_anchor) = (None, None);
    }

    /// Follows as +G does, until the next key.
    pub fn follow(&mut self, step: &Step) {
        let from = self.here();
        self.deselect();
        self.start.follow = true;
        self.appended(step);
        // appended scrolls only to a cursor it moved or one in view.
        self.scroll_to_cursor();
        self.jumped_from(from);
    }

    /// Whether new lines move the cursor: +G or F, until a key.
    pub fn following(&self) -> bool {
        self.start.follow
    }

    /// The user placed the view: startup positioning stops.
    pub fn end_startup(&mut self) {
        self.start = Start::default();
    }

    /// Whether a `StartScreen` still waits for EOF: the view is not
    /// known until then.
    pub fn start_pending(&self) -> bool {
        self.start.screen.is_some()
    }

    /// Puts the view where the terminal had it. The buffer's last row
    /// was the terminal's bottom row, the end row when the input ends
    /// in a newline, so the top is rows-1 plus the scroll above it. The
    /// status line's row comes off the top of the screenful, and the
    /// cursor row moves up with it. When scrolled, the cursor was below
    /// the view and goes to the top.
    ///
    /// The rows are the terminal's, counted as it wrapped them: the
    /// scrollbar, line numbers or wrap markers leave the text fewer
    /// columns, and a line may wrap to more rows here, or to one
    /// unwrapped. The view then keeps the terminal's top row, short of
    /// leaving rows empty below the text, and the cursor its place in
    /// the text.
    fn show_screen(&mut self, s: StartScreen) {
        if self.buf.is_empty() {
            return;
        }
        let geom = self.geom;
        self.geom = geom.terminal();
        self.show_terminal_rows(s);
        self.geom = geom;
        let top = self.snap_top();
        self.top = self.clamp_top(top);
        if s.scrolled_by > 0 || s.cursor_row == 0 {
            self.cur = self.top.pos();
        }
    }

    /// show_screen, in the terminal's geometry.
    fn show_terminal_rows(&mut self, s: StartScreen) {
        let rows = self.geom.rows;
        // The terminal's bottom row was the last input's: its screen
        // is the one to show.
        let last = self.span_of(self.buf.len().saturating_sub(1));
        if last != self.span() {
            self.cur = Pos {
                line: last.start,
                col: 0,
            };
        }
        let mut top = self.last_top();
        for _ in 0..s.scrolled_by {
            let up = self.top_up(top);
            if up == top {
                break;
            }
            top = up;
        }
        self.top = top;
        self.cur = top.pos();
        if s.scrolled_by > 0 || s.cursor_row == 0 {
            return;
        }
        let y = (s.cursor_row as isize - (self.geom.height - rows) as isize).min(rows as isize) - 1;
        let p = self.screen_row_at(y.max(0) as usize);
        let ln = self.line_layout(p.line);
        if p.pos().col >= ln.cells().len() {
            self.cur = p.pos();
            return;
        }
        let (row, _) = ln.pos(p.pos().col);
        self.cur = Pos {
            line: p.line,
            col: ln.col(row, s.cursor_col.saturating_sub(1)),
        };
    }

    /// Whether the cursor is drawn: its row among the text rows on
    /// screen, and its glyph on screen there, clear of the edge
    /// markers. With no rows, no columns or no text, nothing is
    /// scrolled away from.
    pub fn cursor_visible(&mut self) -> bool {
        let rows = self.geom.rows;
        if rows == 0 || self.geom.cols == 0 || self.buf.is_empty() {
            return true;
        }
        let top = self.top();
        let crow = self.snap(Row::text(self.cur));
        self.shows(top, crow) && self.cursor_on(crow).is_some_and(|c| c.shown)
    }

    /// Moves `top` and `xoff` the least that brings the cursor on
    /// screen.
    pub fn scroll_to_cursor(&mut self) {
        let rows = self.geom.rows;
        if rows == 0 {
            return;
        }
        let n = self.buf.len();
        self.cur.line = self.cur.line.min(n.saturating_sub(1));
        self.cur.col = self.cur.col.min(self.end_col(self.cur.line));
        self.top = self.snap_top();
        if n == 0 {
            return;
        }
        let crow = self.snap(Row::text(self.cur));
        // The pinned lines show their own rows.
        let held = self.in_pins(crow);
        if !held && crow < self.top {
            // A row to spare for the separator.
            self.top = if rows > 1 {
                self.with_sep(crow.pos())
            } else {
                crow
            };
        } else if !held && !self.shows(self.top, crow) {
            let p = self.bottom_top(crow);
            if self.top < p {
                self.top = p;
            }
        }
        let l = self.geom.layout();
        if l.mode != Mode::NoWrap || l.width == 0 {
            self.xoff = 0;
            return;
        }
        // The cursor's whole glyph must fit, clear of the < and > that
        // mark text off either side.
        let (x, w, width) = self.cursor_span();
        let marks = self.geom.edge_markers;
        let mark = usize::from(marks && self.held().marks());
        // Whether it would, the text scrolled `xoff`: in a held column,
        // or in the columns they and their rule leave the text.
        let fits = |v: &TextView, xoff: usize| {
            let held = v.held_at(xoff);
            if held.holds(x) {
                return true;
            }
            let mark = usize::from(marks && held.marks());
            let (first, end) = held.text;
            let right = if width > xoff + end { mark } else { 0 };
            x >= xoff + first + mark && x + w + right <= xoff + end
        };
        if fits(self, self.xoff) {
            return;
        }
        // The least scroll that shows it. Where the columns are held
        // changes with the scroll, so each is tried, from the one that
        // would do with none held.
        let before = x < self.xoff + self.held().text.0 + mark;
        let from = match before {
            true => x.saturating_sub(mark).min(self.xoff),
            false => (x + w).saturating_sub(l.width).max(self.xoff),
        };
        let tries = 0..=l.width + 1;
        let found = match before {
            true => tries
                .map_while(|i| from.checked_sub(i))
                .find(|&o| fits(self, o)),
            false => tries.map(|i| from + i).find(|&o| fits(self, o)),
        };
        // A glyph too wide to fit anywhere starts at the left edge.
        self.xoff = found.unwrap_or_else(|| match before {
            true => x.saturating_sub(mark),
            false => {
                let xoff = (x + w).saturating_sub(l.width);
                let xoff = xoff + if width > xoff + l.width { mark } else { 0 };
                xoff.min(x.saturating_sub(mark))
            }
        });
    }

    /// scroll_to_cursor: a cursor's row off screen comes to the middle,
    /// as a search lands; a row on screen stays where it is. A pinned
    /// row held at the top counts as off screen: its place is below.
    pub fn reveal_cursor(&mut self) {
        if self.geom.rows > 0 && !self.buf.is_empty() {
            let crow = self.snap(Row::text(self.cur));
            let top = self.top();
            let held = self
                .pins()
                .is_some_and(|h| top > h.body && crow >= h.start && crow < h.body);
            if held {
                let p = self.back_rows(crow, self.geom.rows / 2, None);
                self.place_top(p, Clamp::Always);
            } else if !self.shows(top, crow) {
                self.center_cursor_row();
            }
        }
        self.scroll_to_cursor();
    }

    /// Makes the cursor's row the top one, or jump_row's, if it is off
    /// the screen, stopping at the last screenful.
    fn cursor_row_to_top(&mut self) {
        let rows = self.geom.rows;
        if rows == 0 || self.buf.is_empty() {
            return;
        }
        let crow = self.snap(Row::text(self.cur));
        let top = self.top();
        if !self.shows(top, crow) {
            let pins = self.pins().filter(|h| crow >= h.body);
            let room = rows - pins.map_or(0, |h| (h.rows + 1).min(rows));
            let above = self.geom.jump_row.above(room);
            let p = match above {
                0 => crow,
                n => self.back_rows(crow, n, pins),
            };
            self.place_top(p, Clamp::Always);
        }
    }

    /// Puts the cursor's row in the middle of the screen, or as near
    /// as the text's ends allow.
    pub fn center_cursor_row(&mut self) {
        let rows = self.geom.rows;
        if rows == 0 || self.buf.is_empty() {
            return;
        }
        let p = self.snap(Row::text(self.cur));
        if self.in_pins(p) {
            return;
        }
        // Centered below them, the pinned lines and their rule are at the top.
        let pins = self.pins().filter(|h| p >= h.body);
        let p = self.back_rows(p, (rows - pins.map_or(0, |h| h.rows + 1)) / 2, pins);
        self.place_top(p, Clamp::Always);
    }

    /// Decodes the text as raw or as colored. The lines' text changes
    /// under the view, which keeps its place as over a reload; laid out
    /// anew, a cursor on screen stays on screen.
    pub fn set_literal(&mut self, raw: bool, step: &Step) {
        if self.buf.literal() == raw {
            return;
        }
        let shown = self.cursor_visible();
        self.change_text(|b| b.set_literal(raw), step);
        if shown {
            self.scroll_to_cursor();
        }
    }

    /// Changes the text under the view and keeps the view's place: a
    /// cursor that was on the last line goes to the new last line, one
    /// past the text stays past it, and every position is clamped, the
    /// line to the last and the column to the line's end. The cursor,
    /// the anchor and a pressed char each keep their line of the input
    /// they were in:
    /// a file above that shrank would otherwise move them, or hand
    /// them to the next. An input that empties holds the place each
    /// had in it for the text that comes back, until `release`: a save
    /// may truncate the file, then write it. A top
    /// past the new end starts over from the first row, so a text
    /// shorter than the screen fills it from the top; a separator top
    /// stays one, which `snap` drops if the line no longer starts an
    /// input. The top keeps its line of its input too. The view scrolls
    /// only to a cursor that moved and was on screen: new text is not
    /// a motion.
    pub fn change_text(&mut self, f: impl FnOnce(&mut Buffer), step: &Step) {
        self.undo_press();
        let mut cur = self.place(self.cur);
        // Only the cursor and a press follow the text's end.
        let mut anchor = self.anchor.map(|a| Place {
            at_end: false,
            ..self.place(a)
        });
        let pressed = self.tentative.as_ref().map(|t| t.pos);
        let mut pressed = pressed.map(|p| self.place(p));
        let had_text = !self.buf.is_empty();
        let before = (self.cur, self.top);
        let mut shown = self.cursor_visible();
        // The top's input, and where it started: one emptied under it
        // comes back under it, though its line is by now another's.
        let held_top = self.held_top.take().filter(|&(_, at)| at == self.top.line);
        let top_part = held_top.map_or(self.spot(self.top.line).part, |(part, _)| part);
        let top_start = self.buf.parts().get(top_part).copied();
        f(&mut self.buf);
        self.edition += 1;
        // A +/ still looking searches the new text from its first line.
        self.start.searched = 0;
        self.start.job.clear();
        let n = self.buf.len();
        let buf = &self.buf;
        let mut held = self.held.take();
        if let Some(was) = hold(&mut held, &mut cur, before, had_text, buf) {
            (self.cur, self.top) = was;
            shown = true;
        } else if let Some((from, &to)) = top_start.zip(buf.parts().get(top_part)) {
            // The top stays on its line of its input, as the cursor
            // does: the files before it grew or shrank by as much.
            self.top.line = (self.top.line + to).saturating_sub(from);
        }
        let mut held_anchor = self.held_anchor.take().filter(|_| self.anchor.is_some());
        if let (Some(a), Some(place)) = (&mut self.anchor, &mut anchor)
            && let Some(was) = hold(&mut held_anchor, place, *a, had_text, buf)
        {
            *a = was;
        }
        if let (Some(t), Some(place)) = (&mut self.tentative, &mut pressed)
            && let Some(was) = hold(&mut t.held, place, t.pos, had_text, buf)
        {
            t.pos = was;
        }
        let was = self.cur;
        let (buf, scratch) = (&self.buf, &mut self.scratch);
        let clamp = |p: Pos, scratch: &mut Vec<char>| {
            if n == 0 {
                return Pos::default();
            }
            let line = p.line.min(n - 1);
            buf.text(line, scratch);
            Pos {
                line,
                col: p.col.min(scratch.len()),
            }
        };
        // `p` in the new text, short of the end row: on the last line
        // if it was, else on its line of its input.
        let put = |p: Pos, place: Place, scratch: &mut Vec<char>| {
            let line = if place.at_end {
                n.saturating_sub(1)
            } else {
                place.spot.line(buf)
            };
            let line = within(buf, place.spot.part, line);
            clamp(Pos { line, col: p.col }, scratch)
        };
        self.cur = put(self.cur, cur, scratch);
        if self.top.line >= n {
            self.top = Row::sep(0);
        } else if let Some(col) = self.top.col {
            self.top = Row::text(clamp(
                Pos {
                    line: self.top.line,
                    col,
                },
                scratch,
            ));
        }
        if let (Some(a), Some(place)) = (&mut self.anchor, anchor) {
            *a = put(*a, place, scratch);
        }
        if let (Some(t), Some(place)) = (&mut self.tentative, pressed) {
            t.pos = put(t.pos, place, scratch);
        }
        self.laid.clear();
        if cur.past {
            self.cur = self.end_of(self.cur.line);
        }
        if let Some(a) = self
            .anchor
            .filter(|_| anchor.is_some_and(|place| place.past))
        {
            self.anchor = Some(self.end_of(a.line));
        }
        if let (Some(p), Some(Place { past: true, .. })) =
            (self.tentative.as_ref().map(|t| t.pos), pressed)
        {
            let end = self.end_of(p.line);
            self.tentative.as_mut().expect("just read").pos = end;
        }
        // A cursor scrolled off the screen stays off it.
        if self.cur != was && shown {
            self.scroll_to_cursor();
        }
        if self.count.is_some() {
            self.recount(step);
        }
        (self.held, self.held_anchor) = (held, held_anchor);
        if had_text && part_is_empty(&self.buf, top_part) {
            self.held_top = Some((top_part, self.top.line));
        }
    }

    /// Where `p` is, to keep through a change of the text.
    fn place(&mut self, p: Pos) -> Place {
        Place {
            spot: self.spot(p.line),
            at_end: p.line + 1 >= self.buf.len(),
            past: self.is_end_row(Row::text(p)),
        }
    }

    /// Line `line`, held in its input.
    pub fn spot(&self, line: usize) -> Spot {
        let (part, lines) = self.buf.part(line);
        Spot {
            part,
            off: line.saturating_sub(lines.start),
        }
    }
}

/// `line` within input `part` of `buf`; an input that emptied yields
/// to the next.
pub(super) fn within(buf: &Buffer, part: usize, line: usize) -> usize {
    let n = buf.len();
    let parts = buf.parts();
    let Some(&start) = parts.get(part).filter(|_| n > 0) else {
        return line;
    };
    let lo = start.min(n - 1);
    let hi = parts.get(part + 1).map_or(n, |&e| e.max(lo + 1)).min(n) - 1;
    line.clamp(lo, hi)
}

/// Whether input `part` of `buf` has no lines.
fn part_is_empty(buf: &Buffer, part: usize) -> bool {
    let n = buf.len();
    let parts = buf.parts();
    parts.get(part).map_or(n == 0, |&start| {
        parts.get(part + 1).map_or(n, |&e| e.min(n)) <= start
    })
}

/// The pinned lines' rows: from `start` to `body`, where the text
/// below them goes on, of which `rows` show, from `first` up to `end`.
/// With the rule under them, they leave the text at least a row.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
struct Pins {
    start: Row,
    first: Row,
    body: Row,
    rows: usize,
    end: Row,
}

impl Pins {
    /// The screen rows they take from top `t`: with a rule when rows
    /// are hidden among them or between them and the text under them.
    fn screen_rows(&self, t: Row) -> usize {
        let cut = self.first > self.start || self.end < self.body;
        self.rows + usize::from(cut || t > self.body)
    }
}

/// What a page moves.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum Paging {
    View,
    Cursor,
}

/// What the pinned lines' rows depend on.
#[derive(Clone, PartialEq, Eq, Debug)]
struct PinsKey {
    geom: Geometry,
    edition: usize,
    /// The lines the view shows, which the pinned ones are among.
    lines: Range<usize>,
    cur: Option<Pos>,
}

/// A place in an input since emptied: the cursor's, with the top, the
/// anchor's, or a pressed char's.
#[derive(Copy, Clone, Debug)]
struct Held<T> {
    place: Place,
    was: T,
}

/// An input that emptied holds the place a position `at` had in it, and
/// gives it back with the text that returns: `place` is then the held
/// one, and the position the one returned.
fn hold<T: Copy>(
    held: &mut Option<Held<T>>,
    place: &mut Place,
    at: T,
    had_text: bool,
    buf: &Buffer,
) -> Option<T> {
    match *held {
        Some(h) if !part_is_empty(buf, h.place.spot.part) => {
            (*place, *held) = (h.place, None);
            Some(h.was)
        }
        None if had_text && part_is_empty(buf, place.spot.part) => {
            *held = Some(Held {
                place: *place,
                was: at,
            });
            None
        }
        _ => None,
    }
}

/// Where the cursor and the view were, each line kept in its input: a
/// reload of an input above it moves its lines.
#[derive(Copy, Clone, Debug)]
struct Jump {
    /// The cursor's line, and its column.
    spot: Spot,
    col: usize,
    /// The top row's line, and its column; none for a separator.
    top: Spot,
    top_col: Option<usize>,
    xoff: usize,
    /// The cursor was on screen: going back keeps it there, as the view
    /// may have changed size since.
    shown: bool,
}

/// A line, as one of its input's.
#[derive(Copy, Clone, Debug)]
pub struct Spot {
    part: usize,
    off: usize,
}

impl Spot {
    fn line(self, buf: &Buffer) -> usize {
        buf.parts().get(self.part).copied().unwrap_or(0) + self.off
    }

    /// The line now, kept in its input; see `within`.
    pub fn kept(self, buf: &Buffer) -> usize {
        within(buf, self.part, self.line(buf))
    }
}

/// Where a position was before its text changed: the cursor, the
/// anchor or a pressed char.
#[derive(Copy, Clone, Debug)]
struct Place {
    spot: Spot,
    /// On the last line, which it follows as the text grows.
    at_end: bool,
    /// On the end row, past the text.
    past: bool,
}

/// The 1-based line `p` percent through `lines`, rounded up.
pub fn percent_line(lines: usize, p: usize) -> usize {
    lines.saturating_mul(p).div_ceil(100)
}
