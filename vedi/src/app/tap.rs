//! What a click does at a prompt.
//!
//! - A prompt's row ends in a ✕, to cancel the line: the keyboard at
//!   hand may have no Esc.
//! - The / ? and & prompts' rows have a button for each search mode
//!   before it, on a screen with room. A click on one, or on a mode's
//!   word on a narrower row, switches the mode.
//! - A prompt a tap opened has more, for a screen with no keys at hand:
//!   over an empty / ? or : line, the lines entered there before, the
//!   newest nearest.
//!
//! A tap picks on its release. A search is entered; a command is put on
//! the line for Enter, as it may quit or write a file. Enter has no
//! control: the keyboard a line is typed on has that key, and need not
//! have Esc.

use std::ops::Range;

use crate::app::draw::{named_rule, runes};
use crate::app::event::{Mouse, MouseKind};
use crate::app::search::SearchMode;
use crate::app::status::{cells, line_cells};
use crate::app::{App, Flow, Focus, Kind};
use crate::input::action::Command;
use crate::input::key::{Key, KeyCode, Mods};
use crate::input::keymap::Scope;
use crate::input::setting;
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

/// The narrowest screen with room for the / ? and & prompts' mode
/// buttons, the ✕ and a line.
const MODE_COLS: usize = 40;

/// The cells of the row left to the line for the buttons to name
/// their keys.
const LINE_COLS: usize = 24;

/// The most lines to recall shown: the few a tap is quicker for than
/// typing.
const RECALLS: usize = 5;

/// What a tap at a prompt picks.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum Tap {
    Cancel,
    /// A search mode's button, or its word.
    Mode(SearchMode),
    /// The line entered this many before the newest.
    Recall(usize),
    /// The rule over those lines, which picks nothing and keeps the
    /// press from what it covers.
    Rule,
}

/// A search mode's button.
struct Button {
    mode: SearchMode,
    label: String,
    /// The mode is other than the default.
    on: bool,
    /// The cells it takes: a blank either side of its widest label.
    cells: usize,
}

impl<T: Terminal> App<T> {
    /// The cells at the end of the prompt's row its controls take.
    pub(super) fn tap_cells(&self) -> usize {
        self.cancel_cells() + self.mode_cells()
    }

    /// The cells at the end of the row, before any ✕, the search modes'
    /// buttons take.
    pub(super) fn mode_cells(&self) -> usize {
        self.mode_buttons().iter().map(|b| b.cells).sum()
    }

    /// The search modes' buttons at a / ? or & prompt, on a screen with
    /// room, one for each. The case's names which of its three it is
    /// in, and is off for the default, smart case. Each names the key
    /// that switches it where that leaves the line `LINE_COLS`, but at
    /// a prompt a tap opened, with no keys at hand. None where what the
    /// prompt found would not fit beside them.
    fn mode_buttons(&self) -> Vec<Button> {
        let (w, _) = self.screen.size();
        let Focus::Prompting(kind @ (Kind::Search { .. } | Kind::Filter)) = self.focus else {
            return Vec::new();
        };
        if w < MODE_COLS {
            return Vec::new();
        }
        let not = self.prompt().is_some_and(|p| p.negated());
        let buttons = |keys: [Option<String>; 3]| -> Vec<Button> {
            let named = |word: &str, key: &Option<String>| match key {
                Some(key) => format!("{key} {word}"),
                None => word.to_string(),
            };
            (SearchMode::ALL.iter().zip(&keys))
                .map(|(&mode, key)| {
                    let (word, on) = mode.state(&self.settings, not);
                    Button {
                        mode,
                        label: named(word, key),
                        on,
                        cells: cells(&named(mode.widest(), key)) + 2,
                    }
                })
                .collect()
        };
        let keyed = match self.tapped {
            true => Vec::new(),
            false => buttons(self.mode_key_names(kind)),
        };
        // What was found outranks the buttons: they name no keys, then
        // go, where it would not fit beside the line with them. Gone,
        // the row names the modes in words, which a click switches too.
        let p = self.prompt();
        let found = p.and_then(|p| self.prompt_found(p));
        let line = p.map_or(0, |p| cells(&p.line()));
        let need = line + found.as_ref().map_or(0, |f| 2 + cells(f));
        let room = w - self.cancel_cells();
        let fits = |b: &[Button]| need + b.iter().map(|b| b.cells).sum::<usize>() <= room;
        let taken: usize = keyed.iter().map(|b| b.cells).sum();
        let plain = buttons([None, None, None]);
        if !keyed.is_empty() && room >= taken + LINE_COLS && fits(&keyed) {
            keyed
        } else if fits(&plain) || found.is_none() || need > room {
            // No found to make room for, or none there is room for.
            plain
        } else {
            Vec::new()
        }
    }

