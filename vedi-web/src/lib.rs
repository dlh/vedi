//! vedi for a web page: the app over a grid of cells the page draws,
//! given its keys and clicks by the page's script.

// The page calls in by name and passes text as a pointer and a length.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::fmt::Write as _;
use std::io;
use std::sync::Arc;

use vedi::app::{App, Copier, Done, Event, Flow, Idle, Mouse, MouseKind, Page, Runtime, StartPage};
use vedi::cli;
use vedi::input::config;
use vedi::input::key::Key;
use vedi::sys::proc::Killer;
use vedi::text::buffer::{Buffer, Progress, Storage};
use vedi::text::index::Indexer;
use vedi::view::screen::{Cell, Terminal};
use vedi::view::style::{Attrs, Color, Style};

struct Web {
    w: usize,
    h: usize,
    cells: Vec<Cell>,
    cursor: Option<(usize, usize)>,
}

impl Web {
    fn new(w: usize, h: usize) -> Web {
        Web {
            w,
            h,
            cells: vec![Cell::blank(); w * h],
            cursor: None,
        }
    }

    fn resize(&mut self, w: usize, h: usize) {
        *self = Web::new(w, h);
    }
}

impl Terminal for Web {
    fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    fn draw(&mut self, cells: &mut dyn Iterator<Item = (usize, usize, &Cell)>) {
        for (x, y, c) in cells {
            if x < self.w && y < self.h {
                self.cells[y * self.w + x].clone_from(c);
            }
        }
    }

