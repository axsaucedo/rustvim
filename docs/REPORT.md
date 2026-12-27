# Report

This is the report of the run that built version 1, from December 2026. The project was named `modal-editor-core` then, its crates `engine` and `tui`, and its program `modal`. `STATUS.md`, `RUN.md` and `PH-FEEDBACK.md`, which it names, were working papers and are only in the history.

Run `2026-12-24-modal-editor-core`, from 2026-12-24 17:37 to 2026-12-25 UTC. Version 1 is done: every one of its 15 intents has passing checks. On 7,918 fresh cases the engine ends in the same state as Neovim in 7,903, which is 99.81%. The largest reservation is that no person has used it yet.

[WALKTHROUGH.md](../WALKTHROUGH.md) shows how to try it. A worker who did not know the project followed it from a fresh clone, and all 17 steps worked.

## What was built against the version 1 intents

An editing engine in Rust: about 10,700 lines with no dependencies. A terminal program on top of it, `rustvim`: about 970 lines. The engine covers 367 of the 826 commands in Vim's index.

| Intents | What works | Agreement with Neovim, final run |
|---|---|---|
| 1 motions, 2 `f` and `t` | with counts, over tabs and wide characters | 1,540 of 1,540 |
| 3 operators, 5 insert | any operator with any motion, corrections while typing | 1,789 of 1,795 |
| 4 text objects, 6 visual mode | by character, line and block | 2,232 of 2,235 |
| 7 registers, 8 undo, 9 `.` | with Vim's undo steps | 632 of 636 |
| 10 search, 11 substitute | with Vim's patterns | 884 of 885 |
| 12 macros, 13 marks | | 826 of 827 |
| 14 a file in a terminal | opens, edits and saves one file, shows mode and cursor | the bytes on disk are compared, see below |
| 15 embed the engine | an outside program written from the documentation alone | not a question for Neovim |

Left out on purpose: scrolling, CTRL-A, formatting, windows, and Ex commands other than `:s` and the few that save and leave. A host that wants a text box will miss pasting as one piece, setting a register, placing the cursor, replacing the text while keeping undo, another tab width, and a call for the selected text.

## The checks, and where their answers come from

`make test` replays 3,488 checks and 3,486 pass. The two others are patterns on which Neovim's own two pattern engines disagree. They are accepted, and still count as misses.

| Source of the answer | Checks |
|---|---|
| Neovim, recorded | 2,953 |
| Vim's published help | 183 |
| our own rule only | 352 |

So 3,136 of 3,488 have a source that is not us. Four more kinds of check run beside them:

- `make parity` types fresh cases into live Neovim and the engine. This gives the 99.81%.
- `make holdout` runs checks that no builder has seen: 376 on the engine, 92 on the terminal program, 37 on the outside program. All pass.
- `make stress` types random keys and huge counts. The final run had 846 fresh cases and no failure.
- `make prove` checks the checker. It compares Neovim with itself and plants four faults, and all four are caught.

Three things about the 99.81%:

- **One command was under its limit in that run.** The plan asks for 90% for each command. Insert `CTRL-R CTRL-P` had 17 of 20. Alone, on 299 cases, it has 92.64%. Nearly all its misses are one difference that we chose: three Escapes always lead back to normal mode, and in Neovim they do not.
- **It is one of several runs.** The builder's last two seeds gave 99.70% and 99.76%. My run before the last fixes gave 99.67%, with substitute at 97.60%, under its limit of 98%. That led to one more round of fixes.
- **The cases are made by our generator.** A fuzz over a short list of keys found faults that 8,000 generated cases had not.

The differences that stay are explained in nine files in `exceptions/`. A few single misses have no file.

## What the holdouts found

