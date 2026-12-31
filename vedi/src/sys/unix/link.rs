//! Opens a link in the program set for it, else the system's.

use std::env;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// An opener that fails later than this is not reported: by then it
/// opened, and the message would be about nothing on the screen.
const FAILS_WITHIN: Duration = Duration::from_secs(5);

/// The most of what a failed opener said that is read.
const SAID_BYTES: usize = 4096;

/// How long what a failed opener said is waited for, once it has ended.
const SAID_WITHIN: Duration = Duration::from_millis(50);

/// Why the system's program would show a link to nobody: over ssh it opens
/// on the far machine, and with no display it has nowhere to.
fn nowhere(ssh: bool, display: bool) -> Option<&'static str> {
    match (ssh, display) {
        (true, _) => Some("over ssh: set open_link_cmd"),
        (false, false) => Some("no display: set open_link_cmd"),
        (false, true) => None,
    }
}

/// `argv` with each %s replaced by `url`, or `url` appended when there is
/// no %s; `None` for an empty argv.
fn from_template(argv: &[String], url: &str) -> Option<Command> {
    let (prog, rest) = argv.split_first()?;
    let mut cmd = Command::new(prog.replace("%s", url));
    cmd.args(rest.iter().map(|a| a.replace("%s", url)));
    if !argv.iter().any(|a| a.contains("%s")) {
        cmd.arg(url);
    }
    Some(cmd)
}

/// The system's program for `url`; the error is where it would not show.
fn system(url: &str) -> Result<Command, String> {
    let set = |name: &str| env::var_os(name).is_some_and(|v| !v.is_empty());
    let mac = cfg!(target_os = "macos");
    let ssh = set("SSH_CONNECTION") || set("SSH_TTY");
    if let Some(why) = nowhere(ssh, mac || set("DISPLAY") || set("WAYLAND_DISPLAY")) {
        return Err(why.to_string());
    }
    let mut cmd = Command::new(if mac { "open" } else { "xdg-open" });
    cmd.arg(url);
    Ok(cmd)
}

/// Told why an opener failed, from the thread that waited for it.
pub type Failed = Box<dyn FnOnce(String) + Send>;

/// Has `url` opened, and does not wait for it: by `open_link_cmd`, an
/// argv, else by `browser`, `$BROWSER` as an argv, for a link to the web,
/// else by the system. A command that is set is trusted to reach the
/// reader, over ssh too. The error is what the status line says of one
/// that did not start; one that starts and fails within `FAILS_WITHIN`
/// tells `failed` why.
pub fn open(
    open_link_cmd: Option<&[String]>,
    browser: Option<&[String]>,
    url: &str,
    failed: Failed,
) -> Result<(), String> {
    // Not `eq_ignore_ascii_case`: a second caller in the crate takes it
    // out of the search's inner loop, where it is compiled in, and a
    // search is then a twentieth slower.
    let web = ["http:", "https:"].iter().any(|s| {
        let head = url.bytes().map(|b| b.to_ascii_lowercase());
        head.take(s.len()).eq(s.bytes())
    });
    let set = open_link_cmd.or(browser.filter(|_| web));
    let mut cmd = match set.and_then(|argv| from_template(argv, url)) {
        Some(cmd) => cmd,
        None => system(url)?,
    };
    // By its name alone: the status line is short, and the error is first.
    let name = Path::new(cmd.get_program())
        .file_name()
        .unwrap_or(cmd.get_program())
        .to_string_lossy()
        .into_owned();
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{name}: {e}"))?;
    let began = Instant::now();
    // What it says is read apart from the wait for it: a browser it starts
    // may hold the pipe open long after it has ended. All of it is read,
    // since with the pipe closed its next word would end it.
    let said = Arc::new(Mutex::new(Vec::new()));
    if let Some(mut err) = child.stderr.take() {
        let said = Arc::clone(&said);
        thread::spawn(move || {
            let mut buf = [0; 1024];
            while let Ok(n @ 1..) = err.read(&mut buf) {
                let mut said = said.lock().unwrap_or_else(|e| e.into_inner());
                let room = SAID_BYTES.saturating_sub(said.len());
                said.extend_from_slice(&buf[..n.min(room)]);
            }
        });
    }
    // It may stay up as long as what it opened: reaped apart, it is no
    // zombie meanwhile.
    thread::spawn(move || {
        let Ok(status) = child.wait() else { return };
        if status.success() || began.elapsed() >= FAILS_WITHIN {
            return;
        }
        // Its last words may still be in the pipe.
        thread::sleep(SAID_WITHIN);
        let said = said.lock().unwrap_or_else(|e| e.into_inner());
        let said = String::from_utf8_lossy(&said);
        let why = said.lines().find(|l| !l.trim().is_empty());
        let why = why.map_or(status.to_string(), |l| l.trim().to_string());
        failed(format!("{name}: {why}"));
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_where_it_shows() {
        assert_eq!(nowhere(false, true), None);
        assert_eq!(nowhere(true, true), Some("over ssh: set open_link_cmd"));
        assert_eq!(nowhere(false, false), Some("no display: set open_link_cmd"));
    }

    #[test]
    fn template_places_the_url() {
        let argv =
            |words: &[&str]| -> Vec<String> { words.iter().map(|w| w.to_string()).collect() };
        let args = |words: &[&str]| -> Vec<String> {
            let cmd = from_template(&argv(words), "https://a.b/?c d").unwrap();
            (cmd.get_args().map(|a| a.to_string_lossy().into_owned())).collect()
        };
        assert_eq!(args(&["rex", "open"]), ["open", "https://a.b/?c d"]);
        assert_eq!(
            args(&["x", "--url=%s", "-n"]),
            ["--url=https://a.b/?c d", "-n"]
        );
        assert!(from_template(&[], "u").is_none());
    }
}
