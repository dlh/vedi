use super::*;

/// A listed line is drawn in the colors the text shows it in, those it
/// carries in from an earlier line included, though that line is not
/// listed; the pointed one on the selection's background.
#[test]
fn list_keeps_carried_colors() {
    let mut opts = options();
    let blue = Color::Palette(4);
    opts.settings.theme[Element::Selection] = Style::default().bg(blue);
    let mut a = app(20, 4, "\x1b[31mred\nstill red\x1b[0m\nplain\n", opts);
    press(&mut a, "& s t i l l");
    assert_eq!(row(&a, 0), "still red");
    // Past the match, which has its own style.
    let red = Style::default().fg(Color::Palette(1));
    assert_eq!(style(&a, 6, 0), red.bg(blue), "pointed");
    assert_eq!(row(&a, 3), "&still         1/3✕");
    press(
        &mut a,
        "Backspace Backspace Backspace Backspace Backspace p",
    );
    assert_eq!(row(&a, 0), "plain");
    assert_eq!(style(&a, 1, 0).fg, Color::Default);
}

/// A listed line may leave a color on; the next listed, which does not
/// follow it in the text, is drawn in its own. The pointed line, under
/// a selection with no background, is the selection.
#[test]
fn list_resets_after_a_raw_line() {
    let mut a = app(20, 4, "\x1b[31mred a\n\x1b[0mb\nplain a\n", options());
    press(&mut a, "& a Ctrl+n");
    assert_eq!((row(&a, 0), row(&a, 1)), ("red a".into(), "plain a".into()));
    assert_eq!(style(&a, 0, 0).fg, Color::Palette(1));
    assert_eq!(style(&a, 0, 1), SELECTION, "pointed");
    press(&mut a, "Ctrl+p");
    assert_eq!(style(&a, 0, 0), SELECTION, "pointed, though red");
}

/// A line listed without the line before it starts in the color that
/// line left on, and so does the next, which follows it in the text.
#[test]
fn list_keeps_colors_after_a_skipped_line() {
    let mut a = app(20, 4, "\x1b[31mskip\nmatch one\nmatch two\n", options());
    press(&mut a, "& m a t c h Enter");
    assert_eq!(row(&a, 1), "match two");
    // Past the match, which has its own style.
    assert_eq!(style(&a, 6, 1).fg, Color::Palette(1));
}

/// A line that starts a block of the text is listed in the color
/// carried into the block.
#[test]
fn list_resyncs_colors_at_a_block() {
    let mut input = String::from("\x1b[31mx\n");
    input.extend(std::iter::repeat_n("y z\n", BLOCK_LINES));
    let mut a = app(20, 4, &input, options());
    press(&mut a, "& y Enter G");
    assert_eq!(row(&a, 1), "y z");
    assert_eq!(style(&a, 2, 1).fg, Color::Palette(1));
}

/// The text's read error shows over the list, and the list ends with it.
#[test]
fn list_keeps_read_error_in_status() {
    let (mut a, mut ix) = reading(30, 4, options());
    feed(&mut a, &mut ix, "partial\n");
    done(&mut a, &mut ix, Some("disk on fire"));
    press(&mut a, "& Enter");
    assert_eq!(row(&a, 0), "partial");
    assert_eq!(row(&a, 3), "read error: disk on fire");
}

/// An unterminated last line keeps the \r it ends with: listed with a
/// newline after it, the two would read as CRLF. The reader delivers
/// that line before it says the input is done, and the list takes it
/// up then.
#[test]
fn list_keeps_a_final_carriage_return() {
    let mut a = app(20, 4, "foo\r", options());
    assert_eq!(row(&a, 0), "foo^M");
    press(&mut a, "& Enter");
    assert_eq!(row(&a, 0), "foo^M");

    let (mut a, mut ix) = reading(20, 4, options());
    feed(&mut a, &mut ix, "skip\nfoo\r");
    press(&mut a, "& f o o");
    done(&mut a, &mut ix, None);
    assert_eq!(row(&a, 0), "foo^M");
    assert_eq!(row(&a, 3), "&foo           1/2✕");
}

