//! Plain substrings or regular expressions in the buffer, ignoring
//! case or not, or the lines without one.

use std::borrow::Cow;
use std::fmt;
use std::ops::Range;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Instant;

use memchr::memmem::Finder;
use regex::{Regex, RegexBuilder};
use regex_syntax::ast::{
    self, Ast, ClassAscii, ClassAsciiKind, ClassSet, ClassSetItem, ClassUnicode, ClassUnicodeKind,
};
use regex_syntax::hir::literal::{ExtractKind, Extractor};

use crate::text::ansi;
use crate::text::buffer::{self, Buffer, Pos};
use crate::text::index::BLOCK_LINES;
use crate::text::jobs::{self, OutOfTime, Slot, Step};

/// When a search tells case apart.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum Case {
    /// Only for a pattern with an upper-case letter.
    #[default]
    Smart,
    Sensitive,
    Insensitive,
}

impl FromStr for Case {
    type Err = ();

    fn from_str(s: &str) -> Result<Case, ()> {
        match s {
            "smart" => Ok(Case::Smart),
            "sensitive" => Ok(Case::Sensitive),
            "insensitive" => Ok(Case::Insensitive),
            _ => Err(()),
        }
    }
}

impl fmt::Display for Case {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Case::Smart => "smart",
            Case::Sensitive => "sensitive",
            Case::Insensitive => "insensitive",
        })
    }
}

/// What was typed at a search prompt.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Query {
    pub pattern: String,
    /// A line without a match matches, once, empty, at its start.
    pub negate: bool,
}

impl From<&str> for Query {
    fn from(pattern: &str) -> Query {
        Query {
            pattern: pattern.into(),
            negate: false,
        }
    }
}

/// How a pattern is read: the settings, which outlast a query.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub struct Mode {
    pub case: Case,
    /// A regular expression, not a plain string.
    pub regex: bool,
}

/// A query, read as its mode says.
#[derive(Clone, Debug)]
pub struct Matcher {
    query: Query,
    mode: Mode,
    kind: Kind,
}

#[derive(Clone, Debug)]
enum Kind {
    Plain(Plain),
    /// `None` when bytes cannot tell, as for `Plain`.
    Regex(Arc<Regex>, Option<Prefilter>),
    /// A regex that does not compile, and why: it matches nothing.
    Bad(String),
}

#[derive(Clone, Debug)]
struct Plain {
    pat: Vec<char>,
    fold: bool,
    /// `pat`'s, for finding it in a pass.
    borders: Vec<usize>,
    /// `pat` reversed, and its borders, for finding it going back.
    reversed: Vec<char>,
    reversed_borders: Vec<usize>,
    /// `None` when bytes cannot tell: folding past ASCII, or U+FFFD,
    /// which stands for any invalid byte.
    bytes: Option<Prefilter>,
}

/// For ruling lines out by their bytes, undecoded.
#[derive(Clone, Debug)]
struct Prefilter {
    /// Every match holds one of these, in UTF-8, lowered when folding:
    /// a plain pattern itself, or a regex's prefixes or suffixes.
    lits: Vec<Vec<u8>>,
    /// One for each literal.
    finders: Vec<Finder<'static>>,
    /// The first literal's, for counting its overlapping matches.
    borders: Vec<usize>,
    /// Every matching line holds one of these: each literal's rarest
    /// byte, in both cases when folding.
    anchor: Vec<u8>,
    fold: bool,
    /// The chars past ASCII that, folding, match a letter of a literal.
    loose: Vec<String>,
    /// Holding the one literal is a match: a plain pattern's.
    sure: bool,
    /// No literal holds a byte of a line's ending, so none found in a
    /// block's bytes spans two lines or ends in an ending `body` drops.
    in_line: bool,
}

/// The most bytes of a block searched whole. Its text is copied to be
/// searched, so a block of long lines would take as much memory again
/// as all 64, where a line at a time takes one line's; and long lines
/// are few stops for their bytes, so they gain little.
const WHOLE_BLOCK: usize = 1 << 20;

/// What a block's bytes say of its lines, read in one pass.
struct Hits {
    /// How many literals start in each line, when counted; else whether
    /// one does.
    lines: [usize; BLOCK_LINES],
    any: bool,
    /// A line holding the literal matches as many times.
    sure: bool,
}

impl Hits {
    fn line(&self, j: usize) -> Bytes {
        match self.lines[j] {
            0 => Bytes::Miss,
            n if self.sure => Bytes::Match(n),
            _ => Bytes::Maybe,
        }
    }
}

impl Prefilter {
    /// `None` when bytes cannot tell: an empty literal, folding past
    /// ASCII, or U+FFFD, which stands for any invalid byte. `loose` pairs
    /// an ASCII letter with the char past ASCII that matches it when
    /// folding: a line may hold that char in place of the letter's byte.
    fn new(lits: Vec<Vec<u8>>, fold: bool, loose: &[(u8, char)], sure: bool) -> Option<Prefilter> {
        let mut anchor = Vec::new();
        let mut stand_ins = Vec::new();
        for l in &lits {
            if l.is_empty() || contains(l, "\u{FFFD}".as_bytes()) || fold && !l.is_ascii() {
                return None;
            }
            let mut best = None;
            for &c in l {
                // The char standing in holds no such byte, so it is no anchor.
                if let Some(&(_, ch)) = loose.iter().find(|(l, _)| fold && *l == c) {
                    stand_ins.push(ch.to_string());
                    continue;
                }
                if best.is_none_or(|a| rarity(c) >= rarity(a)) {
                    best = Some(c);
                }
            }
            let a = best?;
            anchor.push(a);
            if fold && a.is_ascii_lowercase() {
                anchor.push(a.to_ascii_uppercase());
            }
            // A cursor forward, ESC [ C, draws spaces the bytes do not hold.
            if a == b' ' {
                anchor.push(0x1b);
            }
        }
        anchor.sort_unstable();
        anchor.dedup();
        stand_ins.sort_unstable();
        stand_ins.dedup();
        Some(Prefilter {
            finders: lits.iter().map(|l| Finder::new(l).into_owned()).collect(),
            borders: borders(&lits[0]),
            in_line: !lits.iter().flatten().any(|c| matches!(c, b'\n' | b'\r')),
            lits,
            anchor,
            fold,
            loose: stand_ins,
            sure,
        })
    }

    /// For a regex: the prefixes or suffixes every match has, whichever
    /// are longer, when few enough to look for. They are taken with the
    /// regex's own folding, which applies before a class's set
    /// operations, and then lowered, so their cases come together.
    fn regex(pattern: &str, fold: bool) -> Option<Prefilter> {
        const MAX_LITS: usize = 8;
        let hir = regex_syntax::ParserBuilder::new()
            .case_insensitive(fold)
            .build()
            .parse(pattern)
            .ok()?;
        let (min, lits) = [ExtractKind::Prefix, ExtractKind::Suffix]
            .into_iter()
            .filter_map(|kind| {
                let seq = Extractor::new().kind(kind).extract(&hir);
                let mut lits = (seq.literals()?.iter())
                    .map(|l| whole_chars(l.as_bytes(), fold))
                    .collect::<Option<Vec<_>>>()?;
                lits.sort_unstable();
                lits.dedup();
                let min = lits.iter().map(Vec::len).min()?;
                (lits.len() <= MAX_LITS).then_some((min, lits))
            })
            .max_by_key(|(min, _)| *min)?;
        if min == 0 {
            return None;
        }
        // Simple case folding, the regex's, takes only two chars past
        // ASCII to an ASCII letter: K (Kelvin sign) to k and ſ (long s)
        // to s. regex_folds_two_chars_to_ascii holds it to that.
        Prefilter::new(lits, fold, &[(b'k', '\u{212A}'), (b's', '\u{17F}')], false)
    }

    /// Whether `b` holds a char that stands in for a literal's letter:
    /// one in the text is whole in the bytes.
    #[cold]
    #[inline(never)]
    fn stand_in(&self, b: &[u8]) -> bool {
        self.loose.iter().any(|ch| contains(b, ch.as_bytes()))
    }

    /// Whether `b` holds one of the literals.
    fn holds(&self, b: &[u8]) -> bool {
        self.finders.iter().any(|f| f.find(b).is_some())
    }

    /// How many times the first literal starts in `b`, overlapping.
    fn occurrences(&self, b: &[u8]) -> usize {
        // One that cannot overlap itself has only the matches memmem finds.
        if self.borders.last() == Some(&0) {
            return self.finders[0].find_iter(b).count();
        }
        starts(&self.lits[0], &self.borders, b.iter().copied()).count()
    }

    fn anchored(&self, b: &[u8]) -> bool {
        self.anchor.iter().any(|c| b.contains(c))
    }

    /// `Matcher::by_bytes` for each line of a block, `raw`, at once:
    /// one search of the whole block where a line at a time would stop
    /// at each line an anchor is on. `None` when the block's bytes
    /// cannot tell as a whole, or are more than `WHOLE_BLOCK`, and each
    /// line's must.
    fn block(&self, raw: &[u8], text: &mut Vec<u8>, literal: bool, count: bool) -> Option<Hits> {
        if !self.in_line || raw.len() > WHOLE_BLOCK {
            return None;
        }
        if literal {
            text.clear();
            text.extend_from_slice(raw);
        } else if !ansi::strip_block(raw, text) {
            return None;
        }
        let (dropped, high) = survey(text, self.fold);
        // As for a line: a control dropped from the text, a C1 or a
        // char standing in for a letter leaves the bytes unable to tell.
        if dropped && !literal {
            return None;
        }
        if high {
            let c1 = |i: usize| text.get(i + 1).is_some_and(|c| (0x80..=0x9f).contains(c));
            if memchr::memchr_iter(0xc2, text).any(c1) {
                return None;
            }
            if !self.loose.is_empty() && self.stand_in(text) {
                return None;
            }
        }
        // Stray bytes an escape kept apart may meet once it is stripped
        // and look like a char past ASCII.
        let joins = !literal && !self.lits[0].is_ascii() && text.len() != raw.len();
        let mut hits = Hits {
            lines: [0; BLOCK_LINES],
            any: false,
            sure: self.sure && !joins,
        };
        let text = text.as_slice();
        let end =
            |from: usize| memchr::memchr(b'\n', &text[from..]).map_or(text.len(), |i| from + i);
        if self.sure && count {
            // The line a match starts in is the one whose end comes
            // next; a line is passed once, however many it holds.
            let (mut line, mut eol) = (0, end(0));
            let mut add = |at: usize| {
                while at > eol {
                    line += 1;
                    eol = end(eol + 1);
                }
                if let Some(n) = hits.lines.get_mut(line) {
                    *n += 1;
                    hits.any = true;
                }
            };
            // One that cannot overlap itself has only the matches memmem finds.
            if self.borders.last() == Some(&0) {
                self.finders[0].find_iter(text).for_each(&mut add);
            } else {
                starts(&self.lits[0], &self.borders, text.iter().copied()).for_each(&mut add);
            }
            return Some(hits);
        }
        for f in &self.finders {
            let (mut line, mut pos, mut eol) = (0, 0, end(0));
            while let Some(i) = f.find(&text[pos..]) {
                while pos + i > eol {
                    line += 1;
                    eol = end(eol + 1);
                }
                if let Some(n) = hits.lines.get_mut(line) {
                    *n = 1;
                    hits.any = true;
                }
                // The line's other matches say no more.
                if eol == text.len() {
                    break;
                }
                (line, pos, eol) = (line + 1, eol + 1, end(eol + 1));
            }
        }
        Some(hits)
    }
}

