# The cursor while a substitute is typed

- **Case:** text `0x1\n`, keys `:s/0x1` without Enter.
- **Neovim:** shows the match while the pattern of `:s` is typed (`incsearch`), and says that the cursor is there. After Escape it is back.
- **Engine:** leaves the cursor where it is until Enter.
- **Vim 9.1:** not asked. Our way to ask it reads no cursor while a line is typed.
- **Seen by a person:** no preview of the match while typing. The result of the command is the same. For `/` and `?` ADR-001 says that this cursor is not compared. We did not loosen the check for `:s`, so it counts as a miss.
- **To undo:** let the engine tell the match of a line that is being typed, and let the host draw it.
