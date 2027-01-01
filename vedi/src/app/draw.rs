//! One frame: the text rows from the top, with the selection, control
//! characters, separators and markers, and the cursor.

use std::cell::Ref;
use std::ops::Range;

use crate::app::input::Input;
use crate::app::slice;
use crate::app::text_view::{Selection, Shown, TextRow};
use crate::app::views::Role;
use crate::app::{App, Focus, Kind, STDIN};
use crate::text::ansi::{Link, Run, ViewStyle};
use crate::text::buffer::{Line, Pos};
use crate::view::charset::{self, Charset};
use crate::view::layout::{self, Layout, Mode};
use crate::view::mixed::Palette;
use crate::view::screen::{Grid, Region, Terminal};
use crate::view::style::{Attrs, Color, Element, Style, Theme};

impl<T: Terminal> App<T> {
    /// Renders the text from `top`, the selection and search matches in
    /// the theme's styles, and the status line. While a `StartScreen`
    /// waits for EOF only the status line is drawn: the view is not
    /// known until then. While help is up the bindings are the text, and
    /// no cursor is shown; nor is one scrolled off the side. An open
    /// prompt has the cursor; at the & prompt the list's pointed line
    /// is in the selection style instead, once there is a query or the
    /// pointer has moved.
    pub fn draw(&mut self) {
        self.sync_view();
        if self.color_hold().is_some_and(|d| (self.clock)() < d) {
            return;
        }
        self.color_until = None;
        let (w, h) = self.screen.size();
        let mut g = std::mem::replace(&mut self.frame, Grid::new(0, 0));
        if (g.width(), g.height()) == (w, h) {
            g.clear();
        } else {
            g = Grid::new(w, h);
        }
        let mut cur = None;
        let mut left = false;
        if !self.views.shown.start_pending() {
            let end;
            (cur, end, left) = self.draw_text(&mut g);
            self.draw_hints(&mut g);
            self.draw_shine(&mut g);
            self.draw_scrollbar(&mut g, end);
        }
        self.draw_lesson(&mut g);
        let typing = self.draw_menu(&mut g);
        self.draw_recalls(&mut g);
        // A prompt has the cursor, and the menu its pointer, or its own
        // cursor after what was typed.
        if !self.views.shown.cursor_shown() || self.focus != Focus::Viewing || self.menu.is_some() {
            cur = None;
        }
        // A message over the text's bottom row covers a cursor there.
        if self.status_over_text() {
            cur = cur.filter(|&(_, y)| y + 1 < h);
        }
        let at = self.views.shown.at();
        self.link_drawn = self.link_here();
        let cur = self.draw_status(&mut g, at).or(cur).or(typing);
        let cur = cur.filter(|&(x, _)| x < w);
        // After the rows are drawn: reading a line for one may fail.
        self.report_frame();
        self.screen.present(&g, cur);
        self.frame = g;
        // Only the text's own rows show its new lines as they come: a
        // page shows none, and a list those it takes.
        let own = left && self.views.role() == Role::Text;
        self.room = own.then(|| self.views.text().buf().len());
        if self.pending {
            self.last_draw = Some((self.clock)());
        }
        self.pending = false;
    }

