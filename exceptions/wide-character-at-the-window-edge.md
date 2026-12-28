# The wanted column when a wide character wraps

- **Recorded:** made 411, insert 0 CTRL-D
- **Case:** text `\n`, keys `11iX日本<Esc>.` once the line is longer than 80 columns.
- **Neovim:** a character of two columns that does not fit at the end of a window line moves to the next one and leaves a blank column. Neovim counts that blank in the wanted column.
- **Engine:** has no window, so it counts none and is one less.
- **Vim 9.1:** agrees with Neovim. Asked on 2026-12-25.
- **Seen by a person:** `j` from a long line with wide characters may land one character to the left.
- **To undo:** give the engine a width and count the blank.
