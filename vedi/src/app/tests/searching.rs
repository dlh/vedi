//! Regex searches that run out of their step's time: the keys go on,
//! and the search with them. The workers are held, so a search is out
//! of time however fast the machine.

use super::*;

/// Seconds a kilobyte of plain text: no literal for the bytes to rule
/// a line out by, and too large for a fast search.
const SLOW: &str = "(?:(?:[ -~]{40}[À-ÿ])?){2000}[À-ÿ]";

/// Options with regex search on, each step waiting as vedi's do.
fn timed() -> Options {
    Options {
        settings: Settings {
            search_regex: true,
            scrollbar: false,
            ..Settings::default()
        },
        runtime: Runtime {
            budget: Some(SEARCH_FOR),
            ..runtime()
        },
        ..options()
    }
}

fn searching(a: &App<TestTerminal>) -> bool {
    a.views.shown.searching()
}

/// A paste at the / prompt returns with the search under way, over
/// short lines or one long one, and Esc gives the view back.
#[test]
fn a_slow_paste_gives_way_to_esc() {
    let line = "2026-12-21 10:00:00 INFO request handled in 12 ms path=/api\n";
    let short = line.repeat((64 << 10) / line.len());
    let long = format!("{}\n", "a".repeat(64 << 10));
    for text in [short, long] {
        let mut a = app(80, 6, &text, timed());
        press(&mut a, "G");
        let was = a.cursor();
        let hold = a.step.hold();
        press(&mut a, "/");
        a.handle(Event::Paste(SLOW.into()));
        a.draw();
        assert!(searching(&a));
        assert!(row(&a, 5).contains("searching…"), "{}", row(&a, 5));
        assert_eq!(a.cursor(), was);
        press(&mut a, "Esc");
        assert!(!searching(&a));
        assert_eq!(a.cursor(), was);
        assert!(a.views.shown.matcher().is_empty());
        drop(hold);
    }
}

/// Typing more searches for the line as it is now; Enter goes on with
/// the search under way, which lands once its matches are in.
#[test]
fn a_search_goes_on_between_keys() {
    let mut a = app(40, 6, "one\ntwo\nthree\n", timed());
    let hold = a.step.hold();
    press(&mut a, "/ t");
    assert!(searching(&a));
    press(&mut a, "h Enter");
    assert!(searching(&a));
    assert!(row(&a, 5).contains("searching…"), "{}", row(&a, 5));
    assert_eq!(a.cursor(), Pos { line: 0, col: 0 });
    drop(hold);
    a.settle();
    assert!(!searching(&a));
    assert_eq!(a.cursor(), Pos { line: 2, col: 0 });
    assert_eq!(a.views.shown.matcher().pattern(), "th");
}

/// A key gives the view back from n under way: it is not searched on.
#[test]
fn a_key_stops_n() {
    let mut a = app(40, 6, "ab\nxx\nab\n", timed());
    press(&mut a, "/ a b Enter");
    assert_eq!(a.cursor(), Pos { line: 0, col: 0 });
    let hold = a.step.hold();
    press(&mut a, "n");
    assert!(searching(&a));
    press(&mut a, "j");
    assert!(!searching(&a));
    drop(hold);
    a.settle();
    assert_eq!(a.cursor(), Pos { line: 1, col: 0 });
}

/// A line whose matches are not in by the end of a frame is drawn
/// without them, and with them once they are. A line drawn with them
/// has them in the next frame, the workers held or not.
#[test]
fn a_frame_out_of_time_draws_the_matches_later() {
    let mut a = app(40, 6, &"abc\n".repeat(20), timed());
    press(&mut a, "/ b Enter");
    // A match the cursor is not on.
    let lit = style(&a, 1, 1);
    assert_ne!(lit, style(&a, 0, 1));
    let hold = a.step.hold();
    a.draw();
    assert_eq!(style(&a, 1, 1), lit);
    // Lines not drawn before.
    press(&mut a, "G");
    assert_eq!(style(&a, 1, 0), style(&a, 0, 0));
    drop(hold);
    let until = Instant::now() + Duration::from_secs(5);
    while style(&a, 1, 0) != lit {
        assert!(Instant::now() < until, "still without its matches");
        a.draw();
        thread::yield_now();
    }
}

/// An app whose workers wake a loop on the channel returned, as vedi's
/// do.
fn woken(w: usize, h: usize, text: &str) -> (App<TestTerminal>, Receiver<Event>) {
    let (tx, rx) = channel();
    let mut opts = timed();
    opts.runtime.workers = Pool::new(Arc::new(move || _ = tx.send(Event::Woken)));
    (app(w, h, text, opts), rx)
}

/// A search left with a worker waits for the worker's wake, and lands
/// in the turn after it.
#[test]
fn a_search_left_with_a_worker_lands_once_woken() {
    let (mut a, rx) = woken(40, 6, "one\ntwo\nthree\n");
    let hold = a.step.hold();
    press(&mut a, "/ t h Enter");
    assert!(searching(&a));
    let free = thread::spawn(move || {
        thread::sleep(Duration::from_millis(50));
        drop(hold);
    });
    assert!(matches!(run::next(&mut a, &rx), Some(Event::Woken)));
    a.handle(Event::Woken);
    // The worker freed of the search for t may wake it too.
    while matches!(run::next(&mut a, &rx), Some(Event::Woken)) {
        a.handle(Event::Woken);
    }
    assert!(!searching(&a));
    assert_eq!(a.cursor(), Pos { line: 2, col: 0 });
    free.join().unwrap();
}

