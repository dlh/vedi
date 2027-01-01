//! The index: a row for each input, and under it one for each
//! window title it sets, to go to. With index_tree, files that follow
//! one another in a directory are under a row for it, named from
//! there, and folding the directory hides them. A text view, so moving,
//! searching and copying work there. & narrows the rows to those a
//! query matches: the filter's prompt, and none of its list, which
//! lists the text's lines.
//!
//! - `rows` holds the rows, which of them are shown and which
//!   directories are folded.
//! - `toggles` is the buttons on the status row.
//!
//! Here is the view: opening it, moving its pointer, and listing the
//! rows again when the text, a setting, the query or a fold changes.

mod rows;
mod toggles;

use std::collections::HashMap;
use std::mem;

use crate::app::copy::By;
use crate::app::prompt::Edit;
use crate::app::text_view::{Motion, Start, TextView};
use crate::app::views::{Aside, Role};
use crate::app::{App, Flow, Focus, Kind, STDIN};
use crate::input::action::Action;
use crate::input::key::Key;
use crate::input::setting::IndexResults;
use crate::text::buffer::{Buffer, Pos};
use crate::text::search::{Matcher, Mode};
use crate::view::charset::Charset;
use crate::view::screen::Terminal;

pub(super) use rows::FileIndex;
use rows::{Place, Row, RowKind, nest, rows_buffer};
pub(super) use toggles::toggle_cells;

/// Where the pointer goes when the rows are listed again.
enum Pointer {
    /// To a row of other rows than before: the view shows them from the
    /// first, then as far as shows the pointer, the old scroll meaning
    /// nothing.
    Among(usize),
    /// To where its row now is: the view scrolls only as far as shows
    /// it.
    Kept(Pos),
    /// `Kept`, with the selection: the rows before are as they were,
    /// so it selects what it did.
    Selecting(Pos),
}

impl<T: Terminal> App<T> {
    /// Lists the inputs and titles read so far, the pointer on the
    /// cursor's.
    pub(super) fn show_index(&mut self) -> Flow {
        if self.views.role() == Role::Index {
            return Flow::Continue;
        }
        let mut list = self.make_index();
        if list.rows.len() < 2 {
            let other = match self.settings.index_titles {
                true => "no other file or title",
                false => "no other file",
            };
            return Flow::Fail(other.to_string());
        }
        let at = match self.views.role() {
            Role::List => self.listed_pos(),
            _ => None,
        };
        let at = at.unwrap_or_else(|| self.views.text().cursor()).line;
        let title = self.views.text().buf().line(at).title.clone();
        let titled = self.settings.index_titles && title.is_some_and(|t| !t.is_empty());
        list.narrow(Matcher::default());
        let line = list.row_at(at, titled);
        let view = TextView::new(
            rows_buffer(list.lines()),
            Start::default(),
            self.geometry_for(Role::Index),
        );
        self.raise_aside(Aside::Index(Box::new(list)), view);
        // In the middle, with rows to read either side: the view is
        // new, with no scroll of its own to keep.
        let v = &mut self.views.shown;
        v.set_cursor(Pos { line, col: 0 });
        v.center_cursor_row();
        Flow::Continue
    }

    /// Opens the index --index asked for, once it has two rows: until
    /// then the text shows, and read whole with fewer, it says so. A
    /// page shown first is left first. The rows are listed only when
    /// an input or a title is new: listing them reads each title.
    /// Gives `flow` back, unless it has a failure of its own to say.
    pub(in crate::app) fn start_index(&mut self, flow: Flow) -> Flow {
        let Some(tried) = self.index_at_start else {
            return flow;
        };
        let text = self.views.text().buf();
        let whole = text.finished().is_some();
        let titles = match self.settings.index_titles {
            true => text.titles().len(),
            false => 0,
        };
        let rows = inputs(text).count() + titles;
        if self.views.role().is_page() || !whole && rows == tried {
            return flow;
        }
        let opened = self.show_index();
        let waits = opened != Flow::Continue && !whole;
        self.index_at_start = waits.then_some(rows);
        match opened {
            Flow::Continue => flow,
            _ if waits => flow,
            failed => failed,
        }
    }

