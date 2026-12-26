//! The terminal's input, parsed: keys, the mouse, pastes and the
//! replies to `term`'s queries.

use crate::app::{Mouse, MouseKind};
use crate::input::key::{Key, KeyCode, Mods};
use crate::view::mixed::Rgb;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Input {
    Key(Key),
    /// A key with Ctrl, Alt or Cmd held, and the text it typed.
    KeyText(Key, String),
    Mouse(Mouse),
    /// Button 3's press.
    RightPress,
    Paste(String),
    /// The reply to `CSI ? u`: the kitty keyboard flags in effect.
    KeyboardFlags(u32),
    /// The reply to DA1, which every terminal sends.
    DeviceAttributes,
    /// A reply to `OSC 10`, `11` or `4`: a color the terminal draws.
    Color(Slot, Rgb),
}

/// Which color a reply is of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Foreground,
    Background,
    Palette(u8),
}

const ESC: u8 = 0x1b;
const PASTE_END: &[u8] = b"\x1b[201~";

/// Bytes in, [`Input`]s out. A sequence may be split across feeds.
#[derive(Default)]
pub struct Parser {
    /// What no input has been made of yet.
    buf: Vec<u8>,
    /// Inside a paste, how much of `buf` holds no end of it.
    paste: Option<usize>,
    /// An OSC reply is due, so `ESC ]` starts one, not Alt+]. DA1's
    /// reply, which follows every reply asked before it, ends this; a
    /// wait's timing out does not, as replies may come later.
    pub osc: bool,
}

enum Step {
    /// That many bytes are done with.
    Done(usize),
    /// The same, and a paste follows.
    Paste(usize),
    /// The sequence is not all here.
    More,
}

impl Parser {
    pub fn feed(&mut self, bytes: &[u8], out: &mut Vec<Input>) {
        self.buf.extend_from_slice(bytes);
        loop {
            if let Some(scanned) = self.paste {
                // The end may straddle the last feed and this one.
                let from = scanned.saturating_sub(PASTE_END.len() - 1);
                let found = self.buf[from..]
                    .windows(PASTE_END.len())
                    .position(|w| w == PASTE_END);
                let Some(i) = found else {
                    self.paste = Some(self.buf.len());
                    return;
                };
                let text = String::from_utf8_lossy(&self.buf[..from + i]).into_owned();
                out.push(Input::Paste(text));
                self.buf.drain(..from + i + PASTE_END.len());
                self.paste = None;
            }
            let mut at = 0;
            while at < self.buf.len() {
                let b = &self.buf[at..];
                let from = out.len();
                let step = if self.osc && b.starts_with(b"\x1b]") {
                    osc(b, out)
                } else {
                    parse(b, false, out)
                };
                if out[from..].contains(&Input::DeviceAttributes) {
                    self.osc = false;
                }
                match step {
                    Step::Done(n) => at += n,
                    Step::Paste(n) => {
                        at += n;
                        self.paste = Some(0);
                        break;
                    }
                    Step::More => break,
                }
            }
            self.buf.drain(..at);
            if self.paste.is_none() {
                return;
            }
        }
    }

    /// Whether what is held could be a key or the start of a
    /// sequence, so that [`Parser::flush`] settles it if no more comes.
    /// Anything else unfinished, a character's first bytes or a
    /// sequence past `ESC [`, waits for its rest however late.
    pub fn pending(&self) -> bool {
        self.paste.is_none()
            && matches!(
                *self.buf.as_slice(),
                [ESC] | [ESC, ESC] | [ESC, b'[' | b'O'] | [ESC, ESC, b'[' | b'O']
            )
    }

    /// No more is coming: an Esc alone was the key, not the start of a
    /// sequence, and `ESC [` and `ESC O` were Alt+[ and Alt+O, as
    /// they are after another ESC.
    pub fn flush(&mut self, out: &mut Vec<Input>) {
        if !self.pending() {
            return;
        }
        match *self.buf.as_slice() {
            [ESC, c @ (b'[' | b'O')] | [ESC, ESC, c @ (b'[' | b'O')] => {
                out.push(key(KeyCode::Char(c.into()), Mods::ALT))
            }
            _ => out.push(key(KeyCode::Esc, Mods::NONE)),
        }
        self.buf.clear();
    }
}

fn key(code: KeyCode, mods: Mods) -> Input {
    Input::Key(Key::new(code, mods).normalized())
}

/// One input from the front of `b`, which is not empty. `alt` is set
/// after an ESC prefix, where another only ends the sequence.
fn parse(b: &[u8], alt: bool, out: &mut Vec<Input>) -> Step {
    match b[0] {
        ESC => escape(b, alt, out),
        // Ctrl+4 to Ctrl+7, as a legacy terminal sends them.
        c @ 0x1c..=0x1f => {
            out.push(key(KeyCode::Char((c - 0x1c + b'4').into()), Mods::CTRL));
            Step::Done(1)
        }
        c @ ..0x80 => {
            out.push(key(KeyCode::Char(c.into()), Mods::NONE));
            Step::Done(1)
        }
        c => {
            let len = match c {
                0xc2..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf4 => 4,
                _ => return Step::Done(1),
            };
            // A byte that cannot follow ends the character before its
            // length is all here, so the keys after it are not held.
            if b[1..len.min(b.len())]
                .iter()
                .any(|c| !(0x80..=0xbf).contains(c))
            {
                return Step::Done(1);
            }
            let Some(bytes) = b.get(..len) else {
                return Step::More;
            };
            let Some(c) = str::from_utf8(bytes).ok().and_then(|s| s.chars().next()) else {
                return Step::Done(1);
            };
            out.push(key(KeyCode::Char(c), Mods::NONE));
            Step::Done(len)
        }
    }
}

fn escape(b: &[u8], alt: bool, out: &mut Vec<Input>) -> Step {
    match b.get(1) {
        None => Step::More,
        Some(b'[') => csi(b, out),
        Some(b'O') => {
            // Konsole and GNOME Terminal of old put a modifier
            // parameter here, as CSI has after `1;`.
            let params = b[2..]
                .iter()
                .take_while(|c| c.is_ascii_digit() || **c == b';')
                .count();
            let Some(&c) = b.get(2 + params) else {
                return Step::More;
            };
            // Cut short, as in `csi`: whatever follows starts over.
            if !(0x40..=0x7e).contains(&c) {
                return Step::Done(2 + params);
            }
            let mods = str::from_utf8(&b[2..2 + params])
                .ok()
                .and_then(|p| pressed(p.rsplit(';').next().unwrap_or("")));
            let code = match c {
                // urxvt's Ctrl+arrows.
                b'a'..=b'd' if params == 0 => {
                    cursor_key(c.to_ascii_uppercase()).map(|code| (code, Mods::CTRL))
                }
                _ => cursor_key(c).or(f1_to_f4(c)).zip(mods),
            };
            if let Some((code, mods)) = code {
                out.push(key(code, mods));
            }
            Step::Done(2 + params + 1)
        }
        Some(&ESC) if alt => Step::Done(1),
        // Alt is an ESC before the key's own bytes.
        Some(_) => {
            let from = out.len();
            let step = parse(&b[1..], true, out);
            for input in &mut out[from..] {
                if let Input::Key(k) | Input::KeyText(k, _) = input {
                    *k = Key::new(k.code, k.mods | Mods::ALT).normalized();
                }
            }
            match step {
                Step::Done(n) => Step::Done(n + 1),
                Step::Paste(n) => Step::Paste(n + 1),
                Step::More => Step::More,
            }
        }
    }
}

