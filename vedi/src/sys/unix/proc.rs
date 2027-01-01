//! Runs commands in process groups of their own, so a kill reaches
//! what they started.
#![allow(unsafe_code)]

use std::fs::{self, File};
use std::io::{self, Read, Seek};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Once, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use signal_hook::consts::{SIGCONT, SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGTSTP, SIGXFSZ};
use signal_hook::iterator::Signals;
use signal_hook::low_level::emulate_default_handler;

use crate::text::ansi;

/// How long Drop waits for a killed command to be reaped: SIGKILL
/// takes effect at once unless the command is stuck in the kernel,
/// and then no wait would do.
const WAIT_DELAY: Duration = Duration::from_secs(1);

/// A command running in a process group of its own, its stderr kept
/// for its failure. Dropped unreaped, it is killed with what it
/// started.
pub struct Group {
    child: Child,
    killer: Killer,
    stderr: Option<File>,
}

impl Group {
    /// Spawns `cmd`, whose stdin and stdout are the caller's to set.
    pub fn spawn(cmd: &mut Command) -> io::Result<Group> {
        let stderr = scratch();
        cmd.process_group(0);
        match &stderr {
            Some(f) => cmd.stderr(f.try_clone()?),
            None => cmd.stderr(Stdio::null()),
        };
        let child = cmd.spawn()?;
        let killer = Killer::new(&child)?;
        Ok(Group {
            child,
            killer,
            stderr,
        })
    }

    /// Takes the command's stdin, when piped.
    pub fn stdin(&mut self) -> Option<ChildStdin> {
        self.child.stdin.take()
    }

    /// Takes the command's stdout, when piped.
    pub fn stdout(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    pub fn killer(&self) -> Killer {
        self.killer.clone()
    }

    /// Waits for the command: `None` when it succeeded, else its exit
    /// status with what it wrote to stderr. Reaped, it is not killed.
    /// A wait that fails has no child either: SIGCHLD ignored at
    /// startup reaps it before wait can.
    pub fn wait(&mut self) -> io::Result<Option<String>> {
        let res = self.child.wait();
        self.killer.reaped.store(true, Ordering::SeqCst);
        let status = res?;
        Ok((!status.success()).then(|| failure(status, self.stderr.as_mut())))
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        if self.killer.reaped() {
            return;
        }
        self.killer.kill();
        // Polled, not waited: a command stuck in the kernel, which
        // SIGKILL does not end at once, is left behind rather than
        // holding up the caller.
        let until = Instant::now() + WAIT_DELAY;
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => {
                    self.killer.reaped.store(true, Ordering::SeqCst);
                    return;
                }
                Ok(None) if Instant::now() < until => thread::sleep(Duration::from_millis(5)),
                Ok(None) => return,
                // No child to wait for: reaped already, as under an
                // ignored SIGCHLD.
                Err(_) => {
                    self.killer.reaped.store(true, Ordering::SeqCst);
                    return;
                }
            }
        }
    }
}

/// An unnamed temp file for a command's stderr, or `None` when none
/// can be made. A file, not a pipe: a descendant that keeps it open,
/// as a daemon forked to serve the clipboard does, holds up no one.
fn scratch() -> Option<File> {
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("vedi-stderr-{}-{n}", std::process::id()));
    let f = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .ok()?;
    let _ = fs::remove_file(&path);
    Some(f)
}

/// The most of a failed command's stderr that is read back: a row of
/// it is shown, and a command may write as much as its input is long.
const STDERR_MAX: u64 = 64 << 10;

/// A failed command's exit status with what it wrote to `stderr`, the
/// first `STDERR_MAX` bytes of it.
fn failure(status: ExitStatus, stderr: Option<&mut File>) -> String {
    let err = status.to_string();
    let mut raw = Vec::new();
    if let Some(f) = stderr {
        let _ = f.rewind();
        let _ = f.take(STDERR_MAX).read_to_end(&mut raw);
    }
    // Colored stderr would show its escapes as text.
    let mut msg = Vec::new();
    ansi::strip(&raw, &mut msg);
    // A bad byte costs itself, not the message.
    match String::from_utf8_lossy(&msg).trim() {
        "" => err,
        msg => format!("{err}: {msg}"),
    }
}