    /// Draws the visible rows and returns the cursor's cell, if shown,
    /// the place after the last text row drawn, if any, and whether a
    /// row is left for the text's next line: one below the text, or
    /// the end row, unless the view follows the end and keeps it. A
    /// row below the text starts with a ~, as in less, unless
    /// end_markers is off. Every row carries the wrap_width bar when
    /// there is one, and a line's first row its number when they are
    /// on.
    fn draw_text(&mut self, g: &mut Grid) -> (Option<(usize, usize)>, Option<Pos>, bool) {
        let rows = self.views.shown.rows();
        let geom = self.views.shown.geometry();
        let area = geom.text_area();
        let guide = geom.guide_col().map(|x| area.grid_col(x));
        let guide_st = self.theme()[Element::Guide];
        let mut shown = self.views.shown.shown_rows();
        let mut cur = None;
        let mut end = None;
        let mut end_row = false;
        let mut y = 0;
        let mut matches = Vec::new();
        let mut match_line = None;
        let sel = self.views.shown.selection();
        while let Some(row) = shown.next(&mut self.views.shown) {
            let x = match row {
                Shown::Separator(i) => {
                    self.draw_separator(g, y, i);
                    None
                }
                Shown::Rule => {
                    self.draw_rule(g, y);
                    None
                }
                // Nothing but the cursor.
                Shown::End(cell) => {
                    end_row = true;
                    cell.filter(|c| c.shown).map(|c| c.x as usize)
                }
                Shown::Text(r) => {
                    if self.views.shown.highlight() && match_line != Some(r.line) {
                        // A line out of time is drawn without its
                        // matches: the worker that finds them wakes the
                        // loop, which draws again.
                        let v = &mut self.views.shown;
                        matches = v.matches_in(r.line, &self.step).unwrap_or_default();
                        // An empty match has nothing to color, though
                        // the glyph it falls in would take it.
                        matches.retain(|m| !m.is_empty());
                        match_line = Some(r.line);
                    }
                    let x = self.draw_row(g, y, &r, &matches, sel);
                    if r.segment().start == 0 {
                        self.draw_number(g, y, r.line);
                        // Only after a line that ends in this row.
                        if let ([_], Some(&w)) = (r.ln.segments(), r.ln.cells().last()) {
                            self.draw_index_matches(g, y, r.line, w);
                        }
                    }
                    let col = r.segment().end;
                    end = Some(if col + 1 >= r.ln.cells().len() {
                        Pos {
                            line: r.line + 1,
                            col: 0,
                        }
                    } else {
                        Pos { line: r.line, col }
                    });
                    x
                }
            };
            if let Some(x) = x {
                cur = Some((area.grid_col(x), y));
            }
            if let Some(x) = guide {
                g.put(x, y, "│", guide_st, None);
            }
            y += 1;
        }
        self.want_slice(end);
        let left = y < rows || (end_row && !self.views.shown.following());
        for y in y..rows {
            if geom.end_markers {
                area.put(g, 0, y, "~", guide_st, None);
            }
            if let Some(x) = guide {
                g.put(x, y, "│", guide_st, None);
            }
        }
        (cur, end, left)
    }

    /// Asks for the colors of the lines drawn, those before `end`, that
    /// the whole file's have yet to reach: the first file's on screen
    /// that has such lines and can have an excerpt.
    fn want_slice(&mut self, end: Option<Pos>) {
        if !self.slicer.runs_jobs() {
            return;
        }
        let eligible =
            self.views.role() == Role::Text && self.settings.view_style == ViewStyle::Color;
        let top = eligible.then(|| self.views.shown.top().line);
        let now = (self.clock)();
        let buf = self.views.text().buf();
        // Again when the file asked for is given up in the asking, as
        // one written since it was read: the next one's turn comes with
        // no draw after this one.
        loop {
            let want = top.zip(end).and_then(|(top, end)| {
                let after = (end.line + usize::from(end.col > 0)).min(buf.len());
                let mut at = top;
                while at < after {
                    let (part, file) = buf.part(at);
                    let view = at..after.min(file.end);
                    at = file.end;
                    if let Some((argv, name)) = sliced_by(&self.names, &self.input, part)
                        && view.clone().any(|i| buf.color_pending(i))
                        && !self.slicer.gave_up(part, &view)
                    {
                        return Some(slice::Want {
                            view,
                            part,
                            file,
                            argv,
                            name,
                        });
                    }
                }
                None
            });
            let asked = want.as_ref().map(|w| (w.part, w.view.clone()));
            self.slicer.want(want, buf, now);
            if !asked.is_some_and(|(part, view)| self.slicer.gave_up(part, &view)) {
                break;
            }
        }
    }