    /// Goes to the pointed file or title in the text, as next_section
    /// does; a filter's list is set aside for & to bring back. A
    /// directory has no line of its own to go to: it folds.
    pub(super) fn open_index_row(&mut self) -> Flow {
        let row = self.views.shown.cursor().line;
        let dir = |f: &FileIndex| f.row(row).is_some_and(|r| r.kind == RowKind::Dir);
        if self.views.index().is_some_and(dir) {
            return self.fold_index();
        }
        let to = self.views.index().and_then(|f| f.row(row).map(|r| r.line));
        let Some(line) = to else {
            return Flow::Continue;
        };
        self.saw(super::tutorial::Seen::Opened(line));
        self.end_drag();
        self.close_views();
        if self.views.role() == Role::List {
            self.park_list();
        }
        let v = &mut self.views.shown;
        v.end_startup();
        v.go(Motion::Input(line), false);
        Flow::Continue
    }

    /// Moves the pointer as `action` moves the cursor in the text: by
    /// row for prev_section and next_section, past the titles and
    /// directories for prev_file and next_file, and to a directory's
    /// row for paragraph_up and paragraph_down, or with none left that
    /// way, to the rows' start or end, as to the text's.
    pub(super) fn step_index(&mut self, action: Action, extend: bool) {
        let Some(f) = self.views.index() else {
            return;
        };
        let at = self.views.shown.cursor().line;
        let is = |kind| move |&i: &usize| f.row(i).is_some_and(|r| r.kind == kind);
        let rows = f.shown.len();
        let to = match action {
            Action::PrevFile => (0..at).rfind(is(RowKind::File)),
            Action::NextFile => (at + 1..rows).find(is(RowKind::File)),
            Action::ParagraphUp => Some((0..at).rfind(is(RowKind::Dir)).unwrap_or(0)),
            // None goes to the end, which a selection then takes the
            // last row to.
            Action::ParagraphDown => (at + 1..rows).find(is(RowKind::Dir)),
            Action::PrevSection => at.checked_sub(1),
            _ => Some(at + 1).filter(|&i| i < rows),
        };
        let to = match to {
            Some(line) => Motion::To(Pos { line, col: 0 }),
            None if action == Action::ParagraphDown => Motion::Last,
            None => return,
        };
        self.views.shown.go(to, extend);
    }

    /// Lists the files again, if the list is held, once another has
    /// lines or the last is read. A title waits for one of these:
    /// listing them all again for each would read the text as often.
    pub(super) fn extend_index(&mut self) {
        let Some(f) = self.views.index() else {
            return;
        };
        let text = self.views.text().buf();
        let whole = text.finished().is_some();
        if f.whole != whole || f.inputs != inputs(text).count() {
            self.relist_index();
            return;
        }
        // Lines added to the last file make no row: its numbers and
        // index_results read them where they are.
        let len = text.len();
        if self.views.index_mut().is_some_and(|f| f.grow(len)) {
            self.follow_matches();
        }
    }

    /// Lists the files again, if the list is held, as after a reload or
    /// a setting that says what is listed. The pointer stays on its
    /// file, title or directory, wherever that is listed, or goes to
    /// the file of one that is gone; with no row before, to the first
    /// the & query matches. Its column is kept in a row that reads as
    /// it did. The folds are kept, and the selection while the rows it
    /// was made in only have others after them: its other end is a
    /// place in the rows, not a file.
    pub(super) fn relist_index(&mut self) {
        let Some(was) = self.views.index() else {
            return;
        };
        let mut list = self.make_index();
        list.folded = was.folded.clone();
        let first = list.narrow(was.matcher.clone());
        let Some(was) = self.views.index_mut().map(|f| mem::replace(f, list)) else {
            return;
        };
        let at = self.views.held_mut(Role::Index).map(|v| v.cursor());
        let to = at.zip(self.views.index()).map(|(p, f)| {
            let Some(line) = f.find(&was, p.line) else {
                return Pos {
                    line: first,
                    col: 0,
                };
            };
            let same = was.lines().nth(p.line) == f.lines().nth(line);
            let col = if same { p.col } else { 0 };
            Pos { line, col }
        });
        let selecting = (self.views.held_mut(Role::Index)).is_some_and(|v| v.has_selection());
        let grew = selecting
            && self.views.index().is_some_and(|f| {
                let mut now = f.lines();
                was.lines().all(|w| now.next() == Some(w))
            });
        match to {
            Some(to) if grew => self.list_index(Pointer::Selecting(to)),
            Some(to) => self.list_index(Pointer::Kept(to)),
            None => {}
        }
    }

