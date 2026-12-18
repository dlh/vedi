//! Paints the menu: the home screen or the list, under a rule.

use super::{BACK, CLOSE_CELLS, Ctx, Home, Menu, Target};
use crate::app::draw::{named_rule, runes};
use crate::app::scrollbar::mark;
use crate::view::layout::{self, Layout};
use crate::view::screen::{Grid, Region};
use crate::view::style::{Element, Style};

impl Menu {
    /// Draws the menu over the bottom text rows: the home screen, or
    /// the list. Returns the cell of the cursor after what was typed.
    pub(super) fn draw(&self, cx: &Ctx, g: &mut Grid) -> Option<(usize, usize)> {
        match self.home(cx.room) {
            Some(home) => {
                self.draw_home(cx, g, home);
                None
            }
            None => self.draw_list(cx, g),
        }
    }

    /// Where the rule's name starts on a screen `w` wide, after Back
    /// when `back`; the cells it may take; and whether a ✕ follows it,
    /// as on a screen wide enough for one.
    fn rule_room(w: usize, back: bool) -> (usize, usize, bool) {
        let x = usize::from(back) * (BACK.chars().count() + 1) + 3;
        match w >= x + 2 + CLOSE_CELLS {
            true => (x, w - x - 2 - CLOSE_CELLS, true),
            false => (x, w.saturating_sub(x), false),
        }
    }

    /// Draws the rule on row `y`: Back at its left edge when `back`,
    /// `name`, which fits `rule_room`, and the ✕.
    fn draw_rule(cx: &Ctx, g: &mut Grid, y: usize, name: &str, back: bool) {
        let w = g.width();
        let line = Region::new(0, w);
        let theme = &cx.theme;
        let name_st = theme[Element::SeparatorName];
        g.fill_row(y, Style::default());
        let mut x = 0;
        if back {
            let back: Vec<char> = format!("{BACK} ").chars().collect();
            x += runes(g, line, x, y, &back, name_st);
        }
        let (_, _, close) = Self::rule_room(w, back);
        let name: Vec<char> = name.chars().collect();
        named_rule(g, line, x, y, &name, theme);
        if close {
            runes(g, line, w - 6, y, &[' ', '✕', ' '], name_st);
        }
    }

    /// Draws the home screen: the rule, each button's label on the
    /// lower of its rows, cut to its half, the pointed one
    /// in the selection's style, and a rule under tall buttons.
    fn draw_home(&self, cx: &Ctx, g: &mut Grid, home: Home) {
        let w = g.width();
        let line = Region::new(0, w);
        let theme = &cx.theme;
        for y in home.rule..home.bottom {
            g.fill_row(y, Style::default());
        }
        Self::draw_rule(cx, g, home.rule, "menu", false);
        if home.tall == 2 {
            for x in 0..w {
                g.put(x, home.bottom - 1, "━", theme[Element::Separator], None);
            }
        }
        // A button shows as pointed while it is pressed, too.
        let pointed = match self.hold.on() {
            Some(Target::Button(i)) => Some(i),
            _ => self.button,
        };
        let room = home.cols / 2 - 2;
        for (i, pick) in self.cells.iter().enumerate() {
            let Some(pick) = pick else { continue };
            let label = pick.label(cx, room);
            let (x, y) = home.label(i, label.chars().count());
            let st = match pointed == Some(i) {
                true => theme[Element::Selection],
                false => Style::default(),
            };
            let padded: Vec<char> = format!(" {label} ").chars().collect();
            runes(g, line, x.saturating_sub(1), y, &padded, st);
        }
    }

