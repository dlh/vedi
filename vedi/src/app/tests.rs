use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use super::*;
use crate::app::copy::By;
use crate::app::event::{Mouse, MouseKind};
use crate::app::status::Tone;
use crate::app::text_view::{Geometry, Motion, Row, Separators, Start, TextView};
use crate::input::bindings::Maps;
use crate::input::builtin::{self, THEMES};
use crate::input::config;
use crate::input::key::Key;
use crate::input::setting::ColorOnQuit;
use crate::sys::history::History;
use crate::sys::proc::Killer;
use crate::text::ansi::ViewStyle;
use crate::text::buffer::tests::{Fill, temp};
use crate::text::buffer::{CACHED_BLOCKS, Progress, ReadError, Storage};
use crate::text::index::{BLOCK_LINES, Indexer};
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

/// A copier that holds each result for the test to give.
struct Slow(Rc<RefCell<Vec<Done>>>);

impl Copier for Slow {
    fn copy(&mut self, _: &str, done: Done) -> Option<Killer> {
        self.0.borrow_mut().push(done);
        None
    }
}

/// Options for a test: the defaults, but for the scrollbar's column,
/// which would narrow every screen. Its own tests turn it on.
fn options() -> Options {
    Options {
        names: vec![STDIN.to_string()],
        settings: Settings {
            scrollbar: false,
            ..Settings::default()
        },
        start_line: None,
        follow: false,
        screen: None,
        start_search: None,
        clock: Box::new(Instant::now),
        maps: Maps::default(),
        runtime: runtime(),
        write: Box::new(|_, _| Err(std::io::Error::other("no file"))),
        list: Rc::new(|_| Err(std::io::Error::other("no directory"))),
        home: None,
        stdout_tty: true,
        history: History::default(),
    }
}

