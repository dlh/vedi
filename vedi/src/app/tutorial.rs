//! Practice on ordinary text views. Instructions occupy their own rows
//! so searches, selections and copies reach only the sample inputs.

use super::{App, Focus, Key, KeyCode, Mods, Role, Settings};
use crate::input::action::{Action, Command};
use crate::input::keymap::{Scope, View};
use crate::input::setting::IndexResults;
use crate::text::buffer::Pos;
use crate::view::screen::{Grid, Region, Terminal};
use crate::view::style::{Element, Style};

const HEADER: &str = "JOB  NAME    RESULT";
const JOBS: &str =
    "104  build   passed\n105  test    failed\n106  lint    passed\n107  deploy  failed\n";
const FILES: &[(&str, &str)] = &[
    ("build.log", "build started\nbuild passed\n"),
    (
        "test.log",
        "running tests\nerror: timeout\nretrying\nerror: timeout\nerror: aborted\n",
    ),
    ("lint.log", "checking imports\nno warnings\n"),
    ("deploy.log", "deploy started\nerror: offline\n"),
    (
        "smoke.log",
        "checking health\nerror: unavailable\nerror: no response\n",
    ),
];

const FIRST: usize = 200;
const FAILURES: [usize; 2] = [205, 287];
const FAILURE_LINES: [usize; 2] = [FAILURES[0] - FIRST + 1, FAILURES[1] - FIRST + 1];

fn number_width() -> usize {
    JOBS.split_whitespace().next().unwrap().len()
}

fn long_jobs() -> String {
    use std::fmt::Write;
    let names = ["build", "test", "lint", "deploy", "smoke", "package"];
    let mut jobs = format!("{HEADER}\n");
    for id in FIRST..FIRST + 100 {
        let result = if FAILURES.contains(&id) {
            "failed"
        } else {
            "passed"
        };
        writeln!(jobs, "{id}  {:8}{result}", names[id % names.len()]).unwrap();
    }
    jobs
}

#[derive(Clone, Copy, PartialEq)]
enum Sample {
    Jobs,
    LongJobs,
    Links,
    Files,
}

#[derive(Clone, Copy, PartialEq)]
enum Target {
    Number,
    Column,
    Address,
    Failures,
}

const TEST_JOB: &str = "105";

fn log_url(id: &str) -> String {
    format!("https://example.com/logs/{id}")
}

fn test_line() -> usize {
    HEADER.lines().count()
        + JOBS
            .lines()
            .position(|row| row.starts_with(TEST_JOB))
            .unwrap()
}

fn job_links(links: &mut super::link::Links) -> String {
    use std::fmt::Write;
    let mut text = format!("{HEADER}  LOG\n");
    for (i, row) in JOBS.lines().enumerate() {
        let id = row.split_whitespace().next().unwrap();
        let col = row.chars().count() + 2;
        links.add(
            i + 1,
            col..col + "log".len(),
            super::Linked::Url(log_url(id)),
        );
        writeln!(text, "{row}  \x1b[4mlog\x1b[24m").unwrap();
    }
    text
}

#[derive(Clone, Copy, PartialEq)]
enum Check {
    AtNumber,
    Number,
    Block,
    Width,
    Column,
    Copied,
    Found,
    Next,
    Previous,
    Cleared,
    Filtered,
    AllRows,
    Returned,
    LinkHints,
    TestLink,
    Pinned,
    Scrolled,
    Unpinned,
    Errors,
    Counts,
    Matches,
    Opened,
    Help,
    Binding,
    Closed,
    Explained,
}
use Check::*;

struct Lesson {
    sample: Sample,
    target: Option<Target>,
    aside: Option<Role>,
    title: &'static str,
    goal: &'static str,
    steps: &'static [(&'static str, &'static str, Check)],
}

