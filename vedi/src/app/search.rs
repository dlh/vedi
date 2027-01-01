//! The / and ? prompts, searching as the line is typed, and n and N;
//! and the search modes those prompts and & switch.

use crate::app::text_view::{Origin, Outcome};
use crate::app::views::Role;
use crate::app::{App, Flow, Focus, Kind};
use crate::input::action::{Action, Command};
use crate::input::setting::Settings;
use crate::text::search::Case;
use crate::text::search::{Matcher, Query};
use crate::view::screen::Terminal;

/// A search mode a / ? or & prompt switches.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum SearchMode {
    Case,
    Regex,
    Not,
}

impl SearchMode {
    /// In the order a prompt names them; not last, as "not regex"
    /// would read as a plain-text search.
    pub(super) const ALL: [SearchMode; 3] = [SearchMode::Case, SearchMode::Regex, SearchMode::Not];

    /// What a prompt calls it beside its key.
    pub(super) fn name(self) -> &'static str {
        match self {
            SearchMode::Case => "case",
            SearchMode::Regex => "regex",
            SearchMode::Not => "not",
        }
    }

    /// The word for what it is set to, at a prompt `negated` or not,
    /// and whether that is other than the default.
    pub(super) fn state(self, s: &Settings, negated: bool) -> (&'static str, bool) {
        match self {
            SearchMode::Case => match s.search_case {
                Case::Smart => ("smart", false),
                Case::Sensitive => ("case", true),
                Case::Insensitive => ("nocase", true),
            },
            SearchMode::Regex => ("regex", s.search_regex),
            SearchMode::Not => ("not", negated),
        }
    }

    /// The widest word `state` has for it.
    pub(super) fn widest(self) -> &'static str {
        match self {
            SearchMode::Case => "nocase",
            SearchMode::Regex | SearchMode::Not => self.name(),
        }
    }

    /// The setting it steps; none for not, which is the line's own.
    pub(super) fn setting(self) -> Option<&'static str> {
        match self {
            SearchMode::Case => Some("search_case"),
            SearchMode::Regex => Some("search_regex"),
            SearchMode::Not => None,
        }
    }

    /// Whether `c` switches it.
    pub(super) fn switched_by(self, c: &Command) -> bool {
        match self.setting() {
            Some(name) => c.cycle.as_ref().is_some_and(|a| a.verb.name == name),
            None => c.action == Action::SearchNegate,
        }
    }
}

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
    /// shows the origin as it was. With search_as_typed off the search
    /// waits for Enter.
    pub(super) fn search_typed(&mut self, back: bool) {
        let Some(o) = &self.origin else {
            return;
        };
        if !self.settings.search_as_typed {
            return;
        }
        let q = self.search.query();
        let mode = self.settings.search_mode();
        if q.pattern.is_empty() {
            self.views.shown.stop_search();
            self.views.shown.back_to(o, &self.step);
            self.views.shown.rematch(mode, &self.step);
        } else {
            let m = Matcher::new(&q, mode);
            self.views.shown.search_from(o, m, back, &self.step);
        }
    }

    /// Enter: searches for `line` from the origin once more, so a
    /// line read since counts; empty, it repeats the last pattern the
    /// prompt's way, negated or not.
    pub(super) fn search_submit(&mut self, line: &str, back: bool) -> Flow {
        let Some(o) = self.origin.take() else {
            return Flow::Continue;
        };
        let typed = self.views.shown.take_count();
        self.restore(&o);
        let negate = self.search.negated();
        let pattern = if line.is_empty() {
            self.views.shown.renegate(negate, &self.step);
            None
        } else {
            let q = Query {
                pattern: line.into(),
                negate,
            };
            Some(Matcher::new(&q, self.settings.search_mode()))
        };
        if let Some(bad) = pattern.as_ref().and_then(bad_regex) {
            // The search made as it was typed would land as this one.
            self.views.shown.stop_search();
            return bad;
        }
        // The mode put back may make the list again: the search waits
        // for it, as a key does.
        let found = match self.list_unmade() {
            true => self.views.shown.search_later(pattern, back, typed),
            false => self.views.shown.search(pattern, back, typed, &self.step),
        };
        self.report(found)
    }

    /// Esc, Ctrl+g or Ctrl+c: the view as it was when the prompt
    /// opened, or as scrolled since.
    pub(super) fn search_cancel(&mut self) {
        if let Some(o) = self.origin.take() {
            self.views.shown.stop_search();
            self.restore(&o);
        }
    }

    /// Goes on with the search under way; once it lands, says what it
    /// found, unless it is the one a prompt makes as its line is typed.
    pub(super) fn seek(&mut self) {
        if let Some(found) = self.views.shown.seek(&self.step)
            && self.focus == Focus::Viewing
        {
            let flow = self.report(found);
            self.say(flow);
        }
    }

    /// Puts the view back where `o` was, read as the settings now say:
    /// a mode changed at the prompt outlasts it.
    fn restore(&mut self, o: &Origin) {
        self.views.shown.back_to(o, &self.step);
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
        self.views.rematch_under(mode, &self.step);
        if waiting.is_none() {
            self.views.shown.rematch(mode, &self.step);
        }
        if waiting != Some(Role::List) {
            self.rematch_filter(mode);
        }
        self.rematch_index(mode);
        self.follow_matches();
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
            Outcome::Found | Outcome::Searching => Flow::Continue,
        }
    }
}

/// What a search for `m` says when its regex does not compile.
pub(super) fn bad_regex(m: &Matcher) -> Option<Flow> {
    m.error().map(|e| Flow::Fail(format!("bad regex: {e}")))
}
