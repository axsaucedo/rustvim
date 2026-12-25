# Status

Run `2026-12-24-modal-editor-core`. Phase 3 of 6 is done. Phases 4 (search, substitute, macros, marks) and 5 (the terminal program) are being built.

## What landed

- Text objects, and visual mode by character, line and block. The engine has 7,000 lines of Rust and no dependencies.
- It agrees with live Neovim on 1,695 of 1,706 fresh cases (99.36%), run by the orchestrator on the merged result. No family is under 98.9%.
- Weak spot: 15 text object commands never did anything in those cases, so the number says little about them. The builder ran some of them alone, and they agree. The generator gets better texts in phase 6.
- A reviewer found a crash, two hangs and memory without end that the comparison had not shown. All are fixed, and `make stress` looks for more. Several runs with over 18,000 cases find nothing.
- All 253 holdout checks for the features built so far pass. 122 more wait for phase 4, and 90 for the terminal program.

## What to try

- `python3 check/check.py one 'say (one, two) now\n' 'fnci(x<Esc>u'` shows one case in Neovim and in the engine.
- `make parity PHASE=3` asks both about 800 fresh cases.
- `make stress SECONDS=60` tries to break the engine.
- The look: `make look` will show the terminal program with a sample file. It arrives with phase 5 and does not work yet. Only the owner can judge it.

## Decisions taken in the owner's place

See `DECISIONS.md`, each with how to undo it. The newest: `:w` refuses when the file changed on disk, one key may do 30 million bytes of work before the engine stops it, and accepted differences still count as misses. Nothing waits on him.
