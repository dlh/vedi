# vedi and other tools

- [less](#less)
- [moor](#moor)
- [ov](#ov)
- [tmux copy mode](#tmux-copy-mode)
- [vim and other editors](#vim-and-other-editors)
- [Speed and memory](#speed-and-memory)

vedi exists to page, select and search colored text. It has a cursor:

- The arrows move it through the text.
- Shift extends a selection from it, which can run past the screen.
- Copy sends the selected text, plain, to the clipboard. A wrapped line copies
  as one line.

Each tool below does part of that in its own way, and has strengths of its own.

vedi also stops there. It draws the colors it is given and adds none. Syntax
highlighting, diff formatting, column layout and the like are not its job. Tools
such as bat, delta and column do them and pipe the result through vedi.

## less

less leaves selection to the terminal, which takes the characters on screen:

- The alternate screen has no scrollback, so a selection stays within one
  screen.
- In tmux with the mouse on, the drag goes to tmux.

To copy more, less has marks. `m` and a letter marks the top line. After a move
down, `|` and the letter pipes the lines from the mark to the bottom of the
screen through a command, such as `pbcopy`.

- less does not highlight the lines the copy will take. With `-J`, it shows the
  mark's letter beside its line.
- A mark is a line, so the copy cannot start or end partway through one.

vedi reads less's flags, `LESS` and `LESSOPEN` for programs that expect less:
see [less compatibility](less.md).

## moor

[moor](https://github.com/walles/moor) highlights source code itself. It leaves
selection to the terminal, and lets you choose whether the mouse scrolls or
selects, since a terminal sends the wheel and the drag together.

## ov

[ov](https://github.com/noborus/ov) is built for tabular text: a column mode
colors the columns, and header lines and columns stay fixed while the rest
scrolls. It selects with the mouse, by click, drag, double- and triple-click,
and copies over OSC 52 or to a command, as vedi does.

## tmux copy mode

tmux's copy mode has a cursor and keyboard selection, with vi or emacs keys,
over everything that has scrolled by in the pane.

It needs tmux, and it selects screen rows. A line the terminal wrapped copies
whole, but a line that a full-screen program drew across rows, as most pagers
do, copies with a newline at each row. vedi selects the text's own lines, in any
terminal.

## vim and other editors

`vim -R`, or `view`, has most of what vedi has: a cursor, a selection that `v`
starts and every motion extends, and `"+y` to copy it to the clipboard, wrapped
lines whole. Three things are missing.

**Colors.** vim shows escape sequences as text, so `git log --color | vim -`
reads `^[[33m` where a pager shows yellow. A plugin can color them:

- In vim, AnsiEsc conceals them with syntax rules, which vim applies only to the
  lines it draws, after one pass over the file.
- neovim no longer runs AnsiEsc. Its own plugins, baleia.nvim among them, mark
  up the whole buffer before the first screen. A [past run](#speed-and-memory)
  has the time and memory for that.
- neovim's built-in terminal colors them with no plugin:
  `nvim --cmd 'set scrollback=1000000' -c 'lua vim.api.nvim_open_term(0, {})'`.
  It opens at the last line, keeps at most a million lines, and cuts each at the
  window's width.

**Pipes.** vim reads its input to the end before it draws. A pipe shows nothing
until the command feeding it exits, and a command that never exits shows nothing
at all.

**The clipboard.** The copy needs a vim built with clipboard support, or a
neovim with a provider such as `pbcopy`. Over SSH it needs a plugin for OSC 52,
which neovim 0.10 turns on by itself.

emacs in view-mode is the same shape, with the region and the kill ring, and its
ansi-color library can color a buffer after the fact.

## Speed and memory

`make bench-pagers` runs each pager on a pty over a million generated lines, 54
columns of colored text each, and reports the median of five runs.

| | vedi | less | moor | ov | vim |
|---|---:|---:|---:|---:|---:|
| **File, ms** | | | | | |
| first screen | 4.4 | 5.5 | 31.8 | 64.1 | 558.7 |
| then until the last line shows | 55.5 | 0.3 | 106.5 | 2.0 | 4.5 |
| then until ready at the last line | 55.5 | 235.1 | 106.5 | 2.0 | 4.5 |
| launch to last line, total | 59.8 | 5.8 | 139.3 | 66.1 | 563.1 |
| then back to the first | 0.1 | 0.3 | 0.4 | 0.2 | 4.6 |
| a search that finds nothing | 14.9 | 995.3 | 114.2 | 1745.4 | 24.2 |
| a search for a line nine tenths down | 29.1 | 915.2 | 6.3 | 1568.2 | 40.9 |
| a filter's first screen | 1.0 | 0.9 | 113.4 | 48.3 | – |
| then to its last line | 41.6 | 39.6 | 1.0 | 1872.2 | – |
| a filter one line matches | 32.2 | 4784.8 | 112.2 | 1598.9 | – |
| **Stdin, ms** | | | | | |
| first screen | 4.4 | 6.1 | 24.1 | 63.4 | 674.4 |
| then to the last line | 62.0 | 463.6 | 124.2 | 6.4 | 9.4 |
| launch to last line, total | 66.3 | 469.6 | 148.3 | 69.4 | 683.9 |
| a search that finds nothing | 10.8 | 985.5 | 114.6 | 1722.5 | 21.9 |
| **Peak memory, MB** | | | | | |
| file | 5.3 | 2.5 | 351.0 | 76.9 | 99.4 |
| filter | 6.5 | 2.5 | 353.6 | 228.6 | – |
| stdin | 37.5 | 94.4 | 347.2 | 227.8 | 175.0 |

- Both times to the last line of a file count from the key press, and the totals
  from launch until the line shows.
- Searches run once the whole input is read.
- The first filter keeps one line in a hundred. The peak memory for a filter is
  from that one.
- Typing is sent as a paste to vedi and vim, which ask for bracketed paste,
  and as keys to the rest.

moor searches and filters again at each character typed, so its times cover
four to six of them. The search that finds nothing runs first, and moor's first
search is slower than its later ones.

less filters only the lines it draws. Its first two filter times stay the
same however long the input is, but when few lines match, it reads on until the
screen is full.

vim has no filter. It runs with its plugin and no other configuration.

neovim is left out, since its plugins and its terminal color the whole input
before the first screen. Past runs, to the first screen:

| | time | peak memory | date |
|---|---:|---:|---|
| baleia.nvim, neovim 0.12.5 | 7.3 s | 2.2 GB | 2026-10-03 |
| nvimpager 0.14.0, neovim 0.13.0 | 5.0 s | 1.7 GB | 2026-12-13 |
| `nvim_open_term`, neovim 0.13.0 | 70.6 s | 2.2 GB | 2026-12-13 |
| `nvim_open_term`, a neovim nightly with libghostty | 1.2 s | 0.9 GB | 2026-12-13 |

The table at the top comes from this run:

| Run | |
|---|---|
| Date | 2026-12-25 |
| Machine | Apple M3 Max, macOS 26.3 |
| vedi | 2.19.1 |
| less | 710 |
| moor | 2.20.0 |
| ov | 0.55.0 |
| vim | 9.2, AnsiEsc 13i, powerman's fork of 2019-04-07 |
