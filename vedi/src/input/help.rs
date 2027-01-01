use crate::input::action::{Action, Command, CycleArg};
use crate::input::key::{Key, Mods};
use crate::input::keymap::{Binding, Keymap, Prompt, Reserved, Scope, View};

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
    /// A line under the name; empty for none.
    pub note: String,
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

/// Shift+Tab's row. Unlike Tab, `map` can take the key at the : prompt:
/// the row goes when it has, and stands for the key unbound there.
const BACK: (&str, &str) = (
    "Shift+Tab",
    "At the : prompt, complete; again, the match before",
);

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
                bound(&[Act(Explain)], "Say what the next key does"),
                bound(&[Act(Quit)], "Quit"),
                bound(&[Act(Exit)], "Quit from anywhere"),
                bound(
                    &[Cyc("keep_view_on_quit")],
                    "Toggle keeping the view on screen after quitting",
                ),
                bound(&[Act(PrintAndQuit)], "Quit and print the selection or view"),
                bound(
                    &[Cyc("color_on_quit")],
                    "Cycle colors on quit: auto, always, never",
                ),
                bound(&[Cyc("wrap")], "Toggle wrap / nowrap"),
                bound(
                    &[CycIn("wrap_width", &["0", "80"])],
                    "Wrap at 80 cells / the screen's edge",
                ),
                bound(&[Cyc("wrap_style")], "Cycle the wrap style: char, word"),
                bound(&[Cyc("edge_markers")], "Toggle the edge markers"),
                bound(&[Cyc("join_files")], "Toggle joining the inputs"),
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
                bound(&[Cyc("theme")], "Cycle the built-in themes"),
                bound(
                    &[Cyc("keys")],
                    "Cycle the built-in keys: default, vim, emacs",
                ),
                bound(&[Act(Reload)], "Reload the file"),
                bound(&[Act(Edit)], "Edit the file at the cursor's line"),
                bound(&[Cyc("open_cmd")], "Read through the next open_cmd"),
                bound(&[Act(Suspend)], "Suspend to the shell"),
                bound(&[Act(Menu)], "Show the menu"),
                bound(&[Act(About)], "Show the version and license"),
                bound(&[Act(Configs)], "List the built-in configs"),
                bound(&[Act(Warnings)], "List what vedi warned of"),
                bound(&[Act(Docs)], "Read vedi's docs"),
                bound(&[Act(Tutorial)], "Start the tutorial"),
                bound(
                    &[Cyc("page_quits_at_end")],
                    "Toggle quitting on a page down at the end",
                ),
                bound(
                    &[Cyc("search_as_typed")],
                    "Toggle searching as the pattern is typed",
                ),
                bound(&[Cyc("bell")], "Toggle the bell"),
                bound(
                    &[Cyc("program_status")],
                    "Toggle telling the terminal how reading goes",
                ),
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
                bound(&[Act(PrevFile), Act(NextFile)], "Previous, next input"),
                bound(
                    &[Act(PrevSection), Act(NextSection)],
                    "Previous, next input or title",
                ),
                bound(&[Act(Index)], "List the files and titles to go to"),
                bound(
                    &[Cyc("index_tree")],
                    "Toggle the index's rows for directories",
                ),
                bound(&[Cyc("index_titles")], "Toggle the index's titles"),
                bound(
                    &[Cyc("index_results")],
                    "List only the files with a match, or without",
                ),
                bound(&[Act(OpenLink)], "Open the link under the cursor"),
                bound(&[Act(CopyLink)], "Copy the link's address"),
                bound(&[Act(HintLinks)], "Jump to a link by hint"),
                bound(
                    &[Act(Mark)],
                    "Mark as a letter; Enter, a free one; Backspace clears the line's marks",
                ),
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
                        Sel(PrevSection),
                        Sel(NextSection),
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
                bound(
                    &[Act(ToggleBlockSelection)],
                    "Toggle selecting a block of columns",
                ),
                bound(
                    &[Cyc("extend_selection")],
                    "Toggle extending a selection without Shift",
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
                fixed(
                    &["Alt+drag", "Alt+Shift+click"],
                    "Select a block of columns",
                ),
                fixed(&["Double-, triple-click"], "Select the word, the line"),
                fixed(&["Wheel"], "Scroll; with Shift, sideways"),
                fixed(&["Right-click, long press, status line"], "Show the menu"),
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
                bound(&[Act(FilterJump)], "Go to the pointed line in the text"),
                bound(
                    &[Act(FilterClose)],
                    "Clear a selection, then leave the filter",
                ),
                bound(&[Act(Fold)], "Fold the directory / unfold it"),
                bound(
                    &[Cyc("search_case")],
                    "Cycle the case: smart, sensitive, insensitive",
                ),
                bound(&[Cyc("search_regex")], "Toggle regex search"),
            ],
        },
        HelpSection {
            name: "Prompts",
            rows: &[
                fixed(Reserved::Complete.keys(), "Complete; again, the next match"),
                fixed(&[BACK.0], BACK.1),
                fixed(Reserved::Cancel.keys(), "Cancel"),
            ],
        },
    ]
};

