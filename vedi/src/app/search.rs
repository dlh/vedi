//! The / and ? prompts, searching as the line is typed, and n and N.

use crate::app::text_view::{Origin, Outcome};
use crate::app::views::Role;
use crate::app::{App, Flow, Focus, Kind};
use crate::text::search::{Matcher, Query};
use crate::view::screen::Terminal;

impl<T: Terminal> App<T> {
    /// Opens the / prompt, or the ? prompt if `back`.
    pub(super) fn open_search(&mut self, back: bool) {
        self.focus(Focus::Prompting(Kind::Search { back }));
        self.end_drag();
        self.origin = Some(self.views.shown.origin());
        self.search.open(if back { '?' } else { '/' });
    }

    /// Alt+n: the / ? or & prompt goes to, or lists, the lines without
    /// a match, or with one again.
    pub(super) fn toggle_negate(&mut self, kind: Kind) {
        // map binds search_negate at / ? and & alone.
        if kind != Kind::Command {
            self.line_mut(kind).toggle_negate();
            self.prompt_edited(kind);
        }
    }

    /// Searches for the line as it is now, from the origin; empty, it
    /// shows the origin as it was.
    pub(super) fn search_typed(&mut self, back: bool) {
        let Some(o) = &self.origin else {
            return;
        };
        let q = self.search.query();
        let mode = self.settings.search_mode();
        if q.pattern.is_empty() {
            self.views.shown.back_to(o);
            self.views.shown.rematch(mode);
        } else {
            self.views
                .shown
                .search_from(o, Matcher::new(&q, mode), back);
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
        let negate = self.search.negated();
        let pattern = if line.is_empty() {
            self.views.shown.renegate(negate);
            None
        } else {
            let q = Query {
                pattern: line.into(),
                negate,
            };
            Some(Matcher::new(&q, self.settings.search_mode()))
        };
        if let Some(bad) = pattern.as_ref().and_then(bad_regex) {
            return bad;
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

    /// Puts the view back where `o` was, read as the settings now say:
    /// a mode changed at the prompt outlasts it.
    fn restore(&mut self, o: &Origin) {
        self.views.shown.back_to(o);
        self.follow_mode();
    }

    /// Reads the filter's query and every view's search as the settings
    /// now say; at a prompt, the line as typed.
    pub(super) fn search_mode_changed(&mut self) {
        if let Focus::Prompting(kind) = self.focus {
            self.prompt_edited(kind);
        }
        self.follow_mode();
    }

    /// Brings every holder of a search to the settings' mode. The view
    /// a / prompt is over, and the list when it is that view, wait for
    /// the prompt to close: they are what the search goes back to.
    fn follow_mode(&mut self) {
        let mode = self.settings.search_mode();
        let waiting =
            matches!(self.focus, Focus::Prompting(Kind::Search { .. })).then(|| self.views.role());
        self.views.rematch_under(mode);
        if waiting.is_none() {
            self.views.shown.rematch(mode);
        }
        if waiting != Some(Role::List) {
            self.rematch_filter(mode);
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

/// What a search for `m` says when its regex does not compile.
pub(super) fn bad_regex(m: &Matcher) -> Option<Flow> {
    m.error().map(|e| Flow::Fail(format!("bad regex: {e}")))
}
