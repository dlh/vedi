use super::*;

#[test]
fn read_error_in_status() {
    let (mut a, mut ix) = reading(30, 4, options());
    feed(&mut a, &mut ix, "partial");
    done(&mut a, &mut ix, Some("disk on fire"));
    assert_eq!(row(&a, 3), "read error: disk on fire");
    assert_eq!(style(&a, 0, 3), ERROR);
    assert_eq!(row(&a, 0), "partial", "text kept after error");
}

/// An error from before the app started is on the status line at once.
#[test]
fn notice_in_status() {
    let opts = Options {
        notice: Some("config not loaded".to_string()),
        ..options()
    };
    let a = app(30, 4, "text\n", opts);
    assert!(
        row(&a, 3).starts_with("config not loaded "),
        "{:?}",
        row(&a, 3)
    );
    assert_eq!(style(&a, 0, 3), ERROR);
}

/// A large text's matches are counted a step at a time: the status
/// line names the pattern at once, and the count once it is made.
#[test]
fn large_text_is_counted_in_steps() {
    let mut a = app(60, 4, &large(), options());
    press(&mut a, "/ x Enter");
    assert_eq!(a.cursor(), Pos { line: 0, col: 0 });
    assert!(row(&a, 3).contains("  /x  wrap"), "{:?}", row(&a, 3));
    let mut steps = 0;
    while a.views.shown.counting() {
        a.views.shown.count_more(&Step::default());
        steps += 1;
    }
    a.draw();
    assert!(steps > 0);
    assert!(row(&a, 3).contains("  /x  1/2  wrap"), "{:?}", row(&a, 3));
    press(&mut a, "n");
    assert!(row(&a, 3).contains("  /x  2/2  wrap"), "{:?}", row(&a, 3));
    assert!(!a.views.shown.counting(), "stepped, not counted again");
}

/// n and N before a count is made leave it going: it counts on from
/// where it was, to the match stepped to.
#[test]
fn stepping_keeps_a_count_going() {
    for (keys, want) in [
        ("n", (2, 2)),
        ("N", (2, 2)),
        ("n n", (1, 2)),
        ("n N", (1, 2)),
        ("N n", (1, 2)),
    ] {
        let mut a = app(60, 4, &large(), options());
        press(&mut a, "/ x Enter");
        press(&mut a, keys);
        let v = &mut a.views.shown;
        assert!(v.counting(), "{keys}");
        // Two goes were made, and the text takes four.
        v.count_more(&Step::default());
        v.count_more(&Step::default());
        assert_eq!(v.count(), Some(want), "{keys}");
    }
}

/// Lines read while a count is being made are counted with it, and
/// lines read after join it.
#[test]
fn lines_read_join_a_count() {
    let (mut a, mut ix) = reading(60, 4, options());
    feed(&mut a, &mut ix, &large());
    press(&mut a, "/ x");
    feed(&mut a, &mut ix, "x\n");
    assert_eq!(a.views.shown.count(), None);
    while a.views.shown.counting() {
        a.views.shown.count_more(&Step::default());
    }
    assert_eq!(a.views.shown.count(), Some((1, 3)));
    feed(&mut a, &mut ix, "x\n");
    assert_eq!(a.views.shown.count(), Some((1, 4)), "read since");
}

/// A count made is not shown while lines read since are still to be
/// counted: n steps to a match among them, and the count names it once
/// it has them all.
#[test]
fn count_waits_for_lines_read() {
    let (mut a, mut ix) = reading(60, 4, options());
    feed(&mut a, &mut ix, "x\n");
    press(&mut a, "/ x Enter");
    assert_eq!(a.views.shown.count(), Some((1, 1)));
    feed(&mut a, &mut ix, &large());
    press(&mut a, "n");
    assert_eq!(a.cursor(), Pos { line: 1, col: 0 });
    assert_eq!(a.views.shown.count(), None);
    assert!(row(&a, 3).contains("  /x  wrap"), "{:?}", row(&a, 3));
    while a.views.shown.counting() {
        a.views.shown.count_more(&Step::default());
    }
    assert_eq!(a.views.shown.count(), Some((2, 3)));
}

