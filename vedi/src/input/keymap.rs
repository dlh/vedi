use crate::input::action::{Command, Only};
use crate::input::key::{Key, KeyCode, Mods};
use crate::input::setting;

/// The default bindings, read by the config parser.
pub const DEFAULTS: &str = include_str!("defaults.conf");

/// A view a key can be bound in.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum View {
    Text,
    Filter,
    Index,
    Help,
}

impl View {
    pub const ALL: [View; 4] = [View::Text, View::Filter, View::Index, View::Help];

    /// What help calls it.
    pub fn name(self) -> &'static str {
        match self {
            View::Text => "the text",
            View::Filter => "the filter",
            View::Index => "the index",
            View::Help => "help",
        }
    }

    /// The `map` flag naming it.
    pub fn flag(self) -> &'static str {
        match self {
            View::Text => "--text",
            View::Filter => "--filter",
            View::Index => "--index",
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

/// A key a prompt keeps for itself, by what it does there unbound:
/// `map` can't bind one at a prompt. Tab is kept at the prompts that
/// don't complete too.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Reserved {
    /// Run the line.
    Submit,
    /// Complete the line, at a prompt that completes.
    Complete,
    Cancel,
}

impl Reserved {
    pub const ALL: [Reserved; 3] = [Reserved::Submit, Reserved::Complete, Reserved::Cancel];

    /// What `key` does at a prompt, if the prompt keeps it. Enter, Tab
    /// and Esc with modifiers do the same, but `map` can take them.
    pub fn of(key: Key) -> Option<Reserved> {
        let key = key.normalized();
        match key.code {
            KeyCode::Enter => Some(Reserved::Submit),
            KeyCode::Tab => Some(Reserved::Complete),
            KeyCode::Esc => Some(Reserved::Cancel),
            KeyCode::Char('g' | 'c') if key.mods == Mods::CTRL => Some(Reserved::Cancel),
            _ => None,
        }
    }

    /// The keys kept for it, as help and `map` name them.
    pub const fn keys(self) -> &'static [&'static str] {
        match self {
            Reserved::Submit => &["Enter"],
            Reserved::Complete => &["Tab"],
            Reserved::Cancel => &["Esc", "Ctrl+g", "Ctrl+c"],
        }
    }

    /// Whether `map` at a prompt can't take `key`.
    fn bars(key: Key) -> bool {
        Reserved::of(key).is_some_and(|r| {
            r.keys().iter().any(|k| {
                k.parse::<Key>()
                    .is_ok_and(|k| k.normalized() == key.normalized())
            })
        })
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
    /// Those a flag names, in the order completion offers them.
    const FLAGGED: [Scope; 8] = [
        Scope::View(Some(View::Text)),
        Scope::View(Some(View::Filter)),
        Scope::View(Some(View::Index)),
        Scope::View(Some(View::Help)),
        Scope::Prompt(Some(Prompt::Search)),
        Scope::Prompt(Some(Prompt::Filter)),
        Scope::Prompt(Some(Prompt::Command)),
        Scope::Prompt(None),
    ];

    /// Every view, or every prompt.
    pub fn every(self) -> Scope {
        match self {
            Scope::View(_) => Scope::View(None),
            Scope::Prompt(_) => Scope::Prompt(None),
        }
    }

    /// The `map` flag naming it; every view, the default, has none.
    fn flag(self) -> Option<&'static str> {
        match self {
            Scope::View(v) => v.map(View::flag),
            Scope::Prompt(Some(p)) => Some(p.flag()),
            Scope::Prompt(None) => Some("--prompt"),
        }
    }

    /// How many views or prompts it takes in.
    fn count(self) -> usize {
        match self {
            Scope::View(None) => View::ALL.len(),
            Scope::Prompt(None) => Prompt::ALL.len(),
            _ => 1,
        }
    }

    /// The prompts it takes in.
    fn prompts(self) -> &'static [Prompt] {
        match self {
            Scope::View(_) => &[],
            Scope::Prompt(None) => &Prompt::ALL,
            Scope::Prompt(Some(p)) => match p {
                Prompt::Search => &[Prompt::Search],
                Prompt::Filter => &[Prompt::Filter],
                Prompt::Command => &[Prompt::Command],
            },
        }
    }
}

/// The scopes the flags leading a `map` or `clear_all_shortcuts` line
/// name, and what `map` binds there.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Scopes(Vec<Scope>);

