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
- [What has no flag](#what-has-no-flag)

## Turning it on

Some programs run the pager with flags for less, or set `LESS` for it: git sets
`LESS=FRX` when it is unset. `--less-flags`, first on the command line or in
`VEDI`, has vedi read the flags after it as less does, and those in `LESS`
before them:

    export PAGER="vedi --less-flags"

A link to vedi named `vediless` or `less` reads them without the flag, so vedi
can stand in for less itself:

    ln -s "$(command -v vedi)" ~/.local/bin/less

`less_names` in `vedi.conf` gives the link's names instead, such as
`less_names vediless` to leave a link named `less` reading vedi's flags. vedi
reads it from the default config file, or the one `--config` in `VEDI` names.

## Flags

vedi takes every flag less 710 has: none is an error, and no flag's value is
read as a file. A flag vedi has a setting for sets it:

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
| `-x N,M`, `--tabs=N,M` | `--tab-stops`, each stop a column on: less counts them from 0 |
| `--header=L,C,N` | `--pin` with the `L` lines from line `N`, and `--pin-columns C` |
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
| `-P PROMPT`, `--prompt=PROMPT` | [`status_format`](usage.md#the-status-line), in [part](#the-prompt) |
| `-L`, `--no-lessopen` | Leave `LESSOPEN` unread |
| `-?`, `--help` | `--help` |
| `-V`, `--version` | `--version` |

- `!` first in a pattern takes the lines without a match.
- `-+` before a flag, as in `-+S`, sets it back to less's default.
- Any other flag [does nothing](#flags-that-do-nothing), as does one less does
  not have.
- A `-j` counted from the bottom, as `-j-2`, does nothing, nor do more than 8
  tab stops.
- A setting no flag sets keeps vedi's default: a pattern is a regular
  expression only with `search_regex yes`.
- A flag may follow a file. After `--`, every argument is a file.
- A flag that ends `LESS` without its value takes the first argument as it.

## LESS and VEDI

- `VEDI` still holds vedi's flags. They win over `LESS`, and the command line
  wins over both.
- git's `FRX` leaves the view on the screen after quitting, as `-X` asks.
  `export LESS=FR` drops that.
- `LESSSECURE=1` puts vedi in [secure mode](pager.md#secure-mode), with less
  flags or without. So does `--secure` among less's flags.

## The prompt

`-P` sets the status line's summary, as far as vedi has a field for what the
prompt shows:

| less | vedi |
|---|---|
| `%f`, `%F`, `%g` | `{name}` |
| `%l` | `{line}`, whichever line of the screen it asks for |
| `%L` | `{lines}` |
| `%p`, `%P` | `{percent}` |
| `%t` | Drops the spaces before it |
| Any other `%`, such as `%b`, the byte | Nothing |

    export LESS='-P%f line %l/%L'

- `?e` becomes the condition `end`, decided as the status line is drawn: the
  cursor on the last line, where less asks for the end on the screen.
- Every other condition is settled once. `?f`, `?l`, `?L`, `?p` and `?P` take
  their first text, `?a` does after any text, and the rest, such as `?m` with
  several files, take their second.
- `-Pm` and `-PM` set the prompts `-m` and `-M` show, as in less. `-m` and
  `-M` without one keep vedi's summary.
- The prompts for help, `=` and waiting, `-Ph`, `-P=` and `-Pw`, do nothing.
- A prompt left with nothing to show keeps vedi's summary.

## LESSOPEN

With less flags, vedi reads each file through the command in `LESSOPEN`, as
through an [`open_cmd`](configuration.md#open_cmd):

    export LESSOPEN="|lesspipe.sh %s"

- `sh` runs the command, `%s` the file's name. One without exactly one `%s`
  is not run; `%%` is a `%`.
- A file the command prints nothing for is read as it is. After `||` in place
  of `|`, it is empty when the command succeeds.
- `O` switches between the command's text and the file as it is.
- `--open-cmd`, `--no-open-cmd` and an `open_cmd` line each replace it.
- A `LESSOPEN` without the `|`, whose command prints the name of a file to
  read, is not run, and standard input is never read through it.

## LESSEDIT and LESSHISTFILE

With less flags, `LESSEDIT` is the command `v` runs, where no
[`edit_cmd`](configuration.md#edit_cmd) is set:

    export LESSEDIT='%E ?lm+%lm. %g'

- `%E` is `$VISUAL`, else `$EDITOR`, else `vi`; `%f` and `%g` are the file, and
  `%lm` the cursor's line.
- `?lm` and `?f` take their first text, and any other condition its second.
- Any other `%` is nothing.

`LESSHISTFILE=-` or `LESSHISTFILE=/dev/null` keeps no
[history](usage.md#history) file. Any other value names less's own file, which
vedi neither reads nor writes: its history stays in its own.

## Flags that do nothing

vedi reads these and their values, and sets nothing:

| Area | Flags |
|---|---|
| Searching | `-a`, `-A`, `-g`, `-G`, `--hilite-target`, `--match-shift`, `--search-options`, `--no-search-headers`, `--no-search-header-lines`, `--no-search-header-columns` |
| Scrolling | `-h`, `-y`, `-z`, `-#`, `--wheel-lines` |
| The screen | `-c`, `-C`, `-d`, `-J`, `-w`, `-W`, `--status-col-width`, `--status-line`, `--line-num-width`, `--no-number-headers`, `--rscroll`, `--form-feed`, `--no-vbell`, `--end-prompt` |
| Colors and control characters | `-D`, `--use-color`, `-u`, `-U`, `--proc-backspace`, `--proc-return`, `--proc-tab` |
| Files | `-b`, `-B`, `-f`, `-o`, `-O`, `-t`, `-T`, `--follow-name`, `--exit-follow-on-close`, `--file-size`, `--modelines`, `--show-preproc-errors`, `--autosave`, `--save-marks`, `--no-histdups` |
| Keys and the terminal | `-k`, `--lesskey-src`, `--lesskey-context`, `-K`, `--intr`, `--mouse`, `--MOUSE`, `--emouse`, `--no-paste`, `--no-keypad`, `--no-edit-warn`, `--use-backslash`, `-"` |

A number alone, as `-5`, is less's `-z5` and does nothing either.

## What has no flag

- less's own prompts, as `-m` and `-M` show them: the status line keeps
  vedi's summary until `-P` gives one.
- Backspace overstrike, as man pages have, is always drawn bold and underlined;
  it needs no `-R`.
- `LESSCLOSE`, `LESSKEY` and a lesskey file are not read.
