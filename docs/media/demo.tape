# Recorded by `make media`, which builds target/release/vedi, puts it
# on PATH and runs vhs from the repository root. Regenerates demo.mp4.

Output docs/media/demo.mp4

Set Shell bash
Set FontSize 14
Set Width 760
Set Height 440
Set Padding 12
Set TypingSpeed 60ms
Source docs/media/terminal/vedi.tape

# OSC 52 has nowhere to land here, so VEDI sends the copy to a temp
# file, and a pbpaste function reads it back. VEDI also wraps rows at
# words, and its temp config includes the vedi theme. vhs cannot send
# Alt+Shift+Down, so the config binds its select_paragraph_down to P.
Hide
Type `conf=$(mktemp) && echo 'theme vedi' > "$conf" && echo 'map P select_paragraph_down' >> "$conf" && cd docs/media && clip=$(mktemp) && export VEDI="--wrap-style word --clipboard-cmd 'cat > $clip' --config $conf" && pbpaste() { cat "$clip"; } && clear`
Enter
Show

Type "vedi sample.txt"
Sleep 500ms
Enter
Sleep 1.5s

# Search: matches light up, and the cursor lands on the first.
Type "/"
Sleep 300ms
Type "duis ac"
Sleep 500ms
Enter
Sleep 1s

# n goes to the next match, which starts a paragraph far down the
# text; P selects to its end, and the scrollbar marks the rows.
Type "n"
Sleep 1s
Type "P"
Sleep 400ms

# Ctrl+c copies; the status line says so. Then quit and paste.
Ctrl+C
Sleep 800ms
# The still the website shows.
Screenshot site/src/img/demo.png
Sleep 1s
Type "q"
Sleep 800ms
Type "pbpaste"
Sleep 400ms
Enter
Sleep 3s