const LESSONS: &[Lesson] = &[
    Lesson {
        sample: Sample::Jobs,
        target: Some(Target::Number),
        aside: None,
        title: "Select and copy",
        goal: "Copy just the number 104.",
        steps: &[
            ("Down", "Move to job 104", AtNumber),
            ("Shift+Right x3", "Select three digits", Number),
            ("Ctrl+c or y", "Copy 104", Copied),
        ],
    },
    Lesson {
        sample: Sample::Jobs,
        target: Some(Target::Column),
        aside: None,
        title: "Copy a column",
        goal: "Copy all four job numbers.",
        steps: &[
            ("Down  c", "Start a block at 104", Block),
            ("Right x3", "Take three columns", Width),
            ("Down x3", "Extend through 107", Column),
            ("Ctrl+c", "Copy four numbers", Copied),
        ],
    },
    Lesson {
        sample: Sample::LongJobs,
        target: None,
        aside: None,
        title: "Search and jump",
        goal: "Find each failure in the full table.",
        steps: &[
            ("/failed  Enter", "Find the first failure", Found),
            ("n", "Jump to job 287", Next),
            ("N", "Go back to job 205", Previous),
            ("Esc", "Clear the highlights", Cleared),
        ],
    },
    Lesson {
        sample: Sample::Jobs,
        target: Some(Target::Failures),
        aside: None,
        title: "Filter matching lines",
        goal: "Copy only the two failed jobs.",
        steps: &[
            ("&failed  Enter", "Keep jobs 105 and 107", Filtered),
            ("Ctrl+a", "Select both rows", AllRows),
            ("Ctrl+c", "Copy the failures", Copied),
            ("Esc  Esc", "Return to all jobs", Returned),
        ],
    },
    Lesson {
        sample: Sample::Links,
        target: Some(Target::Address),
        aside: None,
        title: "Jump to a link",
        goal: "Copy the address of the test log.",
        steps: &[
            ("S", "Label the links", LinkHints),
            ("label", "Jump to the test log", TestLink),
            ("Y", "Copy the link address", Copied),
        ],
    },
    Lesson {
        sample: Sample::LongJobs,
        target: None,
        aside: None,
        title: "Pin a header",
        goal: "Keep the column names in view.",
        steps: &[
            ("P", "Pin the header", Pinned),
            ("Space", "Page down under it", Scrolled),
            ("P", "Unpin the header", Unpinned),
        ],
    },
    Lesson {
        sample: Sample::Files,
        target: None,
        aside: Some(Role::Index),
        title: "Navigate several files",
        goal: "Find which logs contain errors.",
        steps: &[
            ("/error  Enter", "Search all five logs", Errors),
            ("i", "See counts by file", Counts),
            ("r", "Hide logs with no hits", Matches),
            ("Down  Enter", "Open a matching log", Opened),
        ],
    },
    Lesson {
        sample: Sample::Jobs,
        target: None,
        aside: Some(Role::Help),
        title: "Find a forgotten key",
        goal: "Find the key to follow new lines.",
        steps: &[
            ("h", "Open help", Help),
            ("/follow  Enter", "Find the follow key", Binding),
            ("Esc  Esc", "Leave help", Closed),
            (":explain  Enter", "Press the follow key", Explained),
        ],
    },
];

pub(super) enum LessonKey {
    Open(usize),
    Hint(&'static str),
}

pub(super) enum Seen<'a> {
    Copied(&'a str),
    Explained(Action),
    Opened(usize),
}

struct GuideLayout {
    rows: usize,
    inline: bool,
    separate: bool,
    goal: bool,
}

#[derive(Clone, Copy)]
enum Hint {
    Message(&'static str),
    Step(&'static str, &'static str),
}

/// The first unfinished step and its feedback. Zero names the lesson list.
#[derive(Clone, Copy, Default)]
struct Guide {
    number: usize,
    step: usize,
    hint: Option<Hint>,
    label: Option<char>,
}

impl Guide {
    fn lesson(self) -> Option<&'static Lesson> {
        Some(&LESSONS[self.number.checked_sub(1)?])
    }

    fn target(self) -> Option<String> {
        let rows = JOBS.lines();
        let mut ids = rows
            .clone()
            .map(|row| row.split_whitespace().next().unwrap());
        match self.lesson()?.target? {
            Target::Number => Some(ids.next()?.to_owned()),
            Target::Column => Some(ids.collect::<Vec<_>>().join("\n")),
            Target::Address => Some(log_url(TEST_JOB)),
            Target::Failures => Some(
                rows.filter(|r| r.ends_with("failed"))
                    .map(|r| format!("{r}\n"))
                    .collect(),
            ),
        }
    }