fn runtime() -> Runtime {
    Runtime {
        copier: Box::new(Clip(Rc::default())),
        wake: Arc::new(|| {}),
        open: None,
        open_cmd: None,
        stop: Box::new(|| {}),
        edit: None,
        suspend: None,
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

/// An app whose input is still being read: `feed` and `done` are its
/// reader.
fn reading(w: usize, h: usize, opts: Options) -> (App<TestTerminal>, Indexer) {
    let mut f = Fill::memory(false);
    f.part();
    let mut a = App::new(TestTerminal::new(w, h), f.buf, GEN, opts);
    a.draw();
    (a, Indexer::new())
}

/// `reading`, with a first line drawn: the hold runs from that draw.
fn reading_drawn(w: usize, h: usize, opts: Options) -> (App<TestTerminal>, Indexer) {
    let (mut a, mut ix) = reading(w, h, opts);
    feed(&mut a, &mut ix, "w\n");
    a.draw();
    (a, ix)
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

/// A `reverse` selection is drawn alone, whatever the text's color:
/// reversed run by run, colored text would read as stripes. Another
/// selection with no background is laid over the text.
#[test]
fn selection_without_a_background() {
    // red, default, reverse-video and a control char, all selected.
    let mut a = app(20, 5, "\x1b[31mr\x1b[md\x1b[7mv\x1b[m\r", options());
    assert_eq!(style(&a, 0, 0).fg, Color::Palette(1), "unselected");
    press(&mut a, "Ctrl+a");
    for (x, name) in ["red", "default", "reverse", "^", "M"]
        .into_iter()
        .enumerate()
    {
        assert_eq!(style(&a, x, 0), SELECTION, "selected {name}");
    }
    a.run_command("color selection underline");
    a.draw();
    let under = Style::default().with(Attrs::UNDERLINE);
    for (x, name, want) in [
        (0, "red", under.fg(Color::Palette(1))),
        (1, "default", under),
        (2, "reverse", under.reverse()),
        (3, "^", under.reverse()),
    ] {
        assert_eq!(style(&a, x, 0), want, "underlined {name}");
    }
}

/// A selection with a background keeps the text's foreground and
/// attributes over it. Text that is reversed or has a background, a
/// control's included, or is too close to the selection's to read,
/// takes the selection's style alone, as all text does under a
/// selection with a foreground.
#[test]
fn selection_keeps_the_text_colors() {
    let text = "\x1b[1;31mr\x1b[md\x1b[7mv\x1b[m\x1b[30;42mb\x1b[m\
                \x1b[38;2;70;70;70mf\x1b[38;2;200;200;200mc\x1b[m\
                \x1b[44mg\x1b[34mh\x1b[m\r";
    let mut opts = options();
    opts.settings.truecolor = false;
    let mut a = app(20, 5, text, opts);
    a.run_command("color selection on 238");
    press(&mut a, "Ctrl+a");
    let sel = Style::default().bg(Color::Palette(238));
    for (x, name, want) in [
        (0, "bold red", sel.fg(Color::Palette(1)).bold()),
        (1, "default", sel),
        (2, "reverse", sel),
        (3, "black on green", sel),
        (4, "faint", sel),
        (5, "clear", sel.fg(Color::Rgb(200, 200, 200))),
        (6, "a background alone", sel),
        (7, "blue on blue", sel),
        (8, "^", sel),
        (9, "M", sel),
    ] {
        assert_eq!(style(&a, x, 0), want, "selected {name}");
    }
    a.run_command("color selection white on 238");
    a.draw();
    let sel = sel.fg(Color::Palette(7));
    assert_eq!(style(&a, 0, 0), sel.bold(), "its own foreground");
    assert_eq!(style(&a, 4, 0), sel);
}

/// One of the palette's first 16 is measured against the selection's
/// background once the terminal has said what it is.
#[test]
fn selection_measures_the_terminal_palette() {
    let text = "\x1b[90mgrey\x1b[m";
    let mut opts = options();
    opts.settings.truecolor = false;
    let mut a = app(20, 5, text, opts);
    a.run_command("color selection on 238");
    press(&mut a, "Ctrl+a");
    let sel = Style::default().bg(Color::Palette(238));
    assert_eq!(style(&a, 0, 0), sel.fg(Color::Palette(8)), "unknown");

    let mut opts = options();
    opts.settings.truecolor = false;
    opts.settings.palette[8] = Some([70, 70, 70]);
    let mut a = app(20, 5, text, opts);
    a.run_command("color selection on 238");
    press(&mut a, "Ctrl+a");
    assert_eq!(style(&a, 0, 0), sel, "too close");
}

/// In 24-bit color, text hard to read on the selection's background is
/// lightened until it reads, its hue kept; text that reads is as it was.
#[test]
fn selection_lifts_faint_text() {
    let mut opts = options();
    opts.settings.truecolor = true;
    let text = "\x1b[38;2;90;60;60mf\x1b[38;2;200;200;200mc\x1b[31mr\
                \x1b[38;5;238mg\x1b[38;5;250mh\x1b[m";
    let mut a = app(20, 5, text, opts);
    a.run_command("color selection on #404040");
    press(&mut a, "Ctrl+a");
    let bg = Color::Rgb(64, 64, 64);
    let got = style(&a, 0, 0);
    let Color::Rgb(r, g, b) = got.fg else {
        panic!("{got:?}")
    };
    assert!(r > g && g == b && g > 60, "lighter, still red: {got:?}");
    assert_eq!(got.bg, bg);
    let sel = Style::default().bg(bg);
    assert_eq!(style(&a, 1, 0), sel.fg(Color::Rgb(200, 200, 200)), "clear");
    assert_eq!(style(&a, 2, 0), sel.fg(Color::Palette(1)), "unknown");
    let grey = style(&a, 3, 0);
    assert!(
        matches!(grey.fg, Color::Rgb(r, g, b) if r == g && g == b && r > 68),
        "a 256-color grey, lighter: {grey:?}"
    );
    assert_eq!(style(&a, 4, 0), sel.fg(Color::Palette(250)), "clear");
}

/// Text in a theme's own selection color reads when selected.
#[test]
fn themes_show_text_in_the_selection_color() {
    let mut colored = 0;
    for name in THEMES {
        let Some(theme) = builtin::theme(name) else {
            continue;
        };
        let bg = theme[Element::Selection].bg;
        let Color::Rgb(r, g, b) = bg else { continue };
        colored += 1;
        let mut opts = options();
        opts.settings.truecolor = true;
        opts.settings.theme = theme;
        let mut a = app(20, 5, &format!("\x1b[38;2;{r};{g};{b}mx"), opts);
        press(&mut a, "Ctrl+a");
        let st = style(&a, 0, 0);
        assert_eq!(st.bg, bg, "{name}");
        let c = st.fg.contrast(bg, &[None; 16]);
        assert!(c >= Some(2.5), "{name}: {c:?}");
    }
    assert_eq!(colored, 7);
}

/// Without 24-bit color, a theme's 24-bit colors are drawn in the
/// nearest of the palette's; the text's own are sent as they came.
#[test]
fn theme_in_the_palette_without_24_bit_color() {
    let mut opts = options();
    opts.settings.truecolor = false;
    let mut a = app(20, 5, "\x1b[38;2;1;2;3mab", opts);
    a.run_command("color selection on #a7cbdc");
    press(&mut a, "Shift+Right");
    let text = Style::default().fg(Color::Rgb(1, 2, 3));
    assert_eq!(style(&a, 0, 0), text.bg(Color::Palette(152)));
    assert_eq!(style(&a, 1, 0), text);
}

/// Text in the selection's own palette color, or on a background close
/// to a selection's foreground, takes the selection's style alone.
#[test]
fn selection_never_matches_the_text() {
    let mut a = app(20, 5, "\x1b[31mr\x1b[37;48;2;250;0;0mw\x1b[m", options());
    a.run_command("color selection on red");
    press(&mut a, "Ctrl+a");
    let red = Color::Palette(1);
    assert_eq!(style(&a, 0, 0), Style::default().bg(red), "red on red");
    a.run_command("color selection #ff0000");
    a.draw();
    let sel = Style::default().fg(Color::Rgb(255, 0, 0));
    assert_eq!(style(&a, 0, 0), sel, "its foreground");
    assert_eq!(style(&a, 1, 0), sel, "on a red background");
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

// Without job control Ctrl+z keeps the terminal.
#[test]
fn ctrl_z_without_job_control() {
    let mut a = app(10, 3, "ab\n", options());
    assert_eq!(press(&mut a, "Ctrl+z"), Flow::Continue);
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
        ..options()
    };
    let mut a = App::new(TestTerminal::new(20, 4), f.buf, GEN, opts);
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

#[test]
fn read_error_in_status() {
    let (mut a, mut ix) = reading(30, 4, options());
    feed(&mut a, &mut ix, "partial");
    done(&mut a, &mut ix, Some("disk on fire"));
    assert_eq!(row(&a, 3), "read error: disk on fire");
    assert_eq!(style(&a, 0, 3), ERROR);
    assert_eq!(row(&a, 0), "partial", "text kept after error");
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

/// `run` returns once the events' sender is gone, as the terminal's is
/// when it closes.
#[test]
fn run_ends_with_screen() {
    let (done_tx, done_rx) = channel();
    thread::spawn(move || {
        let mut a = app(10, 4, "x", options());
        let (tx, rx) = channel::<Event>();
        drop(tx);
        a.run(rx);
        let _ = done_tx.send(());
    });
    done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("run did not return");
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
        a.run(rx);
        let _ = done_tx.send((a.views.shown.buf().decodes(), a.cursor().line));
    });
    let (decodes, line) = done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("run did not return");
    assert_eq!(line, 19, "the view followed");
    assert_eq!(decodes, 1);
}

#[test]
fn highlight_keeps_link() {
    let mut a = app(
        20,
        5,
        "\x1b]8;id=k;http://x\x1b\\a\x1b]8;;\x1b\\a",
        options(),
    );
    press(&mut a, "/ a Enter");
    let link = |a: &App<TestTerminal>, x| {
        a.terminal()
            .cell(x, 0)
            .link
            .clone()
            .map(|l| (l.url.to_string(), l.id.to_string()))
    };
    let linked = Some(("http://x".to_string(), "k".to_string()));
    assert_eq!((style(&a, 0, 0), link(&a, 0)), (CUR_MATCH, linked.clone()));
    assert_eq!((style(&a, 1, 0), link(&a, 1)), (MATCH, None));
    press(&mut a, "Ctrl+a");
    // Each a selected match, underlined.
    let sel = MATCH.with(Attrs::UNDERLINE);
    assert_eq!((style(&a, 0, 0), link(&a, 0)), (sel, linked));
    assert_eq!((style(&a, 1, 0), link(&a, 1)), (sel, None));
}

/// A listed line is drawn in the colors the text shows it in, those it
/// carries in from an earlier line included, though that line is not
/// listed; the pointed one on the selection's background.
#[test]
fn list_keeps_carried_colors() {
    let mut opts = options();
    let blue = Color::Palette(4);
    opts.settings.theme[Element::Selection] = Style::default().bg(blue);
    let mut a = app(20, 4, "\x1b[31mred\nstill red\x1b[0m\nplain\n", opts);
    press(&mut a, "& s t i l l");
    assert_eq!(row(&a, 0), "still red");
    // Past the match, which has its own style.
    let red = Style::default().fg(Color::Palette(1));
    assert_eq!(style(&a, 6, 0), red.bg(blue), "pointed");
    assert_eq!(row(&a, 3), "&still           1/3");
    press(
        &mut a,
        "Backspace Backspace Backspace Backspace Backspace p",
    );
    assert_eq!(row(&a, 0), "plain");
    assert_eq!(style(&a, 1, 0).fg, Color::Default);
}

/// A line listed as its bytes came may leave a color on; a line listed
/// apart from it is drawn in its own. The pointed line, under a
/// selection with no background, is the selection.
#[test]
fn list_resets_after_a_raw_line() {
    let mut a = app(20, 4, "\x1b[31mred a\n\x1b[0mb\nplain a\n", options());
    press(&mut a, "& a Ctrl+n");
    assert_eq!((row(&a, 0), row(&a, 1)), ("red a".into(), "plain a".into()));
    assert_eq!(style(&a, 0, 0).fg, Color::Palette(1));
    assert_eq!(style(&a, 0, 1), SELECTION, "pointed");
    press(&mut a, "Ctrl+p");
    assert_eq!(style(&a, 0, 0), SELECTION, "pointed, though red");
}

/// A line listed apart from the one before it is decoded, and leaves
/// the list's state at a reset; the next listed line, though it follows
/// it in the text, is decoded too, for the color it carries in.
#[test]
fn list_keeps_colors_after_a_skipped_line() {
    let mut a = app(20, 4, "\x1b[31mskip\nmatch one\nmatch two\n", options());
    press(&mut a, "& m a t c h Enter");
    assert_eq!(row(&a, 1), "match two");
    // Past the match, which has its own style.
    assert_eq!(style(&a, 6, 1).fg, Color::Palette(1));
}

/// At a block the index knows the state, so lines go in as their bytes
/// again, after the state.
#[test]
fn list_resyncs_colors_at_a_block() {
    let mut input = String::from("\x1b[31mx\n");
    input.extend(std::iter::repeat_n("y z\n", BLOCK_LINES));
    let mut a = app(20, 4, &input, options());
    press(&mut a, "& y Enter G");
    assert_eq!(row(&a, 1), "y z");
    assert_eq!(style(&a, 2, 1).fg, Color::Palette(1));
}

/// The text's read error shows over the list, and the list ends with it.
#[test]
fn list_keeps_read_error_in_status() {
    let (mut a, mut ix) = reading(30, 4, options());
    feed(&mut a, &mut ix, "partial\n");
    done(&mut a, &mut ix, Some("disk on fire"));
    press(&mut a, "& Enter");
    assert_eq!(row(&a, 0), "partial");
    assert_eq!(row(&a, 3), "read error: disk on fire");
}

/// An unterminated last line keeps the \r it ends with: listed with a
/// newline after it, the two would read as CRLF. The reader delivers
/// that line before it says the input is done, and the list takes it
/// up then.
#[test]
fn list_keeps_a_final_carriage_return() {
    let mut a = app(20, 4, "foo\r", options());
    assert_eq!(row(&a, 0), "foo^M");
    press(&mut a, "& Enter");
    assert_eq!(row(&a, 0), "foo^M");

    let (mut a, mut ix) = reading(20, 4, options());
    feed(&mut a, &mut ix, "skip\nfoo\r");
    press(&mut a, "& f o o");
    done(&mut a, &mut ix, None);
    assert_eq!(row(&a, 0), "foo^M");
    assert_eq!(row(&a, 3), "&foo             1/2");
}

/// A block the file no longer holds lists as empty lines, not as the
/// bytes of the block read before it: colored, where the first block
/// goes in as its bytes, and raw, where every block does.
#[test]
fn list_does_not_reuse_a_block_it_could_not_read() {
    for style in [ViewStyle::Color, ViewStyle::Raw] {
        let text: String = (0..2 * BLOCK_LINES)
            .map(|i| format!("line {i}\n"))
            .collect();
        let path = temp(text.as_bytes());
        let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
        f.part();
        f.write(text.as_bytes());
        f.finish(None);
        let mut opts = options();
        opts.settings.view_style = style;
        let mut a = App::new(TestTerminal::new(30, 4), f.buf, GEN, opts);
        a.draw();
        let cut = text.find(&format!("line {BLOCK_LINES}\n")).unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(cut as u64)
            .unwrap();
        press(&mut a, "& Enter G");
        assert_eq!(row(&a, 2), "", "{style}: the last listed line");
        assert_eq!(row(&a, 3), "read error: input truncated", "{style}");
        press(&mut a, "g");
        assert_eq!(row(&a, 0), "line 0", "{style}");
    }
}

/// A \r a line ends with, after the one the input's \r\n lost, stays:
/// listed with a \n after it, the two would read as \r\n again.
#[test]
fn list_keeps_a_carriage_return_a_line_ends_with() {
    let mut a = app(20, 4, "skip\nfoo\r\r\n", options());
    assert_eq!(row(&a, 1), "foo^M");
    press(&mut a, "& f o o Enter");
    assert_eq!(row(&a, 0), "foo^M");
}

#[test]
fn match_style_is_constant() {
    // red, default and reverse-video text, all matched.
    let mut a = app(20, 5, "\x1b[31mo\x1b[mo\x1b[7mo\x1b[m", options());
    press(&mut a, "/ o Enter");
    for (x, name) in ["red", "default", "reverse"].into_iter().enumerate() {
        // Each o is a match, and the cursor's is drawn apart.
        for cx in 0..3 {
            let want = if x == cx { CUR_MATCH } else { MATCH };
            assert_eq!(style(&a, x, 0), want, "cursor on {cx}: matched {name}");
            press(&mut a, "n");
        }
    }
}

/// A selected match keeps its style, underlined. In 24-bit color its
/// background is mixed two parts to one of the selection's instead,
/// where both are known.
#[test]
fn selected_match_shows() {
    let mut opts = options();
    opts.settings.truecolor = true;
    let mut a = app(20, 5, "\x1b[31mo\x1b[mo x", opts);
    press(&mut a, "/ o Enter g Shift+Right Shift+Right");
    let under = Attrs::UNDERLINE;
    for x in 0..2 {
        assert_eq!(style(&a, x, 0), MATCH.with(under), "o {x}");
    }
    // Back from the second o over the first, the cursor on it.
    press(&mut a, "Esc Left Shift+Left");
    assert_eq!(style(&a, 0, 0), CUR_MATCH.with(under));
    assert_eq!(style(&a, 1, 0), MATCH, "not selected");

    a.run_command("color selection on #404040");
    a.run_command("color match black on #e0c000");
    a.run_command("color current_match white on #c040c0 bold");
    a.draw();
    let cur = Style::default().fg(Color::Palette(7)).bold();
    assert_eq!(style(&a, 0, 0), cur.bg(Color::Rgb(149, 64, 149)));
    // The second o alone, the cursor past it.
    press(&mut a, "Shift+Right Shift+Right");
    let m = Style::default().fg(Color::Palette(0));
    assert_eq!(style(&a, 1, 0), m.bg(Color::Rgb(170, 149, 21)));

    a.run_command("color selection on blue");
    a.draw();
    let m = m.bg(Color::Rgb(224, 192, 0));
    assert_eq!(style(&a, 1, 0), m.with(under), "a palette blue, unknown");

    // A mix that would hide the match's text, or change nothing.
    a.run_command("color selection on #ffffff");
    a.run_command("color match #555555 on #000000");
    a.draw();
    let m: Style = "#555555 on #000000".parse().unwrap();
    assert_eq!(style(&a, 1, 0), m.with(under), "its text hidden");
    a.run_command("color selection on #000000");
    a.draw();
    assert_eq!(style(&a, 1, 0), m.with(under), "the same background");
    // A match already underlined is reversed.
    a.run_command("color selection reverse");
    a.run_command("color match underline");
    a.draw();
    let m = Style::default().with(under);
    assert_eq!(style(&a, 1, 0), m.reverse(), "underlined already");
    a.run_command("color match reverse underline bold");
    a.draw();
    let m = Style::default().reverse().bold();
    assert_eq!(style(&a, 1, 0), m, "each attribute already");
    // One color under two names.
    a.run_command("color selection on 196");
    a.run_command("color match black on 196");
    a.draw();
    let m: Style = "black on 196".parse().unwrap();
    assert_eq!(style(&a, 1, 0), m.with(under), "the same background");
}

/// A theme with element `i` of `Element::ALL` in palette color 100 + i.
fn numbered_theme() -> Theme {
    let mut t = Theme::default();
    for (i, e) in Element::ALL.into_iter().enumerate() {
        t[e] = Style::default().fg(Color::Palette(100 + i as u8));
    }
    t
}

fn themed() -> Options {
    let mut opts = options();
    opts.settings.theme = numbered_theme();
    opts
}

/// Each element is drawn in the theme's style for it.
#[test]
fn theme_styles_each_element() {
    let t = numbered_theme();
    let mut a = app(20, 5, "ab\rc\nab", themed());
    assert_eq!(style(&a, 2, 0), t[Element::Control]);
    assert_eq!(style(&a, 0, 2), t[Element::Guide], "~");
    assert_eq!(style(&a, 0, 4), t[Element::Status]);
    press(&mut a, "/ a Enter");
    assert_eq!(style(&a, 0, 0), t[Element::CurrentMatch]);
    assert_eq!(style(&a, 0, 1), t[Element::Match]);
    press(&mut a, "n n");
    assert_eq!(style(&a, 0, 4), t[Element::Note], "search wrapped");
    press(&mut a, "x");
    assert_eq!(style(&a, 0, 4), t[Element::Error], "not bound");
    press(&mut a, "Shift+Right");
    let selected_match = t[Element::Match].with(Attrs::UNDERLINE);
    assert_eq!(style(&a, 0, 0), selected_match);
    press(&mut a, "Esc s");
    let hint = (0..20).any(|x| (0..2).any(|y| style(&a, x, y) == t[Element::Hint]));
    assert!(hint, "a hint label");
    press(&mut a, "Esc");
    // The prompt row is plain; the value Tab fills in is in the status
    // style.
    press(&mut a, ": w r a p Space Tab");
    assert_eq!(row(&a, 4), ":wrap no   no  yes");
    assert_eq!(style(&a, 0, 4), Style::default(), "the prompt row");
    assert_eq!(style(&a, 11, 4), t[Element::Status], "the filled value");
    assert_eq!(style(&a, 15, 4), Style::default(), "the others");

    let mut opts = themed();
    opts.settings.mode = crate::view::layout::Mode::NoWrap;
    opts.settings.edge_markers = true;
    let a = app(4, 3, "abcdef", opts);
    assert_eq!(style(&a, 3, 0), t[Element::EdgeMarker]);

    let mut opts = themed();
    opts.settings.line_numbers = true;
    let a = app(4, 3, "ab", opts);
    assert_eq!(style(&a, 0, 0), t[Element::LineNumber]);
    assert_eq!(style(&a, 2, 0), Style::default());
}

/// Help's keys are in the help_key style and its rules in the
/// separators', whatever the view style; the docs are plain.
#[test]
fn theme_styles_help_keys() {
    let t = numbered_theme();
    for view_style in [ViewStyle::Color, ViewStyle::Plain] {
        let mut opts = themed();
        opts.settings.view_style = view_style;
        let mut a = app(60, 19, "abc", opts);
        press(&mut a, "h");
        assert!(row(&a, 4).starts_with("  h "), "{:?}", row(&a, 4));
        assert_eq!(style(&a, 2, 4), t[Element::HelpKey], "{view_style:?}");
        assert_eq!(style(&a, 42, 4), Style::default(), "{view_style:?}");
        assert!(row(&a, 17).starts_with(" ━━"), "{:?}", row(&a, 17));
        assert_eq!(style(&a, 1, 17), t[Element::Separator], "{view_style:?}");
    }
}

/// A shine sweeps the about page's logo along its / diagonals, one a
/// frame, bold in the terminal's foreground in its middle and in the
/// logo's color either side; between sweeps the loop sleeps until the
/// next, and once the page is left, for good.
/// The changelog's commit hashes on the about page are underlined and
/// open their commits.
#[test]
fn about_changelog_links() {
    let mut a = app(80, 12, "abc", options());
    a.run_command("about");
    press(&mut a, "G");
    a.draw();
    assert_eq!(row(&a, 2), "  - Terminal.app support (e88ef47)");
    let url = |x| {
        a.terminal()
            .cell(x, 2)
            .link
            .as_ref()
            .map(|l| l.url.to_string())
    };
    assert_eq!(
        url(26).as_deref(),
        Some("https://github.com/dlh/vedi/commit/e88ef47")
    );
    assert_eq!(url(25), None);
    assert_eq!(style(&a, 26, 2), Style::default().with(Attrs::UNDERLINE));
    assert_eq!(style(&a, 25, 2), Style::default());
}

/// The project's page on the about page is underlined and opens.
#[test]
fn about_page_link() {
    let mut a = app(80, 15, "abc", options());
    a.run_command("about");
    a.draw();
    assert_eq!(row(&a, 10).trim(), "https://github.com/dlh/vedi");
    let url = |x| {
        a.terminal()
            .cell(x, 10)
            .link
            .as_ref()
            .map(|l| l.url.to_string())
    };
    assert_eq!(url(26).as_deref(), Some("https://github.com/dlh/vedi"));
    assert_eq!(url(52).as_deref(), Some("https://github.com/dlh/vedi"));
    assert_eq!(url(25), None);
    assert_eq!(url(53), None);
    assert_eq!(style(&a, 26, 10), Style::default().with(Attrs::UNDERLINE));
    assert_eq!(style(&a, 25, 10), Style::default());
}

#[test]
fn about_logo_shines() {
    let (opts, now) = clocked();
    let t0 = now.get();
    let frame = Duration::from_millis(40);
    let logo = Theme::default()[Element::Separator];
    let mut a = app(80, 16, "abc", opts);
    a.run_command("about");
    a.draw();
    // The logo's top-left cell is on its first diagonal, which the
    // band's edge reaches first.
    assert_eq!(style(&a, 26, 1), logo.bold());
    assert_eq!(style(&a, 30, 1), logo);
    assert_eq!(a.deadline(), Some(t0 + frame));
    now.set(t0 + 2 * frame);
    a.handle(Event::Tick);
    a.draw();
    assert_eq!(style(&a, 26, 1), Style::default().bold());
    // 39 frames cross the logo's 33 diagonals with the band's 3 either
    // side; 40 more pause.
    now.set(t0 + 39 * frame);
    a.handle(Event::Tick);
    a.draw();
    assert_eq!(style(&a, 26, 1), logo);
    assert_eq!(style(&a, 53, 6), logo);
    assert_eq!(a.deadline(), Some(t0 + 79 * frame));
    press(&mut a, "q");
    assert_eq!(a.deadline(), None);
}

/// The shine keeps to the logo's place on the page: with the logo in
/// the text's style, the page and license lines keep theirs through a
/// sweep.
#[test]
fn about_shine_keeps_to_the_logo() {
    let (mut opts, now) = clocked();
    opts.settings.theme[Element::Separator] = Style::default();
    let t0 = now.get();
    let mut a = app(80, 16, "abc", opts);
    a.run_command("about");
    for f in 0..39 {
        now.set(t0 + f * Duration::from_millis(40));
        a.handle(Event::Tick);
        a.draw();
        for (y, x) in (10..15).flat_map(|y| (0..80).map(move |x| (y, x))) {
            let want = if y == 10 && (26..53).contains(&x) {
                Style::default().with(Attrs::UNDERLINE)
            } else {
                Style::default()
            };
            assert_eq!(style(&a, x, y), want, "frame {f}, ({x}, {y})");
        }
    }
    assert_eq!(style(&a, 26, 1), Style::default());
    now.set(t0 + 2 * Duration::from_millis(40));
    a.handle(Event::Tick);
    a.draw();
    assert_eq!(style(&a, 26, 1), Style::default().bold());
}

/// A built-in theme's color line draws its element in the style it
/// sets, and nothing else on the line.
#[test]
fn builtins_swatch() {
    let mut a = app(80, 24, "abc", options());
    a.run_command("configs dracula");
    a.draw();
    assert_eq!(row(&a, 6), "color selection       on #44475a");
    let selection: Style = "on #44475a".parse().unwrap();
    for x in 0..40 {
        let st = if (6..15).contains(&x) {
            selection
        } else {
            Style::default()
        };
        assert_eq!(style(&a, x, 6), st, "column {x}");
    }
}

/// `:configs theme default` shows the mixed colors, when known, above
/// the preset styles, and draws in the mixed ones, ignoring the theme
/// and color lines.
#[test]
fn builtins_default_theme_mixed() {
    let mut opts = options();
    let mut mixed = Theme::default();
    mixed[Element::Selection] = "#101010 on #e0e0e0".parse().unwrap();
    mixed[Element::Status] = "#202020 on #d0d0d0".parse().unwrap();
    opts.settings.set_mixed(Some(mixed));
    opts.settings.theme[Element::Status] = "red".parse().unwrap();
    let mut a = app(80, 40, "abc", opts);
    a.run_command("configs theme default");
    a.draw();
    assert_eq!(
        row(&a, 4),
        "# Alternatives: copy one block; with both, the last wins."
    );
    assert_eq!(row(&a, 6), "# default_colors mixed");
    assert_eq!(row(&a, 8), "# The default. From this terminal's colors.");
    assert_eq!(row(&a, 10), "color selection       #101010 on #e0e0e0");
    assert_eq!(row(&a, 33), "# default_colors palette");
    assert_eq!(row(&a, 35), "# Preset styles in the 16 ANSI colors.");
    assert_eq!(row(&a, 37), "color selection       reverse");
    assert_eq!(style(&a, 0, 39), mixed[Element::Status]);
    a.run_command("default_colors palette");
    press(&mut a, "[ ]");
    a.draw();
    assert_eq!(style(&a, 0, 39), Theme::default()[Element::Status]);
}

/// vedi draws in a theme while it is shown, and in the user's colors
/// once it closes. :theme sets one for the run; :theme default undoes
/// it.
#[test]
fn builtins_theme_is_drawn_in() {
    let mut a = app(80, 24, "abc", options());
    a.run_command("configs nord");
    a.draw();
    assert_eq!(row(&a, 0), "theme nord");
    let nord = |s: &str| -> Style { s.parse().unwrap() };
    assert_eq!(style(&a, 0, 2), nord("#81a1c1"));
    assert_eq!(style(&a, 0, 23), nord("#d8dee9 on #3b4252"));
    press(&mut a, "q");
    a.draw();
    assert_eq!(style(&a, 0, 23), Style::default().reverse());
    a.run_command("theme nord");
    a.draw();
    assert_eq!(style(&a, 0, 23), nord("#d8dee9 on #3b4252"));
    a.run_command("theme default");
    a.draw();
    assert_eq!(style(&a, 0, 23), Style::default().reverse());
}

/// A control character's style is drawn over the text's: its colors
/// where it sets them, and both attributes.
#[test]
fn control_style_over_the_text() {
    let mut a = app(20, 5, "\x1b[31;1m\rc", options());
    let red = Style::default().fg(Color::Palette(1)).bold();
    assert_eq!(style(&a, 0, 0), red.reverse());
    a.run_command("color control underline on blue");
    a.draw();
    let want = red.bg(Color::Palette(4)).with(Attrs::UNDERLINE);
    assert_eq!(style(&a, 0, 0), want);
}

#[test]
fn theme_styles_separators() {
    let t = numbered_theme();
    let mut f = Fill::memory(false);
    f.part();
    f.write(b"a\n");
    f.part();
    f.write(b"b\n");
    f.finish(None);
    let opts = Options {
        names: vec!["a.txt".into(), "b.txt".into()],
        ..themed()
    };
    let mut a = App::new(TestTerminal::new(20, 4), f.buf, GEN, opts);
    a.draw();
    assert_eq!(style(&a, 0, 0), t[Element::Separator]);
    assert_eq!(style(&a, 3, 0), t[Element::SeparatorName]);
}

/// The scrollbar's thumb and track take their own styles; the thumb
/// held takes its held style.
#[test]
fn theme_styles_scrollbar() {
    let t = numbered_theme();
    let mut opts = themed();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n", opts);
    press(&mut a, "PgDn");
    assert_eq!(row(&a, 0), format!("4{}▌", " ".repeat(18)));
    assert_eq!(style(&a, 19, 1), t[Element::ScrollbarThumb]);
    assert_eq!(style(&a, 19, 2), t[Element::ScrollbarTrack]);
    mouse(&mut a, MouseKind::Press, 19, 1);
    assert_eq!(style(&a, 19, 1), t[Element::ScrollbarThumbHeld]);
    mouse(&mut a, MouseKind::Release, 19, 1);
    assert_eq!(style(&a, 19, 1), t[Element::ScrollbarThumb]);
}

/// A search's dot on the scrollbar takes scrollbar_match's color: as
/// the glyph's, or as the cell's background on a thumb that reverses
/// the colors, where it would otherwise color the cell.
#[test]
fn theme_styles_scrollbar_match() {
    let text = "x\n2\n3\n4\nx\n6\n7\n8\nx\n10\n";
    let t = numbered_theme();
    let mut opts = themed();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "/ x Enter g");
    let m = t[Element::ScrollbarMatch];
    assert_eq!(style(&a, 19, 1), m, "thumb");
    assert_eq!(style(&a, 19, 2), m, "track");
    let mut opts = options();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "/ x Enter g");
    let yellow = Color::Palette(11);
    assert_eq!(style(&a, 19, 1), Style::default().bg(yellow).reverse());
    assert_eq!(
        style(&a, 19, 2),
        Style::default().fg(yellow).bg(Color::Palette(8))
    );
}

/// A mark's pointer on the scrollbar takes scrollbar_mark's color over
/// a search's dot on its row, as scrollbar_match's takes the thumb.
#[test]
fn theme_styles_scrollbar_mark() {
    let text = "x\n2\n3\n4\nx\n6\n7\n8\nx\n10\n";
    let t = numbered_theme();
    let mut opts = themed();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "j j j j m a G k m b / x Enter g");
    let m = t[Element::ScrollbarMark];
    assert_eq!(style(&a, 19, 1), m, "thumb");
    assert_eq!(style(&a, 19, 2), m, "track");
    let mut opts = options();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "j j j j m a G k m b / x Enter g");
    let cyan = Color::Palette(14);
    assert_eq!(style(&a, 19, 1), Style::default().bg(cyan).reverse());
    assert_eq!(
        style(&a, 19, 2),
        Style::default().fg(cyan).bg(Color::Palette(8))
    );
}

