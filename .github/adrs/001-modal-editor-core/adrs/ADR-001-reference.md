# ADR-001: Neovim, typed, is the judge

Status: accepted 2026-12-24 by the orchestrator after a separate review.

Neovim 0.11.5 decides whether the engine is right, given the same text and the same keys. Where Vim differs, Neovim wins, since it is the one the owner uses. Vim 9.1 is a second opinion that raises an alarm and is never the answer.

## How it is asked

- Keys are typed over RPC, one at a time, the next only after Neovim has read the last. `:normal!`, `-s` and all keys at once each give wrong answers, above all about undo.
- Neovim runs with `--embed -u NONE -i NONE -n`, a screen of 80 by 24, the options in `check/options.vim`, and all its folders inside `./tmp`. It never sees the owner's files. `inccommand` is empty, the one value that is not Neovim's default, since the preview changes marks.
- One Neovim is kept running and reset between cases.
- Generated keys never include a command that runs a program, writes a file or leaves the editor. The list is in the command index.

## What is compared

Text and its final newline, mode, cursor, wanted column, registers with their type, marks, the last visual area, and the walk of undo to the bottom and redo back up. Each generated case ends with a few probes (`.`, `n`, `;`, `gv`, `p`), which bring hidden state into the text. Not compared: the cursor while a pattern is typed, and the jump mark when it equals the cursor, since Neovim itself is unsteady there.

## How it is counted

- Fresh random cases come from a new seed on each run, so a lookup table cannot pass.
- A case counts when either side changed something. Commands that fail in Neovim are reported on their own line, since `dfx` without an `x` must do nothing.
- Agreement is printed for each family and for each row of the command index, with the rows that were never tried.
- **Done** is 99.5% over all, no family under 98%, no row under 90% with at least 20 cases each, and at most 20 accepted differences.
- Every accepted difference is a file in `exceptions/` with its shortest case and its reason. Where Neovim breaks its own help, we still follow Neovim.

## Other checks

- Real editing sessions on real files come before random cases in every phase.
- A separate worker writes the holdout checks of a phase from the intents before its builder starts.
- `make test` replays recorded answers in seconds and needs no Neovim. `make parity` asks live.
- The harness is Python with its standard library and shares no code with the engine.

## When this stops

If nothing has adopted the engine within a month of version 1, work on it stops. The number can climb for weeks with no user, and a perfect check does not replace one.
