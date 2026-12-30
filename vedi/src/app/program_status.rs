//! Tells the terminal how reading the input goes, in OSC 7501 reports,
//! for a tab that is not in front: working while the status line says
//! reading… or following…, done once that ends with no one there, idle
//! once a key or the mouse comes, and error while the status line shows
//! a read error. A vedi whose input is read before its first screen
//! reports nothing, as does one with `program_status no`.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::{App, STDIN};
use crate::text::buffer::Buffer;
use crate::view::charset;
use crate::view::screen::Terminal;

/// The most bytes of a message the protocol takes.
const MSG_BYTES: usize = 2048;

/// How the read goes as a frame is drawn.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Now {
    /// The read error the status line shows.
    Error(String),
    /// The read under way, as the status line names it, then the file
    /// it has reached.
    Working(String),
    Rest,
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum State {
    Error(String),
    Working(String),
    /// With what was read.
    Done(String),
    Idle,
}

pub(super) struct ProgramStatus {
    /// Off for a terminal that may show a report, and once vedi quits.
    on: bool,
    /// The state last reported, if any was.
    said: Option<State>,
    /// A key or the mouse came since the last frame.
    seen: bool,
}

impl ProgramStatus {
    pub(super) fn new(on: bool) -> ProgramStatus {
        ProgramStatus {
            on,
            said: None,
            seen: false,
        }
    }

    /// A key or the mouse came: the user is there.
    pub(super) fn seen(&mut self) {
        self.seen = true;
    }

    /// Whether a read was last reported as under way.
    fn working(&self) -> bool {
        matches!(self.said, Some(State::Working(_)))
    }

    /// The report a frame owes the terminal, if its state is news.
    /// `result` is what was read, for when the read ended.
    fn frame(&mut self, now: Now, result: impl FnOnce() -> String) -> Option<String> {
        let next = match (now, &self.said) {
            (Now::Error(e), _) => State::Error(e),
            (Now::Working(what), _) => State::Working(what),
            // A read the user saw end, or a result they have since seen.
            (Now::Rest, Some(State::Working(_) | State::Done(_))) if self.seen => State::Idle,
            (Now::Rest, Some(State::Working(_))) => State::Done(result()),
            // A reload read what the last read could not.
            (Now::Rest, Some(State::Error(_))) => State::Idle,
            (Now::Rest, Some(said)) => said.clone(),
            (Now::Rest, None) => {
                self.seen = false;
                return None;
            }
        };
        self.seen = false;
        self.say(next)
    }

    /// The report a quit owes: a read it cut short is no longer under
    /// way, and a result is seen by the user who quits. An error stays
    /// for them to find.
    fn quit(&mut self) -> Option<String> {
        let report = match self.said {
            Some(State::Working(_) | State::Done(_)) => self.say(State::Idle),
            _ => None,
        };
        self.on = false;
        report
    }

    /// The report `program_status no` owes: what was reported is over,
    /// as far as the terminal is told.
    fn hush(&mut self) -> Option<String> {
        self.seen = false;
        match self.said {
            None => None,
            Some(_) => self.say(State::Idle),
        }
    }

    fn say(&mut self, state: State) -> Option<String> {
        if !self.on || self.said.as_ref() == Some(&state) {
            return None;
        }
        // Each report replaces the last whole, so each names the app.
        let mut pairs = "app=vedi".to_string();
        let (name, msg) = match &state {
            State::Error(e) => ("error", e.as_str()),
            State::Working(what) => ("working", what.as_str()),
            State::Done(result) => ("done", result.as_str()),
            State::Idle => ("idle", ""),
        };
        if !msg.is_empty() {
            pairs.push_str(&format!(":msg={}", STANDARD.encode(one_line(msg))));
        }
        self.said = Some(state);
        Some(format!("\x1b]7501;state={name}:{pairs}\x1b\\"))
    }
}

/// The most files a message names.
const NAMED: usize = 3;

/// The input the read of `buf` has reached, with or without a line of
/// it yet.
fn reached(buf: &Buffer) -> usize {
    buf.parts().len().saturating_sub(1)
}

/// `msg` as the protocol takes it: no control character, which would
/// have the terminal drop the report, no bidi control, which would
/// order what it shows of a name, and no longer than it allows.
fn one_line(msg: &str) -> String {
    let mut out = String::new();
    let shown = |c: &char| !c.is_control() && !charset::is_bidi_control(*c);
    for c in msg.chars().filter(shown) {
        if out.len() + c.len_utf8() > MSG_BYTES {
            break;
        }
        out.push(c);
    }
    out
}

impl<T: Terminal> App<T> {
    /// Reports the state as of this frame, if it changed.
    pub(super) fn report_frame(&mut self) {
        let report = if self.settings.program_status {
            let now = self.now_doing();
            let result = match self.program.working() && now == Now::Rest {
                true => self.read(),
                false => String::new(),
            };
            self.program.frame(now, || result)
        } else {
            self.program.hush()
        };
        self.tell(report);
    }

    /// Reports a quit, if it cut a read short or came upon its result.
    pub(super) fn report_quit(&mut self) {
        let report = self.program.quit();
        self.tell(report);
    }

    fn tell(&mut self, report: Option<String>) {
        if let Some(report) = report {
            self.screen.terminal_mut().write_raw(report.as_bytes());
        }
    }