/// A mark on the cursor's line takes scrollbar_cursor_mark's style
/// whole, over the thumb, ahead of another on its row.
#[test]
fn theme_styles_scrollbar_cursor_line_mark() {
    let t = numbered_theme();
    let mut opts = themed();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n", opts);
    press(&mut a, "j m b k m a");
    assert_eq!(row(&a, 0), format!("1{}a", " ".repeat(18)));
    assert_eq!(style(&a, 19, 0), t[Element::ScrollbarCursorMark]);
    press(&mut a, "j");
    assert_eq!(row(&a, 0), format!("1{}b", " ".repeat(18)));
}

/// The scrollbar's ▌ for a cursor off screen takes
/// scrollbar_cursor's color, as the cell's background on a thumb that
/// reverses the colors.
#[test]
fn theme_styles_scrollbar_cursor() {
    let text = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n";
    let t = numbered_theme();
    let mut opts = themed();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "PgDn");
    assert_eq!(row(&a, 0), format!("4{}▌", " ".repeat(18)));
    assert_eq!(style(&a, 19, 0), t[Element::ScrollbarCursor]);
    let mut opts = options();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "PgDn");
    let magenta = Color::Palette(13);
    assert_eq!(style(&a, 19, 0), Style::default().bg(magenta).reverse());
}