    fn current(self) -> Option<Check> {
        Some(self.lesson()?.steps.get(self.step)?.2)
    }
}

pub(super) struct Tutorial {
    defaults: Settings,
    guide: Guide,
}

impl Tutorial {
    pub(super) fn new(display: &Settings) -> Self {
        Self {
            defaults: Settings {
                end_markers: false,
                theme: display.theme,
                theme_name: display.theme_name,
                truecolor: display.truecolor,
                utf8: display.utf8,
                locale: display.locale,
                ..Settings::default()
            },
            guide: Guide::default(),
        }
    }
}

impl<T: Terminal> App<T> {
    pub(super) fn saw(&mut self, event: Seen<'_>) {
        let Some(guide) = self.guide() else { return };
        let done = match (guide.current(), event) {
            (Some(Copied), Seen::Copied(text)) => guide.target().as_deref() == Some(text),
            (Some(Explained), Seen::Explained(Action::Follow)) => true,
            (Some(Opened), Seen::Opened(line)) => {
                self.met(guide, Matches)
                    && FILES
                        .get(self.views.text().buf().part(line).0)
                        .is_some_and(|(_, s)| s.contains("error"))
            }
            _ => false,
        };
        if done {
            let guide = &mut self.tutorial.as_mut().unwrap().guide;
            guide.step += 1;
            guide.hint = None;
        }
    }

    fn guide(&self) -> Option<Guide> {
        Some(self.tutorial.as_ref()?.guide)
    }

    pub(super) fn in_lesson(&self) -> bool {
        self.guide().is_some_and(|g| g.number != 0)
    }

    /// Zero is the contents. Each visit starts with a fresh cursor, marks
    /// and settings, even when leaving a filter or a pinned header.
    pub(super) fn lesson(&mut self, n: usize) {
        let tutorial = self.tutorial.as_mut().expect("lesson outside tutorial");
        let previous = tutorial.guide.number;
        tutorial.guide = Guide {
            number: n,
            ..Guide::default()
        };
        let settings = tutorial.defaults.clone();
        let mut links = super::link::Links::default();
        let sample;
        let files = match n.checked_sub(1).map(|i| LESSONS[i].sample) {
            None => {
                sample = LESSONS
                    .iter()
                    .enumerate()
                    .map(|(i, lesson)| format!("{}. {}\n", i + 1, lesson.title))
                    .collect::<String>();
                &[("Tutorial", sample.as_str())][..]
            }
            Some(Sample::LongJobs) => {
                sample = long_jobs();
                &[("jobs", sample.as_str())][..]
            }
            Some(Sample::Files) => FILES,
            Some(Sample::Links) => {
                sample = job_links(&mut links);
                &[("jobs", sample.as_str())][..]
            }
            Some(Sample::Jobs) => {
                sample = format!("{HEADER}\n{JOBS}");
                &[("jobs", sample.as_str())][..]
            }
        };
        self.open_text(files, links, settings);
        if n == 0
            && let Some(line) = previous.checked_sub(1)
        {
            self.views.shown.set_cursor(Pos { line, col: 0 });
            self.views.shown.scroll_to_cursor();
        }
    }

    pub(super) fn lesson_key(&self, key: Key) -> Option<LessonKey> {
        let guide = self.guide()?;
        let n = guide.number;
        if self.views.role().is_aside() || key.mods != Mods::NONE {
            return None;
        }
        match key.code {
            KeyCode::Enter if n == 0 && self.views.role() == Role::Text => Some(LessonKey::Open(
                (self.views.shown.cursor().line + 1).min(LESSONS.len()),
            )),
            KeyCode::Char(c @ '1'..='9') => {
                let i = (c as u8 - b'0') as usize;
                if n != 0 && i != n && !(guide.current().is_none() && i == n + 1) {
                    return Some(LessonKey::Hint("q for lessons"));
                }
                (i <= LESSONS.len()).then_some(LessonKey::Open(i))
            }
            _ => None,
        }
    }