/// A block the file no longer holds lists as empty lines, not as the
/// bytes of the block read before it, colored or raw.
#[test]
fn list_does_not_reuse_a_block_it_could_not_read() {
    for style in [ViewStyle::Color, ViewStyle::Raw] {
        let text: String = (0..2 * BLOCK_LINES)
            .map(|i| format!("line {i}\n"))
            .collect();
        let path = temp(text.as_bytes());
        let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
        f.part();
        f.write(text.as_bytes());
        f.finish(None);
        let mut opts = options();
        opts.settings.view_style = style;
        let mut a = App::new(TestTerminal::new(30, 4), f.buf, GEN, opts);
        a.draw();
        let cut = text.find(&format!("line {BLOCK_LINES}\n")).unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(cut as u64)
            .unwrap();
        press(&mut a, "& Enter G");
        assert_eq!(row(&a, 2), "", "{style}: the last listed line");
        assert_eq!(row(&a, 3), "read error: input truncated", "{style}");
        press(&mut a, "g");
        assert_eq!(row(&a, 0), "line 0", "{style}");
    }
}

/// A file cut short once it is listed: the list reads the text's bytes
/// itself, and the error a line of it hits shows as the text's would.
#[test]
fn list_shows_its_own_read_error() {
    // More blocks than stay decoded, so the last is read again.
    let text: String = (0..(CACHED_BLOCKS + 4) * BLOCK_LINES)
        .map(|i| format!("line {i}\n"))
        .collect();
    let path = temp(text.as_bytes());
    let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
    f.part();
    f.write(text.as_bytes());
    f.finish(None);
    let mut a = App::new(TestTerminal::new(30, 4), f.buf, GEN, options());
    a.draw();
    press(&mut a, "& Enter");
    assert_eq!(row(&a, 0), "line 0");
    let cut = text.find(&format!("line {BLOCK_LINES}\n")).unwrap();
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(cut as u64)
        .unwrap();
    // A line of a block not decoded yet.
    press(&mut a, ": 3 0 0 Enter");
    assert!(a.views.text().buf().read_error().is_none(), "the list's");
    assert_eq!(row(&a, 3), "read error: input truncated");
}

/// A \r a line ends with, after the one the input's \r\n lost, stays:
/// listed with a \n after it, the two would read as \r\n again.
#[test]
fn list_keeps_a_carriage_return_a_line_ends_with() {
    let mut a = app(20, 4, "skip\nfoo\r\r\n", options());
    assert_eq!(row(&a, 1), "foo^M");
    press(&mut a, "& f o o Enter");
    assert_eq!(row(&a, 0), "foo^M");
}

/// The list holds none of the text's bytes: it reads its lines where
/// the text keeps them. Lines listed apart start in the style the text
/// has there, which is all that is written for the list.
#[test]
fn list_holds_no_copy_of_its_lines() {
    let long = "x".repeat(200);
    let input =
        format!("a {long}\nskip\n\x1b[31mskip\nb {long}\nc {long}\x1b[0m\nskip\nd {long}\n");
    let mut a = app(20, 4, &input, options());
    press(&mut a, "&");
    assert_eq!(a.views.shown.buf().len(), 7);
    assert_eq!(a.views.shown.buf().pieces(), (1, 0), "every line");
    press(&mut a, "x x");
    let list = a.views.shown.buf();
    assert_eq!(list.len(), 4);
    // The first line; red for b; b and c, which follow one another; d,
    // which starts as c ends.
    let red = b"\x1b]8;;\x1b\\\x1b[0;31m".len();
    assert_eq!(list.pieces(), (4, red));
    assert_eq!(list.line(1).runs[0].style.fg, Color::Palette(1));
    assert_eq!(list.line(3).runs[0].style.fg, Color::Default);
}

