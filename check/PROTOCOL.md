# How a check talks to the engine

The engine's replay program (`engine/src/bin/replay.rs`, built to `target/release/replay`) reads commands from its input and answers on its output, one a line. It is the only door the checks use. It stays running for many cases.

## Commands

| Line | Meaning |
|---|---|
| `text T` | A new editor that holds T, with nothing left from the case before. T ends in `\n` if the text has a final newline. |
| `key K` | Type one key. |
| `state` | Print the state, then a line `end`. |

An unknown line is answered with `error REASON`. Output is flushed after every `end`.

T and every value in the state are UTF-8 with `\\` for a backslash, `\n` for a line end, and `\xHH` for any other byte under 32, for 127, and for a byte that is not UTF-8.

K is one character, or a name in Neovim's notation: `<Esc>` `<CR>` `<BS>` `<Del>` `<Tab>` `<Space>` `<lt>` `<Up>` `<Down>` `<Left>` `<Right>` `<Home>` `<End>` `<Insert>` `<S-Left>` `<S-Right>` `<C-Left>` `<C-Right>` `<C-Home>` `<C-End>` and `<C-x>` for a control key, with a small letter.

## State

One `name value` a line, in any order.

| Name | Value |
|---|---|
| `text` | the whole text |
| `mode` | as `nvim_get_mode` gives it: `n` `no` `v` `V` `^V` `i` `R` `c` `niI` and so on, with `^V` for CTRL-V |
| `pending` | `1` when a command waits for more keys and Neovim would report blocking, else `0` |
| `cursor` | line from 1, byte column from 0 |
| `want` | the wanted column as `getcurswant()` gives it, 2147483647 after `$` |
| `reg X` | type, a blank, and the text, for each register that is set. Type is `v`, `V` or `^V` with the width of the block |
| `mark X` | line from 1, byte column from 0, for each mark that is set |
| `visual` | mode, then line and column of the start and of the cursor, while visual mode is on |
| `recording` | the register, while a macro records |
| `cmdline` | `:`, `/` or `?` with what is typed after it, while a line is typed |
| `message` | the last error, if the last command failed |

Undo is checked by typing `u` and CTRL-R and asking for the state each time.
