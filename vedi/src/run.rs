//! Runs the pager: the loop that waits for events and gives each to
//! the app.
//!
//! `App::turn` takes an event and draws, and `App::work` goes on with
//! a search between events. What blocks stays on a thread of its own
//! and sends its events here: the terminal's input, the reader, the
//! watch, a copy, a worker with a regex search the loop left it.

use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};

use crate::app::{App, Event, Flow, Idle};
use crate::view::screen::Terminal;

/// Draws and gives `app` its events until an action quits or `rx`
/// closes, and returns `App::kept_view` on a quit.
pub fn run<T: Terminal>(app: &mut App<T>, rx: Receiver<Event>) -> Option<Vec<u8>> {
    // Progress queued while the terminal was set up is taken before the
    // first frame: input already read is not reported as being read.
    match rx.try_recv() {
        Ok(ev) => {
            if app.turn(ev, || rx.try_recv().ok()) == Flow::Quit {
                return app.kept_view();
            }
        }
        Err(_) => app.draw(),
    }
    loop {
        let ev = next(app, &rx)?;
        if app.turn(ev, || rx.try_recv().ok()) == Flow::Quit {
            return app.kept_view();
        }
    }
}

/// The next event, or a tick when the app's deadline passes first;
/// `None` once `rx` closes. With no event waiting the app goes on with
/// what it has under way, a large text's list or count or a slow
/// search, which so are made between the keys and not before the next.
/// Once that waits on a worker the loop waits for an event, as the
/// worker's wake is: a key then is taken at once.
pub fn next<T: Terminal>(app: &mut App<T>, rx: &Receiver<Event>) -> Option<Event> {
    loop {
        match app.idle() {
            Idle::Tick => return Some(Event::Tick),
            Idle::Wait => break,
            Idle::Work => {}
        }
        match rx.try_recv() {
            Ok(ev) => return Some(ev),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => return None,
        }
        if app.work() {
            return Some(Event::Tick);
        }
        if app.left() {
            break;
        }
    }
    match app.wait() {
        Some(d) => match rx.recv_timeout(d) {
            Ok(ev) => Some(ev),
            Err(RecvTimeoutError::Timeout) => Some(Event::Tick),
            Err(RecvTimeoutError::Disconnected) => None,
        },
        None => rx.recv().ok(),
    }
}
