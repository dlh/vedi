//! vedi's docs, as `--docs` opens them: each page an input, laid out
//! 80 columns wide, its sections window titles, which the index lists.
//!
//! - `markdown` reads a page into blocks of styled text.
//! - `layout` draws the blocks as text.
//!
//! Both read only the markdown the docs use.

mod layout;
mod markdown;

use crate::app::help::parts_buffer;
use crate::app::options::Options;
use crate::text::buffer::Buffer;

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

/// Makes the docs the text `opts` is for: the pages as one buffer, an input
/// each, read in full, and named in `opts`.
pub(super) fn open(opts: &mut Options) -> Buffer {
    opts.names = PAGES.iter().map(|(name, _)| (*name).to_owned()).collect();
    opts.stdin = vec![false; PAGES.len()];
    // A page is named as a file is, and is none: nothing opens, reloads or
    // edits it.
    opts.runtime.open_cmd = None;
    opts.runtime.open = None;
    opts.runtime.edit = None;
    opts.runtime.docs = None;
    let pages: Vec<String> = PAGES.iter().map(|(_, md)| layout::render(md)).collect();
    let pages: Vec<&str> = pages.iter().map(String::as_str).collect();
    parts_buffer(&pages)
}