/// An OSC reply, ended by BEL or ST. Of those, only colors are read.
fn osc(b: &[u8], out: &mut Vec<Input>) -> Step {
    let Some(end) = b.iter().skip(2).position(|&c| c == 0x07 || c == ESC) else {
        return Step::More;
    };
    let end = end + 2;
    let len = match b[end] {
        0x07 => end + 1,
        _ => match b.get(end + 1) {
            None => return Step::More,
            Some(b'\\') => end + 2,
            // An ESC that is no ST starts what follows.
            Some(_) => end,
        },
    };
    if let Some(color) = str::from_utf8(&b[2..end]).ok().and_then(color) {
        out.push(color);
    }
    Step::Done(len)
}

/// A color reply's body: `10;rgb:R/G/B`, `11;` or `4;N;`, each channel 1
/// to 4 hex digits.
fn color(body: &str) -> Option<Input> {
    let (slot, rgb) = if let Some(rgb) = body.strip_prefix("10;rgb:") {
        (Slot::Foreground, rgb)
    } else if let Some(rgb) = body.strip_prefix("11;rgb:") {
        (Slot::Background, rgb)
    } else {
        let (n, rgb) = body.strip_prefix("4;")?.split_once(";rgb:")?;
        (Slot::Palette(n.parse().ok()?), rgb)
    };
    let mut parts = rgb.split('/').map(|h| {
        let n = u32::from_str_radix(h, 16)
            .ok()
            .filter(|_| (1..=4).contains(&h.len()))?;
        let max = (1u32 << (4 * h.len())) - 1;
        u8::try_from((n * 255 + max / 2) / max).ok()
    });
    let c = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(Input::Color(slot, c))
}

/// F1 to F4 by the final byte that xterm sends after SS3, or after
/// CSI with modifiers.
fn f1_to_f4(c: u8) -> Option<KeyCode> {
    matches!(c, b'P'..=b'S').then(|| KeyCode::F(c - b'P' + 1))
}

fn cursor_key(c: u8) -> Option<KeyCode> {
    Some(match c {
        b'A' => KeyCode::Up,
        b'B' => KeyCode::Down,
        b'C' => KeyCode::Right,
        b'D' => KeyCode::Left,
        b'H' => KeyCode::Home,
        b'F' => KeyCode::End,
        _ => return None,
    })
}

/// `b` starts with `ESC [`.
fn csi(b: &[u8], out: &mut Vec<Input>) -> Step {
    let body = &b[2..];
    // The mouse as a terminal without SGR reports sends it: three
    // bytes that are not parameters.
    if body.first() == Some(&b'M') {
        let Some(&[cb, x, y]) = body.get(1..4).and_then(|s| s.first_chunk()) else {
            return Step::More;
        };
        let at = |c: u8| u32::from(c).saturating_sub(32);
        out.extend(mouse(at(cb), at(x), at(y), false));
        return Step::Done(6);
    }
    // The Linux console's F1 to F5: `[` and a letter.
    if body.first() == Some(&b'[') {
        let Some(&c) = body.get(1) else {
            return Step::More;
        };
        if !(0x40..=0x7e).contains(&c) {
            return Step::Done(3);
        }
        if let b'A'..=b'E' = c {
            out.push(key(KeyCode::F(c - b'A' + 1), Mods::NONE));
        }
        return Step::Done(4);
    }
    // urxvt ends a shifted key with `$`, elsewhere an intermediate
    // byte, and then only after a `;`.
    let urxvt = |i: usize, c: u8| c == b'$' && i > 0 && body[..i].iter().all(u8::is_ascii_digit);
    let end = body
        .iter()
        .enumerate()
        .position(|(i, &c)| !(0x20..=0x3f).contains(&c) || urxvt(i, c));
    // No bound: a report's text may run to many codepoints and many
    // reads.
    let Some(end) = end else {
        return Step::More;
    };
    let last = body[end];
    if last != b'$' && !(0x40..=0x7e).contains(&last) {
        // Cut short: whatever follows starts over.
        return Step::Done(2 + end);
    }
    let done = Step::Done(2 + end + 1);
    let Ok(params) = str::from_utf8(&body[..end]) else {
        return done;
    };
    let mut fields = params.split(';');
    let mut field = || fields.next().unwrap_or("");
    match last {
        b'M' | b'm' => {
            let sgr = params.strip_prefix('<');
            let mut n = sgr.unwrap_or(params).split(';').map(|n| n.parse().ok());
            if let (Some(Some(cb)), Some(Some(x)), Some(Some(y))) = (n.next(), n.next(), n.next()) {
                let cb: u32 = if sgr.is_some() {
                    cb
                } else {
                    cb.saturating_sub(32)
                };
                out.extend(mouse(cb, x, y, last == b'm'));
            }
        }
        b'u' if params.starts_with('?') => {
            if let Ok(flags) = params[1..].parse() {
                out.push(Input::KeyboardFlags(flags));
            }
        }
        b'c' if params.starts_with('?') => out.push(Input::DeviceAttributes),
        b'u' => kitty(field(), field(), field(), out),
        b'~' | b'$' | b'^' | b'@' => {
            let (code, mods) = (sub(field(), 0), pressed(field()));
            // urxvt's modifiers are the last byte.
            let held = match last {
                b'$' => Mods::SHIFT,
                b'^' => Mods::CTRL,
                b'@' => Mods::CTRL | Mods::SHIFT,
                _ => Mods::NONE,
            };
            let mods = mods.map(|m| m | held);
            let code = match code {
                Some(200) if last == b'~' => return Step::Paste(2 + end + 1),
                // modifyOtherKeys: the character is the third field.
                Some(27) if last == b'~' => {
                    sub(field(), 0).and_then(char::from_u32).map(KeyCode::Char)
                }
                Some(1 | 7) => Some(KeyCode::Home),
                Some(3) => Some(KeyCode::Delete),
                Some(4 | 8) => Some(KeyCode::End),
                Some(5) => Some(KeyCode::PageUp),
                Some(6) => Some(KeyCode::PageDown),
                // F1 to F20, numbered with gaps, as on a VT220.
                Some(n @ 11..=15) => Some(KeyCode::F(n as u8 - 10)),
                Some(n @ 17..=21) => Some(KeyCode::F(n as u8 - 11)),
                Some(n @ 23..=26) => Some(KeyCode::F(n as u8 - 12)),
                Some(n @ 28..=29) => Some(KeyCode::F(n as u8 - 13)),
                Some(n @ 31..=34) => Some(KeyCode::F(n as u8 - 14)),
                _ => None,
            };
            if let (Some(code), Some(mods)) = (code, mods) {
                out.push(key(code, mods));
            }
        }
        b'Z' => out.push(key(KeyCode::Tab, Mods::SHIFT)),
        // urxvt's Shift+arrows.
        b'a'..=b'd' if params.is_empty() => {
            if let Some(code) = cursor_key(last.to_ascii_uppercase()) {
                out.push(key(code, Mods::SHIFT));
            }
        }
        c => {
            // xterm's older modifyCursorKeys sends the modifiers alone:
            // `ESC [ 2 A` is Shift+Up.
            let (first, second, third) = (field(), field(), field());
            let mods = if second.is_empty() { first } else { second };
            // A cursor position report, `ESC [ row ; col R`, ends as F3
            // does: an F key's first field, if it has a second, is 1.
            // Row 1 is the one report left looking like a key.
            let f_key =
                !params.starts_with('?') && third.is_empty() && (second.is_empty() || first == "1");
            let code = cursor_key(c).or(f1_to_f4(c).filter(|_| f_key));
            if let (Some(code), Some(mods)) = (code, pressed(mods)) {
                out.push(key(code, mods));
            }
        }
    }
    done
}

