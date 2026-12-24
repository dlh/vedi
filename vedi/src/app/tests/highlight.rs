use super::*;
use crate::app::input::COLOR_WAIT;

/// What a colors' reader sends of `s`, ending with `err`.
fn colors_sent(s: &str, err: Option<&str>) -> Vec<Progress> {
    let mut ix = Indexer::new();
    let mut sent = vec![Progress::Part { offset: 0 }];
    for (text, indexed) in [(s, ix.feed(s.as_bytes())), ("", ix.finish())] {
        let chunk = Some(Arc::from(text.as_bytes()));
        sent.push(Progress::Data { chunk, indexed });
    }
    sent.push(finished(err));
    sent
}

/// Has the colors' reader of generation `g` send `s`, then end with
/// `err`.
fn colors(a: &mut App<TestTerminal>, g: Gen, s: &str, err: Option<&str>) {
    for p in colors_sent(s, err) {
        a.handle(Event::Colors(g, 0, p));
    }
    a.draw();
}

/// An app over "ab\ncd\n" taking colors, its first frame drawn once it
/// has waited for them.
fn colored_app(mut opts: Options) -> App<TestTerminal> {
    let (waited, now) = clocked();
    opts.clock = waited.clock;
    let mut a = unread(opts);
    now.set(now.get() + COLOR_WAIT);
    a.draw();
    a
}

fn unread(opts: Options) -> App<TestTerminal> {
    let mut f = Fill::memory(false);
    f.part();
    f.write(b"ab\ncd\n");
    f.finish(None);
    f.buf.take_colors(0);
    App::new(TestTerminal::new(20, 4), f.buf, GEN, opts)
}

const RED: &str = "\x1b[31mab\x1b[m\n\x1b[31mcd\x1b[m\n";

// The colors come after the text is drawn, and color it, a list of its
// lines included.
#[test]
fn colors_drawn_as_they_come() {
    let mut a = colored_app(options());
    assert_eq!(style(&a, 0, 1).fg, Color::Default);
    colors(&mut a, GEN, RED, None);
    assert_eq!(
        (row(&a, 1), style(&a, 0, 1).fg),
        ("cd".into(), Color::Palette(1))
    );
    press(&mut a, "& c Enter");
    assert_eq!(
        (row(&a, 0), style(&a, 1, 0).fg),
        ("cd".into(), Color::Palette(1))
    );
}

#[test]
fn colors_of_a_dropped_reader() {
    let mut a = colored_app(options());
    colors(&mut a, GEN + 1, RED, None);
    assert_eq!(style(&a, 0, 1).fg, Color::Default);
}

#[test]
fn colors_that_fail_are_said() {
    let mut a = colored_app(options());
    colors(&mut a, GEN, "", Some("boom"));
    assert_eq!(a.status, error("open_cmd --highlight: boom"));
}

/// Has the text's reader of generation `g` send `text`, then end.
fn text(a: &mut App<TestTerminal>, g: Gen, text: &[u8]) {
    let mut ix = Indexer::new();
    a.handle(Event::Progress(g, Progress::Part { offset: 0 }));
    let indexed = ix.feed(text);
    let chunk = Some(Arc::from(text));
    a.handle(Event::Progress(g, Progress::Data { chunk, indexed }));
    let (chunk, indexed) = (None, ix.finish());
    a.handle(Event::Progress(g, Progress::Data { chunk, indexed }));
    a.handle(Event::Progress(g, finished(None)));
    a.draw();
}

/// Options for a.md, colored by mdcat.
fn mdcat() -> Options {
    let mut opts = options();
    opts.names = vec!["a.md".into()];
    opts.stdin = vec![false];
    opts.runtime.open_cmd = Some(Box::new(|_: &str| {
        vec![OpenStep {
            argv: vec!["mdcat".into(), "--ansi".into()],
            highlight: true,
        }]
    }));
    opts
}

const MDCAT_DIFFERS: &str =
    "open_cmd: most lines from mdcat differ from the file; try without --highlight";

