//! Where the cursor and the view go: rows, columns, words, inputs, the
//! selection and the scrolls that leave the cursor where it is.

use std::mem;

use unicode_width::UnicodeWidthChar;

use crate::app::text_view::rows::Clamp;
use crate::app::text_view::{Block, Jump, Lead, Paging, Row, Selection, TextView};
use crate::text::buffer::Pos;
use crate::view::layout::{Mode, glyph_from};

/// How far Left and Right scroll a view-led view sideways.
const SIDE_STEP: isize = 8;

/// A word is letters, digits, marks and underscores: Unicode's L, Nd
/// and M, which std does not expose. `is_alphanumeric` is Alphabetic
/// plus Nd, Nl and No: over L and Nd it adds No (superscripts,
/// fractions, circled numbers) and Nl, the smaller deviation.
pub(crate) fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || is_mark(c)
}

/// The end of the word at or after `col`.
fn word_end(text: &[char], col: usize) -> usize {
    let mut i = col;
    while i < text.len() && !is_word(text[i]) {
        i += 1;
    }
    while i < text.len() && is_word(text[i]) {
        i += 1;
    }
    i
}

/// The start of the word at or before `col`.
fn word_start(text: &[char], col: usize) -> usize {
    let mut i = col.min(text.len());
    while i > 0 && !is_word(text[i - 1]) {
        i -= 1;
    }
    while i > 0 && is_word(text[i - 1]) {
        i -= 1;
    }
    i
}

/// The word a double-click on `col` selects: a run of word characters
/// and the punctuation between it and the next, so a path, a link and
/// `std::fs` are one word. Brackets and quotes never join: `f(x)` is
/// two, `foo='bar'` three.
fn word_at(text: &[char], col: usize) -> Option<(usize, usize)> {
    let c = *text.get(col)?;
    if !is_word(c) && !joins(c) {
        return None;
    }
    let (mut i, mut j) = (col, col + 1);
    loop {
        while i > 0 && is_word(text[i - 1]) {
            i -= 1;
        }
        let mut k = i;
        while k > 0 && joins(text[k - 1]) {
            k -= 1;
        }
        if k == i || k == 0 || !is_word(text[k - 1]) {
            break;
        }
        i = k;
    }
    loop {
        while j < text.len() && is_word(text[j]) {
            j += 1;
        }
        let mut k = j;
        while k < text.len() && joins(text[k]) {
            k += 1;
        }
        if k == j || k == text.len() || !is_word(text[k]) {
            break;
        }
        j = k;
    }
    // A click on punctuation with no word on one side.
    (is_word(text[i]) && is_word(text[j - 1])).then_some((i, j))
}

fn joins(c: char) -> bool {
    !is_word(c)
        && !c.is_whitespace()
        && !matches!(
            c,
            '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '"' | '\'' | '`'
        )
}

/// Approximately M: what takes no cell, less the format characters
/// that also take none.
fn is_mark(c: char) -> bool {
    c.width() == Some(0)
        && !matches!(
            c,
            '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
                | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
                | '\u{e0000}'..='\u{e007f}'
        )
}

/// Where a key, a click or a line number takes the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Up,
    Down,
    Left,
    Right,
    LineStart,
    LineEnd,
    PageUp,
    PageDown,
    HalfPageUp,
    HalfPageDown,
    WordLeft,
    WordRight,
    ParagraphUp,
    ParagraphDown,
    First,
    Last,
    ScreenTop,
    ScreenMiddle,
    ScreenBottom,
    PrevInput,
    NextInput,
    PrevStop,
    NextStop,
    /// To this line, one where `PrevStop` and `NextStop` stop, placed
    /// as they place it.
    Input(usize),
    /// To where the last jump left from.
    Back,
    /// To the mark set as this letter.
    Mark(char),
    To(Pos),
    /// To this position, a row off the screen brought to the middle as
    /// a search lands.
    Goto(Pos),
}

impl Motion {
    /// Whether it heads toward the start of the text from wherever the
    /// cursor is. A motion to a place, as a mark's, heads either way.
    fn is_backward(self) -> bool {
        matches!(
            self,
            Motion::Up
                | Motion::Left
                | Motion::LineStart
                | Motion::PageUp
                | Motion::HalfPageUp
                | Motion::WordLeft
                | Motion::ParagraphUp
                | Motion::First
                | Motion::PrevInput
                | Motion::PrevStop
        )
    }

    /// Whether `''` comes back from it.
    fn is_jump(self) -> bool {
        matches!(
            self,
            Motion::First
                | Motion::Last
                | Motion::PrevInput
                | Motion::NextInput
                | Motion::PrevStop
                | Motion::NextStop
                | Motion::Input(_)
                | Motion::Mark(_)
                | Motion::To(_)
                | Motion::Goto(_)
        )
    }
}

