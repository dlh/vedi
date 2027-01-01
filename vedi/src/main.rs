//! vedi is a pager: view ANSI-colored text, select, copy.

use std::collections::VecDeque;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::panic;
use std::path::Path;
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use vedi::app::slice::Job as SliceJob;
use vedi::app::{
    App, EditAt, Editor, Event, Opener, Page, Runtime, StartPage, Stop, Verdict, colored_text,
    one_page, pick_highlights, pick_open_cmds,
};
use vedi::cli::{self, USAGE};
use vedi::input::config::{self, Config, LoadError};
use vedi::run;
use vedi::sys::proc::{self, Killers};
use vedi::sys::term::{self, Ask, Term};
use vedi::sys::watch::Watch;
use vedi::sys::{clipboard, edit, history, history_file, link, opencmd, tty, words};
use vedi::text::ansi::{ViewStyle, printable};
use vedi::text::buffer::{Buffer, PagedPart, Progress, ReadError, Storage};
use vedi::text::jobs::Pool;
use vedi::text::reader::{self, Gen, Keep, SPILL_AFTER};
use vedi::text::source::{Concat, Source, Squeeze};
use vedi::view::charset::Charset;
use vedi::view::style::Theme;

/// Why vedi stops early; printed once the terminal is put back.
struct Fail {
    msg: String,
    usage: bool,
}

impl From<String> for Fail {
    fn from(msg: String) -> Fail {
        Fail { msg, usage: false }
    }
}

fn main() -> ExitCode {
    // The settings' once read; till then, an error about them is said
    // in the locale's.
    let mut charset = Charset::of_locale(|k| env::var_os(k).map(|v| v.to_string_lossy().into()));
    match run(&mut charset) {
        Ok(code) => code,
        Err(f) => {
            say(&spelled(&f.msg, charset));
            if f.usage {
                let _ = io::stderr().write_all(USAGE.as_bytes());
            }
            ExitCode::FAILURE
        }
    }
}

/// Says `msg` on standard error, which may be a file no more can be
/// written to: `eprintln!` would panic there.
fn say(msg: &str) {
    let _ = writeln!(io::stderr(), "vedi: {msg}");
}

