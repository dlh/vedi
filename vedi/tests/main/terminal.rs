use super::*;

// The keyboard query goes to the terminal, never to stdout.
#[test]
fn terminal_queries_skip_stdout() {
    let d = TempDir::new();
    let f = d.file("f", "hello\n");
    let out = on_pty(vedi(&d.0, &[&f]), &[(b"\x1b[?1049h", b"q")]);
    assert_eq!((out.code, out.stdout.as_str()), (0, ""), "{}", out.stderr);
}

// With no file, and standard input not one to page.
#[test]
fn about_needs_no_input() {
    let d = TempDir::new();
    let out = on_pty(vedi(&d.0, &["--about"]), &[(b"others quit", b"q")]);
    assert_eq!((out.code, out.stdout.as_str()), (0, ""), "{}", out.stderr);
}

// The docs are in the binary: no file, and standard input is left unread.
#[test]
fn docs_need_no_input() {
    let d = TempDir::new();
    // The last page's last line shows: every page was read whole. On one
    // screen, G goes there.
    let steps = [(&b"vedi's docs"[..], &b"G"[..]), (b"release.", b"q")];
    let out = on_pty(vedi(&d.0, &["--join-files", "--docs"]), &steps);
    assert_eq!((out.code, out.stdout.as_str()), (0, ""), "{}", out.stderr);
}

// :docs runs this vedi again on the docs: q there comes back to the text,
// and the exit key quits both.
#[test]
fn docs_from_a_running_vedi() {
    let d = TempDir::new();
    let f = d.file("f", "abc\n");
    let back = [
        (&b"abc"[..], &b":docs\r"[..]),
        (b"vedi's docs", b"q"),
        (b"abc", b"q"),
    ];
    let out = on_pty(vedi(&d.0, &[&f]), &back);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let both = [(&b"abc"[..], &b":docs\r"[..]), (b"vedi's docs", b"\x11")];
    let out = on_pty(vedi(&d.0, &[&f]), &both);
    assert_eq!(out.code, 0, "{}", out.stderr);
}

// --docs with a file reads the docs first: q there comes to the file, and
// the exit key quits without it.
#[test]
fn docs_before_a_file() {
    let d = TempDir::new();
    let f = d.file("f", "abc\n");
    let then = [(&b"vedi's docs"[..], &b"q"[..]), (b"abc", b"q")];
    let out = on_pty(vedi(&d.0, &["--docs", &f]), &then);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let out = on_pty(vedi(&d.0, &["--docs", &f]), &[(b"vedi's docs", b"\x11")]);
    assert_eq!(out.code, 0, "{}", out.stderr);
}

/// `c` with no file allowed a byte: any write to one is past the limit
/// on its size.
fn no_file_bytes(mut c: Command) -> Command {
    // SAFETY: setrlimit is async-signal-safe and reads one struct that
    // lives through the call.
    unsafe {
        c.pre_exec(|| {
            let none = libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            };
            match libc::setrlimit(libc::RLIMIT_FSIZE, &none) {
                0 => Ok(()),
                _ => Err(std::io::Error::last_os_error()),
            }
        });
    }
    c
}

// A write past the limit on a file's size fails as any other does:
// `:write` says so and vedi goes on. Left alone, the signal sent with
// the error ends vedi.
#[test]
fn write_past_the_size_limit_is_an_error() {
    let d = TempDir::new();
    let f = d.file("f", "hello\n");
    let mut c = vedi(&d.0, &[&f]);
    c.current_dir(&d.0);
    let steps: &[(&[u8], &[u8])] = &[
        (b"hello", b":write out\r"),
        (b"write failed: File too large", b"q"),
    ];
    let out = on_pty(no_file_bytes(c), steps);
    assert_eq!((out.code, out.signal), (0, None), "{}", out.stderr);
}

// Text printed to a file past that limit is an error too, not half
// the text and no word of it.
#[test]
fn print_past_the_size_limit_is_an_error() {
    let d = TempDir::new();
    let f = d.file("f", "hello\n");
    let printed = fs::File::create(d.path("out")).unwrap();
    let mut c = vedi(&d.0, &["-F", &f]);
    c.stdout(printed);
    let out = run(no_file_bytes(c), None);
    assert_eq!((out.code, out.signal), (1, None), "{}", out.stderr);
    assert_eq!(
        out.stderr,
        "vedi: write stdout: File too large (os error 27)\n"
    );
    assert_eq!(fs::read(d.path("out")).unwrap(), b"");

    // With standard error in that file too, the word of it cannot be
    // written either, and vedi still ends as it does on an error.
    let both = fs::File::create(d.path("both")).unwrap();
    let mut c = vedi(&d.0, &["-F", &f]);
    c.stdout(both.try_clone().unwrap()).stderr(both);
    let out = run(no_file_bytes(c), None);
    assert_eq!((out.code, out.signal), (1, None));
}

// vedi ends when its terminal goes, with SIGHUP ignored as under nohup.
#[test]
fn terminal_gone_ends_vedi() {
    let d = TempDir::new();
    let f = d.file("f", "hello\n");
    let mut c = vedi(&d.0, &[&f]);
    // SAFETY: signal is async-signal-safe and touches no memory.
    unsafe {
        c.pre_exec(|| {
            libc::signal(libc::SIGHUP, libc::SIG_IGN);
            Ok(())
        });
    }
    let out = on_pty_then(c, Streams::Given, &[(b"hello", Then::Hangup)]);
    assert_eq!((out.code, out.signal), (0, None), "{}", out.stderr);
}

