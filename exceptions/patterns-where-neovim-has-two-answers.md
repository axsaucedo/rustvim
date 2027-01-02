# Patterns for which Neovim has two answers

- **Recorded:** pattern 26 of seed recorded
- **Recorded:** pattern 73 of seed recorded
- **Case:** two random patterns that nest groups, a look-ahead or a back reference, and lazy counts, such as `\%(\(.\=\)\@=\(\1\D\)...\)`. Nobody would type them.
- **Neovim:** has two pattern engines, chosen by `regexpengine`. With 1, the older one, it answers 73 exactly as we do, and 26 with our cursor. With its default it gives another answer. Checked on 2026-12-25 by asking the same Neovim with 0, 1 and 2.
- **Engine:** backtracks as the older one does, with the rules of the newer one for rounds that match nothing and for tests such as `^`. A pattern that nests these with back references or look aheads can still differ.
- **How often:** in 10 seeds of 3,000 random patterns each, between 99.55% and 99.87% of those that match agree, 99.68% of all. It says E363 in about 6 of 10 tiny patterns where Neovim does, and in 1 of 500 where Neovim does not. Measured on 2027-01-02.
- **Vim 9.1:** gives the answer of Neovim in all of these. Asked on 2026-12-25.
- **Also in ordinary text:** a pattern such as `e e` and U+0301 behind it (an e, a space, and an e with a combining acute), where one more `e` stands in front of the match. Text `three e` and U+0301, keys `04lvw*`. Neovim searches for what it has just taken from the text and says that it is not there. With `\%#=1` it finds it at column 4, and so do we. The jump mark and what the two backticks do then follow from that, and are not wrong by themselves. With é as one character both agree. Vim 9.1 finds it by default and with 1, and not with 2. Asked on 2026-12-25.
- **To undo:** find out by more tiny patterns what the newer engine does with a group that is matched again inside a count.
