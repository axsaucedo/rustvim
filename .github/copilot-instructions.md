# Working in rustvim

A micro version of Neovim's editing in Rust. `engine/` is the library, `tui/` the terminal program, `check/` the checks.

- **Keep it simple.** The simplest thing that works. Fewer files and fewer lines win.
- **Neovim decides.** What a key does is what Neovim 0.11.5 does. A check says where its expected answer comes from: Neovim live, Neovim recorded, the published help, or only our own rule.
- **Checks come before features.** A new command arrives with checks that fail before it and pass after. `check/PROTOCOL.md` says how a check talks to the engine.
- **Never weaken, skip or delete a check to make it pass.** A difference that we accept gets a file in `exceptions/` and still counts as a miss.
- **Holdouts.** `holdout/` holds checks by somebody who did not build the feature. Who builds one does not read or edit them.
- **Dependencies.** `FORBIDDEN.md` lists what may not be used. The engine has none. `make lint` enforces it.
- **Design.** `.github/adrs/001-modal-editor-core/adrs/` holds the two decisions that everything rests on. Update them when the design changes.
- **Commits.** Small, one logical change each, with a conventional subject and a body that says why and how it was verified.
- **The look.** Colours and rules are in `.github/adrs/001-modal-editor-core/research/look.md`. Output to a pipe or a file has no colour.
- **Writing.** Short plain sentences, straight quotes, no hard-wrapped Markdown. Code comments say why, not what.

`make` alone lists the commands. Run `make lint` and `make test` before a commit, and `make parity` after a change to the engine.

`.github/copilot-instructions.md` is the one real file. `CLAUDE.md` and `AGENTS.md` are symlinks to it.
