use crate::input::action::Command;
use crate::input::key::Key;

/// The default bindings, read by the config parser.
pub const DEFAULTS: &str = include_str!("defaults.conf");

/// A view a key can be bound in.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum View {
    Text,
    Filter,
    Help,
}

impl View {
    pub const ALL: [View; 3] = [View::Text, View::Filter, View::Help];

    /// What help calls it.
    pub fn name(self) -> &'static str {
        match self {
            View::Text => "the text",
            View::Filter => "the filter",
            View::Help => "help",
        }
    }

    /// The `map` flag naming it.
    pub fn flag(self) -> &'static str {
        match self {
            View::Text => "--text",
            View::Filter => "--filter",
            View::Help => "--help",
        }
    }
}

/// A prompt a key can be bound at.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Prompt {
    Search,
    Filter,
    Command,
}

impl Prompt {
    pub const ALL: [Prompt; 3] = [Prompt::Search, Prompt::Filter, Prompt::Command];

    /// What help calls it.
    pub fn name(self) -> &'static str {
        match self {
            Prompt::Search => "/ ?",
            Prompt::Filter => "&",
            Prompt::Command => ":",
        }
    }

    /// The `map` flag naming it.
    pub fn flag(self) -> &'static str {
        match self {
            Prompt::Search => "--search-prompt",
            Prompt::Filter => "--filter-prompt",
            Prompt::Command => "--command-prompt",
        }
    }
}

/// Where a binding works, or a key is pressed: a view or a prompt,
/// every one when `None`.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Scope {
    View(Option<View>),
    Prompt(Option<Prompt>),
}

impl Default for Scope {
    fn default() -> Scope {
        Scope::View(None)
    }
}

impl Scope {
    /// Every view, or every prompt.
    pub fn every(self) -> Scope {
        match self {
            Scope::View(_) => Scope::View(None),
            Scope::Prompt(_) => Scope::Prompt(None),
        }
    }
}

/// A key and what it does; `None` unbinds.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Binding {
    pub key: Key,
    pub scope: Scope,
    pub cmd: Option<Command>,
}

/// The bindings in effect, one per key and scope, in order: the help
/// screen lists keys in this order. A view's or a prompt's `None` is
/// kept where it hides a binding for every one.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Keymap(Vec<Binding>);

impl Keymap {
    /// `bs` applied, in order, to an empty map.
    pub fn new(bs: Vec<Binding>) -> Keymap {
        Keymap::default().apply(&bs)
    }

    pub fn bindings(&self) -> &[Binding] {
        &self.0
    }

    /// A copy of the map with `bs` laid over it: a bound key is
    /// replaced in place, a new one appended, and `None` removes it. A
    /// binding for every view, or every prompt, replaces their own for
    /// its key too, so the later line wins.
    pub fn apply(&self, bs: &[Binding]) -> Keymap {
        let mut m = self.0.clone();
        for b in bs {
            let every = b.scope.every();
            if b.scope == every {
                m.retain(|x| x.key != b.key || x.scope == every || x.scope.every() != every);
            }
            let hides = b.scope != every && m.iter().any(|x| x.key == b.key && x.scope == every);
            let i = m.iter().position(|x| x.key == b.key && x.scope == b.scope);
            match (i, &b.cmd) {
                (Some(i), None) if !hides => {
                    m.remove(i);
                }
                (None, None) if !hides => {}
                (Some(i), _) => m[i] = b.clone(),
                (None, _) => m.push(b.clone()),
            }
        }
        Keymap(m)
    }

    /// What `key` does `at` a view or prompt, normalized as a parsed
    /// name is.
    pub fn lookup(&self, key: Key, at: Scope) -> Option<Command> {
        let key = key.normalized();
        [at, at.every()].into_iter().find_map(|s| {
            let b = self.0.iter().find(|b| b.key == key && b.scope == s)?;
            Some(b.cmd.clone())
        })?
    }