    /// The text's line that list line `i` is drawn as. A list's lines
    /// are the text's bytes, which have none of a command's colors:
    /// where the two read the same, the text's line lends its own.
    fn lender(&self, i: usize) -> Option<Ref<'_, Line>> {
        let listed = match &self.filter {
            Some(f) if self.views.role() == Role::List => f.line(i)?,
            _ => return None,
        };
        let text = self.views.text().buf();
        if !text.colored() {
            return None;
        }
        let (theirs, own) = (text.line(listed), self.views.shown.buf().line(i));
        (own.unstyled() && theirs.text == own.text).then_some(theirs)
    }

    /// Line `i` of the view shown, as it is drawn but for an excerpt's
    /// colors: what `Q` and `:write` give.
    pub(super) fn shown_line(&self, i: usize) -> Ref<'_, Line> {
        let lent = self.lender(i);
        lent.unwrap_or_else(|| self.views.shown.buf().line(i))
    }

    /// Draws text row `r` on screen row `y`, with `matches` the line's
    /// search matches and `sel` the selection, and returns the cursor's
    /// column of the text when the view shows it on this row.
    fn draw_row(
        &mut self,
        g: &mut Grid,
        y: usize,
        r: &TextRow,
        matches: &[Range<usize>],
        sel: Option<Selection>,
    ) -> Option<usize> {
        let geom = self.views.shown.geometry();
        let w = geom.cols;
        let area = geom.text_area();
        let (cursor, xoff) = (self.views.shown.cursor(), self.views.shown.xoff());
        let pointer = self.views.role() == Role::Index && sel.is_none()
            || self.focus == Focus::Prompting(Kind::Filter)
                && self.filter.as_ref().is_some_and(|f| f.pointer_shown());
        let pointed = pointer && cursor.line == r.line;
        let ln = &r.ln;
        // A copy: a guard on the text's line would hold its block cache
        // while the row is drawn.
        let lent = self.lender(r.line).map(|l| l.clone());
        let line = self.views.shown.buf().line(r.line);
        // Only the text's view: other views number other lines.
        let sliced = (self.views.role() == Role::Text)
            .then(|| self.slicer.line(r.line, &line.text))
            .flatten()
            .filter(|_| line.unstyled() && self.views.text().buf().color_pending(r.line));
        let runs = match &lent {
            Some(l) => &l.runs,
            _ => sliced.unwrap_or(&line.runs),
        };
        let xs = ln.cells();
        let (segi, seg) = (r.seg, r.segment());
        let x0 = r.x0 as isize;
        let n = line.text.len();
        let sel = sel.map_or(0..0, |s| s.cols_in(r.line, n, xs));
        // The cursor's glyph [ci, cj), and the chars [cur_lo, cur_hi) of
        // the matches over it: matches may overlap, and those that do
        // are one. Their ends ascend as their starts do.
        let (mut cur_lo, mut cur_hi) = (0, 0);
        if cursor.line == r.line {
            let (ci, cj) = ln.glyph(cursor.col);
            // Searched, not scanned: a long line is drawn a row at a
            // time, each with all its matches.
            for k in &matches[matches.partition_point(|k| k.end <= ci)..] {
                if k.start >= cj {
                    break;
                }
                if cur_hi == 0 {
                    cur_lo = k.start;
                }
                cur_hi = k.end;
            }
        }
        // The newline is a virtual cell after the last char, on the last
        // row: the cursor can rest on it, and it shows as one reverse
        // cell when selected.
        let end = seg.end + usize::from(segi + 1 == ln.rows());
        // A page's colors show whatever the text's view style.
        let colored = self.settings.view_style == ViewStyle::Color || self.views.role().is_page();
        let theme = self.theme();
        let term = Colors {
            palette: &self.settings.palette,
            truecolor: self.settings.truecolor,
        };
        // The last style highlighted and what it made: a run's cells
        // share one, and its contrast is measured once.
        let mut last: Option<(Style, Style)> = None;
        let mut highlighted = |under: Style| match last {
            Some((u, st)) if u == under => st,
            _ => {
                let st = highlight(theme[Element::Selection], under, term);
                last = Some((under, st));
                st
            }
        };
        // Scrolled sideways past pinned columns, the text has the
        // columns right of them and their rule.
        let held = r.held;
        let under = held.text.0;
        // Columns held at the right end the text's.
        let w = match held.on() && held.at > 0 {
            true => held.text.1,
            false => w,
        };
        let text_end = match held.on() && held.at > 0 {
            true => held.text.1,
            false => area.width(),
        };
        let first = xs[seg.start];
        let passes = [
            (
                Region::new(area.grid_col(under), text_end.saturating_sub(under)),
                x0 + under as isize,
                usize::MAX,
            ),
            (
                Region::new(area.grid_col(held.at), held.cols),
                (first + held.from) as isize,
                first + held.from + held.cols,
            ),
        ];
        for (pass, (area, x0, stop)) in passes.into_iter().enumerate() {
            if pass == 1 && !held.on() {
                break;
            }
            let (mut ri, mut mi) = (0, 0);
            let mut i = match pass {
                0 => seg.start,
                // A glyph that starts left of them is none of theirs.
                _ => seg.start + xs[seg.start..end.min(n)].partition_point(|&x| (x as isize) < x0),
            };
            while i < end && xs[i] < stop {
                let x = xs[i] as isize - x0;
                let (_, j) = ln.glyph(i);
                let selected = sel.contains(&i);
                if i == n {
                    if selected {
                        area.put(g, x, y, " ", theme[Element::Selection], None);
                    }
                    break;
                }
                // Runs and matches are sorted: skip those ending before i.
                while ri < runs.len() && runs[ri].end <= i {
                    ri += 1;
                }
                while mi < matches.len() && matches[mi].end <= i {
                    mi += 1;
                }
                let text = if colored {
                    style_at(runs, ri, i)
                } else {
                    Style::default()
                };
                let c = line.text[i];
                let spelled = geom.charset == Charset::Ascii && !c.is_ascii();
                let named = named_control(c) && !spelled;
                let control = is_control(c) || spelled || named;
                let under = if control {
                    theme[Element::Control].over(text)
                } else {
                    text
                };
                let hit = if i < cur_hi && cur_lo < j {
                    Some(theme[Element::CurrentMatch])
                } else if mi < matches.len() && matches[mi].start < j {
                    Some(theme[Element::Match])
                } else {
                    None
                };
                let st = match (selected, hit) {
                    (true, Some(m)) => selected_match(theme[Element::Selection], m, term),
                    (true, None) => highlighted(under),
                    (false, Some(m)) => m,
                    (false, None) if pointed && !control => highlighted(under),
                    (false, None) => under,
                };
                let link = match runs.get(ri) {
                    Some(r) if r.start <= i => r.link.clone(),
                    _ => None,
                };
                if spelled {
                    spell(g, area, x, y, c, st, link);
                } else if named {
                    name(g, area, x, y, c, xs[i + 1] - xs[i], st, link);
                } else {
                    let text: String = line.text[i..j].iter().collect();
                    glyph(g, area, x, y, &text, xs[i + 1] - xs[i], st, link);
                }
                i = j;
            }
        }
        // With edge markers on, text off either side of the screen is
        // marked at that edge. A wide char half under the > is dropped,
        // its cell kept in its style: the terminal would draw it over
        // the marker.
        if held.on() {
            area.put(
                g,
                held.rule as isize,
                y,
                "┃",
                theme[Element::Separator],
                None,
            );
        }
        let width = xs[n];
        if geom.edge_markers && held.marks() && geom.mode == Mode::NoWrap {
            if xoff > 0 && width > 0 {
                area.put(g, under as isize, y, "<", theme[Element::EdgeMarker], None);
            }
            if width > xoff + w && w > 0 {
                if w >= 2 {
                    let c = g.get(area.grid_col(w - 2), y);
                    if c.width == 2 {
                        let (st, link) = (c.style, c.link.clone());
                        area.put(g, w as isize - 2, y, " ", st, link);
                    }
                }
                let st = theme[Element::EdgeMarker];
                area.put(g, w as isize - 1, y, ">", st, None);
            }
        }
        // In wrap mode a row whose line goes on below ends in a marker,
        // in the column the layout leaves free.
        if geom.wrap_marks() && seg.end < n {
            let x = area.width() as isize - 1;
            area.put(g, x, y, "\\", theme[Element::EdgeMarker], None);
        }
        r.cursor.filter(|c| c.shown).map(|c| c.x as usize)
    }

    /// Draws, after the index's row `i`, how many lines under its file
    /// or directory the text's search matches, if any do: over the row,
    /// not in its text, so it is neither copied nor searched. The
    /// numbers are in one column, just past the widest row, to be read
    /// with the names, or at the screen's edge if that is nearer. A row
    /// whose `cells` reach the number has none. The pointed row's is in
    /// the pointer's colors, which tell it from the column's others.
    fn draw_index_matches(&self, g: &mut Grid, y: usize, i: usize, cells: usize) {
        if self.views.role() != Role::Index {
            return;
        }
        let Some((n, end)) = self.index_matches(i).filter(|&(n, _)| n > 0) else {
            return;
        };
        let area = self.views.shown.geometry().text_area();
        let n = n.to_string();
        let Some(x) = end.min(area.width()).checked_sub(n.len()) else {
            return;
        };
        if x <= cells {
            return;
        }
        let v = &self.views.shown;
        let pointed = !v.has_selection() && v.cursor().line == i;
        let st = match pointed {
            true => self.theme()[Element::Selection],
            false => self.theme()[Element::LineNumber],
        };
        for (k, c) in n.chars().enumerate() {
            area.put(g, (x + k) as isize, y, c.encode_utf8(&mut [0; 4]), st, None);
        }
    }

    /// Draws line `i`'s number at line_numbers_side's edge, counted
    /// in its input as the status line counts, right-aligned; in a
    /// filter's list, the number of the text's line it is.
    fn draw_number(&self, g: &mut Grid, y: usize, i: usize) {
        let geom = self.views.shown.geometry();
        let Some(x) = geom.numbers_col() else {
            return;
        };
        let line = match &self.filter {
            Some(f) if self.views.role() == Role::List => f.line(i),
            _ => Some(i),
        };
        let Some(line) = line else {
            return;
        };
        let (_, lines) = self.counted(line);
        let n = (line - lines.start + 1).to_string();
        let x = x + (geom.gutter - 1).saturating_sub(n.len());
        let st = self.theme()[Element::LineNumber];
        for (k, c) in n.chars().enumerate() {
            g.put(x + k, y, c.encode_utf8(&mut [0; 4]), st, None);
        }
    }

    /// Draws the row naming line `i`'s input: two dashes, the name as
    /// given, and dashes to the right edge, or wrap_width's, which cuts a
    /// wider name. In a built-in config, a plain rule.
    fn draw_separator(&self, g: &mut Grid, y: usize, i: usize) {
        if self.views.role() == Role::ConfigFile {
            return self.draw_rule(g, y);
        }
        let geom = self.views.shown.geometry();
        let area = geom.text_area();
        let name = self
            .names
            .get(self.views.shown.buf().part_at(i))
            .map_or(STDIN, String::as_str);
        let name: Vec<char> = geom.charset.spelled(name).chars().collect();
        let theme = self.theme();
        let x = named_rule(g, area, 0, y, &name, &theme);
        area.put(g, x as isize, y, " ", theme[Element::Separator], None);
    }

    /// Draws the rule under the pinned lines, as a separator's.
    fn draw_rule(&self, g: &mut Grid, y: usize) {
        let area = self.views.shown.geometry().text_area();
        let rule = self.theme()[Element::Separator];
        for x in 0..area.width() {
            area.put(g, x as isize, y, "━", rule, None);
        }
    }
}

