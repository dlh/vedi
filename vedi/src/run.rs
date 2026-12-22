//! Runs the pager: the loop that waits for events and gives each to
//! the app.
//!
//! `App::turn` takes an event and draws, and `App::work` goes on with
//! a list or a count between events. What blocks stays on a thread of
//! its own and sends its events here: the terminal's input, the
//! reader, the watch, a copy.

use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};

use crate::app::{App, Event, Flow};
use crate::view::screen::Terminal;

/// Draws and gives `app` its events until an action quits or `rx`
/// closes, and returns `App::kept_view` on a quit.
pub fn run<T: Terminal>(app: &mut App<T>, rx: Receiver<Event>) -> Option<Vec<u8>> {
    app.draw();
    loop {
        let ev = next(app, &rx)?;
        if app.turn(ev, || rx.try_recv().ok()) == Flow::Quit {
            return app.kept_view();
        }
    }
}

/// The next event, or a tick when the app's deadline passes first;
/// `None` once `rx` closes. With no event waiting the app goes on with
/// what it has under way, a large text's list or count, which so are
/// made between the keys and not before the next.
pub fn next<T: Terminal>(app: &mut App<T>, rx: &Receiver<Event>) -> Option<Event> {
    while app.busy() {
        match rx.try_recv() {
            Ok(ev) => return Some(ev),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => return None,
        }
        if app.work() {
            return Some(Event::Tick);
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