// A command that prints other text than the file's colors nothing: the
// status line says which, whether the command ends before the file is
// read or after.
#[test]
fn colors_of_other_text_are_said() {
    let mut a = colored_app(mdcat());
    colors(&mut a, GEN, "\x1b[1mAB\x1b[m\n\ncd\n", None);
    assert_eq!(a.status, error(MDCAT_DIFFERS));
    assert_eq!(style(&a, 0, 0), Style::default());

    let mut buf = Buffer::new(Storage::Pieces(Vec::new()), false);
    buf.take_colors(0);
    let mut a = App::new(TestTerminal::new(20, 4), buf, GEN, mdcat());
    colors(&mut a, GEN, "AB\nCD\n", None);
    assert_eq!(a.status, None);
    text(&mut a, GEN, b"ab\ncd\n");
    assert_eq!(a.status, error(MDCAT_DIFFERS));
}

// What a command ended with while a reload was read is said once the
// reload's text lands.
#[test]
fn colors_that_end_before_a_reload_lands_are_said() {
    for (colors_of_reload, err, said) in [
        ("", Some("boom"), "open_cmd --highlight: boom"),
        ("EF\nCD\n", None, MDCAT_DIFFERS),
    ] {
        let open = Box::new(|_, _: &[Option<Vec<String>>], _: &[_]| {
            let mut buf = Buffer::new(Storage::Pieces(Vec::new()), false);
            buf.take_colors(0);
            Ok(buf)
        });
        let mut opts = mdcat();
        opts.runtime.open = Some(open);
        let mut a = unread(opts);
        colors(&mut a, GEN, RED, None);
        a.handle(Event::Changed);
        colors(&mut a, GEN + 1, colors_of_reload, err);
        assert_eq!(a.status, None, "{said}");
        text(&mut a, GEN + 1, b"ef\ncd\n");
        assert_eq!(row(&a, 0), "ef");
        assert_eq!(a.status, error(said));
    }
}

// A buffer both of whose readers ended before the app began, as -F
// hands over text too long to print, has what its colors' command ended
// with said.
#[test]
fn colors_that_ended_before_the_app_are_said() {
    for (theirs, err, said) in [
        ("", Some("boom"), "open_cmd --highlight: boom"),
        ("AB\nCD\n", None, MDCAT_DIFFERS),
    ] {
        let mut f = Fill::memory(false);
        f.part();
        f.write(b"ab\ncd\n");
        f.finish(None);
        f.buf.take_colors(0);
        for p in colors_sent(theirs, err) {
            f.buf.apply_colors(0, p);
        }
        let a = App::new(TestTerminal::new(20, 4), f.buf, GEN, mdcat());
        assert_eq!(a.status, error(said));
    }
}

// A list prints its lines as it draws them: Q and :write --color give
// them the colors a command gave the text's, and wait for no more.
#[test]
fn a_list_prints_the_colors_it_shows() {
    let out = Rc::new(RefCell::new(Vec::new()));
    let o = out.clone();
    let mut opts = options();
    opts.write = Box::new(move |_, _| Ok(Box::new(Written(o.clone()))));
    let mut a = colored_app(opts);
    let mut sent = colors_sent(RED, None);
    // The command has yet to end.
    sent.pop();
    for p in sent {
        a.handle(Event::Colors(GEN, 0, p));
    }
    press(&mut a, "& c Enter");
    let flow = a.run_command("write --color out");
    a.say(flow);
    let red = b"\x1b[0;31mcd\x1b[0m\n";
    assert_eq!(&*out.borrow(), red);
    press(&mut a, "Q");
    assert_eq!(a.kept_view().as_deref(), Some(&red[..]));
}

// Nothing is drawn plain while its colors are on the way: the first
// frame has them.
#[test]
fn colors_wait_for_the_first_frame() {
    let (opts, now) = clocked();
    let mut a = unread(opts);
    a.draw();
    assert_eq!(row(&a, 0), "");
    assert_eq!(a.deadline(), Some(now.get() + COLOR_WAIT));
    colors(&mut a, GEN, RED, None);
    assert_eq!(
        (row(&a, 0), style(&a, 0, 1).fg),
        ("ab".into(), Color::Palette(1))
    );
}

