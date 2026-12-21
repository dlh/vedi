//! Putting lines on the screen.
//!
//! - `style` holds colors and themes.
//! - `mixed` builds the default theme from the terminal's own colors.
//! - `layout` wraps a line into screen rows.
//! - `screen` is the grid of cells for one frame.
//! - `render` turns cells into terminal escapes.
//! - `charset` keeps the bytes written to what the terminal decodes.

pub mod charset;
pub mod layout;
pub mod mixed;
pub mod render;
pub mod screen;
pub mod style;
