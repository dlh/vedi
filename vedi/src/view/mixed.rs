//! The default theme mixed from the terminal's own colors, so the
//! pager's greys sit between its background and foreground in any
//! terminal theme.

use super::style::{Color, Element, Style, Theme};

pub type Rgb = [u8; 3];

/// The colors a terminal said it draws with.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct TermColors {
    pub fg: Option<Rgb>,
    pub bg: Option<Rgb>,
    /// The palette's first 16, which the terminal's theme sets. The note
    /// and error are tinted with its green and red.
    pub palette: Palette,
}

/// The first 16 palette colors, each where the terminal said it.
pub type Palette = [Option<Rgb>; 16];

/// Whether a background is light, by luma.
fn is_light([r, g, b]: Rgb) -> bool {
    0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b) > 127.5
}

/// `a` taken `t` of the way to `b`.
fn mix(a: Rgb, b: Rgb, t: f64) -> Color {
    let at = |i: usize| {
        let (a, b) = (f64::from(a[i]), f64::from(b[i]));
        (a + (b - a) * t).round() as u8
    };
    Color::Rgb(at(0), at(1), at(2))
}

fn rgb([r, g, b]: Rgb) -> Color {
    Color::Rgb(r, g, b)
}

impl Theme {
    /// The theme mixed from `c`, if it has a foreground and a
    /// background: greys between the two, and the palette's accents, the
    /// bright ones on a dark background, where the base ones read dim.
    pub fn mixed(c: &TermColors) -> Option<Theme> {
        let (fg, bg) = (c.fg?, c.bg?);
        let light = is_light(bg);
        let grey = |t| mix(bg, fg, t);
        let accent = |n: u8| Color::Palette(if light { n } else { n + 8 });
        // Text on an accent: the darker of the two, as the accents are
        // bright on a dark background and mid-tones on a light one.
        let ink = rgb(if light { fg } else { bg });
        // Red or green tinted behind the text; whole when the terminal did
        // not say it.
        let tint = |c: Option<Rgb>, n, t| match c {
            Some(c) => Style::default().fg(rgb(fg)).bg(mix(bg, c, t)),
            None => Style::default().fg(ink).bg(Color::Palette(n)),
        };
        let status = grey(if light { 0.12 } else { 0.15 });
        let plain = Style::default();
        let mut t = Theme::default();
        for e in Element::ALL {
            t[e] = match e {
                Element::Selection => plain.bg(grey(0.22)),
                Element::Match => plain.fg(ink).bg(accent(3)),
                Element::CurrentMatch => plain.fg(ink).bg(accent(5)).bold(),
                Element::Hint => plain.fg(ink).bg(accent(6)).bold(),
                Element::Note => tint(c.palette[2], 2, if light { 0.35 } else { 0.4 }),
                Element::Error => tint(c.palette[1], 1, if light { 0.45 } else { 0.5 }),
                Element::Status => plain.fg(rgb(fg)).bg(status),
                Element::EdgeMarker => plain.fg(grey(0.55)).bg(status),
                Element::Control => plain.fg(accent(5)).bg(status),
                Element::Guide => plain.fg(grey(0.3)),
                Element::Separator => plain.fg(accent(4)),
                Element::SeparatorName => t[e],
                Element::LineNumber => plain.fg(grey(0.4)),
                Element::HelpKey => plain.fg(accent(2)),
                Element::ScrollbarTrack => plain.bg(grey(0.07)),
                Element::ScrollbarThumb => plain.bg(grey(0.25)),
                Element::ScrollbarThumbHeld => plain.bg(grey(0.4)),
                Element::ScrollbarMatch => plain.fg(accent(3)),
                Element::ScrollbarMark => plain.fg(accent(6)),
                Element::ScrollbarCursor => plain.fg(accent(5)),
                Element::ScrollbarSelection => plain.fg(grey(0.7)),
                Element::ScrollbarCursorMark => plain.fg(ink).bg(accent(5)).bold(),
            };
        }
        Some(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light() {
        assert!(!is_light([0, 0, 0]));
        assert!(is_light([255, 255, 255]));
        assert!(!is_light([127, 127, 127]));
        assert!(is_light([0, 255, 0]), "green outweighs");
    }

    /// Greys between background and foreground; the accents bright on a
    /// dark background and base on a light one, under the darker of the
    /// two; red and green tinted when said, whole when not.
    #[test]
    fn mixed() {
        let (black, white) = ([0, 0, 0], [255, 255, 255]);
        let none = TermColors::default();
        assert_eq!(Theme::mixed(&none), None);
        assert_eq!(
            Theme::mixed(&TermColors {
                bg: Some(black),
                ..none
            }),
            None
        );

        let dark = TermColors {
            fg: Some([200, 200, 200]),
            bg: Some(black),
            palette: std::array::from_fn(|n| (n == 1).then_some([200, 0, 0])),
        };
        let t = Theme::mixed(&dark).unwrap();
        let plain = Style::default();
        assert_eq!(t[Element::Selection], plain.bg(Color::Rgb(44, 44, 44)));
        assert_eq!(
            t[Element::Status],
            plain
                .fg(Color::Rgb(200, 200, 200))
                .bg(Color::Rgb(30, 30, 30))
        );
        let ink = Color::Rgb(0, 0, 0);
        assert_eq!(t[Element::Match], plain.fg(ink).bg(Color::Palette(11)));
        assert_eq!(
            t[Element::Error],
            plain
                .fg(Color::Rgb(200, 200, 200))
                .bg(Color::Rgb(100, 0, 0))
        );
        assert_eq!(t[Element::Note], plain.fg(ink).bg(Color::Palette(2)));
        assert_eq!(
            t[Element::SeparatorName],
            Theme::default()[Element::SeparatorName]
        );

        let light = TermColors {
            fg: Some([0, 0, 0]),
            bg: Some(white),
            ..none
        };
        let t = Theme::mixed(&light).unwrap();
        assert_eq!(t[Element::Match], plain.fg(ink).bg(Color::Palette(3)));
        assert_eq!(t[Element::Guide], plain.fg(Color::Rgb(179, 179, 179)));
    }
}
