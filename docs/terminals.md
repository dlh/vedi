# Terminals

What a terminal needs before every key and the clipboard work in vedi.

| Terminal | See |
|---|---|
| kitty | [`Shift+click`](#shiftclick), [Scrollbar](#scrollbar), [Cmd keys](#cmd-keys), [Option as Alt](#option-as-alt), [scrollback](#kitty-scrollback) |
| Ghostty, iTerm2 | [Option as Alt](#option-as-alt) |
| Rex | [Links](#links), [Program status](#program-status), [`Shift+click`](#shiftclick) |
| Terminal.app | [Cmd keys](#cmd-keys), [Option as Alt](#option-as-alt), [its other keys](#macos-terminalapp) |
| tmux | [Clipboard](#clipboard) |

## Clipboard

Copy uses OSC 52, which reaches your local clipboard, including over SSH. For
a terminal without it, set a command in the config:

| System | Line in `vedi.conf` |
|---|---|
| macOS | `clipboard_cmd pbcopy` |
| Wayland | `clipboard_cmd wl-copy` |
| X11 | `clipboard_cmd xclip -selection clipboard` |

`--clipboard-cmd CMD` sets the command for one run. Terminal.app does not
support OSC 52, so vedi uses `pbcopy` there by itself.

In tmux, `set -g set-clipboard on` lets OSC 52 through.

## Links

vedi draws the text's OSC 8 links as links. An old terminal may print a link's
address as text, so vedi draws plain text when `$TERM` is `linux`, `sun` or
`sun-color`, starts with `vt` or contains `ansi`.

In Rex, `o` opens a link on the computer you sit at, over SSH too: Rex sets
`$BROWSER` to `rex-open`, which needs Remote Control on in Rex's settings.
Elsewhere over SSH, set
[`open_link_cmd`](configuration.md#open_link_cmd), or copy the address with
`Y`.

## Program status

vedi reports how reading its input goes with
[OSC 7501](https://www.superlogical.com/rex/docs/build/program-status), so a
tab that is not in front shows when a slow command behind a pipe has finished.
Rex shows the report; a terminal that does not know OSC 7501 ignores it.

| vedi reports | When |
|---|---|
| `working` | The status line says `reading…` or `following…`. |
| `done` | The read ends. |
| `idle` | A key or the mouse comes as the read ends or after it, or a quit cuts the read short. |
| `error` | The status line shows a read error. Keys and a quit leave `error` reported; a reload that reads the input clears it. |

Each report but `idle` has a message:

| Input | `working` | `done` |
|---|---|---|
| One file | `reading a.log` | `340 lines: a.log` |
| A pipe | `reading` | `340 lines` |
| Two or three files | `reading b.log` | `a.log, b.log` |
| More than three files | `reading b.log` | `a.log, b.log, c.log and 2 more` |

`working` names the file vedi is reading. While following, it says
`following a.log` instead of `reading a.log`. A file is named as it was given.

The message of `error` is the status line's, then the file when it is known:
`read error: Input/output error: b.log`.

vedi reports nothing when:

- Its input is all read before its first screen, or `-F` prints text that fits
  the screen.
- `program_status no` or `--no-program-status` is set. `:program_status no`
  while a report stands reports `idle` first.
- `$TERM` is `linux`, `sun` or `sun-color`, starts with `vt` or contains
  `ansi`: such a terminal may print the report as text.

## Shift+click

A terminal keeps `Shift+click` for its own selection while a program has the
mouse. vedi asks for it with XTSHIFTESCAPE (`\033[>1s`).

- xterm and Ghostty grant it unless configured not to.
- kitty does not. Unmap its shifted presses in `kitty.conf`:

      mouse_map shift+left press grabbed
      mouse_map shift+left click grabbed
      mouse_map shift+left doublepress grabbed
      mouse_map shift+left triplepress grabbed

  Each removes a kitty default.
- Rex does not pass `Shift+click` to vedi, with Alt or without, and has no
  setting for it. It does pass a drag with Alt.

## Scrollbar

kitty 0.51 and earlier keep clicks on the right part of the screen's last
column for kitty's own scrollbar, even while vedi has the mouse. vedi's
scrollbar is in that column, so only clicks on its left part reach it. The next
kitty release fixes that.

## Cmd keys

- kitty passes Cmd+ keys on to vedi, `Cmd+c` only when it has no selection of
  its own.
- Terminal.app keeps them.

## Option as Alt

On macOS the Option key composes a character: `Option+v`, `Option+b` and
`Option+f` type `√`, `∫` and `ƒ`.

Ghostty as shipped sends Option keys as Alt keys, with no character.

A terminal with the kitty keyboard protocol may report the key along with the
character, as kitty does, so the Alt+ keys work there as they are:

- The key's binding runs. Without one, the character's does: `map √ quit` works
  once `Alt+v` is unbound.
- At a prompt a key that edits the line does so, and any other types its
  character: `Option+b` and `Option+f` move by a word and do not type `∫` and
  `ƒ`.

Elsewhere the characters arrive alone, and nothing is bound to them, unless the
terminal is told to send Alt:

| Terminal | Setting |
|---|---|
| kitty | `macos_option_as_alt yes` in `kitty.conf` |
| Ghostty | `macos-option-as-alt = true` |
| iTerm2 | Profiles → Keys → Left Option key: Esc+ |
| Terminal.app | Profiles → Keyboard → Use Option as Meta key |

Option then no longer types symbols in that terminal.

## macOS Terminal.app

Terminal.app has no mapping for the keys below, so the program sees them
unmodified or as other keys. To use them, add each under Settings → Profiles →
Keyboard, with the action Send Text:

| Key | Text |
|-----|------|
| `⇧↑` | `\033[1;2A` |
| `⇧↓` | `\033[1;2B` |
| `⇧Home` | `\033[1;2H` |
| `⇧End` | `\033[1;2F` |
| `⇧⇞` | `\033[5;2~` |
| `⇧⇟` | `\033[6;2~` |
| `⌃Home` | `\033[1;5H` |
| `⌃End` | `\033[1;5F` |
| `⌃⇧Home` | `\033[1;6H` |
| `⌃⇧End` | `\033[1;6F` |
| `⌥↑` | `\033[1;3A` |
| `⌥↓` | `\033[1;3B` |
| `⌥⇧↑` | `\033[1;4A` |
| `⌥⇧↓` | `\033[1;4B` |
| `⌃⇧←` | `\033[1;6D` |
| `⌃⇧→` | `\033[1;6C` |
| `⌥⇧←` | `\033[1;4D` |
| `⌥⇧→` | `\033[1;4C` |
| `⇧Space` | `\033[32;2u` |

With Use Option as Meta key on, `⌥↑` and `⌥↓` need no entry.

## kitty scrollback

The [kitty](https://sw.kovidgoyal.net/kitty/) terminal can hand its scrollback
to a pager, in either of two ways.

**A binding.** This line in `kitty.conf` opens the scrollback in vedi, scrolled
to the rows you were looking at, with the cursor where it was:

    map <shortcut> launch --type overlay --stdin-source=@screen_scrollback --stdin-add-formatting vedi --hint-order bottom_up --scrolled-by @scrolled-by --cursor-row @cursor-y --cursor-col @cursor-x

vedi's scrollbar takes a column, so a line that fills kitty's width wraps to a
second row; `--no-scrollbar` keeps every row as kitty had it.

**The `scrollback_pager`.** This gets one line per screen row. `-S` keeps them
so, but a wrapped line then copies with a newline at each wrap:

    scrollback_pager vedi --hint-order bottom_up -S +INPUT_LINE_NUMBER

The cursor starts on the top row of the view, not where kitty had it: bind
kitty's `show_scrollback` key to the launch variant above for that.
