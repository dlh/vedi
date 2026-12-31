//! The index: a row for each input, and under it one for each
//! window title it sets, to go to. A text view, so moving, searching and
//! copying work there.

use std::mem;

use crate::app::text_view::{Motion, Start, TextView};
use crate::app::views::{Aside, Role};
use crate::app::{App, Flow, STDIN};
use crate::input::action::Action;
use crate::text::buffer::{Buffer, Pos, Progress, Storage};
use crate::text::index::Indexer;
use crate::view::screen::Terminal;

/// What the index was made from, and where its rows go.
pub(super) struct FileIndex {
    rows: Vec<Row>,
    /// How many inputs had lines.
    inputs: usize,
    /// Whether the text had been read to its end.
    whole: bool,
}

struct Row {
    /// The input's place among them all.
    input: usize,
    text: String,
    /// The text's line it goes to, no less than the row's before.
    line: usize,
}

impl Row {
    /// Whether both name one file, or one title in one file.
    fn same(&self, other: &Row) -> bool {
        self.input == other.input && self.text == other.text
    }
}

impl FileIndex {
    /// The row for the text's line `at`: the title in effect there, or
    /// else its file.
    fn row_at(&self, at: usize, titled: bool) -> usize {
        let i = (self.rows.partition_point(|r| r.line <= at)).saturating_sub(1);
        if titled {
            return i;
        }
        (self.rows.get(i)).map_or(0, |r| self.file_row(r.input).unwrap_or(i))
    }

    /// The row of an input's name, ahead of its titles.
    fn file_row(&self, input: usize) -> Option<usize> {
        self.rows.iter().position(|r| r.input == input)
    }

    /// Where row `i` of `was` is now. A title its file sets more than
    /// once is told by its place among them; one gone gives its file.
    fn find(&self, was: &FileIndex, i: usize) -> Option<usize> {
        let row = was.rows.get(i)?;
        let nth = was.rows[..i].iter().filter(|r| r.same(row)).count();
        (self.rows.iter().enumerate())
            .filter(|(_, r)| r.same(row))
            .map(|(i, _)| i)
            .nth(nth)
            .or_else(|| self.file_row(row.input))
    }
}

impl<T: Terminal> App<T> {
    /// Lists the inputs and titles read so far, the pointer on the
    /// cursor's.
    pub(super) fn show_index(&mut self) -> Flow {
        if self.views.role() == Role::Index {
            return Flow::Continue;
        }
        let list = self.make_index();
        if list.rows.len() < 2 {
            return Flow::Fail("no other file or title".to_string());
        }
        let at = match self.views.role() {
            Role::List => self.listed_pos(),
            _ => None,
        };
        let at = at.unwrap_or_else(|| self.views.text().cursor()).line;
        let title = self.views.text().buf().line(at).title.clone();
        let line = list.row_at(at, title.is_some_and(|t| !t.is_empty()));
        let view = TextView::new(rows_buffer(&list.rows), Start::default(), self.geometry());
        self.raise_aside(Aside::Index(list), view);
        let to = Motion::To(Pos { line, col: 0 });
        self.views.shown.go(to, false);
        Flow::Continue
    }

    /// Goes to the pointed file or title in the text, as next_section does; a
    /// filter's list is set aside for & to bring back.
    pub(super) fn open_index_row(&mut self) -> Flow {
        let row = self.views.shown.cursor().line;
        let to = self
            .views
            .index()
            .and_then(|f| f.rows.get(row).map(|r| r.line));
        let Some(line) = to else {
            return Flow::Continue;
        };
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
    /// row for prev_section and next_section, past the titles for
    /// prev_file and next_file.
    pub(super) fn step_index(&mut self, action: Action, extend: bool) {
        let Some(f) = self.views.index() else {
            return;
        };
        let at = self.views.shown.cursor().line;
        let file = |&i: &usize| i == 0 || f.rows[i - 1].input != f.rows[i].input;
        let to = match action {
            Action::PrevFile => (0..at).rfind(file),
            Action::NextFile => (at + 1..f.rows.len()).find(file),
            Action::PrevSection => at.checked_sub(1),
            _ => Some(at + 1).filter(|&i| i < f.rows.len()),
        };
        if let Some(line) = to {
            let to = Motion::To(Pos { line, col: 0 });
            self.views.shown.go(to, extend);
        }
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
        }
    }

    /// Lists the files again, if the list is held, as after a reload.
    /// The pointer stays on its file or title, wherever it is listed, or
    /// goes to the file of a title that is gone.
    pub(super) fn relist_index(&mut self) {
        if self.views.index().is_none() {
            return;
        }
        let list = self.make_index();
        let buf = rows_buffer(&list.rows);
        let Some(was) = self.views.index_mut().map(|f| mem::replace(f, list)) else {
            return;
        };
        let at = self.views.held_mut(Role::Index).map(|v| v.cursor());
        let at = at.zip(self.views.index()).and_then(|(p, f)| {
            let line = f.find(&was, p.line)?;
            Some(Pos { line, ..p })
        });
        if let Some(v) = self.views.held_mut(Role::Index) {
            v.change_text(|b| *b = buf, &self.step);
            if let Some(p) = at {
                v.set_cursor(p);
            }
            if v.counts() {
                v.recount(&self.step);
            }
        }
    }

    fn make_index(&self) -> FileIndex {
        let text = self.views.text().buf();
        let mut titles = text.titles().iter().copied().peekable();
        let mut list = FileIndex {
            rows: Vec::new(),
            inputs: 0,
            whole: text.finished().is_some(),
        };
        for (part, start, end) in inputs(text) {
            let name = self.names.get(part).map_or(STDIN, String::as_str);
            list.rows.push(Row {
                input: part,
                text: name.to_string(),
                line: start,
            });
            list.inputs += 1;
            while let Some(line) = titles.next_if(|&l| l < end) {
                let title = text.line(line).title.clone().unwrap_or_default();
                // An empty one ends the title before it.
                if !title.is_empty() {
                    list.rows.push(Row {
                        input: part,
                        text: format!("  {title}"),
                        line,
                    });
                }
            }
        }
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

/// `rows` as a buffer, a line each, their control characters shown: a
/// file's name may hold any.
fn rows_buffer(rows: &[Row]) -> Buffer {
    let mut ix = Indexer::new();
    let mut buf = Buffer::new(Storage::Pieces(Vec::new()), true);
    let rows: Vec<String> = (rows.iter())
        .map(|row| row.text.replace('\n', "^J").replace('\r', "^M"))
        .collect();
    // No newline ends the last: the pointer would go to a row after it.
    let text = rows.join("\n");
    buf.apply(Progress::Data {
        chunk: Some(text.as_bytes().into()),
        indexed: ix.feed(text.as_bytes()),
    });
    buf.apply(Progress::Data {
        chunk: None,
        indexed: ix.finish(),
    });
    buf.apply(Progress::Done {
        err: None,
        trailing_newline: false,
    });
    buf
}