/// Enter keeps the count made as the line was typed.
#[test]
fn enter_keeps_the_typed_count() {
    let mut a = app(40, 4, &large(), options());
    press(&mut a, "/ x");
    assert!(a.views.shown.counting());
    assert_eq!(a.views.shown.count(), None);
    while a.views.shown.counting() {
        a.views.shown.count_more(&Step::default());
    }
    assert_eq!(a.views.shown.count(), Some((1, 2)));
    press(&mut a, "Enter");
    assert_eq!(a.views.shown.count(), Some((1, 2)));
}

/// A key at the prompt starts the count over for the line as it is.
#[test]
fn typing_starts_the_count_over() {
    let mut a = app(40, 4, &large(), options());
    press(&mut a, "/ x");
    while a.views.shown.counting() {
        a.views.shown.count_more(&Step::default());
    }
    press(&mut a, "Backspace a");
    assert!(a.views.shown.counting());
    assert_eq!(a.views.shown.count(), None);
}

/// A message follows the summary, its words alone in its tone's
/// colors: the row around them stays in reverse video, and the next
/// key takes them off it.
#[test]
fn message_follows_the_summary() {
    let mut a = app(60, 4, "foo\nbar\nfoo", options());
    let bar = Style::default().reverse();
    press(&mut a, "/ f o o Enter n n");
    assert_eq!(
        row(&a, 3),
        "<stdin>  line 1/3  /foo  1/2  wrap  search wrapped    h help"
    );
    for (x, want) in [
        (0, bar),
        (35, bar),
        (36, NOTE),
        (49, NOTE),
        (50, bar),
        (59, bar),
    ] {
        assert_eq!(style(&a, x, 3), want, "cell {x}");
    }
    press(&mut a, "x");
    assert_eq!(
        row(&a, 3),
        "<stdin>  line 1/3  /foo  1/2  wrap  not bound: x      h help"
    );
    for (x, want) in [(35, bar), (36, ERROR), (47, ERROR), (48, bar)] {
        assert_eq!(style(&a, x, 3), want, "cell {x}");
    }
    press(&mut a, "j");
    assert_eq!(style(&a, 36, 3), bar);
}

/// On a row too narrow for both, the message is alone, at the left
/// edge.
#[test]
fn message_alone_on_a_narrow_row() {
    let mut a = app(30, 4, "foo\nbar\nfoo", options());
    let bar = Style::default().reverse();
    press(&mut a, "/ f o o Enter n n");
    assert_eq!(row(&a, 3), "search wrapped          h help");
    for (x, want) in [(0, NOTE), (13, NOTE), (14, bar), (29, bar)] {
        assert_eq!(style(&a, x, 3), want, "cell {x}");
    }
}

/// Each message's tone: a note for what was done, an error for what
/// could not be.
#[test]
fn message_tones() {
    let mut a = app(30, 4, "foo\nbar\nfoo", options());
    press(&mut a, "n");
    assert_eq!(a.status, error("no search pattern"));
    press(&mut a, "/ x Enter");
    assert_eq!(a.status, error("not found: x"));
    press(&mut a, "/ f o o Enter n n");
    assert_eq!(a.status, note("search wrapped"));
    press(&mut a, "x");
    assert_eq!(a.status, error("not bound: x"));
    for (line, want) in [
        ("frob", error("unknown command \"frob\"")),
        ("cycle edge_markers", note("edge_markers yes")),
        ("write out", error("write failed: no file")),
    ] {
        let flow = a.run_command(line);
        a.say(flow);
        assert_eq!(a.status, want);
    }
    press(&mut a, "Shift+Right y");
    assert_eq!(a.status, note("copied 1 char"));
}

