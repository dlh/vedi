//! less's flags, held against less itself. With its output no
//! terminal less prints its files, as vedi does with -F, so a command
//! line both print the same for is one both split the same way into
//! flags, their values and files.

use super::*;

/// less, when it is on PATH and no older than 710: 668 splits some of
/// these command lines another way, a flag after a file among them. A
/// `less` that is a link to vedi is passed over for the next.
fn less() -> Option<PathBuf> {
    all_on_path("less").into_iter().find(|bin| {
        let version = || {
            let out = Command::new(bin).arg("--version").output().ok()?;
            let version = String::from_utf8_lossy(&out.stdout);
            // vedi by a less name gives the version of less too.
            if version.contains("(vedi ") {
                return None;
            }
            let n = version.strip_prefix("less ")?;
            n.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
        };
        version().is_some_and(|n: u32| n >= vedi::cli::LESS_VERSION)
    })
}

// The less docs/less.md says vedi takes the flags of is the one it
// gives as its version.
#[test]
fn docs_name_the_less_version() {
    let docs = include_str!("../../../docs/less.md");
    let claim = format!("every flag of less {}:", vedi::cli::LESS_VERSION);
    assert!(docs.contains(&claim), "{claim}");
}

/// Each word a case passes as a value is a file too, holding its own
/// name: one read as a file shows in what is printed.
const FILES: &[&str] = &[
    "f", "1", "2", "3", "4", "5", "x", "pat", "d+r", "G", "-x", "-S", "--",
];

/// What less and vedi print for `args`, with `vars` set for both.
fn both(d: &TempDir, bin: &Path, vars: &[(&str, &str)], args: &[&str]) -> (String, String) {
    let mut less = Command::new(bin);
    less.args(args)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("HOME", &d.0)
        .env("TERM", "dumb")
        .env("LESSHISTFILE", "-")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut vedi = linked(d, "vediless", args);
    vedi.env("VEDI", "-F --no-file-separators");
    for c in [&mut less, &mut vedi] {
        c.current_dir(&d.0).envs(vars.iter().copied());
    }
    (run(less, None).stdout, run(vedi, None).stdout)
}

#[test]
fn less_flags_split_as_less_splits_them() {
    let Some(bin) = less() else {
        eprintln!("skip: no less 710 or later");
        return;
    };
    let d = TempDir::new();
    for name in FILES {
        d.file(name, &format!("{name}\n"));
    }
    let cases: &[(&str, &[&str])] = &[
        ("", &["f"]),
        ("", &["f", "4"]),
        ("", &["-x4", "f"]),
        ("", &["-x", "4", "f"]),
        ("", &["-x4,8", "f"]),
        ("", &["-j5", "f"]),
        ("", &["-j", "5", "f"]),
        ("", &["-j.5", "f"]),
        ("", &["-j", "-5", "f"]),
        ("", &["-b", "4", "f"]),
        ("", &["-h4", "f"]),
        ("", &["-y", "4", "f"]),
        ("", &["-z-4", "f"]),
        ("", &["-z", "4", "f"]),
        ("", &["-#", "4", "f"]),
        ("", &["-#.5", "f"]),
        ("", &["-4", "f"]),
        ("", &["-P", "x", "f"]),
        ("", &["-Px", "f"]),
        ("", &["-Px$j", "5", "f"]),
        ("", &["-p", "f", "f"]),
        ("", &["-pf", "f"]),
        ("", &["-Dd+r", "f"]),
        ("", &["-D", "d+r", "f"]),
        ("", &["--tabs=4", "f"]),
        ("", &["--tabs", "4", "f"]),
        ("", &["--tab", "4", "f"]),
        ("", &["--jump-target=5", "f"]),
        ("", &["--jump-target", "5", "f"]),
        ("", &["--mouse", "f"]),
        ("", &["--MOUSE", "f"]),
        ("", &["--use-color", "f"]),
        ("", &["--wheel-lines=3", "f"]),
        ("", &["--wheel-lines", "3", "f"]),
        ("", &["--shift", "4", "f"]),
        ("", &["--prompt=x", "f"]),
        ("", &["--prompt", "x", "f"]),
        ("", &["--pattern=f", "f"]),
        ("", &["--pattern", "f", "f"]),
        ("", &["--quit-if", "f"]),
        ("", &["--chop", "4", "f"]),
        ("", &["--tilde", "f"]),
        ("", &["--no-init", "f"]),
        ("", &["--no-such", "f"]),
        ("", &["--no-such=1", "f"]),
        ("", &["--qui", "f"]),
        ("", &["-SNx4", "f"]),
        ("", &["-x4S", "f"]),
        ("", &["-Sx", "4", "f"]),
        ("", &["-SP", "x", "f"]),
        ("", &["-+x", "4", "f"]),
        ("", &["-+S", "f"]),
        ("", &["-S", "--", "-x", "f"]),
        ("", &["--", "4", "f"]),
        ("", &["f", "-S", "4"]),
        ("", &["f", "-x", "4"]),
        ("", &["+G", "f"]),
        ("", &["+5", "f"]),
        ("", &["+/f", "f"]),
        ("", &["++G", "f"]),
        ("", &["+", "G", "f"]),
        ("SN", &["f"]),
        ("-S -N", &["f", "4"]),
        ("-x", &["4", "f"]),
        ("-x4 --tabs=2 -j", &["5", "f"]),
        ("-Px$-j", &["5", "f"]),
        ("-Px$-j5", &["5", "f"]),
        ("--prompt=a b$ -S", &["f"]),
        ("--prompt", &["x", "f"]),
        ("+G", &["f"]),
        ("-j5 4", &["f"]),
        ("-P", &["x", "f"]),
        ("-P$", &["x", "f"]),
        ("-j ", &["5", "f"]),
        ("--tabs=", &["4", "f"]),
        ("", &["-+x4", "f"]),
        ("", &["-+P", "x", "f"]),
        ("", &["-+S", "4", "f"]),
        ("", &["f", "--", "-S", "--", "4"]),
        ("", &["f", "-x4", "5"]),
        ("", &["f", "+G", "4"]),
        ("", &["-x", "-S", "f"]),
        ("", &["f", "-P", "x", "4"]),
        ("", &["--tabs=", "4", "f"]),
        ("", &["-+", "x", "f"]),
        ("", &["-+--tabs", "4", "f"]),
    ];
    let mut differ = Vec::new();
    for &(env, args) in cases {
        let (less, vedi) = both(&d, &bin, &[("LESS", env)], args);
        if less != vedi {
            differ.push(format!(
                "LESS={env:?} {args:?}: less {less:?}, vedi {vedi:?}"
            ));
        }
    }
    for lessopen in [
        "|tr a-z A-Z < %s",
        "||tr a-z A-Z < %s",
        "|true %s",
        "||true %s",
        "||false %s",
        "cat %s",
    ] {
        let (less, vedi) = both(&d, &bin, &[("LESSOPEN", lessopen)], &["f", "x"]);
        if less != vedi {
            differ.push(format!(
                "LESSOPEN={lessopen:?}: less {less:?}, vedi {vedi:?}"
            ));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
