//! The pager: its state, and what each event does to it.
//!
//! - `App::handle` takes each event; `draw` paints the screen. `turn`
//!   is both, as the loop in `run` asks for them.
//! - `text_view` holds a text with its cursor, selection and scroll
//!   position. It knows nothing about keys.
//! - Each feature has its own module: `search`, `filter`, `marks`,
//!   `hint`, `explain`, `mouse`, `write` and so on.
//! - `views` keeps the stack of views: the text, and the filter list or
//!   a page (help, about, configs, index, warnings) shown over it.
//! - `docs` holds vedi's docs, which `--docs` opens as the text.
//! - `tutorial` owns the samples, progress and guide for each lesson.
//! - `prompt` and `status` take turns on the bottom row; `menu` opens
//!   over the rows above it, and `tap` gives a prompt it opened
//!   controls to tap.
//! - `program_status` tells the terminal how reading the input goes.
//! - `options` holds the settings and the hooks to the system.

pub mod event;
pub mod onepage;
pub mod options;

mod about;
mod aside;
pub(crate) mod command;
mod complete;
mod configs;
mod copy;
mod docs;
mod draw;
mod explain;
mod filter;
mod help;
mod hint;
mod index;
mod input;
mod keep;
mod link;
mod marks;
mod menu;
mod mouse;
mod program_status;
mod prompt;
mod scrollbar;
mod search;
pub mod slice;
mod status;
mod tap;
#[cfg(test)]
mod tests;
mod text_view;
mod tutorial;
mod views;
mod warnings;
mod write;

use std::cell::Cell;
use std::collections::VecDeque;
use std::io;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

pub use event::{Event, Mouse, MouseKind};
pub use input::{colors_failed, lines_differ, pick_highlights, pick_open_cmds};
pub use onepage::{Verdict, colored_text, one_page};
pub use options::{
    Clock, Copied, Copier, CopyResult, Done, EditAt, Editor, Entry, LinkOpener, Lister, OpenCmdFor,
    OpenStep, Opener, Options, Page, PageReader, Runtime, STDIN, Sink, StartLine, StartPage,
    StartScreen, StartSearch, Stop, Writer,
};

use crate::input::action::{Action, Command};
use crate::input::bindings::Bindings;
use crate::input::key::{Key, KeyCode, Mods};
use crate::input::keymap::{self, Keymap, Reserved, Scope};
use crate::input::setting::Settings;
use crate::sys::history::History;
use crate::text::ansi::ViewStyle;
use crate::text::buffer::{Buffer, Pos, Progress};
use crate::text::jobs;
use crate::text::reader::Gen;
use crate::text::search::Matcher;
use crate::view::screen::{Grid, Screen, Terminal};
use explain::Explaining;
use filter::Filter;
use input::{Applied, Input};
use marks::{Marking, Step};
use prompt::Prompt;
use status::Said;
use text_view::{Geometry, Motion, Origin, Spot, Start, TextView};
use views::{Role, Views};

/// How often the reader's data is drawn, at most.
const REDRAW_EVERY: Duration = Duration::from_millis(50);
/// How long a tick goes on with a count before the loop looks for an
/// event again.
const COUNT_FOR: Duration = Duration::from_millis(8);
/// How long an event, a draw or a tick goes on with a search before
/// the loop looks for an event again; the search goes on between them.
pub const SEARCH_FOR: Duration = Duration::from_millis(20);

/// What a handler says of the loop: go on, go on and show this on
/// the status line until the next key, or quit.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Flow {
    Continue,
    /// What was done.
    Say(String),
    /// What could not be.
    Fail(String),
    Quit,
}

enum UrlAction<'a> {
    Open(&'a LinkOpener),
    Preview,
}

/// A link under the cursor.
#[derive(Clone)]
pub(super) enum Linked {
    /// One of the docs' to another: the line it goes to, and its address
    /// as the doc wrote it.
    Docs(usize, String),
    /// A web address.
    Url(String),
}

/// What the loop does before it waits for an event.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Idle {
    /// Takes a tick.
    Tick,
    /// Goes on with `App::work`, unless an event waits.
    Work,
    /// Waits, for as long as `App::wait` says.
    Wait,
}

/// What a key drives.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Focus {
    Viewing,
    Prompting(Kind),
}

/// Which prompt is open.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Kind {
    /// The / prompt, or ? when `back`.
    Search { back: bool },
    /// The : prompt.
    Command,
    /// The & prompt.
    Filter,
}

impl Kind {
    /// What the key map calls it.
    fn prompt(self) -> keymap::Prompt {
        match self {
            Kind::Search { .. } => keymap::Prompt::Search,
            Kind::Command => keymap::Prompt::Command,
            Kind::Filter => keymap::Prompt::Filter,
        }
    }
}

pub struct App<T: Terminal> {
    screen: Screen<T>,
    /// The last frame drawn, whose cells the next one reuses.
    frame: Grid,
    /// The text, and the list or the bindings when one is shown over it.
    views: Views,
    /// The about page is all there is: leaving it quits.
    about_only: bool,
    /// The filter asked for at the start, kept till the about page shown
    /// first is left: its prompt would take the page's keys.
    filter_after: Option<crate::text::search::Query>,
    /// --index waits for two rows to list, until a key or the mouse:
    /// the inputs and titles there were when it last listed them.
    index_at_start: Option<usize>,
    /// The & filter, while one is open.
    filter: Option<Filter>,
    /// The hints' labels, while they are up.
    hint: Option<hint::Hints>,
    /// What the next key does to a mark, after m or '.
    marking: Option<Marking>,
    /// What explain waits for, after it ran.
    explaining: Option<Explaining>,
    /// The menu, while it is open.
    menu: Option<menu::Menu>,
    /// The open prompt was opened by a tap: it has controls to tap.
    tapped: bool,
    /// What the button is down on at a prompt.
    tap: mouse::Hold<tap::Tap>,
    /// The readers: the text's, and a reload's.
    input: Input,
    copier: Box<dyn Copier>,
    /// A copy whose result is still to come.
    copying: Option<copy::Copying>,
    copied: Copied,
    edit: Option<Editor>,
    read_page: Option<PageReader>,
    open_url: Option<LinkOpener>,
    exited: bool,
    /// The text is the docs.
    in_docs: bool,
    tutorial: Option<Box<tutorial::Tutorial>>,
    /// What `warn` was given, oldest first.
    warnings: VecDeque<String>,
    links: link::Links,
    /// v, :write, :docs and :tutorial are refused.
    secure: bool,
    /// The browser handles pages and links without running a program.
    in_page: bool,
    stop: Stop,
    suspend: Option<Stop>,
    clock: Clock,
    names: Vec<String>,
    bindings: Bindings,
    settings: Settings,
    /// The first pinned line, held in its input since the pin was set:
    /// a reload that empties the input and one that fills it again
    /// give the line back.
    pin_spot: Option<Spot>,
    /// What a handler last said, until the next key.
    status: Option<Said>,
    /// What the terminal was last told vedi is doing.
    program: program_status::ProgramStatus,
    focus: Focus,
    /// The / and ? prompts' line.
    search: Prompt,
    /// Where the view was when the / prompt opened, which each edit of
    /// the line searches from.
    origin: Option<Origin>,
    /// The : prompt's line.
    command: Prompt,
    /// The & prompt's line.
    query: Prompt,
    mouse: mouse::State,
    bar: scrollbar::Bar,
    /// The link under the cursor as the status line last drawn says it:
    /// found once a draw, since finding it reads the cursor's line.
    link_drawn: Option<Linked>,
    /// Opens the file :write saves to.
    write: Writer,
    /// Lists a directory, for completing its name.
    list: Lister,
    home: Option<PathBuf>,
    stdout_tty: bool,
    /// What print_and_quit left to print once the terminal is put back.
    printing: Option<Vec<u8>>,

