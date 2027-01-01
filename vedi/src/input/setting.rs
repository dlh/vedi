use std::fmt;
use std::str::FromStr;

use crate::input::action::Action;
use crate::input::builtin::{self, KEYS, THEMES};
use crate::text::ansi::ViewStyle;
use crate::text::search::{self, Case};
use crate::view::charset::{Charset, Utf8};
use crate::view::layout::{DEFAULT_TAB, Mode, TabStops, WrapStyle};
use crate::view::mixed::Palette;
use crate::view::style::{Element, Theme};

/// What a config line, a flag or the : prompt sets, as the pager holds
/// it. `Default` is the value with none of them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Settings {
    pub mode: Mode,
    pub wrap_style: WrapStyle,
    /// Cells wrap mode has on a wider screen; 0 for the screen's.
    pub wrap_width: usize,
    /// Cells per tab stop; 0 for the default.
    pub tab_width: usize,
    /// The columns tabs stop at instead, when it has any.
    pub tab_stops: TabStops,
    /// Columns held at the left while unwrapped text is scrolled
    /// sideways.
    pub pin_columns: usize,
    /// The first of them, from 0.
    pub pin_column: usize,
    /// Mark text off the sides with < and >, a wrapped row with \.
    pub edge_markers: bool,
    /// A row names each input, when there are several.
    pub file_separators: bool,
    /// Each input has the screen to itself.
    pub join_files: bool,
    /// A row below the text starts with a ~.
    pub end_markers: bool,
    /// The index has a row for a directory files share, over them.
    pub index_tree: bool,
    /// The index has each file's titles.
    pub index_titles: bool,
    /// The files the index lists while a search is highlighted.
    pub index_results: IndexResults,
    /// A scroll down may take the last row up off the bottom.
    pub scroll_past_end: bool,
    /// A column right of the text is a scrollbar's.
    pub scrollbar: bool,
    /// A `Changed` event reads the file again.
    pub auto_reload: bool,
    /// Off, the status line shows only when it has something to say.
    pub status_line: bool,
    pub view_style: ViewStyle,
    /// Releasing the mouse button copies the selection it made.
    pub copy_on_select: bool,
    /// A motion without Shift extends a selection.
    pub extend_selection: bool,
    pub hint_order: HintOrder,
    pub search_case: Case,
    /// A search pattern is a regex.
    pub search_regex: bool,
    pub jump_row: JumpRow,
    /// The / and ? prompts search at each key, not only at Enter.
    pub search_as_typed: bool,
    /// An error rings the terminal's bell.
    pub bell: bool,
    /// The terminal is told how reading the input goes, with OSC 7501.
    pub program_status: bool,
    /// Each line's first row has its number.
    pub line_numbers: bool,
    pub line_numbers_side: Side,
    /// Each run of blank lines is read as one.
    pub squeeze_blank_lines: bool,
    /// Rows -F leaves below the text.
    pub one_page_rows_below: usize,
    /// A page down with nowhere left to scroll quits.
    pub page_quits_at_end: bool,
    /// Quitting prints the lines in view to stdout.
    pub keep_view_on_quit: bool,
    pub color_on_quit: ColorOnQuit,
    /// Lines each prompt's saved history keeps; 0 saves none.
    pub history_size: usize,
    /// Lines pinned to the top once the text scrolls past them: this
    /// many, 0 for none, from line `pin_line`, counted from 0.
    pub pin_lines: usize,
    pub pin_line: usize,
    /// What an element no color line set is drawn in.
    pub default_colors: DefaultColors,
    /// The parts of the status line's summary.
    pub status_format: StatusFormat,
    /// The menu's home buttons, before More…; none for no home screen.
    pub menu_buttons: Vec<Button>,
    /// The built-in theme under the color lines; default for none.
    pub theme_name: &'static str,
    /// The built-in maps between the defaults and the map lines;
    /// default for none.
    pub keys: &'static str,
    /// The colors drawn: the color lines over the theme or the defaults.
    pub theme: Theme,
    /// The elements a color line set, by `Element as usize`.
    pub colored: [bool; Element::ALL.len()],
    /// The theme mixed from the terminal's colors, when it said them.
    pub mixed: Option<Theme>,
    /// The terminal's first 16 palette colors, where it said them.
    pub palette: Palette,
    /// Whether the terminal draws 24-bit color. Without it, vedi's own
    /// colors are drawn in the palette's.
    pub truecolor: bool,
    pub utf8: Utf8,
    /// The locale's charset, which `utf8 auto` takes.
    pub locale: Charset,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            mode: Mode::Wrap,
            wrap_style: WrapStyle::Char,
            wrap_width: 0,
            tab_width: 0,
            tab_stops: TabStops::default(),
            pin_columns: 0,
            pin_column: 0,
            edge_markers: false,
            file_separators: true,
            join_files: false,
            end_markers: true,
            index_tree: true,
            index_titles: true,
            index_results: IndexResults::All,
            scroll_past_end: false,
            scrollbar: true,
            auto_reload: true,
            status_line: true,
            view_style: ViewStyle::Color,
            copy_on_select: true,
            extend_selection: false,
            hint_order: HintOrder::TopDown,
            search_case: Case::Smart,
            search_regex: false,
            jump_row: JumpRow::default(),
            search_as_typed: true,
            bell: false,
            program_status: true,
            line_numbers: false,
            line_numbers_side: Side::Left,
            squeeze_blank_lines: false,
            one_page_rows_below: 1,
            page_quits_at_end: false,
            keep_view_on_quit: false,
            color_on_quit: ColorOnQuit::Auto,
            history_size: 100,
            pin_lines: 0,
            pin_line: 0,
            default_colors: DefaultColors::Mixed,
            status_format: StatusFormat::default(),
            menu_buttons: vec![
                Button::Act(Action::Search),
                Button::Act(Action::Filter),
                Button::Set("extend_selection"),
                Button::Act(Action::Copy),
                Button::Act(Action::First),
                Button::Act(Action::Last),
                Button::Set("wrap"),
                Button::Act(Action::Index),
                Button::Act(Action::Exit),
            ],
            theme_name: "default",
            keys: "default",
            theme: Theme::default(),
            colored: [false; Element::ALL.len()],
            mixed: None,
            palette: Palette::default(),
            truecolor: true,
            utf8: Utf8::Auto,
            locale: Charset::Utf8,
        }
    }
}

