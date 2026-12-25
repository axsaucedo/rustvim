# Patterns for which Neovim has two answers

- **Recorded:** pattern 26 of seed recorded
- **Recorded:** pattern 73 of seed recorded
- **Case:** two random patterns that nest groups, a look-ahead or a back reference, and lazy counts, such as `\%(\(.\=\)\@=\(\1\D\)...\)`. Nobody would type them.
- **Neovim:** has two pattern engines, chosen by `regexpengine`. With 1, the older one, it answers 73 exactly as we do, and 26 with our cursor. With its default it gives another answer. Checked on 2026-12-25 by asking the same Neovim with 0, 1 and 2.
- **Engine:** backtracks as the older one does.
- **How often:** `make patterns COUNT=800 SEED=r1` agrees on 610 of the 614 random patterns that match, and seed r2 with 2000 patterns on 1481 of 1491. Of 4 that differ and were asked with both engines of Neovim, 2 are the same cause. In the other 2 a group matches nothing in one round and something in the next, where we stop after the empty round.
- **Vim 9.1:** gives the answer of Neovim in all of these. Asked on 2026-12-25.
- **Also in ordinary text:** a pattern such as `e e` and U+0301 behind it (an e, a space, and an e with a combining acute), where one more `e` stands in front of the match. Text `three e` and U+0301, keys `04lvw*`. Neovim searches for what it has just taken from the text and says that it is not there. With `\%#=1` it finds it at column 4, and so do we. The jump mark and what the two backticks do then follow from that, and are not wrong by themselves. With é as one character both agree. Vim 9.1 finds it by default and with 1, and not with 2. Asked on 2026-12-25.
- **To undo:** find out what the newer engine does with a group that is matched again inside a count, and copy that.