/// A mark's letter on the row of a cursor off screen takes
/// scrollbar_cursor_mark's style whole, in place of the ▌.
#[test]
fn theme_styles_scrollbar_cursor_mark() {
    let text = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n";
    let t = numbered_theme();
    let mut opts = themed();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "m a PgDn");
    assert_eq!(row(&a, 0), format!("4{}a", " ".repeat(18)));
    assert_eq!(style(&a, 19, 0), t[Element::ScrollbarCursorMark]);
    let mut opts = options();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "m a PgDn");
    let magenta = Color::Palette(13);
    assert_eq!(
        style(&a, 19, 0),
        Style::default().fg(Color::Palette(0)).bg(magenta).bold()
    );
}

/// The scrollbar's ▌ on a row the selection covers, the cursor's
/// apart, takes scrollbar_selection's color; a mark's letter there
/// keeps scrollbar_mark's.
#[test]
fn theme_styles_scrollbar_selection() {
    let text = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n";
    let t = numbered_theme();
    let mut opts = themed();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "J J J J J J J J J");
    assert_eq!(row(&a, 0), format!("8{}▌", " ".repeat(18)));
    assert_eq!(style(&a, 19, 0), t[Element::ScrollbarSelection]);
    assert_eq!(style(&a, 19, 2), t[Element::ScrollbarCursor]);
    let mut opts = themed();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "m a J J J J J J J J J");
    assert_eq!(row(&a, 0), format!("8{}a", " ".repeat(18)));
    assert_eq!(style(&a, 19, 0), t[Element::ScrollbarMark]);
}