/// A frame drawn without a line's matches is drawn again when the
/// worker wakes the loop, with nothing else under way.
#[test]
fn a_frame_without_its_matches_is_drawn_again_once_woken() {
    let (mut a, rx) = woken(40, 6, &"abc\n".repeat(20));
    press(&mut a, "/ b Enter");
    a.settle();
    // A match the cursor is not on.
    let lit = style(&a, 1, 1);
    let hold = a.step.hold();
    press(&mut a, "G");
    assert_eq!(style(&a, 1, 0), style(&a, 0, 0));
    assert!(!a.busy());
    drop(hold);
    let until = Instant::now() + Duration::from_secs(5);
    while style(&a, 1, 0) != lit {
        assert!(Instant::now() < until, "still without its matches");
        assert!(matches!(run::next(&mut a, &rx), Some(Event::Woken)));
        a.handle(Event::Woken);
        a.draw();
    }
}

/// The workers wake the loop once for all it leaves and they end
/// before it takes the wake: a key does not wait behind a wake for
/// each frame's lines. Taken, the wake is given again.
#[test]
fn a_wake_is_one_until_the_loop_takes_it() {
    let (mut a, rx) = woken(40, 6, &"abc\n".repeat(40));
    press(&mut a, "/ b Enter");
    a.settle();
    // A match the cursor is not on.
    let lit = style(&a, 1, 1);
    // Lines not drawn before, left with the workers and then ended.
    let page = |a: &mut App<TestTerminal>, key: &str| {
        let hold = a.step.hold();
        press(a, key);
        assert_ne!(style(a, 1, 1), lit);
        drop(hold);
        let until = Instant::now() + Duration::from_secs(5);
        while style(a, 1, 1) != lit {
            assert!(Instant::now() < until, "still without its matches");
            a.draw();
            thread::yield_now();
        }
    };
    page(&mut a, "G");
    for _ in 0..3 {
        page(&mut a, "Ctrl+u");
    }
    let wait = Duration::from_secs(5);
    assert!(matches!(rx.recv_timeout(wait), Ok(Event::Woken)));
    assert!(rx.recv_timeout(Duration::from_millis(20)).is_err());
    a.handle(Event::Woken);
    page(&mut a, "Ctrl+u");
    assert!(matches!(rx.recv_timeout(wait), Ok(Event::Woken)));
}

/// A screen of more lines than searches are left waiting for has every
/// line's matches after a few frames, and the loop then rests. The
/// lines are long enough that a search outlasts the wait for it and
/// ends while the frame is still drawn: a frame that gave up a search
/// for each it left would search every line again, for ever.
#[test]
fn a_screen_of_lines_out_of_time_is_all_highlighted() {
    // The rows the long lines are drawn on: the screen's, but for the
    // text's end and the status line.
    const ROWS: usize = 39;
    let (tx, rx) = channel();
    let mut opts = timed();
    opts.settings.mode = crate::view::layout::Mode::NoWrap;
    opts.runtime.workers = Pool::new(Arc::new(move || _ = tx.send(Event::Woken)));
    let long = format!("{}\n", "a".repeat(8 << 10));
    let text = format!("{}{}", "a\n".repeat(2 * ROWS), long.repeat(2 * ROWS));
    let mut a = app(80, ROWS + 2, &text, opts);
    press(&mut a, "/ . Enter");
    a.settle();
    a.draw();
    for ev in rx.try_iter() {
        a.handle(ev);
    }
    // A match the cursor is not on.
    let lit = style(&a, 0, 1);
    let lit = |a: &App<TestTerminal>| (0..ROWS).filter(|y| style(a, 1, *y) == lit).count();
    // To the long lines, none drawn before.
    a.turn(Event::Key("G".parse().unwrap()), || None);
    let mut frames = 0;
    while lit(&a) < ROWS {
        frames += 1;
        assert!(frames <= 3 * ROWS, "still woken: {} lines lit", lit(&a));
        let wait = Duration::from_secs(10);
        let ev = rx.recv_timeout(wait).expect("a wake for the lines left");
        a.turn(ev, || None);
    }
    let rests = rx.recv_timeout(Duration::from_millis(100)).is_err();
    assert!(rests, "woken with every line highlighted");
}

/// A search left with a worker is not gone round for: the loop waits
/// for an event, and takes a key as it comes.
#[test]
fn the_loop_waits_for_an_event_while_a_worker_is_waited_on() {
    let rounds = Rc::new(Cell::new(0));
    let mut opts = timed();
    let n = Rc::clone(&rounds);
    opts.clock = Box::new(move || {
        n.set(n.get() + 1);
        Instant::now()
    });
    let mut a = app(40, 6, "one\ntwo\nthree\n", opts);
    let hold = a.step.hold();
    press(&mut a, "/ t h Enter");
    assert!(searching(&a));
    let (tx, rx) = channel();
    let key = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        let _ = tx.send(Event::Tick);
    });
    let before = rounds.get();
    assert!(matches!(run::next(&mut a, &rx), Some(Event::Tick)));
    assert!(searching(&a));
    let rounds = rounds.get() - before;
    assert!(rounds < 10, "the clock was read {rounds} times");
    key.join().unwrap();
    drop(hold);
}

/// A wake is taken between the steps of a search under way, not after
/// it: what woke the loop is drawn while the search goes on.
#[test]
fn a_wake_is_taken_while_a_search_goes_on() {
    let text = format!("{}zz\n", "a\n".repeat(16 * BLOCK_LINES));
    let opts = Options {
        runtime: Runtime {
            budget: Some(Duration::ZERO),
            ..runtime()
        },
        ..options()
    };
    let mut a = app(40, 6, &text, opts);
    let (tx, rx) = channel();
    press(&mut a, "/ z Enter");
    assert!(searching(&a));
    tx.send(Event::Woken).unwrap();
    assert!(matches!(run::next(&mut a, &rx), Some(Event::Woken)));
    assert!(searching(&a));
    assert!(matches!(run::next(&mut a, &rx), Some(Event::Tick)));
    assert!(!searching(&a));
}

