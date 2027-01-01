use std::fmt;
use std::str::FromStr;

use crate::input::keymap::Prompt;
use crate::input::setting::{self, Verb};

/// Movement actions come first, so `is_movement` is a range.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    HalfPageUp,
    HalfPageDown,
    WordLeft,
    WordRight,
    ParagraphUp,
    ParagraphDown,
    First,
    Last,
    ScreenTop,
    ScreenMiddle,
    ScreenBottom,
    PrevFile,
    NextFile,
    PrevSection,
    NextSection,
    GotoMark,
    PrevMark,
    NextMark,
    ScrollToCursor,
    Mark,
    MarkClear,
    Index,
    OpenLink,
    CopyLink,
    Follow,
    SelectAll,
    ClearSelection,
    ToggleSelection,
    ToggleBlockSelection,
    Copy,
    CopyAndQuit,
    PrintAndQuit,
    Search,
    SearchBack,
    SearchNext,
    SearchPrev,
    Filter,
    Hint,
    HintLinks,
    Pin,
    CommandPrompt,
    Cycle,
    Quit,
    Exit,
    Suspend,
    Help,
    Explain,
    About,
    Configs,
    Warnings,
    Docs,
    Tutorial,
    Menu,
    Reload,
    Edit,
    FilterJump,
    FilterClose,
    Fold,
    HistoryPrev,
    HistoryNext,
    DeleteLeft,
    DeleteRight,
    DeleteWordLeft,
    DeleteHome,
    DeleteEnd,
    SearchNegate,
}

/// In declaration order: `name` indexes it.
const NAMES: [(Action, &str); 74] = [
    (Action::Up, "up"),
    (Action::Down, "down"),
    (Action::Left, "left"),
    (Action::Right, "right"),
    (Action::Home, "home"),
    (Action::End, "end"),
    (Action::PageUp, "page_up"),
    (Action::PageDown, "page_down"),
    (Action::HalfPageUp, "half_page_up"),
    (Action::HalfPageDown, "half_page_down"),
    (Action::WordLeft, "word_left"),
    (Action::WordRight, "word_right"),
    (Action::ParagraphUp, "paragraph_up"),
    (Action::ParagraphDown, "paragraph_down"),
    (Action::First, "first"),
    (Action::Last, "last"),
    (Action::ScreenTop, "screen_top"),
    (Action::ScreenMiddle, "screen_middle"),
    (Action::ScreenBottom, "screen_bottom"),
    (Action::PrevFile, "prev_file"),
    (Action::NextFile, "next_file"),
    (Action::PrevSection, "prev_section"),
    (Action::NextSection, "next_section"),
    (Action::GotoMark, "goto_mark"),
    (Action::PrevMark, "prev_mark"),
    (Action::NextMark, "next_mark"),
    (Action::ScrollToCursor, "scroll_to_cursor"),
    (Action::Mark, "mark"),
    (Action::MarkClear, "mark_clear"),
    (Action::Index, "index"),
    (Action::OpenLink, "open_link"),
    (Action::CopyLink, "copy_link"),
    (Action::Follow, "follow"),
    (Action::SelectAll, "select_all"),
    (Action::ClearSelection, "clear_selection"),
    (Action::ToggleSelection, "toggle_selection"),
    (Action::ToggleBlockSelection, "toggle_block_selection"),
    (Action::Copy, "copy"),
    (Action::CopyAndQuit, "copy_and_quit"),
    (Action::PrintAndQuit, "print_and_quit"),
    (Action::Search, "search"),
    (Action::SearchBack, "search_back"),
    (Action::SearchNext, "search_next"),
    (Action::SearchPrev, "search_prev"),
    (Action::Filter, "filter"),
    (Action::Hint, "hint"),
    (Action::HintLinks, "hint_links"),
    (Action::Pin, "pin"),
    (Action::CommandPrompt, "command"),
    (Action::Cycle, "cycle"),
    (Action::Quit, "quit"),
    (Action::Exit, "exit"),
    (Action::Suspend, "suspend"),
    (Action::Help, "help"),
    (Action::Explain, "explain"),
    (Action::About, "about"),
    (Action::Configs, "configs"),
    (Action::Warnings, "warnings"),
    (Action::Docs, "docs"),
    (Action::Tutorial, "tutorial"),
    (Action::Menu, "menu"),
    (Action::Reload, "reload"),
    (Action::Edit, "edit"),
    (Action::FilterJump, "filter_jump"),
    (Action::FilterClose, "filter_close"),
    (Action::Fold, "fold"),
    (Action::HistoryPrev, "history_prev"),
    (Action::HistoryNext, "history_next"),
    (Action::DeleteLeft, "delete_left"),
    (Action::DeleteRight, "delete_right"),
    (Action::DeleteWordLeft, "delete_word_left"),
    (Action::DeleteHome, "delete_home"),
    (Action::DeleteEnd, "delete_end"),
    (Action::SearchNegate, "search_negate"),
];

