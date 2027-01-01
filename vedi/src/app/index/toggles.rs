//! The buttons at the end of the index's status row: where they are,
//! what a click on one does, and how they are drawn.

use crate::app::draw::runes;
use crate::app::help::help_glyphs;
use crate::app::status::cells;
use crate::app::views::Role;
use crate::app::{App, Flow, Focus};
use crate::input::action::Command;
use crate::input::setting::{self, Verb};
use crate::view::screen::{Grid, Region, Terminal};
use crate::view::style::Style;

/// The settings the index's status row has a button for, and each
/// one's word there.
const TOGGLES: [(&str, &str); 2] = [("index_tree", "tree"), ("index_titles", "titles")];

/// The cells of the status row the buttons leave the summary.
const SUMMARY_COLS: usize = 30;

/// A button for a setting of the index.
pub(in crate::app) struct Toggle {
    verb: &'static Verb,
    label: String,
    on: bool,
    /// The cells it takes: its label and a blank either side.
    cells: usize,
}

/// The cells `toggles` take.
pub(in crate::app) fn toggle_cells(toggles: &[Toggle]) -> usize {
    toggles.iter().map(|t| t.cells).sum()
}

impl<T: Terminal> App<T> {
    /// The buttons at the end of the index's status row, one for each
    /// setting that says what it lists, each naming the key that steps
    /// its setting: none on a screen that would not leave the summary
    /// `SUMMARY_COLS`.
    pub(in crate::app) fn index_toggles(&self) -> Vec<Toggle> {
        let (w, _) = self.screen.size();
        let shown = self.views.role() == Role::Index
            && self.focus == Focus::Viewing
            && self.menu.is_none()
            && self.settings.status_line
            && self.status.is_none();
        if !shown {
            return Vec::new();
        }
        let keys = self.bindings.keymap();
        let toggle = |(name, word): (&'static str, &str)| {
            let verb = setting::verb(name)?;
            let cycles = |c: &Command| c.cycle.as_ref().is_some_and(|a| a.verb.name == name);
            let key = keys.find_by(cycles, self.views.key_scope());
            let label = match key {
                Some(k) => format!("{} {word}", help_glyphs(&k.to_string())),
                None => word.to_string(),
            };
            Some(Toggle {
                verb,
                on: verb.value(&self.settings) == "yes",
                cells: cells(&label) + 2,
                label,
            })
        };
        let toggles: Vec<Toggle> = TOGGLES.into_iter().filter_map(toggle).collect();
        // A key may be named at any length.
        let taken: usize = toggles.iter().map(|t| t.cells).sum();
        match taken + SUMMARY_COLS <= w {
            true => toggles,
            false => Vec::new(),
        }
    }

    /// The cells those buttons take.
    fn index_toggle_cells(&self) -> usize {
        toggle_cells(&self.index_toggles())
    }

    /// The setting whose button is at cell `x` of the status row.
    pub(in crate::app) fn index_toggle_at(&self, x: usize) -> Option<&'static Verb> {
        let (w, _) = self.screen.size();
        let toggles = self.index_toggles();
        let mut end = w.checked_sub(toggle_cells(&toggles))?;
        if x < end {
            return None;
        }
        toggles.iter().find_map(|t| {
            end += t.cells;
            (x < end).then_some(t.verb)
        })
    }

    /// Steps the setting a button is for, as its key does.
    pub(in crate::app) fn toggle_index(&mut self, verb: &'static Verb) -> Flow {
        match Command::cycle(verb).cycle {
            Some(arg) => self.cycle(&arg),
            None => Flow::Continue,
        }
    }

    /// Draws `toggles` at the end of row `y`: each label in `on` while
    /// its setting is, else in `off`, the row's own.
    pub(in crate::app) fn draw_index_toggles(
        &self,
        g: &mut Grid,
        y: usize,
        toggles: &[Toggle],
        (on, off): (Style, Style),
    ) {
        let line = Region::new(0, g.width());
        let mut x = g.width().saturating_sub(toggle_cells(toggles));
        for t in toggles {
            // The label alone, so two that are on stay two.
            let label: Vec<char> = t.label.chars().collect();
            let st = if t.on { on } else { off };
            runes(g, line, x + 1, y, &label, st);
            x += t.cells;
        }
    }

    /// Whether a button shows `verb`'s value: stepping it then needs no
    /// message.
    pub(in crate::app) fn index_shows(&self, verb: &str) -> bool {
        TOGGLES.iter().any(|(name, _)| *name == verb) && self.index_toggle_cells() > 0
    }
}