    fn set_cursor(&mut self, at: Option<(usize, usize)>) {
        self.cursor = at;
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn write_raw(&mut self, _: &[u8]) {}

    // Nothing is handed over: what runs meanwhile only leaves a note
    // for the page.
    fn suspend(&mut self, run: &dyn Fn()) {
        run();
    }
}

thread_local! {
    /// The last app is on screen. Each page keeps the one it opened
    /// over, so quitting returns to the same place.
    static APPS: RefCell<Vec<App<Web>>> = const { RefCell::new(Vec::new()) };
    /// Pages opened later start from the original config, even after
    /// a setting changed in the app beneath them.
    static CONF: RefCell<String> = const { RefCell::new(String::new()) };
    /// A new page must wait until the turn releases its borrow of APPS.
    static PAGE_ASKED: std::cell::Cell<Option<StartPage>> = const { std::cell::Cell::new(None) };
    /// The link `o` asked the page to open.
    static LINK: RefCell<Option<String>> = const { RefCell::new(None) };
    static OUT: RefCell<String> = const { RefCell::new(String::new()) };
    static CLIP: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The copy the page is writing: its number, how deep in `APPS` the
    /// app that made it is, and what tells that app how it went.
    static WRITING: RefCell<Option<(u32, usize, Done)>> = const { RefCell::new(None) };
    /// How deep in `APPS` the app on show is: an app cannot ask while it
    /// is borrowed for its turn.
    static DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static COPIES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// The inputs given for the next `vedi_open`: each one's name and text.
    static INPUTS: RefCell<Vec<(String, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
}

struct Clip;

/// The page writes the clipboard, and a browser may refuse it: the
/// result waits for `vedi_copy_done`, which names the copy by its
/// number, since an earlier copy's write may end after a later one began.
impl Copier for Clip {
    fn copy(&mut self, text: &str, done: Done) -> Option<Killer> {
        CLIP.with(|c| *c.borrow_mut() = Some(text.to_string()));
        let id = COPIES.with(|n| {
            n.set(n.get().wrapping_add(1).max(1));
            n.get()
        });
        WRITING.with(|w| *w.borrow_mut() = Some((id, DEPTH.get(), done)));
        None
    }
}

/// Each text as an input of one buffer, read in full.
fn buffer(texts: &[&[u8]]) -> Buffer {
    let mut buf = Buffer::new(Storage::Pieces(Vec::new()), false);
    let mut ix = Indexer::new();
    let feed = |buf: &mut Buffer, ix: &mut Indexer, text: &[u8]| {
        buf.apply(Progress::Data {
            chunk: Some(Arc::from(text)),
            indexed: ix.feed(text),
        });
    };
    let mut open = false;
    for text in texts {
        // A text that ends mid-line is given its newline, as files
        // are: the next starts a line of its own.
        if open {
            feed(&mut buf, &mut ix, b"\n");
        }
        buf.apply(Progress::Part {
            offset: ix.offset(),
        });
        feed(&mut buf, &mut ix, text);
        open = text.last().is_some_and(|b| *b != b'\n');
    }
    // An empty text after the last line leaves the newline before it.
    let trailing_newline = !open && ix.offset() > 0;
    let indexed = ix.finish();
    buf.apply(Progress::Data {
        chunk: None,
        indexed,
    });
    buf.apply(Progress::Done {
        err: None,
        trailing_newline,
    });
    buf
}

fn with<R>(f: impl FnOnce(&mut App<Web>) -> R) -> Option<R> {
    APPS.with(|a| a.borrow_mut().last_mut().map(f))
}

/// Returns 1 when the last app quits or `exit` leaves all pages.
fn turn(ev: Event) -> u32 {
    let quit = with(|app| app.turn(ev, || None) == Flow::Quit).unwrap_or(false);
    if let Some(page) = PAGE_ASKED.take() {
        let (cols, rows) = with(|app| app.terminal().size()).unwrap_or((80, 24));
        let conf = CONF.with(|c| c.borrow().clone());
        let child = app(&conf, cols, rows, Vec::new(), page);
        APPS.with(|a| a.borrow_mut().push(child));
        DEPTH.set(DEPTH.get() + 1);
        return 0;
    }
    if !quit {
        return 0;
    }
    let under = APPS.with(|a| {
        let mut apps = a.borrow_mut();
        let exited = apps.last().is_some_and(App::exited);
        (apps.len() > 1 && !exited).then(|| {
            let child = apps.pop().expect("more than one");
            DEPTH.set(apps.len() - 1);
            child.terminal().size()
        })
    });
    let Some((cols, rows)) = under else {
        return 1;
    };
    // The screen may have been resized over the child page.
    with(|app| {
        if app.terminal().size() != (cols, rows) {
            app.terminal_mut().resize(cols, rows);
            app.turn(Event::Resize(cols, rows), || None);
        }
        app.draw();
    });
    0
}

fn bytes<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    // SAFETY: the page writes len bytes at ptr, which alloc gave it.
    unsafe { std::slice::from_raw_parts(ptr, len) }
}

/// Room for len bytes of text the page then passes in; `vedi_free`
/// takes it back.
#[unsafe(no_mangle)]
pub extern "C" fn vedi_alloc(len: usize) -> *mut u8 {
    Box::leak(vec![0u8; len].into_boxed_slice()).as_mut_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn vedi_free(ptr: *mut u8, len: usize) {
    // SAFETY: ptr and len are what alloc gave and was asked for.
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) });
}

/// An input for the next `vedi_open`, after those already given. The
/// status line calls it name, or with none takes it for stdin.
#[unsafe(no_mangle)]
pub extern "C" fn vedi_input(text: *const u8, text_len: usize, name: *const u8, name_len: usize) {
    let name = String::from_utf8_lossy(bytes(name, name_len)).into_owned();
    INPUTS.with(|i| i.borrow_mut().push((name, bytes(text, text_len).to_vec())));
}