/// The command that colors excerpts of the text's file `part`, and the
/// file's name.
fn sliced_by<'a>(
    names: &'a [String],
    input: &'a Input,
    part: usize,
) -> Option<(&'a [String], &'a str)> {
    let name = names.get(part)?;
    Some((input.colored_by(part)?, name))
}

/// The style of char `i`, where `runs[ri]` is the first run not ending
/// before it.
fn style_at(runs: &[Run], ri: usize, i: usize) -> Style {
    match runs.get(ri) {
        Some(r) if r.start <= i => r.style,
        _ => Style::default(),
    }
}

/// The least contrast at which text is told from the selection's
/// background. A grey comment on a grey selection is under it, as
/// Nord's at 1.2; a theme's colors are over, as Dracula's comment on
/// its selection at 1.9.
const VISIBLE: f64 = 1.5;
/// The contrast text is brought to where its color can be changed:
/// what the themes' comments have on their selections, or just over.
const LEGIBLE: f64 = 2.5;

/// What `highlight` knows of the terminal.
#[derive(Clone, Copy)]
struct Colors<'a> {
    palette: &'a Palette,
    truecolor: bool,
}

/// The selection, or the pointed line of &'s list or the index, over the
/// text's style `st`: the text's foreground and attributes on the
/// selection's background, its colors where the selection sets none. A
/// foreground hard to read on that background is moved away from it, in
/// 24-bit color. The selection is drawn alone:
/// - as `reverse` without a background: the text's colors reversed run
///   by run would read as stripes;
/// - with a background, over reversed text or text with a background,
///   whose foreground was picked to read on its own;
/// - where one color is its own and the other the text's, the two too
///   close to tell apart, and the text's not one to move.
fn highlight(sel: Style, st: Style, term: Colors) -> Style {
    let reverse = Attrs::REVERSE;
    let laid = sel.over(st);
    let alone = if sel.bg == Color::Default {
        sel.attrs.contains(reverse)
    } else {
        st.bg != Color::Default || st.attrs.contains(reverse)
    };
    if alone {
        return sel;
    }
    if (sel.fg == Color::Default) == (sel.bg == Color::Default) {
        return laid;
    }
    if term.truecolor
        && sel.fg == Color::Default
        && let Some(fg) = laid.fg.lifted(laid.bg, LEGIBLE, term.palette)
    {
        return laid.fg(fg);
    }
    match laid.bg.contrast(laid.fg, term.palette) {
        Some(c) if c < VISIBLE => sel,
        _ => laid,
    }
}

