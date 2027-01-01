use super::*;

// -F prints the file's text with the colors a --highlight command gave the
// lines it printed alike; the command reads the file on stdin.
#[test]
fn highlight_colors_print() {
    let d = TempDir::new();
    let cmd = script(
        &d,
        "hl",
        "e=$(printf '\\033')\nsed -e 's/two/TWO/' -e \"s/.*/$e[31m&$e[m/\"\n",
    );
    let conf = d.file("vedi.conf", &format!("open_cmd --highlight {cmd} %s\n"));
    let f = d.file("f", "one\ntwo\n");
    let out = run(vedi(&d.0, &["--config", &conf, "-F", &f]), None);
    assert_eq!(printed(&out), "\x1b[0;31mone\x1b[0m\ntwo\n");
}

// -F says which command printed other text than the file's, and prints
// the file as it is.
#[test]
fn highlight_says_most_lines_differ() {
    let d = TempDir::new();
    let conf = d.file("vedi.conf", "open_cmd --highlight tr a-z A-Z\n");
    let f = d.file("f", "one\ntwo\n");
    let out = run(vedi(&d.0, &["--config", &conf, "-F", &f]), None);
    assert_eq!((out.code, out.stdout.as_str()), (0, "one\ntwo\n"));
    let said = "most lines from tr differ from the file; try without --highlight";
    assert_eq!(out.stderr, format!("vedi: open_cmd: {f}: {said}\n"));
}

// Paged, the colors come to the text on screen.
#[test]
fn highlight_colors_pager() {
    let d = TempDir::new();
    let cmd = script(&d, "hl", "e=$(printf '\\033')\nsed \"s/.*/$e[31m&$e[m/\"\n");
    let conf = d.file("vedi.conf", &format!("open_cmd --highlight {cmd}\n"));
    let f = d.file("f", "abc\n");
    let out = on_pty(vedi(&d.0, &["--config", &conf, &f]), &[(b"31mabc", b"q")]);
    assert_eq!(out.code, 0, "{}", out.stderr);
}

// O reads a colored file as it is, and again with its colors.
#[test]
fn highlight_key_toggles() {
    let d = TempDir::new();
    let cmd = script(&d, "hl", "e=$(printf '\\033')\nsed \"s/.*/$e[31m&$e[m/\"\n");
    let conf = d.file("vedi.conf", &format!("open_cmd --highlight {cmd}\n"));
    let f = d.file("f", "abc\n");
    let c = vedi(&d.0, &["--config", &conf, &f]);
    let steps: &[(&[u8], &[u8])] = &[
        (b"31mabc", b"O"),
        (b"open_cmd ''", b"O"),
        (b"open_cmd --highlight", b"q"),
    ];
    let out = on_pty(c, steps);
    assert_eq!(out.code, 0, "{}", out.stderr);
}

/// A script that reddens what it reads.
fn red(d: &TempDir) -> String {
    script(d, "red", "printf '\\033[31m'\ncat\n")
}

// A command that fails, or leaves a color on, costs the next file
// nothing.
#[test]
fn highlight_by_file() {
    let d = TempDir::new();
    let red = red(&d);
    let a = d.file("a.txt", "aa\n");
    let b = d.file("b.rs", "bb\n");
    for (first, want) in [
        ("false".to_string(), "aa\n\x1b[0;31mbb\x1b[0m\n"),
        (red.clone(), "\x1b[0;31maa\x1b[0m\nbb\n"),
    ] {
        let second = if first == red { "cat" } else { &red };
        let conf =
            format!("open_cmd --highlight *.txt {first}\nopen_cmd --highlight *.rs {second}\n");
        let conf = d.file("vedi.conf", &conf);
        let out = run(vedi(&d.0, &["--config", &conf, "-F", &a, &b]), None);
        assert_eq!((out.code, out.stdout.as_str()), (0, want), "{first}");
    }
}

// -F prints the file's own line endings, and controls as without
// colors, in a colored file and in one with no command.
#[test]
fn highlight_keeps_line_endings() {
    let d = TempDir::new();
    let conf = format!("open_cmd --highlight *.rs {}\n", red(&d));
    let conf = d.file("vedi.conf", &conf);
    let a = d.file("a.txt", "one\r\ntwo\r\r\n");
    let b = d.file("b.rs", "three\r\nfour\r\r\n");
    let out = run(vedi(&d.0, &["--config", &conf, "-F", &a, &b]), None);
    let want = "one\r\ntwo^M\r\n\x1b[0;31mthree\x1b[0m\r\n\x1b[0;31mfour^M\x1b[0m\r\n";
    assert_eq!(printed(&out), want);
}

// -F printing no colors does not wait for them.
#[test]
fn highlight_not_waited_for_uncolored() {
    let d = TempDir::new();
    let slow = script(&d, "slow", "sleep 30\n");
    let conf = d.file("vedi.conf", &format!("open_cmd --highlight {slow}\n"));
    let f = d.file("f", "abc\n");
    for style in ["plain", "raw"] {
        let start = std::time::Instant::now();
        let args = ["--config", &conf, "-F", "--view-style", style, &f];
        let out = run(vedi(&d.0, &args), None);
        assert_eq!(printed(&out), "abc\n", "{style}");
        assert!(start.elapsed().as_secs() < 10, "{style}");
    }
}

// Past what the command has printed of a large file, the lines on
// screen are colored from an excerpt of it.
#[test]
fn highlight_colors_an_excerpt_first() {
    let d = TempDir::new();
    // The whole file takes it too long to see; an excerpt is colored.
    let slow = "f=$(mktemp)\ncat >\"$f\"\n[ $(wc -l <\"$f\") -gt 4000 ] && sleep 30\n\
                e=$(printf '\\033')\nsed \"s/.*/$e[31m&$e[m/\" \"$f\"\nrm \"$f\"\n";
    let cmd = script(&d, "hl", slow);
    let conf = d.file("vedi.conf", &format!("open_cmd --highlight {cmd}\n"));
    let text: String = (0..20_000).map(|i| format!("l{i}\n")).collect();
    let f = d.file("f", &text);
    let c = vedi(&d.0, &["--config", &conf, "+10000", &f]);
    let out = on_pty(c, &[(b"31ml9999", b"q")]);
    assert_eq!(out.code, 0, "{}", out.stderr);
}
