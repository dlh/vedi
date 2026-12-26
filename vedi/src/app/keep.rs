//! What vedi prints to stdout once it quits:
//! keep_view_on_quit's view, or print_and_quit's selection, in color as
//! color_on_quit says.

use std::ops::{Deref, Range};

use crate::app::text_view::{Selection, Shown};
use crate::app::{App, Flow};
use crate::input::setting::ColorOnQuit;
use crate::text::ansi::{Printer, ViewStyle};
use crate::text::buffer::{Line, Pos};
use crate::view::charset::Charset;
use crate::view::screen::Terminal;

impl<T: Terminal> App<T> {
    /// What to print to stdout once the terminal is put back: what
    /// print_and_quit took, else with keep_view_on_quit the view.
    pub fn kept_view(&mut self) -> Option<Vec<u8>> {
        if let Some(text) = self.printing.take() {
            return Some(text);
        }
        // With --about there is no text to keep.
        (self.settings.keep_view_on_quit && !self.about_only).then(|| self.view_text())
    }

    /// Quits to print the selection, or with none the view.
    pub(super) fn print_and_quit(&mut self) -> Flow {
        let style = self.print_style();
        let charset = self.settings.charset();
        let text = match self.views.shown.selection() {
            Some(sel) => {
                let lines = sel.start.line..sel.start.line + sel.lines();
                printed(|i| self.shown_line(i), sel, lines, style, charset)
            }
            None => self.view_text(),
        };
        self.printing = Some(text);
        Flow::Quit
    }

    /// The view's style, or without colors or links: under `Raw` a
    /// decoded line is the chars shown, as copy sends them.
    fn print_style(&self) -> ViewStyle {
        let color = match self.settings.color_on_quit {
            ColorOnQuit::Auto => self.stdout_tty,
            ColorOnQuit::Always => true,
            ColorOnQuit::Never => false,
        };
        if color {
            self.settings.view_style
        } else {
            ViewStyle::Raw
        }
    }

    /// The text rows in view, printable: from the first row's start to
    /// the last row's end, wrapped rows joined, no status line, numbers
    /// or markers.
    fn view_text(&mut self) -> Vec<u8> {
        let style = self.print_style();
        let charset = self.settings.charset();
        let v = &mut self.views.shown;
        // Each stretch of rows that follow on in the text, pinned lines
        // apart from the rest, and whether its last row ends its line.
        let mut stretches: Vec<(Selection, bool)> = Vec::new();
        let mut rows = v.shown_rows();
        while let Some(row) = rows.next(v) {
            let Shown::Text(r) = row else { continue };
            let seg = r.segment();
            let start = Pos {
                line: r.line,
                col: seg.start,
            };
            let end = Pos {
                line: r.line,
                col: seg.end,
            };
            let ends_line = r.seg + 1 == r.ln.segments().len();
            match stretches.last_mut() {
                Some((s, ended))
                    if start == s.end
                        || (*ended && start.line == s.end.line + 1 && start.col == 0) =>
                {
                    (s.end, *ended) = (end, ends_line);
                }
                _ => stretches.push((
                    Selection {
                        start,
                        end,
                        newline: false,
                        block: None,
                    },
                    ends_line,
                )),
            }
        }
        let line = |i| self.shown_line(i);
        stretches
            .into_iter()
            .flat_map(|(s, _)| printed(line, s, s.start.line..s.end.line + 1, style, charset))
            .collect()
    }
}

/// Lines `lines` of `sel`, as `line` gives them, each as `style` shows
/// it and `Printer` lets it reach a terminal in `charset`, then a
/// newline. Filtered a line at a time: a `\r` the text ends on would
/// otherwise read as part of the newline after it, not as the ^M the
/// pager draws.
fn printed<L: Deref<Target = Line>>(
    line: impl Fn(usize) -> L,
    sel: Selection,
    lines: Range<usize>,
    style: ViewStyle,
    charset: Charset,
) -> Vec<u8> {
    let mut p = Printer::new(style, charset);
    let (mut out, mut raw, mut line_out) = (Vec::new(), Vec::new(), Vec::new());
    for li in lines {
        let n = line(li).text.len();
        let one = Selection {
            start: if li == sel.start.line {
                sel.start
            } else {
                Pos { line: li, col: 0 }
            },
            end: if li == sel.end.line {
                sel.end
            } else {
                Pos { line: li, col: n }
            },
            newline: false,
            block: sel.block,
        };
        raw.clear();
        one.shown_of(&line, style, &mut raw);
        p.line(&raw, &mut line_out);
        out.extend_from_slice(&line_out);
        out.push(b'\n');
    }
    p.end(&mut line_out);
    out.extend_from_slice(&line_out);
    out
}
