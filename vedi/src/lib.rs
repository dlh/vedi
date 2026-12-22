//! vedi as a library. `main.rs` sets it up and runs it.
//!
//! - `text` reads the input and turns it into lines with colors.
//! - `view` lays those lines out on the screen.
//! - `input` holds what a user can configure: keys, settings, themes.
//! - `app` is the pager: what each key, command and click does.
//! - `run` is the loop that gives the app its events.
//! - `cli` reads the command line.
//! - `sys` talks to the operating system and the terminal.
//!
//! `app` never touches the system directly. It copies, saves, opens the
//! editor and reloads through the hooks in `app::options`, which
//! `main.rs` fills in from `sys`, and tests fill in with fakes.

pub mod app;
pub mod cli;
pub mod input;
pub mod run;
pub mod sys;
pub mod text;
pub mod view;

pub const VERSION: &str = env!("VEDI_VERSION");
