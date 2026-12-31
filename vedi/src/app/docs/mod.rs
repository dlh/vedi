//! vedi's docs, as `--docs` opens them: each page an input, laid out
//! 80 columns wide, its sections window titles, which the index lists.
//!
//! - `markdown` reads a page into blocks of styled text.
//! - `layout` draws the blocks as text.
//!
//! A link from one page to another is known here alone: the app is told the
//! line each goes to, and nothing of markdown.
//!
//! Both read only the markdown the docs use.

mod layout;
mod markdown;

use crate::app::help::parts_buffer;
use crate::app::options::Options;
use crate::text::buffer::{Buffer, Pos};

macro_rules! page {
    ($name:literal) => {
        ($name, include_str!(concat!("../../../docs/", $name)))
    };
}

/// Each page's name and markdown: a greeting that names the keys to read
/// with, then the docs in the README's order, the changelog last. `vedi/docs`
/// links to the docs, so the published crate holds them.
const PAGES: &[(&str, &str)] = &[
    ("hello.md", include_str!("hello.md")),
    page!("usage.md"),
    page!("search.md"),
    page!("keys.md"),
    page!("commands.md"),
    page!("configuration.md"),
    page!("pager.md"),
    page!("less.md"),
    page!("terminals.md"),
    page!("comparison.md"),
    page!("decisions.md"),
    ("CHANGELOG.md", include_str!("../../../CHANGELOG.md")),
];

/// The docs' pages on the web.
const SITE: &str = "https://vedi.dlh.dev/docs";

/// The docs that are no page here, read on the web: the themes are shown in
/// pictures.
const ON_WEB: &[&str] = &["themes.md"];

/// The address on the web of a link to a doc that is no page here.
fn on_web(href: &str) -> Option<String> {
    let (path, target) = href.split_once('#').unwrap_or((href, ""));
    let name = ON_WEB.iter().find(|&&f| f == path)?.strip_suffix(".md")?;
    Some(match target {
        "" => format!("{SITE}/{name}.html"),
        _ => format!("{SITE}/{name}.html#{target}"),
    })
}

fn pages() -> Vec<layout::Page> {
    (PAGES.iter())
        .map(|(_, md)| layout::render(md, &on_web))
        .collect()
}

/// A link from one of the docs to another, or to a place in itself.
struct Link {
    /// Its label's first char, and the char after its last on that line.
    from: Pos,
    end: usize,
    /// The line it goes to.
    to: usize,
    /// Its address, as the doc wrote it.
    href: String,
}

/// The docs' links to each other.
#[derive(Default)]
pub(super) struct Links(Vec<Link>);

impl Links {
    /// The chars `[start, end)` of each link on `line`.
    pub(super) fn on(&self, line: usize) -> Vec<(usize, usize)> {
        let on = |l: &&Link| l.from.line == line;
        (self.0.iter().filter(on))
            .map(|l| (l.from.col, l.end))
            .collect()
    }

    /// The line the link at `at` goes to, and its address.
    pub(super) fn at(&self, at: Pos) -> Option<(usize, &str)> {
        let on = |l: &&Link| l.from.line == at.line && (l.from.col..l.end).contains(&at.col);
        self.0.iter().find(on).map(|l| (l.to, l.href.as_str()))
    }
}

/// The page a link in page `from` names, and the target in it. None for one
/// to the web, or to a file that is no page.
fn named(from: usize, href: &str) -> Option<(usize, &str)> {
    let (path, target) = href.split_once('#').unwrap_or((href, ""));
    if path.is_empty() {
        return Some((from, target));
    }
    let file = path.rsplit('/').next()?;
    let page = PAGES.iter().position(|(name, _)| *name == file)?;
    Some((page, target))
}

/// Each link whose page and target are in the docs, with the line it goes
/// to: `starts` has each page's first.
fn links(pages: &[layout::Page], starts: &[usize]) -> Links {
    let line_of = |page: usize, target: &str| {
        let targets = &pages[page].targets;
        match target {
            "" => Some(0),
            _ => targets.iter().find(|(n, _)| n == target).map(|&(_, l)| l),
        }
        .map(|line| starts[page] + line)
    };
    let mut all = Vec::new();
    for (k, page) in pages.iter().enumerate() {
        for link in &page.links {
            let to = named(k, &link.href).and_then(|(page, target)| line_of(page, target));
            if let Some(to) = to {
                let from = Pos {
                    line: starts[k] + link.line,
                    col: link.cols.start,
                };
                all.push(Link {
                    from,
                    end: link.cols.end,
                    to,
                    href: link.href.clone(),
                });
            }
        }
    }
    Links(all)
}

/// Makes the docs the text `opts` is for: the pages as one buffer, an input
/// each, read in full, and named in `opts`; and their links to each other.
pub(super) fn open(opts: &mut Options) -> (Buffer, Links) {
    opts.names = PAGES.iter().map(|(name, _)| (*name).to_owned()).collect();
    opts.stdin = vec![false; PAGES.len()];
    // A page is named as a file is, and is none: nothing opens, reloads or
    // edits it.
    opts.runtime.open_cmd = None;
    opts.runtime.open = None;
    opts.runtime.edit = None;
    opts.runtime.docs = None;
    text()
}

/// The pages as one buffer, and their links to each other.
fn text() -> (Buffer, Links) {
    let pages = pages();
    let texts: Vec<&str> = pages.iter().map(|p| p.text.as_str()).collect();
    let buffer = parts_buffer(&texts);
    let links = links(&pages, buffer.parts());
    (buffer, links)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every link that is not to the web goes somewhere: it names a page of
    /// the docs, which has the target it names.
    #[test]
    fn links_have_targets() {
        let pages = pages();
        for (k, page) in pages.iter().enumerate() {
            for link in &page.links {
                let found = named(k, &link.href).is_some_and(|(to, target)| {
                    target.is_empty() || pages[to].targets.iter().any(|(n, _)| n == target)
                });
                assert!(found, "{}: {}", PAGES[k].0, link.href);
            }
        }
    }

    /// A link to a section goes to its heading's line in the text, and one
    /// to a doc read on the web is the terminal's.
    #[test]
    fn links_go_to_their_lines() {
        let (buffer, links) = text();
        let page = PAGES.iter().position(|(n, _)| *n == "search.md").unwrap();
        let pages = pages();
        let link = (pages[page].links.iter())
            .find(|l| l.href == "#filter")
            .unwrap();
        let from = Pos {
            line: buffer.parts()[page] + link.line,
            col: link.cols.start,
        };
        let (to, _) = links.at(from).unwrap();
        let heading: String = buffer.line(to).text.iter().collect();
        assert_eq!(heading, "Filter");
        assert_eq!(
            links.at(Pos {
                col: link.cols.end,
                ..from
            }),
            None
        );
        assert_eq!(
            on_web("themes.md#nord").as_deref(),
            Some("https://vedi.dlh.dev/docs/themes.html#nord")
        );
        assert_eq!(on_web("usage.md"), None);
    }
}
