# Status

Run `2026-12-24-modal-editor-core`. Phase 2 of 6 is done. Phase 3, selecting, is next.

## What landed

- The engine edits. Moving, jumping to a character, operators, insert, registers, undo and redo, and `.` work: 5,332 lines of Rust with no dependencies.
- It agrees with live Neovim on 1,491 of 1,498 fresh cases (99.53%), run by the orchestrator on seed 41f703fa. The lowest family is registers with 98.28%, the lowest command `zy` with 11 of 13.
- All 837 recorded and published answers of this phase pass, and all 119 steps of the real sessions.
- All 122 holdout checks pass. Their writer never saw the engine, and its builder never saw them.
- Weak spot: insert `CTRL-G U` changed something in only 8 of 150 cases, all of which agree. The generator has to reach it better before the end.
- One accepted difference, in `exceptions/`.

## What to try

- `python3 check/check.py one 'one two three\n' 'dwwP.u'` shows one case in Neovim and in the engine. Change the text and the keys.
- `make parity PHASE=2` asks both about 800 fresh cases, in about a minute.
- `make test` and `make holdout` take seconds.
- The look: `make look` will show the terminal program with a sample file. It arrives in phase 5 and does not work yet. Only the owner can judge it.

## Decisions taken in the owner's place

See `DECISIONS.md`, each with how to undo it. The newest: the engine has no window width, accepted differences still count as misses, and the research gate was met with a smaller sample. Nothing waits on him.