impl Settings {
    /// What the terminal is written in.
    pub fn charset(&self) -> Charset {
        self.utf8.charset(self.locale)
    }

    /// How a search reads its pattern.
    pub fn search_mode(&self) -> search::Mode {
        search::Mode {
            case: self.search_case,
            regex: self.search_regex,
        }
    }

    /// Sets the theme mixed from the terminal's colors, and recolors the
    /// elements no color line set.
    pub fn set_mixed(&mut self, mixed: Option<Theme>) {
        self.mixed = mixed;
        self.recolor();
    }

    /// What theme `name` draws under no color line: its file's colors,
    /// else the mixed colors when default_colors is mixed and they are
    /// known, else the defaults.
    pub fn theme_of(&self, name: &str) -> Theme {
        let mixing = self.default_colors == DefaultColors::Mixed;
        builtin::theme(name)
            .or(self.mixed.filter(|_| mixing))
            .unwrap_or_default()
    }

    /// Gives each element no color line set its color in the theme.
    fn recolor(&mut self) {
        let from = self.theme_of(self.theme_name);
        for e in Element::ALL {
            if !self.colored[e as usize] {
                self.theme[e] = from[e];
            }
        }
    }
}

/// Where hint labels start: the top line or match shown is 1, or the
/// bottom one.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum HintOrder {
    TopDown,
    BottomUp,
}

impl FromStr for HintOrder {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, ()> {
        match s {
            "top_down" => Ok(HintOrder::TopDown),
            "bottom_up" => Ok(HintOrder::BottomUp),
            _ => Err(()),
        }
    }
}

impl fmt::Display for HintOrder {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            HintOrder::TopDown => "top_down",
            HintOrder::BottomUp => "bottom_up",
        })
    }
}

/// Whether what vedi prints on quitting keeps the view's colors and
/// links, or goes as copy sends it.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum ColorOnQuit {
    /// When stdout is a terminal.
    Auto,
    Always,
    Never,
}

impl FromStr for ColorOnQuit {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, ()> {
        match s {
            "auto" => Ok(ColorOnQuit::Auto),
            "always" => Ok(ColorOnQuit::Always),
            "never" => Ok(ColorOnQuit::Never),
            _ => Err(()),
        }
    }
}

impl fmt::Display for ColorOnQuit {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            ColorOnQuit::Auto => "auto",
            ColorOnQuit::Always => "always",
            ColorOnQuit::Never => "never",
        })
    }
}

/// The colors of an element no color line set.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum DefaultColors {
    /// Mixed from the terminal's, when it has 24-bit color and says
    /// them; the preset styles otherwise.
    Mixed,
    Palette,
}

impl FromStr for DefaultColors {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, ()> {
        match s {
            "mixed" => Ok(DefaultColors::Mixed),
            "palette" => Ok(DefaultColors::Palette),
            _ => Err(()),
        }
    }
}

impl fmt::Display for DefaultColors {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            DefaultColors::Mixed => "mixed",
            DefaultColors::Palette => "palette",
        })
    }
}

/// The edge of the screen the line numbers are at.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum Side {
    #[default]
    Left,
    Right,
}

impl FromStr for Side {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, ()> {
        match s {
            "left" => Ok(Side::Left),
            "right" => Ok(Side::Right),
            _ => Err(()),
        }
    }
}

impl fmt::Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Side::Left => "left",
            Side::Right => "right",
        })
    }
}

/// A button of the menu's home screen.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Button {
    Act(Action),
    /// Steps this setting, as cycle does.
    Set(&'static str),
}

/// The row of the screen a search match found off it, or +N's line,
/// lands on.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum JumpRow {
    /// Counted from 1.
    Row(usize),
    /// This far down the screen.
    Percent(usize),
}

impl Default for JumpRow {
    fn default() -> JumpRow {
        JumpRow::Row(1)
    }
}

impl JumpRow {
    /// The rows above it on a screen of `rows`.
    pub fn above(self, rows: usize) -> usize {
        let above = match self {
            JumpRow::Row(n) => n - 1,
            JumpRow::Percent(p) => rows * p / 100,
        };
        above.min(rows.saturating_sub(1))
    }
}

fn jump_row(arg: &str) -> Result<JumpRow, &'static str> {
    const ERR: &str = "a row from 1 or a percentage such as 50%";
    match arg.strip_suffix('%') {
        Some(p) => match p.parse::<u8>() {
            Ok(p) if p <= 100 => Ok(JumpRow::Percent(usize::from(p))),
            _ => Err(ERR),
        },
        None => positive(arg).map(JumpRow::Row).map_err(|_| ERR),
    }
}

/// What a `{field}` of a status_format line shows.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum StatusField {
    /// The input's name.
    Name,
    /// Which input of how many, with several.
    Input,
    /// The cursor's line, and how many its input has.
    Line,
    Lines,
    /// How far through its input the cursor's line is.
    Percent,
    /// The search, while its highlight is on.
    Search,
    /// The wrap mode.
    Wrap,
    /// The mode keys are in, when it is not the usual one: a block
    /// selection, or one that motions extend.
    Mode,
    /// The view style, unless color.
    View,
    /// Where the link under the cursor leads.
    Link,
    /// What is still being read.
    Reading,
}

const STATUS_FIELDS: [(&str, StatusField); 11] = [
    ("name", StatusField::Name),
    ("input", StatusField::Input),
    ("line", StatusField::Line),
    ("lines", StatusField::Lines),
    ("percent", StatusField::Percent),
    ("search", StatusField::Search),
    ("wrap", StatusField::Wrap),
    ("mode", StatusField::Mode),
    ("view", StatusField::View),
    ("link", StatusField::Link),
    ("reading", StatusField::Reading),
];

/// The status_format the summary has with no line for it.
pub const STATUS_FORMAT: &str =
    "{name} {input}  line {line}/{lines}  {search}  {wrap}  {mode}  {view}  {link}  {reading}";

