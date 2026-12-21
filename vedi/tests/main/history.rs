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
