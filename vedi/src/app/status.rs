//! The status line: a message, a read error, or the input's name and
//! the cursor's line, with the help hint at the right edge.

use std::fmt::Write as _;

use crate::app::copy::By;
use crate::app::draw::runes;
use crate::app::help::help_glyphs;
use crate::app::index::toggle_cells;
use crate::app::prompt::Prompt;
use crate::app::search::SearchMode;
use crate::app::text_view::At;
use crate::app::views::Role;
use crate::app::{App, Flow, Focus, Kind, Linked, STDIN, link};
use crate::input::action::{Action, Command};
use crate::input::keymap::Scope;
use crate::input::setting::{IndexResults, StatusCond, StatusField, StatusPiece};
use crate::input::{builtin, setting};
use crate::text::ansi::ViewStyle;
use crate::text::buffer::ReadError;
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

/// What a / ? or & prompt shows at its right edge: its text in parts,
/// each with the search mode it names, which a click on it switches.
pub(super) struct Right(Vec<(String, Option<SearchMode>)>);

impl Right {
    /// The groups of parts, two blanks between them.
    fn of(groups: impl IntoIterator<Item = Vec<(String, Option<SearchMode>)>>) -> Right {
        let mut parts = Vec::new();
        for group in groups {
            if !parts.is_empty() {
                parts.push(("  ".to_string(), None));
            }
            parts.extend(group);
        }
        Right(parts)
    }

    fn text(&self) -> String {
        self.0.iter().map(|(text, _)| text.as_str()).collect()
    }

    fn cells(&self) -> usize {
        self.0.iter().map(|(text, _)| cells(text)).sum()
    }

    /// The mode named `x` cells in.
    pub(super) fn mode_at(&self, x: usize) -> Option<SearchMode> {
        let mut end = 0;
        let (_, mode) = self.0.iter().find(|(text, _)| {
            end += cells(text);
            x < end
        })?;
        *mode
    }
}

/// Whether the summary row shows `verb`'s value, so cycle needn't say
/// it.
pub(super) fn summarizes(verb: &str) -> bool {
    setting::verb(verb).is_some_and(|v| v.summarized)
}

/// The input's name in a summary being written: fitted once the rest
/// is known, it stands for itself until then.
const NAME: char = '\0';
/// Stands in the summary for the link's address, until the room for it is
/// known.
const LINK: char = '\x01';

