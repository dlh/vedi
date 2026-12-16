//! What a user can configure.
//!
//! - `key` names a key, such as `Ctrl+f`.
//! - `action` is what a key can do.
//! - `keymap` holds the default bindings.
//! - `bindings` holds the bindings in effect after the config.
//! - `setting` is each setting and its values.
//! - `config` reads vedi.conf.
//! - `builtin` holds the built-in themes and key sets.
//! - `help` lays out the help screen's rows.

pub mod action;
pub mod bindings;
pub mod builtin;
pub mod config;
pub mod help;
pub mod key;
pub mod keymap;
pub mod setting;
