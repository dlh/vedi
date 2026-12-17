use std::fmt;
use std::ops::{BitOr, Index, IndexMut};
use std::str::FromStr;
use std::sync::OnceLock;

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
pub enum Color {
    /// The terminal's own foreground or background.
    #[default]
    Default,
    Palette(u8),
    Rgb(u8, u8, u8),
}

impl Color {
    /// The color's red, green and blue, where vedi knows them: the
    /// terminal's theme sets the default, and the palette's first 16,
    /// which are those `first16` holds.
    fn rgb(self, first16: &[Option<[u8; 3]>; 16]) -> Option<[u8; 3]> {
        // xterm's 6x6x6 cube and its 24 greys, as terminals keep them.
        let cube = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
        match self {
            Color::Rgb(r, g, b) => Some([r, g, b]),
            Color::Palette(n @ ..16) => first16[usize::from(n)],
            Color::Palette(n @ 16..232) => {
                let n = n - 16;
                Some([cube(n / 36), cube(n / 6 % 6), cube(n % 6)])
            }
            Color::Palette(n @ 232..) => Some([8 + 10 * (n - 232); 3]),
            Color::Default => None,
        }
    }

    /// Whether the terminal draws this and `other` as one color: 196 and
    /// #ff0000 are.
    pub fn same_as(self, other: Color, first16: &[Option<[u8; 3]>; 16]) -> bool {
        let known = self.rgb(first16).zip(other.rgb(first16));
        self == other || known.is_some_and(|(a, b)| a == b)
    }

    /// The WCAG contrast ratio with `other`, 1 for the same color to 21
    /// for black on white, when both are known.
    pub fn contrast(self, other: Color, first16: &[Option<[u8; 3]>; 16]) -> Option<f64> {
        // The same palette color is the same on screen, known or not.
        if self == other && self != Color::Default {
            return Some(1.0);
        }
        Some(ratio(self.rgb(first16)?, other.rgb(first16)?))
    }

    /// A 24-bit color as the nearest of the palette's cube and greys, for
    /// a terminal that draws no 24-bit color; another color as it is.
    pub fn in_256(self) -> Color {
        let Color::Rgb(r, g, b) = self else {
            return self;
        };
        const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
        let far = |a: [u8; 3]| -> i32 {
            let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).pow(2);
            d(a[0], r) + d(a[1], g) + d(a[2], b)
        };
        let level = |v: u8| (0..6u8).min_by_key(|&i| LEVELS[usize::from(i)].abs_diff(v));
        let [ri, gi, bi] = [r, g, b].map(|v| level(v).unwrap_or(0));
        let cube = [ri, gi, bi].map(|i| LEVELS[usize::from(i)]);
        let mean = (u16::from(r) + u16::from(g) + u16::from(b)) / 3;
        let step = ((mean.saturating_sub(3)) / 10).min(23) as u8;
        let grey = [8 + 10 * step; 3];
        if far(grey) < far(cube) {
            Color::Palette(232 + step)
        } else {
            Color::Palette(16 + 36 * ri + 6 * gi + bi)
        }
    }

    /// Two parts this color to one of `other`, when both are known.
    pub fn mixed(self, other: Color, first16: &[Option<[u8; 3]>; 16]) -> Option<Color> {
        let (a, b) = (self.rgb(first16)?, other.rgb(first16)?);
        let [r, g, b] =
            std::array::from_fn(|i| ((2 * u16::from(a[i]) + u16::from(b[i])) / 3) as u8);
        Some(Color::Rgb(r, g, b))
    }

    /// This color moved toward white or black, whichever is the farther
    /// from `bg`, as little as gives it a contrast of `floor` with `bg`:
    /// its hue kept, where another color would lose what the text's says.
    /// White or black itself when `floor` is more than `bg` allows either.
    /// None when either color is unknown.
    pub fn lifted(self, bg: Color, floor: f64, first16: &[Option<[u8; 3]>; 16]) -> Option<Color> {
        const STEPS: u16 = 16;
        let (from, bg) = (self.rgb(first16)?, luminance(bg.rgb(first16)?));
        let reads = |c: [u8; 3]| over(luminance(c), bg) >= floor;
        // Most text reads as it is.
        if reads(from) {
            return Some(self);
        }
        let to = if over(1.0, bg) > over(0.0, bg) {
            [255; 3]
        } else {
            [0; 3]
        };
        let at = |step: u16| {
            std::array::from_fn(|i| {
                let (a, b) = (i32::from(from[i]), to[i]);
                (a + (b - a) * i32::from(step) / i32::from(STEPS)) as u8
            })
        };
        // The contrast grows with each step: the first that reaches the
        // floor is found by halving.
        let (mut lo, mut hi) = (1, STEPS);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if reads(at(mid)) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        let [r, g, b] = at(lo);
        Some(Color::Rgb(r, g, b))
    }
}

