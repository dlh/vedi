# Decisions

Why vedi is the way it is, and what it chose not to be.

## Inline images

Shelved 2026-10-18 after a working prototype of the kitty graphics protocol.

Reading illustrated Markdown is the one use, too narrow for the cost in a pager
for viewing, selecting and copying text. The prototype touched navigation,
layout, resizing, startup negotiation and one-page detection, and every later
change there would carry image cases. The protocol's file paths and raw payloads
widen the attack surface.

## Terminals that do not decode UTF-8

Decided 2026-12-21. Where the locale's codeset is not UTF-8, vedi writes ASCII
alone and spells any other char as its bytes. Selecting UTF-8 with `ESC % G` on
entering would not reach `-F` or the quit print, some terminals ignore it, and
vedi could not put back the mode it found.

## Colors from a command

Decided 2026-12-23. An `open_cmd --highlight` command supplies colors alone: the
file is the text that is shown, searched, copied and written. Showing the file's
lines until an `open_cmd` printed them was ruled out, as vedi cannot know a line
differs before the command prints it, and by then it may be copied or saved.

`--highlight` is a marker on `open_cmd`, not a setting of its own, so one list
decides a file's commands and `--no-open-cmd` turns them all off.

Lines the command has yet to reach are colored by running it on an excerpt.
Those colors can be wrong for a while, which was chosen over plain text at the
end of a large file. No file type is left out, though an excerpt of Markdown
that starts inside a code block is wrong more often than most.

## Files on an open_cmd's stdin

Decided 2026-12-23. An `open_cmd` gets the file on stdin, and its name only
where `%s` asks. The name is no longer appended, so `jq -C .` works as written,
and a `--highlight` command, which must read stdin, follows the same rule. A
command that relied on the appended name needs `%s` added.
