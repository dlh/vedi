//! The scrollbar: a column right of the text, kept from it, with a
//! thumb where the view is in the text while it does not fit, a mark
//! where each input after the first begins, a dot where the search
//! matches and its letter where m marked. Button 1 on the track jumps there; on the thumb, or after
//! the jump, dragging moves the view as far as the pointer moved.

use crate::app::App;
use crate::app::text_view::Shown;
use crate::app::views::Role;
use crate::text::buffer::Pos;
use crate::view::screen::{Grid, Terminal};
use crate::view::style::{Attrs, Color, Element, Style};

/// The thumb's least height, track allowing: one row reads as a mark.
const MIN_THUMB: usize = 2;

/// Input marks on more than one row in this many crowd the track.
const CROWD: usize = 3;

/// The inputs' first lines to mark on a track `rows` high over `total`
/// lines: each one's, or when those crowd the track, only the start of
/// the input holding line `at` and of the one after it, and neither
/// when that input's last line is on the row its first is: a mark there
/// says no more than the cursor's does.
fn starts(parts: &[usize], at: usize, rows: usize, total: usize) -> &[usize] {
    // Line 0 starts the text, which the track's top shows, and an
    // empty last input starts past the track's end.
    let row = |l: usize| l * rows / total.max(1);
    let mut marked = 0;
    let mut last = None;
    let mut inner = parts.iter().filter(|&&l| l > 0 && l < total);
    let crowded = inner.any(|&l| {
        if last != Some(row(l)) {
            last = Some(row(l));
            marked += 1;
        }
        marked * CROWD > rows
    });
    if !crowded {
        return parts;
    }
    let next = parts.partition_point(|&l| l <= at);
    let start = next.checked_sub(1).map_or(0, |i| parts[i]);
    let end = parts.get(next).map_or(total, |&l| l.min(total));
    if row(start) == row(end.saturating_sub(1).max(start)) {
        return &[];
    }
    &parts[next.saturating_sub(1)..(next + 1).min(parts.len())]
}

/// The part of the text on screen, in lines from the top: a wrapped
/// line counts the share of its chars above or on screen.
#[derive(Copy, Clone, PartialEq, Debug)]
pub(super) struct Span {
    pub start: f64,
    pub end: f64,
    pub total: f64,
}

impl Span {
    /// Whether the screen shows the whole text.
    fn fits(&self) -> bool {
        self.start <= 0.0 && self.end >= self.total
    }

    /// The lines the text scrolls through: those not on screen.
    fn room(&self) -> f64 {
        self.total - (self.end - self.start)
    }

    /// Lines per track row, the track spanning the lines evenly.
    fn per_row(&self, rows: usize) -> f64 {
        self.total / rows as f64
    }

    /// The thumb's rows `[a, b)` on a track `rows` high: those the
    /// screen's share of the text falls on, the track spanning the
    /// lines evenly, so a mark for a line on screen is on the thumb and
    /// the marks stay put as it moves. It has at least two rows, track
    /// allowing, and leaves one free, at the end with more text off
    /// screen. A first or last line wrapping past the screen leaves the
    /// top or bottom row free until its start or end shows, for a press
    /// there to bring.
    pub(super) fn thumb(&self, rows: usize) -> (usize, usize) {
        let at = |l: f64| l * rows as f64 / self.total;
        let most = rows.saturating_sub(1).max(1);
        let least = MIN_THUMB.min(most);
        let top = usize::from(self.start > 0.0 && self.start < 1.0);
        let bottom = if self.end < self.total && self.end > self.total - 1.0 {
            most
        } else {
            rows
        };
        let mut b = (at(self.end).ceil() as usize)
            .max(top + least)
            .clamp(least, bottom);
        let mut a = (at(self.start) as usize).max(top).min(b - least);
        if b - a > most {
            if self.start < self.total - self.end {
                b = a + most;
            } else {
                a = b - most;
            }
        }
        (a, b)
    }

