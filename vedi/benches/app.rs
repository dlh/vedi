//! The pager over a large colored input: taking the reader's data up,
//! alone and with a +/ search, then a key, a wheel tick, a search, a resize, help and the filter,
//! each drawn; a copy of a block, and End and a word motion in one; a wheel tick at the top of text ending in a long line, and a key inside it; and a prompt holding one long cluster, edited and drawn.

use std::sync::Arc;
use std::time::Instant;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use vedi::app::{
    App, Copier, Done, Event, Mouse, MouseKind, Options, Runtime, STDIN, StartPage, StartSearch,
};
use vedi::input::bindings::Maps;
use vedi::input::key::Key;
use vedi::input::setting::Settings;
use vedi::sys::history::History;
use vedi::sys::proc::Killer;
use vedi::text::buffer::{Buffer, Progress, Storage};
use vedi::text::index::Indexer;
use vedi::text::jobs::Pool;
use vedi::text::reader::Gen;
use vedi::view::screen::TestTerminal;
use vedi::view::style::Element;

const LINES: usize = 100_000;
/// The reader's buffer: a burst of progress per chunk, as live.
const CHUNK: usize = 64 << 10;
const W: usize = 200;
const H: usize = 60;
const GEN: Gen = 1;
/// Combining marks on one base at the prompt: a cluster the row must
/// not walk once per mark.
const MARKS: usize = 20_000;
/// A last line a scroll at the top must not lay out.
const TAIL: usize = 1 << 20;

struct NoClip;

impl Copier for NoClip {
    fn copy(&mut self, _: &str, done: Done) -> Option<Killer> {
        done(Ok(()));
        None
    }
}

/// A line number, then colored filler, 54 columns.
fn input(n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for i in 1..=n {
        out.extend_from_slice(
            format!(
                "{i:08}:\x1b[32msome plain text about\x1b[0m sixty \x1b[1mbold\x1b[0m columns wide\n"
            )
            .as_bytes(),
        );
    }
    out
}

fn options() -> Options {
    Options {
        names: vec![STDIN.to_string()],
        stdin: vec![true],
        settings: Settings::default(),
        start_line: None,
        follow: false,
        screen: None,
        start_search: None,
        start: StartPage::Text,
        index: false,
        secure: false,
        clock: Box::new(Instant::now),
        maps: Maps::default(),
        runtime: Runtime {
            copier: Box::new(NoClip),
            copied: Arc::new(|| {}),
            open: None,
            open_cmd: None,
            slice: None,
            in_page: false,
            stop: Box::new(|| {}),
            edit: None,
            read_page: None,
            open_link: None,
            suspend: None,
            workers: Some(Pool::new(Arc::new(|| {}))),
            budget: None,
        },
        write: Box::new(|_, _| Err(std::io::Error::other("no file"))),
        list: std::rc::Rc::new(|_| Err(std::io::Error::other("no directory"))),
        home: None,
        stdout_tty: true,
        history: History::default(),
        program_status: false,
        notice: None,
    }
}

fn empty() -> App<TestTerminal> {
    empty_with(options())
}

fn empty_with(opts: Options) -> App<TestTerminal> {
    let buf = Buffer::new(Storage::Pieces(Vec::new()), false);
    App::new(TestTerminal::new(W, H), buf, GEN, opts)
}

/// Feeds `input` as the reader would, a burst per chunk, to EOF.
fn read(a: &mut App<TestTerminal>, input: &[u8]) {
    let mut ix = Indexer::new();
    for chunk in input.chunks(CHUNK) {
        let indexed = ix.feed(chunk);
        a.handle(Event::Progress(
            GEN,
            Progress::Data {
                chunk: Some(Arc::from(chunk)),
                indexed,
            },
        ));
    }
    a.handle(Event::Progress(
        GEN,
        Progress::Data {
            chunk: None,
            indexed: ix.finish(),
        },
    ));
    a.handle(Event::Progress(
        GEN,
        Progress::Done {
            err: None,
            trailing_newline: true,
        },
    ));
}

/// An app over `LINES` lines, read in full, with the first frame drawn.
fn app() -> App<TestTerminal> {
    app_with(options())
}

fn app_with(opts: Options) -> App<TestTerminal> {
    let mut a = empty_with(opts);
    read(&mut a, &input(LINES));
    draw(&mut a);
    a
}

/// Draws and discards the cells sent: unread, they would grow for the
/// whole run.
fn draw(a: &mut App<TestTerminal>) {
    a.draw();
    a.terminal_mut().take_draws();
    a.terminal_mut().take_raw();
}

fn press(a: &mut App<TestTerminal>, key: &str) {
    let key: Key = key.parse().unwrap();
    a.handle(Event::Key(key));
    draw(a);
}

