//! less's command line and $LESS, for a run that takes less's flags.
//! Every option of less 710 is read as less reads it, so its value is
//! never taken for a file; those vedi has a flag for set it, and the
//! rest are passed over, as is an option less does not have. Nothing
//! here is an error: a program that runs less must find a pager.

use std::ffi::OsString;

use crate::app::{StartLine, StartSearch};
use crate::cli::Options;
use crate::text::search::Query;

/// The less whose options are read here. Run by a less name, vedi
/// gives it as its version: bat and delta ask less its version, and
/// take one they cannot read for a less too old for some flags.
pub const VERSION: u32 = 710;

/// What follows an option.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Takes {
    Nothing,
    /// Digits, as in -x4 or -j.5, so a letter after them is an option.
    Number,
    /// The rest of the string, up to a $.
    Text,
}

use Takes::{Nothing, Number, Text};

struct Opt {
    short: Option<char>,
    /// Its name after --. One in capitals is another option than the
    /// same name in lowercase.
    long: &'static str,
    takes: Takes,
}

const fn opt(short: char, long: &'static str, takes: Takes) -> Opt {
    Opt {
        short: Some(short),
        long,
        takes,
    }
}

const fn long(long: &'static str, takes: Takes) -> Opt {
    Opt {
        short: None,
        long,
        takes,
    }
}

/// less's options, as `less --help` lists them.
const OPTS: &[Opt] = &[
    opt('?', "help", Nothing),
    opt('a', "search-skip-screen", Nothing),
    opt('A', "SEARCH-SKIP-SCREEN", Nothing),
    opt('b', "buffers", Number),
    opt('B', "auto-buffers", Nothing),
    opt('c', "clear-screen", Nothing),
    opt('C', "CLEAR-SCREEN", Nothing),
    opt('d', "dumb", Nothing),
    opt('D', "color", Text),
    opt('e', "quit-at-eof", Nothing),
    opt('E', "QUIT-AT-EOF", Nothing),
    opt('f', "force", Nothing),
    opt('F', "quit-if-one-screen", Nothing),
    opt('g', "hilite-search", Nothing),
    opt('G', "HILITE-SEARCH", Nothing),
    opt('h', "max-back-scroll", Number),
    opt('i', "ignore-case", Nothing),
    opt('I', "IGNORE-CASE", Nothing),
    opt('j', "jump-target", Number),
    opt('J', "status-column", Nothing),
    opt('k', "lesskey-file", Text),
    opt('K', "quit-on-intr", Nothing),
    opt('L', "no-lessopen", Nothing),
    opt('m', "long-prompt", Nothing),
    opt('M', "LONG-PROMPT", Nothing),
    opt('n', "line-numbers", Nothing),
    opt('N', "LINE-NUMBERS", Nothing),
    opt('o', "log-file", Text),
    opt('O', "LOG-FILE", Text),
    opt('p', "pattern", Text),
    opt('P', "prompt", Text),
    opt('q', "quiet", Nothing),
    opt('Q', "QUIET", Nothing),
    opt('r', "raw-control-chars", Nothing),
    opt('R', "RAW-CONTROL-CHARS", Nothing),
    opt('s', "squeeze-blank-lines", Nothing),
    opt('S', "chop-long-lines", Nothing),
    opt('t', "tag", Text),
    opt('T', "tag-file", Text),
    opt('u', "underline-special", Nothing),
    opt('U', "UNDERLINE-SPECIAL", Nothing),
    opt('V', "version", Nothing),
    opt('w', "hilite-unread", Nothing),
    opt('W', "HILITE-UNREAD", Nothing),
    opt('x', "tabs", Number),
    opt('X', "no-init", Nothing),
    opt('y', "max-forw-scroll", Number),
    opt('z', "window", Number),
    opt('"', "quotes", Text),
    opt('~', "tilde", Nothing),
    opt('#', "shift", Number),
    long("silent", Nothing),
    long("SILENT", Nothing),
    long("autosave", Text),
    long("emouse", Text),
    long("end-prompt", Text),
    long("exit-follow-on-close", Nothing),
    long("file-size", Nothing),
    long("follow-name", Nothing),
    long("form-feed", Nothing),
    long("header", Number),
    long("hilite-target", Nothing),
    long("incsearch", Nothing),
    long("intr", Text),
    long("lesskey-context", Text),
    long("lesskey-src", Text),
    long("line-num-width", Number),
    long("match-shift", Number),
    long("modelines", Number),
    long("mouse", Nothing),
    long("MOUSE", Nothing),
    long("no-edit-warn", Nothing),
    long("no-keypad", Nothing),
    long("no-histdups", Nothing),
    long("no-number-headers", Nothing),
    long("no-paste", Nothing),
    long("no-search-header-lines", Nothing),
    long("no-search-header-columns", Nothing),
    long("no-search-headers", Nothing),
    long("no-vbell", Nothing),
    long("redraw-on-quit", Nothing),
    long("rscroll", Text),
    long("save-marks", Nothing),
    long("search-options", Text),
    long("show-preproc-errors", Nothing),
    long("past-eof", Nothing),
    long("proc-backspace", Nothing),
    long("PROC-BACKSPACE", Nothing),
    long("proc-return", Nothing),
    long("PROC-RETURN", Nothing),
    long("proc-tab", Nothing),
    long("PROC-TAB", Nothing),
    long("status-col-width", Number),
    long("status-line", Nothing),
    long("use-backslash", Nothing),
    long("use-color", Nothing),
    long("wheel-lines", Number),
    long("wordwrap", Nothing),
];