/// A hidden status line's row comes in reverse video for a message,
/// alone on it.
#[test]
fn message_alone_on_a_hidden_status_row() {
    let opts = Options {
        settings: Settings {
            status_line: false,
            ..Settings::default()
        },
        ..options()
    };
    let mut a = app(30, 2, "foo\nfoo", opts);
    press(&mut a, "/ f o o Enter n n");
    assert_eq!(row(&a, 1), "search wrapped          h help");
    assert_eq!(style(&a, 0, 1), NOTE);
    assert_eq!(style(&a, 14, 1), Style::default().reverse());
    press(&mut a, "j");
    assert_eq!(row(&a, 1), "foo");
}

/// A read error brings a hidden status line back, and keeps it through
/// a key.
#[test]
fn read_error_shows_hidden_status() {
    let opts = Options {
        settings: Settings {
            status_line: false,
            ..Settings::default()
        },
        ..options()
    };
    let (mut a, mut ix) = reading(30, 2, opts);
    feed(&mut a, &mut ix, "one\ntwo");
    done(&mut a, &mut ix, None);
    assert_eq!(row(&a, 1), "two", "the text has the bottom row");
    a.handle(Event::Progress(GEN, finished(Some("disk on fire"))));
    press(&mut a, "j");
    assert_eq!(row(&a, 1), "read error: disk on fire");
    assert_eq!(row(&a, 0), "two", "the cursor's row");
}

#[test]
fn truncated_file_draws() {
    let text: String = (0..2000).map(|i| format!("line {i}\n")).collect();
    let path = temp(text.as_bytes());
    let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
    f.part();
    f.write(text.as_bytes());
    f.finish(None);
    let mut a = App::new(TestTerminal::new(30, 4), f.buf, GEN, options());
    press(&mut a, "Right Right");
    // Evict the decoded block, not the layouts.
    for k in 1..=CACHED_BLOCKS {
        a.views.shown.buf().line(k * BLOCK_LINES);
    }
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(0)
        .unwrap();
    a.draw();
    assert_eq!(row(&a, 0), "");
    assert_eq!(row(&a, 3), "read error: input truncated");
    // From past the line's new end.
    press(&mut a, "Left");
    assert_eq!(a.cursor(), Pos::default());
}

/// A sink that records whether it was finished.
struct Sunk(Rc<Cell<bool>>);

