//! Hints: a label on each search match shown, or each line with text
//! while no search is highlighted, typed to go there; in the filter's
//! list, to that place in the text, as Enter goes. Or a label on each link
//! shown, to go to the link.

use std::iter;
use std::ops::Range;

use crate::app::text_view::{Motion, Shown};
use crate::app::views::Role;
use crate::app::{App, Flow};
use crate::input::key::{Key, KeyCode, Mods};
use crate::input::setting::HintOrder;
use crate::text::buffer::{Buffer, Pos};
use crate::view::layout::{self, Segment};
use crate::view::screen::{Grid, Terminal};
use crate::view::style::Element;

/// What a label goes to, and the cell of the text it is drawn from.
#[derive(Copy, Clone)]
struct Target {
    y: usize,
    x: usize,
    pos: Pos,
    on_match: bool,
}

/// The labels, while they are up.
pub(super) struct Hints {
    /// What was typed of a label.
    typed: String,
    /// The view's edition these are for.
    edition: usize,
    /// Each line's matches as when it was first labelled, none for a
    /// line out of time then: a label stays where it was drawn, and its
    /// key goes there, whatever a search finds or runs out of time on
    /// since.
    found: Vec<(usize, Vec<usize>)>,
    /// The labels are the links', not the matches' or the lines'.
    pub(super) links: bool,
}

/// Digits first, so the top lines are 1 to 9.
const ALPHABET: &[u8] = b"123456789abcdefghijklmnopqrstuvwxyz";

/// `n` labels, none the start of another: one character each while
/// they last, then the alphabet's last characters lead two, as few as
/// cover the rest. Beyond what two cover, lines go unlabeled.
fn labels(n: usize) -> Vec<String> {
    let k = ALPHABET.len();
    let leads = if n <= k {
        0
    } else {
        (n - k).div_ceil(k - 1).min(k)
    };
    let mut out: Vec<String> = ALPHABET[..k - leads]
        .iter()
        .map(|&c| char::from(c).to_string())
        .collect();
    for &a in &ALPHABET[k - leads..] {
        for &b in ALPHABET {
            out.push(format!("{}{}", char::from(a), char::from(b)));
        }
    }
    out.truncate(n);
    out
}

/// The label of each of `n` targets, in screen order, `labels` given
/// from the end `order` names; `None` past the last.
fn ordered(n: usize, order: HintOrder) -> Vec<Option<String>> {
    let ls = labels(n);
    let none = iter::repeat_n(None, n - ls.len());
    match order {
        HintOrder::TopDown => ls.into_iter().map(Some).chain(none).collect(),
        HintOrder::BottomUp => none.chain(ls.into_iter().rev().map(Some)).collect(),
    }
}

/// Whether a line's `text`, from row `seg` on, draws more than spaces:
/// on that row within the cells `shown`, nowrap's scroll being one
/// way to leave none there, or on any row below. A control but tab is
/// drawn, as `^X` or U+FFFD.
fn shows_text(text: &[char], xs: &[usize], seg: Segment, shown: Range<usize>) -> bool {
    (seg.start..text.len()).any(|i| {
        let c = text[i];
        let blank = c == '\t' || c.is_whitespace() && !c.is_control();
        !blank && (i >= seg.end || shown.contains(&xs[i]))
    })
}

/// The targets whose labels fit, left to right, after the last label
/// kept on their row and before the edge at `right`. Fewer targets
/// never take longer labels, in either order, so those kept still fit
/// when labeled again; shorter ones may let more in, so they are
/// fitted again until none is dropped.
fn fit(mut targets: Vec<Target>, right: usize, order: HintOrder) -> Vec<Target> {
    loop {
        let ls = ordered(targets.len(), order);
        let n = targets.len();
        let mut end: Option<(usize, usize)> = None;
        let mut i = 0;
        targets.retain(|t| {
            let label = ls[i].as_ref().filter(|l| {
                let free = end.is_none_or(|(y, e)| y != t.y || t.x >= e);
                free && t.x + l.len() <= right
            });
            let keep = label.is_some();
            if let Some(l) = label {
                end = Some((t.y, t.x + l.len()));
            }
            i += 1;
            keep
        });
        if targets.len() == n {
            return targets;
        }
    }
}

