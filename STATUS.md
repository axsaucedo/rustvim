# Status

Run `2026-12-24-modal-editor-core`. Phase: 2 of 6, editing text.

## What landed

- The harness. It types the same keys into one kept Neovim and into the engine, compares text, cursor, registers, marks and undo, and shortens each difference. Neovim agrees with itself on 599 of 599 cases, and four planted faults are all caught.
- An engine that holds a text and does nothing yet. It agrees on about 1% of cases, as it should.
- 1,716 recorded or published answers that wait for their phases, and 21 real editing sessions.
- 122 holdout checks for phase 2.

## What to try

- `make prove COUNT=600` checks the checker, in about 2 minutes.
- `python3 check/check.py one 'one two\n' 'dwu'` shows one case in Neovim and in the engine.
- `make test` replays the recorded answers of the phases that are built.
- The look: `make look` will show the terminal program with a sample file. It arrives in phase 5 and does not work yet. Only the owner can judge it.

## Decisions taken in the owner's place

See `DECISIONS.md`, each with how to undo it. The newest: a phase counts as built only when every recorded answer passes, and builders see only the counts of the holdouts. Nothing waits on him.
