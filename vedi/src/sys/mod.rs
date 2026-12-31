//! Everything that talks to the operating system.
//!
//! - The terminal: `tty` for its size and mode, `input` for the keys it
//!   sends, `term` for drawing to it.
//! - `clipboard` copies; `edit` opens the editor, and `link` a link.
//! - `proc` and `opencmd` run other programs.
//! - `poll` waits for an input to have more to read.
//! - `watch` notices when a file changes.
//! - `save` writes the file for `:write`; `history` keeps the prompt
//!   history between runs, and `history_file` saves it.
//! - `spill` makes the file large piped input is kept in.
//! - `words` splits a line into words as a shell would.
//!
//! What needs Unix is in `unix`; `stub` stands in for it elsewhere. No
//! other module asks which system it is built for.
//!
//! This is the only place unsafe code is allowed.

pub mod history;
pub mod input;
pub mod words;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;

#[cfg(not(unix))]
mod stub;
#[cfg(not(unix))]
pub use stub::*;

/// The directory an environment variable's `value` names; none when
/// unset, empty or relative. A relative one would be looked for where
/// vedi is run, in a directory another may have filled.
pub fn env_dir(value: Option<std::ffi::OsString>) -> Option<std::path::PathBuf> {
    value
        .map(std::path::PathBuf::from)
        .filter(|dir| dir.is_absolute())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    /// What only some systems have, by the names code reaches it with.
    const NEEDLES: [&str; 6] = [
        "cfg(unix)",
        "cfg(not(unix))",
        "target_",
        "std::os::",
        "libc::",
        "signal_hook::",
    ];

    fn sources(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                sources(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    /// The library builds where there is no Unix, as for the web, so
    /// long as only `sys` needs one. `main.rs` is the Unix program and
    /// unit tests run on Unix alone: both may.
    #[test]
    fn only_sys_names_the_system() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        sources(&src, &mut files);
        assert!(files.len() > 20, "{} sources", files.len());
        let mut found = Vec::new();
        for f in files {
            let name = f.strip_prefix(&src).unwrap();
            let test = name.iter().any(|c| c == "tests") || name.ends_with("main_tests.rs");
            if test || name.starts_with("sys") || name.starts_with("main.rs") {
                continue;
            }
            let mut tested = false;
            for (i, line) in fs::read_to_string(&f).unwrap().lines().enumerate() {
                // `mod tests;` names a file, skipped by its name.
                if tested && line.contains("mod ") && line.ends_with('{') {
                    break;
                }
                tested = line == "#[cfg(test)]";
                if NEEDLES.iter().any(|n| line.contains(n)) {
                    found.push(format!("{}:{}: {}", name.display(), i + 1, line.trim()));
                }
            }
        }
        assert!(found.is_empty(), "{}", found.join("\n"));
    }
}