/// The targets on `rows`, as many as fit: the matches within the
/// `right` cells shown, or with none, each line's first row that shows
/// text. A line's matches are `seen`'s, where each starts.
fn targets(
    rows: &[Shown],
    buf: &Buffer,
    right: usize,
    order: HintOrder,
    seen: &[(usize, Vec<usize>)],
) -> Vec<Target> {
    let (mut lines, mut matches) = (Vec::new(), Vec::new());
    let (mut text, mut found): (_, &[usize]) = (Vec::new(), &[]);
    let mut prev = None;
    for (y, row) in rows.iter().enumerate() {
        let Shown::Text(r) = row else {
            continue;
        };
        let first = prev != Some(r.line);
        prev = Some(r.line);
        let (seg, xs) = (r.segment(), r.ln.cells());
        let shown = r.x0 + r.held.text.0..r.x0 + right.min(r.held.text.1);
        if first {
            buf.text(r.line, &mut text);
            found = match seen.iter().find(|(l, _)| *l == r.line) {
                Some((_, found)) => found.as_slice(),
                None => &[],
            };
            if shows_text(&text, xs, seg, shown.clone()) {
                let pos = Pos {
                    line: r.line,
                    col: seg.start,
                };
                lines.push(Target {
                    y,
                    x: 0,
                    pos,
                    on_match: false,
                });
            }
        }
        // A match is on the row its glyph starts on; matches are
        // sorted, so their glyphs are too.
        let lo = found.partition_point(|&k| k < seg.start);
        for &k in &found[lo..] {
            let (i, _) = r.ln.glyph(k);
            if i >= seg.end {
                break;
            }
            if i >= seg.start && shown.contains(&xs[i]) {
                let pos = Pos {
                    line: r.line,
                    col: k,
                };
                matches.push(Target {
                    y,
                    x: xs[i] - r.x0,
                    pos,
                    on_match: true,
                });
            }
        }
    }
    let targets = if matches.is_empty() { lines } else { matches };
    fit(targets, right, order)
}

/// The links on `rows`, as many as fit, each at the first of its glyphs
/// within the `right` cells shown or in the pinned columns: one that
/// starts above the screen, or left of it in nowrap, is labelled where it
/// comes into view. `spans`
/// has each line's links, the chars `[start, end)` of each.
fn link_targets(
    rows: &[Shown],
    right: usize,
    order: HintOrder,
    spans: &[(usize, Vec<(usize, usize)>)],
) -> Vec<Target> {
    let mut targets = Vec::new();
    let mut labelled: Option<(usize, usize)> = None;
    for (y, row) in rows.iter().enumerate() {
        let Shown::Text(r) = row else {
            continue;
        };
        let Some((_, spans)) = spans.iter().find(|(l, _)| *l == r.line) else {
            continue;
        };
        let (seg, xs) = (r.segment(), r.ln.cells());
        let shown = r.x0 + r.held.text.0..r.x0 + right.min(r.held.text.1);
        for &(start, end) in spans {
            // A row above has its label.
            if labelled.is_some_and(|at| at >= (r.line, start)) {
                continue;
            }
            // Its screen column in the pinned columns, which stay while
            // the text scrolls under them, else in the text's.
            let held = r.held;
            let pinned = xs[seg.start] + held.from..xs[seg.start] + held.from + held.cols;
            let column = |i: usize| {
                if !layout::glyph_start(xs, i) {
                    return None;
                }
                if held.on() && pinned.contains(&xs[i]) {
                    return Some(held.at + xs[i] - pinned.start);
                }
                shown.contains(&xs[i]).then(|| xs[i] - r.x0)
            };
            let mut on_row = start.max(seg.start)..end.min(seg.end);
            if let Some((i, x)) = on_row.find_map(|i| Some((i, column(i)?))) {
                let pos = Pos {
                    line: r.line,
                    col: i,
                };
                targets.push(Target {
                    y,
                    x,
                    pos,
                    on_match: false,
                });
                labelled = Some((r.line, start));
            }
        }
    }
    // Pinned at the right, a line's first chars are its last cells.
    targets.sort_by_key(|t| (t.y, t.x));
    fit(targets, right, order)
}

impl<T: Terminal> App<T> {
    /// Labels the matches or lines shown, or with `links` the links,
    /// unless none is.
    pub(super) fn open_hints(&mut self, links: bool) -> Flow {
        let mut h = Hints {
            typed: String::new(),
            edition: self.views.shown.edition(),
            found: Vec::new(),
            links,
        };
        if self.hint_targets(&mut h).is_empty() {
            let what = if links { "links" } else { "lines" };
            return Flow::Fail(format!("no {what} to label"));
        }
        self.end_drag();
        self.hint = Some(h);
        Flow::Continue
    }

