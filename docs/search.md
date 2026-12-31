# Search and filter

- [Search](#search)
- [Filter](#filter)
- [History](#history)
- [Hints](#hints)

## Search

`/` searches forward and `?` backward, as the pattern is typed. A lowercase
pattern ignores case.

| To | Use |
|---|---|
| Search forward, backward | `/`, `?` |
| Go to the next, previous match | `n`, `N` |
| Repeat the last search | `/` or `?`, then `Enter` with no pattern |
| Recall an earlier pattern | `Up` at the prompt; see [History](#history) |
| Clear the highlight | `Esc`; `n` and `N` bring it back |
| Jump to a match on screen | `s`; see [Hints](#hints) |
| List only the lines that match | `&`; see [Filter](#filter) |

Matches are highlighted over the text's own colors, and the one the cursor is in
has a color of its own.

### At the prompt

- Each key goes to the first match from where the prompt opened.
- The right of the prompt row shows the match landed on and how many there are.
- `Esc` puts the cursor back where it was. A click on any prompt's ✕ cancels it,
  as `Esc` does.
- `Enter` with no pattern repeats the last search, negated only after `Alt+n`.
- With `search_as_typed no`, nothing is searched until `Enter`.

### After Enter

- `n` and `N` go to the next and previous match.
- The status line shows the pattern and the count, `/foo  3/17`, with `?` for a
  backward search.
- `Esc` clears the highlight and keeps the pattern: `n` and `N` bring the
  highlight back.
- A match found off the screen lands on the top row.
  [`jump_row`](configuration.md#settings) gives another row, such as
  `jump_row 50%` for the middle.

The key bindings `h` shows are searched the same way. `Esc` clears the highlight
there, and a second `Esc` returns to the text.

### Case, regex and negation

At the `/`, `?` and `&` prompts, `Alt+c`, `Alt+r` and `Alt+n` switch how the
pattern is read, and the search runs again. Each key steps through its modes,
the default first:

| Key | Mode | A narrow prompt shows |
|---|---|---|
| `Alt+c` | Smart case: ignore case unless the pattern has a capital | |
| `Alt+c` | Match case | `case` |
| `Alt+c` | Ignore case | `nocase` |
| `Alt+r` | Plain text | |
| `Alt+r` | [Regex](https://docs.rs/regex/latest/regex/#syntax), one line at a time | `regex` |
| `Alt+n` | Lines with a match | |
| `Alt+n` | Lines without one, at their start | `not` |

On a screen at least 40 columns wide the modes are buttons at the end of the
prompt's row, and a click switches one as its key does:

    /error                3/17 ⌥C smart   ⌥R regex  ⌥N not   ✕

A mode off its default is highlighted. A narrower prompt shows the table's
words instead, and a click on one switches it too.

Case and regex:

- Case and regex stay for later searches.
  [`search_case`](configuration.md#settings) and
  [`search_regex`](configuration.md#settings) set the one vedi starts with.
- A regex that doesn't compile matches nothing, and the prompt says
  `bad regex`.
- In smart case, a regex matches case if it has a capital letter or a class of
  one case, such as `\p{Lu}` or `[[:lower:]]`. An escape such as `\S` doesn't
  count.

Negation:

- Negation lasts for the search it was set on, so `n` and `N` step through the
  lines without a match.
- The status line names a negated pattern as `!/foo`, or `!&foo` in the filter.
- Each prompt opens without negation, unless `&` starts from a negated search.
- A query recalled with `Up` comes back negated if it was.

### Slow searches

A slow search doesn't hold up the keys. `searching…` shows until it finishes: at
the prompt while typing, and in the status line after `Enter`, `n`, `N` or `+/`.
`Esc` stops it at the prompt, and any key stops it after. Highlights appear as
the matches are found.

### From the command line

| Argument | vedi starts |
|---|---|
| `+/foo`, `--search foo` | On the first match of `foo`, as `/foo` would land on it, once that line is read. |
| `'+?foo'`, `--search-backward foo` | On the last match of `foo`, once the text is all read. `n` then goes to the match before it. |
| `'+&foo'`, `--filter foo` | At the [filter](#filter)'s prompt with `foo` typed. |

- The quotes keep the shell from reading the `?` and the `&`.
- `--search-negate` reads any of the three as the lines without a match.
- All three read the pattern as `--search-case` and `--search-regex` say.

## Filter

`&` lists only the lines that match the query as it is typed, colors kept. It
has two stages: the prompt, then the list.

### At the prompt

| Key | Does |
|---|---|
| `Ctrl+n`, `Ctrl+p` | Move the pointer a line |
| `PgDn`, `PgUp`, `Ctrl+f`, `Ctrl+b`, `Ctrl+v` | Move the pointer a page |
| `Up`, `Down` | Recall earlier queries |
| Wheel | Scroll |
| `Ctrl+u` | Clear the query |
| `Enter` | Keep the list |
| `Esc` | Cancel |

- The right of the prompt row counts the matching lines against the text's
  lines.
- The query is read as a search pattern is, in its
  [modes](#case-regex-and-negation).
- Once there is a query or the pointer moves, the pointed line is highlighted.
- While a search is highlighted, its pattern starts the query, and its matches
  are listed at once.
- After `Esc`, the text stays scrolled to where the list was.

### In the list

After `Enter` the list takes the keys as the text does: it scrolls, searches,
selects and copies. So `y` copies the matching lines, and `:write` saves them.

| Key | Does |
|---|---|
| `Enter` | Go to the pointed line in the text |
| `Esc` | Clear a selection, then leave the list |

`map --filter` rebinds them, as `filter_jump` and `filter_close`; see
[Where a key works](configuration.md#where-a-key-works).

- Once `Enter` has gone to a line, the query is the search pattern for `n` and
  `N`, and `&` brings the list back as it was. `Esc` forgets the query.
- Lines still being read join the list as they come, and a reload rebuilds it.
- [Marks](usage.md#marks) and [hints](#hints) work in the list.

While a slow list is being made, the status line says `searching…`. Keys and `:`
commands typed meanwhile run once the list is complete, so they act on every
matching line. `Esc`, `Ctrl+g` or `Ctrl+c` close the list without waiting.

## History

`Up` at a prompt recalls the lines entered there, newest first: `/` and `?`
share one history, `&` and `:` each have their own.

- vedi saves the histories to `~/.local/state/vedi/history`, or
  `$XDG_STATE_HOME/vedi/history`, when it quits, so the next run recalls them
  too.
- Two vedis open at once both keep their lines.
- [`history_size`](configuration.md#settings) sets how many lines each prompt
  keeps, 100 by default; `0` saves none and recalls none.

## Hints

`s` puts a hint on each search match shown. With no search highlighted, it puts
one on each line with text. Type a hint's label to move the cursor to that match
or line.

- Hints run 1 to 9, then letters, from the top. `hint_order bottom_up` starts
  from the bottom.
- In the filter's list, a hint goes to that place in the text, as `Enter` does.
- Any key that is not a label takes the hints down.
- `S` puts the hints on the links shown instead, and a label goes to its link:
  the status line then says where it leads, and `o` opens it.