/// What a `{?condition …}` of a status_format line asks.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum StatusCond {
    /// The field shows something.
    Field(StatusField),
    /// The cursor is on the last line of its input, all read.
    End,
    /// There are several inputs.
    Files,
    /// An input follows the cursor's.
    Next,
}

/// Text of a status_format line, a field of it, or text for when a
/// condition holds and for when it does not.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StatusPiece {
    Text(String),
    Field(StatusField),
    If(StatusCond, Vec<StatusPiece>, Vec<StatusPiece>),
}

/// A status_format line: its parts, which two or more spaces set
/// apart. A part whose fields and conditions all show nothing is left
/// out with its text, so the summary has no gap for a search that is
/// off.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StatusFormat(pub Vec<Vec<StatusPiece>>);

impl Default for StatusFormat {
    fn default() -> StatusFormat {
        status_format(STATUS_FORMAT).expect("the default parses")
    }
}

/// What ended a run of a status_format line's pieces.
#[derive(PartialEq, Eq)]
enum StatusEnd {
    /// The line.
    Line,
    /// Two or more spaces, outside any condition.
    Gap,
    /// A condition's | and }.
    Else,
    Close,
}

/// The pieces at the start of `rest`, up to what ends them; `inside`
/// a condition that is its | or }, and spaces are text.
fn status_pieces(rest: &mut &str, inside: bool) -> Result<(Vec<StatusPiece>, StatusEnd), String> {
    let field = |name: &str| {
        STATUS_FIELDS
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, f)| *f)
    };
    let mut pieces = Vec::new();
    let mut lit = String::new();
    let end = loop {
        let Some(c) = rest.chars().next() else {
            break StatusEnd::Line;
        };
        let after = &rest[c.len_utf8()..];
        let doubled = after.starts_with(c);
        match c {
            ' ' if !inside && doubled => {
                *rest = after.trim_start_matches(' ');
                break StatusEnd::Gap;
            }
            '{' if doubled => {
                lit.push('{');
                *rest = &after[1..];
            }
            '}' if inside => {
                *rest = after;
                break StatusEnd::Close;
            }
            '}' if doubled => {
                lit.push('}');
                *rest = &after[1..];
            }
            '}' => return Err("status_format: unpaired }".to_string()),
            '|' if inside && doubled => {
                lit.push('|');
                *rest = &after[1..];
            }
            '|' if inside => {
                *rest = after;
                break StatusEnd::Else;
            }
            '{' => {
                if !lit.is_empty() {
                    pieces.push(StatusPiece::Text(std::mem::take(&mut lit)));
                }
                let Some(name) = after.strip_prefix('?') else {
                    let Some(close) = after.find('}') else {
                        return Err("status_format: unpaired {".to_string());
                    };
                    let name = &after[..close];
                    let Some(f) = field(name) else {
                        let names: Vec<&str> = STATUS_FIELDS.iter().map(|(n, _)| *n).collect();
                        return Err(format!(
                            "status_format: unknown field {name:?}; takes {}",
                            or_list(&names)
                        ));
                    };
                    pieces.push(StatusPiece::Field(f));
                    *rest = &after[close + 1..];
                    continue;
                };
                let stop = name.find([' ', '|', '}']).unwrap_or(name.len());
                let cond = match &name[..stop] {
                    "end" => StatusCond::End,
                    "files" => StatusCond::Files,
                    "next" => StatusCond::Next,
                    name => StatusCond::Field(field(name).ok_or_else(|| {
                        format!(
                            "status_format: unknown condition {name:?}; takes end, files, next \
                             or a field"
                        )
                    })?),
                };
                *rest = &name[stop..];
                *rest = rest.strip_prefix(' ').unwrap_or(rest);
                let (then, mut end) = status_pieces(rest, true)?;
                let mut otherwise = Vec::new();
                if end == StatusEnd::Else {
                    (otherwise, end) = status_pieces(rest, true)?;
                }
                if end != StatusEnd::Close {
                    return Err("status_format: unpaired {".to_string());
                }
                pieces.push(StatusPiece::If(cond, then, otherwise));
            }
            c => {
                lit.push(c);
                *rest = after;
            }
        }
    };
    if !lit.is_empty() {
        pieces.push(StatusPiece::Text(lit));
    }
    Ok((pieces, end))
}

/// The format a status_format line gives: text with `{field}`s and
/// `{?condition text|else}`s, `{{` and `}}` for the braces themselves;
/// `default` for `STATUS_FORMAT`.
pub fn status_format(text: &str) -> Result<StatusFormat, String> {
    let mut rest = match text.trim() {
        "" => return Err("status_format takes text with {fields}".to_string()),
        "default" => STATUS_FORMAT,
        text => text,
    };
    let mut parts = Vec::new();
    loop {
        let (mut pieces, end) = status_pieces(&mut rest, false)?;
        // A part's own ends carry no blanks.
        if let Some(StatusPiece::Text(t)) = pieces.first_mut() {
            *t = t.trim_start().to_string();
        }
        if let Some(StatusPiece::Text(t)) = pieces.last_mut() {
            *t = t.trim_end().to_string();
        }
        pieces.retain(|p| !matches!(p, StatusPiece::Text(t) if t.is_empty()));
        if !pieces.is_empty() {
            parts.push(pieces);
        }
        if end == StatusEnd::Line {
            return Ok(StatusFormat(parts));
        }
    }
}

/// The most buttons a menu_buttons line names: with More…, more
/// would not fit a short screen.
pub const MENU_BUTTONS: usize = 9;

/// The buttons a menu_buttons line names, in order: each an action
/// that works over the text, or a setting cycle steps. None, and the
/// menu has no home screen.
pub fn buttons(names: &str) -> Result<Vec<Button>, String> {
    let names: Vec<&str> = names.split_whitespace().collect();
    if names.len() > MENU_BUTTONS {
        return Err(format!(
            "menu_buttons takes up to {MENU_BUTTONS} actions or settings"
        ));
    }
    let button = |name: &str| {
        let set = VERBS.iter().find(|v| v.name == name && v.cycles());
        let act = name.parse::<Action>().ok().filter(|&a| is_button(a));
        match (set, act) {
            (Some(v), _) => Ok(Button::Set(v.name)),
            (None, Some(a)) => Ok(Button::Act(a)),
            (None, None) => Err(format!("menu_buttons: unknown button {name:?}")),
        }
    };
    names.into_iter().map(button).collect()
}

