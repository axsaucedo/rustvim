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

## Gate

Research is done when the reference gives the same answer twice in a row on 10,000 fresh cases, agrees with a real terminal on every case or the exceptions are explained, and the options and the command list are in files. If typed RPC cannot be trusted, the pty becomes the reference and speed is given up.
