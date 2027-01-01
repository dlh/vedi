use std::sync::mpsc::Sender;

use super::*;
use crate::view::screen::{self, Terminal};

/// `reading`, with a screen of lines drawn: the hold runs from that
/// draw.
fn reading_drawn(w: usize, h: usize, opts: Options) -> (App<TestTerminal>, Indexer) {
    let (mut a, mut ix) = reading(w, h, opts);
    feed(&mut a, &mut ix, &"w\n".repeat(h));
    a.draw();
    (a, ix)
}

#[test]
fn draw_styles() {
    let a = app(20, 5, "\x1b[31mred", options());
    assert_eq!(style(&a, 0, 0).fg, Color::Palette(1));
}

/// view_style plain draws the text in the default style, a control
/// still in reverse video and a link still a link; color brings the
/// styles back.
#[test]
fn view_style_plain() {
    let opts = Options {
        settings: Settings {
            view_style: ViewStyle::Plain,
            ..Settings::default()
        },
        ..options()
    };
    let mut a = app(20, 5, "\x1b[1;31mred\r\x1b]8;;http://x\x07link", opts);
    assert_eq!(style(&a, 0, 0), Style::default());
    assert_eq!(style(&a, 3, 0), Style::default().reverse(), "control");
    let link = a.terminal().cell(5, 0).link.clone();
    assert_eq!(link.map(|l| l.url.to_string()).as_deref(), Some("http://x"));
    // color brings the styles back.
    a.run_command("view_style color");
    a.draw();
    assert_eq!(style(&a, 0, 0).fg, Color::Palette(1));
}

/// The wrap_width bar is dim, on text rows and the ~ ones below.
#[test]
fn wrap_width_guide_style() {
    let mut opts = options();
    opts.settings.wrap_width = 10;
    let a = app(20, 5, "abc", opts);
    assert_eq!(row(&a, 0), "abc       │");
    for y in [0, 3] {
        assert_eq!(style(&a, 10, y), GUIDE, "row {y}");
    }
}

#[test]
fn draw_links() {
    let a = app(20, 5, "\x1b]8;;http://x\x1b\\a\x1b]8;;\x1b\\b", options());
    let c = a.terminal().cell(0, 0);
    assert_eq!(c.link.as_ref().map(|l| &*l.url), Some("http://x"));
    assert_eq!(c.style, Style::default());
    let c = a.terminal().cell(1, 0);
    assert!(c.link.is_none());
    assert_eq!(c.style, Style::default());
}

// SIGTSTP stops vedi alone, and Ctrl+z or :suspend its job, each once
// the terminal is handed back; once vedi is continued, every cell is
// drawn again, as what ran meanwhile may have drawn over them.
#[test]
fn suspend_redraws_all() {
    let stops = Rc::new(Cell::new((0, 0)));
    let mut opts = options();
    let n = Rc::clone(&stops);
    opts.runtime.stop = Box::new(move || n.set((n.get().0 + 1, n.get().1)));
    let n = Rc::clone(&stops);
    opts.runtime.suspend = Some(Box::new(move || n.set((n.get().0, n.get().1 + 1))));
    let mut a = app(10, 3, "ab\n", opts);
    a.terminal_mut().take_draws();
    a.handle(Event::Suspend);
    a.draw();
    assert_eq!((stops.get(), a.terminal().suspends()), ((1, 0), 1));
    assert_eq!(a.terminal_mut().take_draws().len(), 10 * 3);
    assert_eq!(press(&mut a, "Ctrl+z"), Flow::Continue);
    assert_eq!((stops.get(), a.terminal().suspends()), ((1, 1), 2));
    assert_eq!(a.terminal_mut().take_draws().len(), 10 * 3);
    assert_eq!(row(&a, 0), "ab");
    press(&mut a, ": s u s p e n d Enter");
    assert_eq!((stops.get(), a.terminal().suspends()), ((1, 2), 3));
}

// Without job control Ctrl+z keeps the terminal, and says why.
#[test]
fn ctrl_z_without_job_control() {
    let mut a = app(40, 3, "ab\n", options());
    assert_eq!(press(&mut a, "Ctrl+z"), Flow::Continue);
    assert!(
        row(&a, 2).contains("no shell to suspend to"),
        "{:?}",
        row(&a, 2)
    );
    assert_eq!(a.terminal().suspends(), 0);
}

