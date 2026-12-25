# Status

Run `2026-12-24-modal-editor-core`. Version 1 is done. `REPORT.md` closes the run.

## What landed

- All 15 intents of version 1: the engine as a Rust library with no dependencies, and `modal`, which opens, edits and saves one file.
- Agreement with live Neovim on 7,903 of 7,918 fresh cases (99.81%), run by the orchestrator on the merged result. The lowest family is registers with 99.16%.
- One command, insert `CTRL-R CTRL-P`, had 17 of 20 in that run, under its limit of 90%. Alone on 299 cases it has 92.64%.
- `make test`: 3,486 of 3,488. The two misses are accepted patterns. All 505 holdout checks pass.
- Nine files in `exceptions/` explain the differences that stay.
- Walkthrough: done, 993b042. `/Users/asaucedo/Programming/agentic/modal-editor-core/WALKTHROUGH.md` has 17 steps with pictures. Every block has absolute paths and runs from any folder. A worker who did not know the project followed it from a fresh clone.

## What to try

- **`/Users/asaucedo/Programming/agentic/modal-editor-core/WALKTHROUGH.md`** leads through every feature, quickest first.
- **`make -C /Users/asaucedo/Programming/agentic/modal-editor-core look`** opens a copy of a sample file. Try it in a ph pane and in a plain terminal. `:q!` leaves.
- `make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/notes.txt` edits a file. `:w` saves, `:q` leaves.
- `make -C /Users/asaucedo/Programming/agentic/modal-editor-core parity COUNT=100` asks Neovim and the engine about fresh cases.
- `make -C /Users/asaucedo/Programming/agentic/modal-editor-core test` replays the recorded answers without Neovim. `make -C /Users/asaucedo/Programming/agentic/modal-editor-core stress` tries to break the engine.

## Decisions taken in the owner's place

The decisions are in `DECISIONS.md`, each with how to undo it. Four things are worth a look:

- Stray bytes of a macro that is pasted into a file are saved as Neovim saves them. The file then does not open again in `modal`.
- Three Escapes always lead to normal mode. In Neovim they sometimes do not.
- `=`, `gq` and `CTRL-W` are not in version 1, but the keys after them still count: `=ip` types a `p`. This is written down and not fixed.
- Scrolling keys such as CTRL-D and `zz` are not in version 1, since the engine knows no window.

Waiting on the owner: only the look, which nobody but they can judge.
