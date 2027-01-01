# Configuration

- [The file](#the-file)
- [Settings](#settings)
- [clipboard_cmd](#clipboard_cmd)
- [open_cmd](#open_cmd)
- [Colors](#colors)
- [Keys](#keys)
- [Actions](#actions)
- [Defaults](#defaults)
  - [Moving](#moving)
  - [Selecting](#selecting)
  - [Copying](#copying)
  - [Searching](#searching)
  - [Prompts](#prompts)
  - [Other](#other)

## The file

vedi reads `~/.config/vedi/vedi.conf`, or `$XDG_CONFIG_HOME/vedi/vedi.conf`.
`--config FILE` names another. Without a file it uses the
[defaults](#defaults).

One directive per line. Blank lines and `#` comments are skipped. A bad line
stops vedi before it opens, naming the file and line.

| Directive | Does |
| --- | --- |
| `<setting> <value>` | Sets a [setting](#settings). |
| `map <key> <action>` | Binds a [key](#keys) to an [action](#actions). The action `none` unbinds it. Flags before the key say [where it works](#where-a-key-works). |
| `clear_all_shortcuts` | Drops every binding so far, defaults and prompt keys included. With `map`'s [flags](#where-a-key-works), drops them there alone, keys bound for every view or prompt included. |
| `color <element> <style>` | Sets a [color](#colors). |
| `include FILE` | Reads another file there, as if its lines were in this one. |

Later lines win over earlier ones and over the defaults.

In `include FILE`, a leading `~` is the home directory, and a relative name is
from this file's directory.

    # vim-style horizontal motion
    map h left
    map l right
    map Alt+h help

    # or, from nothing
    clear_all_shortcuts
    map q quit
    map j down
    map k up

    # or, keeping the prompts' keys
    clear_all_shortcuts --text --filter --index --help
    map q quit

### Where a key works

`--text`, `--filter`, `--index` and `--help` before the key bind it in that view
alone: the text, the [filter](search.md#filter), the
[index](usage.md#the-index), help. There it beats the key's binding for
every view, `none` included; a later binding for every view replaces the views'
own. Help lists each view's own keys in a section of their own.

`--search-prompt`, `--filter-prompt` and `--command-prompt` bind a key at that
prompt: `/` and `?`, `&`, `:`. `--prompt` binds it at every prompt. The
[menu](usage.md#the-menu) takes the `&` prompt's keys for its line and its
pointer. A prompt key takes a motion, a line's action, `cycle` or `exit`. All
but `exit` leave the prompt open:

- `left`, `right`, `home`, `end`, `word_left` and `word_right` move in the line.
- `history_prev` and `history_next` recall the lines entered at that prompt, or
  move the menu's pointer.
- `delete_left`, `delete_right`, `delete_word_left`, `delete_home` and
  `delete_end` delete from the cursor.
- `up`, `down` and the page actions scroll the text, or move the `&` pointer
  or the menu's.
- `search_negate` toggles a negated search at `/`, `?` and `&`.
- `cycle` changes a setting, without the status message.
- `exit` quits.

`Enter`, `Tab`, `Esc`, `Ctrl+g` and `Ctrl+c` can't be prompt keys, and a prompt
key takes no view. A key bound at no prompt types there. Help lists prompt keys
under Prompts.

`filter_jump` and `filter_close` take `--filter`, and `fold` takes `--index`; the
line's actions take a
prompt's flag, and `search_negate` takes `--search-prompt` or `--filter-prompt`.

    # x moves down in the filter alone
    map --filter x down
    # Alt+l toggles the line numbers at every prompt
    map --prompt Alt+l cycle line_numbers

## Settings

| Setting | Values | Default | Effect | Flag |
| --- | --- | --- | --- | --- |
| `auto_reload` | `no`, `yes` | `yes` | Reread a file that changes on disk. `R` reloads either way. | `--[no-]auto-reload` |
| `wrap` | `no`, `yes` | `yes` | Start in wrap mode. `w` toggles. | `-S`, `--[no-]wrap` |
| [`wrap_style`](#wrap_style) | `char`, `word` | `char` | Break rows at the screen's edge, or at spaces and tabs. | `--wrap-style` |
| [`wrap_width`](#wrap_width) | A number | `0` | Wrap rows at this many cells when the screen is wider; `0` wraps at its edge. | `--wrap-width` |
| `tab_width` | A number | `8` | Cells per tab stop. | `--tab-width` |
| `tab_stops` | Columns such as `9,17`, or `none` | `none` | Stop tabs at these columns, counted from 1, in place of `tab_width`: up to 8, in rising order. Past the last, the stops repeat its gap from the one before: after `9,17`, at 25 and 33. | `--tab-stops` |
| [`edge_markers`](#edge_markers) | `no`, `yes` | `no` | Mark text that runs off the screen. | `--[no-]edge-markers` |
| `join_files` | `no`, `yes` | `no` | Show [several inputs](usage.md#several-files) one after another on one screen; `no` gives each the screen to itself. | `--[no-]join-files` |
| `file_separators` | `no`, `yes` | `yes` | Name each input in a row when several share the screen, and when `-F` prints them. | `--[no-]file-separators` |
| `end_markers` | `no`, `yes` | `yes` | Start each row below the text with `~`. | `--[no-]end-markers` |
| `index_tree` | `no`, `yes` | `yes` | In the [index](usage.md#the-index), put files that follow one another in a directory under a row for it. `t` toggles there. | `--[no-]index-tree` |
| `index_titles` | `no`, `yes` | `yes` | List each file's titles in the [index](usage.md#the-index). `a` toggles there. | `--[no-]index-titles` |
| `index_results` | `all`, `matches`, `no_matches` | `all` | While a search is highlighted, list in the [index](usage.md#search-matches) every file, only the files with a match, or only those without. `r` steps it there. | `--index-results` |
| `scroll_past_end` | `no`, `yes` | `no` | Let a scroll down take the last line up the screen, not stop with it at the bottom. | `--[no-]scroll-past-end` |
| `scrollbar` | `no`, `yes` | `yes` | Show a [scrollbar](usage.md#the-scrollbar) right of the text. | `--[no-]scrollbar` |
| [`status_line`](#status_line) | `no`, `yes` | `yes` | Draw the status line. | `--[no-]status-line` |
| `bell` | `no`, `yes` | `no` | Ring the terminal's bell on an error, such as a search that finds nothing. | `--[no-]bell` |
| [`program_status`](terminals.md#program-status) | `no`, `yes` | `yes` | Tell the terminal how reading the input goes, with OSC 7501. | `--[no-]program-status` |
| [`view_style`](#view_style) | `color`, `plain`, `raw` | `color` | Draw the text in color, without its colors, or with its escapes as text. | `--view-style` |
| [`utf8`](#utf8) | `auto`, `yes`, `no` | `auto` | Whether the terminal decodes UTF-8; `auto` asks the locale. | `--utf8` |
| `default_colors` | `mixed`, `palette` | `mixed` | Mix the [colors](#colors) no `color` line sets from the terminal's, or use preset styles in the 16 ANSI colors. | `--default-colors` |
| [`theme`](#themes) | `default` or a [theme's name](themes.md) | `default` | Draw in a built-in theme; `color` lines still win. | `--theme` |
| `keys` | `default`, `vim`, `emacs` | `default` | Bind keys as vim or emacs does; `map` lines still win. | `--keys` |
| `search_case` | `insensitive`, `sensitive`, `smart` | `smart` | Match case in a [search](search.md#search) always, never, or only when the pattern has a capital letter. | `--search-case` |
| `search_regex` | `no`, `yes` | `no` | Read [search](search.md#search) and filter patterns as regular expressions. | `--[no-]search-regex` |
| `search_as_typed` | `no`, `yes` | `yes` | Search at each key typed at the `/` and `?` prompts; `no` waits for `Enter`. | `--[no-]search-as-typed` |
| `jump_row` | A row, or a percentage such as `50%` | `1` | Put a [search](search.md#search) match found off the screen, or the line `+N` starts on, on this row of the screen or this far down it. | `--jump-row` |
| `hint_order` | `bottom_up`, `top_down` | `top_down` | Number `s`'s hints from the top or the bottom of the screen. | `--hint-order` |
| [`status_format`](#status_format) | Text with `{fields}` | `default` | Lay out the status line's summary. |  |
| [`menu_buttons`](usage.md#the-menu) | Up to 9 actions or settings | `search filter extend_selection copy first last wrap index exit` | The [menu](usage.md#the-menu)'s buttons, in order, before More…. A setting is one `cycle` steps. With none, the menu opens on its list. |  |
| [`line_numbers`](#line_numbers) | `no`, `yes` | `no` | Number the lines. | `--[no-]line-numbers` |
| `line_numbers_side` | `left`, `right` | `left` | The edge of the screen the line numbers are at. | `--line-numbers-side` |
| [`pin`](usage.md#pinned-lines) | A line, lines such as `5-8`, or `0` | `0` | Pin these lines to the top once the text scrolls past them. | `--pin`, `--header` |
| [`pin_columns`](usage.md#pinned-columns) | A number of columns, or columns such as `5-10` | `0` | Hold that many of the first columns, or those columns, in place while unwrapped text scrolls sideways. | `--pin-columns` |
| `squeeze_blank_lines` | `no`, `yes` | `no` | Show each run of blank lines as one. Lines are numbered as shown, `:write` saves them as shown, and a file is read whole, not paged from disk. | `--[no-]squeeze-blank-lines` |
| `one_page_rows_below` | A number | `1` | Rows `-F` leaves below the text, for the shell's prompt. | `--one-page-rows-below` |
| [`keep_view_on_quit`](pager.md#keeping-the-view) | `no`, `yes` | `no` | Leave the lines in view on the screen after quitting. | `--[no-]keep-view-on-quit` |
| [`color_on_quit`](pager.md#keeping-the-view) | `auto`, `always`, `never` | `auto` | Keep colors in what `Q` and `keep_view_on_quit` print: only to a terminal, always or never. | `--color-on-quit` |
| `page_quits_at_end` | `no`, `yes` | `no` | Quit on a page or half-page down that has nowhere left to scroll, once the text is all read. | `--[no-]page-quits-at-end` |
| [`history_size`](search.md#history) | A number | `100` | Lines of each prompt's history saved between runs; `0` saves none. | `--history-size` |
| [`copy_on_select`](#copy_on_select) | `no`, `yes` | `yes` | Copy what the mouse selects when the button comes up. | `--[no-]copy-on-select` |
| [`extend_selection`](#extend_selection) | `no`, `yes` | `no` | Extend a selection with a motion without Shift. | `--[no-]extend-selection` |
| [`clipboard_cmd`](#clipboard_cmd) | A command |  | Pipe copied text to a command instead of OSC 52. | `--[no-]clipboard-cmd` |
| [`open_cmd`](#open_cmd) | A command |  | Read each file through a command, or color it with one. | `--[no-]open-cmd` |
| [`less_names`](less.md#turning-it-on) | File names | `vediless less` | Read [less's flags](less.md) when vedi is run through a link with one of these names. |  |

Where a value is set, strongest first:

1. A flag on the command line, for one run.
2. A flag in the [`VEDI`](pager.md#vedi) environment variable.
3. The config file.

A `:` [command](commands.md#settings) changes most settings for the rest of the
run.

### wrap_style

- `char` breaks a row at the screen's edge.
- `word` moves a word that does not fit to the next row, with the space after
  it. A word wider than the screen breaks at the edge. The status line shows
  `word wrap`.

### wrap_width

With `wrap_width 80`:

- Rows wrap at 80 cells, with a `│` in the 81st.
- With `edge_markers yes`, the `\` takes the 80th.

`W` switches between `0` and `80`.

### edge_markers

With `edge_markers yes`:

| Mode | Marker |
| --- | --- |
| nowrap | `>` ends a row that runs past the right edge. `<` starts one scrolled off the left edge. |
| wrap | `\` ends a row that continues on the next. Text wraps a column early to leave room for it. |

### status_line

With `status_line no`:

- The text has the bottom row.
- The line comes back for a prompt, a message, help or a read error, and goes
  with the next key.
- A mouse copy's message covers the bottom text row; a click there reaches the
  text.

### status_format

`status_format` lays out the [status line](usage.md#the-status-line)'s summary,
in `vedi.conf` or at the `:` prompt:

    status_format {name}  {percent}%  {search}  {reading}

| Field | Shows |
|---|---|
| `{name}` | The input's name. |
| `{input}` | Which input of how many, as `2/3`; nothing with one. |
| `{line}`, `{lines}` | The cursor's line, and how many lines its input has. |
| `{percent}` | How far through its input the cursor's line is. |
| `{search}` | The search pattern and which match, while a search is highlighted. |
| `{wrap}` | The wrap mode. |
| `{mode}` | `block`, while the selection is a [block](usage.md#blocks); `select`, while motions without Shift extend the selection. |
| `{view}` | `plain` or `raw` under those view styles. |
| `{link}` | Where the link under the cursor leads, as [`o`](keys.md) would open it: its host whole, what follows cut at 40 characters, and a character above ASCII by its code, as `<U+0430>`. |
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

    {name} {input}  line {line}/{lines}  {search}  {wrap}  {mode}  {view}  {link}  {reading}

### view_style

`color`, the default, draws the text as the terminal would:

- SGR sets its colors and attributes, 24-bit color included, and OSC 8 its
  links.
- A CSI cursor forward is drawn as spaces, and a CSI repeat as more of the
  char before it. A terminal's captured screen can hold both.
- A char struck over with a backspace is drawn bold or underlined, as
  [man](pager.md#man) prints them.
- Any other escape sequence is left out.

`plain` draws the text in the terminal's default colors:

- Its SGR colors and attributes are left out. Links stay.
- `-F` prints the text without its colors too.
- The status line shows `plain`.

`raw` draws the input's bytes:

- An escape sequence is drawn as its characters and colors nothing. The ESC is
  drawn as `^[`.
- Search finds the escapes' text, copy sends it, and `-F` prints it. The ESC
  that ends a bracketed paste, `ESC [ 201 ~`, is copied as `^[`.
- No [title](usage.md#titles) names stdin, and `[` and `]` stop only at inputs.
- The status line shows `raw`.

Changing to or from `raw` keeps the cursor's line and clamps its column.

Every view style draws a
[bidi control](https://www.unicode.org/reports/tr9/#Directional_Formatting_Characters)
as its code point, `<U+202E>`, in the style of a control character: a terminal
that orders text by them would show it in another order than the file has. Copy
and `:write` still send the char. In a link's address it is percent-encoded.

### utf8

A terminal that does not decode UTF-8 may read a byte above ASCII as a control:
0x9b, the second byte of `Û`, starts an escape sequence in GNU screen without
`-U`. Where the terminal does not decode UTF-8, vedi writes ASCII alone:

- The text draws a char above ASCII as its UTF-8 bytes, `Û` as `<C3><9B>`, in
  the style of a control character. Copy and `:write` still send the char.
- `-F` and quitting print it the same way, and a link's address
  percent-encoded.
- Names and titles on the status line and separators are spelled the same way.
  Elsewhere, as in the menu or at a prompt, such a char is drawn as `?` and a
  rule as `-`.

`auto` asks the locale: the codeset of `LC_ALL`, else `LC_CTYPE`, else `LANG`,
the first set and not empty. A UTF-8 codeset is `yes`; any other is `no`, as is
none set, which is the C locale. With `LANG=C` in a UTF-8 terminal, as in a
container or a bare SSH session, `utf8 yes` draws the chars.

### line_numbers

With `line_numbers yes`:

- Each line's first row has its number. A wrapped line's other rows have none.
- Lines are counted within their input, as the status line counts.
- The number column is as wide as the text's line count, and the text gets the
  rest.
- With `line_numbers_side right`, the numbers are at the screen's edge, or after
  the `wrap_width` bar when there is one.
- In the filter's list, a line has the number it has in the text.

Nothing is numbered in help, on a screen too narrow to leave the text a column,
or in what `-F` prints.

### copy_on_select

By default releasing the mouse button copies what it selected, as a terminal
does when no program has taken the mouse. With `copy_on_select no`, only the
copy keys copy.

### extend_selection

With `extend_selection yes`, a motion without Shift extends a selection, however
it was made, instead of clearing it, and may take its end across its start.
`Esc` or a click clears the selection. A double-click selects a word and the
arrows take it from there. The status line says `select` while there is a
selection.

## clipboard_cmd

`clipboard_cmd` pipes copied text to a command. The command is the rest of the
line, run by `sh`.

    clipboard_cmd xclip -selection clipboard

- It runs in the background, and the status line says `copying` until it is
  done.
- `copy_and_quit` quits once it is done; the keys work meanwhile.
- A second copy while it runs ends it, as does quitting.

[Terminals](terminals.md#clipboard) says when one is needed.

## edit_cmd

`v` edits the cursor's file at the cursor's line in `$VISUAL`, else `$EDITOR`,
else `vi`, run by `sh`. The editor's first word says how it takes the line:

| Editor | Arguments |
| --- | --- |
| `code`, `code-insiders`, `codium`, `vscodium`, `cursor`, `windsurf` | `-g FILE:LINE` |
| `subl`, `zed`, `hx`, `helix` | `FILE:LINE` |
| `mate` | `-l LINE FILE` |
| Any other | `+LINE FILE` |

`edit_cmd` runs a command instead, `%s` the file and `%l` the line:

    edit_cmd code --wait -g %s:%l

- It is split into words as `open_cmd` is, and runs without a shell.
- With no `%s`, the name is appended.
- A name starting with `-` or `+` is passed as `./name`.
- `--edit-cmd CMD` sets it for one run, and `--no-edit-cmd` goes back to
  `$VISUAL`.
- For a file read through an `open_cmd`, the line is the nearest line of the
  file reading as the cursor's line does, whitespace aside. With none, or on a
  blank line, it is 1.
- An editor that returns at once, as `code` does without `--wait`, leaves the
  text showing; a save reloads it.

## open_link_cmd

`o` on a link to the web or to mail opens it with the first of these there is:

1. `open_link_cmd`, a command, `%s` the link's address:

       open_link_cmd firefox --new-tab %s

2. `$BROWSER`, for a link to the web.
3. The system's program: `open` on macOS, `xdg-open` elsewhere.

- `open_link_cmd` and `$BROWSER` are split into words as `open_cmd` is, and
  run without a shell.
- With no `%s`, the address is appended.
- The system's program opens nothing over SSH or with no display, where it
  would open on another machine or nowhere. A command that is set runs there
  too.
- `--open-link-cmd CMD` sets it for one run, and `--no-open-link-cmd` goes
  back to `$BROWSER`.
- vedi does not wait for the command. One that fails within 5 seconds has its
  first line of error on the status line; nothing else it prints is shown.

## open_cmd

`open_cmd` runs a command on each file, to format or color it:

    open_cmd [options] [glob] command

A [glob](#by-file-type) limits the line to the files it matches. The options
come first, in any order:

| Option | Does |
| --- | --- |
| [`--highlight`](#colors-only) | The command only colors the file, which vedi reads itself. |
| [`--no-fallback`](#by-file-type) | The files the glob matches use no line without a glob. |
| [`--no-raw`](#by-file-type) | `O` never reads the files the line matches as they are. |

- The file is the command's stdin, and `%s` stands for the file's name, so a
  command can read either. With no `%s`, the command is not given the name.
  `%%` is a `%`.
- A name starting with `-`, or with a `:` before any `/`, is passed as `./name`,
  so the command does not take it for an option or a file on another host.
- vedi does not open a named pipe. The command gets nothing on stdin and opens
  the pipe by name, which is appended when there is no `%s`.
- Text piped to vedi is read as it is.
- A command that fails ends the text with a read error naming its exit status
  and stderr.
- `R` and auto-reload run the command again.
- [`open_cmd` examples](open-cmd.md) has lines for many kinds of file.

### By file type

A glob before the command limits it to files whose name matches, case ignored:

    open_cmd *.md mdcat --ansi
    open_cmd --no-fallback --no-raw *.{tar,tar.*,tgz} tar -tvf %s
    open_cmd --no-fallback *.json jq -C .
    open_cmd --highlight bat --color=always --paging=never --style=plain --file-name %s -

- A glob is a word with `*`, `?`, `[` or a brace choice. `[!a-c]` excludes, and
  `[*]` is a literal star.
- `{a,b}` stands for each alternative: `*.{tar,tgz}` is `*.tar` and
  `*.tgz`. Choices nest. A brace with no comma, and any brace in a `[...]`
  class, is literal. A pattern may make at most 256 alternatives, and the
  first word may be at most 4096 bytes.
- A line without a glob is a fallback. The one above
  [only colors](#colors-only) the file.
- A file is read through the first line whose glob matches it, else the first
  fallback.
- With `--no-fallback` before a glob, the files it matches use no fallback
  line.
- With `--no-raw` before the glob or the command, `O` never reads the files the
  line matches as they are, which suits an archive. A `--highlight` line that
  matches such a file still shows its text, and `--no-open-cmd` reads it as it
  is.

### Cycling

`O` (`cycle open_cmd`) steps each file through every line that matches it, in
order with glob lines first, then reads it as it is. With the lines above:

| File | `O` steps through |
| --- | --- |
| `a.md` | mdcat, bat, as it is |
| `a.tar` | tar |
| `a.json` | jq, as it is |

- The status line names the command for the file at the cursor, or `''` for
  none.
- The selection is cleared.
- Several files step together. A file past its last command is read as it is
  until the others come round; a `--no-raw` file stays on that command.

### Pipelines

The command is split into words as a shell would, but runs without a shell. For
a pipeline, run a shell yourself; the file is the pipeline's stdin:

    open_cmd *.xml bash -o pipefail -c 'xmllint --format - | bat --color=always --paging=never -l xml'

### Colors only

With `--highlight`, a command colors the file instead of replacing it:

    open_cmd --highlight bat --color=always --paging=never --style=plain --file-name %s -

vedi reads the file itself, so a large file opens at once, and a search, a copy
or `:write` gets the file's text, never the command's. The colors follow as the
command prints them.

- The command must read the file on stdin, as bat does with `-`. `%s` only
  tells it the file's type.
- A line takes the command's colors when the command prints the same text on
  the same line. A line with colors or links of its own keeps them.
- A command that changes the text, such as mdcat, jq or tar, needs a plain
  `open_cmd`: with `--highlight`, the lines it changes stay uncolored. When
  most of a file's first lines are among them, the status line says so.
- A `--highlight` line is matched, and stepped through by `O`, like any other.
- On the command line, `--highlight` goes first in the command:
  `--open-cmd '--highlight bat ...'`.
- A command that fails is named on the status line, with the file it failed
  on; `:warnings` lists each.
- A named pipe is not colored.
- [Other highlighters](pager.md#other-highlighters) have lines of their own.

When the colors come:

- Opening and reloading wait up to a fifth of a second for the first screen's
  colors, so the text is not drawn plain and then colored.
- A reloaded file's lines that read as before keep their colors until the new
  ones come.
- `-F` waits for all the colors before it prints, except with
  `--view-style plain` or `raw`.
- `Q` and `:write --color` print the colors that have come, and wait for no
  more.

In a large file the command takes a while to reach the end. After a jump such
as `G`, vedi also runs the command on just the lines around the screen, so the
command may run twice at once.

- These colors can be wrong until the whole file's colors replace them: the
  command starts in the middle of the file, perhaps inside a block comment, a
  long string or a Markdown code block. `Q` and `:write --color` leave them
  out.
- A `&` list waits for the whole file's colors.
- A command that reads the file by name, not stdin, prints the wrong lines. vedi
  ends it at the first wrong line. After three tries that bring nothing, vedi
  tries no more for that file until it is read again.

## Colors

`color <element> <style>` sets how vedi draws one of its own elements:

    color selection      on #3a3d4a
    color match          black on #e5c07b
    color current_match  black on #e06c75 bold
    color status         white on 238

With 24-bit color (`COLORTERM=truecolor`), an element no `color` line sets is
mixed from the terminal's colors: greys between its background and foreground,
and its palette's accents. Without 24-bit color, without the terminal's answer,
or with `default_colors palette`, it takes the default below.

| Element | Default | Draws |
| --- | --- | --- |
| `selection` | `reverse` | The selection, and the `&` list's pointed line. |
| `match` | `black on bright_yellow` | Search matches. In the selection, a match's background is mixed with the `selection` style's, or the match changes an attribute, so it still shows. |
| `current_match` | `bright_white on magenta` | The match the cursor is in. |
| `hint` | `black on bright_cyan bold` | `s`'s labels. |
| `note` | `black on yellow` | A message saying what was done. |
| `error` | `bright_white on red` | A message saying what could not be done. |
| `status` | `reverse` | The status line, and a completion `Tab` fills in. |
| `edge_marker` | `reverse` | `<`, `>` and `\` with `edge_markers yes`. |
| `control` | `reverse` | A control character, drawn as `^X`, or a bidi control, drawn as `<U+202E>`. |
| `guide` | `dim` | The `wrap_width` bar and the `~` below the text. |
| `separator` | `cyan` | The row naming each input. |
| `separator_name` | `bold` | The input's name on that row. |
| `line_number` | `dim` | The numbers of `line_numbers`. |
| `help_key` | `green` | The keys on the help screen. |
| `scrollbar_track` | `on bright_black` | The scrollbar's track. |
| `scrollbar_thumb` | `reverse` | The scrollbar's thumb. |
| `scrollbar_thumb_held` | `bright_white on blue` | The thumb while the mouse holds it. |
| `scrollbar_match` | `bright_yellow` | The scrollbar's dot for a search match. |
| `scrollbar_mark` | `bright_cyan` | The scrollbar's letter for a mark. |
| `scrollbar_cursor` | `bright_magenta` | The scrollbar's `▌` or `▛` on the cursor's row. |
| `scrollbar_selection` | `bright_blue` | The scrollbar's `▌` or `▛` on the selection's other rows. |
| `scrollbar_cursor_mark` | `black on bright_magenta bold` | A mark's letter on that row. |

### Styles

A style is `[color] [on color] [attribute...]`: the foreground, the background,
then attributes.

| Part | Values |
| --- | --- |
| Color | `black`, `red`, `green`, `yellow`, `blue`, `magenta`, `cyan`, `white`, or one with `bright_` in front |
| | A number from `0` to `255` |
| | `#rrggbb` |
| | `default`, the terminal's own |
| Attribute | `bold`, `dim`, `italic`, `underline`, `reverse`, `strike` |

- The named colors and numbers are the terminal's palette, so they follow its
  theme. `#rrggbb` does not.
- Without 24-bit color (`COLORTERM=truecolor`), vedi draws a `#rrggbb` color of
  its own, a theme's included, as the nearest of the 256 colors.
- A line replaces the element's whole style: `color match on blue` is the
  default foreground on blue, not bold.
- The `control` style is laid over the text's own: where it sets no color, the
  text's shows.
- The `selection` style is laid over the text's own too: a background alone, as
  `on #3a3d4a` above, keeps the text's colors, and `underline` underlines them.
  Where the text would be hard to read or the selection hard to see, vedi
  adjusts the text's color or draws the `selection` style alone, as it always
  draws `reverse`.

### Themes

vedi has several themes built in, and [Themes](themes.md) shows each. To use
one:

    theme NAME

`color` lines win over the theme, wherever they are in the file. `:configs`
lists the themes, and `:configs NAME` shows a theme's `color` lines, with vedi
drawn in its colors.

## Keys

A key is a name or a single character, with any modifiers in front: `q`,
`Ctrl+f`, `Alt+Shift+Left`, `Ctrl+Space`.

| Part | Values |
| --- | --- |
| Name | `Up` `Down` `Left` `Right` `Home` `End` `PgUp` `PgDn` `Enter` `Esc` `Tab` `Backspace` `Delete` `Space` |
| F key | `F1` to `F35` |
| Media key | `Play` `Pause` `PlayPause` `Stop` `Reverse` `FastForward` `Rewind` `NextTrack` `PrevTrack` `Record` `VolumeUp` `VolumeDown` `Mute` |
| Modifier | `Shift+` `Ctrl+` `Alt+` `Cmd+` |

- `Ctrl+f` and `Ctrl+F` are the same key, as a legacy terminal sends them.
  `Ctrl+Shift+f` is another, sent only under the kitty keyboard protocol.
- A shifted character is just that character: `G`, not `Shift+g`.
- Only `Ctrl+` and `Cmd+` take `Shift+` on a character, and `Space` takes it
  alone. `Cmd+G` is `Cmd+Shift+g`: Cmd keys come only under the kitty keyboard
  protocol.
- `Cmd+Shift+` on a character without case is `Cmd+` on its shifted form:
  `Cmd+Shift+<` and `Cmd+Shift+,` are both `Cmd+<`.
- `Shift+Space` comes only under the kitty keyboard protocol; elsewhere it is
  `Space`.
- Most terminals send `F1` to `F12`, some up to `F20`. Media keys and `F21` up
  come only under the kitty keyboard protocol, where the system passes them on.
- `Cmd+` is Super off macOS. It reaches vedi only where the terminal passes it
  on.
- Under the kitty keyboard protocol a shifted character with `Alt+` or `Cmd+`,
  as `Alt+<`, is the one the terminal reports for its layout. A terminal that
  reports none is read as on a US layout.
- Under the kitty keyboard protocol a `Ctrl+` key on a layout without Latin
  letters is the key in its place on a US layout: `Ctrl+с` on a Russian layout
  is `Ctrl+c`.
- Under the kitty keyboard protocol a key with `Ctrl+`, `Alt+` or `Cmd+` that
  types a character, as `Option+v` types `√` on macOS, runs its own binding, or
  the character's if it has none.

`h` shows the bindings in effect. A key that cycles a setting through given
values is on a row naming them.

For vim or emacs keys, set `keys vim` or `keys emacs`; `:configs` shows what
each binds.

## Actions

The [defaults](#defaults) below name every action but these:

- Each movement has a `select_` twin that extends the selection instead of
  clearing it: `left` and `select_left`, `page_down` and `select_page_down`.
- `toggle_selection` starts a selection that every motion then extends until
  `toggle_selection` again, `clear_selection` or a click ends it: vim's `v`,
  emacs's `Ctrl+Space`. The status line says `select` meanwhile.
- `cycle <setting> [value...]` steps a setting, as
  [`:cycle`](commands.md#cycle) does. It is the one action that takes an
  argument.

## Defaults

vedi binds these before it reads the config file.

### Moving

```
# Move the cursor
map Up up
map Down down
map Left left
map Right right
map Home home
map End end
map j down
map k up
map 0 home
map $ end
map Enter down
map Cmd+Left home
map Cmd+Right end

# Down a page
map PgDn page_down
map Space page_down
map f page_down
map Ctrl+f page_down
map Ctrl+v page_down

# Up a page
map PgUp page_up
map b page_up
map Ctrl+b page_up
map Alt+v page_up
map Shift+Space page_up

# Down half a page
map d half_page_down
map Ctrl+d half_page_down

# Up half a page
map u half_page_up
map Ctrl+u half_page_up

# Move by word
map Ctrl+Left word_left
map Ctrl+Right word_right
map Alt+Left word_left
map Alt+Right word_right
map Alt+b word_left
map Alt+f word_right

# Move by paragraph
map Alt+Up paragraph_up
map Alt+Down paragraph_down

# Start, end of the text
map g first
map G last
map < first
map > last
map Alt+< first
map Alt+> last
map Ctrl+Home first
map Ctrl+End last
map Cmd+Up first
map Cmd+Down last

# End of the text, following new lines
map F follow

# Top, middle, bottom of the shown text
map T screen_top
map M screen_middle
map B screen_bottom

# Scroll back to the cursor
map z scroll_to_cursor

# Jump to a match or line by hint
map s hint

# Previous, next input
map , prev_file
map . next_file

# Previous, next input or title
map [ prev_section
map ] next_section

# List the files and titles to go to
map i index

# Open the link under the cursor
map o open_link

# Copy the link's address
map Y copy_link

# Jump to a link by hint
map S hint_links

# Mark as a letter; Enter, a free one; Backspace clears the line's marks
map m mark

# To a mark; ' to before the last jump; [, ] the previous, next
map ' goto_mark

# Previous, next mark: prev_mark, next_mark; unbound by default

# Clear all marks: mark_clear; unbound by default
```

### Selecting

```
# Extend the selection
map J select_down
map K select_up
map Shift+Up select_up
map Shift+Down select_down
map Shift+Left select_left
map Shift+Right select_right
map Shift+Home select_home
map Shift+End select_end
map Ctrl+Shift+Home select_first
map Ctrl+Shift+End select_last
map Cmd+Shift+Left select_home
map Cmd+Shift+Right select_end
map Cmd+Shift+Up select_first
map Cmd+Shift+Down select_last

# Extend by a page
map Shift+PgUp select_page_up
map Shift+PgDn select_page_down

# Extend by half a page: select_half_page_up, select_half_page_down;
# unbound by default

# Extend to the top, middle, bottom row of the screen: select_screen_top,
# select_screen_middle, select_screen_bottom; unbound by default

# Start a selection that motions extend; again, end it:
# toggle_selection, as v in vim or Ctrl+Space in emacs; unbound by default

# Extend by word
map Ctrl+Shift+Left select_word_left
map Ctrl+Shift+Right select_word_right
map Alt+Shift+Left select_word_left
map Alt+Shift+Right select_word_right

# Extend by paragraph
map Alt+Shift+Up select_paragraph_up
map Alt+Shift+Down select_paragraph_down

# Toggle selecting a block of columns
map c toggle_block_selection

# Select all
map Ctrl+a select_all
map Cmd+a select_all

# Clear the selection, then the search highlight
map Esc clear_selection
```

### Copying

```
# Copy the selection as plain text
map Ctrl+c copy
map Cmd+c copy
map y copy

# Copy the selection and quit; with none, down a line: copy_and_quit;
# unbound by default

# Quit and print the selection or view
map Q print_and_quit
```

### Searching

```
# Search as typed; ignores case if lowercase; empty repeats
map / search

# Search backward
map ? search_back

# Next and previous match; ? swaps them
map n search_next
map N search_prev
map Cmd+g search_next
map Cmd+Shift+g search_prev

# Filter: list the lines that match; Enter goes to one
map & filter

# Go to the pointed line in the text
map --filter Enter filter_jump

# Clear a selection, then leave the filter
map --filter Esc filter_close

# Cycle the case: smart, sensitive, insensitive
map --search-prompt --filter-prompt Alt+c cycle search_case

# Toggle regex search
map --search-prompt --filter-prompt Alt+r cycle search_regex

# Toggle negated search
map --search-prompt --filter-prompt Alt+n search_negate
```

### Prompts

```
# Command prompt; N goes to line N
map : command

# Recall earlier lines at this prompt
map --prompt Up history_prev
map --prompt Down history_next

# Move the pointer a line
map --filter-prompt Ctrl+n down
map --filter-prompt Ctrl+p up

# Page the text, or the & pointer
map --prompt PgDn page_down
map --prompt PgUp page_up
map --prompt Ctrl+f page_down
map --prompt Ctrl+b page_up
map --prompt Ctrl+v page_down

# Move in the line
map --prompt Left left
map --prompt Right right
map --prompt Home home
map --prompt End end
map --prompt Ctrl+a home
map --prompt Ctrl+e end
map --prompt Cmd+Left home
map --prompt Cmd+Right end

# Move by word
map --prompt Ctrl+Left word_left
map --prompt Ctrl+Right word_right
map --prompt Alt+Left word_left
map --prompt Alt+Right word_right
map --prompt Alt+b word_left
map --prompt Alt+f word_right

# Delete before, after the cursor
map --prompt Backspace delete_left
map --prompt Shift+Backspace delete_left
map --prompt Delete delete_right
map --prompt Ctrl+d delete_right

# Delete the word before the cursor
map --prompt Alt+Backspace delete_word_left
map --prompt Ctrl+Backspace delete_word_left
map --prompt Ctrl+w delete_word_left

# Delete to the start, end of the line
map --prompt Cmd+Backspace delete_home
map --prompt Ctrl+u delete_home
map --prompt Ctrl+k delete_end
```

### Other

```
# Toggle wrap / nowrap
map w cycle wrap

# Wrap at 80 cells / the screen's edge
map W cycle wrap_width 0 80

# Cycle the wrap style: char, word
map Alt+w cycle wrap_style

# Toggle the edge markers
map \ cycle edge_markers

# Toggle the line numbers
map # cycle line_numbers

# Line numbers at the left / right edge: cycle line_numbers_side;
# unbound by default

# Pin the line or selection / unpin
map P pin

# Reload the file
map R reload

# Edit the file at the cursor's line
map v edit

# Read through the next open_cmd
map O cycle open_cmd

# Quit
map q quit

# Quit from anywhere
map Ctrl+q exit
map --prompt Ctrl+q exit

# Suspend to the shell
map Ctrl+z suspend

# Show the menu
map Alt+m menu
map Tab menu

# Show the key bindings
map h help

# Say what the next key does: explain; unbound by default

# Show the version and license
map --help a about

# List the built-in configs
map --help c configs

# List what vedi warned of: warnings; unbound by default

# Read vedi's docs
map --help D docs

# Start the tutorial: tutorial; unbound by default

# Fold the directory / unfold it
map --index e fold

# Toggle the index's rows for directories
map --index t cycle index_tree

# Toggle the index's titles
map --index a cycle index_titles

# List only the files with a match, or without
map --index r cycle index_results
```