/// What an action does at a prompt, where it differs from the table's
/// or the table has none.
const PROMPT_ROWS: &[HelpRow] = {
    use Action::*;
    use HelpCmd::*;
    &[
        bound(
            &[Act(HistoryPrev), Act(HistoryNext)],
            "Recall earlier lines at this prompt",
        ),
        bound(
            &[Act(Up), Act(Down)],
            "Scroll the text a line, or move the & pointer",
        ),
        bound(
            &[Act(PageDown), Act(PageUp)],
            "Page the text, or the & pointer",
        ),
        bound(
            &[Act(HalfPageDown), Act(HalfPageUp)],
            "Page the text, or the & pointer, by half",
        ),
        bound(
            &[Act(Left), Act(Right), Act(Home), Act(End)],
            "Move in the line",
        ),
        bound(
            &[Act(DeleteLeft), Act(DeleteRight)],
            "Delete before, after the cursor",
        ),
        bound(&[Act(DeleteWordLeft)], "Delete the word before the cursor"),
        bound(
            &[Act(DeleteHome), Act(DeleteEnd)],
            "Delete to the start, end of the line",
        ),
        bound(&[Act(SearchNegate)], "Toggle negated search"),
    ]
};

/// What an action does at the & prompt alone, where it differs from
/// PROMPT_ROWS.
const FILTER_PROMPT_ROWS: &[HelpRow] = {
    use Action::*;
    use HelpCmd::*;
    &[bound(&[Act(Up), Act(Down)], "Move the pointer a line")]
};

/// What an action does at the / ? and : prompts, where it differs
/// from PROMPT_ROWS.
const TEXT_PROMPT_ROWS: &[HelpRow] = {
    use Action::*;
    use HelpCmd::*;
    &[bound(&[Act(Up), Act(Down)], "Scroll the text a line")]
};

impl Keymap {
    /// The help screen for the map: a row none of whose actions has a
    /// key is left out, and a section with no rows left. A fixed Cmd+
    /// key is listed where the map binds any. A key that cycles a
    /// setting through its own values gets a row naming them, at the
    /// end of the first section, one row per list. The keys for every
    /// view are in the table's sections, the prompts' at the start of
    /// Prompts, naming those they work at; each view's own follow
    /// Searching in a section of their own, which says so when none
    /// of the keys for every view work there rather than list them.
    pub fn help(&self) -> Vec<Section> {
        let cmd = self
            .bindings()
            .iter()
            .any(|b| b.key.mods.contains(Mods::CMD));
        let scoped = |scope: Scope| self.listed().filter(move |b| b.scope == scope);
        let mut prompt = scoped_rows(scoped(Scope::Prompt(None)));
        // Unbound at :, the key completes: its row there says so.
        let command = Scope::Prompt(Some(Prompt::Command));
        let back = BACK.0.parse::<Key>().ok();
        let completes =
            |b: &&Binding| !(Some(b.key) == back && b.scope == command && b.cmd.is_none());
        prompt.extend(prompt_rows(self.listed().filter(completes)));
        let mut secs =
            Keymap::new(scoped(Scope::View(None)).cloned().collect()).sections(cmd, prompt);
        let views = View::ALL.into_iter().filter_map(|view| {
            let scope = Scope::View(Some(view));
            let hides_all = self.hides_all(scope);
            let rows = scoped_rows(scoped(scope).filter(|b| !hides_all || b.cmd.is_some()));
            let note = match hides_all {
                true => "Only these work there; none of the keys above do.",
                false => "These work only there, in place of the keys above.",
            };
            (hides_all || !rows.is_empty()).then(|| Section {
                name: format!("In {}", view.name()),
                note: note.to_string(),
                rows,
            })
        });
        let at = secs
            .iter()
            .position(|s| s.name == "Searching")
            .map_or(secs.len(), |i| i + 1);
        secs.splice(at..at, views.collect::<Vec<_>>());
        if back.is_some_and(|k| self.lookup(k, command).is_some()) {
            for s in &mut secs {
                s.rows.retain(|r| {
                    (r.keys.as_slice(), r.doc.as_str()) != ([BACK.0.to_string()].as_slice(), BACK.1)
                });
            }
        }
        secs
    }

