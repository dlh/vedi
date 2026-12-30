//! The lines entered at each prompt, kept in a file between runs.
//!
//! The file starts with `HEADER`. Each section follows a line naming it,
//! `.search`, `.command` or `.filter`, its lines oldest first. A line is
//! flags, then `"`, then the query; the flag `!` negates it. A section,
//! a flag or a line this vedi does not know is kept as written, so an
//! older vedi saving leaves a newer one's lines in place.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::text::search::Query;

/// The file's first line. A file with another version is neither read
/// nor written: its lines may not mean what this vedi takes them to.
const HEADER: &str = "# vedi history 1";

/// The lines entered at each prompt, oldest first.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct History {
    /// / and ?.
    pub search: Vec<Query>,
    /// :, where no line is negated.
    pub command: Vec<Query>,
    /// &.
    pub filter: Vec<Query>,
}

const NAMES: [&str; 3] = [".search", ".command", ".filter"];

impl History {
    fn kinds(&self) -> [&Vec<Query>; 3] {
        [&self.search, &self.command, &self.filter]
    }

    fn kinds_mut(&mut self) -> [&mut Vec<Query>; 3] {
        [&mut self.search, &mut self.command, &mut self.filter]
    }

    pub fn is_empty(&self) -> bool {
        self.kinds().iter().all(|k| k.is_empty())
    }
}

/// A line in a section.
#[derive(PartialEq, Eq, Debug)]
enum Line {
    Entry(Query),
    /// One this vedi cannot read, as written.
    Kept(String),
}

impl Line {
    fn read(line: &str) -> Line {
        let entry = line.split_once('"').and_then(|(flags, pattern)| {
            let negate = match flags {
                "" => false,
                "!" => true,
                _ => return None,
            };
            Some(Query {
                pattern: pattern.to_string(),
                negate,
            })
        });
        entry.map_or_else(|| Line::Kept(line.to_string()), Line::Entry)
    }
}

struct Section {
    /// Its line: `.search`.
    name: String,
    lines: Vec<Line>,
}

/// The file's sections in order, each prompt's once; `None` for another
/// version's file. A prompt's name repeated, which an entry holding a
/// line break once wrote, is one section with the repeat's lines first:
/// saves add to the first, so its last line is the newest.
fn sections(text: &str) -> Option<Vec<Section>> {
    let mut lines = text.lines().peekable();
    match lines.peek() {
        Some(&HEADER) => {
            lines.next();
        }
        Some(l) if l.starts_with("# vedi history ") => return None,
        _ => {}
    }
    let mut out: Vec<Section> = Vec::new();
    let mut repeated: Vec<Vec<Line>> = Vec::new();
    // The section a line goes to, and whether it is in a repeat.
    let mut at = None;
    for line in lines {
        if line.starts_with('.') {
            at = Some(match out.iter().position(|s| s.name == line) {
                Some(i) if NAMES.contains(&line) => (i, true),
                _ => {
                    out.push(Section {
                        name: line.to_string(),
                        lines: Vec::new(),
                    });
                    repeated.push(Vec::new());
                    (out.len() - 1, false)
                }
            });
        } else if let Some((i, repeat)) = at
            && !line.is_empty()
            && !line.starts_with('#')
        {
            let to = if repeat {
                &mut repeated[i]
            } else {
                &mut out[i].lines
            };
            to.push(Line::read(line));
        }
    }
    for (sec, mut before) in out.iter_mut().zip(repeated) {
        before.append(&mut sec.lines);
        sec.lines = before;
    }
    Some(out)
}

/// The file's history, each prompt's newest `size` entries.
pub fn parse(text: &str, size: usize) -> History {
    let mut h = History::default();
    for sec in sections(text).unwrap_or_default() {
        let Some(i) = NAMES.iter().position(|n| *n == sec.name) else {
            continue;
        };
        h.kinds_mut()[i].extend(sec.lines.into_iter().filter_map(|l| match l {
            Line::Entry(q) => Some(q),
            Line::Kept(_) => None,
        }));
    }
    for k in h.kinds_mut() {
        k.drain(..k.len().saturating_sub(size));
    }
    h
}

