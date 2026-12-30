use super::*;

fn argv(cmd: &str) -> Option<Vec<String>> {
    Some(cmd.split(' ').map(String::from).collect())
}

fn open_cmd_options(open: Opener) -> Options {
    let mut opts = with_opener(open);
    opts.names = vec!["a.md".into()];
    opts.stdin = vec![false];
    opts.runtime.open_cmd = Some(Box::new(|name: &str| {
        let cmds: &[&str] = match name.rsplit('.').next() {
            Some("md") => &["mdcat", "bat"],
            Some("txt") => &["cat"],
            _ => &[],
        };
        let step = |c: &&str| OpenStep {
            argv: vec![c.to_string(), name.into()],
            highlight: false,
            no_raw: false,
        };
        cmds.iter().map(step).collect()
    }));
    opts
}

/// O steps every file at once: one with fewer commands is read as it
/// is until the cycle comes round.
#[test]
fn open_cmd_cycle_outruns_shorter_file() {
    let (open, gens) = opener(0);
    let opts = Options {
        names: vec!["a.md".into(), "b.txt".into()],
        stdin: vec![false, false],
        ..open_cmd_options(open)
    };
    let mut a = App::new(TestTerminal::new(40, 4), two_parts(), GEN, opts);
    a.draw();
    for _ in 0..3 {
        press(&mut a, "O");
    }
    let argvs: Vec<_> = gens.borrow().iter().map(|g| g.1.clone()).collect();
    assert_eq!(
        argvs,
        [
            [argv("bat a.md"), None],
            [None, None],
            [argv("mdcat a.md"), argv("cat b.txt")]
        ]
    );
}

/// The message names the input the cursor is in when the text lands,
/// not the one it was in when O was pressed.
#[test]
fn open_cmd_status_follows_cursor() {
    let (open, gens) = opener(0);
    let opts = Options {
        names: vec!["a.md".into(), "b.txt".into()],
        stdin: vec![false, false],
        ..open_cmd_options(open)
    };
    let mut a = App::new(TestTerminal::new(40, 4), two_parts(), GEN, opts);
    a.draw();
    for _ in 0..3 {
        press(&mut a, "O");
    }
    press(&mut a, "Down");
    let g = gens.borrow()[2].0;
    let mut ix = Indexer::new();
    let chunk = |s: &str| Some(Arc::from(s.as_bytes()));
    a.handle(Event::Progress(g, Progress::Part { offset: 0 }));
    let indexed = ix.feed(b"x\n");
    a.handle(Event::Progress(
        g,
        Progress::Data {
            chunk: chunk("x\n"),
            indexed,
        },
    ));
    let offset = ix.offset();
    a.handle(Event::Progress(g, Progress::Part { offset }));
    let indexed = ix.feed(b"y\n");
    a.handle(Event::Progress(
        g,
        Progress::Data {
            chunk: chunk("y\n"),
            indexed,
        },
    ));
    let indexed = ix.finish();
    a.handle(Event::Progress(
        g,
        Progress::Data {
            chunk: None,
            indexed,
        },
    ));
    a.handle(Event::Progress(g, finished(None)));
    a.draw();
    assert!(
        row(&a, 3).starts_with("open_cmd cat b.txt"),
        "{:?}",
        row(&a, 3)
    );
}

/// O's message waits for the text it describes, and a read error
/// takes its place. O steps through a file's commands, then none.
#[test]
fn open_cmd_status_lands_with_text() {
    let (open, gens) = opener(0);
    let mut a = app(40, 4, "old\n", open_cmd_options(open));
    press(&mut a, "O");
    assert!(row(&a, 3).contains("reloading…"), "{:?}", row(&a, 3));
    finish_reload(&mut a, &gens, 0, "bat\n");
    assert!(
        row(&a, 3).ends_with("  open_cmd bat a.md"),
        "{:?}",
        row(&a, 3)
    );
    press(&mut a, "O");
    finish_reload(&mut a, &gens, 1, "raw\n");
    assert!(row(&a, 3).ends_with("  open_cmd ''"), "{:?}", row(&a, 3));
    press(&mut a, "O");
    end_reload(&mut a, &gens, 2, "", Some("exit 1"));
    assert!(
        row(&a, 3).starts_with("read error: exit 1"),
        "{:?}",
        row(&a, 3)
    );
}

