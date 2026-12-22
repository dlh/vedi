use super::*;

/// A copier that holds each result for the test to give.
struct Slow(Rc<RefCell<Vec<Done>>>);

impl Copier for Slow {
    fn copy(&mut self, _: &str, done: Done) -> Option<Killer> {
        self.0.borrow_mut().push(done);
        None
    }
}

// A copier that takes time reports on `Event::Copied`, which its done
// tells the loop of; keys meanwhile are handled.
#[test]
fn copy_reports_when_the_copier_is_done() {
    let done = Rc::new(RefCell::new(Vec::new()));
    let told = Arc::new(AtomicUsize::new(0));
    let mut opts = options();
    opts.runtime.copier = Box::new(Slow(Rc::clone(&done)));
    let t = Arc::clone(&told);
    opts.runtime.copied = Arc::new(move || {
        t.fetch_add(1, Ordering::SeqCst);
    });
    let mut a = app(20, 3, "ab\ncd\n", opts);
    press(&mut a, "Shift+Right y");
    assert_eq!(a.status, note("copying"));
    assert!(a.copying());
    press(&mut a, "Down");
    assert_eq!(a.status, None, "a key clears the status");
    a.handle(Event::Copied);
    assert!(a.copying(), "no result yet");
    done.borrow_mut().remove(0)(Ok(()));
    assert_eq!(told.load(Ordering::SeqCst), 1);
    a.handle(Event::Copied);
    assert_eq!(a.status, note("copied 1 char"));
    assert!(!a.copying());
}

// A copy started before the last is done supersedes it: the first's
// result, whenever it comes, is not the one reported.
#[test]
fn copy_supersedes_one_under_way() {
    let done = Rc::new(RefCell::new(Vec::new()));
    let mut opts = options();
    opts.runtime.copier = Box::new(Slow(Rc::clone(&done)));
    let mut a = app(20, 3, "ab\ncd\n", opts);
    press(&mut a, "Shift+Right y Shift+Down y");
    assert_eq!(done.borrow().len(), 2);
    done.borrow_mut().remove(0)(Ok(()));
    a.handle(Event::Copied);
    assert!(a.copying(), "the first copy's result is dropped");
    assert_eq!(a.status, note("copying"));
    done.borrow_mut().remove(0)(Err("late".into()));
    a.handle(Event::Copied);
    assert_eq!(a.status, error("copy failed: late"));
}

/// Options whose Enter copies and quits, the copier holding each
/// result for the test to give.
fn copy_and_quit(done: &Rc<RefCell<Vec<Done>>>) -> Options {
    let mut opts = options();
    opts.runtime.copier = Box::new(Slow(Rc::clone(done)));
    opts.maps = config::parse("t", "map Enter copy_and_quit").unwrap().maps;
    opts
}

/// An app over "ab\ncd\n" with `copy_and_quit`'s options.
fn copy_and_quit_app(done: &Rc<RefCell<Vec<Done>>>) -> App<TestTerminal> {
    app(20, 3, "ab\ncd\n", copy_and_quit(done))
}

// Enter quits once the copy is in, and keys work while it is under
// way: a clipboard command that hangs must not hold them.
#[test]
fn copy_and_quit_quits_when_the_copy_is_in() {
    let done = Rc::new(RefCell::new(Vec::new()));
    let mut a = copy_and_quit_app(&done);
    assert_eq!(press(&mut a, "Shift+Right Enter"), Flow::Continue);
    assert_eq!(a.status, note("copying"));
    assert_eq!(press(&mut a, "Down"), Flow::Continue);
    assert_eq!(a.cursor(), Pos { line: 1, col: 1 });
    done.borrow_mut().remove(0)(Ok(()));
    assert_eq!(a.handle(Event::Copied), Flow::Quit);
}

