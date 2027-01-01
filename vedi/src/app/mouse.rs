//! Button 1 places the cursor and drags the selection, with Shift
//! extends it, the cell under the pointer held either way, unless it is
//! on the scrollbar; the wheel scrolls, sideways too, the bindings as
//! well. Button 3 opens the menu, as does a long press of button 1.

use std::time::{Duration, Instant};

use crate::app::copy::{By, Then};
use crate::app::event::{Mouse, MouseKind};
use crate::app::views::Role;
use crate::app::{App, Flow, Focus};
use crate::text::buffer::Pos;
use crate::view::screen::Terminal;

/// How soon a press on the same cell as the last one counts as the
/// next click of a double or triple click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// How long a press is held on one cell of the text to be a long
/// press.
const LONG_PRESS: Duration = Duration::from_millis(500);

/// How far one wheel tick scrolls the view.
const WHEEL_ROWS: isize = 3;
const WHEEL_COLS: isize = 4;

/// How often a drag held at an edge scrolls a row.
const AUTO_SCROLL_TICK: Duration = Duration::from_millis(50);

/// The last button-1 press, for multiple clicks and drags.
#[derive(Copy, Clone, Debug)]
struct Click {
    at: Instant,
    x: usize,
    y: usize,
    /// Presses in a row on this cell: 2 is a double-click.
    n: usize,
}

/// Where button 1 is.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
enum Button {
    #[default]
    Up,
    /// Down, but off the text or its drag over: motion does nothing
    /// until the release.
    Held,
    /// Down on the text: motion selects.
    Dragging(Anchor),
    /// Down on the scrollbar: motion scrolls.
    Bar,
}

/// What a drag selects from.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Anchor {
    /// The char pressed, held whichever way the drag goes.
    Pressed(Pos),
    /// The selection's anchor, which the Shift+press extended from.
    Selection,
}

/// What a press or motion with button 1 down is to the text.
pub(super) enum Down {
    /// The press: button 1 was up.
    Press,
    /// Motion of a drag.
    Drag,
    /// Motion that selects nothing.
    Held,
}

/// What a press on the text does.
pub(super) enum Press {
    /// Extends the selection to the cell.
    Extend,
    /// Places the cursor; the nth click in a row on the cell, so 2 is a
    /// double-click.
    Click(usize),
}

/// What button 1 went down on, of controls its release there picks:
/// off what it pressed, it lets go for good.
#[derive(Copy, Clone, Debug)]
pub(super) struct Hold<T>(Option<T>);

impl<T> Default for Hold<T> {
    fn default() -> Self {
        Hold(None)
    }
}

impl<T: Copy + PartialEq> Hold<T> {
    pub fn press(&mut self, on: Option<T>) {
        self.0 = on;
    }

    /// The button moved to `on`.
    pub fn moved(&mut self, on: Option<T>) {
        if self.0 != on {
            self.0 = None;
        }
    }

    /// The button is up over `on`: what it pressed, if it never left.
    pub fn release(&mut self, on: Option<T>) -> Option<T> {
        self.0.take().filter(|&held| Some(held) == on)
    }

    pub fn on(&self) -> Option<T> {
        self.0
    }

    pub fn let_go(&mut self) {
        self.0 = None;
    }
}

/// Button 1's bookkeeping: which click of a multiple click a press is,
/// whether motion drags, and when a drag held at an edge next scrolls.
/// It is told the time and the screen; it reads neither.
#[derive(Default)]
pub(super) struct State {
    last_press: Option<Click>,
    /// A press that extends the selection has yet to leave its cell.
    extend_still: bool,
    /// The selection was a block when a press extended it.
    extend_block: bool,
    button: Button,
    /// The cell the drag last reached.
    drag_x: usize,
    drag_y: usize,
    /// When the auto-scroll tick a drag at an edge armed is due.
    ticking: Option<Instant>,
    /// The press on the status line: the setting whose button it is
    /// on, or none.
    status: Hold<Option<&'static str>>,
    /// That press was on what the line said, in its buttons' place.
    status_said: bool,
    /// The cell a first press on the text holds, until it moves off:
    /// a long press in the making.
    still: Hold<(usize, usize)>,
    /// Button 3 is down: the next release is its own, not button 1's.
    right: bool,
}

impl State {
    /// Button 1 is down on a cell, pressed or moved there.
    pub fn down(&mut self) -> Down {
        match self.button {
            Button::Up => {
                self.button = Button::Held;
                Down::Press
            }
            Button::Held | Button::Bar => Down::Held,
            Button::Dragging(_) => Down::Drag,
        }
    }

