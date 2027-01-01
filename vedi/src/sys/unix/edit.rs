//! Opens a file in the user's editor or a built-in page in another vedi.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::OpenOptionsExt;
use std::process::{Command, ExitStatus};

use super::proc;

/// Runs the editor on the file `path` at `line`, 1-based, and waits for
/// it: `edit_cmd`, an argv, else `$VISUAL`, else `$EDITOR`, else vi. The
/// error is what the status line says.
pub fn edit(edit_cmd: Option<&[String]>, path: &OsStr, line: usize) -> Result<(), String> {
    let (cmd, name) = match edit_cmd {
        Some(argv) => {
            let cmd = from_template(argv, path, line)
                .ok_or_else(|| "edit_cmd takes a command".to_string())?;
            (cmd, argv[0].clone())
        }
        None => {
            let editor = editor(env::var_os("VISUAL"), env::var_os("EDITOR"));
            let cmd = command(&editor, line, path);
            (cmd, editor.to_string_lossy().into_owned())
        }
    };
    let status = on_tty(cmd)?;
    if !status.success() {
        return Err(format!("{name}: {status}"));
    }
    Ok(())
}

/// Set for a child pager: the `exit` action there ends it with
/// `EXITED`, for the one that ran it to quit too.
const UNDER: &str = "VEDI_DOCS_UNDER";

/// The status of a child pager that `exit` left.
pub const EXITED: u8 = 3;

/// Whether this vedi was run by another's `docs` or `tutorial`.
pub fn under_page() -> bool {
    env::var_os(UNDER).is_some()
}

/// Runs this vedi on its docs or tutorial and waits for it. The program is the
/// one running, never one found by name. Whether `exit` left it.
pub fn read_page(page: crate::app::Page) -> Result<bool, String> {
    let exe = env::current_exe().map_err(|e| format!("vedi: {e}"))?;
    let mut cmd = Command::new(exe);
    cmd.arg(match page {
        crate::app::Page::Tutorial => "--tutorial",
        crate::app::Page::Docs => "--docs",
    })
    .env(UNDER, "1");
    let status = on_tty(cmd)?;
    match status.code() {
        Some(0) => Ok(false),
        Some(c) if c == i32::from(EXITED) => Ok(true),
        _ => Err(format!("vedi: {status}")),
    }
}

/// Runs `cmd` on the terminal and waits for it.
fn on_tty(mut cmd: Command) -> Result<ExitStatus, String> {
    // stdin may be a pipe, and stdout one too.
    let tty = File::options()
        .read(true)
        .write(true)
        .open("/dev/tty")
        .map_err(|e| format!("open /dev/tty: {e}"))?;
    let (input, output) = (tty.try_clone(), tty.try_clone());
    cmd.stdin(input.map_err(|e| e.to_string())?)
        .stdout(output.map_err(|e| e.to_string())?)
        .stderr(tty);
    let prog = cmd.get_program().to_string_lossy().into_owned();
    proc::run_in_place(&mut cmd).map_err(|e| format!("exec {prog}: {e}"))
}

/// The first set and not empty.
fn editor(visual: Option<OsString>, editor: Option<OsString>) -> OsString {
    [visual, editor]
        .into_iter()
        .flatten()
        .find(|e| !e.is_empty())
        .unwrap_or_else(|| "vi".into())
}

/// The most of a file read to find the editor's line, and the most of
/// one line held: a longer line matches none.
const FIND_MAX: u64 = 1 << 30;
const LINE_MAX: u64 = 1 << 20;

/// `find_line` in the file `name`. None unless it is a regular file:
/// the name is opened again, and one replaced since by a FIFO or a
/// device would block the open or never end.
pub fn line_in(name: &OsStr, text: &str, near: usize) -> Option<usize> {
    let f = File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(name)
        .ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    find_within(BufReader::new(f), FIND_MAX, text, near)
}

/// `unsqueezed` in the file `name`, a regular file as `line_in` has it.
pub fn unsqueezed_in(name: &OsStr, n: usize) -> Option<usize> {
    let f = File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(name)
        .ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    unsqueezed(BufReader::new(f).take(FIND_MAX), n)
}

/// The 1-based line of `file` that is line `n` once each run of blank
/// lines is read as its first, as squeeze_blank_lines reads them.
pub fn unsqueezed(mut file: impl BufRead, n: usize) -> Option<usize> {
    let (mut kept, mut blank, mut head) = (0, false, Vec::new());
    for line in 1.. {
        // Two bytes tell a blank line; the rest is passed over.
        head.clear();
        if (&mut file).take(2).read_until(b'\n', &mut head).ok()? == 0 {
            break;
        }
        if !head.ends_with(b"\n") {
            file.skip_until(b'\n').ok()?;
        }
        let was = std::mem::replace(&mut blank, head == b"\n" || head == b"\r\n");
        kept += usize::from(!(was && blank));
        if kept == n {
            return Some(line);
        }
    }
    None
}

