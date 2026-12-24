//! Colors for the lines on screen that a `--highlight` command has yet to
//! reach, from running it on an excerpt around them. A command started
//! mid-file may guess the syntax wrong, so these colors are only drawn,
//! and only until the whole file's reach the line.

use std::io::{Seek, Write};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use crate::sys::proc::Killers;
use crate::sys::{opencmd, spill};
use crate::text::ansi::{Parser, Run};
use crate::text::buffer::{Buffer, Line, body};
use crate::text::source::Source;

/// How long the view rests before a command starts for it, so
/// scrolling starts none.
pub(super) const DEBOUNCE: Duration = Duration::from_millis(40);
/// How long a command has for an excerpt.
const TIMEOUT: Duration = Duration::from_secs(5);
/// The most an excerpt holds.
const CAP: u64 = 1 << 20;
/// How many excerpts of a file may bring nothing before no more of it
/// are tried: a command that reads the file by its name, not the
/// excerpt on stdin, would print the whole file for each.
const MISSES: usize = 3;

/// The lines colored above and below the screen's, and the lines before
/// those that only tell the command the syntax; fewer of each when long
/// lines would pass `CAP`.
const MARGINS: [(usize, usize, usize); 3] = [(1024, 128, 256), (256, 32, 64), (0, 0, 0)];

/// Each line of an excerpt that was kept: the chars the command
/// printed, and their styles. Both empty for a line with styles of its
/// own.
pub type Colors = Vec<(Vec<char>, Vec<Run>)>;

/// Ends a job, started or not.
#[derive(Default)]
pub struct Cancel {
    cancelled: AtomicBool,
    running: Killers,
}

impl Cancel {
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.running.kill_all();
    }
}

/// An excerpt to color, run off the UI thread.
pub struct Job {
    argv: Vec<String>,
    pub(super) name: String,
    pub(super) input: Vec<u8>,
    /// The excerpt's lines whose styles are wanted.
    keep: Range<usize>,
    cancel: Arc<Cancel>,
}

impl Job {
    /// Runs the command, its killer also in `all` for vedi's exit. None
    /// when it fails, is cancelled, takes too long, or prints lines that
    /// read otherwise than those it was given.
    pub fn run(self, all: &Killers) -> Option<Colors> {
        self.run_within(all, TIMEOUT)
    }

    fn run_within(self, all: &Killers, timeout: Duration) -> Option<Colors> {
        let mut file = spill::create().ok()?;
        file.write_all(&self.input).ok()?;
        file.rewind().ok()?;
        let mut cmd = opencmd::filter(&self.argv, self.name.as_ref(), file).ok()?;
        all.add(cmd.killer());
        self.cancel.running.add(cmd.killer());
        // Cancelled before the killer was there to be reached.
        if self.cancel.cancelled.load(Ordering::SeqCst) {
            return None;
        }
        // Kills a command that runs long; `done` dropped ends the wait.
        let (done, waited) = mpsc::channel::<()>();
        let cancel = Arc::clone(&self.cancel);
        thread::spawn(move || {
            if waited.recv_timeout(timeout) == Err(RecvTimeoutError::Timeout) {
                cancel.cancel();
            }
        });
        // Checked as they come: a command printing other lines is not
        // left to print them all.
        let mut same = Same::new(&self.input, self.keep);
        let (mut line, mut chunk) = (Vec::new(), vec![0; 64 * 1024]);
        let most = 4 * self.input.len() + CAP as usize;
        let mut read = 0;
        loop {
            let n = cmd.read(&mut chunk).ok()?;
            if n == 0 {
                break;
            }
            read += n;
            let mut rest = &chunk[..n];
            while let Some(i) = rest.iter().position(|&c| c == b'\n') {
                line.extend_from_slice(&rest[..=i]);
                rest = &rest[i + 1..];
                if !same.line(&line) {
                    self.cancel.cancel();
                    return None;
                }
                line.clear();
            }
            line.extend_from_slice(rest);
            if read > most {
                self.cancel.cancel();
                return None;
            }
        }
        drop(done);
        if cmd.read_error().is_some() || !line.is_empty() && !same.line(&line) {
            return None;
        }
        same.colors()
    }
}