/// An app on a screen of cols by rows, with a config: over `inputs`, each
/// a name and its text, or on what `start` says.
fn app(
    conf: &str,
    cols: usize,
    rows: usize,
    inputs: Vec<(String, Vec<u8>)>,
    start: StartPage,
) -> App<Web> {
    let (cfg, err) = match config::parse("web", conf) {
        Ok(c) => (c, None),
        Err(e) => (config::Config::default(), Some(e.to_string())),
    };
    let (opts, _) = cli::parse(&[], "").expect("no flags");
    let runtime = Runtime {
        copier: Box::new(Clip),
        copied: Arc::new(|| {}),
        open: None,
        open_cmd: None,
        slice: None,
        edit: None,
        read_page: Some(Box::new(|page| {
            PAGE_ASKED.set(Some(match page {
                Page::Docs => StartPage::Docs,
                Page::Tutorial => StartPage::Tutorial,
            }));
            Ok(false)
        })),
        open_link: Some(Box::new(|url| {
            LINK.with(|l| *l.borrow_mut() = Some(url.to_string()));
            Ok(())
        })),
        in_page: true,
        stop: Box::new(|| {}),
        suspend: None,
        workers: None,
        budget: Some(vedi::app::SEARCH_FOR),
    };
    let mut o = opts.app(&[], &cfg, runtime);
    o.secure = true;
    o.start = start;
    // Unnamed, it is text piped in.
    o.stdin = inputs.iter().map(|(name, _)| name.is_empty()).collect();
    let texts: Vec<&[u8]> = inputs.iter().map(|(_, text)| &text[..]).collect();
    let buf = buffer(&texts);
    o.names = (inputs.iter())
        .map(|(name, _)| match name.as_str() {
            "" => vedi::app::STDIN.to_string(),
            name => name.to_string(),
        })
        .collect();
    let mut app = App::new(Web::new(cols, rows), buf, 0, o);
    if let Some(e) = err {
        app.warn(e);
    }
    app.draw();
    app
}

/// Opens `start`, alone on the page, and keeps the config for later pages.
fn open(conf: *const u8, conf_len: usize, cols: usize, rows: usize, start: StartPage) {
    let conf = String::from_utf8_lossy(bytes(conf, conf_len)).into_owned();
    let inputs = INPUTS.with(|i| std::mem::take(&mut *i.borrow_mut()));
    let app = app(&conf, cols, rows, inputs, start);
    CONF.with(|c| *c.borrow_mut() = conf);
    PAGE_ASKED.set(None);
    LINK.with(|l| *l.borrow_mut() = None);
    APPS.with(|a| *a.borrow_mut() = vec![app]);
    DEPTH.set(0);
}

/// Opens the inputs given since the last open, one after another, with a
/// config, on a screen of cols by rows.
#[unsafe(no_mangle)]
pub extern "C" fn vedi_open(conf: *const u8, conf_len: usize, cols: usize, rows: usize) {
    open(conf, conf_len, cols, rows, StartPage::Text);
}

/// Opens vedi's docs, as `vedi --docs` does, in place of any input.
#[unsafe(no_mangle)]
pub extern "C" fn vedi_open_docs(conf: *const u8, conf_len: usize, cols: usize, rows: usize) {
    INPUTS.with(|i| i.borrow_mut().clear());
    open(conf, conf_len, cols, rows, StartPage::Docs);
}

/// Starts the tutorial on its sample inputs.
#[unsafe(no_mangle)]
pub extern "C" fn vedi_open_tutorial(conf: *const u8, conf_len: usize, cols: usize, rows: usize) {
    INPUTS.with(|i| i.borrow_mut().clear());
    open(conf, conf_len, cols, rows, StartPage::Tutorial);
}