    /// Button 1 pressed the text at `pos`, on (`x`, `y`) at `now`:
    /// motion now drags from there. With `shift` the press extends the
    /// selection and counts toward no double click; else it is the next
    /// click on the cell within `DOUBLE_CLICK` of the last, or the
    /// first. `block` says the selection is one.
    pub fn press(
        &mut self,
        x: usize,
        y: usize,
        pos: Pos,
        now: Instant,
        shift: bool,
        block: bool,
    ) -> Press {
        (self.extend_still, self.extend_block) = (shift, shift && block);
        let n = match self.last_press {
            _ if shift => 0,
            Some(l) if (l.x, l.y) == (x, y) && now.duration_since(l.at) <= DOUBLE_CLICK => l.n + 1,
            _ => 1,
        };
        self.last_press = Some(Click { at: now, x, y, n });
        self.ticking = None;
        self.still.press((n == 1).then_some((x, y)));
        if shift {
            self.button = Button::Dragging(Anchor::Selection);
            Press::Extend
        } else {
            self.button = Button::Dragging(Anchor::Pressed(pos));
            Press::Click(n)
        }
    }

    /// Button 1 is up: nothing drags until the next press, and no tick
    /// is due.
    pub fn release(&mut self) {
        self.button = Button::Up;
        self.ticking = None;
        self.status.let_go();
        self.still.let_go();
    }

    /// Whether button 1, up on (`x`, `y`) at `now`, ends a long press:
    /// a first press on the text, `LONG_PRESS` ago, that never left its
    /// cell.
    pub fn long_press(&mut self, x: usize, y: usize, now: Instant) -> bool {
        let still = self.still.release(Some((x, y))).is_some();
        let held = |l: Click| now.duration_since(l.at) >= LONG_PRESS;
        still && self.last_press.is_some_and(held)
    }

    /// The next press is a first one, wherever it is.
    pub fn forget_press(&mut self) {
        self.last_press = None;
    }

    /// The press held is no long press, whatever its release.
    pub fn not_long(&mut self) {
        self.still.let_go();
    }

    /// Button 3 went down.
    pub fn right_down(&mut self) {
        self.right = true;
    }

    /// A button is up; whether it is button 3, whose release names no
    /// button without SGR reports. Button 1 keeps what it holds.
    pub fn right_up(&mut self) -> bool {
        std::mem::take(&mut self.right)
    }

    /// Button 1 went down, so a release of button 3 still awaited was
    /// lost: the next is button 1's.
    pub fn left_down(&mut self) {
        self.right = false;
    }

    /// Button 1 pressed the status line, on the button for `on`;
    /// `said`, while the line said something.
    pub fn press_status(&mut self, on: Option<&'static str>, said: bool) {
        self.status.press(Some(on));
        self.status_said = said;
    }

    /// Button 1 moved, to the status line's button `on`, or off the
    /// line.
    pub fn moved_status(&mut self, on: Option<Option<&'static str>>) {
        self.status.moved(on);
    }

    /// Whether button 1 is down from a press on the status line while
    /// it said something, which the press cleared.
    pub fn on_status_said(&self) -> bool {
        self.status.on().is_some() && self.status_said
    }

    /// Whether button 1 is down from a press on the status line that
    /// it has not left.
    pub fn on_status(&self) -> bool {
        self.status.on().is_some()
    }