/// The 1-based line of `file` reading `text`, nearest line `near`, the
/// earlier on a tie. Runs of whitespace count as one space and ends
/// are trimmed: a command may expand tabs. A blank line matches none:
/// through a command that reflows, the nearest blank is a guess.
pub fn find_line(file: impl BufRead, text: &str, near: usize) -> Option<usize> {
    find_within(file, u64::MAX, text, near)
}

/// `find_line` in the first `left` bytes of `file`.
fn find_within(mut file: impl BufRead, mut left: u64, text: &str, near: usize) -> Option<usize> {
    let want = squeezed(text);
    if want.is_empty() {
        return None;
    }
    let (mut before, mut line) = (None, Vec::new());
    for n in 1.. {
        line.clear();
        let most = LINE_MAX.min(left);
        match (&mut file).take(most).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(read) => left -= read as u64,
        }
        if !line.ends_with(b"\n") && line.len() as u64 == most {
            // Cut where the reading ends, the line is not whole: what
            // is left of it may be another line's text.
            if left == 0 {
                break;
            }
            match (&mut file).take(left).skip_until(b'\n') {
                Ok(skipped) => left -= skipped as u64,
                Err(_) => break,
            }
            continue;
        }
        if squeezed(&String::from_utf8_lossy(&line)) != want {
            continue;
        }
        if n < near {
            before = Some(n);
            continue;
        }
        // The first at or after `near` is the nearest of those after.
        return match before {
            Some(b) if near - b <= n - near => Some(b),
            _ => Some(n),
        };
    }
    before
}

