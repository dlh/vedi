//! The index's rows: what each names and where it goes, which are
//! shown, and which directories are folded. Nothing here draws, or
//! knows the view the rows are listed in.

use std::collections::HashMap;
use std::mem;

use crate::text::buffer::{Buffer, Progress, Storage};
use crate::text::index::Indexer;
use crate::text::search::Matcher;

/// What the index was made from, and where its rows go.
pub(in crate::app) struct FileIndex {
    /// Every row: each input's directories, its name, then its titles.
    pub(super) rows: Vec<Row>,
    /// The rows shown, as places in `rows`: all of them, or those the &
    /// query leaves, less those under a folded directory.
    pub(super) shown: Vec<usize>,
    /// What & narrows the rows to; empty, it leaves them all.
    pub(super) matcher: Matcher,
    /// The folded directories' paths, by the first input under each.
    /// Kept apart from the rows, which are made again as inputs arrive
    /// and settings change.
    pub(super) folded: HashMap<usize, Vec<String>>,
    /// The terminal reads UTF-8, so a directory's mark may be above
    /// ASCII: a row is text, and any other char in it would be spelled.
    pub(super) utf8: bool,
    /// How many inputs had lines.
    pub(super) inputs: usize,
    /// Whether the text had been read to its end.
    pub(super) whole: bool,
}

/// What a row names.
#[derive(Copy, Clone, PartialEq, Eq)]
pub(super) enum RowKind {
    /// A directory the files under it share.
    Dir,
    File,
    Title,
}

pub(super) struct Row {
    /// The input's place among them all; a directory's first.
    pub(super) input: usize,
    pub(super) kind: RowKind,
    /// How many rows it is under.
    pub(super) depth: usize,
    /// What it shows, after its indent.
    pub(super) text: String,
    /// A directory's whole path, and a file's whole name where a
    /// directory's row has the start of it.
    pub(super) name: Option<String>,
    /// The text's line it goes to, no less than the row's before; a
    /// directory's is its first file's.
    pub(super) line: usize,
}

impl Row {
    /// Whether both name one file, one title in one file, or one
    /// directory from one file on. A file or a directory is the same
    /// however much of its path its row shows.
    fn same(&self, other: &Row) -> bool {
        self.kind == other.kind
            && self.input == other.input
            && match self.kind {
                RowKind::Dir => self.name == other.name,
                RowKind::File => true,
                RowKind::Title => self.text == other.text,
            }
    }

    /// What & matches: a file's whole name, so a query may span the
    /// directories' rows.
    fn matched(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.text)
    }

    /// The row as listed: a directory after the mark that says whether
    /// it is folded, the rows under it level with its name; a title
    /// after a #, which tells it from a file under a directory. The
    /// marks are ASCII unless `utf8`.
    fn shown(&self, utf8: bool, folded: bool) -> String {
        let mark = match (self.kind, folded, utf8) {
            (RowKind::Dir, true, true) => "▶ ",
            (RowKind::Dir, false, true) => "▼ ",
            (RowKind::Dir, true, false) => "+ ",
            (RowKind::Dir, false, false) => "- ",
            (RowKind::Title, ..) => "# ",
            (RowKind::File, ..) => "",
        };
        format!("{}{mark}{}", "  ".repeat(self.depth), self.text)
    }

    /// Whether `col` is on its mark, or the blank after.
    pub(super) fn marked(&self, col: usize) -> bool {
        self.kind == RowKind::Dir && (2 * self.depth..2 * self.depth + 2).contains(&col)
    }
}

/// A directory's row before a file's: its depth, what it shows, and
/// its whole path.
pub(super) type DirRow = (usize, String, String);

/// Where a file's row goes with index_tree.
pub(super) struct Place {
    /// The directories' rows before it.
    pub(super) dirs: Vec<DirRow>,
    pub(super) depth: usize,
    /// Its name from the directory it is under.
    pub(super) text: String,
}

/// Places `paths`, each split at its slashes, from `depth` down, under
/// the directory `over`. Files that follow one another under a
/// directory get a row for as much of their path as they share; a file
/// alone in its directory keeps the path. `dirs` are the rows waiting
/// for the next file.
pub(super) fn nest(
    paths: &[&[&str]],
    depth: usize,
    over: &str,
    dirs: &mut Vec<DirRow>,
    out: &mut Vec<Place>,
) {
    let mut i = 0;
    while i < paths.len() {
        let head = paths[i][0];
        let n = (paths[i..].iter())
            .take_while(|p| p.len() > 1 && p[0] == head)
            .count();
        if n < 2 {
            out.push(Place {
                dirs: mem::take(dirs),
                depth,
                text: paths[i].join("/"),
            });
            i += 1;
            continue;
        }
        let run = &paths[i..i + n];
        let mut shared = 1;
        while (run.iter()).all(|p| p.len() > shared + 1 && p[shared] == run[0][shared]) {
            shared += 1;
        }
        let label = format!("{}/", run[0][..shared].join("/"));
        let path = format!("{over}{label}");
        let under: Vec<&[&str]> = run.iter().map(|p| &p[shared..]).collect();
        dirs.push((depth, label, path.clone()));
        nest(&under, depth + 1, &path, dirs, out);
        i += n;
    }
}

impl FileIndex {
    /// Whether a query narrows the rows: one empty or no regex leaves
    /// them all.
    pub(super) fn narrowing(&self) -> bool {
        !(self.matcher.is_empty() || self.matcher.error().is_some())
    }

