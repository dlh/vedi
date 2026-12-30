//! Tab completion at the : prompt: a command, then its argument.

use std::path::PathBuf;

use crate::app::command::{Args, args, commands, is_command};
use crate::app::options::Lister;
use crate::app::write::{self, Form};
use crate::input::action::{Action, Command, CycleArg};
use crate::input::builtin::BUILTINS;
use crate::input::key::Key;
use crate::input::keymap::Scopes;
use crate::input::setting::{self, Settings};
use crate::sys::words;
use crate::view::style::{self, Element};

pub(super) struct Completion {
    /// The settings in effect: a setting's values are offered from the
    /// one after its current.
    settings: Settings,
    /// Lists a directory, for write's name, and what its ~ stands for.
    list: Lister,
    home: Option<PathBuf>,
    /// What the last Tab found, shown while the line is as it left it.
    matches: Option<Vec<String>>,
    /// The match filled in; `None` for what was typed.
    match_pos: Option<usize>,
    /// The line before the first Tab.
    stem: String,
    /// The line as the last Tab left it.
    filled: String,
}

impl Completion {
    /// Takes `settings`, changed by a prompt key.
    pub fn set_settings(&mut self, settings: &Settings) {
        self.settings.clone_from(settings);
    }

    pub fn new(settings: &Settings, list: Lister, home: Option<PathBuf>) -> Completion {
        Completion {
            settings: settings.clone(),
            list,
            home,
            matches: None,
            match_pos: None,
            stem: String::new(),
            filled: String::new(),
        }
    }

    /// The matches the last Tab found, while `line` is as it left it,
    /// and which of them it filled in.
    pub fn listing(&self, line: &str) -> Option<(&[String], Option<usize>)> {
        match &self.matches {
            Some(ms) if line == self.filled => Some((ms, self.match_pos)),
            _ => None,
        }
    }

    /// Whether the listing is of commands.
    fn listing_commands(&self, line: &str) -> bool {
        self.listing(line).is_some() && last_word(&self.stem).1.is_empty()
    }

    /// Takes the listing down, as any key but Tab does.
    pub fn clear(&mut self) {
        self.matches = None;
    }

    /// Enter: while Tab's list of commands is showing and `line` holds
    /// one of them, the line to put up instead of running it, the space
    /// after the command added for the argument.
    pub fn enter(&mut self, line: &str) -> Option<String> {
        let command = self.filled.trim_end_matches(' ').to_string();
        let fill = self.listing_commands(line) && is_command(&command);
        self.matches = None;
        fill.then(|| self.fill(format!("{command} ")))
    }

    /// What Enter submits: `line` without the trailing space Tab added,
    /// which a recall would complete a word after that is not there.
    pub fn submitted(&self, line: &str) -> String {
        line.trim_end_matches(' ').to_string()
    }

    /// The stem up to the word being completed.
    fn base(&self) -> &str {
        let (word, _) = split(&self.stem);
        &self.stem[..self.stem.len() - word.len()]
    }