/// Whether `text` holds a control a line's text drops, and a byte past
/// ASCII; lowers its ASCII letters when `fold`. Written with no branch
/// and no early exit, so the compiler makes it a loop over many bytes
/// at once: it reads every block a search does not rule out.
fn survey(text: &mut [u8], fold: bool) -> (bool, bool) {
    let dropped = |c: u8| (c < 0x20) & (c != b'\t') & (c != b'\n') & (c != b'\r') | (c == 0x7f);
    let (mut ctl, mut all) = (false, 0);
    if fold {
        for c in text.iter_mut() {
            ctl |= dropped(*c);
            all |= *c;
            *c |= u8::from(c.is_ascii_uppercase()) << 5;
        }
    } else {
        for &c in text.iter() {
            ctl |= dropped(c);
            all |= c;
        }
    }
    (ctl, all >= 0x80)
}

/// `char`'s simple lower case, the full mapping's first char: one char
/// for one keeps a match's length, and only İ lowers to more than one.
fn lower(c: char) -> char {
    match c {
        // Σ lowers to σ alone, so a word's final ς would match no capital.
        'ς' => 'σ',
        _ => c.to_lowercase().next().unwrap_or(c),
    }
}

/// The usual bytes of text, from the most frequent.
const COMMON: &[u8] = b" etaoinsr0123456789hld.-_/cumfpgwybvkxjqz";

/// How seldom text holds `c`; a byte not in `COMMON` is rarest.
fn rarity(c: u8) -> usize {
    COMMON.iter().position(|&x| x == c).unwrap_or(COMMON.len())
}

/// For each prefix of `pat`, how long its longest border is: a shorter
/// prefix that is also its suffix. A match that fails past a prefix goes
/// on from its border, so a search reads each item once.
fn borders<T: PartialEq>(pat: &[T]) -> Vec<usize> {
    let mut b = vec![0; pat.len()];
    let mut k = 0;
    for i in 1..pat.len() {
        while k > 0 && pat[i] != pat[k] {
            k = b[k - 1];
        }
        if pat[i] == pat[k] {
            k += 1;
        }
        b[i] = k;
    }
    b
}

/// The starts of `pat`'s matches in `hay`, overlapping, in one pass;
/// `borders` is `pat`'s. An empty `pat` matches nowhere.
struct Starts<'p, T, I> {
    pat: &'p [T],
    borders: &'p [usize],
    hay: I,
    /// Items read.
    at: usize,
    /// How much of `pat` the items before `at` end with.
    k: usize,
}

fn starts<'p, T, I>(pat: &'p [T], borders: &'p [usize], hay: I) -> Starts<'p, T, I> {
    Starts {
        pat,
        borders,
        hay,
        at: 0,
        k: 0,
    }
}

impl<T: PartialEq, I: Iterator<Item = T>> Iterator for Starts<'_, T, I> {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        let n = self.pat.len();
        if n == 0 {
            return None;
        }
        for c in self.hay.by_ref() {
            self.at += 1;
            while self.k > 0 && c != self.pat[self.k] {
                self.k = self.borders[self.k - 1];
            }
            if c == self.pat[self.k] {
                self.k += 1;
            }
            if self.k == n {
                self.k = self.borders[n - 1];
                return Some(self.at - n);
            }
        }
        None
    }
}

/// The whole chars of an extracted literal, which may be cut inside
/// one: part of a char may be part of U+FFFD, which a bad byte decodes
/// to and so holds none of. Folding, K and ſ become the letters they
/// match, and ASCII is lowered.
fn whole_chars(b: &[u8], fold: bool) -> Option<Vec<u8>> {
    let start = (b.iter())
        .position(|&c| !(0x80..0xc0).contains(&c))
        .unwrap_or(b.len());
    let b = &b[start..];
    let s = match std::str::from_utf8(b) {
        Ok(s) => s,
        Err(e) if e.error_len().is_none() => std::str::from_utf8(&b[..e.valid_up_to()]).ok()?,
        Err(_) => return None,
    };
    if !fold {
        return Some(s.as_bytes().to_vec());
    }
    let s: String = (s.chars())
        .map(|c| match c {
            '\u{212A}' => 'k',
            '\u{17F}' => 's',
            c => c.to_ascii_lowercase(),
        })
        .collect();
    Some(s.into_bytes())
}

/// `contains`, ignoring ASCII case when `fold`, for a lowered `needle`.
fn contains_fold(hay: &[u8], needle: &[u8], fold: bool) -> bool {
    if !fold {
        return contains(hay, needle);
    }
    let Some((&first, rest)) = needle.split_first() else {
        return true;
    };
    let upper = first.to_ascii_uppercase();
    let mut h = hay;
    while let Some(i) = h.iter().position(|&c| c == first || c == upper) {
        if h[i + 1..]
            .get(..rest.len())
            .is_some_and(|t| t.eq_ignore_ascii_case(rest))
        {
            return true;
        }
        h = &h[i + 1..];
    }
    false
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    memchr::memmem::find(hay, needle).is_some()
}

impl Plain {
    fn new(pattern: &str, fold: bool) -> Plain {
        let mut pat: Vec<char> = pattern.chars().collect();
        if fold {
            pat.iter_mut().for_each(|c| *c = lower(*c));
        }
        let raw = pat.iter().collect::<String>().into_bytes();
        // `lower` takes only two chars past ASCII to an ASCII letter:
        // K (Kelvin sign) to k and İ (I with dot above) to i, the first
        // of the two it lowers to. only_two_chars_fold_to_ascii holds it
        // to that.
        let bytes = Prefilter::new(
            vec![raw],
            fold,
            &[(b'k', '\u{212A}'), (b'i', '\u{130}')],
            true,
        );
        let borders = borders(&pat);
        let reversed: Vec<char> = pat.iter().rev().copied().collect();
        let reversed_borders = self::borders(&reversed);
        Plain {
            pat,
            fold,
            borders,
            reversed,
            reversed_borders,
            bytes,
        }
    }

    /// `text`'s chars as the pattern is compared with them.
    fn folded<'t>(&self, text: &'t [char]) -> impl DoubleEndedIterator<Item = char> + 't {
        let fold = self.fold;
        text.iter().map(move |&c| if fold { lower(c) } else { c })
    }

    fn find(&self, text: &[char], from: usize) -> Option<usize> {
        let i = starts(&self.pat, &self.borders, self.folded(text.get(from..)?)).next()?;
        Some(from + i)
    }

    /// Read back from `before`, the first match is the nearest.
    fn find_last(&self, text: &[char], before: usize) -> Option<usize> {
        let n = self.pat.len();
        // A match starting before `before` ends by the char before it plus
        // the pattern's length.
        let end = before
            .checked_add(n.checked_sub(1)?)
            .map_or(text.len(), |e| e.min(text.len()));
        let back = self.folded(&text[..end]).rev();
        let i = starts(&self.reversed, &self.reversed_borders, back).next()?;
        Some(end - i - n)
    }

    fn starts<'t>(&'t self, text: &'t [char]) -> impl Iterator<Item = usize> + 't {
        starts(&self.pat, &self.borders, self.folded(text))
    }
}

/// Whether `pattern`, a regex, names an upper-case letter itself, not
/// by an escape such as \S, or a class of one case, as \p{Lu} or
/// [[:lower:]], which ignoring case would widen to both. One that does
/// not parse is taken as plain text.
fn names_upper(pattern: &str) -> bool {
    fn cased(u: &ClassUnicode) -> bool {
        let one = |s: &str| {
            let s: String = s
                .chars()
                .filter(|c| !matches!(c, ' ' | '_' | '-'))
                .flat_map(char::to_lowercase)
                .collect();
            matches!(
                s.as_str(),
                "lu" | "ll"
                    | "lt"
                    | "lc"
                    | "l&"
                    | "uppercaseletter"
                    | "lowercaseletter"
                    | "titlecaseletter"
                    | "casedletter"
                    | "uppercase"
                    | "lowercase"
                    | "upper"
                    | "lower"
            )
        };
        match &u.kind {
            ClassUnicodeKind::OneLetter(_) => false,
            ClassUnicodeKind::Named(n) => one(n),
            ClassUnicodeKind::NamedValue { name, value, .. } => one(name) || one(value),
        }
    }
    fn ascii(a: &ClassAscii) -> bool {
        matches!(a.kind, ClassAsciiKind::Upper | ClassAsciiKind::Lower)
    }
    fn set(s: &ClassSet) -> bool {
        match s {
            ClassSet::Item(i) => item(i),
            ClassSet::BinaryOp(op) => set(&op.lhs) || set(&op.rhs),
        }
    }
    fn item(i: &ClassSetItem) -> bool {
        match i {
            ClassSetItem::Literal(l) => l.c.is_uppercase(),
            ClassSetItem::Range(r) => r.start.c.is_uppercase() || r.end.c.is_uppercase(),
            ClassSetItem::Bracketed(b) => set(&b.kind),
            ClassSetItem::Union(u) => u.items.iter().any(item),
            ClassSetItem::Unicode(u) => cased(u),
            ClassSetItem::Ascii(a) => ascii(a),
            _ => false,
        }
    }
    fn walk(a: &Ast) -> bool {
        match a {
            Ast::Literal(l) => l.c.is_uppercase(),
            Ast::ClassBracketed(b) => set(&b.kind),
            Ast::ClassUnicode(u) => cased(u),
            Ast::Repetition(r) => walk(&r.ast),
            Ast::Group(g) => walk(&g.ast),
            Ast::Alternation(x) => x.asts.iter().any(walk),
            Ast::Concat(x) => x.asts.iter().any(walk),
            _ => false,
        }
    }
    match ast::parse::Parser::new().parse(pattern) {
        Ok(a) => walk(&a),
        Err(_) => pattern.chars().any(char::is_uppercase),
    }
}

/// Every match of `re` in `text`, in chars: none overlap, and one may
/// be empty.
fn regex_ranges(re: &Regex, text: &[char]) -> Vec<Range<usize>> {
    jobs::ranges(re, &text.iter().collect::<String>())
}

/// A line made ready for a matcher: for a regex, its matches, found
/// on a worker that may run out of time.
pub enum Hay<'t> {
    Text(&'t [char]),
    Found(Vec<Range<usize>>),
}

impl Default for Matcher {
    fn default() -> Matcher {
        Matcher::new(&Query::default(), Mode::default())
    }
}