    /// The command the key bound to `mode`'s setting at the prompt
    /// runs, with the values it steps through; unbound, the setting's
    /// own. None for not, which has no setting.
    fn mode_command(&self, kind: Kind, mode: SearchMode) -> Option<Command> {
        let name = mode.setting()?;
        let cycles = |c: &Command| mode.switched_by(c);
        let at = Scope::Prompt(Some(kind.prompt()));
        let keys = self.bindings.keymap();
        let bound = keys.find_by(cycles, at).and_then(|k| keys.lookup(k, at));
        bound.or_else(|| Some(Command::cycle(setting::verb(name)?)))
    }

    /// The cells at the end of the prompt's row the ✕ takes.
    fn cancel_cells(&self) -> usize {
        let (w, _) = self.screen.size();
        match w {
            _ if self.prompt().is_none() || w < MIN_COLS => 0,
            _ if w < WIDE_COLS => NARROW_CELLS,
            _ => CONTROL_CELLS,
        }
    }

    /// Whether button 1's event at a prompt is a tap's: one on a
    /// control, a search mode's word or a line to recall, or after a
    /// press on one. Any other is the
    /// scrollbar's, or no one's.
    pub(super) fn tap_takes(&self, m: Mouse) -> bool {
        let button = !matches!(m.kind, MouseKind::Wheel { .. } | MouseKind::Scroll { .. });
        // The wheel over the text comes here: it looks for no control.
        if self.focus == Focus::Viewing || !button || self.mouse.on_bar() {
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
        // One row is the text's: the prompt's is not drawn.
        if h < 2 {
            return None;
        }
        let (cancel, modes) = (self.cancel_cells(), self.mode_cells());
        if y + 1 == h && cancel > 0 && x + cancel >= w {
            return Some(Tap::Cancel);
        }
        if y + 1 == h && x + cancel + modes >= w {
            let mut end = w - cancel - modes;
            return (self.mode_buttons().iter())
                .find(|b| {
                    end += b.cells;
                    x < end
                })
                .map(|b| Tap::Mode(b.mode));
        }
        // A mode's word at the right of the row's cells before those.
        if let Some(p) = self.prompt().filter(|_| y + 1 == h) {
            let w = w - cancel - modes;
            let right = self.prompt_right(p, w, line_cells(p, w));
            let mode = right.and_then(|(at, right)| right.mode_at(x.checked_sub(at)?));
            if let Some(mode) = mode {
                return Some(Tap::Mode(mode));
            }
        }
        let (rule, rows, _) = self.recalls()?;
        match rows.contains(&y) {
            true => Some(Tap::Recall(rows.end - 1 - y)),
            false => (y == rule).then_some(Tap::Rule),
        }
    }

    /// Button 1 at a prompt: a press on a control or a line, let go
    /// there, picks it. Motion off it lets go of it, and
    /// motion onto one from a press elsewhere takes hold of nothing.
    pub(super) fn tap_mouse(&mut self, m: Mouse) -> Flow {
        let on = self.tap_target(m.x, m.y);
        match m.kind {
            MouseKind::Wheel { .. } | MouseKind::Scroll { .. } => {}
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

    /// Cancels the line as Esc does, switches a search mode as its key
    /// does, or puts a line entered before on the line, and enters that
    /// at / and ? as Enter does.
    fn pick_tap(&mut self, tap: Tap) -> Flow {
        let key = |code| Key::new(code, Mods::NONE);
        match (tap, self.focus) {
            (Tap::Cancel, _) => self.key(key(KeyCode::Esc), None),
            (Tap::Mode(SearchMode::Not), Focus::Prompting(kind)) => {
                self.toggle_negate(kind);
                Flow::Continue
            }
            (Tap::Mode(mode), Focus::Prompting(kind)) => match self.mode_command(kind, mode) {
                Some(cmd) => self.prompt_command(kind, cmd),
                None => Flow::Continue,
            },
            (Tap::Recall(back), Focus::Prompting(kind)) => {
                self.recall_line(kind, back);
                match kind {
                    Kind::Search { .. } => self.key(key(KeyCode::Enter), None),
                    Kind::Command | Kind::Filter => Flow::Continue,
                }
            }
            (Tap::Rule, _) | (Tap::Recall(_) | Tap::Mode(_), Focus::Viewing) => Flow::Continue,
        }
    }

    /// Draws the controls at the end of row `y`: each search mode's
    /// label, in `st` while its mode is on, and the ✕ in `st`, between
    /// blanks where there is room for them.
    pub(super) fn draw_tap_controls(&self, g: &mut Grid, y: usize, st: Style) {
        let (w, cancel) = (g.width(), self.cancel_cells());
        let line = Region::new(0, w);
        match cancel {
            0 => {}
            NARROW_CELLS => drop(runes(g, line, w - cancel, y, &['✕'], st)),
            _ => drop(runes(g, line, w - cancel + 1, y, &[' ', '✕', ' '], st)),
        }
        let mut x = w - cancel - self.mode_cells();
        for b in self.mode_buttons() {
            // The label alone, so two that are on stay two.
            let st = if b.on { st } else { Style::default() };
            let at = x + (b.cells - cells(&b.label)) / 2;
            let label: Vec<char> = b.label.chars().collect();
            runes(g, line, at, y, &label, st);
            x += b.cells;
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
