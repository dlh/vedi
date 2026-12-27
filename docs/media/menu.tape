# Recorded by `make media`, as the other tapes are, from the repository
# root. Regenerates menu.mp4.

Output docs/media/menu.mp4

Set Shell bash
Set FontSize 14
Set Width 760
Set Height 440
Set Padding 12
Set TypingSpeed 60ms
Source docs/media/terminal/vedi.tape

# vedi's default menu is the one shown; the temp config only includes the
# vedi theme.
Hide
Type `conf=$(mktemp) && echo 'theme vedi' > "$conf" && cd docs/media && export VEDI="--wrap-style word --config $conf" && clear`
Enter
Show

Type "vedi sample.txt"
Sleep 500ms
Enter
# vedi takes a moment to start; a key typed sooner is lost.
Sleep 2s

# Tab opens the menu over the text; Shift+Tab moves its pointer back to
# More…, and Enter opens the full list. Typing filters it to Hint, and
# Enter shows the hints.
Tab
Sleep 1s
# The still the website shows.
Screenshot site/src/img/menu.png
Sleep 1s
Shift+Tab
Sleep 800ms
Enter
Sleep 1.5s

Type@120ms "hint"
Sleep 1.2s
Enter
Sleep 2.5s

# Esc clears the hints; q quits.
Escape
Sleep 1s

Type "q"
Sleep 1s
