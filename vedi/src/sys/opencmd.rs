//! Reads an input by running a command on it.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Read};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::process::{ChildStdout, Command, Stdio};
use std::time::Duration;

use super::poll;
use super::proc::{Group, Killer};
use crate::text::buffer::ReadError;
use crate::text::source::Source;

/// A running command's output. Its failure, with its stderr, is the
/// read error once the output ends.
pub struct Cmd {
    group: Group,
    out: ChildStdout,
    state: State,
}

enum State {
    Running,
    /// Reaped. The error is `read_error`'s, until taken.
    Reaped(Option<ReadError>),
}

/// `arg` with each %s replaced by `name`, which need not be UTF-8,
/// and each %% by a %; whether it had a %s.
fn subst(arg: &str, name: &OsStr) -> (OsString, bool) {
    let (mut out, mut named) = (Vec::new(), false);
    let mut rest = arg.as_bytes();
    while let Some(i) = memchr::memchr(b'%', rest) {
        out.extend_from_slice(&rest[..i]);
        match rest.get(i + 1) {
            Some(b's') => {
                out.extend_from_slice(name.as_bytes());
                named = true;
            }
            Some(b'%') => out.push(b'%'),
            _ => {
                out.push(b'%');
                rest = &rest[i + 1..];
                continue;
            }
        }
        rest = &rest[i + 2..];
    }
    out.extend_from_slice(rest);
    (OsString::from_vec(out), named)
}

/// Runs `argv` for an input vedi does not read itself, as a named
/// pipe, with each `%s` replaced by `name`, or `name` appended when
/// there is none. The command's stdin is empty. The error is one of
/// starting it; a failure after that is the read error.
pub fn open(argv: &[String], name: &OsStr) -> io::Result<Cmd> {
    let name = path_like(name);
    let (mut args, named): (Vec<OsString>, Vec<bool>) =
        argv.iter().map(|a| subst(a, &name)).unzip();
    if !named.contains(&true) {
        args.push(name);
    }
    start(&args, Stdio::null())
}

/// Runs `argv` on `input`, its stdin, with each `%s` replaced by
/// `name`, which the command may tell the input's kind by or read
/// instead. The error is one of starting it.
pub fn filter(argv: &[String], name: &OsStr, input: File) -> io::Result<Cmd> {
    let name = path_like(name);
    let args: Vec<OsString> = argv.iter().map(|a| subst(a, &name).0).collect();
    start(&args, input.into())
}

/// `name`, or `./name` for one the command could take for something
/// else: an option, as `-x`, or a file on another host, as `host:x` is
/// to tar.
fn path_like(name: &OsStr) -> OsString {
    let bytes = name.as_bytes();
    let remote = bytes.iter().find(|b| matches!(b, b':' | b'/')) == Some(&b':');
    if bytes.starts_with(b"-") || remote {
        subst("./%s", name).0
    } else {
        name.to_os_string()
    }
}

fn start(args: &[OsString], stdin: Stdio) -> io::Result<Cmd> {
    let Some((prog, rest)) = args.split_first() else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "no command"));
    };
    let mut cmd = Command::new(prog);
    cmd.args(rest).stdin(stdin).stdout(Stdio::piped());
    let mut group = Group::spawn(&mut cmd)?;
    let out = group.stdout().expect("stdout piped");
    Ok(Cmd {
        group,
        out,
        state: State::Running,
    })
}

impl Cmd {
    pub fn killer(&self) -> Killer {
        self.group.killer()
    }
}

