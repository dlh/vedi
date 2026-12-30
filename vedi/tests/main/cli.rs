use super::*;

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

// -V is less's flag for the version, and no flag of vedi's. Run by a
// less name, vedi gives the version of less first, as a program that
// asks less its version reads it; --less-flags keeps vedi's alone.
#[test]
fn less_name_takes_less_flags() {
    let d = TempDir::new();
    for name in ["vediless", "less"] {
        for flag in ["-V", "--version"] {
            let out = run(linked(&d, name, &[flag]), None);
            assert_eq!(
                printed(&out),
                format!("less 710 (vedi {})\n", vedi::VERSION)
            );
        }
    }
    let out = run(vedi(&d.0, &["--less-flags", "-V"]), None);
    assert_eq!(printed(&out), format!("vedi {}\n", vedi::VERSION));
    let out = run(vedi(&d.0, &["-V"]), None);
    assert_eq!(out.code, 1);
    let out = run(linked(&d, "other", &["-V"]), None);
    assert_eq!(out.code, 1);
}

// The config's less_names replace vediless and less: the default
// config's, or those of the one VEDI names.
#[test]
fn less_name_from_the_config() {
    let d = TempDir::new();
    fs::create_dir(d.0.join("vedi")).unwrap();
    d.file("vedi/vedi.conf", "less_names pg more\n");
    let as_less = format!("less 710 (vedi {})\n", vedi::VERSION);
    for name in ["pg", "more"] {
        let out = run(linked(&d, name, &["-V"]), None);
        assert_eq!(printed(&out), as_less);
    }
    let out = run(linked(&d, "vediless", &["-V"]), None);
    assert_eq!(out.code, 1);
    let conf = d.file("other.conf", "less_names vl\n");
    let mut c = linked(&d, "vl", &["-V"]);
    c.env("VEDI", format!("--config {conf}"));
    assert_eq!(printed(&run(c, None)), as_less);
}

// LESS is read when vedi takes less's flags, and only then.
#[test]
fn less_name_reads_less_env() {
    let d = TempDir::new();
    let a = d.file("a", "a\n");
    let mut c = linked(&d, "vediless", &[&a]);
    c.env("LESS", "FRX");
    assert_eq!(printed(&run(c, None)), "a\n");
    let mut c = vedi(&d.0, &["-F", &a]);
    c.env("LESS", "-V");
    assert_eq!(printed(&run(c, None)), "a\n");
}

// LESSOPEN's command prints the text; when it prints nothing the file
// is read as it is, unless LESSOPEN starts with two pipes and the
// command succeeds. What it prints passes as it is. -L, --secure and a
// run that takes vedi's flags do not read it.
#[test]
fn less_name_reads_through_lessopen() {
    let d = TempDir::new();
    let a = d.file("a b", "abc\n");
    let read = |lessopen: &str, args: &[&str]| {
        let mut c = linked(&d, "vediless", args);
        c.env("LESS", "F").env("LESSOPEN", lessopen);
        printed(&run(c, None)).to_string()
    };
    assert_eq!(read("|tr a-z A-Z < %s", &[&a]), "ABC\n");
    assert_eq!(read("||- tr a-z A-Z < '%s'", &[&a]), "ABC\n");
    assert_eq!(read("|true %s", &[&a]), "abc\n");
    assert_eq!(read("||true %s", &[&a]), "");
    assert_eq!(read("||false %s", &[&a]), "abc\n");
    assert_eq!(read("||exec true %s", &[&a]), "");
    assert_eq!(read("||echo %%s %s", &[&a]), format!("%s {a}\n"));
    assert_eq!(read("|printf '%%s\\n' %s", &[&a]), format!("{a}\n"));
    assert_eq!(read("|printf x; : %s", &[&a]), "x");
    assert_eq!(read("||printf x; : %s", &[&a]), "x");
    assert_eq!(read("|printf x", &[&a]), "abc\n");
    let mut c = vedi(&d.0, &["--secure", "-F", &a]);
    c.env("VEDI", "--less-flags")
        .env("LESSOPEN", "|tr a-z A-Z < %s");
    assert_eq!(printed(&run(c, None)), "abc\n");
    // Nor is it the value of an option $LESS ends on.
    let mut c = vedi(&d.0, &["--secure", "-F", &a]);
    c.env("VEDI", "--less-flags")
        .env("LESS", "-P")
        .env("LESSOPEN", "|tr a-z A-Z < %s");
    assert_eq!(printed(&run(c, None)), "abc\n");
    assert_eq!(read("|tr a-z A-Z < %s", &["-L", &a]), "abc\n");
    let mut c = vedi(&d.0, &["-F", &a]);
    c.env("LESSOPEN", "|tr a-z A-Z < %s");
    assert_eq!(printed(&run(c, None)), "abc\n");
}

