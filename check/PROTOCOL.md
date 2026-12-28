# How a check talks to the engine

The engine's replay program (`engine/src/bin/replay.rs`, built to `target/release/replay`) reads commands from its input and answers on its output, one a line. It is the only door the checks use. It stays running for many cases.

## Commands

| Line | Meaning |
|---|---|
| `text T` | A new editor that holds T, with nothing left from the case before. T ends in `\n` if the text has a final newline. An empty T is a file of no bytes, and `\n` is one empty line. |
| `key K` | Type one key. |
| `state` | Print the state, then a line `end`. |
| `indent N B` | A tab and one step of the indent are N columns wide from now on, and B is 1 if indents and the Tab key give spaces only, else 0. Neovim gets `tabstop=N shiftwidth=N` and `expandtab` or `noexpandtab`. A new editor has 8 and 0. |
| `cursor L C` | The host puts the cursor on line L, from 1, and byte C of it, from 0, as a click of the mouse does. Neovim gets `nvim_win_set_cursor`, with a line that is outside the text moved to the nearest one, since Neovim refuses those. |
| `register X T` | The host sets the register X to the text T, as when the clipboard has changed. A T that ends with a line end is whole lines. In the keys of a case T is in hex, as `<register + 610a>`. For `+` and `*` Neovim gets the text in the variable that stands for its clipboard here, and for any other register `setreg`. |
| `matches F L P` | From now on the state has a line `matches` for the pattern P in the lines F to L. P is escaped as T is. Without P it is the pattern of the last search. In the keys of a case P is written in hex, as `<matches 1 9 666f6f>`, since it may hold any character. |

An unknown line is answered with `error REASON`. Output is flushed after every `end`.

T and every value in the state are UTF-8 with `\\` for a backslash, `\n` for a line end, and `\xHH` for any other byte under 32, for 127, and for a byte that is not UTF-8.

K is one character, or a name in Neovim's notation: `<Esc>` `<CR>` `<BS>` `<Del>` `<Tab>` `<Space>` `<lt>` `<Up>` `<Down>` `<Left>` `<Right>` `<Home>` `<End>` `<Insert>` `<S-Left>` `<S-Right>` `<C-Left>` `<C-Right>` `<C-Home>` `<C-End>` `<NL>`, and `<C-x>` for a control key, with a small letter, or `<C-@>` `<C-[>` `<C-]>` `<C-^>` `<C-_>`. A blank may be typed as itself or as `<Space>`. K is not escaped, so `key \` is one backslash.

A case is a text and one string of keys. A line that is no key stands in that string between `<` and `>`, as `<indent 4 1>`, and both the engine and Neovim get it at that place.

## State

One `name value` a line, in any order.

| Name | Value |
|---|---|
| `text` | the whole text, as `:w` would save it with `nofixendofline`. After `dd` on the only line it is empty, after `D` it is `\n` |
| `mode` | as `nvim_get_mode` gives it: `n` `no` `v` `V` `^V` `i` `R` `c` `niI` and so on, with `^V` for CTRL-V |
| `pending` | `1` when a command waits for more keys and Neovim would report blocking, else `0`. It is 1 after `3`, `"`, `f`, `r`, `g` and `d2`, and 0 after `d` and `"a`. While it is 1 only `mode` and `pending` are compared, since Neovim answers nothing else |
| `cursor` | line from 1, byte column from 0 |
| `want` | the wanted column from 0, as `winsaveview().curswant` gives it, 2147483647 after `$` |
| `reg X` | type, a blank, and the text, for each register whose text is not empty. `+` is the register of the clipboard, and `*` is the same one and has no line of its own. Neovim runs with a `g:clipboard` that keeps the text in a variable, and a block has no width there, so it is as wide as its longest line. An empty one counts as not set. A linewise text ends in `\n`, as `getreg()` gives it. Type is `v`, `V` or `^V` with the width of the block |
| `mark X` | line from 1, byte column from 0, for each mark that is set, as `getpos()` gives it less one. The mark `]` after a linewise yank has column 2147483646 |
| `visual` | mode, then line and column of the start and of the cursor, while visual mode is on |
| `recording` | the register, while a macro records |
| `cmdline` | `:`, `/` or `?` with what is typed after it, while a line is typed |
| `host` | an Ex line that the engine handed over since the last typed key. The replay program answers each at once that it worked, so a macro goes on, and a key can give several of these lines, in their order. Only our own rule checks them, since Neovim would run the line |
| `matches` | where the pattern that was asked for matches now: line from 1, first byte and the byte behind the last, with a blank between them and a comma between matches. Neovim answers with `matchbufline`, which looks at one line at a time, so only our own rule checks a pattern with `\n` or `\_` in it, and Neovim's answer is `?` then |
| `message` | any text, if an error message came since the last typed key. That there is one is compared, its words are not |

Undo is checked by typing `u` and CTRL-R and asking for the state each time.
