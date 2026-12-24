//! The key bindings shown in the text's place, laid out after less's
//! help, 80 columns wide whatever the screen.

use std::mem;

use crate::app::App;
use crate::app::text_view::TextView;
use crate::app::views::{Aside, Role};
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
        if self.return_to(Role::Help) {
            return;
        }
        let text = help_text(
            &self.bindings.keymap().help(),
            &self.drawable(self.settings.theme),
        );
        let view = TextView::view_led(page_buffer(&text));
        self.raise_aside(Aside::Help, view);
    }

    /// Lays out help again, if held, after the bindings or the colors
    /// changed under it; it keeps its place and its search.
    pub(super) fn refresh_help(&mut self) {
        let text = help_text(
            &self.bindings.keymap().help(),
            &self.drawable(self.settings.theme),
        );
        if let Some(v) = self.views.held_mut(Role::Help) {
            v.change_text(|b| *b = page_buffer(&text), &self.step);
            if v.counts() {
                v.recount(&self.step);
            }
        }
    }
}

/// `text` as a buffer, read in full.
pub(super) fn page_buffer(text: &str) -> Buffer {
    parts_buffer(&[text])
}

/// Each of `parts` as an input of one buffer, read in full.
pub(super) fn parts_buffer(parts: &[&str]) -> Buffer {
    let mut ix = Indexer::new();
    let mut buf = Buffer::new(Storage::Pieces(Vec::new()), false);
    for (k, text) in parts.iter().enumerate() {
        if k > 0 {
            buf.apply(Progress::Part {
                offset: ix.offset(),
            });
        }
        buf.apply(Progress::Data {
            chunk: Some(text.as_bytes().into()),
            indexed: ix.feed(text.as_bytes()),
        });
    }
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
    out.push_str(
        "      ⌃ ⌥ ⇧ ⌘ are Ctrl, Alt, Shift and Cmd: ⌃F is Ctrl+f in the config file.\n\n",
    );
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
pub(super) fn help_center(text: &str) -> String {
    let pad = HELP_COLS.saturating_sub(text.chars().count()) / 2;
    format!("{}{text}", " ".repeat(pad))
}

/// The modifiers in the order macOS writes them.
const MOD_GLYPHS: [(&str, &str); 4] = [
    ("Ctrl+", "⌃"),
    ("Alt+", "⌥"),
    ("Shift+", "⇧"),
    ("Cmd+", "⌘"),
];

/// A key's help name: its modifiers as [`MOD_GLYPHS`], in that order,
/// and a letter under them a capital, as ⌃F. An arrow key stays a word:
/// ← is a character a config can bind, and hard to type in a search.
pub(super) fn help_glyphs(name: &str) -> String {
    let mut key = name;
    let mut held = [false; MOD_GLYPHS.len()];
    while let Some((i, rest)) = MOD_GLYPHS
        .iter()
        .enumerate()
        .find_map(|(i, (word, _))| key.strip_prefix(word).map(|rest| (i, rest)))
    {
        held[i] = true;
        key = rest;
    }
    let glyphs: String = MOD_GLYPHS
        .iter()
        .zip(held)
        .filter_map(|(&(_, glyph), held)| held.then_some(glyph))
        .collect();
    if !glyphs.is_empty() && key.chars().count() == 1 {
        return glyphs + &key.to_uppercase();
    }
    glyphs + key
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
                        "Copy the selection and quit; with none, down a line, then on",
                    ),
                ],
            },
        ];
        let k = |key: &str| format!("\x1b[0;32m{key}\x1b[0m");
        let rule = format!(" \x1b[0;36m{}\x1b[0m\n", "━".repeat(78));
        let want = [
            format!("{}SUMMARY OF VEDI COMMANDS\n\n", " ".repeat(28)),
            "      ⌃ ⌥ ⇧ ⌘ are Ctrl, Alt, Shift and Cmd: ⌃F is Ctrl+f in the config file.\n\n"
                .into(),
            format!("  {}{}Show the key bindings.\n", k("h"), " ".repeat(20)),
            rule.clone(),
            format!("\n{}\x1b[0;1mMoving\x1b[0m\n\n", " ".repeat(37)),
            format!(
                "  {}  {}  {}{}Move the cursor.\n",
                k("Up"),
                k("Down"),
                k("j"),
                " ".repeat(10)
            ),
            format!(
                "  {}  {}  {}  {}  Copy the selection and quit; with none, down a line, then\n",
                k("⌃F"),
                k("⌥⇧Left"),
                k("⇧⌘G"),
                k("⌥<")
            ),
            format!("{}on.\n", " ".repeat(23)),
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
            ("Left", "Left"),
            ("←", "←"),
            ("Shift+Left", "⇧Left"),
            ("Shift+Tab", "⇧Tab"),
            ("Ctrl+f", "⌃F"),
            ("Ctrl+Left", "⌃Left"),
            ("Ctrl+Space", "⌃Space"),
            ("Alt+v", "⌥V"),
            ("Alt+<", "⌥<"),
            ("Cmd+c", "⌘C"),
            ("Cmd+Shift+g", "⇧⌘G"),
            ("Ctrl+Shift+Left", "⌃⇧Left"),
            ("Ctrl+Alt+Cmd+Shift+Up", "⌃⌥⇧⌘Up"),
            ("Up, Down at the prompt", "Up, Down at the prompt"),
        ];
        for (name, want) in tests {
            assert_eq!(help_glyphs(name), want, "{name}");
        }
    }
}
