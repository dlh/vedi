//! What the menu offers: the home screen's buttons and the list's rows,
//! each with its label and what it runs.

use super::Ctx;
use crate::input::action::{Action, Command};
use crate::input::setting::{self, Button, Verb};

/// The widest the home screen's two columns are together, from the
/// left edge: wider, the buttons would be far apart.
pub(super) const HOME_COLS: usize = 40;

/// What a home button does.
#[derive(Copy, Clone)]
pub(super) enum Pick {
    Act(Action),
    /// Steps a setting.
    Set(&'static Verb),
    More,
}

/// The home screen's cells, row by row, two to a row: `buttons`, then
/// More… at the right of the last row, which leaves the cell before it
/// empty after an even number. None without buttons: the menu is its
/// list.
pub(super) fn home(buttons: &[Button]) -> Vec<Option<Pick>> {
    if buttons.is_empty() {
        return Vec::new();
    }
    let mut cells: Vec<Option<Pick>> = buttons
        .iter()
        .map(|&b| match b {
            Button::Act(a) => Some(Pick::Act(a)),
            Button::Set(name) => setting::verb(name).map(Pick::Set),
        })
        .collect();
    if cells.len().is_multiple_of(2) {
        cells.push(None);
    }
    cells.push(Some(Pick::More));
    cells
}

/// An action's label: its row's, or its name in words where the list
/// leaves it out.
fn action_label(a: Action) -> String {
    // The list's label is too long for a button.
    if a == Action::Index {
        return "Index".to_string();
    }
    let listed = ROWS.iter().find_map(|r| match r {
        Row::Act(b, label) if *b == a => Some(label.to_string()),
        _ => None,
    });
    listed.unwrap_or_else(|| match a {
        // End is last's label.
        Action::End => "Line end".to_string(),
        _ => {
            let name = a.to_string().replace('_', " ");
            let mut c = name.chars();
            let first = c.next().map(|f| f.to_ascii_uppercase());
            first.into_iter().chain(c).collect()
        }
    })
}

/// A setting's label, as its row has it.
fn verb_label(v: &Verb) -> &'static str {
    let listed = ROWS.iter().find_map(|r| match r {
        Row::Set(name, label) if *name == v.name => Some(*label),
        _ => None,
    });
    listed.unwrap_or(v.name)
}

impl Pick {
    /// The label less a setting's value.
    fn name(self) -> String {
        match self {
            Pick::More => "More…".to_string(),
            Pick::Act(a) => action_label(a),
            Pick::Set(v) => verb_label(v).to_string(),
        }
    }

    /// The button's label in `room` characters, a setting's with its
    /// value. Too long, the name is cut with an …, short of the value
    /// and of a ✓'s cells, on or off: the value is what a press
    /// changes. A value too long for that is cut in its middle. open_cmd's has a ✓ while a command reads or colors the cursor's
    /// input: the command is too long for a button.
    pub(super) fn label(self, cx: &Ctx, room: usize) -> String {
        let chars = |s: &str| s.chars().count();
        let name = self.name();
        let (value, reserve) = match self {
            Pick::More | Pick::Act(_) => (String::new(), 0),
            Pick::Set(v) => {
                let said = said(cx, v);
                match (v.yes_no() || v.field.is_none(), said.as_str()) {
                    (true, "no" | "''") => (String::new(), 2),
                    (true, _) => (" ✓".to_string(), 2),
                    (false, said) => (format!(": {said}"), chars(said) + 2),
                }
            }
        };
        let cut = |s: &str, to: usize| -> String {
            let kept: String = s.chars().take(to.saturating_sub(1)).collect();
            format!("{kept}…")
        };
        let said = value.strip_prefix(": ").unwrap_or("");
        if chars(&name) + reserve <= room {
            format!("{name}{value}")
        } else if room >= reserve + 4 {
            format!("{}{value}", cut(&name, room - reserve))
        } else if room >= chars(&name) + 5 {
            // A value too long to keep whole keeps its ends: themes
            // differ in their last word.
            let keep = room - chars(&name) - 3;
            let tail = said.chars().skip(chars(said) - (keep - keep / 2));
            let head: String = said.chars().take(keep / 2).collect();
            format!("{name}: {head}…{}", tail.collect::<String>())
        } else {
            cut(&format!("{name}{value}"), room)
        }
    }

    /// The most characters its label has, whatever a setting's value.
    pub(super) fn widest(self) -> usize {
        let chars = |s: &str| s.chars().count();
        match self {
            Pick::More | Pick::Act(_) => chars(&self.name()),
            Pick::Set(v) => {
                let value = match v.yes_no() || v.field.is_none() {
                    true => 0,
                    false => v.values().iter().map(|v| chars(v)).max().unwrap_or(0),
                };
                chars(&self.name()) + 2 + value
            }
        }
    }
}

