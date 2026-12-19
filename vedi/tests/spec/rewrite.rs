//! Rewrites `-- screen --` rows by a rule, for `bin/spec-rewrite`: a
//! change to what many screens show is written once, and the next test
//! run checks each row it made. It never runs vedi, so a row holds
//! what the rule says, not what vedi drew.

use regex::{Captures, Regex};
use unicode_width::UnicodeWidthChar;

/// Where the replacement pads the row out to the screen's width.
const FILL: &str = "$fill";

/// The size a scenario without a size section has.
const DEFAULT: (usize, usize) = (40, 6);

pub struct Rule {
    pub from: Regex,
    /// What takes the match's place, in the regex crate's syntax: `$1`,
    /// `${1}`. At most one `$fill`, which `${fill}` also names.
    pub to: String,
    /// Only the screen's last row: the status line, or a prompt.
    pub bottom: bool,
    /// Only screens this many columns wide, both ends included.
    pub cols: (usize, usize),
}

impl Rule {
    pub fn new(from: &str, to: &str) -> Result<Rule, String> {
        let to = to.replace("${fill}", FILL);
        if to.matches(FILL).count() > 1 {
            return Err(format!("more than one {FILL}"));
        }
        Ok(Rule {
            from: Regex::new(from).map_err(|e| e.to_string())?,
            to,
            bottom: false,
            cols: (0, usize::MAX),
        })
    }

    /// Reads `MIN-MAX`, `MIN-` or `-MAX`.
    pub fn cols(mut self, range: &str) -> Result<Rule, String> {
        let bad = || format!("bad columns {range:?}: want MIN-MAX, MIN- or -MAX");
        let (min, max) = range.split_once('-').ok_or_else(bad)?;
        let end = |s: &str, open| match s {
            "" => Ok(open),
            s => s.parse().map_err(|_| bad()),
        };
        self.cols = (end(min, 0)?, end(max, usize::MAX)?);
        Ok(self)
    }

    /// The row the rule makes of `row` on a screen `w` wide, or why it
    /// makes none. A row without `$fill` is cut at the screen's edge.
    fn apply(&self, row: &str, w: usize) -> Option<Result<String, String>> {
        let caps = self.from.captures(row)?;
        let m = caps.get(0).expect("the whole match");
        let (before, after) = (&row[..m.start()], &row[m.end()..]);
        let out = match self.to.split_once(FILL) {
            None => clip(&format!("{before}{}{after}", expand(&caps, &self.to)), w),
            Some((left, right)) => {
                let left = format!("{before}{}", expand(&caps, left));
                let right = format!("{}{after}", expand(&caps, right));
                let taken = cells(&left) + cells(&right);
                if taken > w {
                    return Some(Err(format!("{taken} cells on a screen of {w}")));
                }
                format!("{left}{}{right}", " ".repeat(w - taken))
            }
        };
        Some(Ok(out.trim_end_matches(' ').to_string()))
    }
}

fn expand(caps: &Captures, to: &str) -> String {
    let mut out = String::new();
    caps.expand(to, &mut out);
    out
}

/// A row the rule matched and left alone.
#[derive(Debug, PartialEq, Eq)]
pub struct Skipped {
    /// 1-based, in the file.
    pub line: usize,
    pub why: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub text: String,
    pub changed: usize,
    pub skipped: Vec<Skipped>,
}

/// Applies `rule` to the rows of each screen section of a scenario's
/// text. Every other line stays as it is, byte for byte.
pub fn rewrite(data: &str, rule: &Rule) -> Outcome {
    let mut out = Outcome::default();
    let (mut w, mut h) = DEFAULT;
    let mut section = "";
    // The row of the screen section a line is, from 0.
    let mut y = 0;
    for (i, line) in data.split_inclusive('\n').enumerate() {
        let (row, nl) = match line.strip_suffix('\n') {
            Some(row) => (row, "\n"),
            None => (line, ""),
        };
        if let Some(name) = row.strip_prefix("-- ").and_then(|s| s.strip_suffix(" --")) {
            (section, y) = (name, 0);
            out.text.push_str(line);
            continue;
        }
        if matches!(section, "size" | "resize")
            && let Some(size) = size(row)
        {
            (w, h) = size;
        }
        let ours = section == "screen"
            && (!rule.bottom || y + 1 == h)
            && (rule.cols.0..=rule.cols.1).contains(&w);
        y += 1;
        match ours.then(|| rule.apply(row, w)).flatten() {
            Some(Ok(new)) if new != row => {
                out.changed += 1;
                out.text.push_str(&new);
                out.text.push_str(nl);
            }
            Some(Err(why)) => {
                out.skipped.push(Skipped { line: i + 1, why });
                out.text.push_str(line);
            }
            _ => out.text.push_str(line),
        }
    }
    out
}