/// An app showing colored "ab\ncd\n", reloading the same text, read but
/// for its colors.
fn reloading() -> (App<TestTerminal>, Rc<Cell<Instant>>) {
    let open = Box::new(|_, _: &[Option<Vec<String>>], _: &[_]| {
        let mut buf = Buffer::new(Storage::Pieces(Vec::new()), false);
        buf.take_colors(0);
        Ok(buf)
    });
    let (mut opts, now) = clocked();
    opts.runtime.open = Some(open);
    let mut a = unread(opts);
    colors(&mut a, GEN, RED, None);
    a.handle(Event::Changed);
    let mut ix = Indexer::new();
    let text = b"ef\ncd\n";
    let indexed = ix.feed(text);
    let chunk = Some(Arc::from(&text[..]));
    a.handle(Event::Progress(GEN + 1, Progress::Data { chunk, indexed }));
    let indexed = ix.finish();
    let chunk = None;
    a.handle(Event::Progress(GEN + 1, Progress::Data { chunk, indexed }));
    a.handle(Event::Progress(GEN + 1, finished(None)));
    a.draw();
    (a, now)
}

// A reload keeps the colored text on screen until its colors are in.
#[test]
fn colors_of_a_reload() {
    let (mut a, _) = reloading();
    assert_eq!(row(&a, 0), "ab");
    colors(&mut a, GEN + 1, &RED.replace("ab", "ef"), None);
    assert_eq!(
        (row(&a, 0), style(&a, 0, 0).fg),
        ("ef".into(), Color::Palette(1))
    );
}

// Past the wait, lines that read as before keep their colors until the
// new ones come.
#[test]
fn colors_not_waited_for_long() {
    let (mut a, now) = reloading();
    assert_eq!(a.deadline(), Some(now.get() + COLOR_WAIT));
    now.set(now.get() + COLOR_WAIT);
    a.handle(Event::Tick);
    a.draw();
    assert_eq!(
        (row(&a, 0), style(&a, 0, 0).fg),
        ("ef".into(), Color::Default)
    );
    assert_eq!(style(&a, 0, 1).fg, Color::Palette(1), "cd, as before");
    colors(&mut a, GEN + 1, "ef\ncd\n", None);
    assert_eq!(style(&a, 0, 1).fg, Color::Default, "the new colors, none");
}

// O steps a colored file to plain and back.
#[test]
fn colors_are_a_step_of_the_cycle() {
    let asked: Rc<RefCell<Vec<bool>>> = Rc::default();
    let log = Rc::clone(&asked);
    let open = Box::new(move |_, _: &[_], highlights: &[Option<Vec<String>>]| {
        log.borrow_mut().push(highlights[0].is_some());
        Ok(Buffer::new(Storage::Pieces(Vec::new()), false))
    });
    let mut opts = with_opener(open);
    opts.names = vec!["a.rs".into()];
    opts.stdin = vec![false];
    opts.runtime.open_cmd = Some(Box::new(|_: &str| {
        vec![OpenStep {
            argv: vec!["bat".into()],
            highlight: true,
        }]
    }));
    let mut a = colored_app(opts);
    assert_eq!(a.open_cmd_status(), "open_cmd --highlight bat");
    for g in [GEN + 1, GEN + 2] {
        press(&mut a, "O");
        a.handle(Event::Progress(g, finished(None)));
    }
    assert_eq!(*asked.borrow(), [false, true]);
}

// A reload kills the old commands once its text is read, while the old
// text still waits to be swapped out: their end is not an error.
#[test]
fn colors_killed_by_a_reload() {
    let (mut a, _) = reloading();
    a.handle(Event::Colors(GEN, 0, finished(Some("signal: 9"))));
    a.handle(Event::Progress(GEN, finished(Some("signal: 9"))));
    a.draw();
    assert_eq!(a.status, None);
    assert!(a.views.text().buf().read_error().is_none());
}