impl Matcher {
    pub fn new(query: &Query, mode: Mode) -> Matcher {
        let pattern = query.pattern.as_str();
        let upper = || match mode.regex {
            true => names_upper(pattern),
            false => pattern.chars().any(char::is_uppercase),
        };
        let fold = match mode.case {
            Case::Smart => !upper(),
            Case::Sensitive => false,
            Case::Insensitive => true,
        };
        let kind = if !mode.regex {
            Kind::Plain(Plain::new(pattern, fold))
        } else {
            match RegexBuilder::new(pattern).case_insensitive(fold).build() {
                Ok(re) => Kind::Regex(Arc::new(re), Prefilter::regex(pattern, fold)),
                Err(e) => {
                    let e = e.to_string();
                    let why = e.lines().last().unwrap_or_default();
                    Kind::Bad(why.trim_start_matches("error: ").to_string())
                }
            }
        };
        Matcher {
            query: query.clone(),
            mode,
            kind,
        }
    }

    /// The query's pattern.
    pub fn pattern(&self) -> &str {
        &self.query.pattern
    }

    pub fn query(&self) -> &Query {
        &self.query
    }

    /// The pattern after the prompt that took it, as the status line
    /// names it, the two after a ! when negated.
    pub fn said(&self, prompt: &str) -> String {
        let not = if self.query.negate { "!" } else { "" };
        format!("{not}{prompt}{}", self.query.pattern)
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Why a regex does not compile.
    pub fn error(&self) -> Option<&str> {
        match &self.kind {
            Kind::Bad(e) => Some(e),
            _ => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.query.pattern.is_empty()
    }

    /// Whether `self` and `other` are one search: the same query, read
    /// the same way.
    pub fn same(&self, other: &Matcher) -> bool {
        self.query == other.query && self.mode == other.mode
    }

    /// Whether a line holding `self`'s match holds `old`'s, so the
    /// lines matching `old` are all `self` can match.
    pub fn narrows(&self, old: &Matcher) -> bool {
        !self.query.negate
            && !old.query.negate
            && matches!(self.kind, Kind::Plain(_))
            && matches!(old.kind, Kind::Plain(_))
            && self.mode == old.mode
            && !old.is_empty()
            && self.pattern().contains(old.pattern())
    }

    fn prefilter(&self) -> Option<&Prefilter> {
        match &self.kind {
            Kind::Plain(p) => p.bytes.as_ref(),
            Kind::Regex(_, bytes) => bytes.as_ref(),
            _ => None,
        }
    }

    /// Whether the `body` of a line, undecoded, holds a match. `literal`
    /// is the buffer's: the text is then every byte. Decoding keeps a
    /// valid char's bytes whole and an ASCII byte its own, so bytes
    /// holding the pattern are text holding it, unless a dropped control,
    /// a loose fold or a stripped escape could change the text.
    /// A match it holds counts them for `Need::Count`; a match start is
    /// a char's first byte in the bytes as in the text.
    fn by_bytes(&self, line: &[u8], scratch: &mut Vec<u8>, literal: bool, need: Need) -> Bytes {
        let Some(p) = self.prefilter() else {
            return Bytes::Maybe;
        };
        if !p.anchored(line) {
            return Bytes::Miss;
        }
        // A literal already in the bytes as they are can tell no more
        // than maybe, which needs no stripping.
        if !p.sure && p.lits.iter().any(|l| contains_fold(line, l, p.fold)) {
            return Bytes::Maybe;
        }
        let found = |b: &[u8]| match (p.sure, need) {
            (false, _) if p.holds(b) => Bytes::Maybe,
            (true, Need::Count) => match p.occurrences(b) {
                0 => Bytes::Miss,
                n => Bytes::Match(n),
            },
            (true, _) if p.holds(b) => Bytes::Match(1),
            _ => Bytes::Miss,
        };
        if literal {
            if !p.fold {
                // A C1 control (C2 80 to C2 9F) is dropped from literal
                // text too; contains is memchr, so ASCII pays little.
                let c1 = line.contains(&0xc2)
                    && line
                        .windows(2)
                        .any(|w| w[0] == 0xc2 && (0x80..=0x9f).contains(&w[1]));
                return if c1 { Bytes::Maybe } else { found(line) };
            }
            scratch.clear();
            scratch.extend_from_slice(line);
        } else {
            ansi::strip(line, scratch);
        }
        // Stray bytes an escape kept apart, decoded each alone, may meet
        // once it is stripped, or a repeat may copy one next to another,
        // and look like a char past ASCII.
        let joins = p.sure && !literal && !p.lits[0].is_ascii() && line.contains(&0x1b);
        if !p.loose.is_empty() && p.stand_in(scratch) {
            return Bytes::Maybe;
        }
        let mut prev = 0;
        for c in scratch.iter_mut() {
            match *c {
                // C1: dropped in every view.
                0x80..=0x9f if prev == 0xc2 => return Bytes::Maybe,
                // Dropped from the text, so a match may span it.
                0..0x20 | 0x7f if !literal && *c != b'\t' && *c != b'\r' => return Bytes::Maybe,
                b'A'..=b'Z' if p.fold => c.make_ascii_lowercase(),
                _ => {}
            }
            prev = *c;
        }
        match found(scratch) {
            Bytes::Match(_) if joins => Bytes::Maybe,
            b => b,
        }
    }

    /// `text` made ready for `find_in` and the rest: a regex's matches
    /// in it are found as `step` says. Out of time, the search is left
    /// in `job` for the next call to take up.
    pub fn hay<'t>(
        &self,
        text: &'t [char],
        step: &Step,
        job: &mut Slot,
    ) -> Result<Hay<'t>, OutOfTime> {
        match &self.kind {
            Kind::Regex(re, _) => {
                let mut found = step.run(re, vec![text.iter().collect()], job)?;
                Ok(Hay::Found(found.pop().unwrap_or_default()))
            }
            _ => Ok(Hay::Text(text)),
        }
    }

    /// The matches of a search `hay` left in `job`, if they are in by
    /// now.
    pub fn left_in(job: &mut Slot) -> Option<Vec<Range<usize>>> {
        job.found().map(|mut found| found.pop().unwrap_or_default())
    }

    /// A regex's matches in `hay`.
    fn regex_matches<'h>(re: &Regex, hay: &'h Hay) -> Cow<'h, [Range<usize>]> {
        match hay {
            Hay::Text(text) => Cow::Owned(regex_ranges(re, text)),
            Hay::Found(found) => Cow::Borrowed(found),
        }
    }

    /// The negated match on `hay`, if it is one to negate.
    fn negated(&self, hay: &Hay) -> Option<Option<usize>> {
        self.query.negate.then(|| match self.kind {
            Kind::Bad(_) => None,
            _ => self.found(hay, 0).is_none().then_some(0),
        })
    }

    /// The first match starting at or after `from`.
    pub fn find(&self, text: &[char], from: usize) -> Option<usize> {
        self.find_in(&Hay::Text(text), from)
    }

    pub fn find_in(&self, hay: &Hay, from: usize) -> Option<usize> {
        match self.negated(hay) {
            Some(m) => m.filter(|_| from == 0),
            None => self.found(hay, from),
        }
    }

    fn found(&self, hay: &Hay, from: usize) -> Option<usize> {
        match (&self.kind, hay) {
            (Kind::Plain(p), Hay::Text(text)) => p.find(text, from),
            (Kind::Regex(re, _), _) => Self::regex_matches(re, hay)
                .iter()
                .map(|r| r.start)
                .find(|&i| i >= from),
            _ => None,
        }
    }

    /// The last match starting before `before`.
    pub fn find_last(&self, text: &[char], before: usize) -> Option<usize> {
        self.find_last_in(&Hay::Text(text), before)
    }

    pub fn find_last_in(&self, hay: &Hay, before: usize) -> Option<usize> {
        if let Some(m) = self.negated(hay) {
            return m.filter(|_| before > 0);
        }
        match (&self.kind, hay) {
            (Kind::Plain(p), Hay::Text(text)) => p.find_last(text, before),
            (Kind::Regex(re, _), _) => Self::regex_matches(re, hay)
                .iter()
                .map(|r| r.start)
                .rfind(|&i| i < before),
            _ => None,
        }
    }

    /// Every match's start, ascending; plain matches may overlap.
    pub fn starts<'a>(&'a self, text: &'a [char]) -> impl Iterator<Item = usize> + 'a {
        let hay = Hay::Text(text);
        let negated = self.negated(&hay);
        let (plain, regex) = match &self.kind {
            _ if negated.is_some() => (None, None),
            Kind::Plain(p) => (Some(p.starts(text)), None),
            Kind::Regex(re, _) => (
                None,
                Some(regex_ranges(re, text).into_iter().map(|r| r.start)),
            ),
            Kind::Bad(_) => (None, None),
        };
        plain
            .into_iter()
            .flatten()
            .chain(regex.into_iter().flatten())
            .chain(negated.flatten())
    }

    /// `starts` in `hay`.
    pub fn starts_in(&self, hay: &Hay) -> Vec<usize> {
        match (&self.kind, hay) {
            (_, Hay::Text(text)) => self.starts(text).collect(),
            (Kind::Regex(re, _), _) => match self.negated(hay) {
                Some(m) => m.into_iter().collect(),
                None => Self::regex_matches(re, hay)
                    .iter()
                    .map(|r| r.start)
                    .collect(),
            },
            _ => Vec::new(),
        }
    }

    /// Every match, ascending by start, in chars.
    pub fn all(&self, text: &[char]) -> Vec<Range<usize>> {
        self.all_in(&Hay::Text(text))
    }

    pub fn all_in(&self, hay: &Hay) -> Vec<Range<usize>> {
        if let Some(m) = self.negated(hay) {
            return m.map(|i| i..i).into_iter().collect();
        }
        match (&self.kind, hay) {
            (Kind::Plain(p), Hay::Text(text)) => {
                self.starts(text).map(|i| i..i + p.pat.len()).collect()
            }
            (Kind::Regex(re, _), _) => Self::regex_matches(re, hay).into_owned(),
            _ => Vec::new(),
        }
    }

    /// Whether a search for it may run on a worker, and so run out of
    /// time.
    pub fn on_worker(&self) -> bool {
        self.regex().is_some()
    }

    /// The regex, when a search for it runs on a worker.
    fn regex(&self) -> Option<&Arc<Regex>> {
        match &self.kind {
            Kind::Regex(re, _) => Some(re),
            _ => None,
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Found {
    pub pos: Pos,
    /// The search went past the buffer's end, or its start.
    pub wrapped: bool,
}

/// What a line's bytes say of a match, undecoded.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Bytes {
    Miss,
    Maybe,
    /// How many matches, when asked; else at least one.
    Match(usize),
}

/// What a `scan` caller needs of a matching line.
#[derive(Copy, Clone, PartialEq, Eq)]
enum Need {
    /// That it matches.
    Line,
    /// How many matches it holds.
    Count,
    /// Where its matches are, which bytes tell only of a negated
    /// match: one, at column 0.
    Places,
}

/// Where a line's bytes are in the text, its `\n` among them when it
/// has one: `newline`.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Span {
    pub start: u64,
    pub len: usize,
    pub newline: bool,
}

