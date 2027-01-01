use super::*;

/// Without 24-bit color, a theme's 24-bit colors are drawn in the
/// nearest of the palette's; the text's own are sent as they came.
#[test]
fn theme_in_the_palette_without_24_bit_color() {
    let mut opts = options();
    opts.settings.truecolor = false;
    let mut a = app(20, 5, "\x1b[38;2;1;2;3mab", opts);
    a.run_command("color selection on #a7cbdc");
    press(&mut a, "Shift+Right");
    let text = Style::default().fg(Color::Rgb(1, 2, 3));
    assert_eq!(style(&a, 0, 0), text.bg(Color::Palette(152)));
    assert_eq!(style(&a, 1, 0), text);
}

/// A theme with element `i` of `Element::ALL` in palette color 100 + i.
fn numbered_theme() -> Theme {
    let mut t = Theme::default();
    for (i, e) in Element::ALL.into_iter().enumerate() {
        t[e] = Style::default().fg(Color::Palette(100 + i as u8));
    }
    t
}

fn themed() -> Options {
    let mut opts = options();
    opts.settings.theme = numbered_theme();
    opts
}

/// Each element is drawn in the theme's style for it.
#[test]
fn theme_styles_each_element() {
    let t = numbered_theme();
    let mut a = app(20, 5, "ab\rc\nab", themed());
    assert_eq!(style(&a, 2, 0), t[Element::Control]);
    assert_eq!(style(&a, 0, 2), t[Element::Guide], "~");
    assert_eq!(style(&a, 0, 4), t[Element::Status]);
    press(&mut a, "/ a Enter");
    assert_eq!(style(&a, 0, 0), t[Element::CurrentMatch]);
    assert_eq!(style(&a, 0, 1), t[Element::Match]);
    press(&mut a, "n n");
    assert_eq!(style(&a, 0, 4), t[Element::Note], "search wrapped");
    press(&mut a, "x");
    assert_eq!(style(&a, 0, 4), t[Element::Error], "not bound");
    press(&mut a, "Shift+Right");
    let selected_match = t[Element::Match].with(Attrs::UNDERLINE);
    assert_eq!(style(&a, 0, 0), selected_match);
    press(&mut a, "Esc s");
    let hint = (0..20).any(|x| (0..2).any(|y| style(&a, x, y) == t[Element::Hint]));
    assert!(hint, "a hint label");
    press(&mut a, "Esc");
    // The prompt row is plain; the value Tab fills in is in the status
    // style.
    press(&mut a, ": w r a p Space Tab");
    assert_eq!(row(&a, 4), ":wrap no   no  yes✕");
    assert_eq!(style(&a, 0, 4), Style::default(), "the prompt row");
    assert_eq!(style(&a, 11, 4), t[Element::Status], "the filled value");
    assert_eq!(style(&a, 15, 4), Style::default(), "the others");

    let mut opts = themed();
    opts.settings.mode = crate::view::layout::Mode::NoWrap;
    opts.settings.edge_markers = true;
    let a = app(4, 3, "abcdef", opts);
    assert_eq!(style(&a, 3, 0), t[Element::EdgeMarker]);

    let mut opts = themed();
    opts.settings.line_numbers = true;
    let a = app(4, 3, "ab", opts);
    assert_eq!(style(&a, 0, 0), t[Element::LineNumber]);
    assert_eq!(style(&a, 2, 0), Style::default());
}

/// Help's keys are in the help_key style and its rules in the
/// separators', whatever the view style; the docs are plain.
#[test]
fn theme_styles_help_keys() {
    let t = numbered_theme();
    for view_style in [ViewStyle::Color, ViewStyle::Plain] {
        let mut opts = themed();
        opts.settings.view_style = view_style;
        let mut a = app(60, 21, "abc", opts);
        press(&mut a, "h");
        assert!(row(&a, 4).starts_with("  h "), "{:?}", row(&a, 4));
        assert_eq!(style(&a, 2, 4), t[Element::HelpKey], "{view_style:?}");
        assert_eq!(style(&a, 42, 4), Style::default(), "{view_style:?}");
        assert!(row(&a, 19).starts_with(" ━━"), "{:?}", row(&a, 19));
        assert_eq!(style(&a, 1, 19), t[Element::Separator], "{view_style:?}");
    }
}