/// The option --`name`: the one named so, else the one alone in
/// starting so. A capital first says which of a pair; the rest is in
/// any case.
fn by_name(name: &str) -> Option<&'static Opt> {
    let capital = |s: &str| s.starts_with(|c: char| c.is_ascii_uppercase());
    let typed = name.to_ascii_lowercase();
    let mut starts = OPTS
        .iter()
        .filter(|o| capital(o.long) == capital(name))
        .filter(|o| o.long.to_ascii_lowercase().starts_with(&typed));
    let first = starts.next()?;
    if first.long.len() == typed.len() {
        return Some(first);
    }
    let mut alone = Some(first);
    for o in starts {
        if o.long.len() == typed.len() {
            return Some(o);
        }
        alone = None;
    }
    alone
}

/// sh that fails when its input is empty, and else writes it out.
const FIRST_BYTE: &str = r#"b=$(dd bs=1 count=1 2>/dev/null | od -An -to1 | tr -d ' \n'); [ -n "$b" ] || exit 1; printf "\\$b"; exec cat"#;

/// The open command `lessopen`, the value of `$LESSOPEN`, asks for:
/// `sh` runs it with each %s the file's name. Its value starts with
/// `|`, for a command that prints the text; when the command prints
/// nothing the file is read as it is, unless the value starts with
/// `||` and the command succeeds. `None` for a command without its
/// one %s, and for one that prints the name of a file to read
/// instead, which vedi does not run.
pub(super) fn open_argv(lessopen: &str) -> Option<Vec<String>> {
    let cmd = lessopen.strip_prefix('|')?;
    let (cmd, may_be_empty) = match cmd.strip_prefix('|') {
        Some(cmd) => (cmd, true),
        None => (cmd, false),
    };
    // A - has it read standard input too, which no open command does.
    let cmd = cmd.strip_prefix('-').unwrap_or(cmd).trim();
    // %% is a %, and no name.
    const NAME: &str = "\u{0}";
    let cmd = cmd.replace("%%", "\u{1}").replace("%s", NAME);
    // less runs no command that names the file more or less than once.
    if cmd.matches(NAME).count() != 1 {
        return None;
    }
    // The name is one word however it is quoted.
    let cmd = cmd
        .replace("\"\u{0}\"", NAME)
        .replace("'\u{0}'", NAME)
        .replace(NAME, "\"$1\"")
        // Still escaped: the command is an open_cmd's, where %% is a %.
        .replace('\u{1}', "%%");
    let script = if may_be_empty {
        // Nothing printed is the text when the command succeeds, and
        // else the file is: its status comes back on a third pipe.
        [
            // In a shell of its own, which an exec in it replaces.
            "exec 4>&1; r=$({ { ( ",
            &cmd,
            "\n) 3>&- 4>&-; echo \"s$?\" >&3; } | { ",
            FIRST_BYTE,
            "; } >&4 3>&- || echo empty >&3; } 3>&1)\n",
            "case $r in *empty*) case $r in *s0*) ;; *) exec cat -- \"$1\" ;; esac ;; esac",
        ]
        .concat()
    } else {
        // The first byte is taken alone and written back, so what the
        // command prints passes as it is.
        format!("{{ {cmd}\n}} | {{ {FIRST_BYTE}; }} || exec cat -- \"$1\"")
    };
    Some(["sh", "-c", &script, "sh", "%s"].map(String::from).to_vec())
}

/// A prompt of less's -P as status_format text. What vedi has a field
/// for becomes it: %f, %F and %g the name, %l the line, %L the lines
/// and %p and %P the percentage, whichever line of the screen they ask
/// for. Any other % shows nothing. ?e becomes the condition `end`. A ?
/// on one of those fields is true, ?a is true after any text, and the
/// rest are false: only `end` is decided as the status line is drawn.
fn prompt_format(prompt: &str) -> String {
    let mut out = String::new();
    prompt_branch(&mut prompt.chars().peekable(), &mut out, false, false);
    out
}

