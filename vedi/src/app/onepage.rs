//! -F's decision: print text that fits one screen instead of paging it.

use crate::app::text_view::Selection;
use crate::text::ansi::{Parser, ViewStyle};
use crate::text::buffer::{Buffer, Line, Pos, body};
use crate::text::index::BLOCK_LINES;
use crate::view::charset::{self, Charset};
use crate::view::layout::{Layout, Mode, TabStops, WrapStyle};

/// -F's decision about the text read so far.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// The text fits so far but has not ended: it may grow.
    Undecided,
    /// It ended fitting the screen: print it; the pager never opens.
    Print,
    /// It outgrew the screen, or ended with a read error to show.
    Page,
}

/// The decision for the text `buf` holds so far, on a `w`×`h` screen:
/// text that at EOF fits with `below` rows left under it, for the
/// shell's prompt, is printed instead of paged. The last row is the
/// text's however many are asked. The printed text is the terminal's
/// to lay out: it wraps whatever the mode and its tabs stop every 8
/// cells whatever tab_width says, so it is measured that way. `seps`
/// counts a row for each input when there are several, as the pager
/// draws one. A char `charset` spells is measured as its spelling, which
/// the terminal wraps cell by cell.
pub fn one_page(
    buf: &Buffer,
    w: usize,
    h: usize,
    below: usize,
    seps: bool,
    charset: Charset,
) -> Verdict {
    // EOF first: nothing appends between it and the measuring, so the
    // rows counted are the whole text's.
    let eof = match buf.finished() {
        Some(Err(_)) => return Verdict::Page,
        Some(Ok(())) => true,
        None => false,
    };
    let l = Layout {
        width: w,
        mode: Mode::Wrap,
        tab: 0,
        stops: TabStops::default(),
        wrap_style: WrapStyle::Char,
        charset: Charset::Utf8,
    };
    let fit = h.saturating_sub(below).max(1);
    let seps = seps && buf.parts().len() > 1;
    let mut rows = 0;
    let mut text = Vec::new();
    let mut spelled = String::new();
    for i in 0..buf.len() {
        if seps && buf.starts_part(i) {
            rows += 1;
        }
        buf.text(i, &mut text);
        if charset == Charset::Ascii && !text.iter().all(char::is_ascii) {
            spelled.clear();
            text.iter().for_each(|&c| charset::spell(c, &mut spelled));
            text.clear();
            text.extend(spelled.chars());
        }
        rows += l.line(&text).rows();
        if rows > fit {
            return Verdict::Page;
        }
    }
    // A line whose bytes are gone from a file that shrank is found by
    // reading it, and is paged so it is seen.
    if buf.read_error().is_some() {
        return Verdict::Page;
    }
    if eof {
        Verdict::Print
    } else {
        Verdict::Undecided
    }
}

