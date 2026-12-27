# The template bin/social-preview fills in: @SHOT@ is the screenshot;
# $VEDI_CONF is the vedi config. The colors are the website's.

Set Shell bash
Set FontSize 19
Set LineHeight 1.25
Set Width 700
Set Height 450
Set Padding 24
Set TypingSpeed 0
Source docs/media/terminal/vedi.tape

Hide
Type `cd docs/media/social && export VEDI="--clipboard-cmd 'cat >/dev/null' --open-cmd 'bat --color=always -p --theme=ansi %s'" && clear`
Enter
Type `vedi --config "$VEDI_CONF" hello.diff`
Enter
# vedi takes a moment to start; a key typed sooner is lost.
Sleep 2s

# The text of the added println line selected and copied, which puts a
# note on the status line. vhs cannot send Shift+End, so
# bin/social-preview binds its select_end to E.
Type ":11"
Enter
Type "0"
Right 5
Type "Ey"
Sleep 500ms
Show
Sleep 200ms
Screenshot "@SHOT@"
# vhs writes the screenshot on a later frame.
Sleep 500ms
