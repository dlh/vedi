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

    /// The thumb's height on a track `rows` high, at least two: the
    /// share of the text on screen, a row short of the track so the
    /// thumb has a row to travel.
    fn height(&self, rows: usize) -> usize {
        let h = (rows as f64 * (self.end - self.start) / self.total) as usize;
        let most = rows.saturating_sub(1).max(1);
        h.clamp(MIN_THUMB.min(most), most)
    }

    /// Lines per track row the thumb travels.
    fn per_row(&self, rows: usize) -> f64 {
        self.room() / (rows - self.height(rows)).max(1) as f64
    }

    /// The thumb's rows `[a, b)` on a track `rows` high. It moves over
    /// the rows it leaves free as the view scrolls, reaching the
    /// bottom at the text's end.
    fn thumb(&self, rows: usize) -> (usize, usize) {
        let h = self.height(rows);
        let free = (rows - h) as f64;
        let a = (self.start * free / self.room()).clamp(0.0, free) as usize;
        (a, a + h)
    }

    /// Where a view whose thumb's top is at track row `top` of `rows`
    /// starts: `thumb` the other way round. The thumb at the bottom is
    /// the text's end, which lines on this screen cannot place when
    /// the last line wraps to more rows than the others.
    fn start_at(&self, top: f64, rows: usize) -> Place {
        let free = (rows - self.height(rows)) as f64;
        if free == 0.0 {
            return Place::Lines(0.0);
        }
        self.place((top / free).clamp(0.0, 1.0) * self.room())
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
fn mark(m: Style, under: Style) -> Style {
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
    /// Draws the bar on the text rows when the text does not fit; `end`
    /// is the place after the last row drawn. Each input after the
    /// first marks the row its first line falls on, the track spanning
    /// the lines evenly, and a row holding a highlighted match a dot,
    /// on the thumb too, or its input mark the dot's color; the & list,
    /// all matches, has none. A row holding a line m marked shows the
    /// mark's letter instead, the first line's; in the list, of the
    /// marked lines listed, which keep the bar, thumbless, when the
    /// list fits, each letter then beside its line. The cursor's row
    /// shows a ▌ over a dot, a ▛ where an input starts, or a letter,
    /// the cursor's line's ahead of the row's others, in a color for
    /// both; each other row the selection covers, a ▌ or ▛ in its own.
    /// It takes the wrap_width guide's column, when there is one, rather
    /// than keep to the screen's edge, apart from the text by the
    /// screen's width.
    pub(super) fn draw_scrollbar(&mut self, g: &mut Grid, end: Option<Pos>) {
        self.bar.drawn = None;
        let role = self.views.role();
        let marked = match role {
            Role::Text => self.views.shown.mark_lines(),
            Role::List => self.listed_marks(),
            Role::Help => Vec::new(),
        };
        let v = &mut self.views.shown;
        let cur = match role {
            Role::Help => None,
            Role::Text | Role::List => Some(v.cursor().line),
        };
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
            start: v.lines_to(top.pos()),
            end: v.lines_to(end),
            total: v.buf().len() as f64,
        };
        // A list that fits keeps the bar for its marks, with no thumb
        // and nothing to scroll.
        let fits = span.fits();
        if fits && (role != Role::List || marked.is_empty()) {
            return;
        }
        let (a, b) = if fits { (0, 0) } else { span.thumb(rows) };
        let geom = v.geometry();
        let x = geom
            .guide_col()
            .map_or(g.width() - 1, |c| geom.text_area().grid_col(c));
        let theme = &self.settings.theme;
        let thumb = if held {
            theme[Element::ScrollbarThumbHeld]
        } else {
            theme[Element::ScrollbarThumb]
        };
        // The whole list is on screen, so a letter goes beside its
        // line's first row.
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
                    ),
                    _ => (None, false, false),
                });
            }
            letters
        });
        let found = match role {
            Role::List => None,
            Role::Text | Role::Help => v.match_lines(),
        };
        let buf = v.buf();
        let total = buf.len();
        for y in 0..rows {
            let lo = (y * total).div_ceil(rows);
            let hi = ((y + 1) * total).div_ceil(rows);
            let holds = |lines: &[usize], lo: usize| {
                let i = lines.partition_point(|&l| l < lo);
                lines.get(i).is_some_and(|&l| l < hi)
            };
            let mut st = if (a..b).contains(&y) {
                thumb
            } else {
                theme[Element::ScrollbarTrack]
            };
            let found = found.is_some_and(|f| holds(f, lo));
            let (letter, on_cur, here) = match &beside {
                Some(b) => b.get(y).copied().unwrap_or((None, false, false)),
                None => {
                    let on_cur = cur.is_some_and(|l| (lo..hi).contains(&l));
                    let here = lit.as_ref().is_some_and(|r| r.start < hi && lo < r.end);
                    let first = || {
                        let i = marked.partition_point(|&(l, _)| l < lo);
                        (marked.get(i).filter(|&&(l, _)| l < hi)).map(|&(_, c)| c)
                    };
                    (cur_mark.filter(|_| on_cur).or_else(first), on_cur, here)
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
            let starts = beside.is_none() && holds(buf.parts(), lo.max(1));
            let s = match (letter, starts, found) {
                (Some(l), ..) => &*l.encode_utf8(&mut c),
                (None, true, _) if here => "▛",
                _ if here => "▌",
                (None, true, _) => "━",
                (None, false, true) => "•",
                (None, false, false) => " ",
            };
            g.put(x, y, s, st, None);
        }
        if !fits {
            self.bar.drawn = Some((span, rows, x));
        }
    }

    /// Takes button 1 for the bar: a press on it while drawn, motion and
    /// the release after. A press on the track jumps the thumb's middle
    /// there; one on the thumb only grabs it. Returns whether it took
    /// the event.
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
                let top = y as f64 - (b - a - 1) as f64 / 2.0;
                let place = span.start_at(top, rows);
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
        let place = if y == g.y {
            g.span.place(g.start)
        } else if y == 0 {
            Place::Lines(0.0)
        } else if y + 1 == g.rows {
            Place::End
        } else {
            let rows = y as f64 - g.y as f64;
            g.span.place(g.start + rows * g.span.per_row(g.rows))
        };
        self.scroll_to(place);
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
            let n = v.buf().len().saturating_sub(1);
            let to = match place {
                Place::End => Pos {
                    line: n,
                    col: v.line_len(n),
                },
                Place::Lines(start) => {
                    let line = (start as usize).min(n);
                    let len = v.line_len(line);
                    let col = ((start - line as f64) * len as f64) as usize;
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
    fn thumb_spans_the_rows_it_leaves_free() {
        assert_eq!(span(0.0, 5.0, 20.0).thumb(5), (0, 2));
        assert_eq!(span(5.0, 10.0, 20.0).thumb(5), (1, 3));
        assert_eq!(span(14.0, 19.0, 20.0).thumb(5), (2, 4));
        assert_eq!(span(15.0, 20.0, 20.0).thumb(5), (3, 5));
        assert_eq!(span(40.0, 60.0, 100.0).thumb(10), (4, 6));
        assert_eq!(span(99.0, 100.0, 100.0).thumb(1), (0, 1));
        assert_eq!(span(3.0, 5.0, 10.0).thumb(2), (0, 1));
        assert_eq!(span(8.0, 10.0, 10.0).thumb(2), (1, 2));
        assert_eq!(span(0.0, 4.0, 4.5).thumb(4), (0, 3));
    }

    #[test]
    fn per_row_spreads_the_room_over_the_travel() {
        assert_eq!(span(3.0, 8.0, 20.0).per_row(5), 5.0);
        assert_eq!(span(3.0, 5.0, 10.0).per_row(2), 8.0);
        assert_eq!(span(0.0, 5.0, 20.0).place(15.0), Place::End);
        assert_eq!(span(0.0, 5.0, 20.0).place(-1.0), Place::Lines(0.0));
    }

    #[test]
    fn start_follows_the_thumb_top() {
        let s = span(0.0, 5.0, 20.0);
        assert_eq!(s.start_at(-0.5, 5), Place::Lines(0.0));
        assert_eq!(s.start_at(1.5, 5), Place::Lines(7.5));
        assert_eq!(s.start_at(3.0, 5), Place::End);
        assert_eq!(s.start_at(3.5, 5), Place::End);
        assert_eq!(span(0.0, 4.0, 4.5).start_at(0.0, 4), Place::Lines(0.0));
    }
}
