//! The buttons at the end of the index's status row: where they are,
//! what a click on one does, and how they are drawn.

use crate::app::draw::runes;
use crate::app::help::help_glyphs;
use crate::app::status::cells;
use crate::app::views::Role;
use crate::app::{App, Flow, Focus};
use crate::input::action::Command;
use crate::input::setting::{self, IndexResults};
use crate::view::screen::{Grid, Region, Terminal};
use crate::view::style::Style;

/// The settings the index's status row has a button for, and each
/// one's word there.
const TOGGLES: [(&str, &str); 2] = [("index_tree", "tree"), ("index_titles", "titles")];

/// The cells of the status row the buttons leave the summary.
const SUMMARY_COLS: usize = 30;

/// The setting with a button only while a search is highlighted in
/// the text: it lists by that.
const RESULTS: &str = "index_results";

/// The longest word index_results's button reads.
const WIDEST: &str = "no matches";

/// A button for a setting of the index.
pub(in crate::app) struct Toggle {
    /// The setting's name.
    name: &'static str,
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
        // index_results's names what is listed, and is on while that
        // is not every file.
        let results = match self.index_results() {
            IndexResults::All => ("results", false),
            IndexResults::Matches => ("matches", true),
            IndexResults::NoMatches => ("no matches", true),
        };
        let searched = self.views.text().counts();
        let toggle = |(name, word): (&'static str, &str)| {
            let verb = setting::verb(name)?;
            let on = verb.value(&self.settings) == "yes";
            let (word, on) = if name == RESULTS { results } else { (word, on) };
            let cycles = |c: &Command| c.cycle.as_ref().is_some_and(|a| a.verb.name == name);
            let key = keys.find_by(cycles, self.views.key_scope());
            let named = |word: &str| match &key {
                Some(k) => format!("{} {word}", help_glyphs(&k.to_string())),
                None => word.to_string(),
            };
            let label = named(word);
            // Room for its longest word, whichever it reads: a click
            // on it must not move the buttons, or take them away.
            let widest = if name == RESULTS { WIDEST } else { word };
            Some(Toggle {
                name,
                on,
                cells: cells(&named(widest)) + 2,
                label,
            })
        };
        let named = TOGGLES.into_iter().chain(searched.then_some((RESULTS, "")));
        let toggles: Vec<Toggle> = named.filter_map(toggle).collect();
        // A key may be named at any length.
        let taken: usize = toggles.iter().map(|t| t.cells).sum();
        match taken + SUMMARY_COLS <= w {
            true => toggles,
            false => Vec::new(),
        }
    }

    /// The name of the button at cell `x` of the status row.
    pub(in crate::app) fn index_toggle_at(&self, x: usize) -> Option<&'static str> {
        let (w, _) = self.screen.size();
        let toggles = self.index_toggles();
        let mut end = w.checked_sub(toggle_cells(&toggles))?;
        if x < end {
            return None;
        }
        toggles.iter().find_map(|t| {
            end += t.cells;
            (x < end).then_some(t.name)
        })
    }

    /// Steps the setting the button `name` is for, as its key does,
    /// but says nothing of its value: the button shows it, and what is
    /// said would take the buttons' place.
    pub(in crate::app) fn toggle_index(&mut self, name: &'static str) -> Flow {
        match setting::verb(name).and_then(|v| Command::cycle(v).cycle) {
            Some(arg) => match self.cycle(&arg) {
                Flow::Say(_) => Flow::Continue,
                flow => flow,
            },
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

    /// Whether a button shows `name`'s value: stepping it then needs no
    /// message.
    pub(in crate::app) fn index_shows(&self, name: &str) -> bool {
        self.index_toggles().iter().any(|t| t.name == name)
    }
}
