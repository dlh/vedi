use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

use crate::input::{CARRY_LINES, FILLER, ONCE, RARE, RARE_EVERY, marker, once_at, write_carry};
use crate::pager::{self, Error, Session};

/// A pager and how to run it on a file, or on stdin when there is none.
pub struct Pager {
    pub name: &'static str,
    /// `{vedi}` is the vedi binary, `{minus}` the minus-pager binary,
    /// `{file}` the input, `{plugins}` the plugins.
    argv: &'static [&'static str],
    /// What stands in for `{file}` to read stdin; None drops it.
    stdin: Option<&'static str>,
    /// What follows a marker once its line is drawn.
    drawn: &'static str,
    /// What a failed search prints.
    not_found: &'static str,
    /// What shows once it is ready at the last of `{n}` lines; empty if
    /// nothing but the line does.
    at_end: &'static str,
    /// The key for the last line.
    end: &'static str,
    /// The key for the first line.
    home: &'static str,
    /// The keys that exit.
    quit: &'static str,
    /// How a search's text is sent: as a terminal sends a paste, which
    /// it brackets only for a pager that turns bracketed paste on.
    query: Query,
    /// The keys before the text of the lines to list; None if it has
    /// no filter.
    filter: Option<&'static str>,
    /// Whether it searches what it read from a pipe.
    pipe_search: bool,
}

#[derive(Clone, Copy)]
enum Query {
    /// Keys, in one write with the prompt's.
    Typed,
    Pasted,
    /// Keys, `PROMPT_PAUSE` after the prompt shows.
    Prompted,
}

/// moor searches and filters as each character is typed, so its times
/// cover a search per character: it takes a paste as keys. It prints
/// nothing on a miss; the status line's hint changes after any search.
/// ov draws a tilde row past the last line. streampager's ruler counts
/// the lines read, so it ends in `{n}` once all are. minus is a
/// library, run as `minus-pager`: it loses the keys typed with the `/`
/// that opens its prompt, and reads the prompt's line from stdin, so
/// it searches no pipe.
pub static PAGERS: [Pager; 7] = [
    Pager {
        name: "vedi",
        argv: &["{vedi}", "{file}"],
        stdin: None,
        drawn: "",
        not_found: "not found:",
        at_end: "{n}+1/{n}",
        end: "G",
        home: "g",
        quit: "q",
        query: Query::Pasted,
        filter: Some("&"),
        pipe_search: true,
    },
    Pager {
        name: "less",
        argv: &["less", "-R", "{file}"],
        stdin: None,
        drawn: "",
        not_found: "Pattern not found",
        at_end: "(END)",
        end: "G",
        home: "g",
        quit: "q",
        query: Query::Typed,
        filter: Some("&"),
        pipe_search: true,
    },
    Pager {
        name: "moor",
        argv: &["moor", "{file}"],
        stdin: None,
        drawn: "",
        not_found: "n/p to search",
        at_end: "100%",
        end: "G",
        home: "<",
        quit: "q",
        query: Query::Typed,
        filter: Some("&"),
        pipe_search: true,
    },
    Pager {
        name: "ov",
        argv: &["ov", "{file}"],
        stdin: None,
        drawn: "",
        not_found: "not found:",
        at_end: "~",
        end: "\x1b[F",
        home: "\x1b[H",
        quit: "q",
        query: Query::Typed,
        filter: Some("&"),
        pipe_search: true,
    },
    Pager {
        name: "streampager",
        argv: &["sp", "{file}"],
        stdin: None,
        drawn: "",
        not_found: "No matches",
        at_end: "/{n}",
        end: "G",
        home: "g",
        quit: "q",
        query: Query::Typed,
        filter: None,
        pipe_search: true,
    },
    Pager {
        name: "minus",
        argv: &["{minus}", "{file}"],
        stdin: None,
        drawn: "",
        not_found: "Pattern not found",
        at_end: "",
        end: "G",
        home: "g",
        quit: "q",
        query: Query::Prompted,
        filter: None,
        pipe_search: false,
    },
    Pager {
        name: "vim",
        argv: &[
            "vim",
            "-N",
            "-u",
            "NONE",
            "-i",
            "NONE",
            "-n",
            "-R",
            "--cmd",
            "set rtp^={plugins}/vim-plugin-AnsiEsc ruler",
            "-c",
            "runtime! plugin/cecutil.vim plugin/AnsiEscPlugin.vim",
            "-c",
            "AnsiEsc",
            "{file}",
        ],
        stdin: Some("-"),
        drawn: FILLER.split_at(10).0,
        not_found: "Pattern not found",
        at_end: "{n},1",
        end: "G",
        home: "gg",
        quit: ":q!\r",
        query: Query::Pasted,
        filter: None,
        pipe_search: true,
    },
];

