use super::*;

/// Û is c3 9b, and 0x9b is CSI to a terminal that does not decode
/// UTF-8: the 2J after it would erase the screen.
const TEXT: &str = "line one\nline two\nA\u{db}2JB\n";
const SPELLED: &str = "line one\nline two\nA<C3><9B>2JB\n";

/// `vedi args` with the locale variables `vars`, empty for unset.
fn in_locale(home: &Path, args: &[&str], vars: &[(&str, &str)]) -> Command {
    let mut c = vedi(home, args);
    c.env_remove("LANG");
    for &(k, v) in vars {
        c.env(k, v);
    }
    c
}

// Where the locale's codeset is not UTF-8, -F writes no byte above
// ASCII; where it is, or utf8 says the terminal decodes it, the text as
// it is.
#[test]
fn one_page_spells_by_locale() {
    let d = TempDir::new();
    for (vars, args, want) in [
        (&[("LC_ALL", "C")][..], &["-F"][..], SPELLED),
        (&[], &["-F"], SPELLED),
        (&[("LANG", "en_US.ISO-8859-1")], &["-F"], SPELLED),
        (
            &[("LC_ALL", ""), ("LC_CTYPE", "C"), ("LANG", "en_US.UTF-8")],
            &["-F"],
            SPELLED,
        ),
        (&[("LC_ALL", "en_US.UTF-8")], &["-F"], TEXT),
        (&[("LANG", "C.UTF-8")], &["-F", "--utf8", "no"], SPELLED),
        (&[("LC_ALL", "C")], &["-F", "--utf8", "yes"], TEXT),
    ] {
        let out = run(in_locale(&d.0, args, vars), Some(TEXT));
        assert_eq!(printed(&out), want, "{vars:?} {args:?}");
    }
}

// A link's address is percent-encoded.
#[test]
fn one_page_spells_links() {
    let d = TempDir::new();
    let text = "\x1b]8;;http://x/\u{db}\x07a\x1b]8;;\x07\n";
    let out = run(in_locale(&d.0, &["-F"], &[("LC_ALL", "C")]), Some(text));
    assert_eq!(printed(&out), "\x1b]8;;http://x/%C3%9B\x07a\x1b]8;;\x07\n");
}

// A message on stderr spells a name's bytes as it spells controls.
#[test]
fn stderr_spells_by_locale() {
    let d = TempDir::new();
    let a = d.file("a", "a\n");
    let p = d.path("x\u{db}2Jz");
    fs::create_dir(&p).unwrap();
    let out = run(in_locale(&d.0, &["-F", &a, &p], &[("LC_ALL", "C")]), None);
    let shown = d.path("x\\xc3\\x9b2Jz");
    assert_eq!(out.stderr, format!("vedi: skipped {shown}: a directory\n"));
}

