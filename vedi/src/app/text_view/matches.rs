//! A regex's matches in lines of the view's text, kept for whoever
//! asks for a line again: the frame that highlights it, the hints, the
//! list's pointer, the count. A plain search's are found where they
//! are asked for, and nothing is kept.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

use crate::text::jobs::{OutOfTime, Slot, Step};
use crate::text::search::{Hay, Matcher};

/// The most lines kept for a matcher: more than a screen shows.
const KEPT: usize = 1024;

/// The most searches left waiting for a matcher. Past it, the matches
/// that are in are kept; of the searches still under way, the one for
/// the line asked for longest ago is stopped.
const WAITING: usize = 8;

/// The most matchers lines are kept for: a list's query and a search
/// made in the list.
const MATCHERS: usize = 2;

#[derive(Default)]
pub struct Matches {
    /// The text's edition the lines are of.
    edition: usize,
    /// The matcher asked for last at the end.
    of: Vec<Of>,
}

struct Of {
    /// Each line's search is this matcher's, so one left waiting is
    /// taken up whichever copy of the matcher asks.
    m: Matcher,
    /// A line's matches and a hash of its text then: a line still
    /// being read grows, and a file changed in place is read again
    /// with no new edition.
    lines: BTreeMap<usize, (u64, Vec<Range<usize>>)>,
    /// The searches out of time, each with its line and the hash of
    /// the text searched, the line asked for last at the end.
    waiting: Vec<(usize, u64, Slot)>,
}

impl Matches {
    /// Line `li`, `text` in the text's `edition`, made ready for `m`,
    /// as `Matcher::hay` makes it: a regex's matches are those kept,
    /// or found as `step` says and kept. Out of time, the search waits
    /// here for the line to be asked for again.
    pub fn hay<'t>(
        &mut self,
        m: &Matcher,
        edition: usize,
        li: usize,
        text: &'t [char],
        step: &Step,
    ) -> Result<Hay<'t>, OutOfTime> {
        if !m.on_worker() {
            return m.hay(text, step, &mut Slot::default());
        }
        if self.edition != edition {
            self.edition = edition;
            self.of.clear();
        }
        match self.of.iter().position(|of| of.m.same(m)) {
            Some(i) => {
                let of = self.of.remove(i);
                self.of.push(of);
            }
            None => {
                if self.of.len() == MATCHERS {
                    self.of.remove(0);
                }
                self.of.push(Of {
                    m: m.clone(),
                    lines: BTreeMap::new(),
                    waiting: Vec::new(),
                });
            }
        }
        self.of.last_mut().expect("pushed").hay(li, text, step)
    }
}

