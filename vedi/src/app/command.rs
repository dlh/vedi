//! The : prompt's commands: a line number, a setting for the rest of
//! the run, or what a key does.

use std::mem;
use std::rc::Rc;

use crate::app::complete::Completion;
use crate::app::marks;
use crate::app::text_view::{Motion, percent_line};
use crate::app::write::{self, Form};
use crate::app::{App, Flow, Focus, Kind, status};
use crate::input::action::{Command, CycleArg};
use crate::input::config::{self, Config};
use crate::input::setting::{self, Cycle, Settings, Verb};
use crate::text::ansi::ViewStyle;
use crate::text::buffer::Pos;
use crate::view::screen::Terminal;

/// What a : command takes after its name. Running a line and Tab
/// completing one both read it.
#[derive(Copy, Clone)]
pub(super) enum Args {
    /// Nothing: an action's name, run as its key is.
    None,
    /// A line number, a percent or a mark: goto.
    Line,
    /// A setting, then values to step through: cycle.
    Cycle,
    /// A flag, then a file name, the rest of the line: write.
    Write,
    /// One of the setting's values.
    Setting(&'static Verb),
    /// A key, then an action: map.
    Map,
    /// An element, then a style: color.
    Color,
    /// Mark letters, or none for all: mark_clear.
    Marks,
    /// A mark letter, or none for the first free one: mark.
    Mark,
    /// A built-in config's name or line, or none for the index: configs.
    Configs,
}

/// What the : prompt runs itself; the config verbs follow.
const COMMANDS: &[(&str, Args)] = &[
    ("goto", Args::Line),
    ("cycle", Args::Cycle),
    ("help", Args::None),
    ("explain", Args::None),
    ("about", Args::None),
    ("configs", Args::Configs),
    ("warnings", Args::None),
    ("docs", Args::None),
    ("tutorial", Args::None),
    ("menu", Args::None),
    ("hint", Args::None),
    ("reload", Args::None),
    ("quit", Args::None),
    ("exit", Args::None),
    ("edit", Args::None),
    ("suspend", Args::None),
    ("follow", Args::None),
    ("copy", Args::None),
    ("print_and_quit", Args::None),
    ("prev_file", Args::None),
    ("next_file", Args::None),
    ("prev_section", Args::None),
    ("next_section", Args::None),
    ("index", Args::None),
    ("open_link", Args::None),
    ("copy_link", Args::None),
    ("hint_links", Args::None),
    ("write", Args::Write),
    ("mark", Args::Mark),
    ("mark_clear", Args::Marks),
];

/// What the : prompt takes.
pub(crate) fn commands() -> impl Iterator<Item = &'static str> {
    COMMANDS
        .iter()
        .map(|&(name, _)| name)
        .chain(setting::at_prompt())
}

/// What command `name` takes; `None` for no command.
pub(super) fn args(name: &str) -> Option<Args> {
    // write! is write overwriting; Tab offers write alone.
    let name = if name == "write!" { "write" } else { name };
    if let Some(&(_, a)) = COMMANDS.iter().find(|(n, _)| *n == name) {
        return Some(a);
    }
    let v = setting::verb(name).filter(|v| v.prompt)?;
    Some(match v.name {
        "map" => Args::Map,
        "color" => Args::Color,
        _ => Args::Setting(v),
    })
}

pub(super) fn is_command(name: &str) -> bool {
    args(name).is_some()
}

impl<T: Terminal> App<T> {
    pub(super) fn open_command(&mut self) {
        self.focus(Focus::Prompting(Kind::Command));
        self.end_drag();
        let c = Completion::new(&self.settings, Rc::clone(&self.list), self.home.clone());
        self.command.open_completing(':', c);
    }

    /// Runs a : line; an error is what it says.
    pub(super) fn run_command(&mut self, line: &str) -> Flow {
        self.command(line).unwrap_or_else(Flow::Fail)
    }