    /// Button 1 is up, as `release`, over the status line's button
    /// `on`, or off the line: what it picks, if it never left that.
    pub fn release_status(
        &mut self,
        on: Option<Option<&'static str>>,
    ) -> Option<Option<&'static str>> {
        let picked = self.status.release(on);
        self.release();
        picked
    }

    /// Button 1 went down on the scrollbar, which it holds until the
    /// release; false when it was already down.
    pub fn grab_bar(&mut self) -> bool {
        if self.button != Button::Up {
            return false;
        }
        self.button = Button::Bar;
        self.ticking = None;
        true
    }

    /// Whether button 1 holds the scrollbar.
    #[inline]
    pub fn on_bar(&self) -> bool {
        self.button == Button::Bar
    }

    /// The press selected a word or a line: the drag extends that
    /// rather than selecting from the pressed char.
    pub fn extend_selection(&mut self) {
        self.button = Button::Dragging(Anchor::Selection);
    }

    /// The drag is over, though the button may still be down: motion
    /// until the release does nothing.
    pub fn end_drag(&mut self) {
        if self.dragging() {
            self.button = Button::Held;
        }
        self.still.let_go();
    }

    /// The drag reached (`x`, `y`) at `now` on a screen `h` rows high.
    /// On the top or bottom row it arms a tick `AUTO_SCROLL_TICK` ahead
    /// unless one is armed. Returns what the drag selects from; `None`
    /// when button 1 is not dragging, or has yet to leave the cell a
    /// first press holds: motion there is the press still.
    pub fn drag(&mut self, x: usize, y: usize, h: usize, now: Instant) -> Option<Anchor> {
        self.still.moved(Some((x, y)));
        if self.still.on().is_some() {
            return None;
        }
        // The press extended to its cell as the screen was then; the
        // rows may have moved since, with the cursor hidden.
        let pressed = self.last_press.is_some_and(|l| (l.x, l.y) == (x, y));
        if self.extend_still && pressed {
            return None;
        }
        self.extend_still = false;
        (self.drag_x, self.drag_y) = (x, y);
        if self.edge(h) != 0 && self.ticking.is_none() {
            self.ticking = Some(now + AUTO_SCROLL_TICK);
        }
        match self.button {
            Button::Dragging(a) => Some(a),
            _ => None,
        }
    }

    /// The rows to scroll at `now` for a drag still held at an edge of
    /// a screen `h` rows high, and the cell to drag to again, which
    /// arms the next tick. None before the armed tick is due, or when
    /// none is: that tick was the redraw hold's or an earlier drag's.
    pub fn due(&mut self, h: usize, now: Instant) -> Option<(isize, usize, usize)> {
        if now < self.ticking? {
            return None;
        }
        self.ticking = None;
        match self.edge(h) {
            0 => None,
            d => Some((d, self.drag_x, self.drag_y)),
        }
    }

    /// Whether the selection was a block when a press extended it.
    pub fn extends_block(&self) -> bool {
        self.extend_block
    }

    /// Whether button 1 is down, and button 3.
    pub fn buttons(&self) -> (bool, bool) {
        (self.down_since(), self.right)
    }

    /// Whether button 1 is down since a press or motion taken.
    pub fn down_since(&self) -> bool {
        self.button != Button::Up
    }

    /// Whether button 1 is down on the text, so motion selects.
    #[inline]
    pub fn dragging(&self) -> bool {
        matches!(self.button, Button::Dragging(_))
    }

    /// When the armed tick is due.
    #[inline]
    pub fn deadline(&self) -> Option<Instant> {
        self.ticking
    }

    /// The direction a drag is scrolling on a screen `h` rows high: -1
    /// on the top row, 1 on the bottom row, the status line's or not,
    /// 0 inside the text or not dragging.
    fn edge(&self, h: usize) -> isize {
        if !self.dragging() {
            0
        } else if self.drag_y == 0 {
            -1
        } else if self.drag_y + 1 >= h {
            1
        } else {
            0
        }
    }
}

impl<T: Terminal> App<T> {
    /// Scrolls the shown view by what the mouse `scrolled`;
    /// under the menu, as a screen of the `seen` rows above it.
    pub(super) fn scroll_view_by(&mut self, (rows, cols): (isize, isize), seen: Option<usize>) {
        if rows == 0 && cols == 0 {
            return;
        }
        self.act();
        // Its release would put the view back where the press found it.
        self.not_long();
        self.scroll_view(|a| {
            let v = &mut a.views.shown;
            match (rows, seen) {
                (0, _) => v.scroll_sideways(cols),
                (_, None) => v.scroll(rows),
                (_, Some(seen)) => v.scroll_seen(seen, |_| rows),
            }
        });
    }