impl Pager {
    pub fn needs_minus(&self) -> bool {
        self.argv.contains(&"{minus}")
    }

    pub fn needs_plugins(&self) -> bool {
        self.argv.iter().any(|a| a.contains("{plugins}"))
    }

    /// The at-end text for n lines.
    fn ready(&self, n: usize) -> String {
        self.at_end.replace("{n}", &n.to_string())
    }

    /// The argv for file, or for stdin when there is none. The plugins
    /// directory and minus-pager's path are made absolute, since a
    /// pager starts in the input's directory.
    pub fn command(
        &self,
        vedi: &Path,
        minus: Option<&Path>,
        file: Option<&OsStr>,
        plugins: Option<&Path>,
    ) -> Vec<OsString> {
        let minus = minus.map(|m| std::path::absolute(m).unwrap_or_else(|_| m.to_path_buf()));
        let plugins = plugins.map(|d| std::path::absolute(d).unwrap_or_else(|_| d.to_path_buf()));
        let plugins = plugins
            .as_deref()
            .unwrap_or(Path::new(""))
            .to_string_lossy();
        let mut argv = Vec::new();
        for a in self.argv {
            match *a {
                "{vedi}" => argv.push(vedi.into()),
                "{minus}" => argv.push(minus.clone().unwrap_or_default().into()),
                "{file}" => {
                    if let Some(f) = file.or(self.stdin.map(OsStr::new)) {
                        argv.push(f.into());
                    }
                }
                _ => argv.push(a.replace("{plugins}", &plugins).into()),
            }
        }
        argv
    }
}

/// The report's rows, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Row {
    FirstScreen,
    EndShown,
    End,
    /// From launch until the last line shows.
    EndTotal,
    Home,
    SearchMiss,
    SearchHit,
    Filter,
    FilterEnd,
    FilterOnce,
    Stdin,
    EndStdin,
    /// `EndTotal`, from stdin.
    EndTotalStdin,
    SearchMissStdin,
    RssFile,
    RssFilter,
    RssStdin,
    /// 1 if a color a line leaves open shows on the lines after it, 0
    /// if not.
    Carries,
}

impl Row {
    pub const ALL: [Row; 18] = [
        Row::FirstScreen,
        Row::EndShown,
        Row::End,
        Row::EndTotal,
        Row::Home,
        Row::SearchMiss,
        Row::SearchHit,
        Row::Filter,
        Row::FilterEnd,
        Row::FilterOnce,
        Row::Stdin,
        Row::EndStdin,
        Row::EndTotalStdin,
        Row::SearchMissStdin,
        Row::RssFile,
        Row::RssFilter,
        Row::RssStdin,
        Row::Carries,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Row::FirstScreen => "first-screen ms",
            Row::EndShown => "end-shown ms",
            Row::End => "end ms",
            Row::EndTotal => "end-total ms",
            Row::Home => "home ms",
            Row::SearchMiss => "search-miss ms",
            Row::SearchHit => "search-hit ms",
            Row::Filter => "filter ms",
            Row::FilterEnd => "filter-end ms",
            Row::FilterOnce => "filter-once ms",
            Row::Stdin => "stdin ms",
            Row::EndStdin => "stdin-end ms",
            Row::EndTotalStdin => "stdin-end-total ms",
            Row::SearchMissStdin => "search-miss stdin ms",
            Row::RssFile => "rss file MB",
            Row::RssFilter => "rss filter MB",
            Row::RssStdin => "rss stdin MB",
            Row::Carries => "carries color",
        }
    }
}

/// The line whose marker means the first screen is up: the last of 23
/// text rows, above vedi's status line or less's prompt.
const FIRST_SCREEN: usize = 23;

pub type Cell = Result<f64, Error>;

/// One run's cells by row. Rows after a failure are absent.
pub type Sample = HashMap<Row, Cell>;