    /// A single selection can meet several consecutive steps. Losing it
    /// changes the hint without undoing what the learner already did.
    pub(super) fn update_guide(&mut self) {
        let Some(mut guide) = self.guide() else {
            return;
        };
        let Some(lesson) = guide.lesson() else { return };
        let role = self.views.role();
        if self.focus != Focus::Viewing || guide.step == lesson.steps.len() {
            return;
        }
        if role.is_aside() && lesson.aside != Some(role) {
            return;
        }

        while let Some(check) = guide.current() {
            if !self.met(guide, check) {
                break;
            }
            guide.step += 1;
        }
        guide.label =
            if lesson.sample == Sample::Links && self.hint.as_ref().is_some_and(|h| h.links) {
                self.hint_on_line(test_line())
            } else {
                None
            };
        guide.hint = self.lesson_hint(lesson, guide);
        self.tutorial.as_mut().unwrap().guide = guide;
    }

    fn met(&mut self, guide: Guide, check: Check) -> bool {
        let role = self.views.role();
        let v = &mut self.views.shown;
        let at = v.cursor();
        let start = Pos {
            line: HEADER.lines().count(),
            col: 0,
        };
        match check {
            AtNumber => at.line == start.line,
            Block => v.in_block() && v.selection().map_or(at == start, |s| s.start == start),
            Width => v.selection().is_some_and(|s| {
                s.start == start
                    && s.block
                        .is_some_and(|b| b.cells == (start.col, start.col + number_width()))
            }),
            Number | Column | AllRows => {
                if (check == Column && !v.in_block()) || (check == AllRows && role != Role::List) {
                    return false;
                }
                let Some(selection) = v.selection() else {
                    return false;
                };
                let mut bytes = Vec::new();
                selection.shown(v.buf(), crate::text::ansi::ViewStyle::Raw, &mut bytes);
                guide.target().is_some_and(|t| t.as_bytes() == bytes)
            }
            Copied | Opened | Explained => false,
            Filtered => {
                role == Role::List
                    && self.filter.as_ref().is_some_and(|f| {
                        (0..f.listed())
                            .filter_map(|i| f.line(i))
                            .eq(JOBS.lines().enumerate().filter_map(|(i, s)| {
                                s.ends_with("failed").then_some(start.line + i)
                            }))
                    })
            }
            Returned => role == Role::Text,
            Found | Next | Previous => {
                let [first, last] = FAILURE_LINES;
                v.match_lines() == Some(FAILURE_LINES.as_slice())
                    && at.line == if check == Next { last } else { first }
            }
            Cleared => !v.highlight(),
            LinkHints => self.hint.as_ref().is_some_and(|h| h.links),
            TestLink => {
                self.hint.is_none()
                    && matches!(self.link_here(), Some(super::Linked::Url(url)) if url == log_url(TEST_JOB))
            }
            Pinned | Scrolled => {
                self.settings.pin_line == 0
                    && self.settings.pin_lines == 1
                    && (check == Pinned || v.top().line > self.settings.pin_lines)
            }
            Unpinned => self.settings.pin_lines == 0,
            Errors | Counts | Matches => {
                let Some(lines) = self.views.text().match_lines() else {
                    return false;
                };
                let errors = FILES
                    .iter()
                    .flat_map(|(_, s)| s.lines())
                    .enumerate()
                    .filter_map(|(i, line)| line.contains("error").then_some(i));
                lines.iter().copied().eq(errors)
                    && match check {
                        Counts => role == Role::Index,
                        Matches => {
                            role == Role::Index && self.index_results() == IndexResults::Matches
                        }
                        _ => true,
                    }
            }
            Help => role == Role::Help,
            Binding => {
                if role != Role::Help || !v.highlight() {
                    return false;
                }
                // The learner will use the key back in the text.
                let scope = Scope::View(Some(View::Text));
                let Some(key) = self
                    .bindings
                    .keymap()
                    .find(&Command::of(Action::Follow), scope)
                else {
                    return false;
                };
                let label = super::help::help_glyphs(&key.to_string());
                let line: String = v.buf().line(at.line).text.iter().collect();
                line.split_whitespace().next() == Some(label.as_str())
            }
            Closed => role == Role::Text,
        }
    }

