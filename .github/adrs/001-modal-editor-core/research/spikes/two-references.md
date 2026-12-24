# Two references

**The hypothesis holds.** With the options written down and the keys typed one at a time, Vim 9.1 (patches 1-1752) and Neovim 0.11.5 agree on 4,843 of 5,040 fresh cases (96.09%). Two small differences make up 191 of the other 197. Without those two, 6 cases of 5,040 are left (99.88% agree), and all six are explained below. Undo is included.

Neovim stays the reference. Vim is useful as an alarm, since every difference it raised could be traced.

## How to type keys

| Way | Result |
|---|---|
| `-s file`, either editor | Wrong. `dwdwu` takes back both changes, because undo steps are not closed while a script is read. |
| All keys at once (`nvim_input`, `feedkeys` with `t`) | Undo is right, but 47 (Neovim) and 43 (Vim) of 350 cases differ from a real terminal. Most differ in the `'.` mark alone. A few were a fault of the pty script at that time. Waiting keys are inserted as one string, which moves that mark. |
| One key at a time, the next only after the last is read | Used here. On the same 350 cases 7 (Neovim) and 1 (Vim) differ from a pty, all in a mark only. |

Three more traps, all in Neovim:

- Started with `--headless` it sleeps for a second after an error and takes the keys sent meanwhile in one gulp. `--embed` with `nvim_ui_attach` avoids most of it. Waiting until `vim.on_key` reports the key avoids the rest.
- `inccommand=nosplit`, the default, changes state while `:s` is typed: `:s/a/<Esc>` sets `'.`, and the wanted column and the jump mark move too. The options file sets it empty. This is the one value that is not Neovim's default.
- The jump mark is not steady when it equals the cursor: `w2gUL` gives `''` as 1,1 on the fast route and 1,3 on a pty. These are the 7 cases above. Do not hold the engine to it there.

Each case gets a new process, so nothing can leak. That costs about 4 cases a second for both editors with two jobs on a machine under heavy load. Asked twice, 280 cases gave the same answer on both editors.

## Options and mappings

[options.vim](../../../../../check/options.vim) sets 114 options that both editors report the same. Three differ in name only: `cpoptions` (`_` in Neovim and `z` in Vim, both for the `cw` rule), `jumpoptions` (`clean`, about unloaded buffers) and `foldcolumn` (a string in one, a number in the other).

Neovim's default mappings (help tag `default-mappings`). Version 1 should follow the mapped meaning, since that is what the owner gets:

| Mapping | Meaning | Version 1 |
|---|---|---|
| `Y` | `y$` | in |
| `&` | `:&&<CR>`, keeps the flags | in |
| insert CTRL-U, CTRL-W | an undo step first | in |
| visual `*`, `#` | search for the selection | in |
| visual `@` | run the register on each line, in linewise mode only | in |
| `Q`, visual `Q` | replay the last recorded register. Normal `Q` is built in, not mapped | in, not checked against Vim, which cannot do it |
| CTRL-L | clear the highlight and redraw | in, no effect on text |
| `[<Space>`, `]<Space>` | add empty lines | out, simple to add |
| `gc`, `gcc`, `gr...`, `gO`, `gx`, `K`, insert CTRL-S, `[d ]d [D ]D`, CTRL-W d | comments, LSP, links, diagnostics | out |
| `[` or `]` with `q l t a b`, their capitals and CTRL forms | quickfix, tags, files, buffers | out, and never generate them: `]A` reloads the file and adds an undo step |

## The differences

5,040 cases, seeds 51, 52 and 53, 360 for each of 14 families (jumping to a character is its own family). Every family except motions changed text in at least 233 cases. Motions did in 156.

| Shortest case | Neovim | Vim | Verdict | Cases |
|---|---|---|---|---|
| `ab c` `"bx` | `"1` stays empty | `"1` is `a`, and `"1x` also shifts to `"2` | Vim is wrong by both helps: `quote_number` excepts text of less than one line. `"bx"1p` then changes the text. | 172 |
| empty text, `".p` with nothing inserted yet | an undo step that changes nothing | no step | Unknown, the help does not say | 19 |
| `CTRL-V c CTRL-R - Esc` | `".` keeps the register name | `".` keeps the text | Vim is wrong: `i_CTRL-R_-` says it remembers the register. `.` then inserts other text. | 2 |
| `a`,`b` `y CTRL-V j` | `']` is 1,1 | `']` is 2,1 | **Neovim is wrong**: `']` is the last character yanked | 1 |
| empty text, `oo Esc ".gP` | cursor on 2,1 | cursor on 2,2 | **Neovim is wrong**: `gP` leaves the cursor just after the new text | 1 |
| `ab` `e CTRL-O a0` | CTRL-O does not move | goes to 1,1 | Documented: "The jumplist avoids useless/phantom jumps" (`vim_diff`) | 1 |
| `ygv` with no earlier selection | registers untouched | `"0` becomes an empty string | Unknown, Neovim looks right | 1 |

Seen in other runs, not in these 5,040:

- `:%s/\w/x/gc` then `yy` then `u`: Neovim takes back both, Vim only the last. Vim is wrong by `undo-blocks`: one undo undoes one typed command.
- `ab` `aoo Esc 0".gp`: the cursor after the undo is column 1 in Neovim and 2 in Vim. Unknown.

Every row was run again alone, and again on a pty in this or a very close form, with the same verdict. The 172 and the 19 are counted by which parts of the state differ. The cases that differed in more than that were shrunk one by one.

## Hard cases against the help

[hard.py](two-references/hard.py) holds 101 cases with the answer worked out from a named help tag: `cw`, `exclusive-linewise`, `d-special`, counts, registers, `"1p..`, dot with a new count, block `I`, `A` and `c`, joins, text objects, undo of a macro, `U`, `g-`, offsets, `:s` and more. Neovim gives 100 of them and Vim 99.

- **Both are odd in the same way**: `3l CTRL-V jj c X Esc` over `abcdef`, `a`, `abcdef` leaves the `a` alone, while `v_b_c` says the string goes into all selected lines. A line that ends exactly where the block starts does get it. Follow Neovim.
- Vim's other miss is `"bx` above.

Four of my first expectations were wrong and were corrected from the text at the tag, before either editor was called wrong. So these 101 are not blind.

## What is not checked

- `Q`, arrow keys, `<Del>`, the `<BS>` key (only CTRL-H), insert completion, CTRL-C, clipboard registers, `gc`.
- Which Vim patch brought the three Vim faults.
- The pty comparison is 350 cases, first run on a busy machine. 17 differed there, and each was run again alone, which left the 8 above.

## Repeat it

From `two-references/`. The pool is two jobs.

```sh
python3 check_options.py                 # both report the same options
python3 hard.py                          # 101 cases from the help
python3 fuzz.py 120 51                   # also 52 and 53. No seed means fresh cases
python3 routes.py 25 21                  # the fast route against a real terminal
python3 steady.py 20 6                   # the same answer twice
python3 ref.py 'ab c\n' '"bx'            # one case, add pty, script or burst to change the route
```