/// How the pagers are run.
pub struct Bench {
    pub vedi: PathBuf,
    /// The minus-pager binary; minus is left out without it.
    pub minus: Option<PathBuf>,
    pub plugins: Option<PathBuf>,
    pub timeout: Duration,
    /// How long a pager rests at a file's end before its home key is
    /// timed.
    pub rest: Duration,
}

/// The rest a run gives: a pager still busy from the jump to the end
/// answers the home key faster than it does a person, who has read the
/// screen first. minus 5.7.2 redrew in under 0.05 ms while busy, and in
/// about half a millisecond after a rest.
pub const HOME_REST: Duration = Duration::from_secs(1);

impl Bench {
    /// Measures p once on file, which has n lines: a session on the file
    /// for the rows down to "search-hit" and "rss file" but "home", one
    /// for "home", one for each filter if p has one, the first of them
    /// for "rss filter", one on stdin for the rows it has, and one on
    /// a small file for "carries color". Pagers run in the file's directory and see its base name,
    /// so a long path does not push their status off the screen.
    pub fn run(&self, p: &Pager, file: &Path, n: usize) -> Sample {
        let mut out = Sample::new();
        // A bare name comes from PATH; a relative path would resolve in
        // the input's directory.
        let vedi = pager::look_path(self.vedi.as_os_str())
            .and_then(|v| std::path::absolute(v).ok())
            .unwrap_or_else(|| self.vedi.clone());
        // A pager that took the machine's memory leaves the file out of
        // the page cache, so the next one would read it from disk.
        if let Err(e) = warm(file) {
            out.insert(Row::FirstScreen, Err(e.into()));
            return out;
        }
        let mut run = Run {
            bench: self,
            p,
            vedi: &vedi,
            file,
            n,
            out: &mut out,
        };
        run.file();
        run.home();
        if let Some(keys) = p.filter {
            run.filter(keys);
            run.filter_once(keys);
        }
        run.stdin();
        run.carry();
        out
    }
}

/// Reads file through, so it is in the page cache.
fn warm(file: &Path) -> io::Result<()> {
    io::copy(&mut File::open(file)?, &mut io::sink()).map(drop)
}

/// A core idle since the last pager's exit starts the next one slowly:
/// vedi after vim measured 6.5 ms to its first screen, 5.2 after ov.
/// The spin wakes it before the clock starts.
fn wake() {
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(100) {}
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / (1 << 20) as f64
}

struct Run<'a> {
    bench: &'a Bench,
    p: &'a Pager,
    vedi: &'a Path,
    file: &'a Path,
    n: usize,
    out: &'a mut Sample,
}