/// The list's rows under their headings, in the help screen's order
/// within its sections, each setting beside the actions it bears on.
/// Searching comes first, as what a reader reaches for most, and help's
/// first section last. Each is labeled in words; an … marks a row that
/// opens a prompt for more.
const ROWS: &[Row] = {
    use Action::*;
    use Row::{Act, Head, Set};
    &[
        Head("Searching"),
        Act(Search, "Search"),
        Act(SearchBack, "Search backward"),
        Act(SearchNext, "Next match"),
        Act(SearchPrev, "Previous match"),
        Act(Filter, "Filter"),
        Set("search_case", "Search case"),
        Set("search_regex", "Regex search"),
        Head("Moving"),
        Set("scroll_past_end", "Scroll past the end"),
        Act(First, "Start"),
        Act(Last, "End"),
        Act(Follow, "Follow"),
        Set("hint_order", "Hint order"),
        Act(Hint, "Hint"),
        Act(PrevFile, "Previous file"),
        Act(NextFile, "Next file"),
        Act(PrevSection, "Previous file or title"),
        Act(NextSection, "Next file or title"),
        Act(Index, "Index of files and titles"),
        Act(GotoMark, "Goto…"),
        Act(Mark, "Mark…"),
        Act(PrevMark, "Previous mark"),
        Act(NextMark, "Next mark"),
        Act(MarkClear, "Clear marks"),
        Act(CommandPrompt, "Command…"),
        Head("Selecting and copying"),
        Act(SelectAll, "Select all"),
        Act(ClearSelection, "Clear selection"),
        Act(Copy, "Copy"),
        Set("copy_on_select", "Copy on select"),
        Set("extend_selection", "Extend"),
        Head("View and files"),
        Act(Help, "Help"),
        Act(Explain, "Explain key"),
        Act(Quit, "Quit"),
        Act(Exit, "Exit"),
        Set("keep_view_on_quit", "Keep view on quit"),
        Act(PrintAndQuit, "Print and quit"),
        Set("color_on_quit", "Color on quit"),
        Set("wrap", "Wrap"),
        Set("wrap_style", "Wrap style"),
        Set("edge_markers", "Edge markers"),
        Set("join_files", "Join files"),
        Set("file_separators", "File separators"),
        Set("end_markers", "End markers"),
        Set("scrollbar", "Scrollbar"),
        Set("line_numbers", "Line numbers"),
        Set("line_numbers_side", "Line numbers side"),
        Act(Pin, "Pin"),
        Set("auto_reload", "Auto reload"),
        Set("status_line", "Status line"),
        Set("view_style", "View style"),
        Set("default_colors", "Default colors"),
        Set("theme", "Theme"),
        Set("keys", "Keys"),
        Act(Reload, "Reload"),
        Act(Edit, "Edit"),
        Set("open_cmd", "Open command"),
        Act(Suspend, "Suspend"),
        Act(About, "About"),
        Act(Configs, "Configs"),
        Act(Warnings, "Warnings"),
        Act(Docs, "Docs"),
        Act(Tutorial, "Tutorial"),
        Act(OpenLink, "Open link"),
        Act(CopyLink, "Copy link"),
        Act(HintLinks, "Hint links"),
        Set("page_quits_at_end", "Page quits at end"),
        Set("search_as_typed", "Search as typed"),
        Set("bell", "Bell"),
        Set("program_status", "Program status"),
        Set("index_tree", "Index directories"),
        Set("index_titles", "Index titles"),
        Set("index_results", "Index results"),
    ]
};

