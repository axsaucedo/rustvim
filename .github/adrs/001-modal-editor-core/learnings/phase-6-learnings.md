# Learnings: phase 6, closing the gap

- 2026-12-25. Random keys on random text mostly do nothing. A generator has to build the text and the place in which a command can act, and try again until it did something. Only then does "20 cases for each row" say anything.
- 2026-12-25. Neovim caches the screen column of the cursor (`w_virtcol`) and has two answers on a tab. Most of the small differences in the wanted column came from when it fills and clears that cache. Modelling the cache once (`seen_column`) was shorter than a rule for each command.
- 2026-12-25. The same holds for the last start and end columns of a selection and for the trimming of `zy`: they stay behind and `.` uses them.
- 2026-12-25. A Neovim that is kept between cases leaks. An empty pattern, `gn` without a pattern, and `Q` after `u` show what the reset did. Such cases now go to a new Neovim, and `make prove` compares kept and new.
- 2026-12-25. A yank of more than two lines out of a selection shows a message, and that fixes the wanted column behind the line end.
- 2026-12-25. Neovim records a CTRL-C that interrupts twice, and counts a special key as three bytes in a macro. Marks and caps on counts follow the bytes.
- 2026-12-25. The generator is blind to keys that it never types. A fuzz over a short list of keys, among them CTRL-C and CTRL-O, found causes in minutes that 8000 generated cases never showed: `<C-o>.` in an insert does the change before the insert.
- 2026-12-25. In a very magic pattern `^` is an anchor everywhere, and in a plain one only at a start. One shrunk random pattern showed it.
- 2026-12-25. A long run is bound to the hash of the engine that it judges, so work on the engine throws it away. A clone of the branch with its own build folder lets the run go on while the engine changes.
- 2026-12-25. Vim 9.1 is a weak second opinion for blame. It agrees with Neovim nearly everywhere we differ, so a difference is ours until shown otherwise.
- 2026-12-25. `<C-r>%` cannot be asked: it types the name of the file, and that differs between the two programs.
- 2026-12-25. With 20 cases a row falls under 90% at three misses, so two accepted differences that meet in one row by chance are enough. A limit for each row needs more cases, or several seeds together.
- 2026-12-25. A budget that counts characters lets a text of empty lines through for nothing. Every step over a line has to cost something. Only the long stress run found it.
- 2026-12-25. "No line says FAILS" is also true when the build broke. A script that reads the output of a check must look for the count that passed.
- 2026-12-25. A shortest form can hide its cause. The jump mark after a visual `*` was a search that Neovim's newer pattern engine misses, seen only when the text was printed by code point: a combining mark and the one-character é look the same in a report. The mark in the case for `[p` played no part either, the rule for the indent was wrong for everyone.
- 2026-12-25. An orchestrator that waits without a limit was taken for a hung command a second time. Each wait now lasts nine minutes at most and its label says what it waits for.
- 2026-12-25. One run of 8,000 cases passed the limits for families and the next did not. A gate on a random sample needs its rule for a small group written before the run. Ours came after.
- 2026-12-25. The orchestrator's own run found what the builder's four seeds had not: substitute under its limit. Its cause, the cursor while `:s` is typed, had been accepted as an exception, and took one hour to remove.