    /// Where a press on track row `y` of `rows` puts the view: the
    /// row's lines mid-screen, the first and last rows the text's start
    /// and end.
    fn start_at(&self, y: usize, rows: usize) -> Place {
        if y == 0 {
            Place::Lines(0.0)
        } else if y + 1 >= rows {
            Place::End
        } else {
            self.place((y as f64 + 0.5) * self.per_row(rows) - (self.end - self.start) / 2.0)
        }
    }

    /// Where motion to track row `y` of `rows` puts a view grabbed on
    /// row `from` with its start at `start`: as many rows of the track
    /// on as the pointer moved, so back on `from` it is where it was.
    /// Otherwise the track's first and last rows are the start and end.
    fn dragged(&self, start: f64, from: usize, y: usize, rows: usize) -> Place {
        if y == from {
            self.place(start)
        } else if y == 0 {
            Place::Lines(0.0)
        } else if y + 1 == rows {
            Place::End
        } else {
            let by = y as f64 - from as f64;
            self.place(start + by * self.per_row(rows))
        }
    }

    /// The start, in lines, a press on track row `y` of `rows` gives:
    /// as it is on the thumb, and off it where `start_at` puts it.
    pub(super) fn press_start(&self, y: usize, rows: usize) -> f64 {
        let (a, b) = self.thumb(rows);
        match (a..b).contains(&y) {
            true => self.start,
            false => self.lines(self.start_at(y, rows)),
        }
    }

    /// The start, in lines, `dragged` gives.
    pub(super) fn drag_start(&self, start: f64, from: usize, y: usize, rows: usize) -> f64 {
        self.lines(self.dragged(start, from, y.min(rows - 1), rows))
    }

    fn lines(&self, place: Place) -> f64 {
        match place {
            Place::End => self.room(),
            Place::Lines(s) => s,
        }
    }

    /// `start` lines down, the end at or past the room the text has.
    fn place(&self, start: f64) -> Place {
        if start >= self.room() {
            Place::End
        } else {
            Place::Lines(start.max(0.0))
        }
    }
}

/// Button 1 on the bar: where it went down, and the view then.
#[derive(Copy, Clone, Debug)]
struct Grab {
    y: usize,
    /// The row the drag last reached.
    at: usize,
    /// The view's start, in lines.
    start: f64,
    span: Span,
    rows: usize,
}

/// Where a scrub puts the view.
#[derive(Copy, Clone, PartialEq, Debug)]
enum Place {
    /// This many lines down, a wrapped line's share counted by chars.
    Lines(f64),
    /// The last screenful.
    End,
}

/// Where the bar was drawn, and what holds it.
#[derive(Default)]
pub(super) struct Bar {
    /// The span, the track's height and its column as last drawn,
    /// while drawn.
    drawn: Option<(Span, usize, usize)>,
    /// Set by a press on the bar, for the drag after.
    grab: Option<Grab>,
}

/// `m`'s color as the glyph's on a cell styled `under`: its background
/// where `under` reverses the colors, so the thumb's mark still shows it.
pub(super) fn mark(m: Style, under: Style) -> Style {
    let st = m.over(under);
    if under.attrs.contains(Attrs::REVERSE) && m.fg != Color::Default {
        Style {
            fg: under.fg,
            bg: m.fg,
            ..st
        }
    } else {
        st
    }
}

