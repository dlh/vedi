//! Everything that talks to the operating system.
//!
//! - The terminal: `tty` for its size and mode, `input` for the keys it
//!   sends, `term` for drawing to it.
//! - `clipboard` copies; `edit` opens the editor.
//! - `proc` and `opencmd` run other programs.
//! - `poll` waits for an input to have more to read.
//! - `watch` notices when a file changes.
//! - `save` writes the file for `:write`; `history` keeps the prompt
//!   history between runs.
//! - `spill` makes the file large piped input is kept in.
//! - `words` splits a line into words as a shell would.
//!
//! This is the only place unsafe code is allowed.

pub mod clipboard;
pub mod edit;
pub mod history;
pub mod input;
pub mod opencmd;
pub mod poll;
pub mod proc;
pub mod save;
pub mod spill;
pub mod term;
pub mod tty;
pub mod watch;
pub mod words;
