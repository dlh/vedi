//! Raw terminal output into text plus style runs.

use std::fmt;
use std::iter::repeat_n;
use std::ops::Range;
use std::str::FromStr;
use std::sync::Arc;
use unicode_width::UnicodeWidthChar;

use crate::view::charset::{self, Charset};
use crate::view::render::{osc8, sgr};
use crate::view::style::{Attrs, Color, Style};

const ESC: u8 = 0x1b;
const BS: u8 = 0x08;
const CAN: u8 = 0x18;
const SUB: u8 = 0x1a;

/// The most chars a line's cursor forwards and repeats add together:
/// wider than any screen, so a capture loses nothing, and bounded so a few
/// bytes cannot grow a line without limit.
const MAX_COUNT: usize = 4096;

/// An OSC 8 hyperlink. An empty `url` is no link, though it may carry
/// an `id`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Link {
    pub url: Arc<str>,
    pub id: Arc<str>,
}

/// A maximal range of chars `[start, end)` drawn in one style and link.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Run {
    pub start: usize,
    pub end: usize,
    pub style: Style,
    pub link: Option<Link>,
}

/// Converts lines to text and style runs. The state carries across
/// lines, as a terminal's would: a color stays until a reset, a link
/// until closed, a title until set again. The link is kept apart from
/// the style because a reset inside a link (ls --hyperlink does this)
/// must not end it. A clone holds the state at that point.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Parser {
    style: Style,
    link: Option<Link>,
    title: Arc<str>,
}

impl Parser {
    /// The style and link in effect.
    pub fn state(&self) -> (Style, Option<Link>) {
        (self.style, self.link.clone())
    }

    /// Whether no style or link is in effect.
    #[inline]
    pub fn plain(&self) -> bool {
        self.style == Style::default() && self.link.is_none()
    }

    /// Whether `state` is the style and link in effect.
    #[inline]
    pub fn in_state(&self, (style, link): &(Style, Option<Link>)) -> bool {
        self.style == *style && self.link == *link
    }

    /// Puts `state` in effect, as the lines that led to it would.
    pub fn set_state(&mut self, (style, link): (Style, Option<Link>)) {
        (self.style, self.link) = (style, link);
    }

    /// Whether `other` has the style and link in effect here, whatever
    /// its title.
    #[inline]
    pub fn styled_as(&self, other: &Parser) -> bool {
        self.style == other.style && self.link == other.link
    }

    /// Puts the title of `other` in effect.
    pub fn title_from(&mut self, other: &Parser) {
        self.title = Arc::clone(&other.title);
    }

    /// The window title in effect after the last line: "" for none, or
    /// one cleared since.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Replaces `text` and `runs` with one line's visible chars and the
    /// runs covering them. A line is given without its ending. SGR changes
    /// the style and OSC 8 the link. A cursor forward, CSI n C, is n spaces
    /// in no style or link, since the cells it passes were never written; a
    /// repeat, CSI n b, is n more of the char before it. Every other escape
    /// is skipped whole, as is one cut off by the end of the line. A
    /// backspace strikes the char after it over the one before, as
    /// `overstrike` has it. C0 controls other than `\t` and `\r` are
    /// dropped.
    pub fn parse(&mut self, line: &[u8], text: &mut Vec<char>, runs: &mut Vec<Run>) {
        runs.clear();
        self.parse_into(line, text, Some(runs));
    }

    /// `parse` without the runs.
    pub fn text(&mut self, line: &[u8], dst: &mut Vec<char>) {
        self.parse_into(line, dst, None);
    }

    /// Applies the line's escapes and reads nothing else, leaving the
    /// parser where `parse` would. Returns whether the line set the title,
    /// to the one it had included.
    pub fn skip(&mut self, mut line: &[u8]) -> bool {
        let mut titled = false;
        while let Some(i) = memchr::memchr(ESC, line) {
            let Some((n, esc)) = escape(&line[i..]) else {
                break;
            };
            titled |= self.apply(esc);
            line = &line[i + n..];
        }
        titled
    }

    fn apply(&mut self, esc: Escape) -> bool {
        match esc {
            Escape::Sgr(params) => {
                self.style = apply_sgr(self.style, params);
                false
            }
            Escape::Osc(osc) => {
                // A control character, as an ESC, would end the OSC 8 the
                // renderer writes early and run what follows it.
                if let Some((url, id)) = link(osc) {
                    let (url, id) = (lossy(url), lossy(id));
                    if !url.chars().chain(id.chars()).any(char::is_control) {
                        self.link = (!url.is_empty() || !id.is_empty()).then_some(Link { url, id });
                    }
                }
                match window_title(osc) {
                    Some(title) => {
                        // Dropped as from content: a C1, as an ESC, would
                        // act on the terminal from the status line.
                        let title: String =
                            lossy(title).chars().filter(|c| !c.is_control()).collect();
                        self.title = title.into();
                        true
                    }
                    None => false,
                }
            }
            Escape::Other => false,
        }
    }

    fn parse_into(&mut self, line: &[u8], text: &mut Vec<char>, mut runs: Option<&mut Vec<Run>>) {
        text.clear();
        text.reserve(line.len());
        let mut start = 0;
        let (mut style, mut link) = (self.style, self.link.clone());
        // Where the last cursor forward's spaces end: a repeat there has
        // no char to repeat.
        let mut gap_end = 0;
        let mut room = MAX_COUNT;
        let mut i = 0;
        while i < line.len() {
            match line[i] {
                ESC => {
                    let Some((n, esc)) = escape(&line[i..]) else {
                        break;
                    };
                    match esc {
                        Escape::Other => match fill(&line[i..i + n], &mut room) {
                            Some(Fill::Forward(k)) => {
                                if style != Style::default() || link.is_some() {
                                    close_run(&mut runs, &mut start, text.len(), style, &link);
                                    (style, link) = (Style::default(), None);
                                }
                                text.extend(repeat_n(' ', k));
                                gap_end = text.len();
                            }
                            Some(Fill::Repeat(k)) => {
                                if let Some(&c) = text.last()
                                    && text.len() != gap_end
                                    && c != '\t'
                                    && c != '\r'
                                {
                                    text.extend(repeat_n(c, k));
                                }
                            }
                            None => {}
                        },
                        esc => {
                            self.apply(esc);
                        }
                    }
                    if self.style != style || self.link != link {
                        close_run(&mut runs, &mut start, text.len(), style, &link);
                        (style, link) = (self.style, self.link.clone());
                    }
                    i += n;
                }
                c @ (b'\t' | b'\r') => {
                    text.push(c.into());
                    i += 1;
                }
                c @ (0..0x20 | 0x7f) => {
                    i += 1;
                    if c == BS && text.len() != gap_end {
                        let open = (&mut start, style, &link);
                        i += overstrike(&line[i..], (text, gap_end), &mut runs, open);
                    }
                }
                _ => {
                    let (c, n) = decode(&line[i..]);
                    // C0 is handled above; this drops C1, which some
                    // terminals take for escapes.
                    if !c.is_control() {
                        text.push(c);
                    }
                    i += n;
                }
            }
        }
        close_run(&mut runs, &mut start, text.len(), style, &link);
    }
}

fn close_run(
    runs: &mut Option<&mut Vec<Run>>,
    start: &mut usize,
    end: usize,
    style: Style,
    link: &Option<Link>,
) {
    if let Some(runs) = runs
        && end > *start
    {
        runs.push(Run {
            start: *start,
            end,
            style,
            link: link.clone(),
        });
    }
    *start = end;
}

/// Replaces `dst` with the line's bytes outside its escapes, a cursor
/// forward's spaces and a repeat's chars among them: what `parse`
/// decodes, before it drops controls.
pub fn strip(mut line: &[u8], dst: &mut Vec<u8>) {
    dst.clear();
    let mut gap_end = 0;
    let mut room = MAX_COUNT;
    while let Some(i) = line.iter().position(|&c| c == ESC) {
        dst.extend_from_slice(&line[..i]);
        let Some((n, _)) = escape(&line[i..]) else {
            return;
        };
        match fill(&line[i..i + n], &mut room) {
            Some(Fill::Forward(k)) => {
                dst.resize(dst.len() + k, b' ');
                gap_end = dst.len();
            }
            Some(Fill::Repeat(k)) if dst.len() != gap_end => {
                let end = dst.len();
                let from = last_char(dst);
                if !matches!(dst[from], b'\t' | b'\r') {
                    for _ in 0..k {
                        dst.extend_from_within(from..end);
                    }
                }
            }
            _ => {}
        }
        line = &line[i + n..];
    }
    dst.extend_from_slice(line);
}

/// `strip` for a block of lines at once, when it can be: each escape is
/// a CSI that ends in its line and stands for no text, so a line's
/// bytes are what `strip` leaves of it and its `\n` stays where it was.
/// `false` leaves `dst` of no use.
pub fn strip_block(block: &[u8], dst: &mut Vec<u8>) -> bool {
    dst.clear();
    let Some(first) = memchr::memchr(ESC, block) else {
        dst.extend_from_slice(block);
        return true;
    };
    dst.reserve(block.len() + NEAR);
    dst.extend_from_slice(&block[..first]);
    // Where the text not yet copied starts: the last escape's end.
    let mut from = first;
    // The ESCs of eight bytes are found at once, so finding the next
    // does not wait for the escape before it to be read to its end: a
    // highlighter's text has one every few bytes.
    let mut at = first;
    while let Some(word) = block[at..].first_chunk() {
        let x = u64::from_le_bytes(*word) ^ (ONES * u64::from(ESC));
        // The high bit of each byte that is zero.
        let mut escs = !(((x & (ONES * 0x7f)) + ONES * 0x7f) | x | (ONES * 0x7f));
        while escs != 0 {
            let esc = at + (escs.trailing_zeros() / 8) as usize;
            if !skip(block, dst, &mut from, esc) {
                return false;
            }
            escs &= escs - 1;
        }
        at += word.len();
    }
    for esc in memchr::memchr_iter(ESC, &block[at..]) {
        if !skip(block, dst, &mut from, at + esc) {
            return false;
        }
    }
    dst.extend_from_slice(&block[from..]);
    true
}

/// A byte of ones, for reading eight bytes at once.
const ONES: u64 = 0x0101_0101_0101_0101;

