//! The changelog, as the about page shows it under the license.

use unicode_width::UnicodeWidthChar;

use crate::app::help::{HELP_COLS, rule, styled};
use crate::view::style::{Attrs, Element, Style, Theme};

/// Built from commit subjects before a release is tagged, so a release
/// carries its own entry. `vedi/CHANGELOG.md` links to it, so the published
/// crate holds it.
pub(super) const CHANGELOG: &str = include_str!("../../CHANGELOG.md");

#[derive(Clone, Copy)]
struct Cell<'a> {
    ch: char,
    code: bool,
    url: Option<&'a str>,
}

/// Reads only the markdown `bin/changelog` writes.
pub(super) fn changelog_text(md: &str, theme: &Theme) -> String {
    let mut out = String::new();
    for line in md.lines() {
        if line.starts_with("# ") {
            continue;
        }
        if let Some(h) = line.strip_prefix("## ") {
            out.push_str(&format!(
                "{}\n  {}\n",
                rule(theme),
                styled(Style::default().bold(), h)
            ));
        } else if let Some(h) = line.strip_prefix("### ") {
            out.push_str(&format!("  {}\n", styled(theme[Element::Separator], h)));
        } else if let Some(b) = line.strip_prefix("- ") {
            wrap(&mut out, &cells(b), "  - ", "    ");
        } else if line.is_empty() {
            out.push('\n');
        } else {
            wrap(&mut out, &cells(line), "  ", "  ");
        }
    }
    out
}

fn cells(text: &str) -> Vec<Cell<'_>> {
    let mut out = Vec::new();
    let mut code = false;
    let mut rest = text;
    while let Some(ch) = rest.chars().next() {
        if ch == '`' {
            code = !code;
        } else if let Some((label, url, after)) = link(rest) {
            let url = Some(url);
            out.extend(label.chars().map(|ch| Cell { ch, code, url }));
            rest = after;
            continue;
        } else {
            out.push(Cell {
                ch,
                code,
                url: None,
            });
        }
        rest = &rest[ch.len_utf8()..];
    }
    out
}

/// The label, URL and rest of a `[label](url)` at the start of `text`.
fn link(text: &str) -> Option<(&str, &str, &str)> {
    let (label, rest) = text.strip_prefix('[')?.split_once("](")?;
    let (url, after) = rest.split_once(')')?;
    (!label.contains('[')).then_some((label, url, after))
}

fn wrap(out: &mut String, cells: &[Cell], first: &str, next: &str) {
    let width = |cs: &[Cell]| cs.iter().map(|c| c.ch.width().unwrap_or(0)).sum::<usize>();
    let mut line: Vec<Cell> = Vec::new();
    let mut lead = first;
    let room = |lead: &str| HELP_COLS - 1 - lead.chars().count();
    for word in cells.split_inclusive(|c| c.ch == ' ') {
        let w = width(word) - usize::from(word.last().is_some_and(|c| c.ch == ' '));
        if !line.is_empty() && width(&line) + w > room(lead) {
            push_line(out, lead, &line);
            line.clear();
            lead = next;
        }
        line.extend_from_slice(word);
    }
    push_line(out, lead, &line);
}

fn push_line(out: &mut String, lead: &str, cells: &[Cell]) {
    let end = cells.iter().rposition(|c| c.ch != ' ').map_or(0, |i| i + 1);
    out.push_str(lead);
    for run in cells[..end].chunk_by(|a, b| a.code == b.code && a.url == b.url) {
        let text: String = run.iter().map(|c| c.ch).collect();
        let mut st = Style::default();
        if run[0].code {
            st = st.bold();
        }
        if run[0].url.is_some() {
            st = st.with(Attrs::UNDERLINE);
        }
        let text = if st == Style::default() {
            text
        } else {
            styled(st, &text)
        };
        match run[0].url {
            Some(url) => out.push_str(&format!("\x1b]8;;{url}\x1b\\{text}\x1b]8;;\x1b\\")),
            None => out.push_str(&text),
        }
    }
    out.push('\n');
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Headings styled, code bold and links OSC 8, without their syntax;
    /// a long bullet continues under its text.
    #[test]
    fn changelog_layout() {
        let md = "# Changelog\n\n## v2.0.0 - 2026-12-12\n\n### Features\n\n\
                  - `q` quits ([abc1234](https://x/c/abc1234), [def5678](https://x/c/def5678))\n- "
            .to_owned()
            + &"word ".repeat(16)
            + "end\n\nFull diff: [v1.0.0...v2.0.0](https://x/compare)\n";
        let link = |url: &str, text: &str| {
            format!("\x1b]8;;{url}\x1b\\\x1b[0;4m{text}\x1b[0m\x1b]8;;\x1b\\")
        };
        let want = [
            "\n".into(),
            format!(" \x1b[0;36m{}\x1b[0m\n", "━".repeat(78)),
            "\n  \x1b[0;1mv2.0.0 - 2026-12-12\x1b[0m\n\n".into(),
            "  \x1b[0;36mFeatures\x1b[0m\n\n".into(),
            format!(
                "  - \x1b[0;1mq\x1b[0m quits ({}, {})\n",
                link("https://x/c/abc1234", "abc1234"),
                link("https://x/c/def5678", "def5678"),
            ),
            format!("  - {}\n", "word ".repeat(15).trim_end()),
            "    word end\n\n".into(),
            format!(
                "  Full diff: {}\n",
                link("https://x/compare", "v1.0.0...v2.0.0")
            ),
        ]
        .concat();
        assert_eq!(changelog_text(&md, &Theme::default()), want);
    }
}
