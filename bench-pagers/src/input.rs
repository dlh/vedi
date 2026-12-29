use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

/// Begins line i (1-based) and is what the harness waits for. The colon
/// keeps "00000001:" from matching inside a longer number, and is never
/// skipped as a blank cell the way a space is.
pub fn marker(i: usize) -> String {
    format!("{i:08}:")
}

/// The plain text of every line, which follows the marker once the
/// escapes are gone.
pub const FILLER: &str = "some plain text about sixty bold columns wide";

/// What every `RARE_EVERY`th line ends with, for a filter to keep.
pub const RARE: &str = "needle";

pub const RARE_EVERY: usize = 100;

/// What one line alone ends with, for a search to find and a filter to
/// keep: `once_at`. It
/// has no letter of the search that fails, which moor would find as it
/// is typed.
pub const ONCE: &str = "walrus";

/// The line of n that ends with `ONCE`: nine tenths of the way down.
pub fn once_at(n: usize) -> usize {
    n * 9 / 10 + 1
}

/// Writes n lines to path: a marker, then colored filler, 54 columns in
/// all so nothing wraps at 80, nor where `RARE` and `ONCE` follow.
pub fn write_input(path: &Path, n: usize) -> io::Result<()> {
    let mut w = BufWriter::with_capacity(1 << 20, File::create(path)?);
    let once = once_at(n);
    for i in 1..=n {
        write!(
            w,
            "{}\x1b[32msome plain text about\x1b[0m sixty \x1b[1mbold\x1b[0m columns wide",
            marker(i)
        )?;
        if i.is_multiple_of(RARE_EVERY) {
            write!(w, " {RARE}")?;
        }
        if i == once {
            write!(w, " {ONCE}")?;
        }
        writeln!(w)?;
    }
    w.flush()
}

/// The lines `write_carry` writes: more than a screen, so its last line
/// shows without the first.
pub const CARRY_LINES: usize = 200;

/// Writes `CARRY_LINES` lines to path. The first opens a color and no
/// line closes it, so a terminal shows them all in it.
pub fn write_carry(path: &Path) -> io::Result<()> {
    let mut w = BufWriter::new(File::create(path)?);
    write!(w, "\x1b[31m")?;
    for i in 1..=CARRY_LINES {
        writeln!(w, "{}{FILLER}", marker(i))?;
    }
    w.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TempDir;
    use crate::screen::Screen;

    #[test]
    fn write() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("in");
        write_input(&path, 3).unwrap();
        let data = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = data.strip_suffix('\n').unwrap().split('\n').collect();
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[2].starts_with(&marker(3)), "{lines:?}");
        let mut s = Screen::new(1, 80);
        s.write(lines[0].as_bytes());
        assert_eq!(s.to_string().trim_end().len(), 54);
    }

    /// One escape, before the first line's marker.
    #[test]
    fn carry() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("carry");
        write_carry(&path).unwrap();
        let data = std::fs::read_to_string(&path).unwrap();
        assert_eq!(data.lines().count(), CARRY_LINES);
        assert!(data.starts_with(&format!("\x1b[31m{}", marker(1))));
        assert_eq!(data.matches('\x1b').count(), 1);
        let mut s = Screen::new(2, 80);
        s.write(
            data.lines()
                .take(2)
                .collect::<Vec<_>>()
                .join("\r\n")
                .as_bytes(),
        );
        assert_eq!(s.colored(&marker(2)), Some(true));
    }

    /// A filter has every hundredth line to keep, and a search one line
    /// to find, whichever line that is.
    #[test]
    fn rare_and_once() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("in");
        for n in [200, 222] {
            write_input(&path, n).unwrap();
            let data = std::fs::read_to_string(&path).unwrap();
            let with = |word: &str| -> Vec<usize> {
                let lines = data.lines().enumerate();
                lines
                    .filter(|(_, l)| l.contains(word))
                    .map(|(i, _)| i + 1)
                    .collect()
            };
            assert_eq!(with(RARE), [100, 200], "{n}");
            assert_eq!(with(ONCE), [once_at(n)], "{n}");
            let longest = data.lines().map(|l| {
                let mut s = Screen::new(1, 80);
                s.write(l.as_bytes());
                s.to_string().trim_end().len()
            });
            assert!(longest.max().unwrap() < 80, "{n}");
        }
        assert_eq!((once_at(200), once_at(222)), (181, 200));
    }
}