impl Source for Cmd {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.out.read(buf)?;
        if n == 0 && !buf.is_empty() && matches!(self.state, State::Running) {
            self.state = State::Reaped(self.group.wait()?.map(ReadError::Command));
        }
        Ok(n)
    }

    fn more(&mut self, within: Duration) -> bool {
        poll::readable(&self.out, within)
    }

    fn read_error(&mut self) -> Option<ReadError> {
        match &mut self.state {
            State::Reaped(err) => err.take(),
            State::Running => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{Duration, Instant};

    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    /// Reads `c` to its end: the output, and the error it ended with.
    fn read_all(c: &mut Cmd) -> (String, Option<String>) {
        let mut out = Vec::new();
        let mut buf = [0; 4];
        loop {
            let n = Source::read(c, &mut buf).unwrap();
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n]);
        }
        let err = c.read_error().map(|e| e.to_string());
        (String::from_utf8(out).unwrap(), err)
    }

    // %s is the file name, one argument even with a space in it, and
    // the command's output is what is read.
    /// %s is the name and %% a %, which names nothing.
    #[test]
    fn subst_names_and_escapes() {
        let s = |arg: &str| {
            let (out, named) = subst(arg, OsStr::new("f"));
            (out.into_string().unwrap(), named)
        };
        assert_eq!(s("cat %s"), ("cat f".to_string(), true));
        assert_eq!(s("echo %%s %s 100%"), ("echo %s f 100%".to_string(), true));
        assert_eq!(s("%%s%d"), ("%s%d".to_string(), false));
    }

    #[test]
    fn open_file() {
        let name = std::env::temp_dir().join(format!("vedi-open {}.txt", std::process::id()));
        fs::write(&name, "hello\n").unwrap();
        let got = open(&args(&["cat", "%s"]), name.as_os_str()).map(|mut c| read_all(&mut c));
        let _ = fs::remove_file(&name);
        assert_eq!(got.unwrap(), ("hello\n".into(), None));
    }

    // The name's bytes reach the command as they are.
    #[test]
    fn open_name_not_utf8() {
        let name = OsString::from_vec(vec![b'f', 0xff]);
        let mut c = open(&args(&["echo", "%s"]), &name).unwrap();
        let mut out = Vec::new();
        let mut buf = [0; 8];
        loop {
            let n = Source::read(&mut c, &mut buf).unwrap();
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n]);
        }
        assert_eq!(out, [b'f', 0xff, b'\n']);
    }

    // A name that starts with - reaches the command as a path, not an
    // option, whether substituted or appended.
    #[test]
    fn open_dash_name() {
        let mut c = open(&args(&["echo", "%s"]), OsStr::new("-n")).unwrap();
        assert_eq!(read_all(&mut c), ("./-n\n".into(), None));
        let mut c = open(&args(&["echo"]), OsStr::new("--version")).unwrap();
        assert_eq!(read_all(&mut c), ("./--version\n".into(), None));
    }

    // A name with a : before any / reaches the command as a path, not a
    // file on another host, whether it is opened or read on stdin.
    #[test]
    fn colon_name() {
        for (name, want) in [
            ("host:a.tar", "./host:a.tar\n"),
            (":a.tar", "./:a.tar\n"),
            ("dir/a:b.tar", "dir/a:b.tar\n"),
            ("/a:b.tar", "/a:b.tar\n"),
        ] {
            let argv = args(&["echo", "%s"]);
            let mut c = open(&argv, OsStr::new(name)).unwrap();
            assert_eq!(read_all(&mut c), (want.into(), None));
            let input = File::open("/dev/null").unwrap();
            let mut c = filter(&argv, OsStr::new(name), input).unwrap();
            assert_eq!(read_all(&mut c), (want.into(), None));
        }
    }

    #[test]
    fn open_inside_word() {
        let mut c = open(&args(&["echo", "file=%s"]), OsStr::new("f.rs")).unwrap();
        assert_eq!(read_all(&mut c), ("file=f.rs\n".into(), None));
    }

    // A command without %s gets the name as its last argument, and its
    // stdin is empty.
    #[test]
    fn open_without_percent() {
        let mut c = open(&args(&["echo", "-n"]), OsStr::new("f.rs")).unwrap();
        assert_eq!(read_all(&mut c), ("f.rs".into(), None));
        let mut c = open(&args(&["sh", "-c", "cat; echo \"$0\""]), OsStr::new("f.rs")).unwrap();
        assert_eq!(read_all(&mut c), ("f.rs\n".into(), None));
    }

    // A filter reads the input on stdin and gets the name only where %s
    // asks.
    #[test]
    fn filter_reads_stdin() {
        let name = std::env::temp_dir().join(format!("vedi-filter-{}", std::process::id()));
        fs::write(&name, "hello\n").unwrap();
        let run = |argv: &[&str]| {
            let input = File::open(&name).unwrap();
            read_all(&mut filter(&args(argv), OsStr::new("f.rs"), input).unwrap())
        };
        let got = [
            run(&["sh", "-c", "echo $#; cat", "sh"]),
            run(&["sh", "-c", "echo $1; cat", "sh", "%s"]),
        ];
        let _ = fs::remove_file(&name);
        assert_eq!(got[0], ("0\nhello\n".into(), None));
        assert_eq!(got[1], ("f.rs\nhello\n".into(), None));
    }

    // A non-zero exit is the read error once the output ends, with what
    // the command wrote to stderr.
    #[test]
    fn open_fails() {
        let argv = args(&[
            "sh",
            "-c",
            "echo partial; echo oops >&2; exit 3",
            "sh",
            "%s",
        ]);
        let mut c = open(&argv, OsStr::new("f")).unwrap();
        assert_eq!(
            read_all(&mut c),
            ("partial\n".into(), Some("exit status: 3: oops".into()))
        );
    }

    #[test]
    fn open_not_found() {
        assert!(open(&args(&["vedi-no-such-command", "%s"]), OsStr::new("f")).is_err());
    }

    // Drop ends a command still running, without waiting for it to
    // finish on its own.
    #[test]
    fn drop_kills() {
        let c = open(&args(&["sleep", "10"]), OsStr::new("f")).unwrap();
        let start = Instant::now();
        drop(c);
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    // Output closed is not more to read: the read after it waits for
    // the command to exit.
    #[test]
    fn more_ends_with_the_output() {
        let script = "echo x; exec 1>&-; sleep 30";
        let mut c = open(&args(&["sh", "-c", script]), OsStr::new("")).unwrap();
        let mut buf = [0; 2];
        c.out.read_exact(&mut buf).unwrap();
        // Woken by the close, if it is yet to come.
        assert!(!c.more(Duration::from_secs(10)));
        c.killer().kill();
    }

    // A command that closes its output and runs on: what it wrote last
    // is sent before the read that waits for it to exit.
    #[test]
    fn output_closed_early_is_sent() {
        use std::sync::mpsc;

        use crate::text::reader;
        use crate::text::source::Concat;

        let script = "echo first; sleep 0.1; echo last; exec 1>&-; sleep 30";
        let c = open(&args(&["sh", "-c", script]), OsStr::new("")).unwrap();
        let killer = c.killer();
        let (tx, rx) = mpsc::channel();
        let keep = reader::Keep::Pieces { spill: u64::MAX };
        reader::spawn(Concat::new(vec![Box::new(c)]), keep, 0, move |_, p| {
            tx.send(p).is_ok()
        });
        let mut seen = Vec::new();
        while !seen.ends_with(b"last\n") {
            match rx.recv_timeout(Duration::from_secs(10)) {
                Ok(p) => seen.extend(reader::tests::sent(&p).unwrap_or_default()),
                Err(e) => panic!("{e}: read {:?}", String::from_utf8_lossy(&seen)),
            }
        }
        killer.kill();
        assert_eq!(seen, b"first\nlast\n");
    }
}
