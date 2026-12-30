# The checks

Scope: `check/`, `recorded/`, `holdout/`, `exceptions/`

The checks drive the real programs from outside and compare what they do over many keys. They are Python with its standard library and share no code with the engine. `check/PROTOCOL.md` is the way they talk to it.

## Neovim, typed, is the judge

Neovim 0.11.5 decides whether the engine is right, given the same text and the same keys. Where Vim differs, Neovim wins, and where Neovim breaks its own help, we still follow Neovim.

Why: a program that runs can be asked about any case, and its help cannot.

## Keys are typed into one kept Neovim over RPC

- Keys are typed over RPC, one at a time, the next only after Neovim has read the last. `:normal!`, `-s` and all keys at once each give wrong answers, above all about undo.
- Neovim runs with `--embed -u NONE -i NONE -n`, a screen of 80 by 24, the options in `check/options.vim`, and all its folders inside `./tmp`. It never sees your own files. `inccommand` is empty, the one value that is not Neovim's default, since the preview changes marks.
- One Neovim is kept running and reset between cases.
- Generated keys never include a command that runs a program, writes a file or leaves the editor. The list is in the command index.

## A case compares the whole state, not only the text

Text and its final newline, mode, cursor, wanted column, registers with their type, marks, the last visual area, and the walk of undo to the bottom and redo back up. Each generated case ends with a few probes (`.`, `n`, `;`, `gv`, `p`), which bring hidden state into the text. Not compared: the cursor while a pattern is typed, and the jump mark when it equals the cursor, since Neovim itself is unsteady there.

## Agreement is counted on fresh random cases, and misses stay in the number

- Fresh random cases come from a new seed on each run, so a lookup table cannot pass.
- A case counts when either side changed something. Commands that fail in Neovim are reported on their own line, since `dfx` without an `x` must do nothing.
- Agreement is printed for each family and for each row of the command index, with the rows that were never tried.
- **Done** is 99.5% over all, no family under 98%, no row under 90% with at least 20 cases each, and at most 20 accepted differences.
- Every accepted difference is a file in `exceptions/` with its shortest case and its reason.

## Recorded answers replay without Neovim

- `check/sessions/` holds editing sessions on texts, nearly all of them real, which are in `check/texts/`.
- `make test` replays recorded answers in about a minute and needs no Neovim. `make parity` asks live.
- `make all` plays lint, the checks and 3000 fresh cases against Neovim, and is for a change that is nearly done. Its parts run side by side, each in a process of its own: a screen check mostly waits, and each Neovim serves one process. It is red when a part fails or doesn't end in 15 minutes, when fewer than 99.5% agree, when half of a row is wrong, or when somebody writes a file that isn't prose while it runs. A family with at least 20 cases is red under 90% there and not under the 98% of a full measurement, which a small family misses by chance. The live steps of real sessions are the same each time, so one that disagrees is red.
- `make test-all` plays every check there is, and a merge or a release needs it and `make lint`. It adds to `make all` what was only started by hand: `make patterns`, which has to agree in 99.5% too, `make prove`, a stress of 60 seconds, the holdout's checks asked of Neovim, for the engine and for the screen, its emulator against Neovim, and its planted faults. At most `JOBS=4` parts run side by side, and those that measure time come after them, one after the other. The Makefile names what isn't in it and why.
- `make quick` plays only the parts that belong to the files that differ from main, without Neovim, clippy, the documentation, the stress, and the holdout unless it differs. A change to the engine plays the screen too, since the terminal program shows it, and a file that `check/all.py` doesn't know plays both. It is for the time between two keystrokes of work and replaces nothing.
- Every check says where its answer comes from: Neovim live, Neovim recorded, the published help, or only our own rule. `make test` counts each.
- `make prove` checks the checker: Neovim against itself, and planted faults that have to be found.

## The holdout checks are written apart from the code

`holdout/` holds checks by somebody who did not build the feature. Who builds one does not read or edit them. `holdout/embed/` is an outside program that uses the engine as a dependency.

Why: checks by the builder share the builder's misunderstandings.
