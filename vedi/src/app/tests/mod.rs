//! Tests of what no spec reaches: colors, read errors and the event
//! loop. The helpers here are shared; each file holds one topic's tests.

mod copy;
mod draw;
mod highlight;
pub(crate) mod list;
mod program_status;
mod reload;
mod searching;
mod selection;
mod status;
mod theme;
mod warnings;

use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use super::*;
use crate::app::copy::By;
use crate::app::event::{Mouse, MouseKind};
use crate::app::filter::STEP_BYTES;
use crate::app::status::Tone;
use crate::app::text_view::{COUNT_BYTES, Geometry, Motion, Row, Separators, Start, TextView};
use crate::input::bindings::Maps;
use crate::input::builtin::{self, THEMES};
use crate::input::config;
use crate::input::key::Key;
use crate::input::setting::ColorOnQuit;
use crate::run;
use crate::sys::history::History;
use crate::sys::proc::Killer;
use crate::text::ansi::ViewStyle;
use crate::text::buffer::tests::{Fill, temp};
use crate::text::buffer::{CACHED_BLOCKS, Progress, ReadError, Storage};
use crate::text::index::{BLOCK_LINES, Indexer};
use crate::text::jobs::{Pool, Step};
use crate::view::screen::TestTerminal;
use crate::view::style::{
    Attrs, CUR_MATCH, Color, ERROR, Element, GUIDE, MATCH, NOTE, SELECTION, SEP_NAME, SEP_RULE,
    Style, Theme,
};

const GEN: Gen = 1;

struct Clip(Rc<RefCell<Option<String>>>);

impl Copier for Clip {
    fn copy(&mut self, text: &str, done: Done) -> Option<Killer> {
        *self.0.borrow_mut() = Some(text.to_string());
        done(Ok(()));
        None
    }
}

/// What :write wrote, for a test to read.
struct Written(Rc<RefCell<Vec<u8>>>);