impl TextView {
    /// Moves the cursor by `m` and brings it on screen, extending the
    /// selection if `extend` or toggle_selection is on, else dropping it. A
    /// page that does not extend scrolls the view instead and leaves the
    /// cursor and the selection as they are. A view-led view scrolls
    /// by `m` instead.
    pub fn go(&mut self, m: Motion, extend: bool) {
        if self.lead == Lead::View {
            return self.scroll_by(m);
        }
        let Some(a) = (self.anchor).filter(|_| self.block && (extend || self.selecting)) else {
            return self.go_to(m, extend, false);
        };
        // Its sides are where a jump such as a search left its ends.
        let (at, near, far) = self.kept().unwrap_or_else(|| {
            let cell = |v: &mut TextView, p: Pos| {
                let ln = v.line_layout(p.line);
                let xs = ln.cells();
                xs[p.col.min(xs.len() - 1)]
            };
            let cur = self.cur;
            (a, cell(self, a), cell(self, cur))
        });
        // A block keeps its columns up and down, the cursor at
        // its far side where the line reaches it. A motion along the
        // line moves that side, from the cell it is, which may be past
        // the cursor's line or inside a tab.
        let rows = matches!(
            m,
            Motion::Up
                | Motion::Down
                | Motion::PageUp
                | Motion::PageDown
                | Motion::HalfPageUp
                | Motion::HalfPageDown
        );
        // It goes up or down to a line's start, or to the text's end.
        let line_start = matches!(
            m,
            Motion::First
                | Motion::Last
                | Motion::ParagraphUp
                | Motion::ParagraphDown
                | Motion::ScreenTop
                | Motion::ScreenMiddle
                | Motion::ScreenBottom
                | Motion::PrevInput
                | Motion::NextInput
                | Motion::PrevStop
                | Motion::NextStop
        );
        if rows || line_start {
            // The cursor's row of its line and its cell in the row; on
            // the end row, the last row of text.
            let spot = |v: &mut TextView| {
                let ln = v.line_layout(v.cur.line);
                if v.at_end_row() {
                    (ln.rows() - 1, 0)
                } else {
                    v.cursor_pos(&ln)
                }
            };
            let (cur, top, xoff) = (self.cur, self.top, self.xoff);
            let (_, x) = spot(self);
            self.go_to(m, extend, true);
            let moved = self.cur.line != cur.line || (line_start && self.cur != cur);
            if self.anchor == Some(at) && moved {
                // The view went to the line's start or the text's end,
                // where the cursor no longer is; an input's start stays
                // at the top.
                if line_start {
                    self.xoff = xoff;
                }
                if matches!(m, Motion::ParagraphUp | Motion::ParagraphDown) {
                    self.top = top;
                }
                // In a wrapped line the cursor stays on the row the
                // motion took it to: in the cell it was in, or on
                // another line the far side's cell of its own row.
                let (row, _) = spot(self);
                let ln = self.line_layout(self.cur.line);
                self.cur.col = if self.cur.line == cur.line {
                    ln.col(row, x)
                } else {
                    let side = glyph_from(ln.cells(), far);
                    let (g, _) = ln.glyph(side);
                    match ln.pos(g) {
                        (r, _) if r == row => side,
                        (_, x) => ln.col(row, x),
                    }
                };
                self.scroll_to_cursor();
            }
            return self.keep(at, near, far);
        }
        if matches!(m, Motion::WordLeft | Motion::WordRight | Motion::LineEnd) {
            let side = match m {
                Motion::LineEnd => self.block_width(at.line),
                _ => self.block_word(m == Motion::WordRight, at.line, far),
            };
            if side != far {
                let ln = self.line_layout(self.cur.line);
                self.cur.col = glyph_from(ln.cells(), side);
                self.scroll_to_cursor();
            }
            return self.keep(at, near, side);
        }
        let ln = self.line_layout(self.cur.line);
        let xs = ln.cells();
        let width = xs[xs.len() - 1];
        // Past the line's end the side moves a cell, with no char to
        // move the cursor to.
        let past = match m {
            Motion::Left if far > width => Some(far - 1),
            Motion::Right if far >= width => Some(far + 1),
            _ => None,
        };
        if let Some(far) = past {
            return self.keep(at, near, far);
        }
        if far <= width {
            self.cur.col = glyph_from(xs, far);
        }
        self.go_to(m, extend, false);
        let ln = self.line_layout(self.cur.line);
        let xs = ln.cells();
        let far = xs[self.cur.col.min(xs.len() - 1)];
        self.keep(at, near, far);
    }

    /// Holds a block's sides, for as long as its ends stay.
    fn keep(&mut self, at: Pos, near: usize, far: usize) {
        self.block_cells = (self.anchor == Some(at)).then_some((at, near, far));
        self.block_at = self.cur;
    }

    /// The sides a block holds, unless either end has moved since.
    fn kept(&self) -> Option<(Pos, usize, usize)> {
        (self.block_cells)
            .filter(|&(at, ..)| self.block && Some(at) == self.anchor && self.block_at == self.cur)
    }

    /// `go`, with a block's columns left as they are. Extending a
    /// `block` by rows stops at the last row of text and the first: the
    /// end row, the rest of the last line and the start of the first add
    /// nothing to one.
    fn go_to(&mut self, m: Motion, extend: bool, block: bool) {
        let extending = extend || self.selecting;
        if !extending && self.scroll_page(m) {
            return;
        }

        let page = self.page_rows(Paging::Cursor) as isize;
        let half = self.half_page_rows(Paging::Cursor) as isize;
        // Taken before a whole word or line turns to face `m`.
        let from = m.is_jump().then(|| self.here());
        let whole = (self.whole_unit.take())
            .filter(|&(start, end)| extending && self.anchor == Some(start) && self.cur == end);
        if let Some(w) = whole {
            self.face(w, m.is_backward());
        }
        if extend {
            self.extend();
        } else if !extending && self.collapse(m) {
            return self.scroll_to_cursor();
        } else {
            self.drop();
        }
        // Rows a row motion had nowhere to take.
        let mut left = 0;
        // A place gone back to with the cursor scrolled off keeps it off.
        let mut to_cursor = true;
        match m {
            Motion::Up => left = self.move_rows(-1, !block),
            Motion::Down => left = self.move_rows(1, !block),
            Motion::Left => self.move_col(-1),
            Motion::Right => self.move_col(1),
            Motion::LineStart | Motion::LineEnd if self.at_end_row() => {}
            Motion::LineStart => self.cur.col = 0,
            Motion::LineEnd => self.cur.col = self.line_len(self.cur.line),
            Motion::PageUp => left = self.move_rows(-page, !block),
            Motion::PageDown => left = self.move_rows(page, !block),
            Motion::HalfPageUp => left = self.move_rows(-half, !block),
            Motion::HalfPageDown => left = self.move_rows(half, !block),
            Motion::WordLeft => self.word_left(),
            Motion::WordRight => self.word_right(),
            Motion::ParagraphUp => self.paragraph_up(),
            Motion::ParagraphDown => self.paragraph_down(),
            Motion::First => {
                let line = self.span().start;
                self.cur = Pos { line, col: 0 };
                // A cursor on a pinned line scrolls nothing, and the
                // text below would stay where it was.
                self.top = Row::sep(line);
            }
            Motion::Last => self.cur = self.end_pos(),
            Motion::ScreenTop => self.screen_row(0),
            Motion::ScreenMiddle => {
                let n = self.rows_shown() / 2;
                self.screen_row(n);
            }
            Motion::ScreenBottom => {
                let n = self.body_rows().saturating_sub(1);
                self.screen_row(n);
            }
            Motion::PrevInput => self.prev_input(),
            Motion::NextInput => self.next_stop(self.buf.parts().to_vec()),
            Motion::PrevStop => self.prev_stop(self.stops()),
            Motion::NextStop => self.next_stop(self.stops()),
            Motion::Input(line) => self.jump_to_input(line),
            Motion::Back => to_cursor = self.back(),
            Motion::Mark(c) => {
                if let Some(&j) = self.marks.get(&c) {
                    to_cursor = self.restore(j);
                }
            }
            Motion::To(p) | Motion::Goto(p) => self.cur = p,
        }
        if let Some(from) = from {
            self.jumped_from(from);
        }
        // A motion to a place at or before the word or line's start
        // extends from its end.
        if let Some(w) = whole {
            self.face(w, self.cur <= w.0);
        }
        // Extending past the last row, by Shift or toggle_selection, takes the
        // rest of the last line; past the first, the start of the first.
        if extending && !block && left > 0 {
            self.cur = self.end_pos();
        } else if extending && !block && left < 0 {
            self.cur = Pos {
                line: self.span().start,
                col: 0,
            };
        }
        if !to_cursor {
            return;
        }
        // The end of the text is a place in the file, not in the line:
        // with wrap off the view keeps its side scroll and the cursor
        // may sit off the right edge.
        let xoff = self.xoff;
        if matches!(m, Motion::Goto(_)) {
            self.reveal_cursor();
        } else {
            self.scroll_to_cursor();
        }
        if m == Motion::Last && self.geom.mode == Mode::NoWrap {
            self.xoff = xoff;
        }
    }