impl Run<'_> {
    fn timeout(&self) -> Duration {
        self.bench.timeout
    }

    fn start(&self, file: Option<&OsStr>, stdin: Option<Stdio>) -> Result<Session, Error> {
        let argv = self.p.command(
            self.vedi,
            self.bench.minus.as_deref(),
            file,
            self.bench.plugins.as_deref(),
        );
        pager::start(self.file.parent(), &argv, stdin)
    }

    fn file(&mut self) {
        wake();
        let t0 = Instant::now();
        let s = self.start(self.file.file_name(), None);
        let Some(mut s) = self.check(Row::FirstScreen, s) else {
            return;
        };
        let first = s.wait(&(marker(FIRST_SCREEN) + self.p.drawn), self.timeout());
        if self.check(Row::FirstScreen, first).is_none() {
            return;
        }
        self.out.insert(Row::FirstScreen, Ok(ms(t0)));

        let t = Instant::now();
        let shown = show_end(&mut s, self.p, self.n, self.timeout());
        let total = ms(t0);
        if !self.record(Row::EndShown, shown.map(|()| ms(t))) {
            return;
        }
        self.out.insert(Row::EndTotal, Ok(total));
        let ready = s.wait(&self.p.ready(self.n), self.timeout());
        if !self.record(Row::End, ready.map(|()| ms(t))) {
            return;
        }

        // Home is timed in a session of its own; a failure here lands on
        // the first search's row.
        let back = home(&mut s, self.p, self.timeout());
        if self.check(Row::SearchMiss, back).is_none() {
            return;
        }
        // The whole file is read now, so each search covers all of it.
        let miss = search_miss(&mut s, self.p, self.timeout());
        if !self.record(Row::SearchMiss, miss) {
            return;
        }
        let hit = search_hit(&mut s, self.p, self.n, self.timeout());
        if !self.record(Row::SearchHit, hit) {
            return;
        }
        self.out
            .insert(Row::RssFile, s.quit(self.p.quit, self.timeout()).map(mb));
    }

    /// Times the home key in a session of its own, after a rest at the
    /// file's end. The rest slows the next thing a pager does, so no
    /// other row is timed after it.
    fn home(&mut self) {
        let end = self.start(self.file.file_name(), None).and_then(|mut s| {
            to_end(&mut s, self.p, self.n, self.timeout())?;
            Ok(s)
        });
        let Some(mut s) = self.check(Row::Home, end) else {
            return;
        };
        thread::sleep(self.bench.rest);
        if !self.record(Row::Home, home(&mut s, self.p, self.timeout())) {
            return;
        }
        if let Err(e) = s.quit(self.p.quit, self.timeout()) {
            self.out.insert(Row::Home, Err(e));
        }
    }

    /// A session for a filter, with no search or filter before it:
    /// vedi's filter would open with a search as its query. The file is
    /// read to its end first, untimed, as it is before the searches. A
    /// failure lands on `row`.
    fn read(&mut self, row: Row) -> Option<Session> {
        let read = self.start(self.file.file_name(), None).and_then(|mut s| {
            to_end(&mut s, self.p, self.n, self.timeout())?;
            home(&mut s, self.p, self.timeout())?;
            Ok(s)
        });
        self.check(row, read)
    }

    /// Lists the lines with `RARE`: the second of them is on no screen
    /// of the text's own first lines.
    fn filter(&mut self, keys: &str) {
        let Some(mut s) = self.read(Row::Filter) else {
            return;
        };
        let shown = marker(2 * RARE_EVERY);
        let first = filter(&mut s, self.p, keys, RARE, &shown, self.timeout());
        if !self.record(Row::Filter, first) {
            return;
        }
        let end = filter_end(&mut s, self.p, self.n, self.timeout());
        if !self.record(Row::FilterEnd, end) {
            return;
        }
        self.out
            .insert(Row::RssFilter, s.quit(self.p.quit, self.timeout()).map(mb));
    }

    /// Lists the one line with `ONCE`: a pager that filters the lines
    /// it draws reads to the end of the text for a screen of them.
    fn filter_once(&mut self, keys: &str) {
        let Some(mut s) = self.read(Row::FilterOnce) else {
            return;
        };
        let shown = marker(once_at(self.n));
        let once = filter(&mut s, self.p, keys, ONCE, &shown, self.timeout());
        if !self.record(Row::FilterOnce, once) {
            return;
        }
        if let Err(e) = s.quit(self.p.quit, self.timeout()) {
            self.out.insert(Row::FilterOnce, Err(e));
        }
    }

    /// Pipes the file into the pager and times the first screen, then
    /// the end, which is the rest of the pipe read; then searches all of
    /// it, from the top, so the search and the RSS are for the whole
    /// input.
    fn stdin(&mut self) {
        let piped = File::open(self.file).and_then(|f| Ok((f, io::pipe()?)));
        let Some((mut f, (r, mut w))) = self.check(Row::Stdin, piped.map_err(Error::from)) else {
            return;
        };
        thread::spawn(move || io::copy(&mut f, &mut w));
        wake();
        let t0 = Instant::now();
        let s = self.start(None, Some(r.into()));
        let Some(mut s) = self.check(Row::Stdin, s) else {
            return;
        };
        let first = s.wait(&(marker(FIRST_SCREEN) + self.p.drawn), self.timeout());
        if self.check(Row::Stdin, first).is_none() {
            return;
        }
        self.out.insert(Row::Stdin, Ok(ms(t0)));

        let t = Instant::now();
        let shown = show_end(&mut s, self.p, self.n, self.timeout());
        let total = ms(t0);
        if self.check(Row::EndStdin, shown).is_none() {
            return;
        }
        self.out.insert(Row::EndTotalStdin, Ok(total));
        let ready = s.wait(&self.p.ready(self.n), self.timeout());
        if !self.record(Row::EndStdin, ready.map(|()| ms(t))) {
            return;
        }
        if self.p.pipe_search {
            // Home is not timed again; a failure there lands on the
            // search's row.
            let c = home(&mut s, self.p, self.timeout())
                .and_then(|_| search_miss(&mut s, self.p, self.timeout()));
            if !self.record(Row::SearchMissStdin, c) {
                return;
            }
        }
        self.out
            .insert(Row::RssStdin, s.quit(self.p.quit, self.timeout()).map(mb));
    }

    /// Reads whether the last line of a file shows in the color its
    /// first line opens and none closes. The first screen must show
    /// it: a pager that draws no colors carries none.
    fn carry(&mut self) {
        let file = self.file.with_file_name("carry.txt");
        let carried = write_carry(&file).map_err(Error::from).and_then(|()| {
            let mut s = self.start(file.file_name(), None)?;
            s.wait(&(marker(FIRST_SCREEN) + self.p.drawn), self.timeout())?;
            if s.colored(&marker(1)) != Some(true) {
                return Err(Error::NoColor);
            }
            to_end(&mut s, self.p, CARRY_LINES, self.timeout())?;
            let carried = s.colored(&marker(CARRY_LINES)) == Some(true);
            s.quit(self.p.quit, self.timeout())?;
            Ok(if carried { 1.0 } else { 0.0 })
        });
        self.out.insert(Row::Carries, carried);
    }

    /// Puts c in row and says whether it is a measurement.
    fn record(&mut self, row: Row, c: Cell) -> bool {
        let ok = c.is_ok();
        self.out.insert(row, c);
        ok
    }

    /// The value, or None with the error in row.
    fn check<T>(&mut self, row: Row, r: Result<T, Error>) -> Option<T> {
        r.map_err(|e| self.out.insert(row, Err(e))).ok()
    }
}

