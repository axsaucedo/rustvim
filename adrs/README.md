# Architecture

These files are the architecture as it is now, one per area, and the single source of truth. Read them first. A change that alters a decision edits its file in the same change, and git has the history. Where a file and the code disagree, the code wins and the file is fixed.

rustvim is a micro version of Neovim's editing. An engine without dependencies takes keys and gives back text, a small terminal program draws it, and a set of checks compares both with a real Neovim.

| File | Covers |
|---|---|
| [engine.md](engine.md) | The library: text, keys, undo, repeat, patterns, and what a host does |
| [terminal.md](terminal.md) | The program: opening, saving, leaving, the screen and its colours |
| [checks.md](checks.md) | Who decides what is right, how it is asked and how it is counted |

## What runs

One process, `rustvim FILE`, with no server and no configuration. The only files of its own hold unsaved words, see [terminal.md](terminal.md). The checks start it on a pseudo-terminal, and `replay`, a small program in `engine/src/bin`, for the engine alone.

## How to run it

`make` lists all commands. The ones to know:

```sh
make run FILE=notes.txt   # edit a file
make lint                 # format, clippy, docs, forbidden dependencies
make test                 # recorded answers, without Neovim
make parity               # fresh cases against a live Neovim
make holdout              # the checks written apart from the code
```

`make parity` and `make holdout` need macOS and Neovim 0.11.5.

## Where things are

| Folder | What is in it |
|---|---|
| `engine/` | the crate `rustvim-engine` |
| `tui/` | the crate `rustvim`, the terminal program |
| `check/` | generator, Neovim driver, comparer and shrinker, in Python |
| `recorded/` | Neovim's answers |
| `holdout/` | checks by somebody who did not build the feature |
| `exceptions/` | accepted differences from Neovim, one file each |
| `docs/` | the pictures, and the script that draws them |
| `.github/adrs/` | measurements from before the engine was built, and the list of Vim's commands that the checks read |