    /// Scrolls the view a page or half page by `m`, the cursor and the
    /// selection kept, mark or not; whether `m` was one.
    pub fn scroll_page(&mut self, m: Motion) -> bool {
        let n = match m {
            Motion::PageUp => -(self.page_rows(Paging::View) as isize),
            Motion::PageDown => self.page_rows(Paging::View) as isize,
            Motion::HalfPageUp => -(self.half_page_rows(Paging::View) as isize),
            Motion::HalfPageDown => self.half_page_rows(Paging::View) as isize,
            _ => return false,
        };
        self.scroll(n);
        true
    }

    /// Moves the cursor `n` visual rows (negative is up), keeping its
    /// cell column where possible, and returns the rows left when the
    /// text ran out. Crossing a line resets the column first:
    /// `line_layout` opens a newline row for the cursor's line, and the
    /// old column must not open one on the new line. A row naming an
    /// input counts as a row crossed, though the cursor cannot stop on
    /// it: one row's move steps over it. The end row is a row to move
    /// down to only with `end_row`.
    fn move_rows(&mut self, mut n: isize, end_row: bool) -> isize {
        let mut ln = self.line_layout(self.cur.line);
        let (mut row, mut x) = self.cursor_pos(&ln);
        // The end row is one past the last line's rows.
        if self.at_end_row() {
            (row, x) = (ln.rows(), 0);
        }
        let lines = self.span();
        while n > 0 {
            if row + 1 < ln.rows() {
                row += 1;
            } else if self.cur.line + 1 < lines.end {
                if n > 1 && self.sep_at(self.cur.line + 1) {
                    n -= 1;
                }
                self.cur = Pos {
                    line: self.cur.line + 1,
                    col: 0,
                };
                ln = self.line_layout(self.cur.line);
                row = 0;
            } else if end_row && row < ln.rows() && self.last_newline(self.cur.line) {
                row = ln.rows();
            } else {
                break;
            }
            n -= 1;
        }
        while n < 0 {
            if row > 0 {
                row -= 1;
            } else if self.cur.line > lines.start {
                if n < -1 && self.sep_at(self.cur.line) {
                    n += 1;
                }
                self.cur = Pos {
                    line: self.cur.line - 1,
                    col: 0,
                };
                ln = self.line_layout(self.cur.line);
                row = ln.rows() - 1;
            } else {
                break;
            }
            n += 1;
        }
        self.cur.col = if row == ln.rows() {
            ln.cells().len()
        } else {
            ln.col(row, x)
        };
        n
    }

    /// Moves one char left or right, crossing lines at the ends, and on
    /// over the rest of a cluster so the cursor rests on a char with a
    /// cell. A line that shrank leaves the cursor past its end; it
    /// comes back first.
    fn move_col(&mut self, d: isize) {
        let n = self.line_len(self.cur.line);
        let end = self.end_col(self.cur.line);
        self.cur.col = self.cur.col.min(end);
        let ln = self.line_layout(self.cur.line);
        let xs = ln.cells();
        let lines = self.span();
        if d < 0 {
            if self.cur.col > n {
                self.cur.col = n;
            } else if self.cur.col > 0 {
                self.cur.col -= 1;
                while self.cur.col > 0 && xs[self.cur.col + 1] == xs[self.cur.col] {
                    self.cur.col -= 1;
                }
            } else if self.cur.line > lines.start {
                self.cur.line -= 1;
                self.cur.col = self.line_len(self.cur.line);
            }
        } else if self.cur.col < n {
            self.cur.col += 1;
            while self.cur.col < n && xs[self.cur.col + 1] == xs[self.cur.col] {
                self.cur.col += 1;
            }
        } else if self.cur.col < end {
            self.cur.col = end;
        } else if self.cur.line + 1 < lines.end {
            self.cur.line += 1;
            self.cur.col = 0;
        }
    }

    /// To the end of the current or next word.
    fn word_right(&mut self) {
        self.buf.text(self.cur.line, &mut self.scratch);
        let text = &self.scratch;
        if self.cur.col >= text.len() {
            self.move_col(1);
            return;
        }
        self.cur.col = word_end(text, self.cur.col);
    }

    /// To the start of the current or previous word.
    fn word_left(&mut self) {
        if self.cur.col == 0 {
            self.move_col(-1);
            return;
        }
        self.buf.text(self.cur.line, &mut self.scratch);
        let text = &self.scratch;
        self.cur.col = word_start(text, self.cur.col);
    }

    /// The cells of the widest line from the cursor's to `anchor`: where
    /// the end of a line takes a block's side, past none of its text.
    fn block_width(&mut self, anchor: usize) -> usize {
        let (a, b) = (self.cur.line.min(anchor), self.cur.line.max(anchor));
        (a..=b).map(|i| self.line_width(i)).max().unwrap_or(0)
    }

    /// The cells line `i` takes. Measured, not laid out: a block's
    /// lines may be all the text's, more than the layouts kept.
    fn line_width(&mut self, i: usize) -> usize {
        self.buf.text(i, &mut self.scratch);
        self.geom.layout().width(&self.scratch)
    }

