use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::app::slice::Runner;
use crate::input::bindings::Maps;
use crate::input::setting::Settings;
use crate::sys::history::History;
use crate::sys::proc::Killer;
use crate::text::buffer::Buffer;
use crate::text::jobs::Pool;
use crate::text::reader::Gen;
use crate::text::search::Query;

/// The name of input read from stdin, which a window title in the
/// input renames.
pub const STDIN: &str = "<stdin>";

/// The clock double-clicks and the redraw hold are timed by.
pub type Clock = Box<dyn FnMut() -> Instant>;

/// A copy's outcome; the error is what the status line shows.
pub type CopyResult = Result<(), String>;

/// Takes a copy's result, on whatever thread it comes in.
pub type Done = Box<dyn FnOnce(CopyResult) + Send>;

/// Sends text to the clipboard and hands `done` the result: at once,
/// or from a thread when the sending takes time, and then the
/// command's killer, so a copy superseded can be ended.
pub trait Copier {
    fn copy(&mut self, text: &str, done: Done) -> Option<Killer>;
}

/// Tells the loop a copy's result is in, from the thread it came in
/// on: `Event::Copied` on the loop's channel, where it keeps its turn
/// among the keys.
pub type Copied = Arc<dyn Fn() + Send + Sync>;

/// Stops vedi, returning once it is continued.
pub type Stop = Box<dyn Fn()>;

/// Where in its file the editor opens.
#[derive(Clone, PartialEq, Debug)]
pub enum EditAt {
    /// 1-based.
    Line(usize),
    /// The line of the file reading `text`, nearest line `near`: the
    /// file was read through a command, whose lines need not be its.
    Text { text: String, near: usize },
    /// The line of the file that is this one, 1-based, once each run
    /// of its blank lines is read as one.
    Squeezed(usize),
}

/// Opens the text's file `part`, 0-based, in the editor, and returns
/// once the editor is done. The error is what the status line says.
pub type Editor = Box<dyn Fn(usize, EditAt) -> Result<(), String>>;

/// A built-in page that can run in a child pager.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Docs,
    Tutorial,
}

/// Runs the docs or tutorial and waits for it: whether `exit` left
/// it, which quits this one too. The error is what the status line says.
pub type PageReader = Box<dyn Fn(Page) -> Result<bool, String>>;

/// Has the system open a link to the web or to mail. The error is what the
/// status line says.
pub type LinkOpener = Box<dyn Fn(&str) -> Result<(), String>>;

/// Reads the input again for a reload, each file through the command
/// given for it in the first list, or as it is for `None` or none
/// given, then colored by the command for it in the second: an empty buffer
/// whose reader, started, sends `Event::Progress` for the generation
/// given on the loop's sender, which the opener holds.
pub type Opener =
    Box<dyn FnMut(Gen, &[Option<Vec<String>>], &[Option<Vec<String>>]) -> io::Result<Buffer>>;

/// A step of a file's `O` cycle: a command it is read through or, with
/// `highlight`, read as it is and colored by. An argv, %s the name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OpenStep {
    pub argv: Vec<String>,
    pub highlight: bool,
    /// From a `--no-raw` line: the file's cycle has no step without a
    /// command.
    pub no_raw: bool,
}

/// The steps a file has, by name, the one it opens with first. None to
/// read it as it is.
pub type OpenCmdFor = Box<dyn Fn(&str) -> Vec<OpenStep>>;

/// Where :write goes: written, then `done`, which puts the file in
/// place. One dropped before then leaves no file.
pub trait Sink: Write {
    fn done(self: Box<Self>) -> io::Result<()>;
}

/// Opens the file :write saves to, by name: made new, or replaced once
/// done when `overwrite`; `AlreadyExists` otherwise for one that
/// exists.
pub type Writer = Box<dyn FnMut(&Path, bool) -> io::Result<Box<dyn Sink>>>;

/// A name in a directory, and whether it is one itself.
pub struct Entry {
    pub name: String,
    pub dir: bool,
}

/// Lists a directory, for completing a :write name.
pub type Lister = Rc<dyn Fn(&Path) -> io::Result<Vec<Entry>>>;

