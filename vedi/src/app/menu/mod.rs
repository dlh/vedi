//! The menu: a sheet over the bottom text rows, for a screen with no
//! keys at hand. A press on the status line, of button 3 or held long
//! on the text opens it, as `menu` does, on a home screen of a few
//! buttons; More… there lists everything a key would run, and typing
//! filters that list. A press picks a button or a row: the menu closes
//! and the action runs, but a row's setting steps in place.
//!
//! - `Menu` holds what is pointed at, scrolled to, typed and pressed.
//!   Its `key` and `mouse` return an `Outcome`; it runs nothing itself.
//! - `rows` names the buttons and the list's rows; `draw` paints them.
//! - `App` tells it the `Room` it has and what its labels read from,
//!   runs each `Outcome`, and keeps the mouse button's state.

mod draw;
mod rows;

use std::ops::Range;

use crate::app::event::{Mouse, MouseKind};
use crate::app::mouse::{Down, Hold, scrolled};
use crate::app::prompt::{Edit, Prompt};
use crate::app::scrollbar::Span;
use crate::app::{App, Flow, Focus};
use crate::input::action::{Action, AtPrompt, Command};
use crate::input::key::{Key, KeyCode, Mods};
use crate::input::keymap::{Keymap, Reserved, Scope};
use crate::input::setting::{Button, Settings};
use crate::view::screen::{Grid, Terminal};
use crate::view::style::{Style, Theme};
use rows::{HOME_COLS, Item, Pick, items};

/// The most rows the list shows, on however tall a screen: more would
/// cover the text for rows a scroll reaches.
const LIST_ROWS: usize = 12;

/// The text rows tall buttons leave in sight, at the least: on fewer
/// the buttons are a row each, to leave more to read.
const TALL_LEAVES: usize = 4;

/// How far one wheel tick scrolls the list.
const WHEEL_ROWS: isize = 3;

/// The rule's cells from the right edge that close the menu: the ✕ and
/// a finger's width about it.
const CLOSE_CELLS: usize = 7;

/// The list's way back to the home screen, at the rule's left edge.
const BACK: &str = "‹ Back";

/// The rule's cells from the left edge that go back: `BACK` and a
/// finger's width after it.
const BACK_CELLS: usize = 8;

/// The screen the menu is laid out on.
#[derive(Copy, Clone)]
pub(super) struct Room {
    cols: usize,
    /// Whether a list that does not fit has a scrollbar.
    bar: bool,
    /// The row after the menu's last: the text's rows, less one where
    /// the status line is hidden. A message there takes that row and
    /// gives it back, and the menu stays put under a finger.
    bottom: usize,
    /// The home screen's rows of buttons, and the most characters a
    /// label of theirs has.
    home: (usize, usize),
}

impl Room {
    /// The list's rule's screen row and the item rows under it, at most
    /// half the room and `LIST_ROWS`, however few rows are listed;
    /// `None` without room for two rows.
    fn list(self) -> Option<(usize, Range<usize>)> {
        if self.bottom < 2 {
            return None;
        }
        let n = (self.bottom / 2).min(LIST_ROWS).min(items().count());
        let rule = self.bottom.checked_sub(n + 1)?;
        Some((rule, rule + 1..self.bottom))
    }

    /// The list's item rows, one where it has no room.
    fn page(self) -> usize {
        self.list().map_or(1, |(_, rows)| rows.len())
    }

    /// Where the home screen fits: with tall buttons, a blank row and a
    /// rule under them, or else the rule and a row to a row of buttons.
    /// `None` with no buttons, on a screen too short, or too narrow for
    /// the widest label in half of it, a setting's with its value: that
    /// one gets the list at once. A label wider than half of `HOME_COLS` is cut
    /// there, and counts as that wide.
    fn home(self) -> Option<Home> {
        let (rows, widest) = self.home;
        let cols = self.cols.min(HOME_COLS);
        if rows == 0 || cols / 2 < widest.min(HOME_COLS / 2 - 2) + 2 {
            return None;
        }
        let at = |sheet: usize, tall: usize| {
            let rule = self
                .bottom
                .checked_sub(sheet)
                .filter(|&rule| tall == 1 || rule >= TALL_LEAVES)?;
            Some(Home {
                rule,
                rows,
                tall,
                bottom: self.bottom,
                cols,
            })
        };
        at(rows * 2 + 3, 2).or_else(|| at(rows + 1, 1))
    }
}

