//! The binary, run on temp files. Each run is in a session of its own,
//! with no controlling terminal, so it can never page on the one
//! running the tests, and runs the same without one.
#![allow(unsafe_code)]

use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use vedi::cli::{USAGE, completion};

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> TempDir {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("vedi-main-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    fn file(&self, name: &str, data: &str) -> String {
        let p = self.0.join(name);
        fs::write(&p, data).unwrap();
        p.to_str().unwrap().to_string()
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().to_string()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// vedi in a session of its own, so /dev/tty cannot open: a test never
/// pages on the terminal running it. The config is looked for in
/// `home`, where there is none.
fn vedi(home: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_vedi"));
    c.args(args);
    in_session(c, home)
}

/// `c`, run as `vedi` runs vedi.
fn in_session(mut c: Command, home: &Path) -> Command {
    c.env_remove("VEDI")
        .env_remove("COLUMNS")
        .env_remove("LINES")
        .env("XDG_CONFIG_HOME", home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // SAFETY: setsid is async-signal-safe and touches no memory.
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    c
}

struct Out {
    code: i32,
    /// The signal vedi died of.
    signal: Option<i32>,
    stdout: String,
    stderr: String,
}

/// Waits for `child`, killing it and failing after 10 s; `stdin` is
/// held open until then.
fn wait(mut child: Child, stdin: Option<ChildStdin>) -> Out {
    let read = |r: Option<Box<dyn Read + Send>>| {
        thread::spawn(move || {
            let mut s = Vec::new();
            if let Some(mut r) = r {
                r.read_to_end(&mut s).unwrap();
            }
            String::from_utf8_lossy(&s).into_owned()
        })
    };
    let out = read(child.stdout.take().map(|r| Box::new(r) as _));
    let err = read(child.stderr.take().map(|r| Box::new(r) as _));
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        if Instant::now() > deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("vedi hung");
        }
        thread::sleep(Duration::from_millis(10));
    };
    drop(stdin);
    Out {
        code: status.code().unwrap_or(-1),
        signal: status.signal(),
        stdout: out.join().unwrap(),
        stderr: err.join().unwrap(),
    }
}

fn run(mut c: Command, input: Option<&str>) -> Out {
    if input.is_some() {
        c.stdin(Stdio::piped());
    }
    let mut child = c.spawn().unwrap();
    if let Some(input) = input {
        let mut w = child.stdin.take().unwrap();
        let input = input.to_string();
        thread::spawn(move || {
            let _ = w.write_all(input.as_bytes());
        });
    }
    wait(child, None)
}

fn printed(out: &Out) -> &str {
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    &out.stdout
}

#[test]
fn version() {
    let d = TempDir::new();
    let out = run(vedi(&d.0, &["-v"]), None);
    assert_eq!(printed(&out), format!("vedi {}\n", vedi::VERSION));
}

#[test]
fn help() {
    let d = TempDir::new();
    let out = run(vedi(&d.0, &["--help"]), None);
    assert_eq!(printed(&out), USAGE);
}

#[test]
fn completion_bash() {
    let d = TempDir::new();
    let out = run(vedi(&d.0, &["--completion", "bash"]), None);
    assert_eq!(printed(&out), completion("bash").unwrap());
}

#[test]
fn bad_flag_errors_with_usage() {
    let d = TempDir::new();
    let out = run(vedi(&d.0, &["--no-such-flag"]), None);
    assert_eq!(out.code, 1);
    assert!(out.stderr.starts_with("vedi: "), "{}", out.stderr);
    assert!(
        out.stderr.ends_with(&format!("\n{USAGE}")),
        "{}",
        out.stderr
    );
}

// No usage: the flags were fine, the name was not.
#[test]
fn missing_file_errors() {
    let d = TempDir::new();
    let p = d.path("missing");
    let out = run(vedi(&d.0, &[&p]), None);
    assert_eq!(out.code, 1);
    assert_eq!(
        out.stderr,
        format!("vedi: open {p}: No such file or directory (os error 2)\n")
    );
}

// A name from anywhere is echoed; no escape in it reaches the terminal.
#[test]
fn missing_file_name_controls_spelled_out() {
    let d = TempDir::new();
    let p = d.path("x\x1b[2J\x1b]0;pwn\x07z");
    let out = run(vedi(&d.0, &[&p]), None);
    assert_eq!(out.code, 1);
    let shown = d.path("x\\x1b[2J\\x1b]0;pwn\\x07z");
    assert_eq!(
        out.stderr,
        format!("vedi: open {shown}: No such file or directory (os error 2)\n")
    );
}

#[test]
fn no_input_on_a_terminal_errors_with_usage() {
    let d = TempDir::new();
    let (mut parent, mut child) = (0, 0);
    // SAFETY: openpty writes two descriptors; the name and settings
    // pointers may be null.
    let ok = unsafe {
        libc::openpty(
            &mut parent,
            &mut child,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    assert_eq!(ok, 0);
    // SAFETY: both descriptors were just opened and are owned here.
    let (parent, child) = unsafe {
        use std::os::fd::FromRawFd;
        (fs::File::from_raw_fd(parent), fs::File::from_raw_fd(child))
    };
    // "-" names the terminal too, which is no input either.
    for args in [&[][..], &["-"]] {
        let mut c = vedi(&d.0, args);
        c.stdin(child.try_clone().unwrap());
        let out = wait(c.spawn().unwrap(), None);
        assert_eq!(out.code, 1, "{args:?}");
        assert_eq!(
            out.stderr,
            format!("vedi: no input: give a file or pipe something in\n{USAGE}"),
            "{args:?}"
        );
    }
    drop(parent);
}

#[test]
fn no_input_from_dev_null_errors_with_usage() {
    let d = TempDir::new();
    for args in [&[][..], &["-"]] {
        let out = run(vedi(&d.0, args), None);
        assert_eq!(out.code, 1, "{args:?}");
        assert_eq!(
            out.stderr,
            format!("vedi: no input: give a file or pipe something in\n{USAGE}"),
            "{args:?}"
        );
    }
}

// Among files, "-" on a terminal is refused all the same; the usage is
// left out, as a file was given.
#[test]
fn dash_among_files_from_dev_null_errors() {
    let d = TempDir::new();
    let p = d.path("a.txt");
    fs::write(&p, "a\n").unwrap();
    let out = run(vedi(&d.0, &[&p, "-"]), None);
    assert_eq!(out.code, 1);
    assert_eq!(
        out.stderr,
        "vedi: no input: give a file or pipe something in\n"
    );
}

// A directory alone leaves nothing to page.
#[test]
fn directory_alone_errors() {
    let d = TempDir::new();
    let p = d.path("sub");
    fs::create_dir(&p).unwrap();
    let out = run(vedi(&d.0, &[&p]), None);
    assert_eq!(out.code, 1);
    assert_eq!(out.stderr, format!("vedi: {p}: is a directory\n"));
}

// As a glob brings them: the files on either side are still read.
#[test]
fn one_page_skips_directories() {
    let d = TempDir::new();
    let a = d.file("a", "a\n");
    let b = d.file("b", "b\n");
    let (p, q) = (d.path("sub"), d.path("sub2"));
    fs::create_dir(&p).unwrap();
    fs::create_dir(&q).unwrap();
    let out = run(vedi(&d.0, &["-F", &a, &p, &b]), None);
    assert_eq!((out.code, out.stdout.as_str()), (0, "a\nb\n"));
    assert_eq!(out.stderr, format!("vedi: skipped {p}: a directory\n"));
    let out = run(vedi(&d.0, &["-F", &a, &p, &q, &b]), None);
    assert_eq!((out.code, out.stdout.as_str()), (0, "a\nb\n"));
    assert_eq!(out.stderr, "vedi: skipped 2 directories\n");
    let p = d.path("x\x1b[2Jz");
    fs::create_dir(&p).unwrap();
    let out = run(vedi(&d.0, &["-F", &a, &p]), None);
    let shown = d.path("x\\x1b[2Jz");
    assert_eq!(out.stderr, format!("vedi: skipped {shown}: a directory\n"));
}

/// Runs `c` on a 40×5 pty of its own, answering the keyboard query.
/// Each step waits for its bytes in what vedi has written since the
/// last step, then types its keys.
fn on_pty(c: Command, steps: &[(&'static [u8], &'static [u8])]) -> Out {
    let steps: Vec<_> = steps
        .iter()
        .map(|&(want, keys)| (want, Then::Type(keys)))
        .collect();
    on_pty_then(c, Streams::Given, &steps)
}

/// What a step of `on_pty_then` does once its bytes are seen.
#[derive(Clone, Copy)]
enum Then {
    Type(&'static [u8]),
    /// Sends the terminal's foreground process group the signal.
    Signal(libc::c_int),
    /// Closes the terminal.
    Hangup,
}

/// Where a command on the pty has its standard streams.
enum Streams {
    /// stdin, stdout and stderr as given, so the test reads what is
    /// printed.
    Given,
    /// All three on the pty, as an interactive shell needs: one with
    /// job control sets the terminal's modes through them.
    Pty,
}

/// `on_pty`, whose steps may also signal or close the terminal.
fn on_pty_then(mut c: Command, streams: Streams, steps: &[(&'static [u8], Then)]) -> Out {
    let (mut parent, mut child) = (0, 0);
    let mut size = libc::winsize {
        ws_row: 5,
        ws_col: 40,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: openpty writes two descriptors; the name and settings
    // pointers may be null, and size outlives the call.
    let ok = unsafe {
        libc::openpty(
            &mut parent,
            &mut child,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut size,
        )
    };
    assert_eq!(ok, 0);
    // SAFETY: both descriptors were just opened and are owned here;
    // fcntl touches no memory. Close on exec, lest a command another
    // test spawns hold the terminal open past a hangup.
    let (parent, child) = unsafe {
        use std::os::fd::FromRawFd;
        for fd in [parent, child] {
            libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
        }
        (fs::File::from_raw_fd(parent), fs::File::from_raw_fd(child))
    };
    let tty = {
        use std::os::fd::AsRawFd;
        child.as_raw_fd()
    };
    // SAFETY: ioctl is async-signal-safe and touches no memory; this
    // runs after vedi's setsid, so the pty becomes the controlling tty.
    unsafe {
        c.pre_exec(move || {
            libc::ioctl(tty, libc::TIOCSCTTY as _, 0);
            Ok(())
        });
    }
    if let Streams::Pty = streams {
        c.stdin(child.try_clone().unwrap())
            .stdout(child.try_clone().unwrap())
            .stderr(child.try_clone().unwrap());
    }
    let steps = steps.to_vec();
    let mut w = parent.try_clone().unwrap();
    let mut r = parent;
    let vedi = c.spawn().unwrap();
    thread::spawn(move || {
        let mut seen = Vec::new();
        let mut buf = [0; 4096];
        let mut answered = false;
        let mut steps = steps.into_iter().peekable();
        while let Ok(n @ 1..) = r.read(&mut buf) {
            seen.extend_from_slice(&buf[..n]);
            if !answered && seen.windows(3).any(|b| b == b"\x1b[c") {
                answered = true;
                let _ = w.write_all(b"\x1b[?62c");
            }
            while let Some((want, then)) =
                steps.next_if(|(want, _)| seen.windows(want.len()).any(|b| b == *want))
            {
                let at = seen.windows(want.len()).position(|b| b == want).unwrap();
                seen.drain(..at + want.len());
                match then {
                    Then::Type(keys) => {
                        let _ = w.write_all(keys);
                    }
                    Then::Signal(sig) => {
                        use std::os::fd::AsRawFd;
                        // SAFETY: neither call touches memory.
                        unsafe { libc::kill(-libc::tcgetpgrp(r.as_raw_fd()), sig) };
                    }
                    Then::Hangup => return,
                }
            }
        }
    });
    let out = wait(vedi, None);
    drop(child);
    out
}

// The keyboard query goes to the terminal, never to stdout.
#[test]
fn terminal_queries_skip_stdout() {
    let d = TempDir::new();
    let f = d.file("f", "hello\n");
    let out = on_pty(vedi(&d.0, &[&f]), &[(b"\x1b[?1049h", b"q")]);
    assert_eq!((out.code, out.stdout.as_str()), (0, ""), "{}", out.stderr);
}

// O reads the file as it is, and again through the command.
#[test]
fn open_cmd_key_toggles() {
    let d = TempDir::new();
    let f = d.file("f", "abc\n");
    let c = vedi(&d.0, &["--open-cmd", "sed y/abc/ABC/", &f]);
    let out = on_pty(c, &[(b"ABC", b"O"), (b"abc", b"O"), (b"ABC", b"q")]);
    assert_eq!((out.code, out.stdout.as_str()), (0, ""), "{}", out.stderr);
}

// The status line says a directory was left out, and O still reads
// the files again.
#[test]
fn skipped_directory_keeps_open_cmd_key() {
    let d = TempDir::new();
    d.file("f", "abc\n");
    fs::create_dir(d.path("sub")).unwrap();
    // Short names, so the message fits the pty's 40 columns.
    let mut c = vedi(&d.0, &["--open-cmd", "sed y/abc/ABC/", "f", "sub"]);
    c.current_dir(&d.0);
    let steps: &[(&[u8], &[u8])] = &[
        (b"skipped sub: a directory", b"O"),
        (b"abc", b"O"),
        (b"ABC", b"q"),
    ];
    let out = on_pty(c, steps);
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

/// An executable script in `d`, for `$VISUAL`.
fn script(d: &TempDir, name: &str, body: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let p = d.file(name, &format!("#!/bin/sh\n{body}"));
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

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

#[test]
fn missing_config_errors() {
    let d = TempDir::new();
    let f = d.file("f", "hello\n");
    let p = d.path("missing.conf");
    let out = run(vedi(&d.0, &["--config", &p, &f]), None);
    assert_eq!(out.code, 1);
    assert_eq!(
        out.stderr,
        format!("vedi: open {p}: No such file or directory (os error 2)\n")
    );
}

#[test]
fn one_page_prints_colors() {
    let d = TempDir::new();
    let text = "\x1b[31mred\x1b[0m\nplain\n";
    let out = run(vedi(&d.0, &["-F"]), Some(text));
    assert_eq!(printed(&out), text);
}

// A paged file, its bytes read back from disk to print.
#[test]
fn one_page_prints_files() {
    let d = TempDir::new();
    let a = d.file("a", "a\n");
    let b = d.file("b", "\x1b[1mb\nc\x1b[m\n");
    let out = run(vedi(&d.0, &["-F", &a, &b]), None);
    assert_eq!(printed(&out), "a\n\x1b[1mb\nc\x1b[m\n");
}

// A name that is not UTF-8 opens the file it names. APFS refuses
// such a name, so only Linux can try.
#[cfg(target_os = "linux")]
#[test]
fn file_name_not_utf8() {
    use std::os::unix::ffi::OsStringExt;
    let d = TempDir::new();
    let name = d.0.join(std::ffi::OsString::from_vec(vec![b'f', 0xff]));
    fs::write(&name, "hello\n").unwrap();
    let mut c = vedi(&d.0, &["-F"]);
    c.arg(&name);
    let out = run(c, None);
    assert_eq!(printed(&out), "hello\n");
}

// No other escape or control reaches the terminal, a carriage return
// inside a line is spelled out, and a style or link left on is ended.
#[test]
fn one_page_keeps_only_colors_and_links() {
    let d = TempDir::new();
    let text = "\x1b]2;hunk\x07@@ \x1b[31mone\x1b[0m\r\nplain\n\x1b]0;t\x1b\\\n\x1b]8;;http://x\x07link\x1b]8;;\x07\n\
                \x1b]52;c;aGk=\x07ok\x1b[2J\rfake\n\x1b[1m\x1b]8;;http://y\x07end\x1b]2;t\x07";
    let want = "@@ \x1b[31mone\x1b[0m\r\nplain\n\n\x1b]8;;http://x\x07link\x1b]8;;\x07\n\
                ok^Mfake\n\x1b[1m\x1b]8;;http://y\x07end\x1b[m\x1b]8;;\x1b\\";
    let out = run(vedi(&d.0, &["-F"]), Some(text));
    assert_eq!(printed(&out), want);
}

#[test]
fn one_page_bare_carriage_return() {
    let d = TempDir::new();
    let out = run(vedi(&d.0, &["-F"]), Some("one\r\nvisible\r"));
    assert_eq!(printed(&out), "one\r\nvisible^M");
}

#[test]
fn one_page_plain_and_raw() {
    let d = TempDir::new();
    let text = "\x1b[31mone\x1b[0m\r\ntwo\n";
    let out = run(vedi(&d.0, &["-F", "--view-style", "plain"]), Some(text));
    assert_eq!(printed(&out), "one\r\ntwo\n");
    let out = run(vedi(&d.0, &["-F", "--view-style", "raw"]), Some(text));
    assert_eq!(printed(&out), "^[[31mone^[[0m\r\ntwo\n");
}

// Text that outgrows the screen is paged as soon as it does, the input
// still open; with no terminal, paging fails.
#[test]
fn one_page_pages_before_eof() {
    let d = TempDir::new();
    let mut c = vedi(&d.0, &["-F"]);
    c.env("LINES", "3")
        .env("COLUMNS", "40")
        .stdin(Stdio::piped());
    let mut child = c.spawn().unwrap();
    let mut w = child.stdin.take().unwrap();
    w.write_all(b"1\n2\n3\n").unwrap();
    let out = wait(child, Some(w));
    assert_eq!(out.code, 1);
    assert_eq!(out.stdout, "");
    assert!(
        out.stderr.starts_with("vedi: open /dev/tty: "),
        "{}",
        out.stderr
    );
}

#[test]
fn open_cmd_by_name() {
    let d = TempDir::new();
    let conf = d.file("vedi.conf", "open_cmd *.md sed s/l/L/g\n");
    let a = d.file("a.md", "hello\n");
    let b = d.file("b.txt", "hello\n");
    let out = run(vedi(&d.0, &["--config", &conf, "-F", &a, &b]), None);
    assert_eq!(printed(&out), "heLLo\nhello\n");
}

#[test]
fn open_cmd_leaves_stdin() {
    let d = TempDir::new();
    let out = run(
        vedi(&d.0, &["--open-cmd", "cat -n %s", "-F"]),
        Some("hello\n"),
    );
    assert_eq!(printed(&out), "hello\n");
}

/// A named pipe at `name` that "hello\n" is written to once opened.
fn fifo(d: &TempDir, name: &str) -> String {
    let p = d.path(name);
    assert!(Command::new("mkfifo").arg(&p).status().unwrap().success());
    let w = p.clone();
    thread::spawn(move || {
        let _ = fs::write(w, "hello\n");
    });
    p
}

#[test]
fn one_page_reads_a_fifo() {
    let d = TempDir::new();
    let p = fifo(&d, "pipe");
    let out = run(vedi(&d.0, &["-F", &p]), None);
    assert_eq!(printed(&out), "hello\n");
}

// Left for the command to open: opened twice, the second reader would
// wait for a writer that has been and gone.
#[test]
fn open_cmd_reads_a_fifo() {
    let d = TempDir::new();
    let p = fifo(&d, "pipe");
    let out = run(vedi(&d.0, &["--open-cmd", "cat %s", "-F", &p]), None);
    assert_eq!(printed(&out), "hello\n");
}

// The missing file is the error, before any command runs.
#[test]
fn open_cmd_missing_file() {
    let d = TempDir::new();
    let p = d.path("missing");
    let marker = d.path("ran");
    let cmd = format!("touch {marker}");
    let out = run(vedi(&d.0, &["--open-cmd", &cmd, &p]), None);
    assert_eq!(out.code, 1);
    assert_eq!(
        out.stderr,
        format!("vedi: stat {p}: No such file or directory (os error 2)\n")
    );
    assert!(!Path::new(&marker).exists());
}

#[test]
fn open_cmd_not_found() {
    let d = TempDir::new();
    let f = d.file("f", "");
    let out = run(
        vedi(&d.0, &["--open-cmd", "vedi-no-such-command %s", &f]),
        None,
    );
    assert_eq!(out.code, 1);
    assert_eq!(
        out.stderr,
        "vedi: exec vedi-no-such-command: No such file or directory (os error 2)\n"
    );
}

/// Polls `f` until it holds, failing after 5 s.
fn eventually(what: &str, mut f: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !f() {
        assert!(Instant::now() < deadline, "{what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// Whether `pid` still runs. A zombie does not: an orphan stays one
/// where pid 1 reaps nothing, as in a container.
fn running(pid: libc::pid_t) -> bool {
    // SAFETY: signal 0 only checks that the process exists.
    if unsafe { libc::kill(pid, 0) } != 0 {
        return false;
    }
    // The state follows the name, which may itself hold a ')'.
    #[cfg(target_os = "linux")]
    if let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) {
        return !stat.rsplit(')').next().unwrap_or("").starts_with(" Z");
    }
    true
}

// A signal that ends vedi ends the command too, in a group of its own
// though it is, and vedi dies of the signal: while the text is awaited,
// and while a later file, a named pipe with no writer, is still opening.
#[test]
fn signal_kills_open_cmd() {
    for sig in [libc::SIGHUP, libc::SIGINT, libc::SIGQUIT, libc::SIGTERM] {
        for blocked in [false, true] {
            let d = TempDir::new();
            let f = d.file("f.cmd", "");
            let pid_file = d.path("pid");
            let script = d.file(
                "cmd",
                &format!(
                    "#!/bin/sh\necho $$ > {pid_file}.tmp\nmv {pid_file}.tmp {pid_file}\nexec sleep 30\n"
                ),
            );
            fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
            let conf = d.file("vedi.conf", &format!("open_cmd *.cmd {script}\n"));
            let mut args = vec!["--config", &conf, "-F", &f];
            let pipe = d.path("pipe");
            if blocked {
                assert!(
                    Command::new("mkfifo")
                        .arg(&pipe)
                        .status()
                        .unwrap()
                        .success()
                );
                args.push(&pipe);
            }
            let child = vedi(&d.0, &args).spawn().unwrap();
            eventually("the command never ran", || Path::new(&pid_file).exists());
            let cmd: libc::pid_t = fs::read_to_string(&pid_file)
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            // SAFETY: kill takes no pointers; the child is unreaped.
            assert_eq!(unsafe { libc::kill(child.id() as libc::pid_t, sig) }, 0);
            let out = wait(child, None);
            assert_eq!(out.signal, Some(sig), "{}", out.stderr);
            eventually("the command outlived vedi", || !running(cmd));
        }
    }
}
