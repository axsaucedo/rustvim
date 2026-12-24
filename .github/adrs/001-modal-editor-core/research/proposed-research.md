# Proposed research

## The question

Can a headless Neovim tell us, for any key sequence in version 1, exactly what our engine should do, and what has to be written down before its answer can be trusted?

Everything else in version 1 follows from that answer. The features are Vim's and are not in doubt.

## What exists already

The [portfolio page](portfolio-page.md) holds the desk research. It names Neovim 0.11.5 as the reference and Vim 9.1 as the second opinion. It reports two traps: keys replayed by `:normal!` answer undo wrongly, and the two editors agree only when their options match. Its scripts carry state from one case to the next, compare only two registers and no marks, and use about 60 commands. So its numbers are a starting point and not yet a proof.

## Spikes

Each spike tests one thing with the smallest code that can, leaves its script in `research/spikes/<name>/` and its result in `research/spikes/<name>.md`.

1. **typed-reference.** Hypothesis: keys sent with `nvim_input` over RPC give the same answer as keys typed into a real terminal, every time. Compare three routes on the same fresh random cases: RPC, a real pty, and `:normal!`. Find out whether a read over RPC can overtake keys that are still waiting, what must be reset so that no case affects the next one, and how many cases a second are left after that. Include cases that end in the middle of a command, in insert mode, in visual mode, and in an error.
2. **two-references.** Hypothesis: with the options written down, typed Vim and typed Neovim agree on nearly all cases, undo included. Vim takes typed keys with `-s` or on a pty. Every difference left is classified and looked up in the help, so that we know where each one is wrong or merely different. The result is one options file for both.
3. **command-index.** Read Neovim's own `index.txt` and list every normal, visual, operator-pending, insert and command-line command. Mark each one as in version 1 with its intent and family, or out with the reason. Mark those that must never be generated, since they run a shell, write files or leave the editor. This list becomes the generator's vocabulary and the measure of what is covered.

A fourth question needs no spike: which crates the engine may use. The default is none, and `FORBIDDEN.md` says what may never appear.

## What the reference is

Neovim started with `-u NONE -i NONE -n`, not `--clean`, since `--clean` loads matchit and that remaps `%`. The default mappings that are built into Neovim stay, because they are what the owner gets: `Y`, `&`, `Q`, insert CTRL-U and CTRL-W, visual `*`, `#` and `@`. Vim gets the same mappings in its options file. `gc` and the diagnostic mappings are out of version 1. The window is fixed at 80 by 24.

## What is compared

- text, cursor line and byte column, wanted column, and mode
- registers `"`, `0` to `9`, `-`, `a` to `z`, `.` and `/`, each with its type
- marks `a` to `z`, `[ ] < > ^ .` and the jump mark, and the last visual area with its mode
- undo: walk `u` to the bottom and CTRL-R back up, and compare text and cursor at each step
- when the editor waits in the middle of a command, reads would hang. `nvim_get_mode` is asked first, and "pending" is then the answer

## Gate

Research is done when all of these hold.

1. The same 10,000 fresh cases give the same answer in order, in shuffled order, and, on a sample, in a fresh process for each. Running twice in the same order would hide leaks.
2. Typed RPC agrees with a real terminal on every case, or each exception is explained.
3. Each family has at least 200 cases that really changed something, macros, block mode, substitute, marks, search and undo included, so that the first two numbers are not about easy cases.
4. Each family has 5 to 10 chosen hard cases whose answer comes from the published help, and the reference gives that answer. Where it does not, or where both editors are wrong in the same way, that is on a list.
5. Runaway macros end by a time limit with CTRL-C and a new process, and the harness checks that Neovim took every byte it was sent.
6. The options, the mappings, the startup flags and the command list are in files.

If typed RPC cannot be trusted, the pty becomes the reference and speed is given up.

Both editors are already known to be odd in one place: `qafb2xq` records a stray internal key in register `a`. The comparison normalises those bytes, and the case where they are pasted is an exception.
