//! By hand: +N and +G are not flags any parser knows, and a setting
//! flag is a config line, so one parser reads the value.

use std::borrow::Cow;
use std::ffi::OsString;

use crate::app::{StartLine, StartPage, StartScreen, StartSearch};
use crate::cli::{CmdFlag, Options, completion};
use crate::input::{config, setting};
use crate::sys::words;
use crate::view::charset::Utf8;

/// Parses `$VEDI`, flags for every run, and then the command line,
/// which wins; a start position in `env` gives way to one in `args`.
/// Returns the options and the files, their bytes as given.
pub fn parse(args: &[OsString], env: &str) -> Result<(Options, Vec<OsString>), String> {
    parse_invoked(args, env, "", false)
}

/// As `parse`, for a run that may take less's flags: when
/// `--less-flags` is in `env` or first in `args`, or `by_name` says
/// vedi was run by its less name. Then `less`, the value of `$LESS`,
/// is read first, and `args` are less's.
pub fn parse_invoked(
    args: &[OsString],
    env: &str,
    less: &str,
    by_name: bool,
) -> Result<(Options, Vec<OsString>), String> {
    let vedi_env = |o: &mut Options| {
        words::split(env)
            .and_then(|w| o.parse(&w.into_iter().map(OsString::from).collect::<Vec<_>>(), true))
            .map_err(|e| format!("VEDI: {e}"))
    };
    // $VEDI says whether $LESS is read, which it is read after.
    let mut o = Options::default();
    vedi_env(&mut o)?;
    let first = args.first().is_some_and(|a| a == LESS_FLAGS);
    let less_flags = by_name || o.less_flags || first;
    let mut pending = super::less::Pending::default();
    if less_flags {
        o = Options::default();
        pending = o.less_env(less);
        let from_less = o.take_starts();
        vedi_env(&mut o)?;
        o.or_starts(from_less);
        o.less_flags = true;
    }
    let from_env = o.take_starts();
    // Child pagers need --docs and --tutorial even when $VEDI asks
    // for less flags.
    let files = if args.len() == 1 && args[0] == "--docs" {
        o.start = StartPage::Docs;
        Vec::new()
    } else if args.len() == 1 && args[0] == "--tutorial" {
        o.start = StartPage::Tutorial;
        Vec::new()
    } else if less_flags {
        o.less_args(pending, &args[usize::from(first)..])
    } else {
        o.parse(args, false)?
    };
    // Over files, the page or the docs come first and the files after.
    o.start = match (o.start, files.is_empty()) {
        (StartPage::About, false) => StartPage::AboutFirst,
        (StartPage::Docs, false) => StartPage::DocsFirst,
        (start, _) => start,
    };
    if o.start == StartPage::AboutFirst {
        // The page is up: the text is not printed in its place.
        o.quit_if_one_page = false;
    }
    if o.start == StartPage::Tutorial && !files.is_empty() {
        return Err("--tutorial takes no files".into());
    }
    if matches!(o.start, StartPage::About | StartPage::Tutorial) {
        // No text to start in or print, whatever $VEDI says.
        o.quit_if_one_page = false;
        (o.start_line, o.follow, o.screen, o.start_search) = Default::default();
        o.search_negate = false;
        o.index = false;
        return Ok((o, Vec::new()));
    }
    o.or_starts(from_env);
    if std::mem::take(&mut o.search_negate) {
        match &mut o.start_search {
            Some(
                StartSearch::Search(q) | StartSearch::SearchBackward(q) | StartSearch::Filter(q),
            ) => q.negate = true,
            None => {
                return Err(
                    "--search-negate needs +/, +?, +&, --search, --search-backward or --filter"
                        .into(),
                );
            }
        }
    }
    if o.start == StartPage::Docs {
        // The docs are the text: no file is read, and they never fit a page.
        o.quit_if_one_page = false;
        return Ok((o, Vec::new()));
    }
    Ok((o, files))
}

/// What `--utf8` says in `$VEDI` and then `args`, the last of them,
/// found where another flag does not parse: an error about that flag
/// is said as this one asks. A flag's value is passed over as `parse`
/// takes it, so `--search --utf8=yes` searches and says nothing here.
pub fn utf8_flag(args: &[OsString], env: &str) -> Option<Utf8> {
    let env: Vec<OsString> = words::split(env)
        .unwrap_or_default()
        .into_iter()
        .map(OsString::from)
        .collect();
    let mut found = None;
    for words in [&env[..], args] {
        let mut i = 0;
        while i < words.len() {
            let a = words[i].to_string_lossy();
            i += 1;
            if a == "--" {
                break;
            }
            let (name, val) = match a.split_once('=') {
                Some((n, v)) => (n, Some(v)),
                None => (&*a, None),
            };
            let valued = match setting::flag_verb(name) {
                Some((_, fixed)) => fixed.is_none(),
                None => value_flag(name).is_some(),
            };
            if !valued {
                continue;
            }
            let Ok(val) = value(name, val, words, &mut i) else {
                break;
            };
            if name == "--utf8" {
                found = val.trim().parse().ok().or(found);
            }
        }
    }
    found
}

/// An integer of at least `min`.
fn int(v: &str, min: i64) -> Option<usize> {
    v.parse::<i64>()
        .ok()
        .filter(|&n| n >= min)
        .and_then(|n| usize::try_from(n).ok())
}