/// What the menu reads of the app, for one call.
pub(super) struct Ctx<'a> {
    room: Room,
    settings: &'a Settings,
    /// The status line's report of the cursor's input's `open_cmd`.
    open_cmd: String,
    theme: Theme,
    keymap: &'a Keymap,
    /// Where the keys named beside the rows are bound.
    scope: Scope,
}

/// What a key or a pick leaves the app to do.
pub(super) enum Outcome {
    Stay,
    Close,
    /// Close the menu, then run the command as its key does.
    Run(Command),
    /// Run the command and leave the menu open: a setting's step.
    Step(Command),
    /// Scroll the text by this many half pages of the rows in sight
    /// above the menu, and leave it open.
    Page(isize),
    /// Close the menu and open the : prompt on this, where the view
    /// has marks.
    Prompt(&'static str),
}

#[derive(Default)]
pub(super) struct Menu {
    /// More… was picked: the list shows with nothing typed too.
    more: bool,
    /// The home screen's cells, two to a row; `None` for an empty one.
    cells: Vec<Option<Pick>>,
    /// The pointed home button, once a key has pointed at one.
    button: Option<usize>,
    /// The first row shown.
    top: usize,
    /// The pointed row, never a heading.
    at: usize,
    /// The rows last drawn.
    shown: usize,
    /// What the button is down on.
    hold: Hold<Target>,
    /// The screen row the button was last on, since a press on the
    /// list's rows: motion scrolls them.
    grab: Option<usize>,
    /// The scrollbar, since a press on it: the track row pressed, and
    /// the list's first row and span then.
    bar: Option<(usize, f64, Span)>,
    /// What was typed, on a line edited as a prompt's is.
    line: Prompt,
    /// The rows listed: all, or those `query` is in as it was typed,
    /// under their headings. A setting stepped since keeps its row.
    rows: Vec<Item>,
}

/// What a cell of the menu is.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Target {
    Button(usize),
    /// A row that runs, by its place in the rows listed.
    Row(usize),
    /// The rule's ✕.
    Close,
    Back,
    Bar,
    /// The menu, where a press does nothing: a heading, the rule.
    Dead,
    /// Not the menu.
    Off,
}

/// The first of `rows` to show of `shown`, from `top`, for the pointer
/// `at` to be among them, under its heading where that is the row
/// above.
fn settled(rows: &[Item], top: usize, at: usize, shown: usize) -> usize {
    let top = top.clamp((at + 1).saturating_sub(shown), at);
    let headed = top == at && shown > 1 && at > 0;
    match headed && !rows[at - 1].runs() {
        true => top - 1,
        false => top,
    }
}

/// Where the home screen is drawn.
#[derive(Copy, Clone)]
struct Home {
    /// The rule's screen row.
    rule: usize,
    /// The rows of buttons.
    rows: usize,
    /// The screen rows a row of buttons takes: two, the label's and a
    /// blank one above it, or one where the screen is short.
    tall: usize,
    /// The row after the sheet.
    bottom: usize,
    /// The columns the buttons take, from the left edge.
    cols: usize,
}

impl Home {
    /// The button's cell at (`x`, `y`): any cell of its rows in its
    /// half of the buttons' columns.
    fn button(self, x: usize, y: usize) -> Option<usize> {
        let row = y.checked_sub(self.rule + 1)? / self.tall;
        (row < self.rows && x < self.cols).then_some(row * 2 + usize::from(x >= self.cols / 2))
    }

    /// The screen column and row of button `i`'s label, `cells` wide:
    /// centered in its half, which shows how wide the button is.
    fn label(self, i: usize, cells: usize) -> (usize, usize) {
        let y = self.rule + (i / 2 + 1) * self.tall;
        let w = self.cols;
        let (left, half) = match i.is_multiple_of(2) {
            true => (0, w / 2),
            false => (w / 2, w - w / 2),
        };
        (left + half.saturating_sub(cells) / 2, y)
    }
}

