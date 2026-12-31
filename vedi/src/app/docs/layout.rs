//! Draws a doc's blocks as text, 80 columns wide, as help is.

use std::mem;

use super::markdown::{Block, Cell, INDENT, Text, blocks, bold, inline, width};
use crate::app::help::HELP_COLS as COLS;

/// Spaces between a table's columns.
const GAP: usize = 2;

const HEADING: &str = "\x1b[35m";
const CODE: &str = "\x1b[36m";
const RULE: &str = "\x1b[36m";
const RESET: &str = "\x1b[m";

/// The text as escape sequences, without trailing spaces. Only a link to the
/// web is an OSC 8 link: one to another doc has nowhere to go yet.
fn ansi(text: &[Cell]) -> String {
    let end = text.iter().rposition(|c| c.ch != ' ').map_or(0, |i| i + 1);
    let mut out = String::new();
    for run in text[..end].chunk_by(|a, b| a.bold == b.bold && a.href == b.href) {
        let chars: String = run.iter().map(|c| c.ch).collect();
        let styled = match (run[0].bold, run[0].href.is_some()) {
            (true, true) => format!("\x1b[1;4m{chars}{RESET}"),
            (true, false) => format!("\x1b[1m{chars}{RESET}"),
            (false, true) => format!("\x1b[4m{chars}{RESET}"),
            (false, false) => chars,
        };
        match run[0].href.as_deref().filter(|to| to.contains("://")) {
            Some(url) => out.push_str(&format!("\x1b]8;;{url}\x1b\\{styled}\x1b]8;;\x1b\\")),
            None => out.push_str(&styled),
        }
    }
    out
}

/// The text in lines of at most `room` columns, broken at spaces. A word
/// wider than `room` is cut.
fn wrap(text: &[Cell], room: usize) -> Vec<Text> {
    let trimmed = |line: &[Cell]| {
        let end = line.iter().rposition(|c| c.ch != ' ').map_or(0, |i| i + 1);
        width(&line[..end])
    };
    let mut lines = Vec::new();
    let mut line = Text::new();
    for word in text.split_inclusive(|c| c.ch == ' ') {
        if !line.is_empty() && width(&line) + trimmed(word) > room {
            lines.push(mem::take(&mut line));
        }
        line.extend_from_slice(word);
        while trimmed(&line) > room && line.len() > room {
            let tail = line.split_off(room);
            lines.push(mem::replace(&mut line, tail));
        }
    }
    lines.push(line);
    lines
}

/// The text wrapped to `COLS`, `first` before its first line and `next`
/// before the rest.
fn wrapped(text: &[Cell], first: &str, next: &str) -> String {
    let room = COLS - first.chars().count();
    let mut out = String::new();
    for (i, line) in wrap(text, room).iter().enumerate() {
        out.push_str(if i == 0 { first } else { next });
        out.push_str(&ansi(line));
        out.push('\n');
    }
    out
}

/// A heading in its color. A section's sets the window title, which the index
/// lists under the page, and has a rule under it. A page's own title clears
/// the title the page before left set.
fn heading_lines(level: usize, title: &str) -> String {
    let text = ansi(&bold(&inline(title, None)));
    let line = format!("{HEADING}{text}{RESET}\n");
    let window_title = |title: &str| format!("\x1b]2;{title}\x07");
    match level {
        1 => format!("{}{line}", window_title("")),
        2 => {
            let rule = "─".repeat(COLS);
            let named = window_title(&title.replace('`', ""));
            format!("{named}{line}{HEADING}{rule}{RESET}\n")
        }
        _ => line,
    }
}

fn code_lines(code: &[String]) -> String {
    code.iter()
        .map(|line| format!("{INDENT}{CODE}{line}{RESET}\n"))
        .collect()
}

/// The widest each column's cells are, unwrapped.
fn natural_widths(rows: &[Vec<Text>]) -> Vec<usize> {
    let cell = |r: &Vec<Text>, k: usize| r.get(k).map_or(0, |c| width(c));
    (0..rows[0].len())
        .map(|k| rows.iter().map(|r| cell(r, k)).max().unwrap_or(0))
        .collect()
}

/// The narrowest each column wraps to: its longest word, within reason.
fn least_widths(rows: &[Vec<Text>], natural: &[usize]) -> Vec<usize> {
    let longest_word = |k: usize| {
        let cells = rows.iter().filter_map(move |r| r.get(k));
        cells
            .flat_map(|c| c.split(|c| c.ch == ' ').map(width))
            .max()
            .unwrap_or(0)
    };
    (0..natural.len())
        .map(|k| longest_word(k).clamp(6, 24).min(natural[k]))
        .collect()
}