/// A color's relative luminance, 0 for black to 1 for white.
fn luminance([r, g, b]: [u8; 3]) -> f64 {
    // Each channel's linear light, kept: a screen of selected text
    // measures every run on it.
    static LINEAR: OnceLock<[f64; 256]> = OnceLock::new();
    let linear = LINEAR.get_or_init(|| {
        std::array::from_fn(|v| {
            let v = v as f64 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        })
    });
    let at = |v: u8| linear[usize::from(v)];
    0.2126 * at(r) + 0.7152 * at(g) + 0.0722 * at(b)
}

/// The WCAG contrast ratio of two luminances.
fn over(a: f64, b: f64) -> f64 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The WCAG contrast ratio of two colors.
fn ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    over(luminance(a), luminance(b))
}

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Attrs(u8);

impl Attrs {
    pub const BOLD: Attrs = Attrs(1);
    pub const DIM: Attrs = Attrs(1 << 1);
    pub const ITALIC: Attrs = Attrs(1 << 2);
    pub const UNDERLINE: Attrs = Attrs(1 << 3);
    pub const REVERSE: Attrs = Attrs(1 << 4);
    pub const STRIKE: Attrs = Attrs(1 << 5);

    /// Whether every attribute in `other` is set.
    pub const fn contains(self, other: Attrs) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn insert(&mut self, other: Attrs) {
        self.0 |= other.0;
    }

    pub fn remove(&mut self, other: Attrs) {
        self.0 &= !other.0;
    }
}

impl BitOr for Attrs {
    type Output = Attrs;