/// The most bytes of text `put` copies with no call.
const NEAR: usize = 32;

/// Adds the text from `from` to the CSI at `esc`, and moves `from` to
/// the CSI's end; `false` when it is not one `strip_block` takes.
// Inlined, as is what it calls: a call for each escape takes a third
// more time.
#[inline(always)]
fn skip(block: &[u8], dst: &mut Vec<u8>, from: &mut usize, esc: usize) -> bool {
    let Some(end) = csi(block, esc) else {
        return false;
    };
    put(dst, block, *from..esc);
    *from = end;
    true
}

/// Where the CSI at `esc` ends, when it is one `strip_block` takes. No
/// byte of one is an ESC, so the next ESC is at its end or after.
#[inline(always)]
fn csi(block: &[u8], esc: usize) -> Option<usize> {
    if block.get(esc + 1) != Some(&b'[') {
        return None;
    }
    let mut i = esc + 2;
    let last = loop {
        let Some(word) = block[i..].first_chunk() else {
            i += block[i..].iter().position(|c| !(0x20..=0x3f).contains(c))?;
            break block[i];
        };
        // A parameter or intermediate byte is 0x20 to 0x3f: its high
        // three bits are 001.
        let other = (u64::from_le_bytes(*word) ^ (ONES * 0x20)) & (ONES * 0xe0);
        if other != 0 {
            i += (other.trailing_zeros() / 8) as usize;
            break block[i];
        }
        i += word.len();
    };
    ((0x40..=0x7e).contains(&last) && !matches!(last, b'C' | b'b')).then_some(i + 1)
}

/// Adds `block[text]` to `dst`, which has room for `NEAR` bytes more
/// than `block`. A short text is copied as `NEAR` bytes and cut to its
/// length: a copy of a size known here is a few instructions, where one
/// of each text's own length is a call.
#[inline(always)]
fn put(dst: &mut Vec<u8>, block: &[u8], text: Range<usize>) {
    let len = dst.len() + text.len();
    match block[text.start..].first_chunk::<NEAR>() {
        Some(near) if text.len() <= NEAR => {
            dst.extend_from_slice(near);
            dst.truncate(len);
        }
        _ => dst.extend_from_slice(&block[text]),
    }
}

/// Where the last char of `b`, which is not empty, starts. A byte that
/// ends no valid char is one of its own, as `decode` reads it: a run of
/// stray continuation bytes must not repeat whole.
fn last_char(b: &[u8]) -> usize {
    let n = b.len();
    (n.saturating_sub(4)..n)
        .find(|&s| std::str::from_utf8(&b[s..]).is_ok_and(|t| t.chars().count() == 1))
        .unwrap_or(n - 1)
}

/// Replaces `dst` with the line's bytes as chars, escapes and controls
/// among them: the text `ViewStyle::Raw` shows.
pub fn literal(line: &[u8], dst: &mut Vec<char>) {
    dst.clear();
    let mut i = 0;
    while i < line.len() {
        let (c, n) = decode(&line[i..]);
        // C0 is drawn as ^X; C1 has no spelling and some terminals take it
        // for an escape.
        if !('\u{80}'..='\u{9f}').contains(&c) {
            dst.push(c);
        }
        i += n;
    }
}

/// How much of the text's styling is shown.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
pub enum ViewStyle {
    /// Colors, attributes and links.
    #[default]
    Color,
    /// Links alone.
    Plain,
    /// None: the escapes are text.
    Raw,
}

impl FromStr for ViewStyle {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, ()> {
        match s {
            "color" => Ok(ViewStyle::Color),
            "plain" => Ok(ViewStyle::Plain),
            "raw" => Ok(ViewStyle::Raw),
            _ => Err(()),
        }
    }
}

impl fmt::Display for ViewStyle {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            ViewStyle::Color => "color",
            ViewStyle::Plain => "plain",
            ViewStyle::Raw => "raw",
        })
    }
}

/// Filters text bound for a terminal down to what `Parser` reads: chars,
/// SGR and OSC 8; with `Plain`, no SGR; with `Raw`, no escape, each ESC
/// and control spelled `^X` as the pager draws it. With `Ascii`, each
/// char above ASCII spelled as its bytes, `<C3><9B>`, as the pager draws
/// it. A bidi control is named, `<U+202E>`, as the pager draws it. Text
/// from anywhere can then color itself and do nothing else: not move the
/// cursor, not write the clipboard, not put the chars in another order.
#[derive(Clone, Debug)]
pub struct Printer {
    view: ViewStyle,
    charset: Charset,
    styled: bool,
    linked: bool,
    /// The style and link in effect, to restore after a cursor forward's
    /// spaces, which go out in neither.
    state: Parser,
}

impl Printer {
    pub fn new(view: ViewStyle, charset: Charset) -> Printer {
        Printer {
            view,
            charset,
            styled: false,
            linked: false,
            state: Parser::default(),
        }
    }

    /// Replaces `out` with the line, without its ending, filtered. A `\r`
    /// is spelled `^M`, as the pager draws it: raw, it would let later text
    /// cover earlier.
    pub fn line(&mut self, line: &[u8], out: &mut Vec<u8>) {
        out.clear();
        if self.view != ViewStyle::Raw && line.contains(&BS) {
            return self.overstruck(line, out);
        }
        // The bytes in `out` of the char a repeat repeats.
        let mut last: Option<std::ops::Range<usize>> = None;
        let mut room = MAX_COUNT;
        let mut i = 0;
        while i < line.len() {
            match line[i] {
                ESC if self.view != ViewStyle::Raw => {
                    let Some((n, esc)) = escape(&line[i..]) else {
                        return;
                    };
                    match esc {
                        Escape::Sgr(params) => {
                            self.state.apply(esc);
                            if self.view == ViewStyle::Color {
                                out.extend_from_slice(&line[i..i + n]);
                                self.styled = !params.is_empty() && params != b"0";
                            }
                        }
                        Escape::Osc(osc) => {
                            // Only a link the terminal sees, so a cursor
                            // forward reopens no other.
                            if let Some((url, _)) = link(osc)
                                && std::str::from_utf8(osc)
                                    .is_ok_and(|s| !s.chars().any(char::is_control))
                            {
                                self.state.apply(esc);
                                out.extend_from_slice(&self.charset.escaped(&line[i..i + n]));
                                self.linked = !url.is_empty();
                            }
                        }
                        Escape::Other => match fill(&line[i..i + n], &mut room) {
                            Some(Fill::Forward(k)) => {
                                let (style, link) = self.state.state();
                                let styled =
                                    self.view == ViewStyle::Color && style != Style::default();
                                if styled {
                                    out.extend_from_slice(b"\x1b[m");
                                }
                                if self.linked {
                                    out.extend_from_slice(b"\x1b]8;;\x1b\\");
                                }
                                out.resize(out.len() + k, b' ');
                                if styled {
                                    sgr(out, style);
                                }
                                if self.linked {
                                    osc8(out, None, link.as_ref(), self.charset);
                                }
                                last = None;
                            }
                            Some(Fill::Repeat(k)) => {
                                if let Some(r) = last.clone() {
                                    for _ in 0..k {
                                        out.extend_from_within(r.clone());
                                    }
                                }
                            }
                            None => {}
                        },
                    }
                    i += n;
                }
                b'\r' => {
                    out.extend_from_slice(b"^M");
                    last = None;
                    i += 1;
                }
                c @ (0..0x20 | 0x7f) if c != b'\t' => {
                    if self.view == ViewStyle::Raw {
                        out.extend_from_slice(&[b'^', c ^ 0x40]);
                    }
                    i += 1;
                }
                c @ 0..0x80 => {
                    last = (c != b'\t').then(|| out.len()..out.len() + 1);
                    out.push(c);
                    i += 1;
                }
                _ => {
                    let (c, n) = decode(&line[i..]);
                    if !c.is_control() {
                        let at = out.len();
                        match self.charset {
                            Charset::Utf8 if charset::is_bidi_control(c) => {
                                let mut s = String::new();
                                charset::name(c, &mut s);
                                out.extend_from_slice(s.as_bytes());
                            }
                            Charset::Utf8 => {
                                out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                            }
                            Charset::Ascii => {
                                let mut s = String::new();
                                charset::spell(c, &mut s);
                                out.extend_from_slice(s.as_bytes());
                            }
                        }
                        last = Some(at..out.len());
                    }
                    i += n;
                }
            }
        }
    }

    /// `line` for one with a backspace: its overstruck chars go out in
    /// bold and underline, so each run's style is written whole, from
    /// what the parser reads, and not as the line's own escapes.
    fn overstruck(&mut self, line: &[u8], out: &mut Vec<u8>) {
        let color = self.view == ViewStyle::Color;
        let (was, mut link) = self.state.state();
        let mut style = if self.styled { was } else { Style::default() };
        if !self.linked {
            link = None;
        }
        let (mut text, mut runs) = (Vec::new(), Vec::new());
        self.state.parse(line, &mut text, &mut runs);
        let (end_style, end_link) = self.state.state();
        let end = Run {
            start: text.len(),
            end: text.len(),
            style: end_style,
            link: end_link,
        };
        for run in runs.iter().chain([&end]) {
            if color && run.style != style {
                sgr(out, run.style);
                style = run.style;
            }
            if let Some(to) = osc8(out, link.as_ref(), run.link.as_ref(), self.charset) {
                link = to;
            }
            for &c in &text[run.start..run.end] {
                match (c, self.charset) {
                    ('\r', _) => out.extend_from_slice(b"^M"),
                    (_, Charset::Utf8) if charset::is_bidi_control(c) => {
                        let mut s = String::new();
                        charset::name(c, &mut s);
                        out.extend_from_slice(s.as_bytes());
                    }
                    (_, Charset::Utf8) => {
                        out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                    }
                    (_, Charset::Ascii) => {
                        let mut s = String::new();
                        charset::spell(c, &mut s);
                        out.extend_from_slice(s.as_bytes());
                    }
                }
            }
        }
        self.styled = style != Style::default();
        self.linked = link.is_some();
    }

    /// Replaces `out` with what ends a style or link the lines left on, so
    /// neither runs into what the terminal shows next.
    pub fn end(&mut self, out: &mut Vec<u8>) {
        out.clear();
        if self.styled {
            out.extend_from_slice(b"\x1b[m");
        }
        if self.linked {
            out.extend_from_slice(b"\x1b]8;;\x1b\\");
        }
        (self.styled, self.linked) = (false, false);
    }
}

