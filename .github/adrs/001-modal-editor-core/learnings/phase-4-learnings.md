# Learnings of phase 4: finding and repeating

- 2026-12-24. Neovim has two pattern engines and they do not always agree. The default one misses the leftmost match in some patterns with a group that matches nothing under `\@=`, or a loop over `\_$`. The older one (`\%#=1`) finds it, and so do we. Two of the 300 recorded random patterns, 26 and 73, are like that. A random pattern should count only where both engines agree.
- 2026-12-24. A match does not end right in front of a combining mark, but a pattern of marks alone matches any character that has them.
- 2026-12-24. A set with `\n` in it, such as `[a\n]`, does not make `:s` go on looking behind the line end. `\_[a]` does.
- 2026-12-24. `\u&` keeps waiting over a line end in the match, but not over a `\r` in the replacement.
- 2026-12-24. While a pattern is typed, Neovim shows the match so far ('incsearch'), and that changes the wanted column on a tab even when the search then fails. Most of the differences that are left in this phase are of that kind. Whether the half typed pattern matched decides, and we do not follow it.
- 2026-12-24. `*` and `#` on a selection, `&`, `@` and `Q` on whole selected lines, and CTRL-W and CTRL-U in insert mode are default mappings of Neovim and not commands of Vim. A macro goes through them, `.` does not.
- 2026-12-24. Neovim's `dp` and `do` give an error with no diff, and that error ends a macro.
- 2026-12-25. While a macro records, Neovim writes the bytes 80 fd 35 in front of the key that follows the character of `f`, `F`, `t`, `T` and `r`. It looks like something our harness does, so I typed the same keys into Neovim in a pty. It does it there as well. The engine now shows the same register, and playing it skips them.
- 2026-12-25. Those bytes are one character of four bytes in our register, since a String holds no single byte 80. So a macro that is put into the text with `p` has other columns than in Neovim. The same is true of `d:s/b/é/`, which cuts a character in two there.
- 2026-12-25. A whole played macro is one undo step, and so is a macro over many lines. CTRL-W in it still starts a new step.
- 2026-12-25. A played macro types all waiting characters as one change, so the mark `.` is where that change began. `.` does the same.
- 2026-12-25. A mark A to Z stays on the line that takes the place of its own, and undo does not touch it. a to z go away and come back.
- 2026-12-25. `gn` with the cursor in front of the start of the selection goes from match to match and does not take the end of one.
- 2026-12-25. Part a of this phase could not reach its gate without marks and macros, since the generated cases mix all of phase 4. The split was by feature, but the checks count by phase.
- 2026-12-25. `make stress` found four slow or broken cases that no comparison with Neovim did: a join over all lines, a delete whose start `:s` moved into a character, tags that never end, and a replacement with 200000 lines. In each the work grew with the square or the cube of the text.
- 2026-12-25. `make stress` can be wrong in one place. `a<C-r><C-p>/<Esc>4.` with no pattern yet stays in insert mode after three Escapes, and Neovim does so too. The rule asks for normal mode. The check is as it was.
- 2026-12-25. Reading a line of 400 KB with `readline` on a text pipe in Python takes seconds. I looked for that time in the engine first.
- 2026-12-25. The first two feature commits have 800 and more lines, and the merge 47e115b holds features as well. From the middle of part a on each step is a commit of its own.