/// O during a reload drops it and starts its own: the old reader's
/// data is not taken up.
#[test]
fn open_cmd_toggle_replaces_pending_reload() {
    let (open, gens) = opener(0);
    let mut a = app(40, 4, "old\n", open_cmd_options(open));
    press(&mut a, "O");
    press(&mut a, "O");
    let argvs: Vec<_> = gens.borrow().iter().map(|g| g.1.clone()).collect();
    assert_eq!(argvs, [[argv("bat a.md")], [None]]);
    finish_reload(&mut a, &gens, 1, "new\n");
    assert_eq!(row(&a, 0), "new");
    assert!(row(&a, 3).ends_with("  open_cmd ''"), "{:?}", row(&a, 3));
    finish_reload(&mut a, &gens, 0, "stale\n");
    assert_eq!(row(&a, 0), "new");
}

/// With the status line hidden, O's message landing after a mouse
/// copy's takes its own row: only what the mouse's copy said is drawn
/// over the text.
#[test]
fn open_cmd_status_after_mouse_copy_takes_a_row() {
    let (open, gens) = opener(0);
    let mut opts = open_cmd_options(open);
    opts.settings.status_line = false;
    let mut a = app(40, 4, "old\n", opts);
    press(&mut a, "O");
    mouse(&mut a, MouseKind::Press, 0, 0);
    mouse(&mut a, MouseKind::Drag, 2, 0);
    mouse(&mut a, MouseKind::Release, 2, 0);
    assert_eq!(row(&a, 3), "copied 3 chars                    h help");
    assert_eq!(
        a.views.shown.rows(),
        4,
        "the copy's message is over the text"
    );
    finish_reload(&mut a, &gens, 0, "bat\n");
    assert_eq!(row(&a, 3), "open_cmd bat a.md                 h help");
    assert_eq!(a.views.shown.rows(), 3, "the message has its own row");
}

fn two_parts() -> Buffer {
    let mut f = Fill::memory(false);
    f.part();
    f.write(b"a\n");
    f.part();
    f.write(b"b\n");
    f.finish(None);
    f.buf
}

/// A two-row view of `buf` with separators, the second input's
/// separator row at the top.
fn on_second_input(buf: Buffer) -> TextView {
    let geom = Geometry {
        rows: 2,
        height: 3,
        cols: 20,
        separators: Separators::Each,
        ..Geometry::default()
    };
    let mut v = TextView::new(buf, Start::default(), geom);
    v.go(Motion::NextInput, false);
    assert_eq!(v.top(), Row::sep(1));
    v
}

#[test]
fn reload_keeps_separator_top() {
    let mut v = on_second_input(two_parts());
    v.change_text(|b| *b = two_parts(), &Step::default());
    assert_eq!(v.top(), Row::sep(1));
}

/// A separator top past the new end starts over from the first row,
/// the first line's separator if it has one.
#[test]
fn reload_separator_top_past_end() {
    let mut f = Fill::memory(false);
    f.part();
    f.write(b"a\n");
    f.finish(None);
    let mut v = on_second_input(two_parts());
    v.change_text(|b| *b = f.buf, &Step::default());
    assert_eq!(v.top(), Row::sep(0));
    assert_eq!(v.cursor(), Pos::default());
}

#[test]
fn reload_pending_status() {
    let (open, gens) = opener(0);
    let mut a = app(40, 4, "old\n", with_opener(open));
    a.handle(Event::Changed);
    a.draw();
    assert!(row(&a, 3).ends_with("  reloading…"), "{:?}", row(&a, 3));
    assert_eq!(row(&a, 0), "old");
    finish_reload(&mut a, &gens, 0, "new\n");
    assert_eq!(row(&a, 0), "new");
    assert!(!row(&a, 3).contains("reloading"), "{:?}", row(&a, 3));
}

/// Changes during a reload start exactly one more after it.
#[test]
fn reload_coalesces() {
    let (open, gens) = opener(0);
    let mut a = app(30, 4, "old\n", with_opener(open));
    for _ in 0..3 {
        a.handle(Event::Changed);
    }
    assert_eq!(gens.borrow().len(), 1, "opens during a reload");
    finish_reload(&mut a, &gens, 0, "one\n");
    assert_eq!(gens.borrow().len(), 2, "opens after the first swap");
    finish_reload(&mut a, &gens, 1, "two\n");
    assert_eq!(gens.borrow().len(), 2, "opens after the second swap");
    assert_eq!(row(&a, 0), "two");
}