    /// A line's chars, decoded into it rather than allocated per call.
    scratch: Vec<char>,
    /// When a draw last took up the reader's data, which the hold runs
    /// from: a frame drawn before any, as the first, holds nothing back.
    last_draw: Option<Instant>,
    /// The text's lines at the last draw, when it left a row for the
    /// next.
    room: Option<usize>,
    /// Until when the first screen waits for its colors.
    color_until: Option<Instant>,
    slicer: slice::Slicer,
    /// Progress arrived since the last draw.
    pending: bool,
    /// The workers regex searches are given to, and until when this
    /// turn of the loop waits on one; `budget` is how long that is.
    step: jobs::Step,
    budget: Option<Duration>,
    /// What came while the list is made whole, for it.
    waiting: VecDeque<Waited>,
    /// When the event being taken came, for one that waited: its clicks
    /// are as far apart as they were made.
    came: Option<Instant>,
}

/// What waits for the list shown to be made whole: it finds every line
/// there is.
enum Waited {
    /// A key or a mouse event, and when it came.
    Event(Event, Instant),
    /// A : line entered at a prompt open since before the list grew.
    Command(String),
}

impl<T: Terminal> App<T> {
    /// Opens self-contained text with no readers or editor. The terminal,
    /// event queue and runtime callbacks live across changes of text.
    fn open_text(&mut self, files: &[(&str, &str)], targets: link::Links, defaults: Settings) {
        self.end_drag();
        let buf = help::parts_buffer(&files.iter().map(|(_, text)| *text).collect::<Vec<_>>());
        // An exhaustive pattern makes a new field choose a lifetime.
        let Self {
            screen: _,
            frame: _,
            copier: _,
            copied: _,
            read_page: _,
            open_url: _,
            exited: _,
            tutorial: _,
            secure: _,
            in_page: _,
            stop: _,
            suspend: _,
            clock: _,
            program: _,
            write: _,
            list: _,
            home: _,
            stdout_tty: _,
            scratch: _,
            step: _,
            budget: _,
            waiting: _,
            came: _,
            views,
            names,
            input,
            edit,
            links,
            settings,
            bindings,
            about_only,
            in_docs,
            pin_spot,
            filter_after,
            index_at_start,
            filter,
            focus,
            search,
            origin,
            command,
            query,
            hint,
            marking,
            explaining,
            menu,
            tapped,
            tap,
            mouse,
            bar,
            copying,
            printing,
            status,
            link_drawn,
            last_draw,
            room,
            color_until,
            pending,
            slicer,
            warnings,
        } = self;
        *views = Views::new(TextView::new(buf, Start::default(), Geometry::default()));
        *names = files.iter().map(|(name, _)| name.to_string()).collect();
        *input = Input::new(None, None, names.clone(), vec![false; files.len()], 0);
        *edit = None;
        *links = targets;
        warnings.clear();
        *settings = defaults;
        *bindings = Bindings::new(Default::default(), settings.keys);
        (*about_only, *in_docs) = (false, false);
        (*pin_spot, *filter_after, *filter) = (None, None, None);
        *index_at_start = None;

        *focus = Focus::Viewing;
        (*search, *origin, *command, *query) = Default::default();
        (*hint, *marking, *explaining, *menu) = Default::default();
        (*tapped, *tap, *mouse, *bar) = Default::default();
        (*copying, *printing) = (None, None);
        (*status, *link_drawn) = (None, None);
        (*last_draw, *room, *color_until) = (None, None, None);
        *pending = false;
        *slicer = slice::Slicer::new(None);
        self.sync_view();
        self.views.shown.appended(&self.step);
    }

    /// Takes `buffer` as read so far: `generation` is its reader's.
    pub fn new(term: T, mut buffer: Buffer, generation: Gen, mut opts: Options) -> App<T> {
        let mut links = link::Links::default();
        if opts.start == StartPage::Docs {
            (buffer, links) = docs::open(&mut opts);
        }
        buffer.set_literal(opts.settings.view_style == ViewStyle::Raw);
        let mut step = opts
            .runtime
            .workers
            .map_or_else(jobs::Step::default, jobs::Step::new);
        step.begin(opts.runtime.budget);
        let mode = opts.settings.search_mode();
        let backward = matches!(opts.start_search, Some(StartSearch::SearchBackward(_)));
        let (search, filter) = match opts.start_search {
            Some(StartSearch::Search(q) | StartSearch::SearchBackward(q)) => {
                (Some(Matcher::new(&q, mode)), None)
            }
            Some(StartSearch::Filter(q)) => (None, Some(q)),
            None => (None, None),
        };
        let bad = search.as_ref().and_then(search::bad_regex);
        let notice = opts.notice;
        let start = Start {
            line: opts.start_line,
            follow: opts.follow,
            screen: opts.screen,
            search: search.filter(|_| bad.is_none()),
            backward,
            searched: 0,
            stopped: false,
            job: Default::default(),
        };
        let mut clock = opts.clock;
        let color_until = buffer.colored().then(|| clock() + input::COLOR_WAIT);
        let page = opts.start;
        let mut a = App {
            screen: Screen::new(term),
            frame: Grid::new(0, 0),
            views: Views::new(TextView::new(buffer, start, Geometry::default())),
            about_only: page == StartPage::About,
            filter_after: None,
            // The filter's prompt has the keys the index would take.
            index_at_start: (opts.index && filter.is_none()).then_some(0),
            filter: None,
            hint: None,
            marking: None,
            explaining: None,
            menu: None,
            tapped: false,
            tap: mouse::Hold::default(),
            input: Input::new(
                opts.runtime.open,
                opts.runtime.open_cmd,
                opts.names.clone(),
                opts.stdin.clone(),
                generation,
            ),
            copier: opts.runtime.copier,
            copying: None,
            copied: opts.runtime.copied,
            edit: opts.runtime.edit,
            read_page: opts.runtime.read_page,
            open_url: opts.runtime.open_link,
            in_docs: page == StartPage::Docs,
            tutorial: (page == StartPage::Tutorial)
                .then(|| Box::new(tutorial::Tutorial::new(&opts.settings))),
            warnings: VecDeque::new(),
            links,
            exited: false,
            secure: opts.secure,
            in_page: opts.runtime.in_page,
            stop: opts.runtime.stop,
            suspend: opts.runtime.suspend,
            clock,
            program: program_status::ProgramStatus::new(opts.program_status),
            names: opts.names,
            bindings: Bindings::new(opts.maps, opts.settings.keys),
            settings: opts.settings,
            pin_spot: None,
            status: None,
            focus: Focus::Viewing,
            search: Prompt::with_history(opts.history.search),
            origin: None,
            command: Prompt::with_history(opts.history.command),
            query: Prompt::with_history(opts.history.filter),
            mouse: mouse::State::default(),
            bar: scrollbar::Bar::default(),
            link_drawn: None,
            write: opts.write,
            // :write writes nothing there, and the names are another
            // user's to see.
            list: match opts.secure {
                true => Rc::new(|_| Err(io::ErrorKind::PermissionDenied.into())),
                false => opts.list,
            },
            home: opts.home,
            stdout_tty: opts.stdout_tty,
            printing: None,
            scratch: Vec::new(),
            last_draw: None,
            room: None,
            color_until,
            slicer: slice::Slicer::new(opts.runtime.slice),
            pending: false,
            step,
            budget: opts.runtime.budget,
            waiting: VecDeque::new(),
            came: None,
        };
        if page == StartPage::Tutorial {
            a.lesson(0);
        }
        a.sync_view();
        // -F hands over a buffer whose readers may have ended.
        a.warn_colors_ended();
        if let Some(found) = a.views.shown.appended(&a.step) {
            let flow = a.report(found);
            a.say(flow);
        }
        if let Some(notice) = notice {
            let notice = a.record_warning(notice);
            a.say(Flow::Fail(notice));
        }
        if let Some(bad) = bad {
            a.say(bad);
        }
        match filter {
            Some(q) if page == StartPage::AboutFirst => a.filter_after = Some(q),
            Some(q) => a.open_filter(Some(q)),
            None => {}
        }
        if matches!(page, StartPage::About | StartPage::AboutFirst) {
            a.show_about();
        }
        let flow = a.start_index(Flow::Continue);
        a.say(flow);
        a
    }