/// The rule under pinned lines takes the separators' style.
#[test]
fn theme_styles_pin_rule() {
    let t = numbered_theme();
    let mut opts = themed();
    opts.settings.pin_lines = 1;
    let mut a = app(20, 4, "h\n1\n2\n3\n4\n", opts);
    press(&mut a, "PgDn");
    assert_eq!(row(&a, 1), "━".repeat(20));
    for x in [0, 19] {
        assert_eq!(style(&a, x, 1), t[Element::Separator], "cell {x}");
    }
}

/// :color changes an element's style for the rest of the run.
#[test]
fn color_at_the_prompt() {
    let mut a = app(20, 5, "ab", options());
    press(&mut a, "Shift+Right");
    assert_eq!(style(&a, 0, 0), SELECTION);
    a.run_command("color selection on #102030");
    a.draw();
    assert_eq!(style(&a, 0, 0), Style::default().bg(Color::Rgb(16, 32, 48)));
    let flow = a.run_command("color selection on 300");
    a.say(flow);
    assert_eq!(a.status, error("unknown color \"300\""));
}

fn mouse(a: &mut App<TestTerminal>, kind: MouseKind, x: usize, y: usize) {
    a.handle(Event::Mouse(Mouse {
        kind,
        x,
        y,
        shift: false,
    }));
    a.draw();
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
    let open = Box::new(move |generation, argvs: &[Option<Vec<String>>]| {
        if l.get() > 0 {
            l.set(l.get() - 1);
            return Err(io::Error::other("boom"));
        }
        g.borrow_mut().push((generation, argvs.to_vec()));
        Ok(Buffer::new(Storage::Memory(Vec::new()), false))
    });
    (open, gens)
}

