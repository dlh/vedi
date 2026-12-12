//! The key bindings shown in the text's place, laid out after less's
//! help, 80 columns wide whatever the screen.

use std::mem;

use crate::app::text_view::TextView;
use crate::app::views::Role;
use crate::app::{App, Flow};
use crate::input::action::{Action, Command};
use crate::input::help::Section;
use crate::text::buffer::{Buffer, Progress, Storage};
use crate::text::index::Indexer;
use crate::view::render::sgr;
use crate::view::screen::Terminal;
use crate::view::style::{Element, Style, Theme};

/// How wide the help is laid out, whatever the screen: less's help is
/// likewise fixed. A narrower screen cuts it at the edge and scrolls
/// sideways.
pub(super) const HELP_COLS: usize = 80;

impl<T: Terminal> App<T> {
    /// Puts the bindings in the text's place, as a view-led text view
    /// of their own, so drawing, scrolling and searching are the text's.
    /// The search starts over: help's is its own.
    pub(super) fn show_help(&mut self) {
        let text = help_text(&self.keys.help(), &self.settings.theme);
        self.show_page(Role::Help, &text);
    }

    /// Shows `text` as a page of `role`, view-led, over the text.
    pub(super) fn show_page(&mut self, role: Role, text: &str) {
        self.end_drag();
        self.views
            .raise(role, TextView::view_led(page_buffer(text)));
        self.sync_view();
    }

    /// Puts the text back as it was. Its view is laid out for the
    /// screen as it is now at the next draw: a cursor that was on screen
    /// stays on screen, one scrolled off stays off.
    pub(super) fn hide_page(&mut self) {
        let role = self.views.role();
        if role.is_page() {
            self.views.lower(role);
        }
    }

    /// Scrolls a page by a motion and searches it by the search keys,
    /// as the text's keys do on a view-led view; any other key
    /// returns. The search is the text's: its pattern, direction and
    /// highlight carry over, as less's do. Clearing a highlight stays,
    /// so a search can be dropped without leaving. About opens over
    /// help, which a key then returns to.
    pub(super) fn page_key(&mut self, cmd: Option<Command>) -> Flow {
        let highlit = self.views.shown.highlight();
        let help = self.views.role() == Role::Help;
        let stays = |c: &Command| {
            matches!(
                c.action,
                Action::Search | Action::SearchBack | Action::SearchNext | Action::SearchPrev
            ) || (c.action == Action::ClearSelection && highlit)
                || (c.action == Action::About && help)
                || (c.action.is_movement()
                    && !c.extend
                    && !matches!(
                        c.action,
                        Action::GotoMark | Action::PrevMark | Action::NextMark
                    ))
        };
        match cmd {
            Some(c) if stays(&c) => self.view_key(c),
            _ => {
                self.hide_page();
                Flow::Continue
            }
        }
    }
}

/// `text` as a buffer, read in full.
pub(super) fn page_buffer(text: &str) -> Buffer {
    let mut ix = Indexer::new();
    let mut buf = Buffer::new(Storage::Memory(Vec::new()), false);
    buf.apply(Progress::Data {
        chunk: Some(text.as_bytes().into()),
        indexed: ix.feed(text.as_bytes()),
    });
    buf.apply(Progress::Data {
        chunk: None,
        indexed: ix.finish(),
    });
    buf.apply(Progress::Done {
        err: None,
        trailing_newline: true,
    });
    buf
}

/// Lays out the help screen as text: a centered title, a note on the
/// modifier glyphs, the first section's rows with no heading, then each
/// section's name centered in bold between rules in the separators'
/// style. Rows are indented two, the keys in the help_key style two
/// spaces apart in a column as wide as the widest list but at most half
/// the room, the doc beside with a period;
/// a list or a doc wider than its column continues on the next line, in
/// its column, and a key wider than the column has a line to itself.
fn help_text(secs: &[Section], theme: &Theme) -> String {
    let key = theme[Element::HelpKey];
    let glyphs = |keys: &[String]| -> Vec<String> { keys.iter().map(|k| help_glyphs(k)).collect() };
    let keyw = secs
        .iter()
        .flat_map(|s| &s.rows)
        .map(|r| glyphs(&r.keys).join("  ").chars().count())
        .max()
        .unwrap_or(0)
        .min((HELP_COLS - 4) / 2);
    let docw = HELP_COLS - 4 - keyw;
    let rule = rule(theme);
    let mut out = format!("{}\n\n", help_center("SUMMARY OF VEDI COMMANDS"));
    out.push_str("      ⌃ ⌥ ⌘ are Ctrl, Alt and Cmd: ⌃F is Ctrl+f in the config file.\n\n");
    for (i, s) in secs.iter().enumerate() {
        if i > 0 {
            out.push_str(&rule);
        }
        if !s.name.is_empty() {
            let pad = help_center(&s.name).len() - s.name.len();
            let name = styled(Style::default().bold(), &s.name);
            out.push_str(&format!("\n{}{name}\n\n", " ".repeat(pad)));
        }
        if !s.note.is_empty() {
            out.push_str(&format!("{}\n\n", help_center(&s.note)));
        }
        for r in &s.rows {
            let kl = wrap_words(&glyphs(&r.keys), "  ", keyw);
            let doc: Vec<String> = format!("{}.", r.doc)
                .split_whitespace()
                .map(String::from)
                .collect();
            let dl = wrap_words(&doc, " ", docw);
            for j in 0..kl.len().max(dl.len()) {
                let k = kl.get(j).map_or("", String::as_str);
                let d = dl.get(j).map_or("", String::as_str);
                let pad = " ".repeat(keyw.saturating_sub(k.chars().count()));
                // A key name has no double space: the list's separator.
                let k = match k {
                    "" => String::new(),
                    k => k
                        .split("  ")
                        .map(|w| styled(key, w))
                        .collect::<Vec<_>>()
                        .join("  "),
                };
                let line = format!("  {k}{pad}  {d}");
                out.push_str(line.trim_end_matches(' '));
                out.push('\n');
            }
        }
    }
    out
}