    pub fn terminal(&self) -> &T {
        self.screen.terminal()
    }

    pub fn terminal_mut(&mut self) -> &mut T {
        self.screen.terminal_mut()
    }

    pub fn cursor(&self) -> Pos {
        self.views.shown.cursor()
    }

    /// The lines this run entered at each prompt, and how many of each
    /// prompt's the saved history keeps.
    pub fn added_history(&self) -> (History, usize) {
        let h = History {
            search: self.search.added().to_vec(),
            command: self.command.added().to_vec(),
            filter: self.query.added().to_vec(),
        };
        (h, self.settings.history_size)
    }

    /// A turn of the loop: takes `ev`, and the progress `more` has
    /// queued behind it, and draws. Once the screen is full the reader's
    /// data is drawn at most every `REDRAW_EVERY` until EOF, so a fast
    /// reader does not starve the keys. On a quit the loop returns
    /// `kept_view`.
    pub fn turn(&mut self, mut ev: Event, mut more: impl FnMut() -> Option<Event>) -> Flow {
        // One wait for the turn: what the event leaves of it, the
        // draw has.
        self.step.begin(self.budget);
        // Queued progress is taken up once: a source that writes a
        // line at a time would otherwise decode the last block per
        // line.
        let mut applied = false;
        let ev = loop {
            applied |= match ev {
                Event::Progress(g, p) => self.apply(g, p),
                Event::Colors(g, part, p) => self.apply_colors(g, part, p),
                ev => break Some(ev),
            };
            match more() {
                Some(next) => ev = next,
                None => break None,
            }
        };
        if applied {
            let flow = self.take_up();
            self.say(flow);
            self.sync_view();
        }
        match ev {
            Some(ev) => {
                if self.handle_in_step(ev) == Flow::Quit {
                    return Flow::Quit;
                }
                self.draw();
            }
            None => {
                if self.redraw_due() {
                    self.draw();
                }
            }
        }
        Flow::Continue
    }

    /// What the loop does before it waits for an event. A key that
    /// waited for the list is taken with a tick once the list is
    /// whole, which progress makes it with no event to handle.
    pub fn idle(&self) -> Idle {
        if !self.waiting.is_empty() && !self.waits() {
            Idle::Tick
        } else if self.busy() {
            Idle::Work
        } else {
            Idle::Wait
        }
    }

    /// Whether the search `work` went on with was left with a worker:
    /// nothing comes of going on before the loop is woken.
    pub fn left(&self) -> bool {
        self.step.left()
    }

    /// How long the loop waits for an event before a tick is due;
    /// `None` when none is.
    pub fn wait(&mut self) -> Option<Duration> {
        let d = self.deadline()?;
        Some(d.saturating_duration_since((self.clock)()))
    }

    /// Makes the search, the list and the count whole, and takes the
    /// keys that waited for the list, as the loop does between keys:
    /// for one with no keys to wait for.
    pub fn settle(&mut self) {
        let budget = self.budget.take();
        self.step.begin(None);
        loop {
            while self.busy() {
                self.work();
            }
            match self.waiting.pop_front() {
                Some(w) => _ = self.take_waited(w),
                None => break,
            }
        }
        self.budget = budget;
    }

    /// Whether a search, the filter's list or a count is under way.
    fn busy(&self) -> bool {
        self.views.shown.searching() || self.listing() || self.counting()
    }

    /// Whether a count is under way: the shown view's, or under the
    /// index the text's, which the index's rows show.
    fn counting(&self) -> bool {
        self.views.shown.counting()
            || self.views.role() == Role::Index && self.views.text().counting()
    }

    /// Goes on with a search, then the filter's list, then a count of
    /// matches, for `COUNT_FOR` or until all are made or a regex search
    /// is out of time or left with a worker, and reports whether the
    /// loop is to tick: the deadline passed, or one of them is made,
    /// which is drawn at once unless the hold is on. A count under way
    /// draws nothing; a list's new lines are drawn when the hold ends.
    pub fn work(&mut self) -> bool {
        self.step.begin(self.budget);
        let (searching, listing) = (self.views.shown.searching(), self.listing());
        let counting = self.counting();
        let until = (self.clock)() + COUNT_FOR;
        let now = loop {
            // A search in a list still being made waits for it.
            if self.views.shown.searching() && !self.list_unmade() {
                self.seek();
            } else if self.listing() {
                self.list_step();
            } else if self.views.shown.counting() {
                self.views.shown.count_more(&self.step);
            } else if self.views.role() == Role::Index {
                self.views.text_mut().count_more(&self.step);
            }
            let now = (self.clock)();
            let over = self.step.out_of_time() || self.step.left();
            if now >= until || over || !self.busy() {
                break now;
            }
        };
        let made = searching && !self.views.shown.searching()
            || listing && !self.listing()
            || counting && !self.counting();
        if counting && !self.counting() {
            self.follow_matches();
        }
        made && self.hold().is_none() || self.deadline().is_some_and(|d| now >= d)
    }