/// Holds a command's lines to an excerpt's, each as it comes, and keeps
/// the styles of those wanted.
struct Same<'a> {
    /// The excerpt's lines the command has yet to print.
    rest: &'a [u8],
    at: usize,
    keep: Range<usize>,
    own: Parser,
    theirs: Parser,
    given: Line,
    printed: Line,
    colors: Colors,
}

impl<'a> Same<'a> {
    fn new(input: &'a [u8], keep: Range<usize>) -> Same<'a> {
        Same {
            rest: input,
            at: 0,
            colors: Vec::with_capacity(keep.len()),
            keep,
            own: Parser::default(),
            theirs: Parser::default(),
            given: Line::default(),
            printed: Line::default(),
        }
    }

    /// Takes the command's next line. False when the excerpt has no
    /// more, or its next reads otherwise, escapes aside.
    fn line(&mut self, printed: &[u8]) -> bool {
        if self.rest.is_empty() {
            return false;
        }
        let end = (self.rest.iter().position(|&c| c == b'\n')).map_or(self.rest.len(), |i| i + 1);
        let (given, rest) = self.rest.split_at(end);
        self.rest = rest;
        let (a, b) = (&mut self.given, &mut self.printed);
        a.text.clear();
        a.runs.clear();
        b.text.clear();
        b.runs.clear();
        self.own.parse(body(given), &mut a.text, &mut a.runs);
        self.theirs.parse(body(printed), &mut b.text, &mut b.runs);
        if a.text != b.text {
            return false;
        }
        if self.keep.contains(&self.at) {
            // A line with styles of its own gets none.
            self.colors.push(if a.unstyled() {
                // Links are the text's to make.
                let runs = b.runs.iter().map(|r| Run {
                    link: None,
                    start: r.start,
                    end: r.end,
                    style: r.style,
                });
                (b.text.clone(), runs.collect())
            } else {
                Default::default()
            });
        }
        self.at += 1;
        true
    }

    /// The styles kept, when the command printed every line.
    fn colors(self) -> Option<Colors> {
        self.rest.is_empty().then_some(self.colors)
    }
}

/// The excerpt for the lines `view` of a file that holds lines `file`:
/// its bytes, which of its lines are kept, and the text's lines those
/// are. None when even the view's own pass `CAP`, or are no longer the
/// lines indexed.
fn excerpt(
    buf: &Buffer,
    view: &Range<usize>,
    file: &Range<usize>,
) -> Option<(Vec<u8>, Range<usize>, Range<usize>)> {
    MARGINS.iter().find_map(|&(context, above, below)| {
        let start = view.start.saturating_sub(above).max(file.start);
        let end = view.end.saturating_add(below).min(file.end);
        let from = start.saturating_sub(context).max(file.start);
        let input = buf.excerpt(from..end, CAP)?;
        Some((input, start - from..end - from, start..end))
    })
}

struct Running {
    id: u64,
    part: usize,
    cover: Range<usize>,
    cancel: Arc<Cancel>,
}

/// Starts a job; its result comes back as `Event::Slice` with the id.
pub type Runner = Box<dyn FnMut(u64, Job)>;

/// What a view asks of the slicer: the lines on screen still to be
/// colored, their file's place among the inputs and its lines, and its
/// command.
pub(super) struct Want<'a> {
    pub view: Range<usize>,
    pub part: usize,
    pub file: Range<usize>,
    pub argv: &'a [String],
    pub name: &'a str,
}