fn wheel(a: &mut App<TestTerminal>, rows: i32) {
    a.handle(Event::Mouse(Mouse {
        kind: MouseKind::Wheel { rows, cols: 0 },
        x: 0,
        y: 0,
        shift: false,
        alt: false,
    }));
    draw(a);
}

fn progress(c: &mut Criterion) {
    let input = input(LINES);
    let mut g = c.benchmark_group("app");
    g.throughput(Throughput::Bytes(input.len() as u64));
    g.bench_function("progress", |b| {
        b.iter(|| {
            let mut a = empty();
            read(&mut a, &input);
            draw(&mut a);
        })
    });
    g.finish();
}

/// Reading with a +/ search pending, its match on the last line or on
/// none: each burst searches the lines it brought.
fn start_search(c: &mut Criterion) {
    let input = input(LINES);
    let mut g = c.benchmark_group("app/start-search");
    g.throughput(Throughput::Bytes(input.len() as u64));
    for (name, pattern) in [
        ("last", format!("{LINES:08}:")),
        ("none", "wide columns".into()),
    ] {
        g.bench_function(name, |b| {
            b.iter(|| {
                let opts = Options {
                    start_search: Some(StartSearch::Search(pattern.as_str().into())),
                    ..options()
                };
                let mut a = empty_with(opts);
                read(&mut a, &input);
                draw(&mut a);
            })
        });
    }
    g.finish();
}

fn keys(c: &mut Criterion) {
    let mut g = c.benchmark_group("app/key");
    // Each pair goes and comes back, so the text never runs out.
    for (name, there, back) in [
        ("down", "j", "k"),
        ("page", "PgDn", "PgUp"),
        ("ends", "G", "g"),
    ] {
        let mut a = app();
        let mut flip = false;
        g.bench_function(name, |b| {
            b.iter(|| {
                flip = !flip;
                press(&mut a, if flip { there } else { back });
            })
        });
    }
    // The screen across a block edge.
    let mut a = app();
    for _ in 0..90 {
        press(&mut a, "j");
    }
    let mut flip = false;
    g.bench_function("down/straddle", |b| {
        b.iter(|| {
            flip = !flip;
            press(&mut a, if flip { "j" } else { "k" });
        })
    });
    // Pinned lines above, at the end, where the text scrolls under them.
    let mut opts = options();
    opts.settings.pin_lines = 3;
    let mut a = app_with(opts);
    press(&mut a, "G");
    let mut flip = false;
    g.bench_function("down/pinned", |b| {
        b.iter(|| {
            flip = !flip;
            press(&mut a, if flip { "k" } else { "j" });
        })
    });
    g.finish();
}

fn search(c: &mut Criterion) {
    let mut a = app();
    // Every thousandth line matches: n scans a thousand, then scrolls.
    for k in ["/", "0", "0", "0", ":", "Enter"] {
        press(&mut a, k);
    }
    c.bench_function("app/search/next", |b| b.iter(|| press(&mut a, "n")));
}

/// A key and its undo at the / prompt: each searches from where the
/// prompt opened and starts the count of the matches again, on one
/// line in a hundred, then on every line; then negated.
fn search_type(c: &mut Criterion) {
    let mut a = app();
    for k in ["/", "0", "0", ":"] {
        press(&mut a, k);
    }
    c.bench_function("app/search/type", |b| {
        b.iter(|| {
            press(&mut a, "Backspace");
            press(&mut a, ":");
        })
    });
    let mut a = app();
    for k in ["/", "Alt+n", "9", "9"] {
        press(&mut a, k);
    }
    c.bench_function("app/search/negated", |b| {
        b.iter(|| {
            press(&mut a, ":");
            press(&mut a, "Backspace");
        })
    });
}

fn mouse(c: &mut Criterion) {
    let mut a = app();
    let mut flip = false;
    c.bench_function("app/wheel", |b| {
        b.iter(|| {
            flip = !flip;
            wheel(&mut a, if flip { 1 } else { -1 });
        })
    });
}

fn wheel_long_tail(c: &mut Criterion) {
    let mut input = input(10_000);
    input.extend(std::iter::repeat_n(b'x', TAIL));
    let mut a = empty();
    read(&mut a, &input);
    draw(&mut a);
    let mut flip = false;
    c.bench_function("app/wheel/long-tail", |b| {
        b.iter(|| {
            flip = !flip;
            wheel(&mut a, if flip { 1 } else { -1 });
        })
    });
    // A row must not copy its megabyte line.
    press(&mut a, "G");
    c.bench_function("app/key/long-tail", |b| {
        b.iter(|| {
            flip = !flip;
            press(&mut a, if flip { "k" } else { "j" });
        })
    });
}