/// The `i`th of a field's colon-separated numbers.
fn sub(field: &str, i: usize) -> Option<u32> {
    field.split(':').nth(i)?.parse().ok()
}

/// The modifiers of a `modifiers:event-type` field; `None` for a
/// repeat or a release.
fn pressed(field: &str) -> Option<Mods> {
    if sub(field, 1).unwrap_or(1) != 1 {
        return None;
    }
    let bits = sub(field, 0).unwrap_or(1).saturating_sub(1);
    let mut mods = Mods::NONE;
    // Bit 32 is Meta. Hyper and the locks name no key here.
    for (bit, m) in [
        (1, Mods::SHIFT),
        (2, Mods::ALT),
        (4, Mods::CTRL),
        (8, Mods::CMD),
        (32, Mods::CMD),
    ] {
        if bits & bit != 0 {
            mods.insert(m);
        }
    }
    Some(mods)
}

/// A `CSI key:shifted ; modifiers:event ; text u` report.
fn kitty(code: &str, mods: &str, text: &str, out: &mut Vec<Input>) {
    let shifted = sub(code, 1).and_then(char::from_u32);
    let base = sub(code, 2).and_then(char::from_u32);
    let (Some(code), Some(mods)) = (sub(code, 0), pressed(mods)) else {
        return;
    };
    let code = match code {
        9 => Some(KeyCode::Tab),
        13 | 57414 => Some(KeyCode::Enter),
        27 => Some(KeyCode::Esc),
        127 => Some(KeyCode::Backspace),
        // The keypad.
        57399..=57408 => char::from_digit(code - 57399, 10).map(KeyCode::Char),
        57409..=57413 => Some(KeyCode::Char(
            ['.', '/', '*', '-', '+'][(code - 57409) as usize],
        )),
        57415 => Some(KeyCode::Char('=')),
        57416 => Some(KeyCode::Char(',')),
        57417 => Some(KeyCode::Left),
        57418 => Some(KeyCode::Right),
        57419 => Some(KeyCode::Up),
        57420 => Some(KeyCode::Down),
        57421 => Some(KeyCode::PageUp),
        57422 => Some(KeyCode::PageDown),
        57423 => Some(KeyCode::Home),
        57424 => Some(KeyCode::End),
        57376..=57398 => Some(KeyCode::F((code - 57363) as u8)),
        57428 => Some(KeyCode::Play),
        57429 => Some(KeyCode::Pause),
        57430 => Some(KeyCode::PlayPause),
        57431 => Some(KeyCode::Reverse),
        57432 => Some(KeyCode::Stop),
        57433 => Some(KeyCode::FastForward),
        57434 => Some(KeyCode::Rewind),
        57435 => Some(KeyCode::NextTrack),
        57436 => Some(KeyCode::PrevTrack),
        57437 => Some(KeyCode::Record),
        57438 => Some(KeyCode::VolumeDown),
        57439 => Some(KeyCode::VolumeUp),
        57440 => Some(KeyCode::Mute),
        // Keys with no name here, the modifiers themselves among
        // them, and 0, a report that is text alone.
        0 | 0xe000..=0xf8ff => None,
        c => char::from_u32(c).map(KeyCode::Char),
    };
    // A Ctrl key binds only a Latin letter or Space, so on another
    // layout it is the base layout's key: Ctrl+с is Ctrl+c.
    let code = match (code, base) {
        (Some(KeyCode::Char(c)), Some(b))
            if mods.contains(Mods::CTRL) && c != ' ' && !c.is_ascii_alphabetic() =>
        {
            Some(KeyCode::Char(b))
        }
        (code, _) => code,
    };
    // Shift+Space types what Space does, so it is told apart only here.
    let shift_space = code == Some(KeyCode::Char(' ')) && mods.contains(Mods::SHIFT);
    // Shift's character on the terminal's layout, which the US table
    // in `normalized` only guesses: Alt+Shift+v is Alt+V. Shift is
    // then spent; `normalized` puts it back on a letter under Cmd.
    // Under Ctrl, Shift stays a modifier: Ctrl+Shift+f.
    let (code, mods) = match (code, shifted) {
        (Some(KeyCode::Char(_)), Some(s))
            if mods.contains(Mods::SHIFT) && !mods.contains(Mods::CTRL) && !shift_space =>
        {
            let mut mods = mods;
            mods.remove(Mods::SHIFT);
            (Some(KeyCode::Char(s)), mods)
        }
        (code, _) => (code, mods),
    };
    let text: String = text
        .split(':')
        .filter_map(|n| char::from_u32(n.parse().ok()?))
        .collect();
    let typed = !text.is_empty() && !text.chars().any(char::is_control);
    let held = [Mods::CTRL, Mods::ALT, Mods::CMD]
        .iter()
        .any(|&m| mods.contains(m))
        || shift_space;
    match code {
        // Nothing here tells a shortcut from composing: Option+v on
        // macOS is Alt+v typing √, Alt+/ is Alt+7 typing / where Shift+7
        // is /, and one terminal's shifted key is another's composed
        // text. Both go on, for the bindings to choose.
        Some(code) if typed && held => {
            out.push(Input::KeyText(Key::new(code, mods).normalized(), text));
        }
        // Text is what the key typed, and arrives as from a terminal
        // that sends it bare: Shift+g is G.
        _ if typed => out.extend(text.chars().map(|c| key(KeyCode::Char(c), Mods::NONE))),
        Some(code) => out.push(key(code, mods)),
        None => {}
    }
}