impl Of {
    fn hay<'t>(&mut self, li: usize, text: &'t [char], step: &Step) -> Result<Hay<'t>, OutOfTime> {
        let mut hash = DefaultHasher::new();
        text.hash(&mut hash);
        let hash = hash.finish();
        if let Some((of, found)) = self.lines.get(&li)
            && *of == hash
        {
            return Ok(Hay::Found(found.clone()));
        }
        let mut job = match self.waiting.iter().position(|(l, ..)| *l == li) {
            Some(i) => self.waiting.remove(i).2,
            None => Slot::default(),
        };
        let hay = self.m.hay(text, step, &mut job);
        match &hay {
            Ok(Hay::Found(found)) => self.keep(li, hash, found.clone()),
            Ok(Hay::Text(_)) => {}
            Err(_) if job.waits() => {
                self.waiting.push((li, hash, job));
                if self.waiting.len() > WAITING {
                    self.keep_found();
                }
                if self.waiting.len() > WAITING {
                    self.waiting.remove(0);
                }
            }
            Err(_) => {}
        }
        hay
    }

    /// Keeps the matches of the searches left waiting that are in by
    /// now. A frame leaves more lines than `WAITING`, and asks for a
    /// line again only after the rest: stopped by then, its search
    /// would be made again in every frame, and never taken.
    fn keep_found(&mut self) {
        for (li, hash, mut job) in std::mem::take(&mut self.waiting) {
            match Matcher::left_in(&mut job) {
                Some(found) => self.keep(li, hash, found),
                None => self.waiting.push((li, hash, job)),
            }
        }
    }

    /// Keeps line `li`'s matches; past `KEPT`, without those of the
    /// line farthest from it, which a screen at `li` does not show.
    fn keep(&mut self, li: usize, hash: u64, found: Vec<Range<usize>>) {
        self.lines.insert(li, (hash, found));
        if self.lines.len() > KEPT {
            let first = *self.lines.first_key_value().expect("not empty").0;
            let last = *self.lines.last_key_value().expect("not empty").0;
            if li - first >= last - li {
                self.lines.pop_first();
            } else {
                self.lines.pop_last();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::jobs::Pool;
    use crate::text::search::Mode;
    use std::sync::Arc;
    use std::time::Duration;

    fn regex(pattern: &str) -> Matcher {
        let mode = Mode {
            regex: true,
            ..Mode::default()
        };
        Matcher::new(&pattern.into(), mode)
    }

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    /// Where each match starts and ends.
    fn found(hay: Result<Hay, OutOfTime>) -> Vec<(usize, usize)> {
        match hay {
            Ok(Hay::Found(found)) => found.iter().map(|r| (r.start, r.end)).collect(),
            _ => panic!("no matches"),
        }
    }

    /// A line asked for again has the matches kept, whatever the
    /// workers are at. Another text there, as a file changed in place
    /// has, a line grown, another edition and another matcher are
    /// searched.
    #[test]
    fn a_line_asked_for_again_is_not_searched_again() {
        let mut step = Step::new(Pool::new(Arc::new(|| {})));
        let mut kept = Matches::default();
        let (m, text) = (regex("b+"), chars("abba"));
        assert_eq!(found(kept.hay(&m, 0, 3, &text, &step)), [(1, 3)]);
        // A line searched from here on is out of time.
        let _held = step.hold();
        step.begin(Some(Duration::ZERO));
        assert_eq!(found(kept.hay(&m, 0, 3, &text, &step)), [(1, 3)]);
        assert_eq!(found(kept.hay(&regex("b+"), 0, 3, &text, &step)), [(1, 3)]);
        assert!(kept.hay(&m, 0, 3, &chars("bbaa"), &step).is_err());
        assert!(kept.hay(&m, 0, 3, &chars("abbab"), &step).is_err());
        assert!(kept.hay(&regex("a"), 0, 3, &text, &step).is_err());
        assert_eq!(found(kept.hay(&m, 0, 3, &text, &step)), [(1, 3)]);
        assert!(kept.hay(&m, 1, 3, &text, &step).is_err());
    }

    /// Past `KEPT`, the lines nearest the one asked for are kept.
    #[test]
    fn the_lines_farthest_from_the_one_asked_for_go() {
        let (mut kept, step) = (Matches::default(), Step::default());
        let (m, text) = (regex("b"), chars("b"));
        for li in 0..=KEPT {
            found(kept.hay(&m, 0, li, &text, &step));
        }
        let lines = &kept.of[0].lines;
        assert_eq!(lines.len(), KEPT);
        assert!(!lines.contains_key(&0) && lines.contains_key(&KEPT));
        found(kept.hay(&m, 0, 0, &text, &step));
        let lines = &kept.of[0].lines;
        assert!(lines.contains_key(&0) && !lines.contains_key(&KEPT));
    }

    /// A plain search keeps nothing.
    #[test]
    fn a_plain_search_is_made_where_it_is_asked_for() {
        let (mut kept, step) = (Matches::default(), Step::default());
        let m = Matcher::new(&"b".into(), Mode::default());
        assert!(matches!(
            kept.hay(&m, 0, 0, &chars("abc"), &step),
            Ok(Hay::Text(_))
        ));
        assert!(kept.of.is_empty());
    }

    /// A pass over more lines than `WAITING`, each out of time, comes
    /// back to a line after the rest: its matches, in since, are kept
    /// for it, and the line is not searched again.
    #[test]
    fn more_lines_than_wait_keep_their_matches() {
        let (tx, woken) = std::sync::mpsc::channel();
        let mut step = Step::new(Pool::new(Arc::new(move || _ = tx.send(()))));
        let mut kept = Matches::default();
        let (m, text) = (regex("b+"), chars("abba"));
        step.begin(Some(Duration::ZERO));
        for li in 0..=WAITING {
            assert!(kept.hay(&m, 0, li, &text, &step).is_err());
            // Its search ends before the next line is asked for.
            woken.recv_timeout(Duration::from_secs(10)).expect("a wake");
            step.woken();
        }
        for li in 0..=WAITING {
            let hay = kept.hay(&m, 0, li, &text, &step);
            assert!(hay.is_ok(), "line {li} is searched again");
            assert_eq!(found(hay), [(1, 3)]);
        }
    }
}