/// One job running, one waiting for the view to rest, and the last
/// one's colors. Lines are the text's, so all go when it is replaced.
#[derive(Default)]
pub(super) struct Slicer {
    run: Option<Runner>,
    next_id: u64,
    waiting: Option<(Range<usize>, Instant)>,
    running: Option<Running>,
    colors: Option<(Range<usize>, Colors)>,
    /// The files, by place, that get no more excerpts: written since
    /// they were read, or `MISSES` of theirs brought nothing. By place,
    /// as a file still being read has lines to come.
    off: Vec<usize>,
    /// The lines of each file, by its place, the command brought
    /// nothing for: not tried again.
    missed: Vec<(usize, Range<usize>)>,
    /// The lines of each file last found too long for an excerpt. One
    /// of each file's, so two files on screen do not take turns
    /// forgetting the other's.
    long: Vec<(usize, Range<usize>)>,
}

fn covers(cover: &Range<usize>, view: &Range<usize>) -> bool {
    cover.start <= view.start && view.end <= cover.end
}

impl Slicer {
    pub(super) fn new(run: Option<Runner>) -> Slicer {
        Slicer {
            run,
            ..Slicer::default()
        }
    }

    pub(super) fn runs_jobs(&self) -> bool {
        self.run.is_some()
    }

    /// Asks for `want`'s colors: a job starts once the same lines have
    /// been asked for `DEBOUNCE`.
    pub(super) fn want(&mut self, want: Option<Want<'_>>, buf: &Buffer, now: Instant) {
        let Some(want) = want else {
            self.waiting = None;
            return;
        };
        let view = &want.view;
        let shown = (self.colors.as_ref()).is_some_and(|(c, _)| covers(c, view));
        // A job for lines the view has left: its colors would take the
        // place of those shown.
        if let Some(r) = &self.running {
            let apart = r.cover.end <= view.start || view.end <= r.cover.start;
            if apart || shown && !covers(&r.cover, view) {
                r.cancel.cancel();
                self.running = None;
            }
        }
        let under_way = (self.running.as_ref()).is_some_and(|r| covers(&r.cover, view));
        if shown || under_way || self.gave_up(want.part, view) {
            self.waiting = None;
            return;
        }
        match &self.waiting {
            Some((lines, due)) if lines == view => {
                if now >= *due {
                    self.start(want, buf);
                }
            }
            _ => self.waiting = Some((view.clone(), now + DEBOUNCE)),
        }
    }

    fn start(&mut self, want: Want<'_>, buf: &Buffer) {
        self.waiting = None;
        if let Some(r) = self.running.take() {
            r.cancel.cancel();
        }
        let Some(run) = &mut self.run else {
            return;
        };
        // A file written since it was read is no longer the lines
        // indexed, any of them; the text read again is asked anew.
        if buf.part_changed(want.part) {
            return self.off.push(want.part);
        }
        let Some((input, keep, cover)) = excerpt(buf, &want.view, &want.file) else {
            self.long.retain(|(p, _)| *p != want.part);
            return self.long.push((want.part, want.view));
        };
        let cancel = Arc::new(Cancel::default());
        self.next_id += 1;
        self.running = Some(Running {
            id: self.next_id,
            part: want.part,
            cover,
            cancel: Arc::clone(&cancel),
        });
        run(
            self.next_id,
            Job {
                argv: want.argv.to_vec(),
                name: want.name.to_string(),
                input,
                keep,
                cancel,
            },
        );
    }

    /// Takes job `id`'s result; false when it is no longer wanted.
    pub(super) fn done(&mut self, id: u64, colors: Option<Colors>) -> bool {
        let Some(r) = self.running.take_if(|r| r.id == id) else {
            return false;
        };
        match colors {
            Some(c) => self.colors = Some((r.cover, c)),
            None => self.miss(r.part, r.cover),
        }
        true
    }

    /// The command brought nothing for `lines` of the file at `part`.
    fn miss(&mut self, part: usize, lines: Range<usize>) {
        self.missed.push((part, lines));
        if self.missed.iter().filter(|(p, _)| *p == part).count() >= MISSES {
            self.missed.retain(|(p, _)| *p != part);
            self.off.push(part);
        }
    }

