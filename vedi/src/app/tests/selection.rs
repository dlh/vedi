use super::*;

/// A `reverse` selection is drawn alone, whatever the text's color:
/// reversed run by run, colored text would read as stripes. Another
/// selection with no background is laid over the text.
#[test]
fn selection_without_a_background() {
    // red, default, reverse-video and a control char, all selected.
    let mut a = app(20, 5, "\x1b[31mr\x1b[md\x1b[7mv\x1b[m\r", options());
    assert_eq!(style(&a, 0, 0).fg, Color::Palette(1), "unselected");
    press(&mut a, "Ctrl+a");
    for (x, name) in ["red", "default", "reverse", "^", "M"]
        .into_iter()
        .enumerate()
    {
        assert_eq!(style(&a, x, 0), SELECTION, "selected {name}");
    }
    a.run_command("color selection underline");
    a.draw();
    let under = Style::default().with(Attrs::UNDERLINE);
    for (x, name, want) in [
        (0, "red", under.fg(Color::Palette(1))),
        (1, "default", under),
        (2, "reverse", under.reverse()),
        (3, "^", under.reverse()),
    ] {
        assert_eq!(style(&a, x, 0), want, "underlined {name}");
    }
}

/// A selection with a background keeps the text's foreground and
/// attributes over it. Text that is reversed or has a background, a
/// control's included, or is too close to the selection's to read,
/// takes the selection's style alone, as all text does under a
/// selection with a foreground.
#[test]
fn selection_keeps_the_text_colors() {
    let text = "\x1b[1;31mr\x1b[md\x1b[7mv\x1b[m\x1b[30;42mb\x1b[m\
                \x1b[38;2;70;70;70mf\x1b[38;2;200;200;200mc\x1b[m\
                \x1b[44mg\x1b[34mh\x1b[m\r";
    let mut opts = options();
    opts.settings.truecolor = false;
    let mut a = app(20, 5, text, opts);
    a.run_command("color selection on 238");
    press(&mut a, "Ctrl+a");
    let sel = Style::default().bg(Color::Palette(238));
    for (x, name, want) in [
        (0, "bold red", sel.fg(Color::Palette(1)).bold()),
        (1, "default", sel),
        (2, "reverse", sel),
        (3, "black on green", sel),
        (4, "faint", sel),
        (5, "clear", sel.fg(Color::Rgb(200, 200, 200))),
        (6, "a background alone", sel),
        (7, "blue on blue", sel),
        (8, "^", sel),
        (9, "M", sel),
    ] {
        assert_eq!(style(&a, x, 0), want, "selected {name}");
    }
    a.run_command("color selection white on 238");
    a.draw();
    let sel = sel.fg(Color::Palette(7));
    assert_eq!(style(&a, 0, 0), sel.bold(), "its own foreground");
    assert_eq!(style(&a, 4, 0), sel);
}

/// One of the palette's first 16 is measured against the selection's
/// background once the terminal has said what it is.
#[test]
fn selection_measures_the_terminal_palette() {
    let text = "\x1b[90mgrey\x1b[m";
    let mut opts = options();
    opts.settings.truecolor = false;
    let mut a = app(20, 5, text, opts);
    a.run_command("color selection on 238");
    press(&mut a, "Ctrl+a");
    let sel = Style::default().bg(Color::Palette(238));
    assert_eq!(style(&a, 0, 0), sel.fg(Color::Palette(8)), "unknown");

    let mut opts = options();
    opts.settings.truecolor = false;
    opts.settings.palette[8] = Some([70, 70, 70]);
    let mut a = app(20, 5, text, opts);
    a.run_command("color selection on 238");
    press(&mut a, "Ctrl+a");
    assert_eq!(style(&a, 0, 0), sel, "too close");
}

/// In 24-bit color, text hard to read on the selection's background is
/// lightened until it reads, its hue kept; text that reads is as it was.
#[test]
fn selection_lifts_faint_text() {
    let mut opts = options();
    opts.settings.truecolor = true;
    let text = "\x1b[38;2;90;60;60mf\x1b[38;2;200;200;200mc\x1b[31mr\
                \x1b[38;5;238mg\x1b[38;5;250mh\x1b[m";
    let mut a = app(20, 5, text, opts);
    a.run_command("color selection on #404040");
    press(&mut a, "Ctrl+a");
    let bg = Color::Rgb(64, 64, 64);
    let got = style(&a, 0, 0);
    let Color::Rgb(r, g, b) = got.fg else {
        panic!("{got:?}")
    };
    assert!(r > g && g == b && g > 60, "lighter, still red: {got:?}");
    assert_eq!(got.bg, bg);
    let sel = Style::default().bg(bg);
    assert_eq!(style(&a, 1, 0), sel.fg(Color::Rgb(200, 200, 200)), "clear");
    assert_eq!(style(&a, 2, 0), sel.fg(Color::Palette(1)), "unknown");
    let grey = style(&a, 3, 0);
    assert!(
        matches!(grey.fg, Color::Rgb(r, g, b) if r == g && g == b && r > 68),
        "a 256-color grey, lighter: {grey:?}"
    );
    assert_eq!(style(&a, 4, 0), sel.fg(Color::Palette(250)), "clear");
}

/// Text in a theme's own selection color reads when selected.
#[test]
fn themes_show_text_in_the_selection_color() {
    let mut colored = 0;
    for name in THEMES {
        let Some(theme) = builtin::theme(name) else {
            continue;
        };
        let bg = theme[Element::Selection].bg;
        let Color::Rgb(r, g, b) = bg else { continue };
        colored += 1;
        let mut opts = options();
        opts.settings.truecolor = true;
        opts.settings.theme = theme;
        let mut a = app(20, 5, &format!("\x1b[38;2;{r};{g};{b}mx"), opts);
        press(&mut a, "Ctrl+a");
        let st = style(&a, 0, 0);
        assert_eq!(st.bg, bg, "{name}");
        let c = st.fg.contrast(bg, &[None; 16]);
        assert!(c >= Some(2.5), "{name}: {c:?}");
    }
    assert_eq!(colored, 7);
}