    /// Where a word motion takes a block's side from cell `far`: to the
    /// word's end or start on the cursor's line, or where that line has
    /// no text that way, on the nearest line towards `anchor` that has.
    /// It never leaves the block's lines: with no text left, `far`.
    fn block_word(&mut self, right: bool, anchor: usize, far: usize) -> usize {
        if !right && far == 0 {
            return far;
        }
        let mut line = self.cur.line;
        // Left of a side past every line, the words are the widest's.
        let mut widest = (0, line);
        let from = loop {
            let width = self.line_width(line);
            if width > far || (!right && width == far) {
                break line;
            }
            if width > widest.0 {
                widest = (width, line);
            }
            if line == anchor {
                if right {
                    return far;
                }
                break widest.1;
            }
            line = if anchor > line { line + 1 } else { line - 1 };
        };
        let ln = self.line_layout(from);
        let xs = ln.cells();
        let col = glyph_from(xs, far);
        self.buf.text(from, &mut self.scratch);
        let text = &self.scratch;
        xs[if right {
            word_end(text, col)
        } else {
            word_start(text, col)
        }]
    }

    /// To the blank line after the cursor's run of lines with text, or
    /// from a blank line the next run's; past the last, the end of the
    /// text. A blank line is only whitespace.
    fn paragraph_down(&mut self) {
        let n = self.span().end;
        let mut i = self.cur.line;
        while i < n && self.blank(i) {
            i += 1;
        }
        while i < n && !self.blank(i) {
            i += 1;
        }
        self.cur = if i < n {
            Pos { line: i, col: 0 }
        } else {
            self.end_pos()
        };
    }

    /// To the blank line before the cursor's run of lines with text, or
    /// from a blank line or the end row the previous run's; past the
    /// first, the start of the text.
    fn paragraph_up(&mut self) {
        let first = self.span().start;
        let mut i = self.cur.line + 1;
        while i > first && self.blank(i - 1) {
            i -= 1;
        }
        while i > first && !self.blank(i - 1) {
            i -= 1;
        }
        self.cur = Pos {
            line: i.saturating_sub(1).max(first),
            col: 0,
        };
    }

    fn blank(&mut self, i: usize) -> bool {
        self.buf.text(i, &mut self.scratch);
        self.scratch.iter().all(|c| c.is_whitespace())
    }

    /// To the next of `stops`, ascending, after the cursor's line; past
    /// the last, nowhere. An input with no lines is passed over.
    fn next_stop(&mut self, stops: Vec<usize>) {
        let n = self.buf.len();
        let cur = self.cur.line;
        if let Some(start) = stops.into_iter().find(|&s| s > cur && s < n) {
            self.jump_to_input(start);
        }
    }

    /// To the one of `stops`, ascending, the cursor's line is under, or
    /// from there to the one before it; on the first line, nowhere.
    fn prev_stop(&mut self, stops: Vec<usize>) {
        let cur = self.cur.line;
        let target = stops.into_iter().rfind(|&s| s < cur).unwrap_or(0);
        if target < cur {
            self.jump_to_input(target);
        }
    }

    /// To the first line of the cursor's input, or from there to the
    /// one before's. An input with the screen to itself is left from
    /// any line of it, first being what goes to its own; the first
    /// input has none before it to leave for.
    fn prev_input(&mut self) {
        let stops = self.buf.parts().to_vec();
        if !self.geom.separate {
            return self.prev_stop(stops);
        }
        let first = self.span().start;
        let to = stops.into_iter().rfind(|&s| s < first).unwrap_or(first);
        if to < self.cur.line {
            self.jump_to_input(to);
        }
    }

    /// Where prev_section and next_section stop, ascending: the line each input begins at and
    /// each line that sets a window title.
    fn stops(&self) -> Vec<usize> {
        let mut stops: Vec<usize> = self.buf.parts().to_vec();
        stops.extend_from_slice(self.buf.titles());
        stops.sort_unstable();
        stops
    }

    /// Puts the cursor on `line`, a stop, with the row naming its input,
    /// or the line itself, at the top.
    fn jump_to_input(&mut self, line: usize) {
        self.cur = Pos { line, col: 0 };
        let top = self.with_sep(self.cur);
        self.place_top(top, Clamp::Always);
    }

    /// Puts `line` at the top, or with `sep` the row naming its input,
    /// the cursor where it is.
    pub fn show_from(&mut self, line: usize, sep: bool) {
        if self.buf.is_empty() {
            return;
        }
        let line = line.min(self.buf.len() - 1);
        // Another input's line is not this screen's to show.
        if !self.span().contains(&line) {
            return;
        }
        let p = Pos { line, col: 0 };
        let top = if sep { self.with_sep(p) } else { Row::text(p) };
        self.place_top(top, Clamp::UnlessPastEnd);
    }

    /// Rows the text fills from the top of the screen: the screen's,
    /// unless the text ends on it.
    fn rows_shown(&mut self) -> usize {
        let rows = self.body_rows();
        if rows == 0 || self.buf.is_empty() {
            return 0;
        }
        let mut p = self.top();
        let mut n = 1;
        while n < rows {
            let q = self.next_row(p);
            if q == p {
                break;
            }
            p = q;
            n += 1;
        }
        n
    }

    /// Puts the cursor at the start of the text row `n` rows below the
    /// top of the screen. A row naming an input gives way to the text
    /// row after it, or before it on the bottom row.
    fn screen_row(&mut self, n: usize) {
        let rows = self.body_rows();
        if rows == 0 || self.buf.is_empty() {
            return;
        }
        let mut p = self.top();
        for _ in 0..n {
            p = self.next_row(p);
        }
        if p.col.is_none() && n + 1 >= rows {
            p = self.prev_row(p);
        }
        if p.col.is_none() {
            p = self.next_row(p);
        }
        self.cur = p.pos();
    }

    /// The position drawn at a screen cell: `y` rows down from `top`,
    /// stopping at the buffer's last row; the char whose cells hold `x`,
    /// or the newline past the row's end. A separator row is the line
    /// below, at the same column. A cell of the line numbers is the
    /// row's nearest.
    pub fn cell_pos(&mut self, x: usize, y: usize) -> Pos {
        // Not clamped to the text area: a cell past wrap_width is past
        // the row's text.
        let x = self
            .geom
            .text_area()
            .col(x)
            .min(self.geom.cols.saturating_sub(1));
        if self.buf.is_empty() {
            return Pos::default();
        }
        let p = self.screen_row_at(y).pos();
        let ln = self.line_layout(p.line);
        if p.col >= ln.cells().len() {
            return p;
        }
        let (row, _) = ln.pos(p.col);
        Pos {
            line: p.line,
            col: ln.col(row, self.held().cell(x, self.xoff)),
        }
    }