// SIGTSTP, or Ctrl+z, puts the terminal back before vedi stops, and
// once continued vedi takes it again, raw, and redraws.
#[test]
fn stop_and_continue() {
    for stop in [Then::Signal(libc::SIGTSTP), Then::Type(b"\x1a")] {
        let d = TempDir::new();
        let f = d.file("f", "hello\n");
        let script = format!(
            "{} {f}; echo stopped >/dev/tty; fg",
            env!("CARGO_BIN_EXE_vedi")
        );
        let mut bash = Command::new("bash");
        // Interactive for job control, which stops vedi and continues it.
        bash.args(["--norc", "--noprofile", "-i", "-c", &script]);
        let steps: &[(&[u8], Then)] = &[
            (b"hello", stop),
            (b"\x1b[?1049l", Then::Type(b"")),
            (b"stopped", Then::Type(b"")),
            (b"\x1b[?1049h", Then::Type(b"")),
            (b"hello", Then::Type(b"q")),
        ];
        let out = on_pty_then(in_session(bash, &d.0), Streams::Pty, steps);
        assert_eq!(out.code, 0, "{}", out.stderr);
    }
}

// Under a parent the shell waits on instead, as when another pager
// runs vedi, the shell takes the terminal as soon as the parent stops:
// vedi puts it back first.
#[test]
fn ctrl_z_under_a_parent() {
    let d = TempDir::new();
    let f = d.file("f", "hello\n");
    let script = format!(
        "sh -c '{} {f}; :'; echo stopped >/dev/tty; fg",
        env!("CARGO_BIN_EXE_vedi")
    );
    let mut bash = Command::new("bash");
    bash.args(["--norc", "--noprofile", "-i", "-c", &script]);
    let steps: &[(&[u8], Then)] = &[
        (b"hello", Then::Type(b"\x1a")),
        (b"\x1b[?1049l", Then::Type(b"")),
        (b"stopped", Then::Type(b"")),
        (b"\x1b[?1049h", Then::Type(b"")),
        (b"hello", Then::Type(b"q")),
    ];
    let out = on_pty_then(in_session(bash, &d.0), Streams::Pty, steps);
    assert_eq!(out.code, 0, "{}", out.stderr);
}

// Ctrl+z stops the whole job, so the shell is back at once though
// what pipes into vedi is still running.
#[test]
fn ctrl_z_stops_the_pipeline() {
    let d = TempDir::new();
    let script = format!(
        "(printf 'hello\\n'; sleep 60) | {}; echo stopped >/dev/tty; kill -KILL %1",
        env!("CARGO_BIN_EXE_vedi")
    );
    let mut bash = Command::new("bash");
    bash.args(["--norc", "--noprofile", "-i", "-c", &script]);
    let steps: &[(&[u8], Then)] = &[(b"hello", Then::Type(b"\x1a"))];
    let out = on_pty_then(in_session(bash, &d.0), Streams::Pty, steps);
    assert_eq!(out.code, 0, "{}", out.stderr);
}

// Started in the background, vedi stops taking the terminal, and
// brought forward it goes on.
#[test]
fn background_then_foreground() {
    let d = TempDir::new();
    let f = d.file("f", "hello\n");
    let script = format!(
        "{} {f} & until jobs -s | grep -q .; do sleep 0.01; done; fg",
        env!("CARGO_BIN_EXE_vedi")
    );
    let mut bash = Command::new("bash");
    bash.args(["--norc", "--noprofile", "-i", "-c", &script]);
    let steps: &[(&[u8], Then)] = &[(b"hello", Then::Type(b"q"))];
    let out = on_pty_then(in_session(bash, &d.0), Streams::Pty, steps);
    assert_eq!(out.code, 0, "{}", out.stderr);
}

// A terminal `TERM` names as one that may show an OSC is drawn no
// link, and any other is.
#[test]
fn legacy_terminal_gets_no_links() {
    let d = TempDir::new();
    let f = d.file("f", "\x1b]8;;http://x/\x1b\\text\x1b]8;;\x1b\\\n");
    for (term, links) in [("xterm-256color", true), ("vt100", false), ("linux", false)] {
        let mut c = vedi(&d.0, &[&f]);
        c.env("TERM", term);
        let out = on_pty(c, &[(b"text", b"q")]);
        assert_eq!(out.code, 0, "{}", out.stderr);
        let pty = String::from_utf8_lossy(&out.pty);
        assert!(pty.contains("text"), "{term}: {pty:?}");
        assert_eq!(pty.contains("\x1b]8;;http://x/"), links, "{term}: {pty:?}");
    }
}

#[test]
fn tutorial_returns_to_the_file() {
    let d = TempDir::new();
    // One word: a draw over an earlier frame passes over a space
    // between two, so the words would not be written together.
    let f = d.file("f", "original\n");
    let steps = [
        (&b"original"[..], &b":tutorial\r"[..]),
        (b"Select and copy", b"\r"),
        (b"JOB", b"q"),
        (b"Tutorial", b"q"),
        (b"original", b"q"),
    ];
    let out = on_pty(vedi(&d.0, &[&f]), &steps);
    assert_eq!(out.code, 0, "{}", out.stderr);
}