    /// A number alone, or goto and a number, goes to that 1-based line,
    /// clamped to the input, or with % that far through it; goto and a
    /// letter goes to its mark; cycle steps a setting; an action's name
    /// does what its key does; configs shows the index, or the config a
    /// name or line names; write saves the input to the file named by
    /// the rest of the line, after a form flag when there is one; mark
    /// sets the mark named, or the first free one; mark_clear clears the
    /// marks named, or all; a config verb sets what it would in a file,
    /// for the rest of the run. Nothing typed does nothing.
    fn command(&mut self, line: &str) -> Result<Flow, String> {
        let f: Vec<&str> = line.split_whitespace().collect();
        let [verb, ref rest @ ..] = f[..] else {
            return Ok(Flow::Continue);
        };
        match (args(verb), rest) {
            (_, []) if is_place(verb) => self.goto(verb),
            (Some(Args::Line), [n]) if is_place(n) => self.goto(n),
            (Some(Args::Line), _) => {
                let mark = match rest {
                    [n] => marks::letter(n),
                    _ => None,
                };
                let c = mark.ok_or_else(|| format!("{verb} takes a line, a percent or a mark"))?;
                return self.goto_mark(c);
            }
            (Some(Args::None), [_, ..]) => return Err(format!("{verb} takes no argument")),
            (Some(Args::None | Args::Cycle), _) => {
                let c: Command = line.parse().map_err(|e| format!("{e}"))?;
                return Ok(self.view_key(c));
            }
            (Some(Args::Write), _) => {
                let (flag, name) = write::split_args(&line.trim_start()[verb.len()..]);
                let form = match flag {
                    Some(flag) => Form::flag(flag).ok_or_else(|| {
                        let flags = Form::FLAGS.map(|(f, _)| f);
                        format!("write takes {}", setting::or_list(&flags))
                    })?,
                    None => Form::Plain,
                };
                let name = name.trim_end();
                if name.is_empty() {
                    return Err("write takes a file name".into());
                }
                return self.write(name, verb == "write!", form);
            }
            (Some(Args::Marks), letters) => return self.mark_clear(letters),
            (Some(Args::Mark), []) => return Ok(self.set_mark(None)),
            (Some(Args::Mark), [l]) => match marks::letter(l) {
                Some(c) => return Ok(self.set_mark(Some(c))),
                None => return Err(format!("not a mark: {l}")),
            },
            (Some(Args::Mark), _) => return Err(format!("{verb} takes one letter")),
            (Some(Args::Configs), []) => self.show_configs(),
            (Some(Args::Configs), words @ ([_] | [_, _])) => return self.open_named(words),
            (Some(Args::Configs), _) => return Err(format!("{verb} takes a name or a line")),
            (Some(Args::Setting(_) | Args::Map | Args::Color), _) => self.set(line)?,
            (None, _) => return Err(format!("unknown command {verb:?}")),
        }
        Ok(Flow::Continue)
    }

    fn goto(&mut self, n: &str) {
        let at = self.views.shown.cursor().line;
        // The list counts its own lines, not the text's that `counted` reads.
        let lines = (self.views.one_text()).unwrap_or_else(|| self.views.shown.buf().part(at).1);
        let v = &mut self.views.shown;
        // Past usize is past the end all the same.
        let n = match n.strip_suffix('%') {
            Some(p) => percent_line(lines.len(), p.parse::<usize>().unwrap_or(usize::MAX)),
            None => n.parse::<usize>().unwrap_or(usize::MAX),
        };
        let line = lines
            .start
            .saturating_add(n)
            .saturating_sub(1)
            .min(lines.end.saturating_sub(1))
            .max(lines.start);
        v.go(Motion::Goto(Pos { line, col: 0 }), false);
    }

    /// Sets what a config line would.
    fn set(&mut self, line: &str) -> Result<(), String> {
        let theme = self.settings.theme;
        let mut c = Config {
            settings: self.settings.clone(),
            ..Config::default()
        };
        config::parse_line(line, &mut c)?;
        let mapped = self.bindings.map(c.maps.lines);
        self.apply_settings(c.settings);
        let keyed = self.bindings.set_keys(self.settings.keys);
        if mapped || keyed || self.settings.theme != theme {
            self.refresh_help();
        }
        Ok(())
    }

