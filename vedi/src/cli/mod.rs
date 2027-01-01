//! The command line, $VEDI, less's flags and the shell completion
//! scripts.

mod completion;
mod less;
mod parse;

use std::ffi::OsString;
use std::fs;
use std::io::{self, IsTerminal};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use crate::app::{
    self, Entry, OpenStep, STDIN, Sink, StartLine, StartPage, StartScreen, StartSearch,
};
use crate::input::config::{self, Config, OpenCmd};
use crate::input::setting::Settings;
use crate::sys::history::History;
use crate::sys::{save, words};

pub use completion::completion;
pub use less::VERSION as LESS_VERSION;
pub use parse::{parse, parse_invoked, utf8_flag};

pub const USAGE: &str = r#"usage: vedi [flags] [file...]

Start:
  +N                                start with line N at the top
  +N%                               start N percent through the text
  +G                                start at the last line and follow until EOF
  +/PATTERN, --search PATTERN       start on the first match of PATTERN
  +?PATTERN, --search-backward PATTERN
                                    start on the last match of PATTERN, once all is read
  +&PATTERN, --filter PATTERN       start in the filter, listing lines that match PATTERN
  --search-negate                   have +/, +? and +& take the lines without a match
  --index                           start in the index, once two files or titles are read
  --scrolled-by N                   start on the last screenful, scrolled N rows up
  --cursor-row N                    put the cursor on row N of the last screenful
  --cursor-col N                    put the cursor in column N of the last screenful

Search and filter:
  --search-case smart|sensitive|insensitive
                                    match case only if the pattern has a capital, always, or never
                                    (default: smart)
  --[no-]search-regex               read search and filter patterns as regular expressions
                                    (default: off)
  --[no-]search-as-typed            search at each key typed at / and ?, not only at Enter
                                    (default: on)
  --jump-row N|N%                   put a match found off the screen, or +N's line, on row N or
                                    N percent down the screen (default: 1)

Quit:
  -F, --[no-]quit-if-one-page       print the text and quit if it fits the screen (default: off)
  --one-page-rows-below N           rows -F leaves for the shell's prompt (default: 1)
  --[no-]page-quits-at-end          quit on a page down with nowhere left to scroll (default: off)
  --[no-]keep-view-on-quit          leave the lines in view on the screen after quitting
                                    (default: off)
  --color-on-quit auto|always|never
                                    keep colors in what Q and --keep-view-on-quit print: only to a
                                    terminal, always or never (default: auto)

View:
  -S, --[no-]wrap                   wrap long lines; -S is --no-wrap (default: on)
  --wrap-style char|word            wrap at the screen's edge or at words (default: char)
  --wrap-width N                    wrap at N cells on a wider screen (default: 0, off)
  --[no-]edge-markers               mark text off the sides with < and >, a wrapped row with \
                                    (default: off)
  --tab-width N                     draw a tab as N cells (default: 8)
  --tab-stops COLUMNS               stop tabs at these columns, such as 9,17, repeating the
                                    last gap (default: none)
  --view-style color|plain|raw      draw the text's colors, drop them, or show its escapes as text
                                    (default: color)
  --utf8 auto|yes|no                whether the terminal decodes UTF-8; auto asks the locale; no
                                    spells other chars as their bytes (default: auto)
  --[no-]line-numbers               number the lines (default: off)
  --line-numbers-side left|right    the edge the numbers go on (default: left)
  --pin N[-M]                       pin line N, or lines N to M, to the top; 0 for none (default: 0)
  --header N                        pin the first N lines, as --pin 1-N
  --pin-columns N|N-M               hold the first N columns, or columns N to M, in place while
                                    unwrapped text scrolls sideways (default: 0)
  --[no-]squeeze-blank-lines        show each run of blank lines as one (default: off)
  --[no-]join-files                 show several inputs one after another on one screen (default: off)
  --[no-]file-separators            with several inputs on one screen, draw a row naming each (default: on)
  --[no-]end-markers                start each row below the text with ~ (default: on)
  --[no-]index-tree                 in the index, put files under a row for the directory they share (default: on)
  --[no-]index-titles               list each file's titles in the index (default: on)
  --index-results all|matches|no_matches
                                    with a search highlighted, list in the index every file, only
                                    those with a match, or only those without (default: all)
  --[no-]scroll-past-end            let the last line scroll up the screen (default: off)
  --[no-]scrollbar                  show a scrollbar right of the text (default: on)
  --[no-]status-line                draw the status line; off, only for a prompt or a message
                                    (default: on)
  --[no-]bell                       ring the terminal's bell on an error (default: off)
  --[no-]program-status             tell the terminal how reading goes, with OSC 7501
                                    (default: on)
  --hint-order top_down|bottom_up   number the s key's hints from the top or the bottom
                                    (default: top_down)

