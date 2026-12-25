# Marks after a change that is given up

- **Case:** text `a b\nc\n`, keys `r<C-c>u`.
- **Neovim:** has saved the line for an undo step before it asks for the character. `u` then takes back a step without a change: `'[` goes to line 2 and `']` and `'.` are not set.
- **Engine:** sets all three to the place of the `r`.
- **Vim 9.1:** does something else: there `r<C-c>` puts a CTRL-C into the text. Asked on 2026-12-25.
- **Seen by a person:** only by one who gives up an `r` with CTRL-C, types `u` and then goes to one of these marks. The text is the same.
- **To undo:** let a step without blocks set the marks as `u_undoredo` does.
