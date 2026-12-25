# Patterns for which Neovim has two answers

- **Recorded:** pattern 26 of seed recorded
- **Recorded:** pattern 73 of seed recorded
- **Case:** two random patterns that nest groups, a look-ahead or a back reference, and lazy counts, such as `\%(\(.\=\)\@=\(\1\D\)...\)`. Nobody would type them.
- **Neovim:** has two pattern engines, chosen by `regexpengine`. With 1, the older one, it answers 73 exactly as we do, and 26 with our cursor. With its default it gives another answer. Checked on 2026-12-25 by asking the same Neovim with 0, 1 and 2.
- **Engine:** backtracks as the older one does.
- **To undo:** find out what the newer engine does with a group that is matched again inside a count, and copy that.