/// Times the home key, from the end to the first line. The key is
/// pressed again after HOME_AGAIN: ov takes it for nothing when it reads
/// it together with the last end key before it.
fn home(s: &mut Session, p: &Pager, timeout: Duration) -> Cell {
    let t = Instant::now();
    let deadline = t + timeout;
    loop {
        s.send(p.home)?;
        match s.wait(&marker(1), HOME_AGAIN.min(timeout)) {
            Ok(()) => return Ok(ms(t)),
            Err(Error::Timeout) if Instant::now() < deadline => {}
            Err(e) => return Err(e),
        }
    }
}

/// How long home waits before it presses the home key again: long, so
/// that a pager slow to go home is not sent a key it reads together
/// with the next ones.
const HOME_AGAIN: Duration = Duration::from_millis(250);

/// How long after its prompt shows a `Query::Prompted` pager is typed
/// to: minus loses the keys that come before its prompt is up.
const PROMPT_PAUSE: Duration = Duration::from_millis(150);

/// Enters text at the prompt the keys in `before` open, and returns
/// when the clock starts: at the first key, or for `Query::Prompted` at
/// the first of the text.
fn enter(
    s: &mut Session,
    p: &Pager,
    before: &str,
    text: &str,
    timeout: Duration,
) -> Result<Instant, Error> {
    let t = Instant::now();
    match p.query {
        Query::Typed => s.send(&format!("{before}{text}\r"))?,
        Query::Pasted => s.send(&format!("{before}\x1b[200~{text}\x1b[201~\r"))?,
        Query::Prompted => {
            s.send(before)?;
            s.wait(before, timeout)?;
            thread::sleep(PROMPT_PAUSE);
            let t = Instant::now();
            s.send(&format!("{text}\r"))?;
            return Ok(t);
        }
    }
    Ok(t)
}

/// Times a search for text that is not there.
fn search_miss(s: &mut Session, p: &Pager, timeout: Duration) -> Cell {
    let t = enter(s, p, "/", "zzzz", timeout)?;
    s.wait(p.not_found, timeout)?;
    Ok(ms(t))
}

/// Times a search from the first line for the text one line of n has,
/// far down.
fn search_hit(s: &mut Session, p: &Pager, n: usize, timeout: Duration) -> Cell {
    let t = enter(s, p, "/", ONCE, timeout)?;
    s.wait(&marker(once_at(n)), timeout)?;
    Ok(ms(t))
}

