# Characters cut in two

- **Case:** text `é\n`, keys `vAx<Esc>`. Also text `-3\n`, keys `0lvR日本<Esc>gvd`.
- **Neovim:** counts bytes there and stands inside a character of two or more bytes. The first case puts the x between the two bytes of é, and the line is no longer UTF-8. After a change `gv` can select from the middle of a character, so the mark `>` or the text that is left differs. A letter with a combining accent can be cut between the two as well.
- **Engine:** goes to the start of the character, so a text stays UTF-8. A Rust `String` can hold nothing else.
- **Vim 9.1:** agrees with Neovim. Asked on 2026-12-25.
- **Seen by a person:** `vA` on a single é gives `xé` in place of a broken character. Neither is what one wants, which is `éx`.
- **To undo:** hold the lines as bytes and let places stand inside characters.