/// Text piped in is kept part in memory and part in a file, and its
/// list reads each line where it is: none is copied.
#[test]
fn list_reads_piped_text_where_it_is_kept() {
    let input: String = (0..3 * BLOCK_LINES)
        .map(|i| format!("line {i} of them\n"))
        .collect();
    let mut f = Fill::spilled(input.len() as u64 / 2);
    f.part();
    for chunk in input.as_bytes().chunks(100) {
        f.write(chunk);
    }
    f.finish(None);
    let mut a = App::new(TestTerminal::new(30, 4), f.buf, GEN, options());
    a.draw();
    press(&mut a, "&");
    let list = a.views.shown.buf();
    assert_eq!(list.len(), 3 * BLOCK_LINES);
    assert_eq!(list.pieces().1, 0);
    reads_as_indexed(list, "all");
    press(&mut a, "7");
    let list = a.views.shown.buf();
    assert_eq!(
        list.len(),
        (0..3 * BLOCK_LINES)
            .filter(|i| i.to_string().contains('7'))
            .count()
    );
    assert_eq!(list.pieces().1, 0);
    reads_as_indexed(list, "7");
    let last: String = list.line(list.len() - 1).text.iter().collect();
    assert_eq!(last, "line 187 of them");
}

/// The list of every line takes each whole block as the text indexed
/// it, and reads the text only for the lines after the last of them:
/// a block's lines are found by reading it, which a block listed whole
/// needs none of.
#[test]
fn list_of_every_line_reads_no_whole_block() {
    let input: String = (0..3 * BLOCK_LINES + 5)
        .map(|i| format!("\x1b[3{}mline {i}\n", i % 7))
        .collect();
    let mut a = app(30, 4, &input, options());
    let before = a.views.text().buf().reads();
    press(&mut a, "&");
    let (text, list) = (a.views.text().buf(), a.views.shown.buf());
    assert_eq!(list.len(), 3 * BLOCK_LINES + 5);
    assert_eq!(text.reads() - before, 1, "the block of the last five lines");
    assert_eq!(list.pieces().1, 0);
    reads_as_indexed(list, "all");
}

/// A block that holds a line setting a title, or the first line of an
/// input, is read line by line: the list of every line has the text's
/// titles and inputs where the text has them.
#[test]
fn list_of_every_line_keeps_titles_and_inputs() {
    // A title in the first block and in the fourth.
    let titled = [40, 3 * BLOCK_LINES + 40];
    let lines = |from: usize, to: usize| -> String {
        (from..to)
            .map(|i| match titled.contains(&i) {
                true => format!("\x1b]0;title {i}\x07line {i}\n"),
                false => format!("line {i}\n"),
            })
            .collect()
    };
    let n = 5 * BLOCK_LINES + 9;
    // The second input begins in the middle of the third block, the
    // third at the start of the fifth.
    let cuts = [0, 2 * BLOCK_LINES + 20, 4 * BLOCK_LINES, n];
    let mut f = Fill::memory(false);
    for part in cuts.windows(2) {
        f.part();
        f.write(lines(part[0], part[1]).as_bytes());
    }
    f.finish(None);
    let mut a = App::new(TestTerminal::new(30, 4), f.buf, GEN, options());
    a.draw();
    press(&mut a, "&");
    let (text, list) = (a.views.text().buf(), a.views.shown.buf());
    assert_eq!(list.len(), n);
    assert_eq!(list.parts(), text.parts());
    assert_eq!(list.parts(), &cuts[..3]);
    assert_eq!(list.titles(), text.titles());
    assert_eq!(list.titles(), titled);
    for i in [0, 39, 40, 41, BLOCK_LINES, 3 * BLOCK_LINES + 63, n - 1] {
        assert_eq!(list.line(i).title, text.line(i).title, "line {i}");
    }
    reads_as_indexed(list, "all");
}