fn resize(c: &mut Criterion) {
    let mut a = app();
    let mut flip = false;
    c.bench_function("app/resize", |b| {
        b.iter(|| {
            flip = !flip;
            let (w, h) = if flip { (W - 1, H - 1) } else { (W, H) };
            a.terminal_mut().resize(w, h);
            a.handle(Event::Resize(w, h));
            draw(&mut a);
        })
    });
}

fn help(c: &mut Criterion) {
    let mut a = app();
    c.bench_function("app/help/toggle", |b| {
        b.iter(|| {
            press(&mut a, "h");
            press(&mut a, "q");
        })
    });
}

/// The filter over every line: & lists the whole text, and Esc drops
/// the list. Then a query narrowed to the lines of one in a
/// thousand and widened back to one in ten, as typing does; then
/// negated, listing most lines; then one of four lines in ten,
/// scattered. Each list is made whole, the part a key leaves for later
/// included.
fn filter(c: &mut Criterion) {
    let mut a = app();
    c.bench_function("app/filter/open", |b| {
        b.iter(|| {
            list(&mut a, "&");
            press(&mut a, "Esc");
        })
    });
    for k in ["&", "0", "0"] {
        list(&mut a, k);
    }
    c.bench_function("app/filter/type", |b| {
        b.iter(|| {
            list(&mut a, "0");
            list(&mut a, "Backspace");
        })
    });
    let mut a = app();
    for k in ["&", "Alt+n", "9", "9"] {
        list(&mut a, k);
    }
    c.bench_function("app/filter/negated", |b| {
        b.iter(|| {
            list(&mut a, ":");
            list(&mut a, "Backspace");
        })
    });
    let mut a = app();
    list(&mut a, "&");
    c.bench_function("app/filter/scattered", |b| {
        b.iter(|| {
            list(&mut a, "1");
            list(&mut a, "Backspace");
        })
    });
}

/// A key at the & prompt, and the list it starts made whole and drawn.
fn list(a: &mut App<TestTerminal>, key: &str) {
    press(a, key);
    a.settle();
    draw(a);
}

/// A key and its undo at a prompt whose text is one base, `MARKS`
/// marks and a tail that scrolls the base just off the left edge: the
/// row's search for the first glyph on screen starts at the marks, and
/// the key finds its glyph, in a cluster thousands of chars long.
fn prompt(c: &mut Criterion) {
    let mut a = app();
    press(&mut a, "/");
    let mut text = String::from("a");
    text.extend(std::iter::repeat_n('\u{301}', MARKS));
    // With the / and the base, one cell wider than the row.
    text.extend(std::iter::repeat_n('b', W - 1));
    a.handle(Event::Paste(text));
    draw(&mut a);
    c.bench_function("app/prompt/marks", |b| {
        b.iter(|| {
            press(&mut a, "b");
            press(&mut a, "Backspace");
        })
    });
}

/// A screen of selected text in 24-bit colors, a few cells a run, under
/// a selection with a background: each run's color is measured against
/// it, and the dark ones lightened.
fn selection(c: &mut Criterion) {
    let mut opts = options();
    opts.settings.theme[Element::Selection] = "on #404040".parse().unwrap();
    opts.settings.truecolor = true;
    let mut a = empty_with(opts);
    let mut text = Vec::new();
    for i in 0..H {
        for j in 0..W / 5 {
            let (r, g, b) = (i * 4 % 256, j * 6 % 256, (i + j) * 3 % 256);
            text.extend_from_slice(format!("\x1b[38;2;{r};{g};{b}mword ").as_bytes());
        }
        text.extend_from_slice(b"\x1b[m\n");
    }
    read(&mut a, &text);
    press(&mut a, "Ctrl+a");
    c.bench_function("app/draw/selection", |b| b.iter(|| draw(&mut a)));
}

/// A copy of a block three cells wide over every line.
fn copy_block(c: &mut Criterion) {
    let mut a = app();
    for key in [
        "Right", "Right", "c", "Ctrl+End", "Home", "Right", "Right", "Right", "Right", "Right",
    ] {
        press(&mut a, key);
    }
    c.bench_function("app/copy/block", |b| b.iter(|| press(&mut a, "y")));
}

/// A block over every line, its side at their ends: End, which
/// measures each line, and a word motion with no text left on any.
fn block_side(c: &mut Criterion) {
    let mut a = app();
    for key in ["c", "Ctrl+End", "End"] {
        press(&mut a, key);
    }
    c.bench_function("app/block/end", |b| b.iter(|| press(&mut a, "End")));
    c.bench_function("app/block/word", |b| b.iter(|| press(&mut a, "Ctrl+Right")));
}

criterion_group!(
    benches,
    block_side,
    copy_block,
    progress,
    start_search,
    keys,
    search,
    search_type,
    mouse,
    wheel_long_tail,
    resize,
    help,
    filter,
    prompt,
    selection
);
criterion_main!(benches);