    /// When the loop must wake without an event: the soonest of the
    /// redraw hold's end, the auto-scroll tick and the about page's
    /// next frame.
    pub fn deadline(&self) -> Option<Instant> {
        let shine = self.views.shine().and_then(about::Shine::next);
        let color = [self.color_hold(), self.input.color_wait()];
        let slice = self.slicer.deadline();
        [self.hold(), self.mouse.deadline(), shine, slice]
            .into_iter()
            .chain(color)
            .flatten()
            .min()
    }

    /// When the first screen is drawn though its colors are not in.
    fn color_hold(&self) -> Option<Instant> {
        let rows = self.views.shown.rows();
        let buf = self.views.text().buf();
        self.color_until.filter(|_| !buf.colored_through(rows))
    }

    /// When the redraw hold ends, while the reader's data or a list's
    /// new lines wait to be drawn. Lines that came for rows the last
    /// draw left the text are not held: the first screen is drawn as
    /// it comes, however little of it the draw before had.
    fn hold(&self) -> Option<Instant> {
        let fits = (self.room).is_some_and(|n| self.views.text().buf().len() > n);
        let reading = self.reading_buf();
        let more = reading.finished().is_none() || reading.coloring() || self.listing();
        if self.pending && !fits && more {
            self.last_draw.map(|t| t + REDRAW_EVERY)
        } else {
            None
        }
    }

    /// The buffer a reader is filling: a reload's, else the text's. The
    /// text's reader may still be at work during a reload; its data is
    /// then drawn at most the hold late.
    fn reading_buf(&self) -> &Buffer {
        self.input
            .reloading()
            .unwrap_or_else(|| self.views.text().buf())
    }

    fn redraw_due(&mut self) -> bool {
        match self.color_hold().or_else(|| self.deadline()) {
            Some(d) => (self.clock)() >= d,
            None => true,
        }
    }

    /// Applies the reader's progress to its buffer and reports whether
    /// it was taken: a stale generation's is dropped.
    fn apply(&mut self, g: Gen, p: Progress) -> bool {
        match self.input.apply(g, p) {
            Applied::Text(p) => {
                self.views.text_mut().apply(p);
                // Its command may have ended before these lines came.
                self.warn_colors_differ();
            }
            Applied::Reload => {}
            Applied::Dropped => return false,
        }
        self.pending = true;
        true
    }

    /// `apply` for the colors' reader, which says why they ended early.
    fn apply_colors(&mut self, g: Gen, part: usize, p: Progress) -> bool {
        let failed = match &p {
            Progress::Done { err: Some(e), .. } => Some(colors_failed(self.name_of(part), e)),
            _ => None,
        };
        match self.input.apply_colors(g, part, p) {
            Applied::Text(p) => {
                self.views.text_mut().apply_colors(part, p);
                match failed {
                    Some(msg) => self.warn(msg),
                    None => _ = self.warn_colors_differ(),
                }
            }
            // Said once its text lands.
            Applied::Reload => {}
            Applied::Dropped => return false,
        }
        self.pending = true;
        true
    }

    /// Takes applied progress up: swaps in a finished reload and places
    /// the view on the new text.
    fn take_up(&mut self) -> Flow {
        let flow = self.swap_if_done();
        let found = self.views.text_mut().appended(&self.step);
        self.extend_filter();
        self.extend_index();
        let flow = match found {
            Some(found) if flow == Flow::Continue => self.report(found),
            _ => flow,
        };
        self.start_index(flow)
    }

    /// Processes one event and reports whether to quit. A search the
    /// event makes is waited on for the budget, and so is the draw
    /// after it, with what the event left.
    pub fn handle(&mut self, ev: Event) -> Flow {
        self.step.begin(self.budget);
        self.handle_in_step(ev)
    }

    fn handle_in_step(&mut self, ev: Event) -> Flow {
        if matches!(
            ev,
            Event::Key(_)
                | Event::KeyText(..)
                | Event::Mouse(_)
                | Event::RightPress
                | Event::Paste(_)
        ) {
            self.program.seen();
        }
        let flow = self.handle_waited_then(ev);
        if flow == Flow::Quit {
            self.report_quit();
        }
        flow
    }

    /// Takes what waited for the list, once it is whole, then `ev`.
    fn handle_waited_then(&mut self, ev: Event) -> Flow {
        while !self.waiting.is_empty()
            && !self.waits()
            && let Some(w) = self.waiting.pop_front()
        {
            if self.take_waited(w) == Flow::Quit {
                return Flow::Quit;
            }
        }
        self.handle_one(ev)
    }

    /// Takes up what waited for the list, now whole.
    fn take_waited(&mut self, w: Waited) -> Flow {
        match w {
            Waited::Event(ev, came) => {
                self.came = Some(came);
                let flow = self.handle_one(ev);
                self.came = None;
                flow
            }
            Waited::Command(line) => {
                self.sync_view();
                let flow = self.run_command(&line);
                let flow = self.say(flow);
                self.sync_view();
                flow
            }
        }
    }

    /// Runs a : line entered, once the list shown is whole: a command
    /// in a list still being made would miss its lines, as a key would.
    fn enter_command(&mut self, line: String) -> Flow {
        if self.list_unmade() {
            self.waiting.push_back(Waited::Command(line));
            return Flow::Continue;
        }
        self.run_command(&line)
    }

    /// Whether keys wait for the list shown to be made whole: one in the
    /// list finds every line there is.
    fn waits(&self) -> bool {
        self.focus == Focus::Viewing && self.list_unmade()
    }

    /// When the event being taken came.
    fn now(&mut self) -> Instant {
        self.came.unwrap_or_else(|| (self.clock)())
    }

    /// Whether `ev` is the drag or the release of a press taken before
    /// the list grew. It does not wait for the list: a release that
    /// waited would leave the drag scrolling.
    fn of_a_press_taken(&self, ev: &Event) -> bool {
        // Motion with the button up is a press, as the mouse takes it.
        let held = match ev {
            Event::Mouse(m) if m.kind == MouseKind::Drag => self.mouse.down_since(),
            Event::Mouse(m) => m.kind == MouseKind::Release,
            _ => false,
        };
        let press = |w: &Waited| match w {
            Waited::Event(Event::RightPress, _) => true,
            Waited::Event(Event::Mouse(m), _) => {
                matches!(m.kind, MouseKind::Press | MouseKind::Drag)
            }
            _ => false,
        };
        held && !self.waiting.iter().any(press)
    }

