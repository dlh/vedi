# Commands

`:` opens a prompt on the status line. A command that fails shows an error
there. When `:goto` goes to a line off screen, that line is centered.

| Command | Effect |
| --- | --- |
| `:22`, `:goto 22` | Go to line 22. |
| `:50%`, `:goto 50%` | Go to the line halfway through the file. |
| `:goto a` | Go to [mark](usage.md#marks) `a`, as `'a` does. |
| `:help`, `:reload`, `:quit` | What `h`, `R` and `q` do. |
| `:exit` | Quit, from a config too, where `:quit` only closes it. |
| `:edit`, `:suspend`, `:follow`, `:copy` | What `v`, `Ctrl+z`, `F` and `y` do. |
| `:prev_file`, `:next_file` | What `,` and `.` do. |
| `:prev_section`, `:next_section` | What `[` and `]` do. |
| `:index` | List the [files and titles](usage.md#the-index), as `i` does. |
| `:open_link` | Open the link under the cursor, as `o` does. In `vedi --docs` a link to a page or section goes there, and `''` comes back. A link to the web or to mail opens in the system's program for it; `--secure` refuses. [`open_link_cmd`](configuration.md#open_link_cmd) sets the program. |
| `:copy_link` | Copy the address of the link under the cursor, as `Y` does, whatever its kind and under `--secure` too. A link within `vedi --docs` has none. |
| `:menu` | Open the [menu](usage.md#the-menu), as `Alt+m` does. |
| `:hint` | What `s` does. |
| `:hint_links` | What `S` does. |
| `:explain` | Say on the status line what the next key does, without running it. `m` and `'` are explained with the key after them: `'[` goes to the previous mark. |
| `:print_and_quit` | Quit and print the selection, or the lines in view, to standard output. |
| `:about` | Show the version and license; `D` reads the docs, and any other key returns. `vedi --about` shows them without a file, and before one it is given. |
| `:configs` | List the [built-in configs](#configs). |
| `:configs NAME` | Show a [built-in config](#configs), such as `nord` or `keys default`. |
| `:warnings` | List what the status line warned of, each warning once, oldest first. It keeps 1000. |
| `:tutorial` | Run `vedi --tutorial` in another vedi. On the lesson list, `q` returns to the text. `Ctrl+q` quits both. `--secure` refuses. |
| `:docs` | Read vedi's docs in another vedi, as `vedi --docs` shows them; `q` there returns, and `Ctrl+q` quits both. `vedi --docs FILE` reads them first, then opens the file. |
| `:<setting> <value>` | [Change a setting](#settings) for the rest of the run. |
| `:cycle <setting> [value...]` | [Step a setting](#cycle) to its next value. |
| `:map <key> <action>` | Bind a key, as in the [config file](configuration.md#the-file). |
| `:color <element> <style>` | Set a [color](configuration.md#colors), as in the config file. |
| `:write FILE` | [Save](#write) the text or the selection to a new file. |
| `:write! FILE` | Save the text or the selection, replacing a file that exists. |
| `:mark [letter]` | Set a [mark](usage.md#marks), or with no letter the first free one. |
| `:mark_clear [letter...]` | Clear the [marks](usage.md#marks) named, or all of them. |

## configs

`:configs` lists the built-in configs by the [`theme`](configuration.md#themes)
or [`keys`](configuration.md#settings) line that selects each. `Enter` shows the
one under the cursor. While a theme is shown, vedi draws in its colors, ignoring
your `color` lines; `:theme NAME` applies it, under them.

Keys move, select, copy and `:write` there as in the text. `[` and `]`, or `,`
and `.`, show the previous and next config, `Esc` with nothing selected goes
back, and `q` closes the configs and help.

## Settings

`:<setting> <value>` takes any [setting](configuration.md#settings) but
`clipboard_cmd`, `open_cmd`, `squeeze_blank_lines`, `one_page_rows_below` and
`utf8`:

    :wrap_style word
    :tab_width 4

`:map` binds as the file does. `clear_all_shortcuts` is refused: it would unbind
`:` and `q`.

## cycle

`:cycle <setting>` steps a setting to its next value, wrapping to the first. It
takes these settings:

- `wrap`, `wrap_style`
- `edge_markers`, `end_markers`, `join_files`, `file_separators`
- `line_numbers`, `line_numbers_side`
- `search_case`, `search_regex`, `theme`, `keys`
- `index_tree`, `index_titles`, `index_results`
- `scroll_past_end`, `scrollbar`, `status_line`, `view_style`, `hint_order`
- `auto_reload`, `copy_on_select`, `extend_selection`, `default_colors`,
  `keep_view_on_quit`, `color_on_quit`, `page_quits_at_end`,
  `search_as_typed`, `bell`, `program_status`
- `open_cmd`

`:cycle <setting> <value>...` steps through the values given instead:

    :cycle tab_width 4 8

- It goes to the value after the current one, or to the first when the current
  one is not among them.
- It takes any setting the prompt takes, with two or more different values.

`cycle` is also an [action](configuration.md#actions), so a key can step a
setting: `w` is `map w cycle wrap`.

## write

| Command | Saves |
| --- | --- |
| `:write FILE` | The text, or the selection when there is one, as plain text, as copy sends it. |
| `:write --raw FILE` | The input itself, byte for byte; a selection's lines whole. With `squeeze_blank_lines`, the input as squeezed. |
| `:write --color FILE` | What the screen shows, with its colors and links as SGR and OSC 8. |

`:write` refuses a file that exists, and writes nothing. `:write!` takes the
same flags and replaces it, even the file being viewed. A FIFO or a device it
writes to in place.

The file name is the rest of the line. A leading `~` is the home directory.

## Editing

| Key | Does |
| --- | --- |
| `Tab` | Complete the word: a command, a setting's value or `write`'s file name |
| `Shift+Tab` | Complete the word, going back through the matches |
| `Up`, `Down` | Recall earlier commands |
| `Esc`, `Ctrl+g`, `Ctrl+c` | Cancel |

- Completing a setting's value starts after the current one.
- A paste goes in as one line, its newlines dropped, here and at the search
  prompt.

[Keys](keys.md#prompts) lists the rest of the prompt keys.