    /// Puts `new` in force: the view is laid out for it, the text is
    /// decoded as its view style has it and a filter's list made again
    /// as it shows it, the index is listed as it says, and auto_reload
    /// turning off drops the reload a change asked for during the
    /// current one.
    fn apply_settings(&mut self, new: Settings) {
        let old = mem::replace(&mut self.settings, new);
        if (old.pin_line, old.pin_lines) != (self.settings.pin_line, self.settings.pin_lines) {
            self.pin_spot = None;
        }
        self.sync_view();
        if self.settings.view_style != old.view_style {
            let raw = self.settings.view_style == ViewStyle::Raw;
            self.views.text_mut().set_literal(raw, &self.step);
            self.refilter();
            self.relist_index();
        }
        let listed = |s: &Settings| (s.index_tree, s.index_titles);
        if listed(&old) != listed(&self.settings) {
            self.relist_index();
        } else if old.index_results != self.settings.index_results {
            // The rows are the same rows: only which are shown changes.
            self.restrict_index();
        }
        if old.search_mode() != self.settings.search_mode() {
            self.search_mode_changed();
        }
        if old.auto_reload && !self.settings.auto_reload {
            self.input.drop_queued();
        }
    }

    /// Sets a setting to the value after its current one, the first
    /// after the last or when the current is not among them: its own
    /// values, or those `arg` gives. Says the new value unless the
    /// status line shows it anyway.
    pub(super) fn cycle(&mut self, arg: &CycleArg) -> Flow {
        let s = arg.verb;
        let name = s.name;
        let cur = s.value(&self.settings);
        let next = if arg.values.is_empty() {
            match s.cycle {
                Cycle::No => return Flow::Continue,
                Cycle::Commands => return self.cycle_commands(name),
                Cycle::Values(_) => s.next(&cur),
            }
        } else {
            let values: Vec<&str> = arg.values.iter().map(String::as_str).collect();
            setting::next_in(&values, &cur)
        };
        let line = format!("{name} {next}");
        match self.run_command(&line) {
            Flow::Continue if !status::summarizes(name) => Flow::Say(line),
            flow => flow,
        }
    }

    /// Steps a verb through its commands, then none.
    fn cycle_commands(&mut self, name: &str) -> Flow {
        if name == "open_cmd" {
            return self.cycle_open_cmd();
        }
        Flow::Continue
    }

    /// The command the cursor's input is read through or colored by,
    /// or '' for none, as the status line reports it; the text may be
    /// set aside under help.
    pub(super) fn open_cmd_status(&self) -> String {
        let v = self.views.text();
        let (part, _) = v.buf().part(v.cursor().line);
        if let Some(argv) = self.input.command_for(part) {
            return format!("open_cmd {}", argv.join(" "));
        }
        match self.input.colored_by(part) {
            Some(argv) => format!("open_cmd --highlight {}", argv.join(" ")),
            None => "open_cmd ''".to_string(),
        }
    }
}

fn is_place(s: &str) -> bool {
    let d = s.strip_suffix('%').unwrap_or(s);
    !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::action::Action::{self, *};

    /// Actions with no : command of their own.
    const KEY_ONLY: &[Action] = &[
        // Moves, which :goto covers where a line is known.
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
        PrevMark,
        NextMark,
        ScrollToCursor,
        SearchNext,
        SearchPrev,
        // Covered by :goto a.
        GotoMark,
        // Selects.
        SelectAll,
        ClearSelection,
        ToggleSelection,
        ToggleBlockSelection,
        // Opens a prompt, or the & list's Enter and Esc.
        Search,
        SearchBack,
        Filter,
        CommandPrompt,
        FilterJump,
        FilterClose,
        // The index's e.
        Fold,
        // y and q in one key.
        CopyAndQuit,
        // Works at prompts alone.
        HistoryPrev,
        HistoryNext,
        DeleteLeft,
        DeleteRight,
        DeleteWordLeft,
        DeleteHome,
        DeleteEnd,
        SearchNegate,
    ];

    /// A new action fails here until it is a : command or KEY_ONLY
    /// says why not.
    #[test]
    fn actions_are_commands() {
        for a in Action::ALL {
            let name = a.to_string();
            let command = commands().any(|c| c == name);
            assert_ne!(command, KEY_ONLY.contains(&a), "{name}");
        }
    }
}
