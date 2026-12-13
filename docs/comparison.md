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

To copy more, less has marks. `m` and a letter marks the top line. After a move,
`|` and the letter pipes the lines from there to the screen through a command,
such as `pbcopy`.

- Nothing shows which lines are marked until they are copied.
- A mark is a line, so the copy cannot start or end partway through one.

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
| first screen from a file, ms | 4.2 | 5.1 | 38.2 | 63.5 | 532.2 |
| then to the last line, ms | 86.2 | 234.8 | 107.6 | 2.0 | 9.8 |
| then back to the first, ms | 0.1 | 0.3 | 0.4 | 0.2 | 4.9 |
| a search that finds nothing, ms | 73.2 | 985.2 | 113.7 | 1739.5 | 23.8 |
| first screen from stdin, ms | 4.0 | 5.1 | 27.5 | 63.3 | 656.4 |
| that search, from stdin, ms | 25.4 | 964.3 | 113.8 | 1723.3 | 21.6 |
| peak memory, file, MB | 4.8 | 2.4 | 346.5 | 76.0 | 99.1 |
| peak memory, stdin, MB | 73.8 | 94.2 | 358.5 | 228.3 | 174.9 |

- The search covers the whole input, which is read by then.
- vedi and moor search as each character is typed, so their times are four
  searches.
- vim runs with its plugin and no other configuration.
- neovim's plugins and its terminal color the whole input before their first
  screen, which for a million lines takes seconds, so they are left out. Their
  past runs, to the first screen:
  - baleia.nvim on neovim 0.12.5: 7.3 s and 2.2 GB (2026-10-03)
  - nvimpager 0.14.0 on neovim 0.13.0: 5.0 s and 1.7 GB (2026-12-13)
  - `nvim_open_term` on neovim 0.13.0: 70.6 s and 2.2 GB (2026-12-13)
  - `nvim_open_term` on a neovim nightly with libghostty: 1.2 s and 0.9 GB
    (2026-12-13)

| Run | |
|---|---|
| Date | 2026-12-12 |
| Machine | Apple M3 Max, macOS 26.3 |
| vedi | 2.16.1 |
| less | 710 |
| moor | 2.19.9 |
| ov | 0.55.0 |
| vim | 9.2, AnsiEsc 13i, powerman's fork of 2019-04-07 |