    /// Puts the index's rows, as it now shows them, in its view, shown
    /// or held, with the pointer at `to`.
    fn list_index(&mut self, to: Pointer) {
        let Some(buf) = self.views.index().map(|f| rows_buffer(f.lines())) else {
            return;
        };
        let Some(v) = self.views.held_mut(Role::Index) else {
            return;
        };
        v.change_text(|b| *b = buf, &self.step);
        match to {
            Pointer::Among(line) => {
                for line in [0, line] {
                    v.go(Motion::To(Pos { line, col: 0 }), false);
                }
            }
            Pointer::Kept(pos) | Pointer::Selecting(pos) => {
                if matches!(to, Pointer::Kept(_)) {
                    v.deselect();
                }
                v.set_cursor(pos);
                v.reveal_cursor();
            }
        }
        if v.counts() {
            v.recount(&self.step);
        }
    }

    /// The lines with a match of the text's search under the index's
    /// shown row `i`, a file or a directory, once the search has counted
    /// them all; `None` with no search highlighted there. With it, the
    /// cell their column ends before: two after the widest row and the
    /// widest number, which the lines' own count is no less than.
    pub(super) fn index_matches(&self, i: usize) -> Option<(usize, usize)> {
        let f = self.views.index()?;
        // Each file listed has none, and a directory's would be of
        // files that are not.
        if self.index_results() == IndexResults::NoMatches {
            return None;
        }
        let lines = self.views.text().match_lines()?;
        let span = f.span(i, self.views.text().buf().titles())?;
        let before = |end: usize| lines.partition_point(|&l| l < end);
        let end = f.width() + 2 + lines.len().to_string().len();
        Some((before(span.end) - before(span.start), end))
    }

    /// The files the index lists, as index_results has it applied: all
    /// of them with no index held, no search highlighted in the text
    /// and counted, or none of its lines matched.
    pub(in crate::app) fn index_results(&self) -> IndexResults {
        let applied = self.views.index().is_some_and(|f| !f.unmatched.is_empty());
        match applied {
            true => self.settings.index_results,
            false => IndexResults::All,
        }
    }

    /// Has the index list the files index_results says to of the text's
    /// search as it now is: its mode changed, or its count is made.
    pub(super) fn follow_matches(&mut self) {
        if self.settings.index_results != IndexResults::All {
            self.restrict_index();
        }
    }

    /// Opens the & prompt over the index, on the query that narrows it.
    pub(super) fn open_index_filter(&mut self) {
        let Some(f) = self.views.index() else {
            return;
        };
        let query = f.matcher.query().clone();
        self.end_drag();
        self.query.open_with('&', &query);
        self.focus(Focus::Prompting(Kind::Filter));
    }

    /// A key the map does not bind at the & prompt over the index.
    /// Enter closes the prompt and leaves the rows narrowed; Esc shows
    /// them all again; any other key edits the query, and the rows
    /// follow it.
    pub(super) fn index_filter_key(&mut self, key: Key, text: Option<&str>) -> Flow {
        match self.query.key(key, text) {
            Edit::Editing => self.narrow_index(),
            Edit::Unused => {}
            Edit::Submit(_) => self.focus(Focus::Viewing),
            Edit::Cancel => {
                self.show_rows(Matcher::default(), true);
                self.focus(Focus::Viewing);
            }
        }
        Flow::Continue
    }