/// The & prompt lists between keys a query out of time, and Esc
/// closes it.
#[test]
fn a_slow_filter_gives_way_to_esc() {
    let mut a = app(40, 6, "ab\ncd\nab\n", timed());
    let hold = a.step.hold();
    press(&mut a, "&");
    a.handle(Event::Paste("a.".into()));
    a.draw();
    assert!(a.listing());
    assert!(listed(&a).is_empty());
    press(&mut a, "Esc");
    assert!(a.filter.is_none());
    drop(hold);
}

/// A plain search stops between blocks once its step is out of time,
/// and gives way to a key as a regex search does.
#[test]
fn a_plain_search_gives_way_to_a_key() {
    let text = format!("{}zz\n", "a\n".repeat(16 * BLOCK_LINES));
    let opts = Options {
        runtime: Runtime {
            budget: Some(Duration::ZERO),
            ..runtime()
        },
        ..options()
    };
    let mut a = app(40, 6, &text, opts);
    press(&mut a, "/ z");
    assert!(searching(&a));
    press(&mut a, "Esc");
    assert!(!searching(&a));
    assert_eq!(a.cursor(), Pos { line: 0, col: 0 });
    press(&mut a, "/ z Enter");
    assert!(searching(&a));
    press(&mut a, "j");
    assert!(!searching(&a));
    assert_eq!(a.cursor(), Pos { line: 1, col: 0 });
    press(&mut a, "/ z Enter");
    a.settle();
    assert_eq!(
        a.cursor(),
        Pos {
            line: 16 * BLOCK_LINES,
            col: 0
        }
    );
}

/// After Enter at & a list out of time is made between keys: the keys
/// wait for it, or Esc gives the text back.
#[test]
fn a_slow_list_takes_enter_and_gives_way_to_esc() {
    for esc in [true, false] {
        let mut a = app(40, 6, "ab\ncd\nab\n", timed());
        let hold = a.step.hold();
        press(&mut a, "&");
        a.handle(Event::Paste("a.".into()));
        press(&mut a, "Enter j");
        a.draw();
        assert_eq!(a.focus, Focus::Viewing);
        assert!(a.listing());
        assert!(row(&a, 5).contains("searching…"), "{}", row(&a, 5));
        if esc {
            press(&mut a, "Esc");
            assert!(a.filter.is_none());
            assert_eq!(a.views.role(), Role::Text);
            drop(hold);
        } else {
            drop(hold);
            a.settle();
            assert_eq!(listed(&a), [0, 2]);
            assert_eq!(a.cursor(), Pos { line: 1, col: 0 }, "j waited");
        }
    }
}

/// A +/ search out of time goes on between keys, and a key gives the
/// view back from it.
#[test]
fn a_slow_start_search_gives_way_to_a_key() {
    for key in [true, false] {
        let opts = Options {
            start_search: Some(StartSearch::Search("c.".into())),
            ..timed()
        };
        let hold = opts.runtime.workers.hold();
        let mut a = app(40, 6, "ab\nab\ncd\n", opts);
        assert!(searching(&a));
        assert!(row(&a, 5).contains("searching…"), "{}", row(&a, 5));
        if key {
            press(&mut a, "j");
            assert!(!searching(&a));
            drop(hold);
            a.settle();
            assert_eq!(a.cursor(), Pos { line: 1, col: 0 });
        } else {
            drop(hold);
            a.settle();
            assert_eq!(a.cursor(), Pos { line: 2, col: 0 });
        }
    }
}

/// A list made again out of time stays as it was until the new one is
/// whole, the keys waiting for it.
#[test]
fn a_slow_relist_keeps_the_list_until_whole() {
    let mut a = app(40, 6, "ab\ncd\nab\n", timed());
    press(&mut a, "&");
    a.handle(Event::Paste("a.".into()));
    press(&mut a, "Enter");
    a.settle();
    let hold = a.step.hold();
    a.step.begin(a.budget);
    a.refilter();
    press(&mut a, "j");
    assert!(a.listing());
    assert_eq!(a.views.shown.buf().len(), 2);
    assert_eq!(a.cursor(), Pos { line: 0, col: 0 }, "j waits");
    drop(hold);
    a.settle();
    assert_eq!(listed(&a), [0, 2]);
    assert_eq!(a.cursor(), Pos { line: 1, col: 0 });
}

/// The list kept meanwhile keeps the lines it lists: their numbers
/// and their count stay on screen.
#[test]
fn a_slow_relist_keeps_the_lines_of_the_list_shown() {
    let opts = Options {
        settings: Settings {
            line_numbers: true,
            ..timed().settings
        },
        ..timed()
    };
    let mut a = app(40, 6, "ab\ncd\nab\n", opts);
    press(&mut a, "&");
    a.handle(Event::Paste("a.".into()));
    press(&mut a, "Enter j");
    a.settle();
    a.draw();
    let (line, status) = (row(&a, 1), row(&a, 5));
    assert!(line.starts_with("3 "), "{line}");
    assert!(status.contains("2/2"), "{status}");
    let hold = a.step.hold();
    a.step.begin(a.budget);
    a.refilter();
    a.draw();
    assert!(a.listing());
    assert_eq!(listed(&a), [0, 2]);
    assert_eq!(row(&a, 1), line);
    assert!(row(&a, 5).contains("2/2"), "{}", row(&a, 5));
    drop(hold);
    a.settle();
    a.draw();
    assert_eq!(listed(&a), [0, 2]);
    assert_eq!((row(&a, 1), row(&a, 5)), (line, status));
}

