# Decisions taken in the owner's place

One entry per decision: the question, what was chosen, why, and how to undo it. Newest last.

## Waiting on the owner

Nothing yet.

## Taken

- 2026-12-24. The repository is private on the owner's personal account, named `modal-editor-core`. He approved both.
- 2026-12-24. Who approves a proposal when nobody is here? A separate worker reviewed the research proposal and found seven gaps, chiefly that the gate could pass without touching the hard features and that the compared state was not defined. All seven were fixed and the proposal was approved. To undo: reopen `research/proposed-research.md`.
- 2026-12-24. How many workers at once? `RUN.md` allows four. The owner's overseeing session lowered it to two, with two parallel jobs each, because the laptop is overloaded. To undo: take "Share the machine" out of `.github/copilot-instructions.md`.
- 2026-12-24. What does the terminal program look like? The owner asked for the purple neon look of phactory on everything a project draws. The terminal program uses its two neon colours in a ph pane and draws purple, blue and hot pink on very dark purple itself elsewhere. The values and rules are in `research/look.md`. A check pins the exact colours and that piped output has none. Whether it looks right is his to judge. To undo: change the colours in one place in `tui/`.
- 2026-12-24. In what order do holdouts and builders work? The holdout checks of a phase are written before its builder starts, and real editing sessions are in the first set of checks. The overseeing session passed this on from the first finished run, where 43 holdout checks found a common case that the reviews had missed. To undo: take "Holdouts first" and "Real events first" out of `.github/copilot-instructions.md`.
- 2026-12-24. Which Neovim is the reference? `nvim -u NONE -i NONE -n` with its built-in default mappings kept (`Y` is `y$`, and so on), without matchit, which `--clean` would load. Those mappings are what the owner gets when he types. To undo: clear the mappings in the reference setup and drop them from the engine.
- 2026-12-24. What is in version 1? 367 of 826 commands, listed in `research/spikes/command-index/in.tsv`. Out are CTRL-A and CTRL-X, `gq`, `=`, `g?`, sections, the change list, the undo tree, and every Ex command but `:s` and its repeats, since no intent names them. To undo: move the row to `in.tsv` and build it.
- 2026-12-24. Which of Vim's pattern items? The list in ADR-002. Lookbehind is out and reported as an error. To undo: add the item to the matcher and to the generator.
- 2026-12-24. Who approves the ADRs and the plan? A separate reviewer found ten gaps, all fixed: undo steps close on typed keys only, a step budget so that nothing hangs, what `.` records, marks in undo, one meaning of a character, a wider interface for hosts, counting failing commands apart, a gate for each command, and more save cases. Then both were approved. To undo: edit the ADRs.
- 2026-12-24. What did the first holdout writer leave open? Eleven points about the state, all settled in `check/PROTOCOL.md` the way Neovim reports them. An empty register counts as not set, and pasting one still costs an undo step, as in Neovim. The terminal program adds a missing final newline on `:w`, as Neovim does. To undo: change the protocol and the reader in `check/`.
- 2026-12-24. When is a phase built? `make test` passes every recorded answer of the phase, and fresh cases reach the gate of the plan. Fresh cases may still miss, since they are new each time, but a recorded one may not. To undo: change `check/not-built`.
- 2026-12-24. What may a builder see of the holdouts? Only the counts by intent. `make holdout` prints no more, and the orchestrator runs `holdout/run.py` for the rest. To undo: take `--brief` out of the Makefile.
- 2026-12-24. Is the research gate met? Not to the letter. In order against shuffled was to cover 10,000 cases and covers 4,000 in the spike, 1,998 and 599 in the harness, all equal. A run of 10,000 takes hours on the shared laptop. It is accepted because `make prove` repeats the comparison on fresh cases at every gate, so the count grows. To undo: `make prove COUNT=10000`.
- 2026-12-24. Do accepted differences leave the parity number? No. They are written down in `exceptions/` and still count as misses, so the number cannot be improved by accepting more. To undo: have `check/compare.py` read the folder.
- 2026-12-24. Does the engine know how wide the window is? No. It costs one column for `j` from a long line with wide characters, and a width would bring wrapping into the core. To undo: see `exceptions/wide-character-at-the-window-edge.md`.
- 2026-12-24. What did the second holdout writer leave open? Bracket objects that jump ahead on the line, brackets inside quotes, and `.` after a visual paste follow Neovim, also where the help is silent or says otherwise. A runaway macro ends as CTRL-C would. `:w` and its kind go to the host and do not stop a macro. A backwards range and `:s///c` are errors. Setting the marks `'`, `[` and `<` by hand is out, since the command list has letters only. To undo: edit ADR-002 and the command list.
