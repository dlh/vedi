//! Parsing, indexing, decoding and searching a large colored input.

use std::fs::File;
use std::hint::black_box;
use std::io::Write;
use std::os::fd::OwnedFd;
use std::sync::{Arc, mpsc};

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use vedi::text::ansi::{self, Parser};
use vedi::text::buffer::{Buffer, Pos, Progress, Storage};
use vedi::text::index::{BLOCK_LINES, Indexer};
use vedi::text::jobs::{Pool, Slot, Step};
use vedi::text::reader::{self, Keep, SPILL_AFTER};
use vedi::text::search::{self, Case, Matcher, Mode};
use vedi::text::source::Concat;

const LINES: usize = 100_000;
/// The reader's buffer, so the indexer sees chunks as it does live.
const CHUNK: usize = 64 << 10;

/// A line number, then colored filler, 54 columns.
fn input(n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for i in 1..=n {
        out.extend_from_slice(
            format!(
                "{i:08}:\x1b[32msome plain text about\x1b[0m sixty \x1b[1mbold\x1b[0m columns wide\n"
            )
            .as_bytes(),
        );
    }
    out
}

/// `input`'s lines without their colors.
fn uncolored(n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for i in 1..=n {
        out.extend_from_slice(
            format!("{i:08}:some plain text about sixty bold columns wide\n").as_bytes(),
        );
    }
    out
}

/// `input`'s lines as a terminal capture writes them: blank cells as
/// cursor forwards, ESC [ n C, and a rule as one char and a repeat,
/// ESC [ n b.
fn captured(n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for i in 1..=n {
        out.extend_from_slice(
            format!(
                "{i:08}:\x1b[2C\x1b[32msome\x1b[1Cplain\x1b[1Ctext\x1b[1Cabout\x1b[0m\x1b[1Csixty\x1b[1C\x1b[1mbold\x1b[0m\x1b[1Ccolumns\x1b[1Cwide\x1b[1C─\x1b[9b\n"
            )
            .as_bytes(),
        );
    }
    out
}

/// `input`'s lines as a highlighter colors them: each word in a
/// 24-bit color of its own.
fn truecolor(n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for i in 1..=n {
        out.extend_from_slice(format!("{i:08}:").as_bytes());
        for (j, word) in "some plain text about sixty bold columns wide"
            .split(' ')
            .enumerate()
        {
            let (r, g) = (i % 256, 37 * j % 256);
            let space = if j == 0 { "" } else { " " };
            out.extend_from_slice(format!("{space}\x1b[38;2;{r};{g};204m{word}\x1b[0m").as_bytes());
        }
        out.push(b'\n');
    }
    out
}

fn buffer(input: &[u8]) -> Buffer {
    let mut ix = Indexer::new();
    let mut b = Buffer::new(Storage::Pieces(Vec::new()), false);
    let indexed = ix.feed(input);
    b.apply(Progress::Data {
        chunk: Some(Arc::from(input)),
        indexed,
    });
    b.apply(Progress::Done {
        err: None,
        trailing_newline: true,
    });
    b
}

fn parse(c: &mut Criterion) {
    let line = &input(1)[..];
    let line = &line[..line.len() - 1];
    let (mut text, mut runs) = (Vec::new(), Vec::new());
    // A fresh parser each time, so every iteration parses from the same
    // state.
    c.bench_function("ansi/parse", |b| {
        b.iter(|| Parser::default().parse(black_box(line), &mut text, &mut runs))
    });
    let line = &captured(1)[..];
    let line = &line[..line.len() - 1];
    Parser::default().parse(line, &mut text, &mut runs);
    assert_eq!(
        text.iter().collect::<String>(),
        "00000001:  some plain text about sixty bold columns wide ──────────"
    );
    c.bench_function("ansi/parse_captured", |b| {
        b.iter(|| Parser::default().parse(black_box(line), &mut text, &mut runs))
    });
}

/// The text of each block of 64 lines, as a search of it takes first.
fn strip(c: &mut Criterion) {
    let mut g = c.benchmark_group("ansi");
    for (name, input) in [
        ("strip_block", input(LINES)),
        ("strip_block_truecolor", truecolor(LINES)),
    ] {
        let lines: Vec<&[u8]> = input.split_inclusive(|&c| c == b'\n').collect();
        let blocks: Vec<Vec<u8>> = lines.chunks(BLOCK_LINES).map(|b| b.concat()).collect();
        let mut dst = Vec::new();
        // Each input strips to the same text, so the two compare.
        assert!(ansi::strip_block(&blocks[0], &mut dst));
        assert!(uncolored(LINES).starts_with(&dst));
        g.bench_function(name, |b| {
            b.iter(|| {
                for block in &blocks {
                    assert!(ansi::strip_block(black_box(block), &mut dst));
                }
            })
        });
    }
    g.finish();
}

