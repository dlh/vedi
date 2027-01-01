//! vedi.conf: one directive per line, kitty style.

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use glob::Pattern;

use crate::input::action::Command;
use crate::input::bindings::Maps;
use crate::input::key::Key;
use crate::input::keymap::{Binding, Keymap, Scope, Scopes};
use crate::input::setting::{self, Settings};
use crate::sys::{self, words};
use crate::view::style::Element;

/// What a file sets.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Config {
    pub maps: Maps,
    /// Copy pipes to this, not OSC 52.
    pub clipboard_cmd: Option<String>,
    /// `v` runs this argv, %s the file and %l the line, not $VISUAL.
    pub edit_cmd: Option<Vec<String>>,
    /// `o` runs this argv on a link, %s its address, not the system's
    /// program.
    pub open_link_cmd: Option<Vec<String>>,
    /// open_cmd lines, in order.
    pub open_cmds: Vec<OpenCmd>,
    /// vedi run by one of these names takes less's flags; `None` for
    /// `LESS_NAMES`.
    pub less_names: Option<Vec<String>>,
    /// The setting lines laid over the defaults, later lines winning.
    pub settings: Settings,
}

/// The names `less_names` has by default.
pub const LESS_NAMES: &[&str] = &["vediless", "less"];

/// An open_cmd line: the files `names` takes are read by running
/// `argv`, %s the name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OpenCmd {
    pub names: Names,
    pub argv: Vec<String>,
    /// `--highlight`: the files are read as they are, and take only
    /// the colors of what `argv` prints.
    pub highlight: bool,
    /// `--no-raw`: `O` has no step without a command for the files.
    pub no_raw: bool,
}

/// The files an open_cmd line is for, by base name, both sides
/// lowercased.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Names {
    /// The fallback: every file, after the pattern lines matching it.
    Rest,
    Matching(Vec<Pattern>),
    /// `--no-fallback`: a file it matches skips the `Rest` lines.
    NoFallback(Vec<Pattern>),
}

/// A bad line of a file named `name`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ConfigError {
    pub name: String,
    pub line: usize,
    pub msg: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{}: {}", self.name, self.line, self.msg)
    }
}

impl std::error::Error for ConfigError {}

#[derive(Debug)]
pub enum LoadError {
    NotFound(io::Error),
    Io(io::Error),
    Parse(ConfigError),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            LoadError::NotFound(e) | LoadError::Io(e) => write!(f, "{e}"),
            LoadError::Parse(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for LoadError {}

impl Config {
    /// The lines for `name`, in the order `O` steps: those with a
    /// matching pattern first.
    pub fn open_cmds_for(&self, name: &str) -> Vec<&OpenCmd> {
        // Both sides lowercased: the glob crate folds ASCII only.
        let base = Path::new(name)
            .file_name()
            .map_or(name.into(), |b| b.to_string_lossy())
            .to_lowercase();
        let (mut matched, mut plain, mut fallback) = (Vec::new(), Vec::new(), true);
        for o in &self.open_cmds {
            match &o.names {
                Names::Rest => plain.push(o),
                Names::Matching(ps) if ps.iter().any(|p| p.matches(&base)) => matched.push(o),
                Names::NoFallback(ps) if ps.iter().any(|p| p.matches(&base)) => {
                    matched.push(o);
                    fallback = false;
                }
                Names::Matching(_) | Names::NoFallback(_) => {}
            }
        }
        if fallback {
            matched.append(&mut plain);
        }
        matched
    }

    /// The bindings it makes.
    pub fn keymap(&self) -> Keymap {
        self.maps.keymap(self.settings.keys)
    }
}

/// Applies `src` line by line.
pub fn parse(name: &str, src: &str) -> Result<Config, ConfigError> {
    let mut c = Config::default();
    apply(name, src, None, &mut c, &mut Includes::default())?;
    Ok(c)
}

/// What include lines need beyond the line.
#[derive(Default)]
struct Includes {
    /// What a leading ~ stands for.
    home: Option<PathBuf>,
    /// The files being applied, which an include of one would loop
    /// through.
    open: Vec<PathBuf>,
    /// Whether only regular files are read, as in secure mode.
    regular: bool,
}

/// Applies `src`, the file `name`, to `c` line by line. An include line
/// applies the file it names, after a leading ~ or relative to `dir`;
/// with no `dir` there is no file to be relative to, and it is refused.
fn apply(
    name: &str,
    src: &str,
    dir: Option<&Path>,
    c: &mut Config,
    inc: &mut Includes,
) -> Result<(), ConfigError> {
    for (i, line) in src.split('\n').enumerate() {
        let at = |msg| ConfigError {
            name: name.to_string(),
            line: i + 1,
            msg,
        };
        let line = line.trim();
        let Some(file) = line
            .strip_prefix("include")
            .filter(|r| r.is_empty() || r.starts_with(char::is_whitespace))
        else {
            parse_line(line, c).map_err(at)?;
            continue;
        };
        let file = file.trim();
        if file.is_empty() {
            return Err(at("include takes a file name".into()));
        }
        let Some(dir) = dir else {
            return Err(at("include needs a config file to be relative to".into()));
        };
        let path = words::expand(inc.home.as_deref(), file)
            .map_err(|e| at(format!("include {file}: {e}")))?;
        let path = dir.join(path);
        let real = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if inc.open.contains(&real) {
            return Err(at(format!("include {file}: includes itself")));
        }
        let src = read(&path, inc.regular).map_err(|e| at(format!("include {file}: {e}")))?;
        apply_file(&path, &src, c, inc)?;
    }
    Ok(())
}

/// Applies the file at `path`, which holds `src`.
fn apply_file(
    path: &Path,
    src: &[u8],
    c: &mut Config,
    inc: &mut Includes,
) -> Result<(), ConfigError> {
    inc.open
        .push(fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()));
    let name = path.display().to_string();
    let dir = path.parent().unwrap_or(Path::new(""));
    apply(&name, &String::from_utf8_lossy(src), Some(dir), c, inc)?;
    inc.open.pop();
    Ok(())
}

/// Applies one line to `c` and names its verb: `None` for a blank line
/// or a comment. The error has no file position.
pub fn parse_line<'a>(line: &'a str, c: &mut Config) -> Result<Option<&'a str>, String> {
    let f: Vec<&str> = line.split_whitespace().collect();
    let Some(&verb) = f.first() else {
        return Ok(None);
    };
    if verb.starts_with('#') {
        return Ok(None);
    }
    let rest = line.trim()[verb.len()..].trim();
    // The one word after the verb; "" for none or several.
    let arg = match f[..] {
        [_, arg] => arg,
        _ => "",
    };
    if let Some(v) = setting::verb(verb)
        && let Some(f) = &v.field
    {
        v.check(arg)?;
        (f.set)(&mut c.settings, arg).expect("checked");
        return Ok(Some(verb));
    }
    match verb {
        "map" => {
            let (scopes, f) = Scopes::parse(verb, &f[1..])?;
            if f.len() != 2 && !(f.len() > 2 && f[1] == "cycle") {
                return Err("map takes a key and an action".to_string());
            }
            let key: Key = f[0].parse().map_err(|e| format!("{e}"))?;
            let cmd = Command::parse_binding(&f[1..].join(" ")).map_err(|e| format!("{e}"))?;
            scopes.admits(key, cmd.as_ref())?;
            for scope in scopes.or(&[Scope::default()]) {
                c.maps.lines.push(Binding {
                    key,
                    scope,
                    cmd: cmd.clone(),
                });
            }
        }
        "color" => {
            let [_, name, _, ..] = f[..] else {
                return Err("color takes an element and a style".to_string());
            };
            let e: Element = name
                .parse()
                .map_err(|()| format!("unknown element {name:?}"))?;
            c.settings.theme[e] = f[2..].join(" ").parse()?;
            c.settings.colored[e as usize] = true;
        }
        "clear_all_shortcuts" => {
            let (scopes, rest) = Scopes::parse(verb, &f[1..])?;
            if !rest.is_empty() {
                return Err("clear_all_shortcuts takes only flags".to_string());
            }
            let scopes = scopes.or(&[Scope::View(None), Scope::Prompt(None)]);
            let m = scopes.into_iter().fold(c.keymap(), |m, s| m.clear(s));
            c.maps.base = Some(m);
            c.maps.lines.clear();
            // Its maps are now in the base, cleared or kept.
            c.settings.keys = "default";
        }
        "clipboard_cmd" => {
            if rest.is_empty() {
                return Err("clipboard_cmd takes a command".to_string());
            }
            c.clipboard_cmd = Some(rest.to_string());
        }
        "edit_cmd" => {
            let argv = words::split(rest).map_err(|e| format!("edit_cmd: {e}"))?;
            if argv.is_empty() {
                return Err("edit_cmd takes a command".to_string());
            }
            c.edit_cmd = Some(argv);
        }
        "open_link_cmd" => {
            let argv = words::split(rest).map_err(|e| format!("open_link_cmd: {e}"))?;
            if argv.is_empty() {
                return Err("open_link_cmd takes a command".to_string());
            }
            c.open_link_cmd = Some(argv);
        }
        "open_cmd" => c.open_cmds.push(parse_open_cmd(rest)?),
        "less_names" => {
            let names: Vec<String> = rest.split_whitespace().map(String::from).collect();
            if names.is_empty() || names.iter().any(|n| n.contains('/')) {
                return Err("less_names takes file names".to_string());
            }
            c.less_names = Some(names);
        }
        "menu_buttons" => c.settings.menu_buttons = setting::buttons(rest)?,
        "status_format" => c.settings.status_format = setting::status_format(rest)?,
        _ => return Err(format!("unknown verb {verb:?}")),
    }
    Ok(Some(verb))
}

