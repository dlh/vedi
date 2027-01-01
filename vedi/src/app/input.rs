//! The input: read again on the key or when a file changes on disk,
//! through one of its open_cmds or as it is.

use std::fmt;
use std::io;
use std::time::{Duration, Instant};

use crate::app::options::{OpenCmdFor, OpenStep, Opener};
use crate::app::{App, Flow};
use crate::text::ansi::ViewStyle;
use crate::text::buffer::{Buffer, Progress};
use crate::text::reader::Gen;
use crate::view::screen::Terminal;

/// How long text waits to be drawn for the colors of its screen, so it
/// is not seen plain and then colored.
pub(super) const COLOR_WAIT: Duration = Duration::from_millis(200);

/// The input's readers: the text's, and one reload's at a time. Each
/// has a generation, and progress from any other is dropped, so a
/// reload given up on never lands.
pub(super) struct Input {
    /// `None` when the input cannot be read again, as a pipe cannot.
    open: Option<Opener>,
    open_cmd: Option<OpenCmdFor>,
    /// The files, in order, by the names their open_cmds match.
    names: Vec<String>,
    /// Which of `names` is stdin: its name is only a label.
    stdin: Vec<bool>,
    /// The step of each file's cycle a reload takes: one of its
    /// open_cmds; `None`, or a step past those, as it is.
    cmd_index: Option<usize>,
    /// The command each file of the text was read through.
    landed: Vec<Option<Vec<String>>>,
    /// The command that colors each file of the text.
    colored: Vec<Option<Vec<String>>>,
    /// The text's reader's generation.
    generation: Gen,
    /// The last generation handed out: a dropped reload's is never
    /// reused, so its reader's data stays dropped.
    last_gen: Gen,
    /// A reload being read.
    next: Option<Pending>,
    /// A change came during the reload: one more after it.
    dirty: bool,
}

/// A reload being read, with its reader's generation.
struct Pending {
    generation: Gen,
    buf: Buffer,
    /// The command each file is read through.
    argvs: Vec<Option<Vec<String>>>,
    highlights: Vec<Option<Vec<String>>>,
    /// Once the text lands, the status line names the command the
    /// cursor's input is read through, unless a read error shows.
    names_open_cmd: bool,
    /// Once read, how long it waits for its colors before it lands.
    color_until: Option<Instant>,
}

/// Why a reload did not start.
pub(super) enum Refused {
    NotAFile,
    Open(io::Error),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::NotAFile => f.write_str("not a file"),
            Refused::Open(e) => write!(f, "reload failed: {e}"),
        }
    }
}

/// Where a reader's progress went.
pub(super) enum Applied {
    /// The text's reader's, for the text's buffer.
    Text(Progress),
    /// A reload's buffer took it.
    Reload,
    /// A dropped reader's.
    Dropped,
}

impl Input {
    /// `generation` is the text's reader's, read through each file's
    /// first open_cmd.
    pub(super) fn new(
        open: Option<Opener>,
        open_cmd: Option<OpenCmdFor>,
        names: Vec<String>,
        stdin: Vec<bool>,
        generation: Gen,
    ) -> Input {
        let landed = pick_open_cmds(open_cmd.as_ref(), &names, &stdin, Some(0));
        let colored = pick_highlights(open_cmd.as_ref(), &names, &stdin, Some(0));
        Input {
            open,
            open_cmd,
            colored,
            names,
            stdin,
            cmd_index: Some(0),
            landed,
            generation,
            last_gen: generation,
            next: None,
            dirty: false,
        }
    }

    /// Reads the input again. One reload runs at a time; a change
    /// during one asks for another after it, which is not refused.
    pub(super) fn reload(&mut self) -> Result<(), Refused> {
        self.reload_then(false)
    }

    /// `reload`; `names_open_cmd` is for `Pending`.
    fn reload_then(&mut self, names_open_cmd: bool) -> Result<(), Refused> {
        let Some(open) = self.open.as_mut() else {
            return Err(Refused::NotAFile);
        };
        if self.next.is_some() {
            self.dirty = true;
            return Ok(());
        }
        let generation = self.last_gen.wrapping_add(1);
        self.last_gen = generation;
        let argvs = pick_open_cmds(
            self.open_cmd.as_ref(),
            &self.names,
            &self.stdin,
            self.cmd_index,
        );
        let highlights = pick_highlights(
            self.open_cmd.as_ref(),
            &self.names,
            &self.stdin,
            self.cmd_index,
        );
        let buf = open(generation, &argvs, &highlights).map_err(Refused::Open)?;
        self.next = Some(Pending {
            generation,
            buf,
            argvs,
            highlights,
            names_open_cmd,
            color_until: None,
        });
        Ok(())
    }

