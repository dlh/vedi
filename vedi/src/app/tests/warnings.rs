use super::*;
use crate::app::warnings::KEPT;

// A reload warns of the same file again: it is listed once, and said as
// the list's only one.
#[test]
fn a_warning_repeated_is_kept_once() {
    let mut a = app(20, 4, "abc\n", options());
    a.warn("boom".into());
    a.warn("boom".into());
    assert_eq!(a.warnings, ["boom"]);
    assert_eq!(a.status, error("boom"));
}

#[test]
fn the_oldest_warning_goes_past_the_cap() {
    let mut a = app(20, 4, "abc\n", options());
    for i in 0..=KEPT {
        a.warn(format!("w{i}"));
    }
    assert_eq!(a.warnings.len(), KEPT);
    assert_eq!(a.warnings.front().map(String::as_str), Some("w1"));
    assert_eq!(a.status, error(&format!("{KEPT} warnings: w{KEPT}")));
}
