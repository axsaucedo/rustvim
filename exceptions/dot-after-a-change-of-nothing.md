# CTRL-O and . after a change of nothing

- **Case:** text `\n`, keys `cw<C-o>.<C-o>.`.
- **Neovim:** `cw` on an empty line fails when it is repeated, and the second failure also ends the insert. It is in normal mode.
- **Engine:** stays in insert mode.
- **Vim 9.1:** agrees with Neovim. Asked on 2026-12-25.
- **Seen by a person:** no. It takes a `cw` on an empty line that is repeated twice from inside its own insert.
- **To undo:** let a `c` that fails while it is repeated clear `back`.
