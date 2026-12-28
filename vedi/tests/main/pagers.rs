//! vedi as the pager of programs that run less. Each runs on a pty with
//! `less` on PATH a link to vedi, and is skipped where it is not
//! installed.

use super::*;

const ENTER: &[u8] = b"\x1b[?1049h";
const LEAVE: &[u8] = b"\x1b[?1049l";

/// `program` in `d`, where `less` and `vedi` are vedi: `d`/bin holds the
/// links, first on PATH. PAGER names less, since a git or man may be
/// built to run another pager when nothing names one. No other variable
/// names a pager or sets one up, and git reads no config but the
/// repository's.
fn pages_with_vedi(d: &TempDir, program: &Path, args: &[&str]) -> Command {
    let bin = d.0.join("bin");
    fs::create_dir_all(&bin).unwrap();
    for name in ["less", "vedi"] {
        let link = bin.join(name);
        if !link.exists() {
            std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_vedi"), &link).unwrap();
        }
    }
    let path = std::env::var_os("PATH").unwrap();
    let path = std::iter::once(bin).chain(std::env::split_paths(&path));
    let mut c = Command::new(program);
    c.args(args).current_dir(&d.0);
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy();
        let prefixed = ["GIT_", "BAT_", "DELTA_", "SYSTEMD_"]
            .iter()
            .any(|p| k.starts_with(p));
        if prefixed || ["PAGER", "MANPAGER", "MANLESS", "MANOPT", "MANWIDTH"].contains(&&*k) {
            c.env_remove(&*k);
        }
    }
    c.env("PATH", std::env::join_paths(path).unwrap())
        .env("HOME", &d.0)
        .env("TERM", "xterm-256color")
        .env("PAGER", "less")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    in_session(c, &d.0)
}