impl Menu {
    /// The menu as it opens, on its home screen where that fits;
    /// `None` without room for it: unseen, it would still take the
    /// keys.
    fn open(room: Room, buttons: &[Button]) -> Option<Menu> {
        room.list()?;
        let mut menu = Menu {
            cells: rows::home(buttons),
            ..Menu::default()
        };
        menu.list(items().collect());
        Some(menu)
    }

    /// What was typed.
    fn query(&self) -> String {
        self.line.text()
    }

    /// Lists `rows`, pointing at the first that runs.
    fn list(&mut self, rows: Vec<Item>) {
        self.at = rows.iter().position(|i| i.runs()).unwrap_or(0);
        // As new, so `settle` shows the pointer: one row would be its
        // heading.
        (self.top, self.shown) = (0, 0);
        // A press on the rows that were is on none of these.
        self.hold.let_go();
        (self.grab, self.bar) = (None, None);
        self.rows = rows;
    }

    /// Where the home screen is, while it is what the menu shows:
    /// before More… and with nothing typed.
    fn home(&self, room: Room) -> Option<Home> {
        (!self.more && self.query().is_empty())
            .then(|| room.home())
            .flatten()
    }

    /// The list's scrollbar, where it has one: its column, its rows
    /// and the share of the list they show. A list that fits has none,
    /// nor one of a single row.
    fn scrollbar(&self, room: Room) -> Option<(usize, Range<usize>, Span)> {
        let (_, rows) = room.list()?;
        let (count, len) = (self.rows.len(), rows.len());
        let fits = self.home(room).is_some() || count <= len;
        if !room.bar || fits || len < 2 || room.cols < 2 {
            return None;
        }
        let span = Span {
            start: self.top as f64,
            end: (self.top + len).min(count) as f64,
            total: count as f64,
        };
        Some((room.cols - 1, rows, span))
    }

    /// Whether the list has a way back: the home screen fits.
    fn back(&self, room: Room) -> bool {
        self.home(room).is_none() && room.home().is_some()
    }

    /// Shows the home screen, with nothing typed.
    fn go_home(&mut self) {
        self.more = false;
        self.line.open(' ');
        self.list(items().collect());
    }

    /// Scrolls the list for `room`, before it is drawn there. Fewer
    /// rows than last drawn keep a pointer that was on them; one the
    /// wheel scrolled away stays away.
    fn settle(&mut self, room: Room) {
        if self.home(room).is_some() {
            return;
        }
        let (len, count) = (room.page(), self.rows.len());
        if self.shown == 0 && count > 0 {
            self.top = settled(&self.rows, self.top, self.at, len);
        } else if len < self.shown && (self.top..self.top + self.shown).contains(&self.at) {
            self.top = self.top.max((self.at + 1).saturating_sub(len));
        }
        self.shown = len;
        self.top = self.top.min(count.saturating_sub(len));
    }

    /// Moves the pointer `by` rows, clamped, past a heading to the row
    /// beyond it, or back from one with none beyond, and scrolls it
    /// into view.
    fn point(&mut self, room: Room, by: isize) {
        let all = &self.rows;
        if all.is_empty() {
            return;
        }
        let to = (self.at.saturating_add_signed(by)).min(all.len().saturating_sub(1));
        let beyond = |up: bool| match up {
            true => (0..=to).rev().find(|&i| all[i].runs()),
            false => (to..all.len()).find(|&i| all[i].runs()),
        };
        let Some(at) = beyond(by < 0).or_else(|| beyond(by >= 0)) else {
            return;
        };
        self.top = settled(all, self.top, at, room.page());
        self.at = at;
    }

    /// Tab: points at the next button or row that runs, the first
    /// after the last; `back`, as with Shift, at the one before,
    /// the last before the first. On the home screen the first Tab
    /// points at the first button, or the last.
    fn tab(&mut self, room: Room, back: bool) {
        if self.home(room).is_some() {
            let n = self.cells.len();
            let mut i = match (self.button, back) {
                (None, false) => 0,
                (None, true) => n - 1,
                (Some(i), false) => (i + 1) % n,
                (Some(i), true) => (i + n - 1) % n,
            };
            // Past the empty cell, which is neither first nor last.
            if self.cells[i].is_none() {
                i = if back { i - 1 } else { i + 1 };
            }
            self.button = Some(i);
            return;
        }
        let by = self.wrap(if back { -1 } else { 1 });
        self.point(room, by);
    }