    fn bitor(self, other: Attrs) -> Attrs {
        Attrs(self.0 | other.0)
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Style {
    pub fg: Color,
    pub bg: Color,
    pub attrs: Attrs,
}

impl Style {
    pub const fn fg(self, fg: Color) -> Style {
        Style { fg, ..self }
    }

    pub const fn bg(self, bg: Color) -> Style {
        Style { bg, ..self }
    }

    pub const fn bold(self) -> Style {
        self.with(Attrs::BOLD)
    }

    pub const fn dim(self) -> Style {
        self.with(Attrs::DIM)
    }

    pub const fn reverse(self) -> Style {
        self.with(Attrs::REVERSE)
    }

    /// This drawn over `under`: its colors where it sets them, and the
    /// attributes of both.
    pub const fn over(self, under: Style) -> Style {
        Style {
            fg: match self.fg {
                Color::Default => under.fg,
                fg => fg,
            },
            bg: match self.bg {
                Color::Default => under.bg,
                bg => bg,
            },
            attrs: Attrs(under.attrs.0 | self.attrs.0),
        }
    }

    /// The style with its 24-bit colors as `Color::in_256` has them.
    pub fn in_256(self) -> Style {
        Style {
            fg: self.fg.in_256(),
            bg: self.bg.in_256(),
            ..self
        }
    }

    /// Adds `attrs` to those already set.
    pub const fn with(self, attrs: Attrs) -> Style {
        Style {
            attrs: Attrs(self.attrs.0 | attrs.0),
            ..self
        }
    }
}

const PLAIN: Style = Style {
    fg: Color::Default,
    bg: Color::Default,
    attrs: Attrs(0),
};

/// Selected cells, whatever the text's own color.
pub const SELECTION: Style = PLAIN.reverse();
/// Black on bright yellow, which themes that mute the base palette tend
/// to leave vivid.
pub const MATCH: Style = PLAIN.fg(Color::Palette(0)).bg(Color::Palette(11));
/// A dark background, which a light cursor shows against as it does not
/// against `MATCH`.
pub const CUR_MATCH: Style = PLAIN.fg(Color::Palette(15)).bg(Color::Palette(5));
/// The `<`, `>` and `\` marking text off screen: reverse, as controls
/// are, so they read as the pager's and not the text's.
pub const EDGE: Style = PLAIN.reverse();
/// What the status line says was done: the base yellow, apart from a
/// match's bright one on the row above.
pub const NOTE: Style = PLAIN.fg(Color::Palette(0)).bg(Color::Palette(3));
/// What it says could not be done.
pub const ERROR: Style = PLAIN.fg(Color::Palette(15)).bg(Color::Palette(1));
/// The bar after wrap_width's last cell and the ~ below the text: dim,
/// so they sit behind the text rather than among it.
pub const GUIDE: Style = PLAIN.dim();
pub const SEP_NAME: Style = PLAIN.bold();
/// The line numbers: dim, as the guide is.
pub const LINE_NUMBER: Style = PLAIN.dim();
/// A hint's label: bright cyan, far from a match's yellow and the
/// current match's magenta, which it is drawn over.
pub const HINT: Style = PLAIN.fg(Color::Palette(0)).bg(Color::Palette(14)).bold();
/// Cyan, which reads on light and dark palettes alike, so the row
/// stands out from the text while the name stays as legible as it.
pub const SEP_RULE: Style = PLAIN.fg(Color::Palette(6));
/// A control character, drawn as ^X.
pub const CONTROL: Style = PLAIN.reverse();
/// A key on the help screen: green, which no other element uses, where
/// yellow would match the search matches and read poorly on white.
pub const HELP_KEY: Style = PLAIN.fg(Color::Palette(2));
/// The scrollbar's track: a gray column, against which the thumb shows.
pub const SCROLLBAR_TRACK: Style = PLAIN.bg(Color::Palette(8));
/// Its thumb: reverse, solid in any palette.
pub const SCROLLBAR_THUMB: Style = PLAIN.reverse();
/// The thumb while button 1 holds it: blue, which no other element
/// uses as a background.
pub const SCROLLBAR_THUMB_HELD: Style = PLAIN.fg(Color::Palette(15)).bg(Color::Palette(4));
/// The scrollbar's dot for a search match: the matches' yellow.
pub const SCROLLBAR_MATCH: Style = PLAIN.fg(Color::Palette(11));
/// The scrollbar's letter for a mark: the hints' cyan, as a mark too
/// is a place to jump to.
pub const SCROLLBAR_MARK: Style = PLAIN.fg(Color::Palette(14));
/// The scrollbar's ▌ on the cursor's row: the current match's magenta,
/// as the cursor's own place.
pub const SCROLLBAR_CURSOR: Style = PLAIN.fg(Color::Palette(13));
/// The scrollbar's ▌ on the selection's other rows: blue, apart from
/// the cursor's magenta, the marks' cyan and the matches' yellow.
pub const SCROLLBAR_SELECTION: Style = PLAIN.fg(Color::Palette(12));
/// A mark's letter on the cursor's row: the cursor's magenta, whole
/// over the track or thumb, as a hint's label is cyan.
pub const SCROLLBAR_CURSOR_MARK: Style = PLAIN.fg(Color::Palette(0)).bg(Color::Palette(13)).bold();
/// The status line, but for a prompt's row, which stays plain so the
/// terminal's cursor shows as it does in the text.
pub const STATUS: Style = PLAIN.reverse();

/// Declares `Element`, `ELEMENTS` and `Element::ALL` from one list, so a
/// variant cannot lack its row or sit at another index.
macro_rules! elements {
    ($(($e:ident, $name:literal, $style:expr)),* $(,)?) => {
        /// What the pager draws in a style of its own, as `color` names it.
        #[derive(Copy, Clone, PartialEq, Eq, Debug)]
        pub enum Element {
            $($e,)*
        }

        /// Each element's name and default style, indexed by `Element as usize`.
        const ELEMENTS: &[(Element, &str, Style)] = &[$((Element::$e, $name, $style),)*];

        impl Element {
            pub const ALL: [Element; ELEMENTS.len()] = [$(Element::$e,)*];
        }
    };
}

elements![
    (Selection, "selection", SELECTION),
    (Match, "match", MATCH),
    (CurrentMatch, "current_match", CUR_MATCH),
    (Hint, "hint", HINT),
    (Note, "note", NOTE),
    (Error, "error", ERROR),
    (Status, "status", STATUS),
    (EdgeMarker, "edge_marker", EDGE),
    (Control, "control", CONTROL),
    (Guide, "guide", GUIDE),
    (Separator, "separator", SEP_RULE),
    (SeparatorName, "separator_name", SEP_NAME),
    (LineNumber, "line_number", LINE_NUMBER),
    (HelpKey, "help_key", HELP_KEY),
    (ScrollbarTrack, "scrollbar_track", SCROLLBAR_TRACK),
    (ScrollbarThumb, "scrollbar_thumb", SCROLLBAR_THUMB),
    (
        ScrollbarThumbHeld,
        "scrollbar_thumb_held",
        SCROLLBAR_THUMB_HELD
    ),
    (ScrollbarMatch, "scrollbar_match", SCROLLBAR_MATCH),
    (ScrollbarMark, "scrollbar_mark", SCROLLBAR_MARK),
    (ScrollbarCursor, "scrollbar_cursor", SCROLLBAR_CURSOR),
    (
        ScrollbarSelection,
        "scrollbar_selection",
        SCROLLBAR_SELECTION
    ),
    (
        ScrollbarCursorMark,
        "scrollbar_cursor_mark",
        SCROLLBAR_CURSOR_MARK
    ),
];

impl Element {
    pub fn name(self) -> &'static str {
        ELEMENTS[self as usize].1
    }
}

impl FromStr for Element {
    type Err = ();