/// The columns' widths for a table that fits `COLS`, its cells wrapped if
/// need be: each column's least, and the room left over shared out by how
/// much each lacks. None when the least widths alone do not fit.
fn column_widths(rows: &[Vec<Text>]) -> Option<Vec<usize>> {
    let natural = natural_widths(rows);
    let room = COLS - GAP * (natural.len() - 1);
    if natural.iter().sum::<usize>() <= room {
        return Some(natural);
    }
    let least = least_widths(rows, &natural);
    let spare = room.checked_sub(least.iter().sum())?;
    let lack: usize = natural.iter().zip(&least).map(|(n, l)| n - l).sum();
    Some(
        natural
            .iter()
            .zip(&least)
            .map(|(n, l)| l + spare * (n - l) / lack.max(1))
            .collect(),
    )
}

/// One row of a grid: its cells wrapped side by side.
fn grid_row(cells: &[Text], widths: &[usize]) -> String {
    let wrapped: Vec<Vec<Text>> = widths
        .iter()
        .enumerate()
        .map(|(k, w)| wrap(cells.get(k).map_or(&[], |c| c), *w))
        .collect();
    let height = wrapped.iter().map(Vec::len).max().unwrap_or(1);
    let mut out = String::new();
    for l in 0..height {
        let padded = wrapped.iter().zip(widths).map(|(lines, w)| {
            let line = lines.get(l).map_or(&[][..], |c| c);
            // A wrapped line keeps the space it broke at, which `ansi`
            // drops: counted, the next column would start a char early.
            let end = line.iter().rposition(|c| c.ch != ' ').map_or(0, |i| i + 1);
            let pad = w.saturating_sub(width(&line[..end]));
            format!("{}{}", ansi(line), " ".repeat(pad))
        });
        out.push_str(padded.collect::<Vec<_>>().join(&" ".repeat(GAP)).trim_end());
        out.push('\n');
    }
    out
}

/// A table in columns, a rule under its header. Rows are set apart by a blank
/// line when any of them wraps.
fn grid(rows: &[Vec<Text>], widths: &[usize]) -> String {
    let header: Vec<Text> = rows[0].iter().map(|c| bold(c)).collect();
    let rule: Vec<String> = widths.iter().map(|w| "─".repeat(*w)).collect();
    let body: Vec<String> = rows[1..].iter().map(|r| grid_row(r, widths)).collect();
    let apart = if body.iter().any(|r| r.lines().count() > 1) {
        "\n"
    } else {
        ""
    };
    format!(
        "{}{RULE}{}{RESET}\n{}",
        grid_row(&header, widths),
        rule.join(&" ".repeat(GAP)),
        body.join(apart)
    )
}

/// A table too wide for columns: each row's first cell, then its other cells
/// under it, named by their column when there are several.
fn records(rows: &[Vec<Text>]) -> String {
    let header = &rows[0];
    let mut out = String::new();
    for row in &rows[1..] {
        out.push_str(&wrapped(&bold(&row[0]), "", ""));
        for (name, value) in header
            .iter()
            .zip(row)
            .skip(1)
            .filter(|(_, v)| !v.is_empty())
        {
            let mut line = if header.len() > 2 {
                [name.clone(), inline(": ", None)].concat()
            } else {
                Text::new()
            };
            line.extend_from_slice(value);
            out.push_str(&wrapped(&line, INDENT, INDENT));
        }
        if header.len() > 2 {
            out.push('\n');
        }
    }
    out
}

fn table(rows: &[Vec<Text>]) -> String {
    match column_widths(rows) {
        Some(widths) => grid(rows, &widths),
        None => records(rows),
    }
}

