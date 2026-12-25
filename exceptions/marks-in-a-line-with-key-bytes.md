# Marks in a line that held the bytes of a key

- **Case:** text `ab\nb\n`, keys `qa<Right>q"apu`.
- **Neovim:** records a key such as `<Right>` as three bytes, one of which is not UTF-8. Pasted into the text and taken out again, the mark `'` still points at byte 4 of the line.
- **Engine:** spells such a byte as a character of four bytes. The check program counts it as one, but only while the character is in the line, so the mark says 7.
- **Vim 9.1:** not asked, since its macros spell keys in their own way.
- **Seen by a person:** no. The mark is behind the end of the line in both.
- **To undo:** hold the lines as bytes.