/// The text as its bytes, but for the lines that took colors from
/// `buf`'s `--highlight` commands, given as SGR with their own line endings:
/// what -F prints of a colored buffer.
pub fn colored_text(buf: &Buffer) -> Vec<u8> {
    let (mut out, mut block) = (Vec::new(), Vec::new());
    let mut own = Parser::default();
    let mut as_is = Line::default();
    for k in 0..buf.blocks() {
        // Bytes that could not be read are missing, as from `write_to`.
        let _ = buf.read_block(k, &mut block);
        for (j, raw) in block.split_inclusive(|&c| c == b'\n').enumerate() {
            let i = k * BLOCK_LINES + j;
            let line = body(raw);
            as_is.text.clear();
            as_is.runs.clear();
            own.parse(line, &mut as_is.text, &mut as_is.runs);
            // A line with escapes of its own is printed with them.
            if as_is.unstyled() && !line.contains(&0x1b) && !buf.line(i).unstyled() {
                let all = Selection {
                    start: Pos { line: i, col: 0 },
                    end: Pos {
                        line: i,
                        col: buf.line(i).text.len(),
                    },
                    newline: false,
                    block: None,
                };
                let mut colored = Vec::new();
                all.shown(buf, ViewStyle::Color, &mut colored);
                out.extend(colored);
                out.extend(&raw[line.len()..]);
            } else {
                out.extend(raw);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};

    use super::*;
    use crate::text::buffer::ReadError;
    use crate::text::buffer::tests::{Fill, temp};

    fn reading(text: &str) -> Buffer {
        let mut f = Fill::memory(false);
        f.part();
        f.write(text.as_bytes());
        f.buf
    }

    fn read(text: &str) -> Buffer {
        let mut f = Fill::memory(false);
        f.part();
        f.write(text.as_bytes());
        f.finish(None);
        f.buf
    }

    #[test]
    fn undecided_before_eof() {
        assert_eq!(
            one_page(&reading("1\n2\n"), 40, 3, 1, false, Charset::Utf8),
            Verdict::Undecided
        );
    }

    /// Text that outgrows the screen is paged as soon as it does, before EOF.
    #[test]
    fn pages_when_too_long() {
        assert_eq!(
            one_page(&reading("1\n2\n3\n"), 40, 3, 1, false, Charset::Utf8),
            Verdict::Page
        );
    }

    #[test]
    fn prints_when_fits() {
        assert_eq!(
            one_page(&read("1\n2\n"), 40, 3, 1, false, Charset::Utf8),
            Verdict::Print
        );
    }

    /// With several inputs the row naming each takes a row of the screen.
    #[test]
    fn counts_separators() {
        let mut f = Fill::memory(false);
        f.part();
        f.write(b"1\n");
        f.part();
        f.write(b"2\n");
        f.finish(None);
        assert_eq!(
            one_page(&f.buf, 40, 3, 1, true, Charset::Utf8),
            Verdict::Page
        );
        assert_eq!(
            one_page(&f.buf, 40, 3, 1, false, Charset::Utf8),
            Verdict::Print
        );
        assert_eq!(
            one_page(&read("1\n2\n"), 40, 3, 1, true, Charset::Utf8),
            Verdict::Print,
            "no row names a lone input"
        );
    }

    #[test]
    fn pages_on_read_error() {
        let mut f = Fill::memory(false);
        f.part();
        f.write(b"1\n");
        f.finish(Some(ReadError::Io(std::sync::Arc::new(
            std::io::Error::other("disk on fire"),
        ))));
        assert_eq!(
            one_page(&f.buf, 40, 3, 1, false, Charset::Utf8),
            Verdict::Page
        );
    }

    /// A file that shrank after it was read has no bytes for its lines.
    /// Measuring is what finds that, after the reader reported no
    /// error; -F pages so the error is shown rather than printing what
    /// is left.
    #[test]
    fn pages_on_error_found_measuring() {
        let path = temp(b"1\n2\n");
        let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
        f.part();
        f.write(b"1\n2\n");
        f.finish(None);
        fs::write(&path, b"").unwrap();
        assert_eq!(
            one_page(&f.buf, 40, 3, 1, false, Charset::Utf8),
            Verdict::Page
        );
        assert!(
            f.buf.read_error().is_some(),
            "the truncation was not found while measuring, so the test proves nothing"
        );
    }

    /// A one-row screen has no status line, so its one row is the text's.
    #[test]
    fn one_row_screen() {
        assert_eq!(
            one_page(&read("1\n"), 40, 1, 1, false, Charset::Utf8),
            Verdict::Print
        );
    }

    /// The text fits when it leaves the rows asked for below it, and
    /// the last row is the text's however many are asked.
    #[test]
    fn rows_below() {
        let buf = read("1\n2\n");
        for (h, below, want) in [
            (4, 2, Verdict::Print),
            (3, 2, Verdict::Page),
            (3, 1, Verdict::Print),
            (2, 1, Verdict::Page),
        ] {
            assert_eq!(
                one_page(&buf, 40, h, below, false, Charset::Utf8),
                want,
                "{h} rows leaving {below}"
            );
        }
        assert_eq!(
            one_page(&read("1\n"), 40, 2, 5, false, Charset::Utf8),
            Verdict::Print
        );
    }

    /// -F measures a char `Ascii` spells as the terminal wraps its
    /// spelling, cell by cell: thirteen 日 are 156 cells, two rows of 80,
    /// where six whole spellings to a row would take three.
    #[test]
    fn ascii_spelled() {
        let buf = read(&"日".repeat(13));
        assert_eq!(
            one_page(&buf, 80, 2, 1, false, Charset::Utf8),
            Verdict::Print
        );
        assert_eq!(
            one_page(&buf, 80, 3, 1, false, Charset::Ascii),
            Verdict::Print
        );
        assert_eq!(
            one_page(&buf, 77, 3, 1, false, Charset::Ascii),
            Verdict::Page
        );
    }

    /// -F measures the text as raw shows it, the escapes taking cells.
    #[test]
    fn view_style_raw() {
        let mut buf = read("\x1b[31mred\x1b[0m\n");
        assert_eq!(
            one_page(&buf, 10, 2, 1, true, Charset::Utf8),
            Verdict::Print
        );
        buf.set_literal(true);
        assert_eq!(one_page(&buf, 10, 2, 1, true, Charset::Utf8), Verdict::Page);
    }
}