/// Button 1 and the wheel, at a 1-based cell, and button 3's press,
/// whatever is held with it. Button 3's motion is nothing: taken for a
/// release, it would pass for the one its press awaits. Anything else,
/// motion with no button or the middle one, is button 1 not held, so
/// no drag outlives its button.
fn mouse(cb: u32, x: u32, y: u32, release: bool) -> Option<Input> {
    match cb & 0xe3 {
        2 if !release => return Some(Input::RightPress),
        0x22 if !release => return None,
        _ => {}
    }
    let kind = match (cb & 0xc3, cb & 0x20 != 0) {
        (0x40, _) => MouseKind::Wheel { rows: -1, cols: 0 },
        (0x41, _) => MouseKind::Wheel { rows: 1, cols: 0 },
        (0x42, _) => MouseKind::Wheel { rows: 0, cols: -1 },
        (0x43, _) => MouseKind::Wheel { rows: 0, cols: 1 },
        (0, false) if !release => MouseKind::Press,
        (0, true) if !release => MouseKind::Drag,
        _ => MouseKind::Release,
    };
    Some(Input::Mouse(Mouse {
        kind,
        x: x.saturating_sub(1) as usize,
        y: y.saturating_sub(1) as usize,
        shift: cb & 4 != 0,
        alt: cb & 8 != 0,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(bytes: &[u8]) -> Vec<Input> {
        let mut out = Vec::new();
        Parser::default().feed(bytes, &mut out);
        out
    }

    /// Keys by name; `Alt+v:"√"` is one with text.
    fn named(names: &[&str]) -> Vec<Input> {
        names
            .iter()
            .map(
                |n| match n.strip_suffix('"').and_then(|n| n.split_once(":\"")) {
                    Some((key, text)) => Input::KeyText(key.parse().unwrap(), text.into()),
                    None => Input::Key(n.parse().unwrap()),
                },
            )
            .collect()
    }

    /// Bytes, and the keys they are, by name.
    const KEYS: &[(&[u8], &[&str])] = &[
        // C0 controls and DEL.
        (b"\x00", &["Ctrl+Space"]),
        (b"\x7f", &["Backspace"]),
        (b"\x08", &["Backspace"]),
        (b"\x06", &["Ctrl+f"]),
        (b"\r", &["Enter"]),
        (b"\n", &["Ctrl+j"]),
        (b"\t", &["Tab"]),
        // Text.
        (b"G", &["G"]),
        (b"<", &["<"]),
        (b" ", &["Space"]),
        ("é".as_bytes(), &["é"]),
        ("こ".as_bytes(), &["こ"]),
        ("😀".as_bytes(), &["😀"]),
        (b"qj", &["q", "j"]),
        (b"\xffq", &["q"]),
        // A character cut short gives way to what follows.
        (b"\xf0q", &["q"]),
        (b"\xf0qj", &["q", "j"]),
        (b"\xe3q", &["q"]),
        (b"\xe3\x81q", &["q"]),
        (b"\xc3q", &["q"]),
        (b"\xc3\x1b[A", &["Up"]),
        (b"\xed\xa0\x80q", &["q"]),
        // Alt as an ESC prefix.
        (b"\x1bf", &["Alt+f"]),
        (b"\x1b<", &["Alt+<"]),
        (b"\x1b\x7f", &["Alt+Backspace"]),
        (b"\x1b\x1b[A", &["Alt+Up"]),
        (b"\x1b\x1bOA", &["Alt+Up"]),
        // A second ESC ends the prefix and is no key.
        (b"\x1b\x1b\x1b[A", &["Up"]),
        ("\x1bé".as_bytes(), &["Alt+é"]),
        // SS3 and CSI cursor keys.
        (b"\x1b[A", &["Up"]),
        (b"\x1bOA", &["Up"]),
        (b"\x1bOB", &["Down"]),
        (b"\x1b[C", &["Right"]),
        (b"\x1b[D", &["Left"]),
        (b"\x1b[H", &["Home"]),
        (b"\x1bOF", &["End"]),
        (b"\x1b[1;2B", &["Shift+Down"]),
        (b"\x1b[1;3A", &["Alt+Up"]),
        (b"\x1b[1;6D", &["Ctrl+Shift+Left"]),
        (b"\x1b[2A", &["Shift+Up"]),
        (b"\x1b[5D", &["Ctrl+Left"]),
        (b"\x1b[1A", &["Up"]),
        (b"\x1b[1;9C", &["Cmd+Right"]),
        (b"\x1b[1;2:1B", &["Shift+Down"]),
        (b"\x1b[Z", &["Shift+Tab"]),
        (b"\x1b[1;5Z", &["Shift+Tab"]),
        // Terminal.app's Send Text fixes in docs/terminals.md.
        (b"\x1b[1;2A", &["Shift+Up"]),
        (b"\x1b[1;2H", &["Shift+Home"]),
        (b"\x1b[1;2F", &["Shift+End"]),
        (b"\x1b[5;2~", &["Shift+PgUp"]),
        (b"\x1b[1;5H", &["Ctrl+Home"]),
        (b"\x1b[1;5F", &["Ctrl+End"]),
        (b"\x1b[1;6H", &["Ctrl+Shift+Home"]),
        (b"\x1b[1;6F", &["Ctrl+Shift+End"]),
        (b"\x1b[1;3B", &["Alt+Down"]),
        (b"\x1b[1;4A", &["Alt+Shift+Up"]),
        (b"\x1b[1;4B", &["Alt+Shift+Down"]),
        (b"\x1b[1;6C", &["Ctrl+Shift+Right"]),
        (b"\x1b[1;4D", &["Alt+Shift+Left"]),
        (b"\x1b[1;4C", &["Alt+Shift+Right"]),
        // SS3 with a modifier parameter.
        (b"\x1bO5A", &["Ctrl+Up"]),
        (b"\x1bO2D", &["Shift+Left"]),
        (b"\x1bO3H", &["Alt+Home"]),
        (b"\x1bO6F", &["Ctrl+Shift+End"]),
        (b"\x1bO1;5C", &["Ctrl+Right"]),
        (b"\x1bO5Pq", &["Ctrl+F1", "q"]),
        (b"\x1bO2xq", &["q"]),
        // Cut short, as CSI is.
        (b"\x1bO\x1b[A", &["Up"]),
        (b"\x1bO5\x1b[A", &["Up"]),
        ("\x1bOé".as_bytes(), &["é"]),
        // urxvt.
        (b"\x1b[a", &["Shift+Up"]),
        (b"\x1b[b", &["Shift+Down"]),
        (b"\x1b[c", &["Shift+Right"]),
        (b"\x1b[d", &["Shift+Left"]),
        (b"\x1bOa", &["Ctrl+Up"]),
        (b"\x1bOb", &["Ctrl+Down"]),
        (b"\x1bOc", &["Ctrl+Right"]),
        (b"\x1bOd", &["Ctrl+Left"]),
        (b"\x1b[5$", &["Shift+PgUp"]),
        (b"\x1b[6$q", &["Shift+PgDn", "q"]),
        (b"\x1b[7$", &["Shift+Home"]),
        (b"\x1b[8^", &["Ctrl+End"]),
        (b"\x1b[5^", &["Ctrl+PgUp"]),
        (b"\x1b[7@", &["Ctrl+Shift+Home"]),
        (b"\x1b[6@", &["Ctrl+Shift+PgDn"]),
        (b"\x1b[3$q", &["Shift+Delete", "q"]),
        (b"\x1b[200$q", &["q"]),
        // `$` after a `;` is an intermediate byte, of a mode report.
        (b"\x1b[?2026;2$yq", &["q"]),
        (b"\x1b[4;1$yq", &["q"]),
        // The Linux console's F1 to F5.
        (b"\x1b[[A", &["F1"]),
        (b"\x1b[[Eq", &["F5", "q"]),
        (b"\x1b[[Bj", &["F2", "j"]),
        (b"\x1b[[Fj", &["j"]),
        (b"\x1b[[\x1b[A", &["Up"]),
        // F keys.
        (b"\x1bOP", &["F1"]),
        (b"\x1bOQ", &["F2"]),
        (b"\x1bOR", &["F3"]),
        (b"\x1bOS", &["F4"]),
        (b"\x1bO2S", &["Shift+F4"]),
        (b"\x1b[P", &["F1"]),
        (b"\x1b[1;5P", &["Ctrl+F1"]),
        (b"\x1b[1;2R", &["Shift+F3"]),
        (b"\x1b[1;3S", &["Alt+F4"]),
        (b"\x1b[2R", &["Shift+F3"]),
        // Cursor position reports are no keys.
        (b"\x1b[24;1Rq", &["q"]),
        (b"\x1b[24;5R", &[]),
        (b"\x1b[?24;1R", &[]),
        (b"\x1b[?5R", &[]),
        (b"\x1b[1;2;3R", &[]),
        (b"\x1b[11~", &["F1"]),
        (b"\x1b[13~", &["F3"]),
        (b"\x1b[15~", &["F5"]),
        (b"\x1b[17~", &["F6"]),
        (b"\x1b[21~", &["F10"]),
        (b"\x1b[23~", &["F11"]),
        (b"\x1b[24;5~", &["Ctrl+F12"]),
        (b"\x1b[25~", &["F13"]),
        (b"\x1b[26~", &["F14"]),
        (b"\x1b[28~", &["F15"]),
        (b"\x1b[29~", &["F16"]),
        (b"\x1b[31~", &["F17"]),
        (b"\x1b[34~", &["F20"]),
        (b"\x1b[16~", &[]),
        (b"\x1b[22~", &[]),
        (b"\x1b[27~", &[]),
        (b"\x1b[30~", &[]),
        (b"\x1b[35~", &[]),
        (b"\x1b[15^", &["Ctrl+F5"]),
        (b"\x1b[15$", &["Shift+F5"]),
        (b"\x1b[57376u", &["F13"]),
        (b"\x1b[57398;2u", &["Shift+F35"]),
        (b"\x1b[13;1:3~", &[]),
        // Media keys.
        (b"\x1b[57428u", &["Play"]),
        (b"\x1b[57429u", &["Pause"]),
        (b"\x1b[57430u", &["PlayPause"]),
        (b"\x1b[57431u", &["Reverse"]),
        (b"\x1b[57432u", &["Stop"]),
        (b"\x1b[57433u", &["FastForward"]),
        (b"\x1b[57434u", &["Rewind"]),
        (b"\x1b[57435u", &["NextTrack"]),
        (b"\x1b[57436u", &["PrevTrack"]),
        (b"\x1b[57437u", &["Record"]),
        (b"\x1b[57438u", &["VolumeDown"]),
        (b"\x1b[57439u", &["VolumeUp"]),
        (b"\x1b[57440;5u", &["Ctrl+Mute"]),
        (b"\x1b[57440;1:3u", &[]),
        // CSI ~ keys.
        (b"\x1b[1~", &["Home"]),
        (b"\x1b[7~", &["Home"]),
        (b"\x1b[4~", &["End"]),
        (b"\x1b[8~", &["End"]),
        (b"\x1b[5~", &["PgUp"]),
        (b"\x1b[3~", &["Delete"]),
        (b"\x1b[3;5~", &["Ctrl+Delete"]),
        (b"\x1b[6;2~", &["Shift+PgDn"]),
        (b"\x1b[27;5;102~", &["Ctrl+f"]),
        // CSI u without text.
        (b"\x1b[9u", &["Tab"]),
        (b"\x1b[9;2u", &["Shift+Tab"]),
        (b"\x1b[13u", &["Enter"]),
        (b"\x1b[27u", &["Esc"]),
        (b"\x1b[127u", &["Backspace"]),
        (b"\x1b[127;5u", &["Ctrl+Backspace"]),
        (b"\x1b[32;5u", &["Ctrl+Space"]),
        (b"\x1b[32;2u", &["Shift+Space"]),
        (b"\x1b[102;5u", &["Ctrl+f"]),
        (b"\x1b[102;6u", &["Ctrl+Shift+f"]),
        (b"\x1b[102:70;6u", &["Ctrl+Shift+f"]),
        (b"\x1b[102:70;8u", &["Ctrl+Alt+Shift+f"]),
        (b"\x1b[102:70;14u", &["Ctrl+Cmd+Shift+f"]),
        (b"\x1b[102;3u", &["Alt+f"]),
        // Ctrl on another layout is the base layout's key: Ctrl+с is
        // Ctrl+c.
        (b"\x1b[1089::99;5u", &["Ctrl+c"]),
        (b"\x1b[1089:1057:99;6u", &["Ctrl+Shift+c"]),
        (b"\x1b[1089::99;3u", &["Alt+с"]),
        (b"\x1b[99;9u", &["Cmd+c"]),
        (b"\x1b[103;10u", &["Cmd+Shift+g"]),
        (b"\x1b[99;33u", &["Cmd+c"]),
        // Hyper names no key here.
        (b"\x1b[102;17u", &["f"]),
        // Text that is a control character is no text.
        (b"\x1b[13;;13u", &["Enter"]),
        (b"\x1b[;5u", &[]),
        (b"\x1b[?u", &[]),
        (b"\x1b[44;4u", &["Alt+<"]),
        (b"\x1b[113;1:1u", &["q"]),
        (b"\x1b[57414u", &["Enter"]),
        (b"\x1b[57419;2u", &["Shift+Up"]),
        // CSI u with text: the text is the key.
        (b"\x1b[97;;97u", &["a"]),
        (b"\x1b[103;2;71u", &["G"]),
        (b"\x1b[97:65;2;65u", &["A"]),
        (b"\x1b[44:60;2;60u", &["<"]),
        (b"\x1b[32;;32u", &["Space"]),
        (b"\x1b[32;2;32u", &["Shift+Space:\" \""]),
        (b"\x1b[32:32;2;32u", &["Shift+Space:\" \""]),
        // Caps Lock.
        (b"\x1b[97;65;65u", &["A"]),
        // The keypad.
        (b"\x1b[57400;129;49u", &["1"]),
        (b"\x1b[57399u", &["0"]),
        (b"\x1b[57408u", &["9"]),
        (b"\x1b[57409u", &["."]),
        (b"\x1b[57410u", &["/"]),
        (b"\x1b[57411u", &["*"]),
        (b"\x1b[57412u", &["-"]),
        (b"\x1b[57413u", &["+"]),
        (b"\x1b[57415u", &["="]),
        (b"\x1b[57416u", &[","]),
        (b"\x1b[57417u", &["Left"]),
        (b"\x1b[57418u", &["Right"]),
        (b"\x1b[57420u", &["Down"]),
        (b"\x1b[57421u", &["PgUp"]),
        (b"\x1b[57422u", &["PgDn"]),
        (b"\x1b[57423u", &["Home"]),
        (b"\x1b[57424u", &["End"]),
        // Composed and input-method text has no key, however long.
        (b"\x1b[0;;233u", &["é"]),
        (b"\x1b[0;3;233u", &["é"]),
        (b"\x1b[0;;12371:12435u", &["こ", "ん"]),
        (
            b"\x1b[0;;12371:12435:12395:12385:12399:19990:30028:128512u",
            &["こ", "ん", "に", "ち", "は", "世", "界", "😀"],
        ),
        // With Ctrl, Alt or Cmd held, the key and its text.
        // Option composing on macOS.
        (b"\x1b[118;3;8730u", &["Alt+v:\"√\""]),
        (b"\x1b[102;3;402u", &["Alt+f:\"ƒ\""]),
        (b"\x1b[102:70;4;207u", &["Alt+F:\"Ï\""]),
        (b"\x1b[44:60;4;175u", &["Alt+<:\"¯\""]),
        (b"\x1b[101;3;101:769u", &["Alt+e:\"e\u{301}\""]),
        // Ghostty as shipped on macOS, Option+Shift+,: the modifiers,
        // then the key without text.
        (b"\x1b[57443;3u\x1b[57441;4u\x1b[44:60;4u", &["Alt+<"]),
        // Ghostty composing: the shifted key is the composed text.
        (b"\x1b[102:207;4;207u", &["Alt+Ï:\"Ï\""]),
        (b"\x1b[44:175;4;175u", &["Alt+¯:\"¯\""]),
        // Alacritty: Alt+/ where Shift+7 is /.
        (b"\x1b[55:47;4;47u", &["Alt+/:\"/\""]),
        // The key's own character, or the one Shift makes of it.
        (b"\x1b[102;3;102u", &["Alt+f:\"f\""]),
        (b"\x1b[103;10;71u", &["Cmd+Shift+g:\"G\""]),
        (b"\x1b[103:71;10;71u", &["Cmd+Shift+g:\"G\""]),
        (b"\x1b[118:86;4;86u", &["Alt+V:\"V\""]),
        (b"\x1b[44:60;4;60u", &["Alt+<:\"<\""]),
        (b"\x1b[46:62;10;62u", &["Cmd+>:\">\""]),
        (b"\x1b[102:70;6;70u", &["Ctrl+Shift+f:\"F\""]),
        // Without the shifted key, as on a US layout.
        (b"\x1b[44;4;60u", &["Alt+<:\"<\""]),
        (b"\x1b[46;10;62u", &["Cmd+>:\">\""]),
        // An ESC before it is Alt, as before any key.
        (b"\x1b\x1b[99;9;231u", &["Alt+Cmd+c:\"ç\""]),
        // Without text, the key alone.
        (b"\x1b[118:86;4u", &["Alt+V"]),
        (b"\x1b[118;4u", &["Alt+v"]),
        // Releases, repeats, modifier keys and keys without a name.
        (b"\x1b[113;1:3u", &[]),
        (b"\x1b[113;1:2u", &[]),
        (b"\x1b[97;1:3;97u", &[]),
        (b"\x1b[1;1:3A", &[]),
        (b"\x1b[5;1:3~", &[]),
        (b"\x1b[57441u", &[]),
        (b"\x1b[57441;2u", &[]),
        (b"\x1b[57442;5u", &[]),
        (b"\x1b[57448;9u", &[]),
        (b"\x1b[57358u", &[]),
        (b"\x1b[I", &[]),
        (b"\x1b[201~", &[]),
        (b"\x1b[<0;4M", &[]),
        // A sequence cut short gives way to what follows.
        (b"\x1b[1;\x1b[A", &["Up"]),
        (b"\x1b[5\rq", &["Enter", "q"]),
    ];

    #[test]
    fn keys() {
        for &(bytes, names) in KEYS {
            assert_eq!(feed(bytes), named(names), "{}", bytes.escape_ascii());
        }
    }

    fn at(kind: MouseKind, shift: bool) -> Input {
        Input::Mouse(Mouse {
            kind,
            x: 3,
            y: 4,
            shift,
            alt: false,
        })
    }

    fn other() -> Vec<(&'static [u8], Input)> {
        let wheel = |rows, cols| MouseKind::Wheel { rows, cols };
        vec![
            (b"\x1b[<4;4;5M", at(MouseKind::Press, true)),
            (b"\x1b[<0;4;5M", at(MouseKind::Press, false)),
            (b"\x1b[<0;4;5m", at(MouseKind::Release, false)),
            (b"\x1b[<32;4;5M", at(MouseKind::Drag, false)),
            (b"\x1b[<36;4;5M", at(MouseKind::Drag, true)),
            // Motion with no button.
            (b"\x1b[<35;4;5M", at(MouseKind::Release, false)),
            (b"\x1b[<64;4;5M", at(wheel(-1, 0), false)),
            (b"\x1b[<69;4;5M", at(wheel(1, 0), true)),
            (b"\x1b[<66;4;5M", at(wheel(0, -1), false)),
            (b"\x1b[<67;4;5M", at(wheel(0, 1), false)),
            // The right button: its press, with Shift too, and its
            // release.
            (b"\x1b[<2;4;5M", Input::RightPress),
            (b"\x1b[<6;4;5M", Input::RightPress),
            (b"\x1b[<2;4;5m", at(MouseKind::Release, false)),
            // The middle button.
            (b"\x1b[<1;4;5M", at(MouseKind::Release, false)),
            (b"\x1b[<33;4;5M", at(MouseKind::Release, false)),
            // Ctrl and Alt on a click.
            (b"\x1b[<16;4;5M", at(MouseKind::Press, false)),
            (
                b"\x1b[<8;4;5M",
                Input::Mouse(Mouse {
                    kind: MouseKind::Press,
                    x: 3,
                    y: 4,
                    shift: false,
                    alt: true,
                }),
            ),
            (
                b"\x1b[<40;4;5M",
                Input::Mouse(Mouse {
                    kind: MouseKind::Drag,
                    x: 3,
                    y: 4,
                    shift: false,
                    alt: true,
                }),
            ),
            // Buttons 8 to 11.
            (b"\x1b[<128;4;5M", at(MouseKind::Release, false)),
            (b"\x1b[<131;4;5M", at(MouseKind::Release, false)),
            // Without SGR reports.
            (b"\x1b[M $%", at(MouseKind::Press, false)),
            (b"\x1b[M#$%", at(MouseKind::Release, false)),
            (b"\x1b[M\"$%", Input::RightPress),
            (b"\x1b[32;4;5M", at(MouseKind::Press, false)),
            // Coordinates below 32 are the first cell.
            (
                b"\x1b[M \x1f\x00",
                Input::Mouse(Mouse {
                    kind: MouseKind::Press,
                    x: 0,
                    y: 0,
                    shift: false,
                    alt: false,
                }),
            ),
            // Ctrl+4 and Ctrl+7, which have no name.
            (
                b"\x1c",
                Input::Key(Key::new(KeyCode::Char('4'), Mods::CTRL)),
            ),
            (
                b"\x1f",
                Input::Key(Key::new(KeyCode::Char('7'), Mods::CTRL)),
            ),
            (
                b"\x1b\x1c",
                Input::Key(Key::new(KeyCode::Char('4'), Mods::CTRL | Mods::ALT)),
            ),
            (
                b"\x1b[200~a\x1b[Ab\n\x1b[201~",
                Input::Paste("a\x1b[Ab\n".into()),
            ),
            (b"\x1b[200~\x1b[201~", Input::Paste(String::new())),
            (b"\x1b\x1b[200~x\x1b[201~", Input::Paste("x".into())),
            (b"\x1b[200~\xff\x1b[201~", Input::Paste("\u{fffd}".into())),
            (b"\x1b[?0u", Input::KeyboardFlags(0)),
            (b"\x1b[?25u", Input::KeyboardFlags(25)),
            (b"\x1b[?62;4c", Input::DeviceAttributes),
            (b"\x1b[?1;2c", Input::DeviceAttributes),
        ]
    }

    #[test]
    fn mouse_pastes_and_replies() {
        for (bytes, want) in other() {
            assert_eq!(feed(bytes), [want], "{}", bytes.escape_ascii());
        }
    }

    /// Motion with the right button down is no event, with Shift and
    /// without SGR reports too: the release after it is the first.
    #[test]
    fn right_motion_is_dropped() {
        for bytes in [&b"\x1b[<34;4;5M"[..], b"\x1b[<38;4;5M", b"\x1b[MB$%"] {
            assert_eq!(feed(bytes), [], "{}", bytes.escape_ascii());
        }
        assert_eq!(
            feed(b"\x1b[<2;4;5M\x1b[<34;4;6M\x1b[<2;4;6m"),
            [
                Input::RightPress,
                Input::Mouse(Mouse {
                    kind: MouseKind::Release,
                    x: 3,
                    y: 5,
                    shift: false,
                    alt: false,
                }),
            ],
        );
    }

    /// Every case, cut at every byte, is what it is whole.
    #[test]
    fn split_across_feeds() {
        let keys = KEYS.iter().map(|&(b, names)| (b, named(names)));
        let other = other().into_iter().map(|(b, want)| (b, vec![want]));
        for (bytes, want) in keys.chain(other) {
            for cut in 1..bytes.len() {
                let (mut p, mut out) = (Parser::default(), Vec::new());
                p.feed(&bytes[..cut], &mut out);
                p.feed(&bytes[cut..], &mut out);
                assert_eq!(out, want, "{} cut at {cut}", bytes.escape_ascii());
                assert!(!p.pending());
            }
            let (mut p, mut out) = (Parser::default(), Vec::new());
            for b in bytes {
                p.feed(&[*b], &mut out);
            }
            assert_eq!(out, want, "{} by the byte", bytes.escape_ascii());
        }
    }

    /// Color replies, while one is due, ended by ST or BEL, cut at
    /// every byte; any other OSC is dropped.
    #[test]
    fn colors() {
        let bg = |c| Input::Color(Slot::Background, c);
        let cases: [(&[u8], &[Input]); 9] = [
            (b"\x1b]11;rgb:1e1e/1e1e/2e2e\x1b\\", &[bg([30, 30, 46])]),
            (b"\x1b]11;rgb:fd/f6/e3\x07", &[bg([253, 246, 227])]),
            (
                b"\x1b]11;rgb:f/8/0\x07q",
                &[bg([255, 136, 0]), key(KeyCode::Char('q'), Mods::NONE)],
            ),
            (
                b"\x1b]10;rgb:ffff/ffff/ffff\x1b\\",
                &[Input::Color(Slot::Foreground, [255, 255, 255])],
            ),
            (
                b"\x1b]4;2;rgb:00/bb/00\x07",
                &[Input::Color(Slot::Palette(2), [0, 187, 0])],
            ),
            (b"\x1b]11;rgb:ff/ff\x07", &[]),
            (b"\x1b]11;rgb:fffff/0/0\x07", &[]),
            (b"\x1b]4;256;rgb:0/0/0\x07", &[]),
            (b"\x1b]2;title\x07", &[]),
        ];
        for (bytes, want) in cases {
            for cut in 1..=bytes.len() {
                let (mut p, mut out) = (Parser::default(), Vec::new());
                p.osc = true;
                p.feed(&bytes[..cut], &mut out);
                p.feed(&bytes[cut..], &mut out);
                assert_eq!(out, want, "{} cut at {cut}", bytes.escape_ascii());
            }
        }
        assert_eq!(feed(b"\x1b]"), named(&["Alt+]"]), "none due, Alt+]");
    }

    /// A color reply is read as one until DA1's reply, in the same feed
    /// or a later one; after it, `ESC ]` is Alt+].
    #[test]
    fn colors_until_device_attributes() {
        let bg = Input::Color(Slot::Background, [0, 0, 0]);
        let (mut p, mut out) = (Parser::default(), Vec::new());
        p.osc = true;
        p.feed(b"x", &mut out);
        p.feed(b"\x1b]11;rgb:0/0/0\x07\x1b[?62c\x1b]", &mut out);
        assert_eq!(
            out[..3],
            [
                named(&["x"])[0].clone(),
                bg.clone(),
                Input::DeviceAttributes
            ]
        );
        assert_eq!(out[3..], named(&["Alt+]"]));
        assert!(!p.osc);

        let (mut p, mut out) = (Parser::default(), Vec::new());
        p.osc = true;
        p.feed(b"\x1b]11;rgb:0/0/0\x07", &mut out);
        p.feed(b"\x1b]11;rgb:0/0/0\x07\x1b[?62c", &mut out);
        assert_eq!(out, [bg.clone(), bg, Input::DeviceAttributes]);
    }

    #[test]
    fn keys_around_a_paste() {
        assert_eq!(
            feed(b"q\x1b[200~x\x1b[201~\x1b[A"),
            [
                named(&["q"]),
                vec![Input::Paste("x".into())],
                named(&["Up"])
            ]
            .concat()
        );
        assert_eq!(
            feed(b"\x1b[200~x\x1b[201~\x1b[200~y\x1b[201~"),
            [Input::Paste("x".into()), Input::Paste("y".into())]
        );
    }

    /// What is unfinished when no more comes.
    #[test]
    fn flush() {
        let tests: [(&[u8], &[&str]); 8] = [
            (b"\x1b", &["Esc"]),
            (b"\x1b\x1b", &["Esc"]),
            (b"\x1b\x1b[", &["Alt+["]),
            (b"\x1b\x1bO", &["Alt+O"]),
            (b"\x1b[", &["Alt+["]),
            (b"\x1bO", &["Alt+O"]),
            (b"q\x1b", &["q", "Esc"]),
            (b"", &[]),
        ];
        for (bytes, names) in tests {
            let (mut p, mut out) = (Parser::default(), Vec::new());
            p.feed(bytes, &mut out);
            assert_eq!(p.pending(), !bytes.is_empty());
            p.flush(&mut out);
            assert_eq!(out, named(names), "{}", bytes.escape_ascii());
            assert!(!p.pending());
            p.feed(b"j", &mut out);
            assert_eq!(out.last(), named(&["j"]).last());
        }
    }

    /// A character's first bytes and a sequence past `ESC [` are no
    /// key yet, and wait out a flush for their rest.
    #[test]
    fn late_rest_is_kept() {
        let tests: [(&[u8], &[u8], &str); 3] = [
            (b"\xc3", b"\xa9", "\u{e9}"),
            (b"\x1b[1;", b"2A", "Shift+Up"),
            (b"\x1b[2", b"7;5;106~", "Ctrl+j"),
        ];
        for (head, rest, name) in tests {
            let (mut p, mut out) = (Parser::default(), Vec::new());
            p.feed(head, &mut out);
            assert!(!p.pending(), "{}", head.escape_ascii());
            p.flush(&mut out);
            p.feed(rest, &mut out);
            assert_eq!(out, named(&[name]), "{}", head.escape_ascii());
        }
    }

    /// A paste is never given up on, and its end is found across feeds
    /// without the text being searched again.
    #[test]
    fn paste_waits_for_its_end() {
        let (mut p, mut out) = (Parser::default(), Vec::new());
        p.feed(b"\x1b[200~abc\x1b[20", &mut out);
        assert!(!p.pending());
        p.flush(&mut out);
        p.feed(b"1", &mut out);
        assert_eq!(out, []);
        p.feed(b"~q", &mut out);
        assert_eq!(
            out,
            [vec![Input::Paste("abc".into())], named(&["q"])].concat()
        );
    }

    /// A sequence the terminal never ends waits, and the next byte
    /// that can end one ends it; keys after it are keys.
    #[test]
    fn a_sequence_without_end_is_dropped() {
        let (mut p, mut out) = (Parser::default(), Vec::new());
        p.feed(b"\x1b[", &mut out);
        p.feed(&[b'1'; 4096], &mut out);
        assert!(!p.pending());
        p.feed(b"qj", &mut out);
        assert_eq!(out, named(&["j"]));
    }

    /// xorshift64: the same inputs every run, so a failure repeats.
    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }
    }

    /// Feeds `bytes` cut at random points.
    fn feed_cut(rng: &mut Rng, bytes: &[u8]) -> (Parser, Vec<Input>) {
        let (mut p, mut out) = (Parser::default(), Vec::new());
        let mut rest = bytes;
        while !rest.is_empty() {
            let (head, tail) = rest.split_at(1 + rng.below(rest.len()));
            p.feed(head, &mut out);
            rest = tail;
        }
        (p, out)
    }

    /// The table's cases back to back are each what it is alone.
    #[test]
    fn cases_in_a_row() {
        let keys = KEYS.iter().map(|&(b, names)| (b, named(names)));
        let other = other().into_iter().map(|(b, want)| (b, vec![want]));
        let cases: Vec<_> = keys.chain(other).collect();
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for _ in 0..2000 {
            let (mut bytes, mut want) = (Vec::new(), Vec::new());
            for _ in 0..1 + rng.below(8) {
                let (b, w) = &cases[rng.below(cases.len())];
                bytes.extend_from_slice(b);
                want.extend_from_slice(w);
            }
            let (_, out) = feed_cut(&mut rng, &bytes);
            assert_eq!(out, want, "{}", bytes.escape_ascii());
        }
    }

    /// Bytes from the pieces of sequences, at random: however they are
    /// cut they make the same inputs, nothing panics, and once a paste
    /// is ended and a flush has settled an Esc, keys are keys again.
    #[test]
    fn random_bytes() {
        const PIECES: &[&[u8]] = &[
            b"\x1b",
            b"\x1b[",
            b"\x1bO",
            b"\x1b[<",
            b"\x1b[?",
            b"\x1b[M",
            b"\x1b[[",
            b"\x1b[200~",
            b"\x1b[201~",
            b"0",
            b"1",
            b"2",
            b"5",
            b"27",
            b"57441",
            b"4294967296",
            b";",
            b":",
            b"~",
            b"u",
            b"M",
            b"m",
            b"$",
            b"^",
            b"@",
            b"A",
            b"P",
            b"R",
            b"Z",
            b"a",
            b"c",
            b"y",
            b"q",
            b" ",
            b"\r",
            b"\x00",
            b"\x7f",
            b"\xc3",
            b"\xa9",
            b"\xe3\x81",
            b"\xf0\x9f",
            b"\xff",
        ];
        let mut rng = Rng(0x2545_f491_4f6c_dd1d);
        for _ in 0..20_000 {
            let mut bytes = Vec::new();
            for _ in 0..rng.below(12) {
                bytes.extend_from_slice(PIECES[rng.below(PIECES.len())]);
            }
            let (mut whole, mut want) = (Parser::default(), Vec::new());
            whole.feed(&bytes, &mut want);
            let (mut cut, out) = feed_cut(&mut rng, &bytes);
            let at = bytes.escape_ascii();
            assert_eq!(out, want, "{at}");
            assert_eq!(cut.pending(), whole.pending(), "{at}");
            let mut out = Vec::new();
            cut.flush(&mut out);
            cut.feed(b"\x1b[201~\x1b[A\x1b[A", &mut out);
            assert_eq!(out.last(), named(&["Up"]).last(), "{at}");
        }
    }

    /// A text report longer than one read is one report.
    #[test]
    fn long_text_across_reads() {
        let mut report = b"\x1b[0;1;12371".to_vec();
        for _ in 1..180 {
            report.extend_from_slice(b":12371");
        }
        report.push(b'u');
        let (mut p, mut out) = (Parser::default(), Vec::new());
        for chunk in report.chunks(1024) {
            p.feed(chunk, &mut out);
        }
        assert_eq!(out, named(&["こ"; 180]));
    }
}