/// The list of every line of a text still being read grows with it:
/// a line that ends a block with no newline yet is listed once the
/// rest of it comes, and the blocks after it whole.
#[test]
fn list_of_every_line_grows_with_the_text() {
    let lines = |from: usize, to: usize| -> String {
        (from..to)
            .map(|i| format!("\x1b[3{}mline {i}\n", i % 7))
            .collect()
    };
    let b = BLOCK_LINES;
    let (mut a, mut ix) = reading(30, 4, options());
    feed(&mut a, &mut ix, &lines(0, b + 10));
    feed(&mut a, &mut ix, "half a ");
    press(&mut a, "&");
    feed(&mut a, &mut ix, "line\n");
    feed(&mut a, &mut ix, &lines(b + 11, 2 * b - 1));
    feed(&mut a, &mut ix, "the last of a block, ");
    feed(&mut a, &mut ix, "ended later\n");
    feed(&mut a, &mut ix, &lines(2 * b, 4 * b + 3));
    done(&mut a, &mut ix, None);
    let (text, list) = (a.views.text().buf(), a.views.shown.buf());
    assert_eq!(text.len(), 4 * b + 3);
    assert_eq!(list.len(), text.len());
    for i in [0, b - 1, b, b + 10, 2 * b - 1, 2 * b, 3 * b, 4 * b + 2] {
        let (want, got) = (text.line(i).clone(), list.line(i).clone());
        assert_eq!(got.text, want.text, "line {i}");
        assert_eq!(got.runs, want.runs, "line {i}");
    }
    reads_as_indexed(list, "all");
}

/// A listed line has the chars, styles and links the text shows it in,
/// whichever lines are listed before it: lines of every block, in
/// styles and links carried over lines and over block edges.
#[test]
fn list_shows_each_line_as_the_text_does() {
    let mut input = String::new();
    for i in 0..3 * BLOCK_LINES + 5 {
        if i % 7 == 3 {
            input.push_str("\x1b[31m");
        }
        if i % 13 == 5 {
            input.push_str("\x1b]8;;http://x/\x1b\\");
        }
        let (two, five) = (i % 2 == 0, i % 5 == 0);
        input.push_str(&format!("line {i} two={two} five={five}"));
        if i % 11 == 9 {
            input.push_str("\x1b[0m");
        }
        if i % 13 == 8 {
            input.push_str("\x1b]8;;\x1b\\");
        }
        input.push('\n');
    }
    for query in [
        "",
        "l",
        "t w o = t",
        "t w o = f",
        "f i v e = t",
        "1 Space t",
    ] {
        let mut a = app(40, 4, &input, options());
        press(&mut a, "&");
        press(&mut a, query);
        let f = a.filter.as_ref().unwrap();
        let (text, list) = (a.views.text().buf(), a.views.shown.buf());
        assert_eq!(list.len(), f.listed(), "{query}");
        assert!(f.listed() > 10, "{query}");
        for i in 0..list.len() {
            let li = f.line(i).unwrap();
            let (want, got) = (text.line(li).clone(), list.line(i).clone());
            assert_eq!(got.text, want.text, "{query}: line {li}");
            assert_eq!(got.runs, want.runs, "{query}: line {li}");
        }
    }
}

/// The list's index is the one its bytes are given when read anew,
/// though it is made without reading them: each line's chars, styles,
/// links and title, and the lines that set a title.
#[test]
fn list_index_is_what_its_bytes_read_to() {
    let mut input = String::new();
    let n = 4 * BLOCK_LINES + 5;
    for i in 0..n {
        if i % 7 == 3 {
            input.push_str("\x1b[31m");
        }
        if i % 13 == 5 {
            input.push_str("\x1b]8;;http://x/\x1b\\");
        }
        if i % 17 == 2 {
            input.push_str(&format!("\x1b]2;title {i}\x1b\\"));
        }
        let (two, five) = (i % 2 == 0, i % 5 == 0);
        input.push_str(&format!("line {i} two={two} five={five} late={}", i > 70));
        if i % 11 == 9 {
            input.push_str("\x1b[0m");
        }
        if i % 13 == 8 {
            input.push_str("\x1b]8;;\x1b\\");
        }
        // The last line has no newline.
        if i + 1 < n {
            input.push_str(if i % 9 == 4 { "\r\n" } else { "\n" });
        }
    }
    for query in [
        "",
        "l",
        "t w o = t",
        "t w o = f",
        "f i v e = t",
        "1 Space t",
        "l a t e = t",
        "t i t l e",
    ] {
        let mut a = app(40, 4, &input, options());
        press(&mut a, "&");
        press(&mut a, query);
        reads_as_indexed(a.views.shown.buf(), query);
    }
}

