# Recorded by `make media`, which builds target/release/vedi, puts it
# on PATH and runs vhs from the repository root. Regenerates demo.gif.

Output docs/media/demo.gif

Set Shell bash
Set FontSize 14
Set Width 760
Set Height 440
Set Padding 12
Set TypingSpeed 60ms
Source docs/media/terminal/dracula.tape

# OSC 52 has nowhere to land here, so VEDI sends the copy to a temp
# file, and a pbpaste function reads it back. VEDI also wraps rows at
# words, and its temp config includes the Dracula theme.
Hide
Type `conf=$(mktemp) && echo "include $PWD/vedi/themes/dracula.conf" > "$conf" && cd docs/media && clip=$(mktemp) && export VEDI="--wrap-style word --clipboard-cmd 'cat > $clip' --config $conf" && pbpaste() { cat "$clip"; } && clear`
Enter
Show

Type "vedi sample.txt"
Sleep 500ms
Enter
Sleep 1.5s

# Search: matches light up, and the cursor lands on the first.
Type "/"
Sleep 300ms
Type "quis autem"
Sleep 500ms
Enter
Sleep 1s

# n goes to the next match, which starts the paragraph's last
# sentence; J extends the selection down the wrapped rows to the end
# of the line.
Type "n"
Sleep 1s
Type@250ms "JJJ"
Sleep 800ms

# Ctrl+c copies; the status line says so. Then quit and paste.
Ctrl+C
Sleep 800ms
Sleep 1s
Type "q"
Sleep 800ms
Type "pbpaste"
Sleep 400ms
Enter
Sleep 3s
