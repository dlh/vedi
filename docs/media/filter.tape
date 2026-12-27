# Recorded by `make media`, as demo.tape is, from the repository root:
# the text is one of vedi's own source files, colored by bat as the
# open_cmd. Regenerates filter.mp4.

Output docs/media/filter.mp4

Set Shell bash
Set FontSize 14
Set Width 760
Set Height 440
Set Padding 12
Set TypingSpeed 60ms
Source docs/media/terminal/vedi.tape

# As in demo.tape: the copy lands in a temp file that pbpaste reads.
# vhs cannot send Alt+Shift+Down, so a temp config binds its
# select_paragraph_down to P, and includes the vedi theme; bat
# colors from the terminal's palette.
Hide
Type `clip=$(mktemp) && conf=$(mktemp) && echo 'theme vedi' > "$conf" && echo 'map P select_paragraph_down' >> "$conf" && export VEDI="--clipboard-cmd 'cat > $clip' --open-cmd 'bat --color=always -p --theme=ansi %s' --config $conf" && pbpaste() { cat "$clip"; } && clear`
Enter
Show

Type "vedi vedi/src/app/status.rs"
Sleep 500ms
Enter
Sleep 1.5s

# &: each letter typed narrows the list to the lines that match; "fn "
# leaves an outline of the file's functions, and "read" those whose
# names start with it.
Type "&"
Sleep 400ms
Type@200ms "fn "
Sleep 500ms
# The still the website shows.
Screenshot site/src/img/filter.png
Sleep 1s
Type@200ms "read"
Sleep 1.2s

# Enter keeps the list and gives it the keys, Enter again goes to the
# first match in the file, and 0 to the start of its line.
Enter
Sleep 600ms
Enter
Sleep 1.5s
Type "0"
Sleep 600ms

# P extends the selection by paragraph from the fn line, and Ctrl+c
# copies it.
Sleep 600ms
Type "P"
Sleep 800ms
Ctrl+C
Sleep 1.2s

# Quit and paste.
Type "q"
Sleep 800ms
Type "pbpaste"
Sleep 400ms
Enter
Sleep 4s