    /// Whether button 1 is down once the events that wait are taken,
    /// and button 3.
    fn waiting_buttons(&self) -> (bool, bool) {
        let (mut left, mut right) = self.mouse.buttons();
        for w in &self.waiting {
            match w {
                Waited::Event(Event::RightPress, _) => right = true,
                Waited::Event(Event::Mouse(m), _) => match m.kind {
                    MouseKind::Press => (left, right) = (true, false),
                    MouseKind::Drag => left = true,
                    MouseKind::Release if right => right = false,
                    MouseKind::Release => left = false,
                    MouseKind::Wheel { .. } | MouseKind::Scroll { .. } => {}
                },
                _ => {}
            }
        }
        (left, right)
    }

    /// Whether the list shown is still being made.
    fn list_unmade(&self) -> bool {
        self.views.role() == Role::List && self.listing()
    }

    fn handle_one(&mut self, ev: Event) -> Flow {
        self.sync_view();
        let flow = self.dispatch(ev);
        if self.tutorial.is_some() {
            self.update_guide();
        }
        if self.about_only && !self.views.role().is_page() {
            return Flow::Quit;
        }
        if self.filter_after.is_some() && !self.views.role().is_page() {
            let q = self.filter_after.take();
            self.open_filter(q);
        }
        let flow = self.start_index(flow);
        let flow = self.say(flow);
        self.sync_view();
        flow
    }

    /// Gives the keys to `f`; the status line comes or goes with it.
    fn focus(&mut self, f: Focus) {
        if self.focus == Focus::Prompting(Kind::Filter) && f != self.focus {
            self.leave_filter_prompt();
        }
        self.focus = f;
        if f == Focus::Viewing {
            // A control still pressed goes with its prompt.
            self.tapped = false;
            self.tap.let_go();
        }
        self.sync_view();
    }

    /// Lays the view shown out for the screen as it is: the rows left
    /// by the status line and the settings.
    fn sync_view(&mut self) {
        // Before the view takes the new width: laid out for it with the
        // old text, it would scroll sideways to a cursor the new text
        // moves.
        self.relayout_about();
        let g = self.geometry();
        self.views.shown.resize(g);
    }

    /// The link under the cursor, from a built-in page or the text itself.
    pub(super) fn link_here(&self) -> Option<Linked> {
        let v = &self.views.shown;
        let at = v.cursor();
        // A docs jump needs the text view. URLs work in the list too.
        if let Some(line) = self.link_line(at.line)
            && let Some(target) = self.links.at(Pos { line, ..at })
            && (self.views.role() == Role::Text || matches!(target, Linked::Url(_)))
        {
            return Some(target.clone());
        }
        let line = v.buf().line(at.line);
        let run = (line.runs.iter()).find(|r| (r.start..r.end).contains(&at.col))?;
        // A link may have an id and no address.
        let url = run
            .link
            .as_ref()
            .map(|l| &l.url)
            .filter(|u| !u.is_empty())?;
        Some(Linked::Url(url.to_string()))
    }

    /// In raw text the escape sequences move labels out of their columns.
    fn link_line(&self, line: usize) -> Option<usize> {
        if self.settings.view_style == ViewStyle::Raw {
            return None;
        }
        match self.views.role() {
            Role::Text => Some(line),
            Role::List => self.filter.as_ref()?.line(line),
            _ => None,
        }
    }

    /// Link ranges on the shown line, in column order, end exclusive.
    pub(super) fn link_spans(&self, line: usize) -> Vec<(usize, usize)> {
        let mut spans = self
            .link_line(line)
            .map(|i| self.links.on(i))
            .unwrap_or_default();
        let runs = &self.views.shown.buf().line(line).runs;
        let linked = |i: usize| runs[i].link.as_ref().filter(|l| !l.url.is_empty());
        let mut i = 0;
        while i < runs.len() {
            // A link in several styles is several runs.
            let mut j = i + 1;
            while j < runs.len() && runs[j - 1].end == runs[j].start && linked(j) == linked(i) {
                j += 1;
            }
            if linked(i).is_some() {
                spans.push((runs[i].start, runs[j - 1].end));
            }
            i = j;
        }
        spans.sort_unstable();
        spans.dedup();
        spans
    }

    /// Jumps within the docs. A web link leaves the cursor in place.
    fn open_link(&mut self) -> Flow {
        let url = match self.link_here() {
            None => return Flow::Fail("no link here".to_string()),
            Some(Linked::Docs(line, _)) => {
                let v = &mut self.views.shown;
                v.end_startup();
                v.go(Motion::Input(line), false);
                return Flow::Continue;
            }
            Some(Linked::Url(url)) => url,
        };
        let open = match self.url_action(&url) {
            Err(why) => return Flow::Fail(why),
            Ok(UrlAction::Preview) => {
                return Flow::Say(format!("would open {}", link::spelled(&url)));
            }
            Ok(UrlAction::Open(open)) => open,
        };
        // Not waited for: one that fails says so on `Event::LinkFailed`.
        match open(&url) {
            Ok(()) => Flow::Say(format!("opening {}", link::spelled(&url))),
            Err(e) => Flow::Fail(e),
        }
    }