fn squeezed(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `path`, with ./ before a name the editor would take for an option or
/// a line: one starting with - or +.
fn as_arg(path: &OsStr) -> OsString {
    let mut file = OsString::new();
    if path.as_bytes().starts_with(b"-") || path.as_bytes().starts_with(b"+") {
        file.push("./");
    }
    file.push(path);
    file
}

/// `argv` with each %l replaced by `line` and each %s by `path`, or
/// `path` appended when there is no %s; `None` for an empty argv.
fn from_template(argv: &[String], path: &OsStr, line: usize) -> Option<Command> {
    let file = as_arg(path);
    let line = line.to_string();
    let subst = |arg: &str| {
        let mut out = Vec::new();
        for (i, part) in arg.split("%s").enumerate() {
            if i > 0 {
                out.extend_from_slice(file.as_bytes());
            }
            out.extend_from_slice(part.replace("%l", &line).as_bytes());
        }
        OsString::from_vec(out)
    };
    let (prog, rest) = argv.split_first()?;
    let mut cmd = Command::new(subst(prog));
    cmd.args(rest.iter().map(|a| subst(a)));
    if !argv.iter().any(|a| a.contains("%s")) {
        cmd.arg(&file);
    }
    Some(cmd)
}

/// How an editor is told the line to open a file at.
#[derive(Clone, Copy, PartialEq, Debug)]
enum LineArg {
    /// `+LINE FILE`, as vi and most terminal editors take it.
    Plus,
    /// `-g FILE:LINE`, as VS Code and its forks take it.
    Goto,
    /// `FILE:LINE`.
    Suffix,
    /// `-l LINE FILE`, as TextMate takes it.
    DashL,
}

/// The way `editor`'s program, its first word, takes a line.
fn line_arg(editor: &OsStr) -> LineArg {
    let first = editor
        .as_bytes()
        .split(u8::is_ascii_whitespace)
        .find(|w| !w.is_empty())
        .unwrap_or_default();
    let name = first.rsplit(|&b| b == b'/').next().unwrap_or_default();
    match name {
        b"code" | b"code-insiders" | b"codium" | b"vscodium" | b"cursor" | b"windsurf" => {
            LineArg::Goto
        }
        b"subl" | b"zed" | b"hx" | b"helix" => LineArg::Suffix,
        b"mate" => LineArg::DashL,
        _ => LineArg::Plus,
    }
}

/// `editor` on `path` at `line`, in the editor's own syntax, through sh:
/// an editor is often a command with arguments, as `code --wait` is.
fn command(editor: &OsStr, line: usize, path: &OsStr) -> Command {
    let mut script = editor.to_os_string();
    script.push(r#" "$@""#);
    let file = as_arg(path);
    let mut at = file.clone();
    at.push(format!(":{line}"));
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(script).arg("sh");
    match line_arg(editor) {
        LineArg::Plus => cmd.arg(format!("+{line}")).arg(file),
        LineArg::Goto => cmd.arg("-g").arg(at),
        LineArg::Suffix => cmd.arg(at),
        LineArg::DashL => cmd.arg("-l").arg(line.to_string()).arg(file),
    };
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(cmd: &Command) -> Vec<String> {
        let prog = cmd.get_program().to_string_lossy().into_owned();
        let rest = cmd.get_args().map(|a| a.to_string_lossy().into_owned());
        std::iter::once(prog).chain(rest).collect()
    }

    #[test]
    fn editor_falls_back() {
        let s = |v: &str| Some(OsString::from(v));
        assert_eq!(editor(s("nvim"), s("nano")), "nvim");
        assert_eq!(editor(s(""), s("nano")), "nano");
        assert_eq!(editor(None, s("")), "vi");
        assert_eq!(editor(None, None), "vi");
    }

    #[test]
    fn command_line() {
        let run = |editor: &str, path: &str| {
            let a = args(&command(OsStr::new(editor), 7, OsStr::new(path)));
            assert_eq!(a[..4], ["sh", "-c", &format!(r#"{editor} "$@""#), "sh"]);
            a[4..].join(" ")
        };
        assert_eq!(run("nvim", "-a b"), "+7 ./-a b");
        assert_eq!(run("nvim", "+3"), "+7 ./+3");
        assert_eq!(run("code --wait", "f"), "-g f:7");
        assert_eq!(run("/usr/local/bin/code", "f"), "-g f:7");
        assert_eq!(run("hx", "f"), "f:7");
        assert_eq!(run("mate -w", "f"), "-l 7 f");
        assert_eq!(run("vim-ish", "f"), "+7 f");
    }

    #[test]
    fn template() {
        let run = |argv: &[&str], path: &str| {
            let argv: Vec<String> = argv.iter().map(|a| a.to_string()).collect();
            args(&from_template(&argv, OsStr::new(path), 7).unwrap()).join(" ")
        };
        assert_eq!(run(&["code", "-g", "%s:%l"], "f"), "code -g f:7");
        assert_eq!(run(&["nvim", "+%l"], "-a"), "nvim +7 ./-a");
        assert_eq!(run(&["e", "%s", "%s"], "f%l"), "e f%l f%l");
        assert!(from_template(&[], OsStr::new("f"), 7).is_none());
    }

    #[test]
    fn line_by_text() {
        let file = &b"fn a() {\n\tx  = 1;\n}\n\nfn b() {\n\tx  = 1;\n}\n"[..];
        assert_eq!(find_line(file, "    x = 1;", 1), Some(2));
        assert_eq!(find_line(file, "    x = 1;", 5), Some(6));
        assert_eq!(find_line(file, "x = 1;", 4), Some(2));
        assert_eq!(find_line(file, "}", 3), Some(3));
        assert_eq!(find_line(file, "}", 9), Some(7));
        assert_eq!(find_line(file, "fn b() {", 9), Some(5));
        assert_eq!(find_line(file, "y", 2), None);
        assert_eq!(find_line(file, "  ", 4), None);
        assert_eq!(find_line(&b"a\r\nb"[..], "b", 1), Some(2));
    }

    /// A line too long to hold matches none, and counts as one line.
    #[test]
    fn line_too_long_to_hold() {
        let long = "x ".repeat(LINE_MAX as usize);
        let file = format!("{long}\nx\n{long}");
        assert_eq!(find_line(file.as_bytes(), "x", 1), Some(2));
        assert_eq!(find_line(file.as_bytes(), long.trim_end(), 1), None);
    }

    /// A line cut where the reading ends is not whole, and matches
    /// none: an earlier match stands.
    #[test]
    fn line_cut_where_the_reading_ends() {
        let file = &b"target\nother\ntarget suffix\n"[..];
        assert_eq!(find_within(file, 19, "target", 3), Some(1));
        assert_eq!(find_within(file, 20, "target", 3), Some(1));
        assert_eq!(find_within(file, 13, "other", 1), Some(2));
        assert_eq!(find_within(file, 12, "other", 1), None);
        assert_eq!(find_within(&b"a\ntarget"[..], 8, "target", 1), None);
        assert_eq!(find_within(&b"a\ntarget"[..], 9, "target", 1), Some(2));
    }

    /// A name that is no regular file is not read: opening a FIFO with
    /// no writer would not return.
    #[test]
    fn line_in_a_regular_file_alone() {
        let dir = std::env::temp_dir().join(format!("vedi-edit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, fifo) = (dir.join("file"), dir.join("fifo"));
        std::fs::write(&file, "one\ntwo\n").unwrap();
        assert!(
            Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .unwrap()
                .success()
        );
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let found = [&file, &fifo, &dir].map(|p| line_in(p.as_os_str(), "two", 1));
            let _ = std::fs::remove_dir_all(&dir);
            let _ = tx.send(found);
        });
        let found = rx.recv_timeout(std::time::Duration::from_secs(10));
        assert_eq!(found, Ok([Some(2), None, None]));
    }
}