    fn from_str(s: &str) -> Result<Element, ()> {
        Element::ALL.into_iter().find(|e| e.name() == s).ok_or(())
    }
}

/// Each element's style.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Theme([Style; Element::ALL.len()]);

impl Theme {
    /// The theme with its 24-bit colors as `Color::in_256` has them.
    pub fn in_256(&self) -> Theme {
        Theme(self.0.map(Style::in_256))
    }
}

impl Default for Theme {
    fn default() -> Theme {
        Theme(Element::ALL.map(|e| ELEMENTS[e as usize].2))
    }
}

impl Index<Element> for Theme {
    type Output = Style;

    fn index(&self, e: Element) -> &Style {
        &self.0[e as usize]
    }
}

impl IndexMut<Element> for Theme {
    fn index_mut(&mut self, e: Element) -> &mut Style {
        &mut self.0[e as usize]
    }
}

const COLORS: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];

const ATTRS: [(&str, Attrs); 6] = [
    ("bold", Attrs::BOLD),
    ("dim", Attrs::DIM),
    ("italic", Attrs::ITALIC),
    ("underline", Attrs::UNDERLINE),
    ("reverse", Attrs::REVERSE),
    ("strike", Attrs::STRIKE),
];

/// The words a style is written in but numbers and #rrggbb.
pub fn style_words() -> Vec<String> {
    let names = COLORS.iter().map(|c| c.to_string());
    let bright = COLORS.iter().map(|c| format!("bright_{c}"));
    let attrs = ATTRS.iter().map(|(a, _)| a.to_string());
    let other = ["default", "on"].map(String::from);
    names.chain(bright).chain(attrs).chain(other).collect()
}

impl FromStr for Color {
    type Err = ();

