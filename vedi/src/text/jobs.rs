//! Regex searches on worker threads, so the thread that handles the
//! keys can stop waiting on one. A regex call cannot be stopped once
//! begun, and some patterns take seconds a kilobyte: the thread waits
//! on a worker until its step's time is up, then leaves the job with
//! whoever asked for it, in a `Slot`, to look at again. A job dropped
//! is stopped. A worker that ends a job wakes the thread for one left
//! so.
//!
//! The workers are a `Pool`'s, and whoever owns it says in a `Step`
//! how long each search may be waited on. With no pool a search runs
//! on the thread that asks. A plain search, whose cost a block bounds,
//! stays on that thread and stops between blocks once the time is up.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use regex::Regex;

/// The most workers a pool keeps. A job stopped holds one until the
/// line it is on is searched, so these bound the cores such jobs take.
const WORKERS: usize = 3;

/// How long a thread waiting on another spins before it sleeps.
const SPIN: Duration = Duration::from_micros(100);

/// The step's time ran out before the search was done.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct OutOfTime;

/// Each line's matches, in chars.
pub type Found = Vec<Vec<Range<usize>>>;

/// Called from a worker to wake the thread its pool belongs to.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Calls a pool's `Wake` once the thread has left a search and a
/// worker has ended a job, whichever came first, and not again until
/// the thread has taken that wake and both have happened anew. A job
/// that ends as it is left is so not missed, and all that are left and
/// end before the thread takes the wake are one: a wake for each would
/// be a frame for each, drawn ahead of the keys. Having taken it, the
/// thread looks at all it left, and leaves again what is not done.
struct Waker {
    wake: Wake,
    since: Mutex<Since>,
}

/// What has happened since the thread last took a `Waker`'s wake.
#[derive(Default)]
struct Since {
    left: bool,
    ended: bool,
    /// The wake was given, and is yet to be taken.
    woken: bool,
}

impl Waker {
    /// The thread left a search.
    fn left(&self) {
        self.note(|s| s.left = true);
    }

    /// A worker ended a job.
    fn ended(&self) {
        self.note(|s| s.ended = true);
    }

    /// The thread took the wake, and is about to look at all it left.
    fn taken(&self) {
        *self.since() = Since::default();
    }

    fn note(&self, f: impl FnOnce(&mut Since)) {
        let mut since = self.since();
        f(&mut since);
        if since.left && since.ended && !since.woken {
            since.woken = true;
            // Under the lock: `taken` cannot come before the wake it
            // takes.
            (self.wake)();
        }
    }