    /// The `by` that moves the pointer one runnable row, or from the
    /// last to the first (or the first to the last) when `by` is 1
    /// (or -1) at that end.
    fn wrap(&self, by: isize) -> isize {
        let mut runs = self.rows.iter().enumerate().filter(|(_, i)| i.runs());
        let (first, last) = match (runs.next(), runs.next_back()) {
            (Some((first, _)), Some((last, _))) => (first, last),
            (Some((only, _)), None) => (only, only),
            _ => return by,
        };
        match by {
            1 if self.at == last => isize::MIN,
            -1 if self.at == first => isize::MAX,
            _ => by,
        }
    }

    /// Points at the home button `rows` down and `cols` right of the
    /// pointed one, wrapping past either edge of the grid, or beside
    /// an empty cell there; the first key points at the first button.
    fn point_home(&mut self, rows: isize, cols: isize) {
        self.button = Some(match self.button {
            None => 0,
            Some(i) => {
                let n = (self.cells.len() / 2) as isize;
                let row = ((i / 2) as isize + rows).rem_euclid(n) as usize;
                let col = ((i % 2) as isize + cols).rem_euclid(2) as usize;
                let to = row * 2 + col;
                // More… is beside the empty cell.
                match self.cells[to] {
                    Some(_) => to,
                    None => to ^ 1,
                }
            }
        });
    }

    /// Lists the rows with what was typed in them, whatever its case,
    /// each under its heading. A row's label, its action's or setting's
    /// name and a setting's value all count. Points at the row labeled
    /// just that, else the first whose label starts with it, else the
    /// first: `end` is End, though Scroll past the end comes before.
    fn filter(&mut self, cx: &Ctx) {
        let query = self.query().to_lowercase();
        let mut rows = Vec::new();
        let mut head = None;
        for item in items() {
            if !item.runs() {
                head = Some(item);
            } else if item.words(cx).to_lowercase().contains(&query) {
                rows.extend(head.take());
                rows.push(item);
            }
        }
        let labels: Vec<String> = rows
            .iter()
            .map(|&i| match i.runs() {
                true => i.label(cx).to_lowercase(),
                false => String::new(),
            })
            .collect();
        let best = (labels.iter().position(|l| !query.is_empty() && *l == query)).or_else(|| {
            labels
                .iter()
                .position(|l| !query.is_empty() && l.starts_with(&query))
        });
        self.list(rows);
        self.at = best.unwrap_or(self.at);
    }