    /// Whether `view`, lines of the file at `part`, gets no excerpt: one
    /// who asks for the first lines on screen that can be colored
    /// passes these by.
    pub(super) fn gave_up(&self, part: usize, view: &Range<usize>) -> bool {
        let mut tried = self.missed.iter().chain(&self.long);
        self.off.contains(&part) || tried.any(|(_, lines)| covers(lines, view))
    }

    /// Line `i`'s styles, when the last job covered it and it still
    /// reads `text`: a file written in place can hold another line there
    /// than the one colored.
    pub(super) fn line(&self, i: usize, text: &[char]) -> Option<&[Run]> {
        let (cover, colors) = self.colors.as_ref()?;
        let (was, runs) = colors.get(i.checked_sub(cover.start)?)?;
        (!runs.is_empty() && was == text).then_some(runs)
    }

    /// When the waiting job is to start.
    pub(super) fn deadline(&self) -> Option<Instant> {
        self.waiting.as_ref().map(|w| w.1)
    }

    /// The text is another: its lines are not these.
    pub(super) fn reset(&mut self) {
        if let Some(r) = self.running.take() {
            r.cancel.cancel();
        }
        (self.waiting, self.colors) = (None, None);
        self.off.clear();
        self.missed.clear();
        self.long.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(script: &str, input: &str, keep: Range<usize>) -> Job {
        Job {
            argv: ["sh", "-c", script].map(String::from).to_vec(),
            name: "f".into(),
            input: input.into(),
            keep,
            cancel: Arc::default(),
        }
    }

    fn colored(script: &str) -> Option<Vec<bool>> {
        let got = job(script, "a\nb\nc\n", 1..3).run(&Killers::default())?;
        Some(got.iter().map(|(_, runs)| !runs.is_empty()).collect())
    }

    // The command's colors, for the lines kept, when all its lines read
    // as the excerpt's.
    #[test]
    fn styles_of_lines_that_read_the_same() {
        let red = "sed \"s/.*/$(printf '\\033')[31m&$(printf '\\033')[m/\"";
        assert_eq!(colored(red), Some(vec![true, true]));
        for bad in ["sed s/a/A/", "head -n 2", "cat; echo more", "cat; exit 1"] {
            assert_eq!(colored(bad), None, "{bad}");
        }
    }

    // A command that prints another line is ended there, not once it
    // has printed them all.
    #[test]
    fn a_command_printing_other_lines_is_ended() {
        let start = Instant::now();
        for script in ["echo x; sleep 30", "cat; echo more; sleep 30"] {
            let got = job(script, "a\nb\n", 0..1)
                .run_within(&Killers::default(), Duration::from_secs(60));
            assert_eq!(got, None, "{script}");
        }
        assert!(start.elapsed() < Duration::from_secs(20));
    }

    // The third excerpt of a file to bring nothing gives up the file,
    // and no other, until the text is another.
    #[test]
    fn three_misses_give_up_a_file() {
        let mut s = Slicer::default();
        s.miss(1, 100..200);
        s.miss(0, 0..50);
        s.miss(1, 400..500);
        assert!(s.gave_up(1, &(410..420)));
        assert!(!s.gave_up(1, &(600..610)));
        s.miss(1, 800..900);
        assert!(s.gave_up(1, &(600..610)));
        assert!(!s.gave_up(0, &(60..70)));
        s.reset();
        assert!(!s.gave_up(1, &(600..610)));
    }

    #[test]
    fn a_hung_command_is_given_up() {
        let start = Instant::now();
        let got = job("sleep 30", "a\n", 0..1)
            .run_within(&Killers::default(), Duration::from_millis(100));
        assert_eq!(got, None);
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_cancelled_job_runs_nothing_on() {
        let start = Instant::now();
        let job = job("sleep 30", "a\n", 0..1);
        job.cancel.cancel();
        assert_eq!(job.run(&Killers::default()), None);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