    /// Reads the files through their next open_cmd, or colored by it,
    /// as they are after the last step any has, and
    /// from the first step after that. The step as they are is left
    /// out when no file with the most steps takes it: a `--no-raw`
    /// file has none, and one with fewer is read so by the last. A reload
    /// still being read is dropped: it may be waiting on a command that
    /// never ends.
    pub(super) fn cycle_open_cmd(&mut self) -> Result<(), Refused> {
        if self.open.is_none() {
            return Err(Refused::NotAFile);
        }
        let steps = |n: &String| self.open_cmd.as_ref().map_or_else(Vec::new, |f| f(n));
        let cycles: Vec<_> = self.names.iter().map(steps).collect();
        let count = cycles.iter().map(Vec::len).max().unwrap_or(0);
        let raw = cycles.iter().any(|c| c.len() == count && raw_step(c));
        self.cmd_index = match self.cmd_index {
            Some(i) if i + 1 < count => Some(i + 1),
            Some(_) if raw => None,
            _ => Some(0),
        };
        self.next = None;
        self.dirty = false;
        self.reload_then(true)
    }

    /// Drops the reload a change asked for during the current one.
    pub(super) fn drop_queued(&mut self) {
        self.dirty = false;
    }

    /// The reload's buffer, while one is being read.
    #[inline]
    pub(super) fn reloading(&self) -> Option<&Buffer> {
        self.next.as_ref().map(|p| &p.buf)
    }

    /// Gives a reader's progress to its buffer: a reload's here, the
    /// text's back for the text's.
    #[inline]
    pub(super) fn apply(&mut self, g: Gen, p: Progress) -> Applied {
        if g == self.generation {
            return self.to_text(p);
        }
        match &mut self.next {
            Some(n) if n.generation == g => {
                n.buf.apply(p);
                Applied::Reload
            }
            _ => Applied::Dropped,
        }
    }

    /// A reload read to its end has killed the text's commands, so what
    /// their readers still send is dropped, not reported.
    fn to_text(&self, p: Progress) -> Applied {
        match &self.next {
            Some(n) if n.buf.finished().is_some() => Applied::Dropped,
            _ => Applied::Text(p),
        }
    }

    /// `apply` for the progress of the colors of generation `g`'s text.
    pub(super) fn apply_colors(&mut self, g: Gen, part: usize, p: Progress) -> Applied {
        if g == self.generation {
            return self.to_text(p);
        }
        match &mut self.next {
            Some(n) if n.generation == g => {
                n.buf.apply_colors(part, p);
                Applied::Reload
            }
            _ => Applied::Dropped,
        }
    }

    /// Takes a finished reload for the text's place, with whether the
    /// status line names open_cmd's command once it is there, and
    /// starts the reload a change asked for meanwhile. It waits
    /// `COLOR_WAIT` at most for the colors of its first `lines` lines,
    /// so the colored text on screen is not replaced by a plain one.
    pub(super) fn take_finished(&mut self, lines: usize, now: Instant) -> Option<(Buffer, bool)> {
        let p = self.next.as_mut().filter(|p| p.buf.finished().is_some())?;
        if !p.buf.colored_through(lines) && now < *p.color_until.get_or_insert(now + COLOR_WAIT) {
            return None;
        }
        let p = self.next.take()?;
        self.generation = p.generation;
        (self.landed, self.colored) = (p.argvs, p.highlights);
        if self.dirty {
            self.dirty = false;
            // Not by key, so a refusal has no one to tell.
            let _ = self.reload();
        }
        Some((p.buf, p.names_open_cmd))
    }

    /// When a reload waiting for its colors lands without them.
    pub(super) fn color_wait(&self) -> Option<Instant> {
        self.next.as_ref()?.color_until
    }

