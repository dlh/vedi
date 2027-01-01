//! The binary, run on temp files. Each run is in a session of its own,
//! with no controlling terminal, so it can never page on the one
//! running the tests, and runs the same without one.
#![allow(unsafe_code)]

mod charset;
mod cli;
mod edit;
mod highlight;
mod history;
mod less;
mod link;
mod one_page;
mod open_cmd;
mod pagers;
mod terminal;

use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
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
/// `home`, where there is none, and the history is kept there.
fn vedi(home: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_vedi"));
    c.args(args);
    in_session(c, home)
}

/// vedi run by `name`, a link to it in `d`.
fn linked(d: &TempDir, name: &str, args: &[&str]) -> Command {
    let link = d.0.join(name);
    if !link.exists() {
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_vedi"), &link).unwrap();
    }
    let mut c = Command::new(link);
    c.args(args);
    in_session(c, &d.0)
}

/// `c`, run as `vedi` runs vedi: in a UTF-8 locale, whatever the
/// tests run in.
fn in_session(mut c: Command, home: &Path) -> Command {
    c.env_remove("VEDI")
        .env_remove("VEDI_SECURE")
        .env_remove("LESSSECURE")
        .env_remove("LESS")
        .env_remove("LESSEDIT")
        .env_remove("LESSHISTFILE")
        .env_remove("LESSOPEN")
        .env_remove("COLUMNS")
        .env_remove("LINES")
        .env_remove("LC_ALL")
        .env_remove("LC_CTYPE")
        .env("LANG", "C.UTF-8")
        .env("XDG_CONFIG_HOME", home)
        .env("XDG_STATE_HOME", home)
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
    /// What vedi wrote to its pty, when it ran on one.
    pty: Vec<u8>,
}

/// Waits for `child`, killing it and failing after 10 s; `stdin` is
/// held open until then.
fn wait(child: Child, stdin: Option<ChildStdin>) -> Out {
    wait_or(child, stdin, String::new)
}

/// `wait`, whose failure also says `drawn`: what a hung vedi wrote.
fn wait_or(mut child: Child, stdin: Option<ChildStdin>, drawn: impl Fn() -> String) -> Out {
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
            panic!("vedi hung {}", drawn());
        }
        thread::sleep(Duration::from_millis(10));
    };
    drop(stdin);
    Out {
        code: status.code().unwrap_or(-1),
        signal: status.signal(),
        stdout: out.join().unwrap(),
        stderr: err.join().unwrap(),
        pty: Vec::new(),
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
    // It holds the pty open through the streams it was given.
    drop(c);
    let all = Arc::new(Mutex::new(Vec::new()));
    let (done_tx, done) = mpsc::channel::<()>();
    let all_w = all.clone();
    thread::spawn(move || {
        let _done = done_tx;
        let mut seen = Vec::new();
        let mut buf = [0; 4096];
        let mut answered = false;
        let mut steps = steps.into_iter().peekable();
        while let Ok(n @ 1..) = r.read(&mut buf) {
            all_w.lock().unwrap().extend_from_slice(&buf[..n]);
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
    let mut out = wait_or(vedi, None, || {
        format!("{:?}", String::from_utf8_lossy(&all.lock().unwrap()))
    });
    drop(child);
    // The reader ends once the pty is closed, its last bytes read; a
    // command vedi ran may hold it open longer.
    let _ = done.recv_timeout(Duration::from_secs(2));
    out.pty = all.lock().unwrap().clone();
    out
}

/// `name`, where it is a file in a directory of PATH.
fn on_path(name: &str) -> Option<PathBuf> {
    all_on_path(name).into_iter().next()
}

/// Each `name` on PATH, in its order.
fn all_on_path(name: &str) -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .filter(|p| p.is_file())
        .collect()
}

/// An executable script in `d`, for `$VISUAL`.
fn script(d: &TempDir, name: &str, body: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let p = d.file(name, &format!("#!/bin/sh\n{body}"));
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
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