/// Ends reload `i` with `text`, as its reader would.
fn finish_reload(a: &mut App<TestTerminal>, gens: &Gens, i: usize, text: &str) {
    end_reload(a, gens, i, text, None);
}

/// `finish_reload`, with the error the read ended in.
fn end_reload(a: &mut App<TestTerminal>, gens: &Gens, i: usize, text: &str, err: Option<&str>) {
    let g = gens.borrow()[i].0;
    let mut ix = Indexer::new();
    let data = |chunk: Option<&str>, indexed| Progress::Data {
        chunk: chunk.map(|c| Arc::from(c.as_bytes())),
        indexed,
    };
    a.handle(Event::Progress(g, Progress::Part { offset: 0 }));
    a.handle(Event::Progress(
        g,
        data(Some(text), ix.feed(text.as_bytes())),
    ));
    a.handle(Event::Progress(g, data(None, ix.finish())));
    a.handle(Event::Progress(g, finished(err)));
    a.draw();
}

fn argv(cmd: &str) -> Option<Vec<String>> {
    Some(cmd.split(' ').map(String::from).collect())
}

fn open_cmd_options(open: Opener) -> Options {
    let mut opts = with_opener(open);
    opts.names = vec!["a.md".into()];
    opts.runtime.open_cmd = Some(Box::new(|name: &str| {
        let cmds: &[&str] = match name.rsplit('.').next() {
            Some("md") => &["mdcat", "bat"],
            Some("txt") => &["cat"],
            _ => &[],
        };
        cmds.iter()
            .map(|c| vec![c.to_string(), name.into()])
            .collect()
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
    v.change_text(|b| *b = two_parts());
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
    v.change_text(|b| *b = f.buf);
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

// A copier that takes time reports on `Event::Copied`, which its done
// wakes the loop for; keys meanwhile are handled.
#[test]
fn copy_reports_when_the_copier_is_done() {
    let done = Rc::new(RefCell::new(Vec::new()));
    let woke = Arc::new(AtomicUsize::new(0));
    let mut opts = options();
    opts.runtime.copier = Box::new(Slow(Rc::clone(&done)));
    let w = Arc::clone(&woke);
    opts.runtime.wake = Arc::new(move || {
        w.fetch_add(1, Ordering::SeqCst);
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
    assert_eq!(woke.load(Ordering::SeqCst), 1);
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

/// An app over "ab\ncd\n" whose Enter copies and quits, its copier
/// holding each result for the test to give.
fn copy_and_quit_app(done: &Rc<RefCell<Vec<Done>>>) -> App<TestTerminal> {
    let mut opts = options();
    opts.runtime.copier = Box::new(Slow(Rc::clone(done)));
    opts.maps = config::parse("t", "map Enter copy_and_quit").unwrap().maps;
    app(20, 3, "ab\ncd\n", opts)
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
