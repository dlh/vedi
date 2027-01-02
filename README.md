# vedi

A fast pager for reading, selecting and copying text, with the keyboard or
mouse.

<a href="https://vedi.dlh.dev/"><img src="/docs/media/social/preview.png"
  width="720" alt="vedi showing a diff, with one line selected and copied"></a>

See vedi in action, and try it in your browser, at
[vedi.dlh.dev](https://vedi.dlh.dev/).

## Features

**Select and copy**

- **[Select and copy](/docs/usage.md#selecting-and-copying).** `Shift` with the
  arrows selects, and `Ctrl+c` or `Cmd+c` copies; the mouse does both too.
- **[Clipboard](/docs/terminals.md#clipboard).** vedi copies through your
  terminal with OSC 52, so it works over SSH with no clipboard tool.
- **[Blocks](/docs/usage.md#blocks).** `c` or `Alt+drag` selects a block of
  columns, such as one column of a table.

**Search and navigate**

- **[Search](/docs/search.md#search).** `/` searches as you type, for text or a
  regex.
- **[Filter](/docs/search.md#filter).** `&` lists only the matching lines, to
  jump to or copy.
- **[Index](/docs/usage.md#the-index).** `i` lists the open files under their
  directories, which fold, and the window titles in their text.
- **[Marks](/docs/usage.md#marks).** `m` and a letter bookmarks a place; `'` and
  the letter jumps back.
- **[Pinned lines](/docs/usage.md#pinned-lines).** `P` holds a table's header
  at the top, or its first columns at the left.
- **[Scrollbar](/docs/usage.md#the-scrollbar).** The scrollbar shows matches,
  marks and the cursor; click or drag it.
- **[Menu](/docs/usage.md#the-menu).** `Tab`, a right-click or a click on the
  status line puts vedi's actions on buttons.

**Setup**

- **[Performance](/docs/comparison.md#benchmarks).** vedi opens, reads and
  searches large inputs fast, in little memory.
- **[less compatibility](/docs/less.md).** vedi reads less's flags, `LESS` and
  `LESSOPEN`, so a program that expects less can run vedi.
- **[Colors and links](/docs/configuration.md#view_style).** ANSI colors,
  24-bit color and hyperlinks are drawn as your terminal would draw them.
- **[Themes](/docs/themes.md).** vedi mixes its colors from your terminal's;
  or pick a built-in theme.
- **[Open commands](/docs/configuration.md#open_cmd).** vedi runs a command on
  each file, chosen by the file's name, to color or format it.
- **[Reload](/docs/configuration.md#settings).** vedi reads a file again when
  it changes on disk.
- **[Commands](/docs/commands.md).** `:` changes most settings for the rest of
  the run, and `:write FILE` saves the text or the selection.

## Install

**Homebrew**

    brew install dlh/tap/vedi

**Arch Linux**, from the [AUR](https://aur.archlinux.org/packages/vedi), or as
[vedi-bin](https://aur.archlinux.org/packages/vedi-bin) to skip the build:

    git clone https://aur.archlinux.org/vedi.git && cd vedi && makepkg -si

**Nix**, as a flake:

    nix profile install github:dlh/vedi

The flake builds the latest commit; `github:dlh/vedi/TAG` builds a release,
v2.24.0 or later.

**Debian, Ubuntu and Fedora**: a `.deb` or `.rpm` from the
[releases page](https://github.com/dlh/vedi/releases), for Debian 12, Ubuntu
22.04, Fedora 36 or later:

    sudo apt install ./vedi_*_amd64.deb
    sudo dnf install ./vedi-*.x86_64.rpm

**A binary** for linux or macOS is on the
[releases page](https://github.com/dlh/vedi/releases).
[Verify it](/SECURITY.md#verifying-a-download).

**From source**, from [crates.io](https://crates.io/crates/vedi):

    cargo install --locked vedi

Homebrew, the packages and the flake install the man page and tab completion
for bash, zsh and fish. An archive holds them in `man/` and `completions/`; see
[Shell completion](/docs/pager.md#shell-completion).

## Usage

    vedi [flags] [file...]
    command | vedi

With no files, vedi reads stdin. `h` shows the keys and `q` quits.

Run `vedi --tutorial` to practice selecting, copying and searching sample text.

To make vedi your pager:

    export PAGER="vedi -F"

`-F` gets the pager out of the way: text that fits on one screen is printed as
if by `cat`, and the pager opens only for more.

vedi also reads flags from the `VEDI` environment variable, so they apply
however it is started.

### Flags

    Start:
      +N                                start with line N at the top
      +N%                               start N percent through the text
      +G                                start at the last line and follow until EOF
      +/PATTERN, --search PATTERN       start on the first match of PATTERN
      +?PATTERN, --search-backward PATTERN
                                        start on the last match of PATTERN, once all is read
      +&PATTERN, --filter PATTERN       start in the filter, listing lines that match PATTERN
      --search-negate                   have +/, +? and +& take the lines without a match
      --index                           start in the index, once two files or titles are read
      --scrolled-by N                   start on the last screenful, scrolled N rows up
      --cursor-row N                    put the cursor on row N of the last screenful
      --cursor-col N                    put the cursor in column N of the last screenful

    Search and filter:
      --search-case smart|sensitive|insensitive
                                        match case only if the pattern has a capital, always, or never
                                        (default: smart)
      --[no-]search-regex               read search and filter patterns as regular expressions
                                        (default: off)
      --[no-]search-as-typed            search at each key typed at / and ?, not only at Enter
                                        (default: on)
      --jump-row N|N%                   put a match found off the screen, or +N's line, on row N or
                                        N percent down the screen (default: 1)

    Quit:
      -F, --[no-]quit-if-one-page       print the text and quit if it fits the screen (default: off)
      --one-page-rows-below N           rows -F leaves for the shell's prompt (default: 1)
      --[no-]page-quits-at-end          quit on a page down with nowhere left to scroll (default: off)
      --[no-]keep-view-on-quit          leave the lines in view on the screen after quitting
                                        (default: off)
      --color-on-quit auto|always|never
                                        keep colors in what Q and --keep-view-on-quit print: only to a
                                        terminal, always or never (default: auto)

    View:
      -S, --[no-]wrap                   wrap long lines; -S is --no-wrap (default: on)
      --wrap-style char|word            wrap at the screen's edge or at words (default: char)
      --wrap-width N                    wrap at N cells on a wider screen (default: 0, off)
      --[no-]edge-markers               mark text off the sides with < and >, a wrapped row with \
                                        (default: off)
      --tab-width N                     draw a tab as N cells (default: 8)
      --tab-stops COLUMNS               stop tabs at these columns, such as 9,17, repeating the
                                        last gap (default: none)
      --view-style color|plain|raw      draw the text's colors, drop them, or show its escapes as text
                                        (default: color)
      --utf8 auto|yes|no                whether the terminal decodes UTF-8; auto asks the locale; no
                                        spells other chars as their bytes (default: auto)
      --[no-]line-numbers               number the lines (default: off)
      --line-numbers-side left|right    the edge the numbers go on (default: left)
      --pin N[-M]                       pin line N, or lines N to M, to the top; 0 for none (default: 0)
      --header N                        pin the first N lines, as --pin 1-N
      --pin-columns N|N-M               hold the first N columns, or columns N to M, in place while
                                        unwrapped text scrolls sideways (default: 0)
      --[no-]squeeze-blank-lines        show each run of blank lines as one (default: off)
      --[no-]join-files                 show several inputs one after another on one screen (default: off)
      --[no-]file-separators            with several inputs on one screen, draw a row naming each (default: on)
      --[no-]end-markers                start each row below the text with ~ (default: on)
      --[no-]index-tree                 in the index, put files under a row for the directory they share (default: on)
      --[no-]index-titles               list each file's titles in the index (default: on)
      --index-results all|matches|no_matches
                                        with a search highlighted, list in the index every file, only
                                        those with a match, or only those without (default: all)
      --[no-]scroll-past-end            let the last line scroll up the screen (default: off)
      --[no-]scrollbar                  show a scrollbar right of the text (default: on)
      --[no-]status-line                draw the status line; off, only for a prompt or a message
                                        (default: on)
      --[no-]bell                       ring the terminal's bell on an error (default: off)
      --[no-]program-status             tell the terminal how reading goes, with OSC 7501
                                        (default: on)
      --hint-order top_down|bottom_up   number the s key's hints from the top or the bottom
                                        (default: top_down)

    Selecting and copying:
      --clipboard-cmd CMD               pipe copied text to CMD
      --no-clipboard-cmd                copy with OSC 52, or pbcopy in Terminal.app (default)
      --[no-]copy-on-select             copy what the mouse selects on release (default: on)
      --[no-]extend-selection           extend a selection with a motion without Shift (default: off)

    Files:
      --open-cmd CMD                    read each file by running CMD, %s the file
      --no-open-cmd                     read each file as it is (default)
      --[no-]auto-reload                read a file again when it changes (default: on)
      --edit-cmd CMD                    edit with CMD, %s the file and %l the line
      --no-edit-cmd                     edit with $VISUAL, else $EDITOR, else vi (default)
      --open-link-cmd CMD               open a link with CMD, %s its address
      --no-open-link-cmd                open a link with $BROWSER, else the system (default)

    Config:
      --config FILE                     read the config from FILE, not ~/.config/vedi/vedi.conf
      --theme NAME                      draw in a built-in theme, which :configs lists; color lines
                                        still win (default: default)
      --keys default|vim|emacs          bind keys as vim or emacs does; map lines still win
                                        (default: default)
      --default-colors mixed|palette    mix vedi's colors from the terminal's, or use preset ANSI styles
                                        (default: mixed)
      --history-size N                  lines of each prompt's history kept between runs (default: 100)

    Other:
      --less-flags                      read $LESS, then the flags after it, as less does
      --secure                          run no command and write no file: no editor, open_cmd,
                                        clipboard_cmd, :write or saved history
      --about                           show the version and license
      --docs                            read vedi's docs
      --tutorial                        practice on sample text
      --completion bash|zsh|fish        print the shell's completion script
      -h, --help                        show this help
      -v, --version                     print the version

## Documentation

Read the docs at [vedi.dlh.dev](https://vedi.dlh.dev/), in
[vedi itself in your browser](https://vedi.dlh.dev/terminal.html), in your
terminal with `vedi --docs`, or here:

| Doc | Covers |
|---|---|
| [Using vedi](/docs/usage.md) | The cursor, selecting, marks, pinned lines, several files and the menu |
| [Search and filter](/docs/search.md) | Search and its modes, the filter, prompt history and hints |
| [Keys](/docs/keys.md) | Every default key |
| [Commands](/docs/commands.md) | What the `:` prompt takes, `:write` included |
| [Configuration](/docs/configuration.md) | `vedi.conf`: settings, `open_cmd`, colors and rebinding |
| [Themes](/docs/themes.md) | A screenshot of each theme vedi ships |
| [Pager](/docs/pager.md) | vedi as the pager for the shell, git, man, bat and delta; shell completion |
| [less compatibility](/docs/less.md) | less's flags, `LESS` and `LESSOPEN`, and a link to vedi named `less` |
| [Terminals](/docs/terminals.md) | The clipboard, Terminal.app's keys, Option as Alt and kitty's scrollback |
| [Comparison](/docs/comparison.md) | How vedi differs from less, moor, ov, bat, lnav, tmux, vim and neovim, with [benchmarks](/docs/comparison.md#benchmarks) |
| [`open_cmd` examples](/docs/open-cmd.md) | `open_cmd` lines for highlighters, archives, compressed files, documents, data and media |
| [Development](/docs/development.md) | Checks, commits and releases |
| [Decisions](/docs/decisions.md) | Why vedi is the way it is, and what it chose not to be |
| [Changelog](/CHANGELOG.md) | What changed in each release |

## License

Copyright (C) 2026-2027 Daniel Lee Harple

GNU General Public License, version 3 only; see `LICENSE`.

Release archives include `LICENSE-THIRD-PARTY`.