Selecting and copying:
  --clipboard-cmd CMD               pipe copied text to CMD
  --no-clipboard-cmd                copy with OSC 52, or pbcopy in Terminal.app (default)
  --[no-]copy-on-select             copy what the mouse selects on release (default: on)
  --[no-]extend-selection           extend a selection with a motion without Shift (default: off)

Files:
  --open-cmd CMD                    read each file by running CMD, %s the file
  --no-open-cmd                     read each file as it is (default)
  --[no-]auto-reload                read a file again when it changes (default: on)
  --edit-cmd CMD                    edit with CMD, %s the file and %l the line
  --no-edit-cmd                     edit with $VISUAL, else $EDITOR, else vi (default)
  --open-link-cmd CMD               open a link with CMD, %s its address
  --no-open-link-cmd                open a link with $BROWSER, else the system (default)

Config:
  --config FILE                     read the config from FILE, not ~/.config/vedi/vedi.conf
  --theme NAME                      draw in a built-in theme, which :configs lists; color lines
                                    still win (default: default)
  --keys default|vim|emacs          bind keys as vim or emacs does; map lines still win
                                    (default: default)
  --default-colors mixed|palette    mix vedi's colors from the terminal's, or use preset ANSI styles
                                    (default: mixed)
  --history-size N                  lines of each prompt's history kept between runs (default: 100)

Other:
  --less-flags                      read $LESS, then the flags after it, as less does
  --secure                          run no command and write no file: no editor, open_cmd,
                                    clipboard_cmd, :write or saved history
  --about                           show the version and license
  --docs                            read vedi's docs
  --tutorial                        practice on sample text
  --completion bash|zsh|fish        print the shell's completion script
  -h, --help                        show this help
  -v, --version                     print the version

Flags in $VEDI apply to every run; the command line wins.

Keys: arrows move, Shift+arrows select, Ctrl+C or y copy, / search,
n/N next/prev, w wrap, h help, q quit.

Docs: https://vedi.dlh.dev
"#;

/// Whether the environment asks for --secure: `VEDI_SECURE` set to
/// any value but 0, or `LESSSECURE` set to any, as less reads it:
/// systemd sets it to 1 for the pager it runs for another user. Empty
/// is not a value. One that is not UTF-8 is, so `var` gives it as it is.
pub fn secure_env(var: impl Fn(&str) -> Option<OsString>) -> bool {
    var("VEDI_SECURE").is_some_and(|v| !v.is_empty() && v != "0")
        || var("LESSSECURE").is_some_and(|v| !v.is_empty())
}

