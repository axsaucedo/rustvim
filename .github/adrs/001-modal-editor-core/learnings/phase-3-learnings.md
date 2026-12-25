# Phase 3 learnings

- 2026-12-24. The random-key check found more than the review: reading the state of a runaway text took 10 GB in the checker itself, so the checker reads it with a limit. It measures processor time and not the clock, since the machine is shared. The debug build needs opt-level 1, or a text of 100,000 lines takes minutes.
- 2026-12-24. One budget for one typed key, charged by the work before it is done, replaces the count of steps. It ends like CTRL-C. Work on text that is there already is charged but never refused in the middle, so `dG` always works.
- 2026-12-24. A line of 21,000 characters typed by CTRL-R in replace mode was slow because each character looked for the wanted column. Ask for a column only where j or k can use it.
- 2026-12-24. `<` and `>` stay on the line number that takes the place of a deleted line, also past the end of the text, and also after `u`. Phase 2 noted that no rule fits. This one does.
- 2026-12-24. `V` does not clear the column of the cursor, only that of the end that stays. So the marks `[` and `]` and the cursor after `u` depend on which end moved.
- 2026-12-24. `.` after an operator on `v$` in the third column or later works back to the line start, since Neovim's sum of columns overflows. We do the same.
- 2026-12-24. `vA` types behind the last character only if the two ends are in different columns, and never after `$`. `vI` and `vA` take whole lines, `vlA` does not end at the line end.
- 2026-12-24. `.` after `p` on a selection repeats only the delete. `P` leaves the registers as they are.
- 2026-12-24. The wanted column on a tab is the first column if the cursor is in front of the visual start, else the last one, and Neovim keeps what it saw until the cursor moves. One remembered column does all of it.
- 2026-12-24. The checker took `:` and `*` on a selection for phase 3, though they need phase 4. No answer of Neovim changed.
- 2026-12-24. The generator has no code with nested tags, attributes or indented brackets. 4,000 random objects on twelve hand-written texts found seven differences that 6,000 generated cases did not: a `>` in an attribute, an indented `)`, `V3ip`. Phase 4 should add such texts to the generator.
- 2026-12-24. Differences that we leave. `gv` after a change can put an end in the middle of a character in Neovim, and an operator then cuts it in two and leaves bytes that are not UTF-8. `dp` with no diff gives E99 there. After `zy` a block delete also drops trailing blanks. The width of the window still counts for the wanted column.