/// Times listing the lines with `text`, entered after `keys`, to the
/// first screen of them, which has `shown`.
fn filter(
    s: &mut Session,
    p: &Pager,
    keys: &str,
    text: &str,
    shown: &str,
    timeout: Duration,
) -> Cell {
    let t = enter(s, p, keys, text, timeout)?;
    s.wait(shown, timeout)?;
    Ok(ms(t))
}

/// Times the end key in the list of lines with `RARE`, to the last of
/// n. A pager that filters the lines it draws filters back from the end
/// for it, not all of the text. No key is pressed for a list of one
/// screen, which shows that line already: ov takes an end key and the
/// quit after it, read together, for neither.
fn filter_end(s: &mut Session, p: &Pager, n: usize, timeout: Duration) -> Cell {
    let last = marker(n - n % RARE_EVERY);
    let t = Instant::now();
    let deadline = t + timeout;
    let mut poll = Duration::ZERO;
    loop {
        match s.wait(&last, poll) {
            Ok(()) => return Ok(ms(t)),
            Err(Error::Timeout) if Instant::now() < deadline => {}
            Err(e) => return Err(e),
        }
        s.send(p.end)?;
        poll = LIST_END_POLL;
    }
}

/// How often filter_end presses the end key again: seldom enough that
/// the presses, each a redraw of the list, do not slow the filter they
/// time. At 1 ms vedi's 73 ms took 81.
const LIST_END_POLL: Duration = Duration::from_millis(5);

/// How often show_end presses the end key again. It bounds how late the
/// last line is seen after the file is read, so it must be small next
/// to the time being measured: vedi reads the file in under 20 ms. A
/// press costs vedi nothing it can be seen to: at 0.5 ms it takes as
/// long.
pub const END_POLL: Duration = Duration::from_millis(1);

/// Presses the end key until the last of n lines shows, then waits for
/// the pager's at-end text: a pager can show the line and go on working
/// before it takes the next key.
pub fn to_end(s: &mut Session, p: &Pager, n: usize, timeout: Duration) -> Result<(), Error> {
    let deadline = Instant::now() + timeout;
    show_end(s, p, n, timeout)?;
    s.wait(
        &p.ready(n),
        deadline.saturating_duration_since(Instant::now()),
    )
}