    /// Whether the screen's row `y` is past the text's last.
    pub fn below_text(&mut self, y: usize) -> bool {
        y > 0 && self.screen_row_at(y) == self.screen_row_at(y - 1)
    }

    /// The selection; `None` when there is no anchor or it equals the
    /// cursor.
    pub fn selection(&mut self) -> Option<Selection> {
        if !self.has_selection() {
            return None;
        }
        let (start, mut end) = self.ends()?;
        let n = self.line_len(end.line);
        if self.block {
            end.col = end.col.min(n);
            // Each end's cell in its own line.
            let cell = |v: &mut TextView, p: Pos| {
                let ln = v.line_layout(p.line);
                let xs = ln.cells();
                xs[p.col.min(xs.len() - 1)]
            };
            let cells = match self.kept() {
                Some((_, near, far)) => (near.min(far), near.max(far)),
                _ => {
                    let (x, y) = (cell(self, start), cell(self, end));
                    (x.min(y), x.max(y))
                }
            };
            return Some(Selection {
                start,
                end,
                newline: false,
                block: Some(Block {
                    cells,
                    layout: self.geom.layout(),
                }),
            });
        }
        // Past its line's newline: the end row.
        let newline = end.col > n;
        end.col = end.col.min(n);
        Some(Selection {
            start,
            end,
            newline,
            block: None,
        })
    }

    /// Whether anything is selected: an anchor apart from the cursor.
    #[inline]
    pub fn has_selection(&self) -> bool {
        // A dragged block of one row has both ends at one char.
        let dragged = matches!(self.kept(), Some((_, near, far)) if near != far);
        self.ends()
            .is_some_and(|(start, end)| start != end || dragged)
    }

    /// The anchor and the cursor, the earlier first. One on an
    /// input's end row, the other in a later input, is past that
    /// input's newline: at the next one's first line.
    fn ends(&self) -> Option<(Pos, Pos)> {
        let a = self.anchor?;
        let (mut start, end) = (a.min(self.cur), a.max(self.cur));
        if !self.block
            && start.line < end.line
            && self.last_newline(start.line)
            && start.col > self.buf.line(start.line).text.len()
        {
            start = Pos {
                line: start.line + 1,
                col: 0,
            };
        }
        Some((start, end))
    }

    /// Whether the selection holds no text: a block where no line of it
    /// reaches.
    pub fn selects_nothing(&mut self) -> bool {
        let Some(s) = self.selection().filter(|s| s.block.is_some()) else {
            return false;
        };
        let Some((from, to)) = s.block.map(|b| b.cells) else {
            return false;
        };
        // The first line with text ends the look: a copy must not read
        // its block twice.
        (s.start.line..=s.end.line).all(|line| {
            let ln = self.line_layout(line);
            let xs = ln.cells();
            glyph_from(xs, from) == glyph_from(xs, to)
        })
    }

    /// Whether toggle_selection is on: every motion extends.
    pub fn selecting(&self) -> bool {
        self.selecting
    }

    /// The whole text as a selection; `None` with no text.
    pub fn whole(&mut self) -> Option<Selection> {
        let last = self.buf.len().checked_sub(1)?;
        let n = self.line_len(last);
        Some(Selection {
            start: Pos::default(),
            end: Pos { line: last, col: n },
            newline: self.last_newline(last),
            block: None,
        })
    }

    /// Whether there is an anchor: a selection, or one a motion shrank
    /// to nothing, which the next may take past the anchor.
    pub fn anchored(&self) -> bool {
        self.anchor.is_some()
    }

    /// Anchors the selection at the cursor if there is none, so a
    /// motion extends it.
    pub fn extend(&mut self) {
        self.anchor.get_or_insert(self.cur);
    }

    /// Extends the selection through the char at `to` when it is at or
    /// past the anchor, and to it when before, as a Shift+click does:
    /// the anchor is a place between chars, as Shift with an arrow key
    /// leaves it. Anchors at the cursor with no selection. The view does
    /// not scroll: the pointer is on screen, and the text must not move
    /// under it.
    pub fn extend_through(&mut self, to: Pos) {
        self.whole_unit = None;
        self.block_cells = None;
        self.extend();
        self.cur = to;
        if self.anchor.is_some_and(|a| to >= a) {
            self.move_col(1);
        }
    }

    /// Selects from the char at `from` through the one at `to`, either
    /// way round, as a drag does: both are held, and the cursor lands at
    /// `to`'s far side, after it when it is the later. The view does not
    /// scroll, as in `extend_through`.
    pub fn select_through(&mut self, from: Pos, to: Pos) {
        self.whole_unit = None;
        self.cur = from.max(to);
        self.move_col(1);
        let past = self.cur;
        (self.anchor, self.cur) = if to < from {
            (Some(past), to)
        } else {
            (Some(from), past)
        };
    }

    /// Anchors the selection at the end of `whole`, a word or line just
    /// selected from its start to its end, when a motion heads `backward`
    /// of it: the motion then extends it rather than shrinking it from
    /// its end. Such a selection has no direction until a motion gives it
    /// one. The cursor goes to its start if it is still at its end.
    fn face(&mut self, whole: (Pos, Pos), backward: bool) {
        let (start, end) = whole;
        if backward && self.anchor == Some(start) {
            self.anchor = Some(end);
            if self.cur == end {
                self.cur = start;
            }
        }
    }

    /// Clears the selection, unless toggle_selection is on.
    pub(super) fn drop(&mut self) {
        if !self.selecting {
            self.anchor = None;
            self.whole_unit = None;
            self.block = false;
        }
    }

    /// Clears the selection and ends toggle_selection.
    pub fn deselect(&mut self) {
        self.anchor = None;
        self.selecting = false;
        self.whole_unit = None;
        self.block = false;
        self.block_cells = None;
    }

    /// Selects the whole text. The view stays: the cursor goes to the end,
    /// off screen if it must.
    pub fn select_all(&mut self) {
        self.anchor = Some(Pos {
            line: self.span().start,
            col: 0,
        });
        self.cur = self.end_pos();
        self.whole_unit = None;
        self.block = false;
    }