    fn lesson_hint(&mut self, lesson: &Lesson, guide: Guide) -> Option<Hint> {
        let role = self.views.role();
        let check = guide.current()?;
        let message = match check {
            // Help indents the key column by two cells.
            Closed if role == Role::Help && self.views.shown.xoff() > 2 => {
                return Some(Hint::Step("Home", "Reveal the follow key"));
            }
            Closed if role == Role::Help && !self.views.shown.highlight() => {
                return Some(Hint::Step("Esc", "Leave help"));
            }
            TestLink | Copied if lesson.sample == Sample::Links => {
                if self.hint.is_some() {
                    guide
                        .label
                        .is_none()
                        .then_some("Esc  Scroll to job 105 and retry")
                } else {
                    (!self.met(guide, TestLink)).then_some("S  Choose the link on job 105")
                }
            }
            LinkHints if self.hint.is_some() => Some("Esc  Then press uppercase S"),
            Counts | Matches | Opened if !self.met(guide, Errors) => {
                if role == Role::Index {
                    Some("q  Go back and search for errors")
                } else {
                    Some("/error  Enter  Search all five logs")
                }
            }
            Matches | Opened if role != Role::Index => Some("i  See counts by file"),
            Opened if self.index_results() != IndexResults::Matches => {
                Some("r  Hide logs with no hits")
            }
            Next | Previous if self.views.shown.match_lines() != Some(FAILURE_LINES.as_slice()) => {
                Some("/failed  Enter  Find both failures")
            }
            Binding if role != Role::Help => Some("h  Open help"),
            Scrolled if !self.met(guide, Pinned) => Some("g  P  Pin the header"),
            Copied if lesson.target == Some(Target::Number) && !self.met(guide, Number) => {
                Some("Select only 104")
            }
            Copied if lesson.target == Some(Target::Column) && !self.met(guide, Column) => {
                Some("Select only the job numbers")
            }
            AllRows | Copied
                if lesson.target == Some(Target::Failures) && !self.met(guide, Filtered) =>
            {
                Some("&failed  Enter  Keep only failed jobs")
            }
            AllRows | Copied
                if lesson.target == Some(Target::Failures)
                    && !self.met(guide, AllRows)
                    && self.views.shown.selection().is_some() =>
            {
                Some("Ctrl+a  Select both complete rows")
            }
            Errors if role == Role::Index => Some("q  Go back and search for errors"),
            Errors if self.views.shown.highlight() => Some("/error  Enter  Find all errors"),
            Found if self.views.shown.highlight() => Some("/failed  Enter  Find both failures"),
            AtNumber | Number
                if self.views.shown.selection().is_some_and(|s| {
                    s.start.line != HEADER.lines().count()
                        || s.start.col != 0
                        || s.end.line != s.start.line
                        || s.end.col > number_width()
                        || s.newline
                }) =>
            {
                Some("Select only 104")
            }
            Filtered if role == Role::List => Some("Keep only failed jobs"),
            Pinned if self.settings.pin_lines != 0 => Some("P  Unpin the wrong row"),
            Pinned if self.views.shown.cursor().line != 0 => Some("g  Go to the header"),
            _ => None,
        };
        message.map(Hint::Message)
    }

    fn tutorial_intro(&self) -> &'static [&'static str] {
        if self.views.role() != Role::Text {
            return &[];
        }
        const WIDE: &[&str] = &[
            "",
            "Practice on sample text with the default keys.",
            "Each lesson starts fresh. Follow the arrow or explore on your own.",
            "",
        ];
        const NARROW: &[&str] = &[
            "",
            "Practice with the default keys.",
            "Each lesson starts fresh.",
            "Follow the arrow or explore.",
            "",
        ];
        let (width, height) = self.screen.size();
        for intro in [WIDE, NARROW] {
            // Leave a gap after the list, two guide rows and the status line.
            if height >= intro.len() + LESSONS.len() + 4
                && intro.iter().all(|line| line.len() <= width)
            {
                return intro;
            }
        }
        &[]
    }

    /// Keeps the guide just below short samples. The extra row takes
    /// the cursor past the final newline and separates text from keys.
    pub(super) fn practice_rows(&self, available: usize) -> usize {
        let Some(guide) = self.guide() else {
            return available;
        };
        let room = available - self.guide_layout(guide).rows;
        const SAMPLE_WIDTH: usize = HEADER.len() + "  LOG".len() + 2;
        if self.views.role().is_aside() || self.screen.size().0 < SAMPLE_WIDTH {
            return room;
        }
        let sample = match guide.lesson().map(|l| l.sample) {
            None => LESSONS.len() + 1,
            Some(Sample::LongJobs | Sample::Files) => return room,
            Some(_) => HEADER.lines().count() + JOBS.lines().count() + 1,
        };
        room.min(sample)
    }