/// Writes a prompt's text to `out`, up to the : or . that ends this
/// branch of a condition, which it returns; `inside` one, and `live`
/// inside one status_format decides.
fn prompt_branch(
    cs: &mut std::iter::Peekable<std::str::Chars>,
    out: &mut String,
    inside: bool,
    live: bool,
) -> Option<char> {
    // The letter after one of these says which line of the screen.
    let position = |c: char, cs: &mut std::iter::Peekable<std::str::Chars>| {
        if "bdlpP".contains(c) {
            cs.next_if(|p| "tmbBj".contains(*p));
        }
    };
    let text = |out: &mut String, c: char| match c {
        '{' => out.push_str("{{"),
        // A condition's text has no way to say one.
        '}' if live => {}
        '}' => out.push_str("}}"),
        '|' if live => out.push_str("||"),
        c if c.is_control() => {}
        c => out.push(c),
    };
    while let Some(c) = cs.next() {
        match c {
            '\\' => {
                if let Some(c) = cs.next() {
                    text(out, c);
                }
            }
            ':' | '.' if inside => return Some(c),
            // Outside a condition they end nothing.
            ':' | '.' => {}
            '?' => {
                let Some(c) = cs.next() else { break };
                position(c, cs);
                if c == 'e' {
                    out.push_str("{?end ");
                    if prompt_branch(cs, out, true, true) == Some(':') {
                        out.push('|');
                        prompt_branch(cs, out, true, true);
                    }
                    out.push('}');
                    continue;
                }
                let yes = match c {
                    'a' => !out.is_empty(),
                    'f' | 'l' | 'L' | 'p' | 'P' => true,
                    _ => false,
                };
                let mut unshown = String::new();
                let (then, otherwise) = match yes {
                    true => (&mut *out, &mut unshown),
                    false => (&mut unshown, &mut *out),
                };
                if prompt_branch(cs, then, true, live) == Some(':') {
                    prompt_branch(cs, otherwise, true, live);
                }
            }
            '%' => {
                let Some(c) = cs.next() else { break };
                position(c, cs);
                match c {
                    'f' | 'F' | 'g' => out.push_str("{name}"),
                    'l' => out.push_str("{line}"),
                    'L' => out.push_str("{lines}"),
                    'p' | 'P' => out.push_str("{percent}"),
                    't' => out.truncate(out.trim_end_matches(' ').len()),
                    _ => {}
                }
            }
            c => text(out, c),
        }
    }
    None
}

/// The edit command `lessedit`, the value of `$LESSEDIT`, asks for,
/// as an edit_cmd: %E is `editor`, %f and %g the file and %l the line.
/// A ? on the line or the file takes its first text, any other its
/// second, and any other % is nothing.
pub(super) fn edit_cmd(lessedit: &str, editor: &str) -> String {
    let mut out = String::new();
    let mut cs = lessedit.chars().peekable();
    // Each open condition, and whether the text of its being read is
    // left out: a false one's first, a true one's second.
    let mut hidden: Vec<bool> = Vec::new();
    while let Some(c) = cs.next() {
        let shown = !hidden.contains(&true);
        match c {
            '\\' => {
                if let (Some(c), true) = (cs.next(), shown) {
                    out.push(c);
                }
            }
            '?' => {
                let Some(c) = cs.next() else { break };
                if "bdlpP".contains(c) {
                    cs.next_if(|p| "tmbBj".contains(*p));
                }
                hidden.push(!matches!(c, 'l' | 'f'));
            }
            ':' if !hidden.is_empty() => {
                let last = hidden.last_mut().expect("a condition");
                *last = !*last;
            }
            '.' if !hidden.is_empty() => {
                hidden.pop();
            }
            '%' => {
                let Some(c) = cs.next() else { break };
                if "bdlpP".contains(c) {
                    cs.next_if(|p| "tmbBj".contains(*p));
                }
                if shown {
                    match c {
                        'E' => out.push_str(editor),
                        'f' | 'F' | 'g' => out.push_str("%s"),
                        'l' => out.push_str("%l"),
                        _ => {}
                    }
                }
            }
            c if shown => out.push(c),
            _ => {}
        }
    }
    out
}

/// The value at the start of `s`, after spaces, and what follows it.
fn value(s: &str, takes: Takes) -> (&str, &str) {
    let s = s.trim_start_matches(' ');
    let end = match takes {
        Nothing => 0,
        Number => s
            .char_indices()
            .find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || c == ',' || (c == '-' && i == 0)))
            .map_or(s.len(), |(i, _)| i),
        Text => s.find('$').unwrap_or(s.len()),
    };
    s.split_at(end)
}