    /// Clears a selection for a plain arrow key, the cursor put at the
    /// selection's start for Left or Up and at its end for Right or Down;
    /// whether that was the whole move, as for Left and Right.
    fn collapse(&mut self, m: Motion) -> bool {
        let Some((mut start, mut end)) = self.ends().filter(|_| self.has_selection()) else {
            return false;
        };
        // A block's start and end are its corners, whichever were dragged.
        if let Some((from, to)) = self
            .selection()
            .filter(|_| self.block)
            .and_then(|s| s.block.map(|b| b.cells))
        {
            let col = |v: &mut TextView, line: usize, x: usize| {
                let ln = v.line_layout(line);
                let xs = ln.cells();
                glyph_from(xs, x)
            };
            start.col = col(self, start.line, from);
            end.col = col(self, end.line, to);
        }
        let (to, done) = match m {
            Motion::Left => (start, true),
            Motion::Right => (end, true),
            Motion::Up => (start, false),
            Motion::Down => (end, false),
            _ => return false,
        };
        self.anchor = None;
        self.whole_unit = None;
        self.block = false;
        self.block_cells = None;
        self.cur = to;
        done
    }

    /// Clears the selection and ends toggle_selection; with no selection, the
    /// search highlight.
    pub fn clear_selection(&mut self) {
        if self.anchor.is_some() {
            self.deselect();
        } else {
            self.highlight = false;
        }
    }

    /// Starts a selection that motions extend; again, ends it.
    pub fn toggle_selection(&mut self) {
        if self.selecting {
            self.deselect();
        } else {
            self.selecting = true;
            self.extend();
        }
    }

    /// Makes the selection a block, the cells between the anchor's and
    /// the cursor's on each of its lines; again, the run of text between
    /// them. With none, starts a block that motions extend.
    pub fn toggle_block_selection(&mut self) {
        if self.anchor.is_none() {
            self.selecting = true;
            self.extend();
        }
        self.block = !self.block;
        self.block_cells = None;
        self.whole_unit = None;
        if let (true, Some(a)) = (self.block, self.anchor) {
            let cell = |v: &mut TextView, p: Pos| {
                let ln = v.line_layout(p.line);
                let xs = ln.cells();
                xs[p.col.min(xs.len() - 1)]
            };
            let cur = self.cur;
            let (near, far) = (cell(self, a), cell(self, cur));
            self.keep(a, near, far);
        }
    }

    /// Whether the selection is a block.
    pub fn in_block(&self) -> bool {
        self.block
    }

    /// The cells the selection names as columns, from the first up to
    /// the second: a block's, or those of part of one line. `None` for
    /// whole lines and a selection over several.
    pub fn selected_cells(&mut self) -> Option<(usize, usize)> {
        let s = self.selection()?;
        if let Some(b) = s.block {
            return Some(b.cells);
        }
        let whole = s.start.col == 0 && s.end.col >= self.line_len(s.start.line);
        if s.start.line != s.end.line || s.newline || whole {
            return None;
        }
        let ln = self.line_layout(s.start.line);
        let xs = ln.cells();
        Some((xs[s.start.col], xs[s.end.col]))
    }

    /// The cell of its line under screen cell `x`, `y`, which may be
    /// past the line's end.
    fn cell_at(&mut self, x: usize, y: usize) -> usize {
        let x = (self.geom.text_area().col(x)).min(self.geom.cols.saturating_sub(1));
        if self.geom.mode == Mode::NoWrap {
            return self.held().cell(x, self.xoff);
        }
        if self.buf.is_empty() {
            return x;
        }
        let p = self.screen_row_at(y).pos();
        let ln = self.line_layout(p.line);
        let xs = ln.cells();
        xs[p.col.min(xs.len() - 1)] + x
    }

    /// Notes the cell a press at screen cell `x`, `y` is on, for a
    /// block dragged from it.
    pub fn press_cell(&mut self, x: usize, y: usize) {
        self.press_cell = self.cell_at(x, y);
    }

    /// Makes the selection a drag from the char at `from` to the one at
    /// `to` a block when `at` is the screen cell it reached, as x and y,
    /// else a run of text. The block holds the cells from the pressed
    /// one through that one, past the end of a short line or inside a
    /// tab too, and keeps them while motions take it up and down. Its
    /// anchor and cursor are its corners, so any other motion extends
    /// it as it does a block made with keys.
    pub fn drag_block(&mut self, at: Option<(usize, usize)>, from: Pos, to: Pos) {
        self.block = at.is_some();
        self.block_cells = None;
        let Some((x, y)) = at else {
            return;
        };
        let (a, b) = (self.press_cell, self.cell_at(x, y));
        // The far side of each end's cell is the cell after it.
        let (near, far) = if b < a { (a + 1, b) } else { (a, b + 1) };
        let corner = |v: &mut TextView, line: usize, cell: usize| {
            let ln = v.line_layout(line);
            let xs = ln.cells();
            Pos {
                line,
                col: glyph_from(xs, cell),
            }
        };
        self.anchor = Some(corner(self, from.line, near));
        self.cur = corner(self, to.line, far);
        if let Some(at) = self.anchor {
            self.keep(at, near, far);
        }
    }

    /// `block_through` the cell the last press was on, in `line`: where
    /// the press was before it hid the cursor, which can move the rows.
    pub fn block_through_press(&mut self, line: usize) {
        self.block_to(line, self.press_cell);
    }

    /// Makes the selection a block from its anchor through the screen
    /// cell at `x`, `y` when that is at or past the anchor's cell, and to
    /// it when before, as a Shift+click with Alt does. Anchors at the
    /// cursor with no selection. The view does not scroll, as in
    /// `extend_through`.
    pub fn block_through(&mut self, x: usize, y: usize) {
        let (line, cell) = (self.cell_pos(x, y).line, self.cell_at(x, y));
        self.block_to(line, cell);
    }

    fn block_to(&mut self, line: usize, cell: usize) {
        self.whole_unit = None;
        let at = *self.anchor.get_or_insert(self.cur);
        let near = match self.kept() {
            Some((_, near, _)) => near,
            None => {
                let ln = self.line_layout(at.line);
                let xs = ln.cells();
                xs[at.col.min(xs.len() - 1)]
            }
        };
        let far = if cell < near { cell } else { cell + 1 };
        let ln = self.line_layout(line);
        let col = glyph_from(ln.cells(), far);
        self.cur = Pos { line, col };
        self.block = true;
        self.keep(at, near, far);
    }

    /// Selects the word around the cursor, if it is on one.
    pub fn select_word(&mut self) {
        self.buf.text(self.cur.line, &mut self.scratch);
        let Some((i, j)) = word_at(&self.scratch, self.cur.col) else {
            return;
        };
        self.anchor = Some(Pos {
            line: self.cur.line,
            col: i,
        });
        self.cur.col = j;
        self.block = false;
        self.whole_unit = self.anchor.map(|a| (a, self.cur));
    }

