//! The input, from raw bytes to lines with colors.
//!
//! - `source` joins several inputs into one.
//! - `reader` reads it in the background.
//! - `index` finds where each line starts.
//! - `buffer` holds the bytes and decodes a line when asked.
//! - `ansi` decodes the color escapes.
//! - `search` finds matches; `jobs` runs a regex search on a worker.

pub mod ansi;
pub mod buffer;
pub mod index;
pub mod jobs;
pub mod reader;
pub mod search;
pub mod source;