    /// A key: `cmd` is what it is bound to over the view, `edit` at
    /// the & prompt, and `text` what it typed with Ctrl, Alt or Cmd
    /// held. Enter, Tab and the keys that cancel a prompt are the
    /// menu's, whatever they are bound to; Space also picks a pointed
    /// button at home. A prompt's editing keys edit what was typed;
    /// those that recall a line or move the & pointer move the menu's,
    /// as motions do. Any other character is typed.
    fn key(
        &mut self,
        cx: &Ctx,
        k: Key,
        text: Option<&str>,
        cmd: Option<Command>,
        edit: Option<Command>,
    ) -> Outcome {
        let room = cx.room;
        let key = k.normalized();
        let home = self.home(room).is_some();
        // A button the pointer holds down is the one shown pointed, and
        // the keys wait for its release rather than pick another.
        let space = matches!((key.code, key.mods), (KeyCode::Char(' '), Mods::NONE));
        let submit = matches!(Reserved::of(key), Some(Reserved::Submit));
        if home && self.hold.on().is_some() && (space || submit) {
            return Outcome::Stay;
        }
        // Space picks the pointed button; with none pointed it types,
        // as a letter does, and the list opens.
        if let (true, true, Some(i)) = (home, space, self.button) {
            return self.pick_home(i);
        }
        match Reserved::of(key) {
            Some(Reserved::Submit) if home => {
                return match self.button {
                    Some(i) => self.pick_home(i),
                    None => {
                        self.more = true;
                        Outcome::Stay
                    }
                };
            }
            Some(Reserved::Submit) => return self.run(self.at),
            Some(Reserved::Cancel) => return self.cancel(cx),
            Some(Reserved::Complete) => {
                self.tab(room, key.mods.contains(Mods::SHIFT));
                return Outcome::Stay;
            }
            None => {}
        }
        let was = self.query();
        let held = |m| key.mods.contains(m);
        let plain = !(held(Mods::CTRL) || held(Mods::ALT) || held(Mods::CMD));
        // With nothing typed, a key bound to the : prompt opens it, as a
        // row has no keyboard to type one with. A letter or digit types
        // instead, so a filter can still find Copy.
        let typed = plain && matches!(key.code, KeyCode::Char(c) if c.is_alphanumeric());
        let prompt = cmd
            .as_ref()
            .is_some_and(|c| c.action == Action::CommandPrompt);
        if prompt && was.is_empty() && !typed {
            return Self::act(Action::CommandPrompt);
        }
        // With nothing typed there is no line to edit: the arrows are
        // the home screen's.
        let edit = edit.map(|c| c.action);
        // A key that recalls a line at a prompt, or moves the & pointer,
        // moves the menu's, wherever it is bound over the view. It
        // neither types nor deletes, as it does not at the & prompt.
        let points = match edit {
            Some(Action::HistoryPrev) => Some(Action::Up),
            Some(Action::HistoryNext) => Some(Action::Down),
            Some(a) if matches!(a.at_prompt(), Some((AtPrompt::Under, _))) => Some(a),
            _ => None,
        };
        let edits = edit.filter(|a| {
            let line = matches!(a.at_prompt(), Some((AtPrompt::Line, _)));
            line && points.is_none() && !was.is_empty()
        });
        let edited = match (edits, key.code) {
            _ if points.is_some() => false,
            (Some(a), _) => self.line.act(a),
            (None, KeyCode::Char(_)) if plain => self.line.key(key, None) == Edit::Editing,
            // Unbound, it still deletes.
            (None, KeyCode::Backspace) if plain => self.line.act(Action::DeleteLeft),
            _ => false,
        };
        if edited {
            if self.query() != was {
                self.filter(cx);
            }
            return Outcome::Stay;
        }
        let page = room.page() as isize;
        match points.or(cmd.map(|c| c.action)) {
            Some(Action::ClearSelection | Action::FilterClose) => return self.cancel(cx),
            Some(Action::Quit | Action::Menu) => return Outcome::Close,
            Some(Action::Up) if home => self.point_home(-1, 0),
            Some(Action::Down) if home => self.point_home(1, 0),
            Some(Action::Left) if home => self.point_home(0, -1),
            Some(Action::Right) if home => self.point_home(0, 1),
            // The home screen has nothing to page through, so these
            // page the text.
            Some(Action::PageUp) if home => return Outcome::Page(-2),
            Some(Action::PageDown) if home => return Outcome::Page(2),
            Some(Action::HalfPageUp) if home => return Outcome::Page(-1),
            Some(Action::HalfPageDown) if home => return Outcome::Page(1),
            Some(a) if home && a.is_movement() => {}
            Some(Action::Up) => self.point(room, self.wrap(-1)),
            Some(Action::Down) => self.point(room, self.wrap(1)),
            Some(Action::PageUp) => self.point(room, -page),
            Some(Action::PageDown) => self.point(room, page),
            Some(Action::HalfPageUp) => self.point(room, -(page / 2).max(1)),
            Some(Action::HalfPageDown) => self.point(room, (page / 2).max(1)),
            Some(Action::First) => self.point(room, isize::MIN),
            Some(Action::Last) => self.point(room, isize::MAX),
            _ => self.paste(cx, text.unwrap_or("")),
        }
        Outcome::Stay
    }

    /// Types `text` into the menu's line, as a paste does.
    fn paste(&mut self, cx: &Ctx, text: &str) {
        let was = self.query();
        self.line.paste(text);
        if self.query() != was {
            self.filter(cx);
        }
    }

    /// Clears what was typed; with nothing typed, closes the menu, from
    /// the list too: Back is its way to the home screen.
    fn cancel(&mut self, cx: &Ctx) -> Outcome {
        if self.query().is_empty() {
            return Outcome::Close;
        }
        self.line.open(' ');
        self.filter(cx);
        Outcome::Stay
    }