impl Scopes {
    /// The scopes the flags leading `f` name, for `verb`, and the
    /// words after them.
    pub fn parse<'a, 'b>(
        verb: &str,
        mut f: &'b [&'a str],
    ) -> Result<(Scopes, &'b [&'a str]), String> {
        let mut scopes = Vec::new();
        while let Some(&flag) = f.first().filter(|w| w.starts_with("--")) {
            let s = Scope::FLAGGED
                .into_iter()
                .find(|s| s.flag() == Some(flag))
                .ok_or_else(|| format!("unknown {verb} flag {flag}"))?;
            scopes.push(s);
            f = &f[1..];
        }
        Ok((Scopes(scopes), f))
    }

    /// The scopes named, or `default` when no flag named one.
    pub fn or(self, default: &[Scope]) -> Vec<Scope> {
        if self.0.is_empty() {
            default.to_vec()
        } else {
            self.0
        }
    }

    fn has_view(&self) -> bool {
        self.0.iter().any(|s| matches!(s, Scope::View(_)))
    }

    fn has_prompt(&self) -> bool {
        self.0.iter().any(|s| matches!(s, Scope::Prompt(_)))
    }

    /// The flags `map` takes after these, not one given: a view's
    /// after a view's, a prompt's after a prompt's, none after both.
    pub fn next_flags(&self) -> Vec<&'static str> {
        let (view, prompt) = (self.has_view(), self.has_prompt());
        if view && prompt {
            return Vec::new();
        }
        Scope::FLAGGED
            .into_iter()
            .filter(|s| !self.0.contains(s))
            .filter(|s| match s {
                Scope::View(_) => !prompt,
                Scope::Prompt(_) => !view,
            })
            .filter_map(Scope::flag)
            .collect()
    }

    /// Whether `map` with these flags binds `key` to `cmd`, or unbinds
    /// it for `None`; the error says why not. A prompt key edits the
    /// line, moves what is under the prompt or changes a setting, and
    /// leaves the prompt open: it can't be one the prompt needs to end,
    /// select, or cycle what reloads, nor run what does nothing at one
    /// of its prompts.
    pub fn admits(&self, key: Key, cmd: Option<&Command>) -> Result<(), String> {
        if !self.has_prompt() {
            let Some(c) = cmd else {
                return Ok(());
            };
            let only = |view: View| {
                let view = Scope::View(Some(view));
                match self.0.is_empty() || self.0.iter().any(|&s| s != view) {
                    true => Err(format!("{} takes {}", c.action, view.flag().unwrap_or(""))),
                    false => Ok(()),
                }
            };
            return match c.action.only() {
                Some(Only::Filter) => only(View::Filter),
                Some(Only::Index) => only(View::Index),
                Some(Only::Prompt) => Err(format!("{} takes a prompt's flag", c.action)),
                _ => Ok(()),
            };
        }
        if self.has_view() {
            return Err("a prompt key takes no view".to_string());
        }
        if Reserved::bars(key) {
            let keys: Vec<&str> = Reserved::ALL
                .iter()
                .flat_map(|r| r.keys())
                .copied()
                .collect();
            return Err(format!("a prompt key can't be {}", setting::or_list(&keys)));
        }
        let Some(c) = cmd else {
            return Ok(());
        };
        if c.cycle.as_ref().is_some_and(|a| a.verb.name == "open_cmd") {
            return Err("a prompt key can't cycle open_cmd".to_string());
        }
        let Some((_, works)) = c.action.at_prompt().filter(|_| !c.extend) else {
            return Err(format!("a prompt key can't run {c}"));
        };
        if self
            .0
            .iter()
            .flat_map(|s| s.prompts())
            .any(|p| !works.contains(p))
        {
            let flags: Vec<&str> = works.iter().map(|p| p.flag()).collect();
            let flags = match flags.as_slice() {
                [one] => one.to_string(),
                _ => setting::or_list(&flags),
            };
            return Err(format!("{} takes {flags}", c.action));
        }
        Ok(())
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

    /// A copy of the map with nothing bound at `s`, not even for every
    /// view or prompt: `s` hides each key bound for every one, as a
    /// `None` of its own.
    pub fn clear(&self, s: Scope) -> Keymap {
        let every = s.every();
        if s == every {
            return Keymap(
                self.0
                    .iter()
                    .filter(|b| b.scope.every() != every)
                    .cloned()
                    .collect(),
            );
        }
        let mut m: Vec<Binding> = self.0.iter().filter(|b| b.scope != s).cloned().collect();
        let hides: Vec<Binding> = m
            .iter()
            .filter(|b| b.scope == every)
            .map(|b| Binding {
                scope: s,
                cmd: None,
                ..b.clone()
            })
            .collect();
        m.extend(hides);
        // Once each view or prompt binds or hides a key, the binding for
        // every one is reached nowhere: clearing them one by one leaves
        // what clearing every one does.
        let own = |key, b: &Binding| b.key == key && b.scope != every && b.scope.every() == every;
        let dead: Vec<Key> = m
            .iter()
            .filter(|b| {
                b.scope == every && m.iter().filter(|x| own(b.key, x)).count() == every.count()
            })
            .map(|b| b.key)
            .collect();
        m.retain(|b| {
            b.scope.every() != every
                || !dead.contains(&b.key)
                || b.scope != every && b.cmd.is_some()
        });
        Keymap(m)
    }

    /// The bindings help lists, in map order: a view's or a prompt's
    /// only where it changes what the key does there.
    pub fn listed(&self) -> impl Iterator<Item = &Binding> {
        self.0.iter().filter(|b| {
            let every = b.scope.every();
            b.scope == every || self.get(b.key, every).map(|x| &x.cmd) != Some(&b.cmd)
        })
    }

    /// Whether `s` hides every key bound for every view or prompt, and
    /// there is one.
    pub fn hides_all(&self, s: Scope) -> bool {
        let every = s.every();
        let mut keys = self.0.iter().filter(|b| b.scope == every).peekable();
        s != every
            && keys.peek().is_some()
            && keys.all(|b| self.get(b.key, s).is_some_and(|x| x.cmd.is_none()))
    }

    fn get(&self, key: Key, s: Scope) -> Option<&Binding> {
        self.0.iter().find(|b| b.key == key && b.scope == s)
    }

    /// What `key` does `at` a view or prompt, normalized as a parsed
    /// name is.
    pub fn lookup(&self, key: Key, at: Scope) -> Option<Command> {
        let key = key.normalized();
        [at, at.every()]
            .into_iter()
            .find_map(|s| self.get(key, s))?
            .cmd
            .clone()
    }

    /// The first key bound to `cmd` `at` a view or prompt.
    pub fn find(&self, cmd: &Command, at: Scope) -> Option<Key> {
        self.find_by(|c| c == cmd, at)
    }

    /// The first key bound to a command `is` holds for, `at` a view or
    /// prompt.
    pub fn find_by(&self, is: impl Fn(&Command) -> bool, at: Scope) -> Option<Key> {
        self.0
            .iter()
            .filter(|b| b.cmd.as_ref().is_some_and(&is))
            .map(|b| b.key)
            .find(|&k| self.lookup(k, at).as_ref().is_some_and(&is))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::action::Action;

    fn key(name: &str) -> Key {
        name.parse().unwrap()
    }

    /// The keys named for each are the ones it is for.
    #[test]
    fn reserved_keys_agree() {
        for r in Reserved::ALL {
            for k in r.keys() {
                assert_eq!(Reserved::of(key(k)), Some(r), "{k}");
                assert!(Reserved::bars(key(k)), "{k}");
            }
        }
        for k in ["Shift+Tab", "Alt+Enter", "Ctrl+Shift+g", "g"] {
            assert!(!Reserved::bars(key(k)), "{k}");
        }
    }

    fn bind(k: &str, action: Option<Action>) -> Binding {
        Binding {
            key: key(k),
            scope: Scope::default(),
            cmd: action.map(Command::of),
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

    /// Clearing a view leaves the others what they had, the keys for
    /// every view included, and the prompts alone; clearing every view
    /// leaves none.
    #[test]
    fn clear() {
        const HELP: Scope = Scope::View(Some(View::Help));
        let m = Keymap::new(vec![
            bind("x", Some(Action::Quit)),
            scoped("x", FILTER, None),
            scoped("y", TEXT, Some(Action::Up)),
            scoped("z", FILTER, Some(Action::Down)),
            scoped("a", Scope::Prompt(None), Some(Action::Left)),
        ]);
        let got = m.clear(TEXT);
        assert_eq!(
            got.bindings(),
            [
                bind("x", Some(Action::Quit)),
                scoped("x", FILTER, None),
                scoped("z", FILTER, Some(Action::Down)),
                scoped("a", Scope::Prompt(None), Some(Action::Left)),
                scoped("x", TEXT, None),
            ]
        );
        assert_eq!(got.lookup(key("x"), HELP), m.lookup(key("x"), HELP));
        assert!(got.hides_all(TEXT) && !got.hides_all(HELP));
        let same = got.apply(&[scoped("x", TEXT, Some(Action::Quit))]);
        assert!(
            same.listed().all(|b| b.scope != TEXT),
            "x does there what it does in every view"
        );
        let got = (got.clear(FILTER).clear(HELP)).clear(Scope::View(Some(View::Index)));
        assert_eq!(got, m.clear(Scope::View(None)));
        assert_eq!(
            got.bindings(),
            [scoped("a", Scope::Prompt(None), Some(Action::Left))]
        );
        let got = m.clear(SEARCH);
        assert_eq!(got.lookup(key("a"), SEARCH), None);
        assert_eq!(got.lookup(key("a"), COMMAND), m.lookup(key("a"), COMMAND));
        assert_eq!(got.lookup(key("x"), TEXT), m.lookup(key("x"), TEXT));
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
