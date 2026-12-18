//! Marks: m and a letter, or :mark, marks the cursor's place and the
//! view; ' and the letter goes back to it, '' to before the last jump.
//! m and Enter, or :mark alone, takes the first free letter. A line
//! holds one mark: marking it replaces another letter's. m and
//! Backspace, or :mark_clear, clears them. They are the text's: in the
//! & list they act on the pointed line's place in the text.
use crate::app::text_view::Motion;
use crate::app::views::Role;
use crate::app::{App, Flow};
use crate::input::key::{Key, KeyCode, Mods};
use crate::text::buffer::Pos;
use crate::view::screen::Terminal;

/// Which way prev_mark and next_mark go.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum Step {
    Prev,
    Next,
}

/// What the letter typed next does.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum Marking {
    Set,
    /// Goes to it, extending the selection if `extend`.
    Go {
        extend: bool,
    },
}

// Marks are the text's (Role::has_marks): in the built-in configs they
// do nothing.
impl<T: Terminal> App<T> {
    /// Waits for the letter `m` takes.
    pub(super) fn open_mark(&mut self, m: Marking) -> Flow {
        if !self.views.role().has_marks() {
            return Flow::Continue;
        }
        self.marking = Some(m);
        Flow::Say(match m {
            Marking::Set => "mark: type a letter, or Enter".to_string(),
            Marking::Go { .. } => "go to mark: type a letter, ', [ or ]".to_string(),
        })
    }

    /// A key after m or ': a letter sets or goes to its mark, Enter after
    /// m sets the first free one, Backspace after m clears the cursor's
    /// line's, ' after ' goes back, and [ and ] after ' go to the
    /// previous and next mark. Any other key does nothing. In
    /// the list, the line is the pointed one's in the text, and going to
    /// a mark shows the text, as Enter does.
    pub(super) fn mark_key(&mut self, k: Key) -> Flow {
        let Some(m) = self.marking.take() else {
            return Flow::Continue;
        };
        let at = self.mark_pos();
        let k = k.normalized();
        if m == Marking::Set && k == Key::new(KeyCode::Backspace, Mods::NONE) {
            let Some(at) = at else {
                return Flow::Fail("no line listed".to_string());
            };
            let on = self.views.text_mut().clear_line_marks(at.line);
            return match &on[..] {
                [] => Flow::Fail("no mark on this line".to_string()),
                _ => Flow::Say(cleared(&on)),
            };
        }
        if k.mods != Mods::NONE {
            return Flow::Continue;
        }
        let c = match k.code {
            KeyCode::Char(c) => c,
            KeyCode::Enter if m == Marking::Set => return self.set_mark(None),
            _ => return Flow::Continue,
        };
        let to = match m {
            Marking::Set if c.is_ascii_alphabetic() => return self.set_mark(Some(c)),
            Marking::Go { extend } if c == '[' => return self.step_mark(Step::Prev, extend),
            Marking::Go { extend } if c == ']' => return self.step_mark(Step::Next, extend),
            Marking::Go { .. } if c == '\'' => {
                if !self.views.text().jumped() {
                    return Flow::Fail("no previous position".to_string());
                }
                Motion::Back
            }
            Marking::Go { .. } if c.is_ascii_alphabetic() => {
                if !self.views.text().has_mark(c) {
                    return Flow::Fail(format!("no mark {c}"));
                }
                Motion::Mark(c)
            }
            _ => return Flow::Continue,
        };
        self.go_text(to, m == Marking::Go { extend: true });
        Flow::Continue
    }

    /// Marks the cursor's place, or in the list the pointed line's, with
    /// `c`, or with no letter the first free one.
    pub(super) fn set_mark(&mut self, c: Option<char>) -> Flow {
        if !self.views.role().has_marks() {
            return Flow::Continue;
        }
        let Some(at) = self.mark_pos() else {
            return Flow::Fail("no line listed".to_string());
        };
        let Some(c) = c.or_else(|| self.views.text().free_mark(at.line)) else {
            return Flow::Fail("no free letter".to_string());
        };
        let gone = match self.views.role() {
            Role::List => {
                let g = self.geometry();
                let text = self.views.text_mut();
                text.resize(g);
                text.put_mark_at(c, at)
            }
            _ => self.views.shown.put_mark(c),
        };
        let gone: Vec<String> = gone.iter().map(char::to_string).collect();
        Flow::Say(match &gone[..] {
            [] => format!("marked {c}"),
            _ => format!("marked {c}, replaced {}", gone.join(" ")),
        })
    }

    /// :goto and a letter: to its mark.
    pub(super) fn goto_mark(&mut self, c: char) -> Result<Flow, String> {
        if !self.views.role().has_marks() {
            return Ok(Flow::Continue);
        }
        if !self.views.text().has_mark(c) {
            return Err(format!("no mark {c}"));
        }
        self.go_text(Motion::Mark(c), self.extends(false));
        Ok(Flow::Continue)
    }

    /// prev_mark and next_mark: to the nearest mark above or below the
    /// cursor's line, or in the list the pointed line's in the text,
    /// wrapping past the ends.
    pub(super) fn step_mark(&mut self, s: Step, extend: bool) -> Flow {
        if !self.views.role().has_marks() {
            return Flow::Continue;
        }
        let Some(line) = self.mark_pos().map(|p| p.line) else {
            return Flow::Fail("no line listed".to_string());
        };
        let marks = self.views.text().mark_lines();
        let ahead = match s {
            Step::Prev => marks.iter().rfind(|&&(l, _)| l < line),
            Step::Next => marks.iter().find(|&&(l, _)| l > line),
        };
        let wrapped = ahead.is_none();
        let around = match s {
            Step::Prev => marks.last(),
            Step::Next => marks.first(),
        };
        let Some(&(l, c)) = ahead.or(around) else {
            return Flow::Fail("no marks".to_string());
        };
        // A line holds one mark: wrapping to this one means it is the only one.
        if l == line {
            return Flow::Fail("no other mark".to_string());
        }
        self.go_text(Motion::Mark(c), extend);
        if wrapped {
            return Flow::Say("marks wrapped".to_string());
        }
        Flow::Continue
    }

    /// The place a mark acts on: the cursor's, or in the list the
    /// pointed line's in the text; `None` with no line listed.
    fn mark_pos(&self) -> Option<Pos> {
        match self.views.role() {
            Role::List => self.listed_pos(),
            _ => Some(self.views.shown.cursor()),
        }
    }

    /// Moves by `to` in the text; from the list, showing the text, as
    /// Enter does.
    fn go_text(&mut self, to: Motion, extend: bool) {
        let listing = self.views.role() == Role::List;
        if listing {
            self.park_list();
        }
        // A selection in the list is not the text's to extend.
        self.views.shown.go(to, extend && !listing);
    }

    /// :mark_clear: the marks `letters` name, or every one.
    pub(super) fn mark_clear(&mut self, letters: &[&str]) -> Result<Flow, String> {
        if !self.views.role().has_marks() {
            return Ok(Flow::Continue);
        }
        let v = self.views.text_mut();
        if letters.is_empty() {
            return match v.clear_marks() {
                0 => Err("no marks".to_string()),
                _ => Ok(Flow::Say("cleared all marks".to_string())),
            };
        }
        let mut cs = Vec::new();
        for l in letters {
            cs.push(letter(l).ok_or_else(|| format!("not a mark: {l}"))?);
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

/// The mark `s` names: a letter alone.
pub(super) fn letter(s: &str) -> Option<char> {
    let mut chars = s.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphabetic() => Some(c),
        _ => None,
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
