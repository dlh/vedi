//! What the loop is told: keys, the mouse, a resize, the reader's
//! progress, a file change, and the timer.

use crate::app::slice::Colors;
use crate::input::key::Key;
use crate::text::buffer::Progress;
use crate::text::reader::Gen;

pub enum Event {
    Key(Key),
    /// A key pressed with Ctrl, Alt or Cmd, and the text the terminal
    /// says it typed: Option+v on macOS is Alt+v and `√`. Which was
    /// meant is for the bindings to say.
    KeyText(Key, String),
    Mouse(Mouse),
    /// Button 3 went down.
    RightPress,
    /// Text pasted, bracketed by the terminal so it is not keys.
    Paste(String),
    /// Columns and rows; the terminal already has them.
    Resize(usize, usize),
    /// From the reader of generation `Gen`; a stale one is dropped.
    Progress(Gen, Progress),
    /// From the reader of the colors for the text of generation `Gen`.
    Colors(Gen, usize, Progress),
    /// The colors of an excerpt, or none, from the job with the id.
    Slice(u64, Option<Colors>),
    /// The file changed on disk.
    Changed,
    /// A deadline passed: the redraw hold, or the auto-scroll tick.
    Tick,
    /// A copy's result is in.
    Copied,
    /// The program run to open a link failed, and why.
    LinkFailed(String),
    /// A worker is done with what the loop left it: a regex search's
    /// matches are in.
    Woken,
    /// The terminal's input ended: it is gone.
    Hangup,
    /// SIGTSTP: the terminal is to be handed back and vedi stopped.
    Suspend,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Mouse {
    pub kind: MouseKind,
    pub x: usize,
    pub y: usize,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum MouseKind {
    Press,
    Release,
    Drag,
    /// Ticks down and right; negative is up and left.
    Wheel {
        rows: i32,
        cols: i32,
    },
    /// Rows down and columns right, each one cell: a finger's swipe,
    /// which the text keeps to as a tick's rows would not. Negative is
    /// up and left.
    Scroll {
        rows: i32,
        cols: i32,
    },
}
