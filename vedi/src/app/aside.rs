//! Opening and leaving the views over the text: help, about, the
//! built-in configs and the index. Esc and q leave each alike; a page
//! also goes back on any key but a motion or a search.

use crate::app::text_view::TextView;
use crate::app::views::{Aside, Role};
use crate::app::{App, Flow};
use crate::input::action::{Action, Command};
use crate::view::screen::Terminal;

impl<T: Terminal> App<T> {
    pub(super) fn raise_aside(&mut self, aside: Aside, view: TextView) {
        self.end_drag();
        self.views.raise(aside, view);
        self.sync_view();
    }

    /// Shows the view of `role` again; false when none is held.
    pub(super) fn return_to(&mut self, role: Role) -> bool {
        let held = self.views.lower_to(role);
        if held {
            self.sync_view();
        }
        held
    }

    /// Shows the view the shown one is over.
    pub(super) fn go_back(&mut self) {
        self.views.lower(self.views.role());
        self.sync_view();
    }

    /// Lowers every set-aside view, to the text or the filter's list.
    pub(super) fn close_views(&mut self) -> Flow {
        // A double-click leaves the index with its hints up: they are
        // for its rows, and the key for a mark was asked there.
        (self.hint, self.marking) = (None, None);
        while self.views.role().is_aside() {
            self.views.lower(self.views.role());
        }
        self.sync_view();
        Flow::Continue
    }

    /// q and Esc over a set-aside view: q closes them all; Esc clears
    /// a selection, else a search's highlight, else goes back. `None`
    /// for any other key, or over the text or the list.
    pub(super) fn leave_key(&mut self, c: &Command) -> Option<Flow> {
        if !self.views.role().is_aside() {
            return None;
        }
        match c.action {
            Action::Quit => Some(self.close_views()),
            Action::ClearSelection => {
                let v = &mut self.views.shown;
                if v.has_selection() || v.highlight() {
                    v.clear_selection();
                } else {
                    self.go_back();
                }
                Some(Flow::Continue)
            }
            _ => None,
        }
    }

    /// A key over help or about: q, Esc, motions and search act as over
    /// the text, as do docs, and about and configs from help; any other key goes
    /// back. The search is the text's, as in less.
    pub(super) fn page_key(&mut self, cmd: Option<Command>) -> Flow {
        let help = self.views.role() == Role::Help;
        let stays = |c: &Command| {
            matches!(
                c.action,
                Action::Search
                    | Action::SearchBack
                    | Action::SearchNext
                    | Action::SearchPrev
                    | Action::Quit
                    | Action::ClearSelection
            ) || (matches!(c.action, Action::About | Action::Configs) && help)
                || c.action == Action::Docs
                || (c.action.is_movement()
                    && !c.extend
                    && !matches!(
                        c.action,
                        Action::GotoMark | Action::PrevMark | Action::NextMark
                    ))
        };
        match cmd {
            Some(c) if stays(&c) => self.view_key(c),
            _ => {
                self.go_back();
                Flow::Continue
            }
        }
    }
}