    /// The status hint and the action must agree on what can leave vedi.
    fn url_action(&self, url: &str) -> Result<UrlAction<'_>, String> {
        if let Some(why) = link::refused(url) {
            return Err(why);
        }
        if self.tutorial.is_some() {
            return Ok(UrlAction::Preview);
        }
        if self.secure && !self.in_page {
            return Err("secure mode opens no link".to_string());
        }
        self.open_url
            .as_ref()
            .map(UrlAction::Open)
            .ok_or_else(|| "no program opens links here".to_string())
    }

    /// Copies the address of the link under the cursor, as the text wrote
    /// it: of any kind and in secure mode, since nothing is run. A link
    /// within the docs leads to a line, and has none.
    fn copy_link(&mut self) -> Flow {
        match self.link_here() {
            None => Flow::Fail("no link here".to_string()),
            Some(Linked::Docs(..)) => {
                Flow::Fail("a link within the docs has no address".to_string())
            }
            Some(Linked::Url(url)) => {
                let said = link::shown(&url, usize::MAX);
                self.copy_text(&url, said, copy::By::Key, copy::Then::Stay)
            }
        }
    }

    /// Gives the terminal to a child pager so the reader and all views
    /// stay with the parent. Only the docs can open the tutorial from a child.
    fn read_page(&mut self, page: Page) -> Flow {
        if self.tutorial.is_some() {
            return Flow::Fail("leave the tutorial first".into());
        }
        if self.in_docs && page == Page::Docs {
            return Flow::Fail("these are the docs".to_string());
        }
        if self.secure && !self.in_page {
            return Flow::Fail("secure mode runs no command".to_string());
        }
        let Some(read) = &self.read_page else {
            let name = if page == Page::Tutorial {
                "tutorial"
            } else {
                "docs"
            };
            return Flow::Fail(format!("the {name} cannot be run here"));
        };
        let done = Cell::new(Ok(false));
        self.screen.terminal_mut().suspend(&|| done.set(read(page)));
        self.resumed();
        match done.into_inner() {
            Ok(true) => self.exit(),
            Ok(false) => Flow::Continue,
            Err(e) => Flow::Fail(e),
        }
    }

    /// Quits by the exit action.
    fn exit(&mut self) -> Flow {
        self.exited = true;
        Flow::Quit
    }

    /// Whether the exit action quit a child pager and its parent too.
    pub fn exited(&self) -> bool {
        self.exited
    }

    /// After a stop: what ran meanwhile drew over the screen, perhaps at
    /// another size.
    fn resumed(&mut self) {
        // A button released meanwhile was released to what ran.
        self.not_long();
        self.mouse.release();
        self.screen.sync();
        self.sync_view();
    }

    /// The geometry of the view shown.
    fn geometry(&self) -> Geometry {
        self.geometry_for(self.views.role())
    }

    /// The geometry of the view that is `role`, which need not be the
    /// one shown: the text's, set aside under a list, separates its
    /// inputs and pins its lines as the list does not.
    fn geometry_for(&self, role: Role) -> Geometry {
        let (screen_width, height) = self.screen.size();
        // The scrollbar keeps its column whether the text fits or not,
        // so the text does not shift as the text or the view changes.
        let width = screen_width - usize::from(self.settings.scrollbar && screen_width > 1);
        let gutter = self.gutter(width);
        Geometry {
            rows: self.text_rows(),
            height,
            width: screen_width,
            cols: width - gutter,
            gutter,
            side: self.settings.line_numbers_side,
            mode: self.settings.mode,
            wrap_width: self.settings.wrap_width,
            tab: self.settings.tab_width,
            tab_stops: self.settings.tab_stops,
            wrap_style: self.settings.wrap_style,
            charset: self.settings.charset(),
            separators: role.separators(self.settings.file_separators && self.names.len() > 1),
            separate: !self.settings.join_files && role.separates(),
            edge_markers: self.settings.edge_markers,
            end_markers: self.settings.end_markers,
            scroll_past_end: self.settings.scroll_past_end,
            jump_row: self.settings.jump_row,
            pin_lines: match role.pins() {
                true => self.settings.pin_lines,
                false => 0,
            },
            pin_line: self.settings.pin_line,
            pin_cols: match role.pins() {
                true => self.settings.pin_columns,
                false => 0,
            },
            pin_col: self.settings.pin_column,
        }
    }

    /// The line numbers' cells on a screen `width` wide: the digits of
    /// the text's line count, which no input's lines exceed, and a
    /// blank. None over a page, or where they would leave the text no
    /// column.
    fn gutter(&self, width: usize) -> usize {
        let lines = match self.numbers_were() {
            Some(was) => was.lines(),
            None => self.views.numbered().len(),
        };
        let gutter = lines.max(1).ilog10() as usize + 2;
        if !self.settings.line_numbers || self.views.role().is_page() || gutter >= width {
            return 0;
        }
        gutter
    }

    fn dispatch(&mut self, ev: Event) -> Flow {
        // A key or the mouse gives the view back from a search under way:
        // one typed at a prompt is the prompt's.
        let user = matches!(
            ev,
            Event::Key(_)
                | Event::KeyText(..)
                | Event::Paste(_)
                | Event::Mouse(_)
                | Event::RightPress
        );
        if user && self.waits() && !self.of_a_press_taken(&ev) {
            // Esc, Ctrl+g and Ctrl+c give the text back from a list too
            // slow to wait on. The keys that waited go with it, and so
            // does what the list was in the middle of: a drag, and a
            // key awaited, a mark's letter, a label or a menu's.
            if let Event::Key(k) | Event::KeyText(k, _) = &ev
                && Reserved::of(*k) == Some(Reserved::Cancel)
            {
                let (left, right) = self.waiting_buttons();
                self.waiting.clear();
                self.act();
                self.end_drag();
                // A button still down keeps its motion and its release
                // from the text. One whose release waited is up,
                // though its press was taken: the next click is new.
                self.mouse = mouse::State::default();
                if left {
                    self.mouse.down();
                }
                if right {
                    self.mouse.right_down();
                }
                (self.marking, self.hint, self.menu) = (None, None, None);
                self.explaining = None;
                self.close_filter();
            } else {
                // A press held when the event came is told of it now,
                // as its drag and release are: no long press under a
                // key or the wheel, and no drag under another press.
                self.not_long();
                let press = match &ev {
                    Event::RightPress => true,
                    Event::Mouse(m) => m.kind == MouseKind::Press,
                    _ => false,
                };
                if press {
                    self.end_drag();
                }
                self.waiting.push_back(Waited::Event(ev, (self.clock)()));
            }
            return Flow::Continue;
        }
        if user && self.focus == Focus::Viewing {
            self.views.shown.stop_search();
        }
        match ev {
            Event::Progress(g, p) => {
                if self.apply(g, p) {
                    return self.take_up();
                }
            }
            Event::Colors(g, part, p) => {
                if self.apply_colors(g, part, p) {
                    return self.take_up();
                }
            }
            Event::Slice(id, colors) => {
                // Drawn by the draw that follows.
                self.slicer.done(id, colors);
            }
            Event::Resize(..) => {
                self.screen.sync();
                self.sync_view();
            }
            Event::Key(k) => return self.key(k, None),
            Event::KeyText(k, text) => return self.key(k, Some(&text)),
            Event::Paste(text) => {
                self.views.release();
                self.menu_paste(&text);
                if let Focus::Prompting(kind) = self.focus {
                    self.line_mut(kind).paste(&text);
                    self.prompt_edited(kind);
                }
            }
            Event::Mouse(m) => {
                self.views.release();
                return self.handle_mouse(m);
            }
            Event::RightPress => return self.right_press(),
            Event::Tick => {
                self.tick();
                if self.input.color_wait().is_some() {
                    return self.swap_if_done();
                }
            }
            Event::Copied => return self.copy_done(),
            Event::LinkFailed(why) => return self.say(Flow::Fail(why)),
            Event::Woken => self.step.woken(),
            Event::Hangup => return Flow::Quit,
            Event::Suspend => {
                self.screen.terminal_mut().suspend(&*self.stop);
                self.resumed();
            }
            Event::Changed => {
                if self.settings.auto_reload {
                    return self.reload(false);
                }
            }
        }
        Flow::Continue
    }

    /// A key, with the text it typed if it came with Ctrl, Alt or Cmd
    /// held. The key is tried first and, where it does nothing, its
    /// text: as a key if it is one character, and at a prompt typed.
    /// Over the labels it is the key alone, which is none of them.
    fn key(&mut self, k: Key, text: Option<&str>) -> Flow {
        self.act();
        self.not_long();
        let typed = text.and_then(|t| {
            let mut chars = t.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Some(Key::new(KeyCode::Char(c), Mods::NONE)),
                _ => None,
            }
        });
        if self.explaining.is_some() && self.focus == Focus::Viewing && self.menu.is_none() {
            return self.explain_key(k, typed);
        }
        let lookup = |keys: &Keymap, at| keys.lookup(k, at).or_else(|| keys.lookup(typed?, at));
        let view = self.views.key_scope();
        // exit quits from wherever a view's keys go. Where a key is
        // awaited, the menu's, a hint's or a mark's, only the key's own
        // binding counts: what it types is that key's, as is a
        // character, and the keys the menu reserves stay the menu's, as
        // Enter and Backspace stay a mark's.
        let exit = |c: Option<Command>| c.is_some_and(|c| c.action == Action::Exit);
        let awaited = self.hint.is_some() || self.marking.is_some();
        let quits = match self.focus {
            Focus::Prompting(_) => false,
            Focus::Viewing if self.menu.is_some() => {
                Reserved::of(k.normalized()).is_none() && self.own_exit(k)
            }
            Focus::Viewing if self.views.role().is_page() => {
                exit(lookup(self.bindings.keymap(), view))
            }
            Focus::Viewing => {
                let marks = self.marking.is_some_and(|m| m.asked(k).is_some());
                awaited && !marks && self.own_exit(k)
            }
        };
        if quits {
            return self.exit();
        }
        if self.menu.is_some() {
            // The key's own bindings, over the view and at the & prompt,
            // which also has a line over a list: its text is typed, not
            // looked up.
            let keys = self.bindings.keymap();
            let filter = Scope::Prompt(Some(keymap::Prompt::Filter));
            let (cmd, edit) = (keys.lookup(k, view), keys.lookup(k, filter));
            return self.menu_key(k, text, cmd, edit);
        }
        match self.focus {
            Focus::Viewing if self.views.role().is_page() => {
                let cmd = lookup(self.bindings.keymap(), view);
                self.page_key(cmd)
            }
            Focus::Viewing if self.hint.is_some() => self.hint_key(k),
            // Enter opens a row of these, whatever it is bound to.
            Focus::Viewing
                if matches!(self.views.role(), Role::ConfigIndex | Role::Index)
                    && k.normalized() == Key::new(KeyCode::Enter, Mods::NONE) =>
            {
                match self.views.role() {
                    Role::Index => self.open_index_row(),
                    _ => self.open_config_file_at_cursor(),
                }
            }
            Focus::Viewing if self.marking.is_some() => self.mark_key(k),
            Focus::Viewing => {
                match self.lesson_key(k) {
                    Some(tutorial::LessonKey::Open(n)) => {
                        self.lesson(n);
                        return Flow::Continue;
                    }
                    Some(tutorial::LessonKey::Hint(hint)) => return Flow::Say(hint.into()),
                    None => {}
                }
                match lookup(self.bindings.keymap(), view) {
                    Some(c) => self.view_key(c),
                    None => Flow::Fail(format!("not bound: {k}")),
                }
            }
            Focus::Prompting(kind) => {
                match lookup(self.bindings.keymap(), Scope::Prompt(Some(kind.prompt()))) {
                    Some(c) => self.prompt_command(kind, c),
                    None => self.prompt_key(kind, k, text),
                }
            }
        }
    }

    /// Whether `k` quits where a key is awaited: its own binding is
    /// exit, and it is no character, which is the awaited key's.
    fn own_exit(&self, k: Key) -> bool {
        let held = |m| k.mods.contains(m);
        let character = matches!(k.code, KeyCode::Char(_))
            && !(held(Mods::CTRL) || held(Mods::ALT) || held(Mods::CMD));
        let bound = self.bindings.keymap().lookup(k, self.views.key_scope());
        !character && bound.is_some_and(|c| c.action == Action::Exit)
    }

    /// Records that the user did something: startup positioning stops,
    /// held places go and the one-shot status clears.
    fn act(&mut self) {
        // The about page shown first is left by a key: the index
        // comes after it.
        if !self.views.role().is_page() {
            self.index_at_start = None;
        }
        self.views.shown.end_startup();
        self.views.release();
        self.status = None;
        self.sync_view();
    }

    /// Whether a motion extends the selection: with Shift, or, under
    /// `extend_selection`, with a selection to extend, one a motion
    /// brought back to its anchor included.
    fn extends(&self, shift: bool) -> bool {
        shift || self.settings.extend_selection && self.views.shown.anchored()
    }

    /// With page_quits_at_end, pages the text down, and quits when that
    /// moved nothing and the text has all been read. `None` for any
    /// other key: one that extends a selection, or over another view.
    fn page_or_quit(&mut self, a: Action, extend: bool) -> Option<Flow> {
        let m = match a {
            Action::PageDown => Motion::PageDown,
            Action::HalfPageDown => Motion::HalfPageDown,
            _ => return None,
        };
        let extend = extend || self.views.shown.selecting();
        if !self.settings.page_quits_at_end || extend || self.views.role() != Role::Text {
            return None;
        }
        let v = &mut self.views.shown;
        let was = (v.top(), v.cursor(), v.has_selection());
        v.go(m, false);
        let stayed = was == (v.top(), v.cursor(), v.has_selection());
        let read = v.buf().finished().is_some();
        Some(if stayed && read {
            Flow::Quit
        } else {
            Flow::Continue
        })
    }

    fn view_key(&mut self, c: Command) -> Flow {
        let list = self.views.role() == Role::List;
        let config_file = self.views.role() == Role::ConfigFile;
        let index = self.views.role() == Role::Index;
        if let Some(f) = self.leave_key(&c) {
            return f;
        }
        let e = self.extends(c.extend);
        if let Some(f) = self.page_or_quit(c.action, e) {
            return f;
        }
        let v = &mut self.views.shown;
        match c.action {
            Action::Up => v.go(Motion::Up, e),
            Action::Down => v.go(Motion::Down, e),
            Action::Left => v.go(Motion::Left, e),
            Action::Right => v.go(Motion::Right, e),
            Action::Home => v.go(Motion::LineStart, e),
            Action::End => v.go(Motion::LineEnd, e),
            Action::PageUp => v.go(Motion::PageUp, e),
            Action::PageDown => v.go(Motion::PageDown, e),
            Action::HalfPageUp => v.go(Motion::HalfPageUp, e),
            Action::HalfPageDown => v.go(Motion::HalfPageDown, e),
            Action::WordLeft => v.go(Motion::WordLeft, e),
            Action::WordRight => v.go(Motion::WordRight, e),
            Action::ParagraphUp | Action::ParagraphDown if index => {
                self.step_index(c.action, e);
            }
            Action::ParagraphUp => v.go(Motion::ParagraphUp, e),
            Action::ParagraphDown => v.go(Motion::ParagraphDown, e),
            Action::First => v.go(Motion::First, e),
            Action::Last => v.go(Motion::Last, e),
            Action::ScreenTop => v.go(Motion::ScreenTop, e),
            Action::ScreenMiddle => v.go(Motion::ScreenMiddle, e),
            Action::ScreenBottom => v.go(Motion::ScreenBottom, e),
            Action::PrevFile | Action::NextFile | Action::PrevSection | Action::NextSection
                if index =>
            {
                self.step_index(c.action, e);
            }
            Action::PrevFile | Action::PrevSection if config_file => {
                return self.step_config_file(false);
            }
            Action::NextFile | Action::NextSection if config_file => {
                return self.step_config_file(true);
            }
            Action::PrevFile => v.go(Motion::PrevInput, e),
            Action::NextFile => v.go(Motion::NextInput, e),
            Action::PrevSection => v.go(Motion::PrevStop, e),
            Action::NextSection => v.go(Motion::NextStop, e),
            Action::Index => return self.show_index(),
            Action::OpenLink => return self.open_link(),
            Action::CopyLink => return self.copy_link(),
            Action::ScrollToCursor => v.reveal_cursor(),
            Action::Mark => return self.open_mark(Marking::Set),
            Action::GotoMark => return self.open_mark(Marking::Go { extend: e }),
            Action::PrevMark => return self.step_mark(Step::Prev, e),
            Action::NextMark => return self.step_mark(Step::Next, e),
            Action::MarkClear => return self.mark_clear(&[]).unwrap_or_else(Flow::Fail),
            Action::Follow => v.follow(&self.step),
            Action::SelectAll => v.select_all(),
            Action::ClearSelection => v.clear_selection(),
            Action::ToggleSelection => v.toggle_selection(),
            Action::ToggleBlockSelection => v.toggle_block_selection(),
            Action::Copy => return self.copy(copy::By::Key, copy::Then::Stay),
            Action::CopyAndQuit => {
                if v.has_selection() && !v.selects_nothing() {
                    return self.copy(copy::By::Key, copy::Then::Quit);
                }
                v.go(Motion::Down, false);
            }
            Action::PrintAndQuit => return self.print_and_quit(),
            Action::Search | Action::SearchBack => self.open_search(c.action == Action::SearchBack),
            Action::SearchNext => {
                let found = v.find_next(&self.step);
                return self.report(found);
            }
            Action::SearchPrev => {
                let found = v.find_prev(&self.step);
                return self.report(found);
            }
            Action::Filter => self.open_filter(None),
            Action::FilterJump if list => {
                v.deselect();
                self.jump();
            }
            Action::FilterClose if v.has_selection() => v.clear_selection(),
            Action::FilterClose if list => self.close_filter(),
            Action::FilterJump | Action::FilterClose => {}
            Action::Fold if index => return self.fold_index(),
            Action::Fold => {}
            Action::Hint => return self.open_hints(false),
            Action::HintLinks => return self.open_hints(true),
            Action::Pin => return self.toggle_pins(),
            Action::CommandPrompt => self.open_command(),
            Action::Cycle => {
                if let Some(arg) = &c.cycle {
                    return self.cycle(arg);
                }
            }
            Action::Help => self.show_help(),
            Action::Explain => return self.open_explain(),
            Action::About => self.show_about(),
            Action::Configs => self.show_configs(),
            Action::Warnings => return self.show_warnings(),
            Action::Docs => return self.read_page(Page::Docs),
            Action::Tutorial => return self.read_page(Page::Tutorial),
            Action::Menu => return self.open_menu(),
            Action::Reload => return self.reload(true),
            Action::Edit => return self.edit(),
            Action::Quit if self.in_lesson() => self.lesson(0),
            Action::Quit => return Flow::Quit,
            Action::Exit => return self.exit(),
            Action::Suspend => {
                let Some(stop) = &self.suspend else {
                    return Flow::Fail("no shell to suspend to".to_string());
                };
                self.screen.terminal_mut().suspend(&**stop);
                self.resumed();
            }
            // The config binds these at prompts alone.
            Action::HistoryPrev
            | Action::HistoryNext
            | Action::DeleteLeft
            | Action::DeleteRight
            | Action::DeleteWordLeft
            | Action::DeleteHome
            | Action::DeleteEnd
            | Action::SearchNegate => {}
        }
        Flow::Continue
    }

    /// Opens the cursor's file in the editor at its line. The text comes
    /// back as a changed file does.
    fn edit(&mut self) -> Flow {
        if self.views.role() != Role::Text {
            return Flow::Continue;
        }
        if self.secure {
            return Flow::Fail("secure mode runs no editor".to_string());
        }
        let Some(edit) = &self.edit else {
            return Flow::Fail("not a file".to_string());
        };
        let v = &self.views.shown;
        let line = v.cursor().line;
        let (part, lines) = v.buf().part(line);
        let near = line - lines.start + 1;
        let as_read = self.input.command_for(part).is_none();
        let at = match (as_read, self.settings.squeeze_blank_lines) {
            (true, false) => EditAt::Line(near),
            (true, true) => EditAt::Squeezed(near),
            (false, _) => {
                let mut text = Vec::new();
                v.buf().text(line, &mut text);
                EditAt::Text {
                    text: text.into_iter().collect(),
                    near,
                }
            }
        };
        let done = Cell::new(Ok(()));
        self.screen
            .terminal_mut()
            .suspend(&|| done.set(edit(part, at.clone())));
        self.resumed();
        done.into_inner()
            .map_or_else(Flow::Fail, |()| Flow::Continue)
    }

    /// Pins the cursor's line, or the selected lines, to the top, or
    /// the columns of a block or of part of a line to the left; with
    /// lines pinned, or columns and nothing selected, unpins both.
    fn toggle_pins(&mut self) -> Flow {
        if self.views.role() != Role::Text {
            return Flow::Continue;
        }
        let v = &mut self.views.shown;
        // Part of a line names columns, as a block does whatever its
        // lines; whole lines name themselves.
        if let Some((from, to)) = v.selected_cells() {
            if from == to {
                return Flow::Fail("no column selected".to_string());
            }
            (self.settings.pin_column, self.settings.pin_columns) = (from, to - from);
            v.deselect();
            return Flow::Say(match to - from {
                1 => "pinned 1 column".to_string(),
                n => format!("pinned {n} columns"),
            });
        }
        let columns = self.settings.pin_columns > 0;
        let (line, n) = match (self.settings.pin_lines, v.selection()) {
            (0, Some(s)) => (s.start.line, s.lines()),
            (0, None) if !columns => (v.cursor().line, 1),
            _ => (0, 0),
        };
        // Pinned lines stay only as text scrolls under them.
        if n > 0 && line + n >= v.span().end {
            return Flow::Say("no line below to pin over".to_string());
        }
        (self.settings.pin_line, self.settings.pin_lines) = (line, n);
        if n == 0 {
            (self.settings.pin_column, self.settings.pin_columns) = (0, 0);
        }
        self.pin_spot = None;
        Flow::Say(match n {
            0 => "unpinned".to_string(),
            1 => "pinned 1 line".to_string(),
            _ => format!("pinned {n} lines"),
        })
    }

    /// The guide needs rows of its own. The status line does too,
    /// unless hidden or drawn over the text.
    fn text_rows(&self) -> usize {
        let (_, h) = self.screen.size();
        let status = h >= 2 && self.status_shown() && !self.status_over_text();
        self.practice_rows(h - usize::from(status))
    }
}