impl io::Write for Sunk {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Sink for Sunk {
    fn done(self: Box<Self>) -> io::Result<()> {
        self.0.set(true);
        Ok(())
    }
}

/// With no home directory :write refuses a name under ~, and no file
/// is opened.
#[test]
fn write_under_home_needs_one() {
    let opened = Rc::new(Cell::new(false));
    let o = Rc::clone(&opened);
    let opts = Options {
        write: Box::new(move |_, _| {
            o.set(true);
            Err(std::io::Error::other("opened"))
        }),
        ..options()
    };
    let mut a = app(40, 4, "text\n", opts);
    let flow = a.run_command("write ~/out.txt");
    a.say(flow);
    a.draw();
    // Refused before any file is opened, as secure mode's refusal is,
    // so not a failed write.
    assert!(
        row(&a, 3).starts_with("~ needs a home directory "),
        "{:?}",
        row(&a, 3)
    );
    assert!(!opened.get());
}

/// A line that cannot be read is empty on screen; :write fails on it
/// instead, and the sink is never finished, so no file is left short.
#[test]
fn write_fails_on_read_error() {
    let text: String = (0..2000).map(|i| format!("line {i}\n")).collect();
    let path = temp(text.as_bytes());
    let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
    f.part();
    f.write(text.as_bytes());
    f.finish(None);
    let done = Rc::new(Cell::new(false));
    let d = Rc::clone(&done);
    let opts = Options {
        write: Box::new(move |_, _| Ok(Box::new(Sunk(Rc::clone(&d))) as Box<dyn Sink>)),
        ..options()
    };
    let mut a = App::new(TestTerminal::new(30, 4), f.buf, GEN, opts);
    a.draw();
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(0)
        .unwrap();
    let flow = a.run_command("write out.txt");
    a.say(flow);
    a.draw();
    assert_eq!(row(&a, 3), "write failed: input truncated");
    assert!(!done.get(), "the sink was finished");
}

/// A file written to since it was opened: its bytes may be other
/// lines than those read, and no read of them fails. A raw write
/// fails, whole, of a selection and of the list, with a newline gone
/// and with two lines swapped, and before the file it writes to is
/// opened: a FIFO's reader gets nothing.
#[test]
fn raw_write_fails_on_a_changed_file() {
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(2);
    for rewritten in ["skip match\nother\n", "skip\nother\nmatch\n"] {
        for keys in ["", "Shift+Down", "Down Shift+Down", "& m a t c h Enter"] {
            let text = "skip\nmatch\nother\n";
            let path = temp(text.as_bytes());
            let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
            f.part();
            f.write(text.as_bytes());
            f.finish(None);
            let opened = Rc::new(Cell::new(false));
            let o = Rc::clone(&opened);
            let opts = Options {
                write: Box::new(move |_, _| {
                    o.set(true);
                    Ok(Box::new(Sunk(Rc::default())) as Box<dyn Sink>)
                }),
                ..options()
            };
            let mut a = App::new(TestTerminal::new(30, 4), f.buf, GEN, opts);
            a.draw();
            press(&mut a, keys);
            std::fs::write(&path, rewritten).unwrap();
            // A clock too coarse to tell the two writes apart.
            let file = File::options().write(true).open(&path).unwrap();
            file.set_modified(later).unwrap();
            let flow = a.run_command("write --raw out.txt");
            a.say(flow);
            a.draw();
            let case = format!("{keys:?} after {rewritten:?}");
            assert_eq!(row(&a, 3), "write failed: input changed", "{case}");
            assert!(!opened.get(), "{case}: the file was opened");
        }
    }
}

/// A sink whose first write changes the file being read.
struct Rewriting(crate::text::buffer::tests::Temp, Rc<Cell<bool>>);

impl io::Write for Rewriting {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let file = File::options().append(true).open(&self.0)?;
        file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(2))?;
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Sink for Rewriting {
    fn done(self: Box<Self>) -> io::Result<()> {
        self.1.set(true);
        Ok(())
    }
}

/// A file written to while a raw write reads it: the write fails
/// before its file is finished, whole, of a selection and of the list.
#[test]
fn raw_write_fails_on_a_change_under_way() {
    for keys in ["", "Shift+Down", "& t w o Enter"] {
        let text = "one\ntwo\n";
        let path = temp(text.as_bytes());
        let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
        f.part();
        f.write(text.as_bytes());
        f.finish(None);
        let done = Rc::new(Cell::new(false));
        let mut sink = Some(Rewriting(path, Rc::clone(&done)));
        let opts = Options {
            write: Box::new(move |_, _| Ok(Box::new(sink.take().unwrap()) as Box<dyn Sink>)),
            ..options()
        };
        let mut a = App::new(TestTerminal::new(30, 4), f.buf, GEN, opts);
        a.draw();
        press(&mut a, keys);
        let flow = a.run_command("write --raw out.txt");
        a.say(flow);
        a.draw();
        assert_eq!(row(&a, 3), "write failed: input changed", "{keys:?}");
        assert!(!done.get(), "{keys:?}: the sink was finished");
    }
}

/// A file as it was opened is written raw, by a name another file has
/// since taken: the one opened is the one read.
#[test]
fn raw_write_of_a_replaced_file() {
    let text = "one\ntwo\n";
    let path = temp(text.as_bytes());
    let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
    f.part();
    f.write(text.as_bytes());
    f.finish(None);
    let done = Rc::new(Cell::new(false));
    let d = Rc::clone(&done);
    let opts = Options {
        write: Box::new(move |_, _| Ok(Box::new(Sunk(Rc::clone(&d))) as Box<dyn Sink>)),
        ..options()
    };
    let mut a = App::new(TestTerminal::new(30, 4), f.buf, GEN, opts);
    a.draw();
    let other = temp(b"three\n");
    std::fs::rename(&other, &path).unwrap();
    let flow = a.run_command("write --raw out.txt");
    a.say(flow);
    a.draw();
    assert_eq!(row(&a, 3), "wrote 2 lines to out.txt");
    assert!(done.get());
}
