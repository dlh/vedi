# The template bin/theme-previews fills in for each theme: @NAME@ is
# the screenshot, @TERMINAL@ the vhs theme with its background, quoted
# or as JSON; $VEDI_CONF is the vedi config, which includes the theme.
# The text is drawn plain, so only the theme colors it.

Set Shell bash
Set FontSize 14
Set Width 860
Set Height 340
Set Padding 12
Set TypingSpeed 0
Set Theme @TERMINAL@

Hide
Type `cd docs/media && export VEDI="--wrap-style word --view-style plain" && clear`
Enter
Type `vedi --config "$VEDI_CONF" sample.txt`
Enter
# vedi takes a moment to start; a key typed sooner is lost.
Sleep 2s

# Mark a, on a line with no match, so its letter shows on the scrollbar.
Type ":33"
Enter
Type "mag"
# Matches, the current one, and a selection to it from a toggled
# anchor, which a search extends where it would clear a selection;
# n takes the selection over a match. Copying it puts a note on the
# status line. The anchor ends line 3, so the selection's scrollbar
# rows show above the cursor's.
Type "jj$v"
Type "/dolor"
Enter
Type "n"
Sleep 300ms
Type "y"
Sleep 500ms
Show
Sleep 200ms
Screenshot docs/media/themes/@NAME@.png
# vhs writes the screenshot on a later frame.
Sleep 500ms