/// A key by its name in the config file's spelling, as Shift+Down, and
/// the text it typed if a modifier was held: Option+r on a Mac is Alt+r
/// and `®`. 1 on quit.
#[unsafe(no_mangle)]
pub extern "C" fn vedi_key(name: *const u8, len: usize, text: *const u8, text_len: usize) -> u32 {
    let name = String::from_utf8_lossy(bytes(name, len));
    let text = String::from_utf8_lossy(bytes(text, text_len));
    match name.parse::<Key>() {
        Ok(k) if text.is_empty() => turn(Event::Key(k)),
        Ok(k) => turn(Event::KeyText(k, text.into())),
        Err(_) => 0,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn vedi_paste(text: *const u8, len: usize) -> u32 {
    turn(Event::Paste(
        String::from_utf8_lossy(bytes(text, len)).into(),
    ))
}

/// The number of the copy whose result vedi waits for, or 0.
#[unsafe(no_mangle)]
pub extern "C" fn vedi_copy_id() -> u32 {
    WRITING.with(|w| w.borrow().as_ref().map_or(0, |(id, ..)| *id))
}

/// Whether the page wrote copy id to its clipboard; a copy since took
/// that one's place, and its result is not vedi's to say. 1 on quit:
/// a copy may be the last thing vedi was to do.
#[unsafe(no_mangle)]
pub extern "C" fn vedi_copy_done(id: u32, ok: u32) -> u32 {
    let waited = WRITING.with(|w| {
        let mut w = w.borrow_mut();
        if w.as_ref().is_some_and(|(n, ..)| *n == id) {
            w.take()
        } else {
            None
        }
    });
    let Some((_, depth, done)) = waited else {
        return 0;
    };
    done(if ok == 0 {
        Err("the browser refused".to_string())
    } else {
        Ok(())
    });
    if depth == DEPTH.get() {
        return turn(Event::Copied);
    }
    // A page may have opened over the app that copied. If the copy
    // was its last act, the pages over it go with it. A closed app
    // has nobody to tell.
    let quit = APPS.with(|a| {
        let mut apps = a.borrow_mut();
        let quit =
            (apps.get_mut(depth)).is_some_and(|app| app.turn(Event::Copied, || None) == Flow::Quit);
        if quit {
            apps.truncate(depth + 1);
            DEPTH.set(depth);
        }
        quit
    });
    u32::from(quit)
}

/// kind: 0 press, 1 release, 2 drag, 3 wheel by dy ticks, 4 the right
/// button's press, 5 a scroll by dy rows, or with none by dx columns.
#[unsafe(no_mangle)]
pub extern "C" fn vedi_mouse(
    kind: u32,
    x: usize,
    y: usize,
    dy: i32,
    dx: i32,
    shift: u32,
    alt: u32,
) -> u32 {
    let kind = match kind {
        0 => MouseKind::Press,
        1 => MouseKind::Release,
        2 => MouseKind::Drag,
        3 => MouseKind::Wheel { rows: dy, cols: 0 },
        5 => MouseKind::Scroll { rows: dy, cols: dx },
        _ => return turn(Event::RightPress),
    };
    turn(Event::Mouse(Mouse {
        kind,
        x,
        y,
        shift: shift != 0,
        alt: alt != 0,
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn vedi_resize(cols: usize, rows: usize) -> u32 {
    with(|app| app.terminal_mut().resize(cols, rows));
    turn(Event::Resize(cols, rows))
}

#[unsafe(no_mangle)]
pub extern "C" fn vedi_tick() -> u32 {
    turn(Event::Tick)
}

/// Goes on with what the app has under way. Milliseconds until a tick
/// is due: 0 to call again at once, negative for never.
#[unsafe(no_mangle)]
pub extern "C" fn vedi_pump() -> f64 {
    with(|app| {
        match app.idle() {
            Idle::Tick => {
                app.turn(Event::Tick, || None);
                return 0.0;
            }
            Idle::Work => {
                if app.work() {
                    app.turn(Event::Tick, || None);
                }
                return 0.0;
            }
            Idle::Wait => {}
        }
        app.wait().map_or(-1.0, |d| d.as_secs_f64() * 1000.0 + 1.0)
    })
    .unwrap_or(-1.0)
}

fn css(c: Color, default: &str) -> String {
    match c {
        Color::Default => default.to_string(),
        Color::Palette(n) if n < 16 => format!("var(--p{n})"),
        Color::Palette(n) if n < 232 => {
            let n = n - 16;
            let v = |i: u8| if i == 0 { 0 } else { 55 + 40 * i };
            format!("#{:02x}{:02x}{:02x}", v(n / 36), v(n / 6 % 6), v(n % 6))
        }
        Color::Palette(n) => {
            let g = 8 + 10 * (n - 232);
            format!("#{g:02x}{g:02x}{g:02x}")
        }
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
    }
}

/// A cell's foreground and background as CSS, empty for the page's
/// own; reverse and the cursor swap them.
fn paint(s: Style, cursor: bool) -> (String, String) {
    if s.attrs.contains(Attrs::REVERSE) != cursor {
        (css(s.bg, "var(--bg)"), css(s.fg, "var(--fg)"))
    } else {
        (css(s.fg, ""), css(s.bg, ""))
    }
}

const ATTRS: [(Attrs, &str); 3] = [
    (Attrs::BOLD, "font-weight:700;"),
    (Attrs::DIM, "opacity:.6;"),
    (Attrs::ITALIC, "font-style:italic;"),
];

/// Both lines are one property's values: two rules would keep the last.
const LINES: [(Attrs, &str); 2] = [
    (Attrs::UNDERLINE, " underline"),
    (Attrs::STRIKE, " line-through"),
];

fn open_span(out: &mut String, s: Style, cursor: bool) {
    let (fg, bg) = paint(s, cursor);
    out.push_str("<span style=\"");
    for (prop, v) in [("color", fg), ("background", bg)] {
        if !v.is_empty() {
            let _ = write!(out, "{prop}:{v};");
        }
    }
    for (a, rule) in ATTRS {
        if s.attrs.contains(a) {
            out.push_str(rule);
        }
    }
    if LINES.iter().any(|(a, _)| s.attrs.contains(*a)) {
        out.push_str("text-decoration:");
        for (a, line) in LINES {
            if s.attrs.contains(a) {
                out.push_str(line);
            }
        }
        out.push(';');
    }
    out.push_str("\">");
}

fn close_span(out: &mut String, open: Option<(Style, bool, Option<&str>)>) {
    match open {
        Some((.., Some(_))) => out.push_str("</a></span>"),
        Some(_) => out.push_str("</span>"),
        None => {}
    }
}

/// Whether the page may follow a link: the text names it, and a
/// `javascript:` one would run as the page.
fn followed(url: &str) -> bool {
    let scheme = |s: &str| {
        url.get(..s.len())
            .is_some_and(|u| u.eq_ignore_ascii_case(s))
    };
    ["http://", "https://", "mailto:"].into_iter().any(scheme)
}

fn open_link(out: &mut String, url: &str) {
    let mut href = String::new();
    for c in url.chars() {
        match c {
            '&' => href.push_str("&amp;"),
            '"' => href.push_str("&quot;"),
            '<' => href.push_str("&lt;"),
            '>' => href.push_str("&gt;"),
            c => href.push(c),
        }
    }
    let _ = write!(
        out,
        "<a href=\"{href}\" title=\"{href}\" target=\"_blank\" rel=\"noopener noreferrer\">"
    );
}

/// The blocks and lines vedi draws its scrollbar, rules and guides
/// with. A font's glyph need not fill its cell, and then rows of them
/// do not join: the page paints these itself.
const DRAWN: [&str; 6] = ["▌", "▛", "█", "━", "│", "┃"];

fn cell_html(out: &mut String, c: &Cell) {
    match c.text.as_str() {
        "<" => out.push_str("&lt;"),
        "&" => out.push_str("&amp;"),
        s if s.is_ascii() => out.push_str(s),
        s if DRAWN.contains(&s) => {
            let code = s.chars().next().map_or(0, u32::from);
            let _ = write!(out, "<i class=\"u{code:x}\"></i>");
        }
        // The page's font may lack it, and another font's is not a
        // cell wide: the page boxes it.
        s => {
            let _ = write!(out, "<i class=\"g{}\">{s}</i>", c.width);
        }
    }
}

/// A cell as JSON, for a test to check the page's pixels against:
/// its text, width, foreground, background, and whether it is
/// underlined or struck.
fn cell_json(out: &mut String, c: &Cell, cursor: bool) {
    let (fg, bg) = paint(c.style, cursor);
    let lined = c.style.attrs.contains(Attrs::UNDERLINE) || c.style.attrs.contains(Attrs::STRIKE);
    out.push_str("[\"");
    for ch in c.text.chars() {
        match ch {
            '"' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    let _ = write!(out, "\",{},\"{fg}\",\"{bg}\",{lined}],", c.width);
}

/// The screen: plain text for 0, a row a line; HTML for 1, the same;
/// for 2, JSON, a list of rows of cells.
#[unsafe(no_mangle)]
pub extern "C" fn vedi_frame(mode: u32) -> *const u8 {
    let mut out = String::new();
    with(|app| {
        let t = app.terminal();
        if mode == 2 {
            out.push('[');
        }
        for y in 0..t.h {
            let mut open: Option<(Style, bool, Option<&str>)> = None;
            if mode == 2 {
                out.push('[');
            }
            for x in 0..t.w {
                let c = &t.cells[y * t.w + x];
                let cursor = t.cursor == Some((x, y));
                if mode == 2 {
                    cell_json(&mut out, c, cursor);
                    continue;
                }
                if c.width == 0 {
                    continue;
                }
                if mode == 0 {
                    out.push_str(&c.text);
                    continue;
                }
                let url = c.link.as_ref().map(|l| &*l.url).filter(|u| followed(u));
                let key = (c.style, cursor, url);
                if open != Some(key) {
                    close_span(&mut out, open);
                    open_span(&mut out, key.0, key.1);
                    if let Some(url) = url {
                        open_link(&mut out, url);
                    }
                    open = Some(key);
                }
                cell_html(&mut out, c);
            }
            close_span(&mut out, open);
            if mode == 2 {
                if out.ends_with(',') {
                    out.pop();
                }
                out.push_str("],");
            } else {
                out.push('\n');
            }
        }
        if mode == 2 {
            if out.ends_with(',') {
                out.pop();
            }
            out.push(']');
        }
    });
    OUT.with(|o| {
        *o.borrow_mut() = out;
        o.borrow().as_ptr()
    })
}

/// What the last call that returned text wrote, in bytes.
#[unsafe(no_mangle)]
pub extern "C" fn vedi_len() -> usize {
    OUT.with(|o| o.borrow().len())
}

/// The text copied since the last call, `vedi_len` bytes of it; null
/// when there is none.
#[unsafe(no_mangle)]
pub extern "C" fn vedi_copied() -> *const u8 {
    let text = CLIP.with(|c| c.borrow_mut().take());
    OUT.with(|o| match text {
        Some(t) => {
            *o.borrow_mut() = t;
            o.borrow().as_ptr()
        }
        None => {
            o.borrow_mut().clear();
            std::ptr::null()
        }
    })
}

/// The link `o` asked for since the last call, `vedi_len` bytes of it,
/// for the page to open; null when there is none.
#[unsafe(no_mangle)]
pub extern "C" fn vedi_link() -> *const u8 {
    let url = LINK.with(|l| l.borrow_mut().take());
    OUT.with(|o| match url {
        Some(u) => {
            *o.borrow_mut() = u;
            o.borrow().as_ptr()
        }
        None => {
            o.borrow_mut().clear();
            std::ptr::null()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(text: &str, name: &str) {
        vedi_input(text.as_ptr(), text.len(), name.as_ptr(), name.len());
    }

    fn open(text: &str, cols: usize, rows: usize) {
        input(text, "a.txt");
        vedi_open("".as_ptr(), 0, cols, rows);
    }

    fn key(name: &str) -> u32 {
        vedi_key(name.as_ptr(), name.len(), "".as_ptr(), 0)
    }

    fn read(ptr: *const u8) -> Option<String> {
        (!ptr.is_null()).then(|| String::from_utf8(bytes(ptr, vedi_len()).to_vec()).unwrap())
    }

    fn frame(mode: u32) -> String {
        read(vedi_frame(mode)).unwrap()
    }

    #[test]
    fn frame_is_a_row_a_line() {
        open("one\ntwo\n", 20, 4);
        let rows: Vec<String> = frame(0).lines().map(str::to_string).collect();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].trim_end(), "one");
        assert_eq!(rows[1].trim_end(), "two");
        assert!(rows.iter().all(|r| r.chars().count() == 20), "{rows:?}");
    }

    #[test]
    fn html_escapes_the_text() {
        // The cursor, a span of its own, is on the first cell.
        open("xa<b&c\n", 20, 4);
        assert!(frame(1).contains("a&lt;b&amp;c"), "{}", frame(1));
    }

    #[test]
    fn page_paints_the_scrollbar() {
        let text = "line\n".repeat(50);
        open(&text, 20, 5);
        let html = frame(1);
        assert!(html.contains("<i class=\"u"), "{html}");
        assert!(!DRAWN.iter().any(|d| html.contains(d)), "{html}");
    }

    #[test]
    fn copy_reaches_the_page_once() {
        open("alpha beta\n", 20, 4);
        assert!(read(vedi_copied()).is_none());
        for k in ["Shift+Right", "Shift+Right", "Shift+Right", "y"] {
            key(k);
        }
        assert_eq!(read(vedi_copied()).as_deref(), Some("alp"));
        assert!(read(vedi_copied()).is_none());
    }

    fn copy_said(ok: u32) -> String {
        open("alpha beta\n", 40, 4);
        for k in ["Shift+Right", "y"] {
            key(k);
        }
        vedi_copy_done(vedi_copy_id(), ok);
        frame(0).lines().last().unwrap().to_string()
    }

    #[test]
    fn copy_is_said_once_the_page_wrote_it() {
        open("alpha beta\n", 40, 4);
        for k in ["Shift+Right", "y"] {
            key(k);
        }
        let status = frame(0);
        assert!(!status.contains("copied"), "{status}");
        let status = copy_said(1);
        assert!(status.contains("copied 1 char"), "{status}");
    }

    #[test]
    fn copy_since_replaced_says_nothing() {
        open("alpha beta\n", 40, 4);
        for k in ["Shift+Right", "y"] {
            key(k);
        }
        let first = vedi_copy_id();
        for k in ["Shift+Right", "y"] {
            key(k);
        }
        let second = vedi_copy_id();
        assert_ne!(first, second);
        vedi_copy_done(first, 1);
        let status = frame(0);
        assert!(!status.contains("copied"), "{status}");
        vedi_copy_done(second, 0);
        let status = frame(0);
        assert!(status.contains("copy failed"), "{status}");
    }

    #[test]
    fn copy_the_browser_refused_is_an_error() {
        let status = copy_said(0);
        assert!(
            status.contains("copy failed: the browser refused"),
            "{status}"
        );
    }

    #[test]
    fn unnamed_text_is_stdin() {
        input("one\n", "");
        vedi_open("".as_ptr(), 0, 40, 4);
        let status = frame(0);
        assert!(
            status.lines().last().unwrap().starts_with("<stdin>"),
            "{status}"
        );
    }

    #[test]
    fn name_is_on_the_status_line() {
        open("one\n", 40, 4);
        let status = frame(0);
        assert!(
            status.lines().last().unwrap().starts_with("a.txt"),
            "{status}"
        );
    }

    #[test]
    fn inputs_open_one_after_another() {
        input("one\n", "a.txt");
        input("two\nthree\n", "b.txt");
        vedi_open("".as_ptr(), 0, 40, 6);
        let rows: Vec<String> = frame(0).lines().map(str::to_string).collect();
        // Each file has the screen to itself.
        assert_eq!(rows[0].trim_end(), "one");
        assert!(rows[2].starts_with('~'), "{rows:?}");
        assert!(rows[5].starts_with("a.txt 1/2"), "{rows:?}");
        key("]");
        let rows: Vec<String> = frame(0).lines().map(str::to_string).collect();
        assert_eq!(rows[0].trim_end(), "two");
        assert_eq!(rows[1].trim_end(), "three");
        assert!(rows[5].starts_with("b.txt 2/2"), "{rows:?}");
        // The next open has only its own.
        open("alone\n", 40, 4);
        assert!(frame(0).starts_with("alone"), "{}", frame(0));
    }

    #[test]
    fn input_ending_mid_line_keeps_its_line() {
        input("one", "a.txt");
        input("", "empty.txt");
        input("two", "b.txt");
        vedi_open("".as_ptr(), 0, 40, 6);
        let rows: Vec<String> = frame(0).lines().map(str::to_string).collect();
        assert_eq!(rows[0].trim_end(), "one");
        key("]");
        let rows: Vec<String> = frame(0).lines().map(str::to_string).collect();
        assert_eq!(rows[0].trim_end(), "two", "{rows:?}");
        assert!(rows[5].starts_with("b.txt 3/3"), "{rows:?}");
    }

    #[test]
    fn text_ends_as_its_last_byte_does() {
        let ends = |texts: &[&[u8]]| buffer(texts).trailing_newline();
        assert!(ends(&[b"one\n"]));
        assert!(!ends(&[b"one"]));
        assert!(ends(&[b"one\n", b""]));
        // The newline a text is given is the text's end too.
        assert!(ends(&[b"one", b""]));
        assert!(!ends(&[b"one\n", b"two"]));
        assert!(!ends(&[b""]));
    }

    #[test]
    fn right_press_opens_the_menu() {
        open("one\n", 40, 12);
        assert!(!frame(0).contains(" menu "));
        vedi_mouse(4, 0, 0, 0, 0, 0, 0);
        assert!(frame(0).contains(" menu "), "{}", frame(0));
    }

    #[test]
    fn key_with_text_is_the_binding_not_the_text() {
        open("one\n", 40, 6);
        key("/");
        // The mode's word is there either way: its style says it is on.
        let before = frame(1);
        vedi_key("Alt+r".as_ptr(), 5, "®".as_ptr(), "®".len());
        let after = frame(1);
        assert_ne!(before, after);
        assert!(!after.contains('®'), "{after}");
    }

    #[test]
    fn sgr_styles_reach_the_page() {
        // The cursor, a span of its own, is on the first cell.
        open(
            "x\x1b[31mred\x1b[0m \x1b[38;2;1;2;3mrgb\x1b[0m \x1b[4;9mboth\x1b[0m\n",
            40,
            4,
        );
        let html = frame(1);
        assert!(
            html.contains("<span style=\"color:var(--p1);\">red</span>"),
            "{html}"
        );
        assert!(
            html.contains("<span style=\"color:#010203;\">rgb</span>"),
            "{html}"
        );
        let both = "<span style=\"text-decoration: underline line-through;\">both</span>";
        assert!(html.contains(both), "{html}");
    }

    fn linked(url: &str) -> String {
        // The cursor, a span of its own, is on the first cell.
        open(
            &format!("x\x1b]8;;{url}\x1b\\here\x1b]8;;\x1b\\ after\n"),
            40,
            4,
        );
        frame(1)
    }

    #[test]
    fn link_is_an_anchor() {
        let html = linked("https://example.com/?a=1&b=\"2\"");
        let href = "https://example.com/?a=1&amp;b=&quot;2&quot;";
        let a = format!(
            "<a href=\"{href}\" title=\"{href}\" target=\"_blank\" rel=\"noopener noreferrer\">here</a>"
        );
        assert!(html.contains(&a), "{html}");
        assert!(
            html.contains("</a></span><span style=\"\"> after"),
            "{html}"
        );
    }

    #[test]
    fn link_that_would_run_is_text() {
        for url in [
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "data:text/html,x",
            "file:///etc/passwd",
        ] {
            let html = linked(url);
            assert!(!html.contains("<a "), "{html}");
            assert!(html.contains("here after"), "{html}");
        }
    }

    #[test]
    fn quit_is_reported() {
        open("one\n", 20, 4);
        assert_eq!(key("j"), 0);
        assert_eq!(key("q"), 1);
    }

    #[test]
    fn freed_text_was_copied_in() {
        let text = b"kept\n";
        let p = vedi_alloc(text.len());
        // SAFETY: p has room for text.
        unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), p, text.len()) };
        vedi_input(p, text.len(), "".as_ptr(), 0);
        vedi_free(p, text.len());
        vedi_open("".as_ptr(), 0, 20, 4);
        assert!(frame(0).starts_with("kept"));
    }

    #[test]
    fn palette_colors_are_xterm_s() {
        assert_eq!(css(Color::Default, "x"), "x");
        assert_eq!(css(Color::Palette(1), ""), "var(--p1)");
        assert_eq!(css(Color::Palette(16), ""), "#000000");
        assert_eq!(css(Color::Palette(196), ""), "#ff0000");
        assert_eq!(css(Color::Palette(231), ""), "#ffffff");
        assert_eq!(css(Color::Palette(232), ""), "#080808");
        assert_eq!(css(Color::Palette(255), ""), "#eeeeee");
        assert_eq!(css(Color::Rgb(1, 2, 255), ""), "#0102ff");
    }
}