#[test]
fn tutorial_link_labels() {
    let mut opts = options();
    opts.start = StartPage::Tutorial;
    let mut a = app(80, 12, "", opts);
    press(&mut a, "5");
    let underline = Style::default().with(Attrs::UNDERLINE);
    for y in 1..=4 {
        assert!(
            a.views
                .shown
                .buf()
                .line(y)
                .runs
                .iter()
                .all(|run| run.link.is_none())
        );
        assert_eq!(style(&a, 20, y), Style::default());
        for x in 21..24 {
            assert_eq!(style(&a, x, y), underline);
            assert!(a.terminal().cell(x, y).link.is_none());
        }
    }
    press(&mut a, "S");
    assert_eq!(style(&a, 21, 2), a.theme()[Element::Hint]);
    assert_eq!(style(&a, 22, 2), underline);
    press(&mut a, "2");
    assert_eq!(style(&a, 21, 2), underline);
}

/// A shine sweeps the about page's logo along its / diagonals, one a
/// frame, bold in the terminal's foreground in its middle and in the
/// logo's color either side; between sweeps the loop sleeps until the
/// next, and once the page is left, for good.
/// The project's page on the about page is underlined and opens.
#[test]
fn about_page_link() {
    let mut a = app(80, 15, "abc", options());
    a.run_command("about");
    a.draw();
    assert_eq!(row(&a, 10).trim(), "https://vedi.dlh.dev");
    let url = |x| {
        a.terminal()
            .cell(x, 10)
            .link
            .as_ref()
            .map(|l| l.url.to_string())
    };
    assert_eq!(url(26).as_deref(), Some("https://vedi.dlh.dev"));
    assert_eq!(url(45).as_deref(), Some("https://vedi.dlh.dev"));
    assert_eq!(url(25), None);
    assert_eq!(url(46), None);
    assert_eq!(style(&a, 26, 10), Style::default().with(Attrs::UNDERLINE));
    assert_eq!(style(&a, 25, 10), Style::default());
}

#[test]
fn about_logo_shines() {
    let (opts, now) = clocked();
    let t0 = now.get();
    let frame = Duration::from_millis(40);
    let logo = Theme::default()[Element::Separator];
    let mut a = app(80, 16, "abc", opts);
    a.run_command("about");
    a.draw();
    // The logo's top-left cell is on its first diagonal, which the
    // band's edge reaches first.
    assert_eq!(style(&a, 26, 1), logo.bold());
    assert_eq!(style(&a, 30, 1), logo);
    assert_eq!(a.deadline(), Some(t0 + frame));
    now.set(t0 + 2 * frame);
    a.handle(Event::Tick);
    a.draw();
    assert_eq!(style(&a, 26, 1), Style::default().bold());
    // 39 frames cross the logo's 33 diagonals with the band's 3 either
    // side; 40 more pause.
    now.set(t0 + 39 * frame);
    a.handle(Event::Tick);
    a.draw();
    assert_eq!(style(&a, 26, 1), logo);
    assert_eq!(style(&a, 53, 6), logo);
    assert_eq!(a.deadline(), Some(t0 + 79 * frame));
    press(&mut a, "q");
    assert_eq!(a.deadline(), None);
}

