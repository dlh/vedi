use super::*;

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

#[test]
fn one_page_prints_colors() {
    let d = TempDir::new();
    let text = "\x1b[31mred\x1b[0m\nplain\n";
    let out = run(vedi(&d.0, &["-F"]), Some(text));
    assert_eq!(printed(&out), text);
}

// --secure, VEDI_SECURE and LESSSECURE run no open command; LESSSECURE
// does at any value but the empty one, as in less.
#[test]
fn secure_runs_no_open_cmd() {
    let d = TempDir::new();
    let a = d.file("a", "abc\n");
    let flags = ["-F", "--open-cmd", "tr a-z A-Z"];
    let read = |more: &[&str], vars: &[(&str, &str)]| {
        let mut c = vedi(&d.0, &[&flags[..], more, &[&a]].concat());
        c.envs(vars.iter().copied());
        printed(&run(c, None)).to_string()
    };
    #[cfg(unix)]
    for name in ["VEDI_SECURE", "LESSSECURE"] {
        use std::os::unix::ffi::OsStrExt;
        let mut c = vedi(&d.0, &[&flags[..], &[&a]].concat());
        c.env(name, std::ffi::OsStr::from_bytes(b"\xff"));
        assert_eq!(printed(&run(c, None)), "abc\n", "{name} not UTF-8");
    }
    assert_eq!(read(&[], &[]), "ABC\n");
    assert_eq!(read(&["--secure"], &[]), "abc\n");
    assert_eq!(read(&[], &[("VEDI", "--secure")]), "abc\n");
    assert_eq!(read(&[], &[("VEDI_SECURE", "1")]), "abc\n");
    assert_eq!(read(&[], &[("LESSSECURE", "1")]), "abc\n");
    assert_eq!(read(&[], &[("LESSSECURE", "0")]), "abc\n");
    // A file of that name is no flag.
    let mut c = vedi(&d.0, &[&flags[..], &["--", "--secure"]].concat());
    c.current_dir(&d.0);
    d.file("--secure", "abc\n");
    assert_eq!(printed(&run(c, None)), "ABC\n");
    assert_eq!(
        read(&[], &[("VEDI_SECURE", "0"), ("LESSSECURE", "")]),
        "ABC\n"
    );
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
fn one_page_reads_a_fifo() {
    let d = TempDir::new();
    let p = fifo(&d, "pipe");
    let out = run(vedi(&d.0, &["-F", &p]), None);
    assert_eq!(printed(&out), "hello\n");
}