    /// The highlighted search's matches shown, top down, left to
    /// right; with none, each line's first row shown.
    fn hint_targets(&mut self, h: &mut Hints) -> Vec<Target> {
        let v = &mut self.views.shown;
        // Another text's lines are not these.
        if h.edition != v.edition() {
            h.edition = v.edition();
            h.found.clear();
        }
        let mut walk = v.shown_rows();
        let rows: Vec<Shown> = iter::from_fn(|| walk.next(v)).collect();
        let right = v.geometry().wrap_cols();
        if h.links {
            let order = self.settings.hint_order;
            let mut spans: Vec<(usize, Vec<(usize, usize)>)> = Vec::new();
            for row in &rows {
                let Shown::Text(r) = row else {
                    continue;
                };
                if spans.last().is_none_or(|(l, _)| *l != r.line) {
                    spans.push((r.line, self.link_spans(r.line)));
                }
            }
            return link_targets(&rows, right, order, &spans);
        }
        // A line's matches are those found when its label was first
        // drawn, none if out of time then: a label stays on its target.
        if v.highlight() && !v.matcher().is_empty() {
            let mut text = std::mem::take(&mut self.scratch);
            for row in &rows {
                let Shown::Text(r) = row else {
                    continue;
                };
                if h.found.iter().any(|(l, _)| *l == r.line) {
                    continue;
                }
                v.buf().text(r.line, &mut text);
                let found = match v.hay(r.line, &text, &self.step) {
                    Ok(hay) => v.matcher().starts_in(&hay),
                    Err(_) => Vec::new(),
                };
                h.found.push((r.line, found));
            }
            self.scratch = text;
        }
        let order = self.settings.hint_order;
        targets(&rows, v.buf(), right, order, &h.found)
    }

    /// The labels left for what was typed: the part still to type, and
    /// where it goes.
    fn hints(&mut self) -> Vec<(String, Target)> {
        let Some(mut h) = self.hint.take() else {
            return Vec::new();
        };
        let targets = self.hint_targets(&mut h);
        let left = ordered(targets.len(), self.settings.hint_order)
            .into_iter()
            .zip(targets)
            .filter_map(|(l, t)| Some((l?.strip_prefix(&h.typed)?.to_string(), t)))
            .collect();
        self.hint = Some(h);
        left
    }

    /// The tutorial's sample has at most one short label per line.
    pub(super) fn hint_on_line(&mut self, line: usize) -> Option<char> {
        self.hints()
            .into_iter()
            .find(|(_, t)| t.pos.line == line)?
            .0
            .chars()
            .next()
    }

    /// A key while the labels are up: a label's character narrows them,
    /// and the last goes to its line. Any other key takes them down and
    /// does nothing else.
    pub(super) fn hint_key(&mut self, k: Key) -> Flow {
        let Some(mut h) = self.hint.take() else {
            return Flow::Continue;
        };
        let k = k.normalized();
        let KeyCode::Char(c) = k.code else {
            return Flow::Continue;
        };
        if k.mods != Mods::NONE || !c.is_ascii() || !ALPHABET.contains(&(c as u8)) {
            return Flow::Continue;
        }
        h.typed.push(c);
        self.hint = Some(h);
        let left = self.hints();
        match &left[..] {
            [(rest, t)] if rest.is_empty() => {
                self.hint = None;
                self.go_hint(*t);
            }
            [] => self.hint = None,
            _ => {}
        }
        Flow::Continue
    }

    /// Goes to `t`; a match counts as one a search landed on, so n and
    /// N step from it.
    fn go_hint(&mut self, t: Target) {
        self.views.shown.go(Motion::To(t.pos), false);
        if self.views.role() == Role::List {
            self.jump();
        } else if t.on_match {
            self.views.shown.recount(&self.step);
        }
    }

    /// Draws the labels over the start of what they go to.
    pub(super) fn draw_hints(&mut self, g: &mut Grid) {
        let st = self.theme()[Element::Hint];
        let area = self.views.shown.geometry().text_area();
        for (label, t) in self.hints() {
            for (i, c) in label.chars().enumerate() {
                let x = (t.x + i) as isize;
                area.put(g, x, t.y, c.encode_utf8(&mut [0; 4]), st, None);
            }
        }
    }
}
