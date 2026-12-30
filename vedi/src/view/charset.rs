//! Which bytes reach the terminal. A terminal that does not decode UTF-8
//! may read a byte above 0x7f as a C1 control: 0x9b, the second byte of
//! Û, as CSI, which takes the ASCII after it as a sequence. There vedi
//! writes ASCII alone.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

/// How the terminal reads a byte above 0x7f.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Charset {
    /// As part of a UTF-8 char: chars are written as they are.
    #[default]
    Utf8,
    /// Perhaps as a control: every byte written is ASCII, and a char
    /// above it is spelled as its UTF-8 bytes, `<C3><9B>`.
    Ascii,
}

impl Charset {
    /// The locale's: the codeset of `LC_ALL`, else `LC_CTYPE`, else
    /// `LANG`, the first set and not empty, as POSIX orders them. With
    /// none, the locale is C, whose codeset is ASCII. `var` reads the
    /// environment.
    pub fn of_locale(var: impl Fn(&str) -> Option<String>) -> Charset {
        let name = ["LC_ALL", "LC_CTYPE", "LANG"]
            .into_iter()
            .filter_map(var)
            .find(|v| !v.is_empty())
            .unwrap_or_default();
        // language_territory.codeset@modifier; macOS also names a
        // locale by its codeset alone, as LC_CTYPE=UTF-8.
        let name = name.split('@').next().unwrap_or_default();
        let codeset = name.rsplit('.').next().unwrap_or_default();
        if codeset.eq_ignore_ascii_case("utf-8") || codeset.eq_ignore_ascii_case("utf8") {
            Charset::Utf8
        } else {
            Charset::Ascii
        }
    }

    /// `s` as it may reach the terminal: as it is, or with each char
    /// above ASCII spelled.
    pub fn spelled(self, s: &str) -> Cow<'_, str> {
        if self == Charset::Utf8 || s.is_ascii() {
            return Cow::Borrowed(s);
        }
        let mut out = String::with_capacity(s.len() * 2);
        for c in s.chars() {
            spell(c, &mut out);
        }
        Cow::Owned(out)
    }

    /// `b`, an escape's string, as it may reach the terminal: as it is,
    /// or with each byte above ASCII as `%XX`, which a URL reads as that
    /// byte. With `Utf8` the bytes of a bidi control alone are so
    /// written: a terminal that shows a link's address would show it in
    /// another order.
    pub fn escaped<'a>(self, b: &'a [u8]) -> Cow<'a, [u8]> {
        if b.is_ascii() {
            return Cow::Borrowed(b);
        }
        self.escaped_above_ascii(b)
    }

    /// `escaped` for `b` with a byte above ASCII. Out of line: inlined,
    /// it slows the writing of every cell.
    #[inline(never)]
    fn escaped_above_ascii<'a>(self, b: &'a [u8]) -> Cow<'a, [u8]> {
        let mut i = 0;
        let mut out = Vec::new();
        while i < b.len() {
            let n = match self {
                Charset::Ascii => usize::from(!b[i].is_ascii()),
                Charset::Utf8 => bidi_control_len(&b[i..]),
            };
            if n > 0 && out.is_empty() {
                out.reserve(b.len() * 3);
                out.extend_from_slice(&b[..i]);
            }
            for &c in &b[i..i + n] {
                out.extend_from_slice(format!("%{c:02X}").as_bytes());
            }
            if n == 0 && !out.is_empty() {
                out.push(b[i]);
            }
            i += n.max(1);
        }
        match out.is_empty() {
            true => Cow::Borrowed(b),
            false => Cow::Owned(out),
        }
    }
}

/// The cells the widest spelling takes: a char of four bytes.
pub const SPELLED_MAX: usize = 16;

/// The cells `c`, above ASCII, takes spelled: four a byte.
pub fn spelled_width(c: char) -> usize {
    4 * c.len_utf8()
}

/// Appends `c` to `out`, spelled as its UTF-8 bytes in hex when above
/// ASCII.
pub fn spell(c: char, out: &mut String) {
    if c.is_ascii() {
        out.push(c);
        return;
    }
    for b in c.encode_utf8(&mut [0; 4]).bytes() {
        out.push_str(&format!("<{b:02X}>"));
    }
}

/// Whether `c` sets the direction text is laid out in: a mark, an
/// embedding, an override or an isolate, or the pop that ends one. A
/// terminal that orders text by them shows it in another order than it
/// is in, so one is never written as it is. A mark alone turns the
/// numbers after it around.
pub fn is_bidi_control(c: char) -> bool {
    matches!(
        c,
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

/// The length of the bidi control `b` starts with, in UTF-8; none when
/// it starts with another char.
fn bidi_control_len(b: &[u8]) -> usize {
    match b {
        [0xd8, 0x9c, ..] => 2,
        [0xe2, 0x80, 0x8e | 0x8f | 0xaa..=0xae, ..] | [0xe2, 0x81, 0xa6..=0xa9, ..] => 3,
        _ => 0,
    }
}

/// The cells a bidi control takes named: each is four hex digits.
pub const NAMED_WIDTH: usize = 8;

/// Appends `c` to `out` named by its code point, `<U+202E>`.
pub fn name(c: char, out: &mut String) {
    out.push_str(&format!("<U+{:04X}>", c as u32));
}

/// An ASCII cell for one of vedi's own glyphs `text`, which is not:
/// a rule's as a dash or a bar, any other as `?`.
pub fn stand_in(text: &str) -> &'static str {
    match text {
        "━" => "-",
        "│" => "|",
        _ => "?",
    }
}

/// The `utf8` setting: whether the terminal decodes UTF-8, or the
/// locale says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Utf8 {
    #[default]
    Auto,
    Yes,
    No,
}