    /// The sections for the map's bindings, `cmd` saying whether to
    /// list the fixed Cmd+ keys, with `prompt`, the prompt's mapped
    /// keys, at the start of Prompts.
    fn sections(&self, cmd: bool, prompt: Vec<Row>) -> Vec<Section> {
        let mut prompt = Some(prompt);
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
            if s.name == "Prompts" {
                rows.splice(0..0, prompt.take().into_iter().flatten());
            }
            if !rows.is_empty() {
                secs.push(Section {
                    name: s.name.to_string(),
                    note: String::new(),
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

/// A row for each doc of what `bs` run, the table's or one naming the
/// command, with every key bound to it.
fn scoped_rows<'a>(bs: impl Iterator<Item = &'a Binding>) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for b in bs {
        let doc = match &b.cmd {
            Some(c) => doc(c, b.scope),
            None => "Not bound".to_string(),
        };
        let key = b.key.to_string();
        match rows.iter_mut().find(|r| r.doc == doc) {
            Some(row) => row.keys.push(key),
            None => rows.push(Row {
                keys: vec![key],
                doc,
            }),
        }
    }
    rows
}

/// A row for each doc of what the bindings at some prompts run, and
/// the prompts: a key bound alike at several is listed once.
fn prompt_rows<'a>(bs: impl Iterator<Item = &'a Binding>) -> Vec<Row> {
    let mut keys: Vec<(&Binding, Vec<Prompt>)> = Vec::new();
    for b in bs {
        let Scope::Prompt(Some(p)) = b.scope else {
            continue;
        };
        match keys
            .iter_mut()
            .find(|(k, _)| (k.key, &k.cmd) == (b.key, &b.cmd))
        {
            Some((_, ps)) => ps.push(p),
            None => keys.push((b, vec![p])),
        }
    }
    let mut rows: Vec<Row> = Vec::new();
    for (b, ps) in keys {
        let names: Vec<&str> = ps.iter().map(|p| p.name()).collect();
        let what = match &b.cmd {
            Some(c) => doc(c, b.scope),
            None => "Not bound".to_string(),
        };
        let mut what = what.chars();
        let first = what.next().map(|c| c.to_lowercase().to_string());
        // "At ::" would read as a typo.
        let at = match names[..] {
            [":"] => "At the : prompt, ".to_string(),
            _ => format!("At {}: ", names.join(" ")),
        };
        let doc = format!("{at}{}{}", first.unwrap_or_default(), what.as_str());
        let key = b.key.to_string();
        match rows.iter_mut().find(|r| r.doc == doc) {
            Some(row) => row.keys.push(key),
            None => rows.push(Row {
                keys: vec![key],
                doc,
            }),
        }
    }
    rows
}

/// The row whose actions take in `c` `at` a view or prompt.
fn row_for(c: &Command, at: Scope) -> Option<&'static HelpRow> {
    let one = match at {
        Scope::Prompt(Some(Prompt::Filter)) => Some(FILTER_PROMPT_ROWS),
        Scope::Prompt(Some(_)) => Some(TEXT_PROMPT_ROWS),
        _ => None,
    };
    let prompt = matches!(at, Scope::Prompt(_)).then_some(PROMPT_ROWS);
    let tables = one
        .into_iter()
        .chain(prompt)
        .chain(SECTIONS.iter().map(|s| s.rows));
    tables.flatten().find(|r| match r.keys {
        Keys::Bound(cmds) => cmds.iter().any(|h| h == c),
        Keys::Fixed(_) => false,
    })
}

/// What `c` does `at` a view or prompt: the table's doc for it, else
/// one naming it.
pub fn doc(c: &Command, at: Scope) -> String {
    let tabled = row_for(c, at);
    match (tabled, &c.cycle) {
        (Some(r), _) => r.doc.to_string(),
        (None, Some(a)) if a.values.is_empty() => format!("Cycle {}", a.verb.name),
        (None, Some(a)) => format!("Cycle {}: {}", a.verb.name, a.values.join(", ")),
        (None, None) => c.to_string(),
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
            .chain(PROMPT_ROWS)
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
            let c = Command::of(a);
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
        let doc = |c: &Command, at| row_for(c, at).map(|r| r.doc);
        let groups = crate::input::keymap::DEFAULTS.split("\n\n").skip(1);
        for group in groups.filter(|g| !g.starts_with("## ")) {
            let heading: Vec<&str> = group.lines().filter_map(|l| l.strip_prefix("# ")).collect();
            let heading = heading.join(" ");
            let mut at = Scope::default();
            let maps: Vec<&str> = group
                .lines()
                .filter_map(|l| l.strip_prefix("map "))
                .map(|l| {
                    let mut l = l;
                    while l.starts_with("--") {
                        let (flag, rest) = l.split_once(' ').unwrap();
                        if flag == "--prompt" {
                            at = Scope::Prompt(None);
                        } else if let Some(p) = Prompt::ALL.into_iter().find(|p| p.flag() == flag) {
                            at = Scope::Prompt(Some(p));
                        }
                        l = rest;
                    }
                    l.split_once(' ').unwrap().1
                })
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
                let want =
                    doc(&c.parse().unwrap(), at).unwrap_or_else(|| panic!("{c}: no help row"));
                if bound {
                    assert_eq!(title, want, "{c}");
                } else {
                    assert!(title.starts_with(want), "{c}: {title:?}, help {want:?}");
                }
            }
        }
    }