    /// A name, bright_ and a name, 0 to 255, #rrggbb or default.
    fn from_str(s: &str) -> Result<Color, ()> {
        if s == "default" {
            return Ok(Color::Default);
        }
        if let Ok(n) = s.parse::<u8>() {
            return Ok(Color::Palette(n));
        }
        if let Some(hex) = s.strip_prefix('#') {
            let byte = |i: usize| {
                let h = hex
                    .get(i..i + 2)
                    .filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
                h.and_then(|h| u8::from_str_radix(h, 16).ok())
            };
            return match (hex.len(), byte(0), byte(2), byte(4)) {
                (6, Some(r), Some(g), Some(b)) => Ok(Color::Rgb(r, g, b)),
                _ => Err(()),
            };
        }
        let (name, base) = match s.strip_prefix("bright_") {
            Some(name) => (name, 8),
            None => (s, 0),
        };
        let n = COLORS.iter().position(|&c| c == name).ok_or(())?;
        Ok(Color::Palette(base + n as u8))
    }
}

impl fmt::Display for Color {
    /// As a color line spells it.
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match *self {
            Color::Default => f.write_str("default"),
            Color::Palette(n @ 0..8) => f.write_str(COLORS[usize::from(n)]),
            Color::Palette(n @ 8..16) => write!(f, "bright_{}", COLORS[usize::from(n - 8)]),
            Color::Palette(n) => write!(f, "{n}"),
            Color::Rgb(r, g, b) => write!(f, "#{r:02x}{g:02x}{b:02x}"),
        }
    }
}

impl fmt::Display for Style {
    /// As a color line spells it: `default` for none.
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut words = Vec::new();
        if self.fg != Color::Default {
            words.push(self.fg.to_string());
        }
        if self.bg != Color::Default {
            words.push(format!("on {}", self.bg));
        }
        for (name, a) in ATTRS {
            if self.attrs.contains(a) {
                words.push(name.to_string());
            }
        }
        if words.is_empty() {
            return f.write_str("default");
        }
        f.write_str(&words.join(" "))
    }
}

impl FromStr for Style {
    type Err = String;