    /// Narrows the index to the query as the prompt has it, if it
    /// changed, the pointer on the first row that matches.
    pub(super) fn narrow_index(&mut self) {
        let matcher = Matcher::new(&self.query.query(), self.settings.search_mode());
        if (self.views.index()).is_some_and(|f| !f.matcher.same(&matcher)) {
            self.show_rows(matcher, false);
        }
    }

    /// Shows the index's rows `matcher` leaves. The pointer stays on its
    /// row if `keep` and it is shown, or goes to the folded directory
    /// that hides it, else to the first that matches.
    fn show_rows(&mut self, matcher: Matcher, keep: bool) {
        let at = self.views.held_mut(Role::Index).map(|v| v.cursor().line);
        let Some((f, at)) = self.views.index_mut().zip(at) else {
            return;
        };
        let was = f.shown.get(at).copied().filter(|_| keep);
        let first = f.narrow(matcher);
        let shown = |w: usize| f.shown.iter().position(|&i| i == w);
        let kept = was.and_then(|w| shown(w).or_else(|| f.shown_over(w)));
        self.list_index(Pointer::Among(kept.unwrap_or(first)));
    }

    /// Folds the pointed directory, or the one the pointed row is
    /// under, and unfolds a folded one; the pointer goes to its row,
    /// and nothing is selected.
    /// Not while & narrows the rows, which lists its matches unfolded.
    pub(super) fn fold_index(&mut self) -> Flow {
        let at = self.views.shown.cursor().line;
        let Some(f) = self.views.index_mut() else {
            return Flow::Continue;
        };
        if f.narrowing() {
            return Flow::Fail("& lists its matches unfolded".to_string());
        }
        let dir = f.shown.get(at).and_then(|&i| f.dir_of(i));
        let Some(dir) = dir else {
            return Flow::Fail("no directory to fold".to_string());
        };
        f.fold(dir);
        f.narrow(f.matcher.clone());
        let line = f.shown.iter().position(|&i| i == dir).unwrap_or(0);
        self.list_index(Pointer::Kept(Pos { line, col: 0 }));
        Flow::Continue
    }

    /// Folds the directory whose mark a press at `pos` is on, and says
    /// whether it was on one. What kept it from folding goes on the
    /// status line, as for the key.
    pub(super) fn fold_pressed(&mut self, pos: Pos) -> bool {
        let on = (self.views.role() == Role::Index)
            .then(|| self.views.index())
            .flatten()
            .and_then(|f| f.row(pos.line))
            .is_some_and(|r| r.marked(pos.col));
        if on {
            self.views.shown.set_cursor(Pos { col: 0, ..pos });
            let flow = self.fold_index();
            self.say_by(flow, By::Mouse);
        }
        on
    }

    /// Narrows the index, if held, to its query read as `mode` says, the
    /// pointer on its row while that is shown.
    pub(super) fn rematch_index(&mut self, mode: Mode) {
        let Some(m) = self.views.index().map(|f| &f.matcher) else {
            return;
        };
        if m.mode() != mode {
            let matcher = Matcher::new(m.query(), mode);
            self.show_rows(matcher, true);
        }
    }

    /// The rows of `f` index_results leaves out, as the text's search
    /// now stands: none while its matches are being counted, until
    /// `follow_matches`, nor with no search or no match. The one place
    /// that reads the search for this, so the rows left out and what
    /// the status line says agree.
    fn restriction(&self, f: &FileIndex) -> Vec<bool> {
        let only = self.settings.index_results;
        let text = self.views.text();
        let lines = text.match_lines();
        let lines = lines.filter(|l| only != IndexResults::All && !l.is_empty());
        let titles = text.buf().titles();
        lines
            .map(|l| f.left_out(l, titles, only))
            .unwrap_or_default()
    }

