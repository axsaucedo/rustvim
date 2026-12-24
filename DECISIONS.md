# Decisions taken in the owner's place

One entry per decision: the question, what was chosen, why, and how to undo it. Newest last.

## Waiting on the owner

Nothing yet.

## Taken

- 2026-12-24. The repository is private on the owner's personal account, named `modal-editor-core`. He approved both.
- 2026-12-24. Who approves a proposal when nobody is here? A separate worker reviewed the research proposal and found seven gaps, chiefly that the gate could pass without touching the hard features and that the compared state was not defined. All seven were fixed and the proposal was approved. To undo: reopen `research/proposed-research.md`.
- 2026-12-24. How many workers at once? `RUN.md` allows four. The owner's overseeing session lowered it to two, with two parallel jobs each, because the laptop is overloaded. To undo: take "Share the machine" out of `.github/copilot-instructions.md`.
- 2026-12-24. Which Neovim is the reference? `nvim -u NONE -i NONE -n` with its built-in default mappings kept (`Y` is `y$`, and so on), without matchit, which `--clean` would load. Those mappings are what the owner gets when he types. To undo: clear the mappings in the reference setup and drop them from the engine.
