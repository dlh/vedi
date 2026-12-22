//! A line being typed on the status row, with the history of the lines
//! entered at it before, and what its keys do.

use crate::app::complete::Completion;
use crate::app::text_view::{Motion, is_word};
use crate::app::{App, Flow, Focus, Kind};
use crate::input::action::{Action, AtPrompt, Command};
use crate::input::key::{Key, KeyCode, Mods};
use crate::input::keymap::Reserved;
use crate::input::setting::Settings;
use crate::text::search::Query;
use crate::view::layout::{self, Layout};
use crate::view::screen::Terminal;

#[derive(Default)]
pub(super) struct Prompt {
    /// The character before the line: /, ? or :.
    prefix: char,
    text: Vec<char>,
    /// Where the next character goes: an index into `text`, at the
    /// start of a glyph.
    cursor: usize,
    /// Lines entered, oldest first, each negated or not; at : none is.
    history: Vec<Query>,
    /// The entry `text` shows; `history.len()` is the draft.
    pos: usize,
    /// Lines entered this run, repeats too: the saved history's newest
    /// may have changed by the time they are saved.
    submitted: Vec<Query>,
    /// What was typed before Up recalled an entry.
    draft: Query,
    /// Tab completion, at a prompt opened with it.
    completion: Option<Completion>,
    /// The / ? or & prompt lists or goes to lines without a match.
    negate: bool,
}

/// What a key did at a prompt.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Edit {
    Editing,
    /// Enter: the line, which the prompt remembered.
    Submit(String),
    Cancel,
    /// A key the prompt has no use for.
    Unused,
}

impl Prompt {
    /// A prompt that recalls `history`, a saved one.
    pub fn with_history(history: Vec<Query>) -> Prompt {
        Prompt {
            history,
            ..Prompt::default()
        }
    }