/// Checks `list`'s index against the one its bytes are given when read
/// anew: each line's chars, styles, links and title, the lines that
/// set a title, and that a line it says starts as its block does.
pub(crate) fn reads_as_indexed(list: &Buffer, case: &str) {
    let mut bytes = Vec::new();
    list.write_to(&mut bytes).unwrap();
    let mut f = Fill::memory(false);
    f.part();
    f.write(&bytes);
    f.finish(None);
    assert_eq!(list.len(), f.buf.len(), "{case}");
    assert_eq!(list.titles(), f.buf.titles(), "{case}");
    for i in 0..list.len() {
        let (want, got) = (f.buf.line(i).clone(), list.line(i).clone());
        assert_eq!(got.text, want.text, "{case}: line {i}");
        assert_eq!(got.runs, want.runs, "{case}: line {i}");
        assert_eq!(got.title, want.title, "{case}: line {i}");
        assert!(
            !list.starts_as_block(i) || f.buf.starts_as_block(i),
            "{case}: line {i}"
        );
    }
}

/// A link with an id and no URL is none, and the bytes written where a
/// run of lines begins hold none: the list is then not in the text's
/// state, and its lines are read, a block's first too.
#[test]
fn list_reads_on_from_a_state_it_cannot_hold() {
    let keep: String = (0..2 * BLOCK_LINES)
        .map(|i| format!("keep {i}\n"))
        .collect();
    let input = format!("skip\n\x1b]8;id=k;\x1b\\skip\n{keep}");
    let mut a = app(40, 4, &input, options());
    press(&mut a, "& k e e p");
    assert_eq!(a.views.shown.buf().len(), 2 * BLOCK_LINES);
    reads_as_indexed(a.views.shown.buf(), "keep");
}

/// A file changed in place since it was indexed has every listed line
/// read: a newline gone from a block's end joins two lines, and a
/// title written over a line is the list's, also when the file's time
/// of writing is put back.
#[test]
fn list_reads_a_changed_file() {
    let text: String = (0..2 * BLOCK_LINES)
        .map(|i| format!("line {i:03}\n"))
        .collect();
    let joined = text.replacen(&format!("line {:03}\n", BLOCK_LINES - 1), "line xxx ", 1);
    let titled = text.replacen("line 070", "\x1b]2;t\x07..", 1);
    assert_eq!((joined.len(), titled.len()), (text.len(), text.len()));
    for (rewritten, hidden, lines, titles) in [
        (&joined, false, 2 * BLOCK_LINES - 1, vec![]),
        (&joined, true, 2 * BLOCK_LINES - 1, vec![]),
        (&titled, false, 2 * BLOCK_LINES, vec![70]),
        (&titled, true, 2 * BLOCK_LINES, vec![70]),
    ] {
        let path = temp(text.as_bytes());
        let was = File::open(&path)
            .unwrap()
            .metadata()
            .unwrap()
            .modified()
            .unwrap();
        let mut f = Fill::paged(vec![File::open(&path).unwrap()]);
        f.part();
        f.write(text.as_bytes());
        f.finish(None);
        let mut a = App::new(TestTerminal::new(30, 4), f.buf, GEN, options());
        a.draw();
        // Past a tick of a coarse clock, which tells the change.
        thread::sleep(Duration::from_millis(20));
        std::fs::write(&path, rewritten).unwrap();
        let later = was + Duration::from_secs(2);
        let file = File::options().write(true).open(&path).unwrap();
        file.set_modified(if hidden { was } else { later }).unwrap();
        press(&mut a, "&");
        let list = a.views.shown.buf();
        assert_eq!(list.len(), lines, "hidden {hidden}");
        assert_eq!(list.titles(), titles, "hidden {hidden}");
        reads_as_indexed(list, "changed");
    }
}

/// A large text is listed a step with the key, which is drawn, and the
/// rest between keys, ending as the text does.
#[test]
fn list_is_made_between_keys() {
    let text = long();
    let n = text.lines().count();
    let mut a = app(40, 6, &text, options());
    press(&mut a, "&");
    assert_eq!(row(&a, 0), text.lines().next().unwrap().trim_end());
    assert!(a.listing());
    let first = listed(&a).len();
    assert!(0 < first && first < n, "{first} of {n}");
    assert!(a.views.shown.buf().finished().is_none());
    a.settle();
    assert_eq!(listed(&a), (0..n).collect::<Vec<_>>());
    assert!(a.views.shown.buf().finished().is_some());
}