fn size(body: &str) -> Option<(usize, usize)> {
    let (w, h) = body.trim().split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// The cells a marked-up row takes. `[ ] { }` count as markup, taking
/// none, and `< >` as text, as in the status line's `<stdin>`: a row
/// that holds a bracket of the text's, or a hint's label, is measured
/// wrong, and fails the test run for a hand to fix.
fn cells(row: &str) -> usize {
    row.chars().map(cell).sum()
}

fn cell(c: char) -> usize {
    match c {
        '[' | ']' | '{' | '}' => 0,
        c => c.width().unwrap_or(0),
    }
}

/// `row` cut to `w` cells. Markup after the last cell stays, to close
/// a run.
fn clip(row: &str, w: usize) -> String {
    let mut out = String::new();
    let mut taken = 0;
    for c in row.chars() {
        taken += cell(c);
        if taken > w {
            break;
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(from: &str, to: &str) -> Rule {
        Rule::new(from, to).unwrap()
    }

    #[test]
    fn fills_to_the_screen_width() {
        let r = rule(
            r"^(/\S*) +(\d+/\d+)$",
            "$1 $fill $2 smart   regex  not  [ ✕ ]",
        );
        let got = rewrite(
            "T\n-- input --\n/foo  1/1\n-- screen --\nfoo\n/foo                                 1/1\n",
            &r,
        );
        assert_eq!(
            got.text,
            "T\n-- input --\n/foo  1/1\n-- screen --\nfoo\n/foo         1/1 smart   regex  not  [ ✕ ]\n"
        );
        assert_eq!((got.changed, got.skipped.len()), (1, 0));
    }

    #[test]
    fn follows_size_and_resize() {
        let r = rule("^a +b$", "a${fill}b");
        let got = rewrite(
            "T\n-- size --\n5x1\n-- screen --\na b\n-- resize --\n8x1\n-- screen --\na b\n",
            &r,
        );
        assert_eq!(
            got.text,
            "T\n-- size --\n5x1\n-- screen --\na   b\n-- resize --\n8x1\n-- screen --\na      b\n"
        );
    }

    #[test]
    fn cuts_a_row_without_fill_at_the_edge() {
        let r = rule("any ot(her key)?$", "a about, other keys");
        let got = rewrite("T\n-- size --\n12x1\n-- screen --\nhelp  any ot\n", &r);
        assert_eq!(
            got.text,
            "T\n-- size --\n12x1\n-- screen --\nhelp  a abou\n"
        );
    }

    #[test]
    fn skips_a_row_too_wide_to_fill() {
        let r = rule("^a$", "a${fill}bcdef");
        let got = rewrite("T\n-- size --\n5x1\n-- screen --\na\n", &r);
        assert_eq!(got.text, "T\n-- size --\n5x1\n-- screen --\na\n");
        assert_eq!(
            got.skipped,
            [Skipped {
                line: 5,
                why: "6 cells on a screen of 5".into()
            }]
        );
    }

    #[test]
    fn bottom_and_cols_narrow_the_rows() {
        let text = "T\n-- size --\n5x2\n-- screen --\n:\n:\n";
        let mut r = rule("^:$", ":${fill}x");
        r.bottom = true;
        assert_eq!(
            rewrite(text, &r).text,
            "T\n-- size --\n5x2\n-- screen --\n:\n:   x\n"
        );
        for (cols, changed) in [("6-", 0), ("-4", 0), ("5-5", 1), ("-5", 1), ("3-", 1)] {
            let r = rule("^:$", ":${fill}x").cols(cols).unwrap();
            assert_eq!(rewrite(text, &r).changed, changed * 2, "{cols}");
        }
        assert!(rule("a", "b").cols("5").is_err());
    }

    #[test]
    fn leaves_other_sections_and_bytes_alone() {
        let text = "a b\n-- input --\na b\n-- keys --\na b\n-- screen --\nc\n-- clipboard --\na b";
        let got = rewrite(text, &rule("a b", "x"));
        assert_eq!((got.text.as_str(), got.changed), (text, 0));
    }

    #[test]
    fn wide_and_marked_up_cells() {
        assert_eq!(cells("[ ✕ ]"), 3);
        assert_eq!(cells("{{日本}}"), 4);
        assert_eq!(cells("<stdin>"), 7);
        assert_eq!(clip("ab[cd]", 4), "ab[cd]");
        assert_eq!(clip("a日本", 4), "a日");
        assert!(Rule::new("a", "$fill$fill").is_err());
    }
}
