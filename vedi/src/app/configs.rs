//! The built-in configs, shown as text views so selecting, copying and
//! :write work there. Previewing a theme leaves the settings unchanged.

use crate::app::help::{help_center, parts_buffer, styled};
use crate::app::text_view::{Motion, Start, TextView};
use crate::app::views::{Aside, Role};
use crate::app::{App, Flow};
use crate::input::builtin::{self, BUILTINS, BuiltinConfig, Kind};
use crate::text::buffer::Pos;
use crate::view::screen::Terminal;
use crate::view::style::{Element, Style, Theme};

/// A built-in config shown, and for a theme, the colors to preview.
pub(super) struct ConfigFile {
    pub(super) file: &'static BuiltinConfig,
    pub(super) preview: Option<Theme>,
}

impl<T: Terminal> App<T> {
    /// Shows the index, returning to it if already open.
    pub(super) fn show_configs(&mut self) {
        if !self.return_to(Role::ConfigIndex) {
            let (text, first) = index_text();
            self.raise_config_view(Aside::ConfigIndex, &[&text]);
            self.views.shown.go(
                Motion::To(Pos {
                    line: first,
                    col: 0,
                }),
                false,
            );
        }
    }

    /// `words` is a config's name, such as `nord`, or the line that
    /// selects it, such as `keys vim`.
    pub(super) fn open_named(&mut self, words: &[&str]) -> Result<Flow, String> {
        let b = match words {
            [name] => builtin::named(name),
            [verb, name] => builtin::find(verb, name),
            _ => None,
        };
        let b = b.ok_or_else(|| format!("unknown config {:?}", words.join(" ")))?;
        Ok(self.open_config_file(b))
    }

    fn open_config_file(&mut self, b: &'static BuiltinConfig) -> Flow {
        let theme = b.kind == Kind::Theme;
        let preview = theme.then(|| self.settings.theme_of(b.name));
        let src = match (theme, b.name) {
            (true, "default") => self.default_colors(),
            _ => b.src.to_string(),
        };
        // A separate input, so the rule between line and file is drawn,
        // not text: it is never copied or written.
        let line = format!("{}\n\n", b.line());
        let file = format!("\n{}", file_text(&src, self.settings.truecolor));
        // raise would also drop the index if it is over a held file.
        self.views.take_under(Role::ConfigFile);
        self.raise_config_view(
            Aside::ConfigFile(ConfigFile { file: b, preview }),
            &[&line, &file],
        );
        Flow::Continue
    }

    /// The text shown for `theme default`, which has no file: the mixed
    /// colors, when known, and the preset styles.
    fn default_colors(&self) -> String {
        let mut out = String::from(
            "# Alternatives: copy one block; with both, the last wins.\n\n\
             # default_colors mixed\n#\n",
        );
        match self.settings.mixed {
            Some(m) => {
                out.push_str("# The default. From this terminal's colors.\n\n");
                out.push_str(&color_lines(&m));
            }
            None => out.push_str(
                "# The default. From the terminal's colors, but this one does not\n\
                 # report them, so vedi uses the preset styles below.\n",
            ),
        }
        out.push_str("\n# default_colors palette\n#\n# Preset styles in the 16 ANSI colors.\n\n");
        out.push_str(&color_lines(&Theme::default()));
        out
    }

    /// The colors to draw in: a previewed theme's, else the settings'.
    pub(super) fn theme(&self) -> Theme {
        match self.views.config_file() {
            Some(ConfigFile {
                preview: Some(t), ..
            }) => self.drawable(*t),
            _ => self.drawable(self.settings.theme),
        }
    }

    /// `t` as the terminal can draw it: without 24-bit color, a 24-bit
    /// color of vedi's own is the nearest of the palette's. The text's
    /// colors are sent as they came.
    pub(super) fn drawable(&self, t: Theme) -> Theme {
        if self.settings.truecolor {
            t
        } else {
            t.in_256()
        }
    }

    /// Enter in the index: opens the config on the cursor's row.
    pub(super) fn open_config_file_at_cursor(&mut self) -> Flow {
        let v = &self.views.shown;
        let mut text = Vec::new();
        v.buf().text(v.cursor().line, &mut text);
        let row: String = text.into_iter().collect();
        match BUILTINS.iter().find(|b| b.line() == row) {
            Some(b) => self.open_config_file(b),
            None => Flow::Continue,
        }
    }

    /// [ and ] in a config: opens the previous or next; stops at the ends.
    pub(super) fn step_config_file(&mut self, next: bool) -> Flow {
        let Some(c) = self.views.config_file() else {
            return Flow::Continue;
        };
        let at = BUILTINS.iter().position(|b| b == c.file);
        let to = at.and_then(|i| {
            if next {
                i.checked_add(1)
            } else {
                i.checked_sub(1)
            }
        });
        match to.and_then(|i| BUILTINS.get(i)) {
            Some(b) => self.open_config_file(b),
            None => Flow::Continue,
        }
    }

    fn raise_config_view(&mut self, aside: Aside, parts: &[&str]) {
        let geom = self.geometry_for(aside.role());
        let view = TextView::new(parts_buffer(parts), Start::default(), geom);
        self.raise_aside(aside, view);
    }
}

/// The index, and the line of its first config. A config's row is only
/// the line that selects it, so it copies as config or runs after :.
fn index_text() -> (String, usize) {
    let mut out = format!("{}\n\n", help_center("BUILT-IN CONFIG FILES"));
    for note in [
        "Enter opens a file, [ and ] step through them, Esc goes back, q closes.",
        "To use one, put its line in vedi.conf, or type it after :.",
    ] {
        out.push_str(&help_center(note));
        out.push('\n');
    }
    let mut group = None;
    let mut first = None;
    for b in BUILTINS {
        if group != Some(b.kind) {
            group = Some(b.kind);
            let heading = match b.kind {
                Kind::Keys => "Keys",
                Kind::Theme => "Themes",
            };
            out.push_str(&format!(
                "\n{}\n\n",
                styled(Style::default().bold(), heading)
            ));
        }
        first.get_or_insert(out.matches('\n').count());
        out.push_str(&format!("{}\n", b.line()));
    }
    (out, first.unwrap_or_default())
}

/// A color line per element, aligned as in the theme files.
fn color_lines(t: &Theme) -> String {
    Element::ALL
        .iter()
        .map(|&e| format!("color {:<15} {}\n", e.name(), t[e]))
        .collect()
}

/// `src` with each color line's element drawn in its style.
fn file_text(src: &str, truecolor: bool) -> String {
    let mut out = String::new();
    for line in src.lines() {
        out.push_str(&swatch(line, truecolor).unwrap_or_else(|| line.to_string()));
        out.push('\n');
    }
    out
}

/// `line` with its element in the style it sets; `None` unless it is a
/// color line.
fn swatch(line: &str, truecolor: bool) -> Option<String> {
    let rest = line.strip_prefix("color")?;
    let at = rest
        .find(|c: char| !c.is_whitespace())
        .filter(|&at| at > 0)?;
    let (pad, rest) = rest.split_at(at);
    let (element, style) = rest.split_once(char::is_whitespace)?;
    let st: Style = style.trim().parse().ok()?;
    let st = if truecolor { st } else { st.in_256() };
    Some(format!(
        "color{pad}{}{}",
        styled(st, element),
        &rest[element.len()..]
    ))
}