/// The list kept while a reload's text is listed numbers its lines as
/// the text it lists did: the new one may be shorter.
#[test]
fn a_slow_relist_numbers_the_list_shown_as_its_text_did() {
    let text: String = (1..=100).map(|i| format!("ab {i}\n")).collect();
    let (open, gens) = opener(0);
    let opts = Options {
        settings: Settings {
            line_numbers: true,
            ..timed().settings
        },
        runtime: Runtime {
            budget: Some(SEARCH_FOR),
            ..with_opener(open).runtime
        },
        ..options()
    };
    let mut a = app(40, 6, &text, opts);
    press(&mut a, "&");
    a.handle(Event::Paste("a.".into()));
    press(&mut a, "Enter G");
    a.settle();
    a.draw();
    let shown = "100+1/100  line 100/100";
    assert_eq!(row(&a, 3), "100 ab 100");
    assert!(row(&a, 5).contains(shown), "{}", row(&a, 5));
    let hold = a.step.hold();
    a.handle(Event::Changed);
    finish_reload(&mut a, &gens, 0, "ab\n");
    assert!(a.listing());
    assert_eq!(row(&a, 3), "100 ab 100");
    assert!(row(&a, 5).contains(shown), "{}", row(&a, 5));
    drop(hold);
    a.settle();
    a.draw();
    assert_eq!(row(&a, 0), "1 ab");
    assert!(row(&a, 5).contains("1/1  line 1/1"), "{}", row(&a, 5));
}

/// The list kept names each line's input as the text it lists did: in
/// the new text another input may hold a line so numbered.
#[test]
fn a_slow_relist_names_the_inputs_as_its_text_did() {
    let (open, gens) = opener(0);
    let opts = Options {
        names: vec!["a.md".into(), "b.txt".into()],
        stdin: vec![false, false],
        settings: timed().settings,
        runtime: Runtime {
            budget: Some(SEARCH_FOR),
            ..with_opener(open).runtime
        },
        ..options()
    };
    let mut f = Fill::memory(false);
    f.part();
    f.write(b"ab 1\nab 2\nab 3\n");
    f.part();
    f.write(b"ab 4\n");
    f.finish(None);
    let mut a = App::new(TestTerminal::new(60, 8), f.buf, GEN, opts);
    a.draw();
    press(&mut a, "&");
    a.handle(Event::Paste("a.".into()));
    press(&mut a, "Enter j j");
    a.settle();
    a.draw();
    let shown = "3/4  a.md line 3/3";
    assert!(row(&a, 7).contains(shown), "{}", row(&a, 7));
    let hold = a.step.hold();
    a.handle(Event::Changed);
    reload_inputs(&mut a, &gens, 0, &["ab\n", "ab\n"], None);
    assert!(a.listing());
    assert!(row(&a, 7).contains(shown), "{}", row(&a, 7));
    drop(hold);
}

/// A reload while n is still looking in the list leaves the list the
/// search n made again: what it lands on is what is highlighted and
/// counted, not the list's query, and the next n goes the same way.
#[test]
fn a_reload_during_n_in_the_list_keeps_its_search() {
    let text = "ab 1\ncd\nab 2\nab 3\n";
    for (key, first, last) in [("/", 0, 2), ("?", 2, 0)] {
        let (open, gens) = opener(0);
        let opts = Options {
            settings: timed().settings,
            runtime: Runtime {
                budget: Some(SEARCH_FOR),
                ..with_opener(open).runtime
            },
            ..options()
        };
        let mut a = app(40, 6, text, opts);
        press(&mut a, "& a Enter");
        a.settle();
        press(&mut a, &format!("{key} b Enter"));
        a.settle();
        assert_eq!(
            a.cursor(),
            Pos {
                line: first,
                col: 1
            },
            "{key}"
        );
        let hold = a.step.hold();
        press(&mut a, "n");
        assert!(searching(&a));
        a.handle(Event::Changed);
        finish_reload(&mut a, &gens, 0, text);
        drop(hold);
        a.settle();
        assert_eq!(a.views.role(), Role::List);
        assert_eq!(a.cursor(), Pos { line: 1, col: 1 }, "{key}");
        assert_eq!(a.views.shown.matcher().pattern(), "b");
        assert_eq!(a.views.shown.count(), Some((2, 3)), "{key}");
        press(&mut a, "n");
        a.settle();
        assert_eq!(a.cursor(), Pos { line: last, col: 1 }, "{key}");
    }
}

/// A mode changed in the list keeps the search made there, though the
/// list is made again out of time.
#[test]
fn a_slow_relist_keeps_the_search_made_in_the_list() {
    let opts = Options {
        runtime: Runtime {
            budget: Some(SEARCH_FOR),
            ..runtime()
        },
        ..options()
    };
    let mut a = app(40, 6, "ab\ncd\nab\n", opts);
    press(&mut a, "& a Enter / b Enter");
    let hold = a.step.hold();
    press(&mut a, ":");
    a.handle(Event::Paste("cycle search_regex".into()));
    press(&mut a, "Enter");
    assert!(a.listing());
    drop(hold);
    a.settle();
    assert_eq!(listed(&a), [0, 2]);
    assert_eq!(a.views.shown.matcher().pattern(), "b");
}

/// A key that waited goes on once the list is whole, though progress
/// made it whole and no event follows.
#[test]
fn a_waiting_key_goes_on_once_progress_makes_the_list_whole() {
    let (done_tx, done_rx) = channel();
    thread::spawn(move || {
        let (mut a, mut ix) = reading(40, 6, options());
        feed(&mut a, &mut ix, "ab first\n");
        press(&mut a, "& a b Enter");
        a.settle();
        feed(&mut a, &mut ix, &long());
        assert!(a.listing());
        press(&mut a, "j");
        assert_eq!(a.cursor().line, 0, "j waits");
        done(&mut a, &mut ix, None);
        while a.listing() {
            a.extend_filter();
        }
        let (_tx, rx) = channel();
        let tick = matches!(run::next(&mut a, &rx), Some(Event::Tick));
        a.handle(Event::Tick);
        let _ = done_tx.send((tick, a.cursor().line));
    });
    let (tick, line) = done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("the key was left waiting");
    assert!(tick);
    assert_eq!(line, 1);
}

/// Options whose every search is out of time as it starts.
fn out_of_time(opts: Options) -> Options {
    Options {
        runtime: Runtime {
            budget: Some(Duration::ZERO),
            ..runtime()
        },
        ..opts
    }
}

