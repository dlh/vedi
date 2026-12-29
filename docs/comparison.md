# vedi and other tools

- [Benchmarks](#benchmarks)
- [less](#less)
- [moor](#moor)
- [ov](#ov)
- [minus](#minus)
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
| vedi | 3.0 | 17.7 | 17.7 | 0.9 | 20.7 |
| less | 1.7 | 0.3<sup>[†](#resets-colors)</sup> | 277.5 | 0.7 | 2.1 |
| moor | 43.5 | 250.5 | 250.6 | 1.7 | 294.0 |
| ov | 64.9 | 5.8<sup>[†](#resets-colors)</sup> | 5.9 | 1.0 | 71.3 |
| streampager | 55.6 | 0.3<sup>[†](#resets-colors)</sup> | 0.3 | 0.7 | 55.8 |
| minus | 3.0 | 48.5<sup>[†](#resets-colors)</sup> | 48.5 | 1.3 | 51.4 |
| vim | 655.1 | 14.8<sup>[†](#resets-colors)</sup> | 14.8 | 6.2 | 670.5 |

| Stdin, ms | first screen | then to the last line | launch to last line |
|---|---:|---:|---:|
| vedi | 2.8 | 62.0 | 64.7 |
| less | 2.2 | 554.4<sup>[†](#resets-colors)</sup> | 555.5 |
| moor | 26.9 | 267.2 | 293.7 |
| ov | 67.4 | 157.0<sup>[†](#resets-colors)</sup> | 224.4 |
| streampager | fails | 395.3<sup>[†](#resets-colors)</sup> | 499.3 |
| minus | 102.5 | 0.3<sup>[†](#resets-colors)</sup> | 102.7 |
| vim | 860.9 | 14.8<sup>[†](#resets-colors)</sup> | 875.2 |

| Search, ms | file, no match | file, a line nine tenths down | stdin, no match |
|---|---:|---:|---:|
| vedi | 24.8 | 53.7 | 18.0 |
| less | 1017.7 | 949.7 | 1045.9 |
| moor | 163.3 | 15.2 | 156.5 |
| ov | 2826.1 | 2552.0 | 2716.5 |
| streampager | 555.5 | 502.3 | 411.3 |
| minus | 152.0 | 171.9 | – |
| vim | 50.7 | 67.3 | 46.0 |

| Filter, ms | first screen | then its last line | one line matches |
|---|---:|---:|---:|
| vedi | 1.8 | 71.5 | 60.2 |
| less | 1.1 | 50.2 | 6324.1 |
| moor | 155.5 | 1.7 | 144.0 |
| ov | 44.3 | 3080.6 | 2593.7 |

| Peak memory, MB | file | filter | stdin |
|---|---:|---:|---:|
| vedi | 8.6 | 9.5 | 39.5 |
| less | 5.1 | 5.1 | 74.1 |
| moor | 361.6 | 353.5 | 367.8 |
| ov | 59.7 | 262.0 | 244.1 |
| streampager | 31.1 | – | 86.2 |
| minus | 4.2 | – | 80.9 |
| vim | 93.0 | – | 161.4 |

### Legend

<details>
<summary>What †, <code>–</code> and <code>fails</code> mean.</summary>

- <span id="resets-colors">†</span> means the pager drops a color an earlier
  line left on, so it can show the last line without reading the lines before
  it. vedi and moor keep the color, as a terminal does.
- `–` means the pager lacks the feature.
- `fails` means streampager drew nothing from the pipe in a run: now and then it
  stays at `loading paused`. Its other stdin results are from the runs that
  drew.

</details>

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

[minus](#minus) is a library, so it runs as a program of its own,
`bench-pagers/minus-pager`, which hands minus the file, or appends stdin to its
text as it arrives. minus has no filter.

- minus looks at its text again every 100 ms. When its first look at a pipe
  finds nothing, the first screen takes that long, and the pipe is read by then.
  When it finds text, the first screen takes about 3 ms.
- minus reads its search prompt from stdin, so it cannot search a pipe.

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
<summary>The benchmark tables come from a run on 2026-12-29.</summary>

| Run | |
|---|---|
| Machine | AMD Ryzen 9 3950X, Arch Linux |
| vedi | 2.20.2 |
| less | 710 |
| moor | 2.20.0 |
| ov | 0.55.0 |
| streampager | 0.10.3 |
| minus | 6.0.0 |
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

## minus

<details>
<summary>minus is a pager that programs build in, bat among them, and selects
with the mouse.</summary>

[minus](https://github.com/AMythicDev/minus) is a library: a program pages its
own output with it. [bat](https://github.com/sharkdp/bat) does with
`--pager=builtin`. minus has no cursor. It takes the mouse, and a drag selects
text, but bat builds minus without its clipboard, so nothing copies the
selection.

In bat 0.27.0, which has minus 5.7.2:

- Text piped to bat is not shown. bat exits at once, with status 0.
- A search that finds nothing crashes minus. bat exits with status 0 and leaves
  the panic's message on the screen. minus 5.9.0 fixes the crash.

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
