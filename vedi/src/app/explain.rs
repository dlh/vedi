//! explain: the next key is named on the status line with what it
//! does in the view shown, and runs nothing. A key that waits for
//! another, as m and ' do, is explained with the key after it.
use crate::app::marks::{Asked, Marking, Step};
use crate::app::views::Role;
use crate::app::{App, Flow};
use crate::input::action::Action;
use crate::input::help;
use crate::input::key::{Key, KeyCode, Mods};
use crate::view::screen::Terminal;

/// What explain waits for.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum Explaining {
    Key,
    /// The key after this one, which opened `Marking`.
    After(Key, Marking),
}

impl<T: Terminal> App<T> {
    pub(super) fn open_explain(&mut self) -> Flow {
        self.explaining = Some(Explaining::Key);
        Flow::Say("explain: type a key".to_string())
    }

    /// The key explain waited for: `k`, or `typed`, the key its text
    /// is, where `k` is not bound.
    pub(super) fn explain_key(&mut self, k: Key, typed: Option<Key>) -> Flow {
        let Some(e) = self.explaining.take() else {
            return Flow::Continue;
        };
        if let Explaining::After(first, m) = e {
            let (a, view) = (m.asked(k), self.views.key_scope());
            // As where the key is awaited: exit quits unless it is the mark's.
            let exit = self.bindings.keymap().lookup(k, view);
            if let Some(c) = exit.filter(|_| a.is_none() && self.own_exit(k)) {
                return Flow::Say(format!("{first} {k} runs {c}: {}", help::doc(&c, view)));
            }
            let extend = self.mark_extends(m == Marking::Go { extend: true });
            return Flow::Say(format!("{first} {k} {}", asked(a, extend)));
        }
        match self.lesson_key(k) {
            Some(super::tutorial::LessonKey::Open(n)) => {
                return Flow::Say(format!("{k} opens lesson {n}"));
            }
            Some(super::tutorial::LessonKey::Hint(hint)) => return Flow::Say(hint.into()),
            None => {}
        }
        let role = self.views.role();
        // The lists take Enter whatever it is bound to.
        if k.normalized() == Key::new(KeyCode::Enter, Mods::NONE) {
            match role {
                Role::ConfigIndex => {
                    return Flow::Say(format!("{k} shows the config under the cursor"));
                }
                Role::Index => {
                    return Flow::Say(format!(
                        "{k} goes to the file or title, or folds the directory"
                    ));
                }
                _ => {}
            }
        }
        let (keys, view) = (self.bindings.keymap(), self.views.key_scope());
        let bound = [Some(k), typed]
            .into_iter()
            .flatten()
            .find_map(|k| Some((k, keys.lookup(k, view)?)));
        let Some((k, c)) = bound else {
            return Flow::Say(format!("{k} is not bound"));
        };
        if c.action == Action::OpenLink && self.tutorial.is_some() {
            return Flow::Say(format!("{k} previews the link address"));
        }
        if c.action == Action::Quit && self.in_lesson() && !role.is_aside() {
            return Flow::Say(format!("{k} lists the lessons"));
        }
        self.saw(super::tutorial::Seen::Explained(c.action));
        let marking = match c.action {
            Action::Mark => Some(Marking::Set),
            Action::GotoMark => Some(Marking::Go {
                extend: self.extends(c.extend),
            }),
            _ => None,
        };
        let marks = matches!(
            c.action,
            Action::PrevMark | Action::NextMark | Action::MarkClear
        );
        if (marks || marking.is_some()) && !role.has_marks() {
            return Flow::Say(format!("{k} runs {c}, which does nothing here"));
        }
        if let Some(m) = marking {
            self.explaining = Some(Explaining::After(k, m));
            return Flow::Say(format!("explain {k}: type the key after it"));
        }
        Flow::Say(format!("{k} runs {c}: {}", help::doc(&c, view)))
    }
}

/// What a key after m or ' does, for one that asks for `a`.
fn asked(a: Option<Asked>, extend: bool) -> String {
    let go = if extend {
        "extends the selection"
    } else {
        "goes"
    };
    match a {
        None => "does nothing".to_string(),
        Some(Asked::ClearLine) => "clears the line's marks".to_string(),
        Some(Asked::Set(None)) => "marks the line as the first free letter".to_string(),
        Some(Asked::Set(Some(c))) => format!("marks the line as {c}"),
        Some(Asked::Step(Step::Prev)) => format!("{go} to the previous mark"),
        Some(Asked::Step(Step::Next)) => format!("{go} to the next mark"),
        Some(Asked::Back) => format!("{go} to before the last jump"),
        Some(Asked::Go(c)) => format!("{go} to mark {c}"),
    }
}
