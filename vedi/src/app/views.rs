//! The text views as a stack: the text at the bottom, then each view in
//! the order it was raised, at most one per role.

use std::mem;
use std::ops::Range;

use crate::app::about::Shine;
use crate::app::configs::ConfigFile;
use crate::app::index::FileIndex;
use crate::app::text_view::{Separators, TextView};
use crate::input::keymap::{Scope, View};
use crate::text::buffer::Buffer;
use crate::text::jobs::Step;
use crate::text::search::Mode;

/// What a view is.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Role {
    Text,
    List,
    /// The built-in configs' index.
    ConfigIndex,
    /// One built-in config.
    ConfigFile,
    /// The files and titles to go to.
    Index,
    /// What vedi warned of.
    Warnings,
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

    /// Whether it has a text of vedi's own, and a cursor in it: a
    /// built-in config, the list of them, the index or the warnings.
    #[inline]
    pub(super) fn is_own_text(self) -> bool {
        matches!(
            self,
            Role::ConfigIndex | Role::ConfigFile | Role::Index | Role::Warnings
        )
    }

    /// Whether it is opened over the text, a page or a text of vedi's
    /// own, which q closes with the rest.
    #[inline]
    pub(super) fn is_aside(self) -> bool {
        match self {
            Role::ConfigIndex
            | Role::ConfigFile
            | Role::Index
            | Role::Warnings
            | Role::Help
            | Role::About => true,
            Role::Text | Role::List => false,
        }
    }

    /// Whether the text's marks work from it: the text and the list.
    #[inline]
    pub(super) fn has_marks(self) -> bool {
        match self {
            Role::Text | Role::List => true,
            Role::ConfigIndex
            | Role::ConfigFile
            | Role::Index
            | Role::Warnings
            | Role::Help
            | Role::About => false,
        }
    }

    /// Whether the scrollbar shows the cursor's row: a page has no
    /// cursor of its own.
    #[inline]
    pub(super) fn bar_cursor(self) -> bool {
        match self {
            Role::Text
            | Role::List
            | Role::ConfigIndex
            | Role::ConfigFile
            | Role::Index
            | Role::Warnings => true,
            Role::Help | Role::About => false,
        }
    }

    /// Whether the scrollbar shows the search's matches: in the list,
    /// every line matches the query.
    #[inline]
    pub(super) fn bar_matches(self) -> bool {
        match self {
            Role::List => false,
            Role::Text
            | Role::Help
            | Role::About
            | Role::ConfigIndex
            | Role::ConfigFile
            | Role::Index
            | Role::Warnings => true,
        }
    }

    /// The rows between its inputs: a built-in config's rule under its
    /// line, the text's names when `named`, none otherwise.
    #[inline]
    pub(super) fn separators(self, named: bool) -> Separators {
        match self {
            Role::ConfigFile => Separators::Between,
            Role::ConfigIndex | Role::Index | Role::Warnings => Separators::Off,
            Role::Text | Role::List | Role::Help | Role::About if named => Separators::Each,
            Role::Text | Role::List | Role::Help | Role::About => Separators::Off,
        }
    }

    /// Whether each input has the screen, unless join_files: the text's
    /// alone. A list runs its inputs' lines together, and a built-in
    /// config is under the line that selects it.
    #[inline]
    pub(super) fn separates(self) -> bool {
        self == Role::Text
    }

    /// Whether pin_lines and pin_columns pin: the text's alone.
    #[inline]
    pub(super) fn pins(self) -> bool {
        match self {
            Role::Text => true,
            Role::List
            | Role::ConfigIndex
            | Role::ConfigFile
            | Role::Index
            | Role::Warnings
            | Role::Help
            | Role::About => false,
        }
    }
}

/// A view's role, with state that goes when the view does.
pub(super) enum Aside {
    Text,
    List,
    ConfigIndex,
    ConfigFile(ConfigFile),
    Index(Box<FileIndex>),
    Warnings,
    Help,
    About(Shine),
}

impl Aside {
    #[inline]
    pub(super) fn role(&self) -> Role {
        match self {
            Aside::Text => Role::Text,
            Aside::List => Role::List,
            Aside::ConfigIndex => Role::ConfigIndex,
            Aside::ConfigFile(_) => Role::ConfigFile,
            Aside::Index(_) => Role::Index,
            Aside::Warnings => Role::Warnings,
            Aside::Help => Role::Help,
            Aside::About(_) => Role::About,
        }
    }
}

pub(super) struct Views {
    /// The view shown.
    pub(super) shown: TextView,
    aside: Aside,
    /// The views the shown one is over, lowest first: the text, then
    /// the rest in the order they were raised.
    under: Vec<(Aside, TextView)>,
}

impl Views {
    pub(super) fn new(text: TextView) -> Views {
        Views {
            shown: text,
            aside: Aside::Text,
            under: Vec::with_capacity(2),
        }
    }

    /// The shown view's role.
    #[inline]
    pub(super) fn role(&self) -> Role {
        self.aside.role()
    }