// v hands the terminal to the editor and draws every cell once it is
// back; the editor's failure shows in the status line.
#[test]
fn edit_hands_over_the_terminal() {
    let mut opts = options();
    opts.runtime.edit = Some(Box::new(|part, at| {
        assert_eq!((part, at), (0, EditAt::Line(2)));
        Err("vi: exit status: 1".into())
    }));
    let mut a = app(30, 3, "ab\ncd\n", opts);
    press(&mut a, "Down");
    a.terminal_mut().take_draws();
    press(&mut a, "v");
    assert!(
        row(&a, 2).contains("vi: exit status: 1"),
        "{:?}",
        row(&a, 2)
    );
    assert_eq!(a.terminal().suspends(), 1);
    assert_eq!(a.terminal_mut().take_draws().len(), 30 * 3);
}

/// Drawing a screen again sends the terminal nothing, wide and linked
/// cells included; a cursor move off the first row changes the status
/// row alone.
#[test]
fn redraw_sends_only_changes() {
    let input = "plain\n日本語 👍🏽 é\n\x1b]8;;http://x\x1b\\link\x1b]8;;\x1b\\\n\ttab \x01\n";
    let mut a = app(40, 6, input, options());
    a.terminal_mut().take_draws();
    a.draw();
    assert!(a.terminal_mut().take_draws().is_empty());
    press(&mut a, "Down");
    let draws = a.terminal_mut().take_draws();
    assert!(!draws.is_empty());
    assert!(draws.iter().all(|&(_, y)| y == 5), "{draws:?}");
    assert!(
        draws
            .iter()
            .any(|&(x, y)| a.terminal().cell(x, y).text == "2"),
        "the new line number was not sent"
    );
}

/// With nothing cleared first, cells the last frame drew and this one
/// does not are blanked.
#[test]
fn draw_blanks_what_it_leaves() {
    let (open, gens) = opener(0);
    let mut a = app(
        20,
        4,
        "日本語日本語\nsecond line\nthird\n",
        with_opener(open),
    );
    a.handle(Event::Changed);
    finish_reload(&mut a, &gens, 0, "x\n");
    for (y, want) in ["x", "~", "~"].into_iter().enumerate() {
        assert_eq!(row(&a, y), want, "row {y}");
    }
    for x in 1..20 {
        let c = a.terminal().cell(x, 1);
        assert_eq!((c.style, c.width), (Style::default(), 1), "cell {x}");
    }
}

/// The row naming an input draws the name bold and the dashes, with
/// the space on each side of the name, cyan.
#[test]
fn separator_style() {
    let mut f = Fill::memory(false);
    f.part();
    f.write(b"a\n");
    f.part();
    f.write(b"b\n");
    f.finish(None);
    let opts = Options {
        names: vec!["a.txt".into(), "b.txt".into()],
        stdin: vec![false, false],
        ..options()
    };
    let mut a = App::new(TestTerminal::new(20, 4), f.buf, GEN, opts);
    a.settings.join_files = true;
    a.draw();
    assert_eq!(row(&a, 0), "━━ a.txt ━━━━━━━━━━━");
    for (x, want) in [
        (0, SEP_RULE),
        (2, SEP_RULE),
        (3, SEP_NAME),
        (7, SEP_NAME),
        (8, SEP_RULE),
        (19, SEP_RULE),
    ] {
        assert_eq!(style(&a, x, 0), want, "cell {x}");
    }
}

/// `run` returns once the events' sender is gone, as the terminal's is
/// when it closes.
#[test]
fn run_ends_with_screen() {
    let (done_tx, done_rx) = channel();
    thread::spawn(move || {
        let mut a = app(10, 4, "x", options());
        let (tx, rx) = channel::<Event>();
        drop(tx);
        run::run(&mut a, rx);
        let _ = done_tx.send(());
    });
    done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("run did not return");
}

/// A terminal that sends q once its bottom row counts the matches.
struct QuitsOnceCounted {
    term: TestTerminal,
    tx: Sender<Event>,
}

impl Terminal for QuitsOnceCounted {
    fn size(&self) -> (usize, usize) {
        self.term.size()
    }

    fn draw(&mut self, cells: &mut dyn Iterator<Item = (usize, usize, &screen::Cell)>) {
        self.term.draw(cells);
    }

    fn set_cursor(&mut self, at: Option<(usize, usize)>) {
        self.term.set_cursor(at);
    }

