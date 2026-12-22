//! The about page: the logo, the version, the license and the
//! changelog, laid out as help is, 80 columns wide whatever the screen,
//! with a shine sweeping the logo.

use std::mem;
use std::time::{Duration, Instant};

use crate::VERSION;
use crate::app::App;
use crate::app::changelog::{CHANGELOG, changelog_text};
use crate::app::help::{HELP_COLS, page_buffer, styled};
use crate::app::text_view::TextView;
use crate::app::views::Aside;
use crate::text::buffer::Pos;
use crate::view::screen::{Grid, Terminal};
use crate::view::style::{Attrs, Element, Style, Theme};

/// How long the shine stays on a diagonal.
const FRAME: Duration = Duration::from_millis(40);
/// Diagonals either side of the shine's middle it brightens.
const BAND: usize = 3;
/// Frames between sweeps.
const PAUSE: usize = 40;

/// The shine's clock, when the page opened and when the shine next
/// moves, and the columns the page is laid out in.
pub(super) struct Shine {
    since: Option<Instant>,
    next: Option<Instant>,
    cols: usize,
}

impl Shine {
    pub(super) fn next(&self) -> Option<Instant> {
        self.next
    }
}

const LOGO: &str = "\
██╗   ██╗███████╗██████╗ ██╗
██║   ██║██╔════╝██╔══██╗██║
██║   ██║█████╗  ██║  ██║██║
╚██╗ ██╔╝██╔══╝  ██║  ██║██║
 ╚████╔╝ ███████╗██████╔╝██║
  ╚═══╝  ╚══════╝╚═════╝ ╚═╝";

impl<T: Terminal> App<T> {
    /// Puts the about page in the text's place, as help is put.
    pub(super) fn show_about(&mut self) {
        let cols = self.about_cols();
        let text = about_text(VERSION, &self.drawable(self.settings.theme), cols);
        let shine = Shine {
            since: Some((self.clock)()),
            next: None,
            cols,
        };
        let view = TextView::view_led(page_buffer(&text));
        self.raise_aside(Aside::About(shine), view);
    }

    /// Lays the about page out again when the screen's columns for it
    /// changed. Its view keeps its place and its search, and the shine
    /// runs on.
    pub(super) fn relayout_about(&mut self) {
        let cols = self.about_cols();
        let Some(shine) = self.views.shine_mut().filter(|s| s.cols != cols) else {
            return;
        };
        let old = mem::replace(&mut shine.cols, cols);
        let buf = page_buffer(&about_text(
            VERSION,
            &self.drawable(self.settings.theme),
            cols,
        ));
        let v = &mut self.views.shown;
        // The cursor moves with its line's text, so it stays on the
        // match it landed on. Column 0 is in both layouts: change_text
        // would clamp the old column to the new line and scroll to it.
        let c = v.cursor();
        let col = (c.col + line_col(VERSION, cols, c.line))
            .saturating_sub(line_col(VERSION, old, c.line));
        v.set_cursor(Pos { col: 0, ..c });
        v.change_text(|b| *b = buf, &self.step);
        v.set_cursor(Pos { col, ..v.cursor() });
        if v.counts() {
            v.recount(&self.step);
        }
    }

    /// The columns the about page centers in: the screen's, or help's
    /// when it is wider.
    fn about_cols(&self) -> usize {
        let (w, _) = self.screen.size();
        // The scrollbar keeps its column over a page too.
        let w = w - usize::from(self.settings.scrollbar && w > 1);
        w.min(HELP_COLS)
    }

