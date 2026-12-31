# vedi as the pager

- [PAGER](#pager)
- [-F](#-f)
- [Keeping the view](#keeping-the-view)
- [VEDI](#vedi)
- [less flags](#less-flags)
- [Shell completion](#shell-completion)
- [git](#git)
- [man](#man)
- [Secure mode](#secure-mode)
- [journalctl](#journalctl)
- [bat](#bat)
- [Other highlighters](#other-highlighters)
- [git-delta](#git-delta)

## PAGER

Programs that page their output, such as git, man and psql, run the command
named by `PAGER`. In `~/.bashrc`, `~/.zshrc` or the shell's equivalent:

    export PAGER="vedi -F"

A short name helps at the prompt, as in `v log.txt` or `make 2>&1 | v`:

    alias v=vedi

## -F

With `-F`, text that fits on one screen is printed as if by `cat`, and the pager
opens only for more.

What `-F` prints is what the pager would show: the text, its colors and its
links. The text cannot move the cursor or write to the clipboard:

- Any other escape sequence or control character is left out.
- A carriage return inside a line is printed as `^M`.
- A bidi control is printed as its code point, `<U+202E>`.
- Where the terminal does not decode UTF-8, a char above ASCII is printed as its
  bytes, `<C3><9B>`, as the [locale](configuration.md#utf8) says or `--utf8`
  declares.

`-F` leaves one row below the text for the shell's prompt. vedi cannot see how
tall the prompt is, so with a taller one the first lines scroll off. Give its
height in rows, blank lines included:

    export PAGER="vedi -F --one-page-rows-below 2"

Without a terminal, `-F` measures against `COLUMNS` and `LINES`, else 80×25, and
prints what fits.

For longer text, `--page-quits-at-end` has `Space` quit once the last line is on
screen.

## Keeping the view

vedi draws on the terminal's alternate screen, which it leaves on quitting, so
what it showed is gone. With `keep_view_on_quit`, quitting prints the lines in
view, which then stay above the prompt:

    export VEDI="-F --keep-view-on-quit"

They are printed to standard output, as `-F` prints text. Pinned lines are
printed above the rest; the status line, line numbers and markers are left out.
`:keep_view_on_quit yes` turns it on for the rest of a run.

`Q` quits and prints the selection instead, or with none the view, whatever the
setting.

With the output piped or redirected, vedi picks text for the next command:

    git log | vedi > hunk.txt

Quitting prints colors and links only to a terminal; elsewhere it prints the
text as copied. `color_on_quit always` keeps them in a pipe, `never` drops
them everywhere.

## VEDI

vedi reads flags from the `VEDI` environment variable, so they apply whatever
runs it:

    export PAGER=vedi
    export VEDI="-F -S"

A flag on the command line wins over the same flag in `VEDI`, so
`vedi --no-quit-if-one-page` opens the pager for one run despite the `-F` above.
[Settings](configuration.md#settings) has the full order.

A start position on the command line, `+N`, `+N%`, `+G`, `+/`, `+?`, `+&`,
`--search`, `--search-backward`, `--filter`, `--scrolled-by` or `--cursor-*`,
replaces one in `VEDI`.

The value is split into words as a shell would. Quote with `'` or `"`, or put
`\` before a space:

    export VEDI="-F --clipboard-cmd 'xclip -selection clipboard'"

`VEDI` takes flags only. A file name, `-h` or `-v` there is an error.

## less flags

A program that runs the pager with less's flags, or sets `LESS` for it, needs
vedi to read them:

    export PAGER="vedi --less-flags"

A link to vedi named `less` or `vediless` reads them too.
[less compatibility](less.md) has the flags, `LESS` and `LESSOPEN`.

## Shell completion

`Tab` completes vedi's flags and their values in bash, zsh and fish. Homebrew,
the AUR packages, the `.deb`, the `.rpm` and the Nix flake install the scripts.
A release archive holds them in `completions/`.

`vedi --completion SHELL` prints the script for a shell. Put it where the shell
looks:

    # bash
    vedi --completion bash > ~/.local/share/bash-completion/completions/vedi

    # zsh; the directory must be in $fpath before compinit runs
    vedi --completion zsh > ~/.zfunc/_vedi

    # fish
    vedi --completion fish > ~/.config/fish/completions/vedi.fish

## git

git reads `GIT_PAGER`, then `core.pager`, then `PAGER`, and colors what it
pages. To set the pager for git alone:

    git config --global core.pager "vedi -F"

## man

man reads `MANPAGER`, then `PAGER`:

    export MANPAGER="vedi -F"

Where man marks bold and underline with backspaces (overstrike), vedi draws
them as bold and underline: `a`, backspace, `a` is a bold `a`, and `_`,
backspace, `a`, in either order, is an underlined one. The text is searched and
copied without the backspaces. `view_style plain` drops the bold and underline,
and `raw` shows each backspace as `^H`.

## Secure mode

`vedi --secure` runs no command and writes no file, for paging as another user,
as under sudo:

- `v` opens no editor, and `:write` writes nothing.
- `Tab` does not complete file names.
- Piped input too large for memory is still kept in a temporary file, in
  `/var/tmp` or `/tmp` whatever `TMPDIR` says.
- No `open_cmd` or `clipboard_cmd` is run; a copy goes to the terminal.
- The prompts' history is neither read nor saved.
- A config file that does not load is passed over, and the status line says
  `config not loaded`, not why. A FIFO or a device is not read as one, nor as an
  `include`.

`VEDI_SECURE` set to any value but `0` does the same, as does `LESSSECURE` set
to any value, `0` too, as in less. Empty is not a value. Nothing inside vedi
turns it off.

## journalctl

journalctl and other systemd tools ignore `PAGER` unless
`SYSTEMD_PAGERSECURE` is set. Pipe the output, as in `journalctl | vedi`, or
set both:

    export PAGER="vedi -F"
    export SYSTEMD_PAGERSECURE=1

With `1`, systemd sets `LESSSECURE=1` for the pager, which puts vedi in
[secure mode](#secure-mode). `0` leaves it out, so vedi can run commands and
write files: do not pass that through sudo for users who should only read.

## bat

To view files with [bat](https://github.com/sharkdp/bat)'s highlighting, have
vedi run bat rather than bat run vedi. In `vedi.conf`:

    open_cmd --highlight bat --color=always --paging=never --style=plain --file-name %s -

`vedi file.rs` then opens the file itself, which piped text cannot give:

- The status line names the file.
- A large file opens at once, and bat's colors follow.
- `R` and auto-reload run bat again when the file changes.
- `O` switches between bat's colors and the file as it is.

[`--highlight`](configuration.md#colors-only) takes only bat's colors, so
`--style=plain` has bat print the file's text and nothing else. vedi numbers
the lines itself, with `#`.
[open_cmd](configuration.md#open_cmd) can also choose a command by file type.

To page what bat prints when it is run by itself, set vedi as its pager. bat
reads `BAT_PAGER`, then `PAGER`:

    export BAT_PAGER="vedi -F"

`--pager="vedi -F"` in `~/.config/bat/config` also sets it.

## Other highlighters

[chroma](https://github.com/alecthomas/chroma),
[highlight](https://gitlab.com/saalen/highlight) and
[Pygments](https://pygments.org) color a file as bat does. Each line has the
command read stdin and take the file's type from its name:

    open_cmd --highlight chroma -f terminal256 --filename %s
    open_cmd --highlight highlight -O xterm256 --force --syntax-by-name %s
    open_cmd --highlight sh -c 'pygmentize -f terminal256 -P stripnl=False -l "$(pygmentize -N "$1")"' sh %s

`stripnl=False` keeps Pygments from dropping a file's leading blank lines, which
would put every line out of place.
[Colors only](configuration.md#colors-only) says what any such command must do.

## git-delta

[delta](https://github.com/dandavison/delta) is a pager for git that pipes its
colored diffs through a second pager. Set both, and have delta title each hunk
and file:

    git config --global core.pager delta
    git config --global delta.pager "vedi -F"
    git config --global delta.hunk-label $'\e]2;hunk\a•'
    git config --global delta.file-transformation $'s,(.*),\e]2;$1\a$1,'

| Setting | Does |
|---|---|
| `core.pager` | git pages through delta. |
| `delta.pager` | delta pages through vedi. |
| `delta.hunk-label` | Sets the [window title](usage.md#titles) `hunk` on each hunk. |
| `delta.file-transformation` | Sets the window title on each file to its path. |

With the titles set, `[` and `]` step through delta's hunks and files.

git's config has no escape for ESC or BEL; bash's `$'…'` writes the bytes
themselves.
