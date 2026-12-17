use vedi::view::screen::{Terminal, TestTerminal};
use vedi::view::style::{Attrs, CUR_MATCH, ERROR, HINT, MATCH, NOTE};

/// Renders the screen as a "-- screen --" section expects it:
/// reverse-video runs in brackets, search matches in braces, doubled
/// for the matches the cursor is in, a selected match in both, hints'
/// labels in angle brackets,
/// the status row, when it is shown
/// in reverse video, plain with its runs out of reverse video, a
/// message among them, in brackets, a prompt's row as the text rows,
/// trailing spaces trimmed, one line per row; vedi's version is
/// VERSION.
pub fn render(term: &TestTerminal, status_shown: bool) -> String {
    let (w, h) = term.size();
    let mut out = String::new();
    for y in 0..h {
        let mut row = String::new();
        // A message alone starts the row in its own colors.
        let status = status_shown && h >= 2 && w > 0 && y == h - 1 && {
            let st = term.cell(0, y).style;
            st.attrs.contains(Attrs::REVERSE) || st == NOTE || st == ERROR
        };
        let (mut rev, mut matched) = (false, "");
        let mut x = 0;
        while x < w {
            let c = term.cell(x, y);
            // A wide cell's second half holds nothing of its own.
            x += usize::from(c.width.max(1));
            // A selected match is its style underlined, out of reverse
            // video: it is written as selected, [{foo}].
            let mut st = c.style;
            st.attrs.remove(Attrs::UNDERLINE);
            let m = match (status, c.link.is_some()) {
                (true, _) | (_, true) => "",
                _ if st == MATCH => "{",
                _ if st == CUR_MATCH => "{{",
                _ if c.style == HINT => "<",
                _ => "",
            };
            let selected = matches!(m, "{" | "{{") && st != c.style;
            let r = selected || c.style.attrs.contains(Attrs::REVERSE) != status;
            // A match closes before a bracket and opens after one, so
            // the runs nest: [bar ]{{foo}} and {{foo}}[ bar].
            // A match half selected is two runs: [{fo}]{o}.
            let turn = m != matched || r != rev;
            if turn {
                row.push_str(close(matched));
            }
            if r && !rev {
                row.push('[');
            } else if !r && rev {
                row.push(']');
            }
            if turn {
                row.push_str(m);
            }
            rev = r;
            matched = m;
            row.push_str(&c.text);
        }
        // A selected match at the row's end closes inside its bracket.
        if rev {
            row.push_str(close(matched));
            row.push(']');
        } else {
            row.push_str(close(matched));
        }
        // The about page's version changes with every build.
        let row = row.replace(&format!("vedi {}", vedi::VERSION), "vedi VERSION");
        out.push_str(row.trim_end_matches(' '));
        out.push('\n');
    }
    out
}

/// The mark that ends a run `open` began.
fn close(open: &str) -> &'static str {
    match open {
        "{" => "}",
        "{{" => "}}",
        "<" => ">",
        _ => "",
    }
}

/// Lists `want` and `got` rows, marking the ones that differ.
pub fn side_by_side(want: &str, got: &str) -> String {
    let w: Vec<&str> = want
        .strip_suffix('\n')
        .unwrap_or(want)
        .split('\n')
        .collect();
    let g: Vec<&str> = got.strip_suffix('\n').unwrap_or(got).split('\n').collect();
    let mut out = String::new();
    for i in 0..w.len().max(g.len()) {
        let a = w.get(i).copied().unwrap_or("");
        let b = g.get(i).copied().unwrap_or("");
        let mark = if a == b { ' ' } else { '!' };
        out.push_str(&format!(
            "{mark} {i:2} want {:<40} got {b:?}\n",
            format!("{a:?}")
        ));
    }
    out
}
