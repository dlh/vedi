# The template bin/social-preview fills in: @SHOT@ is the screenshot;
# $VEDI_CONF is the vedi config, which includes the Dracula theme.

Set Shell bash
Set FontSize 20
Set Width 740
Set Height 410
Set Padding 20
Set TypingSpeed 0
# vhs's Dracula is an older one, on #1e1f29.
Set Theme {"name":"Dracula","background":"#282a36","foreground":"#f8f8f2","selection":"#44475a","cursor":"#f8f8f2","black":"#21222c","red":"#ff5555","green":"#50fa7b","yellow":"#f1fa8c","blue":"#bd93f9","magenta":"#ff79c6","cyan":"#8be9fd","white":"#f8f8f2","brightBlack":"#6272a4","brightRed":"#ff6e6e","brightGreen":"#69ff94","brightYellow":"#ffffa5","brightBlue":"#d6acff","brightMagenta":"#ff92df","brightCyan":"#a4ffff","brightWhite":"#ffffff"}

Hide
Type `cd docs/media/social && export VEDI="--clipboard-cmd 'cat >/dev/null' --open-cmd 'bat --color=always -p --theme=Dracula %s'" && clear`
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