    /// Draws the list and returns the cursor's cell in what was typed:
    /// the rule, naming the menu or what was typed, then each heading
    /// at the left edge and each row a cell in, its key at the right.
    fn draw_list(&self, cx: &Ctx, g: &mut Grid) -> Option<(usize, usize)> {
        let (rule, rows) = cx.room.list()?;
        let (listed, count, len) = (&self.rows, self.rows.len(), rows.len());
        let (top, at) = (self.top, self.at);
        let query = self.query();
        let at_char = self.line.cursor() - 1;
        let w = g.width();
        let theme = &cx.theme;

        let back = self.back(cx.room);
        let (x, room, _) = Self::rule_room(w, back);
        let mut cursor = None;
        let name = match query.is_empty() {
            true => "menu".to_string(),
            false => {
                // What was typed outranks the name before it. Longer
                // than the room, it scrolls to keep the cursor on the
                // row, as a prompt does, with an … at either end that
                // is cut. In cells, as a wide character takes two.
                let typed: Vec<char> = query.chars().collect();
                let xs = Layout::default().cells(&typed);
                let (len, cells) = (typed.len(), xs[typed.len()]);
                let lead = match "menu: ".len() + cells <= room {
                    true => "menu: ",
                    false => "",
                };
                let room = room - lead.len();
                // The cursor's cell, and the end and cells of the glyph
                // it is on.
                let at = xs[at_char];
                let end = match at_char < len {
                    true => layout::glyph(&xs, at_char).1,
                    false => len,
                };
                let on = xs[end] - at;
                let start = |i: usize| layout::glyph_start(&xs, i);
                let from = (0..=at_char)
                    .find(|&i| start(i) && usize::from(i > 0) + at - xs[i] + on <= room)
                    .unwrap_or(at_char);
                let cut = usize::from(from > 0);
                let to = match cut + cells - xs[from] <= room {
                    true => len,
                    // Short of an … after it, but not of the cursor's
                    // glyph, whole.
                    false => (end..len)
                        .rev()
                        .find(|&j| start(j) && cut + xs[j] - xs[from] < room)
                        .unwrap_or(end),
                };
                let mut shown = String::new();
                if room > 0 {
                    shown.extend((from > 0).then_some('…'));
                    shown.extend(&typed[from..to]);
                    // Where the cursor's glyph left a cell for it.
                    let more = to < len && cut + xs[to] - xs[from] < room;
                    shown.extend(more.then_some('…'));
                }
                cursor = Some((x + lead.len() + (cut + at - xs[from]).min(room), rule));
                format!("{lead}{shown}")
            }
        };
        Self::draw_rule(cx, g, rule, &name, back);

        for y in rows.clone() {
            g.fill_row(y, Style::default());
        }
        if count == 0 {
            let none: Vec<char> = " No matches".chars().collect();
            runes(g, Region::new(0, w), 0, rows.start, &none, Style::default());
        }
        // A list that does not fit gives its last column to a thumb,
        // where the text has its scrollbar.
        let span = self.scrollbar(cx.room).map(|(_, _, span)| span);
        let bar = span.is_some();
        let thumb = span.map_or((0, 0), |s| s.thumb(len));
        let w = w - usize::from(bar);
        let line = Region::new(0, w);
        let first = rows.start;
        for (y, (i, &item)) in rows.zip(listed.iter().enumerate().skip(top)) {
            let st = match i == at {
                true => theme[Element::Selection],
                false => Style::default(),
            };
            g.fill_row(y, st);
            if bar {
                let st = match (thumb.0..thumb.1).contains(&(y - first)) {
                    true => theme[Element::ScrollbarThumb],
                    false => theme[Element::ScrollbarTrack],
                };
                // The pointed row's place in the list, as the text's
                // bar marks the cursor's.
                let row = y - first;
                let held = (row * count).div_ceil(len)..((row + 1) * count).div_ceil(len);
                let (glyph, st) = match held.contains(&at) {
                    true => ("▌", mark(theme[Element::ScrollbarCursor], st)),
                    false => (" ", st),
                };
                g.put(w, y, glyph, st, None);
            }
            let label: Vec<char> = item.label(cx).chars().collect();
            let Some(cmd) = item.command() else {
                runes(g, line, 0, y, &label, theme[Element::SeparatorName]);
                continue;
            };
            let used = 1 + runes(g, line, 1, y, &label, st);
            let key = cx.keymap.find(&cmd, cx.scope);
            let Some(key) = key.map(|k| k.to_string()) else {
                continue;
            };
            let key: Vec<char> = key.chars().collect();
            let cells = Layout::default().cells(&key)[key.len()];
            if used + 2 + cells < w {
                runes(g, line, w - 1 - cells, y, &key, st);
            }
        }
        cursor
    }
}
