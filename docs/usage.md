# Using vedi

- [The cursor](#the-cursor)
- [Selecting and copying](#selecting-and-copying)
- [Marks](#marks)
- [Pinned lines](#pinned-lines)
- [Files and titles](#files-and-titles)
- [The status line](#the-status-line)
- [The menu](#the-menu)

[Search and filter](search.md) covers search, the filter, the prompts'
history and hints. [Keys](keys.md) lists every key, [Commands](commands.md) what
`:` takes, and [Colors](configuration.md#colors) what vedi draws in colors of
its own.

To practice on sample text, run `vedi --tutorial` or use `:tutorial` in vedi.
Each lesson starts with the default keys and resets view settings except
colors and character encoding. Copies go to your usual clipboard.

## The cursor

vedi has a cursor, as an editor does. The arrows move it, and a selection starts
from it.

### Scrolling

Scrolling does not move the cursor, so the cursor can be off screen. The wheel
scrolls, as do the page and half-page keys: `PgDn`, `PgUp`, `Space`, `d`, `u`
and their [other keys](keys.md#moving).

With the cursor off screen:

| To | Use |
|---|---|
| Go back to the cursor | `z`, which centers its row, or any key that moves it |
| Bring the cursor to the screen | `T`, `M` or `B`: the top, middle or bottom row |
| Select from the cursor to a place on screen | `Shift+click` |

At the end of the text:

- Scrolling down stops with the last line at the bottom; `scroll_past_end yes`
  lets it go on.
- With `page_quits_at_end yes`, a page or half-page down with nowhere left to
  scroll quits.
- Rows below the text start with `~`. `end_markers no` leaves them blank.

### The scrollbar

A scrollbar sits right of the text: click it to jump, or drag its thumb. It
marks these rows:

| Mark | Row |
|---|---|
| • | One with a match, while a search is highlighted |
| A letter | One with that [mark](#marks); on the cursor's row it takes the cursor's color |
| ▌ | The cursor's row; in another color, each row the selection covers |
| ━ | With [`join_files yes`](#several-files), one where a file after the first starts; ▛ when the cursor or selection is there too; • when a match is |

When the ━ marks would take more than a third of the rows, only the cursor's
file is marked: where it starts and where the next file does. A file within one
row has no mark.

Text that fits the screen shows the scrollbar only while a line is marked.
`scrollbar no` removes it.

### Paragraphs

`Alt+Down` goes to the next blank line that follows a paragraph. `Alt+Up` goes
to the previous blank line that comes before one.

- A paragraph is a run of lines with text.
- A line of only spaces counts as blank.
- With no blank line left, `Alt+Down` goes to the end of the text and `Alt+Up`
  to the start.

### The row after the last line

When the text ends in a newline, the cursor can go one row past the last line.
That row is empty and is not counted as a line. The status line shows the cursor
there as `line 5+1/5`.

## Selecting and copying

Shift with a motion extends the selection, and `Ctrl+c`, `Cmd+c` or `y` copies
it.

| To | Use |
|---|---|
| Extend the selection | Shift with a motion |
| Select with the mouse | Drag; double-click for a [word](#words), triple-click for a line |
| Select from the cursor to a click | `Shift+click` |
| Select all | `Ctrl+a` or `Cmd+a`; the view stays where it is |
| Select a [block](#blocks) of columns | `c`, or `Alt+drag` |
| Copy | `Ctrl+c`, `Cmd+c` or `y` |
| Clear the selection | `Esc`, or a motion without Shift |

Motions:

- A motion without Shift that clears the selection leaves from one of its ends:
  `Left` and `Up` from its start, `Right` and `Down` from its end.
- With [`extend_selection yes`](configuration.md#extend_selection), a motion
  without Shift extends a selection too.
- A word or line the mouse selected extends from its start for a motion heading
  backward, such as `Up` or `Left`, and from its end for one heading forward.

Copying:

- The mouse copies when the button comes up, unless `copy_on_select no`.
- By default, copy sends plain text over OSC 52, so it works over SSH; see
  [Terminals](terminals.md#clipboard).
- A wrapped line copies as one line.

### Words

A double-click selects a word.

- Punctuation joins the words on either side of it, so a path or a link such as
  `https://example.net/a` is one word.
- Brackets and quotes do not join: `f(x)` is two words.

### Blocks

A block is the same columns on each of its lines, such as one column of a
table. It copies as one line for each of its lines.

| To | Use |
|---|---|
| Start a block at the cursor, with nothing selected | `c`; motions then extend it until `Esc` |
| Make the selection a block, or a block a plain selection again | `c` |
| Select a block with the mouse | `Alt+drag` |
| Make the selection a block that ends at a click | `Alt+Shift+click` |

- Shift with a motion or a click extends a block as a block.
- Moving up or down keeps a block's columns, even over shorter lines.
- Moving left or right changes a block's width. `Right` can move past the end
  of the cursor's line.
- A word motion stays on a block's lines. It uses the nearest line with text in
  that direction. Past every line, word-left uses the widest.
- `End` moves a block's edge to the end of its widest line.
- The status line says `block` while the selection is one.
- Terminal.app and iTerm2 keep Alt with the mouse for themselves, so neither
  `Alt+drag` nor `Alt+Shift+click` reaches vedi there. Drag without Alt, then
  press `c`.

## Marks

`m` and a letter marks the cursor's place; `'` and that letter goes back to it,
with the view as it was.

| To | Use |
|---|---|
| Mark the cursor's place as `a` | `ma`, or `:mark a` |
| Mark it with the first free letter | `m` and `Enter`, or `:mark` |
| Go to mark `a` | `'a`, or `:goto a` |
| Go to the nearest mark above, below the cursor's line | `'[`, `']` |
| Go back to where the cursor was before the last jump | `''`; `''` again returns |
| Clear the marks on the cursor's line | `m` and `Backspace` |
| Clear mark `a` | `:mark_clear a` |
| Clear every mark | `:mark_clear` |

Letters:

- Each letter, `a` to `z` and `A` to `Z`, holds one mark; marking it again
  moves it.
- A line holds one mark; marking it with another letter replaces the one
  there.
- The first free letter is the first of `a` to `z`, then `A` to `Z`, with no
  mark. On a marked line, `m` and `Enter` keeps that line's letter.
- A mark stays in its file across a reload.

Jumps:

- A jump is `g`, `G` and the other keys to the ends, `,` and `.`, `[` and `]`,
  `F`, `:N`, a search, `n` and `N`, a hint, a filter's `Enter`, and going to a
  mark.
- `'[` and `']` wrap past the first and last mark.

The `prev_mark`, `next_mark` and `mark_clear` actions do as `'[`, `']` and
`:mark_clear` do; no key is bound to them by default.

In the [filter](search.md#in-the-list)'s list, `m` marks the pointed line's
place in the text, and `'` goes to a mark in the text, as `Enter` does. The
list's scrollbar shows each mark's letter beside its line, even when the list
fits the screen.

## Pinned lines

`P` pins the cursor's line, or the selected lines, such as a table's column
names. They scroll as any line until they reach the top of the screen, then stay
there as the rest scrolls below them.

| To | Use |
|---|---|
| Pin the cursor's line, or the selected lines | `P` |
| Pin lines 5 to 8 | `--pin 5-8`, `:pin 5-8`, or `pin 5-8` in the config |
| Pin line 5 alone | `--pin 5` |
| Pin the first N lines | `--header N` |
| Unpin | `P` again, or `:pin 0` |

- Once lines are hidden under the pinned lines, a rule in the file separators'
  color marks where they end.
- Scrolling back above the pinned lines puts them back in place.
- The cursor moves onto pinned lines as onto any line, and they scroll sideways
  with the text.
- `z` on a pinned line scrolls back to where it sits in the text, as `:N` does.
- The text always keeps at least one row. When the pinned lines do not all
  fit, as many show as do, the cursor's line among them.
- After `O`, pinned lines and columns stay pinned only if their text is
  unchanged.

### Pinned columns

Pinned columns hold in place at the left while unwrapped text scrolls sideways,
such as a table's first column. The rest scrolls right of them and of a rule in
the file separators' color, which takes a column.

| To | Use |
|---|---|
| Pin the selected columns | `P` with part of one line selected, or a [block](#blocks) |
| Pin each row's first 4 columns | `pin_columns 4` |
| Pin columns 5 to 10 | `pin_columns 5-10` |
| Unpin the columns and any pinned lines | `P` with nothing selected |

- `P` with a whole line selected, or a selection over several lines, pins the
  lines instead.
- Columns 5 to 10 always show: they wait at the right edge while column 10 is
  off it, and hold at the left once the text scrolls past column 5.
- Where the pinned columns leave the text under three columns, its edge
  markers are not drawn.

## Files and titles

The status line starts with the input's name: the file, or `<stdin>`.

| To | Use |
|---|---|
| Go to the previous, next file | `,`, `.` |
| Go to the previous, next file or [title](#titles) | `[`, `]` |
| List the files and titles | `i`; see [The index](#the-index) |
| Go to line N of the cursor's file | `:N` |
| Edit the cursor's file at the cursor's line | `v` |

`v` runs `$VISUAL` or `$EDITOR`; [`edit_cmd`](configuration.md#edit_cmd) sets
another command. Once the editor quits, a changed file is read again.

### Several files

Each file has the screen to itself. `,` and `.` go to the file before and
after, and [the index](#the-index) to any.

- The status line names the file and its number among them: `b.txt 2/3`.
- Lines are numbered within each file.
- `g`, `G` and the scrollbar keep to the file shown.
- A search covers every file: `n` past a file's last match goes to the next
  file's first.
- A directory among the files is skipped; the status line says so.

`join_files yes`, or `--join-files`, shows the files one after
another on one screen:

- A row above each file names it. `file_separators no`, or
  `--no-file-separators`, leaves those rows out.
- The scrollbar marks where each file begins.

### Titles

A program can set the terminal's window title as it writes, with the escape
sequence OSC 0 or 2: `ESC ] 2 ; title BEL`. vedi neither passes it to the
terminal nor prints it under `-F`. Instead:

- For text read from stdin, the status line shows the title in effect at the
  cursor's line instead of `<stdin>`. A file keeps its name.
- `[` and `]` stop at each line that sets a title and at each file's first
  line, and `i` lists the titles. `,` and `.` pass the titles.

### The index

`i`, or `:index`, lists the files. The pointer starts on the cursor's file or
title, or on the first file listed if [`r`](#search-matches) leaves that one
out. `vedi --index` starts there, once two files or titles are read, unless `+&` opens the filter.

    ▼ src/
      ▼ app/
        draw.rs
        index.rs
          # first title
          # second title
      lib.rs
    README.md
    index  line 4/8  wrap                   & filters  t tree  a titles

| To | Use |
|---|---|
| Go to the pointed file or title | `Enter` or a double-click |
| Fold or unfold a directory | `e`, or a click on its `▼` or `▶` |
| Show whole paths instead of the tree | `t` |
| Hide or show the titles | `a` |
| List only the files a search matches | `r` |
| Move to the previous, next file | `,`, `.` |
| Move to the previous, next row | `[`, `]` |
| Move to the previous, next directory | `Alt+Up`, `Alt+Down` |
| Search the rows | `/` |
| List only the rows that match | `&` |
| Close the index | `Esc` or `q` |

The keys that move, select and copy in the text work here too. After `Enter`,
`''` goes back to where the cursor was. `t`, `a` and `r` are also buttons on
the status line.

#### Directories

Files are listed in the order they were given to vedi. Files next to each other
in the same directory go under one row for it. `e` folds the directory the
pointer is on, or the one over the pointed file.

- A file alone in its directory keeps its whole path.
- A directory whose files are not next to each other has a row for each group.
- `t` switches to whole paths and back. `index_tree no` starts with whole
  paths.

#### Titles

A file's [titles](#titles) are under its name, each after a `#`. `a` hides or
shows them, and `index_titles no` starts without them.

#### Searching and filtering

- `/` searches the rows as shown. It does not find a path split between a
  directory's row and a file's: `t` shows whole paths.
- `&` lists only the files and titles that match, a file by its whole path.
  `Enter` keeps the filter; `Esc` clears it, and leaves `r` as it was.

#### Search matches

While a [search](search.md) is highlighted in the text, each file's row shows
how many of its lines match, each directory's how many under it, and each
title's how many in its section:

    ▼ src/           5
      ▼ app/         4
        draw.rs      4
          # setup    1
          # render   2
        index.rs
      lib.rs         1

`r` lists only the files with a match and their titles with one, then only the
files with no match anywhere, with all their titles, then every file again. [`index_results`](configuration.md#settings) sets which to
start with.

- The numbers count lines, not matches, and are not copied with the rows.
- A file's number may be more than its titles' together: lines before its
  first title count for the file alone.
- `r` and `&` work together: each narrows what the other leaves.

## The status line

    f.txt  line 12/340  /foo  3/17  wrap  [copied 6 chars]            h help

| Part | Shows |
|---|---|
| `f.txt` | The input's name. |
| `line 12/340` | The cursor's line, and how many lines there are. |
| `/foo  3/17` | The search pattern and which match the cursor is in, while a search is highlighted. |
| `wrap` | The wrap mode: `wrap`, `word wrap` or `nowrap`. |
| `[copied 6 chars]` | A message, until the next key: what was done, or what could not be done. |
| `h help` | The key that shows the key bindings. |

After the wrap mode, the summary says `block` while the selection is a
[block](#blocks), `select` while motions without Shift extend the selection,
and `plain` or `raw` under those view styles. On a link it says where the
link leads, and names the keys that open and copy it.

- [`status_format`](configuration.md#status_format) lays the summary out.
- [`status_line no`](configuration.md#status_line) gives the text the bottom
  row.

## The menu

The menu puts vedi's actions on screen, for a terminal with no keys at hand:

    ━━ menu ━━━━━━━━━━━━━━━━━━━━━━━━━━ ✕ ━━━

           Search              Filter

           Extend               Copy

           Start                End

           Wrap ✓              Index

            Exit               More…

    ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

| To | Use |
|---|---|
| Open the menu | A right-click anywhere, a press held still on the text for half a second, a click on the status line, `Alt+m`, `Tab` or `:menu` |
| Run a button's action, or step its setting | A click on it; the menu closes |
| Move a pointer over the buttons | The arrows, `Ctrl+n`, `Ctrl+p` or `Tab`, wrapping at the ends |
| Pick the pointed button | `Enter` or `Space` |
| List every action and setting, each with its key | More…, or `Enter` with no button pointed |
| Close the menu | The ✕, a click off the menu, a right-click or `Esc` |

- A setting that is on has a ✓.
- A long press leaves the cursor and the selection where they were.
- The wheel scrolls the list, or the text behind the menu.
- [`menu_buttons`](configuration.md#settings) names the buttons:
  `menu_buttons search copy page_down wrap`. With none, the menu opens on its
  list.

In the list:

- Typing filters the list: by label, by the name of an action or setting, or
  by a setting's value. A letter, a digit or `Space` types.
- With nothing typed, the key bound to the `:` prompt opens that prompt.
- The arrows, `Ctrl+n`, `Ctrl+p` and `Tab` move the pointer, and `Enter` picks
  the pointed row.
- A setting stepped in the list leaves the menu open.

A prompt opened from the menu has, over an empty line, the lines last entered
there, to click:

    ━━ recent ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
     /error
     /TODO
    /                smart   regex  not   ✕