/// The flags.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Options {
    /// The setting flags as config lines, in order, laid over the
    /// file's.
    pub lines: Vec<String>,
    pub quit_if_one_page: bool,
    pub start_line: Option<StartLine>,
    pub follow: bool,
    /// Set by any of --scrolled-by, --cursor-row, --cursor-col.
    pub screen: Option<StartScreen>,
    pub start_search: Option<StartSearch>,
    /// --search-negate, which `parse` gives to the start search.
    pub search_negate: bool,
    pub clipboard_cmd: CmdFlag,
    pub edit_cmd: CmdFlag,
    pub open_link_cmd: CmdFlag,
    pub open_cmd: CmdFlag,
    /// `None` for the default location.
    pub config: Option<PathBuf>,
    /// The shell to print the completion script for.
    pub completion: Option<String>,
    /// The command line held less's flags.
    pub less_flags: bool,
    /// --secure, or the environment's: no command is run and no file
    /// written.
    pub secure: bool,
    /// less's -L: `$LESSOPEN` is not read.
    pub no_less_open: bool,
    /// less's -P prompts as status_format text: the short one, -m's
    /// and -M's.
    pub less_prompts: [Option<String>; 3],
    /// The prompt less shows: 1 after -m, 2 after -M.
    pub less_prompt: usize,
    /// --about and --docs can precede files. Alone, each makes `parse`
    /// return no files. --tutorial takes none. The about page alone
    /// and the tutorial also discard the start position.
    pub start: StartPage,
    /// --index: the index opens once it has two rows to list.
    pub index: bool,
    pub help: bool,
    pub version: bool,
}

/// --X-cmd CMD, --no-X-cmd, or neither, leaving it to the config.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum CmdFlag {
    #[default]
    Unset,
    Off,
    Cmd(String),
}

pub use crate::app::OpenCmdFor;

impl Options {
    /// The app's options: each setting the flag's, else the config's,
    /// else the default. Inputs are named after `files` as given; `-`
    /// and no files are stdin.
    pub fn app(&self, files: &[OsString], cfg: &Config, runtime: app::Runtime) -> app::Options {
        let names = if files.is_empty() {
            vec![STDIN.to_string()]
        } else {
            files
                .iter()
                .map(|f| {
                    if f == "-" {
                        STDIN.to_string()
                    } else {
                        f.to_string_lossy().into_owned()
                    }
                })
                .collect()
        };
        let stdin = if files.is_empty() {
            vec![true]
        } else {
            files.iter().map(|f| f == "-").collect()
        };
        app::Options {
            names,
            stdin,
            settings: self.settings(cfg),
            start_line: self.start_line,
            follow: self.follow,
            screen: self.screen,
            start_search: self.start_search.clone(),
            start: self.start,
            index: self.index,
            secure: self.secure,
            clock: Box::new(Instant::now),
            maps: cfg.maps.clone(),
            runtime,
            write: Box::new(|name, overwrite| {
                save::open(name, overwrite).map(|s| Box::new(s) as Box<dyn Sink>)
            }),
            list: Rc::new(|dir| {
                let mut entries = Vec::new();
                for e in fs::read_dir(dir)? {
                    let e = e?;
                    // The prompt holds chars: a name that is not UTF-8
                    // cannot be typed as it is.
                    let Ok(name) = e.file_name().into_string() else {
                        continue;
                    };
                    // A link to a directory is one to go into.
                    let dir = fs::metadata(e.path()).is_ok_and(|m| m.is_dir());
                    entries.push(Entry { name, dir });
                }
                Ok(entries)
            }),
            home: crate::sys::env_dir(std::env::var_os("HOME")),
            stdout_tty: io::stdout().is_terminal(),
            history: History::default(),
            program_status: false,
            notice: None,
        }
    }

    /// The settings: the flag lines laid over the file's.
    pub fn settings(&self, cfg: &Config) -> Settings {
        let mut c = Config {
            settings: cfg.settings.clone(),
            ..Config::default()
        };
        for line in &self.lines {
            config::parse_line(line, &mut c).expect("checked as the flag was parsed");
        }
        c.settings
    }