    /// The first key bound to `cmd` `at` a view or prompt.
    pub fn find(&self, cmd: &Command, at: Scope) -> Option<Key> {
        self.0
            .iter()
            .filter(|b| b.cmd.as_ref() == Some(cmd))
            .map(|b| b.key)
            .find(|&k| self.lookup(k, at).as_ref() == Some(cmd))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::action::Action;
    use crate::input::key::{KeyCode, Mods};

    fn key(name: &str) -> Key {
        name.parse().unwrap()
    }

    fn bind(k: &str, action: Option<Action>) -> Binding {
        Binding {
            key: key(k),
            scope: Scope::default(),
            cmd: action.map(|action| Command {
                action,
                extend: false,
                cycle: None,
            }),
        }
    }

    #[test]
    fn apply() {
        let m = Keymap::new(vec![
            bind("h", Some(Action::Help)),
            bind("q", Some(Action::Quit)),
        ]);
        let got = m.apply(&[
            bind("h", Some(Action::Left)),
            bind("x", Some(Action::Help)),
            bind("q", None),
            bind("z", None),
        ]);
        let want = [bind("h", Some(Action::Left)), bind("x", Some(Action::Help))];
        assert_eq!(got.bindings(), want);
        assert_eq!(
            m.bindings()[0],
            bind("h", Some(Action::Help)),
            "receiver changed"
        );
    }

    /// A key bound twice does what its later binding says, in the place
    /// of its first.
    #[test]
    fn later_binding_wins() {
        let m = Keymap::new(vec![
            bind("j", Some(Action::Down)),
            bind("k", Some(Action::Up)),
            bind("j", Some(Action::Quit)),
        ]);
        assert_eq!(
            m.bindings(),
            [bind("j", Some(Action::Quit)), bind("k", Some(Action::Up))]
        );
        assert_eq!(
            m.lookup(key("j"), Scope::View(Some(View::Text))),
            bind("j", Some(Action::Quit)).cmd
        );
    }

    fn scoped(k: &str, scope: Scope, action: Option<Action>) -> Binding {
        Binding {
            scope,
            ..bind(k, action)
        }
    }

    const TEXT: Scope = Scope::View(Some(View::Text));
    const FILTER: Scope = Scope::View(Some(View::Filter));
    const SEARCH: Scope = Scope::Prompt(Some(Prompt::Search));
    const COMMAND: Scope = Scope::Prompt(Some(Prompt::Command));

    /// A view's binding beats the one for every view there, its `None`
    /// included; a later one for every view replaces both. Prompts'
    /// are apart from the views', and the same among themselves.
    #[test]
    fn scopes() {
        let m = Keymap::new(vec![
            bind("x", Some(Action::Quit)),
            scoped("x", FILTER, None),
            scoped("y", FILTER, None),
            scoped("+", FILTER, Some(Action::Down)),
            scoped("a", Scope::Prompt(None), Some(Action::Help)),
            scoped("a", SEARCH, Some(Action::Up)),
        ]);
        let cmd = |a| bind("_", Some(a)).cmd;
        assert_eq!(m.lookup(key("x"), TEXT), cmd(Action::Quit));
        assert_eq!(m.lookup(key("x"), FILTER), None);
        assert_eq!(m.bindings().len(), 5, "y's none hides nothing");
        assert_eq!(m.lookup(key("+"), TEXT), None);
        assert_eq!(m.lookup(key("+"), FILTER), cmd(Action::Down));
        assert_eq!(m.lookup(key("x"), SEARCH), None);
        assert_eq!(m.lookup(key("a"), TEXT), None);
        assert_eq!(m.lookup(key("a"), COMMAND), cmd(Action::Help));
        assert_eq!(m.lookup(key("a"), SEARCH), cmd(Action::Up));
        assert_eq!(m.find(&cmd(Action::Quit).unwrap(), FILTER), None);
        let m = m.apply(&[
            bind("+", Some(Action::Up)),
            bind("x", None),
            scoped("a", Scope::Prompt(None), Some(Action::Down)),
        ]);
        assert_eq!(m.lookup(key("+"), FILTER), cmd(Action::Up));
        assert_eq!(m.lookup(key("x"), TEXT), None);
        assert_eq!(m.lookup(key("a"), SEARCH), cmd(Action::Down));
    }

    #[test]
    fn lookup_and_find() {
        let m = Keymap::new(vec![
            bind("Ctrl+f", Some(Action::PageDown)),
            bind("f", Some(Action::PageDown)),
        ]);
        let page_down = bind("f", Some(Action::PageDown)).cmd;
        assert_eq!(
            m.lookup(Key::new(KeyCode::Char('\x06'), Mods::NONE), TEXT),
            page_down
        );
        assert_eq!(m.lookup(key("g"), TEXT), None);
        assert_eq!(
            m.find(page_down.as_ref().unwrap(), TEXT),
            Some(key("Ctrl+f"))
        );
        assert_eq!(
            m.find(&bind("q", Some(Action::Quit)).cmd.unwrap(), TEXT),
            None
        );
    }
}
