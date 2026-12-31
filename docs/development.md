# Development

- [Tools](#tools)
- [Checks](#checks)
- [Specs](#specs)
- [Man page](#man-page)
- [Markdown](#markdown)
- [Criterion benchmarks](#criterion-benchmarks)
- [Pager benchmarks](#pager-benchmarks)
- [Media](#media)
- [Website](#website)
- [Commits](#commits)
- [Default keys](#default-keys)
- [Releases](#releases)

## Tools

Requires Rust and make. The other tools, at the versions CI uses, come from
[mise](https://mise.jdx.dev):

- `.config/mise.toml` lists them and `.config/mise.lock` pins their checksums.
- `mise install` installs them, and `mise activate` in the shell puts them on
  PATH.
- vhs also needs ttyd and ffmpeg, which mise cannot install on macOS:
  `brew install ttyd ffmpeg`.
- `make aur` and the secrets script need [gh](https://cli.github.com), at any
  version.

## Checks

    make test           fmt-check, lint-keys, clippy, then cargo test --workspace
    make fmt            reformat the code with rustfmt
    make fmt-check      show what rustfmt would change (fails if any)
    make tidy           fail if Cargo.lock is out of date
    make lint-keys      fail on a key outside backticks in README.md or docs/
    make lint-commit    check the messages of COMMITS (origin/main..HEAD)
    make licenses       write target/LICENSE-THIRD-PARTY; fail on a license .config/about.toml does not accept
    make audit          fail on a RustSec vulnerability in Cargo.lock
    make outdated       list dependency updates published at least two weeks ago
    make bench          criterion benchmarks
    make bench-compare  benchmarks here against BENCH_GIT_BRANCH (main); see below
    make install        cargo install --path vedi --locked
    make web            write vedi for a page to target/vedi-web (wasm32-wasip1)
    make web-test       run that build without a page (needs node)
    make web-check      compare the page's pixels with vedi's cells (needs node and firefox)
    make web-touch      send the page touches and check whose each swipe is (needs node and firefox)
    make bench-pagers   vedi and six other pagers on a large file; needs them on PATH
    make release-check  validate .goreleaser.yaml (needs goreleaser and a git remote)
    make next-version   print the next tag, from the commits since the last
    make changelog      prepend the next release's entry to CHANGELOG.md, to edit before release-tag
    make release-notes  print the notes the next release carries: the first CHANGELOG.md entry
    make release-tag    commit the CHANGELOG.md entry and tag HEAD with the next version
    make aur            write the AUR packages to dist/aur/ (needs goreleaser and gh)
    make media          record the website's videos and the theme screenshots
    make site           build the website into site/dist (needs node)

CI runs `test`, `tidy`, `licenses` and `site` on every PR and push to main; run
them before committing. `make fmt` fixes what `fmt-check` finds. CI also runs
`nix flake check`, which builds `flake.nix` and runs the tests in its sandbox.

When GitHub finds no runner for a job of `ci` or `release`, the `retry` workflow
re-runs the job, up to 10 times. A job that fails on a runner is not retried.
The workflow stops when a release waits for approval.

`licenses` runs [cargo-about](https://github.com/EmbarkStudios/cargo-about).
`.config/about.toml` lists the licenses a dependency may carry, each compatible
with GPL-3.0-only. Adding one is a decision, not a fix for a failing check.

## Specs

Behaviors are specified and tested in `specs/`; see `specs/README.md`.
`bin/spec-step FILE` steps through one, showing the screen after each section.

`bin/spec-rewrite REGEX TO` makes a change that many screens show, once: it
rewrites each `-- screen --` row the regex matches, and `$fill` in `TO` pads the
row to the screen's width. It never runs vedi, so `make test` still checks every
row it wrote; a row it got wrong, or left alone for want of room, fails there
and is fixed by hand.

    bin/spec-rewrite --bottom --cols 40- \
        '^([/?&]\S*) +(\d+/\d+)$' '$1${fill}$2 smart   regex  not  [ ✕ ]'

## Man page

The man page, `vedi/man/vedi.1`, is hand-written mdoc. A change to a flag, a
default key, a setting or a `:` command edits it in the same commit, and its
`.Dd` date. `man vedi/man/vedi.1` shows it.

`make test` checks that it names:

- every flag of the usage text
- every key of `defaults.conf`
- every config verb
- every `:` command

Where mandoc is on PATH, it also checks that `mandoc -T lint` passes. macOS
ships mandoc, and the linux CI container installs it.

## Markdown

Prose in `.md` files wraps at 80 columns; tables and code blocks do not.
`.git-blame-ignore-revs` lists the commits that only rewrapped or reindented,
for `git config blame.ignoreRevsFile .git-blame-ignore-revs`. Such a commit
changes nothing else, or blame hides the change.

A key or chord is in backticks, a mouse chord too: `n`, `Esc`, `Alt+c`,
`⇧Space`, `Shift+click`. `bin/lint-keys` checks it, in `make test` and the
pre-commit hook.

- A heading keeps its keys bare.
- A modifier named alone, the arrows and a plain mouse gesture are prose.
- The tables in `docs/keys.md` stay bare: they are the help screen's rows.
- Prose that `bin/lint-keys` takes for a key, such as "Left Option key", goes
  in the script's list.

`make test` checks two docs against the code:

- The tables in `docs/keys.md` are the help screen's sections and rows.
- In `docs/configuration.md`, the Defaults blocks are `defaults.conf`, the vim
  and emacs blocks parse, and the Colors table names each element and its
  default.

## Criterion benchmarks

`make bench-compare` judges a change to speed. It runs the benchmarks at
`BENCH_GIT_BRANCH` and in the working tree in turn, `BENCH_ROUNDS` (3) times
with `BENCH_COUNT` (20) samples, and prints each one's change per round. A
change is real when its sign holds in every round. Both sides build with
functions aligned, so code moving elsewhere moves no benchmark. Each round runs
with an environment of another size, which moves the stack: where the stack
begins can slow a benchmark by a fifth, whatever the code. `BENCH_FILTER`, a
regex, picks benchmarks:

    make bench-compare BENCH_FILTER='^(search/|app/search)'

`BENCH_JOBS` runs that many benchmarks at once, each on a core of its own.

    make bench-compare BENCH_JOBS=8

All the jobs run one side, then all run the other, so both sides of a
benchmark run beside the same benchmarks. Each round changes which benchmarks
share a job, and which core a job has. The same code on both sides then differs
no more than it does with one job. macOS holds no process to a core, so give it
no more jobs than it has performance cores. `bin/bench-compare` takes the
number as `JOBS` in the environment.

A benchmark that runs on several threads would take as long on either side
held to one core. The `reader` benchmarks do, so they run after the jobs, one
at a time, on any core. `THREADED` in the environment, a regex, names them.

A round far off the others means the machine was busy, or the stack began where
that benchmark is slow. Loops stay unaligned, so a steady shift where the change
never reaches can still be layout; a build without the change's new work shows
it.

`bin/bench-commits BASE` runs the comparison for each commit after `BASE`
against its parent, to find the commit a slowdown came with. After `BASE` come
the last commit, the sample size, the rounds and the filter:

    bin/bench-commits main HEAD 20 3 '^app/key'

## Pager benchmarks

`bench-pagers` runs each pager on a pty over a million generated lines. It
reports the median time for each of these, with peak RSS:

- the first screen, from a file and from stdin
- to the end and back; to the end of a file is timed until the last line shows,
  then until the pager is ready
- from launch until the last line shows, on each input
- a failed search, on each input
- a search for the one line that matches, nine tenths of the way down
- a filter that keeps one line in a hundred: to its first screen, then to its
  last line
- a filter that keeps one line
- whether a color a line leaves open carries to the lines after it

How it runs:

- To reach a file's end, vedi reads the rest of its index before the last line
  shows; less seeks and shows the line, then counts the lines. From stdin, both
  read the rest of the pipe.
- The end key is pressed again every 1 ms until the last line shows, since a
  pager may jump to the end of what it has read so far.
- The home key is timed in a session of its own, a second after the pager is
  ready at the end. A pager still busy from the jump answers it faster than it
  does a person, and the rest slows whatever the pager does next.
- The pty answers the queries for device attributes, status, background color
  and cursor position, as a terminal would.
- The harness reads the screen, since a pager may redraw only the cells that
  changed.
- Each pager runs with its defaults: its home and config home are a directory
  that holds only the input.
- The file is read through before each pager, so none reads it from disk.
- Each filter runs in a session of its own, after the file is read to its end.
  Peak RSS for the file is the session with the searches, and for a filter the
  one that keeps one line in a hundred. A pager with no filter skips these.
- The color check opens a file of 200 lines whose first opens a color that none
  closes, goes to its end, and reads the last line's color. A pager that draws
  the first line in no color gets `no color`.
- streampager runs as `sp`, which `cargo install streampager` installs.
- minus is a library, so it runs as `minus-pager`, a crate in
  `bench-pagers/minus-pager` with a lockfile of its own, which
  `make bench-pagers` builds and passes as `--minus PATH`. Without it, minus is left out. A file is minus's `FileSource`;
  stdin is appended to its `InMemorySource` as it is read. Its search is typed
  150 ms after the prompt shows, since it loses the keys typed with the `/`. It
  reads the prompt's line from stdin, so a pipe is not searched.
- `BENCHFLAGS='--lines N --runs R'` changes the input and the repetitions.
- vim runs with `--plugins DIR`, a directory holding a checkout of
  [vim-plugin-AnsiEsc](https://github.com/powerman/vim-plugin-AnsiEsc) under
  that name, which colors the escapes. Without it, vim is left out.

The tables in `docs/comparison.md` come from a run with the defaults and the
plugin. A cell with no result is `–` where the pager lacks the feature, and
`fails` where it failed.

## Media

`make media` records the website's videos with
[vhs](https://github.com/charmbracelet/vhs), then the theme screenshots. Run it
after a change to the drawing or a theme, and commit what it rewrites.

| Tape in `docs/media/` | Input |
|---|---|
| `demo.tape`, `menu.tape` | The checked-in `docs/media/sample.txt`, lorem ipsum with SGR colors and an OSC 8 link |
| `filter.tape` | `vedi/src/app/status.rs`, read through bat as the `open_cmd` |
| `pin.tape` | The checked-in `docs/media/sample-table.txt`, a made-up table of a cluster's nodes, with SGR colors |

The videos are in the website's colors: the `vedi` theme, in the terminal of
`terminal/vedi.tape`, which their tapes, `shot.tape` and `bin/theme-previews`
read. bat colors `filter.tape` from the terminal's palette. vedi runs with its
defaults otherwise: the config home is `docs/media`, which holds no config.

`bin/theme-previews` fills in `docs/media/themes/theme.tape` for each theme in
`vedi/src/input/builtin/themes/`, and for no theme in a dark and a light
terminal, and writes a screenshot beside it. A new theme needs its terminal
colors added to the script.

`bin/social-preview` makes `preview.png`, the README's image and the
repository's social preview on GitHub, in `docs/media/social/`. It records
`shot.tape`, vedi showing `hello.diff` in the website's colors, and sets the
shot in `card.html`. It needs bat and Chrome. After the png changes, upload it
in the repository's settings.

| Command | Records |
|---|---|
| `make media-videos` | The videos |
| `make media-themes` | The theme screenshots |
| `make media-social` | The social preview |
| `make docs/media/menu.mp4` | One video, and only when its tape or input is newer; `-B` forces it, as after a change to vedi alone |

## Website

`make site` builds the website into `site/dist`, and `make site-serve` serves it
on port 8000. Both need node, and `make web`, which they run: the home page's
screen is vedi itself. The `pages` workflow publishes it on a push to
main; the repository's Pages source must be GitHub Actions.

| File in `site/` | Holds |
|---|---|
| `src/index.html` | The home page |
| `src/docs.html` | The frame of a docs page |
| `src/pose.js` | What the home page's screen opens on |
| `src/terminal.html` | The terminal page: vedi reading its own docs, as `vedi --docs` does, which typing `vedi` on a page opens |
| `build.mjs` | The build |
| `PRODUCT.md`, `DESIGN.md` | Who the site is for and how it sounds; how it looks |

The docs pages are `docs/*.md`, the README's Install and Usage, and
`CHANGELOG.md`, so edit those. The home page's speed figures are read from the
tables in `docs/comparison.md`, by each table's first heading and a column's. A
table whose first heading ends in `ms` or `MB` gets a bar under each result,
each column's lowest results in green and its failures in red. The build fails
on a link to a heading that does not exist.

Each video's tape also takes the still shown until the video plays,
`site/src/img/NAME.png`.

## Commits

Commit messages follow
[Conventional Commits](https://www.conventionalcommits.org/). `CHANGELOG.md`
is built from their subjects at release time:

- A breaking change, `feat:`, `fix:` and `perf:` each get a section.
- `refactor:`, `test:`, `docs:`, `build:`, `ci:` and `chore:` are left out,
  since they change nothing a user sees.

The type says what a user gets:

| Type | For |
|---|---|
| `feat:` | A new action, flag, setting, command or capability |
| `fix:` | An existing key, flag or action that misbehaves, or is missing where it belongs: a conventional key for an existing action, an action at a prompt it skipped |
| `perf:` | Speed or memory |
| `ci:` | Workflows, `.goreleaser.yaml`, and what the archives and packages hold |
| `chore:` | Housekeeping, and build tooling a user never sees |

A bug in a feature not yet released is fixed in that feature's commit, as a
fixup. A `fix:` would tell users of a fix to something they never had.

`bin/lint-commit` checks the type, the lengths below and the backticks.
`git config core.hooksPath .githooks` runs it, `make fmt-check` and
`make lint-keys` on every commit.

A subject is the changelog line, linked to its commit, so it says what vedi does
now, for the user:

- It is at most 72 characters: it names the common behavior, and the cases go
  in the body.
- It names the visible result, not the mechanism: "prompts keep their history",
  not "save prompt history".
- Keys, flags, settings and commands go in backticks, a command as `:edit`:
  "`&` starts with the search pattern".

The body is at most three lines of 80: what vedi now does, and the edge that
matters.
The spec holds the rest. Subject and body speak in vedi's own keys, flags and
settings; they name no other tool or editor that vedi echoes, and not how it is
built.

## Default keys

A default key works in terminals as shipped. A key that needs a terminal setting
is not bound, and the setting goes in `docs/terminals.md`.

Some terminals send a modified key as the plain one: most send `⇧Space` as
`Space`.
Such a key may still be bound. In those terminals it does what the plain key
does, and in the rest it does its own action.

Terminal.app is the exception. It lacks mappings for many modified keys, such as
`⇧↑` and `⌥↑`, so those are bound and its Send Text fixes are listed in
`docs/terminals.md`.

## Releases

### Tagging

`make next-version` prints the next tag. It fails when the commits since the
last tag hold none of these:

| Commit | Bumps |
|---|---|
| A breaking change: `type!:` or a `BREAKING CHANGE:` footer | major |
| `feat:` | minor |
| `fix:` or `perf:` | patch |

`make release-tag` prepends that tag's entry to `CHANGELOG.md`, from the commit
subjects, commits it, tags HEAD and prints the push that releases it:

    make release-tag
    git push origin main v1.2.3

To edit the entry first, `make changelog` writes it without committing
(`bin/changelog` prints it instead); commit it, and `release-tag` only tags.
`release-tag` stops when `make audit` fails.

### What a tag publishes

A pushed tag runs `.github/workflows/release.yml`, which publishes:

- A GitHub release: an archive for each platform, a source archive, a signed
  `checksums.txt` and the tag's `CHANGELOG.md` entry as its notes.
- A cask in [dlh/homebrew-tap](https://github.com/dlh/homebrew-tap).
- Two AUR packages: [vedi](https://aur.archlinux.org/packages/vedi) builds the
  source archive, and [vedi-bin](https://aur.archlinux.org/packages/vedi-bin)
  installs the linux archives.
- A `.deb` and an `.rpm` for each linux platform, on the GitHub release.
- The crate on [crates.io](https://crates.io/crates/vedi), at the tag's version;
  a checkout's `Cargo.toml` stays at 0.0.0.

`.goreleaser.yaml` lists what each archive and package holds.

Releases are immutable: a published one cannot be fixed, only followed by the
next version. If the `attest` job fails, re-run that job alone. `SECURITY.md`
shows how to verify a download.

`vedi -v` prints the tag, passed as `VEDI_VERSION`; builds from a checkout print
`git describe`, and others `unknown`. A flake has no tags: its build prints
the first release in `CHANGELOG.md` and the commit, as `v2.23.1+83718d8`.

`flake.nix` builds vedi for Nix from any commit, so a tag publishes nothing for
it. `nix flake update` moves `flake.lock` to a newer nixpkgs.

### Secrets

Darwin binaries are signed with a Developer ID Application certificate and
notarized (bare binaries can't be stapled; Gatekeeper checks the ticket online).
A tag release fails when a secret below is absent; elsewhere goreleaser skips
the steps that need it. The secrets live in the GitHub `release` environment,
which only the release workflow on a pushed `v*` tag can use. The API key comes
from App Store Connect: Users and Access → Integrations → Team Keys, Developer
role.

    APPLE_CERTIFICATE_P12_BASE64   the certificate, base64
    APPLE_CERTIFICATE_PASSWORD     its password
    APPLE_API_ISSUER_ID            API key issuer ID
    APPLE_API_KEY_ID               API key ID
    APPLE_API_KEY_P8_BASE64        API key .p8, base64
    HOMEBREW_TAP_TOKEN             GitHub token that pushes to the tap
    AUR_KEY                        SSH private key that pushes to the AUR

crates.io needs no secret: it trusts the release workflow. On the crate's
Settings → Trusted Publishing, add repository `dlh/vedi`, workflow `release.yml`
and environment `release`. A crate's first publish needs a token: set the
version in `vedi/Cargo.toml` by hand, then run
`cargo publish -p vedi --allow-dirty`.

The tap token is a fine-grained personal access token: Settings → Developer
settings → Fine-grained tokens, repository `dlh/homebrew-tap` only, Contents
read and write. The AUR key's public half goes on the AUR account: My Account →
SSH Public Key. The first push creates the package.

Export the certificate from Keychain Access (My Certificates → Developer ID
Application → File → Export Items… → .p12). Encode both files without line
breaks; goreleaser rejects wrapped base64:

    base64 -i Certificates.p12 | tr -d ' \n' | pbcopy
    base64 -i AuthKey_XXXXXXXXXX.p8 | tr -d ' \n' | pbcopy

To load them from a 1Password item whose fields carry the same names:

    bin/sync_secrets_from_1password.sh "op://Private/GitHub vedi Secrets"

### Trying a release locally

To build a snapshot without tagging:

    goreleaser build --snapshot --clean --single-target

Output lands in `dist/`, which is ignored. Only this platform's binary builds
here; the whole pipeline, short of notarizing, publishing and attesting, runs
from the Actions tab: release, Run workflow.

`make aur` writes the AUR packages to `dist/aur/vedi/` and `dist/aur/vedi-bin/`:
each `PKGBUILD`, its `.SRCINFO` and its sources, named as the `PKGBUILD` looks
for them, so makepkg builds without a release. vedi-bin takes the last
release's binaries, since only CI builds the linux ones. Copy a directory to an
Arch machine and run `makepkg -si` in it.