    /// The built-in config shown, if one is.
    pub(super) fn config_file(&self) -> Option<&ConfigFile> {
        match &self.aside {
            Aside::ConfigFile(c) => Some(c),
            _ => None,
        }
    }

    /// The index, shown or under the shown view, if held.
    pub(super) fn index(&self) -> Option<&FileIndex> {
        let under = self.under.iter().map(|(a, _)| a);
        [&self.aside]
            .into_iter()
            .chain(under)
            .find_map(|a| match a {
                Aside::Index(f) => Some(&**f),
                _ => None,
            })
    }

    pub(super) fn index_mut(&mut self) -> Option<&mut FileIndex> {
        let under = self.under.iter_mut().map(|(a, _)| a);
        let mut all = [&mut self.aside].into_iter().chain(under);
        all.find_map(|a| match a {
            Aside::Index(f) => Some(&mut **f),
            _ => None,
        })
    }

    /// The about page's shine, if it is shown.
    pub(super) fn shine(&self) -> Option<&Shine> {
        match &self.aside {
            Aside::About(s) => Some(s),
            _ => None,
        }
    }

    pub(super) fn shine_mut(&mut self) -> Option<&mut Shine> {
        match &mut self.aside {
            Aside::About(s) => Some(s),
            _ => None,
        }
    }

    /// Where a key pressed over the shown view is looked up; about is
    /// a page as help is.
    pub(super) fn key_scope(&self) -> Scope {
        Scope::View(Some(match self.role() {
            Role::Text | Role::ConfigIndex | Role::ConfigFile | Role::Warnings => View::Text,
            Role::Index => View::Index,
            Role::List => View::Filter,
            Role::Help | Role::About => View::Help,
        }))
    }

    /// Whether a view of `role` is shown or under the shown one.
    #[inline]
    pub(super) fn holds(&self, role: Role) -> bool {
        self.role() == role || self.under.iter().any(|(a, _)| a.role() == role)
    }

    /// The buffer the shown rows are numbered from: the text's under the
    /// list, which lists the text's lines, else the shown view's.
    pub(super) fn numbered(&self) -> &Buffer {
        match self.role() {
            Role::List => self.text().buf(),
            _ => self.shown.buf(),
        }
    }

    /// Every line of the shown view when its inputs count as one text:
    /// a built-in config's line and the config, the index or the
    /// warnings.
    pub(super) fn one_text(&self) -> Option<Range<usize>> {
        match self.role() {
            Role::ConfigIndex | Role::ConfigFile | Role::Index | Role::Warnings => {
                Some(0..self.shown.buf().len())
            }
            Role::Text | Role::List | Role::Help | Role::About => None,
        }
    }

    /// Which input line `line` of `numbered` is in, and that input's
    /// lines, as the line numbers, the status line and :N count them.
    pub(super) fn counted(&self, line: usize) -> (usize, Range<usize>) {
        match self.one_text() {
            Some(lines) => (0, lines),
            None => self.numbered().part(line),
        }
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
        if self.role() == role {
            (&self.under[0].1, &mut self.shown)
        } else {
            let (text, rest) = self.under.split_at_mut(1);
            let (_, v) = rest.iter_mut().find(|(a, _)| a.role() == role).unwrap();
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
    pub(super) fn rematch_under(&mut self, mode: Mode, step: &Step) {
        for (_, v) in &mut self.under {
            v.rematch(mode, step);
        }
    }

    /// Shows `view` over the shown one. A view of the same role already
    /// held goes, with those over it, so the stack cannot grow.
    pub(super) fn raise(&mut self, aside: Aside, view: TextView) {
        let role = aside.role();
        debug_assert_ne!(role, Role::Text);
        if self.holds(role) {
            self.lower_to(role);
            self.lower(role);
        }
        let v = mem::replace(&mut self.shown, view);
        let a = mem::replace(&mut self.aside, aside);
        self.under.push((a, v));
    }

    /// Takes the shown view off, which must be of `role`, and shows the
    /// one it was over.
    pub(super) fn lower(&mut self, role: Role) -> TextView {
        debug_assert_eq!(self.role(), role);
        let (a, v) = self.under.pop().expect("a view is over the text");
        self.aside = a;
        mem::replace(&mut self.shown, v)
    }

    /// The view of `role`, shown or set aside; `None` when not held.
    pub(super) fn held_mut(&mut self, role: Role) -> Option<&mut TextView> {
        if self.role() == role {
            return Some(&mut self.shown);
        }
        self.under
            .iter_mut()
            .find(|(a, _)| a.role() == role)
            .map(|(_, v)| v)
    }

    /// Takes the view of `role` out from under the shown one, if held
    /// there, leaving the views over it.
    pub(super) fn take_under(&mut self, role: Role) -> Option<TextView> {
        debug_assert_ne!(role, Role::Text);
        let i = self.under.iter().position(|(a, _)| a.role() == role)?;
        Some(self.under.remove(i).1)
    }

    /// Lowers the views over the one of `role`, if held, to show it.
    pub(super) fn lower_to(&mut self, role: Role) -> bool {
        if !self.holds(role) {
            return false;
        }
        while self.role() != role {
            self.lower(self.role());
        }
        true
    }
}
