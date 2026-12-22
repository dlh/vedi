use super::*;

// v runs $VISUAL on the file at the cursor's line, with the keys its
// own, and the text it saves comes back.
#[test]
fn edit_in_visual() {
    let d = TempDir::new();
    let f = d.file("f", "one\ntwo\n");
    let ed = script(
        &d,
        "ed",
        r#"echo "at $1" >/dev/tty
read l </dev/tty
echo "got $l" >/dev/tty
printf 'one\nedited\n' >"$2"
"#,
    );
    let mut c = vedi(&d.0, &[&f]);
    c.env("VISUAL", &ed);
    let steps: &[(&[u8], Then)] = &[
        (b"two", Then::Type(b"jv")),
        (b"at +2", Then::Type(b"typed\n")),
        (b"got typed", Then::Type(b"")),
        (b"edited", Then::Type(b"q")),
    ];
    let out = on_pty_then(c, Streams::Given, steps);
    assert_eq!((out.code, out.signal), (0, None), "{}", out.stderr);
}

// With more files than select can watch, the terminal's descriptors,
// opened first, stay low: v still hands the terminal over.
#[test]
fn edit_with_many_files() {
    let d = TempDir::new();
    let files: Vec<String> = (0..1100)
        .map(|i| d.file(&format!("f{i}"), &format!("text{i}\n")))
        .collect();
    let ed = script(&d, "ed", "echo edited >/dev/tty\nread l </dev/tty\n");
    let args: Vec<&str> = files.iter().map(String::as_str).collect();
    let mut c = vedi(&d.0, &args);
    c.env("VISUAL", &ed);
    // SAFETY: getrlimit and setrlimit are async-signal-safe and take a
    // pointer to a live rlimit.
    unsafe {
        c.pre_exec(|| {
            let mut lim: libc::rlimit = std::mem::zeroed();
            libc::getrlimit(libc::RLIMIT_NOFILE, &mut lim);
            lim.rlim_cur = lim.rlim_max.min(4096);
            libc::setrlimit(libc::RLIMIT_NOFILE, &lim);
            Ok(())
        });
    }
    let steps: &[(&[u8], Then)] = &[
        (b"text0", Then::Type(b"v")),
        (b"edited", Then::Type(b"\n")),
        (b"text0", Then::Type(b"q")),
    ];
    let out = on_pty_then(c, Streams::Given, steps);
    assert_eq!((out.code, out.signal), (0, None), "{}", out.stderr);
}

// --edit-cmd runs in $VISUAL's place, %l the line and %s the file.
#[test]
fn edit_cmd_template() {
    let d = TempDir::new();
    let f = d.file("f", "one\ntwo\n");
    let ed = script(
        &d,
        "ed",
        r#"echo "at $1" >/dev/tty
printf 'one\nedited\n' >"$2"
"#,
    );
    let mut c = vedi(&d.0, &["--edit-cmd", &format!("{ed} :%l: %s"), &f]);
    c.env("VISUAL", "false");
    let steps: &[(&[u8], Then)] = &[
        (b"two", Then::Type(b"jv")),
        (b"at :2:", Then::Type(b"")),
        (b"edited", Then::Type(b"q")),
    ];
    let out = on_pty_then(c, Streams::Given, steps);
    assert_eq!((out.code, out.signal), (0, None), "{}", out.stderr);
}

// Ctrl+C while the editor runs is the editor's alone.
#[test]
fn ctrl_c_in_the_editor() {
    let d = TempDir::new();
    let f = d.file("f", "hello\n");
    let ed = script(
        &d,
        "ed",
        r#"trap 'printf "edited\n" >"$2"; exit 0' INT
echo "at $1" >/dev/tty
while :; do sleep 0.01; done
"#,
    );
    let mut c = vedi(&d.0, &[&f]);
    c.env("VISUAL", &ed);
    let steps: &[(&[u8], Then)] = &[
        (b"hello", Then::Type(b"v")),
        (b"at +1", Then::Signal(libc::SIGINT)),
        (b"edited", Then::Type(b"q")),
    ];
    let out = on_pty_then(c, Streams::Given, steps);
    assert_eq!((out.code, out.signal), (0, None), "{}", out.stderr);
}

// An editor that suspends its job, as vim's Ctrl+z does, stops vedi
// with it; fg continues both.
#[test]
fn editor_suspends_the_job() {
    let d = TempDir::new();
    let f = d.file("f", "hello\n");
    let ed = script(
        &d,
        "ed",
        r#"kill -TSTP 0
printf 'edited\n' >"$2"
"#,
    );
    let script = format!(
        "{} {f}; echo stopped >/dev/tty; fg",
        env!("CARGO_BIN_EXE_vedi")
    );
    let mut bash = Command::new("bash");
    bash.args(["--norc", "--noprofile", "-i", "-c", &script]);
    let mut c = in_session(bash, &d.0);
    c.env("VISUAL", &ed);
    let steps: &[(&[u8], Then)] = &[
        (b"hello", Then::Type(b"v")),
        (b"stopped", Then::Type(b"")),
        (b"edited", Then::Type(b"q")),
    ];
    let out = on_pty_then(c, Streams::Pty, steps);
    assert_eq!(out.code, 0, "{}", out.stderr);
}

// A file read through an open_cmd has its line found by reading the
// name again. One that is a named pipe by then, with no writer, is not
// opened: the editor starts at once, at line 1.
#[test]
fn edit_after_the_name_became_a_fifo() {
    let d = TempDir::new();
    let f = d.file("f", "one\ntwo\n");
    let open = script(
        &d,
        "open",
        r#"text=$(cat "$1")
mv "$1" "$1.was"
mkfifo "$1"
printf '%s\n' "$text"
"#,
    );
    let ed = script(&d, "ed", "echo \"at $1\" >/dev/tty\n");
    let open = format!("{open} %s");
    let mut c = vedi(&d.0, &["--no-auto-reload", "--open-cmd", &open, &f]);
    c.env("VISUAL", &ed);
    let steps: &[(&[u8], Then)] = &[(b"two", Then::Type(b"jv")), (b"at +1", Then::Type(b"q"))];
    let out = on_pty_then(c, Streams::Given, steps);
    assert_eq!((out.code, out.signal), (0, None), "{}", out.stderr);
}
