# Using vedi

- [The cursor](#the-cursor)
- [Selecting and copying](#selecting-and-copying)
- [Search](#search)
- [Hints](#hints)
- [Marks](#marks)
- [Pinned lines](#pinned-lines)
- [Filter](#filter)
- [Files and titles](#files-and-titles)
- [The status line](#the-status-line)

[Keys](keys.md) lists every key, [Commands](commands.md) what `:` takes, and
[Colors](configuration.md#colors) what vedi draws in colors of its own.

## The cursor

vedi has a cursor, as an editor does. The arrows move it, and a selection starts
from it.

### Scrolling

Scrolling does not move the cursor, so the cursor can be off screen. The wheel
scrolls, as do the page and half-page keys: PgDn, PgUp, Space, `d`, `u` and
their [other keys](keys.md#moving). Scrolling down stops with the last line at
the bottom; `scroll_past_end yes` lets it go on. With `page_quits_at_end yes`,
a page or half-page down with nowhere left to scroll quits.

A scrollbar sits right of the text: click it to jump, or drag its thumb. Text
that fits shows it only while a line is marked. `scrollbar no` removes it. It
marks these rows:

| Mark | Row |
|---|---|
| • | One with a match, while a search is highlighted |
| A letter | One with that [mark](#marks); on the cursor's row it takes the cursor's color |
| ▌ | The cursor's row; in another color, each row the selection covers |
| ━ | One where a file after the first starts; ▛ when the cursor or selection is there too |

With the cursor off screen:

| To | Use |
|---|---|
| Go back to the cursor | z, which centers its row, or any key that moves it |
| Bring the cursor to the screen | T, M or B: the top, middle or bottom row |
| Select from the cursor to a place on screen | Shift+click |

### The row after the last line

When the text ends in a newline, the cursor can go one row past the last line.
That row is empty and is not counted as a line. The status line shows the cursor
there as `line 5+1/5`.

Rows below the text start with `~`. `end_markers no` leaves them blank.

### Paragraphs

Alt+Down goes to the next blank line that follows a paragraph. Alt+Up goes to
the previous blank line that comes before one.

- A paragraph is a run of lines with text.
- A line of only spaces counts as blank.
- With no blank line left, Alt+Down goes to the end of the text and Alt+Up to
  the start.

### Words

A double-click selects a word.

- Punctuation joins the words on either side of it, so a path or a link such as
  `https://example.net/a` is one word.
- Brackets and quotes do not join: `f(x)` is two words.

## Selecting and copying

Shift with a motion extends the selection, and Ctrl+c, Cmd+c or `y` copies it.

- A motion without Shift clears the selection, as does Esc. Left and Up leave
  from the selection's start, Right and Down from its end.
- With [`extend_selection yes`](configuration.md#extend_selection), a motion
  without Shift extends a selection too.
- Select all keeps the view where it is.

The mouse selects by drag, a word by double-click and a line by triple-click.
It copies when the button comes up, unless `copy_on_select no`. A word or line
the mouse selected extends from its start for a motion heading backward, such
as Up or Left, and from its end for one heading forward.

By default, copy sends plain text over OSC 52, so it works over SSH; see
[Terminals](terminals.md#clipboard). A wrapped line copies as one line.

### Blocks

A block is the same columns on each of its lines, such as one column of a
table. It copies as one line for each of its lines.

| To | Use |
|---|---|
| Start a block at the cursor, with nothing selected | `c`; motions then extend it until Esc |
| Make the selection a block, or a block a plain selection again | `c` |
| Select a block with the mouse | Alt+drag |
| Make the selection a block that ends at a click | Alt+Shift+click |

- Shift with a motion or a click extends a block as a block.
- A block keeps its columns over a shorter line, and Right widens it past the
  end of the cursor's line.
- The status line says `block` while the selection is one.
- Terminal.app and iTerm2 keep Alt with the mouse for themselves, so neither
  Alt+drag nor Alt+Shift+click reaches vedi there. Drag without Alt, then
  press `c`.

## Search

`/` searches forward and `?` backward, as the pattern is typed. A lowercase
pattern ignores case.

### Case, regex and negation

At the `/`, `?` and `&` prompts, Alt+c, Alt+r and Alt+n switch how the pattern
is read, and the search runs again:

| Key | Mode | A narrow prompt shows |
|---|---|---|
| Alt+c | Smart case: ignore case unless the pattern has a capital | |
| | Match case | `case` |
| | Ignore case | `nocase` |
| Alt+r | Plain text | |
| | [Regex](https://docs.rs/regex/latest/regex/#syntax), one line at a time | `regex` |
| Alt+n | Lines with a match | |
| | Lines without one, at their start | `not` |

On a screen at least 40 columns wide the modes are buttons at the end of the
prompt's row, and a click switches one as its key does:

    /error                3/17 ⌥C smart   ⌥R regex  ⌥N not   ✕

A mode off its default is highlighted. A narrower prompt shows the table's
words instead, and a click on one switches it too. A click on any prompt's ✕
cancels it, as Esc does.

Case and regex stay for later searches.
[`search_case`](configuration.md#settings) and
[`search_regex`](configuration.md#settings) set the one vedi starts with. A
regex that doesn't compile matches nothing, and the prompt says `bad regex`.

Negation lasts for the search it was set on, so `n` and `N` step through the
lines without a match; the status line names the pattern as `!/foo`, or
`!&foo` in the filter. Each prompt opens without it, unless `&` starts from a
negated search. A query recalled with Up comes back negated if it was.

In smart case, a regex matches case if it has a capital letter or a class of one
case, such as `\p{Lu}` or `[[:lower:]]`. An escape such as `\S` doesn't count.

At the prompt:

- Each key goes to the first match from where the prompt opened.
- The right of the prompt row shows the match landed on and how many there are.
- Esc puts the cursor back where it was.
- With `search_as_typed no`, nothing is searched until Enter.
- Enter with no pattern repeats the last search, negated only after Alt+n.

After Enter:

- `n` and `N` go to the next and previous match.
- The status line shows the pattern and the count, `/foo  3/17`, with `?` for a
  backward search.
- Esc clears the highlight and keeps the pattern: `n` and `N` bring the
  highlight back.

A slow search doesn't hold up the keys. `searching…` shows until it finishes: at
the prompt while typing, and in the status line after Enter, `n`, `N` or `+/`.
Esc stops it at the prompt, and any key stops it after. Highlights appear as the
matches are found.

Matches are highlighted over the text's own colors, and the one the cursor is in
has a color of its own.

The key bindings `h` shows are searched the same way. Esc clears the highlight
there, and a second Esc returns to the text.

A match found off the screen lands on the top row.
[`jump_row`](configuration.md#settings) gives another row, such as
`jump_row 50%` for the middle.

### From the command line

| Argument | vedi starts |
|---|---|
| `+/foo`, `--search foo` | On the first match of `foo`, as `/foo` would land on it, once that line is read. |
| `'+?foo'`, `--search-backward foo` | On the last match of `foo`, once the text is all read. `n` then goes to the match before it. |
| `'+&foo'`, `--filter foo` | At the [filter](#filter)'s prompt with `foo` typed. |

- The quotes keep the shell from reading the `?` and the `&`.
- `--search-negate` reads any of the three as the lines without a match.
- All three read the pattern as `--search-case` and `--search-regex` say.

## Hints

`s` puts a hint on each search match shown. With no search highlighted, it puts
one on each line with text.

- Hints run 1 to 9, then letters, from the top. `hint_order bottom_up` starts
  from the bottom.
- Type a hint's label to move the cursor to that match or line.
- In the filter's list, a hint goes to that place in the text, as Enter does.
- Any other key takes the hints down.

## Marks

`m` and a letter marks the cursor's place; `'` and that letter goes back to it,
with the view as it was. `''` goes back to where the cursor was before the last
jump, and `''` again returns. A jump is `g`, `G` and the other keys to the ends,
`,` and `.`, `[` and `]`, `F`, `:N`, a search, `n` and `N`, a hint, a filter's
Enter, and going to a mark.

- Each letter, `a` to `z` and `A` to `Z`, holds one mark; marking it again
  moves it.
- `:mark a` marks as `m` and `a` do.
- `m` and Enter, or `:mark` alone, marks with the first free letter, `a` to
  `z`, then `A` to `Z`; on a marked line it keeps that line's letter.
- A line holds one mark; marking it with another letter replaces the one
  there.
- `'[` and `']` go to the nearest mark above and below the cursor's line,
  wrapping past the last and first, as the `prev_mark` and `next_mark` actions
  do.
- `m` and Backspace clears the marks on the cursor's line. `:mark_clear a`
  clears mark `a`, and `:mark_clear` alone clears them all, as does the
  `mark_clear` action, which no key is bound to by default.
- A mark stays in its file across a reload.
- In the filter's list, `m` marks the pointed line's place in the text, and
  `'` goes to a mark in the text, as Enter does. The list's scrollbar shows
  each mark's letter beside its line, even when the list fits the screen.

## Pinned lines

`P` pins the cursor's line, or the selected lines, such as a table's column
names. They scroll as any line until they reach the top of the screen, then stay
there as the rest scrolls below them. Once lines are hidden under them, a rule
in the file separators' color marks where they end. `P` again unpins them.

- Scrolling back above them puts them back in place.
- The cursor moves onto them as onto any line, and they scroll sideways with the
  text.
- `z` on a pinned line scrolls back to where it sits in the text, as `:N` does.
- The text always keeps at least one row. When the pinned lines do not all
  fit, as many show as do, the cursor's line among them.
- `--pin 5-8`, `:pin 5-8` or `pin 5-8` in the config pins lines 5 to 8, and
  `--pin 5` line 5 alone. `:pin 0` unpins.
- `--header N` pins the first N lines.
- After `O`, the lines stay pinned only if their text is unchanged.

### Pinned columns

Pinned columns hold in place at the left while unwrapped text scrolls sideways,
such as a table's first column. The rest scrolls right of them and of a rule in
the file separators' color, which takes a column.

- `P` with part of one line selected, or a [block](#blocks), pins those
  columns. A whole line selected, or a selection over several lines, pins the
  lines instead.
- `P` again, with nothing selected, unpins the columns and any pinned lines.
- `pin_columns 4` pins each row's first 4 columns, and `pin_columns 5-10`
  columns 5 to 10.
- Columns 5 to 10 always show: they wait at the right edge while column 10 is
  off it, and hold at the left once the text scrolls past column 5.
- Where the pinned columns leave the text under three columns, its edge
  markers are not drawn.
- After `O`, the columns stay pinned only if their text is unchanged.

## Filter

`&` lists only the lines that match the query as it is typed, colors kept. It
has two stages: the prompt, then the list.

### At the prompt

| Key | Does |
|---|---|
| Ctrl+n, Ctrl+p | Move the pointer a line |
| PgDn, PgUp, Ctrl+f, Ctrl+b, Ctrl+v | Move the pointer a page |
| Up, Down | Recall earlier queries |
| Wheel | Scroll |
| Ctrl+u | Clear the query |
| Enter | Keep the list |
| Esc | Cancel |

- The right of the prompt row counts the matching lines against the text's
  lines.
- The query is read as a search pattern is, in its
  [modes](#case-regex-and-negation).
- Once there is a query or the pointer moves, the pointed line is highlighted.
- While a search is highlighted, its pattern starts the query, and its matches
  are listed at once.
- After Esc, the text stays scrolled to where the list was.

### In the list

After Enter the list takes the keys as the text does: it scrolls, searches,
selects and copies. So `y` copies the matching lines, and `:write` saves them.

| Key | Does |
|---|---|
| Enter | Go to the pointed line in the text |
| Esc | Clear a selection, then leave the list |

`map --filter` rebinds them, as `filter_jump` and `filter_close`; see
[Where a key works](configuration.md#where-a-key-works).

Once Enter has gone to a line, the query is the search pattern for `n` and `N`,
and `&` brings the list back as it was. Esc forgets the query.

Lines still being read join the list as they come, and a reload rebuilds it.

While a slow list is being made, the status line says `searching…`. Keys and `:`
commands typed meanwhile run once the list is complete, so they act on every
matching line. Esc, Ctrl+g or Ctrl+c close the list without waiting.

## History

Up at a prompt recalls the lines entered there, newest first: `/` and `?` share
one history, `&` and `:` each have their own. vedi saves them to
`~/.local/state/vedi/history`, or `$XDG_STATE_HOME/vedi/history`, when it quits,
so the next run recalls them too. Two vedis open at once both keep their lines.

[`history_size`](configuration.md#settings) sets how many lines each prompt
keeps, 100 by default; `0` saves none and recalls none.

## Files and titles

The status line starts with the input's name: the file, or `<stdin>`.

`v` edits the cursor's file at the cursor's line, in `$VISUAL` or `$EDITOR`;
[`edit_cmd`](configuration.md#edit_cmd) sets another command. Once the editor
quits, a changed file is read again.

### Several files

- The name is the file the cursor is in and its number among them, `b.txt 2/3`.
- Lines are numbered within each file, and `:N` goes to line N of the cursor's
  file.
- A row above each file names it. `file_separators no`, or
  `--no-file-separators`, leaves those rows out.
- `,` and `.` go to the previous and next file, and `i`
  [lists them](#the-index).
- The scrollbar marks where each file begins.
- A directory among the files is skipped; the status line says so.

### Titles

A program can set the terminal's window title as it writes, with the escape
sequence OSC 0 or 2: `ESC ] 2 ; title BEL`. vedi neither passes it to the
terminal nor prints it under `-F`. Instead:

- For text read from stdin, the status line shows the title in effect at the
  cursor's line instead of `<stdin>`. A file keeps its name.
- `[` and `]` stop at each line that sets a title and at each file's first
  line, and `i` lists the titles. `,` and `.` pass the titles.

### The index

`i`, or `:index`, lists the files, each file's [titles](#titles) indented under
its name, with the pointer on the one the cursor is in:

    a.txt
    b.txt
      first title
      second title
    c.txt
    index  line 2/5  wrap          Enter goes there, Esc back, q closes

- Enter or a double-click goes to the file or title, as `[` and `]` do. `''`
  comes back.
- Keys move there as in the text, and `/` searches the names.
- `,` and `.` move the pointer to the previous and next file, `[` and `]` to
  the previous and next row.
- `Esc` or `q` leaves the text where it was.
- A file with no lines is not listed, and one still to be read is added once its
  first lines are in. A title read while the index is open is added with the
  next file, or once all is read.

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
and `plain` or `raw` under those view styles.

`status_line no` gives the text the bottom row; see
[Configuration](configuration.md#status_line).

### status_format

`status_format` lays the summary out, in `vedi.conf` or at the `:` prompt:

    status_format {name}  {percent}%  {search}  {reading}

| Field | Shows |
|---|---|
| `{name}` | The input's name. |
| `{input}` | Which input of how many, as `2/3`; nothing with one. |
| `{line}`, `{lines}` | The cursor's line, and how many lines its input has. |
| `{percent}` | How far through its input the cursor's line is. |
| `{search}` | The search pattern and which match, while a search is highlighted. |
| `{wrap}` | The wrap mode. |
| `{mode}` | `block`, while the selection is a [block](#blocks); `select`, while motions without Shift extend the selection. |
| `{view}` | `plain` or `raw` under those view styles. |
| `{reading}` | `reading…`, `following…` or `reloading…`, while vedi is. |

Two or more spaces set the parts apart. A part whose fields all show nothing
is left out, text and all. The message and the key hint keep their places, and
a filter's list keeps its own summary.

`{?condition text|else}` shows `text` while the condition holds and `else`
while it does not; the `|else` may be left out:

    status_format {name}  {?end (END)|line {line}}

| Condition | Holds |
|---|---|
| `end` | With the cursor on its input's last line. |
| `files` | With several inputs. |
| `next` | With an input after the cursor's. |
| A field's name, such as `search` | While the field shows something. |

`{{` and `}}` are the braces themselves, and `||` inside a condition is a `|`.

`status_format default` brings back vedi's own summary, which is:

    {name} {input}  line {line}/{lines}  {search}  {wrap}  {mode}  {view}  {reading}

## The menu

The menu puts vedi's actions on screen, for a terminal with no keys at hand. A
right-click anywhere, a press held still on the text for half a second, or a
click on the status line opens it, as do Alt+m, Tab and `:menu`:

    ━━ menu ━━━━━━━━━━━━━━━━━━━━━━━━━━ ✕ ━━━

           Search              Filter

           Extend               Copy

           Start                End

           Wrap ✓             Command…

            Exit               More…

    ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

- A click on a button runs its action, or steps its setting, and the menu
  closes. A setting that is on has a ✓.
- More… lists every action and setting, each with its key. A setting stepped
  there leaves the menu open.
- Typing filters the list: by label, by the name of an action or setting, or
  by a setting's value. With nothing typed, the key bound to the : prompt opens it; a letter or
  digit types.
- The arrows, Ctrl+n, Ctrl+p and Tab move a pointer, wrapping at the ends.
  Enter picks it,
  or with none pointed opens the list. Space picks a home button, and in the
  list types.
- The wheel scrolls the list, or the text behind the menu.
- A long press leaves the cursor and the selection where they were.
- The ✕, a click off the menu, a right-click or Esc closes it.
- [`menu_buttons`](configuration.md#settings) names the buttons:
  `menu_buttons search copy page_down wrap`. With none, the menu opens on its
  list.

A prompt opened from the menu has, over an empty line, the lines last entered
there, to click:

    ━━ recent ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
     /error
     /TODO
    /                smart   regex  not   ✕
