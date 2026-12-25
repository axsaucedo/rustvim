# Working in modal-editor-core

This repository is built by an autonomous run. The owner is not at the keyboard. Nobody will answer a question, so nothing here waits for one.

- **Keep it simple.** The simplest thing that works: no frameworks, no abstractions for a future nobody asked for. Fewer files and fewer lines win.
- **Read first.** `RUN.md` is the brief for the run. The design record is in `.github/adrs/001-modal-editor-core/`: research, ADRs, plan, learnings. `DECISIONS.md` lists every choice made in the owner's place. `STATUS.md` is where the run reports.
- **Run id.** This run is `2026-12-24-modal-editor-core`. Every commit body ends with the line `Run: 2026-12-24-modal-editor-core`. Every worker brief states it.
- **Commit eagerly, in very small steps.** One logical change per commit, as soon as it works and its checks pass. Conventional subject (`feat:`, `fix:`, `test:`, `refactor:`, `docs:`, `chore:`, `build:`) and a body that says why and how it was verified. Never batch a session's work into one commit.
- **Small commits, with a number.** Commit each working step on its own: one motion, one command, one module, with its check. Aim for under about 150 lines of product code in a commit, and never one commit for a phase. Do not rewrite history to get there.
- **Branches.** Workers build in git worktrees under `.github/worktrees/<slug>` (gitignored), one branch each. The orchestrator merges into main with `git merge --no-ff` after the checks pass on the merged result, removes the worktree in the same step, and pushes main to origin.
- **Checks come before features.** A feature arrives with checks that fail before it and pass after. A check drives the real program from outside and looks at what it does across several steps. No tests of one function in isolation unless something must be pinned, and then the reason is in a comment.
- **Say where each expected answer comes from.** Every check names its source of truth: a real program run live, recorded real data, a published specification, or only our own rule. Prefer the first three. `make test` reports the count of each.
- **Prove the reference first.** Before relying on a reference program, show it is right in the cases you use, and record where it is wrong.
- **Never weaken, skip or delete a check to make it pass.** If you think one is wrong, say so in `DECISIONS.md` and leave it.
- **Holdouts.** `holdout/` holds checks written by a separate worker from the intents, not by the worker that builds the feature. A builder never reads or edits that folder.
- **Holdouts first.** The holdout checks of a phase are written before its builder starts, and the writer's open questions go back into the design before the build.
- **Real events first.** The first set of checks of a phase holds the real event and not only generated cases: real files edited with ordinary keys typed one at a time, and for the terminal program a real pty, a real save and the bytes on disk.
- **Never change directory.** No `cd` in a script or a shared command. Use full paths, `git -C` or `make -C`, so no shell ends up in `holdout/` or another worker's folder.
- **Forbidden dependencies.** `FORBIDDEN.md` lists what may not be borrowed, so the run cannot import the hard part. `make lint` fails if one appears.
- **Count three things, not one.** Changes to the product, to its checks, and to records. `make count` prints them.
- **Decisions.** Where you would ask the owner, take the default the research page gives, or the simplest reversible choice, and add a line to `DECISIONS.md`: the question, what you chose, why, and how to undo it. If something truly cannot go on without him, write it under "Waiting on the owner" and carry on with everything else.
- **Learnings.** Append what surprised you, broke, or would change a decision to the current phase's file under `.github/adrs/001-modal-editor-core/learnings/`, one dated line each.
- **phactory.** You run in a pane of ph, the owner's terminal multiplexer for agents. Run `ph skill` once and use ph to run long commands beside you and to start and wait for helpers where that fits. Whenever ph gets in your way, lacks something or surprises you, add a dated line to `PH-FEEDBACK.md`. That file is one of the things this run is for.
- **Machine safety.** Temp files go in `./tmp` (gitignored). Never touch the owner's ph daemon or `~/.ph`, his tmux, terminal, shell rc, editor config, agent settings, other repositories, or any real account or live service. No sudo. Do not install system packages; a missing tool is recorded under "Waiting on the owner". Stop every process you start.
- **No secrets on screen.** Never print or list environment variables, tokens, keychains or credential files. No `env`, `printenv`, `set` or `export -p`, and no dumping of variables by prefix. If you must know about one, test only whether it is set and never show its value.
- **Check a name before you run it.** Never start a program by a bare name before `type NAME` shows that it is not the owner's alias or function for a real account or profile.
- **Share the machine.** Eleven runs share this laptop. At most two workers at once. Every build, test, spike, fuzz or generated-case run uses at most two parallel jobs (`cargo build -j 2`, `make -j 2`, a pool of 2) and never starts hundreds of short processes at once. Keep a reference program running and reuse it where you can instead of starting one per case. Under this load a timeout in a check is suspect: run it again alone before you call it a failure.
- **Nothing long in the foreground.** A command that can take more than a minute runs in a ph pane or in the background and is waited for with a timeout. Every call to an editor or to the engine has a time limit, so a check fails and never waits.
- **The look.** Everything drawn on a screen follows the purple neon look of phactory, not a plain default. The values and rules are in `.github/adrs/001-modal-editor-core/research/look.md`: phactory's two neon colours in a ph pane, purple, blue and hot pink on very dark purple elsewhere, motion in 200 ms, its spacing. Output to a pipe, a file or `--json` stays plain. A check pins the exact colours and that plain output has none.
- **Writing.** Short plain sentences, present tense, no em-dashes, straight quotes, no hard-wrapped Markdown. Code comments say why, not what.

## Commands

Run everything through `make`; `make` alone lists the targets. The run adds `setup`, `build`, `run`, `test`, `lint` and `count` as it builds them.

## Agent instruction files

`.github/copilot-instructions.md` is the one real file. `CLAUDE.md` and `AGENTS.md` at the root are symlinks to it. Only ever edit the real file.