    /// Leaves out of the index's rows, as they are, those `restriction`
    /// says to: the rows are the same rows, so none is made again. The
    /// pointer stays on its row, or goes to the directory over one left
    /// out, else to the first row; nothing is selected after.
    pub(in crate::app) fn restrict_index(&mut self) {
        // A count under way has no lines yet: the rows stay as they are
        // until it is made, when `follow_matches` comes back.
        if self.settings.index_results != IndexResults::All && self.views.text().counting() {
            return;
        }
        let Some(out) = self.views.index().map(|f| self.restriction(f)) else {
            return;
        };
        let at = self.views.held_mut(Role::Index).map(|v| v.cursor().line);
        let Some((f, at)) = self.views.index_mut().zip(at) else {
            return;
        };
        f.unmatched = out;
        let rows = f.shown.clone();
        let was = rows.get(at).copied();
        let first = f.narrow(f.matcher.clone());
        // A count made behind the index may change no row: the
        // selection and the pointer's column are then left be.
        if f.shown == rows {
            return;
        }
        let shown = |w: usize| f.shown.iter().position(|&i| i == w);
        let line = was.and_then(|w| shown(w).or_else(|| f.shown_over(w)));
        let line = line.unwrap_or(first);
        self.list_index(Pointer::Kept(Pos { line, col: 0 }));
    }

    /// The index's rows, with those `restriction` leaves out: none is
    /// shown until `narrow`, which the caller has the query for.
    fn make_index(&self) -> FileIndex {
        let text = self.views.text().buf();
        let mut titles = text.titles().iter().copied().peekable();
        let mut list = FileIndex {
            rows: Vec::new(),
            shown: Vec::new(),
            matcher: Matcher::default(),
            width: 0,
            unmatched: Vec::new(),
            folded: HashMap::new(),
            utf8: self.settings.charset() == Charset::Utf8,
            inputs: 0,
            whole: text.finished().is_some(),
        };
        let inputs: Vec<_> = inputs(text).collect();
        let name = |part: usize| self.names.get(part).map_or(STDIN, String::as_str);
        let mut places = Vec::new();
        if self.settings.index_tree {
            let paths: Vec<Vec<&str>> = (inputs.iter())
                .map(|&(part, ..)| name(part).split('/').collect())
                .collect();
            let paths: Vec<&[&str]> = paths.iter().map(Vec::as_slice).collect();
            nest(&paths, 0, "", &mut Vec::new(), &mut places);
        } else {
            places.extend(inputs.iter().map(|&(part, ..)| Place {
                dirs: Vec::new(),
                depth: 0,
                text: name(part).to_string(),
            }));
        }
        for ((part, start, end), place) in inputs.into_iter().zip(places) {
            let row = |kind, depth, text| Row {
                input: part,
                kind,
                depth,
                text,
                name: None,
                line: start,
                end: start,
                after: 0,
            };
            for (depth, dir, path) in place.dirs {
                list.rows.push(Row {
                    name: Some(path),
                    ..row(RowKind::Dir, depth, dir)
                });
            }
            let whole = Some(name(part)).filter(|&n| n != place.text);
            list.rows.push(Row {
                name: whole.map(String::from),
                ..row(RowKind::File, place.depth, place.text)
            });
            list.inputs += 1;
            while let Some(line) = titles.next_if(|&l| l < end) {
                let title = text.line(line).title.clone().unwrap_or_default();
                // An empty one ends the title before it.
                if self.settings.index_titles && !title.is_empty() {
                    list.rows.push(Row {
                        line,
                        ..row(RowKind::Title, place.depth + 1, title.to_string())
                    });
                }
            }
        }
        list.set_ends(text.len());
        list.unmatched = self.restriction(&list);
        list
    }
}

/// Each input with lines: its place among them all, its first line and
/// the line after its last.
fn inputs(text: &Buffer) -> impl Iterator<Item = (usize, usize, usize)> {
    let parts = match text.parts() {
        [] => &[0],
        parts => parts,
    };
    let ends = parts.iter().skip(1).copied().chain([text.len()]);
    (parts.iter().zip(ends).enumerate())
        .map(|(i, (&start, end))| (i, start, end))
        .filter(|&(_, start, end)| start < end)
}