/// Text in the selection's own palette color, or on a background close
/// to a selection's foreground, takes the selection's style alone.
#[test]
fn selection_never_matches_the_text() {
    let mut a = app(20, 5, "\x1b[31mr\x1b[37;48;2;250;0;0mw\x1b[m", options());
    a.run_command("color selection on red");
    press(&mut a, "Ctrl+a");
    let red = Color::Palette(1);
    assert_eq!(style(&a, 0, 0), Style::default().bg(red), "red on red");
    a.run_command("color selection #ff0000");
    a.draw();
    let sel = Style::default().fg(Color::Rgb(255, 0, 0));
    assert_eq!(style(&a, 0, 0), sel, "its foreground");
    assert_eq!(style(&a, 1, 0), sel, "on a red background");
}

#[test]
fn highlight_keeps_link() {
    let mut a = app(
        20,
        5,
        "\x1b]8;id=k;http://x\x1b\\a\x1b]8;;\x1b\\a",
        options(),
    );
    press(&mut a, "/ a Enter");
    let link = |a: &App<TestTerminal>, x| {
        a.terminal()
            .cell(x, 0)
            .link
            .clone()
            .map(|l| (l.url.to_string(), l.id.to_string()))
    };
    let linked = Some(("http://x".to_string(), "k".to_string()));
    assert_eq!((style(&a, 0, 0), link(&a, 0)), (CUR_MATCH, linked.clone()));
    assert_eq!((style(&a, 1, 0), link(&a, 1)), (MATCH, None));
    press(&mut a, "Ctrl+a");
    // Each a selected match, underlined.
    let sel = MATCH.with(Attrs::UNDERLINE);
    assert_eq!((style(&a, 0, 0), link(&a, 0)), (sel, linked));
    assert_eq!((style(&a, 1, 0), link(&a, 1)), (sel, None));
}

#[test]
fn match_style_is_constant() {
    // red, default and reverse-video text, all matched.
    let mut a = app(20, 5, "\x1b[31mo\x1b[mo\x1b[7mo\x1b[m", options());
    press(&mut a, "/ o Enter");
    for (x, name) in ["red", "default", "reverse"].into_iter().enumerate() {
        // Each o is a match, and the cursor's is drawn apart.
        for cx in 0..3 {
            let want = if x == cx { CUR_MATCH } else { MATCH };
            assert_eq!(style(&a, x, 0), want, "cursor on {cx}: matched {name}");
            press(&mut a, "n");
        }
    }
}

/// A selected match keeps its style, underlined. In 24-bit color its
/// background is mixed two parts to one of the selection's instead,
/// where both are known.
#[test]
fn selected_match_shows() {
    let mut opts = options();
    opts.settings.truecolor = true;
    let mut a = app(20, 5, "\x1b[31mo\x1b[mo x", opts);
    press(&mut a, "/ o Enter g Shift+Right Shift+Right");
    let under = Attrs::UNDERLINE;
    for x in 0..2 {
        assert_eq!(style(&a, x, 0), MATCH.with(under), "o {x}");
    }
    // Back from the second o over the first, the cursor on it.
    press(&mut a, "Esc Left Shift+Left");
    assert_eq!(style(&a, 0, 0), CUR_MATCH.with(under));
    assert_eq!(style(&a, 1, 0), MATCH, "not selected");

    a.run_command("color selection on #404040");
    a.run_command("color match black on #e0c000");
    a.run_command("color current_match white on #c040c0 bold");
    a.draw();
    let cur = Style::default().fg(Color::Palette(7)).bold();
    assert_eq!(style(&a, 0, 0), cur.bg(Color::Rgb(149, 64, 149)));
    // The second o alone, the cursor past it.
    press(&mut a, "Shift+Right Shift+Right");
    let m = Style::default().fg(Color::Palette(0));
    assert_eq!(style(&a, 1, 0), m.bg(Color::Rgb(170, 149, 21)));

    a.run_command("color selection on blue");
    a.draw();
    let m = m.bg(Color::Rgb(224, 192, 0));
    assert_eq!(style(&a, 1, 0), m.with(under), "a palette blue, unknown");

    // A mix that would hide the match's text, or change nothing.
    a.run_command("color selection on #ffffff");
    a.run_command("color match #555555 on #000000");
    a.draw();
    let m: Style = "#555555 on #000000".parse().unwrap();
    assert_eq!(style(&a, 1, 0), m.with(under), "its text hidden");
    a.run_command("color selection on #000000");
    a.draw();
    assert_eq!(style(&a, 1, 0), m.with(under), "the same background");
    // A match already underlined is reversed.
    a.run_command("color selection reverse");
    a.run_command("color match underline");
    a.draw();
    let m = Style::default().with(under);
    assert_eq!(style(&a, 1, 0), m.reverse(), "underlined already");
    a.run_command("color match reverse underline bold");
    a.draw();
    let m = Style::default().reverse().bold();
    assert_eq!(style(&a, 1, 0), m, "each attribute already");
    // One color under two names.
    a.run_command("color selection on 196");
    a.run_command("color match black on 196");
    a.draw();
    let m: Style = "black on 196".parse().unwrap();
    assert_eq!(style(&a, 1, 0), m.with(under), "the same background");
}