/// `text` in `st`, as SGR, then a reset.
pub(super) fn styled(st: Style, text: &str) -> String {
    let mut out = Vec::new();
    sgr(&mut out, st);
    out.extend_from_slice(text.as_bytes());
    out.extend_from_slice(b"\x1b[0m");
    String::from_utf8(out).expect("SGR is ASCII")
}

pub(super) fn rule(theme: &Theme) -> String {
    let line = styled(theme[Element::Separator], &"━".repeat(HELP_COLS - 2));
    format!(" {line}\n")
}

/// Centers `text` in `HELP_COLS`.
fn help_center(text: &str) -> String {
    let pad = HELP_COLS.saturating_sub(text.chars().count()) / 2;
    format!("{}{text}", " ".repeat(pad))
}

/// A key's help name: Ctrl+, Alt+ and Cmd+ as ⌃ ⌥ ⌘, and a letter
/// under them a capital, as ⌃F.
fn help_glyphs(name: &str) -> String {
    let mut glyphs = String::new();
    let mut name = name;
    let mut again = true;
    while again {
        again = false;
        for (word, glyph) in [("Ctrl+", "⌃"), ("Alt+", "⌥"), ("Cmd+", "⌘")] {
            if let Some(rest) = name.strip_prefix(word) {
                glyphs.push_str(glyph);
                name = rest;
                again = true;
            }
        }
    }
    let key = name.strip_prefix("Shift+").unwrap_or(name);
    if !glyphs.is_empty() && key.chars().count() == 1 {
        return format!(
            "{glyphs}{}",
            name.to_uppercase().replacen("SHIFT+", "Shift+", 1)
        );
    }
    format!("{glyphs}{name}")
}

/// Joins `words` with `sep` into lines of at most `width` chars; a word
/// wider than that gets a line of its own.
fn wrap_words(words: &[String], sep: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for w in words {
        if line.is_empty() {
            line = w.clone();
        } else if line.chars().count() + sep.chars().count() + w.chars().count() <= width {
            line.push_str(sep);
            line.push_str(w);
        } else {
            lines.push(mem::replace(&mut line, w.clone()));
        }
    }
    lines.push(line);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::help::Row;

    fn row(keys: &[&str], doc: &str) -> Row {
        Row {
            keys: keys.iter().map(|k| k.to_string()).collect(),
            doc: doc.to_string(),
        }
    }

    /// The layout of less's help, 80 columns wide whatever the screen,
    /// with the keys in their style and the headings bold.
    #[test]
    fn help_text_layout() {
        let secs = [
            Section {
                name: String::new(),
                note: String::new(),
                rows: vec![row(&["h"], "Show the key bindings")],
            },
            Section {
                name: "Moving".into(),
                note: String::new(),
                rows: vec![
                    row(&["Up", "Down", "j"], "Move the cursor"),
                    row(
                        &["Ctrl+f", "Alt+Shift+Left", "Cmd+Shift+g", "Alt+<"],
                        "Copy the selection and quit; with none, down a line",
                    ),
                ],
            },
        ];
        let k = |key: &str| format!("\x1b[0;32m{key}\x1b[0m");
        let rule = format!(" \x1b[0;36m{}\x1b[0m\n", "━".repeat(78));
        let want = [
            format!("{}SUMMARY OF VEDI COMMANDS\n\n", " ".repeat(28)),
            "      ⌃ ⌥ ⌘ are Ctrl, Alt and Cmd: ⌃F is Ctrl+f in the config file.\n\n".into(),
            format!("  {}{}Show the key bindings.\n", k("h"), " ".repeat(30)),
            rule.clone(),
            format!("\n{}\x1b[0;1mMoving\x1b[0m\n\n", " ".repeat(37)),
            format!(
                "  {}  {}  {}{}Move the cursor.\n",
                k("Up"),
                k("Down"),
                k("j"),
                " ".repeat(20)
            ),
            format!(
                "  {}  {}  {}  {}  Copy the selection and quit; with none, down a\n",
                k("⌃F"),
                k("⌥Shift+Left"),
                k("⌘Shift+G"),
                k("⌥<")
            ),
            format!("{}line.\n", " ".repeat(33)),
        ]
        .concat();
        assert_eq!(help_text(&secs, &Theme::default()), want);
    }

    #[test]
    fn glyphs() {
        let tests = [
            ("j", "j"),
            ("G", "G"),
            ("Space", "Space"),
            ("Shift+Left", "Shift+Left"),
            ("Ctrl+f", "⌃F"),
            ("Ctrl+Left", "⌃Left"),
            ("Ctrl+Space", "⌃Space"),
            ("Alt+v", "⌥V"),
            ("Alt+<", "⌥<"),
            ("Cmd+c", "⌘C"),
            ("Cmd+Shift+g", "⌘Shift+G"),
            ("Ctrl+Shift+Left", "⌃Shift+Left"),
            ("Ctrl+Alt+Cmd+Shift+Up", "⌃⌥⌘Shift+Up"),
            ("Up, Down at the prompt", "Up, Down at the prompt"),
        ];
        for (name, want) in tests {
            assert_eq!(help_glyphs(name), want, "{name}");
        }
    }
}
