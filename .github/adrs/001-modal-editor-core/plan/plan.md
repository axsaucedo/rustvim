# Plan

Status: approved 2026-12-24 by the orchestrator after a separate review. Phase 1 is done.

Six phases. Each ends in something that works. At most two workers run at once: one builder, and one holdout writer who is a phase ahead.

Every phase goes the same way. The holdout writer turns the intents into sessions with answers and hands in open questions. The questions are settled in the design. The builder writes the first checks, which fail, then the feature. The orchestrator merges, runs `make test`, the holdouts and a fresh `make parity` itself, and only then opens the next phase.

| Phase | Intents | What works at the end | Gate |
|---|---|---|---|
| 1. Harness | none | `make parity` types fresh cases into Neovim and into an engine that can only hold text. `make test` replays recorded answers. | Neovim against itself gives 100%, also in shuffled order. The empty engine fails nearly everything. A planted fault in the comparison is caught. |
| 2. Editing text | 1, 2, 3, 5, 7, 8, 9 | Moving, operators, insert, registers, undo and `.` | Each family 95% on fresh cases, and no row of the command index under 80% or never tried. |
| 3. Selecting | 4, 6 | Text objects, and visual mode by character, line and block | The same, mixes too: visual then `.`, blocks over tabs and wide characters. Phase 2 has not dropped. |
| 4. Finding and repeating | 10, 11, 12, 13 | Search, substitute, macros and marks | The same, for all families, mixes too: `cgn` then `.`, macros with undo. |
| 5. The terminal program | 14, 15 | Open, edit and save a file, in the phactory look. A tiny outside program uses the library. | A real pty session leaves the same bytes on disk as Neovim, also for a file without a final newline, an empty one, CRLF, tabs and UTF-8. Invalid UTF-8 is refused and left untouched. The outside program is written by the holdout writer from the public docs alone. The exact colours are there, and piped output has none. |
| 6. Closing the gap | all | Nothing new | 99.5% on fresh cases with all families mixed, none under 98%, no row under 90%, at most 20 exceptions, all holdouts pass. Vim is asked as a second opinion on what is left. |

Phases 5 and 6 can overlap, since one draws and the other corrects.

**How it is verified.** A case is a text and keys. The state after every key can be read, so a session is checked at several points and not only at its end. Checks drive the replay program or the terminal program from outside. `make test` prints how many checks come from a live program, from its recordings, from the published help, and from our own rule alone.

**Real sessions.** The first checks of phases 2 to 4 are ordinary edits on real files from this repository and from the system: rename a word, move a function, fix a typo with `.`, indent a block, reorder lines, clean up a table with a macro. They are typed key by key and Neovim gives the answer.

**Load.** One Neovim is kept running and reset between cases, at most two at once. A gate runs 500 fresh cases per family. A longer run is split into chunks of under ten minutes.

**When to stop and rethink.** A family that stays under 90% after its phase, a case that needs the engine to know about the harness, or a reset that turns out to leak.