// The paged view, the file's name on the status line and the view kept
// on quitting write no byte above ASCII in the C locale; in a UTF-8 one,
// the chars.
#[test]
fn paged_spells_by_locale() {
    let d = TempDir::new();
    let f = d.file("n\u{db}2Jm", TEXT);
    let args = [f.as_str(), "--keep-view-on-quit"];
    let c = in_locale(&d.0, &args, &[("LC_ALL", "C")]);
    let out = on_pty(c, &[(b"2JB", b"q")]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let pty = String::from_utf8_lossy(&out.pty);
    assert!(out.pty.is_ascii(), "{pty:?}");
    assert!(pty.contains("A\x1b[0;7m<C3><9B>\x1b[0m2JB"), "{pty:?}");
    assert!(pty.contains("n<C3><9B>2Jm"), "{pty:?}");
    assert_eq!(out.stdout, SPELLED);

    let c = in_locale(&d.0, &args, &[("LC_ALL", "en_US.UTF-8")]);
    let out = on_pty(c, &[(b"2JB", b"q")]);
    assert_eq!((out.code, out.stdout.as_str()), (0, TEXT), "{}", out.stderr);
    let pty = String::from_utf8_lossy(&out.pty);
    // The cell after a char not ASCII is placed, so an escape follows it.
    assert!(pty.contains("A\u{db}\x1b[3;3H2JB"), "{pty:?}");
    // The name's column depends on the directory's path.
    let name = (pty.split_once("n\u{db}\x1b[5;")).and_then(|(_, rest)| rest.split_once('H'));
    assert!(
        name.is_some_and(|(col, rest)| col.parse::<u16>().is_ok() && rest.starts_with("2Jm")),
        "{pty:?}"
    );
}

// A window title naming stdin is spelled on the status line.
#[test]
fn title_spelled() {
    let d = TempDir::new();
    let f = d.file("t", "\x1b]2;t\u{db}6nz\x07line\n");
    let mut c = in_locale(&d.0, &[], &[("LC_ALL", "C")]);
    c.stdin(fs::File::open(&f).unwrap());
    // Not "line", which the status says before the text is read.
    let out = on_pty(c, &[(b"6nz", b"q")]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let pty = String::from_utf8_lossy(&out.pty);
    assert!(out.pty.is_ascii(), "{pty:?}");
    assert!(pty.contains("t<C3><9B>6nz"), "{pty:?}");
}

// `utf8 no`, as a flag or in the config, spells a name in an error from
// before the text is read, and the flag one in an error about the
// config.
#[test]
fn stderr_spells_by_setting() {
    let d = TempDir::new();
    let p = d.path("caf\u{e9}");
    fs::create_dir(&p).unwrap();
    let utf8 = [("LC_ALL", "en_US.UTF-8")];
    let dir = format!("vedi: {}: is a directory\n", d.path("caf\\xc3\\xa9"));

    let out = run(in_locale(&d.0, &["--utf8", "no", &p], &utf8), None);
    assert_eq!(out.stderr, dir);

    let missing = d.path("no\u{e9}");
    let args = ["--utf8", "no", "--config", &missing];
    let out = run(in_locale(&d.0, &args, &utf8), None);
    let shown = d.path("no\\xc3\\xa9");
    assert!(
        out.stderr.starts_with(&format!("vedi: open {shown}: ")),
        "{}",
        out.stderr
    );

    let conf = d.file("conf", "utf8 no\n");
    let out = run(in_locale(&d.0, &["--config", &conf, &p], &utf8), None);
    assert_eq!(out.stderr, dir);
}

// A flag that does not parse is named as `--utf8` asks, wherever
// `--utf8` is: before it, after it or in $VEDI.
#[test]
fn bad_flag_spelled_by_flag() {
    let d = TempDir::new();
    let utf8 = [("LC_ALL", "en_US.UTF-8")];
    let want = ", not \"\\xc3\\xa9\"\n";
    for (args, env) in [
        (&["--utf8", "no", "--tab-width", "\u{e9}"][..], None),
        (&["--tab-width", "\u{e9}", "--utf8=no"], None),
        (&["--utf8", "no ", "--tab-width", "\u{e9}"], None),
        (&["--tab-width", "\u{e9}"], Some("--utf8 no")),
    ] {
        let mut c = in_locale(&d.0, args, &utf8);
        if let Some(v) = env {
            c.env("VEDI", v);
        }
        let out = run(c, None);
        let first = out.stderr.split_inclusive('\n').next().unwrap_or_default();
        assert!(first.ends_with(want), "{args:?} {env:?}: {first}");
    }
    let out = run(in_locale(&d.0, &["--tab-width", "\u{e9}"], &utf8), None);
    assert!(out.stderr.contains("not \"\u{e9}\""), "{}", out.stderr);

    // Another flag's value is no --utf8.
    let args = ["--search", "--utf8=yes", "--tab-width", "\u{e9}"];
    let out = run(in_locale(&d.0, &args, &[("LC_ALL", "C")]), None);
    let first = out.stderr.split_inclusive('\n').next().unwrap_or_default();
    assert!(first.ends_with(want), "{first}");
}