    /// What of the status line the cell is on: the setting whose button
    /// it is, or none; `None` off the line.
    fn status_at(&self, x: usize, y: usize) -> Option<Option<&'static str>> {
        let on =
            (y >= self.views.shown.rows() && y + 1 == self.screen.size().1 && self.status_shown())
                .then(|| self.index_toggle_at(x));
        // A press on what the line said is on the line, wherever on
        // it: a button may since have come back under it.
        match self.mouse.on_status_said() {
            true => on.map(|_| None),
            false => on,
        }
    }

    /// A press returns from help like any key, and one held still on
    /// the text for `LONG_PRESS` opens the menu, the cursor and the
    /// selection back where it found them. At a prompt only the
    /// wheel counts, scrolling the text or, at &, the list; a press from
    /// before one is forgotten. Releasing a drag copies what it
    /// selected, as a terminal does when it keeps the mouse; a press
    /// that went to help or the status line leaves an older selection
    /// be.
    pub(super) fn handle_mouse(&mut self, m: Mouse) -> Flow {
        match m.kind {
            MouseKind::Release if self.mouse.right_up() => return Flow::Continue,
            MouseKind::Press => self.mouse.left_down(),
            _ => {}
        }
        if self.menu.is_some() {
            return self.menu_mouse(m);
        }
        if self.tap_takes(m) {
            return self.tap_mouse(m);
        }
        // The scrollbar takes button 1 whatever has the keys.
        let taken = match m.kind {
            MouseKind::Press | MouseKind::Drag => {
                self.scrollbar_mouse(m.kind == MouseKind::Press, m.x, m.y)
            }
            MouseKind::Release => self.scrollbar_release(),
            MouseKind::Wheel { .. } | MouseKind::Scroll { .. } => false,
        };
        if taken {
            return Flow::Continue;
        }
        if self.focus != Focus::Viewing {
            self.mouse.release();
            if scrolled(m).is_none() {
                return Flow::Continue;
            }
        }
        match m.kind {
            MouseKind::Wheel { .. } | MouseKind::Scroll { .. } => {
                self.scroll_view_by(scrolled(m).unwrap_or_default(), None);
            }
            MouseKind::Release if self.mouse.on_status() => {
                // A press on the status line, let go there: a drag off
                // it, or off the button pressed, does nothing.
                let on = self
                    .status_at(m.x, m.y)
                    .filter(|_| self.settings.status_line);
                if let Some(picked) = self.mouse.release_status(on) {
                    return match picked {
                        Some(name) => self.toggle_index(name),
                        None => self.open_menu(),
                    };
                }
            }
            MouseKind::Release => {
                let now = self.now();
                let long = self.mouse.long_press(m.x, m.y, now);
                let dragged = self.mouse.dragging();
                self.mouse.release();
                let v = &mut self.views.shown;
                v.show_cursor();
                // The press moved the cursor and cleared the
                // selection, which the menu's actions are for: both go
                // back.
                if long {
                    v.revoke_press();
                    return self.open_menu();
                }
                v.commit_press();
                let copies = dragged && self.settings.copy_on_select;
                if copies && v.has_selection() && !v.selects_nothing() {
                    return self.copy(By::Mouse, Then::Stay);
                }
            }
            // Motion with the button down looks like a press.
            MouseKind::Press | MouseKind::Drag => match self.mouse.down() {
                Down::Press => self.press(m.x, m.y, m.shift, m.alt),
                Down::Drag => self.drag(m.x, m.y, m.alt),
                Down::Held => {
                    let on = self.status_at(m.x, m.y);
                    self.mouse.moved_status(on);
                }
            },
        }
        Flow::Continue
    }

    /// Button 3 opens the menu wherever it lands, a target the size of
    /// the screen where the status line is a row, and closes an open
    /// one. It returns from help like any key, and at a prompt does
    /// nothing, like any click. Its release is dropped, so button 1
    /// keeps what it holds.
    pub(super) fn right_press(&mut self) -> Flow {
        self.mouse.right_down();
        if self.focus != Focus::Viewing {
            return Flow::Continue;
        }
        self.act();
        if self.menu.take().is_some() {
            return Flow::Continue;
        }
        if self.views.role().is_page() {
            self.go_back();
            return Flow::Continue;
        }
        self.open_menu()
    }

    /// Returns from help, notes a press on the status line, whose
    /// release there opens the menu, and otherwise puts the cursor on
    /// the cell and hides it until the release; a second
    /// press there within `DOUBLE_CLICK` selects the word, a third the
    /// line, and a drag then extends that; in the index the second
    /// goes to the file, and one on a directory's mark folds it. With shift the selection extends through the
    /// cell instead, from the cursor when there is none, as a block when
    /// `alt` is held too or the selection is one.
    fn press(&mut self, x: usize, y: usize, shift: bool, alt: bool) {
        // Measured before act: clearing a message gives a hidden status
        // line's row back to the text, and the click was on the message.
        let rows = self.views.shown.rows();
        // Read before `act` clears what the status line says: a button
        // that comes back under the press was not the one pressed.
        let (button, said) = (self.index_toggle_at(x), self.status.is_some());
        self.act();
        if self.views.role().is_page() {
            self.go_back();
            return;
        }
        if y >= rows {
            if y + 1 == self.screen.size().1 && self.status_shown() {
                self.mouse.press_status(button, said);
            }
            return;
        }
        let now = self.now();
        let v = &mut self.views.shown;
        let pos = v.cell_pos(x, y);
        v.press_cell(x, y);
        let press = self.mouse.press(x, y, pos, now, shift, v.in_block());
        v.hide_cursor();
        let n = match press {
            Press::Extend => {
                match alt || v.in_block() {
                    true => v.block_through_press(pos.line),
                    false => v.extend_through(pos),
                }
                return;
            }
            Press::Click(n) => n,
        };
        // A first press may prove a long one, to be taken back.
        if n == 1 {
            v.press(pos);
            self.fold_pressed(pos);
            return;
        }
        v.set_cursor(pos);
        v.deselect();
        if self.views.role() == Role::Index {
            // A directory's mark folds at each press.
            if !self.fold_pressed(pos) && !self.views.shown.below_text(y) {
                let flow = self.open_index_row();
                self.say_by(flow, By::Mouse);
                // A third press is the first on the text now under it.
                self.mouse.forget_press();
            }
            return;
        }
        let v = &mut self.views.shown;
        match n {
            2 => v.select_word(),
            _ => v.select_line(),
        }
        if v.has_selection() {
            self.mouse.extend_selection();
        }
        // After a line, the cursor is past its newline, maybe below the
        // screen; scrolling it in would move the line under the pointer.
        if n < 3 {
            v.scroll_to_cursor();
        }
    }

    /// Ends a drag, as a prompt or help opening does: motion until the
    /// release does nothing, and the cursor is drawn again. Called
    /// before another view takes the text's place.
    pub(super) fn end_drag(&mut self) {
        self.mouse.end_drag();
        self.views.shown.commit_press();
        self.views.shown.show_cursor();
    }

    /// A key or the wheel came under a held press, or its release went
    /// elsewhere: it is no long press, and stands as a press.
    pub(super) fn not_long(&mut self) {
        self.mouse.not_long();
        self.views.shown.commit_press();
    }

    /// Selects from the pressed char, or extends from the selection's
    /// anchor, through the cell under the mouse, clamped to the text
    /// rows. Either is a `block` while Alt is held. On the
    /// top row or the status row the view scrolls a row per tick while
    /// the button stays held.
    fn drag(&mut self, x: usize, y: usize, block: bool) {
        let (_, h) = self.screen.size();
        let anchor = self.mouse.drag(x, y, h, (self.clock)());
        let was_block = self.mouse.extends_block();
        let v = &mut self.views.shown;
        if anchor.is_some() {
            v.commit_press();
        }
        let y = y.min(v.rows().saturating_sub(1));
        let to = v.cell_pos(x, y);
        match anchor {
            Some(Anchor::Pressed(from)) => {
                v.select_through(from, to);
                v.drag_block(block.then_some((x, y)), from, to);
            }
            Some(Anchor::Selection) if block || was_block => v.block_through(x, y),
            Some(Anchor::Selection) => {
                // Alt let go: a block made since the press is a run again.
                v.drag_block(None, to, to);
                v.extend_through(to)
            }
            None => {}
        }
    }

    /// Scrolls a row for a drag still held at an edge and extends the
    /// selection to the row under the pointer, which arms the next tick.
    pub(super) fn tick(&mut self) {
        let (_, h) = self.screen.size();
        if let Some((rows, x, y)) = self.mouse.due(h, (self.clock)()) {
            self.act();
            self.views.shown.scroll(rows);
            let block = self.views.shown.in_block();
            self.drag(x, y, block);
        }
    }
}

/// The rows and columns the wheel's ticks or a scroll's cells come
/// to; `None` for a button's event.
pub(super) fn scrolled(m: Mouse) -> Option<(isize, isize)> {
    match m.kind {
        MouseKind::Wheel { rows, cols } => Some(wheel(rows, cols, m.shift)),
        MouseKind::Scroll { rows, cols } => Some((rows as isize, cols as isize)),
        _ => None,
    }
}

/// The rows and columns a wheel event of `rows` and `cols` ticks
/// scrolls. Shift turns the wheel sideways: up is left, down right.
fn wheel(rows: i32, cols: i32, shift: bool) -> (isize, isize) {
    let (rows, cols) = (rows as isize * WHEEL_ROWS, cols as isize * WHEEL_COLS);
    if rows != 0 && shift {
        return (0, rows / WHEEL_ROWS * WHEEL_COLS);
    }
    (rows, cols)
}