    fn since(&self) -> MutexGuard<'_, Since> {
        self.since.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The workers regex searches are given to.
pub struct Pool {
    workers: RefCell<Vec<Worker>>,
    /// A search of this step was left with a worker, or for want of
    /// one: nothing comes of asking again before the thread is woken.
    left: Cell<bool>,
    waker: Arc<Waker>,
    /// What holds the jobs given back, while it is shut.
    held: RefCell<Option<Arc<Gate>>>,
    /// No worker thread can start: for a test.
    no_threads: Cell<bool>,
}

struct Worker {
    tx: Sender<Task>,
    /// On a task, or about to be: set here, cleared by the worker.
    busy: Arc<AtomicBool>,
}

struct Task {
    re: Arc<Regex>,
    lines: Arc<[String]>,
    stop: Arc<AtomicBool>,
    tx: Sender<Found>,
    held: Option<Arc<Gate>>,
}

/// How a search that may take long is made: on which workers, and
/// until when it is waited on. The default has no workers and no
/// limit: the search is made where it is asked for, to its end.
#[derive(Clone, Default)]
pub struct Step {
    pool: Option<Rc<Pool>>,
    until: Option<Instant>,
    /// The step has no time at all: for a test, each search is out of
    /// time as it starts, however fast it is.
    at_once: bool,
    aside: bool,
}

/// A search for a regex in some lines, a worker's unless it was made
/// here. Dropped, it is stopped: the worker goes no further than the
/// line it is on.
#[derive(Debug)]
struct Job {
    re: Arc<Regex>,
    lines: Arc<[String]>,
    on: On,
}

/// Where a job's matches come from.
#[derive(Debug)]
enum On {
    Here(Found),
    Worker {
        rx: Receiver<Found>,
        stop: Arc<AtomicBool>,
        /// Not waited on yet.
        fresh: bool,
    },
}

impl Drop for Job {
    fn drop(&mut self) {
        if let On::Worker { stop, .. } = &self.on {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

/// A search left out of time, kept by whoever asked for it to look at
/// again. A clone is empty: the job is its owner's alone.
#[derive(Default, Debug)]
pub struct Slot(Option<Job>);

impl Clone for Slot {
    fn clone(&self) -> Slot {
        Slot(None)
    }
}

impl Slot {
    /// Stops the search left here, if one was.
    pub fn clear(&mut self) {
        self.0 = None;
    }

    /// Whether a search was left here.
    pub fn waits(&self) -> bool {
        self.0.is_some()
    }

    /// The matches of the search left here, if they are in by now; it
    /// is then left here no more. For one who may not ask again.
    pub fn found(&mut self) -> Option<Found> {
        let found = match &mut self.0.as_mut()?.on {
            On::Here(found) => std::mem::take(found),
            On::Worker { rx, .. } => rx.try_recv().ok()?,
        };
        self.0 = None;
        Some(found)
    }
}

impl Pool {
    /// A pool whose workers call `wake` once one ends a job, for a
    /// search the thread stopped waiting on; the thread answers with
    /// `Step::woken`.
    pub fn new(wake: Wake) -> Pool {
        let since = Mutex::default();
        Pool {
            workers: RefCell::default(),
            left: Cell::new(false),
            waker: Arc::new(Waker { wake, since }),
            held: RefCell::default(),
            no_threads: Cell::new(false),
        }
    }
}

impl Step {
    /// A step on `pool`'s workers, with no limit until `begin` sets
    /// one.
    pub fn new(pool: Pool) -> Step {
        Step {
            pool: Some(Rc::new(pool)),
            ..Step::default()
        }
    }

    /// Begins the step anew: `budget`'s time runs from now, or with
    /// `None` a search is waited on for as long as it takes.
    pub fn begin(&mut self, budget: Option<Duration>) {
        self.until = budget.map(|b| Instant::now() + b);
        self.at_once = budget == Some(Duration::ZERO);
        if let Some(p) = &self.pool {
            p.left.set(false);
        }
    }

    /// When this step's time is up, if it has a limit.
    pub fn deadline(&self) -> Option<Instant> {
        self.until
    }

    /// Whether this step's time is up.
    pub fn out_of_time(&self) -> bool {
        self.until.is_some_and(|u| Instant::now() >= u)
    }

    /// Takes the workers' wake: they give the next once the thread
    /// has left a search again. Called before the thread looks at what
    /// it left, so that a job that ends after the look wakes it.
    pub fn woken(&self) {
        if let Some(p) = &self.pool {
            p.waker.taken();
        }
    }

    /// Whether a search of this step was left with a worker, or for
    /// want of one. Asked again before the thread is woken, it would
    /// be left again.
    pub fn left(&self) -> bool {
        self.pool.as_ref().is_some_and(|p| p.left.get())
    }

    /// This step for a search beside the one the step is for: left
    /// with a worker, it does not say so in `left`.
    pub fn aside(&self) -> Step {
        Step {
            aside: true,
            ..self.clone()
        }
    }

    /// `re`'s matches in each of `lines`. A search just begun is waited
    /// on until the step's time is up, or for `SPIN` if it was up
    /// already, then left in `slot`; the next call with that slot takes
    /// its matches if they are in, and waits no more: the thread is
    /// woken when they are. A search left there for another regex or
    /// other lines, as a line still being read may have become, is
    /// stopped and this one begun.
    pub fn run(
        &self,
        re: &Arc<Regex>,
        lines: Vec<String>,
        slot: &mut Slot,
    ) -> Result<Found, OutOfTime> {
        // Another search left there is stopped before this one is begun.
        let same = |j: &Job| Arc::ptr_eq(&j.re, re) && *j.lines == *lines;
        let mut job = match slot.0.take().filter(same) {
            Some(job) => job,
            None => self.give(re, lines.into())?,
        };
        let found = self.wait(&mut job);
        if found.is_err() {
            slot.0 = Some(job);
        }
        found
    }

    /// Gives the search to a worker that is free, or a new one; with
    /// `WORKERS` busy, waits for one until the step's time is up. With
    /// no pool, or no thread to be had and no limit, the search is made
    /// here: a call the keys could not stop.
    fn give(&self, re: &Arc<Regex>, lines: Arc<[String]>) -> Result<Job, OutOfTime> {
        let here = |lines: Arc<[String]>| Job {
            re: re.clone(),
            on: On::Here(lines.iter().map(|l| ranges(re, l)).collect()),
            lines,
        };
        let Some(pool) = &self.pool else {
            return Ok(here(lines));
        };
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let mut task = Task {
            re: re.clone(),
            lines: lines.clone(),
            stop: stop.clone(),
            tx,
            held: pool.held.borrow().clone(),
        };
        let until = self.until;
        let mut workers = pool.workers.borrow_mut();
        loop {
            let free = |w: &Worker| !w.busy.load(Ordering::SeqCst);
            let i = match workers.iter().position(free) {
                Some(i) => i,
                None => match pool.spawn(&mut workers) {
                    Some(i) => i,
                    None => match until {
                        None if workers.is_empty() => return Ok(here(lines)),
                        // No thread starts: one may the next time.
                        Some(u) if Instant::now() >= u && workers.is_empty() => {
                            return Err(OutOfTime);
                        }
                        Some(u) if Instant::now() >= u => {
                            self.leave(pool);
                            return Err(OutOfTime);
                        }
                        _ => {
                            thread::sleep(Duration::from_millis(1));
                            continue;
                        }
                    },
                },
            };
            workers[i].busy.store(true, Ordering::SeqCst);
            match workers[i].tx.send(task) {
                Ok(()) => break,
                // The worker is gone.
                Err(mpsc::SendError(t)) => {
                    workers.remove(i);
                    task = t;
                }
            }
        }
        let on = On::Worker {
            rx,
            stop,
            fresh: true,
        };
        Ok(Job {
            re: re.clone(),
            lines,
            on,
        })
    }

    /// Notes a search left with the workers, who wake the thread for
    /// it.
    fn leave(&self, pool: &Pool) {
        pool.waker.left();
        if !self.aside {
            pool.left.set(true);
        }
    }

    /// The job's matches: waited on until the step's time is up if the
    /// job is fresh, else taken only if they are in. A fresh job in a
    /// step whose time is up is waited on for `SPIN`: a frame drawn
    /// after an event that took the time still has a fast regex's
    /// matches.
    fn wait(&self, job: &mut Job) -> Result<Found, OutOfTime> {
        loop {
            let (rx, fresh) = match &mut job.on {
                On::Here(found) => return Ok(std::mem::take(found)),
                On::Worker { rx, fresh, .. } => (&*rx, std::mem::take(fresh)),
            };
            let late = self.until.is_some_and(|u| Instant::now() >= u);
            let spun = |until| spin(rx, until).map(|got| got.map_err(|()| Gone::Worker));
            let got = match self.until {
                None => spun(None).unwrap_or_else(|| rx.recv().map_err(|_| Gone::Worker)),
                Some(_) if fresh && self.at_once => Err(Gone::Time),
                Some(_) if fresh && late => spun(None).unwrap_or(Err(Gone::Time)),
                Some(u) if fresh => spun(Some(u)).unwrap_or_else(|| {
                    let wait = u.saturating_duration_since(Instant::now());
                    rx.recv_timeout(wait).map_err(|e| match e {
                        RecvTimeoutError::Timeout => Gone::Time,
                        RecvTimeoutError::Disconnected => Gone::Worker,
                    })
                }),
                Some(_) => rx.try_recv().map_err(Gone::from),
            };
            match got {
                Ok(found) => return Ok(found),
                Err(Gone::Time) => {
                    self.leave(self.pool.as_ref().expect("a worker's job has a pool"));
                    return Err(OutOfTime);
                }
                // The worker is gone: the job goes to another.
                Err(Gone::Worker) => *job = self.give(&job.re, job.lines.clone())?,
            }
        }
    }

    /// `Pool::hold`, for the step's pool.
    pub fn hold(&self) -> Hold {
        self.pool.as_ref().expect("a step with a pool").hold()
    }
}

/// Why a job's matches did not come.
enum Gone {
    Time,
    Worker,
}

impl From<TryRecvError> for Gone {
    fn from(e: TryRecvError) -> Gone {
        match e {
            TryRecvError::Empty => Gone::Time,
            TryRecvError::Disconnected => Gone::Worker,
        }
    }
}

impl Pool {
    /// Holds the workers back from the jobs given from now on, until
    /// the `Hold` is dropped: for a test, a search that does not end
    /// however fast the machine.
    pub fn hold(&self) -> Hold {
        let g = Arc::new(Gate {
            held: Mutex::new(true),
            let_go: Condvar::new(),
        });
        *self.held.borrow_mut() = Some(g.clone());
        Hold(g)
    }

    /// A new worker, unless there are `WORKERS` or the thread cannot
    /// start, as when the system has no threads left.
    fn spawn(&self, workers: &mut Vec<Worker>) -> Option<usize> {
        if workers.len() == WORKERS || self.no_threads.get() {
            return None;
        }
        let (tx, rx) = mpsc::channel::<Task>();
        let busy = Arc::new(AtomicBool::new(false));
        let mine = busy.clone();
        let waker = self.waker.clone();
        thread::Builder::new()
            .name("vedi-search".into())
            .spawn(move || {
                while let Some(t) = spin(&rx, None).map_or_else(|| rx.recv().ok(), Result::ok) {
                    if let Some(h) = &t.held {
                        h.wait();
                    }
                    let mut found = Vec::with_capacity(t.lines.len());
                    for l in t.lines.iter() {
                        if t.stop.load(Ordering::Relaxed) {
                            break;
                        }
                        found.push(ranges(&t.re, l));
                    }
                    // Free before the matches are sent: who takes them
                    // gives the next job at once, and to this worker.
                    mine.store(false, Ordering::SeqCst);
                    if found.len() == t.lines.len() {
                        let _ = t.tx.send(found);
                    }
                    waker.ended();
                }
            })
            .ok()?;
        workers.push(Worker { tx, busy });
        Some(workers.len() - 1)
    }
}

/// What comes on `rx` within `SPIN`, or by `until` if sooner. A block's
/// search takes about as long as a thread takes to wake, so the thread
/// that waits spins a while before it sleeps.
fn spin<T>(rx: &Receiver<T>, until: Option<Instant>) -> Option<Result<T, ()>> {
    let end = Instant::now() + SPIN;
    let end = until.map_or(end, |u| u.min(end));
    loop {
        match rx.try_recv() {
            Ok(t) => return Some(Ok(t)),
            Err(TryRecvError::Disconnected) => return Some(Err(())),
            Err(TryRecvError::Empty) => {}
        }
        if Instant::now() >= end {
            return None;
        }
        std::hint::spin_loop();
    }
}

/// Every match of `re` in `s`, in chars: none overlap, and one may be
/// empty.
pub fn ranges(re: &Regex, s: &str) -> Vec<Range<usize>> {
    let (mut ci, mut bi) = (0, 0);
    let mut char_at = |b: usize| {
        ci += s[bi..b].chars().count();
        bi = b;
        ci
    };
    re.find_iter(s)
        .map(|m| char_at(m.start())..char_at(m.end()))
        .collect()
}

/// Holds a pool's workers back, as `Pool::hold` says.
pub struct Hold(Arc<Gate>);

struct Gate {
    held: Mutex<bool>,
    let_go: Condvar,
}

impl Drop for Hold {
    fn drop(&mut self) {
        *self.0.held.lock().unwrap_or_else(|e| e.into_inner()) = false;
        self.0.let_go.notify_all();
    }
}

impl Gate {
    fn wait(&self) {
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        while *held {
            held = self.let_go.wait(held).unwrap_or_else(|e| e.into_inner());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(budget: Option<Duration>) -> Step {
        let mut s = Step::new(Pool::new(Arc::new(|| {})));
        s.begin(budget);
        s
    }

    /// A wake that says so on the receiver returned.
    fn wake() -> (Wake, Receiver<()>) {
        let (tx, rx) = mpsc::channel();
        (Arc::new(move || _ = tx.send(())), rx)
    }

    fn no_threads(s: &Step, none: bool) {
        s.pool.as_ref().unwrap().no_threads.set(none);
    }

    fn b() -> Arc<Regex> {
        Arc::new(Regex::new("b").unwrap())
    }

    fn stop(slot: &Slot) -> Arc<AtomicBool> {
        match &slot.0.as_ref().expect("a job").on {
            On::Worker { stop, .. } => stop.clone(),
            On::Here(_) => panic!("made here"),
        }
    }

    /// The job's matches once its worker has them.
    fn taken(s: &Step, re: &Arc<Regex>, lines: &[&str], slot: &mut Slot) -> Found {
        loop {
            let lines = lines.iter().map(|l| l.to_string()).collect();
            if let Ok(found) = s.run(re, lines, slot) {
                return found;
            }
            thread::yield_now();
        }
    }

    #[test]
    fn no_pool_searches_here() {
        let found = Step::default().run(&b(), vec!["abc".into()], &mut Slot::default());
        assert_eq!(found, Ok(vec![vec![1..2]]));
    }

    #[test]
    fn no_thread_to_be_had_is_out_of_time() {
        let mut s = step(Some(Duration::ZERO));
        no_threads(&s, true);
        let re = b();
        let mut slot = Slot::default();
        assert_eq!(s.run(&re, vec!["abc".into()], &mut slot), Err(OutOfTime));
        assert!(!slot.waits(), "no job was begun");
        assert!(!s.left(), "no worker is to wake the thread");
        no_threads(&s, false);
        s.begin(None);
        assert_eq!(
            s.run(&re, vec!["abc".into()], &mut slot),
            Ok(vec![vec![1..2]])
        );
    }

    #[test]
    fn no_thread_and_no_limit_searches_here() {
        let s = step(None);
        no_threads(&s, true);
        let re = Arc::new(Regex::new("c").unwrap());
        let found = s.run(&re, vec!["abc".into()], &mut Slot::default());
        assert_eq!(found, Ok(vec![vec![2..3]]));
    }

    /// A search out of time stays in its slot, and the next call for
    /// the same lines takes its matches; for other lines it is stopped.
    #[test]
    fn a_search_left_in_its_slot_is_taken_later() {
        let mut s = step(Some(Duration::ZERO));
        let re = b();
        let mut slot = Slot::default();
        let held = s.hold();
        assert_eq!(s.run(&re, vec!["abc".into()], &mut slot), Err(OutOfTime));
        assert!(slot.waits());
        drop(held);
        assert_eq!(taken(&s, &re, &["abc"], &mut slot), vec![vec![1..2]]);
        assert!(!slot.waits());

        let held = s.hold();
        assert_eq!(s.run(&re, vec!["abc".into()], &mut slot), Err(OutOfTime));
        let stop = stop(&slot);
        drop(held);
        s.begin(None);
        assert_eq!(
            s.run(&re, vec!["bb".into()], &mut slot),
            Ok(vec![vec![0..1, 1..2]])
        );
        assert!(
            stop.load(Ordering::Relaxed),
            "the search for abc was stopped"
        );
    }

    /// A slot cleared stops its search.
    #[test]
    fn a_slot_cleared_stops_its_search() {
        let s = step(Some(Duration::ZERO));
        let mut slot = Slot::default();
        let held = s.hold();
        assert_eq!(s.run(&b(), vec!["abc".into()], &mut slot), Err(OutOfTime));
        let stop = stop(&slot);
        slot.clear();
        assert!(stop.load(Ordering::Relaxed));
        drop(held);
    }

    /// A search left with a worker says so, unless it was asked for
    /// aside.
    #[test]
    fn a_search_left_with_a_worker_says_so() {
        let mut s = step(Some(Duration::ZERO));
        let re = b();
        let mut slot = Slot::default();
        let held = s.hold();
        assert_eq!(s.run(&re, vec!["abc".into()], &mut slot), Err(OutOfTime));
        assert!(s.left());
        s.begin(Some(Duration::ZERO));
        assert!(!s.left());
        assert_eq!(
            s.aside().run(&re, vec!["abc".into()], &mut slot),
            Err(OutOfTime)
        );
        assert!(!s.left(), "a search aside does not say");
        assert_eq!(s.run(&re, vec!["abc".into()], &mut slot), Err(OutOfTime));
        assert!(s.left());
        drop(held);
    }

    /// The worker that ends a job the thread stopped waiting on wakes
    /// it; the job's matches are then in.
    #[test]
    fn a_worker_wakes_the_thread_for_a_job_left() {
        let (wake, woken) = wake();
        let mut s = Step::new(Pool::new(wake));
        s.begin(Some(Duration::ZERO));
        let re = b();
        let mut slot = Slot::default();
        let held = s.hold();
        assert_eq!(s.run(&re, vec!["abc".into()], &mut slot), Err(OutOfTime));
        assert!(woken.recv_timeout(Duration::from_millis(20)).is_err());
        drop(held);
        woken.recv_timeout(Duration::from_secs(10)).expect("a wake");
        assert_eq!(
            s.run(&re, vec!["abc".into()], &mut slot),
            Ok(vec![vec![1..2]])
        );
    }

    /// A job that ended before the thread left a search wakes it for
    /// the next it leaves, once; with none left the thread is not
    /// woken.
    #[test]
    fn a_job_ended_before_a_search_is_left_wakes_once() {
        let (wake, woken) = wake();
        let since = Mutex::default();
        let w = Waker { wake, since };
        w.ended();
        w.ended();
        assert!(woken.try_recv().is_err(), "none left");
        w.left();
        assert!(woken.try_recv().is_ok());
        assert!(woken.try_recv().is_err(), "the jobs before were one");
        w.taken();
        w.left();
        w.left();
        assert!(woken.try_recv().is_err(), "none ended since");
        w.ended();
        assert!(woken.try_recv().is_ok());
        assert!(woken.try_recv().is_err(), "the searches left were one");
    }

    /// The searches left and the jobs ended before the thread takes a
    /// wake are that one wake; taken, the next of each is another.
    #[test]
    fn a_wake_is_not_given_again_before_it_is_taken() {
        let (wake, woken) = wake();
        let since = Mutex::default();
        let w = Waker { wake, since };
        for _ in 0..3 {
            w.left();
            w.ended();
        }
        assert!(woken.try_recv().is_ok());
        assert!(woken.try_recv().is_err(), "given before it was taken");
        w.taken();
        assert!(woken.try_recv().is_err(), "for what ended before the look");
        w.left();
        w.ended();
        assert!(woken.try_recv().is_ok());
        assert!(woken.try_recv().is_err());
    }

    /// A job that ends as it is left wakes the thread, whichever
    /// comes first: left at once, a fast job ends about then.
    #[test]
    fn a_job_that_ends_as_it_is_left_wakes_the_thread() {
        let (wake, woken) = wake();
        let mut s = Step::new(Pool::new(wake));
        let re = b();
        for _ in 0..2000 {
            let mut slot = Slot::default();
            s.begin(Some(Duration::ZERO));
            while s.run(&re, vec!["abc".into()], &mut slot).is_err() {
                woken.recv_timeout(Duration::from_secs(10)).expect("a wake");
                s.woken();
            }
        }
    }

    /// With each worker on a job, a search is left for want of one, and
    /// the worker that ends a job wakes the thread for it.
    #[test]
    fn a_search_left_for_want_of_a_worker_is_woken_for() {
        let (wake, woken) = wake();
        let mut s = Step::new(Pool::new(wake));
        s.begin(Some(Duration::ZERO));
        let re = b();
        let held = s.hold();
        let mut slots: Vec<Slot> = (0..WORKERS).map(|_| Slot::default()).collect();
        for (i, slot) in slots.iter_mut().enumerate() {
            assert_eq!(s.run(&re, vec!["b".repeat(i + 1)], slot), Err(OutOfTime));
            assert!(slot.waits());
        }
        s.begin(Some(Duration::ZERO));
        let mut slot = Slot::default();
        assert_eq!(s.run(&re, vec!["abc".into()], &mut slot), Err(OutOfTime));
        assert!(!slot.waits(), "no worker took it");
        assert!(s.left());
        assert!(woken.try_recv().is_err());
        drop(held);
        woken.recv_timeout(Duration::from_secs(10)).expect("a wake");
        s.begin(None);
        assert_eq!(taken(&s, &re, &["abc"], &mut slot), vec![vec![1..2]]);
    }
}
