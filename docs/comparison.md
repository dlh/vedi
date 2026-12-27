# vedi and other tools

- [Benchmarks](#benchmarks)
- [less](#less)
- [moor](#moor)
- [ov](#ov)
- [bat](#bat)
- [lnav](#lnav)
- [tmux copy mode](#tmux-copy-mode)
- [vim and other editors](#vim-and-other-editors)

vedi exists to page, select and search colored text. It has a cursor:

- The arrows move it through the text.
- Shift extends a selection from it, which can run past the screen.
- Copy sends the selected text, plain, to the clipboard. A wrapped line copies
  as one line.

Each tool below does part of that in its own way, and has strengths of its own.

vedi also stops there. It draws the colors it is given and adds none. Syntax
highlighting, diff formatting, column layout and the like are not its job. Tools
such as bat, delta and column do them and pipe the result through vedi.

## Benchmarks

`make bench-pagers` runs each pager on a pty over a million generated lines, 54
columns of colored text each, and reports the median of five runs.

| File, ms | first screen | last line shows | ready at the last line | back to the first | launch to last line |
|---|---:|---:|---:|---:|---:|
| vedi | 4.8 | 55.7 | 55.7 | 1.1 | 60.6 |
| less | 5.4 | 0.3 | 235.6 | 1.5 | 5.6 |
| moor | 32.5 | 111.2 | 111.2 | 2.4 | 143.7 |
| ov | 64.2 | 2.0 | 2.0 | 1.5 | 66.2 |
| streampager | 40.6 | 0.2 | 0.2 | 1.0 | 40.7 |
| bat | 12.1 | 9268.5 | 9268.5 | 0.5 | 9280.5 |
| vim | 553.1 | 4.6 | 4.6 | 19.6 | 557.7 |

| Stdin, ms | first screen | then to the last line | launch to last line |
|---|---:|---:|---:|
| vedi | 4.0 | 61.5 | 65.4 |
| less | 6.4 | 466.1 | 472.3 |
| moor | 24.2 | 121.4 | 145.6 |
| ov | 63.7 | 5.9 | 69.5 |
| streampager | 8.2 | 2237.1 | 2244.6 |
| bat | fails | fails | fails |
| vim | 670.4 | 9.9 | 680.3 |

| Search, ms | file, no match | file, a line nine tenths down | stdin, no match |
|---|---:|---:|---:|
| vedi | 15.4 | 29.3 | 11.3 |
| less | 1003.2 | 911.9 | 986.7 |
| moor | 118.7 | 6.1 | 118.1 |
| ov | 1740.9 | 1565.0 | 1726.6 |
| streampager | 297.0 | 294.2 | 276.8 |
| bat | fails | 767.9 | fails |
| vim | 24.3 | 40.6 | 22.0 |

| Filter, ms | first screen | then its last line | one line matches |
|---|---:|---:|---:|
| vedi | 1.2 | 42.8 | 32.3 |
| less | 0.9 | 41.9 | 5085.4 |
| moor | 116.0 | 0.9 | 105.7 |
| ov | 46.2 | 1884.8 | 1647.9 |

| Peak memory, MB | file | filter | stdin |
|---|---:|---:|---:|
| vedi | 5.4 | 6.8 | 37.6 |
| less | 2.5 | 2.5 | 94.4 |
| moor | 348.6 | 355.1 | 348.8 |
| ov | 76.4 | 235.6 | 227.9 |
| streampager | 38.0 | – | 90.9 |
| bat | 1466.8 | – | fails |
| vim | 99.5 | – | 175.0 |

- `–` stands where a pager lacks the feature.
- `fails` stands where bat's pager gave no result. It exits at once when its
  input is a pipe, and crashes on a search that finds nothing: see [bat](#bat).

### Method

<details>
<summary>What each result counts, and how each pager ran.</summary>

- The two times to a file's last line count from the key press. Launch to last
  line counts from launch until the line shows.
- The key back to the first line is pressed after a second's rest at the last.
- Searches run once the whole input is read.
- A filter's first two times are for one that keeps one line in a hundred, and
  so is its peak memory.
- Typing is sent as a paste to vedi and vim, which ask for bracketed paste, and
  as keys to the rest.

moor searches and filters again at each character typed, so its times cover
four to six of them. The search that finds nothing runs first, and moor's first
search is slower than its later ones.

less filters only the lines it draws. Its first two filter times stay the
same however long the input is, but when few lines match, it reads on until the
screen is full.

[streampager](https://github.com/markbt/streampager) runs as `sp`, last released
in 2022. jj and cargo-nextest page with a later fork of it. It has no filter.

bat pages with its built-in pager, [minus](https://github.com/AMythicDev/minus),
by `--pager=builtin`, and with `--style=plain`. That pager has no filter.

- Its end key goes to the end of what it has read so far, so its time to the
  last line is the time it takes to read the file.
- It takes the keys of the 100 ms after `/` as commands, so its search is typed
  after them and timed from its first key.

vim has no filter. It runs with its plugin and no other configuration.

neovim is left out, since its plugins and its terminal color the whole input
before the first screen. Past runs, to the first screen:

| | time | peak memory | date |
|---|---:|---:|---:|
| baleia.nvim, neovim 0.12.5 | 7.3 s | 2.2 GB | 2026-10-03 |
| nvimpager 0.14.0, neovim 0.13.0 | 5.0 s | 1.7 GB | 2026-12-13 |
| `nvim_open_term`, neovim 0.13.0 | 70.6 s | 2.2 GB | 2026-12-13 |
| `nvim_open_term`, a neovim nightly with libghostty | 1.2 s | 0.9 GB | 2026-12-13 |

</details>

### Date and versions

<details>
<summary>The benchmark tables come from a run on 2026-12-27.</summary>

| Run | |
|---|---|
| Machine | Apple M3 Max, macOS |
| vedi | 2.20.0 |
| less | 710 |
| moor | 2.20.0 |
| ov | 0.55.0 |
| streampager | 0.10.3 |
| bat | 0.27.0, with minus 5.7.2 |
| vim | 9.2, AnsiEsc 13i, powerman's fork of 2019-04-07 |

</details>

## less

<details>
<summary>less leaves selection to the terminal, which takes the characters on
screen.</summary>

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

</details>

## moor

<details>
<summary>moor highlights source code itself, and leaves selection to the
terminal.</summary>

[moor](https://github.com/walles/moor) lets you choose whether the mouse scrolls
or selects, since a terminal sends the wheel and the drag together.

</details>

## ov

<details>
<summary>ov is built for tabular text, and selects with the mouse.</summary>

In [ov](https://github.com/noborus/ov), a column mode colors the columns, and
header lines and columns stay fixed while the rest scrolls. The mouse selects by
click, drag, double- and triple-click, and ov copies over OSC 52 or to a
command, as vedi does.

</details>

## bat

<details>
<summary>bat highlights source code and pages it through less or its built-in
pager, minus.</summary>

With `--pager=builtin`, [bat](https://github.com/sharkdp/bat) pages with
[minus](https://github.com/AMythicDev/minus). minus has no cursor. It takes the
mouse, and a drag selects text, but bat builds minus without its clipboard, so
nothing copies the selection.

In bat 0.27.0, which has minus 5.7.2:

- Text piped to bat is not shown. bat exits at once, with status 0.
- A search that finds nothing crashes minus. bat exits with status 0 and leaves
  the panic's message on the screen.

[Pager](pager.md#bat) has how to page what bat prints with vedi, and how to have
vedi run bat.

</details>

## lnav

<details>
<summary>lnav is a log viewer whose cursor moves by line, and whose marks copy
whole lines.</summary>

[lnav](https://lnav.org) merges log files by time, and filters and queries them
with SQL. Text that is no log, a pipe's included, shows in its text view, in the
colors it came with.

- `m` marks the line at the cursor, and `M` the lines from the last mark to it.
- `c` copies the marked lines, plain, to the clipboard or over OSC 52.
- A mark is a line, so a copy of several lines cannot start or end partway
  through one.
- `F2` turns the mouse on. A drag then selects text within one line, and a menu
  offers to copy it.

</details>

## tmux copy mode

<details>
<summary>tmux's copy mode has a cursor and keyboard selection, with vi or emacs
keys, over everything that has scrolled by in the pane.</summary>

It needs tmux, and it selects screen rows. A line the terminal wrapped copies
whole, but a line that a full-screen program drew across rows, as most pagers
do, copies with a newline at each row. vedi selects the text's own lines, in any
terminal.

</details>

## vim and other editors

<details>
<summary><code>vim -R</code>, or <code>view</code>, has a cursor, a selection
and a copy to the clipboard, but not colors or a pipe shown as it
arrives.</summary>

`v` starts the selection and every motion extends it, and `"+y` copies it to the
clipboard, wrapped lines whole. Three things are missing.

**Colors.** vim shows escape sequences as text, so `git log --color | vim -`
reads `^[[33m` where a pager shows yellow. A plugin can color them:

- In vim, AnsiEsc conceals them with syntax rules, which vim applies only to the
  lines it draws, after one pass over the file.
- neovim no longer runs AnsiEsc. Its own plugins, baleia.nvim among them, mark
  up the whole buffer before the first screen. A [past run](#method) has the
  time and memory for that.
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

</details>