/// A row as `ROWS` names it, with its label.
#[derive(Copy, Clone)]
enum Row {
    Head(&'static str),
    Act(Action, &'static str),
    /// A setting cycle steps.
    Set(&'static str, &'static str),
}

/// A row: a heading, or what it runs under its label.
#[derive(Copy, Clone)]
pub(super) enum Item {
    Head(&'static str),
    Act(Action, &'static str),
    Cycle(&'static Verb, &'static str),
}

pub(super) fn items() -> impl Iterator<Item = Item> {
    ROWS.iter().filter_map(|&r| match r {
        Row::Head(name) => Some(Item::Head(name)),
        Row::Act(a, label) => Some(Item::Act(a, label)),
        Row::Set(name, label) => setting::verb(name).map(|v| Item::Cycle(v, label)),
    })
}

/// A setting's value as its row says it.
fn said(cx: &Ctx, v: &Verb) -> String {
    match &v.field {
        Some(_) => v.value(cx.settings),
        // open_cmd, which is the cursor's input's.
        None => {
            let said = &cx.open_cmd;
            said.strip_prefix("open_cmd ").unwrap_or(said).to_string()
        }
    }
}

/// A setting's label with its value: a ✓ after one that is on,
/// nothing after one that is off, and any other value after a
/// colon.
pub(super) fn setting_label(cx: &Ctx, v: &Verb, label: &str) -> String {
    match (v.yes_no(), said(cx, v).as_str()) {
        (true, "yes") => format!("{label} ✓"),
        (true, _) => label.to_string(),
        (false, value) => format!("{label}: {value}"),
    }
}

impl Item {
    pub(super) fn runs(self) -> bool {
        !matches!(self, Item::Head(_))
    }

    /// What the row runs; `None` for a heading.
    pub(super) fn command(self) -> Option<Command> {
        match self {
            Item::Head(_) => None,
            Item::Act(action, _) => Some(Command::of(action)),
            Item::Cycle(verb, _) => Some(Command::cycle(verb)),
        }
    }

    /// The row's text: a heading, an action's label, or a setting's
    /// with its value.
    pub(super) fn label(self, cx: &Ctx) -> String {
        match self {
            Item::Head(name) => name.to_string(),
            Item::Act(_, label) => label.to_string(),
            Item::Cycle(v, label) => setting_label(cx, v, label),
        }
    }

    /// What typing finds the row by: its text, and its action's name
    /// or its setting's line in force.
    pub(super) fn words(self, cx: &Ctx) -> String {
        let label = self.label(cx);
        match self {
            Item::Head(_) => label,
            Item::Act(a, _) => format!("{label} {a}"),
            Item::Cycle(v, _) => format!("{label} {} {}", v.name, v.value(cx.settings)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Actions the list leaves out.
    const LEFT_OUT: &[Action] = &[
        // The wheel or a drag does these.
        Action::ScrollToCursor,
        Action::ToggleSelection,
        Action::ToggleBlockSelection,
        // A setting's row cycles it.
        Action::Cycle,
        // The menu is open.
        Action::Menu,
        // y and q in one key.
        Action::CopyAndQuit,
    ];

    /// A new action fails here until the list has it or LEFT_OUT says
    /// why not. The cursor's motions, but to the text's ends, and what
    /// works in one view or at prompts alone are never listed.
    #[test]
    fn menu_lists_actions() {
        for a in Action::ALL {
            let ends = matches!(a, Action::First | Action::Last);
            let never = a.only().is_some() || a as u8 <= Action::ScreenBottom as u8 && !ends;
            let listed = ROWS.iter().any(|r| matches!(r, Row::Act(b, _) if *b == a));
            assert_ne!(listed, never || LEFT_OUT.contains(&a), "{a}");
        }
    }

    /// Each setting cycle steps has one row, and each row is one.
    #[test]
    fn menu_lists_settings() {
        let mut listed: Vec<&str> = ROWS
            .iter()
            .filter_map(|r| match r {
                Row::Set(name, _) => Some(*name),
                Row::Act(..) | Row::Head(_) => None,
            })
            .collect();
        let mut cycled: Vec<&str> = setting::names().collect();
        listed.sort_unstable();
        cycled.sort_unstable();
        assert_eq!(listed, cycled);
    }

    /// No two buttons are labeled alike.
    #[test]
    fn button_labels_differ() {
        let mut labels: Vec<String> = setting::button_names()
            .iter()
            .map(|n| match setting::buttons(n).unwrap()[0] {
                Button::Act(a) => action_label(a),
                Button::Set(name) => verb_label(setting::verb(name).unwrap()).to_string(),
            })
            .collect();
        let all = labels.len();
        labels.sort();
        labels.dedup();
        assert_eq!(labels.len(), all);
    }

    /// A button the list has is labeled as its row; any other, by its
    /// name. More… is the last row's right cell, after an empty one
    /// where the buttons fill their rows.
    #[test]
    fn home_cells() {
        for (a, want) in [
            (Action::Last, "End"),
            (Action::End, "Line end"),
            (Action::PageDown, "Page down"),
            (Action::Hint, "Hint"),
        ] {
            assert_eq!(action_label(a), want);
        }
        let copy = Button::Act(Action::Copy);
        let odd = home(&[copy]);
        assert!(matches!(odd[..], [Some(_), Some(Pick::More)]));
        let even = home(&[copy, copy]);
        assert!(matches!(
            even[..],
            [Some(_), Some(_), None, Some(Pick::More)]
        ));
        assert!(home(&[]).is_empty());
    }
}