/// What follows open_cmd: `--highlight`, `--no-fallback` and
/// `--no-raw`, any of them, in any order; a pattern, when the next
/// word has a glob character or a brace choice, which `--no-fallback`
/// must have; then the command.
fn parse_open_cmd(s: &str) -> Result<OpenCmd, String> {
    let mut argv = words::split(s).map_err(|e| format!("open_cmd: {e}"))?;
    let (mut no_fallback, mut highlight, mut no_raw) = (false, false, false);
    loop {
        match argv.first().map(String::as_str) {
            Some("--no-fallback") if !no_fallback => no_fallback = true,
            Some("--highlight") if !highlight => highlight = true,
            Some("--no-raw") if !no_raw => no_raw = true,
            _ => break,
        }
        argv.remove(0);
    }
    let mut names = Names::Rest;
    if argv.first().is_some_and(|w| w.len() > MAX_PATTERN) {
        return Err("open_cmd: first word is too long".to_string());
    }
    let alts = match argv.first().map(|w| (w, expand_braces(w))) {
        Some((w, None)) => return Err(format!("open_cmd: too many alternatives in {w}")),
        Some((_, alts)) => alts,
        None => None,
    };
    if let Some(alts) = alts.filter(|a| a.len() > 1 || a[0].contains(['*', '?', '['])) {
        let first = argv.remove(0);
        let ps = alts
            .iter()
            .map(|a| Pattern::new(&a.to_lowercase()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| format!("open_cmd: bad pattern {first}"))?;
        names = if no_fallback {
            Names::NoFallback(ps)
        } else {
            Names::Matching(ps)
        };
    } else if no_fallback {
        return Err("open_cmd: --no-fallback takes a pattern".to_string());
    }
    if argv.is_empty() {
        return Err("open_cmd takes a command".to_string());
    }
    Ok(OpenCmd {
        names,
        argv,
        highlight,
        no_raw,
    })
}

/// The most alternatives a pattern's brace choices may make.
const MAX_ALTERNATIVES: usize = 256;

/// The longest first word open_cmd scans for a pattern: each unmatched `{`
/// or `[` rescans the rest of the word, which costs time squared. A path
/// can be no longer.
const MAX_PATTERN: usize = 4096;

/// The index of the `]` closing a character class opened at `open`, if any.
fn class_end(b: &[u8], open: usize) -> Option<usize> {
    let from = open + if b.get(open + 1) == Some(&b'!') { 2 } else { 1 };
    // A `]` first is a member of the class.
    (from + 1..b.len()).find(|&j| b[j] == b']')
}

/// `w` with its first brace choice `{a,b}` replaced by each alternative in
/// turn, as a shell does, nested choices too. Braces inside a `[...]` class
/// are ordinary, and so is a brace with no comma. `None` past
/// `MAX_ALTERNATIVES`.
fn expand_braces(w: &str) -> Option<Vec<String>> {
    expand(w, &mut (MAX_ALTERNATIVES - 1))
}

/// `expand_braces`, `budget` the alternatives still allowed beyond the one
/// every pattern makes. Each choice expanded takes its extra alternatives
/// (its commas) before descending, so the results can never pass the cap and
/// recursion is at most `MAX_ALTERNATIVES` deep.
fn expand(w: &str, budget: &mut usize) -> Option<Vec<String>> {
    let b = w.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'[' => i = class_end(b, i).unwrap_or(i),
            b'{' => {
                let (mut depth, mut commas, mut end) = (0, Vec::new(), None);
                let mut j = i;
                while j < b.len() {
                    match b[j] {
                        b'[' => j = class_end(b, j).unwrap_or(j),
                        b'{' => depth += 1,
                        b'}' => {
                            depth -= 1;
                            if depth == 0 {
                                end = Some(j);
                                break;
                            }
                        }
                        b',' if depth == 1 => commas.push(j),
                        _ => {}
                    }
                    j += 1;
                }
                if let Some(end) = end.filter(|_| !commas.is_empty()) {
                    *budget = budget.checked_sub(commas.len())?;
                    let (head, tail) = (&w[..i], &w[end + 1..]);
                    let mut starts = vec![i + 1];
                    starts.extend(commas.iter().map(|c| c + 1));
                    let mut stops = commas;
                    stops.push(end);
                    let mut out = Vec::new();
                    for (a, z) in starts.into_iter().zip(stops) {
                        out.extend(expand(&format!("{head}{}{tail}", &w[a..z]), budget)?);
                    }
                    return Some(out);
                }
            }
            _ => {}
        }
        i += 1;
    }
    Some(vec![w.to_string()])
}

/// Where the file is looked for: $XDG_CONFIG_HOME/vedi/vedi.conf, else
/// ~/.config/vedi/vedi.conf. Empty when there is no home directory. A
/// relative directory is none, as the XDG specification has it.
pub fn path() -> PathBuf {
    path_in(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
    )
}

fn path_in(xdg: Option<OsString>, home: Option<OsString>) -> PathBuf {
    let dir = match (sys::env_dir(xdg), sys::env_dir(home)) {
        (Some(xdg), _) => xdg,
        (None, Some(home)) => home.join(".config"),
        (None, None) => return PathBuf::new(),
    };
    dir.join("vedi").join("vedi.conf")
}

/// Reads and parses the file at `path`; an empty path is an empty
/// config. With `secure`, it and the files it includes are read only
/// when regular files.
pub fn load(path: &Path, secure: bool) -> Result<Config, LoadError> {
    load_in(path, sys::env_dir(std::env::var_os("HOME")), secure)
}

