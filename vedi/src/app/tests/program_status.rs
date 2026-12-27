use super::*;

/// A read that fails is reported as an error, not as done, with what
/// the status line says. A key leaves it reported.
#[test]
fn read_error_is_reported() {
    let (mut a, mut ix) = reading(30, 4, reporting());
    feed(&mut a, &mut ix, "partial");
    a.draw();
    assert_eq!(reports(&mut a), ["state=working:app=vedi:msg=cmVhZGluZw=="]);
    done(&mut a, &mut ix, Some("disk on fire"));
    // "read error: disk on fire"
    let error = "state=error:app=vedi:msg=cmVhZCBlcnJvcjogZGlzayBvbiBmaXJl";
    assert_eq!(reports(&mut a), [error]);
    press(&mut a, "j");
    assert_eq!(reports(&mut a), [""; 0]);
}

/// Quitting while the input is still being read reports idle, so the
/// terminal is not left showing vedi at work.
#[test]
fn quit_while_reading_is_idle() {
    let (mut a, mut ix) = reading(30, 4, reporting());
    feed(&mut a, &mut ix, "partial");
    a.draw();
    assert_eq!(reports(&mut a), ["state=working:app=vedi:msg=cmVhZGluZw=="]);
    press(&mut a, "q");
    assert_eq!(reports(&mut a), ["state=idle:app=vedi"]);
}

/// A read error names the file when there is one to name.
#[test]
fn read_error_names_the_file() {
    let opts = Options {
        names: vec!["a.log".to_string()],
        ..reporting()
    };
    let (mut a, mut ix) = reading(30, 4, opts);
    feed(&mut a, &mut ix, "partial");
    a.draw();
    reports(&mut a);
    done(&mut a, &mut ix, Some("disk on fire"));
    // "read error: disk on fire: a.log"
    let error = "state=error:app=vedi:msg=cmVhZCBlcnJvcjogZGlzayBvbiBmaXJlOiBhLmxvZw==";
    assert_eq!(reports(&mut a), [error]);
}