    /// The command that colors the text's file `part`.
    pub(super) fn colored_by(&self, part: usize) -> Option<&[String]> {
        self.colored.get(part)?.as_deref()
    }

    /// The command the text's file `part` was read through; `None` as
    /// it is.
    pub(super) fn command_for(&self, part: usize) -> Option<&[String]> {
        self.landed.get(part)?.as_deref()
    }
}

/// Whether a file with these steps has one without a command after
/// them: no `--no-raw` line matches it.
fn raw_step(steps: &[OpenStep]) -> bool {
    !steps.iter().any(|s| s.no_raw)
}

/// The step each file takes at `index` of its open_cmds, or `None` to
/// read it as it is, when `index` is or the file has fewer. A
/// `--no-raw` file takes its last step instead. Stdin, by `stdin`,
/// is read as it is: no command can open it again.
fn pick(
    open_cmd: Option<&OpenCmdFor>,
    names: &[String],
    stdin: &[bool],
    index: Option<usize>,
) -> Vec<Option<OpenStep>> {
    (names.iter().enumerate())
        .map(|(i, n)| {
            if stdin.get(i).copied().unwrap_or(false) {
                return None;
            }
            let steps = open_cmd?(n);
            let last = steps.len().checked_sub(1)?;
            let at = if raw_step(&steps) {
                index?
            } else {
                index.map_or(last, |i| i.min(last))
            };
            steps.into_iter().nth(at)
        })
        .collect()
}

/// What is said of a `--highlight` command that failed with `e` on the
/// file `name`: with several files, the error alone does not say which.
pub fn colors_failed(name: &str, e: &crate::text::buffer::ReadError) -> String {
    format!("open_cmd --highlight: {name}: {e}")
}

/// What is said of a `--highlight` command, `argv`, that printed other
/// text than that of the file `name`: the file is all but plain, and
/// nothing else says why.
pub fn lines_differ(name: &str, argv: &[String]) -> String {
    let cmd = argv.first().map_or("", String::as_str);
    format!("open_cmd: {name}: most lines from {cmd} differ from the file; try without --highlight")
}

/// The command that colors each file at step `index`: a `--highlight`
/// one.
pub fn pick_highlights(
    open_cmd: Option<&OpenCmdFor>,
    names: &[String],
    stdin: &[bool],
    index: Option<usize>,
) -> Vec<Option<Vec<String>>> {
    let steps = pick(open_cmd, names, stdin, index).into_iter();
    steps
        .map(|s| s.filter(|s| s.highlight).map(|s| s.argv))
        .collect()
}

/// The command each file is read through at step `index`; `None` for
/// one read as it is, colored or not.
pub fn pick_open_cmds(
    open_cmd: Option<&OpenCmdFor>,
    names: &[String],
    stdin: &[bool],
    index: Option<usize>,
) -> Vec<Option<Vec<String>>> {
    let steps = pick(open_cmd, names, stdin, index).into_iter();
    steps
        .map(|s| s.filter(|s| !s.highlight).map(|s| s.argv))
        .collect()
}

impl<T: Terminal> App<T> {
    /// Reads the input again. Only the key says that it cannot.
    pub(super) fn reload(&mut self, by_key: bool) -> Flow {
        let started = self.input.reload();
        self.started(started, by_key)
    }

    /// Reads the files through their next open_cmd, or as they are.
    /// The selection goes once the mode has turned: the lines it
    /// covered are not the text the next reload brings, even when this
    /// one fails to open.
    pub(super) fn cycle_open_cmd(&mut self) -> Flow {
        let started = self.input.cycle_open_cmd();
        if !matches!(started, Err(Refused::NotAFile)) {
            self.views.shown.deselect();
        }
        self.started(started, true)
    }

    fn started(&mut self, started: Result<(), Refused>, by_key: bool) -> Flow {
        match started {
            Ok(()) => self.swap_if_done(),
            Err(e) if by_key => Flow::Fail(e.to_string()),
            Err(_) => Flow::Continue,
        }
    }