    /// The status line's hints while the menu is open, longest first:
    /// what Enter and Esc do now. Enter is named only with a row or a
    /// button to pick, and typing only before any.
    fn hints(&self, room: Room) -> Vec<String> {
        let pointed = self.home(room).is_none() || self.button.is_some();
        let hints: &[&str] = match (self.query().is_empty(), self.rows.is_empty()) {
            (true, _) if !pointed => &["type to filter, Esc closes", "Esc closes"],
            (true, _) => &[
                "type to filter, Enter picks, Esc closes",
                "Enter picks, Esc closes",
                "Esc closes",
            ],
            (false, false) => &["Enter picks, Esc clears", "Esc clears"],
            (false, true) => &["Esc clears"],
        };
        hints.iter().map(|h| h.to_string()).collect()
    }

    /// What cell (`x`, `y`) of the menu is, laid out in `room`.
    fn target(&self, room: Room, x: usize, y: usize) -> Target {
        let close = x + CLOSE_CELLS >= room.cols;
        let bar = self.scrollbar(room).map(|(x, ..)| x);
        if let Some(home) = self.home(room) {
            let button = home.button(x, y);
            return match button.filter(|&i| self.cells[i].is_some()) {
                _ if y == home.rule && close => Target::Close,
                Some(i) => Target::Button(i),
                None if (home.rule..home.bottom).contains(&y) => Target::Dead,
                None => Target::Off,
            };
        }
        match room.list() {
            Some((_, rows)) if rows.contains(&y) && bar == Some(x) => Target::Bar,
            Some((_, rows)) if rows.contains(&y) => {
                let at = self.top + y - rows.start;
                match self.rows.get(at).is_some_and(|i| i.runs()) {
                    true => Target::Row(at),
                    false => Target::Dead,
                }
            }
            Some((rule, _)) if y == rule && x < BACK_CELLS && self.back(room) => Target::Back,
            Some((rule, _)) if y == rule && !close => Target::Dead,
            _ => Target::Off,
        }
    }

    /// The mouse; `press` when the button just went down. The release
    /// picks what the press was on, if it never left: `Some`, of what
    /// the pick leaves to do. Motion to another row drags the list, as
    /// a finger does, and that release picks nothing.
    fn mouse(&mut self, room: Room, m: Mouse, press: bool) -> Option<Outcome> {
        match m.kind {
            MouseKind::Wheel { rows, .. } => {
                // No further than the rows shown, or a tick would skip
                // some.
                self.scroll(room, rows as isize * WHEEL_ROWS.min(room.page() as isize));
            }
            MouseKind::Scroll { rows, .. } => self.scroll(room, rows as isize),
            MouseKind::Press | MouseKind::Drag if press => {
                let on = self.target(room, m.x, m.y);
                if let Target::Row(at) = on {
                    self.at = at;
                }
                self.hold.press(Some(on));
                // A press on the bar's track brings that part of the
                // list, as on the text's; on its thumb it only grabs.
                self.bar = None;
                if on == Target::Bar
                    && let Some((_, rows, span)) = self.scrollbar(room)
                {
                    let y = m.y - rows.start;
                    self.top = span.press_start(y, rows.len()).round() as usize;
                    self.bar = Some((y, self.top as f64, span));
                }
                // Only a press on the list's rows takes hold of it.
                let list = self.home(room).is_none() && matches!(on, Target::Row(_) | Target::Dead);
                self.grab = list.then_some(m.y);
            }
            MouseKind::Press | MouseKind::Drag => self.drag(room, m.x, m.y),
            MouseKind::Release => {
                (self.grab, self.bar) = (None, None);
                let on = self.hold.release(Some(self.target(room, m.x, m.y)))?;
                return Some(match on {
                    Target::Button(i) => self.pick_home(i),
                    Target::Row(at) => self.run(at),
                    Target::Back => {
                        self.go_home();
                        Outcome::Stay
                    }
                    Target::Close | Target::Off => Outcome::Close,
                    Target::Dead | Target::Bar => Outcome::Stay,
                });
            }
        }
        None
    }

    fn scroll(&mut self, room: Room, by: isize) {
        let most = self.rows.len().saturating_sub(room.page());
        self.top = self.top.saturating_add_signed(by).min(most);
    }