/// A query typed while the list is being made lists what it would over
/// a list made: one that narrows the last looks among the lines listed
/// so far and those the last had left, then at the rest of the text.
#[test]
fn typing_narrows_a_list_under_way() {
    let text = long();
    let n = text.lines().count();
    let mut a = app(40, 6, &text, options());
    press(&mut a, "& a");
    a.extend_filter();
    a.extend_filter();
    assert!(a.listing());
    // Among the lines of three steps, more than a step looks at.
    press(&mut a, "b");
    assert!(a.listing());
    press(&mut a, "c");
    assert!(a.listing());
    a.settle();
    assert_eq!(listed(&a), (1..n).step_by(3).collect::<Vec<_>>());
    let last = a.views.shown.buf().len() - 1;
    let shown: String = a.views.shown.buf().line(last).text.iter().collect();
    let li = *listed(&a).last().unwrap();
    assert_eq!(shown, text.lines().nth(li).unwrap());
    // A query that does not narrow the last starts over.
    press(&mut a, "Backspace Backspace");
    a.settle();
    let want: Vec<usize> = (0..n).filter(|i| i % 3 != 2).collect();
    assert_eq!(listed(&a), want);
}

/// The first line listed after the key's step has the pointer, on its
/// match, as one listed with the key has.
#[test]
fn line_listed_late_has_the_pointer() {
    let text = format!("{}the needle\n", long());
    let mut a = app(40, 6, &text, options());
    press(&mut a, "& n e e d");
    assert!(a.listing());
    assert_eq!(listed(&a), []);
    a.settle();
    assert_eq!(listed(&a), [text.lines().count() - 1]);
    assert_eq!(a.views.shown.cursor(), Pos { line: 0, col: 4 });
}

/// After Enter the rest of the text is listed between keys, and a key
/// in the list waits for it: it finds every line, as a copy of them all
/// and a search do.
#[test]
fn enter_lists_the_rest() {
    let text = long();
    let n = text.lines().count();
    let mut a = app(40, 6, &text, options());
    press(&mut a, "& z Enter G");
    assert!(a.listing());
    assert_eq!(a.views.shown.cursor().line, 0, "G waits");
    a.settle();
    let all = (2..n).step_by(3).collect::<Vec<_>>();
    assert_eq!(listed(&a), all);
    assert!(a.views.shown.buf().finished().is_some());
    assert_eq!(a.views.shown.cursor().line, all.len() - 1);
}

/// Out of the prompt, lines the text gains are listed as they come, and
/// a list that follows its end keeps the cursor on the last: only at
/// the prompt has a first line the pointer.
#[test]
fn list_follows_its_late_lines() {
    let (mut a, mut ix) = reading(40, 6, options());
    feed(&mut a, &mut ix, "skip\n");
    press(&mut a, "& n e e d Enter F");
    feed(&mut a, &mut ix, &format!("{}need a\nneed b\n", long()));
    a.settle();
    assert_eq!(listed(&a).len(), 2);
    assert_eq!(a.views.shown.cursor().line, 1);
}

/// The pointer moved in a list still being made goes where it does in
/// the list whole: the list is made as far as it goes first.
#[test]
fn pointer_moves_into_lines_not_yet_listed() {
    let text = format!("{}{}", long(), "need\n".repeat(30));
    let n = text.lines().count();
    for key in ["Ctrl+n", "PgDn"] {
        let lines = [false, true].map(|whole| {
            let mut a = app(40, 6, &text, options());
            press(&mut a, "& n e e d");
            assert_eq!(listed(&a), [], "{key}");
            if whole {
                a.settle();
            }
            press(&mut a, key);
            let line = a.views.shown.cursor().line;
            // To that line in the text.
            press(&mut a, "Enter Enter");
            assert_eq!(a.views.shown.cursor().line, n - 30 + line, "{key}");
            line
        });
        assert!(lines[0] > 0, "{key}");
        assert_eq!(lines[0], lines[1], "{key}");
    }
}