/// The value of flag `name`: after its = in the arg, else the next arg.
fn value<'a>(
    name: &str,
    val: Option<&'a str>,
    args: &'a [OsString],
    i: &mut usize,
) -> Result<Cow<'a, str>, String> {
    match val {
        Some(v) => Ok(Cow::Borrowed(v)),
        None => {
            let v = args
                .get(*i)
                .ok_or_else(|| format!("{name} needs an argument"))?;
            *i += 1;
            Ok(v.to_string_lossy())
        }
    }
}

impl Options {
    /// Lays `args` over `self` and returns the files. `env` is for the
    /// words of `$VEDI`, which may only be flags, and not -h, -v,
    /// --about or --completion.
    fn parse(&mut self, args: &[OsString], env: bool) -> Result<Vec<OsString>, String> {
        let mut files = Vec::new();
        let mut i = 0;
        while i < args.len() {
            // A flag is read as text; a file name keeps its bytes.
            let arg = &args[i];
            let lossy = arg.to_string_lossy();
            let a = &*lossy;
            i += 1;
            let (name, val) = match a.split_once('=') {
                Some((n, v)) => (n, Some(v)),
                None => (a, None),
            };
            if let Some((verb, fixed)) = setting::flag_verb(name) {
                let val = match fixed {
                    Some(_) if val.is_some() => return Err(format!("{name} takes no value")),
                    Some(v) => Cow::Borrowed(v),
                    None => value(name, val, args, &mut i)?,
                };
                self.setting(name, verb.name, &val)?;
                continue;
            }
            if let Some(set) = value_flag(name) {
                if env && name == "--completion" {
                    return Err(format!("{name:?} is not allowed"));
                }
                let val = value(name, val, args, &mut i)?;
                set(self, &val).ok_or_else(|| format!("bad {name} {val:?}"))?;
                continue;
            }
            match a {
                "-S" => self.setting(a, "wrap", "no")?,
                "-F" | "--quit-if-one-page" => self.quit_if_one_page = true,
                "--no-quit-if-one-page" => self.quit_if_one_page = false,
                "--no-clipboard-cmd" => self.clipboard_cmd = CmdFlag::Off,
                "--no-edit-cmd" => self.edit_cmd = CmdFlag::Off,
                "--no-open-link-cmd" => self.open_link_cmd = CmdFlag::Off,
                "--no-open-cmd" => self.open_cmd = CmdFlag::Off,
                "+G" => self.follow = true,
                "--search-negate" => self.search_negate = true,
                LESS_FLAGS if env => self.less_flags = true,
                LESS_FLAGS => return Err(format!("{a} goes before the other flags")),
                _ if a.starts_with("+/") || a.starts_with("+?") || a.starts_with("+&") => {
                    let pattern = &a[2..];
                    if pattern.is_empty() {
                        return Err(format!("{a:?} needs a pattern"));
                    }
                    self.start_search = Some(match a.as_bytes()[1] {
                        b'/' => StartSearch::Search(pattern.into()),
                        b'?' => StartSearch::SearchBackward(pattern.into()),
                        _ => StartSearch::Filter(pattern.into()),
                    });
                }
                _ if a.starts_with('+') => {
                    let line = match a[1..].strip_suffix('%') {
                        Some(p) => int(p, 0).map(StartLine::Percent),
                        None => int(&a[1..], 1).map(StartLine::Line),
                    };
                    self.start_line = Some(line.ok_or_else(|| format!("bad line number {a:?}"))?);
                }
                "-h" | "--help" | "-v" | "--version" | "--about" | "--docs" | "--tutorial"
                    if env =>
                {
                    return Err(format!("{a:?} is not allowed"));
                }
                "-h" | "--help" => self.help = true,
                "-v" | "--version" => self.version = true,
                "--tutorial" => self.start = StartPage::Tutorial,
                "--about" => self.start = StartPage::About,
                // With both, the about page.
                "--docs" if self.start != StartPage::About => self.start = StartPage::Docs,
                "--docs" => {}
                "--secure" => self.secure = true,
                "--index" => self.index = true,
                _ if env && (a == "--" || a == "-" || !a.starts_with('-')) => {
                    return Err(format!("{a:?} is not a flag"));
                }
                "--" => {
                    files.extend_from_slice(&args[i..]);
                    break;
                }
                _ if a.starts_with('-') && a != "-" => {
                    return Err(format!("unknown flag {a:?}"));
                }
                _ => files.push(arg.clone()),
            }
        }
        if self.screen.is_some() && (self.start_line.is_some() || self.follow) {
            return Err("--scrolled-by and --cursor-* cannot be combined with +N or +G".into());
        }
        if self.start_line.is_some() && self.follow {
            return Err("+N and +G cannot be combined".into());
        }
        if self.start_search.is_some()
            && (self.start_line.is_some() || self.follow || self.screen.is_some())
        {
            return Err("+/, +? and +& cannot be combined with another start position".into());
        }
        Ok(files)
    }

    /// Takes the start position out.
    fn take_starts(&mut self) -> Starts {
        (
            self.start_line.take(),
            std::mem::take(&mut self.follow),
            self.screen.take(),
            self.start_search.take(),
            std::mem::take(&mut self.search_negate),
        )
    }