/// The bytes of the file at `path`. With `regular`, of a regular file
/// alone: in secure mode another user names the file, and a FIFO or a
/// device would be read without end.
fn read(path: &Path, regular: bool) -> io::Result<Vec<u8>> {
    match regular {
        true => sys::read_regular(path),
        false => fs::read(path),
    }
}

/// `load`, with `home` for a leading ~.
fn load_in(path: &Path, home: Option<PathBuf>, secure: bool) -> Result<Config, LoadError> {
    if path.as_os_str().is_empty() {
        return Ok(Config::default());
    }
    let src = read(path, secure).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => LoadError::NotFound(e),
        _ => LoadError::Io(e),
    })?;
    let mut c = Config::default();
    let mut inc = Includes {
        home,
        open: Vec::new(),
        regular: secure,
    };
    apply_file(path, &src, &mut c, &mut inc).map_err(LoadError::Parse)?;
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::bindings::default_keymap;
    use crate::input::help::{Row, Section};
    use crate::input::key::{KeyCode, Mods};
    use crate::input::keymap::DEFAULTS;
    use crate::input::keymap::{Prompt, View};
    use crate::input::setting::DefaultColors;
    use crate::text::ansi::ViewStyle;
    use crate::view::layout::{Mode, WrapStyle};
    use crate::view::style::{Color, Style, Theme};

    fn key(name: &str) -> Key {
        name.parse().unwrap()
    }

    fn cmd(name: &str) -> Option<Command> {
        Command::parse_binding(name).unwrap()
    }

    fn bind(k: &str, c: &str) -> Binding {
        Binding {
            key: key(k),
            scope: Scope::default(),
            cmd: cmd(c),
        }
    }

    fn parse_err(src: &str) -> String {
        parse("vedi.conf", src).unwrap_err().to_string()
    }

    fn strings(s: &[&str]) -> Vec<String> {
        s.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parse_keys() {
        let src = "# vim\n\nmap h left\n\tmap  L\tselect_right \nmap ? none\r\nmap Alt+w cycle wrap_style\nmap T cycle  tab_width 04 8\n";
        let c = parse("vedi.conf", src).unwrap();
        assert_eq!(
            c.maps.lines,
            [
                Binding {
                    key: Key::new(KeyCode::Char('h'), Mods::NONE),
                    scope: Scope::default(),
                    cmd: cmd("left")
                },
                Binding {
                    key: Key::new(KeyCode::Char('L'), Mods::NONE),
                    scope: Scope::default(),
                    cmd: cmd("select_right")
                },
                Binding {
                    key: Key::new(KeyCode::Char('?'), Mods::NONE),
                    scope: Scope::default(),
                    cmd: None
                },
                Binding {
                    key: Key::new(KeyCode::Char('w'), Mods::ALT),
                    scope: Scope::default(),
                    cmd: cmd("cycle wrap_style")
                },
                Binding {
                    key: Key::new(KeyCode::Char('T'), Mods::NONE),
                    scope: Scope::default(),
                    cmd: cmd("cycle tab_width 4 8")
                },
            ]
        );
        assert_eq!(parse("empty", ""), Ok(Config::default()));
        let cycle = format!("vedi.conf:1: {}", "cycle".parse::<Command>().unwrap_err());
        let bad = [
            (
                "map h left\nbind j down\n",
                r#"vedi.conf:2: unknown verb "bind""#,
            ),
            (
                "clear_all_shortcuts yes\n",
                "vedi.conf:1: clear_all_shortcuts takes only flags",
            ),
            (
                "clear_all_shortcuts --text yes\n",
                "vedi.conf:1: clear_all_shortcuts takes only flags",
            ),
            (
                "clear_all_shortcuts --view\n",
                "vedi.conf:1: unknown clear_all_shortcuts flag --view",
            ),
            ("map h\n", "vedi.conf:1: map takes a key and an action"),
            (
                "map h left now\n",
                "vedi.conf:1: map takes a key and an action",
            ),
            ("\n\nmap F36 help\n", r#"vedi.conf:3: unknown key "F36""#),
            ("map h foo\n", r#"vedi.conf:1: unknown action "foo""#),
            (
                "map Shift+h left\n",
                r#"vedi.conf:1: "Shift+h": modifiers on a character key"#,
            ),
            (
                "map h select_copy\n",
                r#"vedi.conf:1: unknown action "select_copy""#,
            ),
            ("map h cycle\n", cycle.as_str()),
            ("map h cycle foo\n", cycle.as_str()),
            (
                "map h cycle tab_width\n",
                "vedi.conf:1: cycle tab_width takes two or more values",
            ),
            (
                "map h cycle wrap yes\n",
                "vedi.conf:1: cycle wrap takes two or more values",
            ),
            (
                "map h cycle wrap yes maybe\n",
                "vedi.conf:1: wrap takes yes or no",
            ),
            (
                "map h cycle open_cmd bat\n",
                "vedi.conf:1: cycle open_cmd takes no values",
            ),
            (
                "map h toggle_wrap\n",
                r#"vedi.conf:1: unknown action "toggle_wrap""#,
            ),
        ];
        for (src, want) in bad {
            assert_eq!(parse_err(src), want, "parse({src:?})");
        }
    }

    /// One line applies on its own, naming its verb, with the error bare
    /// of the file position that `parse` adds.
    #[test]
    fn parse_one_line() {
        let mut c = Config::default();
        assert_eq!(
            parse_line("  wrap_style  word ", &mut c),
            Ok(Some("wrap_style"))
        );
        assert_eq!(c.settings.wrap_style, WrapStyle::Word);
        assert_eq!(
            parse_line("clipboard_cmd sh -c false", &mut c),
            Ok(Some("clipboard_cmd"))
        );
        assert_eq!(c.clipboard_cmd.as_deref(), Some("sh -c false"));
        for blank in ["", "   ", "# a comment"] {
            let mut c = Config::default();
            assert_eq!(parse_line(blank, &mut c), Ok(None), "{blank:?}");
            assert_eq!(c, Config::default(), "{blank:?}");
        }
        for (src, want) in [
            ("wrap_style wide", "wrap_style takes char or word"),
            ("bind j down", r#"unknown verb "bind""#),
        ] {
            let mut c = Config::default();
            assert_eq!(parse_line(src, &mut c), Err(want.to_string()), "{src:?}");
        }
    }

    /// Flags scope a key to views, or to prompts, not both.
    #[test]
    fn map_scopes() {
        let c = parse("vedi.conf", "map --text --help Alt+w cycle wrap\n").unwrap();
        let scopes: Vec<Scope> = c.maps.lines.iter().map(|b| b.scope).collect();
        let (text, help) = (Some(View::Text), Some(View::Help));
        assert_eq!(scopes, [Scope::View(text), Scope::View(help)]);
        let c = parse(
            "vedi.conf",
            "map --prompt x none\nmap --search-prompt --command-prompt y cycle wrap\n",
        )
        .unwrap();
        let scopes: Vec<Scope> = c.maps.lines.iter().map(|b| b.scope).collect();
        let (search, command) = (Some(Prompt::Search), Some(Prompt::Command));
        assert_eq!(
            scopes,
            [
                Scope::Prompt(None),
                Scope::Prompt(search),
                Scope::Prompt(command)
            ]
        );
        for (src, want) in [
            ("map --list x quit", "unknown map flag --list"),
            ("map --filter x", "map takes a key and an action"),
            ("map --prompt x quit", "a prompt key can't run quit"),
            (
                "map --prompt x select_left",
                "a prompt key can't run select_left",
            ),
            ("map x delete_left", "delete_left takes a prompt's flag"),
            ("map --text x filter_jump", "filter_jump takes --filter"),
            (
                "map --filter --help x filter_close",
                "filter_close takes --filter",
            ),
            (
                "map --filter --filter-prompt x cycle wrap",
                "a prompt key takes no view",
            ),
            (
                "map --prompt x search_negate",
                "search_negate takes --search-prompt or --filter-prompt",
            ),
            (
                "map --prompt x cycle open_cmd",
                "a prompt key can't cycle open_cmd",
            ),
            (
                "map --filter-prompt Ctrl+g cycle wrap",
                "a prompt key can't be Enter, Tab, Esc, Ctrl+g or Ctrl+c",
            ),
        ] {
            let err = parse_err(src);
            assert!(err.ends_with(want), "{src}: {err}");
        }
    }

    /// clear_all_shortcuts drops what was bound before it, the defaults
    /// included; map lines after it build the map from nothing.
    #[test]
    fn clear_all_shortcuts() {
        let c = parse("vedi.conf", "map j quit\nclear_all_shortcuts\nmap x quit\n").unwrap();
        let want = vec![bind("x", "quit")];
        assert_eq!(c.maps.lines, want);
        assert_eq!(c.keymap(), Keymap::new(want));
        let c = parse("vedi.conf", "clear_all_shortcuts\n").unwrap();
        assert_eq!(c.keymap().bindings(), []);
        let c = parse("vedi.conf", "map x quit\n").unwrap();
        assert_eq!(c.keymap(), default_keymap().apply(&c.maps.lines));
    }

    #[test]
    fn defaults_bind_each_key_once() {
        // The map keeps one binding per key; the file must too.
        let keys = parse("defaults.conf", DEFAULTS).unwrap().maps.lines;
        for (i, b) in keys.iter().enumerate() {
            assert!(
                keys[i + 1..]
                    .iter()
                    .all(|o| (o.key, o.scope) != (b.key, b.scope)),
                "{} bound twice",
                b.key
            );
        }
    }

    /// What lookup adds to parsing: the event side of normalizing.
    #[test]
    fn lookup() {
        use KeyCode::*;
        let ch = KeyCode::Char;
        let tests = [
            ("up", Key::new(Up, Mods::NONE), "up"),
            ("shift up extends", Key::new(Up, Mods::SHIFT), "select_up"),
            (
                "ctrl on a named key",
                Key::new(Left, Mods::CTRL),
                "word_left",
            ),
            ("alt on a rune", Key::new(ch('b'), Mods::ALT), "word_left"),
            ("ctrl f", Key::new(ch('f'), Mods::CTRL), "page_down"),
            (
                "ctrl f as a control character",
                Key::new(ch('\x06'), Mods::NONE),
                "page_down",
            ),
            (
                "shift on a character",
                Key::new(ch('<'), Mods::SHIFT),
                "first",
            ),
            ("G never extends", Key::new(ch('G'), Mods::SHIFT), "last"),
            ("enter", Key::new(Enter, Mods::NONE), "down"),
            ("unbound rune", Key::new(ch('x'), Mods::NONE), "none"),
            (
                "unlisted modifier is unbound",
                Key::new(Home, Mods::ALT),
                "none",
            ),
            ("cmd c", Key::new(ch('c'), Mods::CMD), "copy"),
            (
                "cmd shift G as a capital",
                Key::new(ch('G'), Mods::CMD | Mods::SHIFT),
                "search_prev",
            ),
            (
                "cmd shift up extends",
                Key::new(Up, Mods::CMD | Mods::SHIFT),
                "select_first",
            ),
            ("cmd q is unbound", Key::new(ch('q'), Mods::CMD), "none"),
        ];
        for (name, k, want) in tests {
            assert_eq!(
                default_keymap().lookup(k, Scope::View(Some(View::Text))),
                cmd(want),
                "{name}"
            );
        }
    }

    #[test]
    fn lookup_applied() {
        let m = default_keymap().apply(&[
            bind("h", "left"),
            bind("L", "select_right"),
            bind("Alt+<", "first"),
        ]);
        // The kitty protocol reports Alt+< as , with Shift and Alt.
        let kitty = Key::new(KeyCode::Char(','), Mods::SHIFT | Mods::ALT);
        assert_eq!(m.lookup(kitty, Scope::View(Some(View::Text))), cmd("first"));
        assert_eq!(
            m.lookup(key("h"), Scope::View(Some(View::Text))),
            cmd("left")
        );
        let shift_l = Key::new(KeyCode::Char('L'), Mods::SHIFT);
        assert_eq!(
            m.lookup(shift_l, Scope::View(Some(View::Text))),
            cmd("select_right")
        );
    }

    #[test]
    fn config_path() {
        assert_eq!(
            path_in(Some("/xdg".into()), Some("/home/u".into())),
            PathBuf::from("/xdg/vedi/vedi.conf")
        );
        assert_eq!(
            path_in(Some("".into()), Some("/home/u".into())),
            PathBuf::from("/home/u/.config/vedi/vedi.conf")
        );
        assert_eq!(path_in(None, None), PathBuf::new());
        // A relative directory would be one under where vedi runs.
        assert_eq!(
            path_in(Some("xdg".into()), Some("/home/u".into())),
            PathBuf::from("/home/u/.config/vedi/vedi.conf")
        );
        assert_eq!(path_in(Some(".".into()), Some("u".into())), PathBuf::new());
        assert_eq!(path_in(None, Some("".into())), PathBuf::new());
    }

    /// A directory removed on drop.
    struct TempDir(PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn load_file() {
        let dir = TempDir(std::env::temp_dir().join(format!("vedi-config-{}", std::process::id())));
        fs::create_dir_all(&dir.0).unwrap();
        let path = dir.0.join("vedi.conf");
        assert!(matches!(load(&path, false), Err(LoadError::NotFound(_))));
        assert_eq!(load(Path::new(""), false).unwrap(), Config::default());
        fs::write(&path, "map h left\n").unwrap();
        let c = load(&path, false).unwrap();
        assert_eq!(
            default_keymap()
                .apply(&c.maps.lines)
                .lookup(key("h"), Scope::View(Some(View::Text))),
            cmd("left")
        );
        fs::write(&path, "map h left\n\nmap x foo\n").unwrap();
        let err = load(&path, false).unwrap_err();
        assert!(matches!(err, LoadError::Parse(_)));
        assert_eq!(
            err.to_string(),
            format!(r#"{}:3: unknown action "foo""#, path.display())
        );
        assert!(
            matches!(load(&dir.0, false), Err(LoadError::Io(_))),
            "a directory reads"
        );
    }

    /// In secure mode a config or an include that is no regular file
    /// is refused, not read.
    #[test]
    fn secure_reads_regular_files_alone() {
        let dir = TempDir(std::env::temp_dir().join(format!("vedi-secure-{}", std::process::id())));
        fs::create_dir_all(&dir.0).unwrap();
        let path = dir.0.join("vedi.conf");
        fs::write(&path, "map h left\n").unwrap();
        assert_eq!(load(&path, true).unwrap(), load(&path, false).unwrap());
        let device = Path::new("/dev/null");
        if device.exists() {
            assert_eq!(load(device, false).unwrap(), Config::default());
            let err = load(device, true).unwrap_err();
            assert_eq!(err.to_string(), "not a regular file");
            fs::write(&path, "include /dev/null\n").unwrap();
            assert_eq!(load(&path, false).unwrap(), Config::default());
            let err = load(&path, true).unwrap_err();
            assert_eq!(
                err.to_string(),
                format!(
                    "{}:1: include /dev/null: not a regular file",
                    path.display()
                )
            );
        }
        let err = load(&dir.0, true).unwrap_err();
        assert_eq!(err.to_string(), "not a regular file");
        assert!(matches!(
            load(&dir.0.join("none"), true),
            Err(LoadError::NotFound(_))
        ));
    }

    #[test]
    fn include() {
        let dir =
            TempDir(std::env::temp_dir().join(format!("vedi-include-{}", std::process::id())));
        fs::create_dir_all(dir.0.join("themes")).unwrap();
        let path = dir.0.join("vedi.conf");
        let theme = dir.0.join("themes/t.conf");
        fs::write(&theme, "color match red\ncolor hint blue\n").unwrap();
        fs::write(
            &path,
            "map h left\ninclude themes/t.conf\ncolor hint green\n",
        )
        .unwrap();
        let c = load(&path, false).unwrap();
        let t = c.settings.theme;
        assert_eq!(t[Element::Match], "red".parse().unwrap());
        assert_eq!(
            t[Element::Hint],
            "green".parse().unwrap(),
            "later lines win"
        );
        assert_eq!(c.maps.lines.len(), 1);
        fs::write(&path, "include ~/themes/t.conf\n").unwrap();
        let c = load_in(&path, Some(dir.0.clone()), false).unwrap();
        let blue = "blue".parse().unwrap();
        assert_eq!(c.settings.theme[Element::Hint], blue, "~ is home");
        let err = load_in(&path, None, false).unwrap_err();
        assert_eq!(
            err.to_string(),
            format!(
                "{}:1: include ~/themes/t.conf: ~ needs a home directory",
                path.display()
            ),
            "not a directory named ~"
        );

        let err = |src: &str| {
            fs::write(&path, src).unwrap();
            load(&path, false).unwrap_err().to_string()
        };
        let (conf, t) = (path.display(), theme.display());
        fs::write(&theme, "color match purple\n").unwrap();
        assert_eq!(
            err("include themes/t.conf\n"),
            format!(r#"{t}:1: unknown color "purple""#),
            "an included line's error names its file"
        );
        fs::write(&theme, "include ../vedi.conf\n").unwrap();
        assert_eq!(
            err("\ninclude themes/t.conf\n"),
            format!("{t}:1: include ../vedi.conf: includes itself"),
        );
        assert_eq!(
            err("include\n"),
            format!("{conf}:1: include takes a file name")
        );
        assert!(err("include none.conf\n").starts_with(&format!("{conf}:1: include none.conf: ")));
        assert_eq!(
            parse("config", "include t.conf").unwrap_err().to_string(),
            "config:1: include needs a config file to be relative to"
        );
    }

    /// A theme sits under the color lines, and keys' maps between the
    /// defaults and the map lines, whatever the lines' order.
    #[test]
    fn theme_and_keys_lay_under() {
        let c = parse(
            "config",
            "color hint red
theme mono
map Ctrl+n up
keys emacs
",
        )
        .unwrap();
        let t = c.settings.theme;
        assert_eq!(t[Element::Match], "underline".parse().unwrap());
        assert_eq!(t[Element::Hint], "red".parse().unwrap());
        let m = c.keymap();
        let view = Scope::View(Some(View::Text));
        let up: Command = "up".parse().unwrap();
        assert_eq!(m.lookup("Ctrl+n".parse().unwrap(), view), Some(up));
        let home: Command = "home".parse().unwrap();
        assert_eq!(m.lookup("Ctrl+a".parse().unwrap(), view), Some(home));
        assert_eq!(
            c.maps.keymap("default"),
            default_keymap().apply(&c.maps.lines)
        );
        let err = |src| parse("config", src).unwrap_err().to_string();
        assert!(err("theme nrod").starts_with("config:1: theme takes "));
        assert!(err("keys vi").starts_with("config:1: keys takes "));
    }

    /// theme default after a theme goes back to the mixed colors.
    #[test]
    fn theme_default_restores_mixed() {
        let mut c = parse("config", "theme nord").unwrap();
        let mut mixed = Theme::default();
        mixed[Element::Status] = "#202020 on #d0d0d0".parse().unwrap();
        c.settings.set_mixed(Some(mixed));
        assert_ne!(c.settings.theme[Element::Status], mixed[Element::Status]);
        parse_line("theme default", &mut c).unwrap();
        assert_eq!(c.settings.theme, mixed);
    }

    /// clear_all_shortcuts clears the keys setting's maps too; a keys
    /// line after it lays them over what is left.
    #[test]
    fn clear_all_shortcuts_clears_keys() {
        let c = parse("config", "keys emacs\nclear_all_shortcuts").unwrap();
        assert_eq!(c.settings.keys, "default");
        assert_eq!(c.keymap().bindings(), []);
        let c = parse("config", "clear_all_shortcuts\nkeys emacs").unwrap();
        assert!(!c.keymap().bindings().is_empty());
    }

    /// A color line marks its element colored, an included one too.
    #[test]
    fn colored() {
        let dir =
            TempDir(std::env::temp_dir().join(format!("vedi-colored-{}", std::process::id())));
        fs::create_dir_all(&dir.0).unwrap();
        let path = dir.0.join("vedi.conf");
        fs::write(dir.0.join("t.conf"), "color hint red\n").unwrap();
        fs::write(&path, "color match red\ninclude t.conf\n").unwrap();
        let s = load(&path, false).unwrap().settings;
        let colored = Element::ALL.map(|e| s.colored[e as usize]);
        assert_eq!(
            colored,
            Element::ALL.map(|e| matches!(e, Element::Match | Element::Hint))
        );
    }

    #[test]
    fn color() {
        let c = parse(
            "vedi.conf",
            "color match on blue bold\ncolor guide default\n",
        )
        .unwrap();
        let t = c.settings.theme;
        assert_eq!(
            t[Element::Match],
            Style::default().bg(Color::Palette(4)).bold()
        );
        assert_eq!(t[Element::Guide], Style::default());
        assert_eq!(t[Element::Selection], Theme::default()[Element::Selection]);
        for (src, msg) in [
            ("color", "color takes an element and a style"),
            ("color match", "color takes an element and a style"),
            ("color matches red", r#"unknown element "matches""#),
            ("color match on", "on takes a color"),
        ] {
            assert_eq!(parse_err(src), format!("vedi.conf:1: {msg}"), "{src}");
        }
    }

    /// Each yes-or-no setting: its default without a line, the last
    /// line wins, and anything but yes or no is an error.
    fn check_yes_no(name: &str, get: fn(&Settings) -> bool) {
        let tests = [
            (String::new(), get(&Settings::default())),
            (format!("{name} no\n"), false),
            (format!("{name} yes\n"), true),
            (format!("{name} no\n{name} yes\n"), true),
            (format!("{name} yes\nmap x quit\n{name} no\n"), false),
        ];
        for (src, want) in tests {
            assert_eq!(
                parse("vedi.conf", &src).map(|c| get(&c.settings)),
                Ok(want),
                "{src:?}"
            );
        }
        let want = format!("vedi.conf:1: {name} takes yes or no");
        for arg in ["", " maybe", " no yes", " word"] {
            assert_eq!(parse_err(&format!("{name}{arg}\n")), want, "{name}{arg}");
        }
    }

    #[test]
    fn auto_reload() {
        check_yes_no("auto_reload", |s| s.auto_reload);
    }

    #[test]
    fn wrap() {
        check_yes_no("wrap", |s| s.mode == Mode::Wrap);
    }

    #[test]
    fn edge_markers() {
        check_yes_no("edge_markers", |s| s.edge_markers);
    }

    #[test]
    fn file_separators() {
        check_yes_no("file_separators", |s| s.file_separators);
    }

    #[test]
    fn index_tree() {
        check_yes_no("index_tree", |s| s.index_tree);
    }

    #[test]
    fn index_results() {
        let get = |src: &str| parse("vedi.conf", src).map(|c| c.settings.index_results);
        assert_eq!(get(""), Ok(crate::input::setting::IndexResults::All));
        assert_eq!(
            get("index_results no_matches\n"),
            Ok(crate::input::setting::IndexResults::NoMatches)
        );
        assert!(get("index_results some\n").is_err());
    }

    #[test]
    fn index_titles() {
        check_yes_no("index_titles", |s| s.index_titles);
    }

    #[test]
    fn end_markers() {
        check_yes_no("end_markers", |s| s.end_markers);
    }

    #[test]
    fn scroll_past_end() {
        check_yes_no("scroll_past_end", |s| s.scroll_past_end);
    }

    #[test]
    fn squeeze_blank_lines() {
        check_yes_no("squeeze_blank_lines", |s| s.squeeze_blank_lines);
    }

    #[test]
    fn search_as_typed() {
        check_yes_no("search_as_typed", |s| s.search_as_typed);
    }

    #[test]
    fn bell() {
        check_yes_no("bell", |s| s.bell);
    }

    #[test]
    fn program_status() {
        check_yes_no("program_status", |s| s.program_status);
    }

    #[test]
    fn page_quits_at_end() {
        check_yes_no("page_quits_at_end", |s| s.page_quits_at_end);
    }

    #[test]
    fn status_line() {
        check_yes_no("status_line", |s| s.status_line);
    }

    #[test]
    fn default_colors() {
        let get = |src| parse("vedi.conf", src).map(|c| c.settings.default_colors);
        assert_eq!(get(""), Ok(DefaultColors::Mixed));
        assert_eq!(get("default_colors palette\n"), Ok(DefaultColors::Palette));
        assert_eq!(
            get("default_colors palette\ndefault_colors mixed\n"),
            Ok(DefaultColors::Mixed)
        );
        assert_eq!(
            parse_err("default_colors no\n"),
            "vedi.conf:1: default_colors takes mixed or palette"
        );
    }

    #[test]
    fn wrap_style() {
        let tests = [
            ("", WrapStyle::Char),
            ("wrap_style word\n", WrapStyle::Word),
            ("wrap_style char\n", WrapStyle::Char),
            ("wrap_style word\nwrap_style char\n", WrapStyle::Char),
            ("wrap_style word\nwrap no\n", WrapStyle::Word),
        ];
        for (src, want) in tests {
            assert_eq!(
                parse("vedi.conf", src).map(|c| c.settings.wrap_style),
                Ok(want),
                "{src:?}"
            );
        }
        for src in ["wrap_style\n", "wrap_style yes\n", "wrap_style word char\n"] {
            assert_eq!(
                parse_err(src),
                "vedi.conf:1: wrap_style takes char or word",
                "{src:?}"
            );
        }
    }

    #[test]
    fn view_style() {
        let tests = [
            ("", ViewStyle::Color),
            ("view_style plain\n", ViewStyle::Plain),
            ("view_style color\n", ViewStyle::Color),
            ("view_style raw\n", ViewStyle::Raw),
            ("view_style plain\nview_style color\n", ViewStyle::Color),
        ];
        for (src, want) in tests {
            assert_eq!(
                parse("vedi.conf", src).map(|c| c.settings.view_style),
                Ok(want),
                "{src:?}"
            );
        }
        for src in [
            "view_style\n",
            "view_style yes\n",
            "view_style plain color\n",
        ] {
            assert_eq!(
                parse_err(src),
                "vedi.conf:1: view_style takes color, plain or raw",
                "{src:?}"
            );
        }
    }

    /// less_names takes names with no directory; the last line wins.
    #[test]
    fn less_names() {
        let names = |n: &[&str]| Some(n.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        for (src, want) in [
            ("", None),
            ("less_names less\n", names(&["less"])),
            (
                "less_names less  more\nless_names vl pg\n",
                names(&["vl", "pg"]),
            ),
        ] {
            let c = parse("vedi.conf", src).unwrap();
            assert_eq!(c.less_names, want, "{src:?}");
        }
        for src in ["less_names\n", "less_names a bin/less\n"] {
            assert_eq!(
                parse_err(src),
                "vedi.conf:1: less_names takes file names",
                "{src:?}"
            );
        }
    }

    /// clipboard_cmd takes the rest of the line, spaces and all; the
    /// last line wins; a bare verb is an error.
    #[test]
    fn clipboard_cmd() {
        let tests = [
            ("", None),
            ("clipboard_cmd pbcopy\n", Some("pbcopy")),
            (
                "clipboard_cmd  xclip -selection clipboard  \n",
                Some("xclip -selection clipboard"),
            ),
            ("\tclipboard_cmd\twl-copy\n", Some("wl-copy")),
            (
                "clipboard_cmd pbcopy\nclipboard_cmd wl-copy\n",
                Some("wl-copy"),
            ),
        ];
        for (src, want) in tests {
            let c = parse("vedi.conf", src).unwrap();
            assert_eq!(c.clipboard_cmd.as_deref(), want, "{src:?}");
        }
        assert_eq!(
            parse_err("clipboard_cmd\n"),
            "vedi.conf:1: clipboard_cmd takes a command"
        );
    }

    /// open_cmd takes a command, split as a shell would, or a glob on
    /// the file's base name and then the command; the pattern may be
    /// quoted. A bare verb, a pattern alone and a bad pattern are errors.
    #[test]
    fn open_cmd() {
        let o = |pattern: Option<&str>, argv: &[&str]| OpenCmd {
            names: pattern.map_or(Names::Rest, |p| {
                Names::Matching(vec![Pattern::new(p).unwrap()])
            }),
            argv: strings(argv),
            highlight: false,
            no_raw: false,
        };
        let highlight = |o: OpenCmd| OpenCmd {
            highlight: true,
            ..o
        };
        let no_raw = |o: OpenCmd| OpenCmd { no_raw: true, ..o };
        let no_fallback = |pattern: &str, argv: &[&str]| OpenCmd {
            names: Names::NoFallback(vec![Pattern::new(pattern).unwrap()]),
            argv: strings(argv),
            highlight: false,
            no_raw: false,
        };
        let tests = [
            ("", vec![]),
            (
                "open_cmd bat --color=always --paging=never %s\n",
                vec![o(None, &["bat", "--color=always", "--paging=never", "%s"])],
            ),
            ("\topen_cmd\t cat  '%s' \n", vec![o(None, &["cat", "%s"])]),
            (
                "open_cmd *.md mdcat %s\nopen_cmd cat %s\n",
                vec![o(Some("*.md"), &["mdcat", "%s"]), o(None, &["cat", "%s"])],
            ),
            // Kept lowercased, to match a lowercased name.
            (
                "open_cmd [Mm]akefile cat %s\n",
                vec![o(Some("[mm]akefile"), &["cat", "%s"])],
            ),
            (
                "open_cmd '*.md' cat %s\n",
                vec![o(Some("*.md"), &["cat", "%s"])],
            ),
            (
                "open_cmd \"my *.md\" cat %s\n",
                vec![o(Some("my *.md"), &["cat", "%s"])],
            ),
            (
                "open_cmd --no-fallback *.json jq %s\n",
                vec![no_fallback("*.json", &["jq", "%s"])],
            ),
            (
                "open_cmd --highlight bat -\nopen_cmd --highlight *.rs bat -\n",
                vec![
                    highlight(o(None, &["bat", "-"])),
                    highlight(o(Some("*.rs"), &["bat", "-"])),
                ],
            ),
            // The options in any order.
            (
                "open_cmd --highlight --no-fallback *.rs bat\n\
                 open_cmd --no-fallback --highlight *.rs bat\n",
                vec![highlight(no_fallback("*.rs", &["bat"])); 2],
            ),
            (
                "open_cmd --no-raw *.tar tar -tf\nopen_cmd --no-raw xxd\n",
                vec![
                    no_raw(o(Some("*.tar"), &["tar", "-tf"])),
                    no_raw(o(None, &["xxd"])),
                ],
            ),
            (
                "open_cmd --no-raw --no-fallback --highlight *.rs bat\n\
                 open_cmd --highlight --no-raw --no-fallback *.rs bat\n",
                vec![no_raw(highlight(no_fallback("*.rs", &["bat"]))); 2],
            ),
            // Given twice, the second is the command.
            (
                "open_cmd --highlight --highlight\n",
                vec![highlight(o(None, &["--highlight"]))],
            ),
        ];
        for (src, want) in tests {
            assert_eq!(
                parse("vedi.conf", src).map(|c| c.open_cmds),
                Ok(want),
                "{src:?}"
            );
        }
        for (src, want) in [
            ("open_cmd\n", "vedi.conf:1: open_cmd takes a command"),
            (
                "open_cmd --highlight\n",
                "vedi.conf:1: open_cmd takes a command",
            ),
            (
                "open_cmd --highlight *.md\n",
                "vedi.conf:1: open_cmd takes a command",
            ),
            ("open_cmd *.md\n", "vedi.conf:1: open_cmd takes a command"),
            (
                "open_cmd [md cat %s\n",
                "vedi.conf:1: open_cmd: bad pattern [md",
            ),
            ("open_cmd cat '%s\n", "vedi.conf:1: open_cmd: unclosed '"),
            (
                "open_cmd --no-fallback jq %s\n",
                "vedi.conf:1: open_cmd: --no-fallback takes a pattern",
            ),
            (
                "open_cmd --no-fallback *.json\n",
                "vedi.conf:1: open_cmd takes a command",
            ),
        ] {
            assert_eq!(parse_err(src), want, "{src:?}");
        }
    }

    /// Glob lines before fallbacks, each in config order.
    // A --highlight line takes its turn among the lines for a file as
    // any other does.
    #[test]
    fn open_cmd_highlight() {
        let c = parse(
            "vedi.conf",
            "open_cmd --highlight bat -\nopen_cmd *.md mdcat %s\n",
        )
        .unwrap();
        let steps = |n| -> Vec<(&str, bool)> {
            let lines = c.open_cmds_for(n);
            lines
                .iter()
                .map(|o| (&o.argv[0][..], o.highlight))
                .collect()
        };
        assert_eq!(steps("a.rs"), [("bat", true)]);
        assert_eq!(steps("a.md"), [("mdcat", false), ("bat", true)]);
    }

    #[test]
    fn open_cmds_for() {
        let c = parse(
            "vedi.conf",
            "
open_cmd *.md mdcat %s
open_cmd cat %s
open_cmd *.py bat %s
open_cmd *.md glow %s
open_cmd less %s
",
        )
        .unwrap();
        for (name, want) in [
            ("notes.md", &["mdcat", "glow", "cat", "less"][..]),
            ("docs/README.MD", &["mdcat", "glow", "cat", "less"]),
            ("a.py", &["bat", "cat", "less"]),
            ("md/x.txt", &["cat", "less"]),
        ] {
            let got: Vec<&str> = c
                .open_cmds_for(name)
                .iter()
                .map(|o| &o.argv[0][..])
                .collect();
            assert_eq!(got, want, "{name}");
        }
        let c = parse("vedi.conf", "open_cmd *.md mdcat %s\n").unwrap();
        assert!(c.open_cmds_for("a.txt").is_empty());
        let c = parse(
            "vedi.conf",
            "
open_cmd *.json bat %s
open_cmd --no-fallback *.json jq %s
open_cmd cat %s
",
        )
        .unwrap();
        for (name, want) in [("a.json", &["bat", "jq"][..]), ("a.md", &["cat"])] {
            let got: Vec<&str> = c
                .open_cmds_for(name)
                .iter()
                .map(|o| &o.argv[0][..])
                .collect();
            assert_eq!(got, want, "{name}");
        }
    }

    /// The pattern syntax open_cmd takes: *, ?, [a-c] and [!a-c], with
    /// [*] for a literal star; case is ignored.
    #[test]
    fn glob() {
        for (pattern, name, want) in [
            ("*.md", "a.md", true),
            ("*.md", "a.mdx", false),
            ("*.md", "A.MD", true),
            ("*é.txt", "CAFÉ.TXT", true),
            ("*É.TXT", "café.txt", true),
            ("a?c", "abc", true),
            ("a?c", "ac", false),
            ("[a-c]x", "bx", true),
            ("[!a-c]x", "dx", true),
            ("[!a-c]x", "bx", false),
            ("[*].md", "*.md", true),
            ("[*].md", "a.md", false),
            ("a*b*c", "axxbyyc", true),
            ("*.{tar,tar.*,tgz}", "a.tar", true),
            ("*.{tar,tar.*,tgz}", "a.TAR.gz", true),
            ("*.{tar,tar.*,tgz}", "a.tgz", true),
            ("*.{tar,tar.*,tgz}", "a.tar2", false),
            ("*.{tar,tgz}x", "a.tgzx", true),
            ("{a,b{c,d}}", "bd", true),
            ("{a,b{c,d}}", "b", false),
            ("{Makefile,x}", "makefile", true),
            ("a{b}*", "a{b}c", true),
            ("*[{,}].txt", "a{.txt", true),
            ("*[{,}].txt", "a,.txt", true),
            ("*[!{,}].txt", "a,.txt", false),
            ("{a,[}]}x", "}x", true),
        ] {
            let c = parse("vedi.conf", &format!("open_cmd {pattern} cat %s\n")).unwrap();
            assert_eq!(!c.open_cmds_for(name).is_empty(), want, "{pattern} {name}");
        }
        assert_eq!(
            parse_err(&format!(
                "open_cmd {} cat %s\n",
                "{".repeat(MAX_PATTERN + 1)
            )),
            "vedi.conf:1: open_cmd: first word is too long"
        );
        let many = "{a,b}".repeat(25);
        let deep = "{,}".repeat(1300);
        let nested = "{a,{b,{c,{d,{e,{f,{g,{h,{i,j}}}}}}}}}";
        let c = parse("vedi.conf", &format!("open_cmd {nested} cat %s\n")).unwrap();
        assert_eq!(c.open_cmds_for("j").len(), 1);
        assert_eq!(c.open_cmds_for("k").len(), 0);
        assert_eq!(
            parse_err(&format!("open_cmd {deep} cat %s\n")),
            format!("vedi.conf:1: open_cmd: too many alternatives in {deep}")
        );
        assert!(
            parse(
                "vedi.conf",
                &format!("open_cmd {} cat %s\n", "{a,b}".repeat(8))
            )
            .is_ok()
        );
        assert_eq!(
            parse_err(&format!("open_cmd {many} cat %s\n")),
            format!("vedi.conf:1: open_cmd: too many alternatives in {many}")
        );
        for pattern in ["[md", "x[!]", "{a,[b}"] {
            assert_eq!(
                parse_err(&format!("open_cmd {pattern} cat %s\n")),
                format!("vedi.conf:1: open_cmd: bad pattern {pattern}")
            );
        }
    }

    #[test]
    fn one_page_rows_below() {
        let tests = [
            ("", 1),
            ("one_page_rows_below 2\n", 2),
            ("one_page_rows_below 2\none_page_rows_below 3\n", 3),
        ];
        for (src, want) in tests {
            assert_eq!(
                parse("vedi.conf", src).map(|c| c.settings.one_page_rows_below),
                Ok(want),
                "{src:?}"
            );
        }
        for arg in ["", " two", " 0", " -1", " 1 2", " 65536"] {
            let src = format!("one_page_rows_below{arg}\n");
            assert_eq!(
                parse_err(&src),
                "vedi.conf:1: one_page_rows_below takes a number from 1 to 65535",
                "{src:?}"
            );
        }
    }

    #[test]
    fn tab_width() {
        let tests = [
            ("", 0),
            ("tab_width 4\n", 4),
            ("tab_width 8\n", 8),
            ("tab_width 2\ntab_width 4\n", 4),
            ("tab_width 4\nmap x quit\n", 4),
        ];
        for (src, want) in tests {
            assert_eq!(
                parse("vedi.conf", src).map(|c| c.settings.tab_width),
                Ok(want),
                "{src:?}"
            );
        }
        for arg in ["", " four", " 0", " -4", " 4 8", " 65536"] {
            let src = format!("tab_width{arg}\n");
            assert_eq!(
                parse_err(&src),
                "vedi.conf:1: tab_width takes a number from 1 to 65535",
                "{src:?}"
            );
        }
    }

    fn doc(name: &str) -> String {
        let path = format!("{}/../docs/{name}", env!("CARGO_MANIFEST_DIR"));
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    /// docs/configuration.md's Defaults blocks, under their headings,
    /// are the embedded file past its header.
    #[test]
    fn configuration_doc() {
        let md = doc("configuration.md");
        let (_, defaults) = md.split_once("\n## Defaults\n").expect("no Defaults");
        let defaults = defaults.split_once("\n## ").map_or(defaults, |(d, _)| d);
        let sections: Vec<String> = defaults
            .split("\n### ")
            .skip(1)
            .map(|s| {
                let (title, body) = s.split_once("\n\n```\n").expect("a block");
                let (body, _) = body.split_once("```\n").expect("a block's end");
                format!("## {title}\n\n{body}")
            })
            .collect();
        let (_, conf) = DEFAULTS.split_once("\n\n").expect("a header");
        assert_eq!(
            sections.join("\n"),
            conf,
            "the Defaults blocks differ from defaults.conf"
        );
    }

    /// The Colors table names each element, with its default.
    #[test]
    fn colors_doc() {
        let md = doc("configuration.md");
        let mut named = Vec::new();
        for line in md.lines().filter(|l| l.starts_with("| `")) {
            let cells: Vec<&str> = line
                .split('|')
                .map(|c| c.trim().trim_matches('`'))
                .collect();
            let Ok(e) = cells[1].parse::<Element>() else {
                continue;
            };
            let style: Style = cells[2].parse().unwrap_or_else(|m| panic!("{line}: {m}"));
            assert_eq!(style, Theme::default()[e], "{line}");
            named.push(e);
        }
        assert_eq!(named, Element::ALL);
    }

    fn rows(secs: &[Section]) -> Vec<&Row> {
        secs.iter().flat_map(|s| &s.rows).collect()
    }

    #[test]
    fn help_default() {
        let secs = default_keymap().help();
        let top = &secs[0];
        assert_eq!(top.name, "");
        assert_eq!(top.rows.len(), 15);
        assert_eq!(top.rows[0].doc, "Show the key bindings");
        assert_eq!(top.rows[0].keys, ["h"]);
        let moving = &secs[1];
        assert_eq!(moving.name, "Moving");
        let want = [
            (
                &[
                    "Up",
                    "Down",
                    "Left",
                    "Right",
                    "Home",
                    "End",
                    "j",
                    "k",
                    "0",
                    "$",
                    "Enter",
                    "Cmd+Left",
                    "Cmd+Right",
                ][..],
                "Move the cursor",
            ),
            (&["PgDn", "Space", "f", "Ctrl+f", "Ctrl+v"], "Down a page"),
            (
                &["PgUp", "b", "Ctrl+b", "Alt+v", "Shift+Space"],
                "Up a page",
            ),
        ];
        for (i, (keys, doc)) in want.into_iter().enumerate() {
            assert_eq!(moving.rows[i].keys, keys, "row {i}");
            assert_eq!(moving.rows[i].doc, doc, "row {i}");
        }
        assert_eq!(
            moving.rows.last().unwrap().doc,
            "Command prompt; N goes to line N"
        );
        let names: Vec<&str> = secs.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "",
                "Moving",
                "Selecting",
                "Mouse",
                "Copying",
                "Searching",
                "In the filter",
                "In the index",
                "In help",
                "Prompts"
            ]
        );
        let all = rows(&secs);
        assert!(
            all.iter().all(|r| r.doc != "Extend by half a page"),
            "a row with no keys is shown"
        );
        let [.., case, regex, negate, pointer, _, _, cancel] = &all[..] else {
            panic!("too few rows");
        };
        assert_eq!(cancel.keys, ["Esc", "Ctrl+g", "Ctrl+c"]);
        assert_eq!(cancel.doc, "Cancel");
        assert_eq!(
            case.doc,
            "At / ? &: cycle the case: smart, sensitive, insensitive"
        );
        assert_eq!(regex.keys, ["Alt+r"]);
        assert_eq!(negate.keys, ["Alt+n"]);
        assert_eq!(negate.doc, "At / ? &: toggle negated search");
        assert_eq!(pointer.keys, ["Ctrl+n", "Ctrl+p"]);
        assert_eq!(pointer.doc, "At &: move the pointer a line");
    }

    #[test]
    fn help_applied() {
        let m =
            default_keymap().apply(&[bind("h", "left"), bind("Alt+h", "help"), bind("w", "none")]);
        let secs = m.help();
        assert_eq!(
            secs[1].rows[0].keys,
            [
                "Up",
                "Down",
                "Left",
                "Right",
                "Home",
                "End",
                "j",
                "k",
                "0",
                "$",
                "Enter",
                "Cmd+Left",
                "Cmd+Right",
                "h"
            ]
        );
        assert!(
            rows(&secs).iter().all(|r| r.doc != "Toggle wrap / nowrap"),
            "unbound action still has a row"
        );
        assert_eq!(secs[0].rows[0].keys, ["Alt+h"]);
    }

    /// A section none of whose rows has a key is left out.
    #[test]
    fn help_empty_section() {
        let m = default_keymap().apply(&[
            bind("Ctrl+c", "none"),
            bind("Cmd+c", "none"),
            bind("y", "none"),
            bind("Q", "none"),
        ]);
        assert!(
            m.help().iter().all(|s| s.name != "Copying"),
            "Copying is shown with nothing in it"
        );
    }

    /// The tables in docs/keys.md and the help screen are the same list:
    /// a table under each section's heading, each row of it a row, in order.
    #[test]
    fn help_matches_keys_doc() {
        let secs = default_keymap().help();
        let all: Vec<(&str, String, &str)> = secs
            .iter()
            .flat_map(|s| {
                s.rows
                    .iter()
                    .map(|r| (s.name.as_str(), r.keys.join(", "), r.doc.as_str()))
            })
            .collect();
        let mut got = Vec::new();
        let mut section = None;
        let md = doc("keys.md");
        for line in md.split('\n') {
            if line.starts_with('#') {
                section = match line.strip_prefix("## ") {
                    Some(h) => secs.iter().map(|s| s.name.as_str()).find(|n| *n == h),
                    None => (line == "# Keys").then_some(""),
                };
                continue;
            }
            let Some(section) = section else { continue };
            if !line.starts_with('|') {
                continue;
            }
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            let [keys, doc] = cells[..] else {
                panic!("docs/keys.md row {line:?}: want two cells");
            };
            if keys != "Key" && keys != "---" {
                // Fixed rows hold a comma themselves, so compare the joined text.
                got.push((section, keys.to_string(), doc));
            }
        }
        assert_eq!(got.len(), all.len(), "docs/keys.md rows, help rows");
        for (i, (want, got)) in all.iter().zip(&got).enumerate() {
            assert_eq!(want, got, "row {i}");
        }
    }
}