/// A line as `scan` gives it: made ready for the matcher, or known by
/// its bytes to hold matches, as many as `Need::Count` asks.
enum Seen<'h, 't> {
    Text(&'h Hay<'t>),
    Sure(usize),
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum Dir {
    Forward,
    Back,
}

/// What `scan` does with a line its bytes did not rule out.
#[derive(Clone)]
enum Look {
    Sure(usize),
    /// Decoded from these bytes of the block.
    Decode(Range<usize>),
    /// Decoded from the buffer: the block's bytes could not be read.
    Unread,
}

/// Where a search ran out of time: the first line, in its direction,
/// not yet looked at.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Stopped(pub usize);

/// How many blocks a walk scans between reads of the clock.
const CLOCK_BLOCKS: usize = 8;

#[cold]
#[inline(never)]
fn past(until: Option<Instant>) -> bool {
    until.is_some_and(|u| Instant::now() >= u)
}

/// Searches lines whole, decoding only those whose bytes may match;
/// its buffers are reused from line to line.
struct Walk<'a> {
    buf: &'a Buffer,
    m: &'a Matcher,
    text: Vec<char>,
    raw: Vec<u8>,
    plain: Vec<u8>,
    plan: Vec<(usize, Look, Option<Span>)>,
    /// Blocks scanned: past the first, one is scanned only while the
    /// step has time, so a step makes progress and a large text ends
    /// none.
    blocks: usize,
    /// The step's deadline, when the walk began.
    until: Option<Instant>,
    step: &'a Step,
    /// Where a regex search out of time is left: a walk made again
    /// with it takes the search up.
    job: &'a mut Slot,
    /// `buf`'s, when the walk began.
    literal: bool,
}