/// Whether a button may run `a`: not at prompts alone, nor cycle, which
/// needs a setting, nor menu, which is open.
fn is_button(a: Action) -> bool {
    a.only().is_none() && !matches!(a, Action::Cycle | Action::Menu)
}

/// Every name a menu_buttons line takes.
pub fn button_names() -> Vec<String> {
    let acts = Action::ALL.into_iter().filter(|&a| is_button(a));
    acts.map(|a| a.to_string())
        .chain(names().map(String::from))
        .collect()
}

/// `arg` as the static string in `values`; it was checked against them.
fn value(values: &[&'static str], arg: &str) -> &'static str {
    values.iter().find(|v| **v == arg).expect("checked")
}

fn yes_no(b: bool) -> String {
    if b { "yes" } else { "no" }.to_string()
}

/// A number from 1 to 65535, or what the verb takes: a terminal has at
/// most u16::MAX cells a row, and a wider tab overflows the layout's
/// sums.
/// The stops a tab_stops line gives: columns between commas, or
/// `none`.
fn tab_stops(arg: &str) -> Result<TabStops, &'static str> {
    if arg == "none" {
        return Ok(TabStops::default());
    }
    let columns: Option<Vec<u16>> = arg.split(',').map(|c| c.parse().ok()).collect();
    columns
        .and_then(|c| TabStops::at(&c))
        .ok_or("up to 8 rising columns from 2, such as 9,17, or none")
}

fn positive(arg: &str) -> Result<usize, &'static str> {
    match arg.parse::<u16>() {
        Ok(n) if n > 0 => Ok(usize::from(n)),
        _ => Err("a number from 1 to 65535"),
    }
}

/// `positive`, or 0 for off.
fn count(arg: &str) -> Result<usize, &'static str> {
    match arg.parse::<u16>() {
        Ok(n) => Ok(usize::from(n)),
        _ => Err("a number from 0 to 65535"),
    }
}

/// Line `N` or lines `N-M`, either way round, as the first line,
/// counted from 0, and how many; 0 for none.
fn line_range(arg: &str) -> Result<(usize, usize), &'static str> {
    const ERR: &str = "a line, lines such as 5-8, or 0 for none";
    if arg == "0" {
        return Ok((0, 0));
    }
    // Any line P can pin, past a u16.
    let line = |a: &str| a.parse::<usize>().ok().filter(|&n| n > 0).ok_or(ERR);
    let (a, b) = match arg.split_once('-') {
        Some((a, b)) => (line(a)?, line(b)?),
        None => (line(arg)?, line(arg)?),
    };
    Ok((a.min(b) - 1, a.abs_diff(b) + 1))
}

/// The columns a pin_columns line names, as the first from 0 and how
/// many: a count from the first column, or a range.
fn column_range(arg: &str) -> Result<(usize, usize), &'static str> {
    const ERR: &str = "a number of columns, columns such as 5-10, or 0 for none";
    let column = |a: &str| a.parse::<u16>().ok().map(usize::from).ok_or(ERR);
    match arg.split_once('-') {
        Some((a, b)) => match (column(a)?, column(b)?) {
            (a, b) if a > 0 && a <= b => Ok((a - 1, b - a + 1)),
            _ => Err(ERR),
        },
        None => Ok((0, column(arg)?)),
    }
}

/// The setting a verb sets, when it is one.
pub struct Field {
    /// Its value as a config file spells it.
    pub get: fn(&Settings) -> String,
    /// Sets it from the line's one argument, checked against `values`
    /// first when the verb has them. The error says what the verb takes.
    pub set: fn(&mut Settings, &str) -> Result<(), &'static str>,
}

/// How cycle steps a verb.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Cycle {
    /// Not at all: it takes a command, a number, or nothing.
    No,
    /// Through these, which are also all the verb takes. One the
    /// prompt does not take, cycle cannot set: it has values alone.
    Values(&'static [&'static str]),
    /// Through each file's commands, then none: open_cmd.
    Commands,
}

/// A config verb, and what the flags, the : prompt and cycle need to
/// know of it.
pub struct Verb {
    pub name: &'static str,
    pub cycle: Cycle,
    /// `None` for a verb that is no setting: map, clipboard_cmd and
    /// their kind.
    pub field: Option<Field>,
    /// The status line's summary row shows its value, so cycle needn't
    /// say it: wrap, wrap_style and view_style are on it; status_line
    /// is it.
    pub summarized: bool,
    /// The : prompt takes it: not clipboard_cmd, edit_cmd or
    /// open_link_cmd, which a paste could set to any command for y, v
    /// or o to run; less_names,
    /// read before the command line; clear_all_shortcuts, which
    /// would unbind : and q; open_cmd and squeeze_blank_lines, the
    /// input being open;
    /// one_page_rows_below, which only -F reads; nor utf8, which the
    /// terminal's writer takes on entering it.
    pub prompt: bool,
    /// A flag spells it, --name with - for _, and --no-name for a
    /// yes/no: not map, clear_all_shortcuts or menu_buttons, nor clipboard_cmd,
    /// edit_cmd, open_link_cmd and open_cmd, whose --no- forms and --open-cmd say what
    /// no config line can.
    pub flag: bool,
}

/// The files the index lists while a search is highlighted in the text.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum IndexResults {
    #[default]
    All,
    /// Those with a line the search matches.
    Matches,
    /// Those with none.
    NoMatches,
}

impl FromStr for IndexResults {
    type Err = ();

    fn from_str(s: &str) -> Result<IndexResults, ()> {
        match s {
            "all" => Ok(IndexResults::All),
            "matches" => Ok(IndexResults::Matches),
            "no_matches" => Ok(IndexResults::NoMatches),
            _ => Err(()),
        }
    }
}