    /// Selects the cursor's line with its newline, as Shift+Down from
    /// its start would; the last line to its end.
    pub fn select_line(&mut self) {
        self.anchor = Some(Pos {
            line: self.cur.line,
            col: 0,
        });
        self.cur = if self.cur.line + 1 < self.span().end {
            Pos {
                line: self.cur.line + 1,
                col: 0,
            }
        } else {
            self.end_pos()
        };
        self.whole_unit = self.anchor.map(|a| (a, self.cur));
    }

    /// Where the cursor and the view are, for `''` or a mark to come
    /// back to.
    pub(super) fn here(&mut self) -> Jump {
        let top = self.top();
        Jump {
            spot: self.spot(self.cur.line),
            col: self.cur.col,
            top: self.spot(top.line),
            top_col: top.col,
            xoff: self.xoff,
            shown: self.cursor_visible(),
        }
    }

    /// The line `j` is on in the text as it is now, kept in its input.
    pub(super) fn jump_line(&self, j: &Jump) -> usize {
        j.spot.kept(&self.buf).min(self.buf.len() - 1)
    }

    /// Whether `''` has a place to go back to.
    pub fn jumped(&self) -> bool {
        self.jumped.is_some()
    }

    /// Makes `from` the place `''` goes back to, if the cursor left it.
    pub(super) fn jumped_from(&mut self, from: Jump) {
        let was = Pos {
            line: from.spot.line(&self.buf),
            col: from.col,
        };
        if self.cur != was {
            self.jumped = Some(from);
        }
    }

    /// Swaps the cursor and the view with the place the last jump left
    /// from; whether the cursor was on screen there.
    fn back(&mut self) -> bool {
        let Some(j) = self.jumped.take() else {
            return true;
        };
        self.jumped = Some(self.here());
        self.restore(j)
    }

    /// Marks the cursor's place, and the view's, as `c`, and gives the
    /// letters of the marks it replaced on that line.
    pub fn put_mark(&mut self, c: char) -> Vec<char> {
        let j = self.here();
        let mut gone = match self.buf.is_empty() {
            true => mem::take(&mut self.marks).into_keys().collect(),
            false => self.clear_line_marks(self.jump_line(&j)),
        };
        gone.retain(|&g| g != c);
        self.marks.insert(c, j);
        gone
    }

    /// Marks `p` as `c`, with the view a jump there leaves: the cursor's
    /// row centered. The cursor and the view stay. Gives the letters
    /// of the marks it replaced, as `put_mark` does.
    pub fn put_mark_at(&mut self, c: char, p: Pos) -> Vec<char> {
        let was = (self.cur, self.top, self.xoff);
        self.cur = p;
        self.center_cursor_row();
        self.scroll_to_cursor();
        let gone = self.put_mark(c);
        (self.cur, self.top, self.xoff) = was;
        gone
    }

    /// The letter m and Enter marks `line` as: its own mark's, so marking
    /// it again keeps the letter, or the first free, a to z, then A to Z.
    pub fn free_mark(&self, line: usize) -> Option<char> {
        let lines = self.mark_lines();
        if let Some(&(_, c)) = lines.iter().find(|&&(l, _)| l == line) {
            return Some(c);
        }
        ('a'..='z').chain('A'..='Z').find(|c| !self.has_mark(*c))
    }

    pub fn has_mark(&self, c: char) -> bool {
        self.marks.contains_key(&c)
    }

    /// Removes mark `c`; false if there was none.
    pub fn clear_mark(&mut self, c: char) -> bool {
        self.marks.remove(&c).is_some()
    }

    /// Removes every mark and says how many there were.
    pub fn clear_marks(&mut self) -> usize {
        mem::take(&mut self.marks).len()
    }

    /// Removes the marks on `line` and gives their letters.
    pub fn clear_line_marks(&mut self, line: usize) -> Vec<char> {
        let on: Vec<char> = (self.mark_lines().into_iter())
            .filter(|&(l, _)| l == line)
            .map(|(_, c)| c)
            .collect();
        for c in &on {
            self.marks.remove(c);
        }
        on
    }

    /// The marks' lines, as going to them would find them, with their
    /// letters, ascending.
    pub fn mark_lines(&self) -> Vec<(usize, char)> {
        if self.buf.is_empty() {
            return Vec::new();
        }
        let mut lines: Vec<(usize, char)> = (self.marks.iter())
            .map(|(&c, j)| (self.jump_line(j), c))
            .collect();
        lines.sort_unstable();
        lines
    }

    /// Puts the cursor and the view where `j` had them; whether the
    /// cursor was on screen there.
    fn restore(&mut self, j: Jump) -> bool {
        self.xoff = j.xoff;
        if self.buf.is_empty() {
            self.cur = Pos::default();
            self.top = Row::sep(0);
            return j.shown;
        }
        let line = self.jump_line(&j);
        self.cur = self.clamped(Pos { line, col: j.col });
        self.place_top(
            Row {
                line: j.top.kept(&self.buf),
                col: j.top_col,
            },
            Clamp::UnlessPastEnd,
        );
        j.shown
    }

    /// Scrolls a view-led view by `m`, no further than its ends: a row,
    /// a page, to the ends; Left and Right a step, the line keys to the
    /// sides. A motion to a screen row, an input or a position moves
    /// nothing.
    fn scroll_by(&mut self, m: Motion) {
        let n = self.buf.len() as isize;
        let page = self.page_rows(Paging::View) as isize;
        let half = self.half_page_rows(Paging::View) as isize;
        match m {
            Motion::Up => self.scroll_within(-1),
            Motion::Down => self.scroll_within(1),
            Motion::PageUp => self.scroll_within(-page),
            Motion::PageDown => self.scroll_within(page),
            Motion::HalfPageUp => self.scroll_within(-half),
            Motion::HalfPageDown => self.scroll_within(half),
            Motion::First => self.scroll_within(-n),
            Motion::Last => self.scroll_within(n),
            Motion::Left | Motion::WordLeft => self.scroll_sideways_within(-SIDE_STEP),
            Motion::Right | Motion::WordRight => self.scroll_sideways_within(SIDE_STEP),
            Motion::LineStart => {
                let w = self.width() as isize;
                self.scroll_sideways_within(-w);
            }
            Motion::LineEnd => {
                let w = self.width() as isize;
                self.scroll_sideways_within(w);
            }
            Motion::ScreenTop
            | Motion::ScreenMiddle
            | Motion::ScreenBottom
            | Motion::ParagraphUp
            | Motion::ParagraphDown
            | Motion::PrevInput
            | Motion::NextInput
            | Motion::PrevStop
            | Motion::NextStop
            | Motion::Input(_)
            | Motion::Back
            | Motion::Mark(_)
            | Motion::To(_)
            | Motion::Goto(_) => {}
        }
    }