impl<'a> Walk<'a> {
    fn new(buf: &'a Buffer, m: &'a Matcher, step: &'a Step, job: &'a mut Slot) -> Walk<'a> {
        Walk {
            buf,
            m,
            step,
            job,
            text: Vec::new(),
            raw: Vec::new(),
            plain: Vec::new(),
            plan: Vec::new(),
            blocks: 0,
            until: step.deadline(),
            literal: buf.literal(),
        }
    }

    /// Line `i` made ready for the matcher.
    fn hay(&mut self, i: usize) -> Result<Hay<'_>, OutOfTime> {
        self.buf.text(i, &mut self.text);
        self.m.hay(&self.text, self.step, self.job)
    }

    /// The first match on the first line of `lines` to hold one, or
    /// going back the last match on the last.
    fn find(&mut self, lines: Range<usize>, dir: Dir) -> Result<Option<Pos>, Stopped> {
        if lines.is_empty() {
            return Ok(None);
        }
        let blocks = lines.start / BLOCK_LINES..=(lines.end - 1) / BLOCK_LINES;
        let mut each = |k| self.block(k, &lines, dir).transpose();
        match dir {
            Dir::Forward => blocks.into_iter().find_map(&mut each),
            Dir::Back => blocks.rev().find_map(&mut each),
        }
        .transpose()
    }

    /// `find` within block `k`.
    fn block(&mut self, k: usize, lines: &Range<usize>, dir: Dir) -> Result<Option<Pos>, Stopped> {
        let m = self.m;
        self.scan(k, lines, dir, Need::Places, |li, seen, _| {
            let col = match (seen, dir) {
                (Seen::Sure(_), _) => Some(0),
                (Seen::Text(hay), Dir::Forward) => m.find_in(hay, 0),
                (Seen::Text(hay), Dir::Back) => m.find_last_in(hay, usize::MAX),
            };
            col.map(|col| Pos { line: li, col })
        })
    }

    /// Gives `f` the lines of `lines` in block `k` that may match, in
    /// `dir`'s order, until it returns `Some`: undecoded when their bytes
    /// tell what `need` asks, else decoded. Each comes with where its
    /// bytes are, when the block's were read. A regex searches the
    /// lines to decode together, on a worker; out of time, `f` has had
    /// the lines before the one that stopped it.
    fn scan<R>(
        &mut self,
        k: usize,
        lines: &Range<usize>,
        dir: Dir,
        need: Need,
        mut f: impl FnMut(usize, Seen, Option<Span>) -> Option<R>,
    ) -> Result<Option<R>, Stopped> {
        let Walk {
            buf,
            m,
            text,
            raw,
            plain,
            plan,
            literal,
            blocks,
            until,
            step,
            job,
        } = self;
        let base = k * BLOCK_LINES;
        // The clock is read every few blocks: a block a byte search
        // rules out takes less time than reading it.
        *blocks += 1;
        if until.is_some() && *blocks % CLOCK_BLOCKS == 0 && past(*until) {
            return Err(Stopped(match dir {
                Dir::Forward => lines.start.max(base),
                Dir::Back => lines.end.min(base + BLOCK_LINES) - 1,
            }));
        }
        let origin = buf.block_start(k).unwrap_or(0);
        let mut starts = [0; BLOCK_LINES + 1];
        let mut n = BLOCK_LINES;
        let pre = m.prefilter();
        let negate = m.query.negate;
        // A negated query needs only whether the pattern is there: one
        // occurrence rules a line out, so counting the rest is waste.
        let ask = if negate { Need::Line } else { need };
        // Unread bytes cannot rule a line out, so then each is decoded.
        let raw = buf.raw_block(k, raw).ok();
        let mut anchored = true;
        let mut hits = None;
        if let Some(raw) = raw {
            if let Some(p) = pre {
                anchored = p.anchored(raw);
                if anchored {
                    hits = p.block(raw, plain, *literal, ask == Need::Count);
                    // No literal in the block is no anchored line in it.
                    anchored = hits.as_ref().is_none_or(|h| h.any);
                }
                if !anchored && !negate {
                    return Ok(None);
                }
            }
            n = 0;
            let mut at = 0;
            while at < raw.len() && n < BLOCK_LINES {
                at += memchr::memchr(b'\n', &raw[at..]).unwrap_or(raw.len() - at) + 1;
                n += 1;
                starts[n] = at;
            }
        }
        plan.clear();
        let re = m.regex();
        let decode = |look: &Look, li: usize, text: &mut Vec<char>| match (look, raw) {
            // Decoding the block would also evict the one on screen.
            (Look::Decode(r), Some(raw)) => buf.raw_text(&raw[r.clone()], text),
            _ => buf.text(li, text),
        };
        // A plain search looks at each line as it comes; a regex one
        // gathers the block's lines for a worker.
        let mut look_at = |li: usize, look: Look, span: Option<Span>| match look {
            Look::Sure(n) => f(li, Seen::Sure(n), span),
            look => {
                decode(&look, li, text);
                f(li, Seen::Text(&Hay::Text(text)), span)
            }
        };
        for step in 0..n {
            let j = match dir {
                Dir::Forward => step,
                Dir::Back => n - 1 - step,
            };
            let li = base + j;
            if !lines.contains(&li) {
                continue;
            }
            let Some(raw) = raw else {
                match re {
                    Some(_) => plan.push((li, Look::Unread, None)),
                    None => {
                        if let Some(r) = look_at(li, Look::Unread, None) {
                            return Ok(Some(r));
                        }
                    }
                }
                continue;
            };
            let whole = &raw[starts[j]..starts[j + 1].min(raw.len())];
            let span = Some(Span {
                start: origin + starts[j] as u64,
                len: whole.len(),
                newline: starts[j + 1] <= raw.len(),
            });
            let line = buffer::body(whole);
            if pre.is_some() {
                let bytes = match (&hits, anchored) {
                    (_, false) => Bytes::Miss,
                    (Some(h), true) => h.line(j),
                    (None, true) => m.by_bytes(line, plain, *literal, ask),
                };
                // A negated query matches where the pattern cannot.
                let bytes = match (bytes, negate) {
                    (Bytes::Miss, true) => Bytes::Match(1),
                    (Bytes::Match(_), true) => Bytes::Miss,
                    (b, _) => b,
                };
                match bytes {
                    Bytes::Miss => continue,
                    Bytes::Match(n) if negate || need != Need::Places => {
                        match re {
                            Some(_) => plan.push((li, Look::Sure(n), span)),
                            None => {
                                if let Some(r) = look_at(li, Look::Sure(n), span) {
                                    return Ok(Some(r));
                                }
                            }
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            let look = Look::Decode(starts[j]..starts[j] + line.len());
            match re {
                Some(_) => plan.push((li, look, span)),
                None => {
                    if let Some(r) = look_at(li, look, span) {
                        return Ok(Some(r));
                    }
                }
            }
        }
        let Some(re) = re else {
            return Ok(None);
        };
        let mut found = std::collections::VecDeque::new();
        for i in 0..plan.len() {
            let (li, look, span) = plan[i].clone();
            if let Look::Sure(n) = look {
                if let Some(r) = f(li, Seen::Sure(n), span) {
                    return Ok(Some(r));
                }
                continue;
            }
            if found.is_empty() {
                let mut batch = Vec::new();
                let mut bytes = 0;
                for (li, look, _) in &plan[i..] {
                    if matches!(look, Look::Sure(_)) {
                        continue;
                    }
                    if bytes >= WHOLE_BLOCK {
                        break;
                    }
                    decode(look, *li, text);
                    let s: String = text.iter().collect();
                    bytes += s.len();
                    batch.push(s);
                }
                found = step.run(re, batch, job).map_err(|_| Stopped(li))?.into();
            }
            let hay = Hay::Found(found.pop_front().unwrap_or_default());
            if let Some(r) = f(li, Seen::Text(&hay), span) {
                return Ok(Some(r));
            }
        }
        Ok(None)
    }
}

/// The first match in `lines`, not wrapping. The search is made as
/// `step` says, as each search here is: out of time, a regex search is
/// left in `job`, and made again from where it stopped, with that slot,
/// it takes that search up.
pub fn first(
    buf: &Buffer,
    m: &Matcher,
    lines: Range<usize>,
    step: &Step,
    job: &mut Slot,
) -> Result<Option<Pos>, Stopped> {
    let lines = lines.start..lines.end.min(buf.len());
    Walk::new(buf, m, step, job).find(lines, Dir::Forward)
}

/// Gives `found` the lines of `lines` that hold a match, ascending,
/// each with where its bytes are when the search read them: one who
/// lists the lines need not read them again to know. Returns where it
/// stopped: `lines`' end, or before it when out of time.
pub fn lines(
    buf: &Buffer,
    m: &Matcher,
    lines: Range<usize>,
    step: &Step,
    job: &mut Slot,
    mut found: impl FnMut(usize, Option<Span>),
) -> usize {
    let lines = lines.start..lines.end.min(buf.len());
    if lines.is_empty() || m.is_empty() {
        return lines.end;
    }
    let mut w = Walk::new(buf, m, step, job);
    for k in lines.start / BLOCK_LINES..=(lines.end - 1) / BLOCK_LINES {
        let scanned = w.scan(k, &lines, Dir::Forward, Need::Line, |li, seen, span| {
            let hit = match seen {
                Seen::Sure(_) => true,
                Seen::Text(hay) => m.find_in(hay, 0).is_some(),
            };
            if hit {
                found(li, span);
            }
            None::<()>
        });
        if let Err(Stopped(li)) = scanned {
            return li;
        }
    }
    lines.end
}

/// How many matches `lines` hold, each one n would visit; appends to
/// `out` the lines holding one, ascending. Returns them with where it
/// stopped: `lines`' end, or before it when out of time.
pub fn count(
    buf: &Buffer,
    m: &Matcher,
    lines: Range<usize>,
    out: &mut Vec<usize>,
    step: &Step,
    job: &mut Slot,
) -> (usize, usize) {
    let lines = lines.start..lines.end.min(buf.len());
    if lines.is_empty() || m.is_empty() {
        return (0, lines.end.max(lines.start));
    }
    let mut n = 0;
    let mut w = Walk::new(buf, m, step, job);
    for k in lines.start / BLOCK_LINES..=(lines.end - 1) / BLOCK_LINES {
        let scanned = w.scan(k, &lines, Dir::Forward, Need::Count, |li, seen, _| {
            let k = match seen {
                Seen::Sure(k) => k,
                Seen::Text(hay) => m.starts_in(hay).len(),
            };
            if k > 0 {
                out.push(li);
            }
            n += k;
            None::<()>
        });
        if let Err(Stopped(li)) = scanned {
            return (n, li);
        }
    }
    (n, lines.end)
}

/// How many of the matches in `lines` start at or before `at`, and how
/// many `lines` hold; appends to `out` the lines holding one, ascending.
/// Returns them with where it stopped, as `count` does.
pub fn position(
    buf: &Buffer,
    m: &Matcher,
    at: Pos,
    lines: Range<usize>,
    out: &mut Vec<usize>,
    step: &Step,
    job: &mut Slot,
) -> (usize, usize, usize) {
    let lines = lines.start..lines.end.min(buf.len());
    if !lines.contains(&at.line) {
        let (all, end) = count(buf, m, lines.clone(), out, step, job);
        let upto = if lines.start > at.line { 0 } else { all };
        return (upto, all, end);
    }
    let (before, end) = count(buf, m, lines.start..at.line, out, step, job);
    if end < at.line {
        return (before, before, end);
    }
    let (upto, on) = {
        let mut w = Walk::new(buf, m, step, job);
        let Ok(hay) = w.hay(at.line) else {
            return (before, before, at.line);
        };
        (m.starts_in(&hay).into_iter())
            .fold((0, 0), |(u, o), i| (u + usize::from(i <= at.col), o + 1))
    };
    if on > 0 {
        out.push(at.line);
    }
    let (after, end) = count(buf, m, at.line + 1..lines.end, out, step, job);
    (before + upto, before + on + after, end)
}

/// How far a search has got: one made again from the same place goes
/// on from there.
#[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
pub struct Seek {
    /// The cursor's line from the cursor, the lines one way, then the
    /// other, then the cursor's line whole.
    phase: u8,
    /// Where the lines of the phase still to search begin, or going
    /// back end.
    line: usize,
    /// How many lines the text had when the search passed its end.
    end: usize,
}

impl Seek {
    /// How many lines the text had when the search passed its end, if
    /// it has: lines read since are not searched.
    pub fn passed(&self) -> Option<usize> {
        (self.phase >= 2).then_some(self.end)
    }
}

/// The first match at or after `from` (strictly after when `after`),
/// wrapping around the end.
pub fn next(buf: &Buffer, m: &Matcher, from: Pos, after: bool) -> Option<Found> {
    let (step, mut job) = (Step::default(), Slot::default());
    seek_next(buf, m, from, after, &mut Seek::default(), &step, &mut job)
        .ok()
        .flatten()
}

/// `next`, going on from `seek` and leaving it where it stopped when
/// out of time, with the regex search it waited on in `job`.
pub fn seek_next(
    buf: &Buffer,
    m: &Matcher,
    from: Pos,
    after: bool,
    seek: &mut Seek,
    step: &Step,
    job: &mut Slot,
) -> Result<Option<Found>, OutOfTime> {
    let n = buf.len();
    if n == 0 || m.is_empty() {
        return Ok(None);
    }
    let found = |pos, wrapped| Ok(Some(Found { pos, wrapped }));
    let at = |col| Pos {
        line: from.line,
        col,
    };
    let mut w = Walk::new(buf, m, step, job);
    loop {
        let (lines, wrapped) = match seek.phase {
            0 => {
                let hay = w.hay(from.line)?;
                if let Some(i) = m.find_in(&hay, from.col + usize::from(after)) {
                    return found(at(i), false);
                }
                *seek = Seek {
                    phase: 1,
                    line: from.line + 1,
                    end: 0,
                };
                continue;
            }
            1 => (seek.line..n, false),
            2 => (seek.line..from.line, true),
            _ => {
                let hay = w.hay(from.line)?;
                return match m.find_in(&hay, 0) {
                    Some(i) => found(at(i), true),
                    None => Ok(None),
                };
            }
        };
        match w.find(lines, Dir::Forward) {
            Ok(Some(pos)) => return found(pos, wrapped),
            Ok(None) => {
                *seek = Seek {
                    phase: seek.phase + 1,
                    line: 0,
                    end: if seek.phase == 1 { n } else { seek.end },
                }
            }
            Err(Stopped(li)) => {
                seek.line = li;
                return Err(OutOfTime);
            }
        }
    }
}

/// The last match before `from`, wrapping around the start.
pub fn prev(buf: &Buffer, m: &Matcher, from: Pos) -> Option<Found> {
    let (step, mut job) = (Step::default(), Slot::default());
    seek_prev(buf, m, from, &mut Seek::default(), &step, &mut job)
        .ok()
        .flatten()
}

/// `prev`, going on from `seek` as `seek_next` does.
pub fn seek_prev(
    buf: &Buffer,
    m: &Matcher,
    from: Pos,
    seek: &mut Seek,
    step: &Step,
    job: &mut Slot,
) -> Result<Option<Found>, OutOfTime> {
    let n = buf.len();
    if n == 0 || m.is_empty() {
        return Ok(None);
    }
    let found = |pos, wrapped| Ok(Some(Found { pos, wrapped }));
    let at = |col| Pos {
        line: from.line,
        col,
    };
    let mut w = Walk::new(buf, m, step, job);
    loop {
        let (lines, wrapped) = match seek.phase {
            0 => {
                let hay = w.hay(from.line)?;
                if let Some(i) = m.find_last_in(&hay, from.col) {
                    return found(at(i), false);
                }
                *seek = Seek {
                    phase: 1,
                    line: from.line,
                    end: 0,
                };
                continue;
            }
            1 => (0..seek.line, false),
            2 => (from.line + 1..seek.line, true),
            _ => {
                let hay = w.hay(from.line)?;
                return match m.find_last_in(&hay, usize::MAX) {
                    Some(i) => found(at(i), true),
                    None => Ok(None),
                };
            }
        };
        match w.find(lines, Dir::Back) {
            Ok(Some(pos)) => return found(pos, wrapped),
            Ok(None) => {
                *seek = Seek {
                    phase: seek.phase + 1,
                    line: if seek.phase == 1 { n } else { seek.line },
                    end: if seek.phase == 1 { n } else { seek.end },
                }
            }
            Err(Stopped(li)) => {
                seek.line = li + 1;
                return Err(OutOfTime);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::buffer::{Progress, Storage};
    use crate::text::index::Indexer;
    use std::sync::Arc;

    fn buffer(input: &[u8], literal: bool) -> Buffer {
        let mut ix = Indexer::new();
        let mut b = Buffer::new(Storage::Pieces(Vec::new()), literal);
        let indexed = ix.feed(input);
        b.apply(Progress::Data {
            chunk: Some(Arc::from(input)),
            indexed,
        });
        let indexed = ix.finish();
        b.apply(Progress::Data {
            chunk: None,
            indexed,
        });
        b.apply(Progress::Done {
            err: None,
            trailing_newline: input.ends_with(b"\n"),
        });
        b
    }

    fn mk(lines: &[&str]) -> Buffer {
        buffer(lines.join("\n").as_bytes(), false)
    }

    fn at(line: usize, col: usize) -> Pos {
        Pos { line, col }
    }

    /// `count` and `position` that ran to the end.
    fn count(b: &Buffer, m: &Matcher, lines: Range<usize>, out: &mut Vec<usize>) -> usize {
        super::count(b, m, lines, out, &Step::default(), &mut Slot::default()).0
    }

    fn position(
        b: &Buffer,
        m: &Matcher,
        at: Pos,
        lines: Range<usize>,
        out: &mut Vec<usize>,
    ) -> (usize, usize) {
        let (upto, all, _) =
            super::position(b, m, at, lines, out, &Step::default(), &mut Slot::default());
        (upto, all)
    }

    fn lines(
        b: &Buffer,
        m: &Matcher,
        range: Range<usize>,
        found: impl FnMut(usize, Option<Span>),
    ) -> usize {
        super::lines(b, m, range, &Step::default(), &mut Slot::default(), found)
    }

    fn first(b: &Buffer, m: &Matcher, lines: Range<usize>) -> Result<Option<Pos>, Stopped> {
        super::first(b, m, lines, &Step::default(), &mut Slot::default())
    }

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    fn plain(pattern: &str) -> Matcher {
        with_mode(pattern, Mode::default())
    }

    fn with_mode(pattern: &str, mode: Mode) -> Matcher {
        Matcher::new(&pattern.into(), mode)
    }

    fn found(line: usize, col: usize, wrapped: bool) -> Option<Found> {
        Some(Found {
            pos: at(line, col),
            wrapped,
        })
    }

    #[test]
    fn smartcase() {
        assert_eq!(plain("abc").find(&chars("xABCx"), 0), Some(1));
        assert_eq!(plain("Abc").find(&chars("xabcx"), 0), None);
        assert_eq!(plain("Abc").find(&chars("xAbcx"), 0), Some(1));
        assert_eq!(plain("οδος").find(&chars("ΟΔΟΣ"), 0), Some(0));
        assert_eq!(plain("οδοσ").find(&chars("οδος"), 0), Some(0));
        assert_eq!(plain("ΟΔΟΣ").find(&chars("οδος"), 0), None);
        assert_eq!(plain("").find(&chars("abc"), 0), None);
        assert!(plain("").is_empty());
        assert_eq!(plain("Abc").pattern(), "Abc");
        assert_eq!(plain("héllo").all(&chars("a héllo")), vec![2..7]);
    }

    /// The case setting overrides smartcase either way; a regex is
    /// smart about the letters it names, not its escapes.
    #[test]
    fn modes() {
        let with = |pat, case, regex| with_mode(pat, Mode { case, regex });
        let find = |m: Matcher, text| m.find(&chars(text), 0);
        assert_eq!(
            find(with("abc", Case::Sensitive, false), "ABC abc"),
            Some(4)
        );
        assert_eq!(find(with("Abc", Case::Insensitive, false), "aBC"), Some(0));
        assert_eq!(find(with("a.c", Case::Smart, true), "xABC"), Some(1));
        assert_eq!(
            find(with("A.c", Case::Smart, true), "xABC abc Abc"),
            Some(9)
        );
        assert_eq!(find(with(r"\S+x", Case::Smart, true), "aX"), Some(0));
        assert_eq!(find(with(r"\Dx", Case::Smart, true), "aX"), Some(0));
        // A class of one case keeps to it; one of both, or none, does not.
        for (pat, text, want) in [
            (r"\p{Lu}", "aB", Some(1)),
            (r"\P{Lu}x", "Bx ax", Some(3)),
            (r"\p{gc=Uppercase_Letter}", "aB", Some(1)),
            (r"\p{Lowercase}", "Ab", Some(1)),
            ("[[:upper:]]", "aB", Some(1)),
            ("[^[:lower:]]x", "ax Bx", Some(3)),
            (r"[\p{Ll}]", "Ab", Some(1)),
            (r"\p{Greek}x", "αX", Some(0)),
            (r"\pLx", "aX", Some(0)),
        ] {
            assert_eq!(find(with(pat, Case::Smart, true), text), want, "{pat}");
        }
        assert_eq!(find(with("[A-C]", Case::Smart, true), "abc C"), Some(4));
        assert_eq!(find(with("abc", Case::Sensitive, true), "ABC"), None);
        assert_eq!(find(with("ABC", Case::Insensitive, true), "abc"), Some(0));
    }

    /// Regex matches are in chars, do not overlap and may be empty; one
    /// that does not compile matches nothing and says why.
    #[test]
    fn regex() {
        let m = with_mode(
            "é+|b",
            Mode {
                case: Case::Smart,
                regex: true,
            },
        );
        let text = chars("xééb aéx");
        assert_eq!(m.all(&text), [1..3, 3..4, 6..7]);
        assert_eq!(m.find(&text, 2), Some(3));
        assert_eq!(m.find_last(&text, 3), Some(1));
        let m = with_mode(
            "^|x*$",
            Mode {
                case: Case::Smart,
                regex: true,
            },
        );
        assert_eq!(m.all(&chars("ax")), [0..0, 1..2]);
        let m = with_mode(
            "a(",
            Mode {
                case: Case::Smart,
                regex: true,
            },
        );
        assert_eq!(m.error(), Some("unclosed group"));
        assert_eq!(m.find(&chars("a("), 0), None);
        assert!(!m.is_empty());
        assert!(plain("abc").narrows(&plain("b")));
        assert!(!plain("abc").narrows(&plain("")));
        let re = with_mode(
            "ab",
            Mode {
                case: Case::Smart,
                regex: true,
            },
        );
        assert!(!re.narrows(&plain("a")));
    }

    /// Negated, a line without a match holds one empty match at its
    /// start, a line with one none; a bad regex still matches nothing.
    /// The byte filter, which rules out lines without a match, is off.
    #[test]
    fn negate() {
        let not = |p: &str, regex| {
            let q = Query {
                pattern: p.into(),
                negate: true,
            };
            Matcher::new(
                &q,
                Mode {
                    regex,
                    ..Mode::default()
                },
            )
        };
        let m = not("ab", false);
        assert_eq!(m.find(&chars("xy"), 0), Some(0));
        assert_eq!(m.find(&chars("xy"), 1), None);
        assert_eq!(m.find(&chars("xab"), 0), None);
        assert_eq!(m.find(&chars(""), 0), Some(0));
        assert_eq!(m.find_last(&chars("xy"), 1), Some(0));
        assert_eq!(m.find_last(&chars("xy"), 0), None);
        assert_eq!(m.all(&chars("xy")), vec![Range { start: 0, end: 0 }]);
        assert!(m.all(&chars("ab")).is_empty());
        assert_eq!(m.starts(&chars("xy")).collect::<Vec<_>>(), [0]);
        assert!(!m.narrows(&not("a", false)));
        assert_eq!(not("a(", true).find(&chars("x"), 0), None);
        assert!(!plain("abc").narrows(&not("ab", false)));
        let mut out = Vec::new();
        lines(&mk(&["ab", "x", "ab", "y"]), &m, 0..4, |li, _| out.push(li));
        assert_eq!(out, [1, 3]);
    }

    #[test]
    fn find_from_and_last() {
        let m = plain("ab");
        let text = chars("ab ab ab");
        assert_eq!(m.find(&text, 1), Some(3));
        assert_eq!(m.find(&text, 7), None);
        assert_eq!(m.find_last(&text, 6), Some(3));
        assert_eq!(m.find_last(&text, 0), None);
        let starts: Vec<usize> = plain("aa").starts(&chars("aaaa")).collect();
        assert_eq!(starts, [0, 1, 2]);
    }

    /// Matches are counted as n visits them, overlapping ones each;
    /// a position is how many start at or before it. Each line holding
    /// one is listed once.
    #[test]
    fn counts() {
        let b = mk(&["foo", "bar foo", "foo", "zzz"]);
        let m = plain("foo");
        assert_eq!(count(&b, &m, 0..4, &mut Vec::new()), 3);
        assert_eq!(count(&b, &m, 1..2, &mut Vec::new()), 1);
        assert_eq!(count(&b, &m, 2..99, &mut Vec::new()), 1);
        assert_eq!(count(&b, &m, 4..4, &mut Vec::new()), 0);
        assert_eq!(count(&b, &plain(""), 0..4, &mut Vec::new()), 0);
        assert_eq!(count(&b, &plain("zzz"), 0..4, &mut Vec::new()), 1);
        for (p, want) in [
            (at(0, 0), (1, 3)),
            (at(1, 3), (1, 3)),
            (at(1, 4), (2, 3)),
            (at(2, 0), (3, 3)),
            (at(3, 0), (3, 3)),
            (at(9, 0), (3, 3)),
        ] {
            assert_eq!(position(&b, &m, p, 0..4, &mut Vec::new()), want, "{p:?}");
        }
        let q = plain("q");
        assert_eq!(position(&b, &q, at(0, 0), 0..4, &mut Vec::new()), (0, 0));
        let mut lines = Vec::new();
        position(&b, &m, at(1, 4), 0..4, &mut lines);
        assert_eq!(lines, [0, 1, 2]);
        // A part of the text: its matches alone, those before `at` among them.
        for (part, want) in [
            (0..1, (1, 1)),
            (1..2, (1, 1)),
            (1..99, (1, 2)),
            (2..4, (0, 1)),
            (3..3, (0, 0)),
        ] {
            let got = position(&b, &m, at(1, 4), part.clone(), &mut Vec::new());
            assert_eq!(got, want, "{part:?}");
        }
        lines.clear();
        assert_eq!(count(&b, &m, 1..4, &mut lines), 2);
        assert_eq!(lines, [1, 2]);
        let b = mk(&["banana"]);
        let m = plain("ana");
        assert_eq!(count(&b, &m, 0..1, &mut Vec::new()), 2);
        assert_eq!(position(&b, &m, at(0, 0), 0..1, &mut Vec::new()), (0, 2));
        assert_eq!(position(&b, &m, at(0, 1), 0..1, &mut Vec::new()), (1, 2));
        assert_eq!(position(&b, &m, at(0, 3), 0..1, &mut Vec::new()), (2, 2));
    }

    #[test]
    fn next_wraps() {
        let b = mk(&["foo", "bar foo", "foo"]);
        let m = plain("foo");
        for (from, after, want) in [
            (at(0, 0), false, found(0, 0, false)),
            (at(0, 0), true, found(1, 4, false)),
            (at(1, 4), true, found(2, 0, false)),
            (at(2, 0), true, found(0, 0, true)),
            (at(1, 5), false, found(2, 0, false)),
        ] {
            assert_eq!(next(&b, &m, from, after), want, "{from:?} after={after}");
        }
        assert_eq!(next(&b, &plain("zzz"), Pos::default(), false), None);
        assert_eq!(next(&buffer(b"", false), &m, Pos::default(), false), None);
    }

    #[test]
    fn prev_wraps() {
        let b = mk(&["foo", "bar foo", "foo"]);
        let m = plain("foo");
        for (from, want) in [
            (at(2, 0), found(1, 4, false)),
            (at(1, 4), found(0, 0, false)),
            (at(0, 0), found(2, 0, true)),
            (at(1, 7), found(1, 4, false)),
        ] {
            assert_eq!(prev(&b, &m, from), want, "{from:?}");
        }
    }

    #[test]
    fn single_match_wraps_to_itself() {
        let b = mk(&["x", "foo", "y"]);
        assert_eq!(next(&b, &plain("foo"), at(1, 0), true), found(1, 0, true));
    }

    #[test]
    fn replacement_matches_invalid_byte() {
        let b = buffer(b"a\xff", false);
        assert_eq!(
            next(&b, &plain("a\u{FFFD}"), Pos::default(), false),
            found(0, 0, false)
        );
    }

    /// A pattern is found in one pass, overlapping matches and all.
    #[test]
    fn finds_overlapping() {
        assert_eq!(borders(b"aabaa"), [0, 1, 0, 1, 2]);
        assert_eq!(borders(b"abcd"), [0, 0, 0, 0]);
        let starts = |pat: &[u8], hay: &[u8]| {
            starts(pat, &borders(pat), hay.iter().copied()).collect::<Vec<_>>()
        };
        assert_eq!(starts(b"aa", b"aaaa"), [0, 1, 2]);
        assert_eq!(starts(b"abab", b"abababab"), [0, 2, 4]);
        assert_eq!(starts(b"aabaa", b"aabaabaa"), [0, 3]);
        assert_eq!(starts(b"ab", b"ba"), [] as [usize; 0]);
        assert_eq!(starts(b"", b"ab"), [] as [usize; 0], "empty");

        let m = plain("aa");
        let text = chars("xAaAax");
        assert_eq!(m.starts(&text).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(m.find(&text, 2), Some(2));
        assert_eq!(m.find(&text, 4), None);
        assert_eq!(m.find(&text, 9), None, "past the end");
        assert_eq!(m.find_last(&text, 3), Some(2));
        assert_eq!(m.find_last(&text, usize::MAX), Some(3));
        assert_eq!(m.find_last(&text, 1), None);
        // Going back, the nearest match comes first, overlapping or not.
        let m = plain("aba");
        let text = chars("ababa");
        assert_eq!(m.find_last(&text, 3), Some(2));
        assert_eq!(m.find_last(&text, 2), Some(0));
        assert_eq!(m.find_last(&text, 0), None);
        // An empty pattern matches nowhere, going either way.
        assert_eq!(Matcher::default().find_last(&[], 0), None);
        assert_eq!(plain("").find_last(&chars("ab"), 1), None);

        // Bordered or not, a literal's overlapping matches count.
        for (pat, hay, want) in [("aa", "aaaa", 3), ("ab", "abab", 2), ("aba", "ababa", 2)] {
            let p = Prefilter::new(vec![pat.into()], false, &[], true).unwrap();
            assert_eq!(p.occurrences(hay.as_bytes()), want, "{pat:?} in {hay:?}");
        }
    }

    /// The bytes of a line rule it out only when its text cannot match,
    /// and in only when its text must.
    #[test]
    fn by_bytes() {
        use Bytes::{Match, Maybe, Miss};
        for (pat, line, want) in [
            ("foo", "a foo", Match(1)),
            ("foo", "a FOO", Match(1)),
            ("foo", "fo\x1b[31mo", Match(1)),
            ("foo", "bar", Miss),
            ("foo", "fo", Miss),
            ("foo", "\x1b]0;foo\x07bar", Miss),
            ("foo", "ab\x1b]0;foo", Miss),
            ("Foo", "a foo", Miss),
            ("Foo", "a Foo", Match(1)),
            // A dropped control may sit inside a match.
            ("foo", "f\x01oo", Maybe),
            ("foo", "f\x7foo", Maybe),
            ("foo", "f\too", Miss),
            ("foo", "f\u{9b}oo", Maybe),
            ("Foo", "F\u{9b}oo", Maybe),
            // A dropped control elsewhere may still join one.
            ("foo", "foo\x01", Maybe),
            // K and İ fold to k and i.
            ("kelvin", "\u{212A}elvin", Maybe),
            ("istanbul", "\u{0130}stanbul", Maybe),
            // A line without the char standing in for its letter can match.
            ("elvin", "\u{212A}elvin", Match(1)),
            ("kelvin", "caf\u{e9} kelvin", Match(1)),
            ("kelvin", "caf\u{e9} \u{130}", Miss),
            ("foo", "\u{212A}elvin", Miss),
            // Bytes do not fold past ASCII, so they rule nothing out.
            ("é", "plain", Maybe),
            ("É", "plain", Miss),
            ("É", "CAFÉ", Match(1)),
            ("\u{FFFD}", "plain", Maybe),
            ("kiki", "plain", Maybe),
            // A cursor forward draws spaces, a repeat its char again.
            ("e t", "once\x1b[1Cthe", Match(1)),
            ("  ", "a\x1b[2Cb", Match(1)),
            ("  ", "a\x1b[31mb", Miss),
            ("abbb", "ab\x1b[2b", Match(1)),
            ("abbb", "ab\x1b[1b", Miss),
            ("a  a", "a\x1b[2Ca\x1b[b", Match(1)),
        ] {
            let mut scratch = Vec::new();
            assert_eq!(
                plain(pat).by_bytes(line.as_bytes(), &mut scratch, false, Need::Line),
                want,
                "{pat:?} on {line:?}"
            );
        }
        // A bad byte decodes alone, so a char after it is whole.
        let got = plain("É").by_bytes(b"\xe0\xc3\x89", &mut Vec::new(), false, Need::Line);
        assert_eq!(got, Match(1), "after a bad byte");
        // Stray bytes an escape kept apart are no char, and neither are
        // those a repeat puts together.
        for line in [&b"\xc3\x1b[31m\x89"[..], b"\xc3\x1b[1b\x89"] {
            let got = plain("É").by_bytes(line, &mut Vec::new(), false, Need::Line);
            assert_eq!(got, Maybe, "{line:?}");
        }
        let got = plain("x").by_bytes(b"\xc3\x1b[31mx\x89", &mut Vec::new(), false, Need::Line);
        assert_eq!(got, Match(1), "an ASCII byte is its own char");
        // Counted, matches overlap, and a repeat's chars count.
        for (pat, line, want) in [
            ("oo", "oooo", Match(3)),
            ("o", "f\x1b[31moo", Match(2)),
            ("b", "ab\x1b[2b", Match(3)),
            ("foo", "a FOO foo", Match(2)),
            ("foo", "bar", Miss),
            ("foo", "f\x01oo foo", Maybe),
        ] {
            let got = plain(pat).by_bytes(line.as_bytes(), &mut Vec::new(), false, Need::Count);
            assert_eq!(got, want, "count {pat:?} on {line:?}");
        }
        // Literal text drops C1 too, folding or not.
        for pat in ["foo", "Foo"] {
            let mut scratch = Vec::new();
            let got = plain(pat).by_bytes("F\u{9b}oo".as_bytes(), &mut scratch, true, Need::Line);
            assert_eq!(got, Maybe, "{pat:?}");
        }
        for (pat, line, want) in [
            ("\x1b[1m", "a\x1b[1mb", Match(1)),
            ("foo", "a\x1b[1mb", Miss),
        ] {
            let got = plain(pat).by_bytes(line.as_bytes(), &mut Vec::new(), true, Need::Line);
            assert_eq!(got, want, "literal {pat:?} on {line:?}");
        }
    }

    /// A regex's bytes are checked for the longer of its prefixes and
    /// suffixes, few and not empty, lowered when folding.
    #[test]
    fn regex_literals() {
        let lits = |pat: &str, fold| {
            Prefilter::regex(pat, fold).map(|p| {
                let mut l: Vec<String> = (p.lits.iter())
                    .map(|l| String::from_utf8(l.clone()).unwrap())
                    .collect();
                l.sort();
                l
            })
        };
        for (pat, fold, want) in [
            ("error.*timeout", false, Some(&["timeout"][..])),
            ("foo|bar", false, Some(&["bar", "foo"])),
            ("[a-c]x", false, Some(&["ax", "bx", "cx"])),
            ("Foo", true, Some(&["foo"])),
            ("é", false, Some(&["é"])),
            ("(?i)k", false, Some(&["K", "k", "\u{212A}"])),
            ("é", true, None),
            (".*", false, None),
            ("x*", false, None),
            ("\\w+", false, None),
            ("\\x{FFFD}", false, None),
            ("a|b|c|d|e|f|g|h|j", false, None),
            // Folding applies before a class's set operations.
            ("[ab&&Ab]", true, Some(&["a", "b"])),
        ] {
            let want = want.map(|w| w.iter().map(|s| s.to_string()).collect::<Vec<_>>());
            assert_eq!(lits(pat, fold), want, "{pat:?}, fold {fold}");
        }
        // A literal cut short at 100 bytes keeps whole chars alone: part
        // of U+FFFD, which stands for any bad byte, is no byte to find.
        let a99 = "a".repeat(99);
        for pat in [format!(".*\u{FFFD}{a99}"), format!("{a99}\u{FFFD}.*")] {
            assert_eq!(lits(&pat, false), Some(vec![a99.clone()]), "{pat:?}");
        }
        // A folding regex's line is maybe only with the char that stands
        // in for a letter, not with any char past ASCII.
        let mode = Mode {
            regex: true,
            case: Case::Insensitive,
        };
        for (line, want) in [
            ("\u{17F}top", Bytes::Maybe),
            ("caf\u{e9} top", Bytes::Miss),
            ("caf\u{e9} STOP", Bytes::Maybe),
        ] {
            let got = with_mode("stop", mode).by_bytes(
                line.as_bytes(),
                &mut Vec::new(),
                false,
                Need::Line,
            );
            assert_eq!(got, want, "{line:?}");
        }
        let p = Prefilter::regex("kelvin", true).unwrap();
        assert_eq!(p.loose, ["\u{212A}"], "K matches k");
        let p = Prefilter::regex("ſ|s", false).unwrap();
        assert!(p.loose.is_empty(), "not folding");
    }

    /// A bad byte decodes to U+FFFD, which a regex may name: its byte
    /// check must not look for U+FFFD's bytes, whole or cut short.
    #[test]
    fn regex_finds_bad_byte_past_cut() {
        let a99 = "a".repeat(99);
        let mode = Mode {
            regex: true,
            case: Case::Sensitive,
        };
        for (input, pat) in [
            (
                [b"\xff", a99.as_bytes()].concat(),
                format!(".*\u{FFFD}{a99}"),
            ),
            (
                [a99.as_bytes(), b"\xff"].concat(),
                format!("{a99}\u{FFFD}.*"),
            ),
        ] {
            let b = buffer(&input, false);
            let mut got = Vec::new();
            lines(&b, &with_mode(&pat, mode), 0..1, |li, _| got.push(li));
            assert_eq!(got, [0], "{pat:?} on {input:?}");
        }
    }

    /// The folding regex treats only K and ſ, past ASCII, as an ASCII
    /// letter: `Prefilter::regex` counts on it.
    #[test]
    fn regex_folds_two_chars_to_ascii() {
        let hir = regex_syntax::ParserBuilder::new()
            .case_insensitive(true)
            .build()
            .parse("[a-z]")
            .unwrap();
        let regex_syntax::hir::HirKind::Class(regex_syntax::hir::Class::Unicode(c)) = hir.kind()
        else {
            panic!("{hir:?}");
        };
        let past: Vec<char> = (c.ranges().iter())
            .flat_map(|r| r.start()..=r.end())
            .filter(|c| !c.is_ascii())
            .collect();
        assert_eq!(past, ['\u{17F}', '\u{212A}']);
    }

    /// `by_bytes` counts on K and İ being the only chars past ASCII that
    /// lower-case into it.
    #[test]
    fn only_two_chars_fold_to_ascii() {
        for c in ('\u{80}'..=char::MAX).filter(|c| lower(*c).is_ascii()) {
            assert!(
                matches!(c, '\u{212A}' | '\u{0130}'),
                "{c:?} lowers to {:?}",
                lower(c)
            );
        }
        assert_eq!((lower('\u{212A}'), lower('\u{0130}')), ('k', 'i'));
    }

    /// What `next` must agree with: every line decoded and searched.
    fn ref_next(buf: &Buffer, m: &Matcher, from: Pos, after: bool) -> Option<Found> {
        let n = buf.len();
        if n == 0 || m.is_empty() {
            return None;
        }
        let mut col = from.col + usize::from(after);
        let mut text = Vec::new();
        for k in 0..=n {
            let li = (from.line + k) % n;
            if k > 0 {
                col = 0;
            }
            buf.text(li, &mut text);
            if let Some(i) = m.find(&text, col) {
                return Some(Found {
                    pos: at(li, i),
                    wrapped: from.line + k >= n,
                });
            }
        }
        None
    }

    fn ref_prev(buf: &Buffer, m: &Matcher, from: Pos) -> Option<Found> {
        let n = buf.len();
        if n == 0 || m.is_empty() {
            return None;
        }
        let mut text = Vec::new();
        for k in 0..=n {
            let li = (from.line + n - k % n) % n;
            let before = if k == 0 { from.col } else { usize::MAX };
            buf.text(li, &mut text);
            if let Some(i) = m.find_last(&text, before) {
                return Some(Found {
                    pos: at(li, i),
                    wrapped: k > from.line,
                });
            }
        }
        None
    }

    /// Inputs that bytes alone misjudge, with odd lines across block
    /// edges: the full set, one with CRLF, and a one-line one each way.
    fn odd_inputs() -> Vec<Vec<u8>> {
        let odd = [
            "foo bar foo",
            "fo\x1b[31mo\x1b[0m",
            "f\x01oo",
            "FOO Foo",
            "\u{212A}elvin \u{0130}stanbul \u{17F}top",
            "caf\u{e9} CAF\u{c9}",
            "\u{e9}t\u{e9} KISS kiss",
            // A bad byte, which a str cannot hold: set below.
            "",
            "zoo\r",
            "ab \x1b]0;foo",
            "\x1b]0;foo\x07bar",
            "",
            "end\x1b[2Cfo\x1b[bk\x1b[3b",
        ];
        let n = 2 * BLOCK_LINES + 9;
        // Spaced so each odd line is used once.
        let every = n / odd.len();
        let mut lines: Vec<Vec<u8>> = (0..n)
            .map(|i| {
                if i % every == 5 && i / every < odd.len() {
                    match i / every {
                        7 => b"a\xffb".to_vec(),
                        o => odd[o].as_bytes().to_vec(),
                    }
                } else {
                    b"x".to_vec()
                }
            })
            .collect();
        lines[BLOCK_LINES - 1] = b"foo".to_vec();
        lines[BLOCK_LINES] = b"bar".to_vec();
        lines.push(b"\xc3\x1b[31m\x89 \xc3\x1b[1b\x89".to_vec());
        lines.push(b"oooo xx \x1b[3bfoo".to_vec());
        lines.push(b"end foo".to_vec());
        let mut crlf = lines[..3].join(&b"\r\n"[..]);
        crlf.extend_from_slice(b"\r\n");
        // Lines whose block's bytes tell of them at once: their escapes
        // stand for no text, and they hold no control the text drops.
        let whole: [&[u8]; 13] = [
            b"foo bar foo",
            b"fo\x1b[31mo\x1b[0m",
            b"FOO Foo\r",
            b"",
            "caf\u{e9} CAF\u{c9}".as_bytes(),
            "\u{e9}t\u{e9} KISS kiss".as_bytes(),
            b"xx\x1b[Kx oooo",
            b"end\x1b[1;38;5;9m  \x1b[mfoo",
            b"kelvin \x1b[4mistanbul",
            b"zoo\r",
            b"a\tb  o\x1b[0m xx",
            // Stray bytes that meet once the escape between them goes.
            b"\xc3\x1b[31m\x89 caf\xc3\xa9",
            b"oo xx",
        ];
        // Over a block's edge, each line used once.
        let whole: Vec<&[u8]> = (0..BLOCK_LINES + 9)
            .map(|i| match i % 5 {
                0 => whole[i / 5 % whole.len()],
                _ => b"x",
            })
            .collect();
        vec![
            lines.join(&b'\n'),
            crlf,
            b"foo".to_vec(),
            b"x".to_vec(),
            whole.join(&b'\n'),
            whole[..20].join(&b"\r\n"[..]),
        ]
    }

    /// Patterns that exercise folding, the byte filter and U+FFFD.
    const ODD_PATS: [&str; 23] = [
        "foo",
        "Foo",
        "FOO",
        "oo",
        "bar",
        "k",
        "i",
        "ki",
        "kelvin",
        "istanbul",
        "é",
        "É",
        "café",
        "\u{FFFD}",
        "a\u{FFFD}b",
        "x",
        "zzz",
        "end",
        "end  foo",
        "  ",
        "kkkk",
        // A line's "\r" before its "\n" is no text.
        "o\r",
        "kiss",
    ];

    /// Regexes whose literals the bytes are checked for, or that have
    /// none to check.
    const ODD_REGEXES: [&str; 20] = [
        "fo+",
        "foo|bar",
        "f.o",
        "end\\s+fo",
        "kelvin|istanbul",
        "k.*n",
        "caf.",
        "É+",
        "x{2}",
        "\\bfoo\\b",
        "(?i)KELVIN",
        "[A-Z]oo",
        "z+|q+",
        "oo+ xx",
        "\\x{FFFD}",
        "ç|é",
        ".*",
        "x*",
        "stop",
        "[fo&&Fo]oo",
    ];

    /// The odd patterns as plain strings and as regexes, each also
    /// negated, named for messages.
    fn odd_matchers() -> Vec<(String, Matcher)> {
        let mode = |regex, case| Mode { case, regex };
        let plain = ODD_PATS.map(|p| (p, mode(false, Case::Smart)));
        let regex = (ODD_PATS.into_iter().chain(ODD_REGEXES))
            .flat_map(|p| [Case::Smart, Case::Insensitive].map(|c| (p, mode(true, c))));
        let mut out = Vec::new();
        for (pat, mode) in plain.into_iter().chain(regex) {
            for negate in [false, true] {
                let q = Query {
                    pattern: pat.into(),
                    negate,
                };
                let not = if negate { "!" } else { "" };
                out.push((format!("{not}{pat:?} {mode:?}"), Matcher::new(&q, mode)));
            }
        }
        out
    }

    /// From every position, `next` and `prev` find what decoding every
    /// line finds, over text that bytes alone misjudge and across block
    /// edges, and negated.
    #[test]
    fn walk_matches_every_line_decoded() {
        let mut text = Vec::new();
        for input in odd_inputs() {
            let buf = buffer(&input, false);
            for (pat, m) in odd_matchers() {
                for li in 0..buf.len() {
                    buf.text(li, &mut text);
                    for col in 0..=text.len() {
                        let from = at(li, col);
                        for after in [false, true] {
                            assert_eq!(
                                next(&buf, &m, from, after),
                                ref_next(&buf, &m, from, after),
                                "next({pat}, {from:?}, {after})"
                            );
                        }
                        assert_eq!(
                            prev(&buf, &m, from),
                            ref_prev(&buf, &m, from),
                            "prev({pat}, {from:?})"
                        );
                    }
                }
            }
        }
    }

    /// A block's bytes tell of each of its lines at once, unless a line
    /// of it holds what only its own bytes, or its text, can tell of.
    #[test]
    fn block_tells_each_line() {
        let hits = |pat: &str, raw: &[u8], literal: bool, count: bool| {
            let m = plain(pat);
            let p = m.prefilter().unwrap();
            p.block(raw, &mut Vec::new(), literal, count)
                .map(|h| (0..4).map(|j| h.line(j)).collect::<Vec<_>>())
        };
        use Bytes::{Match, Miss};
        let raw = b"foo fo\x1b[1mo\x1b[m\r\nbar\nFOO\x1b[K\n";
        let want = |a, c| Some(vec![Match(a), Miss, Match(c), Miss]);
        assert_eq!(hits("foo", raw, false, true), want(2, 1));
        assert_eq!(hits("foo", raw, false, false), want(1, 1));
        // Matches that overlap are each counted, in their own line.
        assert_eq!(
            hits("oo", b"oooo\nxoo\n", false, true),
            Some(vec![Match(3), Match(1), Miss, Miss])
        );
        // An escape is text in a literal buffer.
        assert_eq!(
            hits("foo", raw, true, true),
            Some(vec![Match(1), Miss, Match(1), Miss])
        );
        assert_eq!(hits("zzz", raw, false, true), Some(vec![Miss; 4]));
        for (pat, raw) in [
            ("foo", &b"foo\nf\x01oo\n"[..]),
            ("foo", b"foo\nf\x7foo\n"),
            ("foo", b"foo\nf\xc2\x9boo\n"),
            ("foo", b"foo\n\x1b]0;foo\x07\n"),
            ("foo", b"foo\nfo\x1b[Co\n"),
            ("foo", b"foo\nfo\x1b[bo\n"),
            ("foo", b"foo\nfo\x1b[3\nfoo\n"),
            ("kelvin", "foo\n\u{212A}elvin\n".as_bytes()),
            ("o\r", b"foo\r\n"),
        ] {
            assert_eq!(hits(pat, raw, false, true), None, "{pat:?} {raw:?}");
        }
        // Long lines are left to be read one at a time.
        let mut long = vec![b'x'; WHOLE_BLOCK - 4];
        long.extend_from_slice(b"foo\n");
        assert!(hits("foo", &long, false, true).is_some());
        long.push(b'\n');
        assert_eq!(hits("foo", &long, false, true), None);
    }

    /// `lines`, `first` and `count` find what decoding every line finds,
    /// over the same text and patterns as `walk_matches_every_line_decoded`,
    /// and negated, in a buffer of escapes shown as text too. `lines`
    /// tells where each line's bytes are in the input.
    #[test]
    fn lines_match_every_line_decoded() {
        let mut text = Vec::new();
        for (input, literal) in odd_inputs()
            .into_iter()
            .flat_map(|i| [(i.clone(), false), (i, true)])
        {
            let buf = buffer(&input, literal);
            let mut end = 0;
            let spans: Vec<Span> = input
                .split_inclusive(|&c| c == b'\n')
                .map(|l| {
                    let start = end;
                    end += l.len() as u64;
                    Span {
                        start,
                        len: l.len(),
                        newline: l.ends_with(b"\n"),
                    }
                })
                .collect();
            for (pat, m) in odd_matchers() {
                let all: Vec<usize> = (0..buf.len())
                    .filter(|&li| {
                        buf.text(li, &mut text);
                        m.find(&text, 0).is_some()
                    })
                    .collect();
                for start in [0, 1, BLOCK_LINES - 1, BLOCK_LINES, BLOCK_LINES + 7] {
                    let mut got = Vec::new();
                    lines(&buf, &m, start..buf.len() + 5, |li, span| {
                        assert_eq!(span, Some(spans[li]), "lines({pat}, {start}..): {li}");
                        got.push(li);
                    });
                    let want: Vec<usize> = all.iter().copied().filter(|&l| l >= start).collect();
                    assert_eq!(got, want, "lines({pat}, {start}..)");
                    let want = want.first().map(|&li| {
                        buf.text(li, &mut text);
                        at(li, m.find(&text, 0).unwrap())
                    });
                    assert_eq!(
                        first(&buf, &m, start..buf.len() + 5),
                        Ok(want),
                        "first({pat}, {start}..)"
                    );
                    let want: usize = (start..buf.len())
                        .map(|li| {
                            buf.text(li, &mut text);
                            m.starts(&text).count()
                        })
                        .sum();
                    let mut counted = Vec::new();
                    assert_eq!(
                        count(&buf, &m, start..buf.len() + 5, &mut counted),
                        want,
                        "count({pat}, {start}..)"
                    );
                    assert_eq!(counted, got, "count's lines({pat}, {start}..)");
                }
            }
            let mut got = Vec::new();
            lines(&buf, &plain(""), 0..buf.len(), |li, _| got.push(li));
            assert!(got.is_empty());
            lines(&buf, &plain("x"), 3..3, |li, _| got.push(li));
            assert!(got.is_empty());
        }
    }

    /// In a literal buffer a pattern finds an escape's text, which the
    /// byte check must not strip, and does not match across one.
    #[test]
    fn next_literal() {
        let mut buf = buffer(b"plain\nre\x1b[31md\nTAIL 31M\n", false);
        let start = Pos::default();
        assert_eq!(next(&buf, &plain("red"), start, false), found(1, 0, false));
        buf.set_literal(true);
        assert_eq!(next(&buf, &plain("31m"), start, false), found(1, 4, false));
        // Folded, and so found by its bytes lowered.
        assert_eq!(prev(&buf, &plain("31m"), start), found(2, 5, true));
        assert_eq!(next(&buf, &plain("red"), start, false), None);
        assert_eq!(
            next(&buf, &plain("RE\x1b"), start, false),
            None,
            "the pattern has capitals"
        );
        assert_eq!(next(&buf, &plain("E\x1b[31MD"), start, false), None);
        assert_eq!(
            next(&buf, &plain("re\x1b[31md"), at(1, 1), false),
            found(1, 0, true)
        );
    }
}