    /// Each view's own keys follow Searching, in the views' order,
    /// with a note; a view with none of its own has no section.
    #[test]
    fn help_lists_views_apart() {
        let bind = |k: &str, view, c: &str| Binding {
            key: k.parse::<Key>().unwrap(),
            scope: Scope::View(view),
            cmd: Some(c.parse().unwrap()),
        };
        let m = Keymap::new(vec![
            bind("q", None, "quit"),
            bind("/", None, "search"),
            bind("x", Some(View::Help), "quit"),
            bind("x", Some(View::Text), "down"),
        ]);
        let secs = m.help();
        let names: Vec<&str> = secs.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "",
                "Mouse",
                "Searching",
                "In the text",
                "In help",
                "Prompts"
            ]
        );
        let quit = Row {
            keys: vec!["x".into()],
            doc: "Quit".into(),
        };
        assert_eq!(secs[4].rows, [quit]);
        assert_eq!(
            secs[3].note,
            "These work only there, in place of the keys above."
        );
        assert_eq!(secs[0].note, "");
    }

    /// Keys come in map order; a row with no key bound is left out, and
    /// a section with no rows; fixed rows stay, less their Cmd+ keys
    /// where no binding has Cmd. A prompt's keys come first in Prompts,
    /// with what they do there.
    #[test]
    fn help_lists_bound_keys() {
        let bind = |k: &str, c: &str| Binding {
            key: k.parse::<Key>().unwrap(),
            scope: Default::default(),
            cmd: Some(c.parse().unwrap()),
        };
        let at_prompt = |k: &str, c: &str| Binding {
            scope: Scope::Prompt(None),
            ..bind(k, c)
        };
        let m = Keymap::new(vec![
            bind("q", "quit"),
            bind("Right", "right"),
            bind("Up", "up"),
            bind("w", "cycle wrap"),
            at_prompt("Left", "left"),
            at_prompt("Ctrl+u", "delete_home"),
            at_prompt("Ctrl+a", "home"),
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
            secs[3].rows,
            [
                row(&["Left", "Ctrl+a"], "Move in the line"),
                row(&["Ctrl+u"], "Delete to the start, end of the line"),
                row(&["Tab"], "Complete; again, the next match"),
                row(
                    &["Shift+Tab"],
                    "At the : prompt, complete; again, the match before"
                ),
                row(&["Esc", "Ctrl+g", "Ctrl+c"], "Cancel"),
            ]
        );
    }

    /// A key cycling a setting through given values is on a row of its
    /// own naming them, not the setting's, keys to one list together;
    /// the rows end the first section in map order. The default W's
    /// list has a row in the table, and no other.
    #[test]
    fn help_lists_cycle_values() {
        let bind = |k: &str, c: &str| Binding {
            key: k.parse::<Key>().unwrap(),
            scope: Default::default(),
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
