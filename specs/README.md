# Specs

Each file here is one behavior of `vedi` and runs as a test
(`cargo test -p vedi --test specs`). The prose at the top says what the behavior
is; the sections below show it. When a behavior changes, its file changes in the
same commit.

## Stepping through one

    bin/spec-step specs/mouse/click-moves-cursor.txt

prints each section as it runs and the screen it leaves, in a frame the
scenario's size, with the cursor's cell underlined. It waits for Enter before
each action; `q` runs to the end, as does stdin that is not a terminal.

## Format

Scenarios live at `specs/<feature>/<behavior>.txt`, one directory deep; the
runner only globs that shape. Free text before the first `-- name --` line
describes the behavior. Sections run in order, so keys and assertions
interleave.

```
Shift+Down extends the selection to the same column on the next line.

-- size --
20x4
-- input --
line 1
line 2
-- keys --
Shift+Down y
-- screen --
[line 1 ]
line 2

copied 1 line
-- cursor --
1 0
-- clipboard --
line 1

```

Setup:

| Section | Content |
|---|---|
| `-- size --` | `WxH`. Default `40x6`. |
| `-- args --` | The command line: `-S +G`, `--scrolled-by 1 --cursor-row 3`, `--clipboard-cmd false`. Split on whitespace, no quoting, so a `--clipboard-cmd` value cannot contain spaces. File names only name the input in the status line; the text still comes from `-- input --`. |
| `-- env --` | The `VEDI` environment variable: `-S --tab-width 2`, `--clipboard-cmd 'sh -c false'`. Split as vedi splits it, quotes and all. |
| `-- less-env --` | The `LESS` environment variable, which `--less-flags` reads: `FRX`, `-S -x4`. |
| `-- out-of-time --` | Empty. Every search behaves as a slow one does: a regex search runs out of time at once, a plain search after its first 512 lines. Neither finishes, since no time passes between a scenario's events. |
| `-- config --` | A config file body, laid over the default bindings: `map h left`, `map q none`, `wrap no`, `clipboard_cmd sh -c false`, `tab_width 4`. |
| `-- input --` | Text for the buffer. A section ending with a blank line is input that ends with a newline. Repeats append later. |
| `-- next-file --` | Input from here on comes from the next name in `-- args --`, for the status line's name. |
| `-- eof --` | Ends the input. Without one, input is complete before the first draw. |
| `-- warned --` | What vedi warned of as it started, a line each: `skipped d: a directory`. |
| `-- history --` | What the history file holds. Before the first key, what vedi starts with; after, what another vedi saved meanwhile. |

`size`, `args`, `env`, `less-env`, `config` and `warned` come before the first key.

`-- input --` and `-- eof --` may also come after keys. That is how `+G` follow,
`+N` waiting for its line and `--cursor-row` waiting for EOF are described.

- Each later `input` appends and delivers the reader's notification.
- An `-- eof --` anywhere in the file keeps the input open from the first draw.
  A file may end with a bare `-- eof --` to say "input was still being read";
  see `startup/follow-stops-on-key.txt`.

With `-F` the pager opens only once the text is known not to fit, as `main`
opens it: an `input` that outgrows the screen opens it, and an `eof` with the
text still fitting quits to print instead. Until one or the other there is no
screen to act on or assert about, and a section that tries fails.

Actions:

