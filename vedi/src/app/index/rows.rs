//! The index's rows: what each names and where it goes, which are
//! shown, and which directories are folded. Nothing here draws, or
//! knows the view the rows are listed in.

use std::collections::HashMap;
use std::mem;
use std::ops::Range;

use crate::app::status::cells;
use crate::input::setting::IndexResults;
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
    /// The cells of the widest shown row, kept for the numbers drawn in
    /// a column after it.
    pub(super) width: usize,
    /// For each row, whether index_results leaves it out, as the text's
    /// search had it when that was last read; empty while none is.
    pub(super) unmatched: Vec<bool>,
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
    /// The line after the last under it: the next row's that it is not
    /// over, or the text's end.
    pub(super) end: usize,
    /// The place in the rows of the first it is not over.
    pub(super) after: usize,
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

    /// The cells it takes as listed.
    fn cells(&self) -> usize {
        let mark = if self.kind == RowKind::File { 0 } else { 2 };
        2 * self.depth + mark + cells(&self.text)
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
            if self.unmatched.get(i) == Some(&true) {
                continue;
            }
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
        self.width = (self.listed().map(Row::cells).max()).unwrap_or(0);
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

    /// The shown row for the text's line `at`: the title in effect
    /// there if `titled`, or else its file, as for a title not shown.
    /// A file not shown gives the first that is: any nearer row would
    /// be no likelier the one wanted.
    pub(super) fn row_at(&self, at: usize, titled: bool) -> usize {
        let mut i = (self.rows.partition_point(|r| r.line <= at)).saturating_sub(1);
        let shown = |i: usize| self.shown.binary_search(&i).ok();
        if let Some(title) = shown(i).filter(|_| titled) {
            return title;
        }
        // A file's row is before its titles'.
        while i > 0 && self.rows[i].kind == RowKind::Title {
            i -= 1;
        }
        let file = || self.listed().position(|r| r.kind == RowKind::File);
        shown(i).or_else(file).unwrap_or(0)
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

    /// The cells of the widest shown row.
    pub(super) fn width(&self) -> usize {
        self.width
    }

    /// The text's lines under shown row `i`, as `lines_of` has them.
    pub(super) fn span(&self, i: usize, titles: &[usize]) -> Option<Range<usize>> {
        self.row(i).map(|row| self.lines_of(row, titles))
    }

    /// The text's lines under `r`: a file's or a directory's, or a
    /// title's, from the line that sets it to the next of `titles`,
    /// the lines that set one. Those say where it ends, not the rows:
    /// a title set to nothing ends it and has no row, and one read
    /// since waits for its row.
    fn lines_of(&self, r: &Row, titles: &[usize]) -> Range<usize> {
        if r.kind != RowKind::Title {
            return r.line..r.end;
        }
        let next = titles.get(titles.partition_point(|&t| t <= r.line));
        r.line..next.map_or(r.end, |&t| t.min(r.end))
    }

    /// For each row, whether `only` leaves it out, given `lines`, the
    /// text's lines with a match, ascending: a file by whether it has
    /// one, a title with its file, a directory with every file under
    /// it. Of a file with a match, the titles with none are left out
    /// too.
    pub(super) fn left_out(
        &self,
        lines: &[usize],
        titles: &[usize],
        only: IndexResults,
    ) -> Vec<bool> {
        let matches = |r: &Row| {
            let span = self.lines_of(r, titles);
            lines.partition_point(|&l| l < span.end) > lines.partition_point(|&l| l < span.start)
        };
        let wanted = only == IndexResults::Matches;
        let mut out = vec![false; self.rows.len()];
        // The files kept before each row, for the directories.
        let mut kept = vec![0; self.rows.len() + 1];
        let mut file = false;
        for (i, r) in self.rows.iter().enumerate() {
            kept[i + 1] = kept[i];
            match r.kind {
                RowKind::Dir => {}
                RowKind::File => {
                    file = matches(r) != wanted;
                    out[i] = file;
                    kept[i + 1] += usize::from(!file);
                }
                RowKind::Title => out[i] = file || wanted && !matches(r),
            }
        }
        for (i, r) in self.rows.iter().enumerate() {
            if r.kind == RowKind::Dir {
                out[i] = kept[r.after] == kept[i + 1];
            }
        }
        out
    }

    /// Has the rows that end with the text end at `len`, its lines now:
    /// the last row and those it is under. Says whether any did.
    pub(super) fn grow(&mut self, len: usize) -> bool {
        let Some(mut depth) = self.rows.last().map(|r| r.depth + 1) else {
            return false;
        };
        let mut grew = false;
        for r in self.rows.iter_mut().rev() {
            if r.depth < depth {
                depth = r.depth;
                grew |= r.end != len;
                r.end = len;
            }
            if depth == 0 {
                break;
            }
        }
        grew
    }

    /// Sets each row's `end`, in a text of `len` lines, and `after`.
    pub(super) fn set_ends(&mut self, len: usize) {
        // The rows the one being read may be under.
        let mut open: Vec<usize> = Vec::new();
        for i in 0..self.rows.len() {
            let (depth, line) = (self.rows[i].depth, self.rows[i].line);
            while let Some(o) = open.pop_if(|o| self.rows[*o].depth >= depth) {
                (self.rows[o].end, self.rows[o].after) = (line, i);
            }
            open.push(i);
        }
        for o in open {
            (self.rows[o].end, self.rows[o].after) = (len, self.rows.len());
        }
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
        let at = *was.shown.get(i)?;
        let row = &was.rows[at];
        // Among them all: which of them are shown may have changed.
        let nth = was.rows[..at].iter().filter(|r| r.same(row)).count();
        let same = (self.rows.iter().enumerate()).filter(|(_, r)| r.same(row));
        let now = same.map(|(i, _)| i).nth(nth);
        now.and_then(|i| self.shown.binary_search(&i).ok())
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
