use std::path::{Path, PathBuf};

/// Splits `s` into words as a shell would: on blanks, with '...' taken
/// as written, "..." too but for \" and \\, and a \ outside quotes
/// standing for the character after it.
pub fn split(s: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut w = String::new();
    let mut in_word = false;
    let mut quote = None;
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            _ if quote == Some(c) => quote = None,
            _ if quote == Some('\'') => w.push(c),
            '\\' => {
                let Some(&next) = it.peek() else {
                    return Err("trailing \\".to_string());
                };
                if quote == Some('"') && next != '"' && next != '\\' {
                    w.push(c);
                    continue;
                }
                it.next();
                w.push(next);
                in_word = true;
            }
            _ if quote == Some('"') => w.push(c),
            '\'' | '"' => {
                quote = Some(c);
                in_word = true;
            }
            ' ' | '\t' | '\n' => {
                if in_word {
                    words.push(std::mem::take(&mut w));
                    in_word = false;
                }
            }
            _ => {
                w.push(c);
                in_word = true;
            }
        }
    }
    if let Some(q) = quote {
        return Err(format!("unclosed {q}"));
    }
    if in_word {
        words.push(w);
    }
    Ok(words)
}

/// The path `name` means: a leading ~ is `home`. With no `home` such a
/// name means none: taken as it is, it would be a directory named ~
/// wherever vedi runs.
pub fn expand(home: Option<&Path>, name: &str) -> Result<PathBuf, String> {
    match name.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            let mut p = home.ok_or(NO_HOME)?.as_os_str().to_owned();
            p.push(rest);
            Ok(PathBuf::from(p))
        }
        _ => Ok(PathBuf::from(name)),
    }
}

/// What `expand` says of a leading ~ with no home directory.
pub const NO_HOME: &str = "~ needs a home directory";

#[cfg(test)]
mod tests {
    use super::*;

    /// A leading ~ is the home directory, alone or before a /; with no
    /// home it names nothing. Any other ~ is a ~.
    #[test]
    fn expands_home() {
        let home = Some(Path::new("/home/u"));
        let at = |h, name| expand(h, name);
        assert_eq!(at(home, "~"), Ok("/home/u".into()));
        assert_eq!(at(home, "~/a b"), Ok("/home/u/a b".into()));
        assert_eq!(at(home, "~a/b"), Ok("~a/b".into()));
        assert_eq!(at(home, "a/~"), Ok("a/~".into()));
        assert_eq!(at(None, "a"), Ok("a".into()));
        assert_eq!(at(None, "~a"), Ok("~a".into()));
        assert_eq!(at(None, "~"), Err(NO_HOME.to_string()));
        assert_eq!(at(None, "~/a"), Err(NO_HOME.to_string()));
    }

    #[test]
    fn split_words() {
        let tests: &[(&str, &[&str])] = &[
            ("", &[]),
            (" \t\n ", &[]),
            ("-F -S", &["-F", "-S"]),
            ("bat --color=always %s", &["bat", "--color=always", "%s"]),
            ("a 'b c' d", &["a", "b c", "d"]),
            (r#"a "b c" d"#, &["a", "b c", "d"]),
            (r#"--x="y z""#, &["--x=y z"]),
            (r"my\ file", &["my file"]),
            (r#""a \"b\" \\ \c""#, &[r#"a "b" \ \c"#]),
            (r"'a\b'", &[r"a\b"]),
            ("''", &[""]),
            ("sed -e 's/a/b/' %s", &["sed", "-e", "s/a/b/", "%s"]),
        ];
        for &(input, want) in tests {
            let want: Vec<String> = want.iter().map(|w| w.to_string()).collect();
            assert_eq!(split(input), Ok(want), "split({input:?})");
        }
        for (input, err) in [
            ("'a", "unclosed '"),
            (r#""a"#, r#"unclosed ""#),
            (r"a \", r"trailing \"),
        ] {
            assert_eq!(split(input), Err(err.to_string()), "split({input:?})");
        }
    }
}