/// A selected match: the match's style `m`, its background a third the
/// selection's, in 24-bit color. Where the two cannot be mixed, or the
/// mix hides the match's text or changes nothing, the match is marked
/// with the first attribute it lacks: underlined, else reversed, else
/// bold. With all three, it loses the underline.
fn selected_match(sel: Style, m: Style, term: Colors) -> Style {
    let mixed =
        m.bg.mixed(sel.bg, term.palette)
            .filter(|_| term.truecolor)
            .map(|bg| m.bg(bg))
            .filter(|st| {
                let hidden = st.bg.contrast(st.fg, term.palette);
                !st.bg.same_as(m.bg, term.palette) && hidden.is_none_or(|c| c >= VISIBLE)
            });
    let marked = || {
        let lacks = [Attrs::UNDERLINE, Attrs::REVERSE, Attrs::BOLD]
            .into_iter()
            .find(|&a| !m.attrs.contains(a));
        match lacks {
            Some(a) => m.with(a),
            None => {
                let mut st = m;
                st.attrs.remove(Attrs::UNDERLINE);
                st
            }
        }
    };
    mixed.unwrap_or_else(marked)
}

/// Whether `c` is drawn as ^X: a C0 control other than tab, or DEL.
fn is_control(c: char) -> bool {
    c < ' ' && c != '\t' || c == '\x7f'
}