- **A lost save.** A macro with `:w` and then `:q` neither saved nor left. The outside program led to it. Agreement of 99.6% with Neovim had said nothing, since Neovim cannot be asked about the border between an engine and its host. The engine now waits until the host has saved.
- **Wrong bytes on disk.** Neovim records some stray bytes in a macro after `f`, `t` and `r`. Pasted into a file they were saved as other characters.
- **Two faults of timing** in the terminal program: a new window size that got lost, and a mode drawn without its last letter for one frame.
- **Gaps in the design, before the build.** The writers' open questions settled 11 points of the first phase and 16 of the terminal program.
- **Faults of their own.** The first writer had 10 of 116 answers wrong until Neovim was asked. One later check failed because its runner was one-sided. Its writer corrected it, and not the builder.

## Commits

| What they change | Commits |
|---|---|
| the product | 104 |
| its checks | 93 |
| records | 93 |

A commit that touches two of these counts in both. Merges are not counted, 27 of them. This report is included, and the lines added to `STATUS.md` after it are not.

Four early commits to the product are far too large, the largest with 4,967 lines. The owner's overseer pointed that out in the middle of the run. Of 104 commits to the product, 10 add more than 150 lines. The median is 13.

## Wall-clock time

| Phase | Hours, about |
|---|---|
| Research, ADRs and plan | 2.9 |
| 1 the harness | 1.1 |
| 2 editing text | 1.4 |
| 3 selecting | 2.1 |
| 4 finding and repeating | 2.6, beside phases 3 and 5 |
| 5 the terminal program | 1.2, and 1 for the border to the host |
| 6 closing the gap | 4.9, with the last round |

The gate was passed 13.8 hours after the first commit. The limit was 192. These are read from the times of commits, so waiting is in them.

## What went wrong

- **The shared laptop.** One spike started 16 to 24 processes and slowed ten other runs. After that the limit was two workers with two jobs each.
- **The run looked hung, twice,** for 28 and for 58 minutes. No command hung. The orchestrator waited for its workers without a limit, and from outside that looks like the last command still running. The overseer had to step in both times. Now every wait has an end and says what it waits for.
- **Phase 2 passed its gate with a crash in it.** A review found a panic, hangs and memory without a limit that the comparison had not shown. `make stress` came from that. It then found slow cases in every later phase.
- **The gate of phase 3 passed with 15 text object commands that never did anything.** Random keys on random text mostly do nothing. Phase 6 gave every command at least 20 cases that did something.
- **`make lint` failed once and never again.** The cause is not known. A time limit on the busy machine is likely.
- **Three missing commands can change the text.** `=`, `gq` and `CTRL-W` are not in version 1. The engine ignores them, but not the keys after them, so `=ip` types a `p`. No check covers it, because the generator types only commands that exist. The reader of the walkthrough found it after the last gate. It is written down and not fixed.
- **One line of the research gate was not met.** Order against shuffled was to cover 10,000 cases and covers about 4,000.

## What I would do differently

- Write the outside program first. It is the shortest check here, and it found the worst fault.
- Start random keys and huge counts in phase 2, beside the comparison.
- Count only cases that did something, from the first gate on.
- Let a missing command swallow its motion, and check that.
- Give the size of a commit as a number in the first brief.
- Judge a command on 100 cases and not 20. With 20, three misses fail it, and that is partly luck.
- Never wait without a limit.

## What only the owner can judge

- The look, in a ph pane with the light on and in a plain terminal. Nobody has seen either. The pictures come from a pseudo-terminal.
- Whether it feels like Vim under his hands. Nobody has typed in it.
- Whether stray macro bytes should reach a file, as in Neovim. The file then does not open again in `rustvim`. See `DECISIONS.md`.
- Whether anything will use the engine. ADR-001 says that work on it stops if nothing does within a month.

## Feedback on ph

Panes were good for long checks: start, wait with a limit, read the log. The rest is in `PH-FEEDBACK.md`. In short:

- `ph wait --text` returns on old text that is still on the screen. A way to wait only for new text would remove the trap.
- A pane says "working" both for an agent that waits for its helpers and for one that is stuck. What it waits for, and since when, would have saved two interruptions.
- Helpers inside an agent's own session do not show in ph.
- ph does not show the load or the number of processes below a pane. That would have shown the overload early.