    /// The commands each file can be read through or colored by: the
    /// flag's for every file, which colors when it starts with
    /// `--highlight`, else the config's by name; `None` when no file
    /// has one. With neither, a run that takes less's flags reads every
    /// file through `lessopen`, the value of `$LESSOPEN`.
    /// The error is a flag that does not split.
    pub fn open_cmd(&self, cfg: &Config, lessopen: &str) -> Result<Option<OpenCmdFor>, String> {
        if self.secure {
            return Ok(None);
        }
        let flag = match &self.open_cmd {
            CmdFlag::Unset if cfg.open_cmds.is_empty() => {
                let argv = match self.less_flags && !self.no_less_open {
                    true => less::open_argv(lessopen),
                    false => None,
                };
                return Ok(argv.map(|argv| {
                    let step = OpenStep {
                        argv,
                        highlight: false,
                        no_raw: false,
                    };
                    Box::new(move |_: &str| vec![step.clone()]) as OpenCmdFor
                }));
            }
            CmdFlag::Unset => {
                let cfg = Config {
                    open_cmds: cfg.open_cmds.clone(),
                    ..Config::default()
                };
                return Ok(Some(Box::new(move |name| {
                    let step = |o: &OpenCmd| OpenStep {
                        argv: o.argv.clone(),
                        highlight: o.highlight,
                        no_raw: o.no_raw,
                    };
                    cfg.open_cmds_for(name).into_iter().map(step).collect()
                })));
            }
            CmdFlag::Off => return Ok(None),
            CmdFlag::Cmd(flag) => flag,
        };
        let mut argv = words::split(flag).map_err(|e| format!("open command: {e}"))?;
        let highlight = argv.first().is_some_and(|w| w == "--highlight");
        if highlight {
            argv.remove(0);
        }
        if argv.is_empty() {
            return Ok(None);
        }
        let step = OpenStep {
            argv,
            highlight,
            no_raw: false,
        };
        Ok(Some(Box::new(move |_| vec![step.clone()])))
    }

    /// The command `v` runs, split; `None` for $VISUAL's, which is
    /// `editor`. With less's flags and no edit_cmd, `lessedit`, the
    /// value of `$LESSEDIT`, gives it. The error is a flag that does not
    /// split.
    pub fn edit_cmd(
        &self,
        cfg: &Config,
        lessedit: &str,
        editor: &str,
    ) -> Result<Option<Vec<String>>, String> {
        let less = || {
            let asked = self.less_flags && !lessedit.is_empty();
            // One that does not split is passed over, as less's flags are.
            asked.then(|| words::split(&less::edit_cmd(lessedit, editor)).ok())?
        };
        let argv = match &self.edit_cmd {
            CmdFlag::Unset => cfg.edit_cmd.clone().or_else(less),
            CmdFlag::Off => None,
            CmdFlag::Cmd(flag) => {
                Some(words::split(flag).map_err(|e| format!("edit command: {e}"))?)
            }
        };
        Ok(argv.filter(|a| !a.is_empty()))
    }

    /// Without another vedi to read the docs in, which secure mode does
    /// not run, --docs over files reads the docs alone, the `files` passed
    /// over.
    pub fn docs_alone_if_secure(&mut self, files: &mut Vec<OsString>) {
        if self.start == StartPage::DocsFirst && self.secure {
            self.start = StartPage::Docs;
            self.quit_if_one_page = false;
            files.clear();
        }
    }

    /// The command `o` runs on a link, split; `None` for $BROWSER's or
    /// the system's. The error is a flag that does not split.
    pub fn open_link_cmd(&self, cfg: &Config) -> Result<Option<Vec<String>>, String> {
        let argv = match &self.open_link_cmd {
            CmdFlag::Unset => cfg.open_link_cmd.clone(),
            CmdFlag::Off => None,
            CmdFlag::Cmd(flag) => {
                Some(words::split(flag).map_err(|e| format!("open link command: {e}"))?)
            }
        };
        Ok(argv.filter(|a| !a.is_empty()))
    }