    /// Puts a finished reload in the text's place, decoded as the view
    /// style has it. Pinned lines keep their input; after `O`, they
    /// stay pinned only where they read the same.
    pub(super) fn swap_if_done(&mut self) -> Flow {
        let lines = self.views.text().cursor().line + self.views.shown.rows();
        let now = (self.clock)();
        let Some((mut buf, names_open_cmd)) = self.input.take_finished(lines, now) else {
            return Flow::Continue;
        };
        buf.set_literal(self.settings.view_style == ViewStyle::Raw);
        let (old, at) = (self.views.text(), self.settings.pin_line);
        // A pin past the end waits for its line, wherever it lands.
        if self.pin_spot.is_none() && at < old.buf().len() {
            self.pin_spot = Some(old.spot(at));
        }
        let pin = self.pin_spot.map_or(at, |s| s.kept(&buf));
        if names_open_cmd && !self.pins_read_the_same(&buf, pin) {
            self.settings.pin_lines = 0;
        }
        if names_open_cmd && !self.columns_read_the_same(&buf) {
            self.settings.pin_columns = 0;
        }
        self.settings.pin_line = pin;
        self.put(buf);
        let b = self.views.text().buf();
        let failed = matches!(b.finished(), Some(Err(_))) || b.read_error().is_some();
        let said = self.warn_colors_ended();
        if names_open_cmd && !failed && !said {
            Flow::Say(self.open_cmd_status())
        } else {
            Flow::Continue
        }
    }

    /// The name input `part` was given as.
    pub(super) fn name_of(&self, part: usize) -> &str {
        self.names
            .get(part)
            .map_or(crate::app::STDIN, String::as_str)
    }

    /// Says what a colors' command ended with before its text was on
    /// show, which went unsaid then: why it failed, or that it printed
    /// other text. Whether one was said.
    pub(super) fn warn_colors_ended(&mut self) -> bool {
        let failed: Vec<_> = self.views.text().buf().colors_errors().collect();
        let said = !failed.is_empty();
        for (part, e) in failed {
            self.warn(colors_failed(self.name_of(part), &e));
        }
        // One file's command may fail and another's print other text.
        self.warn_colors_differ() || said
    }

    /// Says which command printed other text than each file it was to
    /// color, once that can be told; whether one was said.
    pub(super) fn warn_colors_differ(&mut self) -> bool {
        let differ = self.views.text().buf().take_colors_differ();
        let mut said = false;
        for p in differ {
            if let Some(argv) = self.input.colored_by(p) {
                self.warn(lines_differ(self.name_of(p), argv));
                said = true;
            }
        }
        said
    }

    /// Whether the pinned lines read the same in `buf` from line `at`:
    /// another open_cmd may print them elsewhere, or not at all.
    fn pins_read_the_same(&self, buf: &Buffer, at: usize) -> bool {
        let old = self.views.text().buf();
        let (a, b) = (&mut Vec::new(), &mut Vec::new());
        let was = self.settings.pin_line;
        (0..self.settings.pin_lines).all(|i| {
            old.text(was + i, a);
            buf.text(at + i, b);
            at + i < buf.len() && a == b
        })
    }

    /// Whether the pinned columns read the same in `buf`, on the lines
    /// the screen shows: another open_cmd may lay the text out anew.
    fn columns_read_the_same(&mut self, buf: &Buffer) -> bool {
        let (from, cols) = (self.settings.pin_column, self.settings.pin_columns);
        if cols == 0 {
            return true;
        }
        let top = self.views.text_mut().top().line;
        let v = self.views.text();
        let (layout, rows, old) = (v.geometry().layout(), v.rows(), v.buf());
        let held = |text: &[char]| -> Vec<char> {
            let xs = layout.cells(text);
            let at = |i: &usize| (from..from + cols).contains(&xs[*i]);
            (0..text.len()).filter(at).map(|i| text[i]).collect()
        };
        let (a, b) = (&mut Vec::new(), &mut Vec::new());
        (top..(top + rows).min(old.len())).all(|i| {
            old.text(i, a);
            buf.text(i, b);
            i < buf.len() && held(a) == held(b)
        })
    }

    /// Puts `buf` under the text's view, shown or set aside, which keeps
    /// its place; a filter's list and the index are made again from it.
    /// The old buffer's files close with it.
    fn put(&mut self, mut buf: Buffer) {
        self.keep_numbers();
        let swap = |b: &mut Buffer| {
            buf.keep_colors(b);
            *b = buf;
        };
        self.views.text_mut().change_text(swap, &self.step);
        self.slicer.reset();
        self.refilter();
        self.relist_index();
    }
}