/// The page as text.
pub(super) fn render(md: &str) -> String {
    let lay_out = |block: &Block| match block {
        Block::Heading { level, title } => heading_lines(*level, title),
        Block::Para { indent, text } => {
            let lead = " ".repeat(*indent);
            wrapped(text, &lead, &lead)
        }
        Block::Item { indent, text } => {
            let lead = " ".repeat(*indent);
            wrapped(text, &format!("{lead}• "), &format!("{lead}  "))
        }
        Block::Code(code) => code_lines(code),
        Block::Table(rows) => table(rows),
        Block::Blank => "\n".to_owned(),
    };
    blocks(md).iter().map(lay_out).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text of `out` without its escape sequences.
    fn plain(out: &str) -> String {
        let mut text = String::new();
        let mut rest = out;
        while let Some(at) = rest.find('\x1b') {
            text.push_str(&rest[..at]);
            rest = &rest[at + 1..];
            let end = match rest.as_bytes()[0] {
                b']' => rest.find(['\x07', '\\']).map_or(rest.len(), |i| i + 1),
                _ => rest.find('m').map_or(rest.len(), |i| i + 1),
            };
            rest = &rest[end..];
        }
        text + rest
    }

    #[test]
    fn headings() {
        let out = render("# Page\n\n## A `b` section\n\n### Part\n");
        let rule = "─".repeat(COLS);
        assert_eq!(
            out,
            format!(
                "\x1b]2;\x07\x1b[35m\x1b[1mPage\x1b[m\x1b[m\n\n\
                 \x1b]2;A b section\x07\x1b[35m\x1b[1mA b section\x1b[m\x1b[m\n\
                 \x1b[35m{rule}\x1b[m\n\n\
                 \x1b[35m\x1b[1mPart\x1b[m\x1b[m\n"
            )
        );
    }

    /// Code and `**` are bold, without their marks. Only a link to the web
    /// is an OSC 8 link.
    #[test]
    fn inline_styles() {
        let out = render("Press `q`, **now**: [a](b.md#c) or [w](https://x/y).\n");
        assert_eq!(
            out,
            "Press \x1b[1mq\x1b[m, \x1b[1mnow\x1b[m: \x1b[4ma\x1b[m or \
             \x1b]8;;https://x/y\x1b\\\x1b[4mw\x1b[m\x1b]8;;\x1b\\.\n"
        );
    }

    /// A paragraph's lines are joined, then wrapped at 80; an item's
    /// later lines go under its text.
    #[test]
    fn prose_wraps() {
        let words = |n: usize| vec!["word"; n].join(" ");
        let md = format!("{}\nend\n\n- {}\n  end\n  - in\n", words(17), words(17));
        assert_eq!(
            plain(&render(&md)),
            format!(
                "{}\nword end\n\n• {}\n  word word end\n  • in\n",
                words(16),
                words(15)
            )
        );
    }

    /// A fold's tags are not drawn, its summary is a bold paragraph, and
    /// `<code>` is code. Any other tag leaves its text.
    #[test]
    fn html() {
        let md = "<details>\n<summary>What <code>x</code>\nmeans.</summary>\n\n\
                  - <span id=\"a\">†</span> is 1<sup>[n](#a)</sup>, and a < b.\n\n</details>\n";
        assert_eq!(
            render(md),
            "\x1b[1mWhat x means.\x1b[m\n\n• † is 1\x1b[4mn\x1b[m, and a < b.\n\n"
        );
    }

    #[test]
    fn code_is_indented_as_written() {
        let out = render("    map a  b\n\n```\nx | y\n```\n");
        assert_eq!(plain(&out), "    map a  b\n\n    x | y\n");
    }

    /// A table that fits is in columns as wide as their widest cell.
    #[test]
    fn narrow_table() {
        let out = render("| Key | Does |\n|---|---|\n| `a\\|b` | One |\n| c | Two things |\n");
        assert_eq!(
            plain(&out),
            "Key  Does\n───  ──────────\na|b  One\nc    Two things\n"
        );
    }

    /// A table wider than 80 wraps its cells, the rows set apart.
    #[test]
    fn wide_table_wraps_cells() {
        let long = "word ".repeat(20);
        let out = render(&format!(
            "| To | Use |\n|---|---|\n| Go | {long}|\n| Stay | x |\n"
        ));
        let first = "word ".repeat(15);
        let rest = "word ".repeat(5);
        assert_eq!(
            plain(&out),
            format!(
                "To    Use\n────  {}\nGo    {}\n      {}\n\nStay  x\n",
                "─".repeat(74),
                first.trim_end(),
                rest.trim_end()
            )
        );
    }

    /// The column after a wrapped cell starts where it does in each row.
    #[test]
    fn wrapped_cell_keeps_columns() {
        let ten = "word ".repeat(10);
        let out = text(&format!("| To | Use |\n|---|---|\n| {ten}| {ten}|\n"));
        let eight = "word ".repeat(8);
        let eight = eight.trim_end();
        let rule = "─".repeat(39);
        assert_eq!(
            plain(&out),
            format!(
                "To{}Use\n{rule}  {rule}\n{eight}  {eight}\nword word{}word word\n",
                " ".repeat(39),
                " ".repeat(32)
            )
        );
    }

    /// A table whose columns cannot all fit is a record a row, a cell
    /// named by its column and an empty one left out.
    #[test]
    fn widest_table_is_records() {
        let cell = "x".repeat(24);
        let out = render(&format!(
            "| Name | A | B | C |\n|---|---|---|---|\n| n | {cell} | {cell} | {cell} |\n| m | y | | {cell} {cell} |\n"
        ));
        assert_eq!(
            plain(&out),
            format!(
                "n\n    A: {cell}\n    B: {cell}\n    C: {cell}\n\n\
                 m\n    A: y\n    C: {cell} {cell}\n\n"
            )
        );
    }

    /// No page shows an HTML tag, and a page with a table of results shows
    /// its marks without theirs.
    #[test]
    fn pages_show_no_tags() {
        for (name, md) in crate::app::docs::PAGES {
            let text = plain(&render(md));
            for tag in ["<sup", "<details", "<summary", "<code", "<span", "</"] {
                assert!(!text.contains(tag), "{name}: {tag}");
            }
        }
        let comparison = crate::app::docs::PAGES
            .iter()
            .find(|p| p.0 == "comparison.md");
        assert!(plain(&render(comparison.unwrap().1)).contains("0.3†"));
    }

    /// Every page of the docs fits 80 columns, but for its code.
    #[test]
    fn pages_fit() {
        for (name, md) in crate::app::docs::PAGES {
            for line in plain(&render(md)).lines() {
                let wide = line.chars().count() > COLS && !line.starts_with(INDENT);
                assert!(!wide, "{name}: {line}");
            }
        }
    }
}