/// auto_reload no at the : prompt drops the reload a change during the
/// running one asked for.
#[test]
fn auto_reload_off_drops_queued_reload() {
    let (open, gens) = opener(0);
    let mut a = app(30, 4, "old\n", with_opener(open));
    a.handle(Event::Changed);
    a.handle(Event::Changed);
    a.run_command("auto_reload no");
    finish_reload(&mut a, &gens, 0, "one\n");
    assert_eq!(gens.borrow().len(), 1, "opens after the swap");
    assert_eq!(row(&a, 0), "one");
}

#[test]
fn reload_open_fails_on_change() {
    let (open, _) = opener(usize::MAX);
    let mut a = app(30, 4, "old\n", with_opener(open));
    a.handle(Event::Changed);
    a.draw();
    assert_eq!(a.status, None, "only the key reports");
    assert_eq!(row(&a, 0), "old");
}

/// A reload lands while the startup buffer is still being read; the old
/// reader's later data does not come back.
#[test]
fn reload_during_first_read() {
    let (open, gens) = opener(0);
    let (mut a, mut ix) = reading(30, 4, with_opener(open));
    feed(&mut a, &mut ix, "one\n");
    a.handle(Event::Changed);
    finish_reload(&mut a, &gens, 0, "two\n");
    assert_eq!(row(&a, 0), "two");
    feed(&mut a, &mut ix, "more\n");
    done(&mut a, &mut ix, None);
    assert_eq!(row(&a, 0), "two", "the old reader's data");
    assert!(!row(&a, 3).contains("reading"), "{:?}", row(&a, 3));
}

#[test]
fn reload_key_reports_failure() {
    let (open, _) = opener(usize::MAX);
    let mut a = app(30, 4, "old\n", with_opener(open));
    press(&mut a, "R");
    assert!(
        row(&a, 3).starts_with("reload failed: boom"),
        "{:?}",
        row(&a, 3)
    );
}

/// A failed reload by O says so, not which command.
#[test]
fn open_cmd_key_reports_failure() {
    let (open, _) = opener(usize::MAX);
    let mut a = app(30, 4, "old\n", with_opener(open));
    press(&mut a, "O");
    assert_eq!(a.status, error("reload failed: boom"));
}

/// O that fails to open still drops the selection: the mode turned, so
/// the next reload brings text the selected lines are not in.
#[test]
fn open_cmd_toggle_deselects_when_open_fails() {
    let (open, gens) = opener(1);
    let mut a = app(30, 4, "old\n", with_opener(open));
    press(&mut a, "Ctrl+a");
    assert!(a.views.shown.selection().is_some());
    press(&mut a, "O");
    assert_eq!(a.status, error("reload failed: boom"));
    assert_eq!(a.views.shown.selection(), None);
    press(&mut a, "R");
    finish_reload(&mut a, &gens, 0, "new\n");
    assert_eq!(row(&a, 0), "new");
    assert_eq!(a.views.shown.selection(), None);
}

/// A file that vanished when a change came is read again on the next
/// change.
#[test]
fn reload_after_vanished_file_still_reloads() {
    let (open, gens) = opener(1);
    let mut a = app(30, 4, "old\n", with_opener(open));
    a.handle(Event::Changed);
    assert!(gens.borrow().is_empty());
    a.handle(Event::Changed);
    assert_eq!(gens.borrow().len(), 1);
    finish_reload(&mut a, &gens, 0, "new\n");
    assert_eq!(row(&a, 0), "new");
}

/// A reload while +/ is still looking searches the new text from its
/// first line: while the first text is read, and once it is read with
/// a search too slow to have ended.
#[test]
fn reload_searches_the_new_text_for_the_start_search() {
    let held = "one\nneedle no\nthree\n";
    for (pattern, old, read) in [
        ("needle", "one\ntwo\nthree\n", false),
        ("needle$", held, false),
        ("needle$", held, true),
    ] {
        let (open, gens) = opener(0);
        let mut opts = with_opener(open);
        let slow = pattern.ends_with('$');
        opts.settings.search_regex = slow;
        opts.runtime.budget = Some(crate::app::SEARCH_FOR);
        opts.start_search = Some(StartSearch::Search(pattern.into()));
        let hold = slow.then(|| opts.runtime.workers.as_ref().expect("a pool").hold());
        let (mut a, mut ix) = reading(30, 5, opts);
        feed(&mut a, &mut ix, old);
        if read {
            done(&mut a, &mut ix, None);
        }
        assert_eq!(a.views.shown.searching(), slow);
        a.handle(Event::Changed);
        finish_reload(&mut a, &gens, 0, "one\nneedle\n");
        drop(hold);
        a.settle();
        a.draw();
        assert_eq!(a.cursor().line, 1, "{pattern}, read {read}: {}", row(&a, 4));
    }
}