    /// What the status line says of the read, without its ellipsis.
    fn now_doing(&self) -> Now {
        let buf = self.views.text().buf();
        let name = self.name(reached(buf));
        if let Some(e) = self.read_error() {
            // The reader fails on the input it has reached. A line read
            // again later may fail in any of several, which is not known.
            let failed = match (self.names.len(), buf.finished()) {
                (1, _) | (_, Some(Err(_))) => name,
                _ => None,
            };
            return Now::Error(match failed {
                Some(name) => format!("read error: {e}: {name}"),
                None => format!("read error: {e}"),
            });
        }
        match (self.reading().map(|r| r.trim_end_matches('…')), name) {
            (Some(r), Some(name)) => Now::Working(format!("{r} {name}")),
            (Some(r), None) => Now::Working(r.to_string()),
            (None, _) => Now::Rest,
        }
    }

    /// The file input `part` is, as it was given; stdin has no name.
    fn name(&self, part: usize) -> Option<&str> {
        let name = self.names.get(part)?;
        (name != STDIN).then_some(name.as_str())
    }

    /// What was read: one input's lines, then its name if it has one.
    /// Several inputs are named alone: the status line counts each
    /// one's lines apart, and a sum would match none. Past `NAMED` the
    /// rest are counted, to keep the message one a tab can show.
    fn read(&self) -> String {
        let files: Vec<&str> = (0..self.names.len()).filter_map(|p| self.name(p)).collect();
        if self.names.len() > 1 {
            let named = files[..files.len().min(NAMED)].join(", ");
            return match files.len().saturating_sub(NAMED) {
                0 => named,
                more => format!("{named} and {more} more"),
            };
        }
        let lines = match self.views.text().buf().len() {
            1 => "1 line".to_string(),
            n => format!("{n} lines"),
        };
        match files.first() {
            Some(file) => format!("{lines}: {file}"),
            None => lines,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(pairs: &str) -> Option<String> {
        Some(format!("\x1b]7501;state={pairs}\x1b\\"))
    }

    fn none() -> String {
        String::new()
    }

    fn working(what: &str) -> Now {
        Now::Working(what.into())
    }

    #[test]
    fn reports() {
        let reading = || working("reading");
        let mut p = ProgramStatus::new(true);
        assert_eq!(p.frame(Now::Rest, none), None, "nothing under way");
        assert_eq!(
            p.frame(reading(), none),
            report("working:app=vedi:msg=cmVhZGluZw==")
        );
        assert_eq!(p.frame(reading(), none), None, "no news");
        p.seen();
        assert_eq!(p.frame(reading(), none), None, "a key while working");
        assert_eq!(
            p.frame(Now::Rest, || "2 lines".into()),
            report("done:app=vedi:msg=MiBsaW5lcw==")
        );
        assert_eq!(p.frame(Now::Rest, none), None, "still unseen");
        p.seen();
        assert_eq!(p.frame(Now::Rest, none), report("idle:app=vedi"));
        assert_eq!(p.quit(), None, "nothing cut short");
    }

    #[test]
    fn quit_sees_the_result() {
        let mut p = ProgramStatus::new(true);
        p.frame(working("reading"), none);
        p.frame(Now::Rest, || "2 lines".into());
        assert_eq!(p.quit(), report("idle:app=vedi"));
    }

    #[test]
    fn error_stays_until_it_is_gone() {
        let mut p = ProgramStatus::new(true);
        let error = || Now::Error("read error: x\ty".into());
        // "read error: xy": the tab is dropped.
        let want = report("error:app=vedi:msg=cmVhZCBlcnJvcjogeHk=");
        assert_eq!(p.frame(error(), none), want, "with no work before it");
        p.seen();
        assert_eq!(p.frame(error(), none), None, "a key leaves it");
        assert_eq!(p.quit(), None, "and so does a quit");
        let mut p = ProgramStatus::new(true);
        p.frame(error(), none);
        assert_eq!(p.frame(Now::Rest, none), report("idle:app=vedi"));
    }

    #[test]
    fn message_is_cut_to_the_limit() {
        assert_eq!(one_line(&"é".repeat(2000)).len(), MSG_BYTES);
        assert_eq!(one_line("a\u{202e}b\x07\u{2066}c"), "abc");
        assert_eq!(one_line(&format!("{}é", "a".repeat(2047))).len(), 2047);
    }

    #[test]
    fn quit_ends_work() {
        let mut p = ProgramStatus::new(true);
        p.frame(working("reading"), none);
        assert_eq!(p.quit(), report("idle:app=vedi"));
        assert_eq!(p.frame(working("reading"), none), None);
    }

    #[test]
    fn hush_ends_what_was_reported() {
        let mut p = ProgramStatus::new(true);
        assert_eq!(p.hush(), None, "nothing was reported");
        p.frame(working("reading"), none);
        assert_eq!(p.hush(), report("idle:app=vedi"));
        assert_eq!(p.hush(), None);
        assert_eq!(
            p.frame(working("reading"), none),
            report("working:app=vedi:msg=cmVhZGluZw=="),
            "set on again"
        );
    }

    #[test]
    fn off_reports_nothing() {
        let mut p = ProgramStatus::new(false);
        assert_eq!(p.frame(working("reading"), none), None);
        assert_eq!(p.frame(Now::Rest, none), None);
        assert_eq!(p.quit(), None);
    }
}