    /// Whether `r` is a directory whose rows are hidden. None is while
    /// a query narrows the rows, which would hide what it finds; the
    /// folds are as they were once it no longer does.
    fn folds(&self, r: &Row) -> bool {
        let paths = || self.folded.get(&r.input);
        r.kind == RowKind::Dir
            && !self.narrowing()
            && paths().is_some_and(|ps| ps.iter().any(|p| Some(p) == r.name.as_ref()))
    }

    /// Folds the directory at `i` of the rows, or unfolds it.
    pub(super) fn fold(&mut self, i: usize) {
        let Some((input, path)) = self
            .rows
            .get(i)
            .and_then(|r| Some((r.input, r.name.clone()?)))
        else {
            return;
        };
        let paths = self.folded.entry(input).or_default();
        match paths.iter().position(|p| *p == path) {
            Some(at) => drop(paths.swap_remove(at)),
            None => paths.push(path),
        }
    }

    /// Shows the files and titles `matcher` matches, each with the rows
    /// it is under; all the rows if it is empty or no regex, but those
    /// under a folded directory. Returns the first shown row that
    /// matches.
    pub(super) fn narrow(&mut self, matcher: Matcher) -> usize {
        self.matcher = matcher;
        let all = !self.narrowing();
        let mut text: Vec<char> = Vec::new();
        let mut shown = Vec::new();
        let mut first = None;
        // The rows the one being read is under, until they are shown.
        let mut over: Vec<usize> = Vec::new();
        // The depth of the folded directory it is under.
        let mut folded: Option<usize> = None;
        for (i, r) in self.rows.iter().enumerate() {
            folded = folded.filter(|&d| d < r.depth);
            let hidden = folded.is_some();
            if !hidden && self.folds(r) {
                folded = Some(r.depth);
            }
            over.retain(|&o| self.rows[o].depth < r.depth);
            let found = all
                || r.kind != RowKind::Dir && {
                    text.clear();
                    text.extend(r.matched().chars());
                    self.matcher.find(&text, 0).is_some()
                };
            if !found {
                if r.kind != RowKind::Title && !hidden {
                    over.push(i);
                }
                continue;
            }
            shown.append(&mut over);
            if !hidden {
                first.get_or_insert(shown.len());
                shown.push(i);
            }
        }
        self.shown = shown;
        first.unwrap_or(0)
    }

    /// The & query, and how many rows it shows of them all.
    pub(in crate::app) fn narrowed(&self) -> (&Matcher, usize, usize) {
        (&self.matcher, self.shown.len(), self.rows.len())
    }

    /// The rows shown, in order.
    fn listed(&self) -> impl Iterator<Item = &Row> {
        self.shown.iter().map(|&i| &self.rows[i])
    }

    /// Each shown row as its line of the view's text.
    pub(super) fn lines(&self) -> impl Iterator<Item = String> {
        self.listed().map(|r| r.shown(self.utf8, self.folds(r)))
    }

    /// The shown row `i`.
    pub(super) fn row(&self, i: usize) -> Option<&Row> {
        self.shown.get(i).map(|&i| &self.rows[i])
    }

    /// The row for the text's line `at`, with every row shown: the
    /// title in effect there, or else its file.
    pub(super) fn row_at(&self, at: usize, titled: bool) -> usize {
        let i = (self.rows.partition_point(|r| r.line <= at)).saturating_sub(1);
        if titled {
            return i;
        }
        (self.rows.get(i)).map_or(0, |r| self.file_row(r.input).unwrap_or(i))
    }

    /// The directory row `i` of them all is under, or is.
    pub(super) fn dir_of(&self, i: usize) -> Option<usize> {
        let mut depth = self.rows.get(i)?.depth + 1;
        (0..=i).rev().find(|&j| {
            let r = &self.rows[j];
            let over = r.depth < depth;
            if over {
                depth = r.depth;
            }
            over && r.kind == RowKind::Dir
        })
    }

    /// The nearest shown row that row `i` of them all is under, as a
    /// place among the shown: the folded directory that hides it.
    pub(super) fn shown_over(&self, i: usize) -> Option<usize> {
        let mut depth = self.rows.get(i)?.depth;
        (0..i).rev().find_map(|j| {
            let d = self.rows[j].depth;
            if d >= depth {
                return None;
            }
            depth = d;
            // In order, as the rows are.
            self.shown.binary_search(&j).ok()
        })
    }

    /// The shown row of an input's name, ahead of its titles.
    fn file_row(&self, input: usize) -> Option<usize> {
        self.listed()
            .position(|r| r.input == input && r.kind == RowKind::File)
    }

    /// Where shown row `i` of `was` is shown now. A title its file sets
    /// more than once is told by its place among them; one gone gives
    /// its file, as a directory gone gives its first, and a file under
    /// a folded directory gives that.
    pub(super) fn find(&self, was: &FileIndex, i: usize) -> Option<usize> {
        let row = was.row(i)?;
        let nth = was.listed().take(i).filter(|r| r.same(row)).count();
        (self.listed().enumerate())
            .filter(|(_, r)| r.same(row))
            .map(|(i, _)| i)
            .nth(nth)
            .or_else(|| self.file_row(row.input))
            .or_else(|| {
                let file = |r: &Row| r.input == row.input && r.kind == RowKind::File;
                self.shown_over(self.rows.iter().position(file)?)
            })
    }
}

/// `rows` as a buffer, a line each, their control characters shown: a
/// file's name may hold any.
pub(super) fn rows_buffer(rows: impl Iterator<Item = String>) -> Buffer {
    let mut ix = Indexer::new();
    let mut buf = Buffer::new(Storage::Pieces(Vec::new()), true);
    let rows: Vec<String> = rows
        .map(|row| row.replace('\n', "^J").replace('\r', "^M"))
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