    /// `[fg] [on bg] [attr...]`, attributes in any place.
    fn from_str(s: &str) -> Result<Style, String> {
        let mut st = PLAIN;
        let (mut fg, mut bg) = (false, false);
        let mut words = s.split_whitespace();
        while let Some(w) = words.next() {
            if let Some(&(_, a)) = ATTRS.iter().find(|(name, _)| *name == w) {
                st.attrs.insert(a);
            } else if w == "on" {
                let c = words.next().ok_or("on takes a color")?;
                if bg {
                    return Err("a style has one background".into());
                }
                st.bg = c.parse().map_err(|()| format!("unknown color {c:?}"))?;
                bg = true;
            } else if fg || bg {
                return Err(format!("{w:?} is no attribute"));
            } else {
                st.fg = w.parse().map_err(|()| format!("unknown color {w:?}"))?;
                fg = true;
            }
        }
        Ok(st)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A style prints as the line that parses back to it.
    #[test]
    fn style_round_trips() {
        let styles = [
            PLAIN,
            PLAIN.reverse(),
            PLAIN.fg(Color::Palette(3)).bg(Color::Palette(12)).bold(),
            PLAIN.fg(Color::Palette(200)).dim().with(Attrs::STRIKE),
            PLAIN.bg(Color::Rgb(1, 0xab, 255)).with(Attrs::ITALIC),
        ];
        for st in styles.into_iter().chain(Theme::default().0) {
            assert_eq!(st.to_string().parse::<Style>(), Ok(st), "{st}");
        }
    }

    #[test]
    fn attrs_set_and_clear() {
        let mut a = Attrs::BOLD | Attrs::ITALIC;
        assert!(a.contains(Attrs::BOLD) && a.contains(Attrs::ITALIC));
        assert!(!a.contains(Attrs::DIM));
        a.insert(Attrs::DIM);
        a.remove(Attrs::BOLD);
        assert_eq!(a, Attrs::DIM | Attrs::ITALIC);
        assert!(a.contains(Attrs::DIM | Attrs::ITALIC));
        assert!(!a.contains(Attrs::DIM | Attrs::BOLD));
    }

    #[test]
    fn builders() {
        let s = Style::default()
            .fg(Color::Palette(1))
            .bg(Color::Rgb(1, 2, 3))
            .bold()
            .dim()
            .reverse()
            .with(Attrs::STRIKE);
        assert_eq!(s.fg, Color::Palette(1));
        assert_eq!(s.bg, Color::Rgb(1, 2, 3));
        assert_eq!(
            s.attrs,
            Attrs::BOLD | Attrs::DIM | Attrs::REVERSE | Attrs::STRIKE
        );
        assert_eq!(Style::default().fg, Color::Default);
        assert_eq!(Style::default().attrs, Attrs::default());
    }

    /// Contrast is known for #rrggbb, the palette past its first 16, and
    /// those of the first 16 the terminal said, whichever color is the
    /// lighter.
    #[test]
    fn contrast() {
        let mut first16 = [None; 16];
        let (black, white) = (Color::Rgb(0, 0, 0), Color::Rgb(255, 255, 255));
        let ratio = |a: Color, b: Color| a.contrast(b, &first16);
        assert_eq!(ratio(black, white), Some(21.0));
        assert_eq!(ratio(white, black), Some(21.0));
        assert_eq!(ratio(Color::Palette(16), Color::Palette(231)), Some(21.0));
        assert_eq!(ratio(Color::Palette(196), Color::Rgb(255, 0, 0)), Some(1.0));
        assert_eq!(
            ratio(Color::Palette(244), Color::Rgb(128, 128, 128)),
            Some(1.0)
        );
        assert_eq!(ratio(black, Color::Default), None);
        assert_eq!(ratio(Color::Palette(8), white), None);
        assert_eq!(ratio(Color::Palette(8), Color::Palette(8)), Some(1.0));
        assert_eq!(ratio(Color::Default, Color::Default), None);
        first16[8] = Some([255, 255, 255]);
        assert_eq!(Color::Palette(8).contrast(black, &first16), Some(21.0));
    }

    /// A 24-bit color is the nearest of the cube or the greys, a grey
    /// where it is nearer; the palette and the default are kept.
    #[test]
    fn in_256() {
        for (rgb, n) in [
            ([0, 0, 0], 16),
            ([255, 255, 255], 231),
            ([255, 0, 0], 196),
            ([167, 203, 220], 152),
            ([68, 68, 68], 238),
            ([128, 128, 128], 244),
            ([238, 238, 238], 255),
            ([6, 6, 6], 232),
        ] {
            let [r, g, b] = rgb;
            assert_eq!(Color::Rgb(r, g, b).in_256(), Color::Palette(n), "{rgb:?}");
        }
        assert_eq!(Color::Palette(3).in_256(), Color::Palette(3));
        assert_eq!(Color::Default.in_256(), Color::Default);
        let st: Style = "#ff0000 on #444444 bold".parse().unwrap();
        assert_eq!(st.in_256(), "196 on 238 bold".parse().unwrap());
    }

    #[test]
    fn same_as() {
        let first16 = [None; 16];
        let red = Color::Rgb(255, 0, 0);
        assert!(Color::Palette(196).same_as(red, &first16));
        assert!(Color::Palette(1).same_as(Color::Palette(1), &first16));
        assert!(Color::Default.same_as(Color::Default, &first16));
        assert!(!Color::Palette(1).same_as(red, &first16), "unknown");
        assert!(!Color::Palette(197).same_as(red, &first16));
    }

    #[test]
    fn mixed() {
        let mut first16 = [None; 16];
        let (a, b) = (Color::Rgb(240, 250, 140), Color::Rgb(68, 70, 90));
        assert_eq!(a.mixed(b, &first16), Some(Color::Rgb(182, 190, 123)));
        assert_eq!(a.mixed(Color::Palette(11), &first16), None);
        assert_eq!(a.mixed(Color::Default, &first16), None);
        first16[11] = Some([68, 70, 90]);
        let known = Color::Palette(11).mixed(a, &first16);
        assert_eq!(known, Some(Color::Rgb(125, 130, 106)));
    }

    /// A color too close to a background moves away from it, no farther
    /// than the floor asks; one that reads stays.
    #[test]
    fn lifted() {
        let first16 = [None; 16];
        let dark = Color::Rgb(64, 64, 64);
        let lift = |c: Color, bg: Color| c.lifted(bg, 2.5, &first16);
        let clear = Color::Rgb(200, 200, 200);
        assert_eq!(lift(clear, dark), Some(clear));
        let got = lift(Color::Rgb(90, 60, 60), dark).unwrap();
        let Color::Rgb(r, g, b) = got else {
            panic!("{got:?}")
        };
        assert!(r > g && g == b && g > 60, "lighter, still red: {got:?}");
        let c = got.contrast(dark, &first16).unwrap();
        assert!((2.5..3.0).contains(&c), "{c}");
        let light = Color::Rgb(230, 230, 230);
        let got = lift(Color::Rgb(200, 200, 180), light).unwrap();
        assert!(got.contrast(light, &first16).unwrap() >= 2.5);
        assert!(
            matches!(got, Color::Rgb(r, ..) if r < 200),
            "darker: {got:?}"
        );
        let grey = Color::Rgb(119, 119, 119);
        let black = Some(Color::Rgb(0, 0, 0));
        assert_eq!(clear.lifted(grey, 7.0, &first16), black, "out of reach");
        assert_eq!(lift(Color::Palette(8), dark), None);
        assert_eq!(lift(clear, Color::Default), None);
    }

    #[test]
    fn pager_styles() {
        let d = Style::default();
        assert_eq!(SELECTION, d.reverse());
        assert_eq!(EDGE, d.reverse());
        assert_eq!(MATCH, d.fg(Color::Palette(0)).bg(Color::Palette(11)));
        assert_eq!(CUR_MATCH, d.fg(Color::Palette(15)).bg(Color::Palette(5)));
        assert_eq!(NOTE, d.fg(Color::Palette(0)).bg(Color::Palette(3)));
        assert_eq!(ERROR, d.fg(Color::Palette(15)).bg(Color::Palette(1)));
        assert_eq!(SEP_NAME, d.bold());
        assert_eq!(HINT, d.fg(Color::Palette(0)).bg(Color::Palette(14)).bold());
        assert_eq!(SEP_RULE, d.fg(Color::Palette(6)));
    }

    #[test]
    fn element_names() {
        for e in Element::ALL {
            assert_eq!(e.name().parse(), Ok(e));
        }
        assert_eq!("matches".parse::<Element>(), Err(()));
    }

    #[test]
    fn parse_color() {
        let d = Style::default();
        for (s, want) in [
            ("", d),
            ("red", d.fg(Color::Palette(1))),
            ("bright_white", d.fg(Color::Palette(15))),
            ("200", d.fg(Color::Palette(200))),
            ("#0aFf10", d.fg(Color::Rgb(10, 255, 16))),
            ("default", d),
            ("on blue", d.bg(Color::Palette(4))),
            ("black on bright_yellow", MATCH),
            ("bold black on 14", HINT),
            ("reverse", SELECTION),
            (
                "dim italic underline strike",
                d.dim()
                    .with(Attrs::ITALIC | Attrs::UNDERLINE | Attrs::STRIKE),
            ),
        ] {
            assert_eq!(s.parse(), Ok(want), "{s:?}");
        }
        for (s, err) in [
            ("purple", "unknown color \"purple\""),
            ("bright_", "unknown color \"bright_\""),
            ("256", "unknown color \"256\""),
            ("#12345", "unknown color \"#12345\""),
            ("#12345g", "unknown color \"#12345g\""),
            ("on", "on takes a color"),
            ("on mauve", "unknown color \"mauve\""),
            ("red blue", "\"blue\" is no attribute"),
            ("on red blue", "\"blue\" is no attribute"),
            ("on red on blue", "a style has one background"),
        ] {
            assert_eq!(s.parse::<Style>(), Err(err.to_string()), "{s:?}");
        }
    }
}
