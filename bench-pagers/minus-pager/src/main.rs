//! Pages a file, or stdin, with minus, a library, for `bench-pagers` to
//! time. A file is minus's own `FileSource`, as in its `file-source`
//! example; stdin is appended to an `InMemorySource` as it is read,
//! while minus draws.

use std::io::{self, Read};
use std::process::ExitCode;
use std::thread;

use minus::source::{FileSource, InMemorySource};

fn main() -> ExitCode {
    match page() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("minus-pager: {e}");
            ExitCode::FAILURE
        }
    }
}

fn page() -> Result<(), Box<dyn std::error::Error>> {
    let pager = minus::Pager::new();
    match std::env::args_os().nth(1) {
        Some(path) => pager.set_data_source(FileSource::open(path)?)?,
        None => {
            let text = InMemorySource::new();
            pager.set_data_source(text.clone())?;
            thread::spawn(move || feed(io::stdin().lock(), &text));
        }
    }
    minus::dynamic_paging(pager)?;
    Ok(())
}

/// Appends input to text a read at a time, whole lines only: a read can
/// end inside a character.
fn feed(mut input: impl Read, text: &InMemorySource) {
    let mut buf = vec![0; 64 << 10];
    // The start of a line whose end is not read yet.
    let mut held = Vec::new();
    loop {
        let n = match input.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        held.extend_from_slice(&buf[..n]);
        if let Some(end) = held.iter().rposition(|&b| b == b'\n') {
            text.append(&String::from_utf8_lossy(&held[..=end]));
            held.drain(..=end);
        }
    }
    // No `finish`: minus 6.0.0 stops looking at a source once it is
    // finished, so text it has not seen by then, the whole of a short
    // pipe, never shows.
    text.append(&String::from_utf8_lossy(&held));
}