/// What the file holds once `added` is saved to it, the file holding
/// `text`: each prompt's lines from the file, then those added unless
/// one repeats the newest, the newest `size` kept; other sections as
/// they were. `None` when the file stays as it is.
pub fn merged(text: &str, added: &History, size: usize) -> Option<String> {
    if size == 0 || added.is_empty() {
        return None;
    }
    let mut secs = sections(text)?;
    for (name, new) in NAMES.iter().zip(added.kinds()) {
        let i = match secs.iter().position(|s| s.name == *name) {
            Some(i) => i,
            None => {
                secs.push(Section {
                    name: name.to_string(),
                    lines: Vec::new(),
                });
                secs.len() - 1
            }
        };
        let lines = &mut secs[i].lines;
        for q in new {
            // The rest of the line would be read back as lines, and
            // sections, of their own. Keys and paste never break a line;
            // a completed file name may.
            if q.pattern.contains(['\n', '\r']) {
                continue;
            }
            if !matches!(lines.last(), Some(Line::Entry(last)) if last == q) {
                lines.push(Line::Entry(q.clone()));
            }
        }
        lines.drain(..lines.len().saturating_sub(size));
    }
    let mut out = format!("{HEADER}\n");
    for sec in &secs {
        out.push_str(&sec.name);
        out.push('\n');
        for l in &sec.lines {
            match l {
                Line::Entry(q) => {
                    out.push_str(if q.negate { "!\"" } else { "\"" });
                    out.push_str(&q.pattern);
                }
                Line::Kept(s) => out.push_str(s),
            }
            out.push('\n');
        }
    }
    Some(out)
}

/// Where the file is: $XDG_STATE_HOME/vedi/history, else
/// ~/.local/state/vedi/history. `None` with no home directory; a
/// relative one is none.
pub fn path() -> Option<PathBuf> {
    path_in(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
}

fn path_in(xdg: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let dir = match (super::env_dir(xdg), super::env_dir(home)) {
        (Some(xdg), _) => xdg,
        (None, Some(home)) => home.join(".local/state"),
        (None, None) => return None,
    };
    Some(dir.join("vedi").join("history"))
}

/// The file's history, as `parse` reads it; empty when there is none
/// or it cannot be read: paging goes on without it.
pub fn load(path: &Path, size: usize) -> History {
    match fs::read(path) {
        Ok(b) if size > 0 => parse(&String::from_utf8_lossy(&b), size),
        _ => History::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The state directory, else one under home; a relative one is
    /// none.
    #[test]
    fn file_path() {
        let at = |xdg: Option<&str>, home: Option<&str>| {
            path_in(xdg.map(OsString::from), home.map(OsString::from))
        };
        assert_eq!(at(Some("/s"), Some("/h")), Some("/s/vedi/history".into()));
        assert_eq!(
            at(Some("s"), Some("/h")),
            Some("/h/.local/state/vedi/history".into())
        );
        assert_eq!(at(Some(""), Some("h")), None);
        assert_eq!(at(None, None), None);
    }

    fn q(p: &str, negate: bool) -> Query {
        Query {
            pattern: p.into(),
            negate,
        }
    }

    #[test]
    fn entry_with_a_line_break_is_not_saved() {
        let added = History {
            command: vec![q("write a\n.command\n\"x", false), q("goto 3", false)],
            search: vec![q("b\rc", false)],
            ..History::default()
        };
        let out = merged("", &added, 100).unwrap();
        assert_eq!(out.matches(".command\n").count(), 1);
        let got = parse(&out, 100);
        assert_eq!(got.command, vec![q("goto 3", false)]);
        assert_eq!(got.search, vec![]);
    }
}
