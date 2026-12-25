# Walkthrough

## What it is

This is the editing engine of Vim as a Rust library, and `modal`, a small terminal program that opens, edits and saves one file with it. It does motions, operators, text objects, visual mode, registers, undo, search, substitute, macros and marks. It is for whoever wants to put Vim's keys into a program of their own, and `modal` is there to try them. The engine is checked against Neovim 0.11.5: on 7,918 fresh cases both ended in the same state in 7,903, which is 99.81%.

## How it is built

![A diagram. The terminal program and any other Rust program send keys to the engine and get text, cursor and mode back. The terminal program reads and saves one file. The checks send the same text and keys to the engine, through a replay program, and to Neovim, and compare the states.](docs/walkthrough/01-architecture.svg)

*A diagram, the one picture here that is not a run of the program.*

The engine takes one key at a time and holds all the state of editing: text, cursor, mode, registers, marks, undo and macros. A host sends the keys, reads the state and draws it. Lines such as `:w` go back to the host, since the engine knows no files.

`modal` is such a host. It keeps only what a screen needs, and the file as it last saw it. The checks are another: they type the same keys into the engine and into Neovim and compare everything after them.

Some things are left out on purpose. The engine has no dependencies and knows no screen, window or width, so commands that scroll are missing. `modal` has no configuration, no plugins and no second file.

## Set up

You need Rust with `cargo`, `python3` and `git`, and Neovim at `/opt/homebrew/bin/nvim` for step 17 only. All four are on this Mac. The repository is private on your account.

```sh
git clone git@github.com:axsaucedo/modal-editor-core.git
cd modal-editor-core
make setup
make build
mkdir -p tmp
```

- `git clone` takes a few seconds. The history is about 3 MB. We measured 0.3 s from a copy on this Mac and not over the network.
- `make setup` takes under a second. It installs nothing. It prints where the four tools are, or which one is missing.
- `make build` takes about 13 s on this Mac while other work runs beside it. The two crates that `modal` uses are already downloaded here. A Mac without them needs the network and some seconds more.
- `mkdir -p tmp` makes the folder for the files of the tour.

Then `make run FILE=notes.txt` edits a file, and `make look` opens a sample.