/// The shine keeps to the logo's place on the page: with the logo in
/// the text's style, the page and license lines keep theirs through a
/// sweep.
#[test]
fn about_shine_keeps_to_the_logo() {
    let (mut opts, now) = clocked();
    opts.settings.theme[Element::Separator] = Style::default();
    let t0 = now.get();
    let mut a = app(80, 16, "abc", opts);
    a.run_command("about");
    for f in 0..39 {
        now.set(t0 + f * Duration::from_millis(40));
        a.handle(Event::Tick);
        a.draw();
        for (y, x) in (10..15).flat_map(|y| (0..80).map(move |x| (y, x))) {
            let want = if y == 10 && (26..46).contains(&x) {
                Style::default().with(Attrs::UNDERLINE)
            } else {
                Style::default()
            };
            assert_eq!(style(&a, x, y), want, "frame {f}, ({x}, {y})");
        }
    }
    assert_eq!(style(&a, 26, 1), Style::default());
    now.set(t0 + 2 * Duration::from_millis(40));
    a.handle(Event::Tick);
    a.draw();
    assert_eq!(style(&a, 26, 1), Style::default().bold());
}

/// A built-in theme's color line draws its element in the style it
/// sets, and nothing else on the line.
#[test]
fn builtins_swatch() {
    let mut a = app(80, 24, "abc", options());
    a.run_command("configs dracula");
    a.draw();
    assert_eq!(row(&a, 6), "color selection       on #44475a");
    let selection: Style = "on #44475a".parse().unwrap();
    for x in 0..40 {
        let st = if (6..15).contains(&x) {
            selection
        } else {
            Style::default()
        };
        assert_eq!(style(&a, x, 6), st, "column {x}");
    }
}

/// `:configs theme default` shows the mixed colors, when known, above
/// the preset styles, and draws in the mixed ones, ignoring the theme
/// and color lines.
#[test]
fn builtins_default_theme_mixed() {
    let mut opts = options();
    let mut mixed = Theme::default();
    mixed[Element::Selection] = "#101010 on #e0e0e0".parse().unwrap();
    mixed[Element::Status] = "#202020 on #d0d0d0".parse().unwrap();
    opts.settings.set_mixed(Some(mixed));
    opts.settings.theme[Element::Status] = "red".parse().unwrap();
    let mut a = app(80, 40, "abc", opts);
    a.run_command("configs theme default");
    a.draw();
    assert_eq!(
        row(&a, 4),
        "# Alternatives: copy one block; with both, the last wins."
    );
    assert_eq!(row(&a, 6), "# default_colors mixed");
    assert_eq!(row(&a, 8), "# The default. From this terminal's colors.");
    assert_eq!(row(&a, 10), "color selection       #101010 on #e0e0e0");
    assert_eq!(row(&a, 33), "# default_colors palette");
    assert_eq!(row(&a, 35), "# Preset styles in the 16 ANSI colors.");
    assert_eq!(row(&a, 37), "color selection       reverse");
    assert_eq!(style(&a, 0, 39), mixed[Element::Status]);
    a.run_command("default_colors palette");
    press(&mut a, "[ ]");
    a.draw();
    assert_eq!(style(&a, 0, 39), Theme::default()[Element::Status]);
}

/// vedi draws in a theme while it is shown, and in the user's colors
/// once it closes. :theme sets one for the run; :theme default undoes
/// it.
#[test]
fn builtins_theme_is_drawn_in() {
    let mut a = app(80, 24, "abc", options());
    a.run_command("configs nord");
    a.draw();
    assert_eq!(row(&a, 0), "theme nord");
    let nord = |s: &str| -> Style { s.parse().unwrap() };
    assert_eq!(style(&a, 0, 2), nord("#81a1c1"));
    assert_eq!(style(&a, 0, 23), nord("#d8dee9 on #3b4252"));
    press(&mut a, "q");
    a.draw();
    assert_eq!(style(&a, 0, 23), Style::default().reverse());
    a.run_command("theme nord");
    a.draw();
    assert_eq!(style(&a, 0, 23), nord("#d8dee9 on #3b4252"));
    a.run_command("theme default");
    a.draw();
    assert_eq!(style(&a, 0, 23), Style::default().reverse());
}

