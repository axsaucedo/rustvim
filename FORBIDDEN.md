# Forbidden dependencies

What this project may not borrow, so the run cannot import the hard part instead of building it. `make lint` enforces it.

- `engine/` has no dependencies at all.
- `tui/` may use the engine, `crossterm`, and `signal-hook` to put the terminal back when it is told to end. Nothing else.
- Never, in any crate: a Vim or modal editing engine (`modalkit`, `vim`, `helix-core`, `helix-view`, `edtui`, `rvim`), a text-editing widget (`tui-textarea`, `ratatui-textarea`, `reedline`, `rustyline`), a rope or text buffer (`ropey`, `crop`, `xi-rope`, `jumprope`), a pattern engine (`regex`, `fancy-regex`, `onig`, `pcre2`).
- `engine/` and `tui/` never start another program and never name `nvim` or `vim` in code. Only `check/` and `holdout/` talk to an editor.
- `check/` uses Python's standard library only and imports nothing from the engine.
- No code or test text copied from Vim, Neovim, Zed (GPL) or any other editor.
