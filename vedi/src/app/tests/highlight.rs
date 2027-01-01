use std::fs::{self, File};

use super::*;
use crate::app::input::COLOR_WAIT;
use crate::app::slice::{DEBOUNCE, Job};
use crate::sys::proc::Killers;
use crate::text::buffer::tests::{Temp, temp};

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
    assert_eq!(a.status, error("open_cmd --highlight: <stdin>: boom"));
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
            no_raw: false,
        }]
    }));
    opts
}

const MDCAT_DIFFERS: &str =
    "open_cmd: a.md: most lines from mdcat differ from the file; try without --highlight";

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
        ("", Some("boom"), "open_cmd --highlight: a.md: boom"),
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
        ("", Some("boom"), "open_cmd --highlight: a.md: boom"),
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

// One file's command failing does not keep another's, which printed
// other text, from being warned of.
#[test]
fn colors_that_failed_and_colors_of_other_text_are_both_kept() {
    let mut f = Fill::memory(false);
    for (part, theirs, err) in [(0, "", Some("boom")), (1, "AB\nCD\n", None)] {
        f.part();
        f.write(b"ab\ncd\n");
        f.buf.take_colors(part);
        for p in colors_sent(theirs, err) {
            f.buf.apply_colors(part, p);
        }
    }
    f.finish(None);
    let mut opts = mdcat();
    opts.names = vec!["a.md".into(), "b.md".into()];
    opts.stdin = vec![false, false];
    let a = App::new(TestTerminal::new(20, 4), f.buf, GEN, opts);
    let differs = MDCAT_DIFFERS.replace("a.md", "b.md");
    assert_eq!(a.warnings, ["open_cmd --highlight: a.md: boom", &differs]);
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
            no_raw: false,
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

type Jobs = Rc<RefCell<Vec<(u64, Job)>>>;

/// The 3000 lines `slicing` shows.
fn numbered() -> String {
    (0..3000).map(|i| format!("l{i}\n")).collect()
}

/// A buffer over a file of `text`, read in place, its colors yet to
/// come.
fn pending(text: &str) -> (Buffer, Temp) {
    let path = temp(text.as_bytes());
    let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
    f.part();
    f.write(text.as_bytes());
    f.finish(None);
    f.buf.take_colors(0);
    (f.buf, path)
}

/// An app over `buf`, its inputs named `names`, with the jobs it starts
/// for excerpts. Each input but a .txt has a command, which reddens.
fn slicing_over(buf: Buffer, names: &[&str]) -> (App<TestTerminal>, Jobs, Rc<Cell<Instant>>) {
    let red = "sed \"s/.*/$(printf '\\033')[31m&$(printf '\\033')[m/\"";
    slicing_through(buf, names, red)
}

/// `slicing_over`, the command a shell's `script`.
fn slicing_through(
    buf: Buffer,
    names: &[&str],
    script: &str,
) -> (App<TestTerminal>, Jobs, Rc<Cell<Instant>>) {
    let jobs = Jobs::default();
    let log = Rc::clone(&jobs);
    let (mut opts, now) = clocked();
    opts.names = names.iter().map(|n| n.to_string()).collect();
    opts.stdin = vec![false; names.len()];
    let argv: Vec<String> = ["sh", "-c", script].map(String::from).to_vec();
    opts.runtime.open_cmd = Some(Box::new(move |name: &str| {
        if name.ends_with(".txt") {
            Vec::new()
        } else {
            vec![OpenStep {
                argv: argv.clone(),
                highlight: true,
                no_raw: false,
            }]
        }
    }));
    opts.runtime.slice = Some(Box::new(move |id, job| log.borrow_mut().push((id, job))));
    let mut a = App::new(TestTerminal::new(20, 4), buf, GEN, opts);
    now.set(now.get() + COLOR_WAIT);
    a.draw();
    (a, jobs, now)
}

/// An app over a file of 3000 lines, its own colors yet to come, with
/// the jobs it starts for excerpts.
fn slicing() -> (App<TestTerminal>, Jobs, Rc<Cell<Instant>>) {
    // Removed with the handle; the open file is still read.
    let (buf, _) = pending(&numbered());
    slicing_over(buf, &["a.rs"])
}

/// Lets the view rest, as the loop does.
fn rest(a: &mut App<TestTerminal>, now: &Cell<Instant>) {
    now.set(now.get() + DEBOUNCE);
    a.handle(Event::Tick);
    a.draw();
}

/// Runs the last job started and hands its colors back.
fn finish_job(a: &mut App<TestTerminal>, jobs: &Jobs) {
    let (id, job) = jobs.borrow_mut().pop().expect("a job");
    a.handle(Event::Slice(id, job.run(&Killers::default())));
    a.draw();
}

// Lines the whole file's colors have yet to reach are colored from an
// excerpt, once the view rests, until those colors come, plain or not.
#[test]
fn colors_of_an_excerpt() {
    let (mut a, jobs, now) = slicing();
    press(&mut a, "G");
    assert_eq!(jobs.borrow().len(), 0, "not before the view rests");
    assert_eq!(a.deadline(), Some(now.get() + DEBOUNCE));
    rest(&mut a, &now);
    assert_eq!(jobs.borrow().len(), 1);
    finish_job(&mut a, &jobs);
    assert_eq!(
        (row(&a, 0), style(&a, 0, 0).fg),
        ("l2998".into(), Color::Palette(1))
    );
    // Scrolled within what it covers: no more jobs.
    press(&mut a, "k k k k k");
    rest(&mut a, &now);
    assert_eq!(jobs.borrow().len(), 0);
    colors(&mut a, GEN, &numbered(), None);
    assert_eq!(style(&a, 0, 0).fg, Color::Default);
}

#[test]
fn an_excerpt_left_behind() {
    let (mut a, jobs, now) = slicing();
    press(&mut a, "G");
    rest(&mut a, &now);
    let (id, job) = jobs.borrow_mut().pop().expect("a job");
    let got = job.run(&Killers::default());
    press(&mut a, "g g");
    a.handle(Event::Slice(id, got));
    press(&mut a, "G");
    assert_eq!(style(&a, 0, 0).fg, Color::Default);
}

// A file written in place since it was read no longer holds the lines
// indexed: no excerpt of it is colored, whichever way their count went.
#[test]
fn no_excerpt_of_a_file_rewritten() {
    for new in ["a\nbb\n".repeat(3000), "aaaaaaaaa\n".repeat(1500)] {
        let (buf, path) = pending(&"aaaa\n".repeat(3000));
        let (mut a, jobs, now) = slicing_over(buf, &["a.rs"]);
        fs::write(&path, new).unwrap();
        rest(&mut a, &now);
        assert_eq!(jobs.borrow().len(), 0);
        press(&mut a, "j");
        assert_eq!(a.cursor().line, 1);
    }
}

// A command that prints other lines than an excerpt's, as one that
// reads the file by its name does, runs on three excerpts of the file
// and no more.
#[test]
fn no_excerpts_after_three_bring_nothing() {
    let (buf, _) = pending(&numbered());
    let (mut a, jobs, now) = slicing_through(buf, &["a.rs"], "echo other");
    for keys in ["G", ": 1 5 0 0 Enter", ": 7 0 0 Enter"] {
        press(&mut a, keys);
        rest(&mut a, &now);
        assert_eq!(jobs.borrow().len(), 1, "{keys}");
        finish_job(&mut a, &jobs);
    }
    press(&mut a, ": 2 2 0 0 Enter");
    rest(&mut a, &now);
    assert_eq!(jobs.borrow().len(), 0);
}

// A file that gets no more excerpts gets none of the lines read since.
#[test]
fn no_excerpts_of_lines_read_after_three_brought_nothing() {
    let text = numbered();
    let path = temp(format!("{text}{text}").as_bytes());
    let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
    f.part();
    f.write(text.as_bytes());
    f.buf.take_colors(0);
    let (mut a, jobs, now) = slicing_through(f.buf, &["a.rs"], "echo other");
    for keys in ["G", ": 1 5 0 0 Enter", ": 7 0 0 Enter"] {
        press(&mut a, keys);
        rest(&mut a, &now);
        finish_job(&mut a, &jobs);
    }
    let mut ix = Indexer::new();
    ix.feed(text.as_bytes());
    let indexed = ix.feed(text.as_bytes());
    let chunk = None;
    a.handle(Event::Progress(GEN, Progress::Data { chunk, indexed }));
    press(&mut a, ": 5 5 0 0 Enter");
    assert_eq!(a.cursor().line, 5499);
    rest(&mut a, &now);
    assert_eq!(jobs.borrow().len(), 0);
}

// A screen too long for an excerpt is no try of the command: after
// three, the file's other lines still get theirs.
#[test]
fn excerpts_after_screens_too_long_for_one() {
    let long = "x".repeat((1 << 20) + 1);
    let (buf, _) = pending(&format!("{long}\n{long}\n{long}\n{}", numbered()));
    let (mut a, jobs, now) = slicing_over(buf, &["a.rs"]);
    for keys in ["g g", ": 2 Enter", ": 3 Enter"] {
        press(&mut a, keys);
        rest(&mut a, &now);
        assert_eq!(jobs.borrow().len(), 0, "{keys}");
    }
    press(&mut a, "G");
    rest(&mut a, &now);
    assert_eq!(jobs.borrow().len(), 1);
}

// The colors shown stay when a job for lines the view has left ends
// late.
#[test]
fn an_excerpt_shown_outlasts_a_late_one() {
    let (mut a, jobs, now) = slicing();
    press(&mut a, "G");
    rest(&mut a, &now);
    finish_job(&mut a, &jobs);
    press(&mut a, "g g");
    rest(&mut a, &now);
    let (id, job) = jobs.borrow_mut().pop().expect("a job");
    let late = job.run(&Killers::default());
    press(&mut a, "G");
    a.handle(Event::Slice(id, late));
    a.draw();
    assert_eq!(style(&a, 0, 0).fg, Color::Palette(1));
    rest(&mut a, &now);
    assert_eq!(jobs.borrow().len(), 0);
}

// A file among inputs kept in memory, as beside one read through an
// open_cmd, is colored from an excerpt of its own lines, under its
// own name.
#[test]
fn excerpts_of_a_file_among_others() {
    let mut f = Fill::memory(false);
    f.part();
    f.write(b"aa\n");
    f.part();
    f.write(numbered().as_bytes());
    f.finish(None);
    f.buf.take_colors(1);
    let (mut a, jobs, now) = slicing_over(f.buf, &["a.txt", "b.rs"]);
    press(&mut a, ".");
    rest(&mut a, &now);
    let jobs = jobs.borrow();
    let [(_, job)] = &jobs[..] else {
        panic!("{} jobs", jobs.len());
    };
    assert_eq!(job.name, "b.rs");
    assert!(job.input.starts_with(b"l0\nl1\n"));
}

// A line rewritten in place, with no reload, does not take the colors an
// excerpt gave the text it had; a line that reads as it did keeps them.
#[test]
fn an_excerpt_colors_only_what_reads_the_same() {
    let (buf, path) = pending(&numbered());
    let (mut a, jobs, now) = slicing_over(buf, &["a.rs"]);
    press(&mut a, "G");
    rest(&mut a, &now);
    finish_job(&mut a, &jobs);
    assert_eq!(style(&a, 0, 0).fg, Color::Palette(1));
    fs::write(&path, numbered().replace("l2998\n", "X2998\n")).unwrap();
    // Far enough that the last lines are decoded again.
    for line in ["5 0 0", "1 0 0 0", "1 5 0 0", "2 0 0 0"] {
        press(&mut a, &format!(": {line} Enter"));
    }
    press(&mut a, "G");
    assert_eq!(
        (row(&a, 0), style(&a, 0, 0).fg),
        ("X2998".into(), Color::Default)
    );
    assert_eq!(
        (row(&a, 1), style(&a, 0, 1).fg),
        ("l2999".into(), Color::Palette(1))
    );
}

/// A buffer over files of `texts`, read in place, the colors of each yet
/// to come.
fn pending_files(texts: &[&str]) -> (Buffer, Vec<Temp>) {
    let paths: Vec<Temp> = texts.iter().map(|t| temp(t.as_bytes())).collect();
    let files = paths.iter().map(|p| File::open(p).unwrap()).collect();
    let mut f = Fill::paged(files);
    for (part, text) in texts.iter().enumerate() {
        f.part();
        f.write(text.as_bytes());
        f.buf.take_colors(part);
    }
    f.finish(None);
    (f.buf, paths)
}

// A file written since it was read costs the other files no excerpt.
#[test]
fn excerpts_of_a_file_beside_one_rewritten() {
    let (buf, paths) = pending_files(&["aa\n", &numbered()]);
    let (mut a, jobs, now) = slicing_over(buf, &["a.rs", "b.rs"]);
    fs::write(&paths[0], "other\n").unwrap();
    press(&mut a, ". G");
    rest(&mut a, &now);
    let jobs = jobs.borrow();
    let [(_, job)] = &jobs[..] else {
        panic!("{} jobs", jobs.len());
    };
    assert_eq!(job.name, "b.rs");
}

// Below a file that takes no colors, the next file's lines on screen
// are colored from an excerpt.
#[test]
fn excerpts_of_the_second_file_on_screen() {
    let mut f = Fill::memory(false);
    f.part();
    f.write(b"aa\n");
    f.part();
    f.write(numbered().as_bytes());
    f.finish(None);
    f.buf.take_colors(1);
    let (mut a, jobs, now) = slicing_over(f.buf, &["a.txt", "b.rs"]);
    a.settings.join_files = true;
    press(&mut a, "j");
    assert_eq!((row(&a, 0), row(&a, 2)), ("aa".into(), "l0".into()));
    rest(&mut a, &now);
    let jobs = jobs.borrow();
    let [(_, job)] = &jobs[..] else {
        panic!("{} jobs", jobs.len());
    };
    assert_eq!(job.name, "b.rs");
    assert!(job.input.starts_with(b"l0\nl1\n"));
}

// A file on screen that can have no excerpt, as one written since it was
// read, does not keep the file below it from having one; and when that
// one's job fails too, neither is tried again.
#[test]
fn excerpts_below_a_file_that_has_none() {
    let (buf, paths) = pending_files(&["aa\n", &numbered()]);
    let (mut a, jobs, now) = slicing_over(buf, &["a.rs", "b.rs"]);
    fs::write(&paths[0], "other\n").unwrap();
    a.settings.join_files = true;
    press(&mut a, "j");
    assert_eq!((row(&a, 0), row(&a, 2)), ("aa".into(), "l0".into()));
    // The first file is given up and the second asked for in one draw:
    // no event need come for it.
    rest(&mut a, &now);
    assert_eq!(a.deadline(), Some(now.get() + DEBOUNCE));
    rest(&mut a, &now);
    let (id, job) = jobs.borrow_mut().pop().expect("a job");
    assert_eq!((job.name.as_str(), jobs.borrow().len()), ("b.rs", 0));
    a.handle(Event::Slice(id, None));
    a.draw();
    for _ in 0..4 {
        rest(&mut a, &now);
    }
    assert_eq!(jobs.borrow().len(), 0);
}
