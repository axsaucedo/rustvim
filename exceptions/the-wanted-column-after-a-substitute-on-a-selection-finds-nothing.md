# The wanted column after a substitute on a selection that finds nothing

- **Recorded:** made 650, visual :
- **Case:** text `x\nfo`, keys `jlvk:s/xy/a/<CR>j`.
- **Neovim:** while the pattern is typed it shows the match of `x` and moves the cursor there. The whole pattern then finds nothing, the cursor is back at the start of the selection, and `j` still aims for the column that the selection left, 1.
- **Engine:** takes the column of the cursor once a pattern has matched while it was typed, so `j` aims for column 0. Without a selection, and when the substitute finds something, both agree.
- **Seen by a person:** hardly. After the error message `j` or `k` goes to another column of the next line.
- **To undo:** in `forget_match`, keep the wanted column when the line was opened from a selection and the command failed.