/// The name that unbinds a key.
const NONE: &str = "none";

impl Action {
    pub const ALL: [Action; NAMES.len()] = {
        let mut all = [Action::Up; NAMES.len()];
        let mut i = 0;
        while i < NAMES.len() {
            all[i] = NAMES[i].0;
            i += 1;
        }
        all
    };

    pub fn is_movement(self) -> bool {
        (Action::Up as u8..=Action::NextMark as u8).contains(&(self as u8))
    }

    fn name(self) -> &'static str {
        NAMES[self as usize].1
    }

    /// Where the action works, when that is not everywhere: in one
    /// view, or at prompts alone.
    pub fn only(self) -> Option<Only> {
        match self {
            Action::FilterJump | Action::FilterClose => Some(Only::Filter),
            Action::Fold => Some(Only::Index),
            Action::HistoryPrev
            | Action::HistoryNext
            | Action::DeleteLeft
            | Action::DeleteRight
            | Action::DeleteWordLeft
            | Action::DeleteHome
            | Action::DeleteEnd
            | Action::SearchNegate => Some(Only::Prompt),
            _ => None,
        }
    }

    /// What a prompt key running it does, and the prompts it does it
    /// at; `None` for an action a prompt key can't run.
    pub fn at_prompt(self) -> Option<(AtPrompt, &'static [Prompt])> {
        use Action::*;
        let effect = match self {
            Left | Right | Home | End | WordLeft | WordRight | HistoryPrev | HistoryNext
            | DeleteLeft | DeleteRight | DeleteWordLeft | DeleteHome | DeleteEnd => AtPrompt::Line,
            Up | Down | PageUp | PageDown | HalfPageUp | HalfPageDown => AtPrompt::Under,
            Cycle => AtPrompt::Cycle,
            Exit => AtPrompt::Exit,
            SearchNegate => return Some((AtPrompt::Negate, &[Prompt::Search, Prompt::Filter])),
            _ => return None,
        };
        Some((effect, &Prompt::ALL))
    }
}

/// What a prompt key does.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum AtPrompt {
    /// Edits the line, moves in it, or recalls another.
    Line,
    /// Scrolls the text, or moves the & pointer.
    Under,
    /// Steps a setting.
    Cycle,
    /// Toggles a negated search.
    Negate,
    /// Quits.
    Exit,
}

/// Where an action that does not work everywhere does.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Only {
    Filter,
    Index,
    Prompt,
}

/// The config name.
impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Action {
    type Err = ActionError;

    fn from_str(name: &str) -> Result<Action, ActionError> {
        NAMES
            .iter()
            .find(|&&(_, n)| n == name)
            .map(|&(a, _)| a)
            .ok_or_else(|| ActionError::Unknown(name.to_string()))
    }
}

/// A decoded key. `extend` is Shift on a movement: extend the
/// selection instead of clearing it. `cycle` is Cycle's setting.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Command {
    pub action: Action,
    pub extend: bool,
    pub cycle: Option<CycleArg>,
}

/// The setting cycle steps, and the values to step through, checked
/// and spelled as it has them; none for its own.
#[derive(Clone)]
pub struct CycleArg {
    pub verb: &'static Verb,
    pub values: Vec<String>,
}

impl Command {
    /// `action`, as its key runs it.
    pub fn of(action: Action) -> Command {
        Command {
            action,
            extend: false,
            cycle: None,
        }
    }

    /// Steps `verb` through its own values.
    pub fn cycle(verb: &'static Verb) -> Command {
        Command {
            cycle: Some(CycleArg {
                verb,
                values: Vec::new(),
            }),
            ..Command::of(Action::Cycle)
        }
    }
}

impl PartialEq for CycleArg {
    fn eq(&self, o: &CycleArg) -> bool {
        std::ptr::eq(self.verb, o.verb) && self.values == o.values
    }
}

impl Eq for CycleArg {}

impl fmt::Debug for CycleArg {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "CycleArg({:?}, {:?})", self.verb.name, self.values)
    }
}

impl Command {
    /// Every name `parse_binding` takes but the alias, sorted.
    pub fn names() -> Vec<String> {
        let mut names = vec![NONE.to_string()];
        for (a, n) in NAMES {
            names.push(n.to_string());
            if a.is_movement() {
                names.push(format!("select_{n}"));
            }
        }
        names.sort();
        names
    }

    /// What a key is bound to: a command, or `None` for none, which
    /// unbinds it.
    pub fn parse_binding(text: &str) -> Result<Option<Command>, ActionError> {
        match text.split_whitespace().collect::<Vec<_>>()[..] {
            [NONE] => Ok(None),
            _ => text.parse().map(Some),
        }
    }
}