// A run of blank lines is one, in a file, in a pipe and under less's -s;
// each file's own, so the last of one and the first of the next stay.
#[test]
fn squeeze_blank_lines() {
    let d = TempDir::new();
    let a = d.file("a", "a\n\n\n\nb\n\n\n");
    let b = d.file("b", "\n\nc\n");
    let flags = ["-F", "--no-file-separators", "--squeeze-blank-lines"];
    let out = run(vedi(&d.0, &[&flags[..], &[&a, &b]].concat()), None);
    assert_eq!(printed(&out), "a\n\nb\n\n\nc\n");
    let out = run(vedi(&d.0, &flags), Some("a\n\n\nb\n"));
    assert_eq!(printed(&out), "a\n\nb\n");
    let out = run(linked(&d, "vediless", &["-Fs", &a]), None);
    assert_eq!(printed(&out), "a\n\nb\n\n");
    let out = run(vedi(&d.0, &["-F", &a]), None);
    assert_eq!(printed(&out), "a\n\n\n\nb\n\n\n");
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

// $VEDI that is not UTF-8 is refused, not passed over with its --secure.
#[cfg(unix)]
#[test]
fn vedi_env_not_utf8_errors() {
    use std::os::unix::ffi::OsStrExt;
    let d = TempDir::new();
    let a = d.file("a", "abc\n");
    let mut c = vedi(&d.0, &["-F", &a]);
    c.env(
        "VEDI",
        std::ffi::OsStr::from_bytes(b"--secure --config \xff"),
    );
    let out = run(c, None);
    assert_eq!((out.code, out.stdout.as_str()), (1, ""));
    assert_eq!(out.stderr, format!("vedi: VEDI: not UTF-8\n{USAGE}"));
}

// Piped input too large for memory is kept in a file made in TMPDIR and
// unlinked at once, which changes that directory; with --secure it is
// made elsewhere, as another user may have set TMPDIR.
#[test]
fn secure_passes_over_tmpdir() {
    let d = TempDir::new();
    let tmp = d.0.join("tmp");
    fs::create_dir(&tmp).unwrap();
    let changed = |more: &[&str]| {
        let pipe = d.path(&format!("in{}", more.len()));
        assert!(
            Command::new("mkfifo")
                .arg(&pipe)
                .status()
                .unwrap()
                .success()
        );
        let to = pipe.clone();
        thread::spawn(move || {
            let mut text = "a line of sixty-three bytes and its newline, said many times..\n"
                .repeat((33 << 20) / 63);
            text.push_str("LAST\n");
            let _ = fs::write(to, text);
        });
        let before = fs::metadata(&tmp).unwrap().modified().unwrap();
        let mut c = vedi(&d.0, &[&["+G"][..], more].concat());
        c.env("TMPDIR", &tmp).stdin(fs::File::open(&pipe).unwrap());
        let out = on_pty(c, &[(b"LAST", b"q")]);
        assert_eq!(out.code, 0, "{}", out.stderr);
        fs::metadata(&tmp).unwrap().modified().unwrap() != before
    };
    assert!(changed(&[]), "the file is made in TMPDIR");
    assert!(!changed(&["--secure"]), "TMPDIR is passed over");
}

// In secure mode a config that does not load is passed over, whatever
// went wrong: another user may have named it. Nothing is said where the
// text is printed; the status line says the same of each. A symlink to
// one that loads is read.
#[test]
fn secure_passes_over_bad_config() {
    let d = TempDir::new();
    let a = d.file("a", "a\n\n\nb\n");
    d.file("line.conf", "squeeze_blank_lines yes\nroot:secret\n");
    d.file(
        "include.conf",
        "squeeze_blank_lines yes\ninclude none.conf\n",
    );
    fs::create_dir(d.0.join("dir.conf")).unwrap();
    let run_with = |conf: &str, more: &[&str]| {
        let args = [&["-F", "--config", conf][..], more, &[&a]].concat();
        run(vedi(&d.0, &args), None)
    };
    // A FIFO nobody writes to is not waited on; `run` fails a run that
    // hangs.
    let pipe = d.path("pipe.conf");
    assert!(
        Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(printed(&run_with(&pipe, &["--secure"])), "a\n\n\nb\n");
    let mut plain = Vec::new();
    for name in ["none.conf", "line.conf", "include.conf", "dir.conf"] {
        let conf = d.path(name);
        assert_eq!(printed(&run_with(&conf, &["--secure"])), "a\n\n\nb\n");
        let paged = on_pty(
            vedi(&d.0, &["--secure", "--config", &conf, &a]),
            &[(b"config not loaded", b"q")],
        );
        assert_eq!(paged.code, 0, "{}", paged.stderr);
        let pty = String::from_utf8_lossy(&paged.pty);
        assert!(!pty.contains(name) && !pty.contains("secret"), "{pty:?}");
        // Without --secure each says why, in its own words.
        let out = run_with(&conf, &[]);
        assert_eq!(out.code, 1);
        plain.push(out.stderr.replace(name, ""));
    }
    plain.sort();
    plain.dedup();
    assert_eq!(plain.len(), 4);
    let conf = d.file("fine.conf", "squeeze_blank_lines yes\n");
    let link = d.path("link.conf");
    std::os::unix::fs::symlink(&conf, &link).unwrap();
    for conf in [conf, link] {
        assert_eq!(printed(&run_with(&conf, &["--secure"])), "a\n\nb\n");
    }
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