    /// Tab: fills in the word being typed at the end of `line` from the
    /// candidates for its place: with one, the word and a space; with
    /// several, what they share, or the first of them when that adds
    /// nothing, listing them; with none, nothing. A setting's whole
    /// value becomes the one after it, marked in the list of them all.
    /// Tab again, the line as the last left it, fills in each match in
    /// turn and then what was typed. `back` goes the other way: the
    /// last match first, the value before. Returns the line as filled
    /// in.
    pub fn tab(&mut self, line: &str, back: bool) -> Option<String> {
        if let Some((ms, at)) = self.listing(line) {
            let pos = match (at, back) {
                (None, false) => Some(0),
                (Some(p), false) => Some(p + 1),
                (None, true) => ms.len().checked_sub(1),
                (Some(p), true) => p.checked_sub(1),
            };
            let (text, at) = match pos.and_then(|p| Some((p, ms.get(p)?))) {
                Some((p, m)) => (format!("{}{}", self.base(), done(m)), Some(p)),
                None => (self.stem.clone(), None),
            };
            self.match_pos = at;
            return Some(self.fill(text));
        }
        self.stem = line.to_string();
        let (word, before) = split(&self.stem);
        let all = self.candidates(&before, word);
        let found: Vec<String> = all
            .iter()
            .filter(|c| c.starts_with(word))
            .cloned()
            .collect();
        let base = self.base().to_string();
        match &found[..] {
            [] => None,
            [one] => {
                let at = all.iter().position(|c| c == one);
                let text = match at {
                    Some(p) if one == word && is_values(&before) => {
                        let step = if back { all.len() - 1 } else { 1 };
                        let p = (p + step) % all.len();
                        let text = format!("{base}{} ", all[p]);
                        self.match_pos = Some(p);
                        self.matches = Some(all);
                        text
                    }
                    _ => format!("{base}{}", done(one)),
                };
                Some(self.fill(text))
            }
            [first, rest @ ..] => {
                let shared = rest.iter().fold(first.as_str(), |s, c| common_prefix(s, c));
                let (text, at) = if shared.len() > word.len() {
                    (format!("{base}{shared}"), None)
                } else if back {
                    let last = rest.len();
                    (format!("{base}{}", done(&found[last])), Some(last))
                } else {
                    (format!("{base}{}", done(first)), Some(0))
                };
                self.match_pos = at;
                self.matches = Some(found);
                Some(self.fill(text))
            }
        }
    }

    /// What a Tab leaves on the prompt.
    fn fill(&mut self, text: String) -> String {
        self.filled.clone_from(&text);
        text
    }

