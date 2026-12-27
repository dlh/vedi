# Recorded by `make media`, as the other tapes are, from the repository
# root. Regenerates pin.mp4.

Output docs/media/pin.mp4

Set Shell bash
Set FontSize 14
Set Width 760
Set Height 440
Set Padding 12
Set TypingSpeed 60ms
Source docs/media/terminal/vedi.tape

# The temp config only includes the vedi theme.
Hide
Type `conf=$(mktemp) && echo 'theme vedi' > "$conf" && cd docs/media && export VEDI="--config $conf" && clear`
Enter
Show

# --no-wrap leaves long lines unwrapped, so the table runs past the right
# edge, where --edge-markers puts a > on each row that has more.
Type "vedi --no-wrap --edge-markers sample-table.txt"
Sleep 500ms
Enter
# vedi takes a moment to start; a key typed sooner is lost.
Sleep 2s

# P pins the cursor's line, the table's header.
Type "P"
Sleep 1.5s

# Right goes to the names, the second column. c starts a block, the
# arrows widen it over them, and P pins its columns.
Right@40ms 27
Sleep 500ms
Type "c"
Sleep 300ms
Right@60ms 13
Sleep 800ms
Type "P"
Sleep 1.5s

# Ctrl+Right moves by word along the header: once the names reach the
# left edge they hold there, and the rest scrolls past them.
Ctrl+Right
Sleep 220ms
Ctrl+Right
Sleep 220ms
Ctrl+Right
Sleep 220ms
Ctrl+Right
Sleep 220ms
Ctrl+Right
Sleep 220ms
Ctrl+Right
Sleep 220ms
Ctrl+Right
Sleep 220ms
Ctrl+Right
Sleep 220ms
Ctrl+Right
Sleep 220ms
Ctrl+Right
Sleep 220ms
Ctrl+Right
Sleep 220ms
Ctrl+Right
Sleep 220ms
Ctrl+Right
Sleep 220ms
Sleep 2s

# Ctrl+Left goes back along the header to KERNEL-VERSION, and Down to a
# row near the bottom of the screen. c starts a block, Right takes it
# over the version, and Down over the rows below: past the last row the
# text scrolls under the header.
Ctrl+Left
Sleep 220ms
Ctrl+Left
Sleep 220ms
Ctrl+Left
Sleep 220ms
Ctrl+Left
Sleep 400ms
Down@40ms 21
Sleep 500ms
Type "c"
Sleep 300ms
Right@40ms 16
Sleep 400ms
Down@250ms 8
Sleep 1s
# The still the website shows.
Screenshot site/src/img/pin.png
Sleep 1.5s

Type "q"
Sleep 1s