impl<T: Terminal> App<T> {
    /// Draws the bar on the text rows when the text does not fit or has
    /// marks; `end` is the place after the last row drawn. Each input
    /// after the first marks the row its first line falls on, the track
    /// spanning the lines evenly; when the marks crowd the track, only
    /// the cursor's input and the next mark theirs, and neither when
    /// they share a row. A row holding a
    /// highlighted match shows a dot, on the thumb too, in place of an
    /// input's mark; the & list, all matches, has none. A row holding a line m marked shows the
    /// mark's letter instead, the first line's; in the list, of the
    /// marked lines listed. Marks keep the bar, thumbless, when the
    /// text fits, each letter then beside its line. The cursor's row
    /// shows a ▌ over a dot, a ▛ where an input starts, or a letter,
    /// the cursor's line's ahead of the row's others, in a color for
    /// both; each other row the selection covers, a ▌ or ▛ in its own.
    /// It takes the wrap_width guide's column, when there is one, rather
    /// than keep to the screen's edge, apart from the text by the
    /// screen's width.
    pub(super) fn draw_scrollbar(&mut self, g: &mut Grid, end: Option<Pos>) {
        self.bar.drawn = None;
        let role = self.views.role();
        let mut marked = match role {
            Role::List => self.listed_marks(),
            _ if role.has_marks() => self.views.shown.mark_lines(),
            _ => Vec::new(),
        };
        // The track is the lines the view scrolls through: an input
        // with the screen to itself has it too.
        let lines = self.views.shown.span();
        marked.retain(|(l, _)| lines.contains(l));
        // Copied: `self.views` is borrowed mutably below.
        let theme = self.theme();
        let v = &mut self.views.shown;
        let cur = role.bar_cursor().then(|| v.cursor().line);
        let cur_mark = (marked.iter())
            .find(|&&(l, _)| Some(l) == cur)
            .map(|&(_, c)| c);
        // The lines a ▌ covers: the selection's, with the cursor's even
        // where the selection ends at its line's start.
        let lit = cur.map(|c| match v.selection() {
            Some(s) => s.start.line.min(c)..(s.start.line + s.lines()).max(c + 1),
            None => c..c + 1,
        });
        let lit_line = |l: usize| lit.as_ref().is_some_and(|r| r.contains(&l));
        let rows = v.rows();
        let Some(end) = end else {
            return;
        };
        if !self.settings.scrollbar || rows < MIN_THUMB || g.width() < 2 {
            return;
        }
        let top = v.top();
        let held = self.mouse.on_bar();
        let span = Span {
            start: v.lines_to(top.pos()) - lines.start as f64,
            end: v.lines_to(end) - lines.start as f64,
            total: lines.len() as f64,
        };
        // Text that fits keeps the bar for its marks, with no thumb and
        // nothing to scroll.
        let fits = span.fits();
        if fits && marked.is_empty() {
            return;
        }
        let (a, b) = if fits { (0, 0) } else { span.thumb(rows) };
        let geom = v.geometry();
        let x = geom
            .guide_col()
            .map_or(g.width() - 1, |c| geom.text_area().grid_col(c));
        let thumb = if held {
            theme[Element::ScrollbarThumbHeld]
        } else {
            theme[Element::ScrollbarThumb]
        };
        // The whole text is on screen, so a letter or dot goes beside
        // its line's first row.
        let beside = fits.then(|| {
            let mut letters = Vec::with_capacity(rows);
            let mut walk = v.shown_rows();
            while let Some(row) = walk.next(v) {
                letters.push(match row {
                    Shown::Text(r) if r.seg == 0 => (
                        (marked.iter())
                            .find(|&&(l, _)| l == r.line)
                            .map(|&(_, c)| c),
                        Some(r.line) == cur,
                        lit_line(r.line),
                        Some(r.line),
                    ),
                    _ => (None, false, false, None),
                });
            }
            letters
        });
        let found = role.bar_matches().then(|| v.match_lines()).flatten();
        let buf = v.buf();
        let total = lines.len();
        let parts = match lines.len() == buf.len() {
            true => starts(buf.parts(), cur.unwrap_or(top.pos().line), rows, total),
            false => &[],
        };
        for y in 0..rows {
            let lo = lines.start + (y * total).div_ceil(rows);
            let hi = lines.start + ((y + 1) * total).div_ceil(rows);
            let holds = |lines: &[usize], lo: usize| {
                let i = lines.partition_point(|&l| l < lo);
                lines.get(i).is_some_and(|&l| l < hi)
            };
            let mut st = if (a..b).contains(&y) {
                thumb
            } else {
                theme[Element::ScrollbarTrack]
            };
            let (letter, on_cur, here, found) = match &beside {
                Some(b) => {
                    let (letter, on_cur, here, line) =
                        b.get(y).copied().unwrap_or((None, false, false, None));
                    let found = found
                        .zip(line)
                        .is_some_and(|(f, l)| f.binary_search(&l).is_ok());
                    (letter, on_cur, here, found)
                }
                None => {
                    let on_cur = cur.is_some_and(|l| (lo..hi).contains(&l));
                    let here = lit.as_ref().is_some_and(|r| r.start < hi && lo < r.end);
                    let first = || {
                        let i = marked.partition_point(|&(l, _)| l < lo);
                        (marked.get(i).filter(|&&(l, _)| l < hi)).map(|&(_, c)| c)
                    };
                    let found = found.is_some_and(|f| holds(f, lo));
                    (
                        cur_mark.filter(|_| on_cur).or_else(first),
                        on_cur,
                        here,
                        found,
                    )
                }
            };
            match letter {
                Some(_) if on_cur => st = theme[Element::ScrollbarCursorMark],
                Some(_) => st = mark(theme[Element::ScrollbarMark], st),
                None if on_cur => st = mark(theme[Element::ScrollbarCursor], st),
                None if here => st = mark(theme[Element::ScrollbarSelection], st),
                None if found => st = mark(theme[Element::ScrollbarMatch], st),
                None => {}
            }
            // Line 0 starts the text, which the track's top shows.
            let mut c = [0; 4];
            let starts = beside.is_none() && holds(parts, lo.max(1));
            let s = match (letter, starts, found) {
                (Some(l), ..) => &*l.encode_utf8(&mut c),
                (None, true, _) if here => "▛",
                _ if here => "▌",
                (None, _, true) => "•",
                (None, true, false) => "━",
                (None, false, false) => " ",
            };
            g.put(x, y, s, st, None);
        }
        if !fits {
            self.bar.drawn = Some((span, rows, x));
        }
    }