    /// Puts `starts` back unless a start position was set since.
    fn or_starts(&mut self, starts: Starts) {
        if !self.starts() {
            let negate;
            (
                self.start_line,
                self.follow,
                self.screen,
                self.start_search,
                negate,
            ) = starts;
            self.search_negate |= negate;
        }
    }

    /// Whether a start position is set.
    fn starts(&self) -> bool {
        self.start_line.is_some()
            || self.follow
            || self.screen.is_some()
            || self.start_search.is_some()
    }

    /// Keeps the config line `verb val` for flag `flag`, checked now so
    /// a bad flag is reported before a bad file. The error names the
    /// flag in the verb's place and quotes the value, which a flag in
    /// $VEDI or an alias leaves out of sight.
    pub(super) fn setting(&mut self, flag: &str, verb: &str, val: &str) -> Result<(), String> {
        let line = format!("{verb} {val}");
        config::parse_line(&line, &mut config::Config::default()).map_err(|e| {
            match e.strip_prefix(verb) {
                Some(rest) => format!("{flag}{rest}, not {val:?}"),
                None => e,
            }
        })?;
        self.lines.push(line);
        Ok(())
    }
}

/// A start position: the line, +G, the screen, the pattern and
/// --search-negate.
type Starts = (
    Option<StartLine>,
    bool,
    Option<StartScreen>,
    Option<StartSearch>,
    bool,
);

/// The flag that has the rest of the command line read as less's.
const LESS_FLAGS: &str = "--less-flags";

type Set = fn(&mut Options, &str) -> Option<()>;

