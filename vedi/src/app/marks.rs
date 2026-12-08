//! Marks: m and a letter marks the cursor's place and the view; ' and
//! the letter goes back to it, '' to before the last jump. m and
//! Backspace, or :mark_clear, clears them. They are the text's: the &
//! list and help have none.

use crate::app::text_view::Motion;
use crate::app::views::Role;
use crate::app::{App, Flow};
use crate::input::key::{Key, KeyCode, Mods};
use crate::view::screen::Terminal;

/// What the letter typed next does.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum Marking {
    Set,
    /// Goes to it, extending the selection if `extend`.
    Go {
        extend: bool,
    },
}

impl<T: Terminal> App<T> {
    /// Waits for the letter `m` takes.
    pub(super) fn open_mark(&mut self, m: Marking) -> Flow {
        if self.views.role() != Role::Text {
            return Flow::Fail("no marks in the list".to_string());
        }
        self.marking = Some(m);
        Flow::Say(match m {
            Marking::Set => "mark: type a letter".to_string(),
            Marking::Go { .. } => "go to mark: type a letter, or '".to_string(),
        })
    }

    /// A key after m or ': a letter sets or goes to its mark, Backspace
    /// after m clears the cursor's line's, and ' after ' goes back. Any
    /// other key does nothing.
    pub(super) fn mark_key(&mut self, k: Key) -> Flow {
        let Some(m) = self.marking.take() else {
            return Flow::Continue;
        };
        let k = k.normalized();
        if m == Marking::Set && k == Key::new(KeyCode::Backspace, Mods::NONE) {
            let on = self.views.shown.clear_line_marks();
            return match &on[..] {
                [] => Flow::Fail("no mark on this line".to_string()),
                _ => Flow::Say(cleared(&on)),
            };
        }
        let KeyCode::Char(c) = k.code else {
            return Flow::Continue;
        };
        if k.mods != Mods::NONE {
            return Flow::Continue;
        }
        let v = &mut self.views.shown;
        match m {
            Marking::Set if c.is_ascii_alphabetic() => {
                v.put_mark(c);
                return Flow::Say(format!("marked {c}"));
            }
            Marking::Go { extend } if c == '\'' => {
                if !v.jumped() {
                    return Flow::Fail("no previous position".to_string());
                }
                v.go(Motion::Back, extend);
            }
            Marking::Go { extend } if c.is_ascii_alphabetic() => {
                if !v.has_mark(c) {
                    return Flow::Fail(format!("no mark {c}"));
                }
                v.go(Motion::Mark(c), extend);
            }
            _ => {}
        }
        Flow::Continue
    }

    /// :mark_clear: the marks `letters` name, or every one.
    pub(super) fn mark_clear(&mut self, letters: &[&str]) -> Result<Flow, String> {
        if self.views.role() != Role::Text {
            return Err("no marks in the list".to_string());
        }
        let v = &mut self.views.shown;
        if letters.is_empty() {
            return match v.clear_marks() {
                0 => Err("no marks".to_string()),
                _ => Ok(Flow::Say("cleared all marks".to_string())),
            };
        }
        let mut cs = Vec::new();
        for l in letters {
            let mut chars = l.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if c.is_ascii_alphabetic() => cs.push(c),
                _ => return Err(format!("not a mark: {l}")),
            }
        }
        if let Some(c) = cs.iter().find(|&&c| !v.has_mark(c)) {
            return Err(format!("no mark {c}"));
        }
        for &c in &cs {
            v.clear_mark(c);
        }
        Ok(Flow::Say(cleared(&cs)))
    }
}

/// What clearing the marks `cs` says.
fn cleared(cs: &[char]) -> String {
    let names: Vec<String> = cs.iter().map(char::to_string).collect();
    match cs {
        [_] => format!("cleared mark {}", names[0]),
        _ => format!("cleared marks {}", names.join(" ")),
    }
}