/// `s` with each control spelled `\xNN`, and with `Ascii` each byte
/// above ASCII: a message echoes a file name or flag from anywhere, and
/// stderr may be the terminal.
fn spelled(s: &str, charset: Charset) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() {
            out.push_str(&format!("\\x{:02x}", c as u32));
        } else if vedi::view::charset::is_bidi_control(c) {
            out.push_str(&format!("\\u{{{:04x}}}", c as u32));
        } else if charset == Charset::Ascii && !c.is_ascii() {
            for b in c.encode_utf8(&mut [0; 4]).bytes() {
                out.push_str(&format!("\\x{b:02x}"));
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn run(charset: &mut Charset) -> Result<ExitCode, Fail> {
    let mut args = env::args_os();
    let name = args.next();
    let args: Vec<OsString> = args.collect();
    // Not read as unset: its --secure would be lost with it.
    let env = match env::var("VEDI") {
        Ok(env) => env,
        Err(env::VarError::NotPresent) => String::new(),
        Err(env::VarError::NotUnicode(_)) => {
            return Err(Fail {
                msg: "VEDI: not UTF-8".into(),
                usage: true,
            });
        }
    };
    let less = env::var("LESS").unwrap_or_default();
    // Before the flags are read, by which name says how: a guess at
    // --secure that errs on its side, for that config load alone.
    let secure = cli::secure_env(|k| env::var_os(k));
    let guess = secure || args.iter().any(|a| a == "--secure");
    let by_name = run_by_less_name(name.as_deref(), &env, guess);
    let (mut opts, mut files) = cli::parse_invoked(&args, &env, &less, by_name).map_err(|msg| {
        if let Some(utf8) = cli::utf8_flag(&args, &env) {
            *charset = utf8.charset(*charset);
        }
        Fail { msg, usage: true }
    })?;
    opts.secure |= secure;
    opts.docs_alone_if_secure(&mut files);
    if opts.secure {
        vedi::sys::spill::pass_over_tmpdir();
    }
    let mut stdout = io::stdout().lock();
    if opts.help {
        let _ = stdout.write_all(USAGE.as_bytes());
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(shell) = &opts.completion {
        let _ = stdout.write_all(cli::completion(shell).unwrap_or_default().as_bytes());
        return Ok(ExitCode::SUCCESS);
    }
    if opts.version {
        let _ = match by_name {
            true => writeln!(
                stdout,
                "less {} (vedi {})",
                cli::LESS_VERSION,
                vedi::VERSION
            ),
            false => writeln!(stdout, "vedi {}", vedi::VERSION),
        };
        return Ok(ExitCode::SUCCESS);
    }
    // A flag says the charset for an error about the config; the config
    // and the flags, for any after.
    let locale = *charset;
    let mut cfg = Config::default();
    cfg.settings.locale = locale;
    *charset = opts.settings(&cfg).charset();
    // The default config may be missing; one named with --config may not.
    let path = opts.config.clone().unwrap_or_else(config::path);
    let mut unloaded = false;
    let mut cfg = match config::load(&path, opts.secure) {
        Ok(cfg) => cfg,
        Err(LoadError::NotFound(_)) if opts.config.is_none() => Config::default(),
        // Another user may have named the file: why it does not load,
        // or a line of it, would tell them of a file they cannot read.
        // The status line says only that it did not.
        Err(_) if opts.secure => {
            unloaded = true;
            Config::default()
        }
        Err(LoadError::NotFound(e) | LoadError::Io(e)) => {
            return Err(format!("open {}: {e}", path.display()).into());
        }
        Err(e) => return Err(e.to_string().into()),
    };
    cfg.settings.locale = locale;
    let settings = opts.settings(&cfg);
    let view = settings.view_style;
    let squeeze = settings.squeeze_blank_lines;
    *charset = settings.charset();
    let open_cmd = opts.open_cmd(&cfg, &env::var("LESSOPEN").unwrap_or_default())?;
    let editor = ["VISUAL", "EDITOR"]
        .iter()
        .find_map(|k| env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_else(|| "vi".to_string());
    let lessedit = env::var("LESSEDIT").unwrap_or_default();
    let edit_cmd = opts.edit_cmd(&cfg, &lessedit, &editor)?;
    let open_link_cmd = opts.open_link_cmd(&cfg)?;
    // One that does not split is passed over: it is not vedi's to fault.
    let browser = env::var("BROWSER")
        .ok()
        .and_then(|b| words::split(&b).ok())
        .filter(|argv| !argv.is_empty());
    // A glob brings directories among the files. One would open, fail
    // on its first read and end the text there, with no reload after.
    let (dirs, files): (Vec<OsString>, Vec<OsString>) = files
        .into_iter()
        .partition(|f| f != "-" && Path::new(f).is_dir());
    let skipped = skipped(&dirs);
    if let (true, Some(d)) = (files.is_empty(), dirs.first()) {
        return Err(format!("{}: is a directory", Path::new(d).display()).into());
    }

    let (tx, rx) = mpsc::channel();
    let readers = Readers::default();
    let copies = Killers::default();
    let slices = Killers::default();
    let _kill = KillOnExit(vec![readers.0.clone(), copies.clone(), slices.clone()]);
    let signal_killers = [readers.0.clone(), copies.clone(), slices.clone()];
    proc::catch_size_limit();
    proc::on_ending_signal(move || {
        term::restore_after_panic();
        signal_killers.iter().for_each(Killers::close);
    });
    // The docs first, as `:docs` reads them: leaving them comes to the
    // files, and the exit key there quits here too.
    if opts.start == StartPage::DocsFirst && edit::read_page(Page::Docs)? {
        return Ok(ExitCode::SUCCESS);
    }
    // Before the files, for a low descriptor; missed only if paging.
    let device = term::open();
    let names: Vec<String> = files.iter().map(|f| f.to_string_lossy().into()).collect();
    let stdin: Vec<bool> = files.iter().map(|f| f == "-").collect();
    let first = pick_open_cmds(open_cmd.as_ref(), &names, &stdin, Some(0));
    let highlights = pick_highlights(open_cmd.as_ref(), &names, &stdin, Some(0));
    // Before the first read: the terminal can take seconds to answer
    // before the watch starts, and a change meanwhile must reload.
    let stamped = Watch::stamp(&files);
    let input = if matches!(
        opts.start,
        StartPage::About | StartPage::Docs | StartPage::Tutorial
    ) {
        Input::empty()
    } else {
        open_input(&files, &first, &highlights, Opening::First, &readers.0, 0)
            .map_err(|msg| Fail {
                msg,
                usage: files.iter().all(|f| f == "-"),
            })?
            .squeeze(squeeze)
    };
    let on_disk = input.on_disk;
    let mut buf = if matches!(opts.start, StartPage::Docs | StartPage::Tutorial) {
        // A reader's progress would be applied to the built-in text.
        Buffer::new(Storage::Pieces(Vec::new()), false)
    } else {
        readers.start(input, view, 0, &tx)
    };
    if opts.quit_if_one_page {
        // With no terminal to size, -F still prints what fits the
        // environment's size or 80×25; only paging needs one.
        if let Ok(tty) = File::open("/dev/tty").or_else(|_| File::open("/dev/null")) {
            let size = tty::size(&tty);
            let resize_tx = tx.clone();
            let _resize =
                tty::sigwinch(tty, move |w, h| resize_tx.send(Event::Resize(w, h)).is_ok());
            let below = settings.one_page_rows_below;
            let seps = settings.file_separators;
            if wait_one_page(&mut buf, &rx, size, below, seps, view, *charset) {
                for (part, e) in buf.colors_errors() {
                    let name = names.get(part).map_or(vedi::app::STDIN, String::as_str);
                    say(&spelled(&vedi::app::colors_failed(name, &e), *charset));
                }
                for part in buf.take_colors_differ() {
                    if let Some(argv) = highlights.get(part).and_then(Option::as_ref) {
                        let name = names.get(part).map_or(vedi::app::STDIN, String::as_str);
                        say(&spelled(&vedi::app::lines_differ(name, argv), *charset));
                    }
                }
                printed(print_text(&mut stdout, &buf, view, *charset))?;
                if let Some(msg) = &skipped {
                    say(&spelled(msg, *charset));
                }
                return Ok(ExitCode::SUCCESS);
            }
        }
    }
    drop(stdout);

    let default_hook = panic::take_hook();
    let hook_killers = [readers.0.clone(), copies.clone(), slices.clone()];
    panic::set_hook(Box::new(move |info| {
        term::restore_after_panic();
        default_hook(info);
        // A thread's panic would leave the pager running on a restored
        // terminal, so it ends the process. exit runs no Drop, so
        // `KillOnExit` cannot.
        if thread::current().name() != Some("main") {
            hook_killers.iter().for_each(Killers::close);
            std::process::exit(2);
        }
    }));
    // The mixed theme is drawn in 24-bit color, which a terminal says it
    // has in COLORTERM.
    let truecolor = matches!(env::var("COLORTERM").as_deref(), Ok("truecolor" | "24bit"));
    // Asked even with default_colors palette, for :default_colors mixed
    // to have them, and with every element colored, for the selection to
    // know the palette. The Linux console prints an OSC it does not know.
    let console = env::var("TERM").is_ok_and(|t| t == "linux");
    let ask = if truecolor && !console {
        Ask::Colors
    } else {
        Ask::KeyboardOnly
    };
    // What follows, down to `answered`, needs none of the terminal's
    // answers: it is done while they come.
    let legacy = term::legacy(&env::var("TERM").unwrap_or_default());
    let (mut term, mut events) = device
        .and_then(|d| Term::enter(d, ask, *charset, !legacy))
        .map_err(|e| e.to_string())?;
    // Once the terminal is up: until then a stop has nothing to undo.
    let stopping = [readers.0.clone(), copies.clone(), slices.clone()];
    let continuing = stopping.clone();
    let stop_tx = tx.clone();
    proc::on_stop_signal(
        move || {
            stopping.iter().for_each(Killers::stop_all);
            stop_tx.send(Event::Suspend).is_ok()
        },
        move || continuing.iter().for_each(Killers::continue_all),
    );
    let (copied_tx, wake_tx, link_tx) = (tx.clone(), tx.clone(), tx.clone());
    let runtime = Runtime {
        copied: Arc::new(move || {
            let _ = copied_tx.send(Event::Copied);
        }),
        copier: clipboard::pick(
            opts.clipboard_cmd(&cfg),
            opts.secure,
            &env::var("TERM_PROGRAM").unwrap_or_default(),
            &env::var("TERM").unwrap_or_default(),
            term.raw_writer(),
            copies.clone(),
        ),
        workers: Some(Pool::new(Arc::new(move || {
            let _ = wake_tx.send(Event::Woken);
        }))),
        open_cmd,
        slice: Some({
            let (slices, tx) = (slices.clone(), tx.clone());
            Box::new(move |id, job: SliceJob| {
                let (slices, tx) = (slices.clone(), tx.clone());
                thread::spawn(move || {
                    let _ = tx.send(Event::Slice(id, job.run(&slices)));
                });
            })
        }),
        edit: on_disk.then(|| {
            let files = files.clone();
            Box::new(move |part: usize, at| {
                let Some(f) = files.get(part) else {
                    return Err("not a file".to_string());
                };
                let line = match at {
                    EditAt::Line(n) => n,
                    EditAt::Text { text, near } => edit::line_in(f, &text, near).unwrap_or(1),
                    EditAt::Squeezed(n) => edit::unsqueezed_in(f, n).unwrap_or(n),
                };
                edit::edit(edit_cmd.as_deref(), f, line)
            }) as Editor
        }),
        read_page: Some(Box::new(edit::read_page)),
        open_link: Some(Box::new(move |url| {
            let tx = link_tx.clone();
            let failed = Box::new(move |why| {
                let _ = tx.send(Event::LinkFailed(why));
            });
            link::open(open_link_cmd.as_deref(), browser.as_deref(), url, failed)
        })),
        in_page: false,
        stop: Box::new(proc::stop),
        suspend: proc::job_control().then(|| {
            let stopping = [readers.0.clone(), copies.clone(), slices.clone()];
            Box::new(move || {
                stopping.iter().for_each(Killers::stop_all);
                proc::stop_job();
            }) as Stop
        }),
        budget: Some(vedi::app::SEARCH_FOR),
        open: on_disk.then(|| {
            let (files, readers, tx) = (files.clone(), readers.clone(), tx.clone());
            Box::new(
                move |generation, argvs: &[Option<Vec<String>>], highlights: &[_]| {
                    let input = open_input(
                        &files,
                        argvs,
                        highlights,
                        Opening::Again,
                        &readers.0,
                        generation,
                    )
                    .map_err(io::Error::other)?
                    .squeeze(squeeze);
                    Ok(readers.start(input, view, generation, &tx))
                },
            ) as Opener
        }),
    };
    // less keeps no history file for these.
    let less_off =
        opts.less_flags && matches!(env::var("LESSHISTFILE").as_deref(), Ok("-" | "/dev/null"));
    let history_path =
        history::path().filter(|_| !opts.secure && !less_off && opts.start != StartPage::Tutorial);
    let history = history_path
        .as_ref()
        .map(|p| history::load(p, settings.history_size));
    let watch = on_disk.then(|| {
        let tx = tx.clone();
        stamped.watch(move || {
            let _ = tx.send(Event::Changed);
        })
    });
    term.answered(&mut events).map_err(|e| e.to_string())?;
    cfg.settings.set_mixed(Theme::mixed(&events.colors));
    cfg.settings.palette = events.colors.palette;
    cfg.settings.truecolor = truecolor;
    let mut app_opts = opts.app(&files, &cfg, runtime);
    if let Some(history) = history {
        app_opts.history = history;
    }
    app_opts.notice = unloaded.then(|| "config not loaded".to_string());
    app_opts.program_status = !legacy;
    let mut app = App::new(term, buf, 0, app_opts);
    if let Some(msg) = skipped {
        app.warn(msg);
    }
    events.spawn(tx.clone());
    drop(tx);
    let kept = run::run(&mut app, rx);
    // The watch ends before the terminal is put back.
    drop(watch);
    let exited = app.exited();
    let (added, size) = app.added_history();
    drop(app);
    if let Some(p) = &history_path
        && let Err(e) = history_file::save(p, &added, size)
    {
        let msg = format!("save history to {}: {e}", p.display());
        say(&spelled(&msg, *charset));
    }
    if let Some(text) = kept {
        let mut out = io::stdout().lock();
        printed(out.write_all(&text).and_then(|()| out.flush()))?;
    }
    Ok(match exited && edit::under_page() {
        true => ExitCode::from(edit::EXITED),
        false => ExitCode::SUCCESS,
    })
}

/// Whether `name`, the name vedi was run by, is the config's
/// `less_names`. The config is the one `$VEDI` names, else the default:
/// the command line cannot be read before this says whose flags it
/// holds. A config that does not load names nothing here, and is
/// reported once it is read for the run.
fn run_by_less_name(name: Option<&OsStr>, env: &str, secure: bool) -> bool {
    let name = name.and_then(|n| Path::new(n).file_name());
    let Some(name) = name.and_then(OsStr::to_str).filter(|&n| n != "vedi") else {
        return false;
    };
    let (named, secure) = match cli::parse(&[], env) {
        Ok((o, _)) => (o.config, secure || o.secure),
        Err(_) => (None, secure),
    };
    let cfg = config::load(&named.unwrap_or_else(config::path), secure).unwrap_or_default();
    match &cfg.less_names {
        Some(names) => names.iter().any(|n| n == name),
        None => config::LESS_NAMES.contains(&name),
    }
}

/// How vedi ends once the text was written to standard output. A write
/// past the limit on a file's size is an error: its signal, caught for
/// `:write` to go on, no longer ends vedi and says so. Any other is
/// none, as of a reader that closed its pipe with all it wanted.
fn printed(r: io::Result<()>) -> Result<(), Fail> {
    match r {
        Err(e) if e.raw_os_error() == Some(libc::EFBIG) => Err(format!("write stdout: {e}").into()),
        _ => Ok(()),
    }
}

/// What to say of the directories left out of the files, if any.
fn skipped(dirs: &[OsString]) -> Option<String> {
    match dirs {
        [] => None,
        [d] => Some(format!("skipped {}: a directory", Path::new(d).display())),
        _ => Some(format!("skipped {} directories", dirs.len())),
    }
}

/// The inputs, opened: their sources in order, and where the buffer
/// finds their bytes again.
struct Input {
    src: Concat,
    storage: Storage,
    /// Every input is a regular file, to watch and read again.
    on_disk: bool,
    /// The `--highlight` command of each file that has one, at the
    /// file's place.
    colors: Vec<Option<Colors>>,
    /// Each run of blank lines in the colors is read as one, as the
    /// text's are.
    squeezed: bool,
}

/// A file's `--highlight` command, run when the file's turn comes: one
/// for each file at once is thousands to start before the first screen.
enum Colors {
    /// On `file`, its stdin.
    Run {
        argv: Vec<String>,
        name: OsString,
        file: File,
    },
    /// The file could not be opened for it.
    Unstarted(ReadError),
}

impl Colors {
    /// What the command prints, the command started as one of
    /// `reading`'s. `None` when `running` starts none for it: the
    /// reading has ended, or vedi is exiting.
    fn start(self, running: &Killers, reading: Gen) -> Option<Box<dyn Source>> {
        let (argv, name, file) = match self {
            Colors::Run { argv, name, file } => (argv, name, file),
            Colors::Unstarted(e) => return Some(Box::new(Unstarted(Some(e)))),
        };
        let run = || opencmd::filter(&argv, &name, file);
        Some(match running.start(reading, run, opencmd::Cmd::killer)? {
            Ok(c) => Box::new(c),
            Err(e) => {
                let msg = format!("exec {}: {e}", argv[0]);
                Box::new(Unstarted(Some(ReadError::Command(msg))))
            }
        })
    }
}

/// The colors of a file whose command did not start: no lines, then
/// why.
struct Unstarted(Option<ReadError>);

impl Source for Unstarted {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Ok(0)
    }

    fn read_error(&mut self) -> Option<ReadError> {
        self.0.take()
    }
}

impl Input {
    /// With each run of blank lines read as one, for
    /// squeeze_blank_lines: the text is no longer its files', so it is
    /// kept as a pipe's is, and the colors' lines are cut as the text's.
    fn squeeze(self, on: bool) -> Input {
        if !on {
            return self;
        }
        Input {
            src: self.src.squeeze(),
            storage: Storage::Pieces(Vec::new()),
            squeezed: true,
            ..self
        }
    }

    /// No text, for --about: stdin is left unread.
    fn empty() -> Input {
        Input {
            src: Concat::new(vec![Box::new(io::empty())]),
            storage: Storage::Pieces(Vec::new()),
            on_disk: false,
            colors: Vec::new(),
            squeezed: false,
        }
    }
}

/// Stdin a character device has nothing piped in. /dev/null is one
/// too, so it is refused like a terminal, not paged as empty text.
fn stdin_is_char_device() -> bool {
    use std::os::fd::AsFd;
    use std::os::unix::fs::FileTypeExt;
    io::stdin()
        .as_fd()
        .try_clone_to_owned()
        .and_then(|fd| File::from(fd).metadata())
        .is_ok_and(|md| md.file_type().is_char_device())
}

/// Whether the files were opened before. Reopened, each must still be a
/// regular file: one swapped for a FIFO or a device would block the
/// open on the UI thread or never end.
#[derive(Clone, Copy, PartialEq)]
enum Opening {
    First,
    Again,
}

/// Opens `name` for a command to read, when it is a regular file.
/// Without blocking: a name that is a FIFO by now would wait for a
/// writer.
fn open_regular(name: &OsStr) -> io::Result<Option<File>> {
    let mut how = OpenOptions::new();
    how.read(true).custom_flags(libc::O_NONBLOCK);
    let f = how.open(name)?;
    Ok(f.metadata()?.is_file().then_some(f))
}

/// Opens the files, each a part, or stdin when there are none; "-"
/// names stdin. A file given a command in `argvs`, by its place, is
/// read through it: a regular file is the command's stdin, and any
/// other is left for the command to open by name. Each command joins
/// `running` as it starts, as one of `reading`'s: a later open may
/// block, and a signal must still reach it.
/// A regular file read as it is, with a command in `highlights`, is
/// opened for that command to color, which `Readers::start` runs.
/// The text is paged from disk only when
/// every input is a regular file read as it is; a command's output
/// and a pipe can be read only once.
fn open_input(
    files: &[OsString],
    argvs: &[Option<Vec<String>>],
    highlights: &[Option<Vec<String>>],
    opening: Opening,
    running: &Killers,
    reading: Gen,
) -> Result<Input, String> {
    let stdin = [OsString::from("-")];
    let names = if files.is_empty() { &stdin[..] } else { files };
    if names.iter().any(|n| n == "-") && stdin_is_char_device() {
        return Err("no input: give a file or pipe something in".into());
    }
    let mut parts: Vec<Box<dyn Source>> = Vec::new();
    let mut paged = Some(Vec::new());
    let mut on_disk = true;
    let mut colors: Vec<Option<Colors>> = Vec::new();
    for (i, name) in names.iter().enumerate() {
        if name == "-" {
            on_disk = false;
            parts.push(Box::new(io::stdin()));
            colors.push(None);
            continue;
        }
        let mut color = None;
        let shown = Path::new(name).display();
        match argvs.get(i).and_then(Option::as_ref) {
            Some(argv) => {
                let md = fs::metadata(name).map_err(|e| format!("stat {shown}: {e}"))?;
                if opening == Opening::Again && !md.is_file() {
                    return Err(format!("{shown}: not a regular file"));
                }
                on_disk &= md.is_file();
                let c = if md.is_file() {
                    match open_regular(name).map_err(|e| format!("open {shown}: {e}"))? {
                        Some(f) => opencmd::filter(argv, name, f),
                        None => return Err(format!("{shown}: not a regular file")),
                    }
                } else {
                    // A named pipe is the command's to open: opened
                    // here too, the second reader would wait for a
                    // writer that has been and gone.
                    opencmd::open(argv, name)
                };
                let c = c.map_err(|e| format!("exec {}: {e}", argv[0]))?;
                running.add_for(reading, c.killer());
                parts.push(Box::new(c));
                paged = None;
            }
            None => {
                let mut how = OpenOptions::new();
                how.read(true);
                if opening == Opening::Again {
                    // Lest a FIFO wait for a writer; a regular file
                    // reads the same.
                    how.custom_flags(libc::O_NONBLOCK);
                }
                let f = how.open(name).map_err(|e| format!("open {shown}: {e}"))?;
                let regular = f.metadata().is_ok_and(|m| m.is_file());
                if opening == Opening::Again && !regular {
                    return Err(format!("{shown}: not a regular file"));
                }
                on_disk &= regular;
                if let Some(argv) = highlights.get(i).and_then(Option::as_ref)
                    && regular
                {
                    color = match open_regular(name) {
                        Ok(Some(file)) => Some(Colors::Run {
                            argv: argv.clone(),
                            name: name.clone(),
                            file,
                        }),
                        Ok(None) => None,
                        Err(e) => {
                            let msg = format!("exec {}: {e}", argv[0]);
                            Some(Colors::Unstarted(ReadError::Command(msg)))
                        }
                    };
                }
                if let Some(p) = &mut paged {
                    let file = f.try_clone().map_err(|e| format!("open {shown}: {e}"))?;
                    p.push(PagedPart::new(file));
                }
                parts.push(Box::new(f));
            }
        }
        colors.push(color);
    }
    let storage = match paged {
        Some(p) if on_disk => Storage::Paged(p),
        _ => Storage::Pieces(Vec::new()),
    };
    Ok(Input {
        src: Concat::new(parts),
        storage,
        on_disk,
        colors,
        squeezed: false,
    })
}

/// The commands reading the inputs, killed when vedi exits and when a
/// reload replaces them: a reader blocked on one would otherwise keep
/// it running. A list of their own: a reload must not kill a copy
/// under way.
#[derive(Clone, Default)]
struct Readers(Killers);

/// The most `--highlight` commands run at once.
const COLOR_JOBS: usize = 8;

impl Readers {
    /// An empty buffer for `input`, its reader started on `generation`
    /// and sending to `tx`. The commands of the readings before it are
    /// killed once it ends, as the app then swaps it in: until then the
    /// old text is still read and shown.
    fn start(&self, input: Input, view: ViewStyle, generation: Gen, tx: &Sender<Event>) -> Buffer {
        let keep = match input.storage {
            Storage::Paged(_) => Keep::InPlace,
            _ => Keep::Pieces { spill: SPILL_AFTER },
        };
        let mut buf = Buffer::new(input.storage, view == ViewStyle::Raw);
        let mut colors = VecDeque::new();
        for (part, c) in input.colors.into_iter().enumerate() {
            if let Some(c) = c {
                buf.take_colors(part);
                colors.push_back((part, c));
            }
        }
        // One `SPILL_AFTER` in memory for all of them together.
        let n = colors.len();
        let spill = SPILL_AFTER / n.max(1) as u64;
        // The files in order, each when a thread is free.
        let colors = Arc::new(Mutex::new(colors));
        let jobs = thread::available_parallelism().map_or(1, usize::from);
        for _ in 0..n.min(jobs).min(COLOR_JOBS) {
            let (colors, tx, running) = (Arc::clone(&colors), tx.clone(), self.0.clone());
            let squeezed = input.squeezed;
            let color = move || {
                loop {
                    let next = colors.lock().ok().and_then(|mut c| c.pop_front());
                    let Some((part, c)) = next else { return };
                    let Some(mut src) = c.start(&running, generation) else {
                        return;
                    };
                    if squeezed {
                        src = Box::new(Squeeze::new(src));
                    }
                    let mut heard = true;
                    let keep = Keep::Pieces { spill };
                    reader::run(Concat::new(vec![src]), keep, generation, |g, p| {
                        heard = tx.send(Event::Colors(g, part, p)).is_ok();
                        heard
                    });
                    // No one is left to color for.
                    if !heard {
                        return;
                    }
                }
            };
            thread::Builder::new()
                .name("vedi-colors".into())
                .spawn(color)
                .expect("spawn colors thread");
        }
        let (tx, running) = (tx.clone(), self.0.clone());
        // Never joined: a tty stdin blocks.
        reader::spawn(input.src, keep, generation, move |g, p| {
            let done = matches!(p, Progress::Done { .. });
            let ok = tx.send(Event::Progress(g, p)).is_ok();
            // After the send, so the swap is queued ahead of the old
            // reader's end.
            if done {
                running.end_before(generation);
            }
            ok
        });
        buf
    }
}

/// Kills the commands when vedi exits, however it does.
struct KillOnExit(Vec<Killers>);

impl Drop for KillOnExit {
    fn drop(&mut self) {
        self.0.iter().for_each(Killers::close);
    }
}

/// -F before any screen exists: applies the reader's progress until the
/// text outgrows the screen or ends, and reports whether to print it
/// instead of paging. Deciding first keeps short text from flashing
/// through the alternate screen. A resize makes a decision at the new
/// size.
fn wait_one_page(
    buf: &mut Buffer,
    rx: &Receiver<Event>,
    (mut w, mut h): (usize, usize),
    below: usize,
    seps: bool,
    view: ViewStyle,
    charset: Charset,
) -> bool {
    loop {
        match one_page(buf, w, h, below, seps, charset) {
            // The colors are part of what is printed.
            Verdict::Print if view != ViewStyle::Color || !buf.coloring() => return true,
            Verdict::Page => return false,
            Verdict::Print | Verdict::Undecided => {}
        }
        // One event, then whatever is queued, so a burst is measured once.
        let mut ev = rx.recv();
        loop {
            match ev {
                Ok(Event::Progress(_, p)) => buf.apply(p),
                Ok(Event::Colors(_, part, p)) => buf.apply_colors(part, p),
                Ok(Event::Resize(nw, nh)) => (w, h) = (nw, nh),
                // Only the reader and the resize thread send before the
                // app exists.
                Ok(_) => {}
                Err(_) => return false,
            }
            match rx.try_recv() {
                Ok(e) => ev = Ok(e),
                Err(_) => break,
            }
        }
    }
}

/// -F printing the text: its chars, colors and links, and no other
/// escape or control, so text from anywhere cannot act on the terminal;
/// the colors only as `view` shows them, the chars as `charset` lets
/// them through.
fn print_text(
    w: &mut dyn Write,
    buf: &Buffer,
    view: ViewStyle,
    charset: Charset,
) -> io::Result<()> {
    let mut text = Vec::new();
    if buf.colored() && view == ViewStyle::Color {
        text = colored_text(buf);
    } else {
        buf.write_to(&mut text)?;
    }
    w.write_all(&printable(&text, view, charset))?;
    w.flush()
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;
