# Quotes between brackets

- **Case:** text `{'}'{\n }}\n`, keys `jVi{`.
- **Neovim:** finds no block that is larger than the selected line, so it takes the inner one by character and is in `v`.
- **Engine:** stays in `V` on the line where it was.
- **Vim 9.1:** agrees with Neovim. Asked on 2026-12-25.
- **Seen by a person:** only with a bracket in quotes and an odd nesting around it. `vi{` and `Vi{` from the first line are the same.
- **To undo:** follow the search in `current_block` once more for `V` with a bracket in quotes.