/// Runs `c` with the pty its terminal, as a shell runs it.
fn at_terminal(c: Command, steps: &[(&'static [u8], &'static [u8])]) -> Out {
    let steps: Vec<_> = steps
        .iter()
        .map(|&(want, keys)| (want, Then::Type(keys)))
        .collect();
    on_pty_then(c, Streams::Pty, &steps)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn paged(out: &Out) -> bool {
    out.pty.windows(ENTER.len()).any(|b| b == ENTER)
}

/// What the terminal was sent once vedi left the alternate screen for
/// the last time: what stays above the prompt.
fn left_behind(out: &Out) -> String {
    let at = out.pty.windows(LEAVE.len()).rposition(|b| b == LEAVE);
    text(&out.pty[at.expect("vedi paged") + LEAVE.len()..])
}

/// git, with a repository in `d` on branch main: commits c1 to c9, the
/// newest c9, then f.txt changed since.
fn git(d: &TempDir) -> Option<PathBuf> {
    let git = on_path("git")?;
    d.file("f.txt", "old\n");
    let id = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
    let subjects: Vec<String> = (1..=9).map(|i| format!("c{i}")).collect();
    let mut steps: Vec<Vec<&str>> = vec![vec!["init", "-q", "-b", "main"], vec!["add", "f.txt"]];
    for s in &subjects {
        steps.push([&id[..], &["commit", "-q", "--allow-empty", "-m", s]].concat());
    }
    for args in steps {
        let out = run(pages_with_vedi(d, &git, &args), None);
        assert_eq!(out.code, 0, "git {args:?}: {}", out.stderr);
    }
    d.file("f.txt", "new\n");
    Some(git)
}

// git sets LESS=FRX. With F, text that fits is printed, colors and all,
// by a link named less and by --less-flags alike.
#[test]
fn git_prints_what_fits() {
    let d = TempDir::new();
    let Some(git) = git(&d) else {
        eprintln!("skip: no git");
        return;
    };
    for pager in [None, Some("vedi --less-flags")] {
        let mut c = pages_with_vedi(&d, &git, &["branch"]);
        c.envs(pager.map(|p| ("GIT_PAGER", p)));
        let out = at_terminal(c, &[]);
        assert_eq!(out.code, 0, "{pager:?}");
        assert_eq!(text(&out.pty), "* \x1b[32mmain\x1b[m\r\n", "{pager:?}");
    }
}

// With X, the view stays on the screen after quitting: the four rows
// above the status line.
#[test]
fn git_keeps_the_view() {
    let d = TempDir::new();
    let Some(git) = git(&d) else {
        eprintln!("skip: no git");
        return;
    };
    let c = pages_with_vedi(&d, &git, &["log", "--format=%s"]);
    let out = at_terminal(c, &[(ENTER, b""), (b"c9", b"q")]);
    assert_eq!(out.code, 0);
    assert_eq!(left_behind(&out), "c9\r\nc8\r\nc7\r\nc6\r\n");
}

// git leaves a LESS that is set alone. Without F the pager opens for
// text that fits, and without X nothing stays.
#[test]
fn git_leaves_less_alone() {
    let d = TempDir::new();
    let Some(git) = git(&d) else {
        eprintln!("skip: no git");
        return;
    };
    let mut c = pages_with_vedi(&d, &git, &["log", "--format=%s", "-2"]);
    c.env("LESS", "R");
    let out = at_terminal(c, &[(ENTER, b""), (b"c9", b"q")]);
    assert_eq!(out.code, 0);
    assert_eq!(left_behind(&out).matches("c9").count(), 0);
}

// git sends the pager its errors too, and its exit code is its own.
#[test]
fn git_error_is_printed() {
    let d = TempDir::new();
    let Some(git) = git(&d) else {
        eprintln!("skip: no git");
        return;
    };
    let out = at_terminal(pages_with_vedi(&d, &git, &["log", "nosuch"]), &[]);
    assert_eq!(out.code, 128);
    assert!(!paged(&out));
    let pty = text(&out.pty);
    assert!(
        pty.starts_with("fatal: ambiguous argument 'nosuch'"),
        "{pty}"
    );
}

// Quitting ends git though it still has text to write.
#[test]
fn git_ends_when_vedi_quits() {
    let d = TempDir::new();
    let Some(git) = git(&d) else {
        eprintln!("skip: no git");
        return;
    };
    let alias = "alias.forever=!while :; do echo line; done";
    let c = pages_with_vedi(&d, &git, &["-c", alias, "-p", "forever"]);
    let out = at_terminal(c, &[(ENTER, b""), (b"line", b"q")]);
    assert!(left_behind(&out).starts_with("line\r\n"));
}

// delta asks less its version, then runs it with long flags.
#[test]
fn delta_pages_a_diff() {
    let d = TempDir::new();
    let (Some(git), Some(_)) = (git(&d), on_path("delta")) else {
        eprintln!("skip: no git or no delta");
        return;
    };
    let c = pages_with_vedi(&d, &git, &["-c", "core.pager=delta", "diff"]);
    let out = at_terminal(c, &[(ENTER, b""), (b"f.txt", b"q")]);
    assert_eq!(out.code, 0);
}

/// A man page named veditest in `d`, longer than the screen, and man
/// where it can format it.
fn man(d: &TempDir) -> Option<PathBuf> {
    let man = on_path("man")?;
    let page = d.file(
        "veditest.1",
        ".TH VEDITEST 1\n.SH NAME\nveditest \\- a page\n.SH DESCRIPTION\none\n.PP\ntwo\n.PP\nthree\n",
    );
    let out = run(pages_with_vedi(d, &man, &[&page]), None);
    (out.code == 0 && out.stdout.contains("DESCRIPTION")).then_some(man)
}

// man-db sets LESS to flags and a -P prompt that names the page, here
// by its file, and its line.
#[test]
fn man_pages_with_its_prompt() {
    let d = TempDir::new();
    let Some(man) = man(&d) else {
        eprintln!("skip: no man that formats a page");
        return;
    };
    let version = Command::new(&man).arg("--version").output().unwrap();
    let man_db = version.stdout.starts_with(b"man 2.");
    let page = d.path("veditest.1");
    let c = pages_with_vedi(&d, &man, &[&page]);
    let out = at_terminal(c, &[(ENTER, b""), (b"NAME", b"q")]);
    assert_eq!(out.code, 0);
    assert_eq!(left_behind(&out).matches("NAME").count(), 0);
    if man_db {
        let pty = text(&out.pty);
        assert!(pty.contains("Manual page veditest.1 line 1"), "{pty}");
    }
}

// bat asks less its version, then runs it with -R, and -F unless told
// to page always.
#[test]
fn bat_prints_or_pages() {
    let d = TempDir::new();
    let Some(bat) = on_path("bat") else {
        eprintln!("skip: no bat");
        return;
    };
    let f = d.file("f", "one\ntwo\n");
    let plain = ["--style=plain", "--color=never"];
    let c = pages_with_vedi(&d, &bat, &[&plain[..], &[&f]].concat());
    let out = at_terminal(c, &[]);
    assert_eq!(out.code, 0);
    assert!(!paged(&out));
    // bat asks the terminal its colors first.
    assert!(text(&out.pty).ends_with("one\r\ntwo\r\n"));

    let c = pages_with_vedi(&d, &bat, &[&plain[..], &["--paging=always", &f]].concat());
    let out = at_terminal(c, &[(ENTER, b""), (b"two", b"q")]);
    assert_eq!(out.code, 0);
    assert_eq!(left_behind(&out).matches("one").count(), 0);

    // It reads the version as a less that needs no --no-init with -F,
    // so nothing stays.
    let long = d.file("long", "1\n2\n3\n4\n5\n6\n");
    let c = pages_with_vedi(&d, &bat, &[&plain[..], &[&long]].concat());
    let out = at_terminal(c, &[(ENTER, b""), (b"4", b"q")]);
    assert_eq!(out.code, 0);
    assert_eq!(left_behind(&out).matches('4').count(), 0);
}

// systemd's tools set LESS=FRSXMK: S cuts long lines, and X keeps the
// view.
#[test]
fn systemctl_pages_its_help() {
    let d = TempDir::new();
    let Some(systemctl) = on_path("systemctl") else {
        eprintln!("skip: no systemctl");
        return;
    };
    let c = pages_with_vedi(&d, &systemctl, &["--help"]);
    let out = at_terminal(c, &[(ENTER, b""), (b"systemctl", b"q")]);
    assert_eq!(out.code, 0);
    assert!(text(&out.pty).contains("nowrap"));
    assert!(left_behind(&out).contains("systemctl [OPTION"));
}