/// The setter for value flag `name`, as `--flag V` or `--flag=V`;
/// `None` for any other arg. A setter returns `None` for a bad value.
fn value_flag(name: &str) -> Option<Set> {
    fn screen(o: &mut Options) -> &mut StartScreen {
        o.screen.get_or_insert_with(StartScreen::default)
    }
    let set: Set = match name {
        "--scrolled-by" => |o, v| {
            screen(o).scrolled_by = int(v, 0)?;
            Some(())
        },
        "--cursor-row" => |o, v| {
            screen(o).cursor_row = int(v, 1)?;
            Some(())
        },
        "--cursor-col" => |o, v| {
            screen(o).cursor_col = int(v, 1)?;
            Some(())
        },
        "--search" => |o, v| {
            (!v.is_empty()).then_some(())?;
            o.start_search = Some(StartSearch::Search(v.into()));
            Some(())
        },
        "--search-backward" => |o, v| {
            (!v.is_empty()).then_some(())?;
            o.start_search = Some(StartSearch::SearchBackward(v.into()));
            Some(())
        },
        "--filter" => |o, v| {
            (!v.is_empty()).then_some(())?;
            o.start_search = Some(StartSearch::Filter(v.into()));
            Some(())
        },
        "--clipboard-cmd" => |o, v| {
            o.clipboard_cmd = CmdFlag::Cmd(v.to_string());
            Some(())
        },
        "--edit-cmd" => |o, v| {
            o.edit_cmd = CmdFlag::Cmd(v.to_string());
            Some(())
        },
        "--open-link-cmd" => |o, v| {
            o.open_link_cmd = CmdFlag::Cmd(v.to_string());
            Some(())
        },
        "--open-cmd" => |o, v| {
            o.open_cmd = CmdFlag::Cmd(v.to_string());
            Some(())
        },
        "--header" => |o, v| {
            o.lines.push(match int(v, 0)? {
                0 => "pin 0".to_string(),
                n => format!("pin 1-{n}"),
            });
            Some(())
        },
        "--config" => |o, v| {
            o.config = Some(v.into());
            Some(())
        },
        "--completion" => |o, v| {
            completion(v)?;
            o.completion = Some(v.to_string());
            Some(())
        },
        _ => return None,
    };
    Some(set)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::search::Query;

    fn strs(s: &[&str]) -> Vec<String> {
        s.iter().map(|s| s.to_string()).collect()
    }

    fn oss(s: &[&str]) -> Vec<OsString> {
        s.iter().map(OsString::from).collect()
    }

    fn not(pattern: &str) -> Query {
        Query {
            pattern: pattern.into(),
            negate: true,
        }
    }

    fn cmd(s: &str) -> CmdFlag {
        CmdFlag::Cmd(s.to_string())
    }

    fn screen(o: &mut Options, row: usize, col: usize) {
        o.screen = Some(StartScreen {
            cursor_row: row,
            cursor_col: col,
            ..StartScreen::default()
        });
    }

    /// A row: its name, the args (or $VEDI and the args), the change
    /// from the default options, and the files.
    type Case<'a> = (&'a str, &'a [&'a str], fn(&mut Options), &'a [&'a str]);
    type EnvCase<'a> = (
        &'a str,
        &'a str,
        &'a [&'a str],
        fn(&mut Options),
        &'a [&'a str],
    );

    /// An `EnvCase` with $LESS after $VEDI.
    type LessCase<'a> = (
        &'a str,
        &'a str,
        &'a str,
        &'a [&'a str],
        fn(&mut Options),
        &'a [&'a str],
    );

    fn want(set: fn(&mut Options), files: &[&str]) -> Result<(Options, Vec<OsString>), String> {
        let mut o = Options::default();
        set(&mut o);
        Ok((o, oss(files)))
    }

    /// A file name that is not UTF-8 is kept byte for byte, before
    /// and after --.
    #[test]
    fn parse_keeps_file_bytes() {
        use std::os::unix::ffi::OsStringExt;
        let name = OsString::from_vec(vec![b'f', 0xff, b'.', b't', b'x', b't']);
        let args = [
            OsString::from("-S"),
            name.clone(),
            "--".into(),
            name.clone(),
        ];
        let (o, files) = parse(&args, "").unwrap();
        assert_eq!(o.lines, strs(&["wrap no"]));
        assert_eq!(files, [name.clone(), name]);
    }

    #[test]
    fn parse_args() {
        let cases: &[Case] = &[
            ("none", &[], |_| {}, &[]),
            ("file", &["a.txt"], |_| {}, &["a.txt"]),
            (
                "nowrap short",
                &["-S", "a"],
                |o| o.lines = strs(&["wrap no"]),
                &["a"],
            ),
            (
                "nowrap long",
                &["--no-wrap"],
                |o| o.lines = strs(&["wrap no"]),
                &[],
            ),
            ("wrap", &["--wrap"], |o| o.lines = strs(&["wrap yes"]), &[]),
            (
                "last wrap wins",
                &["-S", "--wrap"],
                |o| o.lines = strs(&["wrap no", "wrap yes"]),
                &[],
            ),
            (
                "wrap style word",
                &["--wrap-style", "word"],
                |o| o.lines = strs(&["wrap_style word"]),
                &[],
            ),
            (
                "wrap style char",
                &["--wrap-style=char"],
                |o| o.lines = strs(&["wrap_style char"]),
                &[],
            ),
            (
                "last wrap style wins",
                &["--wrap-style", "word", "--wrap-style", "char"],
                |o| o.lines = strs(&["wrap_style word", "wrap_style char"]),
                &[],
            ),
            (
                "pin a range",
                &["--pin", "5-8"],
                |o| o.lines = strs(&["pin 5-8"]),
                &[],
            ),
            (
                "header pins the first lines",
                &["--header=3"],
                |o| o.lines = strs(&["pin 1-3"]),
                &[],
            ),
            (
                "wrap style leaves wrap",
                &["-S", "--wrap-style", "word"],
                |o| o.lines = strs(&["wrap no", "wrap_style word"]),
                &[],
            ),
            (
                "view style plain",
                &["--view-style", "plain"],
                |o| o.lines = strs(&["view_style plain"]),
                &[],
            ),
            (
                "view style color",
                &["--view-style=color"],
                |o| o.lines = strs(&["view_style color"]),
                &[],
            ),
            (
                "view style raw",
                &["--view-style", "raw"],
                |o| o.lines = strs(&["view_style raw"]),
                &[],
            ),
            ("plus G", &["+G"], |o| o.follow = true, &[]),
            (
                "plus N",
                &["+12", "f"],
                |o| o.start_line = Some(StartLine::Line(12)),
                &["f"],
            ),
            (
                "plus N%",
                &["+50%"],
                |o| o.start_line = Some(StartLine::Percent(50)),
                &[],
            ),
            (
                "plus slash",
                &["+/a b", "f"],
                |o| o.start_search = Some(StartSearch::Search("a b".into())),
                &["f"],
            ),
            (
                "plus ampersand",
                &["+&a=b"],
                |o| o.start_search = Some(StartSearch::Filter("a=b".into())),
                &[],
            ),
            (
                "search",
                &["--search", "+x"],
                |o| o.start_search = Some(StartSearch::Search("+x".into())),
                &[],
            ),
            (
                "plus question",
                &["+?a b"],
                |o| o.start_search = Some(StartSearch::SearchBackward("a b".into())),
                &[],
            ),
            (
                "search backward",
                &["--search-backward=x"],
                |o| o.start_search = Some(StartSearch::SearchBackward("x".into())),
                &[],
            ),
            (
                "negated filter",
                &["--search-negate", "--filter=x"],
                |o| o.start_search = Some(StartSearch::Filter(not("x"))),
                &[],
            ),
            (
                "last start pattern wins",
                &["+/a", "+&b"],
                |o| o.start_search = Some(StartSearch::Filter("b".into())),
                &[],
            ),
            (
                "clipboard cmd",
                &["--clipboard-cmd", "pbcopy"],
                |o| o.clipboard_cmd = cmd("pbcopy"),
                &[],
            ),
            (
                "clipboard cmd eq",
                &["--clipboard-cmd=wl-copy -n"],
                |o| o.clipboard_cmd = cmd("wl-copy -n"),
                &[],
            ),
            (
                "config",
                &["--config", "/tmp/k.conf"],
                |o| o.config = Some("/tmp/k.conf".into()),
                &[],
            ),
            (
                "config eq",
                &["--config=k.conf", "f"],
                |o| o.config = Some("k.conf".into()),
                &["f"],
            ),
            (
                "quit if one page short",
                &["-F"],
                |o| o.quit_if_one_page = true,
                &[],
            ),
            (
                "quit if one page long",
                &["--quit-if-one-page"],
                |o| o.quit_if_one_page = true,
                &[],
            ),
            (
                "no quit if one page",
                &["--no-quit-if-one-page"],
                |_| {},
                &[],
            ),
            (
                "no quit if one page wins",
                &["-F", "--no-quit-if-one-page"],
                |_| {},
                &[],
            ),
            (
                "quit if one page wins",
                &["--no-quit-if-one-page", "-F"],
                |o| o.quit_if_one_page = true,
                &[],
            ),
            ("help", &["-h"], |o| o.help = true, &[]),
            ("version short", &["-v"], |o| o.version = true, &[]),
            ("version long", &["--version"], |o| o.version = true, &[]),
            ("about", &["--about"], |o| o.start = StartPage::About, &[]),
            (
                "about drops the text's",
                &["-F", "+/x", "--search-negate", "--about"],
                |o| o.start = StartPage::About,
                &[],
            ),
            (
                "about comes before a file",
                &["-F", "+G", "--about", "a"],
                |o| {
                    o.start = StartPage::AboutFirst;
                    o.follow = true;
                },
                &["a"],
            ),
            ("index", &["--index", "a"], |o| o.index = true, &["a"]),
            (
                "about alone drops the index",
                &["--index", "--about"],
                |o| o.start = StartPage::About,
                &[],
            ),
            ("docs", &["--docs"], |o| o.start = StartPage::Docs, &[]),
            (
                "docs keeps a start",
                &["-F", "+/x", "--docs"],
                |o| {
                    o.start = StartPage::Docs;
                    o.start_search = Some(StartSearch::Search("x".into()));
                },
                &[],
            ),
            (
                "docs come before a file",
                &["-F", "--docs", "a"],
                |o| {
                    o.start = StartPage::DocsFirst;
                    o.quit_if_one_page = true;
                },
                &["a"],
            ),
            ("dash dash", &["--", "-S"], |_| {}, &["-S"]),
            ("stdin dash", &["-"], |_| {}, &["-"]),
            (
                "scrolled by eq",
                &["--scrolled-by=0"],
                |o| screen(o, 0, 0),
                &[],
            ),
            (
                "cursor",
                &["--cursor-row", "20", "--cursor-col", "5"],
                |o| screen(o, 20, 5),
                &[],
            ),
            (
                "flag after file",
                &["a", "-S"],
                |o| o.lines = strs(&["wrap no"]),
                &["a"],
            ),
            (
                "clipboard cmd empty eq",
                &["--clipboard-cmd="],
                |o| o.clipboard_cmd = cmd(""),
                &[],
            ),
            (
                "no clipboard cmd",
                &["--no-clipboard-cmd"],
                |o| o.clipboard_cmd = CmdFlag::Off,
                &[],
            ),
            (
                "no clipboard cmd wins",
                &["--clipboard-cmd", "pbcopy", "--no-clipboard-cmd"],
                |o| o.clipboard_cmd = CmdFlag::Off,
                &[],
            ),
            (
                "clipboard cmd wins",
                &["--no-clipboard-cmd", "--clipboard-cmd=pbcopy"],
                |o| o.clipboard_cmd = cmd("pbcopy"),
                &[],
            ),
            (
                "auto reload",
                &["--auto-reload"],
                |o| o.lines = strs(&["auto_reload yes"]),
                &[],
            ),
            (
                "no auto reload",
                &["--no-auto-reload", "f"],
                |o| o.lines = strs(&["auto_reload no"]),
                &["f"],
            ),
            (
                "last auto reload wins",
                &["--no-auto-reload", "--auto-reload"],
                |o| o.lines = strs(&["auto_reload no", "auto_reload yes"]),
                &[],
            ),
            (
                "tab width",
                &["--tab-width", "4", "f"],
                |o| o.lines = strs(&["tab_width 4"]),
                &["f"],
            ),
            (
                "tab width eq",
                &["--tab-width=2"],
                |o| o.lines = strs(&["tab_width 2"]),
                &[],
            ),
            (
                "rows below",
                &["-F", "--one-page-rows-below", "2"],
                |o| (o.quit_if_one_page, o.lines) = (true, strs(&["one_page_rows_below 2"])),
                &[],
            ),
            (
                "rows below eq",
                &["--one-page-rows-below=3"],
                |o| o.lines = strs(&["one_page_rows_below 3"]),
                &[],
            ),
            (
                "open cmd",
                &["--open-cmd", "bat --color=always %s", "f"],
                |o| o.open_cmd = cmd("bat --color=always %s"),
                &["f"],
            ),
            (
                "open cmd eq",
                &["--open-cmd=cat %s"],
                |o| o.open_cmd = cmd("cat %s"),
                &[],
            ),
            (
                "no open cmd",
                &["--no-open-cmd", "f"],
                |o| o.open_cmd = CmdFlag::Off,
                &["f"],
            ),
            (
                "no open cmd wins",
                &["--open-cmd=bat %s", "--no-open-cmd"],
                |o| o.open_cmd = CmdFlag::Off,
                &[],
            ),
            (
                "edit cmd",
                &["--edit-cmd", "vim +%l %s"],
                |o| o.edit_cmd = cmd("vim +%l %s"),
                &[],
            ),
            (
                "open link cmd",
                &["--open-link-cmd", "rex open"],
                |o| o.open_link_cmd = cmd("rex open"),
                &[],
            ),
            (
                "no open link cmd wins",
                &["--open-link-cmd=x", "--no-open-link-cmd"],
                |o| o.open_link_cmd = CmdFlag::Off,
                &[],
            ),
            (
                "no edit cmd wins",
                &["--edit-cmd=vim", "--no-edit-cmd"],
                |o| o.edit_cmd = CmdFlag::Off,
                &[],
            ),
            (
                "completion",
                &["--completion", "bash"],
                |o| o.completion = Some("bash".into()),
                &[],
            ),
            (
                "completion eq",
                &["--completion=fish"],
                |o| o.completion = Some("fish".into()),
                &[],
            ),
            (
                "edge markers",
                &["--edge-markers"],
                |o| o.lines = strs(&["edge_markers yes"]),
                &[],
            ),
            (
                "no edge markers",
                &["--no-edge-markers"],
                |o| o.lines = strs(&["edge_markers no"]),
                &[],
            ),
            (
                "file separators",
                &["--file-separators"],
                |o| o.lines = strs(&["file_separators yes"]),
                &[],
            ),
            (
                "no file separators",
                &["--no-file-separators"],
                |o| o.lines = strs(&["file_separators no"]),
                &[],
            ),
            (
                "status line",
                &["--status-line"],
                |o| o.lines = strs(&["status_line yes"]),
                &[],
            ),
            (
                "no status line",
                &["--no-status-line"],
                |o| o.lines = strs(&["status_line no"]),
                &[],
            ),
        ];
        for &(name, args, set, files) in cases {
            assert_eq!(parse(&oss(args), ""), want(set, files), "{name}");
        }
    }

    #[test]
    fn parse_args_rejects() {
        let cases: &[(&str, &[&str])] = &[
            ("old nowrap spelling", &["--nowrap"]),
            ("missing wrap style", &["--wrap-style"]),
            ("bad wrap style", &["--wrap-style", "yes"]),
            ("missing view style", &["--view-style"]),
            ("bad view style", &["--view-style", "yes"]),
            ("missing config", &["--config"]),
            ("bad line", &["+0"]),
            ("bad line text", &["+abc"]),
            ("missing cmd", &["--clipboard-cmd"]),
            ("unknown flag", &["--bogus"]),
            ("less flags after a flag", &["-S", "--less-flags"]),
            ("less flags after a file", &["f", "--less-flags"]),
            ("bad scrolled by", &["--scrolled-by", "-1"]),
            ("bad cursor row", &["--cursor-row", "0"]),
            (
                "screen conflicts with plus N",
                &["+5", "--scrolled-by", "0"],
            ),
            ("screen conflicts with plus G", &["--cursor-row", "1", "+G"]),
            ("plus G conflicts with plus N", &["+G", "+5"]),
            ("plus slash conflicts with plus N", &["+/a", "+5"]),
            ("plus ampersand conflicts with plus G", &["+G", "+&a"]),
            (
                "search conflicts with screen",
                &["--search=a", "--cursor-row=1"],
            ),
            ("empty plus slash", &["+/"]),
            ("empty filter", &["--filter="]),
            ("missing search", &["--search"]),
            ("negate without a pattern", &["--search-negate"]),
            ("missing rows below", &["--one-page-rows-below"]),
            ("bad rows below", &["--one-page-rows-below", "0"]),
            ("missing tab width", &["--tab-width"]),
            ("bad tab width", &["--tab-width", "0"]),
            ("bad tab width text", &["--tab-width", "four"]),
            ("tab width past a row", &["--tab-width", "65536"]),
            ("missing open cmd", &["--open-cmd"]),
            ("bad completion", &["--completion", "tcsh"]),
            ("missing completion", &["--completion"]),
            ("wrap with value", &["--wrap=yes"]),
            ("no before a value flag", &["--no-tab-width"]),
            ("config spelling", &["--wrap_style", "word"]),
            ("empty tab width", &["--tab-width="]),
            ("tab width with a space", &["--tab-width", "4 5"]),
            ("bad view style eq", &["--view-style=bold"]),
            ("bad rows below eq", &["--one-page-rows-below=0"]),
            ("pin from line 0", &["--pin", "0-3"]),
            ("pin an open range", &["--pin", "5-"]),
            ("bad header", &["--header", "-1"]),
        ];
        for &(name, args) in cases {
            let got = parse(&oss(args), "");
            assert!(got.is_err(), "{name}: {got:?}, want an error");
        }
    }

    /// A setting flag's error is the config line's, naming the flag
    /// where the line names the verb.
    #[test]
    fn flag_errors_name_the_flag() {
        let cases: &[(&str, &[&str], &str)] = &[
            (
                "tutorial with a file",
                &["--tutorial", "jobs"],
                "--tutorial takes no files",
            ),
            (
                "bad tab width",
                &["--tab-width", "0"],
                "--tab-width takes a number from 1 to 65535, not \"0\"",
            ),
            (
                "empty tab width",
                &["--tab-width="],
                "--tab-width takes a number from 1 to 65535, not \"\"",
            ),
            (
                "bad wrap style",
                &["--wrap-style", "yes"],
                "--wrap-style takes char or word, not \"yes\"",
            ),
            (
                "bad view style",
                &["--view-style=bold"],
                "--view-style takes color, plain or raw, not \"bold\"",
            ),
            (
                "bad rows below",
                &["--one-page-rows-below", "0"],
                "--one-page-rows-below takes a number from 1 to 65535, not \"0\"",
            ),
            (
                "bad pin",
                &["--pin", "5:8"],
                "--pin takes a line, lines such as 5-8, or 0 for none, not \"5:8\"",
            ),
            (
                "value with a space",
                &["--tab-width", "4 5"],
                "--tab-width takes a number from 1 to 65535, not \"4 5\"",
            ),
            ("wrap with value", &["--wrap=yes"], "--wrap takes no value"),
            (
                "missing value",
                &["--wrap-style"],
                "--wrap-style needs an argument",
            ),
        ];
        for &(name, args, want) in cases {
            assert_eq!(parse(&oss(args), ""), Err(want.to_string()), "{name}");
        }
    }

    /// VEDI holds flags, split as a shell would; the command line is
    /// parsed after it, so it wins.
    #[test]
    fn parse_env() {
        let cases: &[EnvCase] = &[
            (
                "flags",
                "-F -S",
                &["f"],
                |o| (o.quit_if_one_page, o.lines) = (true, strs(&["wrap no"])),
                &["f"],
            ),
            ("blank", " \t ", &[], |_| {}, &[]),
            (
                "arg wins",
                "-S --tab-width 4",
                &["--wrap", "--tab-width=2"],
                |o| o.lines = strs(&["wrap no", "tab_width 4", "wrap yes", "tab_width 2"]),
                &[],
            ),
            (
                "no quit if one page beats env",
                "-F",
                &["--no-quit-if-one-page", "f"],
                |_| {},
                &["f"],
            ),
            (
                "no open cmd beats env",
                "--open-cmd 'bat %s'",
                &["--no-open-cmd"],
                |o| o.open_cmd = CmdFlag::Off,
                &[],
            ),
            (
                "no clipboard cmd beats env",
                "--clipboard-cmd pbcopy",
                &["--no-clipboard-cmd"],
                |o| o.clipboard_cmd = CmdFlag::Off,
                &[],
            ),
            (
                "start pattern in env",
                "'+/a b' --search-negate",
                &[],
                |o| o.start_search = Some(StartSearch::Search(not("a b"))),
                &[],
            ),
            (
                "plus N beats a start pattern in env",
                "+/a --search-negate",
                &["+3"],
                |o| o.start_line = Some(StartLine::Line(3)),
                &[],
            ),
            (
                "start pattern beats plus G in env",
                "+G",
                &["+&a"],
                |o| o.start_search = Some(StartSearch::Filter("a".into())),
                &[],
            ),
            (
                "negate joins a start pattern in env",
                "+/a",
                &["--search-negate"],
                |o| o.start_search = Some(StartSearch::Search(not("a"))),
                &[],
            ),
            (
                "single quotes",
                "--clipboard-cmd 'xclip -selection clipboard'",
                &[],
                |o| o.clipboard_cmd = cmd("xclip -selection clipboard"),
                &[],
            ),
            (
                "double quotes",
                r#"--clipboard-cmd "sh -c 'cat >f'""#,
                &[],
                |o| o.clipboard_cmd = cmd("sh -c 'cat >f'"),
                &[],
            ),
            (
                "quotes join",
                r#"--clipboard-cmd="wl-copy -n""#,
                &[],
                |o| o.clipboard_cmd = cmd("wl-copy -n"),
                &[],
            ),
            (
                "backslash",
                r"--config my\ vedi.conf",
                &[],
                |o| o.config = Some("my vedi.conf".into()),
                &[],
            ),
            (
                "backslash in double quotes",
                r#"--clipboard-cmd "a \"b\" \\ \c""#,
                &[],
                |o| o.clipboard_cmd = cmd(r#"a "b" \ \c"#),
                &[],
            ),
            (
                "backslash in single quotes",
                r"--clipboard-cmd 'a\b'",
                &[],
                |o| o.clipboard_cmd = cmd(r"a\b"),
                &[],
            ),
            (
                "empty quotes",
                "--clipboard-cmd ''",
                &["f"],
                |o| o.clipboard_cmd = cmd(""),
                &["f"],
            ),
            (
                "open cmd",
                "-F --open-cmd 'bat --color=always --paging=never %s'",
                &[],
                |o| {
                    (o.quit_if_one_page, o.open_cmd) =
                        (true, cmd("bat --color=always --paging=never %s"))
                },
                &[],
            ),
            ("plus G", "+G", &[], |o| o.follow = true, &[]),
            (
                "plus N beats plus G",
                "+G",
                &["+5"],
                |o| o.start_line = Some(StartLine::Line(5)),
                &[],
            ),
            (
                "plus G beats plus N",
                "+5",
                &["+G"],
                |o| o.follow = true,
                &[],
            ),
            (
                "screen beats plus G",
                "+G",
                &["--cursor-row", "2"],
                |o| screen(o, 2, 0),
                &[],
            ),
            (
                "plus N beats screen",
                "--scrolled-by 1",
                &["+3"],
                |o| o.start_line = Some(StartLine::Line(3)),
                &[],
            ),
            (
                "screen replaces screen",
                "--scrolled-by 1",
                &["--cursor-row", "2"],
                |o| screen(o, 2, 0),
                &[],
            ),
        ];
        for &(name, env, args, set, files) in cases {
            assert_eq!(parse(&oss(args), env), want(set, files), "{name}");
        }
    }

    /// With --less-flags first, or in VEDI, the command line is
    /// less's; VEDI still holds vedi's flags, and wins over LESS.
    #[test]
    fn parse_less_flags() {
        let less = |o: &mut Options| o.less_flags = true;
        let cases: &[LessCase] = &[
            (
                "first arg",
                "",
                "",
                &["--less-flags", "-SK", "f"],
                |o| o.lines = strs(&["wrap no"]),
                &["f"],
            ),
            ("alone", "", "", &["--less-flags"], |_| {}, &[]),
            (
                "docs alone are vedi's",
                "--less-flags",
                "",
                &["--docs"],
                |o| o.start = StartPage::Docs,
                &[],
            ),
            (
                "in VEDI",
                "--less-flags",
                "",
                &["-N", "f"],
                |o| o.lines = strs(&["line_numbers yes"]),
                &["f"],
            ),
            (
                "in VEDI and first",
                "--less-flags",
                "",
                &["--less-flags", "-N"],
                |o| o.lines = strs(&["line_numbers yes"]),
                &[],
            ),
            (
                "LESS, then VEDI, then the args",
                "--less-flags --tab-width 2 --no-wrap",
                "-x4 -N",
                &["-+S"],
                |o| {
                    o.lines = strs(&[
                        "tab_stops none",
                        "tab_width 4",
                        "line_numbers yes",
                        "tab_width 2",
                        "wrap no",
                        "wrap yes",
                    ])
                },
                &[],
            ),
            (
                "VEDI turns off what LESS turns on",
                "--no-quit-if-one-page",
                "-F",
                &["--less-flags"],
                |_| {},
                &[],
            ),
            (
                "a start in VEDI replaces one in LESS",
                "+5",
                "+G",
                &["--less-flags"],
                |o| o.start_line = Some(StartLine::Line(5)),
                &[],
            ),
            (
                "a start in LESS stands without one after",
                "-S",
                "+G",
                &["--less-flags"],
                |o| (o.follow, o.lines) = (true, strs(&["wrap no"])),
                &[],
            ),
            (
                "a start in the args replaces one in VEDI",
                "+5",
                "",
                &["--less-flags", "+G"],
                |o| o.follow = true,
                &[],
            ),
        ];
        for &(name, env, less_env, args, set, files) in cases {
            let want = want(set, files).map(|(mut o, f)| {
                less(&mut o);
                (o, f)
            });
            let got = parse_invoked(&oss(args), env, less_env, false);
            assert_eq!(got, want, "{name}");
        }
        // Without the flag LESS is not read, unless run by the less name.
        assert_eq!(
            parse_invoked(&oss(&["f"]), "", "-S", false),
            want(|_| {}, &["f"])
        );
        let (o, files) = parse_invoked(&oss(&["-K", "f"]), "", "-S", true).unwrap();
        assert_eq!((o.lines, files), (strs(&["wrap no"]), oss(&["f"])));
        assert_eq!(
            parse_invoked(&oss(&["--less-flags"]), "--bogus", "", false),
            Err("VEDI: unknown flag \"--bogus\"".to_string())
        );
    }

    /// VEDI takes flags only, and its errors name it.
    #[test]
    fn parse_env_rejects() {
        for (name, env, want) in [
            ("file", "-S a.txt", r#"VEDI: "a.txt" is not a flag"#),
            ("stdin dash", "-", r#"VEDI: "-" is not a flag"#),
            ("dash dash", "-- -S", r#"VEDI: "--" is not a flag"#),
            ("help", "-h", r#"VEDI: "-h" is not allowed"#),
            (
                "version",
                "--version",
                r#"VEDI: "--version" is not allowed"#,
            ),
            ("about", "--about", r#"VEDI: "--about" is not allowed"#),
            ("docs", "--docs", r#"VEDI: "--docs" is not allowed"#),
            (
                "completion",
                "--completion bash",
                r#"VEDI: "--completion" is not allowed"#,
            ),
            ("unknown flag", "--bogus", r#"VEDI: unknown flag "--bogus""#),
            (
                "bad value",
                "--tab-width 0",
                "VEDI: --tab-width takes a number from 1 to 65535, not \"0\"",
            ),
            (
                "yes no with value",
                "--wrap=yes",
                "VEDI: --wrap takes no value",
            ),
            (
                "missing value",
                "--tab-width",
                "VEDI: --tab-width needs an argument",
            ),
            ("conflict", "+G +5", "VEDI: +N and +G cannot be combined"),
            (
                "open single quote",
                "--clipboard-cmd 'pbcopy",
                "VEDI: unclosed '",
            ),
            (
                "open double quote",
                r#"--clipboard-cmd "pbcopy"#,
                r#"VEDI: unclosed ""#,
            ),
            ("trailing backslash", r"-S \", r"VEDI: trailing \"),
        ] {
            assert_eq!(parse(&oss(&["f"]), env), Err(want.to_string()), "{name}");
        }
    }
}
