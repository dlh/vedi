//! What a prompt opened by a tap carries, for a screen with no keys at
//! hand: a ✕ at the end of its row, to cancel the line, and over an
//! empty / ? or : line the lines entered there before, the newest
//! nearest. A tap picks, on its release: a search is entered, and a
//! command put on the line for Enter, as one may quit or write a file.
//! Enter has no control: the keyboard a line is typed on has the key,
//! and need not have Esc.

use std::ops::Range;

use crate::app::draw::{named_rule, runes};
use crate::app::event::{Mouse, MouseKind};
use crate::app::{App, Flow, Focus, Kind};
use crate::input::key::{Key, KeyCode, Mods};
use crate::view::screen::{Grid, Region, Terminal};
use crate::view::style::{Element, Style};

/// The cells the ✕ takes of the prompt's row: its glyph, a blank
/// either side, and one before those.
const CONTROL_CELLS: usize = 4;

/// Its cells on a screen under `WIDE_COLS`: its glyph and a blank
/// after it.
const NARROW_CELLS: usize = 2;

/// The narrowest screen with room for the wider ✕ and a line.
const WIDE_COLS: usize = 24;

/// The narrowest with room for either.
const MIN_COLS: usize = 8;

/// The most lines to recall shown: the few a tap is quicker for than
/// typing.
const RECALLS: usize = 5;

/// What a tap at a prompt picks.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum Tap {
    Cancel,
    /// The line entered this many before the newest.
    Recall(usize),
    /// The rule over those lines, which picks nothing and keeps the
    /// press from what it covers.
    Rule,
}

impl<T: Terminal> App<T> {
    /// The cells at the end of the prompt's row the ✕ takes: none at a
    /// prompt a key opened.
    pub(super) fn tap_cells(&self) -> usize {
        let (w, _) = self.screen.size();
        match w {
            _ if !self.tapped || self.prompt().is_none() || w < MIN_COLS => 0,
            _ if w < WIDE_COLS => NARROW_CELLS,
            _ => CONTROL_CELLS,
        }
    }

    /// Whether button 1's event is a tap's: one on the ✕ or a line to
    /// recall, or after a press on one. Any other is the
    /// scrollbar's, or no one's, as at a prompt a key opened.
    pub(super) fn tap_takes(&self, m: Mouse) -> bool {
        let button = !matches!(m.kind, MouseKind::Wheel { .. });
        // The wheel over the text comes here: it looks for no control.
        if self.focus == Focus::Viewing || !self.tapped || !button || self.mouse.on_bar() {
            return false;
        }
        self.tap.on().is_some() || self.tap_target(m.x, m.y).is_some()
    }

    /// The lines to recall, newest first, the rule's screen row over
    /// them and their rows, the newest's last: at most `RECALLS`, and
    /// half the text's rows. `None` once the line has text, at the &
    /// prompt, whose list is there, and with nothing entered before.
    fn recalls(&self) -> Option<(usize, Range<usize>, Vec<String>)> {
        if !self.tapped
            || !matches!(
                self.focus,
                Focus::Prompting(Kind::Search { .. } | Kind::Command)
            )
        {
            return None;
        }
        let p = self.prompt().filter(|p| p.text().is_empty())?;
        let bottom = self.text_rows();
        let lines: Vec<String> = p.recalled().take(RECALLS.min(bottom / 2)).collect();
        let rule = bottom.checked_sub(lines.len() + 1)?;
        (!lines.is_empty()).then_some((rule, rule + 1..bottom, lines))
    }

    /// What a tap on cell (`x`, `y`) picks.
    fn tap_target(&self, x: usize, y: usize) -> Option<Tap> {
        let (w, h) = self.screen.size();
        let cells = self.tap_cells();
        if y + 1 == h && cells > 0 && x + cells >= w {
            return Some(Tap::Cancel);
        }
        let (rule, rows, _) = self.recalls()?;
        match rows.contains(&y) {
            true => Some(Tap::Recall(rows.end - 1 - y)),
            false => (y == rule).then_some(Tap::Rule),
        }
    }

    /// Button 1 at a prompt a tap opened: a press on the ✕ or a line,
    /// let go there, picks it. Motion off it lets go of it, and
    /// motion onto one from a press elsewhere takes hold of nothing.
    pub(super) fn tap_mouse(&mut self, m: Mouse) -> Flow {
        let on = self.tap_target(m.x, m.y);
        match m.kind {
            MouseKind::Wheel { .. } => {}
            MouseKind::Press => {
                self.mouse.down();
                self.tap.press(on);
            }
            MouseKind::Drag => self.tap.moved(on),
            MouseKind::Release => {
                self.mouse.release();
                if let Some(tap) = self.tap.release(on) {
                    return self.pick_tap(tap);
                }
            }
        }
        Flow::Continue
    }

    /// Cancels the line as Esc does, or puts a line entered before on
    /// it, and enters that at / and ? as Enter does.
    fn pick_tap(&mut self, tap: Tap) -> Flow {
        let key = |code| Key::new(code, Mods::NONE);
        match (tap, self.focus) {
            (Tap::Cancel, _) => self.key(key(KeyCode::Esc), None),
            (Tap::Recall(back), Focus::Prompting(kind)) => {
                self.recall_line(kind, back);
                match kind {
                    Kind::Search { .. } => self.key(key(KeyCode::Enter), None),
                    Kind::Command | Kind::Filter => Flow::Continue,
                }
            }
            (Tap::Rule, _) | (Tap::Recall(_), Focus::Viewing) => Flow::Continue,
        }
    }

    /// Draws the ✕ at the end of row `y` in `st`, between blanks where
    /// there is room for them.
    pub(super) fn draw_tap_controls(&self, g: &mut Grid, y: usize, st: Style) {
        let (w, cells) = (g.width(), self.tap_cells());
        let line = Region::new(0, w);
        match cells {
            0 => {}
            NARROW_CELLS => drop(runes(g, line, w - cells, y, &['✕'], st)),
            _ => drop(runes(g, line, w - cells + 1, y, &[' ', '✕', ' '], st)),
        }
    }

    /// Draws the lines to recall over the bottom text rows, under a
    /// rule: each as its prompt shows it, the one pressed in the
    /// selection's style.
    pub(super) fn draw_recalls(&self, g: &mut Grid) {
        let Some((rule, rows, lines)) = self.recalls() else {
            return;
        };
        let w = g.width();
        let line = Region::new(0, w);
        let theme = self.theme();
        g.fill_row(rule, Style::default());
        let name: Vec<char> = "recent".chars().collect();
        named_rule(g, line, 0, rule, &name, &theme);
        for (i, text) in lines.iter().enumerate() {
            let y = rows.end - 1 - i;
            let st = match self.tap.on() == Some(Tap::Recall(i)) {
                true => theme[Element::Selection],
                false => Style::default(),
            };
            g.fill_row(y, st);
            let text: Vec<char> = text.chars().collect();
            runes(g, line, 1, y, &text, st);
        }
    }
}
