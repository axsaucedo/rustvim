<h1 align="center"><img src="docs/logo.svg" alt="rustvim" width="380"></h1>

A micro version of Neovim's editing, written in Rust: motions, operators, text objects, visual mode, registers, undo, search, `:s`, macros and marks. It is a small terminal program, `rustvim`, and an engine without dependencies, `rustvim-engine`, that puts Vim's keys into a program of your own.

![A short film of rustvim: a word is changed, the change is repeated with a dot, a block of three lines is changed at once, and a substitute turns a word into capitals.](docs/film.svg)

On 7,918 new random cases, the engine and Neovim 0.11.5 ended in the same state in **7,903, which is 99.81%**. [How that is measured](#how-close-is-it-to-neovim).

## Install

You need [Rust](https://rustup.rs) 1.91 or later. It was tested with 1.95.

```sh
cargo install --git https://github.com/axsaucedo/rustvim rustvim
```

It was built and tested on macOS only.

## The first minute

```sh
printf 'let colour = red;\nlet border = red;\nlet shadow = red;\n' > try.txt
rustvim try.txt
```

| Type | What happens |
|---|---|
| `$bciwblue` and Esc | `red` becomes `blue` on the first line |
| `jb.` and again `jb.` | the same on the next two lines |
| `gg0`, Ctrl-V, `2jecconst` and Esc | `let` becomes `const` on all three |
| `:%s/blue/\U&/` and Enter | `blue` becomes `BLUE` everywhere |
| `u` | and back |
| `:w` and `:q` | save and leave. `:q!` leaves without saving |

[WALKTHROUGH.md](WALKTHROUGH.md) shows every feature in 17 steps, with pictures of the real program.

## The engine in your own program

```toml
[dependencies]
rustvim-engine = { git = "https://github.com/axsaucedo/rustvim" }
```

```rust
use rustvim_engine::{Editor, Key};

fn main() {
    let mut editor = Editor::new("one two\nthree\n");
    for key in [Key::Char('d'), Key::Char('w')] {
        editor.key(key);
    }
    assert_eq!(editor.text(), "two\nthree\n");
    assert_eq!((editor.mode(), editor.cursor()), ("n", (1, 0)));
}
```

You send one key at a time and read text, cursor, mode, selection, registers and marks. The engine knows no terminal and no files, so it hands lines such as `:w` to your program. `cargo doc -p rustvim-engine --open` in a clone says the rest.

## What works

- Motions with counts, `f` `t` `;` `,`, and any operator with any motion
- Text objects for words, sentences, paragraphs, quotes, brackets and tags
- Visual mode by character, line and block
- Named, numbered and small-delete registers, and paste
- Undo and redo in Vim's steps, and `.`
- Search and `:s` with Vim's patterns, groups and flags, and `gn`
- Macros and marks
- Opening, editing and saving one file. A save refuses when somebody else changed the file

These are 367 of the 826 commands in Neovim's index.

## What is missing on purpose

- Scrolling keys, such as Ctrl-D and `zz`. The view follows the cursor. You will miss these first
- Windows, tabs, more than one file, and Ex commands other than `:s`, `:w`, `:q`, `:wq` and `:x`
- Configuration, plugins, syntax colours, the mouse and the system clipboard
- Ctrl-A, Ctrl-X, `=`, `gq` and folds

**Take care:** `=`, `gq` and Ctrl-W are ignored, but the keys after them still count. So `=ip` types a `p`. `u` takes it back. Saving writes into the file itself and makes no backup, so use it on files that you have in git.

## How close is it to Neovim?

`make parity` makes new random texts and keys, types them key by key into a real Neovim and into the engine, and compares text, cursor, mode, registers, marks and every undo step. A case counts as a miss if any of these differs.

- The number above is one run of 8,000 cases on 25 December 2026. The three runs before it gave 99.67%, 99.70% and 99.76%.
- The cases come from our own generator and hold only commands that rustvim has. It says nothing about the missing ones.
- One command, Ctrl-R Ctrl-P in insert mode, agrees in only 92.6% of its cases, mostly because three Escapes always end insert mode here and in Neovim they do not.
- Nine known differences are written down in [exceptions/](exceptions/README.md). They count as misses.

`make test` replays 3,488 recorded checks without Neovim and takes about a minute and a half. All but two pass, and it names those two.

```sh
git clone https://github.com/axsaucedo/rustvim
cd rustvim
make test      # needs Rust and Python 3.11
make parity    # needs macOS and Neovim 0.11.5 too, in /opt/homebrew/bin or as NVIM=/path/to/nvim
```

## How it was made

AI agents wrote it in a day in December 2026, as an experiment in giving agents a goal that a program can check. Its history is all here: the [report](docs/REPORT.md) with what went wrong, the [decisions](docs/DECISIONS.md), and the [design](.github/adrs/001-modal-editor-core/). It started under the name modal-editor-core. Few people have used it yet, so please [open an issue](https://github.com/axsaucedo/rustvim/issues) when it does not do what your fingers expect.

## License

[Apache-2.0](LICENSE). rustvim follows the behaviour of Vim and Neovim and owes them its design, but is not part of either project. [NOTICE](NOTICE) says what comes from where.