    /// Takes button 1 for the bar: a press on it while drawn, motion and
    /// the release after. A press on the track brings its row's lines
    /// mid-screen; one on the thumb only grabs it. Returns whether it
    /// took the event.
    pub(super) fn scrollbar_mouse(&mut self, press: bool, x: usize, y: usize) -> bool {
        if press && !self.mouse.on_bar() {
            let Some((span, rows, _)) = self.bar.drawn.filter(|&(_, rows, bx)| x == bx && y < rows)
            else {
                return false;
            };
            if !self.mouse.grab_bar() {
                return false;
            }
            let (a, b) = span.thumb(rows);
            let mut start = span.start;
            if !(a..b).contains(&y) {
                let place = span.start_at(y, rows);
                start = match place {
                    Place::End => span.room(),
                    Place::Lines(s) => s,
                };
                self.scroll_to(place);
            }
            self.bar.grab = Some(Grab {
                y,
                at: y,
                start,
                span,
                rows,
            });
        } else if self.mouse.on_bar() {
            self.drag_bar(y);
        } else {
            return false;
        }
        true
    }

    /// Moves the view as many rows of the track as the pointer moved
    /// from the press, measured as the press measured them: back on the
    /// press's row, the view is where it was. Otherwise the track's
    /// first and last rows are the text's start and end. Motion along
    /// the row last reached moves nothing.
    fn drag_bar(&mut self, y: usize) {
        let Some(g) = &mut self.bar.grab else {
            return;
        };
        let y = y.min(g.rows - 1);
        if y == g.at {
            return;
        }
        g.at = y;
        let g = *g;
        self.scroll_to(g.span.dragged(g.start, g.y, y, g.rows));
    }

    /// Button 1 let go of the bar.
    pub(super) fn scrollbar_release(&mut self) -> bool {
        if !self.mouse.on_bar() {
            return false;
        }
        self.mouse.release();
        true
    }

