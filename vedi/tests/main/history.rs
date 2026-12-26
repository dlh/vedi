use super::*;

// A file name may hold line breaks, which no spec can name. Completed
// at `:write`, it is not saved to the history, so the rest of the name
// cannot become lines and sections of their own.
#[test]
fn completed_name_with_line_breaks_is_not_saved() {
    let d = TempDir::new();
    let f = d.file("f", "hello\n");
    d.file("a\n.command\n\"x\n.search\n\"y", "");
    let mut c = vedi(&d.0, &[&f]);
    c.current_dir(&d.0);
    let steps: &[(&[u8], &[u8])] = &[(b"hello", b":write a\t"), (b"^J", b"\rq")];
    let out = on_pty(c, steps);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        fs::read_to_string(d.0.join("vedi/history")).unwrap(),
        "# vedi history 1\n.search\n.command\n.filter\n"
    );
}

// With less's flags, LESSHISTFILE=- or /dev/null keeps no history
// file. Another value names less's own file, which vedi leaves alone.
#[test]
fn lesshistfile_turns_the_history_file_off() {
    let cases: &[(&[&str], &str, bool)] = &[
        (&["--less-flags"], "-", false),
        (&["--less-flags"], "/dev/null", false),
        (&["--less-flags"], "lesshst", true),
        (&[], "-", true),
    ];
    for &(flags, value, kept) in cases {
        let d = TempDir::new();
        let f = d.file("f", "hello\n");
        let mut c = vedi(&d.0, &[flags, &[&f]].concat());
        c.current_dir(&d.0).env("LESSHISTFILE", value);
        let out = on_pty(c, &[(b"hello", b"/h\rq")]);
        assert_eq!(out.code, 0, "{}", out.stderr);
        let saved = d.0.join("vedi/history").exists();
        assert_eq!(saved, kept, "{flags:?} LESSHISTFILE={value}");
        assert!(!d.0.join("lesshst").exists());
    }
}
