use super::*;

// The keyboard query goes to the terminal, never to stdout.
#[test]
fn terminal_queries_skip_stdout() {
    let d = TempDir::new();
    let f = d.file("f", "hello\n");
    let out = on_pty(vedi(&d.0, &[&f]), &[(b"\x1b[?1049h", b"q")]);
    assert_eq!((out.code, out.stdout.as_str()), (0, ""), "{}", out.stderr);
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
