# Characters cut in two

- **Recorded:** made 394, insert CTRL-J
- **Case:** text `é\n`, keys `vAx<Esc>`. Also text `-3\n`, keys `0lvR日本<Esc>gvd`.
- **Neovim:** counts bytes there and stands inside a character of two or more bytes. The first case puts the x between the two bytes of é, and the line is no longer UTF-8. After a change `gv` can select from the middle of a character, so the mark `>` or the text that is left differs. A letter with a combining accent can be cut between the two as well.
- **From outside:** while text is typed, `nvim_win_set_cursor` leaves the cursor on a byte inside a character, and what is typed next goes between its bytes. Text `本\n`, keys `a`, the cursor set to line 1 byte 1, `x<Esc>`. `Editor::set_cursor` goes to the start of the character in every mode.
- **Engine:** goes to the start of the character, so a text stays UTF-8. A Rust `String` can hold nothing else.
- **Vim 9.1:** agrees with Neovim. Asked on 2026-12-25.
- **Seen by a person:** `vA` on a single é gives `xé` in place of a broken character. Neither is what one wants, which is `éx`.
- **To undo:** hold the lines as bytes and let places stand inside characters.