/// A bad regex entered drops the search made as it was typed: the last
/// pattern stays, and no search lands later to say it found nothing.
#[test]
fn a_bad_regex_entered_drops_the_search_typed() {
    let mut a = app(80, 5, &"abc\n".repeat(600), out_of_time(timed()));
    press(&mut a, "/ a Enter");
    a.settle();
    press(&mut a, "/ (");
    assert!(searching(&a));
    press(&mut a, "Enter");
    assert!(!searching(&a));
    a.settle();
    assert_eq!(a.views.shown.matcher().pattern(), "a");
}

/// The first line of a list Enter left still being made has the
/// pointer on its match, as at the prompt, though the match is out of
/// time when the line is listed: Enter on it goes there.
#[test]
fn a_list_made_after_enter_points_at_its_first_match() {
    let mut a = app(80, 5, "the needle\n", out_of_time(timed()));
    let hold = a.step.hold();
    press(&mut a, "& n Enter Enter");
    drop(hold);
    idle(&mut a);
    a.handle(Event::Tick);
    assert_eq!(a.views.role(), Role::Text);
    assert_eq!(a.cursor(), Pos { line: 0, col: 4 });
}

/// A search keeps its place over lines read since: a text that grows
/// between its steps is searched all the same.
#[test]
fn a_search_keeps_its_place_as_lines_are_read() {
    let (mut a, mut ix) = reading(80, 5, out_of_time(options()));
    feed(&mut a, &mut ix, &format!("{}zz\n", "ab\n".repeat(2000)));
    press(&mut a, "/ z Enter");
    for _ in 0..40 {
        feed(&mut a, &mut ix, "ab\n");
        a.work();
    }
    assert_eq!(a.cursor().line, 2000);
}

/// A search that passed the text's end before a line was read did not
/// search it: the same search made again does, and finds it.
#[test]
fn a_line_read_after_a_search_passed_the_end_is_found_by_the_next() {
    let (mut a, mut ix) = reading(80, 5, out_of_time(options()));
    feed(&mut a, &mut ix, &"ab\n".repeat(2000));
    press(&mut a, "? z Enter");
    assert!(searching(&a));
    feed(&mut a, &mut ix, "zz\n");
    a.settle();
    press(&mut a, "n");
    a.settle();
    assert_eq!(a.cursor().line, 2000);
}

/// A label drawn before its line's matches were in stays where it was
/// drawn: matches found since do not move it under the key.
#[test]
fn a_hint_label_stays_where_it_was_drawn() {
    let text = format!("fx\n{}fx\n", "skip\n".repeat(8));
    let mut a = app(80, 5, &text, timed());
    press(&mut a, "/ x Enter");
    a.settle();
    let hold = a.step.hold();
    // Lines not drawn before: their matches are not in.
    press(&mut a, "G");
    press(&mut a, "s");
    assert!(row(&a, 0).starts_with('1'), "{}", row(&a, 0));
    drop(hold);
    let line = a.views.shown.top().line;
    press(&mut a, "1");
    assert_eq!(a.cursor(), Pos { line, col: 0 });
}

/// A search entered in the list while the list is made again stays the
/// list's search: the one before it is not put back over it.
#[test]
fn a_slow_relist_keeps_a_search_entered_meanwhile() {
    let opts = Options {
        runtime: Runtime {
            budget: Some(SEARCH_FOR),
            ..runtime()
        },
        ..options()
    };
    let mut a = app(80, 5, "foo one\nfoo bar\n", opts);
    press(&mut a, "& f o o Enter");
    a.settle();
    let hold = a.step.hold();
    press(&mut a, "/ Alt+r b a r Enter");
    assert!(a.listing());
    drop(hold);
    a.settle();
    assert_eq!(a.views.shown.matcher().pattern(), "bar");
    assert_eq!(a.cursor(), Pos { line: 1, col: 4 });
}

/// Goes on between keys as `run` does, the steps as short as the
/// options say, until nothing is under way.
fn idle(a: &mut App<TestTerminal>) {
    let until = Instant::now() + Duration::from_secs(5);
    while a.busy() {
        assert!(Instant::now() < until, "still under way");
        a.work();
        thread::yield_now();
    }
}

/// A search entered in the list as a mode change makes the list again
/// searches the new list, at once or once it is made: it finds a line
/// the old one lacks.
#[test]
fn a_search_entered_during_a_relist_searches_the_new_list() {
    for slow in [false, true] {
        let opts = Options {
            runtime: Runtime {
                budget: Some(SEARCH_FOR),
                ..runtime()
            },
            ..options()
        };
        let mut a = app(80, 5, "a. one\nab bar\na. xx\n", opts);
        press(&mut a, "& a . Enter");
        a.settle();
        assert_eq!(listed(&a), [0, 2]);
        let hold = slow.then(|| a.step.hold());
        press(&mut a, "/ Alt+r b a r Enter");
        assert_eq!(a.listing(), slow);
        drop(hold);
        idle(&mut a);
        assert_eq!(listed(&a), [0, 1, 2]);
        assert_eq!(a.views.shown.matcher().pattern(), "bar");
        assert_eq!(a.cursor(), Pos { line: 1, col: 3 }, "slow {slow}");
    }
}

/// A label goes where it was drawn, though its line's matches are out
/// of time when its key comes.
#[test]
fn a_hint_label_goes_where_it_was_drawn() {
    let mut a = app(80, 5, "skip\nfx\n", timed());
    press(&mut a, "/ x Enter");
    a.settle();
    press(&mut a, "s");
    assert!(row(&a, 1).starts_with("f1"), "{}", row(&a, 1));
    let hold = a.step.hold();
    press(&mut a, "1");
    drop(hold);
    assert_eq!(a.cursor(), Pos { line: 1, col: 1 });
}