    /// The button is down and at (`x`, `y`). A press on the list
    /// scrolls it with the button, row for row; any other press is off
    /// once the button leaves what it pressed. Either way the release
    /// picks nothing.
    fn drag(&mut self, room: Room, x: usize, y: usize) {
        if let (Some((from, start, span)), Some((_, rows))) = (self.bar, room.list()) {
            let y = y.saturating_sub(rows.start);
            self.top = span.drag_start(start, from, y, rows.len()).round() as usize;
            return;
        }
        let Some(from) = self.grab else {
            self.hold.moved(Some(self.target(room, x, y)));
            return;
        };
        // Onto the bar, the press is off its row, as off a button.
        if self.target(room, x, y) == Target::Bar {
            self.hold.let_go();
        }
        let by = from as isize - y as isize;
        if by != 0 {
            self.grab = Some(y);
            self.hold.let_go();
            self.scroll(room, by);
        }
    }

    /// Picks home button `i`: More… shows the list; a setting steps,
    /// or an action runs as its row does, and the menu closes.
    fn pick_home(&mut self, i: usize) -> Outcome {
        match self.cells.get(i).copied().flatten() {
            None => Outcome::Stay,
            Some(Pick::More) => {
                self.more = true;
                Outcome::Stay
            }
            // The menu closes, back to the text the setting changed:
            // the list's row is the one that stays, for stepping on.
            Some(Pick::Set(v)) => Outcome::Run(Command::cycle(v)),
            Some(Pick::Act(a)) => Self::act(a),
        }
    }

    /// Runs `a` with the menu closed, as its key does. mark and goto
    /// open the : prompt on `mark ` or `goto ` instead: their keys wait
    /// for a letter, and a menu row has no keyboard to type one with.
    fn act(a: Action) -> Outcome {
        match a {
            Action::Mark => Outcome::Prompt("mark "),
            Action::GotoMark => Outcome::Prompt("goto "),
            a => Outcome::Run(Command::of(a)),
        }
    }

    /// Picks item `at`: a setting steps and the menu stays; an action
    /// closes the menu and runs.
    fn run(&self, at: usize) -> Outcome {
        match self.rows.get(at) {
            None | Some(Item::Head(_)) => Outcome::Stay,
            Some(&Item::Act(a, _)) => Self::act(a),
            Some(&Item::Cycle(v, _)) => Outcome::Step(Command::cycle(v)),
        }
    }
}

impl<T: Terminal> App<T> {
    /// The screen as the menu is laid out on it now.
    fn menu_room(&self) -> Room {
        let (cols, h) = self.screen.size();
        let cells = rows::home(&self.settings.menu_buttons);
        let widest = cells.iter().flatten().map(|p| p.widest()).max();
        Room {
            cols,
            bar: self.settings.scrollbar,
            bottom: self.text_rows().min(h.saturating_sub(1)),
            home: (cells.len() / 2, widest.unwrap_or(0)),
        }
    }