| Section | Content |
|---|---|
| `-- keys --` | Keys, as [below](#keys). |
| `-- paste --` | Text pasted, ended the way `-- input --` is: one event, not keys. |
| `-- mouse --` | Mouse events, as [below](#mouse). |
| `-- resize --` | `WxH`. |
| `-- file --` | The file on disk now holds this text, ended the way `-- input --` is. Needs a file in `-- args --`; disk starts as the input, each file's from its `-- input --` sections. With several files the section names the one that changed: `-- file b.txt --`. Before the first key, it is what the file held from the start, behind an `open_cmd`. |
| `-- reload --` | What `-- file --` takes, and the app is told the file changed: unless `--no-auto-reload`, `auto_reload no` or `:auto_reload no` is in effect, the reload lands before the next section. |

Assertions, checked at that point:

| Section | Content |
|---|---|
| `-- screen --` | Every row, marked up as [below](#screen), trailing spaces trimmed. vedi's version shows as `VERSION`. |
| `-- cursor --` | `row col`, 0-based, or `hidden`. |
| `-- bell --` | How many times the terminal's bell rang since the last `-- bell --`, or the start. |
| `-- program-status --` | The OSC 7501 reports written since the last `-- program-status --`, or the start, a line each: the state, then its message, if it has one. Empty for none. |
| `-- clipboard --` | The copied text; a copy ending in a newline ends the section with a blank line. |
| `-- written NAME --` | What `:write` put in the file NAME, ended as `-- clipboard --` is. Nothing is written to disk: the files in `-- args --` and the names written before are the ones that exist, with the directories on their paths, and what Tab lists. The home directory is `/home/u`. |
| `-- edited --` | What `v` last ran the editor on: `+LINE NAME`. No editor runs; a file read through an `open_cmd` is matched against its disk text. |
| `-- opened --` | The link `o` last had the system open; empty for none. Nothing is opened. |
| `-- docs-read --`, `-- tutorial-read --` | How many times the named page was requested in another vedi. None runs. |
| `-- kept --` | What `keep_view_on_quit` printed once the app quit, without its colors and links; empty for nothing. |
| `-- saved-history --` | What the history file holds once the app has quit; it stays as it was when nothing is saved. |
| `-- quit --` | The app quit. Follows the section that quit it — keys, or input or eof for `-F`; assertions may follow it, unless `-F` printed the text and the pager never opened. |

An `open_cmd` in `-- config --` runs no command: `-- input --` is what it
printed, by every command `O` steps to, and a `-- file --` before the first key
what the file holds, which `O` reads past the file's last command.

A clipboard command runs while the keys after it are handled; its result lands
before the next assertion.

Colors are not covered; those tests stay in `vedi/src/app/tests/`.

### keys

Keys are separated by spaces. Each is one of:

- A named key, with `Shift+`, `Ctrl+`, `Alt+` and `Cmd+`:
  `Up Down Left Right Home End PgUp PgDn Enter Esc Tab Backspace Delete Space`,
  `F1` to `F35` and the media keys `docs/configuration.md` names.
- A single character as itself, optionally with `Alt+`, `Cmd+` or
  `Cmd+Shift+`.
- `"quoted text"`, typed rune by rune.
- `KEY:"text"`, a key and the text the terminal says it typed, as
  `Alt+v:"√"`.

### mouse

| Event | Does |
|---|---|
| `click R C`, `dblclick R C`, `tripleclick R C` | Clicks a cell. |
| `rightclick R C` | Presses the right button and releases it on a cell. |
| `drag R C R C` | Presses at the first cell and releases at the second. |
| `press R C`, `release R C` | The halves of a click, so keys can come between. |
| `dblpress R C` | A double-click whose second press is held, so motion drags from the word. |
| `move R C` | Motion with the button held. |
| `wheel up`, `wheel down`, `wheel left`, `wheel right` | Turns the wheel, a count of ticks when one follows. `at R C` names the cell it is over, `wheel down 2 at 6 3`; without it, the first cell. |
| `wait` | A second passes, as between a press and its release for a long press. |
| `tick` | The auto-scroll timer armed by the last motion fires, a count of times when one follows. |

- `R C` is a screen cell, 0-based like `-- cursor --`.
- `Shift+` goes before a cell's event, `Shift+click 1 1`, or on the wheel's
  direction, `wheel Shift+up`.
- `Alt+` goes before `press`, `release`, `move` and `drag`, and `Alt+Shift+`
  before `click`.
- A second `click` is never a double-click: the clock moves on a second before
  each.

### screen

| Markup | Shows |
|---|---|
| `[` `]` | A run in reverse video: the selection, a control character. |
| `{` `}` | A search match. |
| `{{` `}}` | A match the cursor is in. |
| `[{` `}]` | A selected match: underlined, out of reverse video. |
| `<` `>` | A hint's label. |

- The status row, when shown in reverse video, is written plain. Its runs out
  of reverse video, a message among them, are in `[` `]`.
- A prompt's row, drawn plain, is written as the text rows are.