    fn flush(&mut self) -> io::Result<()> {
        let (w, h) = self.term.size();
        let row: String = (0..w)
            .map(|x| self.term.cell(x, h - 1).text.as_str())
            .collect();
        if row.contains("/x  1/2") {
            let _ = self.tx.send(Event::Key("q".parse().unwrap()));
        }
        Ok(())
    }

    fn write_raw(&mut self, bytes: &[u8]) {
        self.term.write_raw(bytes);
    }

    fn suspend(&mut self, away: &dyn Fn()) {
        self.term.suspend(away);
    }
}

/// With no event waiting, `run` goes on with a count: a large text's
/// matches are counted though no key follows the search.
#[test]
fn run_counts_between_events() {
    let (done_tx, done_rx) = channel();
    thread::spawn(move || {
        let (tx, rx) = channel::<Event>();
        let mut f = Fill::memory(false);
        f.part();
        f.write(large().as_bytes());
        f.finish(None);
        let term = QuitsOnceCounted {
            term: TestTerminal::new(60, 4),
            tx: tx.clone(),
        };
        let mut a = App::new(term, f.buf, GEN, options());
        for k in ["/", "x", "Enter"] {
            tx.send(Event::Key(k.parse().unwrap())).unwrap();
        }
        run::run(&mut a, rx);
        let _ = done_tx.send(a.views.shown.count());
    });
    let count = done_rx
        .recv_timeout(Duration::from_secs(30))
        .expect("run did not return");
    assert_eq!(count, Some((1, 2)));
}

/// A count made is drawn at once, by a tick.
#[test]
fn count_made_is_drawn() {
    let (opts, _) = clocked();
    let mut a = app(60, 4, &large(), opts);
    press(&mut a, "/ x Enter");
    assert!(a.views.shown.counting());
    assert!(a.work());
    assert!(!a.views.shown.counting());
}

/// A count made while the reader's data is held is drawn with it, when
/// the hold ends: counting draws no frame of its own.
#[test]
fn count_keeps_the_redraw_hold() {
    let (opts, now) = clocked();
    let (mut a, mut ix) = reading_drawn(60, 4, opts);
    feed(&mut a, &mut ix, &large());
    feed(&mut a, &mut ix, &large());
    press(&mut a, "/ x Enter");
    let t0 = now.get();
    feed(&mut a, &mut ix, "x\n");
    assert!(a.views.shown.counting());
    assert!(!a.work(), "held");
    assert!(!a.views.shown.counting());
    assert_eq!(a.deadline(), Some(t0 + REDRAW_EVERY));
}

/// A count goes on past the end of the redraw hold, which is drawn on
/// time.
#[test]
fn hold_ends_during_a_count() {
    let now = Rc::new(Cell::new(Instant::now()));
    let clock = Rc::clone(&now);
    // A step of the count takes the time a tick gives it.
    let opts = Options {
        clock: Box::new(move || clock.replace(clock.get() + COUNT_FOR)),
        ..options()
    };
    let (mut a, mut ix) = reading_drawn(60, 4, opts);
    feed(&mut a, &mut ix, &large());
    feed(&mut a, &mut ix, &large());
    press(&mut a, "/ x Enter");
    feed(&mut a, &mut ix, "x\n");
    assert!(!a.work(), "held");
    assert!(a.views.shown.counting());
    now.set(now.get() + REDRAW_EVERY);
    assert!(a.work(), "the hold ended");
    assert!(a.views.shown.counting());
}

/// A list's new lines are drawn when the hold ends, not with each
/// step, and its last at once.
#[test]
fn list_keeps_the_redraw_hold() {
    let now = Rc::new(Cell::new(Instant::now()));
    let clock = Rc::clone(&now);
    // A step of the list takes the time a tick gives it.
    let opts = Options {
        clock: Box::new(move || clock.replace(clock.get() + COUNT_FOR)),
        ..options()
    };
    let mut a = app(60, 4, &long(), opts);
    press(&mut a, "&");
    let drawn = now.get();
    assert!(!a.work(), "held");
    assert!(a.listing());
    now.set(drawn + REDRAW_EVERY);
    assert!(a.work(), "the hold ended");
    assert!(a.listing());
    a.draw();
    let mut ticks = 0;
    while a.listing() {
        ticks += usize::from(a.work());
    }
    assert_eq!(ticks, 1, "the last lines");
}