    /// The lines entered before, newest first, as the row would show
    /// each: after the prefix, a negated one marked as the row marks
    /// it.
    pub fn recalled(&self) -> impl Iterator<Item = String> + '_ {
        self.history.iter().rev().map(|q| {
            let not = if q.negate { "  not" } else { "" };
            format!("{}{}{not}", self.prefix, q.pattern)
        })
    }

    /// Shows the line entered `back` before the newest, wherever the
    /// history keys had got to, what was typed kept as they keep it.
    /// False with no such line.
    pub fn recall_back(&mut self, back: usize) -> bool {
        let Some(at) = self.history.len().checked_sub(back + 1) else {
            return false;
        };
        if self.pos == self.history.len() {
            self.draft = self.query();
        }
        self.pos = at;
        self.recall(&self.history[at].clone());
        if let Some(c) = &mut self.completion {
            c.clear();
        }
        true
    }

    /// The lines entered this run.
    pub fn added(&self) -> &[Query] {
        &self.submitted
    }

    /// Empties the prompt, `prefix` before it.
    pub fn open(&mut self, prefix: char) {
        self.completion = None;
        self.start(prefix);
    }

    /// `open`, with Tab completing.
    pub fn open_completing(&mut self, prefix: char, completion: Completion) {
        self.completion = Some(completion);
        self.start(prefix);
    }

    fn start(&mut self, prefix: char) {
        self.open_with(prefix, &Query::default());
    }

    /// `open`, with `query` on the line, the cursor at its end.
    pub fn open_with(&mut self, prefix: char, query: &Query) {
        self.prefix = prefix;
        self.recall(query);
        self.pos = self.history.len();
    }

    /// The row: the prefix and the line.
    pub fn line(&self) -> String {
        std::iter::once(self.prefix)
            .chain(self.text.iter().copied())
            .collect()
    }

    /// The cursor's place in `line`, in characters.
    pub fn cursor(&self) -> usize {
        self.cursor + 1
    }

    /// The matches the last Tab found, while the line is as it left it,
    /// and which of them it filled in.
    pub fn listing(&self) -> Option<(&[String], Option<usize>)> {
        self.completion
            .as_ref()
            .and_then(|c| c.listing(&self.text()))
    }

    /// The line without its prefix.
    pub fn text(&self) -> String {
        self.text.iter().collect()
    }

    /// The line, negated or not.
    pub fn query(&self) -> Query {
        Query {
            pattern: self.text(),
            negate: self.negate,
        }
    }

    pub fn negated(&self) -> bool {
        self.negate
    }

    pub fn toggle_negate(&mut self) {
        self.negate = !self.negate;
    }

    /// Replaces the line, the cursor at its end.
    fn set(&mut self, text: &str) {
        self.text = text.chars().collect();
        self.cursor = self.text.len();
    }

    /// Handles a key the map does not bind here, a `Reserved` one as it
    /// says: the line submitted is remembered unless empty, and at a
    /// prompt that completes, Enter on a listed command fills in the
    /// space after it instead. Any other key types, or is unused.
    /// `typed` is the text a key came with: it is typed in the key's
    /// place.
    pub fn key(&mut self, key: Key, typed: Option<&str>) -> Edit {
        let key = key.normalized();
        let reserved = Reserved::of(key);
        let text = self.text();
        if let Some(c) = &mut self.completion {
            let fill = match reserved {
                Some(Reserved::Complete) => c.tab(&text, key.mods.contains(Mods::SHIFT)),
                Some(Reserved::Submit) => c.enter(&text),
                _ => {
                    c.clear();
                    None
                }
            };
            if let Some(t) = &fill {
                self.set(t);
            }
            // Tab with nothing to fill in leaves the line as it is.
            if fill.is_some() || reserved == Some(Reserved::Complete) {
                return Edit::Editing;
            }
        }
        match reserved {
            Some(Reserved::Cancel) => return Edit::Cancel,
            Some(Reserved::Complete) => return Edit::Unused,
            Some(Reserved::Submit) => {
                let line = match &self.completion {
                    Some(c) => c.submitted(&text),
                    None => text,
                };
                if !line.is_empty() {
                    self.remember(Query {
                        pattern: line.clone(),
                        negate: self.negate,
                    });
                }
                return Edit::Submit(line);
            }
            None => {}
        }
        match (typed, key.code) {
            (Some(typed), _) => self.paste(typed),
            (None, KeyCode::Char(c))
                if [Mods::CTRL, Mods::ALT, Mods::CMD]
                    .iter()
                    .all(|&m| !key.mods.contains(m)) =>
            {
                self.text.insert(self.cursor, c);
                self.cursor += 1;
            }
            _ => return Edit::Unused,
        }
        Edit::Editing
    }

    /// Runs `a` on the line, if it is a line's action: the history
    /// actions walk it, the one after the newest entry restoring what
    /// was typed before; the motions move the cursor, by the glyph, a
    /// character and the marks on it; the deletes delete from it.
    /// False for any other action.
    pub fn act(&mut self, a: Action) -> bool {
        let done = self.edit(a);
        if done && let Some(c) = &mut self.completion {
            c.clear();
        }
        done
    }

    fn edit(&mut self, a: Action) -> bool {
        match a {
            Action::HistoryPrev => {
                if self.pos == 0 {
                    return true;
                }
                if self.pos == self.history.len() {
                    self.draft = self.query();
                }
                self.pos -= 1;
                self.recall(&self.history[self.pos].clone());
            }
            Action::HistoryNext => {
                if self.pos == self.history.len() {
                    return true;
                }
                self.pos += 1;
                let q = match self.history.get(self.pos) {
                    Some(q) => q.clone(),
                    None => std::mem::take(&mut self.draft),
                };
                self.recall(&q);
            }
            Action::Left => self.cursor = self.glyph_before(self.cursor),
            Action::Right => self.cursor = self.glyph_after(self.cursor),
            Action::Home => self.cursor = 0,
            Action::End => self.cursor = self.text.len(),
            Action::WordLeft => self.word_left(),
            Action::WordRight => self.word_right(),
            Action::DeleteLeft => {
                let start = self.glyph_before(self.cursor);
                self.text.drain(start..self.cursor);
                self.cursor = start;
            }
            Action::DeleteRight => {
                let end = self.glyph_after(self.cursor);
                self.text.drain(self.cursor..end);
            }
            Action::DeleteWordLeft => self.delete_word(),
            Action::DeleteHome => self.delete_to_start(),
            Action::DeleteEnd => self.text.truncate(self.cursor),
            _ => return false,
        }
        true
    }

    /// The line's cells, which say where each glyph starts as the row
    /// draws them: a character that takes a cell, with the zero-width
    /// marks after it.
    fn cells(&self) -> Vec<usize> {
        Layout::default().cells(&self.text)
    }

    /// The start of the glyph before `i`, or `i` at the start.
    fn glyph_before(&self, i: usize) -> usize {
        let xs = self.cells();
        let mut k = i.saturating_sub(1);
        while k > 0 && !layout::glyph_start(&xs, k) {
            k -= 1;
        }
        k
    }

    /// The start of the glyph after the one at `i`, or the end.
    fn glyph_after(&self, i: usize) -> usize {
        let xs = self.cells();
        let mut k = (i + 1).min(self.text.len());
        while k < self.text.len() && !layout::glyph_start(&xs, k) {
            k += 1;
        }
        k
    }

    /// The start of the word the cursor is in or after, backed up to
    /// the start of its glyph: a mark counts as a word character, and
    /// one on a space would be left alone.
    fn word_start(&self) -> usize {
        let mut i = self.cursor;
        while i > 0 && !is_word(self.text[i - 1]) {
            i -= 1;
        }
        while i > 0 && is_word(self.text[i - 1]) {
            i -= 1;
        }
        let xs = self.cells();
        while i > 0 && !layout::glyph_start(&xs, i) {
            i -= 1;
        }
        i
    }

    fn word_left(&mut self) {
        self.cursor = self.word_start();
    }

    /// To the end of the word the cursor is in or before.
    fn word_right(&mut self) {
        let mut i = self.cursor;
        while i < self.text.len() && !is_word(self.text[i]) {
            i += 1;
        }
        while i < self.text.len() && is_word(self.text[i]) {
            i += 1;
        }
        let xs = self.cells();
        while i < self.text.len() && !layout::glyph_start(&xs, i) {
            i += 1;
        }
        self.cursor = i;
    }

    fn delete_word(&mut self) {
        let start = self.word_start();
        self.text.drain(start..self.cursor);
        self.cursor = start;
    }

    fn delete_to_start(&mut self) {
        self.text.drain(..self.cursor);
        self.cursor = 0;
    }

    /// Takes `settings`, changed by a prompt key, for completion.
    pub fn set_settings(&mut self, settings: &Settings) {
        if let Some(c) = &mut self.completion {
            c.set_settings(settings);
        }
    }

    /// Types `text` as one line at the cursor: a control, a newline
    /// above all, is dropped rather than pressed, so a paste cannot
    /// submit. The listing goes, as with any key but Tab.
    pub fn paste(&mut self, text: &str) {
        if let Some(c) = &mut self.completion {
            c.clear();
        }
        let typed: Vec<char> = text.chars().filter(|c| !c.is_control()).collect();
        self.text
            .splice(self.cursor..self.cursor, typed.iter().copied());
        self.cursor += typed.len();
    }

    fn recall(&mut self, q: &Query) {
        self.set(&q.pattern);
        self.negate = q.negate;
    }

    /// Adds `entry` to the history unless it repeats the newest.
    fn remember(&mut self, entry: Query) {
        self.submitted.push(entry.clone());
        if self.history.last() != Some(&entry) {
            self.history.push(entry);
        }
    }
}

