# Keys

These are the defaults. `h` shows the bindings in effect, and
[Using vedi](usage.md) says what the keys do in more detail.

| Key | Action |
|---|---|
| h | Show the key bindings |
| q | Quit |
| Ctrl+q | Quit from anywhere |
| Q | Quit and print the selection or view |
| w | Toggle wrap / nowrap |
| W | Wrap at 80 cells / the screen's edge |
| Alt+w | Cycle the wrap style: char, word |
| \ | Toggle the edge markers |
| # | Toggle the line numbers |
| P | Pin the line or selection / unpin |
| R | Reload the file |
| v | Edit the file at the cursor's line |
| O | Read through the next open_cmd |
| Ctrl+z | Suspend to the shell |
| Alt+m, Tab | Show the menu |

## Moving

| Key | Action |
|---|---|
| Up, Down, Left, Right, Home, End, j, k, 0, $, Enter, Cmd+Left, Cmd+Right | Move the cursor |
| PgDn, Space, f, Ctrl+f, Ctrl+v | Down a page |
| PgUp, b, Ctrl+b, Alt+v, Shift+Space | Up a page |
| d, Ctrl+d | Down half a page |
| u, Ctrl+u | Up half a page |
| Ctrl+Left, Ctrl+Right, Alt+Left, Alt+Right, Alt+b, Alt+f | Move by word |
| Alt+Up, Alt+Down | Move by paragraph |
| g, G, <, >, Alt+<, Alt+>, Ctrl+Home, Ctrl+End, Cmd+Up, Cmd+Down | Start, end of the text |
| F | End of the text, following new lines |
| T, M, B | Top, middle, bottom of the shown text |
| z | Scroll back to the cursor |
| s | Jump to a match or line by hint |
| ,, . | Previous, next input |
| [, ] | Previous, next input or title |
| i | List the files and titles to go to |
| o | Open the link under the cursor |
| Y | Copy the link's address |
| S | Jump to a link by hint |
| m | Mark as a letter; Enter, a free one; Backspace clears the line's marks |
| ' | To a mark; ' to before the last jump; [, ] the previous, next |
| : | Command prompt; N goes to line N |

## Selecting

| Key | Action |
|---|---|
| J, K, Shift+Up, Shift+Down, Shift+Left, Shift+Right, Shift+Home, Shift+End, Ctrl+Shift+Home, Ctrl+Shift+End, Cmd+Shift+Left, Cmd+Shift+Right, Cmd+Shift+Up, Cmd+Shift+Down | Extend the selection |
| Shift+PgUp, Shift+PgDn | Extend by a page |
| Ctrl+Shift+Left, Ctrl+Shift+Right, Alt+Shift+Left, Alt+Shift+Right | Extend by word |
| Alt+Shift+Up, Alt+Shift+Down | Extend by paragraph |
| c | Toggle selecting a block of columns |
| Ctrl+a, Cmd+a | Select all |
| Esc | Clear the selection, then the search highlight |

## Mouse

| Key | Action |
|---|---|
| Click, drag | Move the cursor, select; with Shift, extend; held at an edge, scroll |
| Alt+drag, Alt+Shift+click | Select a block of columns |
| Double-, triple-click | Select the word, the line |
| Wheel | Scroll; with Shift, sideways |
| Right-click, long press, status line | Show the menu |

## Copying

| Key | Action |
|---|---|
| Ctrl+c, Cmd+c, y | Copy the selection as plain text |

## Searching

| Key | Action |
|---|---|
| / | Search as typed; ignores case if lowercase; empty repeats |
| ? | Search backward |
| n, N, Cmd+g, Cmd+Shift+g | Next and previous match; ? swaps them |
| & | Filter: list the lines that match; Enter goes to one |

## In the filter

These work only there, in place of the keys above.

| Key | Action |
|---|---|
| Enter | Go to the pointed line in the text |
| Esc | Clear a selection, then leave the filter |

## In the index

These work only there, in place of the keys above.

| Key | Action |
|---|---|
| e | Fold the directory / unfold it |
| t | Toggle the index's rows for directories |
| a | Toggle the index's titles |
| r | List only the files with a match, or without |

## In help

These work only there, in place of the keys above.

| Key | Action |
|---|---|
| a | Show the version and license |
| c | List the built-in configs |
| D | Read vedi's docs |

## Prompts

These work at the `/`, `?`, `&` and `:` prompts.

| Key | Action |
|---|---|
| Up, Down | Recall earlier lines at this prompt |
| PgDn, PgUp, Ctrl+f, Ctrl+b, Ctrl+v | Page the text, or the & pointer |
| Left, Right, Home, End, Ctrl+a, Ctrl+e, Cmd+Left, Cmd+Right | Move in the line |
| Ctrl+Left, Ctrl+Right, Alt+Left, Alt+Right, Alt+b, Alt+f | Move by word |
| Backspace, Shift+Backspace, Delete, Ctrl+d | Delete before, after the cursor |
| Alt+Backspace, Ctrl+Backspace, Ctrl+w | Delete the word before the cursor |
| Cmd+Backspace, Ctrl+u, Ctrl+k | Delete to the start, end of the line |
| Ctrl+q | Quit from anywhere |
| Alt+c | At / ? &: cycle the case: smart, sensitive, insensitive |
| Alt+r | At / ? &: toggle regex search |
| Alt+n | At / ? &: toggle negated search |
| Ctrl+n, Ctrl+p | At &: move the pointer a line |
| Tab | Complete; again, the next match |
| Shift+Tab | At the : prompt, complete; again, the match before |
| Esc, Ctrl+g, Ctrl+c | Cancel |

## Keys your terminal may keep

- **`Cmd+`** keys reach vedi only where the
  [terminal passes them on](terminals.md#cmd-keys). That works over SSH too.
  Off macOS, Cmd is Super.
- **`Alt+`** keys on macOS may need the terminal's
  [Option-as-Alt](terminals.md#option-as-alt) setting.
- **`Shift+`** arrows and some other modified keys need a
  [fix in Terminal.app](terminals.md#macos-terminalapp).
- **`Shift+Space`** is a key of its own only with the
  [kitty keyboard protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/),
  as in kitty and Ghostty, or with a
  [fix in Terminal.app](terminals.md#macos-terminalapp); elsewhere it is
  `Space`.

## Rebinding

Any key can be rebound in `vedi.conf`; see
[Configuration](configuration.md#the-file). For vim or emacs keys, set
[`keys vim` or `keys emacs`](configuration.md#keys).

A key with no binding says so on the status line.

These actions are unbound by default, as are a few `select_` ones that
[Defaults](configuration.md#defaults) lists:

| Action | Does |
|---|---|
| `toggle_selection` | Starts a selection that every motion extends, as `v` does in vim. |
| `copy_and_quit` | Copies the selection and quits. With no selection, moves down a line. |
| `prev_mark`, `next_mark` | Goes to the nearest [mark](usage.md#marks) above, below the cursor's line, wrapping past the ends, as `'[`, `']` do. |
| `mark_clear` | Clears all [marks](usage.md#marks), as `:mark_clear` does. |
| `explain` | Says what the next key does, as `:explain` does. |