impl Utf8 {
    /// The charset this setting gives in a locale whose own is `locale`.
    pub fn charset(self, locale: Charset) -> Charset {
        match self {
            Utf8::Auto => locale,
            Utf8::Yes => Charset::Utf8,
            Utf8::No => Charset::Ascii,
        }
    }
}

impl FromStr for Utf8 {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, ()> {
        match s {
            "auto" => Ok(Utf8::Auto),
            "yes" => Ok(Utf8::Yes),
            "no" => Ok(Utf8::No),
            _ => Err(()),
        }
    }
}

impl fmt::Display for Utf8 {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Utf8::Auto => "auto",
            Utf8::Yes => "yes",
            Utf8::No => "no",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_order_and_codeset() {
        let of = |vars: &[(&str, &str)]| {
            Charset::of_locale(|k| {
                vars.iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| v.to_string())
            })
        };
        assert_eq!(of(&[]), Charset::Ascii);
        assert_eq!(of(&[("LANG", "en_US.UTF-8")]), Charset::Utf8);
        assert_eq!(of(&[("LANG", "C.utf8")]), Charset::Utf8);
        assert_eq!(of(&[("LANG", "de_DE.UTF-8@euro")]), Charset::Utf8);
        assert_eq!(of(&[("LC_CTYPE", "UTF-8")]), Charset::Utf8);
        assert_eq!(of(&[("LANG", "en_US")]), Charset::Ascii);
        assert_eq!(of(&[("LANG", "en_US.ISO-8859-1")]), Charset::Ascii);
        assert_eq!(
            of(&[("LC_ALL", "C"), ("LC_CTYPE", "en_US.UTF-8")]),
            Charset::Ascii
        );
        assert_eq!(
            of(&[("LC_ALL", ""), ("LC_CTYPE", "en_US.UTF-8"), ("LANG", "C")]),
            Charset::Utf8
        );
        assert_eq!(
            of(&[("LC_CTYPE", "C"), ("LANG", "en_US.UTF-8")]),
            Charset::Ascii
        );
    }

    #[test]
    fn spelling() {
        assert_eq!(Charset::Ascii.spelled("A\u{db}2JB"), "A<C3><9B>2JB");
        assert_eq!(Charset::Utf8.spelled("A\u{db}2JB"), "A\u{db}2JB");
        assert_eq!(Charset::Ascii.spelled("日"), "<E6><97><A5>");
        assert_eq!(spelled_width('日'), 12);
        let mut named = String::new();
        for c in [
            '\u{61c}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202e}', '\u{2066}', '\u{2069}',
        ] {
            assert!(is_bidi_control(c));
            named.clear();
            name(c, &mut named);
            assert_eq!(named.len(), NAMED_WIDTH, "{named}");
        }
        assert_eq!(named, "<U+2069>");
        // A joiner, a zero-width space and a byte order mark order
        // nothing.
        for c in ['\u{200b}', '\u{200d}', '\u{2029}', '\u{206a}', '\u{feff}'] {
            assert!(!is_bidi_control(c), "{c:?}");
        }
        assert_eq!(
            &*Charset::Ascii.escaped("http://x/\u{db}".as_bytes()),
            b"http://x/%C3%9B"
        );
        assert_eq!(
            &*Charset::Utf8.escaped("\u{db}".as_bytes()),
            "\u{db}".as_bytes()
        );
        // A bidi control is escaped in either; no other char is in UTF-8.
        let url = "http://x/\u{202e}gpj\u{2066}\u{db}\u{200e}\u{61c}\u{200d}.exe";
        assert_eq!(
            String::from_utf8_lossy(&Charset::Utf8.escaped(url.as_bytes())),
            "http://x/%E2%80%AEgpj%E2%81%A6\u{db}%E2%80%8E%D8%9C\u{200d}.exe"
        );
        assert_eq!(
            String::from_utf8_lossy(&Charset::Ascii.escaped("/\u{202e}".as_bytes())),
            "/%E2%80%AE"
        );
        for c in ('\u{600}'..='\u{6ff}').chain('\u{2000}'..='\u{20ff}') {
            let mut buf = [0; 4];
            let bytes = c.encode_utf8(&mut buf).as_bytes();
            let len = if is_bidi_control(c) { bytes.len() } else { 0 };
            assert_eq!(bidi_control_len(bytes), len, "{c:?}");
        }
    }
}