    /// The words that may come after `before`, the words before `word`,
    /// the one being completed: a command first, then its argument;
    /// after write, a flag when `word` begins with -, else a file name.
    /// Names come sorted; a setting's values from the one after its
    /// current, so the first is a change; menu_buttons' buttons at each
    /// word; cycle's setting's values in
    /// their order; map's flags when `word` begins with --, those the
    /// flags before it allow, and what map binds the key to there.
    fn candidates(&self, before: &[&str], word: &str) -> Vec<String> {
        let Some((verb, mut rest)) = before.split_first() else {
            return sorted(commands().map(String::from).collect());
        };
        let mut scopes = Scopes::default();
        if let Some(Args::Map) = args(verb) {
            let Ok((s, after)) = Scopes::parse(verb, rest) else {
                return Vec::new();
            };
            if after.is_empty() && word.starts_with("--") {
                return sorted(s.next_flags().into_iter().map(String::from).collect());
            }
            (scopes, rest) = (s, after);
        }
        match (args(verb), rest) {
            (Some(Args::Cycle), rest) => cycled(rest),
            (Some(Args::Map), [key]) => {
                let Ok(key) = key.parse() else {
                    return Vec::new();
                };
                Command::names()
                    .into_iter()
                    .filter(|n| match Command::parse_binding(n) {
                        Ok(c) => scopes.admits(key, c.as_ref()).is_ok(),
                        // cycle, which needs a setting
                        Err(_) => !admitted_cycles(&scopes, key).is_empty(),
                    })
                    .collect()
            }
            (Some(Args::Map), [key, "cycle"]) => key
                .parse()
                .map_or_else(|_| Vec::new(), |key| admitted_cycles(&scopes, key)),
            (Some(Args::Map), [_, "cycle", rest @ ..]) => cycled(rest),
            (Some(Args::Write), []) if word.starts_with('-') => {
                Form::FLAGS.map(|(f, _)| f.to_string()).into()
            }
            // A name here beginning with - gets ./ before it, or write
            // would read it as the flag; after one, it cannot.
            (Some(Args::Write), []) => sorted(
                self.paths(word)
                    .into_iter()
                    .map(|p| {
                        if p.starts_with('-') {
                            format!("./{p}")
                        } else {
                            p
                        }
                    })
                    .collect(),
            ),
            (Some(Args::Write), [_]) => sorted(self.paths(word)),
            (Some(Args::Color), []) => sorted(Element::ALL.map(|e| e.name().to_string()).into()),
            // Both settings have a default, so it needs the line: keys default.
            (Some(Args::Configs), []) => BUILTINS
                .iter()
                .filter(|b| b.name != "default")
                .map(|b| b.name.to_string())
                .collect(),
            (Some(Args::Configs), [verb]) => BUILTINS
                .iter()
                .filter(|b| b.kind.verb() == *verb)
                .map(|b| b.name.to_string())
                .collect(),
            (Some(Args::Color), [_, ..]) => sorted(style::style_words()),
            // No more than the line takes.
            (Some(Args::Setting(s)), named) if s.name == "menu_buttons" => {
                match named.len() < setting::MENU_BUTTONS {
                    true => sorted(setting::button_names()),
                    false => Vec::new(),
                }
            }
            (Some(Args::Setting(s)), []) if !s.values().is_empty() => {
                let values = s.values();
                let next = s.next(&s.value(&self.settings));
                let at = values.iter().position(|&v| v == next).unwrap_or(0);
                let (tail, head) = values.split_at(at);
                head.iter().chain(tail).map(|&v| v.to_string()).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The names in the directory of `word`, a path being typed, that
    /// begin as its last part does, each after that directory as typed
    /// and a directory with a / after it; a hidden name only after a
    /// dot. A leading ~ is the home directory, as write has it.
    fn paths(&self, word: &str) -> Vec<String> {
        if word == "~" {
            return vec!["~/".into()];
        }
        let (dir, part) = word.split_at(word.rfind('/').map_or(0, |i| i + 1));
        let path = match dir {
            "" => Ok(PathBuf::from(".")),
            _ => words::expand(self.home.as_deref(), dir),
        };
        let Some(entries) = path.ok().and_then(|p| (self.list)(&p).ok()) else {
            return Vec::new();
        };
        entries
            .iter()
            .filter(|e| e.name.starts_with(part))
            .filter(|e| part.starts_with('.') || !e.name.starts_with('.'))
            .map(|e| format!("{dir}{}{}", e.name, if e.dir { "/" } else { "" }))
            .collect()
    }
}

/// The settings map binds `key` to cycle with `scopes`, sorted.
fn admitted_cycles(scopes: &Scopes, key: Key) -> Vec<String> {
    let names = setting::cycled()
        .filter(|&name| {
            let c = Command {
                action: Action::Cycle,
                extend: false,
                cycle: setting::verb(name).map(|verb| CycleArg {
                    verb,
                    values: Vec::new(),
                }),
            };
            scopes.admits(key, Some(&c)).is_ok()
        })
        .map(String::from)
        .collect();
    sorted(names)
}

/// A candidate filled in whole, with the space that lets the next word
/// type straight on; a directory takes none, so Tab again goes into it.
fn done(candidate: &str) -> String {
    if candidate.ends_with('/') {
        candidate.to_string()
    } else {
        format!("{candidate} ")
    }
}

/// Sorted, as names are offered.
fn sorted(mut names: Vec<String>) -> Vec<String> {
    names.sort();
    names
}

/// What cycle takes after `rest`: a setting, sorted, then its values
/// in their order.
fn cycled(rest: &[&str]) -> Vec<String> {
    match rest {
        [] => sorted(setting::cycled().map(String::from).collect()),
        [s, ..] => setting::lookup(s).map_or_else(Vec::new, |s| {
            s.values().iter().map(|&v| v.to_string()).collect()
        }),
    }
}

/// Splits a prompt into the word being typed, "" after a space, and
/// the words before it.
fn last_word(text: &str) -> (&str, Vec<&str>) {
    let mut before: Vec<&str> = text.split_whitespace().collect();
    let word = match before.last() {
        Some(_) if !text.ends_with(' ') => before.pop().unwrap_or_default(),
        _ => "",
    };
    (word, before)
}

/// `last_word`, except that write's name is the rest of the line after
/// the command and its flag, spaces included.
fn split(text: &str) -> (&str, Vec<&str>) {
    write_name(text).unwrap_or_else(|| last_word(text))
}

/// write's name as typed so far, and the words before it; `None` for
/// another command, or a first word beginning with -, a flag.
fn write_name(text: &str) -> Option<(&str, Vec<&str>)> {
    let (verb, rest) = text.trim_start().split_once(char::is_whitespace)?;
    if !matches!(args(verb), Some(Args::Write)) {
        return None;
    }
    match write::split_args(rest) {
        (None, name) if !name.starts_with('-') => Some((name, vec![verb])),
        // A flag still being typed is the word completed.
        (Some(flag), name) if Form::flag(flag).is_some() && rest.trim_start() != flag => {
            Some((name, vec![verb, flag]))
        }
        _ => None,
    }
}

/// Whether the word after `before` is a setting's value.
fn is_values(before: &[&str]) -> bool {
    matches!(before, [v] if matches!(args(v), Some(Args::Setting(s)) if !s.values().is_empty()))
}

fn common_prefix<'a>(a: &'a str, b: &str) -> &'a str {
    let n = a
        .char_indices()
        .zip(b.chars())
        .find(|((_, x), y)| x != y)
        .map_or(a.len().min(b.len()), |((i, _), _)| i);
    &a[..n]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_word_splits() {
        assert_eq!(last_word(""), ("", vec![]));
        assert_eq!(last_word("wr"), ("wr", vec![]));
        assert_eq!(last_word("wrap "), ("", vec!["wrap"]));
        assert_eq!(last_word("map x sel"), ("sel", vec!["map", "x"]));
    }

    #[test]
    fn split_takes_writes_name_whole() {
        assert_eq!(split("write"), ("write", vec![]));
        assert_eq!(split("write "), ("", vec!["write"]));
        assert_eq!(split("write my f"), ("my f", vec!["write"]));
        assert_eq!(split("write! --raw a b"), ("a b", vec!["write!", "--raw"]));
        assert_eq!(split("write --c"), ("--c", vec!["write"]));
        assert_eq!(split("write --raw -x"), ("-x", vec!["write", "--raw"]));
        assert_eq!(split("wrap_style w"), ("w", vec!["wrap_style"]));
    }

    /// After map's flags and a key, Tab offers each action, and each
    /// setting to cycle, the config takes there, and nothing else.
    #[test]
    fn map_offers_what_config_takes() {
        use crate::input::config::{Config, parse_line};
        let c = Completion::new(
            &Settings::default(),
            std::rc::Rc::new(|_| Ok(Vec::new())),
            None,
        );
        let flags = [
            "",
            "--text",
            "--filter",
            "--filter --help",
            "--prompt",
            "--search-prompt",
            "--filter-prompt",
            "--command-prompt",
            "--search-prompt --filter-prompt",
            "--filter --search-prompt",
        ];
        for flags in flags {
            for key in ["x", "Esc"] {
                let line = format!("map {flags} {key}");
                let before: Vec<&str> = line.split_whitespace().collect();
                let offered = c.candidates(&before, "");
                for name in Command::names().into_iter().filter(|n| n != "cycle") {
                    let ok = parse_line(&format!("{line} {name}"), &mut Config::default()).is_ok();
                    assert_eq!(offered.contains(&name), ok, "{line} {name}");
                }
                let mut before = before.clone();
                before.push("cycle");
                let offered = c.candidates(&before, "");
                for name in setting::cycled() {
                    let ok = [
                        format!("{line} cycle {name}"),
                        format!("{line} cycle {name} 2 3"),
                    ]
                    .iter()
                    .any(|l| parse_line(l, &mut Config::default()).is_ok());
                    assert_eq!(offered.iter().any(|n| n == name), ok, "{line} cycle {name}");
                }
            }
        }
    }

    #[test]
    fn common_prefix_of_strings() {
        assert_eq!(common_prefix("wrap", "wrap_style"), "wrap");
        assert_eq!(common_prefix("select_all", "select_down"), "select_");
        assert_eq!(common_prefix("ab", "cd"), "");
        assert_eq!(common_prefix("", "x"), "");
    }
}
