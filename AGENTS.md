# vedi

A pager: view ANSI-colored text, select with the keyboard, copy.

- `README.md` says what it does; `docs/` says how to use it: keys,
  configuration, and setting it up as the pager.
- `specs/` says exactly how, and enforces it: one plain-text scenario per
  behavior, run by `cargo test -p vedi --test specs`. Format in
  `specs/README.md`.
- `vedi/src/lib.rs` maps the modules; each `mod.rs` says what it owns and
  what it leaves to others.
- A behavior change edits its scenario in the same commit; a new behavior gets a
  new scenario and a line in `docs/`, or in `README.md` for a headline feature.
- Expected output states what vedi should draw, decided from the intended
  behavior. It is never copied from what vedi drew: a failure's `got` rows,
  `bin/spec-step`, a pty. A failure may correct a miscount, never what the row
  says.
- A change many screens show is one rule for `bin/spec-rewrite`, which never
  runs vedi; `make test` then checks each row it wrote.
- Each action has one scenario about it, not an assertion in passing in
  another. A new key for an existing action is named in that action's scenario
  and gets no scenario of its own.
- A default key works in terminals as shipped. One that needs a terminal setting
  is not bound, except in Terminal.app, which lacks mappings for many modified
  keys: its Send Text fix goes in the table in `docs/terminals.md`.
- Colors, read errors and the event loop are tested in Rust
  (`vedi/src/app/tests/`), as are `open_cmd` and vedi under git, man and other
  programs that run a pager, which run in the binary where no spec reaches
  (`vedi/tests/main/`); everything else belongs in `specs/`.
- A new action is also a `:` command of the same name, unless it moves, selects,
  opens a prompt or works at prompts alone; `KEY_ONLY` in
  `vedi/src/app/command.rs` lists those, and a test holds each action to one.
- `vedi/man/vedi.1` is written by hand, in mdoc. A change to a flag or an
  environment variable edits it in the same commit, and its `.Dd` date; tests
  check it names each flag and that `mandoc -T lint` passes. It lists only the
  keys, commands and settings to start with; `docs/` has them all.
- `CHANGELOG.md` is built from commit subjects by `make changelog` at release
  time; a feature commit never edits it.
- A commit that changes what the theme screenshots in `docs/media/` show
  re-records them with `make media`.
- `make test` must pass before every commit.
- Stage files by name, never `git add -A` or `git add .`: an untracked file may
  be one the user wrote while trying vedi from the repo root.
- Ask before a `feat:` commit: it bumps the minor version. Commit types and
  messages are in `docs/development.md`.
- A claim about speed comes from `make bench-compare`, not a single run.
- `make bench-compare` runs with `BENCH_JOBS` at 8 or more, cores allowing, and
  writes its output to a file, not through `tail`, to be read while it runs.
- `docs/development.md` says how to check, commit and release.
- When updating the benchmarks in `docs/comparison.md`, its vedi version is the
  one `make -s next-version` prints, without the `v`; when it fails, the last
  tag's.
- Docs, comments and commit messages are terse: say it once, in as few words as
  read clearly. No preamble, no restating the code. A commit message says what
  the commit does, not what it leaves out.
- Terse is few words, not clipped syntax: write as a person would say it. Each
  table cell, bullet and sentence names its own subject; no "The same, ...".
- A key or chord in docs is in backticks; `docs/development.md` says which, and
  `bin/lint-keys` checks it.
- Terms are defined in rustdoc. No `GLOSSARY.md` or `docs/adr/`;
  `docs/decisions.md` holds only decisions a user sees.
- A comment says why, or what the code cannot show: a constraint, a case it
  guards against. Never what the code does; delete one that only repeats it.