    fn menu_ctx(&self, room: Room) -> Ctx<'_> {
        Ctx {
            room,
            settings: &self.settings,
            open_cmd: self.open_cmd_status(),
            theme: self.theme(),
            keymap: self.bindings.keymap(),
            scope: self.views.key_scope(),
        }
    }

    /// Opens the menu over the text, the list or a config.
    pub(super) fn open_menu(&mut self) -> Flow {
        if self.focus != Focus::Viewing || self.views.role().is_page() {
            return Flow::Continue;
        }
        let Some(menu) = Menu::open(self.menu_room(), &self.settings.menu_buttons) else {
            return Flow::Continue;
        };
        self.end_drag();
        (self.hint, self.marking, self.explaining) = (None, None, None);
        self.menu = Some(menu);
        Flow::Continue
    }

    /// A key while the menu is open, bound to `cmd` over the view and
    /// to `edit` at the & prompt, as `Menu::key` takes it.
    pub(super) fn menu_key(
        &mut self,
        k: Key,
        text: Option<&str>,
        cmd: Option<Command>,
        edit: Option<Command>,
    ) -> Flow {
        let Some(mut menu) = self.menu.take() else {
            return Flow::Continue;
        };
        let out = menu.key(&self.menu_ctx(self.menu_room()), k, text, cmd, edit);
        self.menu = Some(menu);
        self.menu_outcome(out)
    }

    pub(super) fn menu_paste(&mut self, text: &str) {
        if let Some(mut menu) = self.menu.take() {
            menu.paste(&self.menu_ctx(self.menu_room()), text);
            self.menu = Some(menu);
        }
    }

    pub(super) fn menu_mouse(&mut self, m: Mouse) -> Flow {
        // Before act: clearing a message from a hidden status line
        // moves the menu down a row, and the release was on the menu
        // as drawn.
        let room = self.menu_room();
        // The home screen has nothing to scroll, so the wheel is the
        // text's, as it is over the text above the list.
        if let Some(by) = scrolled(m)
            && room
                .list()
                .is_none_or(|(rule, _)| m.y < rule || self.menu_on_home(room))
        {
            self.scroll_view_by(by, Some(self.menu_seen(room)));
            return Flow::Continue;
        }
        let press = match m.kind {
            MouseKind::Press => matches!(self.mouse.down(), Down::Press),
            // Motion is no press: its button may be down since before
            // the menu opened, its press forgotten as a prompt forgets
            // one.
            MouseKind::Drag => {
                self.mouse.down();
                false
            }
            MouseKind::Release => {
                self.mouse.release();
                false
            }
            MouseKind::Wheel { .. } | MouseKind::Scroll { .. } => false,
        };
        let picked = self
            .menu
            .as_mut()
            .and_then(|menu| menu.mouse(room, m, press));
        let Some(out) = picked else {
            return Flow::Continue;
        };
        self.act();
        let flow = self.menu_outcome(out);
        // A prompt a tap opened is one to tap at.
        self.tapped = self.focus != Focus::Viewing;
        flow
    }

    fn menu_on_home(&self, room: Room) -> bool {
        (self.menu.as_ref()).is_some_and(|menu| menu.home(room).is_some())
    }

    /// The text's rows in sight above the menu.
    fn menu_seen(&self, room: Room) -> usize {
        let home = self.menu.as_ref().and_then(|menu| menu.home(room));
        match (home, room.list()) {
            (Some(home), _) => home.rule,
            (None, Some((rule, _))) => rule,
            (None, None) => 0,
        }
    }

    fn menu_outcome(&mut self, out: Outcome) -> Flow {
        match out {
            Outcome::Stay => Flow::Continue,
            Outcome::Close => {
                self.menu = None;
                Flow::Continue
            }
            Outcome::Run(cmd) => {
                self.menu = None;
                self.view_key(cmd)
            }
            Outcome::Step(cmd) => self.view_key(cmd),
            Outcome::Page(halves) => {
                let seen = self.menu_seen(self.menu_room());
                self.act();
                self.scroll_view(|a| {
                    let by = |page: isize| match halves.abs() {
                        1 => halves * (page / 2).max(1),
                        _ => halves.signum() * page,
                    };
                    a.views.shown.scroll_seen(seen, by);
                });
                Flow::Continue
            }
            Outcome::Prompt(text) => {
                self.menu = None;
                if self.views.role().has_marks() {
                    self.open_command();
                    self.command.paste(text);
                }
                Flow::Continue
            }
        }
    }

    pub(super) fn menu_hints(&self) -> Option<Vec<String>> {
        Some(self.menu.as_ref()?.hints(self.menu_room()))
    }

    /// Draws the menu over the bottom text rows, and returns the cell
    /// of the cursor after what was typed. Closes it first where it
    /// no longer has room: unseen, it would still take the keys.
    pub(super) fn draw_menu(&mut self, g: &mut Grid) -> Option<(usize, usize)> {
        // Every draw comes here: closed, it measures nothing.
        self.menu.as_ref()?;
        let room = self.menu_room();
        let mut menu = self.menu.take().filter(|_| room.list().is_some())?;
        menu.settle(room);
        let cursor = menu.draw(&self.menu_ctx(room), g);
        // The row kept for a message is the menu's, not the text's.
        for y in room.bottom..self.text_rows() {
            g.fill_row(y, Style::default());
        }
        self.menu = Some(menu);
        cursor
    }
}
