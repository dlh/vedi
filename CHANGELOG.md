# Changelog

## v2.24.0 - 2027-01-01

### Features

- each file has the screen to itself; `join_files yes` shows them one after another ([995ff6eb](https://github.com/dlh/vedi/commit/995ff6eb))
- `--tutorial` and `:tutorial` teach the keys in eight lessons ([baa2baaa](https://github.com/dlh/vedi/commit/baa2baaa))
- `--index` starts in the index ([b89a7568](https://github.com/dlh/vedi/commit/b89a7568))
- `:warnings` lists what the status line warned of ([b00754d5](https://github.com/dlh/vedi/commit/b00754d5))

### Fixes

- a block keeps its columns on motions up and down ([c3b4163e](https://github.com/dlh/vedi/commit/c3b4163e))
- a word motion stays on a block's lines ([c1452f17](https://github.com/dlh/vedi/commit/c1452f17))
- `End` takes a block's side to its widest line ([23541406](https://github.com/dlh/vedi/commit/23541406))

### Performance

- many files show before `open_cmd --highlight` colors them ([3d34ffb8](https://github.com/dlh/vedi/commit/3d34ffb8))

### Other

- vedi installs with Nix: `nix profile install github:dlh/vedi` ([8ba5dca2](https://github.com/dlh/vedi/commit/8ba5dca2))

Full diff: [v2.23.1...v2.24.0](https://github.com/dlh/vedi/compare/v2.23.1...v2.24.0)

## v2.23.1 - 2026-12-31

### Fixes

- `Alt+Up` and `Alt+Down` move by directory in the index ([2123dd41](https://github.com/dlh/vedi/commit/2123dd41))
- a crowded scrollbar marks only the cursor's file ([d0cbf130](https://github.com/dlh/vedi/commit/d0cbf130))
- a match's `•` shows over a file's `━` on the scrollbar ([d0cbf130](https://github.com/dlh/vedi/commit/d0cbf130))
- a character the terminal draws wider stays off the scrollbar ([971c3581](https://github.com/dlh/vedi/commit/971c3581))

Full diff: [v2.23.0...v2.23.1](https://github.com/dlh/vedi/compare/v2.23.0...v2.23.1)

## v2.23.0 - 2026-12-31

### Features

- `i` lists files as a tree, and `e` folds a directory ([47857734](https://github.com/dlh/vedi/commit/47857734))
- the index counts matching lines and filters files by a search ([9e74c06c](https://github.com/dlh/vedi/commit/9e74c06c))

### Fixes

- the index opens with the pointer's row in the middle ([a3dbd89a](https://github.com/dlh/vedi/commit/a3dbd89a))
- a double-click that leaves the index ends its hints ([8c43f4d9](https://github.com/dlh/vedi/commit/8c43f4d9))

Full diff: [v2.22.0...v2.23.0](https://github.com/dlh/vedi/compare/v2.22.0...v2.23.0)

## v2.22.0 - 2026-12-31

### Features

- `o` opens a link: on the web, or to a page or section of the docs ([4bdc2fd8](https://github.com/dlh/vedi/commit/4bdc2fd8), [30966f8e](https://github.com/dlh/vedi/commit/30966f8e))
- `S` puts hints on links, and `Y` copies a link's address ([ab81634e](https://github.com/dlh/vedi/commit/ab81634e), [321abc78](https://github.com/dlh/vedi/commit/321abc78))
- `--docs` and `:docs` read vedi's docs, the changelog last ([1919e4b0](https://github.com/dlh/vedi/commit/1919e4b0), [57c68242](https://github.com/dlh/vedi/commit/57c68242), [7d5b797e](https://github.com/dlh/vedi/commit/7d5b797e))
- `&` filters the index ([d0844319](https://github.com/dlh/vedi/commit/d0844319))
- `--about` and `--docs` take a file, opened after ([73a1c2d6](https://github.com/dlh/vedi/commit/73a1c2d6))

Full diff: [v2.21.0...v2.22.0](https://github.com/dlh/vedi/compare/v2.21.0...v2.22.0)

## v2.21.0 - 2026-12-30

### Features

- `i` opens an index of the files and titles ([b5584c8f](https://github.com/dlh/vedi/commit/b5584c8f))
- `,` and `.` go to the previous and next file, past the titles ([9f662d3b](https://github.com/dlh/vedi/commit/9f662d3b))
- `[` and `]` are now `prev_section` and `next_section`, instead of `prev_file` and `next_file` ([9f662d3b](https://github.com/dlh/vedi/commit/9f662d3b))

### Fixes

- the menu's home screen has Index in place of Command… ([c77a6a7c](https://github.com/dlh/vedi/commit/c77a6a7c))

Full diff: [v2.20.2...v2.21.0](https://github.com/dlh/vedi/compare/v2.20.2...v2.21.0)

## v2.20.2 - 2026-12-30

### Fixes

- copy sends a carriage return as `^M` ([522a4655](https://github.com/dlh/vedi/commit/522a4655))
- a bidi control is drawn as its code point ([5a2a3a21](https://github.com/dlh/vedi/commit/5a2a3a21))
- `LESSSECURE` at any value is secure mode ([64efa29e](https://github.com/dlh/vedi/commit/64efa29e))
- secure mode passes over `TMPDIR` and a config that does not load, and completes no file names ([4db13e5f](https://github.com/dlh/vedi/commit/4db13e5f), [c48ae45c](https://github.com/dlh/vedi/commit/c48ae45c), [645c2a00](https://github.com/dlh/vedi/commit/645c2a00))
- `VEDI` that is not UTF-8 is an error ([60366f40](https://github.com/dlh/vedi/commit/60366f40))
- `:write!` keeps the replaced file's group ([43cf5096](https://github.com/dlh/vedi/commit/43cf5096))
- a relative `HOME` or XDG directory is ignored ([94ad1e6f](https://github.com/dlh/vedi/commit/94ad1e6f))
- no links are drawn on a legacy terminal ([25b6791e](https://github.com/dlh/vedi/commit/25b6791e))

### Performance

- a large text loads three to five times faster, on several threads ([293f7f24](https://github.com/dlh/vedi/commit/293f7f24), [1eacbf76](https://github.com/dlh/vedi/commit/1eacbf76))
- the first screen is drawn sooner, and a resize in a third of the time ([3425d7a6](https://github.com/dlh/vedi/commit/3425d7a6), [d113da4f](https://github.com/dlh/vedi/commit/d113da4f))
- paging through long lines holds less memory ([98b75261](https://github.com/dlh/vedi/commit/98b75261))
- a failed command's stderr is read back up to 64 KiB ([009eb208](https://github.com/dlh/vedi/commit/009eb208))
- the status line draws a long title faster ([0e92b15c](https://github.com/dlh/vedi/commit/0e92b15c))

Full diff: [v2.20.1...v2.20.2](https://github.com/dlh/vedi/compare/v2.20.1...v2.20.2)

## v2.20.1 - 2026-12-29

### Fixes

- `Ctrl+C` in the editor never quits vedi ([5ca46d86](https://github.com/dlh/vedi/commit/5ca46d86))
- `--version` under the name `less` leads with a less version ([2aa7a23b](https://github.com/dlh/vedi/commit/2aa7a23b))
- `--cursor-row` counts rows as the terminal wrapped them ([82a97ba7](https://github.com/dlh/vedi/commit/82a97ba7))
- `Ctrl+z` says when no shell would resume vedi ([d364b365](https://github.com/dlh/vedi/commit/d364b365))
- `theme vedi` gives vedi the website's colors ([8f7cee70](https://github.com/dlh/vedi/commit/8f7cee70))

### Performance

- a search with no match, a filter and ASCII lines take 5 to 14% less time ([c7846208](https://github.com/dlh/vedi/commit/c7846208))

Full diff: [v2.20.0...v2.20.1](https://github.com/dlh/vedi/compare/v2.20.0...v2.20.1)

## v2.20.0 - 2026-12-27

### Features

- `--less-flags` reads less's flags and `-P` prompt, `$LESS`, `$LESSOPEN`, `$LESSEDIT` and `$LESSHISTFILE` ([7eb144a0](https://github.com/dlh/vedi/commit/7eb144a0), [db372e54](https://github.com/dlh/vedi/commit/db372e54), [7baa87ee](https://github.com/dlh/vedi/commit/7baa87ee), [7b58d68d](https://github.com/dlh/vedi/commit/7b58d68d))
- backspace overstrike draws bold and underline ([9c463fa5](https://github.com/dlh/vedi/commit/9c463fa5))
- `pin_columns` holds columns in place while text scrolls sideways ([54ad28f9](https://github.com/dlh/vedi/commit/54ad28f9))
- `c` or a drag with Alt held selects a block of columns, which `P` pins ([7337089f](https://github.com/dlh/vedi/commit/7337089f), [ca909465](https://github.com/dlh/vedi/commit/ca909465))
- `status_format` lays out the status line's summary ([38256e8b](https://github.com/dlh/vedi/commit/38256e8b))
- `--secure` runs no command and writes no file ([387aa219](https://github.com/dlh/vedi/commit/387aa219))
- `:explain` says what the next key does ([da71c22f](https://github.com/dlh/vedi/commit/da71c22f))
- the terminal is told when vedi is reading, done or failed ([5d2d1952](https://github.com/dlh/vedi/commit/5d2d1952))
- `+?PATTERN` and `--search-backward` start on the last match ([bdac552f](https://github.com/dlh/vedi/commit/bdac552f))
- `--squeeze-blank-lines` shows each run of blank lines as one ([3d8f59de](https://github.com/dlh/vedi/commit/3d8f59de))
- `--page-quits-at-end` quits on a page down at the end ([f2e62f46](https://github.com/dlh/vedi/commit/f2e62f46))
- `jump_row` sets the row a match off the screen lands on ([5da62ce4](https://github.com/dlh/vedi/commit/5da62ce4))
- `tab_stops` sets the columns tabs stop at ([33f9a47b](https://github.com/dlh/vedi/commit/33f9a47b))
- `search_as_typed no` searches only at Enter ([f0dc6e12](https://github.com/dlh/vedi/commit/f0dc6e12))
- `bell yes` rings the terminal's bell on an error ([b11d27fa](https://github.com/dlh/vedi/commit/b11d27fa))
- the status line says `select` while motions extend the selection ([6c8ef932](https://github.com/dlh/vedi/commit/6c8ef932))

### Fixes

- help draws Shift as a glyph ([e681b0b9](https://github.com/dlh/vedi/commit/e681b0b9))

Full diff: [v2.19.0...v2.20.0](https://github.com/dlh/vedi/compare/v2.19.0...v2.20.0)

## v2.19.0 - 2026-12-24

### Breaking changes

- `open_cmd` gives its command the file on stdin and no longer appends the file's name; a command that needs the name takes `%s` ([9e395c9](https://github.com/dlh/vedi/commit/9e395c9))

### Features

- `open_cmd --highlight` only colors a file: a large one opens at once and its colors follow, and search and copy use the file's own text ([cfe9219](https://github.com/dlh/vedi/commit/cfe9219), [d03339d](https://github.com/dlh/vedi/commit/d03339d))
- `open_cmd --no-raw` keeps `O` from reading a file as it is ([48c815d](https://github.com/dlh/vedi/commit/48c815d))
- `--about` shows the about page without a file ([7f551b4](https://github.com/dlh/vedi/commit/7f551b4))

### Fixes

- an `open_cmd` reads a file named `host:x` as a local file ([74cfa3b](https://github.com/dlh/vedi/commit/74cfa3b))

Full diff: [v2.18.3...v2.19.0](https://github.com/dlh/vedi/compare/v2.18.3...v2.19.0)

## v2.18.3 - 2026-12-22

### Fixes

- keys work during a slow search ([528db69](https://github.com/dlh/vedi/commit/528db69))
- an open_cmd glob takes brace choices like `*.{tar,tgz}` ([c7bae27](https://github.com/dlh/vedi/commit/c7bae27))
- a reload during `+/` searches the new text from its start ([6df9c9a](https://github.com/dlh/vedi/commit/6df9c9a))
- `v` and quitting do not wait on a file replaced by a named pipe ([a9a50b7](https://github.com/dlh/vedi/commit/a9a50b7), [ac9594c](https://github.com/dlh/vedi/commit/ac9594c))
- a prompt line holding a line break is not saved to the history ([9d26b73](https://github.com/dlh/vedi/commit/9d26b73))

### Performance

- a slow input's first screen draws as it arrives ([45b488c](https://github.com/dlh/vedi/commit/45b488c))

Full diff: [v2.18.2...v2.18.3](https://github.com/dlh/vedi/compare/v2.18.2...v2.18.3)

## v2.18.2 - 2026-12-21

### Fixes

- a terminal whose locale is not UTF-8 gets ASCII alone; `utf8 yes` overrides the locale ([73dabfa](https://github.com/dlh/vedi/commit/73dabfa))
- `:write --raw` fails when the file changed since it was read ([a2d4724](https://github.com/dlh/vedi/commit/a2d4724))
- `:write` past a file-size limit is an error, not vedi's end ([6d680bc](https://github.com/dlh/vedi/commit/6d680bc))

### Performance

- typing at `/` and `&` no longer waits on a large text: matches are counted and listed between keys ([2649849](https://github.com/dlh/vedi/commit/2649849), [533e4bf](https://github.com/dlh/vedi/commit/533e4bf))
- `&` lists a large text several times faster, in far less memory ([b65551b](https://github.com/dlh/vedi/commit/b65551b), [2244d1d](https://github.com/dlh/vedi/commit/2244d1d), [73fd507](https://github.com/dlh/vedi/commit/73fd507), [085d9bb](https://github.com/dlh/vedi/commit/085d9bb), [04d078a](https://github.com/dlh/vedi/commit/04d078a))
- piped text takes less memory, and past 32 MiB is kept on disk ([1e30f2a](https://github.com/dlh/vedi/commit/1e30f2a), [b92c998](https://github.com/dlh/vedi/commit/b92c998))
- a large text loads faster ([dbd494c](https://github.com/dlh/vedi/commit/dbd494c))
- search is faster in large and colored text ([7f9cb71](https://github.com/dlh/vedi/commit/7f9cb71), [47c0246](https://github.com/dlh/vedi/commit/47c0246), [160562a](https://github.com/dlh/vedi/commit/160562a))

Full diff: [v2.18.1...v2.18.2](https://github.com/dlh/vedi/compare/v2.18.1...v2.18.2)

## v2.18.1 - 2026-12-19

### Fixes

- a right-click or a long press opens the menu ([10fa2ba](https://github.com/dlh/vedi/commit/10fa2ba), [f07a192](https://github.com/dlh/vedi/commit/f07a192))
- `Ctrl+n` and `Ctrl+p` move the menu's pointer ([5e213c0](https://github.com/dlh/vedi/commit/5e213c0))

Full diff: [v2.18.0...v2.18.1](https://github.com/dlh/vedi/compare/v2.18.0...v2.18.1)

## v2.18.0 - 2026-12-18

### Features

- Tab, `Alt+m`, `:menu` or a click on the status line opens the menu ([724e2f5](https://github.com/dlh/vedi/commit/724e2f5))
- `extend_selection` extends a selection without Shift ([b21c57b](https://github.com/dlh/vedi/commit/b21c57b))
- `Ctrl+q` quits from anywhere ([c288134](https://github.com/dlh/vedi/commit/c288134))
- a search prompt's modes are buttons: a click toggles one ([52d0f9d](https://github.com/dlh/vedi/commit/52d0f9d))

### Fixes

- stdin is never read through an open_cmd ([aac95f7](https://github.com/dlh/vedi/commit/aac95f7))
- `Shift+Tab` completes backward ([b282291](https://github.com/dlh/vedi/commit/b282291))

Full diff: [v2.17.1...v2.18.0](https://github.com/dlh/vedi/compare/v2.17.1...v2.18.0)

## v2.17.1 - 2026-12-16

### Fixes

- the selection keeps the text's colors ([ec469c3](https://github.com/dlh/vedi/commit/ec469c3))
- a search match shows in the selection ([ed2cd33](https://github.com/dlh/vedi/commit/ed2cd33))
- without `COLORTERM=truecolor`, themes and `#rrggbb` colors draw as the nearest of the 256 colors ([48e5a94](https://github.com/dlh/vedi/commit/48e5a94))

Full diff: [v2.17.0...v2.17.1](https://github.com/dlh/vedi/compare/v2.17.0...v2.17.1)

## v2.17.0 - 2026-12-15

### Breaking changes

- packages no longer install theme files: replace `include …/share/vedi/themes/NAME.conf` with `theme NAME` ([53ff3a4](https://github.com/dlh/vedi/commit/53ff3a4))

### Features

- themes and vim and emacs keys are built in: `theme nord`, `keys vim`; `:configs` lists them and previews each theme ([53ff3a4](https://github.com/dlh/vedi/commit/53ff3a4))
- the empty search prompt shows the keys that switch case, regex and negation ([d2290c6](https://github.com/dlh/vedi/commit/d2290c6))

### Fixes

- Left and Up leave a selection at its start, Right and Down at its end ([90ea51b](https://github.com/dlh/vedi/commit/90ea51b))
- the help hint in the status line no longer clips a wide key ([8b6009d](https://github.com/dlh/vedi/commit/8b6009d))

Full diff: [v2.16.3...v2.17.0](https://github.com/dlh/vedi/compare/v2.16.3...v2.17.0)

## v2.16.3 - 2026-12-13

### Fixes

- `Alt+w` switches wrapping between char and word ([c4472c0](https://github.com/dlh/vedi/commit/c4472c0))

Full diff: [v2.16.2...v2.16.3](https://github.com/dlh/vedi/compare/v2.16.2...v2.16.3)

## v2.16.2 - 2026-12-13

### Fixes

- the first `open_cmd` line that matches a file reads it, not the last; `O` steps through the others in config order ([446d738](https://github.com/dlh/vedi/commit/446d738))
- `Q` and `keep_view_on_quit` print without colors or links when stdout is a pipe; `color_on_quit always` keeps them ([6fca0e9](https://github.com/dlh/vedi/commit/6fca0e9))
- `\` toggles `edge_markers` ([421939e](https://github.com/dlh/vedi/commit/421939e))
- the about page underlines its link ([a6f03ca](https://github.com/dlh/vedi/commit/a6f03ca))

Full diff: [v2.16.1...v2.16.2](https://github.com/dlh/vedi/compare/v2.16.1...v2.16.2)

## v2.16.1 - 2026-12-12

### Performance

- search, match counts and negated search skip lines that cannot match ([88d9ba2](https://github.com/dlh/vedi/commit/88d9ba2), [d54d6ba](https://github.com/dlh/vedi/commit/d54d6ba), [c05693c](https://github.com/dlh/vedi/commit/c05693c), [d598ce0](https://github.com/dlh/vedi/commit/d598ce0), [2c815a6](https://github.com/dlh/vedi/commit/2c815a6))
- a key press with the cursor in a 1 MiB line takes 0.5 ms, not 13 ms ([3cfc26e](https://github.com/dlh/vedi/commit/3cfc26e), [863d3d1](https://github.com/dlh/vedi/commit/863d3d1))
- overlapping matches are found in linear time, not quadratic ([e9a4add](https://github.com/dlh/vedi/commit/e9a4add))
- `&` lists matching lines faster, most without decoding them ([4a49347](https://github.com/dlh/vedi/commit/4a49347), [7e4d17b](https://github.com/dlh/vedi/commit/7e4d17b))
- pinned lines, and a screen spanning two stored blocks, no longer slow every key ([79248d5](https://github.com/dlh/vedi/commit/79248d5))

### Other

- vedi is on crates.io: `cargo install --locked vedi` ([2ceb1fa](https://github.com/dlh/vedi/commit/2ceb1fa))

Full diff: [v2.16.0...v2.16.1](https://github.com/dlh/vedi/compare/v2.16.0...v2.16.1)

## v2.16.0 - 2026-12-12

### Features

- prompts keep their history across runs ([dcb125f](https://github.com/dlh/vedi/commit/dcb125f))
- `Q` quits and prints the selection, or with none the lines in view ([df3ea41](https://github.com/dlh/vedi/commit/df3ea41))
- `keep_view_on_quit` leaves the lines in view in the terminal after quitting ([90a2e5d](https://github.com/dlh/vedi/commit/90a2e5d))
- `:about` shows the changelog ([6be215f](https://github.com/dlh/vedi/commit/6be215f))

### Fixes

- `:edit`, `:suspend`, `:mark` and other key actions work as commands ([1233dea](https://github.com/dlh/vedi/commit/1233dea))
- help lists `m` `Backspace`, which clears a line's marks ([00ee12c](https://github.com/dlh/vedi/commit/00ee12c))

### Other

- `.deb` and `.rpm` packages ([1b7ce8d](https://github.com/dlh/vedi/commit/1b7ce8d))

Full diff: [v2.15.0...v2.16.0](https://github.com/dlh/vedi/compare/v2.15.0...v2.16.0)

## v2.15.0 - 2026-12-12

### Features

- `search_case` and `search_regex` set how a pattern is read; `Alt+c` and `Alt+r` switch them at the prompt ([98f73b7](https://github.com/dlh/vedi/commit/98f73b7), [f75d4bf](https://github.com/dlh/vedi/commit/f75d4bf))
- `search_negate`, or `Alt+n` at the prompt, searches or filters for lines without a match ([67ade27](https://github.com/dlh/vedi/commit/67ade27), [b81122b](https://github.com/dlh/vedi/commit/b81122b))
- default colors are mixed from the terminal's own ([747b437](https://github.com/dlh/vedi/commit/747b437))
- `v` edits the file at the cursor's line ([afa7f67](https://github.com/dlh/vedi/commit/afa7f67))
- `:about`, or `a` in help, shows the version and license ([cb87f29](https://github.com/dlh/vedi/commit/cb87f29), [7d1920b](https://github.com/dlh/vedi/commit/7d1920b))
- `map` binds a key in one view or prompt only, and can rebind the prompts' editing keys and the filter's `Enter` and `Esc` ([c56cf99](https://github.com/dlh/vedi/commit/c56cf99), [87666be](https://github.com/dlh/vedi/commit/87666be), [b5c5fb2](https://github.com/dlh/vedi/commit/b5c5fb2), [f3a18e0](https://github.com/dlh/vedi/commit/f3a18e0))
- `+/PATTERN` opens on the first match and `+&PATTERN` opens the filter; `--search-negate` takes the lines without a match ([90db714](https://github.com/dlh/vedi/commit/90db714), [9308259](https://github.com/dlh/vedi/commit/9308259))
- `clear_all_shortcuts` takes `map`'s flags, to clear one view's or prompt's bindings ([ca12f1a](https://github.com/dlh/vedi/commit/ca12f1a), [f6aad1d](https://github.com/dlh/vedi/commit/f6aad1d))

### Fixes

- the scrollbar's thumb covers the lines on screen ([19092d8](https://github.com/dlh/vedi/commit/19092d8))
- text that fits the screen still gets a scrollbar while a line is marked ([125071f](https://github.com/dlh/vedi/commit/125071f))

### Performance

- on macOS vedi starts faster and uses less memory while watching files ([8b8205a](https://github.com/dlh/vedi/commit/8b8205a))

Full diff: [v2.14.3...v2.15.0](https://github.com/dlh/vedi/compare/v2.14.3...v2.15.0)

## v2.14.3 - 2026-12-11

### Fixes

- `Ctrl+z` restores the terminal before suspending, so a vedi run by another program no longer leaves it raw ([4e055f5](https://github.com/dlh/vedi/commit/4e055f5))

Full diff: [v2.14.2...v2.14.3](https://github.com/dlh/vedi/compare/v2.14.2...v2.14.3)

## v2.14.2 - 2026-12-11

### Fixes

- `Ctrl+z` suspends vedi to the shell ([403933f](https://github.com/dlh/vedi/commit/403933f))
- SIGTSTP restores the terminal before vedi stops, and vedi redraws when continued ([ee7dcee](https://github.com/dlh/vedi/commit/ee7dcee))
- vedi started in the background waits, and draws once brought to the foreground ([05d6647](https://github.com/dlh/vedi/commit/05d6647))
- vedi quits when its terminal goes away ([93544e9](https://github.com/dlh/vedi/commit/93544e9))
- SIGQUIT restores the terminal and kills running `open_cmd` commands ([b116335](https://github.com/dlh/vedi/commit/b116335))
- `Ctrl+` keys work on layouts without Latin letters ([bfa9066](https://github.com/dlh/vedi/commit/bfa9066))
- keys work while `copy_and_quit` waits for the clipboard command ([1a3187d](https://github.com/dlh/vedi/commit/1a3187d))
- a file that changes while vedi starts is reloaded ([5218e35](https://github.com/dlh/vedi/commit/5218e35))
- `vedi -` with nothing piped in says there is no input ([4b51573](https://github.com/dlh/vedi/commit/4b51573))
- `Alt+v` and other `Alt+` or `Cmd+` page keys scroll at the prompts instead of typing a character ([349fd46](https://github.com/dlh/vedi/commit/349fd46))
- `Shift+Backspace` deletes at the prompts ([91abbcf](https://github.com/dlh/vedi/commit/91abbcf))
- `map Cmd+Shift+<` and `Cmd+Shift+?` match the keys terminals send, which arrive without Shift ([e0588b8](https://github.com/dlh/vedi/commit/e0588b8))
- `:write!` writes to a FIFO or a device instead of replacing it ([d131b1f](https://github.com/dlh/vedi/commit/d131b1f))
- `:write!` replaces a file whose name is at the length limit ([4f8db08](https://github.com/dlh/vedi/commit/4f8db08))
- `:write!` works when a failed write left its temporary file behind ([061b1f8](https://github.com/dlh/vedi/commit/061b1f8))
- with the cursor on a pinned line, `z` scrolls to where the line sits in the text ([eb35833](https://github.com/dlh/vedi/commit/eb35833))
- a huge `--scrolled-by` count no longer hangs at startup ([a8bd87e](https://github.com/dlh/vedi/commit/a8bd87e))
- `--cursor-row` on the blank row below the text puts the cursor there, not on the last line's start ([1173667](https://github.com/dlh/vedi/commit/1173667))
- an escape sequence cut short by ESC, CAN or SUB ends where a terminal would end it ([7383e9f](https://github.com/dlh/vedi/commit/7383e9f))
- cursor forward and repeat escapes add at most 4096 characters per line, so one line can no longer fill memory ([9fceb35](https://github.com/dlh/vedi/commit/9fceb35))
- a lowercase search for a word ending in ς finds it in capitals ([41dffb8](https://github.com/dlh/vedi/commit/41dffb8))
- after a cursor forward escape, `-F` no longer reopens a hyperlink it had left out ([7a66b60](https://github.com/dlh/vedi/commit/7a66b60))
- a cursor or selection start on the row below the text moves onto the next line that arrives ([702d3ae](https://github.com/dlh/vedi/commit/702d3ae))
- the cursor at a line's end stays visible when a resize removes the edge markers ([de26778](https://github.com/dlh/vedi/commit/de26778))
- with `edge_markers` and wrap off, the cursor shows on a character too wide to fit between the markers ([77dd92e](https://github.com/dlh/vedi/commit/77dd92e))

Full diff: [v2.14.1...v2.14.2](https://github.com/dlh/vedi/compare/v2.14.1...v2.14.2)

## v2.14.1 - 2026-12-09

### Fixes

- the scrollbar shows the selection ([e4cb1a1](https://github.com/dlh/vedi/commit/e4cb1a1))
- `Esc` clears the search highlight in help ([2c0a4c1](https://github.com/dlh/vedi/commit/2c0a4c1))

Full diff: [v2.14.0...v2.14.1](https://github.com/dlh/vedi/compare/v2.14.0...v2.14.1)

## v2.14.0 - 2026-12-08

### Breaking changes

- `set_mark` is renamed `toggle_selection`; a config that binds it needs the new name ([c3bfd30](https://github.com/dlh/vedi/commit/c3bfd30))

### Features

- `m` and a letter marks a place, and `'` and the letter goes back to it; `m` `Enter` takes the first free letter; marks work in the `&` list too ([f52765e](https://github.com/dlh/vedi/commit/f52765e), [77d1452](https://github.com/dlh/vedi/commit/77d1452), [e171fe8](https://github.com/dlh/vedi/commit/e171fe8), [e3c3dce](https://github.com/dlh/vedi/commit/e3c3dce))
- a scrollbar shows the cursor, search matches and marks ([bd7c10e](https://github.com/dlh/vedi/commit/bd7c10e), [cc15eb2](https://github.com/dlh/vedi/commit/cc15eb2), [35d4629](https://github.com/dlh/vedi/commit/35d4629), [211ed00](https://github.com/dlh/vedi/commit/211ed00))
- `'[` and `']` go to the previous and next mark ([f60590b](https://github.com/dlh/vedi/commit/f60590b))
- `:goto` takes a mark ([aa0a130](https://github.com/dlh/vedi/commit/aa0a130))
- `z` scrolls back to the cursor ([cef0a85](https://github.com/dlh/vedi/commit/cef0a85))
- `:goto` centers a line that was off screen ([8e51544](https://github.com/dlh/vedi/commit/8e51544))
- `color help_key` sets the color of the keys on the help screen ([e786f9d](https://github.com/dlh/vedi/commit/e786f9d))

### Fixes

- pinned lines stay with their file when a reload changes the length of a file above ([7f42c75](https://github.com/dlh/vedi/commit/7f42c75))
- `Esc` at `/` returns the cursor and view to their own file after a reload changed a file above ([9251b71](https://github.com/dlh/vedi/commit/9251b71))
- the pointed line in the `&` list keeps its text colors on the selection background, no longer striped ([f870ca4](https://github.com/dlh/vedi/commit/f870ca4))
- with `status_line no`, only a mouse copy's message is drawn over the text; a later message no longer is ([8faa077](https://github.com/dlh/vedi/commit/8faa077))

Full diff: [v2.13.1...v2.14.0](https://github.com/dlh/vedi/compare/v2.13.1...v2.14.0)

## v2.13.1 - 2026-12-04

### Fixes

- a directory among the files is skipped ([de5280c](https://github.com/dlh/vedi/commit/de5280c))
- `Esc` keeps a scroll made at the `/`, `?` and `&` prompts ([fa43ab1](https://github.com/dlh/vedi/commit/fa43ab1))
- a mouse copy shows its message even with `status_line no` ([e9c7321](https://github.com/dlh/vedi/commit/e9c7321))

Full diff: [v2.13.0...v2.13.1](https://github.com/dlh/vedi/compare/v2.13.0...v2.13.1)

## v2.13.0 - 2026-12-03

### Features

- `F` goes to the end and follows new lines as they arrive ([3b26178](https://github.com/dlh/vedi/commit/3b26178))
- `P` pins the line or selection to the top ([307f309](https://github.com/dlh/vedi/commit/307f309))
- `:50%`, `:goto 50%` and `+50%` go to a line by percent ([8341879](https://github.com/dlh/vedi/commit/8341879))

### Fixes

- a failed command's error shows on the status line without its escape sequences ([b71a4ec](https://github.com/dlh/vedi/commit/b71a4ec))
- page keys scroll the text at the `/`, `?` and `:` prompts ([bf279c6](https://github.com/dlh/vedi/commit/bf279c6))
- the wheel scrolls at the `/` and `:` prompts ([2a1ed39](https://github.com/dlh/vedi/commit/2a1ed39))

Full diff: [v2.12.0...v2.13.0](https://github.com/dlh/vedi/compare/v2.12.0...v2.13.0)

## v2.12.0 - 2026-11-28

### Features

- scrolling down stops with the last line at the bottom; `scroll_past_end yes` lets it go on ([1fb6667](https://github.com/dlh/vedi/commit/1fb6667))
- `Shift+Space` pages up ([1bd920f](https://github.com/dlh/vedi/commit/1bd920f))

### Fixes

- a broken escape sequence or UTF-8 character from the terminal no longer delays the keys after it ([c3fde3f](https://github.com/dlh/vedi/commit/c3fde3f))

Full diff: [v2.11.1...v2.12.0](https://github.com/dlh/vedi/compare/v2.11.1...v2.12.0)

## v2.11.1 - 2026-11-28

### Fixes

- modified keys work in Terminal.app, urxvt and older Konsole ([6da4886](https://github.com/dlh/vedi/commit/6da4886))
- `Alt+` keys work in kitty-protocol terminals without Option as Alt ([650b0bd](https://github.com/dlh/vedi/commit/650b0bd))
- `Alt+<` and `Alt+>` go to the start and end of the text ([6dbd394](https://github.com/dlh/vedi/commit/6dbd394))
- F keys and media keys can be bound ([52166a5](https://github.com/dlh/vedi/commit/52166a5))

Full diff: [v2.11.0...v2.11.1](https://github.com/dlh/vedi/compare/v2.11.0...v2.11.1)

## v2.11.0 - 2026-11-27

### Features

- `line_numbers` numbers the lines; `#` toggles it ([05d18b0](https://github.com/dlh/vedi/commit/05d18b0))

### Fixes

- `&` shows file separators in its list ([e7e6a58](https://github.com/dlh/vedi/commit/e7e6a58))
- a combining mark after a tab split at the row's end stays on the tab's row ([3d8c71a](https://github.com/dlh/vedi/commit/3d8c71a))

Full diff: [v2.10.2...v2.11.0](https://github.com/dlh/vedi/compare/v2.10.2...v2.11.0)

## v2.10.2 - 2026-11-23

### Fixes

- a cursor forward escape draws as spaces and a repeat escape as the repeated character, so captured screens keep their spacing ([0108b82](https://github.com/dlh/vedi/commit/0108b82))

Full diff: [v2.10.1...v2.10.2](https://github.com/dlh/vedi/compare/v2.10.1...v2.10.2)

## v2.10.1 - 2026-11-23

### Fixes

- `:write!` creates its temporary file with the old file's permissions, so no other user can open it in between ([fa8e621](https://github.com/dlh/vedi/commit/fa8e621))
- a reload refuses a file swapped for a FIFO or device ([9e18a25](https://github.com/dlh/vedi/commit/9e18a25))
- SIGHUP, SIGINT or SIGTERM restores the terminal and kills vedi's running commands ([978d033](https://github.com/dlh/vedi/commit/978d033))
- the cursor keeps its place when a file is truncated and written again ([4c9f4a9](https://github.com/dlh/vedi/commit/4c9f4a9))

Full diff: [v2.10.0...v2.10.1](https://github.com/dlh/vedi/compare/v2.10.0...v2.10.1)

## v2.10.0 - 2026-11-21

### Features

- `color` sets the style of each element, and `include` reads a theme file ([9c3c42d](https://github.com/dlh/vedi/commit/9c3c42d))
- `Alt+Up` and `Alt+Down` move by paragraph ([930ed84](https://github.com/dlh/vedi/commit/930ed84))
- a `~` starts each row below the text ([b8c2ee0](https://github.com/dlh/vedi/commit/b8c2ee0))

### Fixes

- a file separator stops at `wrap_width` ([20c43d6](https://github.com/dlh/vedi/commit/20c43d6))

Full diff: [v2.9.0...v2.10.0](https://github.com/dlh/vedi/compare/v2.9.0...v2.10.0)

## v2.9.0 - 2026-11-21

### Features

- `O` reads a file through each `open_cmd` line that matches it in turn, then as it is ([d211771](https://github.com/dlh/vedi/commit/d211771))
- a file matched by an `open_cmd --no-fallback` line skips the fallback commands ([7d76833](https://github.com/dlh/vedi/commit/7d76833))
- `Cmd+` keys are bound on every OS ([fee2603](https://github.com/dlh/vedi/commit/fee2603))
- `hint_order bottom_up` numbers hints from the bottom ([1e15586](https://github.com/dlh/vedi/commit/1e15586))

Full diff: [v2.8.0...v2.9.0](https://github.com/dlh/vedi/compare/v2.8.0...v2.9.0)

## v2.8.0 - 2026-11-17

### Features

- `s` labels each match or line on screen; typing a label goes to it ([d8210ca](https://github.com/dlh/vedi/commit/d8210ca))

### Fixes

- `&` highlights no line until a query is typed or the pointer moves ([b1d1c44](https://github.com/dlh/vedi/commit/b1d1c44))

Full diff: [v2.7.0...v2.8.0](https://github.com/dlh/vedi/compare/v2.7.0...v2.8.0)

## v2.7.0 - 2026-11-08

### Features

- `wrap_width` wraps rows at a set width when the screen is wider ([5d52861](https://github.com/dlh/vedi/commit/5d52861))
- `:cycle` steps a setting through given values ([4f8cd0c](https://github.com/dlh/vedi/commit/4f8cd0c))
- `:write` saves plain text; `--color` keeps colors and links, `--raw` the input as it came ([18abe2d](https://github.com/dlh/vedi/commit/18abe2d))
- `Tab` completes `:write`'s file name ([b220252](https://github.com/dlh/vedi/commit/b220252))

### Fixes

- a double-click selects a path or dotted name as one word ([b5646a4](https://github.com/dlh/vedi/commit/b5646a4))

Full diff: [v2.6.1...v2.7.0](https://github.com/dlh/vedi/compare/v2.6.1...v2.7.0)

## v2.6.1 - 2026-11-06

### Fixes

- a message shows after the summary on the status line, colored by success or failure ([6d66e3b](https://github.com/dlh/vedi/commit/6d66e3b))

Full diff: [v2.6.0...v2.6.1](https://github.com/dlh/vedi/compare/v2.6.0...v2.6.1)

## v2.6.0 - 2026-11-02

### Features

- `/` and `?` search as the line is typed ([59379d2](https://github.com/dlh/vedi/commit/59379d2))
- a mouse selection is copied on release; `copy_on_select no` turns it off ([53d07cc](https://github.com/dlh/vedi/commit/53d07cc))
- the status line counts the matches ([2d88647](https://github.com/dlh/vedi/commit/2d88647))
- `&` starts with the search pattern ([2efb33f](https://github.com/dlh/vedi/commit/2efb33f))
- `Enter` moves down a line ([01904ee](https://github.com/dlh/vedi/commit/01904ee))

### Fixes

- `:write` follows a symlink you own and refuses another user's ([e66cd7c](https://github.com/dlh/vedi/commit/e66cd7c))
- `M` goes to the middle of the text when it ends above the bottom of the screen ([a3e6d35](https://github.com/dlh/vedi/commit/a3e6d35))
- a copy within a line reports characters, as in `copied 5 chars` ([0cdf852](https://github.com/dlh/vedi/commit/0cdf852))

Full diff: [v2.5.5...v2.6.0](https://github.com/dlh/vedi/compare/v2.5.5...v2.6.0)

## v2.5.5 - 2026-10-31

### Fixes

- a drag selects through the cell under the pointer and hides the cursor until release ([e9d9ed7](https://github.com/dlh/vedi/commit/e9d9ed7))

Full diff: [v2.5.4...v2.5.5](https://github.com/dlh/vedi/compare/v2.5.4...v2.5.5)

## v2.5.4 - 2026-10-30

### Fixes

- `:write!` can no longer pass the replaced file's permissions to a symlink swapped in for its temporary file ([a897e30](https://github.com/dlh/vedi/commit/a897e30))

Full diff: [v2.5.3...v2.5.4](https://github.com/dlh/vedi/compare/v2.5.3...v2.5.4)

## v2.5.3 - 2026-10-28

### Fixes

- `:write` of a selection includes its last newline, as a copy does ([8fb27af](https://github.com/dlh/vedi/commit/8fb27af))

Full diff: [v2.5.2...v2.5.3](https://github.com/dlh/vedi/compare/v2.5.2...v2.5.3)

## v2.5.2 - 2026-10-28

### Fixes

- `G` goes to the end of the text, past a trailing newline ([db539e9](https://github.com/dlh/vedi/commit/db539e9))

Full diff: [v2.5.1...v2.5.2](https://github.com/dlh/vedi/compare/v2.5.1...v2.5.2)

## v2.5.1 - 2026-10-28

### Fixes

- `Ctrl+Home` and `Ctrl+End` go to the first and last line ([2337392](https://github.com/dlh/vedi/commit/2337392))

Full diff: [v2.5.0...v2.5.1](https://github.com/dlh/vedi/compare/v2.5.0...v2.5.1)

## v2.5.0 - 2026-10-25

### Features

- `&` lists the lines that match, to copy or to go to one ([327d7a4](https://github.com/dlh/vedi/commit/327d7a4))

Full diff: [v2.4.1...v2.5.0](https://github.com/dlh/vedi/compare/v2.4.1...v2.5.0)

## v2.4.1 - 2026-10-23

### Other

- a man page, `man vedi` ([943a678](https://github.com/dlh/vedi/commit/943a678))
- AUR packages, `vedi` and `vedi-bin` ([6a50c69](https://github.com/dlh/vedi/commit/6a50c69))

Full diff: [v2.4.0...v2.4.1](https://github.com/dlh/vedi/compare/v2.4.0...v2.4.1)

## v2.4.0 - 2026-10-22

### Features

- the prompt has a cursor, and `Alt+Backspace` deletes a word ([6c113d3](https://github.com/dlh/vedi/commit/6c113d3))

### Fixes

- the row naming each file is bold inside a heavy rule, easier to spot ([e1a848d](https://github.com/dlh/vedi/commit/e1a848d))
- `G` lands on the last row of a wrapped last line ([018d786](https://github.com/dlh/vedi/commit/018d786))
- `:write` expands a leading `~` to the home directory ([cd38a77](https://github.com/dlh/vedi/commit/cd38a77))

Full diff: [v2.3.0...v2.4.0](https://github.com/dlh/vedi/compare/v2.3.0...v2.4.0)

## v2.3.0 - 2026-10-21

### Features

- `:write` writes the text, or the selection, to a file ([b30e809](https://github.com/dlh/vedi/commit/b30e809))

### Fixes

- a C1 control in a name or title cannot reach the terminal ([bce6ee9](https://github.com/dlh/vedi/commit/bce6ee9))
- a file name starting with `-` cannot be an option to `open_cmd` ([0529f38](https://github.com/dlh/vedi/commit/0529f38))
- pasted text goes into an open prompt and is otherwise ignored, never run as keys ([cec754d](https://github.com/dlh/vedi/commit/cec754d))
- a slow clipboard command no longer blocks vedi ([09968de](https://github.com/dlh/vedi/commit/09968de))
- startup errors show control characters in a file name as `\xNN` ([9282820](https://github.com/dlh/vedi/commit/9282820))
- `tab_width` and `one_page_rows_below` refuse a value too large to lay out ([bc58303](https://github.com/dlh/vedi/commit/bc58303))

### Performance

- drawing is cheaper with the cursor on the top row, as after a search ([3052e19](https://github.com/dlh/vedi/commit/3052e19))

Full diff: [v2.2.1...v2.3.0](https://github.com/dlh/vedi/compare/v2.2.1...v2.3.0)

## v2.2.1 - 2026-10-19

### Fixes

- C1 controls, which could clear the screen or write the clipboard, and non-SGR `m` sequences are dropped while paging ([97bb89d](https://github.com/dlh/vedi/commit/97bb89d))

Full diff: [v2.2.0...v2.2.1](https://github.com/dlh/vedi/compare/v2.2.0...v2.2.1)

## v2.2.0 - 2026-10-17

### Features

- `T`, `M` and `B` put the cursor on the top, middle and bottom row ([6c7043e](https://github.com/dlh/vedi/commit/6c7043e))
- `0` and `$` go to the start and end of the line ([595e3a2](https://github.com/dlh/vedi/commit/595e3a2))
- an unbound key says so on the status line ([2193cb5](https://github.com/dlh/vedi/commit/2193cb5))

### Fixes

- the page keys and the wheel scroll the view and leave the cursor where it is ([7b24ce3](https://github.com/dlh/vedi/commit/7b24ce3))
- a view scrolled away from the cursor returns to it only when the cursor moves ([7615b7c](https://github.com/dlh/vedi/commit/7615b7c))
- the completion list scrolls to keep the filled-in match visible ([9d1f6a9](https://github.com/dlh/vedi/commit/9d1f6a9))

### Performance

- several files start being watched in a quarter second on macOS, not a second ([2b74434](https://github.com/dlh/vedi/commit/2b74434))

Full diff: [v2.1.0...v2.2.0](https://github.com/dlh/vedi/compare/v2.1.0...v2.2.0)

## v2.1.0 - 2026-10-16

### Features

- `Tab` fills in the first match when the matches have no longer common prefix ([f63fac9](https://github.com/dlh/vedi/commit/f63fac9))
- `Tab` after a setting's name offers the value after the current one ([183f5a5](https://github.com/dlh/vedi/commit/183f5a5))
- a long file name on the status line is shortened in the middle, keeping its first directory and its end ([1d6c0f1](https://github.com/dlh/vedi/commit/1d6c0f1))

### Fixes

- `Tab` after a recalled command completes its last word ([659b31a](https://github.com/dlh/vedi/commit/659b31a))

Full diff: [v2.0.0...v2.1.0](https://github.com/dlh/vedi/compare/v2.0.0...v2.1.0)

## v2.0.0 - 2026-10-12

### Breaking changes

- vedi is written in Rust: `go install` no longer builds it; use brew, a release archive or `cargo install --git` ([1be531b](https://github.com/dlh/vedi/commit/1be531b))

### Features

- `O` toggles reading through `open_cmd` ([b0db6d9](https://github.com/dlh/vedi/commit/b0db6d9))

### Fixes

- a reload keeps the cursor and selection in their file when a file above shrinks ([46f7854](https://github.com/dlh/vedi/commit/46f7854))

### Performance

- piped input takes a fifth less memory ([d0e3f53](https://github.com/dlh/vedi/commit/d0e3f53))
- a search miss is up to 14% faster ([e585717](https://github.com/dlh/vedi/commit/e585717))
- input that arrives a line at a time is read with less work ([d644742](https://github.com/dlh/vedi/commit/d644742))
- `-F` no longer wakes every 50 ms while waiting for input ([ee58ee8](https://github.com/dlh/vedi/commit/ee58ee8))
- drawing a frame no longer allocates memory per row ([1288962](https://github.com/dlh/vedi/commit/1288962), [6df116f](https://github.com/dlh/vedi/commit/6df116f))

Full diff: [v1.12.0...v2.0.0](https://github.com/dlh/vedi/compare/v1.12.0...v2.0.0)

## v1.12.0 - 2026-10-08

### Features

- `open_cmd` picks the command by file name ([866058f](https://github.com/dlh/vedi/commit/866058f))

Full diff: [v1.11.0...v1.12.0](https://github.com/dlh/vedi/compare/v1.11.0...v1.12.0)

## v1.11.0 - 2026-10-04

### Features

- `view_style plain` draws the text without its colors ([1b395be](https://github.com/dlh/vedi/commit/1b395be))
- `view_style raw` shows the escapes as text ([b82c99f](https://github.com/dlh/vedi/commit/b82c99f))
- `status_line no` hides the status line ([3ea45ed](https://github.com/dlh/vedi/commit/3ea45ed))
- `:help`, `:reload` and `:quit` are commands ([907f39f](https://github.com/dlh/vedi/commit/907f39f))

Full diff: [v1.10.0...v1.11.0](https://github.com/dlh/vedi/compare/v1.10.0...v1.11.0)

## v1.10.0 - 2026-10-04

### Features

- `--completion` prints a completion script for bash, zsh or fish ([b932057](https://github.com/dlh/vedi/commit/b932057))
- the match the cursor is in is drawn in white on magenta ([cf1397e](https://github.com/dlh/vedi/commit/cf1397e))
- `one_page_rows_below` sets the rows `-F` leaves below the text ([1b7ce2f](https://github.com/dlh/vedi/commit/1b7ce2f))

Full diff: [v1.9.0...v1.10.0](https://github.com/dlh/vedi/compare/v1.9.0...v1.10.0)

## v1.9.0 - 2026-10-04

### Features

- `[` and `]` stop at lines that set a window title ([a3c08fb](https://github.com/dlh/vedi/commit/a3c08fb))

### Fixes

- `-F` prints the text with its colors and links, and drops every other escape sequence ([2599e12](https://github.com/dlh/vedi/commit/2599e12))

### Performance

- search skips blocks whose bytes rule out a match ([d730b50](https://github.com/dlh/vedi/commit/d730b50))

Full diff: [v1.8.0...v1.9.0](https://github.com/dlh/vedi/compare/v1.8.0...v1.9.0)

## v1.8.0 - 2026-10-03

### Breaking changes

- `--nowrap` is renamed `--no-wrap`, like the other `--no-` flags ([5e9b6b8](https://github.com/dlh/vedi/commit/5e9b6b8))

### Features

- `open_cmd` reads each input through a command ([6945e85](https://github.com/dlh/vedi/commit/6945e85))
- with several inputs, a row names each one and lines are numbered within each ([d129c93](https://github.com/dlh/vedi/commit/d129c93))
- `[` and `]` move between inputs ([e095dca](https://github.com/dlh/vedi/commit/e095dca))
- the status line names the input under the cursor ([6d78fde](https://github.com/dlh/vedi/commit/6d78fde))
- the search keys search the help screen ([c975778](https://github.com/dlh/vedi/commit/c975778))

### Fixes

- a file without a final newline no longer runs into the next file's first line ([5fff60c](https://github.com/dlh/vedi/commit/5fff60c))
- `open_cmd` reads files only; what is piped in is read as it is ([17298f0](https://github.com/dlh/vedi/commit/17298f0))
- `--no-quit-if-one-page` turns off `-F` ([40fa0d8](https://github.com/dlh/vedi/commit/40fa0d8))
- `--no-open-cmd` and `--no-clipboard-cmd` turn the commands off ([d00798a](https://github.com/dlh/vedi/commit/d00798a))

Full diff: [v1.7.0...v1.8.0](https://github.com/dlh/vedi/compare/v1.7.0...v1.8.0)

## v1.7.0 - 2026-10-02

### Features

- the `:` prompt takes commands ([fd63dae](https://github.com/dlh/vedi/commit/fd63dae))
- `Tab` completes at the `:` prompt ([e05c613](https://github.com/dlh/vedi/commit/e05c613))
- `Up` and `Down` recall earlier commands ([88b3f0c](https://github.com/dlh/vedi/commit/88b3f0c))
- `VEDI` holds flags for every run ([4795f47](https://github.com/dlh/vedi/commit/4795f47))
- `wrap_style word` wraps rows at words ([272ce82](https://github.com/dlh/vedi/commit/272ce82))
- `Shift+click` extends the selection ([3bd0684](https://github.com/dlh/vedi/commit/3bd0684))
- edge markers mark wrapped rows ([c9b517c](https://github.com/dlh/vedi/commit/c9b517c))
- `:cycle` steps a setting to its next value ([2aa7513](https://github.com/dlh/vedi/commit/2aa7513))
- `:auto_reload` turns reloading on or off for the run ([5ce13a9](https://github.com/dlh/vedi/commit/5ce13a9))
- `Ctrl+g` and `Ctrl+c` cancel the prompts ([2ff05ac](https://github.com/dlh/vedi/commit/2ff05ac))

### Fixes

- a search match off the screen lands on the top row ([9e05997](https://github.com/dlh/vedi/commit/9e05997))
- a view scrolled sideways stays put as input arrives ([26e9d85](https://github.com/dlh/vedi/commit/26e9d85))
- turning `auto_reload` off cancels a reload already queued ([9644a40](https://github.com/dlh/vedi/commit/9644a40))
- `Enter` on a command in the completion list fills it in with a space after it ([6921483](https://github.com/dlh/vedi/commit/6921483))
- with `wrap_style word`, the status line says word wrap, not word ([fc783dd](https://github.com/dlh/vedi/commit/fc783dd))

Full diff: [v1.6.2...v1.7.0](https://github.com/dlh/vedi/compare/v1.6.2...v1.7.0)

## v1.6.2 - 2026-10-01

### Fixes

- a keycap emoji is two cells wide ([547d51e](https://github.com/dlh/vedi/commit/547d51e))

### Performance

- an unchanged cell is not drawn again ([9584844](https://github.com/dlh/vedi/commit/9584844))

Full diff: [v1.6.1...v1.6.2](https://github.com/dlh/vedi/compare/v1.6.1...v1.6.2)

## v1.6.1 - 2026-09-30

### Fixes

- an emoji sequence is one character ([72b51c0](https://github.com/dlh/vedi/commit/72b51c0))
- a match or cursor on a combining mark is drawn on its letter ([32a3d71](https://github.com/dlh/vedi/commit/32a3d71))

### Performance

- accented, CJK and emoji text draws with fewer allocations ([0af8953](https://github.com/dlh/vedi/commit/0af8953))

Full diff: [v1.6.0...v1.6.1](https://github.com/dlh/vedi/compare/v1.6.0...v1.6.1)

## v1.6.0 - 2026-09-29

### Features

- with wrap off, `edge_markers` marks lines that run past either edge ([eb02c01](https://github.com/dlh/vedi/commit/eb02c01))

### Fixes

- `-F` decides before the screen opens, so short text never flashes through it ([e845101](https://github.com/dlh/vedi/commit/e845101))

Full diff: [v1.5.1...v1.6.0](https://github.com/dlh/vedi/compare/v1.5.1...v1.6.0)

## v1.5.1 - 2026-09-26

### Fixes

- a sideways wheel, or the wheel with Shift, scrolls sideways ([f1fbb9e](https://github.com/dlh/vedi/commit/f1fbb9e))

Full diff: [v1.5.0...v1.5.1](https://github.com/dlh/vedi/compare/v1.5.0...v1.5.1)

## v1.5.0 - 2026-09-26

### Features

- `map` lines in the config file rebind any key; `--config` reads another file ([552baf6](https://github.com/dlh/vedi/commit/552baf6))
- a file that changes on disk reloads, and `R` reloads ([7cb7cc9](https://github.com/dlh/vedi/commit/7cb7cc9))
- `--no-auto-reload` and `auto_reload no` turn off automatic reloading; `R` still reloads ([65fa34f](https://github.com/dlh/vedi/commit/65fa34f))
- `set_mark` starts a selection that motions extend ([a3190a0](https://github.com/dlh/vedi/commit/a3190a0))
- `J` and `K` extend the selection by a line ([b2935e3](https://github.com/dlh/vedi/commit/b2935e3))
- help is laid out like less's, and scrolls ([dd1b78c](https://github.com/dlh/vedi/commit/dd1b78c))
- help lists the keys bound to each action ([f3db5a6](https://github.com/dlh/vedi/commit/f3db5a6))
- `Cmd+` keys are bound on macOS ([dcf7782](https://github.com/dlh/vedi/commit/dcf7782))
- `clear_all_shortcuts` starts the bindings from nothing ([5e9e4aa](https://github.com/dlh/vedi/commit/5e9e4aa))
- `wrap no` and `clipboard_cmd` in the config, `--wrap` for one run ([2171734](https://github.com/dlh/vedi/commit/2171734))
- `tab_width` in the config, `--tab-width` for one run ([69bc7f7](https://github.com/dlh/vedi/commit/69bc7f7))

### Fixes

- `clear_all_shortcuts` alone leaves no bindings, not the defaults ([ae3396a](https://github.com/dlh/vedi/commit/ae3396a))
- with a selection started, `Down` on the last line extends it to the end of the text, and `Up` on the first to the start ([2471627](https://github.com/dlh/vedi/commit/2471627))
- `-F` measures tabs at the terminal's stops, not `tab_width` ([ba7758a](https://github.com/dlh/vedi/commit/ba7758a))
- a reload no longer scrolls the help screen back to the top ([0cd13b7](https://github.com/dlh/vedi/commit/0cd13b7))

Full diff: [v1.4.0...v1.5.0](https://github.com/dlh/vedi/compare/v1.4.0...v1.5.0)

## v1.4.0 - 2026-09-21

### Features

- triple-click selects the line ([bbe9465](https://github.com/dlh/vedi/commit/bbe9465))

### Fixes

- any up or down motion at the first or last line extends the selection to the start or end of the text ([c4ea598](https://github.com/dlh/vedi/commit/c4ea598))

### Performance

- a million lines' index takes 12 MB, not 48, and a search is twice as fast ([0019879](https://github.com/dlh/vedi/commit/0019879))

Full diff: [v1.3.0...v1.4.0](https://github.com/dlh/vedi/compare/v1.3.0...v1.4.0)

## v1.3.0 - 2026-09-20

### Performance

- files are paged from disk, so memory holds only their index ([3baa36c](https://github.com/dlh/vedi/commit/3baa36c))
- input takes a twelfth of the memory: lines are decoded only when needed ([389964c](https://github.com/dlh/vedi/commit/389964c))
- the first screen of a large input draws while it is indexed, in 5 ms, not 18 ([2c322de](https://github.com/dlh/vedi/commit/2c322de))

Full diff: [v1.2.0...v1.3.0](https://github.com/dlh/vedi/compare/v1.2.0...v1.3.0)

## v1.2.0 - 2026-09-20

### Features

- OSC 8 hyperlinks stay clickable ([0e6c3cf](https://github.com/dlh/vedi/commit/0e6c3cf))
- searches are kept in a history ([57c8508](https://github.com/dlh/vedi/commit/57c8508))
- an empty search repeats the last one ([4d24ede](https://github.com/dlh/vedi/commit/4d24ede))
- dragging to an edge scrolls ([5bba632](https://github.com/dlh/vedi/commit/5bba632))

Full diff: [v1.1.0...v1.2.0](https://github.com/dlh/vedi/compare/v1.1.0...v1.2.0)

## v1.1.0 - 2026-09-20

### Features

- less's keys work: `j` `k` `f` `d` `u` `<` `>` `Ctrl+f` `Ctrl+b` `Ctrl+d` `Ctrl+u` `Alt+v`; `?` searches backward and `h` opens help ([bc01834](https://github.com/dlh/vedi/commit/bc01834))
- `-F` quits and prints the text if it fits the screen ([30f1238](https://github.com/dlh/vedi/commit/30f1238))
- search matches are black on bright yellow ([f845432](https://github.com/dlh/vedi/commit/f845432))

### Fixes

- Terminal.app support ([e88ef47](https://github.com/dlh/vedi/commit/e88ef47))

Full diff: [v1.0.0...v1.1.0](https://github.com/dlh/vedi/compare/v1.0.0...v1.1.0)

## v1.0.0 - 2026-09-20

First release.