    fn guide_layout(&self, guide: Guide) -> GuideLayout {
        let (w, h) = self.screen.size();
        const INLINE_NAV_WIDTH: usize = 76;
        let inline = w >= INLINE_NAV_WIDTH;
        let rows = match guide.lesson() {
            None => self.tutorial_intro().len() + 1 + usize::from(h >= LESSONS.len() + 3),
            Some(lesson) => {
                let panel = lesson.steps.len() + 2 + usize::from(!inline);
                // Leave room for the header, four jobs and the status line.
                panel.min(h.saturating_sub(6).max(1))
            }
        }
        .min(h.saturating_sub(2));
        let separate = !inline && rows >= 4;
        let goal = rows >= 3 + usize::from(separate);
        GuideLayout {
            rows,
            inline,
            separate,
            goal,
        }
    }

    pub(super) fn draw_lesson(&self, g: &mut Grid) {
        let Some(guide) = self.guide() else { return };
        let GuideLayout {
            rows,
            inline,
            separate,
            goal,
        } = self.guide_layout(guide);
        if rows == 0 {
            return;
        }
        let n = guide.number;
        let top = self.views.shown.rows();
        let theme = self.theme();
        let width = g.width();
        let key = theme[Element::HelpKey];
        let plain = Style::default();
        let mut put = |x, y, text: &str, style| {
            super::draw::runes(
                g,
                Region::new(0, width),
                x,
                y,
                &text.chars().collect::<Vec<_>>(),
                style,
            );
        };
        if n == 0 {
            if self.views.role().is_aside() {
                put(0, top + rows - 1, "q back to lessons", key);
                return;
            }
            if rows > 1 {
                let i = self.views.text().cursor().line.min(LESSONS.len() - 1);
                put(0, top, LESSONS[i].goal, plain.bold());
                for (y, line) in self.tutorial_intro().iter().enumerate() {
                    put(0, top + 1 + y, line, plain);
                }
            }
            let count = LESSONS.len();
            let mut keys = format!("1-{count} start   Up/Down choose   Enter open   q quit");
            if keys.len() > width {
                keys = format!("1-{count} start  Enter open  q quit");
            }
            put(0, top + rows - 1, &keys, key);
            return;
        }
        let lesson = &LESSONS[n - 1];
        let active = guide.step;
        let aside = self.views.role().is_aside();
        let nav = if aside {
            "q back to lesson".to_owned()
        } else {
            format!("{n} retry   q lessons   Ctrl+q quit vedi")
        };
        let head = usize::from(rows > 1) + usize::from(goal);
        if goal {
            put(0, top + 1, lesson.goal, plain.bold());
        }
        if rows > 1 {
            put(
                0,
                top,
                &format!("{n}/{}  {}", LESSONS.len(), lesson.title),
                plain.bold(),
            );
            if separate {
                put(0, top + rows - 1, &nav, key);
            } else if inline {
                put(width - nav.len(), top, &nav, key);
            }
        }
        if active == lesson.steps.len() && !aside {
            let next = match LESSONS.get(n) {
                Some(next) => format!("{}  Next: {}", n + 1, next.title),
                None => "q  All lessons".to_string(),
            };
            put(0, top + head, &next, key);
            return;
        }
        let room = rows - head - usize::from(separate);
        let first = active.min(lesson.steps.len().saturating_sub(room));
        let label = lesson.steps.iter().map(|(k, _, _)| k.len()).max().unwrap();
        for (i, &(keys, desc, check)) in lesson.steps.iter().enumerate().skip(first).take(room) {
            let y = top + head + i - first;
            if i == active {
                put(0, y, ">", key);
            }
            let (keys, desc) = match guide.hint.filter(|_| i == active) {
                Some(Hint::Message(text)) => {
                    put(2, y, text, plain.bold());
                    continue;
                }
                Some(Hint::Step(k, d)) => (k, d),
                None => (keys, desc),
            };
            let mut buf = [0; 4];
            let keys = match guide.label {
                Some(c) if i == active && check == TestLink => c.encode_utf8(&mut buf),
                _ => keys,
            };
            put(2, y, keys, key);
            put(
                4 + label,
                y,
                desc,
                if i == active { plain.bold() } else { plain },
            );
        }
    }
}
