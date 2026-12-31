# rustvim

![rustvim, a micro Neovim in Rust](https://raw.githubusercontent.com/axsaucedo/rustvim/main/docs/banner.svg)

A micro version of Neovim's editing in your terminal: motions, operators, text objects, visual mode, registers, undo, search, `:s`, `:g`, macros and marks. It opens one file, edits it and saves it.

```sh
cargo install rustvim
rustvim notes.txt
```

`:w` saves, `:q` leaves and `:q!` leaves without saving. When the terminal closes on unsaved words, open the file again: `:recover` shows them and `:forget` deletes them. There is no configuration, no mouse, no syntax colour and no key that scrolls: the view follows the cursor. It needs Rust 1.91 or later and was tested on macOS only.

What works, what is missing and how close it is to Neovim is in the [repository](https://github.com/axsaucedo/rustvim). The editing itself is the library [rustvim-engine](https://crates.io/crates/rustvim-engine).

Apache-2.0. Not part of Vim or Neovim.