// The loop takes a copy's result and a key in the order they came: a
// copy that is in quits before the y after it, and a y before it makes
// the copy that takes its place.
#[test]
fn the_loop_takes_a_copy_and_a_key_as_they_came() {
    for copy_first in [true, false] {
        let done = Rc::new(RefCell::new(Vec::new()));
        let (tx, rx) = channel();
        let mut opts = copy_and_quit(&done);
        let copied = tx.clone();
        opts.runtime.copied = Arc::new(move || {
            let _ = copied.send(Event::Copied);
        });
        let mut a = app(20, 3, "ab\ncd\n", opts);
        press(&mut a, "Shift+Right Enter");
        let first = done.borrow_mut().remove(0);
        let y = Event::Key("y".parse().unwrap());
        if copy_first {
            first(Ok(()));
            tx.send(y).unwrap();
        } else {
            tx.send(y).unwrap();
            first(Ok(()));
        }
        let ev = run::next(&mut a, &rx).unwrap();
        assert_eq!(matches!(ev, Event::Copied), copy_first);
        let flow = a.handle(ev);
        if copy_first {
            assert_eq!(flow, Flow::Quit);
            continue;
        }
        assert_eq!(flow, Flow::Continue);
        assert_eq!(done.borrow().len(), 1, "y made its copy");
        let ev = run::next(&mut a, &rx).unwrap();
        assert_eq!(a.handle(ev), Flow::Continue, "the first copy's result");
        assert!(a.copying());
    }
}

// q quits with the copy still under way.
#[test]
fn copy_and_quit_leaves_the_quit_key() {
    let done = Rc::new(RefCell::new(Vec::new()));
    let mut a = copy_and_quit_app(&done);
    press(&mut a, "Shift+Right Enter");
    assert_eq!(press(&mut a, "q"), Flow::Quit);
}

// A copy that fails says so and stays.
#[test]
fn copy_and_quit_stays_on_failure() {
    let done = Rc::new(RefCell::new(Vec::new()));
    let mut a = copy_and_quit_app(&done);
    press(&mut a, "Shift+Right Enter");
    done.borrow_mut().remove(0)(Err("late".into()));
    assert_eq!(a.handle(Event::Copied), Flow::Continue);
    assert_eq!(a.status, error("copy failed: late"));
}

// keep_view_on_quit prints a line in the color it carries in from one
// scrolled off; under raw, the escapes as text.
#[test]
fn kept_view_colors() {
    let kept = |view_style| {
        let mut opts = options();
        opts.settings.keep_view_on_quit = true;
        opts.settings.view_style = view_style;
        opts
    };
    let mut a = app(
        20,
        2,
        "\x1b[31mred\nstill red\x1b[0m\nplain\n",
        kept(ViewStyle::Color),
    );
    press(&mut a, "Down");
    assert_eq!(row(&a, 0), "still red");
    assert_eq!(
        a.kept_view().as_deref(),
        Some(&b"\x1b[0;31mstill red\x1b[0m\n"[..])
    );
    let mut a = app(20, 2, "\x1b[31mred\n", kept(ViewStyle::Raw));
    assert_eq!(a.kept_view().as_deref(), Some(&b"^[[31mred\n"[..]));
}

// color_on_quit auto prints Q's text in color to a terminal, and as copy
// sends it, no link either, to a pipe; always and never override it.
#[test]
fn color_on_quit() {
    let printed = |color_on_quit, stdout_tty| {
        let mut opts = options();
        opts.settings.color_on_quit = color_on_quit;
        opts.stdout_tty = stdout_tty;
        let mut a = app(20, 2, "\x1b[31mred\x1b]8;;http://x\x07 link\n", opts);
        press(&mut a, "Q");
        a.kept_view().expect("printed")
    };
    let color = b"\x1b[0;31mred\x1b]8;;http://x\x1b\\ link\x1b]8;;\x1b\\\x1b[0m\n";
    let plain = b"red link\n";
    assert_eq!(printed(ColorOnQuit::Auto, true), color);
    assert_eq!(printed(ColorOnQuit::Auto, false), plain);
    assert_eq!(printed(ColorOnQuit::Always, false), color);
    assert_eq!(printed(ColorOnQuit::Never, true), plain);
}