impl fmt::Display for IndexResults {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            IndexResults::All => "all",
            IndexResults::Matches => "matches",
            IndexResults::NoMatches => "no_matches",
        })
    }
}

const YES_NO: Cycle = Cycle::Values(&["yes", "no"]);

/// Every verb `config::parse_line` takes, in the order cycle and the
/// error for a bad cycle list them.
pub const VERBS: &[Verb] = &[
    Verb {
        name: "wrap",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.mode == Mode::Wrap),
            set: |s, a| {
                s.mode = if a == "yes" { Mode::Wrap } else { Mode::NoWrap };
                Ok(())
            },
        }),
        summarized: true,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "wrap_style",
        cycle: Cycle::Values(&["char", "word"]),
        field: Some(Field {
            get: |s| s.wrap_style.to_string(),
            set: |s, a| {
                s.wrap_style = a.parse().expect("checked");
                Ok(())
            },
        }),
        summarized: true,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "wrap_width",
        cycle: Cycle::No,
        field: Some(Field {
            get: |s| s.wrap_width.to_string(),
            set: |s, a| {
                s.wrap_width = count(a)?;
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "tab_width",
        cycle: Cycle::No,
        field: Some(Field {
            // No line says 0: the default is spelled as the width it is.
            get: |s| {
                match s.tab_width {
                    0 => DEFAULT_TAB,
                    n => n,
                }
                .to_string()
            },
            set: |s, a| {
                s.tab_width = positive(a)?;
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "tab_stops",
        cycle: Cycle::No,
        field: Some(Field {
            get: |s| {
                let columns: Vec<String> = s.tab_stops.columns().map(|c| c.to_string()).collect();
                match columns.is_empty() {
                    true => "none".to_string(),
                    false => columns.join(","),
                }
            },
            set: |s, a| {
                s.tab_stops = tab_stops(a)?;
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "edge_markers",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.edge_markers),
            set: |s, a| {
                s.edge_markers = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "file_separators",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.file_separators),
            set: |s, a| {
                s.file_separators = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "join_files",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.join_files),
            set: |s, a| {
                s.join_files = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "end_markers",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.end_markers),
            set: |s, a| {
                s.end_markers = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "scroll_past_end",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.scroll_past_end),
            set: |s, a| {
                s.scroll_past_end = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "scrollbar",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.scrollbar),
            set: |s, a| {
                s.scrollbar = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "auto_reload",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.auto_reload),
            set: |s, a| {
                s.auto_reload = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "status_line",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.status_line),
            set: |s, a| {
                s.status_line = a == "yes";
                Ok(())
            },
        }),
        summarized: true,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "view_style",
        cycle: Cycle::Values(&["color", "plain", "raw"]),
        field: Some(Field {
            get: |s| s.view_style.to_string(),
            set: |s, a| {
                s.view_style = a.parse().expect("checked");
                Ok(())
            },
        }),
        summarized: true,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "copy_on_select",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.copy_on_select),
            set: |s, a| {
                s.copy_on_select = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "extend_selection",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.extend_selection),
            set: |s, a| {
                s.extend_selection = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "default_colors",
        cycle: Cycle::Values(&["mixed", "palette"]),
        field: Some(Field {
            get: |s| s.default_colors.to_string(),
            set: |s, a| {
                s.default_colors = a.parse().expect("checked");
                s.recolor();
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "theme",
        cycle: Cycle::Values(THEMES),
        field: Some(Field {
            get: |s| s.theme_name.to_string(),
            set: |s, a| {
                s.theme_name = value(THEMES, a);
                s.recolor();
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "keys",
        cycle: Cycle::Values(KEYS),
        field: Some(Field {
            get: |s| s.keys.to_string(),
            set: |s, a| {
                s.keys = value(KEYS, a);
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "hint_order",
        cycle: Cycle::Values(&["top_down", "bottom_up"]),
        field: Some(Field {
            get: |s| s.hint_order.to_string(),
            set: |s, a| {
                s.hint_order = a.parse().expect("checked");
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "search_case",
        cycle: Cycle::Values(&["smart", "sensitive", "insensitive"]),
        field: Some(Field {
            get: |s| s.search_case.to_string(),
            set: |s, a| {
                s.search_case = a.parse().expect("checked");
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "search_regex",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.search_regex),
            set: |s, a| {
                s.search_regex = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "jump_row",
        cycle: Cycle::No,
        field: Some(Field {
            get: |s| match s.jump_row {
                JumpRow::Row(n) => n.to_string(),
                JumpRow::Percent(p) => format!("{p}%"),
            },
            set: |s, a| {
                s.jump_row = jump_row(a)?;
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "line_numbers",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.line_numbers),
            set: |s, a| {
                s.line_numbers = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "line_numbers_side",
        cycle: Cycle::Values(&["left", "right"]),
        field: Some(Field {
            get: |s| s.line_numbers_side.to_string(),
            set: |s, a| {
                s.line_numbers_side = a.parse().expect("checked");
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "pin",
        cycle: Cycle::No,
        field: Some(Field {
            get: |s| match s.pin_lines {
                0 => "0".to_string(),
                1 => (s.pin_line + 1).to_string(),
                n => format!("{}-{}", s.pin_line + 1, s.pin_line + n),
            },
            set: |s, a| {
                (s.pin_line, s.pin_lines) = line_range(a)?;
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "pin_columns",
        cycle: Cycle::No,
        field: Some(Field {
            get: |s| match (s.pin_column, s.pin_columns) {
                (0, n) => n.to_string(),
                (from, n) => format!("{}-{}", from + 1, from + n),
            },
            set: |s, a| {
                (s.pin_column, s.pin_columns) = column_range(a)?;
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "keep_view_on_quit",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.keep_view_on_quit),
            set: |s, a| {
                s.keep_view_on_quit = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "color_on_quit",
        cycle: Cycle::Values(&["auto", "always", "never"]),
        field: Some(Field {
            get: |s| s.color_on_quit.to_string(),
            set: |s, a| {
                s.color_on_quit = a.parse().expect("checked");
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "page_quits_at_end",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.page_quits_at_end),
            set: |s, a| {
                s.page_quits_at_end = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "search_as_typed",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.search_as_typed),
            set: |s, a| {
                s.search_as_typed = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "bell",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.bell),
            set: |s, a| {
                s.bell = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "program_status",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.program_status),
            set: |s, a| {
                s.program_status = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "index_tree",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.index_tree),
            set: |s, a| {
                s.index_tree = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "index_titles",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.index_titles),
            set: |s, a| {
                s.index_titles = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "index_results",
        cycle: Cycle::Values(&["all", "matches", "no_matches"]),
        field: Some(Field {
            get: |s| s.index_results.to_string(),
            set: |s, a| {
                s.index_results = a.parse().expect("checked");
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "history_size",
        cycle: Cycle::No,
        field: Some(Field {
            get: |s| s.history_size.to_string(),
            set: |s, a| {
                s.history_size = count(a)?;
                Ok(())
            },
        }),
        summarized: false,
        prompt: true,
        flag: true,
    },
    Verb {
        name: "clipboard_cmd",
        cycle: Cycle::No,
        field: None,
        summarized: false,
        prompt: false,
        flag: false,
    },
    Verb {
        name: "edit_cmd",
        cycle: Cycle::No,
        field: None,
        summarized: false,
        prompt: false,
        flag: false,
    },
    Verb {
        name: "open_link_cmd",
        cycle: Cycle::No,
        field: None,
        summarized: false,
        prompt: false,
        flag: false,
    },
    Verb {
        name: "less_names",
        cycle: Cycle::No,
        field: None,
        summarized: false,
        prompt: false,
        flag: false,
    },
    Verb {
        name: "status_format",
        cycle: Cycle::No,
        field: None,
        summarized: true,
        prompt: true,
        flag: false,
    },
    Verb {
        name: "map",
        cycle: Cycle::No,
        field: None,
        summarized: false,
        prompt: true,
        flag: false,
    },
    Verb {
        name: "color",
        cycle: Cycle::No,
        field: None,
        summarized: false,
        prompt: true,
        flag: false,
    },
    Verb {
        name: "clear_all_shortcuts",
        cycle: Cycle::No,
        field: None,
        summarized: false,
        prompt: false,
        flag: false,
    },
    Verb {
        name: "open_cmd",
        cycle: Cycle::Commands,
        field: None,
        summarized: false,
        prompt: false,
        flag: false,
    },
    Verb {
        name: "menu_buttons",
        cycle: Cycle::No,
        field: None,
        summarized: false,
        prompt: true,
        flag: false,
    },
    Verb {
        name: "squeeze_blank_lines",
        cycle: YES_NO,
        field: Some(Field {
            get: |s| yes_no(s.squeeze_blank_lines),
            set: |s, a| {
                s.squeeze_blank_lines = a == "yes";
                Ok(())
            },
        }),
        summarized: false,
        prompt: false,
        flag: true,
    },
    Verb {
        name: "one_page_rows_below",
        cycle: Cycle::No,
        field: Some(Field {
            get: |s| s.one_page_rows_below.to_string(),
            set: |s, a| {
                s.one_page_rows_below = positive(a)?;
                Ok(())
            },
        }),
        summarized: false,
        prompt: false,
        flag: true,
    },
    Verb {
        name: "utf8",
        cycle: Cycle::Values(&["auto", "yes", "no"]),
        field: Some(Field {
            get: |s| s.utf8.to_string(),
            set: |s, a| {
                s.utf8 = a.parse().expect("checked");
                Ok(())
            },
        }),
        summarized: false,
        prompt: false,
        flag: true,
    },
];

/// What cycle alone takes, in order.
pub fn names() -> impl Iterator<Item = &'static str> {
    VERBS.iter().filter(|v| v.cycles()).map(|v| v.name)
}

/// What cycle takes in either form, alone or with values, in order.
pub fn cycled() -> impl Iterator<Item = &'static str> {
    VERBS
        .iter()
        .filter(|v| v.takes_list() || v.cycles())
        .map(|v| v.name)
}

pub fn verb(name: &str) -> Option<&'static Verb> {
    VERBS.iter().find(|v| v.name == name)
}

/// The verbs the : prompt takes, in order.
pub fn at_prompt() -> impl Iterator<Item = &'static str> {
    VERBS.iter().filter(|v| v.prompt).map(|v| v.name)
}

/// `names` as an error lists them: a, b or c.
pub fn or_list(names: &[&str]) -> String {
    let (last, rest) = names.split_last().expect("names");
    format!("{} or {last}", rest.join(", "))
}

/// A verb with values.
pub fn lookup(name: &str) -> Option<&'static Verb> {
    verb(name).filter(|v| !v.values().is_empty())
}

/// The verb behind flag `name`, `--X` or `--no-X` for verb x, and the
/// value the flag alone means: yes or no, or `None` for one that takes
/// a value. `None` for any other arg.
pub fn flag_verb(name: &str) -> Option<(&'static Verb, Option<&'static str>)> {
    let (rest, no) = match name.strip_prefix("--no-") {
        Some(rest) => (rest, true),
        None => (name.strip_prefix("--")?, false),
    };
    let v = VERBS
        .iter()
        .find(|v| v.flag && v.name.replace('_', "-") == rest)?;
    match (v.yes_no(), no) {
        (true, true) => Some((v, Some("no"))),
        (true, false) => Some((v, Some("yes"))),
        (false, false) => Some((v, None)),
        (false, true) => None,
    }
}

impl Verb {
    /// What the verb takes, when that is fixed.
    pub fn values(&self) -> &'static [&'static str] {
        match self.cycle {
            Cycle::Values(v) => v,
            _ => &[],
        }
    }

    pub fn yes_no(&self) -> bool {
        self.cycle == YES_NO
    }

    /// Whether cycle alone steps it: through its values, when the prompt
    /// takes it, or open_cmd through its commands.
    pub fn cycles(&self) -> bool {
        match self.cycle {
            Cycle::No => false,
            Cycle::Values(_) => self.prompt,
            Cycle::Commands => true,
        }
    }

    /// The setting's value as a config file spells it; "" for a verb
    /// that is no setting.
    pub fn value(&self, s: &Settings) -> String {
        self.field.as_ref().map_or_else(String::new, |f| (f.get)(s))
    }

    /// Whether cycle takes a list of values for it: a setting the
    /// prompt takes.
    pub fn takes_list(&self) -> bool {
        self.field.is_some() && self.prompt
    }

    /// `arg` as the setting spells it, or the error for what the verb
    /// takes; "" for a verb that is no setting.
    pub fn check(&self, arg: &str) -> Result<String, String> {
        if !self.values().is_empty() && !self.values().contains(&arg) {
            return Err(format!("{} takes {}", self.name, or_list(self.values())));
        }
        let Some(f) = &self.field else {
            return Ok(String::new());
        };
        let mut s = Settings::default();
        (f.set)(&mut s, arg).map_err(|takes| format!("{} takes {takes}", self.name))?;
        Ok((f.get)(&s))
    }

    /// The value after `v`: the first after the last, or after a value
    /// not in the list.
    pub fn next(&self, v: &str) -> &'static str {
        next_in(self.values(), v)
    }
}

/// The value of `values` after `v`: the first after the last, or
/// after a value not in the list.
pub fn next_in<'a>(values: &[&'a str], v: &str) -> &'a str {
    match values.iter().position(|&x| x == v) {
        Some(i) => values[(i + 1) % values.len()],
        None => values[0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::style::Style;

    /// next steps through a setting's values and comes back round; an
    /// unknown value starts over.
    #[test]
    fn setting_next() {
        let s = lookup("wrap_style").unwrap();
        assert_eq!(s.values(), ["char", "word"]);
        for (cur, next) in [("char", "word"), ("word", "char"), ("", "char")] {
            assert_eq!(s.next(cur), next, "{cur:?}");
        }
        assert!(lookup("tab_width").is_none());
    }

    /// Each setting's value, as spelled, is what its verb takes, and
    /// so is each value it lists; a number must be positive.
    #[test]
    fn fields_round_trip() {
        for v in VERBS {
            let Some(f) = &v.field else { continue };
            let values: &[&str] = if v.values().is_empty() {
                &["7"]
            } else {
                v.values()
            };
            for &want in values {
                let mut s = Settings::default();
                (f.set)(&mut s, want).unwrap();
                assert_eq!(v.value(&s), want, "{}", v.name);
            }
        }
        let mut s = Settings::default();
        for bad in ["0", "65536", "x", ""] {
            let err = (verb("tab_width").unwrap().field.as_ref().unwrap().set)(&mut s, bad);
            assert_eq!(err, Err("a number from 1 to 65535"), "{bad:?}");
        }
        let set = &verb("wrap_width").unwrap().field.as_ref().unwrap().set;
        assert_eq!(set(&mut s, "0"), Ok(()));
        for bad in ["65536", "x", ""] {
            assert_eq!(set(&mut s, bad), Err("a number from 0 to 65535"), "{bad:?}");
        }
        assert_eq!(verb("map").unwrap().value(&s), "");
        assert_eq!(verb("tab_width").unwrap().value(&s), "8");
    }

    /// check spells a value as the setting does, and errs as a config
    /// line would; a verb that is no setting takes anything, as "".
    #[test]
    fn check_values() {
        let tab = verb("tab_width").unwrap();
        assert_eq!(tab.check("08"), Ok("8".to_string()));
        assert_eq!(
            tab.check("x"),
            Err("tab_width takes a number from 1 to 65535".to_string())
        );
        let style = verb("wrap_style").unwrap();
        assert_eq!(style.check("word"), Ok("word".to_string()));
        assert_eq!(
            style.check("plain"),
            Err("wrap_style takes char or word".to_string())
        );
        assert_eq!(verb("open_cmd").unwrap().check("bat"), Ok(String::new()));
    }

    /// An element no color line set takes the mixed color while
    /// default_colors is mixed and one is known, and its default otherwise;
    /// one a color line set keeps it.
    #[test]
    fn recolor() {
        let red: Style = "red".parse().unwrap();
        let blue: Style = "blue".parse().unwrap();
        let mut s = Settings::default();
        s.theme[Element::Match] = red;
        s.colored[Element::Match as usize] = true;
        let (default, mut mixed) = (Theme::default(), Theme::default());
        for e in Element::ALL {
            mixed[e] = blue;
        }
        s.set_mixed(Some(mixed));
        assert_eq!(s.theme[Element::Match], red);
        assert_eq!(s.theme[Element::Hint], blue);
        let set = |s: &mut Settings, a| {
            (verb("default_colors").unwrap().field.as_ref().unwrap().set)(s, a)
        };
        set(&mut s, "palette").unwrap();
        assert_eq!(s.theme[Element::Match], red);
        assert_eq!(s.theme[Element::Hint], default[Element::Hint]);
        set(&mut s, "mixed").unwrap();
        assert_eq!(s.theme[Element::Hint], blue);
        s.set_mixed(None);
        assert_eq!(s.theme[Element::Hint], default[Element::Hint]);
    }

    /// A button is an action over the text or a setting cycle steps,
    /// and no name is both.
    #[test]
    fn menu_buttons() {
        assert_eq!(
            buttons("copy wrap page_down open_cmd"),
            Ok(vec![
                Button::Act(Action::Copy),
                Button::Set("wrap"),
                Button::Act(Action::PageDown),
                Button::Set("open_cmd"),
            ])
        );
        assert_eq!(buttons(""), Ok(Vec::new()));
        let takes = "menu_buttons takes up to 9 actions or settings";
        assert_eq!(buttons("a b c d e f g h i j"), Err(takes.to_string()));
        for bad in ["tab_width", "cycle", "menu", "delete_left", "select_down"] {
            let want = format!("menu_buttons: unknown button {bad:?}");
            assert_eq!(buttons(&format!("copy {bad}")), Err(want));
        }
        for name in names() {
            assert!(name.parse::<Action>().is_err(), "{name}");
        }
        for name in button_names() {
            assert!(buttons(&name).is_ok(), "{name}");
        }
    }

    /// cycle takes a list for every setting the prompt takes, those
    /// with fixed values among them; alone, only open_cmd besides.
    #[test]
    fn cycled_verbs() {
        for v in VERBS.iter().filter(|v| v.prompt && !v.values().is_empty()) {
            assert!(v.takes_list(), "{}", v.name);
        }
        let alone: Vec<&str> = cycled()
            .filter(|&n| !verb(n).unwrap().takes_list())
            .collect();
        assert_eq!(alone, ["open_cmd"]);
    }

    /// A row counts from 1; a percentage is of the screen's rows, and
    /// either stops at the last row.
    #[test]
    fn column_ranges() {
        for (arg, want) in [
            ("0", (0, 0)),
            ("4", (0, 4)),
            ("5-10", (4, 6)),
            ("3-3", (2, 1)),
        ] {
            assert_eq!(column_range(arg), Ok(want), "{arg}");
        }
        for bad in ["", "-1", "0-3", "5-4", "a", "1-", "70000"] {
            assert!(column_range(bad).is_err(), "{bad:?}");
        }
        let mut s = Settings::default();
        let v = verb("pin_columns").unwrap();
        for arg in ["0", "4", "5-10"] {
            (v.field.as_ref().unwrap().set)(&mut s, arg).unwrap();
            assert_eq!(v.value(&s), arg);
        }
    }

    #[test]
    fn jump_rows() {
        for (arg, want, rows, above) in [
            ("1", JumpRow::Row(1), 10, 0),
            ("3", JumpRow::Row(3), 10, 2),
            ("30", JumpRow::Row(30), 10, 9),
            ("0%", JumpRow::Percent(0), 10, 0),
            ("50%", JumpRow::Percent(50), 10, 5),
            ("100%", JumpRow::Percent(100), 10, 9),
            ("50%", JumpRow::Percent(50), 0, 0),
        ] {
            assert_eq!(jump_row(arg), Ok(want), "{arg}");
            assert_eq!(want.above(rows), above, "{arg} of {rows}");
        }
        for bad in ["", "0", "-1", "101%", "%", "x"] {
            assert!(jump_row(bad).is_err(), "{bad:?}");
        }
    }

    /// Two or more spaces set the parts apart; a doubled brace is the
    /// brace; `default` is the format with no line.
    #[test]
    fn status_formats() {
        use StatusField::*;
        use StatusPiece::{Field, Text};
        let text = |s: &str| Text(s.to_string());
        assert_eq!(
            status_format(" {name}   {percent}% of {lines}  {{x}}  ")
                .unwrap()
                .0,
            [
                vec![Field(Name)],
                vec![Field(Percent), text("% of "), Field(Lines)],
                vec![text("{x}")],
            ]
        );
        assert_eq!(status_format("default"), status_format(STATUS_FORMAT));
        // A condition holds text and fields, for when it holds and
        // when it does not; inside one, spaces are text.
        assert_eq!(
            status_format("{?end (END)|{line}  of {lines}}  {?files {?next more||}}").unwrap(),
            StatusFormat(vec![
                vec![StatusPiece::If(
                    StatusCond::End,
                    vec![Text("(END)".into())],
                    vec![Field(Line), Text("  of ".into()), Field(Lines)],
                )],
                vec![StatusPiece::If(
                    StatusCond::Files,
                    vec![StatusPiece::If(
                        StatusCond::Next,
                        vec![Text("more|".into())],
                        vec![],
                    )],
                    vec![],
                )],
            ])
        );
        assert_eq!(
            status_format("{?search x}").unwrap(),
            StatusFormat(vec![vec![StatusPiece::If(
                StatusCond::Field(Search),
                vec![Text("x".into())],
                vec![],
            )]])
        );
        for (bad, err) in [
            ("{?end x", "status_format: unpaired {"),
            ("{?end x|y", "status_format: unpaired {"),
            (
                "{?eof x}",
                "status_format: unknown condition \"eof\"; takes end, files, next or a field",
            ),
        ] {
            assert_eq!(status_format(bad), Err(err.to_string()), "{bad:?}");
        }
        for (bad, err) in [
            ("", "status_format takes text with {fields}"),
            ("{name", "status_format: unpaired {"),
            ("name}", "status_format: unpaired }"),
            (
                "{col}",
                "status_format: unknown field \"col\"; takes name, input, line, lines, \
                 percent, search, wrap, mode, view, link or reading",
            ),
        ] {
            assert_eq!(status_format(bad), Err(err.to_string()), "{bad:?}");
        }
    }

    /// The prompt takes every verb but those a running pager cannot
    /// use.
    #[test]
    fn prompt_verbs() {
        let out: Vec<&str> = VERBS.iter().filter(|v| !v.prompt).map(|v| v.name).collect();
        assert_eq!(
            out,
            [
                "clipboard_cmd",
                "edit_cmd",
                "open_link_cmd",
                "less_names",
                "clear_all_shortcuts",
                "open_cmd",
                "squeeze_blank_lines",
                "one_page_rows_below",
                "utf8"
            ]
        );
        assert_eq!(at_prompt().count() + out.len(), VERBS.len());
    }

    /// A flag sets each setting and nothing else; --no- is for yes/no.
    #[test]
    fn flag_verbs() {
        for v in VERBS {
            assert_eq!(v.flag, v.field.is_some(), "{}", v.name);
        }
        let name = |f: &str| flag_verb(f).map(|(v, val)| (v.name, val));
        assert_eq!(name("--wrap"), Some(("wrap", Some("yes"))));
        assert_eq!(name("--no-wrap"), Some(("wrap", Some("no"))));
        assert_eq!(name("--tab-width"), Some(("tab_width", None)));
        assert_eq!(
            name("--one-page-rows-below"),
            Some(("one_page_rows_below", None))
        );
        for f in [
            "--no-tab-width",
            "--wrap_style",
            "--map",
            "--clear-all-shortcuts",
            "--open-cmd",
            "--clipboard-cmd",
            "--edit-cmd",
            "--open-link-cmd",
            "--no-open-cmd",
            "-S",
            "wrap",
        ] {
            assert_eq!(name(f), None, "{f}");
        }
    }
}
