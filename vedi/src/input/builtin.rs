//! The built-in configs: the values of the keys and theme settings.

use crate::input::config::{self, Config};
use crate::input::keymap::{Binding, DEFAULTS};
use crate::view::style::Theme;

/// The setting that selects a built-in config.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Keys,
    Theme,
}

impl Kind {
    /// The setting's name.
    pub fn verb(self) -> &'static str {
        match self {
            Kind::Keys => "keys",
            Kind::Theme => "theme",
        }
    }
}

/// A built-in config, selected by `kind`'s setting set to `name`.
#[derive(Debug, PartialEq, Eq)]
pub struct BuiltinConfig {
    pub kind: Kind,
    pub name: &'static str,
    pub src: &'static str,
}

impl BuiltinConfig {
    /// The config line that selects it.
    pub fn line(&self) -> String {
        format!("{} {}", self.kind.verb(), self.name)
    }

    fn parse(&self) -> Config {
        config::parse(self.name, self.src).expect("built in")
    }
}

macro_rules! builtins {
    ($($kind:ident $dir:literal $values:ident $default:expr, [$($name:literal),* $(,)?]),* $(,)?) => {
        $(
            /// What the setting takes: default, for none, then each config.
            pub const $values: &[&str] = &["default", $($name),*];
        )*
        /// In the order `:configs` lists them, each setting's default
        /// first.
        pub const BUILTINS: &[BuiltinConfig] = &[$(
            BuiltinConfig {
                kind: Kind::$kind,
                name: "default",
                src: $default,
            },
            $(BuiltinConfig {
                kind: Kind::$kind,
                name: $name,
                src: include_str!(concat!("builtin/", $dir, "/", $name, ".conf")),
            }),*
        ),*];
    };
}

builtins![
    Keys "keys" KEYS DEFAULTS, ["vim", "emacs"],
    // No file holds the default colors: :configs writes them out.
    Theme "themes" THEMES "", [
        "catppuccin-latte",
        "catppuccin-mocha",
        "dracula",
        "gruvbox-dark",
        "mono",
        "nord",
        "solarized-dark",
        "solarized-light",
        "vedi",
    ],
];

/// The colors theme `name` sets; `None` for the default.
pub fn theme(name: &str) -> Option<Theme> {
    get(Kind::Theme, name).map(|b| b.parse().settings.theme)
}

/// The maps keys `name` lays over the defaults; `None` for the default.
pub fn keys(name: &str) -> Option<Vec<Binding>> {
    get(Kind::Keys, name).map(|b| b.parse().maps.lines)
}

fn get(kind: Kind, name: &str) -> Option<&'static BuiltinConfig> {
    BUILTINS
        .iter()
        .find(|b| b.kind == kind && b.name == name && name != "default")
}

/// The config the line `verb name` selects, default included.
pub fn find(verb: &str, name: &str) -> Option<&'static BuiltinConfig> {
    BUILTINS
        .iter()
        .find(|b| b.kind.verb() == verb && b.name == name)
}

/// The config named `name`, of either setting; never a default, which
/// both have.
pub fn named(name: &str) -> Option<&'static BuiltinConfig> {
    BUILTINS
        .iter()
        .find(|b| b.name == name && name != "default")
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;
    use crate::view::style::{Color, Element};

    /// Each file under input/builtin is built in and parses, and each
    /// theme sets every element.
    #[test]
    fn builtins() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/input/builtin");
        let mut names = Vec::new();
        for dir in fs::read_dir(&root).unwrap() {
            let dir = dir.unwrap().path();
            let kind = dir.file_name().unwrap().to_str().unwrap().to_string();
            for entry in fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                let stem = path.file_stem().unwrap().to_str().unwrap();
                names.push(format!("{kind}/{stem}"));
            }
        }
        names.sort();
        let dir = |kind| match kind {
            Kind::Keys => "keys",
            Kind::Theme => "themes",
        };
        let mut built: Vec<String> = BUILTINS
            .iter()
            .filter(|b| b.name != "default")
            .map(|b| format!("{}/{}", dir(b.kind), b.name))
            .collect();
        built.sort();
        assert_eq!(built, names, "BUILTINS lists each file under input/builtin");
        let mut unique: Vec<&str> = BUILTINS
            .iter()
            .map(|b| b.name)
            .filter(|&n| n != "default")
            .collect();
        unique.sort();
        unique.dedup();
        assert_eq!(
            unique.len(),
            BUILTINS.len() - 2,
            ":configs takes a name alone"
        );
        for b in BUILTINS {
            let c = b.parse();
            let only = match b.kind {
                Kind::Keys => "map ",
                Kind::Theme => "color ",
            };
            for line in b
                .src
                .lines()
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
            {
                assert!(line.starts_with(only), "{}: {line}", b.name);
            }
            if b.kind == Kind::Keys {
                assert!(!c.maps.lines.is_empty(), "{} binds nothing", b.name);
                continue;
            }
            if b.name == "default" {
                assert_eq!(c, Config::default(), "the default theme sets nothing");
                continue;
            }
            for e in Element::ALL {
                let line = format!("color {} ", e.name());
                assert!(b.src.contains(&line), "{}: no {}", b.name, e.name());
            }
        }
    }

    /// Each shipped theme's scrollbar thumb stands out from its track,
    /// held or not, and each glyph from all three: no glyph takes the
    /// held thumb's color. Catppuccin Latte's yellow, a mid-tone, bounds
    /// the glyphs' floor.
    #[test]
    fn themes_scrollbar_contrast() {
        fn lum(c: Color) -> Option<f64> {
            let Color::Rgb(r, g, b) = c else {
                return None;
            };
            let lin = |v: u8| {
                let v = f64::from(v) / 255.0;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            Some(0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b))
        }
        let ratio = |a: f64, b: f64| (a.max(b) + 0.05) / (a.min(b) + 0.05);
        for name in &THEMES[1..] {
            let t = theme(name).unwrap();
            let bg = |e: Element| lum(t[e].bg);
            let (Some(track), Some(thumb), Some(held)) = (
                bg(Element::ScrollbarTrack),
                bg(Element::ScrollbarThumb),
                bg(Element::ScrollbarThumbHeld),
            ) else {
                continue;
            };
            assert!(ratio(thumb, track) >= 1.4, "{name}: thumb on track");
            assert!(ratio(held, thumb) >= 1.15, "{name}: held on thumb");
            for glyph in [
                Element::ScrollbarMatch,
                Element::ScrollbarMark,
                Element::ScrollbarCursor,
                Element::ScrollbarSelection,
            ] {
                let fg = lum(t[glyph].fg).unwrap();
                for under in [track, thumb, held] {
                    let r = ratio(fg, under);
                    assert!(r >= 1.2, "{name}: {}: {r:.2}", glyph.name());
                }
            }
        }
    }
}
