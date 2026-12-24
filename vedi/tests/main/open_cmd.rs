use super::*;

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

#[test]
fn open_cmd_by_name() {
    let d = TempDir::new();
    let conf = d.file("vedi.conf", "open_cmd *.md sed s/l/L/g\n");
    let a = d.file("a.md", "hello\n");
    let b = d.file("b.txt", "hello\n");
    let out = run(vedi(&d.0, &["--config", &conf, "-F", &a, &b]), None);
    assert_eq!(printed(&out), "heLLo\nhello\n");
}

// A file is the command's stdin, and the command gets its name only
// where %s asks.
#[test]
fn open_cmd_reads_the_file_on_stdin() {
    let d = TempDir::new();
    let f = d.file("f", "hello\n");
    for (cmd, want) in [
        ("sh -c 'echo $#; cat' sh", "0\nhello\n".to_string()),
        ("sh -c 'echo $1; cat' sh %s", format!("{f}\nhello\n")),
    ] {
        let out = run(vedi(&d.0, &["--open-cmd", cmd, "-F", &f]), None);
        assert_eq!(printed(&out), want, "{cmd}");
    }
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

// Left for the command to open, by the name it is given even without
// %s: opened twice, the second reader would wait for a writer that has
// been and gone.
#[test]
fn open_cmd_reads_a_fifo() {
    for cmd in ["cat %s", "cat"] {
        let d = TempDir::new();
        let p = fifo(&d, "pipe");
        let out = run(vedi(&d.0, &["--open-cmd", cmd, "-F", &p]), None);
        assert_eq!(printed(&out), "hello\n", "{cmd}");
    }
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
