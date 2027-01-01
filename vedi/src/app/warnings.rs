//! What vedi warned of, kept for `:warnings`: the status line holds one
//! message, and only until the next key.

use crate::app::copy::By;
use crate::app::help::parts_buffer;
use crate::app::status::{Said, Tone};
use crate::app::text_view::{Start, TextView};
use crate::app::views::Aside;
use crate::app::{App, Flow};
use crate::view::charset;
use crate::view::screen::Terminal;

/// How many warnings are kept: a command that fails on every file of
/// many thousands warns of each.
pub(super) const KEPT: usize = 1000;

impl<T: Terminal> App<T> {
    /// Puts what vedi could not do, unasked, on the status line until
    /// the next key, and keeps it for `:warnings`.
    pub fn warn(&mut self, msg: String) {
        let msg = self.record_warning(msg);
        self.status = Some(Said {
            tone: Tone::Error,
            msg,
            by: By::Key,
        });
    }

    /// Keeps `msg` for `:warnings`, once and where it first came
    /// however often it is warned of, as a reload warns again; the
    /// oldest goes for one past `KEPT`. Returns it as the status line
    /// says it: after how many are kept, when it is not alone.
    pub(super) fn record_warning(&mut self, msg: String) -> String {
        if !self.warnings.contains(&msg) {
            if self.warnings.len() == KEPT {
                self.warnings.pop_front();
            }
            self.warnings.push_back(msg.clone());
        }
        match self.warnings.len() {
            1 => msg,
            n => format!("{n} warnings: {msg}"),
        }
    }

    /// Shows the warnings, a line each, as a text to select and copy.
    pub(super) fn show_warnings(&mut self) -> Flow {
        if self.warnings.is_empty() {
            return Flow::Say("no warnings".to_string());
        }
        // A file's name may hold what the text would read as a line's
        // end or a color.
        let shown = |c: char| match c.is_control() || charset::is_bidi_control(c) {
            true => char::REPLACEMENT_CHARACTER,
            false => c,
        };
        let text: String = (self.warnings.iter())
            .flat_map(|w| w.chars().map(shown).chain(['\n']))
            .collect();
        let view = TextView::new(parts_buffer(&[&text]), Start::default(), self.geometry());
        self.raise_aside(Aside::Warnings, view);
        Flow::Continue
    }
}