/// Presses the end key until the last of n lines shows. The key jumps
/// to the end of what a pager has read so far, so it is pressed again
/// until the file is read.
fn show_end(s: &mut Session, p: &Pager, n: usize, timeout: Duration) -> Result<(), Error> {
    let deadline = Instant::now() + timeout;
    loop {
        s.send(p.end)?;
        match s.wait(&marker(n), END_POLL) {
            Ok(()) => return Ok(()),
            Err(Error::Timeout) if Instant::now() < deadline => {}
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TempDir;
    use crate::input::write_input;

    /// vedi built in the test's profile, by a path relative to the
    /// test's directory, the package's, which is neither the binary's
    /// nor the input's. Not on PATH: changing the environment would
    /// race the other tests. Cargo names the path: where the test
    /// binary sits under the target directory differs by version.
    fn build_vedi() -> PathBuf {
        let exe = std::env::current_exe().unwrap();
        let release = OsStr::new("release");
        let mut build = std::process::Command::new(env!("CARGO"));
        build.args(["build", "-q", "-p", "vedi", "--message-format=json"]);
        if exe.ancestors().any(|p| p.file_name() == Some(release)) {
            build.arg("--release");
        }
        let out = build.stderr(Stdio::inherit()).output().unwrap();
        assert!(out.status.success(), "build: {}", out.status);
        let json = String::from_utf8(out.stdout).unwrap();
        let (_, path) = json.rsplit_once(r#""executable":""#).unwrap();
        let vedi = PathBuf::from(&path[..path.find('"').unwrap()]);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let root = root.canonicalize().unwrap();
        match vedi.canonicalize().unwrap().strip_prefix(&root) {
            Ok(rel) => Path::new("..").join(rel),
            Err(_) => vedi,
        }
    }

    /// Every row is measured on vedi built from this tree, on the other
    /// pagers that are installed, on minus when MINUS names its
    /// minus-pager binary, and on vim when PLUGINS names the directory
    /// of its plugin's checkout. A pager has no rows for a filter it
    /// lacks, or for a search of a pipe it cannot make. vedi carries a
    /// color across lines; another pager may not.
    #[test]
    fn run() {
        let plugins = std::env::var_os("PLUGINS").map(PathBuf::from);
        let minus = std::env::var_os("MINUS").map(PathBuf::from);
        let vedi = build_vedi();
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("in");
        const N: usize = 200;
        write_input(&file, N).unwrap();
        for p in &PAGERS {
            if p.needs_plugins() && plugins.is_none() {
                eprintln!("skipping {}: PLUGINS is not set", p.name);
                continue;
            }
            if p.needs_minus() && minus.is_none() {
                eprintln!("skipping {}: MINUS is not set", p.name);
                continue;
            }
            let bench = Bench {
                vedi: vedi.clone(),
                minus: minus.clone(),
                plugins: plugins.clone(),
                timeout: Duration::from_secs(20),
                rest: Duration::ZERO,
            };
            let argv0 = p
                .command(&bench.vedi, minus.as_deref(), Some(OsStr::new("in")), None)
                .remove(0);
            if pager::look_path(&argv0).is_none() {
                eprintln!("skipping {}: not on PATH", p.name);
                continue;
            }
            let got = bench.run(p, &file, N);
            for row in Row::ALL {
                let filters = matches!(
                    row,
                    Row::Filter | Row::FilterEnd | Row::FilterOnce | Row::RssFilter
                );
                match got.get(&row) {
                    None if filters && p.filter.is_none() => {}
                    None if row == Row::SearchMissStdin && !p.pipe_search => {}
                    Some(Ok(v)) if row == Row::Carries => {
                        assert!(*v == 1.0 || p.name != "vedi", "vedi carries no color");
                    }
                    Some(Ok(v)) if *v > 0.0 => {}
                    c => panic!("{} {} = {c:?}", p.name, row.label()),
                }
            }
        }
    }

    /// Re-pressing the end key adds at most END_POLL to "end ms", so it
    /// must be small next to the tens of ms a pager takes to read the
    /// file.
    #[test]
    fn end_poll() {
        assert!(END_POLL <= Duration::from_millis(1), "{END_POLL:?}");
    }

    /// to_end waits for the pager's at-end text, not just the last line,
    /// since a pager can show the line and go on working.
    #[test]
    fn to_end_ready() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("in");
        write_input(&file, 3).unwrap();
        let argv: Vec<OsString> = ["sh", "-c", r#"cat "$1"; sleep 0.1; echo READY"#, "sh"]
            .into_iter()
            .map(OsString::from)
            .chain([file.into()])
            .collect();
        let mut s = pager::start(None, &argv, None).unwrap();
        let p = Pager {
            at_end: "READY",
            end: "G",
            ..PAGERS[0]
        };
        let t0 = Instant::now();
        to_end(&mut s, &p, 3, Duration::from_secs(5)).unwrap();
        let d = t0.elapsed();
        assert!(
            d >= Duration::from_millis(100),
            "to_end returned after {d:?}, before READY"
        );
        drop(s);
    }

    /// A relative plugins directory is made absolute, since vim starts
    /// in the input's directory.
    #[test]
    fn command_plugins() {
        let want = std::env::current_dir().unwrap().join("rel");
        let want = want.to_str().unwrap();
        for p in PAGERS.iter().filter(|p| p.needs_plugins()) {
            let argv = p.command(
                Path::new("vedi"),
                None,
                Some(OsStr::new("in")),
                Some(Path::new("rel")),
            );
            let argv: Vec<&str> = argv.iter().map(|a| a.to_str().unwrap()).collect();
            for a in &argv {
                assert!(
                    !a.contains("{plugins}") && !a.contains("rtp^=rel"),
                    "{}: {a:?} not resolved",
                    p.name
                );
            }
            assert!(
                argv.iter().any(|a| a.contains(want)),
                "{}: {argv:?} lacks {want:?}",
                p.name
            );
        }
    }

    /// Without a file, a pager reads stdin by its own name for it, or by
    /// none.
    #[test]
    fn command_stdin() {
        let vedi = PAGERS[0].command(Path::new("/v"), None, None, None);
        assert_eq!(vedi, [OsStr::new("/v")]);
        let vim = PAGERS.iter().find(|p| p.name == "vim").unwrap();
        let vim = vim.command(Path::new("/v"), None, None, None);
        assert_eq!(vim.last().map(OsString::as_os_str), Some(OsStr::new("-")));
    }
}
