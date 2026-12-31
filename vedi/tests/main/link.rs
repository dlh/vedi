use super::*;

const LINK: &str = "\x1b]8;;https://example.com/a\x1b\\web\x1b]8;;\x1b\\\n";

/// A program that writes how it was run to the terminal.
fn opener(d: &TempDir, name: &str) -> String {
    script(d, name, &format!("echo \"{name} $1 $2\" >/dev/tty\n"))
}

// --open-link-cmd runs on the link o is on, %s its address, before
// $BROWSER.
#[test]
fn open_link_cmd_template() {
    let d = TempDir::new();
    let f = d.file("f", LINK);
    let (cmd, browser) = (opener(&d, "cmd"), opener(&d, "browser"));
    let mut c = vedi(&d.0, &["--open-link-cmd", &format!("{cmd} to %s"), &f]);
    c.env("BROWSER", &browser);
    let steps: &[(&[u8], Then)] = &[
        (b"web", Then::Type(b"o")),
        (b"cmd to https://example.com/a", Then::Type(b"q")),
    ];
    let out = on_pty_then(c, Streams::Given, steps);
    assert_eq!((out.code, out.signal), (0, None), "{}", out.stderr);
}

// Without it, $BROWSER opens a link to the web, over ssh too.
#[test]
fn browser_opens_web_links() {
    let d = TempDir::new();
    let f = d.file("f", LINK);
    let browser = opener(&d, "browser");
    let mut c = vedi(&d.0, &[&f]);
    c.env("BROWSER", &browser).env("SSH_CONNECTION", "1 2 3 4");
    let steps: &[(&[u8], Then)] = &[
        (b"web", Then::Type(b"o")),
        (b"browser https://example.com/a", Then::Type(b"q")),
    ];
    let out = on_pty_then(c, Streams::Given, steps);
    assert_eq!((out.code, out.signal), (0, None), "{}", out.stderr);
}

// The system's program would open on the far machine: over ssh it is not
// run, and the status line says what would be.
#[test]
fn no_link_opens_over_ssh() {
    let d = TempDir::new();
    let f = d.file("f", LINK);
    let mut c = vedi(&d.0, &[&f]);
    c.env_remove("BROWSER").env("SSH_CONNECTION", "1 2 3 4");
    let steps: &[(&[u8], Then)] = &[
        (b"web", Then::Type(b"o")),
        (b"over ssh: set open_link_cmd", Then::Type(b"q")),
    ];
    let out = on_pty_then(c, Streams::Given, steps);
    assert_eq!((out.code, out.signal), (0, None), "{}", out.stderr);
}

// An opener that fails says why on the status line, not "opening".
#[test]
fn failed_opener_says_why() {
    let d = TempDir::new();
    let f = d.file("f", LINK);
    // What it leaves running holds its stderr open, and is not waited for.
    let browser = script(&d, "b", "echo 'Error: not on' >&2\nsleep 30 &\nexit 1\n");
    let mut c = vedi(&d.0, &["--wrap", &f]);
    c.env("BROWSER", &browser);
    let steps: &[(&[u8], Then)] = &[
        (b"web", Then::Type(b"o")),
        (b"b: Error: not on", Then::Type(b"q")),
    ];
    let out = on_pty_then(c, Streams::Given, steps);
    assert_eq!((out.code, out.signal), (0, None), "{}", out.stderr);
}