/// Whether `c` is drawn named, as a bidi control is. Out of line past
/// the chars below every bidi control: inlined, it slows every glyph.
#[inline(always)]
fn named_control(c: char) -> bool {
    c >= '\u{61c}' && bidi_control(c)
}

#[inline(never)]
fn bidi_control(c: char) -> bool {
    charset::is_bidi_control(c)
}

/// Draws the cluster `text` at (`x`, `y`) of `area` in `width` cells:
/// a tab as that many spaces, a C0 control as ^X (DEL as ^?), the X
/// only given a second cell, a C1 control as U+FFFD, anything else as
/// itself with its marks. A tab or ^X cut by the area's right edge
/// keeps the cells short of it.
#[allow(clippy::too_many_arguments)]
fn glyph(
    g: &mut Grid,
    area: Region,
    x: isize,
    y: usize,
    text: &str,
    width: usize,
    st: Style,
    link: Option<Link>,
) {
    let c = text.chars().next().unwrap_or(' ');
    match c {
        // Only the cells in the area: a tab may be thousands wide.
        '\t' => {
            let end = (width as isize).min(area.width() as isize - x);
            for k in (-x).max(0)..end {
                area.put(g, x + k, y, " ", st, link.clone());
            }
        }
        '\x7f' => {
            area.put(g, x, y, "^", st, link.clone());
            if width > 1 {
                area.put(g, x + 1, y, "?", st, link);
            }
        }
        c if c < ' ' => {
            area.put(g, x, y, "^", st, link.clone());
            let caret = char::from(c as u8 + 0x40);
            if width > 1 {
                area.put(g, x + 1, y, caret.encode_utf8(&mut [0; 4]), st, link);
            }
        }
        // A name or title may carry C1, which some terminals take for
        // escapes; content drops it on the way in.
        c if c.is_control() => {
            area.put(g, x, y, "\u{fffd}", st, link);
        }
        _ => {
            area.put(g, x, y, text, st, link);
        }
    }
}

