use std::borrow::Cow;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use unicode_segmentation::UnicodeSegmentation;

use crate::app::{App, CopyResult, Flow};
use crate::sys::proc::Killer;
use crate::text::ansi::ViewStyle;
use crate::view::screen::Terminal;

/// A copy under way.
pub(super) struct Copying {
    rx: Receiver<CopyResult>,
    /// How much was sent, for the status line: `3 lines`, `5 chars`.
    amount: String,
    by: By,
    then: Then,
    killer: Option<Killer>,
    text: Option<String>,
}

/// What a copy does once it is in.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum Then {
    Stay,
    /// Quits on success.
    Quit,
}

/// What made a copy.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum By {
    Key,
    /// With the status line hidden, its message is drawn over the text.
    Mouse,
}

impl<T: Terminal> App<T> {
    /// Starts sending the selection to the clipboard; with nothing
    /// selected, what to say. The selection stays either way.
    fn start_copy(&mut self, by: By, then: Then) -> Result<Copying, Flow> {
        let nothing = || Err(Flow::Fail("nothing selected".into()));
        if self.views.shown.selects_nothing() {
            return nothing();
        }
        let Some(sel) = self.views.shown.selection() else {
            return nothing();
        };
        let mut out = Vec::new();
        sel.shown(self.views.shown.buf(), ViewStyle::Raw, &mut out);
        let text = String::from_utf8(out).expect("chars encoded as UTF-8");
        let text = pasted_safely(&text);
        let amount = amount(&text, sel.lines());
        Ok(self.send(&text, amount, by, then))
    }

    /// Starts sending `text` to the clipboard; `amount` is what the status
    /// line says was copied.
    fn send(&mut self, text: &str, amount: String, by: By, then: Then) -> Copying {
        // A copy still under way would land after this one, maybe last.
        if let Some(k) = self.copying.take().and_then(|c| c.killer) {
            k.kill();
        }
        let (tx, rx) = mpsc::channel();
        let copied = Arc::clone(&self.copied);
        let killer = self.copier.copy(
            text,
            Box::new(move |res| {
                let _ = tx.send(res);
                copied();
            }),
        );
        Copying {
            rx,
            amount,
            by,
            then,
            killer,
            text: self.in_lesson().then(|| text.to_owned()),
        }
    }

    /// Sends the selection to the clipboard and says how it went, then
    /// does `then`. A copier that takes time reports on
    /// `Event::Copied`, the keys working meanwhile; a new copy ends
    /// one whose result is yet to be taken up.
    pub(super) fn copy(&mut self, by: By, then: Then) -> Flow {
        match self.start_copy(by, then) {
            Ok(c) => self.copy_began(c),
            Err(flow) => flow,
        }
    }

    /// Sends `text` to the clipboard, as `copy` does the selection, and
    /// says it copied `said`.
    pub(super) fn copy_text(&mut self, text: &str, said: String, by: By, then: Then) -> Flow {
        let c = self.send(&pasted_safely(text), said, by, then);
        self.copy_began(c)
    }

    /// Says how copy `c` went if it is in, else that it is under way.
    fn copy_began(&mut self, c: Copying) -> Flow {
        let by = c.by;
        match c.rx.try_recv() {
            Ok(res) => self.copy_result(&c, res),
            Err(_) => {
                self.copying = Some(c);
                self.say_by(Flow::Say("copying".into()), by)
            }
        }
    }

    /// Takes up the copy's result once it is in, and says how it went.
    pub(super) fn copy_done(&mut self) -> Flow {
        let Some(c) = &self.copying else {
            return Flow::Continue;
        };
        let res = match c.rx.try_recv() {
            Ok(res) => res,
            // A copy this one took the place of was in.
            Err(TryRecvError::Empty) => return Flow::Continue,
            Err(TryRecvError::Disconnected) => Err("no result".into()),
        };
        let c = self.copying.take().expect("checked");
        self.copy_result(&c, res)
    }

    /// Says how copy `c` went, or quits if it went and is to.
    fn copy_result(&mut self, c: &Copying, res: CopyResult) -> Flow {
        if res.is_ok()
            && let Some(text) = &c.text
        {
            self.saw(super::tutorial::Seen::Copied(text));
        }
        let flow = match (copied(&c.amount, res), c.then) {
            ((_, true), Then::Quit) => return Flow::Quit,
            ((msg, true), Then::Stay) => Flow::Say(msg),
            ((msg, false), _) => Flow::Fail(msg),
        };
        self.say_by(flow, c.by)
    }

    /// A copy's result is still to come.
    pub fn copying(&self) -> bool {
        self.copying.is_some()
    }
}

/// The end of a bracketed paste.
const PASTE_END: &str = "\x1b[201~";

/// `text` as it may be pasted at a shell: a carriage return as the `^M`
/// it is drawn as, since a shell reads one as Enter, and the ESC of a
/// paste's end as `^[`, since what follows it would be read as keys.
fn pasted_safely(text: &str) -> Cow<'_, str> {
    if !text.contains('\r') && !text.contains(PASTE_END) {
        return Cow::Borrowed(text);
    }
    let text = text.replace('\r', "^M");
    Cow::Owned(text.replace(PASTE_END, &format!("^[{}", &PASTE_END[1..])))
}

/// How much `text`, `lines` long, is to the eye: its lines when it
/// holds a newline, else its chars, a grapheme cluster each as drawn.
fn amount(text: &str, lines: usize) -> String {
    let (n, noun) = if text.contains('\n') {
        (lines, "line")
    } else {
        (text.graphemes(true).count(), "char")
    };
    let s = if n == 1 { "" } else { "s" };
    format!("{n} {noun}{s}")
}

/// What the status line says of a copy's result, and whether it went.
fn copied(amount: &str, res: CopyResult) -> (String, bool) {
    match res {
        Ok(()) => (format!("copied {amount}"), true),
        Err(e) => (format!("copy failed: {e}"), false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pastes_safely() {
        for (text, want) in [
            ("a\tb\nc", "a\tb\nc"),
            ("a\rb\r", "a^Mb^M"),
            ("\x1b[31mred\x1b[0m", "\x1b[31mred\x1b[0m"),
            ("a\x1b[201~b", "a^[[201~b"),
            // No end is made of what is left.
            ("\x1b\x1b[201~[201~", "\x1b^[[201~[201~"),
            ("\x1b[20\r1~", "\x1b[20^M1~"),
        ] {
            assert_eq!(pasted_safely(text), want, "{text:?}");
        }
        assert!(matches!(pasted_safely("a\x1b[0m"), Cow::Borrowed(_)));
    }
}
