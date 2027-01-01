//! A link's address: which the system is given to open, and how the status
//! line shows one. Both read the host the same way, so what is shown is
//! what is opened. A text is not trusted to say where its links lead, and
//! this is no URL parser: it refuses what it does not plainly read.

use std::ops::Range;

use super::Linked;
use crate::text::buffer::Pos;

struct Span {
    line: usize,
    cols: Range<usize>,
    target: Linked,
}

/// Links handled by vedi alone. Their labels are ordinary styled text
/// so neither a terminal nor a browser receives a clickable address.
#[derive(Default)]
pub(super) struct Links(Vec<Span>);

impl Links {
    pub(super) fn add(&mut self, line: usize, cols: Range<usize>, target: Linked) {
        self.0.push(Span { line, cols, target });
    }

    /// The character ranges `[start, end)` of the labels on `line`.
    pub(super) fn on(&self, line: usize) -> Vec<(usize, usize)> {
        self.0
            .iter()
            .filter(|s| s.line == line)
            .map(|s| (s.cols.start, s.cols.end))
            .collect()
    }

    /// The target of the label covering `at`, in text coordinates.
    pub(super) fn at(&self, at: Pos) -> Option<&Linked> {
        self.0
            .iter()
            .find(|s| s.line == at.line && s.cols.contains(&at.col))
            .map(|s| &s.target)
    }
}

/// The most of an address the status line shows, unless its host alone is
/// longer.
const SHOWN_CHARS: usize = 40;

/// Where the host of `to` ends: all up to the path, the query or the
/// fragment after `://`. 0 for an address without one.
fn host_end(to: &str) -> usize {
    to.find("://").map_or(0, |at| {
        let host = &to[at + 3..];
        at + 3 + host.find(['/', '?', '#']).unwrap_or(host.len())
    })
}

/// Why the system is not given `url` to open; `None` for a link to the web
/// with a host and no user name, or one to mail.
pub(super) fn refused(url: &str) -> Option<String> {
    let odd = |what: &str| Some(format!("no link with {what} is opened"));
    if url.contains('\\') {
        return odd("a backslash");
    }
    if url.contains(char::is_whitespace) {
        return odd("a space");
    }
    if url.contains(char::is_control) {
        return odd("a control character");
    }
    let Some((scheme, rest)) = url.split_once(':') else {
        return Some("no such link is opened".to_string());
    };
    match scheme.to_ascii_lowercase().as_str() {
        "mailto" => None,
        "http" | "https" => {
            let host = &url[..host_end(url)];
            let host = host.split_once("://").map_or("", |(_, host)| host);
            match (
                rest.starts_with("//") && !host.is_empty(),
                host.contains('@'),
            ) {
                (false, _) => Some("no link without a host is opened".to_string()),
                (true, true) => odd("a user name"),
                (true, false) => None,
            }
        }
        other => Some(format!("no {other} link is opened")),
    }
}

/// `to` with each char above ASCII by its code, `<U+0430>`: a letter of
/// another script can look like a Latin one.
pub(super) fn spelled(to: &str) -> String {
    let mut out = String::with_capacity(to.len());
    for c in to.chars() {
        match c.is_ascii() {
            true => out.push(c),
            false => out.push_str(&format!("<U+{:04X}>", u32::from(c))),
        }
    }
    out
}

/// `to` for the status line, spelled, in at most `room` chars. Its host is
/// whole, since that says where it leads, with as much of what follows as
/// fits `SHOWN_CHARS` and `room`; a host too long for `room` keeps its end,
/// where the domain is.
pub(super) fn shown(to: &str, room: usize) -> String {
    let to = &spelled(to);
    let (host, rest) = to.split_at(host_end(to));
    // Spelled, it is ASCII: a char is a byte.
    if host.len() > room {
        return match room {
            0 => String::new(),
            _ => format!("…{}", &host[host.len() - (room - 1)..]),
        };
    }
    let most = SHOWN_CHARS.saturating_sub(host.len());
    let spare = room - host.len();
    if rest.len() <= most && rest.len() <= spare {
        return to.clone();
    }
    // The mark that it is cut takes a char of the room, not of the most.
    match spare {
        0 => host.to_owned(),
        _ => format!("{host}{}…", &rest[..most.min(spare - 1).min(rest.len())]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A link's host is shown whole while there is room, what follows it
    /// cut; with less room the host keeps its end.
    #[test]
    fn shown_keeps_the_host() {
        let x = |n: usize| "x".repeat(n);
        let cases = [
            ("https://a.b/c".to_owned(), 80, "https://a.b/c".to_owned()),
            (
                format!("https://a.b/{}", x(40)),
                80,
                format!("https://a.b/{}…", x(28)),
            ),
            (
                format!("https://{}.b/c?d", x(40)),
                80,
                format!("https://{}.b…", x(40)),
            ),
            (
                format!("https://a.b?{}", x(40)),
                80,
                format!("https://a.b?{}…", x(28)),
            ),
            (
                format!("mailto:{}@b.c", x(40)),
                80,
                format!("mailto:{}…", x(33)),
            ),
            (
                format!("usage.md#{}", x(40)),
                80,
                format!("usage.md#{}…", x(31)),
            ),
            (
                "https://ex\u{430}mple.com/\u{202e}x".to_owned(),
                80,
                "https://ex<U+0430>mple.com/<U+202E>x".to_owned(),
            ),
            (
                "https://a.b/cdef".to_owned(),
                14,
                "https://a.b/c…".to_owned(),
            ),
            ("https://a.b/cdef".to_owned(), 11, "https://a.b".to_owned()),
            (
                "https://sub.evil.example/c".to_owned(),
                13,
                "…evil.example".to_owned(),
            ),
            ("https://a.b/c".to_owned(), 1, "…".to_owned()),
            ("https://a.b/c".to_owned(), 0, String::new()),
        ];
        for (to, room, want) in cases {
            assert_eq!(shown(&to, room), want, "{to} in {room}");
        }
    }

    /// Only a plain link to the web or to mail is the system's to open.
    #[test]
    fn refused_but_plain_links() {
        let opened = [
            "https://a.b",
            "HTTP://a.b:80/c?d=e@f#g",
            "https://ex\u{430}mple.com/",
            "mailto:a@b.c",
            "MailTo:a@b.c?subject=x",
        ];
        for url in opened {
            assert_eq!(refused(url), None, "{url}");
        }
        let refusals = [
            (
                "https://good.b@evil.c/",
                "no link with a user name is opened",
            ),
            ("https://a:b@evil.c", "no link with a user name is opened"),
            ("https://a.b\\@c.d/", "no link with a backslash is opened"),
            ("https://a.b/c d", "no link with a space is opened"),
            (
                "https://a.b/\x07",
                "no link with a control character is opened",
            ),
            ("https:/a.b", "no link without a host is opened"),
            ("https:a.b", "no link without a host is opened"),
            ("https:///a", "no link without a host is opened"),
            ("file:///etc/passwd", "no file link is opened"),
            ("javascript:alert(1)", "no javascript link is opened"),
            ("usage.md#x", "no such link is opened"),
        ];
        for (url, why) in refusals {
            assert_eq!(refused(url).as_deref(), Some(why), "{url}");
        }
    }
}
