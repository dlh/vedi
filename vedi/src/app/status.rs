//! The status line: a message, a read error, or the input's name and
//! the cursor's line, with the help hint at the right edge.

use crate::app::copy::By;
use crate::app::draw::runes;
use crate::app::help::help_glyphs;
use crate::app::prompt::Prompt;
use crate::app::text_view::At;
use crate::app::views::Role;
use crate::app::{App, Flow, Focus, Kind, STDIN};
use crate::input::action::{Action, Command};
use crate::input::keymap::Scope;
use crate::input::{builtin, setting};
use crate::text::ansi::ViewStyle;
use crate::text::buffer::ReadError;
use crate::text::search::Case;
use crate::view::layout::{self, Layout, Mode as WrapMode, WrapStyle};
use crate::view::screen::{Grid, Region, Terminal};
use crate::view::style::{Element, Style};

/// What a message tells of: something done, or something that could
/// not be.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum Tone {
    Note,
    Error,
}

/// A message on the status line, and what brought it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Said {
    pub(super) tone: Tone,
    pub(super) msg: String,
    pub(super) by: By,
}

/// What the status line shows, the first of these that applies.
enum Row<'a> {
    Prompt(&'a Prompt),
    /// How a page is left, unless something was said under it.
    PageHint,
    /// What was said, after the summary where the two fit.
    Message(Tone, &'a str),
    ReadError(ReadError),
    /// The input's name and the cursor's line.
    Summary,
    /// Nothing, and no row: `status_line no` with nothing to say.
    Hidden,
}

/// Whether the summary row shows `verb`'s value, so cycle needn't say
/// it.
pub(super) fn summarizes(verb: &str) -> bool {
    setting::verb(verb).is_some_and(|v| v.summarized)
}

impl<T: Terminal> App<T> {
    fn row(&self) -> Row<'_> {
        if let Some(p) = self.prompt() {
            return Row::Prompt(p);
        }
        if self.views.role().is_page() && self.status.is_none() {
            return Row::PageHint;
        }
        if let Some(s) = &self.status {
            return Row::Message(s.tone, &s.msg);
        }
        if let Some(e) = self.read_error() {
            return Row::ReadError(e);
        }
        if self.settings.status_line {
            Row::Summary
        } else {
            Row::Hidden
        }
    }

    /// Whether the status line has a row.
    pub fn status_shown(&self) -> bool {
        !matches!(self.row(), Row::Hidden)
    }

    /// Whether the status line's row is still the text's: the line is
    /// hidden but for what the mouse's copy said. Taking the row would
    /// scroll a cursor on it up, and the text from under the next
    /// click of a double or triple click.
    pub(super) fn status_over_text(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s.by == By::Mouse)
            && !self.settings.status_line
            && matches!(self.row(), Row::Message(..))
            && !self.views.role().is_page()
            && self.read_error().is_none()
    }

    /// Puts what a handler said on the status line, where it stays
    /// until the next key, and passes the rest of `flow` on.
    pub(super) fn say(&mut self, flow: Flow) -> Flow {
        self.say_by(flow, By::Key)
    }

    /// `say`, for what `by` brought.
    // Kept out of `handle`, which every event runs: inlined, it grew
    // `handle` and slowed the wheel.
    #[inline(never)]
    pub(super) fn say_by(&mut self, flow: Flow, by: By) -> Flow {
        let (tone, msg) = match flow {
            Flow::Say(m) => (Tone::Note, m),
            Flow::Fail(m) => (Tone::Error, m),
            flow => return flow,
        };
        self.status = Some(Said { tone, msg, by });
        Flow::Continue
    }

    /// Puts what startup could not do on the status line, until the
    /// first key.
    pub fn warn(&mut self, msg: String) {
        self.status = Some(Said {
            tone: Tone::Error,
            msg,
            by: By::Key,
        });
    }

    /// The reader's error, else the first a line read hit.
    fn read_error(&self) -> Option<ReadError> {
        let buf = self.views.text().buf();
        match buf.finished() {
            Some(Err(e)) => Some(e),
            _ => buf.read_error(),
        }
    }

    /// Draws the row on the bottom row, which needs two rows to exist,
    /// unless the line is hidden: in the status style, or plain while a
    /// prompt is open, so the terminal's cursor shows on it, where on
    /// a reverse row it is the row's own color. A message follows the
    /// summary, its words in its tone's colors, and a read error's are
    /// in an error's; the row keeps its video, so nothing else on it
    /// changes. The right edge has a hint, `status_hints`', unless a
    /// page is up, a prompt is open, or it would come within two spaces
    /// of the text. The : prompt's completions follow it, the one
    /// filled in in the status style and on screen; the & prompt has the
    /// lines listed of the text's at the right edge, as the hint is, and the
    /// / prompt which match of how many the line lands on, 0/0 with
    /// none, while the line is not empty. A prompt wider than the screen scrolls to keep the cursor on it, at
    /// the right edge. Returns the cell of an open prompt's cursor.
    pub(super) fn draw_status(&self, g: &mut Grid, at: At) -> Option<(usize, usize)> {
        let (w, h) = (g.width(), g.height());
        let row = self.row();
        if h < 2 || matches!(row, Row::Hidden) {
            return None;
        }
        let prompt = match row {
            Row::Prompt(p) => Some(p),
            _ => None,
        };
        let (st, mark) = if prompt.is_some() {
            (Style::default(), self.theme()[Element::Status])
        } else {
            (self.theme()[Element::Status], Style::default())
        };
        g.fill_row(h - 1, st);
        // A prompt a tap opened keeps its last cells for its ✕.
        let controls = self.tap_cells();
        let w = w - controls;
        self.draw_tap_controls(g, h - 1, mark);
        let line = Region::new(0, w);
        let (text, said) = self.status_text(&row, w, at);
        let text: Vec<char> = text.chars().collect();
        let xs = Layout::default().cells(&text);
        let cur = prompt.map(|p| xs[p.cursor()]);
        let off = cur.map_or(0, |c| scrolled(c, w));
        // The first glyph starting on screen: a wide one cut by the
        // edge leaves its cell blank.
        let first = (0..=text.len())
            .find(|&i| xs[i] >= off && layout::glyph_start(&xs, i))
            .unwrap_or(text.len());
        let mut width =
            xs[first] - off + runes(g, line, xs[first] - off, h - 1, &text[first..], st);
        let cur = cur.map(|c| (c - off, h - 1));
        if let Some((tone, m)) = said {
            let st = match tone {
                Tone::Note => self.theme()[Element::Note],
                Tone::Error => self.theme()[Element::Error],
            };
            let m: Vec<char> = m.chars().collect();
            width += runes(g, line, width, h - 1, &m, st);
        }
        if let Some((ms, at)) = prompt.and_then(Prompt::listing) {
            let ms: Vec<Vec<char>> = ms.iter().map(|m| m.chars().collect()).collect();
            let cells = |m: &[char]| 2 + Layout::default().cells(m)[m.len()];
            // The list starts late enough for the filled match to end on
            // screen.
            let mut first = 0;
            if let Some(at) = at {
                let mut end = width + ms[..=at].iter().map(|m| cells(m)).sum::<usize>();
                while first < at && end > w {
                    end -= cells(&ms[first]);
                    first += 1;
                }
            }
            for (i, m) in ms.iter().enumerate().skip(first) {
                width += 2;
                let ms = if at == Some(i) { mark } else { st };
                width += runes(g, line, width, h - 1, m, ms);
            }
        }
        let rights = prompt.map_or_else(Vec::new, |p| self.search_prompt_right(p));
        // Bound keys may be wide, so the fit is in cells, here and below.
        let right = rights.into_iter().find(|r| width + 2 + cells(r) <= w);
        if let Some(right) = right {
            let at = w - cells(&right);
            let right: Vec<char> = right.chars().collect();
            runes(g, line, at, h - 1, &right, st);
        }
        if self.focus == Focus::Viewing && !self.views.role().is_page() {
            let hints = self.status_hints();
            if let Some(hint) = hints.into_iter().find(|h| width + 2 + cells(h) <= w) {
                let at = w - cells(&hint);
                let hint: Vec<char> = hint.chars().collect();
                runes(g, line, at, h - 1, &hint, st);
            }
        }
        cur
    }

    /// The right-edge hints, longest first; the first that fits shows.
    /// "h help" names the key bound to help. In the built-in configs
    /// they name the keys there, since their notes scroll away, and on a
    /// theme the line that applies it. Over the menu they name its own
    /// keys: the others type there.
    fn status_hints(&self) -> Vec<String> {
        if let Some(hints) = self.menu_hints() {
            return hints;
        }
        let key = |action| {
            self.bindings
                .keymap()
                .find(&Command::of(action), self.views.key_scope())
        };
        let v = &self.views.shown;
        let back = key(Action::ClearSelection).map(|k| match v.highlight() && !v.has_selection() {
            true => format!("{k} clears the search"),
            false => format!("{k} back"),
        });
        let close = key(Action::Quit).map(|k| format!("{k} closes"));
        let steps = match (key(Action::PrevFile), key(Action::NextFile)) {
            (Some(p), Some(n)) => Some(format!("{p} {n} step")),
            _ => None,
        };
        let join = |parts: &[&Option<String>]| -> String {
            let parts: Vec<&str> = parts.iter().filter_map(|p| p.as_deref()).collect();
            parts.join(", ")
        };
        if let Some(c) = self.views.config_file() {
            let b = c.file;
            let apply = (b.kind == builtin::Kind::Theme).then(|| format!(":{} applies", b.line()));
            return vec![
                join(&[&apply, &steps, &back, &close]),
                join(&[&apply, &back, &close]),
                join(&[&back, &close]),
                join(&[&close]),
            ];
        }
        match self.views.role() {
            Role::ConfigIndex => {
                let open = Some("Enter opens".to_string());
                vec![
                    join(&[&open, &back, &close]),
                    join(&[&back, &close]),
                    join(&[&close]),
                ]
            }
            _ => key(Action::Help)
                .map(|k| format!("{k} help"))
                .into_iter()
                .collect(),
        }
    }

    /// What the / ? and & prompts show at the right, longest first:
    /// the search modes not the default, the keys that switch them while
    /// the pattern is empty, then which match of how many, or how many
    /// lines listed of the text's, or why the regex does not compile.
    fn search_prompt_right(&self, p: &Prompt) -> Vec<String> {
        let kind = match self.focus {
            Focus::Prompting(k @ (Kind::Filter | Kind::Search { .. })) => k,
            Focus::Prompting(Kind::Command) | Focus::Viewing => return Vec::new(),
        };
        let found = match kind {
            Kind::Filter => {
                let Some(f) = self.filter.as_ref() else {
                    return Vec::new();
                };
                let total = self.views.text().buf().len();
                match f.error() {
                    Some(_) => Some("bad regex".to_string()),
                    None => Some(format!("{}/{total}", f.listed())),
                }
            }
            _ if p.text().is_empty() => None,
            _ => {
                let v = &self.views.shown;
                match v.matcher().error() {
                    Some(_) => Some("bad regex".to_string()),
                    None => v.count().map(|(at, of)| format!("{at}/{of}")),
                }
            }
        };
        let mut parts = Vec::new();
        // In the order mode_keys names them; not last, as "not regex"
        // would read as a plain-text search.
        match self.settings.search_case {
            Case::Smart => {}
            Case::Sensitive => parts.push("case".to_string()),
            Case::Insensitive => parts.push("nocase".to_string()),
        }
        if self.settings.search_regex {
            parts.push("regex".to_string());
        }
        if p.negated() {
            parts.push("not".to_string());
        }
        let keys = p.text().is_empty().then(|| self.mode_keys(kind)).flatten();
        let mut with_keys = parts.clone();
        with_keys.extend(keys);
        with_keys.extend(found.clone());
        parts.extend(found);
        [with_keys, parts]
            .into_iter()
            .filter(|p| !p.is_empty())
            .map(|p| p.join("  "))
            .collect()
    }

    /// The keys that switch the search modes at the prompt, as bound and
    /// named as help names them;
    /// none when no mode has one.
    fn mode_keys(&self, kind: Kind) -> Option<String> {
        let at = Scope::Prompt(Some(kind.prompt()));
        let cycles = |name: &'static str| {
            move |c: &Command| c.cycle.as_ref().is_some_and(|a| a.verb.name == name)
        };
        let keymap = self.bindings.keymap();
        let keys: Vec<String> = [
            (keymap.find_by(cycles("search_case"), at), "case"),
            (keymap.find_by(cycles("search_regex"), at), "regex"),
            (
                keymap.find_by(|c| c.action == Action::SearchNegate, at),
                "not",
            ),
        ]
        .into_iter()
        .filter_map(|(k, name)| Some(format!("{} {name}", help_glyphs(&k?.to_string()))))
        .collect();
        (!keys.is_empty()).then(|| keys.join(", "))
    }

    /// The row's text, and the message after it.
    fn status_text(&self, row: &Row, width: usize, at: At) -> (String, Option<(Tone, String)>) {
        let said = match row {
            Row::Message(tone, s) => Some((*tone, s.to_string())),
            Row::ReadError(e) => Some((Tone::Error, format!("read error: {e}"))),
            _ => None,
        };
        let text = match row {
            Row::Prompt(p) => p.line(),
            Row::PageHint => self.page_hint(),
            Row::Message(_, s) => self.lead(s, width, at),
            Row::Summary => self.summary(width, at),
            Row::ReadError(_) | Row::Hidden => String::new(),
        };
        (text, said)
    }

    /// What the keys do over a page, after its name. With a search
    /// highlighted it names the key that clears it, which then does
    /// not return, and one that does. Over help it names the keys for
    /// about and the built-in configs.
    fn page_hint(&self) -> String {
        let key = |action| {
            self.bindings
                .keymap()
                .find(&Command::of(action), self.views.key_scope())
        };
        let help = self.views.role() == Role::Help;
        let page = if help { "help" } else { "about" };
        let pages: Vec<String> = [(Action::About, "about"), (Action::Configs, "configs")]
            .into_iter()
            .filter(|_| help)
            .filter_map(|(a, name)| Some(format!("{} {name}, ", key(a)?)))
            .collect();
        // Without the motion, to fit 60 columns.
        let rest = if pages.is_empty() {
            "motion scrolls, / searches, any other key returns".to_string()
        } else {
            format!("/ searches, {}other keys return", pages.concat())
        };
        match (key(Action::ClearSelection), key(Action::Quit)) {
            (Some(clear), Some(quit)) if self.views.shown.highlight() => {
                format!("{page}  {clear} clears the search, {quit} closes")
            }
            _ => format!("{page}  {rest}"),
        }
    }

    /// The summary `said` follows, and the gap between them. Nothing
    /// where the message is alone: with the line hidden, under a page,
    /// over a read error, or on a row too narrow for both.
    fn lead(&self, said: &str, width: usize, at: At) -> String {
        if !self.settings.status_line || self.views.role().is_page() || self.read_error().is_some()
        {
            return String::new();
        }
        let said = cells(said);
        let mut lead = self.summary(width.saturating_sub(said + 2), at);
        lead.push_str("  ");
        if cells(&lead) + said > width {
            return String::new();
        }
        lead
    }

    /// The input's name, which input of several, the line the cursor
    /// is on, the wrap mode and view style, and what is still being
    /// read. In a filter's list: the query, which listed line of how
    /// many, and the text's line it is, named with its input when there
    /// are several. After the line, the search while its highlight is
    /// on: the pattern and which match of how many.
    fn summary(&self, width: usize, at: At) -> String {
        let tail = self.mode_and_reading();
        let search = self.search_part();
        let buf = self.views.numbered();
        // The end row is one past the last line, and no line.
        let past = if at.past { "+1" } else { "" };
        let at = at.line;
        if self.views.role() == Role::List
            && let Some(f) = &self.filter
        {
            let Some(li) = f.line(at) else {
                return format!("{}  0/0  {tail}", f.said());
            };
            let (_, lines) = buf.part(li);
            let mut name = String::new();
            if self.names.len() > 1 {
                name = format!("{} ", self.input_name(li));
            }
            return format!(
                "{}  {}{past}/{}  {name}line {}/{}{search}  {tail}",
                f.said(),
                at + 1,
                f.listed(),
                li - lines.start + 1,
                lines.len()
            );
        }
        let (k, lines) = self.views.counted(at);
        let mut rest = String::new();
        let inputs = match self.views.role().is_config() {
            true => 1,
            false => self.names.len(),
        };
        if inputs > 1 {
            rest = format!(" {}/{inputs}", k + 1);
        }
        rest.push_str(&format!(
            "  line {}{past}/{}{search}  {tail}",
            at - lines.start + 1,
            lines.len()
        ));
        let name = fit(
            &self.input_name(at),
            width.saturating_sub(rest.chars().count()),
        );
        format!("{name}{rest}")
    }

    /// The search, while its highlight is on: the pattern after / or ?
    /// for the direction n goes, and which match of how many.
    fn search_part(&self) -> String {
        let v = &self.views.shown;
        match v.count() {
            Some((at, of)) => format!(
                "  {}  {at}/{of}",
                v.matcher().said(if v.backward() { "?" } else { "/" })
            ),
            None => String::new(),
        }
    }

    /// The wrap mode and view style, and what is still being read.
    fn mode_and_reading(&self) -> String {
        let mut mode = match (self.settings.mode, self.settings.wrap_style) {
            (WrapMode::NoWrap, _) => "nowrap",
            (_, WrapStyle::Word) => "word wrap",
            _ => "wrap",
        }
        .to_string();
        if self.settings.view_style != ViewStyle::Color {
            mode = format!("{mode}  {}", self.settings.view_style);
        }
        // The list follows on its own, not with the text under it.
        let follower = match self.views.role() {
            Role::List => &self.views.shown,
            _ => self.views.text(),
        };
        if self.views.text().buf().finished().is_none() {
            mode.push_str(if follower.following() {
                "  following…"
            } else {
                "  reading…"
            });
        }
        if self.input.reloading().is_some() {
            mode.push_str("  reloading…");
        }
        mode
    }

    /// What the status line calls the input line `at` came from: its
    /// name, or for stdin the window title in effect at that
    /// line, as a shell prompt sets to the directory.
    fn input_name(&self, at: usize) -> String {
        if let Some(c) = self.views.config_file() {
            return c.file.line();
        }
        if self.views.role() == Role::ConfigIndex {
            return "configs".to_string();
        }
        let buf = self.views.text().buf();
        let name = self
            .names
            .get(buf.part_at(at))
            .map_or(STDIN, String::as_str);
        if name == STDIN
            && let Some(title) = buf.line(at).title.clone()
            && !title.is_empty()
        {
            return title.to_string();
        }
        name.to_string()
    }
}

/// The cells a line is scrolled by on a row of `w`, to keep on it the
/// cursor at cell `cur`. At no width the cursor is off screen anyway;
/// the offset must still land on the line.
fn scrolled(cur: usize, w: usize) -> usize {
    (cur + 1).saturating_sub(w.max(1))
}

pub(super) fn cells(s: &str) -> usize {
    let chars: Vec<char> = s.chars().collect();
    Layout::default().cells(&chars)[chars.len()]
}

/// `name` within `width` cells: whole; else its first directory, "…"
/// and as much of its end as fits, a gap in the middle rather than a
/// head cut off, which reads as a parent; else the file name alone, to
/// clip at the edge.
fn fit(name: &str, width: usize) -> String {
    if cells(name) <= width {
        return name.to_string();
    }
    let parts: Vec<&str> = name.split('/').collect();
    for k in 2..parts.len() {
        let s = format!("{}/…/{}", parts[0], parts[k..].join("/"));
        if cells(&s) <= width {
            return s;
        }
    }
    parts[parts.len() - 1].to_string()
}