    /// Brightens the logo's cells on the shine's diagonals, and sets
    /// when it next moves: the next frame, or the next sweep's first
    /// during the pause. A logo cell is one drawn from the logo's place
    /// in the page: a style alone could be the text's too.
    pub(super) fn draw_shine(&mut self, g: &mut Grid) {
        let now = (self.clock)();
        let Some(shine) = self.views.shine_mut() else {
            return;
        };
        shine.next = None;
        let (Some(since), cols) = (shine.since, shine.cols) else {
            return;
        };
        let rows: Vec<usize> = LOGO.lines().map(|l| l.chars().count()).collect();
        // A diagonal is the column plus the row in the logo, so the
        // shine leans as / does.
        let last = rows.iter().enumerate().map(|(i, n)| i + n - 1).max();
        let sweep = last.unwrap_or(0) + 2 * BAND + 1;
        let frame = ((now - since).as_millis() / FRAME.as_millis()) as usize;
        let step = frame % (sweep + PAUSE);
        let wait = if step < sweep {
            1
        } else {
            sweep + PAUSE - step
        };
        shine.next = Some(since + FRAME * (frame + wait) as u32);
        if step >= sweep {
            return;
        }
        let logo = self.drawable(self.settings.theme)[Element::Separator];
        let at = logo_col(cols);
        let v = &mut self.views.shown;
        let shown = v.rows();
        // The middle runs from BAND before the first diagonal to BAND
        // past the last, so the band enters and leaves whole.
        let mid = step as isize - BAND as isize;
        for (x, y, c) in g.cells_mut() {
            if y >= shown || c.style != logo {
                continue;
            }
            let p = v.cell_pos(x, y);
            let Some(&n) = p.line.checked_sub(1).and_then(|i| rows.get(i)) else {
                continue;
            };
            if p.col < at || p.col >= at + n {
                continue;
            }
            let d = (p.col - at + p.line - 1) as isize;
            c.style = match (d - mid).unsigned_abs() {
                0..=1 => Style::default().bold(),
                d if d <= BAND => logo.bold(),
                _ => logo,
            };
        }
    }
}

/// The logo's first column, centered as a block in `cols`: its rows are
/// ragged.
fn logo_col(cols: usize) -> usize {
    let widest = LOGO.lines().map(|l| l.chars().count()).max().unwrap_or(0);
    cols.saturating_sub(widest) / 2
}

const URL: &str = "https://github.com/dlh/vedi";

/// The lines under the logo, after the name and version.
const LINES: [&str; 4] = [
    URL,
    "",
    "Copyright (C) 2026 Daniel Lee Harple",
    "GNU General Public License, version 3 only",
];

/// The first column of the about page's line `line` laid out in
/// `cols`: the logo's, the text's under it, or the changelog's, which
/// is not centered.
fn line_col(version: &str, cols: usize, line: usize) -> usize {
    if line > LOGO.lines().count() + 3 + LINES.len() {
        return 0;
    }
    let at = logo_col(cols);
    if (1..=LOGO.lines().count()).contains(&line) {
        return at;
    }
    let name = format!("vedi {version}");
    let widest = (LINES.into_iter().chain([name.as_str()]))
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(0);
    at.min(cols.saturating_sub(widest))
}

/// The logo centered in `cols` in the separators' style, and under its
/// left edge, or as near it as the widest line fits, the name in bold
/// with `version`, the project's page, underlined as a link, and the
/// license; then the changelog.
fn about_text(version: &str, theme: &Theme, cols: usize) -> String {
    head_text(version, theme, cols) + &changelog_text(CHANGELOG, theme)
}

fn head_text(version: &str, theme: &Theme, cols: usize) -> String {
    let logo = theme[Element::Separator];
    let pad = " ".repeat(logo_col(cols));
    let tpad = " ".repeat(line_col(version, cols, 0));
    let mut out = String::from("\n");
    for line in LOGO.lines() {
        out.push_str(&format!("{pad}{}\n", styled(logo, line)));
    }
    let name = styled(Style::default().bold(), "vedi");
    out.push_str(&format!("\n{tpad}{name} {version}\n\n"));
    for line in LINES {
        match line {
            "" => out.push('\n'),
            URL => {
                let text = styled(Style::default().with(Attrs::UNDERLINE), URL);
                out.push_str(&format!("{tpad}\x1b]8;;{URL}\x1b\\{text}\x1b]8;;\x1b\\\n"));
            }
            l => out.push_str(&format!("{tpad}{l}\n")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The logo in the separators' style, and under its left edge the
    /// name in bold and the page as an underlined link.
    #[test]
    fn about_text_layout() {
        let pad = " ".repeat(26);
        let logo: String = LOGO
            .lines()
            .map(|l| format!("{pad}\x1b[0;36m{l}\x1b[0m\n"))
            .collect();
        let want = [
            "\n".into(),
            logo,
            format!("\n{pad}\x1b[0;1mvedi\x1b[0m 1.2.3\n\n"),
            format!("{pad}\x1b]8;;{URL}\x1b\\\x1b[0;4m{URL}\x1b[0m\x1b]8;;\x1b\\\n\n"),
            format!("{pad}Copyright (C) 2026 Daniel Lee Harple\n"),
            format!("{pad}GNU General Public License, version 3 only\n"),
        ]
        .concat();
        assert_eq!(head_text("1.2.3", &Theme::default(), 80), want);
    }
}
