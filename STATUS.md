# Status

Run `2026-12-24-modal-editor-core`. Phase: 1 of 6, the harness.

## What landed

- The list of 826 Neovim commands, of which 367 are in version 1.
- Typed Vim and Neovim compared on 5,040 fresh cases: 96.09% agree, and nearly every difference is explained.
- Two ADRs and a plan of six phases, each reviewed by a separate worker.
- 122 holdout checks for phase 2, written before its builder starts. All pass against Neovim.
- The spike on typed keys against a real terminal is still open.

## What to try

- The look: `make look` shows the terminal program with a sample file. It arrives with the terminal program and does not work yet. Only the owner can judge it. Try it in a ph pane and in a plain terminal.

## Decisions taken in the owner's place

See `DECISIONS.md`. The newest: the reference is Neovim with its own default mappings, two workers at once, and the phactory look. Nothing waits on him.