/// Draws `c`, above ASCII, spelled as its bytes, `<C3><9B>`, from
/// (`x`, `y`) of `area` in the cells the layout gave it.
fn spell(g: &mut Grid, area: Region, x: isize, y: usize, c: char, st: Style, link: Option<Link>) {
    let mut s = String::new();
    charset::spell(c, &mut s);
    for (k, b) in s.bytes().enumerate() {
        let cell = [b];
        let text = std::str::from_utf8(&cell).expect("spelled in ASCII");
        area.put(g, x + k as isize, y, text, st, link.clone());
    }
}

/// Draws `c`, a bidi control, named, `<U+202E>`, in `width` cells from
/// (`x`, `y`) of `area`. Not an arm of `glyph`, which it slows.
#[cold]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn name(
    g: &mut Grid,
    area: Region,
    x: isize,
    y: usize,
    c: char,
    width: usize,
    st: Style,
    link: Option<Link>,
) {
    let mut s = String::new();
    charset::name(c, &mut s);
    for (k, b) in s.bytes().take(width).enumerate() {
        let cell = [b];
        let text = std::str::from_utf8(&cell).expect("named in ASCII");
        area.put(g, x + k as isize, y, text, st, link.clone());
    }
}

/// Draws a rule on `area`'s row `y` from column `x`: two dashes,
/// `name`, and dashes to the edge after a cell left as it was. Returns
/// that cell's column.
pub(super) fn named_rule(
    g: &mut Grid,
    area: Region,
    x: usize,
    y: usize,
    name: &[char],
    theme: &Theme,
) -> usize {
    let rule = theme[Element::Separator];
    let mut x = x + runes(g, area, x, y, &['━', '━', ' '], rule);
    x += runes(g, area, x, y, name, theme[Element::SeparatorName]);
    for x in x + 1..area.width() {
        area.put(g, x as isize, y, "━", rule, None);
    }
    x
}

/// Draws `text` from (`x`, `y`) of `area` glyph by glyph and returns its
/// width in cells.
pub(super) fn runes(
    g: &mut Grid,
    area: Region,
    x: usize,
    y: usize,
    text: &[char],
    st: Style,
) -> usize {
    let xs = Layout::default().cells(text);
    let mut i = 0;
    while i < text.len() {
        let (_, j) = layout::glyph(&xs, i);
        let s: String = text[i..j].iter().collect();
        let cell = (x + xs[i]) as isize;
        match named_control(text[i]) {
            true => name(g, area, cell, y, text[i], xs[i + 1] - xs[i], st, None),
            false => glyph(g, area, cell, y, &s, xs[i + 1] - xs[i], st, None),
        }
        i = j;
    }
    xs[text.len()]
}