/// Progress queued together is taken up once: a source that writes a
/// line at a time would otherwise decode the last block per line.
#[test]
fn queued_progress_decodes_once() {
    let (done_tx, done_rx) = channel();
    thread::spawn(move || {
        let opts = Options {
            follow: true,
            ..options()
        };
        let (mut a, mut ix) = reading(10, 4, opts);
        let (tx, rx) = channel::<Event>();
        for _ in 0..20 {
            let indexed = ix.feed(b"x\n");
            let p = Progress::Data {
                chunk: Some(Arc::from(&b"x\n"[..])),
                indexed,
            };
            tx.send(Event::Progress(GEN, p)).unwrap();
        }
        drop(tx);
        run::run(&mut a, rx);
        let _ = done_tx.send((a.views.shown.buf().decodes(), a.cursor().line));
    });
    let (decodes, line) = done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("run did not return");
    assert_eq!(line, 19, "the view followed");
    assert_eq!(decodes, 1);
}

/// A drag held at the bottom row arms the auto-scroll tick; releasing
/// the button disarms it, so the loop has nothing to wait for.
#[test]
fn tick_deadline_clears_when_drag_ends() {
    let mut a = app(30, 4, "a\nb\nc\nd\ne", options());
    assert_eq!(a.deadline(), None);
    mouse(&mut a, MouseKind::Press, 0, 0);
    mouse(&mut a, MouseKind::Drag, 0, 3);
    assert!(a.deadline().is_some(), "armed at the edge");
    mouse(&mut a, MouseKind::Release, 0, 3);
    assert_eq!(a.deadline(), None);
    a.handle(Event::Tick);
    a.draw();
    assert_eq!(row(&a, 0), "a", "a tick after release scrolls nothing");
}

/// Progress before a draw shares one deadline; the draw clears it, and
/// the next progress sets it again.
#[test]
fn redraw_hold_coalesces_progress() {
    let (opts, now) = clocked();
    let (mut a, mut ix) = reading_drawn(10, 4, opts);
    let t0 = now.get();
    feed(&mut a, &mut ix, "x\n");
    feed(&mut a, &mut ix, "y\n");
    assert_eq!(a.deadline(), Some(t0 + REDRAW_EVERY));
    a.draw();
    assert_eq!(a.deadline(), None);
    feed(&mut a, &mut ix, "z\n");
    assert_eq!(a.deadline(), Some(t0 + REDRAW_EVERY));
}

/// Progress within the hold of the last draw is not drawn until the
/// hold passes.
#[test]
fn redraw_held_while_reading() {
    let (opts, now) = clocked();
    let (mut a, mut ix) = reading_drawn(10, 4, opts);
    feed(&mut a, &mut ix, "x\n");
    assert!(!a.redraw_due(), "held within the hold");
    now.set(now.get() + 2 * REDRAW_EVERY);
    assert!(a.redraw_due(), "due once the hold passed");
}

/// The first data is drawn at once: the empty first frame took none up,
/// so it starts no hold.
#[test]
fn first_data_is_not_held() {
    let (opts, _) = clocked();
    let (mut a, mut ix) = reading(10, 4, opts);
    feed(&mut a, &mut ix, "x\n");
    assert_eq!(a.deadline(), None);
    assert!(a.redraw_due());
}

/// Lines that come for rows left below the text are drawn as they
/// come, though a draw took data up just before: the input announced
/// before its first byte, or a line. The end row is the next line's.
/// Once no row is left the hold is on.
#[test]
fn first_screen_is_not_held() {
    let (opts, now) = clocked();
    let f = Fill::memory(false);
    let mut a = App::new(TestTerminal::new(10, 4), f.buf, GEN, opts);
    let mut ix = Indexer::new();
    a.draw();
    a.handle(Event::Progress(GEN, Progress::Part { offset: 0 }));
    a.draw();
    for (line, left) in [
        ("x\n", "every row"),
        ("y\n", "a row"),
        ("z\n", "the end row"),
    ] {
        feed(&mut a, &mut ix, line);
        assert_eq!(a.deadline(), None, "{left} was left");
        a.draw();
    }
    assert_eq!(row(&a, 2), "z");
    feed(&mut a, &mut ix, "w\n");
    assert_eq!(a.deadline(), Some(now.get() + REDRAW_EVERY), "none is left");
}

