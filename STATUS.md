# Status

Run `2026-12-24-modal-editor-core`. Phases 1 to 5 of 6 are done. The last one closes the gap to Neovim and adds no features.

## What landed

- Search with Vim's patterns, substitute, macros and marks. All 13 engine features are in: about 10,200 lines of Rust with no dependencies.
- The terminal program: it opens, edits and saves one file, in the phactory look. 934 lines.
- Agreement with live Neovim on 1,826 of 1,833 fresh cases (99.62%) over all families, run by the orchestrator on the merged result before the terminal program came in. The lowest family is macros with 98.05%.
- Holdout checks: 374 of 375 for the engine, 90 of 90 for the terminal program. The one that fails is about stray bytes that Neovim itself records in a macro. Its writer is judging whether the check or the engine is wrong.
- Weak spot: 30 of the commands, nearly all text objects, never did anything in those cases. Phase 6 starts with that.
- Two accepted differences, in `exceptions/`.

## What to try

- **`make look`** opens a copy of a sample file in the terminal program. Only the owner can judge the look. Try it in a ph pane and in a plain terminal. `:q!` leaves. No worker has seen it in a real ph pane with the light on.
- `make run FILE=notes.txt` edits a file. `:w` saves, `:q` leaves.
- `make pictures` draws its screens into `./tmp/pictures`.
- `make parity` asks Neovim and the engine about 800 fresh cases.
- `make test` replays 2,607 checks without Neovim. `make stress` tries to break the engine.

## Decisions taken in the owner's place

See `DECISIONS.md`, each with how to undo it. The newest: `signal-hook` is allowed in the terminal program, patterns where Neovim's own two engines disagree are an accepted difference, and `:w` refuses when the file changed on disk. Missing on purpose: scrolling keys such as CTRL-D and `zz`, CTRL-A, and Ex commands other than `:s`. Nothing waits on him.