/// A control character's style is drawn over the text's: its colors
/// where it sets them, and both attributes.
#[test]
fn control_style_over_the_text() {
    let mut a = app(20, 5, "\x1b[31;1m\rc", options());
    let red = Style::default().fg(Color::Palette(1)).bold();
    assert_eq!(style(&a, 0, 0), red.reverse());
    a.run_command("color control underline on blue");
    a.draw();
    let want = red.bg(Color::Palette(4)).with(Attrs::UNDERLINE);
    assert_eq!(style(&a, 0, 0), want);
}

#[test]
fn theme_styles_separators() {
    let t = numbered_theme();
    let mut f = Fill::memory(false);
    f.part();
    f.write(b"a\n");
    f.part();
    f.write(b"b\n");
    f.finish(None);
    let opts = Options {
        names: vec!["a.txt".into(), "b.txt".into()],
        stdin: vec![false, false],
        ..themed()
    };
    let mut a = App::new(TestTerminal::new(20, 4), f.buf, GEN, opts);
    a.settings.join_files = true;
    a.draw();
    assert_eq!(style(&a, 0, 0), t[Element::Separator]);
    assert_eq!(style(&a, 3, 0), t[Element::SeparatorName]);
}

/// The scrollbar's thumb and track take their own styles; the thumb
/// held takes its held style.
#[test]
fn theme_styles_scrollbar() {
    let t = numbered_theme();
    let mut opts = themed();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n", opts);
    press(&mut a, "PgDn");
    assert_eq!(row(&a, 0), format!("4{}▌", " ".repeat(18)));
    assert_eq!(style(&a, 19, 1), t[Element::ScrollbarThumb]);
    assert_eq!(style(&a, 19, 2), t[Element::ScrollbarTrack]);
    mouse(&mut a, MouseKind::Press, 19, 1);
    assert_eq!(style(&a, 19, 1), t[Element::ScrollbarThumbHeld]);
    mouse(&mut a, MouseKind::Release, 19, 1);
    assert_eq!(style(&a, 19, 1), t[Element::ScrollbarThumb]);
}

/// A search's dot on the scrollbar takes scrollbar_match's color: as
/// the glyph's, or as the cell's background on a thumb that reverses
/// the colors, where it would otherwise color the cell.
#[test]
fn theme_styles_scrollbar_match() {
    let text = "x\n2\n3\n4\nx\n6\n7\n8\nx\n10\n";
    let t = numbered_theme();
    let mut opts = themed();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "/ x Enter g");
    let m = t[Element::ScrollbarMatch];
    assert_eq!(style(&a, 19, 1), m, "thumb");
    assert_eq!(style(&a, 19, 2), m, "track");
    let mut opts = options();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "/ x Enter g");
    let yellow = Color::Palette(11);
    assert_eq!(style(&a, 19, 1), Style::default().bg(yellow).reverse());
    assert_eq!(
        style(&a, 19, 2),
        Style::default().fg(yellow).bg(Color::Palette(8))
    );
}

/// A mark's pointer on the scrollbar takes scrollbar_mark's color over
/// a search's dot on its row, as scrollbar_match's takes the thumb.
#[test]
fn theme_styles_scrollbar_mark() {
    let text = "x\n2\n3\n4\nx\n6\n7\n8\nx\n10\n";
    let t = numbered_theme();
    let mut opts = themed();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "j j j j m a G k m b / x Enter g");
    let m = t[Element::ScrollbarMark];
    assert_eq!(style(&a, 19, 1), m, "thumb");
    assert_eq!(style(&a, 19, 2), m, "track");
    let mut opts = options();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "j j j j m a G k m b / x Enter g");
    let cyan = Color::Palette(14);
    assert_eq!(style(&a, 19, 1), Style::default().bg(cyan).reverse());
    assert_eq!(
        style(&a, 19, 2),
        Style::default().fg(cyan).bg(Color::Palette(8))
    );
}

