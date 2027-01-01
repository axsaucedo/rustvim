# Working in rustvim

A micro version of Neovim's editing in Rust.

## Architecture

- `adrs/` is the current architecture and the single source of truth. Read `adrs/README.md` first.
- A change that alters a decision updates its file in `adrs/` in the same change, and the commit or pull request names the file and decision.
- If `adrs/` disagrees with the code, the code wins: fix the file in the same change.

## Commands

Run everything through `make`, which lists the targets. Run `make quick` while you work and `make all` before a merge or a release: it has lint, every check and the fresh cases against Neovim. The checks of the terminal program are timed, so do not run them at low priority.

## Rules

- **Keep it simple.** The simplest thing that works. Fewer files and fewer lines win.
- **Checks come before features.** A new command arrives with checks that fail before it and pass after, and each says where its answer comes from.
- **Never weaken, skip or delete a check to make it pass.** A difference that we accept gets a file in `exceptions/` and still counts as a miss.
- **Do not read or edit `holdout/`** while you build the feature it checks.
- **Dependencies.** `FORBIDDEN.md` lists what may not be used.
- **Commits.** Small, one logical change each, with a conventional subject and a body that says why and how it was verified.
- **Writing.** Short plain sentences, straight quotes, no emojis, no hard-wrapped Markdown. Code comments say why, not what.

## Agent instruction files

`.github/copilot-instructions.md` is the one real file. `CLAUDE.md` and `AGENTS.md` at the root are symlinks to it. Only ever edit the real file.