/// The option $LESS ends on, and whether it is on: its value is the
/// first arg.
#[derive(Default)]
pub(super) struct Pending(Option<(&'static Opt, bool)>);

impl Options {
    /// Lays $LESS over `self`. Returns the option it ends on, whose
    /// value is the first arg.
    pub(super) fn less_env(&mut self, env: &str) -> Pending {
        Pending(self.less_scan(env))
    }

    /// Lays less's command line over `self`, after $LESS left
    /// `pending`, and returns the files: the args that are no option
    /// or value, and every arg after a --.
    pub(super) fn less_args(&mut self, pending: Pending, args: &[OsString]) -> Vec<OsString> {
        let mut pending = pending.0;
        let mut files = Vec::new();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let a = arg.to_string_lossy();
            // Never another option's value, which goes without one: a
            // run asked to be safe is.
            if a == "--secure" {
                (self.secure, pending) = (true, None);
            } else if let Some((opt, on)) = pending.take() {
                self.less_option(opt, on, &a);
            } else if a == "--" {
                // less drops each later -- too.
                files.extend(args.by_ref().filter(|a| *a != "--").cloned());
            } else if a == "+" {
                // A command of nothing.
            } else if a.len() > 1 && a.starts_with(['-', '+']) {
                pending = self.less_scan(&a);
            } else {
                files.push(arg.clone());
            }
        }
        files
    }

    /// Reads the options in `s`, an arg or $LESS. Returns the option
    /// `s` ends on, its value being the next arg, and whether it is
    /// on.
    fn less_scan(&mut self, mut s: &str) -> Option<(&'static Opt, bool)> {
        // -+ sets the options after it back to less's defaults.
        let mut on = true;
        loop {
            let c = s.chars().next()?;
            s = &s[c.len_utf8()..];
            let opt = match c {
                ' ' | '\t' | '$' => continue,
                '+' => {
                    let (cmd, rest) = value(s, Text);
                    // ++ is for every file, which here is the same.
                    self.less_command(cmd.strip_prefix('+').unwrap_or(cmd));
                    s = rest;
                    continue;
                }
                '-' if s.starts_with('-') => {
                    let end = s[1..]
                        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                        .map_or(s.len(), |i| i + 1);
                    let name = &s[1..end];
                    s = &s[end..];
                    // vedi's own, which less has no flag for: a run
                    // asked to be safe is, whoever reads its flags.
                    if name == "secure" {
                        self.secure = true;
                        continue;
                    }
                    let opt = by_name(name).filter(|_| !name.is_empty());
                    match (opt, s.strip_prefix('=')) {
                        (Some(o), Some(rest)) if o.takes != Nothing => s = rest,
                        // The value of an option that has none, or of
                        // one less lacks.
                        (_, Some(_)) => s = s.trim_start_matches(|c| c != ' ' && c != '\t'),
                        _ => {}
                    }
                    opt
                }
                '-' => {
                    on = !s.starts_with('+');
                    if !on {
                        s = &s[1..];
                    }
                    continue;
                }
                // -N is -zN.
                '0'..='9' => {
                    s = value(s, Number).1;
                    continue;
                }
                c => OPTS.iter().find(|o| o.short == Some(c)),
            };
            let Some(opt) = opt else { continue };
            if opt.takes == Nothing {
                self.less_option(opt, on, "");
                continue;
            }
            // less reads a value after -+ too, and drops it.
            if s.is_empty() {
                return Some((opt, on));
            }
            let (val, rest) = value(s, opt.takes);
            self.less_option(opt, on, val);
            s = rest;
        }
    }

    /// Sets what vedi has for `opt`; `on` false is -+, less's
    /// default.
    fn less_option(&mut self, opt: &Opt, on: bool, val: &str) {
        let yes_no = |yes: bool| if yes { "yes" } else { "no" };
        let (verb, val) = match opt.long {
            "help" => return self.help = true,
            "version" => return self.version = true,
            "quit-if-one-screen" => return self.quit_if_one_page = on,
            "no-lessopen" => return self.no_less_open = on,
            "long-prompt" | "LONG-PROMPT" => {
                self.less_prompt = match (on, opt.long) {
                    (false, _) => 0,
                    (true, "long-prompt") => 1,
                    (true, _) => 2,
                };
                return self.less_status();
            }
            "prompt" => {
                // Its first letter says which prompt; those for help,
                // = and waiting are none vedi shows.
                let (which, prompt) = match val.chars().next().filter(|_| on) {
                    Some('s') => (0, &val[1..]),
                    Some('m') => (1, &val[1..]),
                    Some('M') => (2, &val[1..]),
                    Some('h' | '=' | 'w') => return,
                    _ => (0, val),
                };
                self.less_prompts[which] = on.then(|| prompt_format(prompt));
                return self.less_status();
            }
            "pattern" => {
                let search = (on && !val.is_empty()).then(|| StartSearch::Search(Self::query(val)));
                return self.less_start(|o| o.start_search = search);
            }
            "chop-long-lines" => ("wrap", yes_no(!on).to_string()),
            "wordwrap" => ("wrap_style", if on { "word" } else { "char" }.to_string()),
            "LINE-NUMBERS" => ("line_numbers", yes_no(on).to_string()),
            "line-numbers" => ("line_numbers", "no".to_string()),
            "ignore-case" if on => ("search_case", "smart".to_string()),
            "IGNORE-CASE" if on => ("search_case", "insensitive".to_string()),
            "ignore-case" | "IGNORE-CASE" => ("search_case", "sensitive".to_string()),
            "raw-control-chars" | "RAW-CONTROL-CHARS" if on => ("view_style", "color".to_string()),
            "tabs" if on && val.contains(',') => {
                // less counts a stop's cells from 0, vedi its column
                // from 1.
                let stops: Option<Vec<String>> = val
                    .split(',')
                    .map(|n| Some((n.parse::<u16>().ok()?.checked_add(1)?).to_string()))
                    .collect();
                match stops {
                    Some(stops) => ("tab_stops", stops.join(",")),
                    None => return,
                }
            }
            "tabs" => {
                // The config's stops go too, with a width vedi takes.
                if !on || val.parse::<u16>().is_ok_and(|n| n > 0) {
                    let _ = self.setting(opt.long, "tab_stops", "none");
                }
                ("tab_width", if on { val } else { "8" }.to_string())
            }
            "jump-target" if !on => ("jump_row", "1".to_string()),
            // A fraction is of the screen; a line from the bottom has
            // no row here.
            "jump-target" => match val.strip_prefix('.') {
                Some(frac) => {
                    let digits: String = frac.chars().chain("00".chars()).take(2).collect();
                    ("jump_row", format!("{digits}%"))
                }
                None => ("jump_row", val.to_string()),
            },
            "incsearch" => ("search_as_typed", yes_no(on).to_string()),
            "quiet" | "QUIET" | "silent" | "SILENT" => ("bell", yes_no(!on).to_string()),
            "header" if !on => {
                // The config's columns go too.
                let _ = self.setting(opt.long, "pin_columns", "0");
                ("pin", "0".to_string())
            }
            "header" => {
                // Lines, columns, first line.
                let mut nums = val.split(',').map(|n| n.parse::<usize>().ok());
                let lines = nums.next().flatten().unwrap_or(0);
                let columns = nums.next().flatten().unwrap_or(0);
                let first = nums.next().flatten().unwrap_or(1).max(1);
                let _ = self.setting(opt.long, "pin_columns", &columns.to_string());
                let pin = match lines {
                    0 => "0".to_string(),
                    n => format!("{first}-{}", first.saturating_add(n - 1)),
                };
                ("pin", pin)
            }
            "no-init" | "redraw-on-quit" => ("keep_view_on_quit", yes_no(on).to_string()),
            "tilde" => ("end_markers", yes_no(!on).to_string()),
            "past-eof" => ("scroll_past_end", yes_no(on).to_string()),
            "quit-at-eof" | "QUIT-AT-EOF" => ("page_quits_at_end", yes_no(on).to_string()),
            "squeeze-blank-lines" => ("squeeze_blank_lines", yes_no(on).to_string()),
            _ => return,
        };
        // A value vedi does not take, such as a list of tab stops, is
        // passed over.
        let _ = self.setting(opt.long, verb, &val);
    }

    /// Sets status_format to the prompt less shows, when -P gave it
    /// one. A prompt with nothing vedi shows leaves the format as it
    /// was.
    fn less_status(&mut self) {
        let format = self.less_prompts[self.less_prompt].clone();
        let format = format.as_deref().unwrap_or("default");
        let set = self.lines.iter().rev();
        let now = set.flat_map(|l| l.strip_prefix("status_format ")).next();
        if now.unwrap_or("default") != format {
            let _ = self.setting("-P", "status_format", format);
        }
    }

    /// A pattern as less reads one: a ! first asks for the lines
    /// without a match.
    fn query(p: &str) -> Query {
        match p.strip_prefix('!') {
            Some(p) => Query {
                pattern: p.into(),
                negate: true,
            },
            None => p.into(),
        }
    }

    /// The +`cmd` vedi can start with: G and F, a line, a percentage,
    /// /, ? and &, with ! first for the lines without a match.
    fn less_command(&mut self, cmd: &str) {
        if cmd == "G" || cmd == "F" {
            return self.less_start(|o| o.follow = true);
        }
        if let Some(p) = cmd.strip_prefix('/').filter(|p| !p.is_empty()) {
            return self.less_start(|o| o.start_search = Some(StartSearch::Search(Self::query(p))));
        }
        if let Some(p) = cmd.strip_prefix('?').filter(|p| !p.is_empty()) {
            return self.less_start(|o| {
                o.start_search = Some(StartSearch::SearchBackward(Self::query(p)))
            });
        }
        if let Some(p) = cmd.strip_prefix('&').filter(|p| !p.is_empty()) {
            return self.less_start(|o| o.start_search = Some(StartSearch::Filter(Self::query(p))));
        }
        let digits = cmd.trim_end_matches(|c: char| !c.is_ascii_digit());
        let line = match (digits.parse::<usize>(), &cmd[digits.len()..]) {
            (Ok(n), "" | "g") if n > 0 => StartLine::Line(n),
            (Ok(n), "%" | "p") => StartLine::Percent(n),
            _ => return,
        };
        self.less_start(|o| o.start_line = Some(line));
    }

    /// Sets a start position in place of any before it: less runs its
    /// commands in turn, and the last one decides where it starts.
    fn less_start(&mut self, set: impl FnOnce(&mut Options)) {
        (self.start_line, self.follow, self.start_search) = Default::default();
        set(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::parse_invoked;

    fn oss(s: &[&str]) -> Vec<OsString> {
        s.iter().map(OsString::from).collect()
    }

    fn strs(s: &[&str]) -> Vec<String> {
        s.iter().map(|s| s.to_string()).collect()
    }

    /// The options and files of less's `args`, after `less` as $LESS.
    fn less(args: &[&str], less: &str) -> (Options, Vec<OsString>) {
        parse_invoked(&oss(args), "", less, true).unwrap()
    }

    fn lines(args: &[&str]) -> Vec<String> {
        less(args, "").0.lines
    }

    /// Each option vedi has a flag for sets it.
    #[test]
    fn options_set_flags() {
        for (args, want) in [
            (&["-S"][..], &["wrap no"][..]),
            (&["--chop-long-lines"], &["wrap no"]),
            (&["-N"], &["line_numbers yes"]),
            (&["-n"], &["line_numbers no"]),
            (&["--LINE-NUMBERS"], &["line_numbers yes"]),
            (&["--line-numbers"], &["line_numbers no"]),
            (&["-i"], &["search_case smart"]),
            (&["-I"], &["search_case insensitive"]),
            (&["-R"], &["view_style color"]),
            (&["-r"], &["view_style color"]),
            (&["-x4"], &["tab_stops none", "tab_width 4"]),
            (&["-x", "4"], &["tab_stops none", "tab_width 4"]),
            (&["--tabs=4"], &["tab_stops none", "tab_width 4"]),
            (&["--tabs", "4"], &["tab_stops none", "tab_width 4"]),
            (&["-x9,17"], &["tab_stops 10,18"]),
            (
                &["-x9,17", "-x4"],
                &["tab_stops 10,18", "tab_stops none", "tab_width 4"],
            ),
            (&["-j5"], &["jump_row 5"]),
            (&["-j.5"], &["jump_row 50%"]),
            (&["--jump-target", ".25"], &["jump_row 25%"]),
            (&["-j-2"], &[]),
            (&["--incsearch"], &["search_as_typed yes"]),
            (&["-q"], &["bell no"]),
            (&["-Q"], &["bell no"]),
            (&["--header=2,3"], &["pin_columns 3", "pin 1-2"]),
            (
                &["--header=2,3", "--header=1"],
                &["pin_columns 3", "pin 1-2", "pin_columns 0", "pin 1-1"],
            ),
            (&["-x0"], &[]),
            (&["--header=2"], &["pin_columns 0", "pin 1-2"]),
            (&["--header", "2,0,5"], &["pin_columns 0", "pin 5-6"]),
            (&["--header=0"], &["pin_columns 0", "pin 0"]),
            (&["-X"], &["keep_view_on_quit yes"]),
            (&["--redraw-on-quit"], &["keep_view_on_quit yes"]),
            (&["-~"], &["end_markers no"]),
            (&["--past-eof"], &["scroll_past_end yes"]),
            (&["-s"], &["squeeze_blank_lines yes"]),
            (&["-e"], &["page_quits_at_end yes"]),
            (&["-E"], &["page_quits_at_end yes"]),
            (&["--wordwrap"], &["wrap_style word"]),
            (
                &["-SN", "-i"],
                &["wrap no", "line_numbers yes", "search_case smart"],
            ),
            (&["-x4S"], &["tab_stops none", "tab_width 4", "wrap no"]),
        ] {
            assert_eq!(lines(args), strs(want), "{args:?}");
        }
        assert!(less(&["-F"], "").0.quit_if_one_page);
        assert!(less(&["--quit-if-one-screen"], "").0.quit_if_one_page);
        assert!(less(&["-V"], "").0.version);
        assert!(less(&["-?"], "").0.help);
        assert!(less(&["--help"], "").0.help);
    }

    /// -+ sets the options after it back to less's defaults.
    #[test]
    fn plus_resets() {
        for (args, want) in [
            (&["-+S"][..], &["wrap yes"][..]),
            (&["-+SN"], &["wrap yes", "line_numbers no"]),
            (&["-+S", "-N"], &["wrap yes", "line_numbers yes"]),
            (&["-+i"], &["search_case sensitive"]),
            (&["-+x", "4"], &["tab_stops none", "tab_width 8"]),
            (&["-+x4S"], &["tab_stops none", "tab_width 8", "wrap yes"]),
            (&["-+R"], &[]),
        ] {
            assert_eq!(lines(args), strs(want), "{args:?}");
        }
        let (o, files) = less(&["-+F", "-+x", "4", "f"], "-F");
        assert!(!o.quit_if_one_page);
        assert_eq!(files, oss(&["f"]));
    }

    /// An option vedi has nothing for is passed over with its value,
    /// as is one less does not have; nothing is an error.
    #[test]
    fn passes_over_the_rest() {
        for args in [
            &["-KMdf", "f"][..],
            &["-b", "64", "-h0", "-y", "3", "-z-2", "-#.5", "f"],
            &["-5", "f"],
            &["-Dd+r -S", "-k", "keys", "-o", "log", "-t", "tag", "f"],
            &["-Dd+r$Du+b", "-T", "tags", "f"],
            &["--mouse", "--wheel-lines=3", "--use-color", "f"],
            &["--color", "-S", "--match-shift", ".5", "f"],
            &["--mouse=1", "--no-such-option", "--no-such=1", "-Z", "f"],
            &["--", "f"],
            &["--color=d+r", "--", "f"],
            &["-K", "f"],
            &["-b", "64", "--", "f"],
            &["--qui", "f"],
        ] {
            let (o, files) = less(args, "");
            assert_eq!((o.lines, files), (vec![], oss(&["f"])), "{args:?}");
        }
    }

    /// $LESSEDIT's %E, file and line are the editor and edit_cmd's %s
    /// and %l; a condition on another thing takes its second text.
    #[test]
    fn edit_cmds() {
        for (lessedit, want) in [
            ("%E ?lm+%lm. %g", "vim +%l %s"),
            ("%E %f", "vim %s"),
            ("code -g %g:%lt", "code -g %s:%l"),
            ("?x%x:%E. %f", "vim %s"),
            ("?b%b:?lm+%lm.. %g", "+%l %s"),
            ("?lm+%lm:none. %g", "+%l %s"),
            ("?b?lm+%lm.:x. %g", "x %s"),
            ("a\\%b %i", "a%b "),
        ] {
            assert_eq!(edit_cmd(lessedit, "vim"), want, "{lessedit:?}");
        }
    }

    /// -P's prompt is the status_format, where vedi has its fields.
    #[test]
    fn prompts() {
        for (prompt, want) in [
            ("%f", "{name}"),
            ("%F %g", "{name} {name}"),
            ("line %lt-%lb/%L", "line {line}-{line}/{lines}"),
            ("%pB\\% %Pt\\%", "{percent}% {percent}%"),
            (
                "byte %bB of %s, page %dt of %D, %i of %m %x%E%c",
                "byte  of , page  of ,  of  ",
            ),
            ("a  %t.", "a"),
            ("{%l}", "{{{line}}}"),
            ("?f%f:none.", "{name}"),
            ("?e(END):more.", "{?end (END)|more}"),
            ("?ltline %lt:byte %bB.", "line {line}"),
            ("?bBbyte %bB:?pB%pB\\%:none..", "{percent}%"),
            ("?e(END) ?x- Next\\: %x.:%f.", "{?end (END) |{name}}"),
            ("?ea|b}c.", "{?end a||bc}"),
            ("?a,.x?a,.", "x,"),
            ("a\\?b\\:c\\.d\\%", "a?b:c.d%"),
            (
                "?f%f .?n?m(%T %i of %m) ..?ltlines %lt-%lb?L/%L. :byte %bB?s/%s. .?e(END) ?x- Next\\: %x.:?pB%pB\\%..%t",
                "{name} lines {line}-{line}/{lines} {?end (END) |{percent}%}",
            ),
            ("?e(END)", "{?end (END)}"),
            ("%", ""),
            ("?", ""),
        ] {
            assert_eq!(prompt_format(prompt), want, "{prompt:?}");
        }
    }

    /// -P sets the short prompt, or the one its first letter names;
    /// -m and -M say which shows.
    #[test]
    fn prompt_options() {
        for (args, want) in [
            (&["-P%f"][..], &["status_format {name}"][..]),
            (&["-Ps%f"], &["status_format {name}"]),
            (&["--prompt=%f"], &["status_format {name}"]),
            (&["-P", "line %l"], &["status_format line {line}"]),
            (&["-Pm%l"], &[]),
            (&["-PM%l", "-Ph%f", "-P=%f", "-Pw%f"], &[]),
            (&["-Pm%l", "-m"], &["status_format {line}"]),
            (&["-M", "-PM%L"], &["status_format {lines}"]),
            (
                &["-P%f", "-m"],
                &["status_format {name}", "status_format default"],
            ),
            (
                &["-P%f", "-Pm%l", "-m", "-+m"],
                &[
                    "status_format {name}",
                    "status_format {line}",
                    "status_format {name}",
                ],
            ),
            (
                &["-P%f", "-+P", "x"],
                &["status_format {name}", "status_format default"],
            ),
            (&["-P?e(END)"], &["status_format {?end (END)}"]),
            (&["-P?x%x."], &[]),
            (&["-m"], &[]),
        ] {
            assert_eq!(lines(args), strs(want), "{args:?}");
        }
    }

    /// A name after -- may stop where no other option's goes on, and
    /// its first letter's case says which of a pair.
    #[test]
    fn long_names() {
        for (name, want) in [
            ("chop", Some("chop-long-lines")),
            ("quit-if", Some("quit-if-one-screen")),
            ("quit", None),
            ("quit-at-eof", Some("quit-at-eof")),
            ("QUIT-AT-EOF", Some("QUIT-AT-EOF")),
            ("Quit-at-eof", Some("QUIT-AT-EOF")),
            ("LINE", Some("LINE-NUMBERS")),
            ("line-numbers", Some("line-numbers")),
            ("line-num", None),
            ("line-num-width", Some("line-num-width")),
            ("mouse", Some("mouse")),
            ("tab", Some("tabs")),
            ("status-line", Some("status-line")),
            ("bogus", None),
        ] {
            assert_eq!(by_name(name).map(|o| o.long), want, "{name}");
        }
    }

    /// $LESSOPEN's command is run by sh, the name its one argument;
    /// one pipe falls back to the file when nothing is printed.
    #[test]
    fn lessopen() {
        let argv = |s: &str| open_argv(s).map(|a| a.join("\u{1}"));
        let sh = |script: &str| Some(["sh", "-c", script, "sh", "%s"].join("\u{1}"));
        let fallback = format!("| {{ {FIRST_BYTE}; }} || exec cat -- \"$1\"");
        let or_empty = |cmd: &str| {
            sh(&[
                "exec 4>&1; r=$({ { ( ",
                cmd,
                "\n) 3>&- 4>&-; echo \"s$?\" >&3; } | { ",
                FIRST_BYTE,
                "; } >&4 3>&- || echo empty >&3; } 3>&1)\n",
                "case $r in *empty*) case $r in *s0*) ;; *) exec cat -- \"$1\" ;; esac ;; esac",
            ]
            .concat())
        };
        assert_eq!(argv("||lesspipe %s"), or_empty("lesspipe \"$1\""));
        assert_eq!(argv("||- lesspipe '%s'"), or_empty("lesspipe \"$1\""));
        assert_eq!(
            argv("| /usr/bin/lesspipe.sh \"%s\""),
            sh(&format!("{{ /usr/bin/lesspipe.sh \"$1\"\n}} {fallback}"))
        );
        assert_eq!(argv("||printf '%%s' %s"), or_empty("printf '%%s' \"$1\""));
        for none in [
            "",
            "|",
            "||-",
            "lesspipe %s",
            "|lesspipe",
            "|cat %s %s",
            "|cat %%s",
        ] {
            assert_eq!(argv(none), None, "{none:?}");
        }
        assert!(less(&["--secure"], "").0.secure);
        assert!(less(&["-L"], "").0.no_less_open);
        assert!(less(&["--no-lessopen"], "").0.no_less_open);
        assert!(!less(&["-+L"], "-L").0.no_less_open);
    }

    /// The files are the args that are no option or value, and all
    /// after a --.
    #[test]
    fn files() {
        for (args, want) in [
            (&[][..], &[][..]),
            (&["a", "b"], &["a", "b"]),
            (&["-S", "a", "-N", "b"], &["a", "b"]),
            (&["a", "-x", "4", "b"], &["a", "b"]),
            (&["a", "--", "-N", "--", "b"], &["a", "-N", "b"]),
            (&["-x", "-S", "a"], &["a"]),
            (&["+", "a"], &["a"]),
            (&["-", "a"], &["-", "a"]),
            (&["-S", "--", "-N", "+G"], &["-N", "+G"]),
            (&["-p", "a", "b"], &["b"]),
            (&["+G", "a"], &["a"]),
        ] {
            assert_eq!(less(args, "").1, oss(want), "{args:?}");
        }
    }

    /// A + command vedi can start with is the start position, the
    /// last of them; -p is a search.
    #[test]
    fn start() {
        type Set = fn(&mut Options);
        let not = |pattern: &str| Query {
            pattern: pattern.into(),
            negate: true,
        };
        let cases: &[(&[&str], Set)] = &[
            (&["+G"], |o| o.follow = true),
            (&["+F"], |o| o.follow = true),
            (&["++G"], |o| o.follow = true),
            (&["+12"], |o| o.start_line = Some(StartLine::Line(12))),
            (&["+12g"], |o| o.start_line = Some(StartLine::Line(12))),
            (&["+50%"], |o| o.start_line = Some(StartLine::Percent(50))),
            (&["+50p"], |o| o.start_line = Some(StartLine::Percent(50))),
            (&["+/a b"], |o| {
                o.start_search = Some(StartSearch::Search("a b".into()))
            }),
            (&["+&a"], |o| {
                o.start_search = Some(StartSearch::Filter("a".into()))
            }),
            (&["-pa"], |o| {
                o.start_search = Some(StartSearch::Search("a".into()))
            }),
            (&["--pattern", "a"], |o| {
                o.start_search = Some(StartSearch::Search("a".into()))
            }),
            (&["+/a$"], |o| {
                o.start_search = Some(StartSearch::Search("a".into()))
            }),
            (&["+G", "+5"], |o| o.start_line = Some(StartLine::Line(5))),
            (&["+/a", "+G"], |o| o.follow = true),
            (&["+0"], |_| {}),
            (&["+/"], |_| {}),
            (&["+q"], |_| {}),
            (&["+?a"], |o| {
                o.start_search = Some(StartSearch::SearchBackward("a".into()))
            }),
        ];
        for &(args, set) in cases {
            let mut want = Options {
                less_flags: true,
                ..Options::default()
            };
            set(&mut want);
            assert_eq!(less(args, "").0, want, "{args:?}");
        }
        assert_eq!(
            less(&["+/!a"], "").0.start_search,
            Some(StartSearch::Search(not("a")))
        );
        assert_eq!(
            less(&["-p", "!a"], "").0.start_search,
            Some(StartSearch::Search(not("a")))
        );
        assert_eq!(
            less(&["+&!a"], "").0.start_search,
            Some(StartSearch::Filter(not("a")))
        );
    }

    /// $LESS holds options with or without their dashes, a value
    /// ending at a $ or the string's end; the command line wins.
    #[test]
    fn env() {
        for (env, args, want) in [
            (
                "FRX",
                &[][..],
                &["view_style color", "keep_view_on_quit yes"][..],
            ),
            ("-S -N", &[], &["wrap no", "line_numbers yes"]),
            ("-Pprompt$-S", &[], &["status_format prompt", "wrap no"]),
            (
                "-x4 --wordwrap -i",
                &[],
                &[
                    "tab_stops none",
                    "tab_width 4",
                    "wrap_style word",
                    "search_case smart",
                ],
            ),
            (
                "--tabs=4 -S",
                &[],
                &["tab_stops none", "tab_width 4", "wrap no"],
            ),
            ("-S", &["-+S"], &["wrap no", "wrap yes"]),
            (
                "-x",
                &["4", "-S"],
                &["tab_stops none", "tab_width 4", "wrap no"],
            ),
            ("-P", &["%f", "-S"], &["status_format {name}", "wrap no"]),
            ("--tabs=", &["4"], &["tab_stops none", "tab_width 4"]),
            ("-x ", &["-S"], &["wrap no"]),
        ] {
            assert_eq!(less(args, env).0.lines, strs(want), "{env:?} {args:?}");
        }
        assert!(less(&[], "FRX").0.quit_if_one_page);
        assert!(less(&[], "+G").0.follow);
        // A start position on the command line replaces $LESS's.
        let o = less(&["+5"], "+G").0;
        assert_eq!((o.follow, o.start_line), (false, Some(StartLine::Line(5))));
    }
}