/// `text` as `Printer` lets it reach a terminal, line endings kept: its
/// chars, colors and links, and no other escape or control.
pub fn printable(text: &[u8], view: ViewStyle, charset: Charset) -> Vec<u8> {
    let mut p = Printer::new(view, charset);
    let (mut out, mut line_out) = (Vec::with_capacity(text.len()), Vec::new());
    for line in text.split_inclusive(|&b| b == b'\n') {
        // A \r is an ending only before \n; alone at the text's end it
        // is filtered like any other.
        let body = match line.strip_suffix(b"\n") {
            Some(b) => b.strip_suffix(b"\r").unwrap_or(b),
            None => line,
        };
        p.line(body, &mut line_out);
        out.extend_from_slice(&line_out);
        out.extend_from_slice(&line[body.len()..]);
    }
    p.end(&mut line_out);
    out.extend_from_slice(&line_out);
    out
}

enum Escape<'a> {
    /// The parameters between `ESC [` and `m`, possibly empty.
    Sgr(&'a [u8]),
    /// The body between `ESC ]` and its terminator, possibly empty.
    Osc(&'a [u8]),
    Other,
}

/// A CSI that stands for text.
enum Fill {
    /// CSI n C, cursor forward: n blank cells.
    Forward(usize),
    /// CSI n b: the char before it n more times.
    Repeat(usize),
}

/// The fill `esc`, a whole escape `escape` read as `Other`, stands for,
/// its count taken from `room`. Kept out of `escape`, which the index runs on every escape: there it
/// cost 5 to 10% though the index never reads a fill. The final byte is
/// checked inline, since search strips every escape of every line.
#[inline]
fn fill(esc: &[u8], room: &mut usize) -> Option<Fill> {
    match esc.last() {
        Some(b'C' | b'b') => counted_fill(esc, room),
        _ => None,
    }
}

#[inline(never)]
fn counted_fill(esc: &[u8], room: &mut usize) -> Option<Fill> {
    let [ESC, b'[', params @ .., last] = esc else {
        return None;
    };
    let kind = match last {
        b'C' => Fill::Forward,
        b'b' => Fill::Repeat,
        _ => return None,
    };
    // A count of anything but digits a terminal ignores.
    if !params.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let n = params.iter().fold(0usize, |n, &c| {
        n.saturating_mul(10).saturating_add((c - b'0').into())
    });
    // None or 0 is 1.
    let k = n.max(1).min(*room);
    *room -= k;
    (k > 0).then(|| kind(k))
}

/// Scans the sequence at `b[0] == ESC` into its length and kind; `None`
/// when `b` ends first. As in a terminal, CAN or SUB cancels a sequence,
/// and an ESC cancels it and starts the next.
fn escape(b: &[u8]) -> Option<(usize, Escape<'_>)> {
    match *b.get(1)? {
        b'[' => {
            // An SGR is digits, `:` and `;`, then `m`: most escapes of
            // colored text, told in the one pass. One with a private
            // marker, ESC [ > 4 m, sets a terminal mode instead; one
            // with other junk a terminal ignores whole.
            let sgr = b[2..].iter().take_while(|c| (b'0'..=b';').contains(c));
            let mut i = 2 + sgr.count();
            if b.get(i) == Some(&b'm') {
                return Some((i + 1, Escape::Sgr(&b[2..i])));
            }
            // Parameters and intermediates first: one range check, as the
            // index scans every escape.
            i += b[i..].iter().position(|c| !(0x20..=0x3f).contains(c))?;
            if !(0x40..=0x7e).contains(&b[i]) {
                // Any other control, DEL or high byte does not end it.
                i += b[i..]
                    .iter()
                    .position(|&c| matches!(c, 0x40..=0x7e | CAN | SUB | ESC))?;
                match b[i] {
                    ESC => return Some((i, Escape::Other)),
                    CAN | SUB => return Some((i + 1, Escape::Other)),
                    _ => {}
                }
            }
            Some((i + 1, Escape::Other))
        }
        // OSC, DCS, APC, PM, SOS: a string ending at ESC \, or BEL for OSC.
        kind @ (b']' | b'P' | b'_' | b'^' | b'X') => {
            let osc = kind == b']';
            for i in 2..b.len() {
                let n = match b[i] {
                    0x07 if osc => i + 1,
                    ESC if *b.get(i + 1)? == b'\\' => i + 2,
                    ESC => return Some((i, Escape::Other)),
                    CAN | SUB => return Some((i + 1, Escape::Other)),
                    _ => continue,
                };
                let kind = if osc {
                    Escape::Osc(&b[2..i])
                } else {
                    Escape::Other
                };
                return Some((n, kind));
            }
            None
        }
        ESC => Some((1, Escape::Other)),
        // Intermediates, as in a charset select, then a final byte.
        0x20..=0x2f => {
            let i = 2 + b[2..].iter().position(|c| !(0x20..=0x2f).contains(c))?;
            Some((if b[i] == ESC { i } else { i + 1 }, Escape::Other))
        }
        _ => Some((2, Escape::Other)),
    }
}

/// Decodes an OSC 8 body `8;params;url` into the url and its id param;
/// `None` for any other OSC. An empty url ends the link.
fn link(osc: &[u8]) -> Option<(&[u8], &[u8])> {
    let (params, url) = split_once(osc.strip_prefix(b"8;")?, b';')?;
    let id = params
        .split(|&c| c == b':')
        .filter_map(|kv| kv.strip_prefix(b"id="))
        .next_back()
        .unwrap_or_default();
    Some((url, id))
}

/// Decodes an OSC 0 or 2 body `2;title` into the title. OSC 1 names the
/// icon alone.
fn window_title(osc: &[u8]) -> Option<&[u8]> {
    match osc {
        [b'0' | b'2', b';', title @ ..] => Some(title),
        _ => None,
    }
}

fn lossy(b: &[u8]) -> Arc<str> {
    String::from_utf8_lossy(b).into()
}

/// The char at the start of `b`, which is not empty, and its length. Each
/// byte of an invalid sequence is one U+FFFD, as a terminal draws it.
fn decode(b: &[u8]) -> (char, usize) {
    let n = match b[0] {
        0..0x80 => 1,
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => 0,
    };
    b.get(..n)
        .and_then(|s| std::str::from_utf8(s).ok())
        .and_then(|s| s.chars().next())
        .map_or((char::REPLACEMENT_CHARACTER, 1), |c| (c, n))
}

/// Applies SGR parameters to `s`: `1;38;5;208`, `38:2::255:0:0` (the
/// T.416 colon form), or empty for a reset.
fn apply_sgr(s: Style, params: &[u8]) -> Style {
    plain_codes(s, params)
        .or_else(|| lone_color(s, params))
        .unwrap_or_else(|| apply_any_sgr(s, params))
}

/// `apply_any_sgr` for codes that take no arguments, of three digits at
/// most: read in one pass, where the many forms of the rest take
/// several. `None` for any other parameters.
fn plain_codes(mut s: Style, params: &[u8]) -> Option<Style> {
    let (mut n, mut digits) = (0, 0);
    for &c in params {
        match c {
            b'0'..=b'9' if digits < 3 => {
                n = n * 10 + i64::from(c - b'0');
                digits += 1;
            }
            b';' if !matches!(n, 38 | 48 | 58) => {
                apply_code(&mut s, n);
                (n, digits) = (0, 0);
            }
            _ => return None,
        }
    }
    if matches!(n, 38 | 48 | 58) {
        return None;
    }
    apply_code(&mut s, n);
    Some(s)
}

/// `apply_any_sgr` for one color and no more, as a highlighter writes
/// it: `38;2;r;g;b` or `38;5;n`, or 48 for the background, each number
/// one to three digits.
fn lone_color(mut s: Style, params: &[u8]) -> Option<Style> {
    let [
        ground @ (b'3' | b'4'),
        b'8',
        b';',
        kind @ (b'2' | b'5'),
        b';',
        rest @ ..,
    ] = params
    else {
        return None;
    };
    let mut rest = rest;
    let mut number = || {
        let digits = rest.iter().take_while(|c| c.is_ascii_digit()).count();
        if !(1..=3).contains(&digits) {
            return None;
        }
        let n = rest[..digits]
            .iter()
            .fold(0, |n, c| n * 10 + i64::from(c - b'0'));
        rest = &rest[digits..];
        // The separator after it, or the end.
        match rest {
            [b';', after @ ..] => rest = after,
            [] => {}
            _ => return None,
        }
        Some(clamp(n))
    };
    let color = if *kind == b'5' {
        Color::Palette(number()?)
    } else {
        Color::Rgb(number()?, number()?, number()?)
    };
    // A number more, or a separator with none after it.
    if !rest.is_empty() || params.ends_with(b";") {
        return None;
    }
    match ground {
        b'3' => s.fg = color,
        _ => s.bg = color,
    }
    Some(s)
}

/// Applies a code that takes no arguments.
fn apply_code(s: &mut Style, n: i64) {
    match n {
        0 => *s = Style::default(),
        1 => s.attrs.insert(Attrs::BOLD),
        2 => s.attrs.insert(Attrs::DIM),
        3 => s.attrs.insert(Attrs::ITALIC),
        4 => s.attrs.insert(Attrs::UNDERLINE),
        7 => s.attrs.insert(Attrs::REVERSE),
        9 => s.attrs.insert(Attrs::STRIKE),
        22 => s.attrs.remove(Attrs::BOLD | Attrs::DIM),
        23 => s.attrs.remove(Attrs::ITALIC),
        24 => s.attrs.remove(Attrs::UNDERLINE),
        27 => s.attrs.remove(Attrs::REVERSE),
        29 => s.attrs.remove(Attrs::STRIKE),
        30..=37 => s.fg = Color::Palette((n - 30) as u8),
        39 => s.fg = Color::Default,
        40..=47 => s.bg = Color::Palette((n - 40) as u8),
        49 => s.bg = Color::Default,
        90..=97 => s.fg = Color::Palette((n - 90 + 8) as u8),
        100..=107 => s.bg = Color::Palette((n - 100 + 8) as u8),
        _ => {}
    }
}

/// `apply_sgr` for parameters of any form.
fn apply_any_sgr(mut s: Style, mut params: &[u8]) -> Style {
    if params.is_empty() {
        return Style::default();
    }
    let mut more = true;
    while more {
        let group;
        (group, params, more) = cut(params, b';');
        let (code, sub, has_sub) = cut(group, b':');
        let n = atoi(code);
        match n {
            // 4:0 is "no underline"; 4:1 to 4:5 are underline styles.
            4 if has_sub && cut(sub, b':').0 == b"0" => s.attrs.remove(Attrs::UNDERLINE),
            // 58 is underline color: its arguments are taken, then dropped.
            38 | 48 | 58 => {
                let (mut args, mut sep) = (sub, b':');
                if !has_sub && more {
                    (args, params, more) = take_color_args(params);
                    sep = b';';
                }
                match (n, extended_color(args, sep)) {
                    (38, Some(c)) => s.fg = c,
                    (48, Some(c)) => s.bg = c,
                    _ => {}
                }
            }
            _ => apply_code(&mut s, n),
        }
    }
    s
}

/// Cuts the semicolon-form arguments of a 38, 48 or 58 from the groups
/// after it: `5;n` or `2;r;g;b`. A malformed tail is taken whole and
/// yields nothing.
fn take_color_args(rest: &[u8]) -> (&[u8], &[u8], bool) {
    let k = match cut(rest, b';').0 {
        b"5" => 2,
        b"2" => 4,
        _ => 0,
    };
    if k == 0 || count(rest, b';') + 1 < k {
        return (b"", b"", false);
    }
    cut_after(rest, b';', k)
}

/// Decodes `5 n` or `2 [colorspace] r g b` arguments, separated by `sep`.
fn extended_color(args: &[u8], sep: u8) -> Option<Color> {
    let (kind, rest, _) = cut(args, sep);
    let n = count(args, sep) + 1;
    match kind {
        b"5" if n >= 2 => Some(Color::Palette(clamp(atoi(rest)))),
        b"2" if n >= 4 => {
            let (_, rgb, _) = cut_after(args, sep, n - 3);
            let (r, gb, _) = cut(rgb, sep);
            let (g, b, _) = cut(gb, sep);
            Some(Color::Rgb(clamp(atoi(r)), clamp(atoi(g)), clamp(atoi(b))))
        }
        _ => None,
    }
}

fn split_once(b: &[u8], sep: u8) -> Option<(&[u8], &[u8])> {
    let i = b.iter().position(|&c| c == sep)?;
    Some((&b[..i], &b[i + 1..]))
}

/// Splits `b` at the first `sep`: the field before it, the rest after, and
/// whether there was one.
fn cut(b: &[u8], sep: u8) -> (&[u8], &[u8], bool) {
    split_once(b, sep).map_or((b, b"", false), |(h, t)| (h, t, true))
}

/// Splits `b` after its `k`-th field, which must exist.
fn cut_after(b: &[u8], sep: u8, k: usize) -> (&[u8], &[u8], bool) {
    let mut end = 0;
    for _ in 0..k {
        let Some(i) = b[end..].iter().position(|&c| c == sep) else {
            return (b, b"", false);
        };
        end += i + 1;
    }
    (&b[..end - 1], &b[end..], true)
}

fn count(b: &[u8], sep: u8) -> usize {
    b.iter().filter(|&&c| c == sep).count()
}

/// The decimal in `b`: 0 for anything but digits and a sign, the nearest
/// extreme out of range.
fn atoi(b: &[u8]) -> i64 {
    let (neg, digits) = match b {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        _ => (false, b),
    };
    let mut n: i64 = 0;
    for &c in digits {
        if !c.is_ascii_digit() {
            return 0;
        }
        n = n.saturating_mul(10).saturating_add((c - b'0').into());
    }
    if neg { -n } else { n }
}

fn clamp(n: i64) -> u8 {
    n.clamp(0, 255) as u8
}

/// Whether `c` joins the char before it, with no cell of its own.
fn is_mark(c: char) -> bool {
    !c.is_ascii() && c.width() == Some(0)
}

/// Strikes the char `after` a backspace starts with over the last of
/// `text`, as a printer would, and returns its length in bytes: a char
/// over itself is bold, a char and `_` are the char underlined, and of
/// any other two the later stays. `_` over `_` is underlined after an
/// underlined char, else bold. With no char on either side it returns
/// 0, the backspace being dropped.
///
/// `open` is the run not yet closed: where it starts, its style and
/// its link. The char struck is given a closed run, one with the run
/// before it when their styles are the same.
// Out of line: `parse` is slower with this in it, backspace or none.
#[cold]
#[inline(never)]
fn overstrike(
    after: &[u8],
    (text, floor): (&mut Vec<char>, usize),
    runs: &mut Option<&mut Vec<Run>>,
    (start, style, link): (&mut usize, Style, &Option<Link>),
) -> usize {
    // A letter and its combining marks are struck as one.
    // None before `floor` is the line's to strike.
    let k = floor
        + (text[floor..].iter())
            .rposition(|&c| !is_mark(c))
            .unwrap_or(0);
    let Some(&under) = text.get(k) else {
        return 0;
    };
    if matches!(under, '\t' | '\r') || after.first().is_none_or(|&b| b < 0x20 || b == 0x7f) {
        return 0;
    }
    let (over, mut n) = decode(after);
    if over.is_control() {
        return 0;
    }
    // The marks after it take the place of those under, one for one:
    // any others are text of their own.
    let mut marks = 0;
    while k + 1 + marks < text.len() && n < after.len() {
        let (mark, len) = decode(&after[n..]);
        if !is_mark(mark) {
            break;
        }
        text[k + 1 + marks] = mark;
        (marks, n) = (marks + 1, n + len);
    }
    let struck = |r: &Run| r.end == k && r.style != style;
    let attrs = match (under, over) {
        ('_', '_') => match runs.as_ref().and_then(|r| r.last()) {
            Some(r) if *start == k && struck(r) && r.style.attrs.contains(Attrs::UNDERLINE) => {
                Attrs::UNDERLINE
            }
            _ => Attrs::BOLD,
        },
        ('_', _) | (_, '_') => Attrs::UNDERLINE,
        _ if under == over => Attrs::BOLD,
        _ => Attrs::default(),
    };
    if over != '_' {
        text[k] = over;
        // The marks it does not have go with the char they were on.
        text.truncate(k + 1 + marks);
    }
    let end = text.len();
    let Some(runs) = runs else {
        return n;
    };
    // The style and link the char has so far: the open run's, or those
    // of the run closed on it.
    let (mut was, mut on) = (style, link.clone());
    // A style may change between a char and its marks: the runs closed
    // on any of them give way, the char's own deciding the style.
    let mut closed = false;
    while let Some(r) = runs.last_mut().filter(|r| r.end > k) {
        (was, on, closed) = (r.style, r.link.clone(), true);
        if r.start < k {
            r.end = k;
            break;
        }
        runs.pop();
    }
    if !closed {
        if was.with(attrs) == was {
            return n;
        }
        if k > *start {
            runs.push(Run {
                start: *start,
                end: k,
                style,
                link: link.clone(),
            });
        }
    }
    let now = was.with(attrs);
    match runs.last_mut() {
        Some(r) if r.end == k && r.style == now && r.link == on => r.end = end,
        _ => runs.push(Run {
            start: k,
            end,
            style: now,
            link: on,
        }),
    }
    *start = end;
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::style::{Attrs, Color, Style};

    fn run(start: usize, end: usize, style: Style) -> Run {
        Run {
            start,
            end,
            style,
            link: None,
        }
    }

    fn linked(start: usize, end: usize, style: Style, url: &str, id: &str) -> Run {
        Run {
            start,
            end,
            style,
            link: Some(Link {
                url: url.into(),
                id: id.into(),
            }),
        }
    }

    fn parse(p: &mut Parser, line: &[u8]) -> (String, Vec<Run>) {
        let (mut text, mut runs) = (Vec::new(), Vec::new());
        p.parse(line, &mut text, &mut runs);
        (text.into_iter().collect(), runs)
    }

    fn runs_of(line: &[u8]) -> Vec<Run> {
        parse(&mut Parser::default(), line).1
    }

    fn red() -> Style {
        Style::default().fg(Color::Palette(1))
    }

    #[test]
    fn parse_text() {
        let tests: &[(&str, &[u8], &str)] = &[
            ("plain", "héllo".as_bytes(), "héllo"),
            ("csi skipped", b"a\x1b[2Kb", "ab"),
            ("osc bel", b"a\x1b]0;title\x07b", "ab"),
            ("osc st", b"a\x1b]8;;\x1b\\b", "ab"),
            ("charset", b"a\x1b(Bb", "ab"),
            ("dcs st", b"a\x1bPq#0;2;0;0;0#0~~@@\x1b\\b", "ab"),
            ("apc st", b"a\x1b_Gf=100,a=T;AAAA\x1b\\b", "ab"),
            ("pm st", b"a\x1b^x\x1b\\b", "ab"),
            ("sos st", b"a\x1bXx\x1b\\b", "ab"),
            ("truncated apc", b"abc\x1b_Gf=100", "abc"),
            ("esc single", b"a\x1b7b", "ab"),
            ("c0 dropped", b"a\x07b\x0cc", "abc"),
            ("del dropped", b"a\x7fb", "ab"),
            (
                "c1 dropped",
                "a\u{9b}2Jb x\u{9d}52;c;aGk=\u{9c}y".as_bytes(),
                "a2Jb x52;c;aGk=y",
            ),
            ("tab and cr kept", b"a\tb\rc", "a\tb\rc"),
            ("truncated csi", b"abc\x1b[3", "abc"),
            ("truncated esc", b"abc\x1b", "abc"),
            ("truncated osc", b"abc\x1b]8;;foo", "abc"),
            ("truncated charset", b"abc\x1b(", "abc"),
            ("invalid utf8", b"a\xffb", "a\u{fffd}b"),
            ("empty", b"", ""),
            ("forward", b"a\x1b[Cb\x1b[0Cc\x1b[3Cd", "a b c   d"),
            (
                "forward with more than a count",
                b"a\x1b[1;2Cb\x1b[?2Cc",
                "abc",
            ),
            ("repeat", "ab\x1b[3bé\x1b[b".as_bytes(), "abbbbéé"),
            ("repeat at start", b"\x1b[3ba", "a"),
            ("repeat after forward", b"a\x1b[C\x1b[2b", "a "),
            ("repeat after tab", b"a\t\x1b[2b", "a\t"),
            ("repeat across a dropped escape", b"a\x1b[2K\x1b[2b", "aaa"),
            ("can cancels csi", b"x\x1b[3\x18abc", "xabc"),
            ("sub cancels csi", b"x\x1b[3\x1aabc", "xabc"),
            ("esc ends dcs", b"a\x1bPq\x1b[Kb", "ab"),
            ("can cancels osc", b"a\x1b]0;t\x18b", "ab"),
            ("esc after esc", b"a\x1b\x1b[2Kb", "ab"),
            ("intermediate #", b"x\x1b#8y", "xy"),
            ("intermediate %", b"x\x1b%Gy", "xy"),
            ("intermediate space", b"x\x1b Fy", "xy"),
            ("intermediate -", b"x\x1b-Ay", "xy"),
            ("two intermediates", b"x\x1b(%5y", "xy"),
            ("esc cancels intermediate", b"x\x1b#\x1b[2Ky", "xy"),
            ("truncated intermediate", b"abc\x1b#", "abc"),
        ];
        for &(name, input, want) in tests {
            let (text, runs) = parse(&mut Parser::default(), input);
            assert_eq!(text, want, "{name}: text");
            let n = text.chars().count();
            let want_runs = if n == 0 {
                vec![]
            } else {
                vec![run(0, n, Style::default())]
            };
            assert_eq!(runs, want_runs, "{name}: runs");
        }
    }

    // A huge count stops at MAX_COUNT, as do a line's counts together;
    // strip and Printer fill as parse does.
    /// A char struck over itself is bold, a char and _ are the char
    /// underlined, and both make it both; the chars struck one after
    /// another are one run.
    #[test]
    fn overstrike_styles() {
        let plain = Style::default();
        let bold = plain.bold();
        let under = plain.with(Attrs::UNDERLINE);
        for (line, text, runs) in [
            (&b"a\x08a"[..], "a", vec![run(0, 1, bold)]),
            (b"_\x08a", "a", vec![run(0, 1, under)]),
            (b"a\x08_", "a", vec![run(0, 1, under)]),
            (
                b"_\x08a\x08a",
                "a",
                vec![run(0, 1, bold.with(Attrs::UNDERLINE))],
            ),
            (b"a\x08a\x08a", "a", vec![run(0, 1, bold)]),
            (
                b"a\x08ab\x08b c",
                "ab c",
                vec![run(0, 2, bold), run(2, 4, plain)],
            ),
            (
                b"x _\x08a_\x08b y",
                "x ab y",
                vec![run(0, 2, plain), run(2, 4, under), run(4, 6, plain)],
            ),
            (b"_\x08_", "_", vec![run(0, 1, bold)]),
            (b"_\x08a_\x08_", "a_", vec![run(0, 2, under)]),
            (b"a\x08a_\x08_", "a_", vec![run(0, 2, bold)]),
            (b"a\x08b", "b", vec![run(0, 1, plain)]),
            (b"\xc3\xa9\x08\xc3\xa9", "\u{e9}", vec![run(0, 1, bold)]),
            (b"\x08a", "a", vec![run(0, 1, plain)]),
            (b"a\x08", "a", vec![run(0, 1, plain)]),
            (b"a\x08\x08a", "a", vec![run(0, 1, bold)]),
            (b"\t\x08a", "\ta", vec![run(0, 2, plain)]),
            (b"\x1b[3C\x08a", "   a", vec![run(0, 4, plain)]),
            (
                b"\x1b[31ma\x08ab\x1b[m",
                "ab",
                vec![run(0, 1, red().bold()), run(1, 2, red())],
            ),
            (b"\x1b[1ma\x08ab", "ab", vec![run(0, 2, bold)]),
            (
                b"a\x1b[31m\x08ab",
                "ab",
                vec![run(0, 1, bold), run(1, 2, red())],
            ),
        ] {
            let got = parse(&mut Parser::default(), line);
            assert_eq!(got, (text.to_string(), runs), "{line:?}");
            let mut dst = Vec::new();
            Parser::default().text(line, &mut dst);
            assert_eq!(dst.iter().collect::<String>(), text, "{line:?}");
        }
    }

    #[test]
    fn counts_are_bounded() {
        let many = |esc: &[u8]| {
            let mut line = b"a".to_vec();
            for _ in 0..3 {
                line.extend_from_slice(esc);
            }
            line.push(b'z');
            line
        };
        for (line, want) in [
            (b"\x1b[99999999999999999999C".to_vec(), MAX_COUNT),
            (b"a\x1b[99999b".to_vec(), MAX_COUNT + 1),
            (many(b"\x1b[9999b"), MAX_COUNT + 2),
            (many(b"\x1b[3000C"), MAX_COUNT + 2),
            (many(b"\x1b[3000b\x1b[3000C"), MAX_COUNT + 2),
        ] {
            let (text, _) = parse(&mut Parser::default(), &line);
            assert_eq!(text.chars().count(), want, "{line:?}");
            let mut dst = Vec::new();
            strip(&line, &mut dst);
            assert_eq!(dst.len(), want, "strip {line:?}");
            let out = printed(&mut Printer::new(ViewStyle::Plain, Charset::Utf8), &line);
            assert_eq!(out.len(), want, "print {line:?}");
        }
        // Each line has its own.
        let mut p = Parser::default();
        for _ in 0..2 {
            assert_eq!(parse(&mut p, &many(b"\x1b[9999b")).0.len(), MAX_COUNT + 2);
        }
    }

    // A cursor forward's spaces are in no style or link, as cells it
    // passed were never written; the text after it is back in them. A
    // repeat's chars are in the style in effect.
    #[test]
    fn forward_and_repeat_styles() {
        let d = Style::default();
        let bg = Style::default().bg(Color::Palette(1));
        let tests: &[(&str, &[u8], Vec<Run>)] = &[
            (
                "forward unstyled",
                b"\x1b[41ma\x1b[2Cb",
                vec![run(0, 1, bg), run(1, 3, d), run(3, 4, bg)],
            ),
            (
                "forward at end",
                b"\x1b[41ma\x1b[C",
                vec![run(0, 1, bg), run(1, 2, d)],
            ),
            ("forward plain", b"a\x1b[2Cb", vec![run(0, 4, d)]),
            (
                "repeat in style",
                b"a\x1b[41m\x1b[2b",
                vec![run(0, 1, d), run(1, 3, bg)],
            ),
            (
                "forward unlinked",
                b"\x1b]8;;u\x07a\x1b[Cb",
                vec![
                    linked(0, 1, d, "u", ""),
                    run(1, 2, d),
                    linked(2, 3, d, "u", ""),
                ],
            ),
        ];
        for (name, input, want) in tests {
            assert_eq!(&runs_of(input), want, "{name}");
        }
    }

    #[test]
    fn invalid_utf8_is_replacement() {
        let (mut text, mut runs) = (Vec::new(), Vec::new());
        Parser::default().parse(b"a\xffb", &mut text, &mut runs);
        assert_eq!(text, ['a', '\u{FFFD}', 'b']);
    }

    #[test]
    fn parse_styles() {
        let d = Style::default();
        let red = red();
        let rgb = Color::Rgb(1, 2, 3);
        let tests: &[(&str, &[u8], Vec<Run>)] = &[
            (
                "fg then reset",
                b"\x1b[31mred\x1b[0m plain",
                vec![run(0, 3, red), run(3, 9, d)],
            ),
            (
                "modifier mode is not a reset",
                b"\x1b[31mred\x1b[>4;2m x\x1b[?5m y",
                vec![run(0, 7, red)],
            ),
            (
                "bold underline",
                b"\x1b[1;4mx",
                vec![run(0, 1, d.with(Attrs::BOLD | Attrs::UNDERLINE))],
            ),
            (
                "256 semicolon",
                b"\x1b[38;5;208mx",
                vec![run(0, 1, d.fg(Color::Palette(208)))],
            ),
            (
                "256 colon",
                b"\x1b[38:5:208mx",
                vec![run(0, 1, d.fg(Color::Palette(208)))],
            ),
            (
                "rgb semicolon",
                b"\x1b[38;2;1;2;3mx",
                vec![run(0, 1, d.fg(rgb))],
            ),
            (
                "rgb colon colorspace",
                b"\x1b[38:2::1:2:3mx",
                vec![run(0, 1, d.fg(rgb))],
            ),
            (
                "rgb bg colon",
                b"\x1b[48:2:1:2:3mx",
                vec![run(0, 1, d.bg(rgb))],
            ),
            (
                "bright fg",
                b"\x1b[93mx",
                vec![run(0, 1, d.fg(Color::Palette(11)))],
            ),
            (
                "bright bg",
                b"\x1b[103mx",
                vec![run(0, 1, d.bg(Color::Palette(11)))],
            ),
            (
                "basic bg",
                b"\x1b[44mx",
                vec![run(0, 1, d.bg(Color::Palette(4)))],
            ),
            (
                "empty sgr resets",
                b"\x1b[31ma\x1b[mb",
                vec![run(0, 1, red), run(1, 2, d)],
            ),
            (
                "bold off",
                b"\x1b[1mbold\x1b[22mnot",
                vec![run(0, 4, d.bold()), run(4, 7, d)],
            ),
            (
                "two sgrs one run",
                b"\x1b[31m\x1b[1mx",
                vec![run(0, 1, red.bold())],
            ),
            ("same style no split", b"a\x1b[mb", vec![run(0, 2, d)]),
            (
                "all attrs",
                b"\x1b[2;3;7;9mx",
                vec![run(
                    0,
                    1,
                    d.with(Attrs::DIM | Attrs::ITALIC | Attrs::REVERSE | Attrs::STRIKE),
                )],
            ),
            (
                "attrs off",
                b"\x1b[3;7;9m\x1b[23;27;29mx",
                vec![run(0, 1, d)],
            ),
            ("fg default", b"\x1b[31m\x1b[39mx", vec![run(0, 1, d)]),
            ("bg default", b"\x1b[44m\x1b[49mx", vec![run(0, 1, d)]),
            (
                "underline style on",
                b"\x1b[4:3mx",
                vec![run(0, 1, d.with(Attrs::UNDERLINE))],
            ),
            (
                "underline style off",
                b"\x1b[4m\x1b[4:0mx",
                vec![run(0, 1, d)],
            ),
            (
                "underline color ignored",
                b"\x1b[58:2:1:2:3mx",
                vec![run(0, 1, d)],
            ),
            ("malformed 256", b"\x1b[38;5mx", vec![run(0, 1, d)]),
            (
                "malformed rgb takes the tail",
                b"\x1b[38;2;1;1mx",
                vec![run(0, 1, d)],
            ),
            (
                "rgb then bold",
                b"\x1b[38;2;1;2;3;1mx",
                vec![run(0, 1, d.fg(rgb).bold())],
            ),
            (
                "huge code ignored",
                b"\x1b[31m\x1b[99999999999999999999mx",
                vec![run(0, 1, red)],
            ),
            ("unknown code ignored", b"\x1b[99mx", vec![run(0, 1, d)]),
            (
                "kitty line prefix",
                b"\x1b[m\x1b[31mx",
                vec![run(0, 1, red)],
            ),
            (
                "esc cancels csi",
                b"\x1b[31\x1b[1mbold",
                vec![run(0, 4, d.bold())],
            ),
            (
                "esc ends osc",
                b"a\x1b]0;t\x1b[31mb\x07c",
                vec![run(0, 1, d), run(1, 3, red)],
            ),
        ];
        for (name, input, want) in tests {
            assert_eq!(&runs_of(input), want, "{name}");
        }
    }

    // The forms read in one pass are applied as the general parser
    // applies them, and every other form is left to it: fields of each
    // kind in each place, a color's numbers of no digit to four, and a
    // separator with nothing after it.
    #[test]
    fn sgr_read_in_one_pass_is_as_any_form() {
        let fields: &[&str] = &[
            "",
            "0",
            "1",
            "4",
            "7",
            "07",
            "22",
            "39",
            "100",
            "107",
            "999",
            "1000",
            "38",
            "48",
            "58",
            "2",
            "5",
            "255",
            "256",
            "4:0",
            "4:3",
            "38:5:9",
            "38:2::1:2:3",
            "48:2:1:2:3",
        ];
        let numbers = ["", "0", "7", "42", "255", "256", "0255", "1234", "1:2", "x"];
        let mut cases: Vec<String> = Vec::new();
        for a in fields {
            cases.push(a.to_string());
            for b in fields {
                cases.push(format!("{a};{b}"));
                for c in fields {
                    cases.push(format!("{a};{b};{c}"));
                }
            }
        }
        for ground in ["38", "48", "58", "3", "380"] {
            for a in numbers {
                for tail in ["", ";", ";1", ";;"] {
                    cases.push(format!("{ground};5;{a}{tail}"));
                    cases.push(format!("1;{ground};5;{a}{tail}"));
                }
                for b in numbers {
                    for c in numbers {
                        for tail in ["", ";", ";1"] {
                            cases.push(format!("{ground};2;{a};{b};{c}{tail}"));
                        }
                    }
                }
            }
        }
        let styled = Style {
            attrs: Attrs::BOLD | Attrs::UNDERLINE,
            ..red().bg(Color::Rgb(1, 2, 3))
        };
        for case in &cases {
            for from in [Style::default(), styled] {
                assert_eq!(
                    apply_sgr(from, case.as_bytes()),
                    apply_any_sgr(from, case.as_bytes()),
                    "{case:?}"
                );
            }
        }
        // Each is read in one pass, not just left to the general parser.
        let d = Style::default();
        let bold = Style {
            attrs: Attrs::BOLD,
            ..red()
        };
        assert_eq!(plain_codes(d, b"1;31"), Some(bold));
        assert_eq!(plain_codes(d, b"38;5;1"), None);
        assert_eq!(lone_color(d, b"38;5;1"), Some(red()));
        assert_eq!(
            lone_color(d, b"48;2;1;2;3"),
            Some(d.bg(Color::Rgb(1, 2, 3)))
        );
        assert_eq!(lone_color(d, b"38;2;1;2;3;"), None);
    }

    #[test]
    fn sgr_blink_and_double_underline_are_ignored() {
        for code in [&b"\x1b[5mx"[..], b"\x1b[6mx", b"\x1b[21mx", b"\x1b[25mx"] {
            let mut line = b"\x1b[31m".to_vec();
            line.extend_from_slice(code);
            assert_eq!(runs_of(&line), [run(0, 1, red())], "{code:?}");
        }
    }

    #[test]
    fn osc8_empty_url_keeps_id() {
        assert_eq!(
            runs_of(b"\x1b]8;id=k;\x1b\\a"),
            [linked(0, 1, Style::default(), "", "k")]
        );
    }

    #[test]
    fn style_carries_across_lines() {
        let mut p = Parser::default();
        parse(&mut p, b"\x1b[31mline one");
        assert_eq!(parse(&mut p, b"two").1, [run(0, 3, red())]);
        assert_eq!(
            parse(&mut p, b"\x1b[mthree").1,
            [run(0, 5, Style::default())]
        );
    }

    #[test]
    fn parse_links() {
        let d = Style::default();
        let red = red();
        let tests: &[(&str, &[u8], Vec<Run>)] = &[
            (
                "link st",
                b"\x1b]8;;http://x\x1b\\a\x1b]8;;\x1b\\b",
                vec![linked(0, 1, d, "http://x", ""), run(1, 2, d)],
            ),
            (
                "link bel",
                b"\x1b]8;;http://x\x07a\x1b]8;;\x07b",
                vec![linked(0, 1, d, "http://x", ""), run(1, 2, d)],
            ),
            (
                "link id",
                b"\x1b]8;id=k;http://x\x1b\\a",
                vec![linked(0, 1, d, "http://x", "k")],
            ),
            (
                "other params ignored",
                b"\x1b]8;foo=1:id=k;http://x\x1b\\a",
                vec![linked(0, 1, d, "http://x", "k")],
            ),
            (
                "sgr inside link",
                b"\x1b]8;;http://x\x1b\\\x1b[31ma\x1b[0mb\x1b]8;;\x1b\\",
                vec![
                    linked(0, 1, red, "http://x", ""),
                    linked(1, 2, d, "http://x", ""),
                ],
            ),
            (
                "new link drops id",
                b"\x1b]8;id=k;http://x\x1b\\a\x1b]8;;http://y\x1b\\b",
                vec![
                    linked(0, 1, d, "http://x", "k"),
                    linked(1, 2, d, "http://y", ""),
                ],
            ),
            (
                "other osc ignored",
                b"\x1b]0;title\x07a",
                vec![run(0, 1, d)],
            ),
            (
                "malformed osc 8",
                b"\x1b]8;http://x\x07a",
                vec![run(0, 1, d)],
            ),
            (
                "control in url or id",
                b"\x1b]8;;http://x\x1b\\a\x1b]8;;http://y\x1b]52;c;aGk=\x1b\\b\x1b]8;id=\x7f;http://z\x07c",
                vec![linked(0, 3, d, "http://x", "")],
            ),
        ];
        for (name, input, want) in tests {
            assert_eq!(&runs_of(input), want, "{name}");
        }
    }

    #[test]
    fn link_carries_across_lines() {
        let mut p = Parser::default();
        parse(&mut p, b"\x1b]8;;http://x\x1b\\one");
        assert_eq!(
            parse(&mut p, b"two").1,
            [linked(0, 3, Style::default(), "http://x", "")]
        );
    }

    // Skip leaves the parser where parse would, line after line, escapes
    // cut off at a line end included.
    #[test]
    fn skip_matches_parse() {
        let lines: &[&[u8]] = &[
            b"plain",
            b"\x1b[31mred",
            b"still red",
            b"\x1b]8;;http://x\x1b\\link",
            b"\x1b[1mbold in link",
            b"\x1b[0mreset keeps link",
            b"\x1b]8;;\x07unlinked",
            b"\x1b(Bcharset",
            b"cut \x1b[3",
            b"after cut",
            "\x1b[38;2;1;2;3mrgb ü \x1b[4:0mno underline".as_bytes(),
            b"\x1b]0;title\x07title",
            b"\x1b]2;\x07cleared",
            b"\x1b]8;;http://x\x1b[1mcut by esc",
            b"\x1b[3\x1b[0mcsi cut by esc",
            b"\x1b#\x1b]8;;\x07cut intermediate",
            b"",
        ];
        let (mut by_parse, mut by_skip) = (Parser::default(), Parser::default());
        for l in lines {
            parse(&mut by_parse, l);
            by_skip.skip(l);
            assert_eq!(by_parse, by_skip, "after {:?}", String::from_utf8_lossy(l));
        }
    }

    // The window title OSC 0 or 2 sets carries across lines like the
    // link until set again; an empty title clears it.
    #[test]
    fn title() {
        let tests: &[(&str, &[u8], &str)] = &[
            ("osc 2 bel", b"\x1b]2;vedi\x07text", "vedi"),
            ("osc 2 st", b"\x1b]2;vedi\x1b\\text", "vedi"),
            ("osc 0", b"\x1b]0;both\x07", "both"),
            ("osc 1 is the icon", b"\x1b]1;icon\x07", "was"),
            ("empty clears", b"\x1b]2;\x07", ""),
            ("last wins", b"\x1b]2;one\x07\x1b[31m\x1b]0;two\x07", "two"),
            ("semicolons kept", b"\x1b]2;a;b\x07", "a;b"),
            ("controls dropped", b"\x1b]2;a\xc2\x9bb\x7fc\x07", "abc"),
            ("no osc keeps it", b"plain \x1b[1mtext", "was"),
            ("link is not a title", b"\x1b]8;;http://x\x07", "was"),
            ("cut off", b"\x1b]2;ved", "was"),
            ("sgr reset keeps it", b"\x1b[0m", "was"),
        ];
        for &(name, input, want) in tests {
            let mut p = Parser::default();
            parse(&mut p, b"\x1b]2;was\x07");
            parse(&mut p, input);
            assert_eq!(p.title(), want, "{name}");
        }
    }

    // Skip says whether the line set a title, the same one again and an
    // empty one included.
    #[test]
    fn skip_reports_title() {
        let tests: &[(&[u8], bool)] = &[
            (b"\x1b]2;hunk\x07@@", true),
            (b"\x1b[34m\x1b]0;hunk\x1b\\@@\x1b[0m", true),
            (b"\x1b]2;\x07", true),
            (b"plain \x1b[1mtext", false),
            (b"\x1b]8;;http://x\x07link", false),
            (b"\x1b]1;icon\x07", false),
            (b"\x1b]2;cut", false),
        ];
        let mut p = Parser::default();
        for &(input, want) in tests {
            assert_eq!(p.skip(input), want, "{:?}", String::from_utf8_lossy(input));
        }
    }

    // text gives parse's chars, into a reused vec, and moves the state the
    // same way.
    #[test]
    fn text_matches_parse() {
        let lines: &[&[u8]] = &[
            b"a\x1b[31mb",
            b"c\td\x01e",
            "ü\x1b]8;;u\x07x".as_bytes(),
            b"cut \x1b[3",
            b"after",
        ];
        let (mut p, mut q) = (Parser::default(), Parser::default());
        let mut dst = vec!['?'; 8];
        for l in lines {
            let (want, _) = parse(&mut p, l);
            q.text(l, &mut dst);
            assert_eq!(dst.iter().collect::<String>(), want);
            assert_eq!(p, q);
        }
    }

    // A clone keeps the state at the clone.
    #[test]
    fn parser_is_a_value() {
        let mut p = Parser::default();
        parse(&mut p, b"\x1b[31m");
        let mut q = p.clone();
        parse(&mut p, b"\x1b[0m");
        assert_eq!(parse(&mut q, b"x").1, [run(0, 1, red())]);
    }

    // Strip keeps every byte outside an escape, and nothing from a cut-off
    // escape on.
    #[test]
    fn strip_drops_escapes() {
        let tests: &[(&[u8], &[u8])] = &[
            (b"plain", b"plain"),
            (b"", b""),
            (b"fo\x1b[31mo\x1b[0m", b"foo"),
            (b"\x1b]0;title\x07a\x1b]8;;http://x\x1b\\b", b"ab"),
            (b"a\x1b(Bb\x1b=c", b"abc"),
            (b"a\x01b\tc\r", b"a\x01b\tc\r"),
            (b"caf\xc3\xa9 \xff", b"caf\xc3\xa9 \xff"),
            (b"ab\x1b[3", b"ab"),
            (b"ab\x1b]0;foo", b"ab"),
            (b"a\x1b[2Cb", b"a  b"),
            (b"\x1b[31ma\x1b[Cb", b"a b"),
            ("é\x1b[2b".as_bytes(), "ééé".as_bytes()),
            (b"a\x1b[C\x1b[2b", b"a "),
            (b"\t\x1b[2b", b"\t"),
            (b"\x1b[2b", b""),
            (b"a\x1b[3\x1b[1mb", b"ab"),
            (b"a\x1b[3\x18b", b"ab"),
            (b"a\x1b]0;t\x1b[31mb\x07c", b"ab\x07c"),
            (b"x\x1b#8y\x1b Fz", b"xyz"),
        ];
        let mut dst = b"stale".to_vec();
        for &(input, want) in tests {
            strip(input, &mut dst);
            assert_eq!(dst, want, "{:?}", String::from_utf8_lossy(input));
        }
    }

    // A block is stripped whole to what strip leaves of each line, or
    // not at all: an escape that is no CSI, stands for text or does not
    // end in its line is left to strip.
    #[test]
    fn strip_block_strips_each_line() {
        let whole: &[&[u8]] = &[
            b"plain\nfo\x1b[31mo\x1b[0m\n\n\x1b[1;38;5;9mred\x1b[K\r\nend",
            b"a\x1b[?25lb\x1b[ qc\n",
            b"",
        ];
        let mut dst = b"stale".to_vec();
        for &block in whole {
            assert!(strip_block(block, &mut dst), "{block:?}");
            assert_eq!(dst, each_line_stripped(block), "{block:?}");
        }
        let apart: &[&[u8]] = &[
            b"a\x1b[2Cb\n",
            b"ab\x1b[2b\n",
            b"\x1b]0;title\x07a\n",
            b"a\x1b(Bb\n",
            b"ab\x1b[3\ncd\n",
            b"a\x1b[3\x18b\n",
            b"a\x1b[3\x1b[1mb\n",
            b"ab\x1b[3",
            b"ab\x1b",
        ];
        for &block in apart {
            assert!(!strip_block(block, &mut dst), "{block:?}");
        }
    }

    /// What `strip` leaves of each line of `block`, and the `\n`s.
    fn each_line_stripped(block: &[u8]) -> Vec<u8> {
        let (mut want, mut line) = (Vec::new(), Vec::new());
        for l in block.split_inclusive(|&c| c == b'\n') {
            let (body, end) = match l.strip_suffix(b"\n") {
                Some(body) => (body, &b"\n"[..]),
                None => (l, &b""[..]),
            };
            strip(body, &mut line);
            want.extend_from_slice(&line);
            want.extend_from_slice(end);
        }
        want
    }

    // Escapes are found eight bytes at a time, read eight parameter
    // bytes at a time, and the text between two copied 32 bytes at a
    // time: each length around those, at each offset in a word and from
    // the block's end.
    #[test]
    fn strip_block_at_each_offset_and_length() {
        let lens = [0, 1, 6, 7, 8, 9, 15, 16, 17, 31, 32, 33, 40];
        let mut dst = Vec::new();
        for lead in 0..9 {
            for text in lens {
                for params in lens {
                    for tail in 0..10 {
                        let mut block = vec![b'a'; lead];
                        for (i, last) in b"mKm".iter().copied().enumerate() {
                            block.extend_from_slice(b"\x1b[");
                            block.extend(repeat_n(b'1', params));
                            block.push(last);
                            block.extend((0..text).map(|j| b"bcd\n"[(i + j) % 4]));
                        }
                        block.extend_from_slice(b"\x1b[m");
                        block.extend(repeat_n(b'e', tail));
                        let case = format!("{lead} {text} {params} {tail}");
                        assert!(strip_block(&block, &mut dst), "{case}");
                        assert_eq!(dst, each_line_stripped(&block), "{case}");
                        // One that ends in no line, is no CSI or stands
                        // for text.
                        let whole = block.len() - tail;
                        for (bad, newline) in [
                            (&b"\x1b[1"[..], true),
                            (b"\x1b", false),
                            (b"\x1b[1C", false),
                            (b"\x1b]", false),
                        ] {
                            let mut block = block[..whole].to_vec();
                            block.extend_from_slice(bad);
                            if newline && tail > 0 {
                                block.push(b'\n');
                            }
                            block.extend(repeat_n(b'e', tail));
                            assert!(!strip_block(&block, &mut dst), "{case} {bad:?}");
                        }
                    }
                }
            }
        }
    }

    // A repeat after invalid bytes repeats one, as parse repeats one
    // U+FFFD, so repeats grow the line by their counts and no more.
    #[test]
    fn strip_repeats_one_invalid_byte() {
        let input = b"a\x80\x80\x1b[100b\x1b[100b\x1b[100bz";
        let mut dst = Vec::new();
        strip(input, &mut dst);
        let mut want = b"a".to_vec();
        want.extend([0x80; 302]);
        want.push(b'z');
        assert_eq!(dst, want);
        let (text, _) = parse(&mut Parser::default(), input);
        assert_eq!(text.chars().count(), dst.len());
        for (input, want) in [
            (
                "\u{20ac}\x1b[2b".as_bytes(),
                "\u{20ac}\u{20ac}\u{20ac}".as_bytes(),
            ),
            (b"\xe2\x82\x1b[2b", b"\xe2\x82\x82\x82"),
        ] {
            strip(input, &mut dst);
            assert_eq!(dst, want, "{input:?}");
        }
    }

    fn printed(p: &mut Printer, line: &[u8]) -> Vec<u8> {
        let mut out = b"stale".to_vec();
        p.line(line, &mut out);
        out
    }

    fn ended(p: &mut Printer) -> Vec<u8> {
        let mut out = b"stale".to_vec();
        p.end(&mut out);
        out
    }

    // A Printer keeps text, SGR and OSC 8 and drops what else could act on
    // the terminal: other escapes, one cut off by the line's end, controls,
    // and a CSI ending in m that is not SGR. A carriage return is spelled
    // out.
    #[test]
    fn printer_keeps_colors_and_links() {
        let tests: &[(&[u8], &[u8])] = &[
            (b"plain", b"plain"),
            (b"", b""),
            (b"a\tb", b"a\tb"),
            (b"\x1b[31mred\x1b[0m", b"\x1b[31mred\x1b[0m"),
            (
                b"\x1b[38:2::1:2:3;4:3mx\x1b[m",
                b"\x1b[38:2::1:2:3;4:3mx\x1b[m",
            ),
            (
                b"\x1b]8;id=a;http://x\x07link\x1b]8;;\x1b\\",
                b"\x1b]8;id=a;http://x\x07link\x1b]8;;\x1b\\",
            ),
            (b"\x1b]2;hunk\x07@@ one", b"@@ one"),
            (b"a\x1b]52;c;aGk=\x07b", b"ab"),
            (b"a\x1b]1337;File=x\x07b", b"ab"),
            (b"a\x1b[2J\x1b[H\x1b[3Ab", b"ab"),
            (b"a\x1b[>4;2mb", b"ab"),
            (b"a\x1b[?1049hb", b"ab"),
            (b"a\x1bP+q\x1b\\b\x1bcc", b"abc"),
            (b"ab\x1b]52;cut", b"ab"),
            (b"ab\x1b[31", b"ab"),
            (b"real\rfake\x08\x07\x7f\x0e", b"real^Mfake"),
            ("a\u{9b}2Jb\u{9d}52;c\u{9c}".as_bytes(), b"a2Jb52;c"),
            (b"a\x9b2Jb", "a\u{fffd}2Jb".as_bytes()),
            ("\x1b]8;;http://x\u{9c}\x07a".as_bytes(), b"a"),
            (b"\x1b]8;;http://\xffx\x07a", b"a"),
            (b"a\x1b[2Cb", b"a  b"),
            (b"\x1b[41ma\x1b[2Cb", b"\x1b[41ma\x1b[m  \x1b[0;41mb"),
            (
                b"\x1b]8;;http://x\x07a\x1b[Cb",
                b"\x1b]8;;http://x\x07a\x1b]8;;\x1b\\ \x1b]8;;http://x\x1b\\b",
            ),
            (b"ab\x1b[2b", b"abbb"),
            ("é\x1b[b".as_bytes(), "éé".as_bytes()),
            (b"\x1b[31ma\x1b[2b", b"\x1b[31maaa"),
            (b"a\t\x1b[2b", b"a\t"),
            (b"a\x1b[C\x1b[2b", b"a "),
            (b"\x1b[31\x1b[1mb", b"\x1b[1mb"),
            (b"a\x1b]8;;http://x\x1b[1mb", b"a\x1b[1mb"),
            (b"x\x1b#8y\x1b[3\x18z", b"xyz"),
            // A link dropped for its bytes leaves the one before in effect.
            (
                b"\x1b]8;;http://x\x07a\x1b]8;;http://\xffy\x07b\x1b[Cc",
                b"\x1b]8;;http://x\x07ab\x1b]8;;\x1b\\ \x1b]8;;http://x\x1b\\c",
            ),
        ];
        for &(input, want) in tests {
            let got = printed(&mut Printer::new(ViewStyle::Color, Charset::Utf8), input);
            assert_eq!(
                got,
                want,
                "line({:?}) = {:?}",
                String::from_utf8_lossy(input),
                String::from_utf8_lossy(&got)
            );
        }
    }

    // End resets a style and closes a link the text left on, across lines,
    // and adds nothing when it left neither.
    /// A bidi control goes out named in every view, and as its bytes
    /// where chars above ASCII are spelled; a joiner goes out as it is.
    #[test]
    fn printer_names_bidi_controls() {
        let text = "a\u{202e}b\u{2066}c\u{200d}".as_bytes();
        for view in [ViewStyle::Color, ViewStyle::Plain, ViewStyle::Raw] {
            let got = printed(&mut Printer::new(view, Charset::Utf8), text);
            assert_eq!(
                String::from_utf8(got).unwrap(),
                "a<U+202E>b<U+2066>c\u{200d}",
                "{view:?}"
            );
        }
        let got = printed(&mut Printer::new(ViewStyle::Color, Charset::Ascii), text);
        assert!(got.starts_with(b"a<E2><80><AE>b"), "spelled as bytes");
        // In a link's address it is percent-encoded, printed and drawn.
        let line = "\x1b]8;;http://x/\u{202e}a\x1b\\t\x1b]8;;\x1b\\".as_bytes();
        let got = printed(&mut Printer::new(ViewStyle::Color, Charset::Utf8), line);
        assert_eq!(
            String::from_utf8(got).unwrap(),
            "\x1b]8;;http://x/%E2%80%AEa\x1b\\t\x1b]8;;\x1b\\"
        );
        let to = Link {
            url: "http://x/\u{2066}".into(),
            id: "\u{202a}".into(),
        };
        let mut out = Vec::new();
        osc8(&mut out, None, Some(&to), Charset::Utf8);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "\x1b]8;id=%E2%80%AA;http://x/%E2%81%A6\x1b\\"
        );
        // Struck over, it is named too.
        let got = printed(
            &mut Printer::new(ViewStyle::Plain, Charset::Utf8),
            "a\x08a\u{202e}".as_bytes(),
        );
        assert_eq!(String::from_utf8(got).unwrap(), "a<U+202E>");
    }

    /// A line with a backspace goes out with its overstruck chars in
    /// bold and underline, and leaves the style and link it ends in.
    #[test]
    fn printer_overstrike() {
        let color = || Printer::new(ViewStyle::Color, Charset::Utf8);
        for (line, want) in [
            (&b"a\x08ab"[..], &b"\x1b[0;1ma\x1b[0mb"[..]),
            (b"_\x08a", b"\x1b[0;4ma\x1b[0m"),
            (b"\x1b[31ma\x08ab", b"\x1b[0;1;31ma\x1b[0;31mb"),
            (b"a\x08b\rc", b"b^Mc"),
        ] {
            assert_eq!(printed(&mut color(), line), want, "{line:?}");
        }
        let mut p = color();
        assert_eq!(
            printed(&mut p, b"\x1b[31ma\x08a"),
            b"\x1b[0;1;31ma\x1b[0;31m"
        );
        assert_eq!(printed(&mut p, b"b"), b"b");
        assert_eq!(ended(&mut p), b"\x1b[m");
        let mut p = Printer::new(ViewStyle::Plain, Charset::Utf8);
        assert_eq!(printed(&mut p, b"\x1b[31ma\x08ab"), b"ab");
        // A letter and its combining marks are struck as one: a style
        // between them changes nothing, and a letter without the marks
        // takes them away.
        for (line, want) in [
            ("e\u{301}\x08e\u{301}", "e\u{301}"),
            ("e\x1b[31m\u{301}\x1b[0m\x08e\u{301}", "e\u{301}"),
            ("e\u{301}\x08X", "X"),
            ("e\x1b[31m\u{301}\x1b[0m\x08Xy", "Xy"),
        ] {
            let mut p = Printer::new(ViewStyle::Plain, Charset::Utf8);
            assert_eq!(
                printed(&mut p, line.as_bytes()),
                want.as_bytes(),
                "{line:?}"
            );
            assert!(
                !printed(&mut color(), line.as_bytes()).is_empty(),
                "{line:?}"
            );
        }
        let mut p = Printer::new(ViewStyle::Raw, Charset::Utf8);
        assert_eq!(printed(&mut p, b"a\x08a"), b"a^Ha");
        let mut p = Printer::new(ViewStyle::Color, Charset::Ascii);
        assert_eq!(
            printed(&mut p, b"\xc3\xa9\x08\xc3\xa9"),
            b"\x1b[0;1m<C3><A9>\x1b[0m"
        );
    }

    #[test]
    fn printer_end() {
        let tests: &[(&[&[u8]], &[u8])] = &[
            (&[b"plain"], b""),
            (&[b"\x1b[31mred\x1b[0m", b"\x1b[1mb\x1b[m"], b""),
            (&[b"\x1b[31mred", b"more"], b"\x1b[m"),
            (&[b"\x1b[0;1mbold"], b"\x1b[m"),
            (&[b"\x1b]8;;http://x\x07link"], b"\x1b]8;;\x1b\\"),
            (&[b"\x1b]8;;http://x\x07link\x1b]8;;\x07"], b""),
            (
                &[b"\x1b[4m\x1b]8;;http://x\x07link"],
                b"\x1b[m\x1b]8;;\x1b\\",
            ),
        ];
        for &(lines, want) in tests {
            let mut p = Printer::new(ViewStyle::Color, Charset::Utf8);
            for line in lines {
                printed(&mut p, line);
            }
            assert_eq!(ended(&mut p), want, "after {lines:?}");
            assert_eq!(ended(&mut p), b"", "second end after {lines:?}");
        }
    }

    // A plain Printer drops SGR and keeps links, and has no style to end.
    #[test]
    fn printer_plain() {
        let mut p = Printer::new(ViewStyle::Plain, Charset::Utf8);
        let line = printed(&mut p, b"\x1b[1;31mred\x1b[0m \x1b]8;;http://x\x07link");
        assert_eq!(line, b"red \x1b]8;;http://x\x07link");
        assert_eq!(ended(&mut p), b"\x1b]8;;\x1b\\");
        let line = printed(&mut p, b"\x1b[41ma\x1b[2Cb\x1b[b");
        assert_eq!(line, b"a  bb");
    }

    // Literal decodes every byte as text: an escape's, a control's, and an
    // invalid one as U+FFFD.
    #[test]
    fn literal_keeps_escapes() {
        let mut dst = vec!['?'; 4];
        literal(b"\x1b[1ma\x07\tb\xff\xc3\xa9\xc2\x9b2J", &mut dst);
        assert_eq!(
            dst.iter().collect::<String>(),
            "\x1b[1ma\x07\tb\u{fffd}\u{e9}2J"
        );
    }

    // A raw Printer spells ESC and every control but tab as the pager draws
    // them, so no sequence reaches the terminal.
    #[test]
    fn printer_raw() {
        let mut p = Printer::new(ViewStyle::Raw, Charset::Utf8);
        let line = printed(
            &mut p,
            "\x1b[31mred\x1b]8;;http://x\x07a\tb\r\x7f\u{9b}2J".as_bytes(),
        );
        assert_eq!(line, b"^[[31mred^[]8;;http://x^Ga\tb^M^?2J");
        assert_eq!(ended(&mut p), b"");
    }

    // With Ascii no byte above 0x7f is printed: 0x9b, inside Û, is CSI
    // to a terminal that does not decode UTF-8. A link's bytes are
    // percent-encoded, and a repeat repeats the spelling.
    #[test]
    fn printer_ascii() {
        let line = "A\u{db}2JB\x1b]8;id=\u{e9};http://x/\u{db}\x07l\x1b]8;;\x07 \u{e9}\x1b[2b";
        let mut p = Printer::new(ViewStyle::Color, Charset::Ascii);
        let out = printed(&mut p, line.as_bytes());
        assert_eq!(
            out,
            b"A<C3><9B>2JB\x1b]8;id=%C3%A9;http://x/%C3%9B\x07l\x1b]8;;\x07 <C3><A9><C3><A9><C3><A9>"
        );
        let mut p = Printer::new(ViewStyle::Color, Charset::Utf8);
        assert_eq!(
            printed(&mut p, "A\u{db}2JB".as_bytes()),
            "A\u{db}2JB".as_bytes()
        );
        let out = printable("A\u{db}2JB\n".as_bytes(), ViewStyle::Raw, Charset::Ascii);
        assert_eq!(out, b"A<C3><9B>2JB\n");
    }

    #[test]
    fn view_style_names() {
        for (name, view) in [
            ("color", ViewStyle::Color),
            ("plain", ViewStyle::Plain),
            ("raw", ViewStyle::Raw),
        ] {
            assert_eq!(name.parse::<ViewStyle>(), Ok(view));
            assert_eq!(view.to_string(), name);
        }
        assert_eq!("bold".parse::<ViewStyle>(), Err(()));
    }
}
