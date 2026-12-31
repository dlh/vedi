# less compatibility

vedi can read less's flags, `LESS` and `LESSOPEN`, so a program that expects
less can run vedi instead.

- [Turning it on](#turning-it-on)
- [Flags](#flags)
- [LESS and VEDI](#less-and-vedi)
- [The prompt](#the-prompt)
- [LESSOPEN](#lessopen)
- [LESSEDIT and LESSHISTFILE](#lessedit-and-lesshistfile)
- [Flags that do nothing](#flags-that-do-nothing)
- [Other differences](#other-differences)

## Turning it on

Some programs run the pager with flags for less, or set `LESS` for it: git sets
`LESS=FRX` when it is unset. With `--less-flags`, vedi reads `LESS`, then the
flags after `--less-flags`, as less does. `--less-flags` goes first, on the
command line or in `VEDI`:

    export PAGER="vedi --less-flags"

Run through a link named `vediless` or `less`, vedi reads less's flags without
`--less-flags`, so it can stand in for less itself:

    ln -s "$(command -v vedi)" ~/.local/bin/less

`less_names` in `vedi.conf` sets the link names that do this, in place of
`vediless` and `less`. To add a link named `example`:

    less_names vediless less example

Run through such a link, `--version` prints the version of less before vedi's
own, for example `less 710 (vedi v2.20.0)`. Some programs ask less its version
to choose the flags they run it with, and treat a version they cannot read as
an old less.

vedi checks its name before it reads the command line, so a `--config` there
does not choose the file `less_names` comes from. It comes from the default
config file, or from the file `--config` in `VEDI` names.

## Flags

vedi accepts every flag of less 710: none is an error, and no flag's value is
taken for a file. These flags set vedi's own setting:

| less | vedi |
|---|---|
| `-F`, `--quit-if-one-screen` | `-F` |
| `-S`, `--chop-long-lines` | `--no-wrap` |
| `--wordwrap` | `--wrap-style word` |
| `-N`, `--LINE-NUMBERS` | `--line-numbers` |
| `-n`, `--line-numbers` | `--no-line-numbers` |
| `-i`, `--ignore-case` | `--search-case smart` |
| `-I`, `--IGNORE-CASE` | `--search-case insensitive` |
| `-R`, `-r` | `--view-style color` |
| `-x N`, `--tabs=N` | `--tab-width N` |
| `-x N,M`, `--tabs=N,M` | `--tab-stops` with each stop one higher: less counts columns from 0, vedi from 1 |
| `--header=L,C,N` | `--pin` for the `L` lines that start at line `N`, and `--pin-columns C` |
| `-j N`, `--jump-target=N` | `--jump-row N`; `-j.5` is `--jump-row 50%` |
| `--incsearch` | `--search-as-typed` |
| `-q`, `-Q`, `--quiet`, `--silent` | `--no-bell` |
| `-X`, `--no-init`, `--redraw-on-quit` | `--keep-view-on-quit` |
| `-~`, `--tilde` | `--no-end-markers` |
| `--past-eof` | `--scroll-past-end` |
| `-s`, `--squeeze-blank-lines` | `--squeeze-blank-lines` |
| `-e`, `-E`, `--quit-at-eof` | `--page-quits-at-end` |
| `-p PATTERN`, `+/PATTERN` | `--search PATTERN` |
| `+?PATTERN` | `--search-backward PATTERN` |
| `+&PATTERN` | `--filter PATTERN` |
| `+G`, `+F` | `+G` |
| `+N`, `+Ng` | `+N` |
| `+N%`, `+Np` | `+N%` |
| `-P PROMPT`, `--prompt=PROMPT` | [`status_format`](configuration.md#status_format); see [The prompt](#the-prompt) |
| `-L`, `--no-lessopen` | Leave `LESSOPEN` unread |
| `-?`, `--help` | `--help` |
| `-V`, `--version` | `--version`; through a link, [less's version first](#turning-it-on) |

- A pattern that starts with `!` finds the lines without a match.
- `-+` before a flag, as in `-+S`, sets it back to less's default.
- A flag not in the table [does nothing](#flags-that-do-nothing), as does one
  less does not have.
- A `-j` counted from the bottom, as `-j-2`, does nothing, nor do more than 8
  tab stops.
- Where no flag sets a setting, vedi's default stays: a pattern is a regular
  expression only with `search_regex yes`.
- A flag may follow a file. After `--`, every argument is a file.
- When `LESS` ends in a flag that lacks its value, the first argument is the
  value.

## LESS and VEDI

- `VEDI` still holds vedi's flags. They win over `LESS`, and the command line
  wins over both.
- git's `FRX` leaves the view on the screen after quitting, as `-X` asks;
  `export LESS=FR` does not.
- `LESSSECURE` set to any value but the empty one, `0` too, puts vedi in
  [secure mode](pager.md#secure-mode) as it does less, with less flags or
  without. So does `--secure`, after `--less-flags` too.

## The prompt

`-P` sets the status line's summary. vedi keeps the parts of less's prompt it
has a field for:

    export LESS='-P%f line %l/%L'

| less | vedi |
|---|---|
| `%f`, `%F`, `%g` | `{name}` |
| `%l`, as `%lt` or `%lb` | `{line}`, the cursor's line, whichever line of the screen less would count |
| `%L` | `{lines}` |
| `%p`, `%P` | `{percent}` |
| `%t` | Drops the spaces before it |
| Any other `%`, such as `%b`, the byte | Nothing |

Of less's conditions, vedi checks only `?e` as it draws the status line. It
settles the others once, when it reads the prompt:

| less | vedi shows |
|---|---|
| `?e` | Its first text while the cursor is on the last line, else its second. less asks for the end of the file on the screen. |
| `?f`, `?l`, `?L`, `?p`, `?P` | Its first text. |
| `?a` | Its first text when text comes before it in the prompt, else its second. |
| Any other, such as `?m` | Its second text. |

- `-Pm` and `-PM` set the prompts that `-m` and `-M` choose, as in less. With
  no such prompt, `-m` and `-M` keep vedi's summary.
- `-Ph`, `-P=` and `-Pw`, the prompts for help, `=` and waiting, do nothing.
- A prompt that comes out empty keeps vedi's summary.

## LESSOPEN

With less flags, vedi reads each file through the command in `LESSOPEN`, as
through an [`open_cmd`](configuration.md#open_cmd):

    export LESSOPEN="|lesspipe.sh %s"

- `sh` runs the command, with the file's name for `%s`. A command without
  exactly one `%s` is not run; `%%` is a `%`.
- Write `%s` as a word of its own, bare or quoted. Inside a longer quoted word,
  as in `"--name=%s"`, `sh` may split the name or leave it unexpanded.
- When the command prints nothing, the file is read as it is. With `||` in
  place of `|`, the file is read as empty when the command succeeds and prints
  nothing.
- `O` switches between the command's text and the file as it is.
- `--open-cmd`, `--no-open-cmd` and an `open_cmd` line each replace `LESSOPEN`.
- A `LESSOPEN` that does not start with `|` is not run: less would read the
  file such a command names, which vedi does not do.
- Standard input is never read through `LESSOPEN`.

## LESSEDIT and LESSHISTFILE

With less flags, `v` runs the command in `LESSEDIT`, unless an
[`edit_cmd`](configuration.md#edit_cmd) is set:

    export LESSEDIT='%E ?lm+%lm. %g'

- `%E` is `$VISUAL`, else `$EDITOR`, else `vi`; `%f` and `%g` are the file, and
  `%lm` the cursor's line.
- `?lm` and `?f` take their first text, and any other condition its second.
- Any other `%` is dropped.

`LESSHISTFILE=-` or `LESSHISTFILE=/dev/null` keeps no
[history](search.md#history) file. Any other value names less's own file, which
vedi neither reads nor writes: vedi's history stays in vedi's file.

## Flags that do nothing

vedi accepts these flags and their values, and they change nothing:

| Area | Flags |
|---|---|
| Searching | `-a`, `-A`, `-g`, `-G`, `--hilite-target`, `--match-shift`, `--search-options`, `--no-search-headers`, `--no-search-header-lines`, `--no-search-header-columns` |
| Scrolling | `-h`, `-y`, `-z`, `-#`, `--wheel-lines` |
| The screen | `-c`, `-C`, `-d`, `-J`, `-w`, `-W`, `--status-col-width`, `--status-line`, `--line-num-width`, `--no-number-headers`, `--rscroll`, `--form-feed`, `--no-vbell`, `--end-prompt` |
| Colors and control characters | `-D`, `--use-color`, `-u`, `-U`, `--proc-backspace`, `--proc-return`, `--proc-tab` |
| Files | `-b`, `-B`, `-f`, `-o`, `-O`, `-t`, `-T`, `--follow-name`, `--exit-follow-on-close`, `--file-size`, `--modelines`, `--show-preproc-errors`, `--autosave`, `--save-marks`, `--no-histdups` |
| Keys and the terminal | `-k`, `--lesskey-src`, `--lesskey-context`, `-K`, `--intr`, `--mouse`, `--MOUSE`, `--emouse`, `--no-paste`, `--no-keypad`, `--no-edit-warn`, `--use-backslash`, `-"` |

A number alone, as `-5`, is less's `-z5` and does nothing either.

## Other differences

- `-m` and `-M` do not bring less's own prompts: the status line keeps vedi's
  summary until `-P` gives one.
- Backspace overstrike, as man pages have, is drawn bold and underlined
  without a flag.
- `LESSCLOSE`, `LESSKEY` and a lesskey file are not read.