pub struct Options {
    /// What the status line calls each input, by its part in the buffer.
    pub names: Vec<String>,
    /// Which of `names` is stdin, by place: a file may be named the
    /// same as the label.
    pub stdin: Vec<bool>,
    pub settings: Settings,
    pub start_line: Option<StartLine>,
    /// Keep the cursor on the last line until EOF (+G).
    pub follow: bool,
    pub screen: Option<StartScreen>,
    pub start_search: Option<StartSearch>,
    pub start: StartPage,
    /// Open the index once it has two rows to list (--index).
    pub index: bool,
    /// No editor is run and no file written.
    pub secure: bool,
    pub clock: Clock,
    pub maps: Maps,
    pub runtime: Runtime,
    pub write: Writer,
    pub list: Lister,
    /// What a leading ~ in a :write name stands for; `None` when unknown.
    pub home: Option<PathBuf>,
    /// Stdout is a terminal: color_on_quit auto prints in color.
    pub stdout_tty: bool,
    /// What the prompts recall from earlier runs.
    pub history: History,
    /// Tell the terminal how reading the input goes, with OSC 7501.
    pub program_status: bool,
    /// An error from before there was a status line, said on it first.
    pub notice: Option<String>,
}

/// The first page depends on the flags and whether files were named.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum StartPage {
    /// The text.
    #[default]
    Text,
    /// The about page and no text: leaving it quits.
    About,
    /// The about page over the text, which leaving it shows.
    AboutFirst,
    /// vedi's docs as the text, whatever buffer and names are given.
    Docs,
    /// The docs in another vedi, then the text. The docs are read before
    /// there is an app, which starts on the text.
    DocsFirst,
    /// Built-in lessons with their own sample inputs.
    Tutorial,
}

/// What exists once the terminal and the loop do: the copier writes to
/// the terminal; `copied`, the workers' wake and the opener send on the
/// loop's channel.
pub struct Runtime {
    pub copier: Box<dyn Copier>,
    pub copied: Copied,
    /// `None` when the input cannot be read again, as a pipe cannot.
    pub open: Option<Opener>,
    /// The command each input was opened through or colored by, for the
    /// status line.
    pub open_cmd: Option<OpenCmdFor>,
    /// Runs a `--highlight` command on an excerpt; `None` to color no
    /// excerpts.
    pub slice: Option<Runner>,
    /// `None` when an input is not a file.
    pub edit: Option<Editor>,
    /// `None` where no page can be opened from a running vedi.
    pub read_page: Option<PageReader>,
    /// `None` where nothing opens a link.
    pub open_link: Option<LinkOpener>,
    /// The browser handles pages and links without running a program,
    /// so secure mode allows both.
    pub in_page: bool,
    /// Stops vedi alone, on SIGTSTP.
    pub stop: Stop,
    /// Stops vedi's job, the commands it runs too; `None` without job
    /// control.
    pub suspend: Option<Stop>,
    /// The workers regex searches are given to; one that ends a search
    /// the loop stopped waiting on wakes it with `Event::Woken`. `None`
    /// where no thread can start, as on a web page: a regex search is
    /// then made by the loop itself.
    pub workers: Option<Pool>,
    /// How long an event and the draw after it wait on a search before
    /// the loop takes the next event; `None` waits for it to end.
    pub budget: Option<Duration>,
}

/// The line to put at the top: +N, or +N% of the text, which waits
/// for EOF.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum StartLine {
    /// 1-based.
    Line(usize),
    Percent(usize),
}

/// A query to start on, read as the search settings say.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StartSearch {
    /// The cursor on the first match, once read (+/).
    Search(Query),
    /// The cursor on the last match, once the text is read (+?).
    SearchBackward(Query),
    /// The & prompt open on it (+&).
    Filter(Query),
}

/// The view the terminal was showing, so the pager can open on the
/// same rows: the last screenful, scrolled `scrolled_by` rows up, with
/// the cursor at the 1-based (`cursor_row`, `cursor_col`) of that
/// screenful. A zero `cursor_row` leaves the cursor at the top. The
/// status line takes one row, so the terminal's top row is dropped.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub struct StartScreen {
    pub scrolled_by: usize,
    pub cursor_row: usize,
    pub cursor_col: usize,
}