impl<T: Terminal> App<T> {
    /// `kind`'s prompt, open or not.
    pub(super) fn line(&self, kind: Kind) -> &Prompt {
        match kind {
            Kind::Search { .. } => &self.search,
            Kind::Command => &self.command,
            Kind::Filter => &self.query,
        }
    }

    pub(super) fn line_mut(&mut self, kind: Kind) -> &mut Prompt {
        match kind {
            Kind::Search { .. } => &mut self.search,
            Kind::Command => &mut self.command,
            Kind::Filter => &mut self.query,
        }
    }

    /// The prompt open, if one is.
    pub(super) fn prompt(&self) -> Option<&Prompt> {
        match self.focus {
            Focus::Viewing => None,
            Focus::Prompting(kind) => Some(self.line(kind)),
        }
    }

    /// Scrolls the shown view with `f`, noting a scroll for the open
    /// prompt: Esc at / or ? goes back to the view scrolled to, and at
    /// & shows the text from the list's top line. A scroll that moved
    /// nothing is not noted, so Esc still undoes the search.
    pub(super) fn scroll_view(&mut self, f: impl FnOnce(&mut Self)) {
        let v = &mut self.views.shown;
        let was = (v.top(), v.xoff());
        f(self);
        let v = &mut self.views.shown;
        match self.focus {
            Focus::Prompting(Kind::Search { .. }) => {
                if (v.top(), v.xoff()) != was
                    && let Some(o) = &mut self.origin
                {
                    v.keep_scroll(o);
                }
            }
            // Esc keeps the list's top line, not its column.
            Focus::Prompting(Kind::Filter) => {
                if v.top() != was.0
                    && let Some(f) = &mut self.filter
                {
                    f.scrolled = true;
                }
            }
            Focus::Viewing | Focus::Prompting(Kind::Command) => {}
        }
    }

