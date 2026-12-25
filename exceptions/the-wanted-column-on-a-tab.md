# The wanted column on a tab

- **Case:** text `\ta\nab\n`, keys `/a<Esc>`, and then the column that `j` aims for. Also text `ab\t\n`, keys `A<C-o>yl`, and text `\t\n`, keys `:s/zqz//<CR>`.
- **Neovim:** keeps the screen column of the cursor in a cache, and on a tab it has two of them: the first cell while typing or searching, the last one otherwise. Which one `j` aims for depends on what was drawn or asked last. After a search that is given up it is the first, 0. After a `:s` without a match it is the first if any part of the pattern matched while it was typed, and the last if none did.
- **Engine:** has the same cache for the ways that the generator meets. In the first two cases it aims for the last cell, 7, and in the third for the first, 0.
- **Vim 9.1:** agrees with Neovim. Asked on 2026-12-25.
- **Seen by a person:** hardly. `j` or `k` right after it goes to another column in the next line, and only if the cursor was on a tab.
- **To undo:** set `seen_column` in `leave_cmdline` when the pattern typed last had a match, and in `continue_insert` on a tab.
