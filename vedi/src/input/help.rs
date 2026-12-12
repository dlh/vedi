use crate::input::action::{Action, Command, CycleArg};
use crate::input::key::Mods;
use crate::input::keymap::Keymap;

/// One line of the help screen: the keys bound to its actions, in map
/// order, and what they do. Fixed rows, for the mouse and the prompt,
/// name their keys themselves.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row {
    pub keys: Vec<String>,
    pub doc: String,
}

/// A heading and the rows under it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Section {
    pub name: String,
    pub rows: Vec<Row>,
}

/// A [`Command`] the table can hold in a const.
#[derive(Copy, Clone)]
enum HelpCmd {
    Act(Action),
    Sel(Action),
    /// Cycle's setting, with its own values.
    Cyc(&'static str),
    /// Cycle's setting, with these.
    CycIn(&'static str, &'static [&'static str]),
}

impl PartialEq<Command> for HelpCmd {
    fn eq(&self, c: &Command) -> bool {
        let cycles = |name: &str, values: &[&str]| {
            c.cycle
                .as_ref()
                .is_some_and(|a| a.verb.name == name && a.values == values)
        };
        match *self {
            HelpCmd::Act(a) => c.action == a && !c.extend && c.cycle.is_none(),
            HelpCmd::Sel(a) => c.action == a && c.extend && c.cycle.is_none(),
            HelpCmd::Cyc(s) => cycles(s, &[]),
            HelpCmd::CycIn(s, values) => cycles(s, values),
        }
    }
}

enum Keys {
    Bound(&'static [HelpCmd]),
    /// Keys named outright, for what no action binds.
    Fixed(&'static [&'static str]),
}

struct HelpRow {
    keys: Keys,
    doc: &'static str,
}

struct HelpSection {
    name: &'static str,
    rows: &'static [HelpRow],
}

const fn bound(cmds: &'static [HelpCmd], doc: &'static str) -> HelpRow {
    HelpRow {
        keys: Keys::Bound(cmds),
        doc,
    }
}

const fn fixed(keys: &'static [&'static str], doc: &'static str) -> HelpRow {
    HelpRow {
        keys: Keys::Fixed(keys),
        doc,
    }
}

/// The help screen in order: the first, unnamed, is shown at the top
/// as less shows h and q. The table in docs/keys.md is the same rows
/// with the macOS keys.
const SECTIONS: &[HelpSection] = {
    use Action::*;
    use HelpCmd::*;
    &[
        HelpSection {
            name: "",
            rows: &[
                bound(&[Act(Help)], "Show the key bindings"),
                bound(&[Act(Quit)], "Quit"),
                bound(&[Cyc("wrap")], "Toggle wrap / nowrap"),
                bound(
                    &[CycIn("wrap_width", &["0", "80"])],
                    "Wrap at 80 cells / the screen's edge",
                ),
                bound(&[Cyc("wrap_style")], "Cycle the wrap style: char, word"),
                bound(&[Cyc("edge_markers")], "Toggle the edge markers"),
                bound(
                    &[Cyc("file_separators")],
                    "Toggle the rows naming the inputs",
                ),
                bound(&[Cyc("end_markers")], "Toggle the end markers"),
                bound(&[Cyc("scrollbar")], "Toggle the scrollbar"),
                bound(&[Cyc("line_numbers")], "Toggle the line numbers"),
                bound(
                    &[Cyc("line_numbers_side")],
                    "Line numbers at the left / right edge",
                ),
                bound(&[Act(Pin)], "Pin the line or selection / unpin"),
                bound(&[Cyc("auto_reload")], "Toggle reloading a changed file"),
                bound(&[Cyc("status_line")], "Toggle the status line"),
                bound(
                    &[Cyc("view_style")],
                    "Cycle the view style: color, plain, raw",
                ),
                bound(
                    &[Cyc("default_colors")],
                    "Cycle the default colors: mixed, palette",
                ),
                bound(&[Act(Reload)], "Reload the file"),
                bound(&[Act(Edit)], "Edit the file at the cursor's line"),
                bound(&[Cyc("open_cmd")], "Read through the next open_cmd"),
                bound(&[Act(Suspend)], "Suspend to the shell"),
                bound(&[Act(About)], "Show the version and license"),
            ],
        },
        HelpSection {
            name: "Moving",
            rows: &[
                bound(
                    &[
                        Act(Up),
                        Act(Down),
                        Act(Left),
                        Act(Right),
                        Act(Home),
                        Act(End),
                    ],
                    "Move the cursor",
                ),
                bound(&[Act(PageDown)], "Down a page"),
                bound(&[Act(PageUp)], "Up a page"),
                bound(&[Act(HalfPageDown)], "Down half a page"),
                bound(&[Act(HalfPageUp)], "Up half a page"),
                bound(&[Cyc("scroll_past_end")], "Toggle scrolling past the end"),
                bound(&[Act(WordLeft), Act(WordRight)], "Move by word"),
                bound(&[Act(ParagraphUp), Act(ParagraphDown)], "Move by paragraph"),
                bound(&[Act(First), Act(Last)], "Start, end of the text"),
                bound(&[Act(Follow)], "End of the text, following new lines"),
                bound(
                    &[Act(ScreenTop), Act(ScreenMiddle), Act(ScreenBottom)],
                    "Top, middle, bottom of the shown text",
                ),
                bound(&[Act(ScrollToCursor)], "Scroll back to the cursor"),
                bound(&[Act(Hint)], "Jump to a match or line by hint"),
                bound(
                    &[Cyc("hint_order")],
                    "Cycle the hint order: top_down, bottom_up",
                ),
                bound(
                    &[Act(PrevFile), Act(NextFile)],
                    "Previous, next input or title",
                ),
                bound(&[Act(Mark)], "Mark as a letter; Enter, a free one"),
                bound(
                    &[Act(GotoMark)],
                    "To a mark; ' to before the last jump; [, ] the previous, next",
                ),
                bound(&[Act(PrevMark), Act(NextMark)], "Previous, next mark"),
                bound(&[Act(MarkClear)], "Clear all marks"),
                bound(&[Act(CommandPrompt)], "Command prompt; N goes to line N"),
            ],
        },
        HelpSection {
            name: "Selecting",
            rows: &[
                bound(
                    &[
                        Sel(Up),
                        Sel(Down),
                        Sel(Left),
                        Sel(Right),
                        Sel(Home),
                        Sel(End),
                        Sel(First),
                        Sel(Last),
                        Sel(PrevFile),
                        Sel(NextFile),
                        Sel(GotoMark),
                        Sel(PrevMark),
                        Sel(NextMark),
                    ],
                    "Extend the selection",
                ),
                bound(&[Sel(PageDown), Sel(PageUp)], "Extend by a page"),
                bound(
                    &[Sel(HalfPageDown), Sel(HalfPageUp)],
                    "Extend by half a page",
                ),
                bound(
                    &[Sel(ScreenTop), Sel(ScreenMiddle), Sel(ScreenBottom)],
                    "Extend to the top, middle, bottom row",
                ),
                bound(&[Sel(WordLeft), Sel(WordRight)], "Extend by word"),
                bound(
                    &[Sel(ParagraphUp), Sel(ParagraphDown)],
                    "Extend by paragraph",
                ),
                bound(
                    &[Act(ToggleSelection)],
                    "Start a selection that motions extend; again, end it",
                ),
                bound(&[Act(SelectAll)], "Select all"),
                bound(
                    &[Act(ClearSelection)],
                    "Clear the selection, then the search highlight",
                ),
            ],
        },
        HelpSection {
            name: "Mouse",
            rows: &[
                fixed(
                    &["Click, drag"],
                    "Move the cursor, select; with Shift, extend; held at an edge, scroll",
                ),
                fixed(&["Double-, triple-click"], "Select the word, the line"),
                fixed(&["Wheel"], "Scroll; with Shift, sideways"),
            ],
        },
        HelpSection {
            name: "Copying",
            rows: &[
                bound(&[Act(Copy)], "Copy the selection as plain text"),
                bound(
                    &[Act(CopyAndQuit)],
                    "Copy the selection and quit; with none, down a line",
                ),
                bound(
                    &[Cyc("copy_on_select")],
                    "Toggle copying what the mouse selects",
                ),
            ],
        },
        HelpSection {
            name: "Searching",
            rows: &[
                bound(
                    &[Act(Search)],
                    "Search as typed; ignores case if lowercase; empty repeats",
                ),
                bound(&[Act(SearchBack)], "Search backward"),
                bound(
                    &[Act(SearchNext), Act(SearchPrev)],
                    "Next and previous match; ? swaps them",
                ),
                bound(
                    &[Act(Filter)],
                    "Filter: list the lines that match; Enter goes to one",
                ),
            ],
        },
        HelpSection {
            name: "Prompts",
            rows: &[
                fixed(&["Up", "Down"], "Recall earlier lines at this prompt"),
                fixed(&["Ctrl+n", "Ctrl+p"], "Move the & pointer a line"),
                fixed(
                    &["PgDn", "PgUp", "Ctrl+f", "Ctrl+b"],
                    "Page the text, or the & pointer",
                ),
                fixed(
                    &["Left", "Right", "Home", "End", "Cmd+Left", "Cmd+Right"],
                    "Move in the line",
                ),
                fixed(
                    &[
                        "Ctrl+Left",
                        "Ctrl+Right",
                        "Alt+Left",
                        "Alt+Right",
                        "Alt+b",
                        "Alt+f",
                    ],
                    "Move by word",
                ),
                fixed(
                    &["Alt+Backspace", "Ctrl+Backspace", "Ctrl+w"],
                    "Delete the word before the cursor",
                ),
                fixed(
                    &["Cmd+Backspace", "Ctrl+u"],
                    "Delete to the start of the line",
                ),
                fixed(&["Tab"], "Complete; again, the next match"),
                fixed(&["Esc", "Ctrl+g", "Ctrl+c"], "Cancel"),
            ],
        },
    ]
};

impl Keymap {
    /// The help screen for the map: a row none of whose actions has a
    /// key is left out, and a section with no rows left. A fixed Cmd+
    /// key is listed where the map binds any. A key that cycles a
    /// setting through its own values gets a row naming them, at the
    /// end of the first section, one row per list.
    pub fn help(&self) -> Vec<Section> {
        let cmd = self
            .bindings()
            .iter()
            .any(|b| b.key.mods.contains(Mods::CMD));
        let mut secs = Vec::new();
        for s in SECTIONS {
            let mut rows = Vec::new();
            for row in s.rows {
                let keys: Vec<String> = match row.keys {
                    Keys::Fixed(keys) => keys
                        .iter()
                        .filter(|k| cmd || !k.starts_with("Cmd+"))
                        .map(|k| k.to_string())
                        .collect(),
                    Keys::Bound(cmds) => self
                        .bindings()
                        .iter()
                        .filter(|b| b.cmd.as_ref().is_some_and(|c| cmds.iter().any(|h| h == c)))
                        .map(|b| b.key.to_string())
                        .collect(),
                };
                if matches!(row.keys, Keys::Fixed(_)) || !keys.is_empty() {
                    rows.push(Row {
                        keys,
                        doc: row.doc.to_string(),
                    });
                }
            }
            if s.name.is_empty() {
                rows.extend(self.cycle_rows());
            }
            if !rows.is_empty() {
                secs.push(Section {
                    name: s.name.to_string(),
                    rows,
                });
            }
        }
        secs
    }

    /// A row for each list of values a key cycles a setting through,
    /// in map order, with every key bound to that list; a list the
    /// table has a row for, the default W's, is on that row.
    fn cycle_rows(&self) -> Vec<Row> {
        let mut rows: Vec<(&CycleArg, Row)> = Vec::new();
        for b in self.bindings() {
            let Some(c) = &b.cmd else { continue };
            let Some(arg) = c.cycle.as_ref().filter(|a| !a.values.is_empty()) else {
                continue;
            };
            let tabled = SECTIONS.iter().flat_map(|s| s.rows).any(|r| match r.keys {
                Keys::Bound(cmds) => cmds.iter().any(|h| h == c),
                Keys::Fixed(_) => false,
            });
            if tabled {
                continue;
            }
            let key = b.key.to_string();
            match rows.iter_mut().find(|(a, _)| *a == arg) {
                Some((_, row)) => row.keys.push(key),
                None => rows.push((
                    arg,
                    Row {
                        keys: vec![key],
                        doc: format!("Cycle {}: {}", arg.verb.name, arg.values.join(", ")),
                    },
                )),
            }
        }
        rows.into_iter().map(|(_, row)| row).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::action::Action;
    use crate::input::key::Key;
    use crate::input::keymap::Binding;
    use crate::input::setting;

    /// Every action a user can map has a row, or its binding would
    /// vanish from the help screen.
    #[test]
    fn help_covers_actions() {
        let covered: Vec<HelpCmd> = SECTIONS
            .iter()
            .flat_map(|s| s.rows)
            .flat_map(|r| match r.keys {
                Keys::Bound(cmds) => cmds,
                Keys::Fixed(_) => &[],
            })
            .copied()
            .collect();
        let has = |c: Command| covered.iter().any(|h| *h == c);
        for name in setting::names() {
            let c: Command = format!("cycle {name}").parse().unwrap();
            assert!(has(c), "cycle {name} has no help row");
        }
        for a in Action::ALL {
            if a == Action::Cycle {
                continue;
            }
            let c = Command {
                action: a,
                extend: false,
                cycle: None,
            };
            assert!(has(c.clone()), "{a} has no help row");
            if a.is_movement() {
                assert!(
                    has(Command { extend: true, ..c }),
                    "select_{a} has no help row"
                );
            }
        }
    }

    /// Each group of defaults.conf is headed by its commands' help row:
    /// a bound group by the row's doc, an unbound one by the doc, maybe
    /// added to, then the commands.
    #[test]
    fn help_heads_defaults() {
        let doc = |c: &Command| {
            SECTIONS
                .iter()
                .flat_map(|s| s.rows)
                .find(|r| match r.keys {
                    Keys::Bound(cmds) => cmds.iter().any(|h| h == c),
                    Keys::Fixed(_) => false,
                })
                .map(|r| r.doc)
        };
        let groups = crate::input::keymap::DEFAULTS.split("\n\n").skip(1);
        for group in groups {
            let heading: Vec<&str> = group.lines().filter_map(|l| l.strip_prefix("# ")).collect();
            let heading = heading.join(" ");
            let maps: Vec<&str> = group
                .lines()
                .filter_map(|l| l.strip_prefix("map "))
                .map(|l| l.split_once(' ').unwrap().1)
                .collect();
            let bound = !maps.is_empty();
            let (title, cmds) = if bound {
                (heading.as_str(), maps)
            } else {
                let rest = heading
                    .strip_suffix("; unbound by default")
                    .unwrap_or_else(|| panic!("{heading:?}: no map line, nor unbound by default"));
                let (title, cmds) = rest.rsplit_once(": ").unwrap();
                let cmds: Vec<&str> = cmds
                    .split(", ")
                    .filter(|c| c.parse::<Command>().is_ok())
                    .collect();
                (title, cmds)
            };
            assert!(!cmds.is_empty(), "{heading:?}: no command");
            for c in cmds {
                let want = doc(&c.parse().unwrap()).unwrap_or_else(|| panic!("{c}: no help row"));
                if bound {
                    assert_eq!(title, want, "{c}");
                } else {
                    assert!(title.starts_with(want), "{c}: {title:?}, help {want:?}");
                }
            }
        }
    }

    /// Keys come in map order; a row with no key bound is left out, and
    /// a section with no rows; fixed rows stay, less their Cmd+ keys
    /// where no binding has Cmd.
    #[test]
    fn help_lists_bound_keys() {
        let bind = |k: &str, c: &str| Binding {
            key: k.parse::<Key>().unwrap(),
            cmd: Some(c.parse().unwrap()),
        };
        let m = Keymap::new(vec![
            bind("q", "quit"),
            bind("Right", "right"),
            bind("Up", "up"),
            bind("w", "cycle wrap"),
        ]);
        let secs = m.help();
        let names: Vec<&str> = secs.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["", "Moving", "Mouse", "Prompts"]);
        let row = |keys: &[&str], doc: &str| Row {
            keys: keys.iter().map(|k| k.to_string()).collect(),
            doc: doc.to_string(),
        };
        assert_eq!(
            secs[0].rows,
            [row(&["q"], "Quit"), row(&["w"], "Toggle wrap / nowrap")]
        );
        assert_eq!(secs[1].rows, [row(&["Right", "Up"], "Move the cursor")]);
        assert_eq!(
            secs[3].rows[3],
            row(&["Left", "Right", "Home", "End"], "Move in the line")
        );
        assert_eq!(
            secs[3].rows[6],
            row(&["Ctrl+u"], "Delete to the start of the line")
        );
        assert_eq!(secs[3].rows[8], row(&["Esc", "Ctrl+g", "Ctrl+c"], "Cancel"));
    }

    /// A key cycling a setting through given values is on a row of its
    /// own naming them, not the setting's, keys to one list together;
    /// the rows end the first section in map order. The default W's
    /// list has a row in the table, and no other.
    #[test]
    fn help_lists_cycle_values() {
        let bind = |k: &str, c: &str| Binding {
            key: k.parse::<Key>().unwrap(),
            cmd: Some(c.parse().unwrap()),
        };
        let m = Keymap::new(vec![
            bind("V", "cycle view_style color plain"),
            bind("v", "cycle view_style"),
            bind("T", "cycle tab_width 2 4"),
            bind("Alt+t", "cycle tab_width 2 4"),
            bind("W", "cycle wrap_width 0 80"),
        ]);
        let secs = m.help();
        let row = |keys: &[&str], doc: &str| Row {
            keys: keys.iter().map(|k| k.to_string()).collect(),
            doc: doc.to_string(),
        };
        assert_eq!(
            secs[0].rows,
            [
                row(&["W"], "Wrap at 80 cells / the screen's edge"),
                row(&["v"], "Cycle the view style: color, plain, raw"),
                row(&["V"], "Cycle view_style: color, plain"),
                row(&["T", "Alt+t"], "Cycle tab_width: 2, 4"),
            ]
        );
    }
}
