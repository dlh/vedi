//! The text views, one shown over the rest: the text, the filter's
//! list over it, help or about over either.

use std::mem;

use crate::app::text_view::TextView;
use crate::input::keymap::{Scope, View};
use crate::text::search::Mode;

/// What a view is, in the order they stack: a view is raised only over
/// a lower role.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Role {
    Text,
    List,
    Help,
    About,
}

impl Role {
    /// Whether it is a page of vedi's own over the text, help or about,
    /// which any key but a motion or a search returns from.
    #[inline]
    pub(super) fn is_page(self) -> bool {
        matches!(self, Role::Help | Role::About)
    }
}

pub(super) struct Views {
    /// The view shown.
    pub(super) shown: TextView,
    role: Role,
    /// The views the shown one is over, lowest first: the text, then
    /// the list when a page is over it.
    under: Vec<(Role, TextView)>,
}

impl Views {
    pub(super) fn new(text: TextView) -> Views {
        Views {
            shown: text,
            role: Role::Text,
            under: Vec::with_capacity(2),
        }
    }

    /// The shown view's role.
    #[inline]
    pub(super) fn role(&self) -> Role {
        self.role
    }

    /// Where a key pressed over the shown view is looked up; about is
    /// a page as help is.
    pub(super) fn key_scope(&self) -> Scope {
        Scope::View(Some(match self.role {
            Role::Text => View::Text,
            Role::List => View::Filter,
            Role::Help | Role::About => View::Help,
        }))
    }

    /// Whether a view of `role` is shown or under the shown one.
    #[inline]
    pub(super) fn holds(&self, role: Role) -> bool {
        self.role == role || self.under.iter().any(|(r, _)| *r == role)
    }

    /// The text's view, shown or under.
    #[inline]
    pub(super) fn text(&self) -> &TextView {
        self.under.first().map_or(&self.shown, |(_, v)| v)
    }

    #[inline]
    pub(super) fn text_mut(&mut self) -> &mut TextView {
        self.under.first_mut().map_or(&mut self.shown, |(_, v)| v)
    }

    /// The text's buffer and the view of `role`, which must be held.
    pub(super) fn text_and(&mut self, role: Role) -> (&TextView, &mut TextView) {
        debug_assert!(self.holds(role) && role != Role::Text);
        if self.role == role {
            (&self.under[0].1, &mut self.shown)
        } else {
            let (text, rest) = self.under.split_at_mut(1);
            let (_, v) = rest.iter_mut().find(|(r, _)| *r == role).unwrap();
            (&text[0].1, v)
        }
    }

    /// `TextView::release`, for each view: a key in one may move
    /// another.
    pub(super) fn release(&mut self) {
        self.shown.release();
        for (_, v) in &mut self.under {
            v.release();
        }
    }

    /// `TextView::rematch`, for each view under the shown one.
    pub(super) fn rematch_under(&mut self, mode: Mode) {
        for (_, v) in &mut self.under {
            v.rematch(mode);
        }
    }

    /// Shows `view` over the shown one, which it sets aside.
    pub(super) fn raise(&mut self, role: Role, view: TextView) {
        debug_assert!(role > self.role);
        let aside = mem::replace(&mut self.shown, view);
        self.under.push((self.role, aside));
        self.role = role;
    }

    /// Takes the shown view off, which must be of `role`, and shows the
    /// one it was over.
    pub(super) fn lower(&mut self, role: Role) -> TextView {
        debug_assert_eq!(self.role, role);
        let (r, v) = self.under.pop().expect("a view is over the text");
        self.role = r;
        mem::replace(&mut self.shown, v)
    }
}
