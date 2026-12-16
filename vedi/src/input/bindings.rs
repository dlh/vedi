//! The bindings in effect: the defaults, or what clear_all_shortcuts
//! left, with the keys setting's maps laid over, then the map lines.

use std::mem;

use crate::input::builtin;
use crate::input::config;
use crate::input::keymap::{Binding, DEFAULTS, Keymap};

/// The map lines, and the map the last clear_all_shortcuts left for
/// them to lay over in place of the defaults.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Maps {
    pub base: Option<Keymap>,
    /// map lines, in order.
    pub lines: Vec<Binding>,
}

impl Maps {
    /// The bindings under the keys setting `keys`.
    pub fn keymap(&self, keys: &str) -> Keymap {
        let base = self.base.clone().unwrap_or_else(default_keymap);
        let base = match builtin::keys(keys) {
            Some(k) => base.apply(&k),
            None => base,
        };
        base.apply(&self.lines)
    }
}

/// The map lines and keys setting, with the bindings they make kept in
/// step.
pub struct Bindings {
    maps: Maps,
    keys: &'static str,
    keymap: Keymap,
}

impl Bindings {
    pub fn new(maps: Maps, keys: &'static str) -> Bindings {
        let keymap = maps.keymap(keys);
        Bindings { maps, keys, keymap }
    }

    #[inline]
    pub fn keymap(&self) -> &Keymap {
        &self.keymap
    }

    /// Lays map `lines` over the rest; whether the bindings changed.
    pub fn map(&mut self, lines: Vec<Binding>) -> bool {
        if lines.is_empty() {
            return false;
        }
        self.maps.lines.extend(lines);
        self.rebuild()
    }

    /// Sets the keys setting, under the map lines; whether the bindings
    /// changed.
    pub fn set_keys(&mut self, keys: &'static str) -> bool {
        if keys == self.keys {
            return false;
        }
        self.keys = keys;
        self.rebuild()
    }

    fn rebuild(&mut self) -> bool {
        let old = mem::replace(&mut self.keymap, self.maps.keymap(self.keys));
        old != self.keymap
    }
}

/// The default bindings.
pub fn default_keymap() -> Keymap {
    Keymap::new(
        config::parse("defaults.conf", DEFAULTS)
            .expect("defaults.conf parses")
            .maps
            .lines,
    )
}