/// The config name of what a key is bound to; `parse_binding` reads it
/// back.
pub fn binding_name(cmd: &Option<Command>) -> String {
    cmd.as_ref()
        .map_or_else(|| NONE.to_string(), Command::to_string)
}

/// The config name: select_ before a movement that extends, cycle and
/// its setting.
impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.extend {
            write!(f, "select_")?;
        }
        write!(f, "{}", self.action)?;
        if let Some(c) = &self.cycle {
            write!(f, " {}", c.verb.name)?;
            for v in &c.values {
                write!(f, " {v}")?;
            }
        }
        Ok(())
    }
}

/// An action, or cycle and its setting, with the values to step
/// through when the setting has no fixed ones or these are wanted
/// instead; each is checked, and spelled, as the setting has it.
/// go_to_line is command's old name.
impl FromStr for Command {
    type Err = ActionError;

    fn from_str(text: &str) -> Result<Command, ActionError> {
        let f: Vec<&str> = text.split_whitespace().collect();
        if f.first() == Some(&"cycle") {
            let cycle = |verb, values| Command {
                action: Action::Cycle,
                extend: false,
                cycle: Some(CycleArg { verb, values }),
            };
            let Some(&name) = f.get(1) else {
                return Err(ActionError::Cycle);
            };
            let verb = setting::verb(name).ok_or(ActionError::Cycle)?;
            let given = &f[2..];
            if given.is_empty() {
                return match verb.cycle {
                    setting::Cycle::No if verb.takes_list() => {
                        Err(ActionError::CycleValues(name.to_string()))
                    }
                    _ if !verb.cycles() => Err(ActionError::Cycle),
                    _ => Ok(cycle(verb, Vec::new())),
                };
            }
            if !verb.takes_list() {
                return Err(ActionError::CycleNoValues(name.to_string()));
            }
            // One value is a set, not a cycle.
            if given.len() < 2 {
                return Err(ActionError::CycleValues(name.to_string()));
            }
            let mut values: Vec<String> = Vec::new();
            for &val in given {
                let val = verb.check(val).map_err(ActionError::Setting)?;
                // A repeat is a step that goes nowhere, or one never
                // reached.
                if values.contains(&val) {
                    return Err(ActionError::CycleRepeat(name.to_string(), val));
                }
                values.push(val);
            }
            return Ok(cycle(verb, values));
        }
        let mut name = f.join(" ");
        if name == "go_to_line" {
            name = "command".to_string();
        }
        if let Ok(action) = name.parse::<Action>() {
            return Ok(Command::of(action));
        }
        match name.strip_prefix("select_").map(str::parse::<Action>) {
            Some(Ok(action)) if action.is_movement() => Ok(Command {
                action,
                extend: true,
                cycle: None,
            }),
            _ => Err(ActionError::Unknown(name)),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ActionError {
    Unknown(String),
    /// cycle without one of the settings.
    Cycle,
    /// cycle with fewer than two values for a setting that has no
    /// fixed ones, or with one value for any.
    CycleValues(String),
    /// cycle with values for a setting that takes none: open_cmd.
    CycleNoValues(String),
    /// cycle with a value given twice, as the setting spells it.
    CycleRepeat(String, String),
    /// A value the setting refuses: its own error.
    Setting(String),
}

impl fmt::Display for ActionError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ActionError::Unknown(name) => write!(f, "unknown action {name:?}"),
            ActionError::Cycle => {
                let names: Vec<&str> = setting::names().collect();
                write!(f, "cycle takes {}", setting::or_list(&names))
            }
            ActionError::CycleValues(name) => {
                write!(f, "cycle {name} takes two or more values")
            }
            ActionError::CycleNoValues(name) => write!(f, "cycle {name} takes no values"),
            ActionError::CycleRepeat(name, val) => write!(f, "cycle {name} repeats {val}"),
            ActionError::Setting(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for ActionError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::setting;

    fn cmd(action: Action) -> Command {
        Command::of(action)
    }

    #[test]
    fn names_in_declaration_order() {
        for (i, a) in Action::ALL.into_iter().enumerate() {
            assert_eq!(a as usize, i, "{a:?}");
        }
    }

    #[test]
    fn action_names() {
        for a in Action::ALL {
            if a == Action::Cycle {
                continue; // takes a setting; cycle()
            }
            let name = a.to_string();
            assert_eq!(name.parse::<Command>(), Ok(cmd(a)), "{name}");
            assert_eq!(name.parse::<Action>(), Ok(a), "{name}");
            if !a.is_movement() {
                continue;
            }
            let sel = format!("select_{name}");
            let want = Command {
                extend: true,
                ..cmd(a)
            };
            assert_eq!(sel.parse::<Command>(), Ok(want.clone()), "{sel}");
            assert_eq!(want.to_string(), sel);
        }
        for name in [
            "select_all_x",
            "select_copy",
            "select_none",
            "Up",
            "page-down",
            "",
            "toggle_wrap",
            "left now",
            "none",
        ] {
            assert!(name.parse::<Command>().is_err(), "{name:?} parsed");
        }
        assert_eq!(cmd(Action::CopyAndQuit).to_string(), "copy_and_quit");
        assert_eq!(cmd(Action::ToggleSelection).to_string(), "toggle_selection");
        assert_eq!(cmd(Action::SelectAll).to_string(), "select_all");
    }

    /// Every name parses back to itself, the select_ forms and none
    /// included; cycle, which needs a setting, is listed and parses
    /// with each.
    #[test]
    fn command_names() {
        let names = Command::names();
        let has = |n: &str| names.iter().any(|x| x == n);
        assert!(has("none") && has("select_page_down") && has("cycle") && !has("select_copy"));
        assert!(names.is_sorted(), "{names:?}");
        for n in &names {
            if n == "cycle" {
                continue;
            }
            let c = Command::parse_binding(n).unwrap_or_else(|e| panic!("{n}: {e}"));
            assert_eq!(&binding_name(&c), n);
        }
    }

    /// cycle takes one of the settings, in any spacing, and prints back
    /// as cycle and the setting; alone or with anything else it is an
    /// error naming the settings. With values it takes any setting the
    /// prompt does, each value checked and spelled as the setting has
    /// it, two at least and none twice; a setting without fixed values
    /// needs them.
    #[test]
    fn cycle() {
        let c: Command = "cycle  tab_width  04 8".parse().unwrap();
        let arg = c.cycle.as_ref().unwrap();
        assert_eq!(arg.verb.name, "tab_width");
        assert_eq!(arg.values, ["4", "8"]);
        assert_eq!(c.to_string(), "cycle tab_width 4 8");
        let c: Command = "cycle view_style plain color".parse().unwrap();
        assert_eq!(c.to_string(), "cycle view_style plain color");
        for (text, want) in [
            (
                "cycle tab_width",
                "cycle tab_width takes two or more values",
            ),
            (
                "cycle tab_width 4",
                "cycle tab_width takes two or more values",
            ),
            (
                "cycle edge_markers yes",
                "cycle edge_markers takes two or more values",
            ),
            ("cycle open_cmd a b", "cycle open_cmd takes no values"),
            ("cycle open_cmd a", "cycle open_cmd takes no values"),
            (
                "cycle wrap_style plain color",
                "wrap_style takes char or word",
            ),
            (
                "cycle tab_width 4 x",
                "tab_width takes a number from 1 to 65535",
            ),
            (
                "cycle one_page_rows_below 1 2",
                "cycle one_page_rows_below takes no values",
            ),
            ("cycle utf8 yes no", "cycle utf8 takes no values"),
            ("cycle tab_width 4 04", "cycle tab_width repeats 4"),
            (
                "cycle wrap_style word char word",
                "cycle wrap_style repeats word",
            ),
        ] {
            assert_eq!(
                text.parse::<Command>().unwrap_err().to_string(),
                want,
                "{text}"
            );
        }
        for name in setting::names() {
            let c: Command = format!("cycle  {name}").parse().unwrap();
            assert_eq!(c, Command::cycle(setting::verb(name).unwrap()));
            assert_eq!(c.to_string(), format!("cycle {name}"));
        }
        for text in ["cycle", "cycle foo", "cycle foo 1 2"] {
            let err = text.parse::<Command>().unwrap_err();
            assert_eq!(
                err.to_string(),
                format!(
                    "cycle takes {}",
                    setting::or_list(&setting::names().collect::<Vec<_>>())
                ),
                "{text}"
            );
        }
        let err = "left wrap".parse::<Command>().unwrap_err();
        assert_eq!(err.to_string(), r#"unknown action "left wrap""#);
    }

    /// go_to_line, the command prompt's old name, still parses; command
    /// is the name it prints.
    #[test]
    fn go_to_line_alias() {
        for name in ["command", "go_to_line"] {
            let c: Command = name.parse().unwrap();
            assert_eq!(c, cmd(Action::CommandPrompt), "{name}");
            assert_eq!(c.to_string(), "command");
        }
        assert!(!Command::names().iter().any(|n| n == "go_to_line"));
    }

    #[test]
    fn parse_binding() {
        assert_eq!(Command::parse_binding(" none "), Ok(None));
        assert_eq!(Command::parse_binding("quit"), Ok(Some(cmd(Action::Quit))));
        assert_eq!(
            Command::parse_binding("cycle wrap").map(|c| binding_name(&c)),
            Ok("cycle wrap".to_string())
        );
        assert!(Command::parse_binding("none quit").is_err());
        assert!(Command::parse_binding("select_none").is_err());
    }
}
