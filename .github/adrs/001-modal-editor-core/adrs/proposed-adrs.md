# Proposed ADRs

Two decisions carry version 1. Each has one recommendation. Numbers from the reference spikes go in when those pages are merged.

## ADR-001: Neovim, typed, is the judge

**What decides whether the engine is right?** Neovim 0.11.5, given the same text and the same typed keys.

- Keys through `:normal!`: fastest, but wrong about undo and mappings. No.
- **Keys typed over RPC into one Neovim that is reset between cases: recommended**, on condition that the typed-reference spike shows the reset leaks nothing.
- Keys typed into a terminal: slow. It stays as the proof of the route above.

**Language of the harness.** Python with its standard library, since the spikes already work in it and it cannot share code with the engine. Rust would be a rewrite for no gain.

**How a check runs.** `make test` replays recorded answers and needs no Neovim. `make parity` makes fresh random cases from a new seed, asks both, shrinks each difference and prints the share that agrees for each family. A new seed on each run means a lookup table cannot pass.

**Real sessions beside random cases.** The first checks of each phase are ordinary editing sessions on real files, typed key by key, with Neovim's answer. Random cases come after them. In another run 10,000 random cases passed while one real use gave a silent wrong answer.

**Holdouts come first.** A separate worker writes the holdout checks of a phase from the intents before its builder starts, and that worker's open questions are settled in the design first.

**What counts as done.** 99.5% on fresh cases, no family under 98%, counted only over cases where the command changed something. Every accepted difference is a file in `exceptions/` with its reason. More than 20 of them and the run may not claim success.

**Stop rule.** If nothing has adopted the engine within a month of version 1, work on it stops. The number can climb for weeks with no user, and a perfect check does not replace one.

## ADR-002: One small engine with no dependencies

**Text.** A list of lines, not a rope. Test files are small, and Vim's own rules are about lines.

**Keys.** Keys go in one at a time. Unfinished commands wait in the engine, so a caller never blocks, and the mode can be read after every key. A macro puts its keys in front of the queue.

**Undo.** Each step keeps the lines it replaced and the cursor, as Vim does, since Vim's cursor after an undo follows from the changed lines.

**Patterns.** Our own small backtracking matcher for a listed subset of Vim's syntax. A regex crate has other rules and is on the forbidden list.

**Dependencies.** The engine has none. The terminal program may use `crossterm` for the terminal alone. `FORBIDDEN.md` names Vim engines, regex crates, text-editing widgets, ropes and any call to Vim or Neovim from `engine/` or `tui/`.

**Shape.**

```
engine/      the library, and a small program that replays cases from its input
tui/         the terminal program, in the look of research/look.md
check/       generator, Neovim driver, comparer, shrinker, in Python
recorded/    Neovim's answers
holdout/     checks by a separate worker
exceptions/  accepted differences, one file each
```

**Interface.** Make an editor from text, send keys, read text, cursor, mode, registers and marks. Nothing else is public.
