# rustvim-engine

Neovim's editing as a Rust library without dependencies: motions, operators, text objects, visual mode, registers, undo, search, `:s`, `:g`, macros and marks. You send one key at a time and read text, cursor, mode and the rest after each.

```rust
use rustvim_engine::{Editor, Key};

let mut editor = Editor::new("one two\nthree\n");
for key in [Key::Char('d'), Key::Char('w')] {
    editor.key(key);
}
assert_eq!(editor.text(), "two\nthree\n");
assert_eq!((editor.mode(), editor.cursor()), ("n", (1, 0)));
```

Your program can also set the step of the indent, place the cursor, ask where a pattern matches, and read and set any register, `+` for a clipboard included.

It knows no terminal and no files: lines such as `:w` go to your program. On 23,750 new random cases it ended in the same state as Neovim 0.11.5 in 99.74%. What works, what is missing and how that is measured is in the [repository](https://github.com/axsaucedo/rustvim), with `rustvim`, a small terminal editor on top of it.

Apache-2.0. Not part of Vim or Neovim.