/// What the fields of a status_format show.
struct Shown<'a> {
    /// The cursor's line in its input, from 1, and `+1` past the end.
    line: usize,
    past: &'a str,
    lines: usize,
    /// Which input, from 0, of how many.
    input: usize,
    inputs: usize,
    search: &'a str,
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
        if tone == Tone::Error && self.settings.bell {
            self.screen.terminal_mut().write_raw(b"\x07");
        }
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

    /// The reader's error, else the first a line read hit: in the text,
    /// or in the view shown, since a list reads the text's bytes itself.
    pub(super) fn read_error(&self) -> Option<ReadError> {
        let buf = self.views.text().buf();
        match buf.finished() {
            Some(Err(e)) => Some(e),
            _ => buf
                .read_error()
                .or_else(|| self.views.shown.buf().read_error()),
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
        // The row's last cells are its controls': a prompt's mode
        // buttons and its ✕, or the index's buttons.
        let toggles = self.index_toggles();
        let controls = self.tap_cells() + toggle_cells(&toggles);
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
        if let Some((at, right)) = prompt.and_then(|p| self.prompt_right(p, w, width)) {
            // A click finds the words by the line's cells alone.
            debug_assert_eq!(prompt.map(|p| line_cells(p, w)), Some(width));
            let text: Vec<char> = right.text().chars().collect();
            runes(g, line, at, h - 1, &text, st);
        }
        if self.focus == Focus::Viewing && !self.views.role().is_page() {
            let hints = self.status_hints(!toggles.is_empty());
            // A blank more before the index's buttons, which start
            // with one: two tell the hint from them.
            let gap = usize::from(!toggles.is_empty());
            // Bound keys may be wide, so the fit is in cells.
            let fits = |h: &String| width + 2 + cells(h) + gap <= w;
            if let Some(hint) = hints.into_iter().find(fits) {
                let at = w - gap - cells(&hint);
                let hint: Vec<char> = hint.chars().collect();
                runes(g, line, at, h - 1, &hint, st);
            }
        }
        self.draw_index_toggles(g, h - 1, &toggles, (mark, st));
        cur
    }

    /// The right-edge hints, longest first; the first that fits shows.
    /// "h help" names the key bound to help. In the built-in configs
    /// and the index they name the keys there, since the configs'
    /// notes scroll away, on a theme the line that applies it, and on a
    /// link the keys that open and copy it. Over
    /// the menu they name its own keys: the others type there. Beside
    /// the index's `buttons` they name the filter's alone.
    fn status_hints(&self, buttons: bool) -> Vec<String> {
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
        let steps = match (key(Action::PrevSection), key(Action::NextSection)) {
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
            // Beside its buttons, the one key nothing else names: the
            // rest would crowd the row.
            Role::Index if buttons => {
                let filters = key(Action::Filter).map(|k| format!("{k} filters"));
                filters.into_iter().collect()
            }
            role @ (Role::ConfigIndex | Role::Index) => {
                let open = match role {
                    Role::Index => "Enter goes there",
                    _ => "Enter opens",
                };
                let open = Some(open.to_string());
                let filters = (role == Role::Index)
                    .then(|| key(Action::Filter))
                    .flatten()
                    .map(|k| format!("{k} filters"));
                vec![
                    join(&[&open, &filters, &back, &close]),
                    join(&[&open, &back, &close]),
                    join(&[&back, &close]),
                    join(&[&close]),
                ]
            }
            _ => {
                // On a link, the keys that work on it first: a link within
                // the docs has no address to copy, and not every other
                // is opened.
                let open = |verb: &str| key(Action::OpenLink).map(|k| format!("{k} {verb}"));
                let (opens, copies) = match &self.link_drawn {
                    None => (None, None),
                    Some(Linked::Docs(..)) => (open("opens"), None),
                    Some(Linked::Url(url)) => {
                        let opens = match self.url_action(url) {
                            Ok(super::UrlAction::Open(_)) => open("opens"),
                            Ok(super::UrlAction::Preview) => open("previews"),
                            Err(_) => None,
                        };
                        (opens, key(Action::CopyLink))
                    }
                };
                let copies = copies.map(|k| format!("{k} copies"));
                let help = key(Action::Help).map(|k| format!("{k} help"));
                let link = join(&[&opens, &copies]);
                [link, help.unwrap_or_default()]
                    .into_iter()
                    .filter(|h| !h.is_empty())
                    .collect()
            }
        }
    }

    /// What the open / ? or & prompt found: which match of how many,
    /// how many lines listed of the text's, or that the regex does not
    /// compile; or that the search is under way. Nothing for an empty
    /// / or ? line.
    pub(super) fn prompt_found(&self, p: &Prompt) -> Option<String> {
        match self.focus {
            Focus::Prompting(Kind::Filter) if self.views.role() == Role::Index => {
                let (m, shown, every) = self.views.index()?.narrowed();
                match m.error() {
                    Some(_) => Some("bad regex".to_string()),
                    None => Some(format!("{shown}/{every}")),
                }
            }
            Focus::Prompting(Kind::Filter) => {
                let f = self.filter.as_ref()?;
                let total = self.views.text().buf().len();
                match f.error() {
                    Some(_) => Some("bad regex".to_string()),
                    None => Some(format!("{}/{total}", f.listed())),
                }
            }
            Focus::Prompting(Kind::Search { .. })
                if !p.text().is_empty() && self.settings.search_as_typed =>
            {
                let v = &self.views.shown;
                match v.matcher().error() {
                    _ if v.searching() => Some("searching…".to_string()),
                    Some(_) => Some("bad regex".to_string()),
                    None => v.count().map(|(at, of)| format!("{at}/{of}")),
                }
            }
            _ => None,
        }
    }

    /// What the open prompt shows at the right of its row's `w` cells,
    /// `width` of them its line's, and the cell that starts at: the
    /// longest of `search_prompt_right`'s to fit.
    pub(super) fn prompt_right(
        &self,
        p: &Prompt,
        w: usize,
        width: usize,
    ) -> Option<(usize, Right)> {
        let rights = self.search_prompt_right(p);
        // Bound keys may be wide, so the fit is in cells.
        let right = rights.into_iter().find(|r| width + 2 + r.cells() <= w)?;
        Some((w - right.cells(), right))
    }

    /// What the / ? and & prompts show at the right, longest first:
    /// the search modes not the default, the keys that switch them while
    /// the pattern is empty, then which match of how many, or how many
    /// lines listed of the text's, or why the regex does not compile;
    /// then without the keys, then that last alone.
    fn search_prompt_right(&self, p: &Prompt) -> Vec<Right> {
        let kind = match self.focus {
            Focus::Prompting(k @ (Kind::Filter | Kind::Search { .. })) => k,
            Focus::Prompting(Kind::Command) | Focus::Viewing => return Vec::new(),
        };
        let found = self.prompt_found(p);
        let found = found.map(|f| vec![(f, None)]);
        let modes: Vec<Vec<(String, Option<SearchMode>)>> = (SearchMode::ALL.into_iter())
            .filter_map(|mode| {
                let (word, on) = mode.state(&self.settings, p.negated());
                on.then(|| vec![(word.to_string(), Some(mode))])
            })
            .collect();
        // Their buttons say them and their keys, on a screen with room
        // for those.
        if self.mode_cells() > 0 {
            return found.map(|f| Right::of([f])).into_iter().collect();
        }
        let keys = match p.text().is_empty() {
            true => self.mode_keys(kind),
            false => Vec::new(),
        };
        let right = |keys: &[(String, SearchMode)]| {
            // The keys, a comma between them.
            let mut named = Vec::new();
            for (key, mode) in keys {
                if !named.is_empty() {
                    named.push((", ".to_string(), None));
                }
                named.push((key.clone(), Some(*mode)));
            }
            let keys = (!named.is_empty()).then_some(named);
            Right::of(modes.iter().cloned().chain(keys).chain(found.clone()))
        };
        // Last, what was found alone: it outranks the modes' names.
        let bare = Right::of(found.clone());
        [right(&keys), right(&[]), bare]
            .into_iter()
            .filter(|r| !r.0.is_empty())
            .collect()
    }

    /// The key that switches each search mode at the prompt, as bound
    /// and named as help names it, in `SearchMode::ALL`'s order.
    pub(super) fn mode_key_names(&self, kind: Kind) -> [Option<String>; 3] {
        let at = Scope::Prompt(Some(kind.prompt()));
        let keymap = self.bindings.keymap();
        SearchMode::ALL.map(|mode| {
            let key = keymap.find_by(|c| mode.switched_by(c), at)?;
            Some(help_glyphs(&key.to_string()))
        })
    }

    /// Those keys, each before its mode's name, with its mode; none
    /// when no mode has one.
    fn mode_keys(&self, kind: Kind) -> Vec<(String, SearchMode)> {
        (self.mode_key_names(kind).into_iter().zip(SearchMode::ALL))
            .filter_map(|(key, mode)| Some((format!("{} {}", key?, mode.name()), mode)))
            .collect()
    }

    /// The row's text, and the message after it.
    fn status_text(&self, row: &Row, width: usize, at: At) -> (String, Option<(Tone, String)>) {
        // A message may name a file.
        let charset = self.settings.charset();
        let said = match row {
            Row::Message(tone, s) => Some((*tone, charset.spelled(s).into_owned())),
            Row::ReadError(e) => Some((
                Tone::Error,
                charset.spelled(&format!("read error: {e}")).into_owned(),
            )),
            _ => None,
        };
        let text = match row {
            Row::Prompt(p) => p.line(),
            Row::PageHint => self.page_hint(),
            Row::Message(..) => self.lead(&said.as_ref().expect("a message").1, width, at),
            Row::Summary => self.summary(width, at),
            Row::ReadError(_) | Row::Hidden => String::new(),
        };
        (text, said)
    }

    /// What the keys do over a page, after its name. With a search
    /// highlighted it names the key that clears it, which then does
    /// not return, and one that does. It names the key for the docs, and
    /// over help those for about and the built-in configs.
    fn page_hint(&self) -> String {
        let key = |action| {
            self.bindings
                .keymap()
                .find(&Command::of(action), self.views.key_scope())
        };
        let help = self.views.role() == Role::Help;
        let page = if help { "help" } else { "about" };
        let from_help = [(Action::About, "about"), (Action::Configs, "configs")];
        let pages: String = (from_help.into_iter().filter(|_| help))
            .chain([(Action::Docs, "docs")])
            .filter_map(|(a, name)| Some(format!("{} {name}, ", key(a)?)))
            .collect();
        let (leaves, others) = match self.about_only {
            true => ("quits", "quit"),
            false => ("returns", "return"),
        };
        // Without the motion, and "others" for the other keys, to fit 60
        // columns.
        let rest = if pages.is_empty() {
            format!("motion scrolls, / searches, any other key {leaves}")
        } else {
            format!("/ searches, {pages}others {others}")
        };
        match (key(Action::ClearSelection), key(Action::Quit)) {
            (Some(clear), Some(quit)) if self.views.shown.highlight() => {
                let closes = if self.about_only { "quits" } else { "closes" };
                format!("{page}  {clear} clears the search, {quit} {closes}")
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
        let search = self.search_part();
        // The end row is one past the last line, and no line.
        let past = if at.past { "+1" } else { "" };
        let at = at.line;
        if self.views.role() == Role::List
            && let Some(f) = &self.filter
        {
            let tail = self.mode_tail();
            let Some(li) = f.line(at) else {
                let wait = if self.waits() { "  searching…" } else { "" };
                return format!("{}  0/0{wait}  {tail}", f.said());
            };
            let (_, lines) = self.counted(li);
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
        let inputs = match self.views.role().is_own_text() {
            true => 1,
            false => self.names.len(),
        };
        let line = at - lines.start + 1;
        // Written in place: this runs for every draw.
        let mut out = String::with_capacity(width);
        let mut names = 0;
        let shown = Shown {
            line,
            past,
            lines: lines.len(),
            input: k,
            inputs,
            search: search.trim_start(),
        };
        for part in &self.settings.status_format.0 {
            let start = out.len();
            if start > 0 {
                out.push_str("  ");
            }
            let body = out.len();
            if !self.push_pieces(part, &shown, &mut out, &mut names) {
                out.truncate(start);
                continue;
            }
            // A field that shows nothing may leave a blank at an end.
            let kept = out[body..].trim();
            if kept.len() != out.len() - body {
                let kept = kept.to_string();
                out.truncate(body);
                out.push_str(&kept);
            }
        }
        let input_name = self.input_name(at);
        // The link has the room before the name, but for the least of
        // the name there is: the name can be read elsewhere, and where a
        // link leads cannot.
        if let Some(Linked::Docs(_, to) | Linked::Url(to)) = &self.link_drawn
            && out.contains(LINK)
        {
            let least = names * fit(&input_name, 0).chars().count();
            let rest = out.chars().filter(|&c| c != LINK && c != NAME).count();
            let room = width.saturating_sub(rest + least);
            out = out.replace(LINK, &link::shown(to, room));
        }
        let name = fit(
            &input_name,
            width.saturating_sub(out.chars().count() - names),
        );
        match out.strip_prefix(NAME) {
            Some(rest) if names == 1 => name + rest,
            _ => out.replace(NAME, &name),
        }
    }

    /// Writes `pieces` to `out`, counting the names in `names`. False
    /// when they have fields or conditions and all showed nothing.
    fn push_pieces(
        &self,
        pieces: &[StatusPiece],
        s: &Shown,
        out: &mut String,
        names: &mut usize,
    ) -> bool {
        let (mut fields, mut shown) = (false, false);
        for piece in pieces {
            let before = out.len();
            match piece {
                StatusPiece::Text(t) => {
                    out.push_str(t);
                    continue;
                }
                StatusPiece::Field(f) => self.push_field(*f, s, out, names),
                StatusPiece::If(cond, then, otherwise) => {
                    let holds = match cond {
                        // A file is all read once the next has begun.
                        StatusCond::End => {
                            let b = self.views.shown.buf();
                            let read = b.finished().is_some() || s.input + 1 < b.parts().len();
                            s.line == s.lines && read
                        }
                        StatusCond::Files => s.inputs > 1,
                        StatusCond::Next => s.input + 1 < s.inputs,
                        StatusCond::Field(f) => {
                            let had = *names;
                            self.push_field(*f, s, out, names);
                            let holds = out.len() > before;
                            out.truncate(before);
                            *names = had;
                            holds
                        }
                    };
                    let branch = if holds { then } else { otherwise };
                    self.push_pieces(branch, s, out, names);
                }
            }
            fields = true;
            shown |= out.len() > before;
        }
        shown || !fields
    }

    /// Writes what `f` shows.
    fn push_field(&self, f: StatusField, s: &Shown, out: &mut String, names: &mut usize) {
        let _ = match f {
            StatusField::Name => {
                *names += 1;
                out.push(NAME);
                Ok(())
            }
            StatusField::Input if s.inputs > 1 => write!(out, "{}/{}", s.input + 1, s.inputs),
            StatusField::Input => Ok(()),
            StatusField::Line => write!(out, "{}{}", s.line, s.past),
            StatusField::Lines => write!(out, "{}", s.lines),
            StatusField::Percent => {
                write!(out, "{}", (s.line * 100 / s.lines.max(1)).min(100))
            }
            StatusField::Search => {
                out.push_str(s.search);
                Ok(())
            }
            StatusField::Wrap => {
                out.push_str(self.wrap_mode());
                Ok(())
            }
            StatusField::Mode => {
                let v = &self.views.shown;
                let extends = self.settings.extend_selection && v.anchored();
                out.push_str(match (v.in_block(), v.selecting() || extends) {
                    (true, _) => "block",
                    (_, true) => "select",
                    _ => "",
                });
                Ok(())
            }
            StatusField::View => {
                self.push_view(out);
                Ok(())
            }
            StatusField::Link => {
                self.push_link(out);
                Ok(())
            }
            StatusField::Reading => {
                self.push_reading(out);
                Ok(())
            }
        };
    }

    /// The search, while its highlight is on: the pattern after / or ?
    /// for the direction n goes, and which match of how many, once
    /// they are counted; or that a search is under way.
    fn search_part(&self) -> String {
        let v = &self.views.shown;
        if v.searching() || self.waits() {
            return "  searching…".to_string();
        }
        if !v.counts() {
            return String::new();
        }
        let said = v.matcher().said(if v.backward() { "?" } else { "/" });
        match v.count() {
            Some((at, of)) => format!("  {said}  {at}/{of}"),
            None => format!("  {said}"),
        }
    }

    /// The wrap mode, the view style and what is still being read, two
    /// spaces between them.
    fn mode_tail(&self) -> String {
        let mut tail = self.wrap_mode().to_string();
        for push in [Self::push_view, Self::push_reading] {
            let at = tail.len();
            tail.push_str("  ");
            push(self, &mut tail);
            if tail.len() == at + 2 {
                tail.truncate(at);
            }
        }
        tail
    }

    fn wrap_mode(&self) -> &'static str {
        match (self.settings.mode, self.settings.wrap_style) {
            (WrapMode::NoWrap, _) => "nowrap",
            (_, WrapStyle::Word) => "word wrap",
            _ => "wrap",
        }
    }

    /// Adds where the link under the cursor leads: what `open_link` would
    /// open is seen before it is.
    fn push_link(&self, out: &mut String) {
        if self.link_drawn.is_some() {
            out.push(LINK);
        }
    }

    /// Adds the view style, unless color.
    fn push_view(&self, out: &mut String) {
        if self.settings.view_style != ViewStyle::Color {
            let _ = write!(out, "{}", self.settings.view_style);
        }
    }

    /// What the status line says while the text is still being read.
    pub(super) fn reading(&self) -> Option<&'static str> {
        // The list follows on its own, not with the text under it.
        let follower = match self.views.role() {
            Role::List => &self.views.shown,
            _ => self.views.text(),
        };
        let unread = self.views.text().buf().finished().is_none();
        unread.then(|| {
            if follower.following() {
                "following…"
            } else {
                "reading…"
            }
        })
    }

    /// Adds what is still being read, if anything is.
    fn push_reading(&self, out: &mut String) {
        let from = out.len();
        if let Some(reading) = self.reading() {
            out.push_str(reading);
        }
        if self.input.reloading().is_some() {
            if out.len() > from {
                out.push_str("  ");
            }
            out.push_str("reloading…");
        }
    }

    /// What the status line calls the input line `at` came from: its
    /// name, or for stdin the window title in effect at that
    /// line, as a shell prompt sets to the directory. Spelled as the
    /// charset needs, as the text is.
    fn input_name(&self, at: usize) -> String {
        let name = self.unspelled_name(at);
        self.settings.charset().spelled(&name).into_owned()
    }

    fn unspelled_name(&self, at: usize) -> String {
        if let Some(c) = self.views.config_file() {
            return c.file.line();
        }
        match self.views.role() {
            Role::ConfigIndex => return "configs".to_string(),
            Role::Index => {
                let narrowed =
                    (self.views.index().map(|f| f.narrowed().0)).filter(|m| !m.is_empty());
                // Said here only with no button to say it.
                let index = match self.index_results() {
                    _ if self.index_shows("index_results") => "index",
                    // What is said is the setting's value, or has the
                    // room.
                    _ if self.status.is_some() => "index",
                    IndexResults::All => "index",
                    IndexResults::Matches => "index  matches",
                    IndexResults::NoMatches => "index  no matches",
                };
                return match narrowed {
                    Some(m) => format!("{index}  {}", m.said("&")),
                    None => index.to_string(),
                };
            }
            _ => {}
        }
        let buf = self.views.text().buf();
        let part = match self.numbers_were() {
            Some(was) => was.part(at).0,
            None => buf.part_at(at),
        };
        let name = self.names.get(part).map_or(STDIN, String::as_str);
        if name == STDIN
            && let Some(title) = buf.line(at).title.clone()
            && !title.is_empty()
        {
            return title.to_string();
        }
        name.to_string()
    }
}

/// The cells `p`'s line takes of a row of `w`, scrolled to keep its
/// cursor on the row.
pub(super) fn line_cells(p: &Prompt, w: usize) -> usize {
    let line: Vec<char> = p.line().chars().collect();
    let xs = Layout::default().cells(&line);
    xs[line.len()] - scrolled(xs[p.cursor()], w)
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
    let chars: Vec<char> = name.chars().collect();
    let xs = Layout::default().cells(&chars);
    let whole = xs[chars.len()];
    if whole <= width {
        return name.to_string();
    }
    let parts: Vec<&str> = name.split('/').collect();
    let last = parts[parts.len() - 1].to_string();
    // No end to shorten to: a title without a / is not measured again.
    if parts.len() < 3 {
        return last;
    }
    let head = format!("{}/…/", parts[0]);
    let Some(room) = width.checked_sub(cells(&head)) else {
        return last;
    };
    // Each part after the first and the char it starts at: an end is
    // measured by where it starts in the whole name, not built and
    // measured for each part. A title can have a million of them.
    let slashes = (0..chars.len()).filter(|&i| chars[i] == '/');
    let mut ends = (1..).zip(slashes.map(|i| i + 1)).skip(1);
    let end = |k: usize| format!("{head}{}", parts[k..].join("/"));
    // A tab is as wide as where it starts, so an end with one is built
    // and measured. A title has none, and a file's name is short.
    let tabbed = name.contains('\t');
    let fits = |&(k, start): &(usize, usize)| match tabbed {
        true => cells(&end(k)) <= width,
        false => whole - xs[start] <= room,
    };
    ends.find(fits).map_or(last, |(k, _)| end(k))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `fit` as it reads: each end built and measured.
    fn fit_plainly(name: &str, width: usize) -> String {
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

    #[test]
    fn fits_as_plainly() {
        for name in [
            "a/bb/ccc/dddd.txt",
            "/usr/share/doc/vedi/README.md",
            "~/日本/語e\u{301}/x/\u{301}y/z.txt",
            "a//b///c/",
            "a/b\tc/d\te/f",
            "\u{202e}a/b/\u{2066}c/d",
            "plain",
            "",
        ] {
            for width in 0..40 {
                assert_eq!(
                    fit(name, width),
                    fit_plainly(name, width),
                    "{name:?} {width}"
                );
            }
        }
    }

    // A title of a million parts is fitted in one pass over it.
    #[test]
    fn fits_many_parts() {
        let name = "ab/".repeat(1 << 20);
        assert_eq!(fit(&name, 12), "ab/…/ab/ab/");
    }
}
