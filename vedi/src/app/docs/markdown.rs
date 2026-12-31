//! Reads a doc's markdown into blocks of styled text.

use std::rc::Rc;

use unicode_width::UnicodeWidthChar;

/// The indent that makes a line code.
pub(super) const INDENT: &str = "    ";

/// One character of a doc's text, with what its markdown said of it.
#[derive(Clone, PartialEq)]
pub(super) struct Cell {
    pub(super) ch: char,
    /// Code and `**` text are both drawn bold.
    pub(super) bold: bool,
    /// The link's address, as the doc wrote it.
    pub(super) href: Option<Rc<str>>,
    /// The `id` of an HTML tag that opens before it: a link's target.
    pub(super) id: Option<Rc<str>>,
}

pub(super) type Text = Vec<Cell>;

pub(super) fn width(text: &[Cell]) -> usize {
    text.iter().map(|c| c.ch.width().unwrap_or(0)).sum()
}

pub(super) fn bold(text: &[Cell]) -> Text {
    text.iter()
        .cloned()
        .map(|c| Cell { bold: true, ..c })
        .collect()
}

/// The label, address and rest of a `[label](address)` at the start of `md`.
fn link(md: &str) -> Option<(&str, &str, &str)> {
    let (label, rest) = md.strip_prefix('[')?.split_once("](")?;
    let (href, after) = rest.split_once(')')?;
    (!label.contains('[')).then_some((label, href, after))
}

/// The name, `id` and rest of an HTML tag at the start of `md`; `</code>`'s
/// name is `/code`.
fn tag(md: &str) -> Option<(&str, Option<&str>, &str)> {
    let (inside, after) = md.strip_prefix('<')?.split_once('>')?;
    let name = inside.split(' ').next()?;
    let letters = name.trim_start_matches('/');
    let named = !letters.is_empty() && letters.chars().all(|c| c.is_ascii_alphabetic());
    let id = inside
        .split_once(" id=\"")
        .and_then(|(_, r)| r.split('"').next());
    named.then_some((name, id, after))
}

/// A line of markdown as text: code and `**` bold, links kept, their syntax
/// gone. Of HTML, `<code>` is code and any other tag leaves only its text. `href` is the link the line is the label of.
pub(super) fn inline(md: &str, href: Option<&Rc<str>>) -> Text {
    let mut out = Text::new();
    let (mut code, mut strong, mut html_code) = (false, false, false);
    let mut id: Option<Rc<str>> = None;
    let mut rest = md;
    while let Some(ch) = rest.chars().next() {
        if ch == '`' {
            code = !code;
            rest = &rest[1..];
        } else if code {
            out.push(Cell {
                ch,
                bold: true,
                href: href.cloned(),
                id: id.take(),
            });
            rest = &rest[ch.len_utf8()..];
        } else if let Some(after) = rest.strip_prefix("**") {
            strong = !strong;
            rest = after;
        } else if let Some((name, tag_id, after)) = tag(rest) {
            id = tag_id.map(Rc::from).or(id);
            match name {
                "code" => html_code = true,
                "/code" => html_code = false,
                _ => {}
            }
            rest = after;
        } else if let Some((label, to, after)) = link(rest) {
            let mut label = inline(label, Some(&Rc::from(to)));
            if let Some(first) = label.first_mut() {
                first.id = id.take().or(first.id.take());
            }
            out.extend(if strong { bold(&label) } else { label });
            rest = after;
        } else {
            // A backslash escapes the character after it.
            let escaped = rest.strip_prefix('\\').and_then(|r| r.chars().next());
            let shown = escaped.unwrap_or(ch);
            out.push(Cell {
                ch: shown,
                bold: strong || html_code,
                href: href.cloned(),
                id: id.take(),
            });
            rest = &rest[ch.len_utf8() + escaped.map_or(0, |_| shown.len_utf8())..];
        }
    }
    out
}

pub(super) enum Block {
    Heading {
        level: usize,
        title: String,
    },
    /// A paragraph, its lines joined.
    Para {
        indent: usize,
        text: Text,
    },
    /// A `- ` list item, the lines that continue it joined.
    Item {
        indent: usize,
        text: Text,
    },
    /// A fenced or indented block, as written.
    Code(Vec<String>),
    /// The header row, then the rest.
    Table(Vec<Vec<Text>>),
    Blank,
}

/// The lines of a doc still to be read.
struct Lines<'a> {
    rest: std::iter::Peekable<std::str::Lines<'a>>,
}

