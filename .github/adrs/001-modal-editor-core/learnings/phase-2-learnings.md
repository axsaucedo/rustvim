# Learnings: phase 2, the core of the engine

- 2026-12-24. The kept Neovim still carried two things from case to case. A `.` with nothing to repeat played the change of the case before, and a `u` right after it hid the mark. Whether `d<C-v>gg` takes a character is left from the motion before it, and our own priming keys left it set. Both only showed as odd differences. Ask a new Neovim before changing the engine for a case that looks senseless.
- 2026-12-24. `go` never says whether it moves by character or by line, so it takes the shape of the motion before it. Motions by line never say whether they take their last character, which shows once `<C-v>` forces them to a block. The engine carries both.
- 2026-12-24. After an insert with a count, the first cursor key up or down still goes by the wanted column from before the insert.
- 2026-12-24. After a `u` or CTRL-R that swaps the last line and leaves the cursor in place, Neovim keeps the old screen column, and the next j or k goes by it.
- 2026-12-24. `2C` on the last line fails and leaves normal mode, so the CTRL-O typed after it is a jump. The jump list had to come in phase 2.
- 2026-12-24. A counted `)` that gets stuck fails at the end of the text and succeeds elsewhere. Letting it always succeed fixed one case and broke five in the next two seeds. A rule from one case needs its neighbours probed first.
- 2026-12-24. `r` waits in mode R. CTRL-D that changes no indent sets no `.` mark. Pasting an empty text sets no `.` mark but makes a step for `u`.
- 2026-12-24. After a cursor key in insert mode the first CTRL-V is missing from the `.` register, also the one that CTRL-E and CTRL-Y add. CTRL-G U and its cursor key stand in it as typed.
- 2026-12-24. The wanted column depends on the width of the window. A character two columns wide that does not fit in column 80 wraps and counts one more. The engine has no window, so these cases differ by one. A phase with a screen has to decide this.
- 2026-12-24. Lines that `u` takes away leave the marks `<` and `>` in places we could not put in one rule. Clamping them to the last line and leaving them alone are wrong about equally often. We clamp, so no mark points past the text.
- 2026-12-24. The generator nearly never makes CTRL-G U do something: 131 of 3,500 cases with ROW set, and none in most runs of 2,000. A row like this needs its own run.
