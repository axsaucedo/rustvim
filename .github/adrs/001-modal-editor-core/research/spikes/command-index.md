# Command index

**Answer.** Neovim 0.11.5 has 826 rows that matter here: the insert, normal, visual, operator-pending and command-line parts of `index.txt`, Neovim's built-in mappings, and 37 Ex rows. 367 are in version 1 and 459 are out. Each of the 367 was typed once into its own clean Neovim, and each did something. The table is [commands.tsv](command-index/commands.tsv).

A row is in when the verb of an intent covers it ("move", "paste", "undo") on the things that intent names. It is out when no intent names it.

## Counts

| Family | Intent | Rows in |
|---|---|---|
| motion | 1 | 56 |
| motion-block (sentence, paragraph, bracket) | 1 | 9 |
| find-char | 2 | 6 |
| operator | 3 | 27 |
| text-object | 4 | 72 |
| insert | 5 | 58 |
| visual | 6 | 36 |
| register | 7 | 22 |
| undo | 8 | 3 |
| repeat | 9 | 1 |
| search, with typing a pattern | 10 | 30 |
| substitute | 11 | 10 |
| macro | 12 | 7 |
| mark | 13 | 30 |

Many rows are second names: arrow keys, CTRL-H for h, `a)` for `a(`. `undo` and `repeat` have few rows but touch every other family, so their parity must be counted over sequences and not over rows.

Of the 459 rows that are out, 190 must never be typed by the generator and 269 are harmless. The largest groups are windows (77), scrolling (36), mouse (29), Neovim's list mappings such as `]b` (26), completion (27) and folds (25). Out rows have no family; the reason column says why.

## How it was checked

From a folder that may be written to, with `HOME` and the XDG folders pointed at `./tmp`, run `nvim -u NONE -i NONE -n -l` with:

- `build.lua index.txt` joins the index with our choices in `in.tsv` and `out.tsv`. It lists rows that nobody decided. There are none, and every tagged line of the index has a row.
- `verify.lua` types the 367 rows and prints what each changed. Rows the index calls "same as" another are typed both ways and compared.
- `verify.lua safe` types 240 of the rows that are out but harmless. The editor, the buffer and the window all survive. Mouse rows are not typed.
- `verify.lua hazards` types the dangerous ones, with a screen attached.
- `verify.lua hard` runs the hard cases below.

Every process runs under `sandbox-exec`, which refuses to start any program and to write outside the folder. It costs nothing we could notice. In the test the spawn made by `gx` and the write made by `:w /tmp/...` are both refused.

## Hazards and how the generator avoids them

| Keys | What happens | Defence |
|---|---|---|
| `ZZ` `ZQ` `:q` | The editor ends. `ZZ` stays only if the buffer has changes and no name. | No "Z" in any alphabet; Ex lines come from a template. |
| `!` in normal and visual mode, `:!` | Runs a shell command, then waits for a key. | Not in the vocabulary; no "!" in any alphabet; the sandbox. |
| `K` `gx` | `gx` runs a program. `K` calls `:Man`, which is only an error under `-u NONE`. | Not in the vocabulary; the sandbox. |
| `gf` `[f` CTRL-] CTRL-^ `]b` | May open another file or buffer. | Not in the vocabulary; an empty working folder. |
| CTRL-Z | Suspends an editor in a terminal. | Not in the vocabulary. |
| CTRL-W in normal mode | Takes the next key and may open a window. | Typed only when the mode is known to be insert or command line. |
| `q:` `q/` `q?` | Open the command-line window. It happens by accident when a `q` meant to stop a recording comes when none is running, and ":" follows. | The generator tracks recording and types `q` only when one is running. |
| `@:` | Repeats the last Ex line. | Out. Harmless if every Ex line was. |
| `:s` with `\=`, `|` or flag `c`, or a backwards range | Evaluates code, starts another command, or asks a question. | The template never makes them. |
| CTRL-R = and `"=` | Evaluate code. | Register names come from a list without "=". |
| `cfQ` then text | The `f` fails, so the text runs as commands. `cfQxZZ` ends the editor. | Text to insert uses a harmless alphabet, or the mode is read first. |
| `@a` on yanked or deleted text | The buffer's own text runs as commands. | Macros run only from registers recorded in the same case. |
| `:marks` `[I` `g<`, any message wider than the screen | "Press ENTER" eats the next key. A failed search for 90 letters does it. This happens only with a screen attached. | Patterns stay short. |

## Surprises

1. **A plain "<" sent with `nvim_input` waits.** `<<`, `di<` and `'<` did nothing until "<" was written `<lt>`. A harness that misses this never tests a left shift.
2. **`U` remembers text from before the case.** After `nvim_buf_set_lines`, `xxU` gave an empty line, even with `undolevels` at -1 around the call. Opening a file with `:edit` gives the right answer.
3. **The index is wrong in three places.** `<C-Left>` and `<C-Right>` move by WORD, like `B` and `W`, not like `b` and `w`. `<C-End>` goes to the end of the last line and not just to the line.
4. **The index leaves things out.** `gUU`, `guu`, `g~~`, visual `$` and visual `gu` are not listed. Neither are the visual mappings `*` `#` `@` `Q`, and `[d` and `[D` are now about diagnostics.
5. **Neovim shows a search while it is typed.** A cursor read in the middle of `/ab` is at the match and not where the cursor was.
6. **Text objects can move the jump mark.** `da(` and `das` change `''`. `d%` fills both `"1` and `"-`.
7. `&` is mapped to `:&&` but does not leave that in the ":" register, unlike typing it. The same is true of `g&`.

## Hard cases

[hard.tsv](command-index/hard.tsv) holds 145 cases, 6 to 14 for each family: starting text, keys, the help tag that states the rule, and what is asked. All of them run, and every help tag exists in 0.11.5. The answers were read over once and looked right. They were not worked out from the help one by one; gate 4 still needs that.

The subjects come from the names of tests in Vim v9.1.0000 (normal, visual, textobjects, registers, undo, search, substitute, put, marks, edit, join, gn, charsearch, blockedit) and Neovim v0.11.5's `test/functional/editor`. No test text was copied.

Vim's `test_increment` was left aside, since CTRL-A is out.

## What version 1 leaves unclear

Each has the simplest honest choice. To change one, move its row between `out.tsv` and `in.tsv` and run `build.lua` again.

| Question | Choice |
|---|---|
| `J`, which no intent names | In, as deleting a line break. |
| CTRL-A and CTRL-X | Out. They are the likeliest thing a Vim user would miss. |
| `gq` `gw` `=` `g?` | Out. `=` indents by C rules when nothing is set, which is a project of its own. |
| Which Ex commands | A range, `:s`, `:&`, `:&&`, `:~`. `:g`, `:normal`, `:d`, `:m`, `:t` and the rest are out, since no intent names them. |
| Flags of `:s` | `& e g i I n` and a count. No `c`, which asks a person. |
| "Vim's patterns" | The index does not list pattern items. ADRs need their own short list from `pattern.txt`. |
| Undo tree (`g-` `g+` `:undo N`) | Out. Undo and redo in a line only. |
| Going back (intent 13) | Marks and the jump list. The change list `g;` is out. |
| Sections `[[` and `[m` | Out. Intent 1 does not name them. |
| `gj` `g0` `H` CTRL-D | Out. They depend on the window. |
| Typing a pattern | Correct it with backspace, CTRL-W and CTRL-U. No history, and no moving inside the line. |
| Text that is not ASCII | In, since the byte column is compared. Two-column characters only matter in blocks. |