/// The pointer's match, out of time when its line is listed, is found
/// between keys: the list is not made until the pointer is on it.
#[test]
fn a_pointer_out_of_time_reaches_its_match() {
    let mut a = app(80, 5, "the needle\n", out_of_time(timed()));
    press(&mut a, "& n");
    idle(&mut a);
    assert_eq!(listed(&a), [0]);
    assert_eq!(a.cursor(), Pos { line: 0, col: 4 });
}

/// A search that found nothing counted none in the lines it searched:
/// a line read after it passed the end, or after it was done, is still
/// to count.
#[test]
fn lines_read_after_a_search_passed_the_end_are_counted() {
    for during in [false, true] {
        let (mut a, mut ix) = reading(80, 5, out_of_time(options()));
        feed(&mut a, &mut ix, &"ab\n".repeat(2000));
        press(&mut a, "? z Enter");
        assert!(searching(&a));
        if !during {
            a.settle();
        }
        feed(&mut a, &mut ix, "zz\n");
        a.settle();
        assert_eq!(a.views.shown.count(), Some((0, 2)), "during {during}");
        assert_eq!(a.views.shown.match_lines(), Some([2000].as_slice()));
    }
}

/// A search that waited for the list made again is counted in the new
/// list: the count made as it was typed is the old list's.
#[test]
fn a_rebuilt_list_counts_the_submitted_search_again() {
    for slow in [false, true] {
        let mut opts = options();
        opts.runtime.budget = Some(SEARCH_FOR);
        let mut a = app(80, 5, "a. bar\nab bar\na. xx\n", opts);
        press(&mut a, "& a . Enter / Alt+r b a r");
        idle(&mut a);
        assert_eq!(a.views.shown.count(), Some((1, 1)));
        let hold = slow.then(|| a.step.hold());
        press(&mut a, "Enter");
        assert_eq!(a.listing(), slow);
        drop(hold);
        idle(&mut a);
        assert_eq!(listed(&a), [0, 1, 2]);
        assert_eq!(a.views.shown.count(), Some((1, 2)), "slow {slow}");
        assert_eq!(a.views.shown.match_lines(), Some([0, 1].as_slice()));
    }
}

/// A search that waited for the list made again starts where the new
/// list has the cursor, as one made after it does.
#[test]
fn a_search_starts_at_the_cursor_of_the_rebuilt_list() {
    for slow in [false, true] {
        let mut opts = options();
        opts.runtime.budget = Some(SEARCH_FOR);
        let mut a = app(80, 5, "a. bar\nab bar\n", opts);
        press(&mut a, "& a . Enter");
        a.settle();
        assert_eq!(listed(&a), [0]);
        let hold = slow.then(|| a.step.hold());
        press(&mut a, "/ Alt+r b a r Enter");
        assert_eq!(a.listing(), slow);
        drop(hold);
        idle(&mut a);
        assert_eq!(listed(&a), [0, 1]);
        assert_eq!(a.cursor(), Pos { line: 1, col: 3 }, "slow {slow}");
    }
}

/// N that wraps to the last match it searched is counted as that
/// match, though a line read since the wrap holds one after it.
#[test]
fn a_backward_step_counts_to_the_match_it_reached() {
    for during in [false, true] {
        let (mut a, mut ix) = reading(80, 5, out_of_time(options()));
        feed(&mut a, &mut ix, &format!("x\nx\n{}", "ab\n".repeat(2000)));
        press(&mut a, "/ x Enter");
        idle(&mut a);
        assert_eq!(a.views.shown.count(), Some((1, 2)));
        press(&mut a, "N");
        assert!(searching(&a));
        if !during {
            idle(&mut a);
        }
        feed(&mut a, &mut ix, "x\n");
        idle(&mut a);
        assert_eq!(a.cursor(), Pos { line: 1, col: 0 });
        assert_eq!(a.views.shown.count(), Some((2, 3)), "during {during}");
    }
}

/// A file changed in place is read again with no reload: a line whose
/// text is another, of the same length, is searched again, for the
/// highlight and for the labels.
#[test]
fn a_file_changed_in_place_is_searched_again() {
    for regex in [false, true] {
        let text = "ax\n".repeat(800);
        let path = temp(text.as_bytes());
        let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
        f.part();
        f.write(text.as_bytes());
        f.finish(None);
        let mut opts = options();
        opts.settings.search_regex = regex;
        opts.settings.auto_reload = false;
        let mut a = App::new(TestTerminal::new(40, 5), f.buf, GEN, opts);
        a.draw();
        press(&mut a, "/ x Enter");
        assert_ne!(style(&a, 0, 1), style(&a, 1, 1));
        std::fs::write(&path, "xa\n".repeat(800)).unwrap();
        for number in [101, 201, 301, 401, 501, 601, 701] {
            press(&mut a, ":");
            a.handle(Event::Paste(number.to_string()));
            press(&mut a, "Enter");
        }
        press(&mut a, "g");
        assert_eq!(row(&a, 1), "xa");
        let highlighted = style(&a, 0, 1).bg == a.theme()[Element::Match].bg;
        press(&mut a, "s 2");
        assert_eq!(
            (highlighted, a.cursor()),
            (true, Pos { line: 1, col: 0 }),
            "regex {regex}"
        );
    }
}