    /// Moves the view `n` rows (negative is up), down no further than
    /// brings the last row to the bottom; already past that, a scroll
    /// down stays put. With `scroll_past_end`, down no further than
    /// the last row at the top. The cursor keeps its place, hidden
    /// while off screen: the next motion brings the view back to it.
    /// A view-led view scrolls within its text.
    pub fn scroll(&mut self, n: isize) {
        if self.lead == Lead::View {
            return self.scroll_within(n);
        }
        if self.geom.rows == 0 || self.buf.is_empty() {
            return;
        }
        let was = self.top();
        let mut top = was;
        // A top down takes a row off the screen's top, and a top up
        // brings one on: the pinned lines are skipped, as they show
        // either way.
        for _ in 0..n.max(0) {
            let next = self.top_down(top);
            if next == top {
                break;
            }
            top = next;
        }
        if n > 0 {
            // Not back past where the scroll started.
            top = self.settle(top, Clamp::UnlessPastEnd).max(was);
        }
        for _ in n..0 {
            top = self.top_up(top);
        }
        self.top = top;
    }

    /// Brings the row holding `p` to the top, stopping at the last
    /// screenful; a view-led view brings `p`'s line. The cursor keeps
    /// its place, as `scroll` leaves it.
    pub fn scroll_to(&mut self, p: Pos) {
        if self.lead == Lead::View {
            let n = p.line as isize - self.top.line as isize;
            return self.scroll_within(n);
        }
        if self.geom.rows == 0 || self.buf.is_empty() {
            return;
        }
        let top = self.snap(self.with_sep(p));
        // The thumb at the track's bottom is the last screenful.
        self.place_top(top, Clamp::Always);
    }

    /// Moves the view `n` columns (negative is left), no further right
    /// than brings the widest row on screen and its newline to the right
    /// edge; already past that, after scrolling down to narrower rows, a
    /// right tick stays put rather than turn back. Wrapped, nothing is
    /// off screen to the side. The cursor keeps its place, hidden while
    /// off screen: the next motion brings the view back to it. A
    /// view-led view scrolls within its text.
    pub fn scroll_sideways(&mut self, n: isize) {
        if self.lead == Lead::View {
            return self.scroll_sideways_within(n);
        }
        let l = self.geom.layout();
        let rows = self.body_rows();
        if l.mode != Mode::NoWrap || l.width == 0 || rows == 0 || self.buf.is_empty() {
            return;
        }
        self.top = self.top();
        // A row a line.
        let last = (self.top.line + rows).min(self.span().end);
        let pinned = match self.shown_pins() {
            Some(h) => h.first.line..h.end.line,
            None => 0..0,
        };
        let widest = (self.top.line..last)
            .chain(pinned)
            .map(|i| self.line_layout(i).cells().last().copied().unwrap_or(0) + 1)
            .max()
            .unwrap_or(0) as isize;
        let xoff = self.xoff as isize;
        let hi = (widest - l.width as isize).max(xoff).max(0);
        self.xoff = (xoff + n).clamp(0, hi) as usize;
    }

    /// Moves the view `n` rows, no further than the last page; each
    /// line is a row, the mode being `NoWrap`. The cursor is kept on
    /// screen: scrolled off, it moves to the edge row.
    pub(super) fn scroll_within(&mut self, n: isize) {
        let rows = self.geom.rows;
        let last = self.buf.len().saturating_sub(rows) as isize;
        let line = (self.top.line as isize + n).clamp(0, last) as usize;
        self.top = Row::text(Pos { line, col: 0 });
        if self.cur.line < line {
            self.cur = Pos { line, col: 0 };
        } else if self.cur.line >= line + rows {
            self.cur = Pos {
                line: (line + rows).saturating_sub(1),
                col: 0,
            };
        }
    }

    /// Moves the view `n` columns, no further than brings the widest
    /// line's end to the right edge.
    pub(super) fn scroll_sideways_within(&mut self, n: isize) {
        let last = self.width().saturating_sub(self.geom.cols) as isize;
        self.xoff = (self.xoff as isize + n).clamp(0, last) as usize;
    }

    /// The widest line, in cells.
    fn width(&mut self) -> usize {
        (0..self.buf.len())
            .map(|i| *self.line_layout(i).cells().last().unwrap_or(&0))
            .max()
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_chars() {
        for c in ['a', 'Z', '7', '١', '３', '_', 'é', '\u{301}', 'ß'] {
            assert!(is_word(c), "{c:?}");
        }
        for c in [' ', '-', '.', '/', '\u{200d}', '\u{200b}'] {
            assert!(!is_word(c), "{c:?}");
        }
    }

    #[test]
    fn word_at_joins_punctuation() {
        let at = |s: &str, col| {
            let t: Vec<char> = s.chars().collect();
            word_at(&t, col).map(|(i, j)| t[i..j].iter().collect::<String>())
        };
        assert_eq!(at("see a/b/c, end.", 7).as_deref(), Some("a/b/c"));
        assert_eq!(at("see a/b/c, end.", 5).as_deref(), Some("a/b/c"));
        assert_eq!(at("see a/b/c, end.", 11).as_deref(), Some("end"));
        assert_eq!(at("see a/b/c, end.", 9), None);
        assert_eq!(at("see a/b/c, end.", 14), None);
        assert_eq!(at("std::fs::read(x)", 0).as_deref(), Some("std::fs::read"));
        assert_eq!(at("std::fs::read(x)", 14).as_deref(), Some("x"));
        assert_eq!(at("\"a/b\" -> c", 1).as_deref(), Some("a/b"));
        assert_eq!(at("\"a/b\" -> c", 0), None);
        assert_eq!(at("\"a/b\" -> c", 6), None);
        assert_eq!(at("foo='bar'", 5).as_deref(), Some("bar"));
        assert_eq!(at("foo='bar'", 0).as_deref(), Some("foo"));
    }
}