impl io::Write for Written {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Sink for Written {
    fn done(self: Box<Self>) -> io::Result<()> {
        Ok(())
    }
}

/// Options for a test: the defaults, but for the scrollbar's column,
/// which would narrow every screen. Its own tests turn it on.
fn options() -> Options {
    Options {
        names: vec![STDIN.to_string()],
        stdin: vec![true],
        settings: Settings {
            scrollbar: false,
            ..Settings::default()
        },
        start_line: None,
        follow: false,
        screen: None,
        start_search: None,
        start: StartPage::Text,
        index: false,
        secure: false,
        clock: Box::new(Instant::now),
        maps: Maps::default(),
        runtime: runtime(),
        write: Box::new(|_, _| Err(std::io::Error::other("no file"))),
        list: Rc::new(|_| Err(std::io::Error::other("no directory"))),
        home: None,
        stdout_tty: true,
        history: History::default(),
        program_status: false,
        notice: None,
    }
}

/// Options with the OSC 7501 reports on.
fn reporting() -> Options {
    Options {
        program_status: true,
        ..options()
    }
}

/// The OSC 7501 reports written since the last call, without their
/// frame.
fn reports(a: &mut App<TestTerminal>) -> Vec<String> {
    let raw = String::from_utf8(a.terminal_mut().take_raw()).unwrap();
    let bodies = raw.split("\x1b]7501;").skip(1);
    bodies
        .map(|b| b.split('\x1b').next().unwrap().to_string())
        .collect()
}

fn runtime() -> Runtime {
    Runtime {
        copier: Box::new(Clip(Rc::default())),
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
    }
}

/// An app on a w×h terminal over `input`, read in full, with the first
/// frame drawn.
fn app(w: usize, h: usize, input: &str, opts: Options) -> App<TestTerminal> {
    let mut f = Fill::memory(false);
    f.part();
    f.write(input.as_bytes());
    f.finish(None);
    let mut a = App::new(TestTerminal::new(w, h), f.buf, GEN, opts);
    a.draw();
    a
}

/// A text with a match of x on its first line and its last, too large
/// to count in three goes.
fn large() -> String {
    let filler = format!("{}\n", "a".repeat(63));
    let lines = 3 * COUNT_BYTES as usize / filler.len();
    format!("x\n{}x\n", filler.repeat(lines))
}

/// A text too large to list in four steps: lines of ab, abc and zz in
/// turn, each with its number.
fn long() -> String {
    let lines = 4 * STEP_BYTES as usize / 64;
    (0..lines)
        .map(|i| format!("{} {i:<59}\n", ["ab ", "abc", "zz "][i % 3]))
        .collect()
}

/// The text's lines the list has, in order.
fn listed(a: &App<TestTerminal>) -> Vec<usize> {
    let f = a.filter.as_ref().unwrap();
    (0..f.listed()).map(|i| f.line(i).unwrap()).collect()
}

/// An app whose input is still being read: `feed` and `done` are its
/// reader.
fn reading(w: usize, h: usize, opts: Options) -> (App<TestTerminal>, Indexer) {
    let mut f = Fill::memory(false);
    f.part();
    let mut a = App::new(TestTerminal::new(w, h), f.buf, GEN, opts);
    a.draw();
    (a, Indexer::new())
}

fn feed(a: &mut App<TestTerminal>, ix: &mut Indexer, s: &str) {
    let indexed = ix.feed(s.as_bytes());
    a.handle(Event::Progress(
        GEN,
        Progress::Data {
            chunk: Some(Arc::from(s.as_bytes())),
            indexed,
        },
    ));
}

fn done(a: &mut App<TestTerminal>, ix: &mut Indexer, err: Option<&str>) {
    let indexed = ix.finish();
    a.handle(Event::Progress(
        GEN,
        Progress::Data {
            chunk: None,
            indexed,
        },
    ));
    a.handle(Event::Progress(GEN, finished(err)));
    a.draw();
}

fn finished(err: Option<&str>) -> Progress {
    Progress::Done {
        err: err.map(|e| ReadError::Io(Arc::new(io::Error::other(e.to_string())))),
        trailing_newline: false,
    }
}

/// Screen row `y`'s text, trailing spaces trimmed.
fn row(a: &App<TestTerminal>, y: usize) -> String {
    let (w, _) = a.screen.size();
    let s: String = (0..w)
        .map(|x| a.terminal().cell(x, y))
        .filter(|c| c.width > 0)
        .map(|c| c.text.as_str())
        .collect();
    s.trim_end_matches(' ').to_string()
}

fn style(a: &App<TestTerminal>, x: usize, y: usize) -> Style {
    a.terminal().cell(x, y).style
}

fn note(m: &str) -> Option<Said> {
    said(Tone::Note, m)
}

fn error(m: &str) -> Option<Said> {
    said(Tone::Error, m)
}

fn said(tone: Tone, msg: &str) -> Option<Said> {
    Some(Said {
        tone,
        msg: msg.to_string(),
        by: By::Key,
    })
}

/// Feeds keys by name, redrawing after each, and reports whether the
/// last quit.
fn press(a: &mut App<TestTerminal>, keys: &str) -> Flow {
    let mut flow = Flow::Continue;
    for k in keys.split_whitespace() {
        let k: Key = k.parse().unwrap();
        flow = a.handle(Event::Key(k));
        a.draw();
    }
    flow
}

fn mouse(a: &mut App<TestTerminal>, kind: MouseKind, x: usize, y: usize) {
    a.handle(Event::Mouse(Mouse {
        kind,
        x,
        y,
        shift: false,
        alt: false,
    }));
    a.draw();
}

/// Options whose clock the test moves.
fn clocked() -> (Options, Rc<Cell<Instant>>) {
    let now = Rc::new(Cell::new(Instant::now()));
    let clock = Rc::clone(&now);
    let opts = Options {
        clock: Box::new(move || clock.get()),
        ..options()
    };
    (opts, now)
}

fn with_opener(open: Opener) -> Options {
    Options {
        runtime: Runtime {
            open: Some(open),
            ..runtime()
        },
        ..options()
    }
}

/// A test opener: each call hands out an empty buffer and records the
/// generation asked for, and the command each file is read through,
/// after failing `fail` times.
type Gens = Rc<RefCell<Vec<(Gen, Vec<Option<Vec<String>>>)>>>;

fn opener(fail: usize) -> (Opener, Gens) {
    let gens: Gens = Rc::default();
    let left = Rc::new(Cell::new(fail));
    let (g, l) = (Rc::clone(&gens), left);
    let open = Box::new(move |generation, argvs: &[Option<Vec<String>>], _: &[_]| {
        if l.get() > 0 {
            l.set(l.get() - 1);
            return Err(io::Error::other("boom"));
        }
        g.borrow_mut().push((generation, argvs.to_vec()));
        Ok(Buffer::new(Storage::Pieces(Vec::new()), false))
    });
    (open, gens)
}

/// Ends reload `i` with `text`, as its reader would.
fn finish_reload(a: &mut App<TestTerminal>, gens: &Gens, i: usize, text: &str) {
    end_reload(a, gens, i, text, None);
}

/// `finish_reload`, with the error the read ended in.
fn end_reload(a: &mut App<TestTerminal>, gens: &Gens, i: usize, text: &str, err: Option<&str>) {
    reload_inputs(a, gens, i, &[text], err);
}

/// `end_reload`, with an input for each of `texts`.
fn reload_inputs(
    a: &mut App<TestTerminal>,
    gens: &Gens,
    i: usize,
    texts: &[&str],
    err: Option<&str>,
) {
    let g = gens.borrow()[i].0;
    let mut ix = Indexer::new();
    let data = |chunk: Option<&str>, indexed| Progress::Data {
        chunk: chunk.map(|c| Arc::from(c.as_bytes())),
        indexed,
    };
    for text in texts {
        let offset = ix.offset();
        a.handle(Event::Progress(g, Progress::Part { offset }));
        a.handle(Event::Progress(
            g,
            data(Some(text), ix.feed(text.as_bytes())),
        ));
    }
    a.handle(Event::Progress(g, data(None, ix.finish())));
    a.handle(Event::Progress(g, finished(err)));
    a.draw();
}