/// A mark on the cursor's line takes scrollbar_cursor_mark's style
/// whole, over the thumb, ahead of another on its row.
#[test]
fn theme_styles_scrollbar_cursor_line_mark() {
    let t = numbered_theme();
    let mut opts = themed();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n", opts);
    press(&mut a, "j m b k m a");
    assert_eq!(row(&a, 0), format!("1{}a", " ".repeat(18)));
    assert_eq!(style(&a, 19, 0), t[Element::ScrollbarCursorMark]);
    press(&mut a, "j");
    assert_eq!(row(&a, 0), format!("1{}b", " ".repeat(18)));
}

/// The scrollbar's ▌ for a cursor off screen takes
/// scrollbar_cursor's color, as the cell's background on a thumb that
/// reverses the colors.
#[test]
fn theme_styles_scrollbar_cursor() {
    let text = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n";
    let t = numbered_theme();
    let mut opts = themed();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "PgDn");
    assert_eq!(row(&a, 0), format!("4{}▌", " ".repeat(18)));
    assert_eq!(style(&a, 19, 0), t[Element::ScrollbarCursor]);
    let mut opts = options();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "PgDn");
    let magenta = Color::Palette(13);
    assert_eq!(style(&a, 19, 0), Style::default().bg(magenta).reverse());
}

/// A mark's letter on the row of a cursor off screen takes
/// scrollbar_cursor_mark's style whole, in place of the ▌.
#[test]
fn theme_styles_scrollbar_cursor_mark() {
    let text = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n";
    let t = numbered_theme();
    let mut opts = themed();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "m a PgDn");
    assert_eq!(row(&a, 0), format!("4{}a", " ".repeat(18)));
    assert_eq!(style(&a, 19, 0), t[Element::ScrollbarCursorMark]);
    let mut opts = options();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "m a PgDn");
    let magenta = Color::Palette(13);
    assert_eq!(
        style(&a, 19, 0),
        Style::default().fg(Color::Palette(0)).bg(magenta).bold()
    );
}

/// The scrollbar's ▌ on a row the selection covers, the cursor's
/// apart, takes scrollbar_selection's color; a mark's letter there
/// keeps scrollbar_mark's.
#[test]
fn theme_styles_scrollbar_selection() {
    let text = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n";
    let t = numbered_theme();
    let mut opts = themed();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "J J J J J J J J J");
    assert_eq!(row(&a, 0), format!("8{}▌", " ".repeat(18)));
    assert_eq!(style(&a, 19, 0), t[Element::ScrollbarSelection]);
    assert_eq!(style(&a, 19, 2), t[Element::ScrollbarCursor]);
    let mut opts = themed();
    opts.settings.scrollbar = true;
    let mut a = app(20, 4, text, opts);
    press(&mut a, "m a J J J J J J J J J");
    assert_eq!(row(&a, 0), format!("8{}a", " ".repeat(18)));
    assert_eq!(style(&a, 19, 0), t[Element::ScrollbarMark]);
}

/// The rule under pinned lines takes the separators' style.
#[test]
fn theme_styles_pin_rule() {
    let t = numbered_theme();
    let mut opts = themed();
    opts.settings.pin_lines = 1;
    let mut a = app(20, 4, "h\n1\n2\n3\n4\n", opts);
    press(&mut a, "PgDn");
    assert_eq!(row(&a, 1), "━".repeat(20));
    for x in [0, 19] {
        assert_eq!(style(&a, x, 1), t[Element::Separator], "cell {x}");
    }
}

/// :color changes an element's style for the rest of the run.
#[test]
fn color_at_the_prompt() {
    let mut a = app(20, 5, "ab", options());
    press(&mut a, "Shift+Right");
    assert_eq!(style(&a, 0, 0), SELECTION);
    a.run_command("color selection on #102030");
    a.draw();
    assert_eq!(style(&a, 0, 0), Style::default().bg(Color::Rgb(16, 32, 48)));
    let flow = a.run_command("color selection on 300");
    a.say(flow);
    assert_eq!(a.status, error("unknown color \"300\""));
}