    /// The command copied text is piped to; `None` for the terminal's
    /// clipboard.
    pub fn clipboard_cmd(&self, cfg: &Config) -> Option<String> {
        if self.secure {
            return None;
        }
        match &self.clipboard_cmd {
            CmdFlag::Unset => cfg.clipboard_cmd.clone(),
            CmdFlag::Off => None,
            CmdFlag::Cmd(flag) => Some(flag.clone()),
        }
        .filter(|c| !c.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::app::{Copier, Done};
    use crate::input::config::{Names, OpenCmd};
    use crate::input::setting;
    use crate::sys::proc::Killer;
    use crate::view::layout::{Mode, WrapStyle};

    /// The usage text names each flag a setting has.
    #[test]
    fn usage_names_flag_verbs() {
        for v in setting::VERBS.iter().filter(|v| v.flag) {
            let flag = v.name.replace('_', "-");
            let want = if v.yes_no() {
                format!("--[no-]{flag}")
            } else {
                format!("--{flag}")
            };
            let named = [" ", "\n"]
                .iter()
                .any(|end| USAGE.contains(&format!("{want}{end}")));
            assert!(named, "{want:?} is not in USAGE");
        }
    }

    /// README's Flags block is the usage text's flag sections.
    #[test]
    fn readme_flags_match_usage() {
        let path = format!("{}/../README.md", env!("CARGO_MANIFEST_DIR"));
        let md = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let (_, rest) = md
            .split_once("### Flags\n\n")
            .expect("README has ### Flags");
        let (block, _) = rest.split_once("\n\n#").expect("a heading follows Flags");
        let got: Vec<&str> = block
            .lines()
            .map(|l| l.strip_prefix("    ").unwrap_or(l))
            .collect();
        let start = USAGE.find("Start:").expect("USAGE has Start:");
        let end = USAGE
            .find("\n\nFlags in $VEDI")
            .expect("USAGE has the $VEDI line");
        let want: Vec<&str> = USAGE[start..end].lines().collect();
        assert_eq!(got, want);
    }

    fn none() -> Options {
        Options::default()
    }

    fn cfg(src: &str) -> Config {
        config::parse("vedi.conf", src).unwrap()
    }

    fn runtime() -> app::Runtime {
        struct NoCopier;
        impl Copier for NoCopier {
            fn copy(&mut self, _: &str, done: Done) -> Option<Killer> {
                done(Ok(()));
                None
            }
        }
        app::Runtime {
            copier: Box::new(NoCopier),
            copied: Arc::new(|| {}),
            open: None,
            open_cmd: None,
            slice: None,
            in_page: false,
            stop: Box::new(|| {}),
            edit: None,
            read_page: None,
            open_link: None,
            suspend: None,
            workers: Some(crate::text::jobs::Pool::new(Arc::new(|| {}))),
            budget: None,
        }
    }

    /// The options with `src` as the setting flags' lines.
    fn flags(src: &str) -> Options {
        Options {
            lines: src.lines().map(String::from).collect(),
            ..none()
        }
    }

    /// For each setting a flag sets, the flag decides; without one the
    /// config does; without either the default.
    #[test]
    fn flag_beats_config() {
        for v in setting::VERBS.iter().filter(|v| v.flag) {
            let default = v.value(&Settings::default());
            let values = match v.values() {
                [] => &["2", "3"],
                vs => vs,
            };
            // a differs from the default so the config is seen to apply,
            // b from a so the flag is seen to win.
            let a = *values.iter().find(|&&x| x != default).unwrap();
            let b = *values.iter().find(|&&x| x != a).unwrap();
            let line = |x: &str| format!("{} {x}", v.name);
            for (f, c, want) in [
                (String::new(), String::new(), default.as_str()),
                (String::new(), line(a), a),
                (line(b), String::new(), b),
                (line(b), line(a), b),
            ] {
                let got = v.value(&flags(&f).settings(&cfg(&c)));
                assert_eq!(got, want, "{f:?} {c:?}");
            }
        }
    }

    #[test]
    fn app() {
        let screen = StartScreen {
            cursor_row: 2,
            ..StartScreen::default()
        };
        let o = Options {
            start_line: Some(StartLine::Line(3)),
            screen: Some(screen),
            ..flags("wrap no")
        };
        let got = o.app(&[], &cfg(""), runtime());
        assert_eq!(got.settings.mode, Mode::NoWrap);
        assert_eq!(got.start_line, Some(StartLine::Line(3)));
        assert_eq!(got.screen, Some(screen));
    }

    /// The flag decides the wrap mode and clipboard command; without one
    /// the config does.
    #[test]
    fn app_config() {
        let c = cfg("wrap no\nclipboard_cmd wl-copy\n");
        let cmd = |s: &str| CmdFlag::Cmd(s.to_string());
        for (o, c, mode, want) in [
            (none(), cfg(""), Mode::Wrap, None),
            (none(), c.clone(), Mode::NoWrap, Some("wl-copy")),
            (
                Options {
                    clipboard_cmd: cmd("pbcopy"),
                    ..flags("wrap yes")
                },
                c.clone(),
                Mode::Wrap,
                Some("pbcopy"),
            ),
            (
                Options {
                    clipboard_cmd: CmdFlag::Off,
                    ..none()
                },
                c.clone(),
                Mode::NoWrap,
                None,
            ),
            (
                Options {
                    clipboard_cmd: cmd(""),
                    ..none()
                },
                c.clone(),
                Mode::NoWrap,
                None,
            ),
            (flags("wrap no"), cfg(""), Mode::NoWrap, None),
        ] {
            assert_eq!(o.settings(&c).mode, mode, "{o:?} {c:?}");
            assert_eq!(o.clipboard_cmd(&c).as_deref(), want, "{o:?} {c:?}");
        }
    }

    /// The flag decides where wrap breaks rows; without one the config
    /// does.
    #[test]
    fn app_wrap_style() {
        for (f, c, mode, want) in [
            ("", "", Mode::Wrap, WrapStyle::Char),
            ("", "wrap_style word", Mode::Wrap, WrapStyle::Word),
            ("wrap_style word", "wrap no", Mode::NoWrap, WrapStyle::Word),
            (
                "wrap_style char",
                "wrap_style word",
                Mode::Wrap,
                WrapStyle::Char,
            ),
            ("wrap yes", "wrap_style word", Mode::Wrap, WrapStyle::Word),
            ("wrap no", "wrap_style word", Mode::NoWrap, WrapStyle::Word),
        ] {
            let got = flags(f).app(&[], &cfg(c), runtime());
            assert_eq!(
                (got.settings.mode, got.settings.wrap_style),
                (mode, want),
                "{f:?} {c:?}"
            );
        }
    }

    /// The flag decides the command v runs, --no-edit-cmd for
    /// $VISUAL's; without one the config does. A flag that cannot be
    /// split is an error.
    #[test]
    fn edit_cmd() {
        let c = cfg("edit_cmd vim +%l %s");
        let cmd = |s: &str| CmdFlag::Cmd(s.to_string());
        for (flag, c, want) in [
            (CmdFlag::Unset, cfg(""), None),
            (CmdFlag::Unset, c.clone(), Some(&["vim", "+%l", "%s"][..])),
            (cmd("hx '%s:%l'"), c.clone(), Some(&["hx", "%s:%l"][..])),
            (cmd(""), c.clone(), None),
            (CmdFlag::Off, c.clone(), None),
        ] {
            let o = Options {
                edit_cmd: flag.clone(),
                ..none()
            };
            let want = want.map(|w| w.iter().map(|s| s.to_string()).collect::<Vec<_>>());
            assert_eq!(o.edit_cmd(&c, "", "vi").unwrap(), want, "{flag:?} {c:?}");
        }
        let o = Options {
            edit_cmd: cmd("hx '%s"),
            ..none()
        };
        assert_eq!(
            o.edit_cmd(&c, "", "vi").err(),
            Some("edit command: unclosed '".to_string())
        );
        // $LESSEDIT is read with less's flags alone, after edit_cmd.
        let less = Options {
            less_flags: true,
            ..none()
        };
        let argv = |o: &Options, c: &Config| o.edit_cmd(c, "%E ?lm+%lm. %g", "nvim -R").unwrap();
        let want = |w: &[&str]| Some(w.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(argv(&less, &cfg("")), want(&["nvim", "-R", "+%l", "%s"]));
        assert_eq!(argv(&less, &c), want(&["vim", "+%l", "%s"]));
        assert_eq!(argv(&none(), &cfg("")), None);
        assert_eq!(less.edit_cmd(&cfg(""), "'%g", "vi").unwrap(), None);
    }

    /// The flag decides the one open command for every file,
    /// --no-open-cmd included, and --highlight first in it makes it one
    /// that colors; without one the config does, by name,
    /// each matching line, with its `--no-raw`; without either there
    /// is none. A flag that cannot be split is an error.
    #[test]
    fn open_cmd() {
        let c = Config {
            open_cmds: vec![
                OpenCmd {
                    names: Names::Rest,
                    argv: vec!["cat".into()],
                    highlight: true,
                    no_raw: false,
                },
                OpenCmd {
                    names: Names::Matching(vec![glob::Pattern::new("*.md").unwrap()]),
                    argv: vec!["mdcat".into(), "%s".into()],
                    highlight: false,
                    no_raw: true,
                },
            ],
            ..Config::default()
        };
        let cmd = |s: &str| CmdFlag::Cmd(s.to_string());
        for (flag, c, want) in [
            (CmdFlag::Unset, cfg(""), None),
            (
                CmdFlag::Unset,
                c.clone(),
                Some(vec![
                    (&["mdcat", "%s"][..], false, true),
                    (&["cat"], true, false),
                ]),
            ),
            (
                cmd("bat %s"),
                c.clone(),
                Some(vec![(&["bat", "%s"][..], false, false)]),
            ),
            (
                cmd("bat '%s'"),
                cfg(""),
                Some(vec![(&["bat", "%s"][..], false, false)]),
            ),
            (
                cmd("--highlight bat -"),
                c.clone(),
                Some(vec![(&["bat", "-"][..], true, false)]),
            ),
            (cmd(""), c.clone(), None),
            (cmd("--highlight"), c.clone(), None),
            (CmdFlag::Off, c.clone(), None),
        ] {
            let o = Options {
                open_cmd: flag.clone(),
                ..none()
            };
            let open = o.open_cmd(&c, "|cat").unwrap();
            let got = open.map(|f| f("a.md"));
            let want = want.map(|w| {
                let step = |(a, highlight, no_raw): (&[&str], bool, bool)| OpenStep {
                    argv: a.iter().map(|s| s.to_string()).collect(),
                    highlight,
                    no_raw,
                };
                w.into_iter().map(step).collect::<Vec<_>>()
            });
            assert_eq!(got, want, "{flag:?} {c:?}");
        }
        // $LESSOPEN is read only with less's flags, without -L, and
        // gives way to the flag and the config.
        let less = Options {
            less_flags: true,
            ..none()
        };
        for (o, c, want) in [
            (less.clone(), cfg(""), true),
            (none(), cfg(""), false),
            (
                Options {
                    no_less_open: true,
                    ..less.clone()
                },
                cfg(""),
                false,
            ),
            (
                Options {
                    open_cmd: CmdFlag::Off,
                    ..less.clone()
                },
                cfg(""),
                false,
            ),
        ] {
            let got = o
                .open_cmd(&c, "||cat %s")
                .unwrap()
                .map(|f| f("a")[0].argv[0].clone());
            assert_eq!(got.as_deref(), want.then_some("sh"), "{o:?}");
        }
        let got = less.open_cmd(&c, "||cat %s").unwrap().map(|f| f("a.md"));
        assert_eq!(got.unwrap()[0].argv[0], "mdcat");
        let o = Options {
            open_cmd: cmd("bat '%s"),
            ..none()
        };
        assert_eq!(
            o.open_cmd(&c, "").err(),
            Some("open command: unclosed '".to_string())
        );
    }

    /// Each file is named as given; - and no files are stdin.
    #[test]
    fn app_names() {
        let names = |files: &[&str]| {
            let files: Vec<OsString> = files.iter().map(OsString::from).collect();
            none().app(&files, &cfg(""), runtime()).names
        };
        assert_eq!(names(&[]), [STDIN]);
        assert_eq!(names(&["a", "-", "b"]), ["a", STDIN, "b"]);
    }
}