    /// Scrolls the view to `place`.
    fn scroll_to(&mut self, place: Place) {
        self.act();
        self.scroll_view(|a| {
            let v = &mut a.views.shown;
            let lines = v.span();
            let n = lines.end.saturating_sub(1);
            let to = match place {
                Place::End => Pos {
                    line: n,
                    col: v.line_len(n),
                },
                Place::Lines(start) => {
                    let line = (lines.start + start as usize).min(n);
                    let len = v.line_len(line);
                    let into = start - (line - lines.start) as f64;
                    let col = (into * len as f64) as usize;
                    Pos { line, col }
                }
            };
            v.scroll_to(to);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(start: f64, end: f64, total: f64) -> Span {
        Span { start, end, total }
    }

    #[test]
    fn thumb_holds_the_rows_of_lines_on_screen() {
        assert_eq!(span(0.0, 5.0, 20.0).thumb(5), (0, 2));
        assert_eq!(span(5.0, 10.0, 20.0).thumb(5), (1, 3));
        assert_eq!(span(14.0, 19.0, 20.0).thumb(5), (3, 5));
        assert_eq!(span(15.0, 20.0, 20.0).thumb(5), (3, 5));
        assert_eq!(span(40.0, 60.0, 100.0).thumb(10), (4, 6));
        assert_eq!(span(100.0, 140.0, 300.0).thumb(40), (13, 19));
        assert_eq!(span(1.0, 17.0, 20.0).thumb(5), (0, 4));
        assert_eq!(span(4.0, 20.0, 20.0).thumb(5), (1, 5));
        assert_eq!(span(99.0, 100.0, 100.0).thumb(1), (0, 1));
        assert_eq!(span(3.0, 5.0, 10.0).thumb(2), (0, 1));
        assert_eq!(span(8.0, 10.0, 10.0).thumb(2), (1, 2));
        assert_eq!(span(0.0, 4.0, 4.5).thumb(4), (0, 3));
        assert_eq!(span(0.0, 0.4, 1.0).thumb(5), (0, 2));
        assert_eq!(span(0.1, 0.5, 1.0).thumb(5), (1, 3));
        assert_eq!(span(0.6, 1.0, 1.0).thumb(5), (3, 5));
    }

    #[test]
    fn crowded_starts_keep_the_cursors_input_and_the_next() {
        let parts = [0, 10, 20, 30, 40];
        assert_eq!(starts(&parts, 25, 12, 50), parts, "4 rows of 12");
        assert_eq!(starts(&parts, 25, 11, 50), [20, 30]);
        assert_eq!(starts(&parts, 30, 11, 50), [30, 40]);
        assert_eq!(starts(&parts, 45, 11, 50), [40], "the last input");
        assert_eq!(starts(&parts, 5, 11, 50), [0, 10]);
        // An empty last input has no row to crowd.
        assert_eq!(starts(&[0, 4, 8, 12], 9, 6, 12), [0, 4, 8, 12]);
        // An input within one row has no marks, the next one starting
        // on the row after or not.
        assert_eq!(starts(&[0, 9, 10, 20, 30, 40], 9, 10, 50), []);
        assert_eq!(starts(&[0, 10, 12, 30, 40], 11, 8, 50), []);
        assert_eq!(starts(&[0, 10, 20, 30, 48], 49, 11, 50), [], "the last");
        assert_eq!(
            starts(&[0, 10, 20, 30, 48, 50], 49, 11, 50),
            [],
            "empty after"
        );
        // Starts sharing a row count once.
        assert_eq!(starts(&[0, 10, 11, 12], 0, 6, 60), [0, 10, 11, 12]);
    }

    #[test]
    fn per_row_spreads_the_lines_over_the_track() {
        assert_eq!(span(3.0, 8.0, 20.0).per_row(5), 4.0);
        assert_eq!(span(0.0, 5.0, 20.0).place(15.0), Place::End);
        assert_eq!(span(0.0, 5.0, 20.0).place(-1.0), Place::Lines(0.0));
    }

    #[test]
    fn press_centers_the_row_pressed() {
        let s = span(0.0, 5.0, 20.0);
        assert_eq!(s.start_at(0, 5), Place::Lines(0.0));
        assert_eq!(s.start_at(1, 5), Place::Lines(3.5));
        assert_eq!(s.start_at(3, 5), Place::Lines(11.5));
        assert_eq!(s.start_at(4, 5), Place::End);
    }
}