/// Rows left below a page show none of the text: lines read under it
/// are held.
#[test]
fn page_holds_the_text_read_under_it() {
    let (opts, now) = clocked();
    let (mut a, mut ix) = reading(40, 60, opts);
    a.run_command("configs");
    a.draw();
    assert_eq!(row(&a, 58), "~", "the index leaves rows");
    feed(&mut a, &mut ix, "x\n");
    a.draw();
    feed(&mut a, &mut ix, "y\n");
    assert_eq!(a.deadline(), Some(now.get() + REDRAW_EVERY));
}

/// A line still open shows nothing, so its bytes are held though rows
/// are left; its newline brings it at once.
#[test]
fn open_line_is_held() {
    let (opts, now) = clocked();
    let (mut a, mut ix) = reading(10, 4, opts);
    feed(&mut a, &mut ix, "x");
    a.draw();
    feed(&mut a, &mut ix, "y");
    assert_eq!(a.deadline(), Some(now.get() + REDRAW_EVERY));
    feed(&mut a, &mut ix, "\n");
    assert_eq!(a.deadline(), None);
}

/// The end of input is not held back, even over a held progress.
#[test]
fn eof_is_drawn_at_once() {
    let (opts, _) = clocked();
    let (mut a, mut ix) = reading_drawn(10, 4, opts);
    feed(&mut a, &mut ix, "x\n");
    assert!(a.deadline().is_some(), "held");
    a.handle(Event::Progress(
        GEN,
        Progress::Data {
            chunk: None,
            indexed: ix.finish(),
        },
    ));
    a.handle(Event::Progress(GEN, finished(None)));
    assert_eq!(a.deadline(), None);
    assert!(a.redraw_due());
}

/// A key's draw takes held progress up; progress after it is held from
/// that draw, once.
#[test]
fn held_progress_draws_once_after_key() {
    let (opts, now) = clocked();
    let (mut a, mut ix) = reading_drawn(10, 4, opts);
    feed(&mut a, &mut ix, "x\n");
    now.set(now.get() + REDRAW_EVERY / 2);
    press(&mut a, "j");
    assert_eq!(a.deadline(), None, "the key's draw took the data up");
    feed(&mut a, &mut ix, "y\n");
    assert_eq!(a.deadline(), Some(now.get() + REDRAW_EVERY));
}

/// Following the end keeps the end row on screen as lines come: it is
/// no room for them, and the hold is on once the screen is full.
#[test]
fn follow_holds_after_first_screen() {
    let (mut opts, now) = clocked();
    opts.follow = true;
    let (mut a, mut ix) = reading_drawn(10, 4, opts);
    assert!(a.views.shown.following());
    assert_eq!(a.views.shown.rows(), 3);
    feed(&mut a, &mut ix, "x\n");
    assert_eq!(a.deadline(), Some(now.get() + REDRAW_EVERY));
}

/// With view_style raw the docs show their escape sequences, so their
/// links are not where they were laid out: open_link goes nowhere.
#[test]
fn raw_docs_have_no_links() {
    let docs = Options {
        start: StartPage::Docs,
        ..options()
    };
    let mut a = app(80, 6, "", docs);
    press(&mut a, &"Down ".repeat(11));
    press(&mut a, &"Right ".repeat(18));
    a.run_command("view_style raw");
    let at = a.views.shown.cursor();
    assert!(a.links.at(at).is_some());
    a.run_command("open_link");
    assert_eq!(a.views.shown.cursor(), at);
    a.run_command("view_style color");
    a.run_command("open_link");
    assert_ne!(a.views.shown.cursor().line, at.line);
}

/// An opener that fails says why on the status line, and opens nothing.
#[test]
fn open_link_says_why_it_failed() {
    let mut opts = options();
    opts.runtime.open_link = Some(Box::new(|_| Err("xdg-open: No such file".to_string())));
    let mut a = app(40, 3, "\x1b]8;;https://x.y\x1b\\web\x1b]8;;\x1b\\\n", opts);
    assert_eq!(
        a.run_command("open_link"),
        Flow::Fail("xdg-open: No such file".to_string())
    );
    // One that started and then failed says so when it has.
    let late = Event::LinkFailed("rex-open: not on".to_string());
    a.handle(late);
    assert_eq!(a.status, error("rex-open: not on"));
}