/// Indexing text as it is read: a few colors a line, none, and a
/// highlighter's.
fn index(c: &mut Criterion) {
    let mut g = c.benchmark_group("index");
    for (name, input) in [
        ("feed", input(LINES)),
        ("feed_uncolored", uncolored(LINES)),
        ("feed_truecolor", truecolor(LINES)),
    ] {
        g.throughput(Throughput::Bytes(input.len() as u64));
        g.bench_function(name, |b| {
            b.iter(|| {
                let mut ix = Indexer::new();
                for chunk in input.chunks(CHUNK) {
                    black_box(ix.feed(chunk));
                }
                ix.finish()
            })
        });
    }
    g.finish();
}

fn decode(c: &mut Criterion) {
    let buf = buffer(&input(LINES));
    let blocks = buf.blocks();
    let mut k = 0;
    // The cache holds one block, so each line from the next block
    // decodes it whole.
    c.bench_function("buffer/decode_block", |b| {
        b.iter(|| {
            k = (k + 1) % blocks;
            buf.line(k * BLOCK_LINES)
        })
    });
}

/// A decoded line asked for again, as a draw asks for each row it
/// shows, where each of a thousand inputs has colors of its own.
fn colored(c: &mut Criterion) {
    let data = |ix: &mut Indexer, chunk: &[u8]| Progress::Data {
        chunk: Some(Arc::from(chunk)),
        indexed: ix.feed(chunk),
    };
    let done = || Progress::Done {
        err: None,
        trailing_newline: true,
    };
    let mut ix = Indexer::new();
    let mut buf = Buffer::new(Storage::Pieces(Vec::new()), false);
    for part in 0..1000 {
        let offset = ix.offset();
        buf.apply(Progress::Part { offset });
        buf.apply(data(&mut ix, b"some plain text\n"));
        buf.take_colors(part);
        buf.apply_colors(part, Progress::Part { offset: 0 });
        let theirs = data(&mut Indexer::new(), b"\x1b[32msome\x1b[0m plain text\n");
        buf.apply_colors(part, theirs);
        buf.apply_colors(part, done());
    }
    buf.apply(done());
    assert!(!buf.line(0).runs.is_empty());
    c.bench_function("buffer/line_colored_inputs", |b| {
        b.iter(|| buf.line(black_box(0)).runs.len())
    });
}

fn search(c: &mut Criterion) {
    let buf = buffer(&input(LINES));
    let mut g = c.benchmark_group("search");
    // "zzz" rules every block out by its bytes; the x of "some texts" is
    // on every line, so each line is checked.
    for (name, pat) in [("miss", "zzz"), ("miss_every_line", "some texts")] {
        let m = Matcher::new(&pat.into(), Mode::default());
        g.bench_function(name, |b| {
            b.iter(|| assert!(search::next(&buf, &m, Pos::default(), false).is_none()))
        });
    }
    // Every line holds one match to count.
    let m = Matcher::new(&"sixty".into(), Mode::default());
    g.bench_function("count_every_line", |b| {
        b.iter(|| {
            let (out, here) = (&mut Vec::new(), Step::default());
            let n = search::count(&buf, &m, 0..LINES, out, &here, &mut Slot::default()).0;
            assert_eq!(n, LINES)
        })
    });
    // As miss_every_line, in text with no escapes.
    let buf = buffer(&uncolored(LINES));
    let m = Matcher::new(&"some texts".into(), Mode::default());
    g.bench_function("miss_every_line_uncolored", |b| {
        b.iter(|| assert!(search::next(&buf, &m, Pos::default(), false).is_none()))
    });
    // As miss_every_line, with each space a cursor forward, which every
    // line's strip turns back into one.
    let buf = buffer(&captured(LINES));
    let m = Matcher::new(&"some texts".into(), Mode::default());
    g.bench_function("miss_every_line_captured", |b| {
        b.iter(|| assert!(search::next(&buf, &m, Pos::default(), false).is_none()))
    });
    // Regexes: "zz" rules every block out by its bytes; "plain text" is
    // on every line, so each is decoded; \d{9} has no literal to check.
    // Each runs on workers, as in the pager.
    let workers = Step::new(Pool::new(std::sync::Arc::new(|| {})));
    let buf = buffer(&input(LINES));
    let regex = Mode {
        case: Case::Smart,
        regex: true,
    };
    for (name, pat) in [
        ("regex_miss", "zz+z"),
        ("regex_miss_every_line", "plain text.*zz"),
        ("regex_unchecked", "\\d{9}"),
    ] {
        let m = Matcher::new(&pat.into(), regex);
        g.bench_function(name, |b| {
            b.iter(|| {
                let (seek, job) = (&mut search::Seek::default(), &mut Slot::default());
                let at = Pos::default();
                let found = search::seek_next(&buf, &m, at, false, seek, &workers, job);
                assert_eq!(found, Ok(None))
            })
        });
    }
    // A line of one byte and a pattern of a thousand: each place it
    // starts overlaps the last, which a naive search reads again.
    let mut line = vec![b'a'; 1 << 20];
    line.push(b'\n');
    let buf = buffer(&line);
    let m = Matcher::new(&"a".repeat(1000).as_str().into(), Mode::default());
    g.bench_function("count_overlapping", |b| {
        b.iter(|| {
            assert_eq!(
                search::count(
                    &buf,
                    &m,
                    0..1,
                    &mut Vec::new(),
                    &Step::default(),
                    &mut Slot::default()
                )
                .0,
                (1 << 20) - 999
            )
        })
    });
    g.finish();
}