    /// A key the map binds at the open prompt: a cycle, an edit of the
    /// line, or a motion of what is under the prompt, the & pointer or
    /// the text.
    pub(super) fn prompt_command(&mut self, kind: Kind, c: Command) -> Flow {
        let Some((effect, _)) = c.action.at_prompt() else {
            return Flow::Continue;
        };
        match effect {
            AtPrompt::Cycle => {
                let flow = self.view_key(c);
                self.command.set_settings(&self.settings);
                return flow;
            }
            AtPrompt::Negate => self.toggle_negate(kind),
            AtPrompt::Exit => return Flow::Quit,
            AtPrompt::Line => {
                if self.line_mut(kind).act(c.action) {
                    self.prompt_edited(kind);
                }
            }
            AtPrompt::Under => {
                let m = match c.action {
                    Action::Up => Motion::Up,
                    Action::Down => Motion::Down,
                    Action::PageUp => Motion::PageUp,
                    Action::PageDown => Motion::PageDown,
                    Action::HalfPageUp => Motion::HalfPageUp,
                    Action::HalfPageDown => Motion::HalfPageDown,
                    _ => return Flow::Continue,
                };
                match kind {
                    Kind::Filter => self.move_pointer(m),
                    _ => self.scroll_view(|a| {
                        let v = &mut a.views.shown;
                        match m {
                            Motion::Up => v.scroll(-1),
                            Motion::Down => v.scroll(1),
                            _ => _ = v.scroll_page(m),
                        }
                    }),
                }
            }
        }
        Flow::Continue
    }

    /// Puts the line entered `back` before the newest on the open
    /// prompt's line.
    pub(super) fn recall_line(&mut self, kind: Kind, back: usize) {
        if self.line_mut(kind).recall_back(back) {
            self.prompt_edited(kind);
        }
    }

    /// Follows the line as it changed: the / prompt's is searched for,
    /// the & prompt's listed.
    pub(super) fn prompt_edited(&mut self, kind: Kind) {
        match kind {
            Kind::Search { back } => self.search_typed(back),
            Kind::Filter => self.query_changed(),
            Kind::Command => {}
        }
    }

    /// Gives a key the map does not bind to the open prompt. A line
    /// submitted runs once the prompt has closed, so the status line's
    /// row is the text's again by then. The & prompt's Enter and Esc
    /// are its own.
    pub(super) fn prompt_key(&mut self, kind: Kind, key: Key, text: Option<&str>) -> Flow {
        if kind == Kind::Filter {
            return self.filter_key(key, text);
        }
        match self.line_mut(kind).key(key, text) {
            Edit::Editing => {
                self.prompt_edited(kind);
                Flow::Continue
            }
            Edit::Unused => Flow::Continue,
            Edit::Cancel => {
                self.focus(Focus::Viewing);
                if let Kind::Search { .. } = kind {
                    self.search_cancel();
                }
                Flow::Continue
            }
            Edit::Submit(line) => {
                self.focus(Focus::Viewing);
                match kind {
                    Kind::Search { back } => self.search_submit(&line, back),
                    Kind::Command => self.enter_command(line),
                    Kind::Filter => unreachable!("handled above"),
                }
            }
        }
    }
}