impl<'a> Lines<'a> {
    fn next_if(&mut self, wanted: impl Fn(&str) -> bool) -> Option<&'a str> {
        self.rest.next_if(|line| wanted(line))
    }

    /// The next lines, for as long as they are `wanted`.
    fn while_(&mut self, wanted: impl Fn(&str) -> bool) -> Vec<&'a str> {
        std::iter::from_fn(|| self.next_if(&wanted)).collect()
    }
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The level and title of a `## Title` line.
fn heading(line: &str) -> Option<(usize, &str)> {
    let (marks, title) = line.split_once(' ')?;
    (!marks.is_empty() && marks.chars().all(|c| c == '#')).then_some((marks.len(), title))
}

/// A table row's cells: split at `|` outside code. `\|` is a `|` anywhere.
fn row(line: &str) -> Vec<Text> {
    let mut cells = vec![String::new()];
    let mut code = false;
    let mut chars = line.trim().trim_start_matches('|').chars().peekable();
    while let Some(ch) = chars.next() {
        let cell = cells.last_mut().unwrap();
        match ch {
            '\\' if chars.next_if_eq(&'|').is_some() => cell.push('|'),
            '|' if !code => cells.push(String::new()),
            _ => {
                code ^= ch == '`';
                cell.push(ch);
            }
        }
    }
    // The text after a row's last `|`.
    cells.pop();
    cells.iter().map(|cell| inline(cell.trim(), None)).collect()
}

/// Whether `line` starts a block of its own, so ends a paragraph before it.
fn starts_block(line: &str) -> bool {
    let text = line.trim_start();
    text.is_empty()
        || text.starts_with("- ")
        || line.starts_with('|')
        || line.starts_with("```")
        || heading(line).is_some()
}

/// A fold's summary, which may run over lines: a bold paragraph, as it heads
/// what it folds.
fn summary(first: &str, lines: &mut Lines) -> Block {
    let mut md = first.to_owned();
    while !md.contains("</summary>") {
        let Some(line) = lines.rest.next() else { break };
        md.push(' ');
        md.push_str(line.trim());
    }
    Block::Para {
        indent: 0,
        text: bold(&inline(&md, None)),
    }
}

/// A paragraph or list item that starts at `first`, with the lines that
/// continue it: a paragraph's at its indent, an item's under its text.
fn prose(first: &str, lines: &mut Lines) -> Block {
    let indent = indent_of(first);
    let item = first.trim_start().strip_prefix("- ");
    let under = indent + if item.is_some() { 2 } else { 0 };
    let mut md = item.unwrap_or(first.trim_start()).to_owned();
    for line in lines.while_(|l| !starts_block(l) && indent_of(l) == under) {
        md.push(' ');
        md.push_str(line.trim_start());
    }
    let text = inline(&md, None);
    match item {
        Some(_) => Block::Item { indent, text },
        None => Block::Para { indent, text },
    }
}

pub(super) fn blocks(md: &str) -> Vec<Block> {
    let mut lines = Lines {
        rest: md.lines().peekable(),
    };
    let mut out = Vec::new();
    while let Some(line) = lines.rest.next() {
        out.push(if line.starts_with("```") {
            let code = lines.while_(|l| !l.starts_with("```"));
            lines.rest.next();
            Block::Code(code.iter().map(|l| (*l).to_owned()).collect())
        } else if let Some(code) = line.strip_prefix(INDENT) {
            let more = lines.while_(|l| l.starts_with(INDENT));
            let all = [code]
                .into_iter()
                .chain(more.iter().map(|l| &l[INDENT.len()..]));
            Block::Code(all.map(str::to_owned).collect())
        } else if let Some((level, title)) = heading(line) {
            Block::Heading {
                level,
                title: title.to_owned(),
            }
        } else if line.starts_with('|') {
            // The row after the header is the `|---|` rule.
            lines.rest.next();
            let body = lines.while_(|l| l.starts_with('|'));
            Block::Table([line].into_iter().chain(body).map(row).collect())
        } else if line.trim().is_empty() {
            Block::Blank
        } else if matches!(line.trim(), "<details>" | "</details>") {
            // A fold has nothing to draw: its summary and its text follow.
            continue;
        } else if let Some(first) = line.strip_prefix("<summary>") {
            summary(first, &mut lines)
        } else {
            prose(line, &mut lines)
        });
    }
    out
}