/// Kills a command whose reader may be blocked on it, which then sees
/// the output end.
#[derive(Clone)]
pub struct Killer {
    pid: libc::pid_t,
    reaped: Arc<AtomicBool>,
}

impl Killer {
    fn new(child: &Child) -> io::Result<Killer> {
        Ok(Killer {
            pid: libc::pid_t::try_from(child.id()).map_err(io::Error::other)?,
            reaped: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Kills the command and what it started. Once it is reaped its id
    /// may be reused, so nothing is killed.
    pub fn kill(&self) {
        self.signal(libc::SIGKILL);
    }

    fn signal(&self, sig: libc::c_int) {
        if self.reaped() {
            return;
        }
        // SAFETY: kill takes no pointers. The group is the child's,
        // unreaped when checked; one reaped since, its id reused within
        // that window, would be signalled; the window is one syscall
        // wide.
        unsafe { libc::kill(-self.pid, sig) };
    }

    pub fn reaped(&self) -> bool {
        self.reaped.load(Ordering::SeqCst)
    }
}

/// Commands to kill when vedi exits. A `Mutex`, as the panic hook
/// kills them from whichever thread panicked.
///
/// Each command belongs to a reading of the inputs, numbered in order.
/// One started from a thread of its own is started by `start`, which
/// starts none for a reading that has ended, and none once `close` has
/// run: a command started then would be killed by no one.
#[derive(Clone, Default)]
pub struct Killers(Arc<(Mutex<Kept>, Condvar)>);

#[derive(Default)]
struct Kept {
    /// Each with its reading.
    cmds: Vec<(u32, Killer)>,
    /// The readings before this one have ended.
    ended_before: u32,
    /// vedi is exiting.
    closed: bool,
    /// The commands `start` is starting.
    starting: usize,
    /// vedi is stopped, or about to be, and its commands with it.
    stopped: bool,
}

impl Kept {
    fn ended(&self, reading: u32) -> bool {
        self.closed || reading < self.ended_before
    }

    fn keep(&mut self, reading: u32, k: Killer) {
        if self.ended(reading) {
            k.kill();
        } else if self.stopped {
            // One started since the rest were stopped would run on.
            k.signal(libc::SIGSTOP);
        }
        self.cmds.retain(|(_, k)| !k.reaped());
        self.cmds.push((reading, k));
    }
}

/// The reading of a command that belongs to none, which no reading's
/// end kills.
const NO_READING: u32 = u32::MAX;

impl Killers {
    pub fn add(&self, k: Killer) {
        self.lock().keep(NO_READING, k);
    }

    /// `add`, for a command of `reading`, killed here when that has
    /// ended.
    pub fn add_for(&self, reading: u32, k: Killer) {
        self.lock().keep(reading, k);
    }

    /// Runs `spawn` and keeps the command it starts, whose killer
    /// `killer` gives, for `reading`. `None`, with nothing run, when
    /// the reading has ended or vedi is exiting; `close` waits for a
    /// start under way, so no command starts behind it.
    pub fn start<T>(
        &self,
        reading: u32,
        spawn: impl FnOnce() -> io::Result<T>,
        killer: impl FnOnce(&T) -> Killer,
    ) -> Option<io::Result<T>> {
        /// Counts the start out, however it ends.
        struct Starting<'a>(&'a Killers);
        impl Drop for Starting<'_> {
            fn drop(&mut self) {
                self.0.lock().starting -= 1;
                self.0.0.1.notify_all();
            }
        }
        {
            let mut kept = self.lock();
            if kept.ended(reading) {
                return None;
            }
            kept.starting += 1;
        }
        let _starting = Starting(self);
        let cmd = spawn();
        if let Ok(c) = &cmd {
            self.lock().keep(reading, killer(c));
        }
        Some(cmd)
    }

    /// Kills the commands of the readings before `reading`, which have
    /// ended: the text read in their place is in.
    pub fn end_before(&self, reading: u32) {
        let mut kept = self.lock();
        kept.ended_before = kept.ended_before.max(reading);
        let old = kept.cmds.iter().filter(|(r, _)| *r < reading);
        old.for_each(|(_, k)| k.kill());
    }

    pub fn kill_all(&self) {
        self.lock().cmds.iter().for_each(|(_, k)| k.kill());
    }

    /// `kill_all` as vedi exits: no command starts from here on, and
    /// one being started is waited for, so it is killed too.
    pub fn close(&self) {
        let mut kept = self.lock();
        kept.closed = true;
        let until = Instant::now() + WAIT_DELAY;
        // Not for long: a start that never ends must not hold the exit.
        while kept.starting > 0 {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let (held, _) =
                (self.0.1.wait_timeout(kept, left)).unwrap_or_else(PoisonError::into_inner);
            kept = held;
        }
        kept.cmds.iter().for_each(|(_, k)| k.kill());
    }

    /// Stops the commands while vedi is stopped: in groups of their
    /// own, they would run on. One kept from here on is stopped as it
    /// is kept, until `continue_all`.
    pub fn stop_all(&self) {
        let mut kept = self.lock();
        kept.stopped = true;
        kept.cmds.iter().for_each(|(_, k)| k.signal(libc::SIGSTOP));
    }

    pub fn continue_all(&self) {
        let mut kept = self.lock();
        kept.stopped = false;
        kept.cmds.iter().for_each(|(_, k)| k.signal(libc::SIGCONT));
    }

    /// How many are kept: those added, less the reaped let go since.
    pub fn kept(&self) -> usize {
        self.lock().cmds.len()
    }

    pub fn all_reaped(&self) -> bool {
        self.lock().cmds.iter().all(|(_, k)| k.reaped())
    }

    fn lock(&self) -> MutexGuard<'_, Kept> {
        // A panic while held left the list whole.
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A program runs on the terminal in vedi's place.
static HANDED_OVER: AtomicBool = AtomicBool::new(false);

/// A SIGINT and a SIGQUIT that came with no program in vedi's place.
/// Set as the signal arrives: the thread that ends vedi hears of it
/// later, when a program that ran then may have ended.
static OWN_INT: AtomicBool = AtomicBool::new(false);
static OWN_QUIT: AtomicBool = AtomicBool::new(false);

/// Runs `cmd` on the terminal in vedi's place and waits for it. In
/// vedi's process group, so it has the terminal's keys and a stop
/// stops the job. Meanwhile Ctrl+C and Ctrl+\ are its alone.
pub fn run_in_place(cmd: &mut Command) -> io::Result<ExitStatus> {
    HANDED_OVER.store(true, Ordering::SeqCst);
    let status = cmd.status();
    HANDED_OVER.store(false, Ordering::SeqCst);
    status
}

/// Runs `cleanup` on SIGHUP, SIGINT, SIGQUIT or SIGTERM, then dies of the
/// signal: the commands are in groups of their own, so the terminal's
/// Ctrl+C never reaches them and a default death would leave them
/// running. On a thread, as the main one may be blocked. A signal
/// ignored at startup stays ignored, as under nohup.
pub fn on_ending_signal(cleanup: impl FnOnce() + Send + 'static) {
    let heeded = [SIGHUP, SIGINT, SIGQUIT, SIGTERM]
        .into_iter()
        .filter(|&sig| !ignored(sig));
    let Ok(mut signals) = Signals::new([0; 0]) else {
        return;
    };
    for sig in heeded {
        let own = match sig {
            SIGINT => Some(&OWN_INT),
            SIGQUIT => Some(&OWN_QUIT),
            _ => None,
        };
        heed(sig, &HANDED_OVER, own, |sig| signals.add_signal(sig));
    }
    thread::Builder::new()
        .name("vedi-signal".into())
        .spawn(move || {
            for sig in signals.forever() {
                // The terminal's keys, for the program in vedi's place.
                let own = match sig {
                    SIGINT => OWN_INT.load(Ordering::SeqCst),
                    SIGQUIT => OWN_QUIT.load(Ordering::SeqCst),
                    _ => true,
                };
                if !own {
                    continue;
                }
                cleanup();
                // Whoever waits for vedi sees what it died of.
                let _ = emulate_default_handler(sig);
                return;
            }
        })
        .expect("spawn signal thread");
}

/// Has `add` hear `sig`. With `own`, each arrival while `handed_over`
/// is unset sets it first, so whoever `add` wakes finds it set.
/// A signal `add` refuses, or whose arrival goes unnoted, is left to
/// end vedi by itself: caught, it would be passed over.
fn heed(
    sig: libc::c_int,
    handed_over: &'static AtomicBool,
    own: Option<&'static AtomicBool>,
    add: impl FnOnce(libc::c_int) -> io::Result<()>,
) {
    // SAFETY: the action only loads and stores atomics.
    let noted = own.map(|own| unsafe {
        signal_hook::low_level::register(sig, || {
            if !handed_over.load(Ordering::SeqCst) {
                own.store(true, Ordering::SeqCst);
            }
        })
    });
    let Ok(noted) = noted.transpose() else {
        return;
    };
    if let (Err(_), Some(id)) = (add(sig), noted) {
        signal_hook::low_level::unregister(id);
        // Unregistering leaves a handler that does nothing.
        // SAFETY: signal touches no memory.
        unsafe { libc::signal(sig, libc::SIG_DFL) };
    }
}

/// Catches SIGXFSZ, so a write past the limit on a file's size fails
/// as one to a full disk does: left alone, the signal sent with that
/// error ends vedi. Caught, not ignored: a command vedi starts would
/// inherit that. Once, however often it is called.
pub fn catch_size_limit() {
    static CAUGHT: Once = Once::new();
    CAUGHT.call_once(|| {
        let _ = signal_hook::flag::register(SIGXFSZ, Arc::new(AtomicBool::new(false)));
    });
}

/// Calls `stopped` on SIGTSTP, which is to hand the terminal back and
/// `stop`, and `continued` on SIGCONT. When `stopped` returns false, as
/// with no one left to hear it, vedi stops at once. A SIGTSTP ignored
/// at startup stays ignored.
pub fn on_stop_signal(
    mut stopped: impl FnMut() -> bool + Send + 'static,
    mut continued: impl FnMut() + Send + 'static,
) {
    if ignored(SIGTSTP) {
        return;
    }
    let Ok(mut signals) = Signals::new([SIGTSTP, SIGCONT]) else {
        return;
    };
    thread::Builder::new()
        .name("vedi-stop".into())
        .spawn(move || {
            for sig in signals.forever() {
                if sig == SIGCONT {
                    continued();
                } else if HANDED_OVER.load(Ordering::SeqCst) || !stopped() {
                    // A program in vedi's place stopped its job, and
                    // the terminal is its to hand back.
                    stop();
                }
            }
        })
        .expect("spawn stop thread");
}

/// Whether SIGTSTP is heeded: ignored, as without job control, no one
/// would continue what it stops.
pub fn job_control() -> bool {
    !ignored(SIGTSTP)
}

/// Stops vedi until SIGCONT. By SIGTSTP, not SIGSTOP, so the shell
/// says vedi was suspended.
pub fn stop() {
    // SAFETY: raise takes no pointers.
    stopped_by(|| unsafe { libc::raise(SIGTSTP) });
}

/// Stops vedi's process group until SIGCONT, as the terminal's suspend
/// key does in a shell: what pipes into vedi too, or the shell waits on
/// it.
pub fn stop_job() {
    // SAFETY: kill takes no pointers.
    stopped_by(|| unsafe { libc::kill(0, SIGTSTP) });
}

/// Calls `send`, which sends vedi SIGTSTP, with the handler set aside
/// so vedi stops before `send` returns.
fn stopped_by(send: impl FnOnce() -> libc::c_int) {
    // SAFETY: sigaction is plain data, zeroed is valid, and the call
    // reads the new action and writes the old through live pointers.
    // The old action, the handler, is put back as it was.
    unsafe {
        let mut dfl: libc::sigaction = std::mem::zeroed();
        dfl.sa_sigaction = libc::SIG_DFL;
        let mut was: libc::sigaction = std::mem::zeroed();
        if libc::sigaction(SIGTSTP, &dfl, &mut was) != 0 {
            return;
        }
        send();
        libc::sigaction(SIGTSTP, &was, std::ptr::null_mut());
    }
}

fn ignored(sig: libc::c_int) -> bool {
    // SAFETY: sigaction is plain data, zeroed is valid; with no new
    // action given, the call only writes the current one to it.
    unsafe {
        let mut now: libc::sigaction = std::mem::zeroed();
        libc::sigaction(sig, std::ptr::null(), &mut now) == 0 && now.sa_sigaction == libc::SIG_IGN
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::sync::mpsc;

    use super::*;

    // A signal that came while a program ran in vedi's place is not
    // vedi's, though the program has ended since; the next one is. On
    // SIGUSR1, which nothing else here catches.
    #[test]
    fn signal_in_a_handover_stays_the_programs() {
        static HANDED_OVER: AtomicBool = AtomicBool::new(true);
        static OWN: AtomicBool = AtomicBool::new(false);
        heed(libc::SIGUSR1, &HANDED_OVER, Some(&OWN), |_| Ok(()));
        // SAFETY: raise touches no memory; the action is run before it
        // returns.
        unsafe { libc::raise(libc::SIGUSR1) };
        HANDED_OVER.store(false, Ordering::SeqCst);
        assert!(!OWN.load(Ordering::SeqCst));
        // SAFETY: as above.
        unsafe { libc::raise(libc::SIGUSR1) };
        assert!(OWN.load(Ordering::SeqCst));
    }

    // On SIGUSR2, which nothing else here catches.
    #[test]
    fn refused_signal_keeps_its_default() {
        static HANDED_OVER: AtomicBool = AtomicBool::new(false);
        static OWN: AtomicBool = AtomicBool::new(false);
        let mut asked = false;
        heed(libc::SIGUSR2, &HANDED_OVER, Some(&OWN), |_| {
            asked = true;
            Err(io::Error::other("refused"))
        });
        assert!(asked);
        // SAFETY: as in `ignored`.
        let now = unsafe {
            let mut now: libc::sigaction = std::mem::zeroed();
            assert_eq!(
                libc::sigaction(libc::SIGUSR2, std::ptr::null(), &mut now),
                0
            );
            now.sa_sigaction
        };
        assert_eq!(now, libc::SIG_DFL);
    }

    fn sh(script: &str) -> Group {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", script])
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        Group::spawn(&mut cmd).unwrap()
    }

    /// `g`'s output to its end.
    fn read_all(g: &mut Group) -> String {
        let mut out = String::new();
        g.stdout().unwrap().read_to_string(&mut out).unwrap();
        out
    }

    fn read_exact(g: &mut Group, n: usize) -> String {
        let mut out = vec![0; n];
        g.stdout().unwrap().read_exact(&mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    // A non-zero exit is the failure, with what the command wrote to
    // stderr; a success is none.
    #[test]
    fn wait_reports_failure() {
        let mut g = sh("echo partial; echo oops >&2; exit 3");
        assert_eq!(read_all(&mut g), "partial\n");
        assert_eq!(g.wait().unwrap(), Some("exit status: 3: oops".into()));
        let mut g = sh("exit 0");
        assert_eq!(g.wait().unwrap(), None);
        // A byte that is not UTF-8 loses nothing but itself.
        let mut g = sh("printf 'bad \\377 byte' >&2; exit 3");
        assert_eq!(
            g.wait().unwrap(),
            Some("exit status: 3: bad \u{fffd} byte".into())
        );
        // Of a long complaint the start is kept.
        let mut g = sh("echo first >&2; head -c 200000 /dev/zero | tr '\\0' x >&2; exit 3");
        let msg = g.wait().unwrap().unwrap();
        let said = msg.strip_prefix("exit status: 3: first\n").unwrap();
        assert_eq!(said.len(), STDERR_MAX as usize - "first\n".len());
        assert!(said.bytes().all(|b| b == b'x'));
    }

    // Drop ends a command still running, without waiting for it to
    // finish on its own.
    #[test]
    fn drop_kills() {
        let g = sh("exec sleep 10");
        let start = Instant::now();
        drop(g);
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    // A child of the command holding its stderr does not hold up Drop
    // either.
    #[test]
    fn drop_kills_descendants() {
        let mut g = sh("sleep 10 & echo ready; wait");
        assert_eq!(read_exact(&mut g, 6), "ready\n");
        let start = Instant::now();
        drop(g);
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    // A command that closed its stdout and runs on is ended too.
    #[test]
    fn drop_after_stdout_closed() {
        let mut g = sh("echo ready; exec 1>&-; sleep 10");
        assert_eq!(read_exact(&mut g, 6), "ready\n");
        let start = Instant::now();
        drop(g);
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    // A reader blocked on a command that writes nothing is freed by its
    // killer, and the command is gone.
    #[test]
    fn killer_frees_a_blocked_reader() {
        let mut g = sh("exec sleep 3");
        let killer = g.killer();
        let (tx, rx) = mpsc::channel();
        let reader = thread::spawn(move || {
            let out = read_all(&mut g);
            let _ = tx.send((out, g.wait().unwrap()));
        });
        thread::sleep(Duration::from_millis(50));
        killer.kill();
        let got = rx
            .recv_timeout(Duration::from_secs(1))
            .expect("the read did not return");
        reader.join().unwrap();
        assert_eq!(got, (String::new(), Some("signal: 9 (SIGKILL)".into())));
        // SAFETY: signal 0 only checks that the process exists.
        let alive = unsafe { libc::kill(killer.pid, 0) } == 0;
        assert!(!alive, "the command is still there");
        killer.kill();
    }

    // A command reaped by Drop is not killed again: its id may be
    // reused.
    #[test]
    fn drop_marks_reaped() {
        let g = sh("exec sleep 3");
        let killer = g.killer();
        assert!(!killer.reaped());
        drop(g);
        assert!(killer.reaped());
    }

    /// Reaps `pid` behind std's back, as an ignored SIGCHLD does: the
    /// next wait on it fails.
    fn reap(pid: libc::pid_t) {
        let mut status = 0;
        // SAFETY: waitpid writes the status to the int given.
        assert_eq!(unsafe { libc::waitpid(pid, &mut status, 0) }, pid);
    }

    // A wait that fails has no child either, so it is not killed later:
    // its id may be reused.
    #[test]
    fn failed_wait_marks_reaped() {
        let mut g = Group::spawn(&mut Command::new("true")).unwrap();
        let killer = g.killer();
        reap(killer.pid);
        assert!(g.wait().is_err());
        assert!(killer.reaped());
    }

    // So does Drop's poll failing.
    #[test]
    fn drop_marks_reaped_when_the_poll_fails() {
        let g = sh("exec sleep 3");
        let killer = g.killer();
        killer.kill();
        reap(killer.pid);
        drop(g);
        assert!(killer.reaped());
    }

    // Dropping after the wait is fine.
    #[test]
    fn drop_after_wait() {
        let mut g = sh("echo hi");
        assert_eq!(read_all(&mut g), "hi\n");
        assert_eq!(g.wait().unwrap(), None);
        drop(g);
    }

    // The set lets the reaped go as commands are added.
    #[test]
    fn killers_let_the_reaped_go() {
        let killers = Killers::default();
        let mut done = sh("exit 0");
        done.wait().unwrap();
        let running = sh("exec sleep 3");
        killers.add(done.killer());
        assert_eq!(killers.kept(), 1);
        killers.add(running.killer());
        assert_eq!(killers.kept(), 1, "the reaped one let go");
        assert!(!killers.all_reaped());
        killers.kill_all();
        drop(running);
        assert!(killers.all_reaped());
    }

    fn reaped_soon(g: &mut Group) -> bool {
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until {
            if matches!(g.child.try_wait(), Ok(Some(_)) | Err(_)) {
                return true;
            }
            thread::sleep(Duration::from_millis(5));
        }
        false
    }

    // A reading's end kills its commands and those of the readings
    // before it, starts no more for them, and leaves the later be.
    #[test]
    fn killers_end_a_reading() {
        let killers = Killers::default();
        let start = |reading| killers.start(reading, || Ok(sh("exec sleep 30")), Group::killer);
        let (mut first, mut second) = (start(0).unwrap().unwrap(), start(1).unwrap().unwrap());
        let mut apart = sh("exec sleep 30");
        killers.add(apart.killer());
        killers.end_before(1);
        assert!(reaped_soon(&mut first));
        assert!(
            start(0).is_none(),
            "a command started for a reading that ended"
        );
        // One added for it is killed as it is kept.
        let mut late = sh("exec sleep 30");
        killers.add_for(0, late.killer());
        assert!(reaped_soon(&mut late));
        assert!(!reaped_soon_within(&mut second) && !reaped_soon_within(&mut apart));
        killers.close();
        assert!(reaped_soon(&mut second) && reaped_soon(&mut apart));
        assert!(start(2).is_none(), "a command started as vedi exits");
    }

    /// Whether `g` ends in the little while a kill takes.
    fn reaped_soon_within(g: &mut Group) -> bool {
        thread::sleep(Duration::from_millis(50));
        matches!(g.child.try_wait(), Ok(Some(_)) | Err(_))
    }

    // `close` returns only once a command being started is started, and
    // kills it.
    #[test]
    fn close_waits_for_a_start() {
        let killers = Killers::default();
        let (tx, rx) = std::sync::mpsc::channel();
        let started = Arc::new(AtomicBool::new(false));
        let (k, done) = (killers.clone(), Arc::clone(&started));
        let starter = thread::spawn(move || {
            let slow = || {
                tx.send(()).unwrap();
                // Long enough that a close that does not wait is back first.
                thread::sleep(Duration::from_millis(100));
                let g = sh("exec sleep 30");
                done.store(true, Ordering::SeqCst);
                Ok(g)
            };
            k.start(0, slow, Group::killer).unwrap().unwrap()
        });
        rx.recv().unwrap();
        killers.close();
        assert!(started.load(Ordering::SeqCst), "close did not wait");
        let mut g = starter.join().unwrap();
        assert!(reaped_soon(&mut g));
    }

    /// Waits for `pid` to stop or continue, as `how` says, without
    /// reaping it.
    fn changed(pid: libc::pid_t, how: libc::c_int) -> libc::c_int {
        let mut status = 0;
        // SAFETY: waitpid writes the status to the int given.
        assert_eq!(unsafe { libc::waitpid(pid, &mut status, how) }, pid);
        status
    }

    // The commands stop while vedi is stopped, and go on with it.
    #[test]
    fn killers_stop_and_continue() {
        let killers = Killers::default();
        let g = sh("exec sleep 3");
        killers.add(g.killer());
        killers.stop_all();
        assert!(libc::WIFSTOPPED(changed(g.killer().pid, libc::WUNTRACED)));
        killers.continue_all();
        assert!(libc::WIFCONTINUED(changed(
            g.killer().pid,
            libc::WCONTINUED
        )));
    }

    // A command kept while the rest are stopped is stopped too, added or
    // started; one kept once they go on runs.
    #[test]
    fn killers_stop_what_starts_while_stopped() {
        let killers = Killers::default();
        killers.stop_all();
        let added = sh("exec sleep 3");
        killers.add(added.killer());
        let spawn = || Ok(sh("exec sleep 3"));
        let started = killers.start(0, spawn, Group::killer).unwrap().unwrap();
        for g in [&added, &started] {
            assert!(libc::WIFSTOPPED(changed(g.killer().pid, libc::WUNTRACED)));
        }
        killers.continue_all();
        for g in [&added, &started] {
            assert!(libc::WIFCONTINUED(changed(
                g.killer().pid,
                libc::WCONTINUED
            )));
        }
        let later = sh("exec sleep 3");
        killers.add(later.killer());
        let mut status = 0;
        let how = libc::WUNTRACED | libc::WNOHANG;
        thread::sleep(Duration::from_millis(50));
        // SAFETY: waitpid writes the status to the int given.
        assert_eq!(
            unsafe { libc::waitpid(later.killer().pid, &mut status, how) },
            0
        );
    }
}
