//! The / and ? prompts, searching as the line is typed, and n and N.

use crate::app::text_view::{Origin, Outcome};
use crate::app::views::Role;
use crate::app::{App, Flow, Focus, Kind};
use crate::text::search::{Matcher, Mode};
use crate::view::screen::Terminal;

impl<T: Terminal> App<T> {
    /// Opens the / prompt, or the ? prompt if `back`.
    pub(super) fn open_search(&mut self, back: bool) {
        self.focus(Focus::Prompting(Kind::Search { back }));
        self.end_drag();
        self.origin = Some(self.views.shown.origin());
        self.negate = false;
        self.search.open(if back { '?' } else { '/' });
    }

    /// How the open prompt reads its line: as the settings say, negated
    /// or not.
    pub(super) fn prompt_mode(&self) -> Mode {
        Mode {
            negate: self.negate,
            ..self.settings.search_mode()
        }
    }

    /// Alt+n: the / ? or & prompt goes to, or lists, the lines without
    /// a match, or with one again.
    pub(super) fn toggle_negate(&mut self, kind: Kind) {
        if kind == Kind::Command {
            return;
        }
        self.negate = !self.negate;
        match kind {
            Kind::Search { back } => self.search_typed(back),
            _ => self.query_changed(),
        }
    }

    /// Searches for the line as it is now, from the origin; empty, it
    /// shows the origin as it was.
    pub(super) fn search_typed(&mut self, back: bool) {
        let Some(o) = &self.origin else {
            return;
        };
        let line = self.search.text();
        let mode = self.prompt_mode();
        if line.is_empty() {
            self.views.shown.back_to(o);
            self.views.shown.rematch(mode);
        } else {
            self.views
                .shown
                .search_from(o, Matcher::with_mode(&line, mode), back);
        }
    }

    /// Enter: searches for `line` from the origin once more, so a
    /// line read since counts; empty, it repeats the last pattern the
    /// prompt's way, negated or not.
    pub(super) fn search_submit(&mut self, line: &str, back: bool) -> Flow {
        let Some(o) = self.origin.take() else {
            return Flow::Continue;
        };
        self.restore(&o);
        if line.is_empty() {
            self.views.shown.reread(self.prompt_mode());
        }
        let pattern = (!line.is_empty()).then(|| Matcher::with_mode(line, self.prompt_mode()));
        if let Some(e) = pattern.as_ref().and_then(Matcher::error) {
            return Flow::Fail(format!("bad regex: {e}"));
        }
        let found = self.views.shown.search(pattern, back);
        self.report(found)
    }

    /// Esc, Ctrl+g or Ctrl+c: the view as it was when the prompt
    /// opened, or as scrolled since.
    pub(super) fn search_cancel(&mut self) {
        if let Some(o) = self.origin.take() {
            self.restore(&o);
        }
    }

    /// Puts the view back where `o` was, its search and a list under
    /// it read as the settings now say: a mode changed at the prompt
    /// outlasts it.
    fn restore(&mut self, o: &Origin) {
        self.views.shown.back_to(o);
        let mode = self.settings.search_mode();
        if self.views.role() == Role::List {
            self.rematch_filter(mode);
        }
        self.views.shown.rematch(mode);
    }

    /// Reads the text's search, and the filter's query, as the settings
    /// now say; at a prompt, the line as typed. A list a search prompt
    /// is over waits for the prompt to close, as its lines are what the
    /// search goes back to.
    pub(super) fn search_mode_changed(&mut self) {
        let mode = self.settings.search_mode();
        self.views.text_mut().rematch(mode);
        match self.focus {
            Focus::Prompting(Kind::Search { back }) => self.search_typed(back),
            Focus::Prompting(Kind::Filter) => self.query_changed(),
            Focus::Viewing | Focus::Prompting(Kind::Command) => self.rematch_filter(mode),
        }
    }

    /// What to say of what a search found.
    pub(super) fn report(&self, found: Outcome) -> Flow {
        match found {
            Outcome::NoPattern => Flow::Fail("no search pattern".into()),
            Outcome::NotFound => Flow::Fail(format!(
                "not found: {}",
                self.views.shown.matcher().said("")
            )),
            Outcome::Wrapped => Flow::Say("search wrapped".into()),
            Outcome::Found => Flow::Continue,
        }
    }
}