/// A : command entered while lines read since are listed waits for the
/// list, as a key does: `write` writes every line listed.
#[test]
fn a_command_entered_waits_for_the_list() {
    struct Capture(Rc<RefCell<Vec<u8>>>);
    impl io::Write for Capture {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.borrow_mut().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl Sink for Capture {
        fn done(self: Box<Self>) -> io::Result<()> {
            Ok(())
        }
    }
    for slow in [false, true] {
        let out = Rc::new(RefCell::new(Vec::new()));
        let o = out.clone();
        let mut opts = timed();
        opts.write = Box::new(move |_, _| Ok(Box::new(Capture(o.clone()))));
        let (mut a, mut ix) = reading(80, 5, opts);
        feed(&mut a, &mut ix, "a1\n");
        press(&mut a, "& a Enter");
        a.settle();
        press(&mut a, ":");
        a.handle(Event::Paste("write! out".into()));
        let h = slow.then(|| a.step.hold());
        feed(&mut a, &mut ix, "a2\n");
        if !slow {
            a.settle();
        }
        assert_eq!(a.listing(), slow);
        press(&mut a, "Enter");
        drop(h);
        a.settle();
        assert_eq!(listed(&a), [0, 1]);
        assert_eq!(&*out.borrow(), b"a1\na2\n", "slow {slow}");
    }
}

/// Esc gives the text back from a list too slow to wait on, and the
/// mark's letter the list awaited goes with it: the next key is the
/// text's.
#[test]
fn esc_from_a_slow_list_drops_the_key_awaited() {
    let (mut a, mut ix) = reading(80, 5, timed());
    feed(&mut a, &mut ix, "a1\na2\n");
    press(&mut a, "& a Enter");
    a.settle();
    press(&mut a, "m");
    assert!(a.marking.is_some());
    let hold = a.step.hold();
    feed(&mut a, &mut ix, "a3\n");
    assert!(a.listing());
    press(&mut a, "Esc");
    drop(hold);
    a.settle();
    assert_eq!(a.views.role(), Role::Text);
    press(&mut a, "j");
    assert_eq!((a.cursor().line, a.views.text().has_mark('j')), (1, false));
}

/// Esc from a slow list is a key as any other: what the status line
/// said goes.
#[test]
fn esc_from_a_slow_list_clears_what_was_said() {
    let (mut a, mut ix) = reading(80, 5, timed());
    feed(&mut a, &mut ix, "a1\na2\n");
    press(&mut a, "& a Enter");
    a.settle();
    press(&mut a, "m");
    assert!(row(&a, 4).contains("mark: type"), "{}", row(&a, 4));
    let hold = a.step.hold();
    feed(&mut a, &mut ix, "a3\n");
    assert!(a.listing());
    press(&mut a, "Esc");
    drop(hold);
    a.settle();
    a.draw();
    assert_eq!(a.views.role(), Role::Text);
    assert!(!row(&a, 4).contains("mark: type"), "{}", row(&a, 4));
}

/// A drag at the bottom row scrolls with each tick. Its release does
/// not wait for a list that grew under it, and Esc ends the drag,
/// released or not: no tick scrolls after either.
#[test]
fn a_drag_ends_while_the_list_is_made() {
    for (release, cancel) in [(true, false), (true, true), (false, true)] {
        let (clock, now) = clocked();
        let mut opts = timed();
        opts.clock = clock.clock;
        opts.settings.copy_on_select = false;
        let (mut a, mut ix) = reading(80, 5, opts);
        feed(&mut a, &mut ix, &"a1\na2\n".repeat(25));
        press(&mut a, "& a Enter");
        a.settle();
        a.draw();
        mouse(&mut a, MouseKind::Press, 0, 1);
        mouse(&mut a, MouseKind::Drag, 1, 4);
        assert!(a.mouse.deadline().is_some());
        let hold = a.step.hold();
        feed(&mut a, &mut ix, "a3\n");
        assert!(a.listing());
        if release {
            mouse(&mut a, MouseKind::Release, 1, 4);
        }
        if cancel {
            press(&mut a, "Esc");
            assert_eq!(a.views.role(), Role::Text);
        }
        let was = a.cursor();
        for _ in 0..4 {
            now.set(now.get() + Duration::from_secs(1));
            a.handle(Event::Tick);
        }
        assert_eq!(a.cursor(), was, "release {release}, cancel {cancel}");
        drop(hold);
    }
}

/// Esc drops a press that waited for the list with the button still
/// down: its motion and its release select nothing in the text, and
/// copy nothing.
#[test]
fn esc_from_a_slow_list_drops_a_press_still_held() {
    let mut opts = timed();
    let clip = Rc::default();
    opts.runtime.copier = Box::new(Clip(Rc::clone(&clip)));
    let (mut a, mut ix) = reading(80, 5, opts);
    feed(&mut a, &mut ix, &"a1\na2\n".repeat(25));
    press(&mut a, "& a Enter");
    a.settle();
    a.draw();
    let hold = a.step.hold();
    feed(&mut a, &mut ix, "a3\n");
    assert!(a.listing());
    mouse(&mut a, MouseKind::Press, 0, 1);
    mouse(&mut a, MouseKind::Drag, 1, 2);
    press(&mut a, "Esc");
    assert_eq!(a.views.role(), Role::Text);
    let was = a.cursor();
    mouse(&mut a, MouseKind::Drag, 0, 2);
    mouse(&mut a, MouseKind::Drag, 1, 3);
    mouse(&mut a, MouseKind::Release, 1, 3);
    drop(hold);
    a.settle();
    assert_eq!(*clip.borrow(), None);
    assert_eq!((a.cursor(), a.views.shown.has_selection()), (was, false));
}

/// Clicks that waited for the list are taken as far apart as they were
/// made: a press held a second is a long press, and two clicks a second
/// apart are no double click.
#[test]
fn clicks_that_waited_keep_their_times() {
    for (slow, long) in [(false, true), (true, true), (false, false), (true, false)] {
        let (clock, now) = clocked();
        let mut opts = timed();
        opts.clock = clock.clock;
        let clip = Rc::default();
        opts.runtime.copier = Box::new(Clip(Rc::clone(&clip)));
        let (mut a, mut ix) = reading(80, 5, opts);
        feed(&mut a, &mut ix, "a1\na2\n");
        press(&mut a, "& a Enter");
        a.settle();
        a.draw();
        let hold = slow.then(|| a.step.hold());
        feed(&mut a, &mut ix, "a3\n");
        if !slow {
            a.settle();
        }
        assert_eq!(a.listing(), slow);
        let second = Duration::from_secs(1);
        if long {
            mouse(&mut a, MouseKind::Press, 0, 1);
            now.set(now.get() + second);
            mouse(&mut a, MouseKind::Release, 0, 1);
        } else {
            for _ in 0..2 {
                mouse(&mut a, MouseKind::Press, 0, 1);
                mouse(&mut a, MouseKind::Release, 0, 1);
                now.set(now.get() + second);
            }
        }
        drop(hold);
        a.settle();
        let selected = a.views.shown.has_selection();
        assert_eq!(a.menu.is_some(), long, "slow {slow}");
        assert_eq!((selected, clip.take()), (false, None), "slow {slow}");
    }
}

/// A key or the wheel that waits for the list under a held press makes
/// it no long press at once, as one taken does: the release, which
/// does not wait, opens no menu.
#[test]
fn what_waits_under_a_held_press_ends_a_long_press() {
    for (slow, wheel) in [(false, false), (true, false), (false, true), (true, true)] {
        let (clock, now) = clocked();
        let mut opts = timed();
        opts.clock = clock.clock;
        let (mut a, mut ix) = reading(40, 8, opts);
        feed(&mut a, &mut ix, &"a1\na2\n".repeat(12));
        press(&mut a, "& a Enter");
        a.settle();
        a.draw();
        mouse(&mut a, MouseKind::Press, 0, 5);
        let hold = slow.then(|| a.step.hold());
        feed(&mut a, &mut ix, "a3\n");
        if !slow {
            a.settle();
        }
        assert_eq!(a.listing(), slow);
        if wheel {
            mouse(&mut a, MouseKind::Wheel { rows: 1, cols: 0 }, 0, 5);
        } else {
            press(&mut a, "j");
        }
        now.set(now.get() + Duration::from_secs(1));
        mouse(&mut a, MouseKind::Release, 0, 5);
        drop(hold);
        a.settle();
        assert!(a.menu.is_none(), "slow {slow}, wheel {wheel}");
        let line = if wheel { 5 } else { 6 };
        assert_eq!(a.cursor().line, line, "slow {slow}, wheel {wheel}");
    }
}

/// Button 3 pressed during a drag waits for the list, and both
/// releases behind it: the drag ends at once, as the menu ends it, so
/// no tick scrolls. Esc drops both releases with their buttons up:
/// the next click is the text's.
#[test]
fn a_right_press_that_waits_ends_the_drag() {
    let (clock, now) = clocked();
    let mut opts = timed();
    opts.clock = clock.clock;
    let (mut a, mut ix) = reading(40, 8, opts);
    feed(&mut a, &mut ix, &"a1\na2\n".repeat(12));
    press(&mut a, "& a Enter");
    a.settle();
    a.draw();
    mouse(&mut a, MouseKind::Press, 0, 5);
    mouse(&mut a, MouseKind::Drag, 0, 7);
    let hold = a.step.hold();
    feed(&mut a, &mut ix, "a3\n");
    assert!(a.listing());
    a.handle(Event::RightPress);
    mouse(&mut a, MouseKind::Release, 0, 7);
    mouse(&mut a, MouseKind::Release, 0, 7);
    let was = a.cursor();
    for _ in 0..4 {
        now.set(now.get() + Duration::from_secs(1));
        a.handle(Event::Tick);
    }
    assert_eq!(a.cursor(), was);
    drop(hold);
    press(&mut a, "Esc");
    a.settle();
    assert_eq!(a.views.role(), Role::Text);
    mouse(&mut a, MouseKind::Press, 0, 2);
    mouse(&mut a, MouseKind::Release, 0, 2);
    assert_eq!(a.cursor().line, 2);
}

/// The pointer moved at the prompt to a line not yet listed moves once
/// the line is: Enter goes to the line it would in a list made at once.
#[test]
fn a_pointer_moved_in_a_slow_list_moves_once_listed() {
    for (slow, keys, line) in [
        (false, "Ctrl+n", 2),
        (true, "Ctrl+n", 2),
        (true, "Ctrl+n Ctrl+n Ctrl+p", 2),
        (true, "Ctrl+n Ctrl+n", 4),
        (true, "Ctrl+n Ctrl+n Ctrl+n", 4),
    ] {
        let mut a = app(40, 6, "ab\ncd\nac\nef\nad\n", timed());
        let hold = slow.then(|| a.step.hold());
        press(&mut a, "&");
        a.handle(Event::Paste("a.".into()));
        press(&mut a, keys);
        press(&mut a, "Enter Enter");
        drop(hold);
        a.settle();
        assert_eq!(a.views.role(), Role::Text, "slow {slow}, {keys}");
        assert_eq!(a.cursor().line, line, "slow {slow}, {keys}");
    }
}

/// A page the pointer moves by is the prompt's, as it was when the key
/// came: with no status line the list has a row more once Enter closes
/// the prompt, and a motion that waited does not go a row further.
#[test]
fn a_page_moved_in_a_slow_list_is_the_prompts() {
    let text: String = (0..30).map(|i| format!("a{i}\n")).collect();
    let lands = |slow: bool, keys: &str| {
        let mut opts = timed();
        opts.settings.status_line = false;
        let mut a = app(40, 6, &text, opts);
        let hold = slow.then(|| a.step.hold());
        press(&mut a, "&");
        a.handle(Event::Paste("a.".into()));
        press(&mut a, keys);
        press(&mut a, "Enter Enter");
        drop(hold);
        a.settle();
        assert_eq!(a.views.role(), Role::Text, "slow {slow}, {keys}");
        a.cursor().line
    };
    for keys in ["Ctrl+f", "Ctrl+f Ctrl+f", "Ctrl+f Ctrl+f Ctrl+b"] {
        let at_once = lands(false, keys);
        assert_ne!(at_once, 0, "{keys}");
        assert_eq!(lands(true, keys), at_once, "{keys}");
    }
}