/// Reads `file` to its end on the reader's threads, and returns the
/// lines it indexed.
fn read(file: File, keep: Keep) -> usize {
    let (tx, rx) = mpsc::channel();
    let src = Concat::new(vec![Box::new(file)]);
    reader::spawn(src, keep, 0, move |_, p| tx.send(p).is_ok())
        .join()
        .unwrap();
    rx.into_iter()
        .map(|p| match p {
            Progress::Data { indexed, .. } | Progress::Pieces { indexed, .. } => indexed.lines,
            _ => 0,
        })
        .sum()
}

/// `input`'s lines after one that leaves bold on, their own color
/// ended without a reset: no line starts in no style.
fn left_on(n: usize) -> Vec<u8> {
    let mut out = b"\x1b[1mbold from here\n".to_vec();
    for i in 1..n {
        out.extend_from_slice(
            format!("{i:08}:\x1b[32msome plain text about\x1b[39m sixty bold columns wide\n")
                .as_bytes(),
        );
    }
    out
}

/// `input`'s bytes in lines of 500 of its own each: few lines to a
/// read.
fn long_lines(n: usize) -> Vec<u8> {
    let mut out = input(n);
    let mut seen = 0;
    for b in &mut out {
        if *b == b'\n' {
            seen += 1;
            if seen % 500 != 0 {
                *b = b' ';
            }
        }
    }
    out
}

/// A million lines read to the end: as files of several kinds, and as
/// a pipe a command fills.
fn reader(c: &mut Criterion) {
    let lines = 10 * LINES;
    let path = std::env::temp_dir().join(format!("vedi-bench-{}", std::process::id()));
    let mut g = c.benchmark_group("reader");
    type Text = fn(usize) -> Vec<u8>;
    let files: [(&str, Text, usize); 4] = [
        ("file/colored", input, lines),
        ("file/plain", uncolored, lines),
        ("file/left-on", left_on, lines),
        ("file/long-lines", long_lines, lines / 500),
    ];
    for (name, text, want) in files {
        let text = text(lines);
        std::fs::write(&path, &text).unwrap();
        g.throughput(Throughput::Bytes(text.len() as u64));
        g.bench_function(name, |b| {
            b.iter(|| assert_eq!(read(File::open(&path).unwrap(), Keep::InPlace), want))
        });
    }
    std::fs::remove_file(&path).unwrap();
    let input = Arc::<[u8]>::from(input(lines));
    g.throughput(Throughput::Bytes(input.len() as u64));
    g.bench_function("pipe/colored", |b| {
        b.iter(|| {
            let (r, mut w) = std::io::pipe().unwrap();
            let input = Arc::clone(&input);
            let writer = std::thread::spawn(move || w.write_all(&input).unwrap());
            let keep = Keep::Pieces { spill: SPILL_AFTER };
            assert_eq!(read(File::from(OwnedFd::from(r)), keep), lines);
            writer.join().unwrap();
        })
    });
    g.finish();
}

criterion_group!(
    benches, parse, strip, index, decode, colored, search, reader
);
criterion_main!(benches);
