# Walkthrough brief

From the overseeing session, on the owner's request of 2026-12-25: "I want a page that walks me through how to test each of the projects, and walks me through the features to test that are available. Starting with an overview of what was built (brief) with arch overview and screenshots."

You built this project, so you write its walkthrough. The overseer puts the eleven walkthroughs into one page. Keep the run id of your run on every commit.

## What to produce

1. `WALKTHROUGH.md` at the root of the repository, with exactly these sections in this order:
   - `## What it is`: three or four sentences. What it does, for whom, and what it is checked against.
   - `## How it is built`: the architecture in at most 150 words and one diagram. The parts, what flows between them, where state lives, what is deliberately not there. The diagram is a picture file (see below), not ASCII art.
   - `## Set up`: the exact commands from a fresh clone to a working program, each with how long it takes. Say what must already be installed.
   - `## Feature tour`: one `### N. Name` per feature a person can try, in the order he should try them, quickest and most impressive first. Every step has: the exact command or keys; a picture of what he should see; one line on what counts as right; one line on what would show it is broken. Cover every intent of version 1 that works. 8 to 20 steps.
   - `## Try it on your own things`: the first safe thing to do with his real repositories, notes or files, what it reads and what it writes, and how to undo it. Say plainly where it has never been tried.
   - `## What is not there`: what does not work or was left out, in plain words, and anything only he can judge (the look under ph's shader, for example).
   - `## If something looks wrong`: where the checks are, the one command that runs them, and which file to read first.
2. Pictures under `docs/walkthrough/`, named `NN-short-name.svg` or `.png`, referenced from the Markdown with relative paths and a real alt text.

## Rules for the pictures

- **Every picture comes from really running the program in this session.** Never draw or type one by hand, and never reuse one from before the last merge.
- For a terminal program: run it in a pseudo-terminal (or a pane of a ph daemon of your own, never the owner's), capture what it prints with its colours, and turn that into an SVG with a small script of your own in `docs/walkthrough/render.py` (no dependencies, monospace cells, 24-bit colours, the same very dark purple ground as the look). Commit the script. If your project already has a way to make pictures of its screens, use it.
- For a program that makes pictures (the 3D engine, the page engine): use its real output files, and put the reference beside ours where there is one.
- Under each picture say what it is in one line: the command, the size of the terminal, and that it is a rendering of the program's real output and not a photograph of a window. The shader of ph is not in it.
- At most 25 pictures and 6 MB in all. A film may be one short GIF or a strip of frames.

## Rules for the words

- **Run every command in the walkthrough on a fresh clone in ./tmp before you write it down,** and correct what does not work. A walkthrough that fails at step 2 is worse than none.
- Use small throwaway inputs that you create or that are already in the repository. Do not touch the owner's real repositories, notes, sessions, accounts or his ph. Where the best demonstration needs his real things, describe it under "Try it on your own things" and do not run it.
- Plain short sentences, present tense, no em-dashes, straight quotes, no hard-wrapped Markdown. Write for him sitting at this Mac in a ph pane.
- Do not copy the report. The report says how the run went; this says how to use and judge what exists.

## How to work

- All rules of `.github/copilot-instructions.md` hold: worktree and merge, very small commits with a conventional subject and a body that says why and how it was verified, the run trailer, two workers and two jobs at most, no listing of variables, no `cd` in shared commands, stop what you start.
- Commit as you go: the render script, then the pictures with the section they belong to, a few steps at a time. Not one commit at the end.
- Have a worker who did not write it follow `WALKTHROUGH.md` from a fresh clone, step by step, and fix every place where it got stuck. Record what it found in the learnings.
- Time: aim for 45 minutes, stop at 90 with what you have and say what is missing at the top of the file.
- If your run is still building: finish the phase you are in first, then do this before or with your close, for whatever works by then.
- When it is merged and pushed to main, add one line "Walkthrough: done" with the commit hash to `STATUS.md`. That is how the overseer knows.
