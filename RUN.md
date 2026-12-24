# The run

Run id: `2026-12-24-modal-editor-core`. Started 2026-12-24. You are the orchestrator of an autonomous run that builds the editing engine of a Vim-like editor (motions, operators, text objects, registers, undo, search, macros) as a library with a minimal terminal front end, from an empty repository to a working version 1.

The owner has approved the project and is not at the keyboard. Do not wait for anyone. Work until version 1 is done or the limits below are reached.

## Input

`.github/adrs/001-modal-editor-core/research/portfolio-page.md` is the research page for this project: what it is, the features of version 1 written as intents, where each check gets its expected answer, what exists already, the stack, the decisions you would normally ask the owner with a default for each, and the risks. It was desk research: check what it claims before relying on it. The estimate there is 4 to 6 days.

## Notes for this project

- Headless Neovim is the reference, keystroke sequence by keystroke sequence, with Vim as a second reference. The research measured about 330 cases a second, and found that replaying keys by script instead of typing them changes about 10% of answers, nearly all about undo, and that Vim and Neovim agree on 99.75% of random cases only once their options match. Your first gate is a reference harness you can trust, including those two traps.
- Use the owner's installed nvim and vim read-only, always with a clean config (-u NONE or equivalent) and never his own config or data directories.
- Generated cases must be fresh on each run so a lookup table cannot pass.
- The research page proposes a stop rule in case nobody uses the result. Adopt it and state it in ADR-001.

## The process

Use the `workflow-automations:repo-new-adr-rpi` skill, in the folder `.github/adrs/001-modal-editor-core/`, from research through ADRs and plan to the build. Two changes to it, because nobody is here:

- Where the skill says to wait for the owner's approval of a `proposed-*.md`, have a separate worker review the proposal against the research page and this brief, fix what it finds, then approve it yourself and record that in `DECISIONS.md`.
- Research is hands-on. Run spikes, each testing one thing with the smallest code that can.

Order of work:

1. **Research.** Check the research page's key claims with spikes. The first gate is the reference: show it is right where you will use it.
2. **ADRs.** As few as the decisions need, three at most.
3. **Plan.** Phases, each ending in something that works, with how it is verified.
4. **Build.** The checks before the features. One phase per worker brief. At each phase gate read the worker's report, run the checks yourself on the merged result, and only then go on.
5. **Close.** When every version 1 intent has a passing check, write `REPORT.md` and stop.

## Workers

Delegate building and research to subagents on the Opus model, each in its own worktree, each with a brief that carries the run id and the rules from `.github/copilot-instructions.md`. At most four at once. You hold the record, review their work and merge it. A worker's claim that something passes is not enough: run the checks yourself.

## Reporting

Keep `STATUS.md` current, rewritten at every phase gate, always in three parts and nothing else:

1. **What landed** since the last report.
2. **What to try**, each with the exact command.
3. **Decisions taken in the owner's place**, each with what was chosen and how to undo it, and anything waiting on him.

At the end write `REPORT.md`: what was built against the version 1 intents; the checks and how many have a source of truth that is not us; what the holdouts found; commits counted as product, checks and records; wall-clock time per phase; what went wrong; what you would do differently; and the feedback on ph.

## Limits

- Stop and write `REPORT.md` when version 1 is done. Do not add features beyond it.
- Stop and report if 192 hours of wall-clock time have passed since the first commit, whatever state the work is in.
- If the same step fails three times, stop repeating it: record it, take another route or park it.
- If the research page turns out to be wrong in a way that changes what version 1 is, write the finding in `DECISIONS.md`, choose the smaller honest version, and go on.
