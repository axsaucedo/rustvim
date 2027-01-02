# The engine

Scope: `engine/`

The library `rustvim-engine`: keys go in one at a time, and text, cursor, mode and the rest can be read after each. It behaves as Neovim 0.11.5 does with its default options. `adrs/checks.md` says how that is judged.

## The engine uses only the standard library and knows no terminal, file or test

It is one crate with no dependencies. `FORBIDDEN.md` names what may not be borrowed, and `check/lint.py` enforces it.

Why: a program of any kind can take it in, and the hard part, Vim's rules, is ours to correct.

## Text is a list of lines, and a position is a line and a byte

- Lines and not a rope. Whether the text ends in a newline is kept beside it.
- A position is a line and a byte offset, as Neovim reports it. One shared function turns a byte offset into a screen column (a tab stop every 8 columns unless the host sets another step, wide characters 2). `j`, `k` and blocks work in screen columns, and `$` keeps an endless wanted column.
- A text may hold bytes that are not UTF-8, since Neovim records such bytes in a macro after `f`, `t` and `r` and we follow it. The engine keeps each as one private character, `U+10FF80` for byte 80 and so on, and the documentation of `text()` says so. A host that writes bytes turns them back.
- A character is a base with its combining marks, everywhere, patterns included.

Why: Vim's own rules are about lines, Neovim reports bytes, and the files are small.

## Keys are fed one at a time, and nothing can hang the caller

- Keys are fed one at a time. An unfinished command waits in the engine, and the state can be read after every key.
- The queue knows typed keys from keys that a macro or a mapping puts in. An undo step closes only when a typed key is read, so one `u` takes back a whole macro.
- Every command ends in ok or failed. A failed one drops the rest of the macro and its counts.
- `=`, `gq`, `gw`, `zf` and CTRL-W are not built. They take the keys that belong to them, a motion or the key of a window, and then fail. Else those keys would run as commands and change the text.
- Each fed key has a budget of steps. When a macro or a pattern uses it up, the engine stops, reports an error and stays usable. It ends as CTRL-C would: normal mode, the queue empty, and what was changed so far is one undo step. Nothing can hang the caller.
- Neovim's built-in mappings (`Y`, `&`, insert CTRL-U and CTRL-W, visual `*`, `#` and `@`, `Q`) are part of the engine.

Why: Vim's undo and failure rules depend on which key was typed and which came from a macro, and a host cannot stop an engine that runs away.

## Repeat and undo record what was done, never a difference between two texts

- `.` replays a recorded command: register, count, operator, motion or the size of the selection, and the insert keys. It is never a difference between two texts. A new count replaces both old counts. CTRL-O in insert mode ends that record and the undo step.
- `.` follows Neovim where that surprises: after a visual `p` or `P` it deletes the same size and pastes nothing. A `u` inside a macro takes back all that the macro has done so far.
- A command can cost an undo step and change no text, so steps are never worked out from a difference between two texts.
- An undo step holds the line changes, the cursor before, and the marks and visual area it moved, so undo brings a deleted line's mark back. `U` keeps its own copy of the line.

Why: the same text can come from commands that repeat and undo differently.

## Patterns have their own backtracking matcher

Our own backtracking matcher over the whole text, so `a\nb` crosses lines. It remembers failed pairs of node and position in patterns without back references, which keeps `\(a*\)*b` from growing without end, and a fork once for each round that began at the same place. It follows Neovim's default matcher in what that does differently from a plain backtracking one:

- A round of a loop that matches nothing counts once, with its groups. A loop ends where the same round or the same test began before.
- Of 2 ways to the same place in a pattern, one without a test such as `^` counts more than one with it.
- In a look ahead a `\zs` does not move the start of the match, and a `\ze` ends it only if no character is taken behind the look ahead.
- A loop that runs in circles in Neovim is an error, as its E363 is: a search ends, and a substitute goes on.

- **In:** literals and escapes, `.` `^` `$` `\<` `\>` `\zs` `\ze`; `*` `\+` `\=` `\?` `\{n,m}` `\{-n,m}`; `\|` `\(\)` `\%(\)` `\1` to `\9`; `[]` with ranges, `^` and `[:name:]`; `\s \d \w \a \l \u \x \o \h \k`, their capitals, and `\_` before them; `\n \t \e \r \_. \_^ \_$ \_[]`; `\c \C \v \m \M \V`; `\@=` `\@!` `~`. An empty pattern means the last one. Offsets are `e s b + -` with counts, and `;`.
- **In a replacement:** `&` `\0` to `\9` `~` `\r \n \t \\ \& \u \U \l \L \e \E`.
- **Out, and reported as an error rather than matched as text:** lookbehind, `\@>`, `\&`, `\%[]`, the `\%` position items, `\%d` and its kind, `\Z`, equivalence classes, `\i \f \p` and their capitals, `\b`, and `\=` in a replacement. Lookbehind is the one a Vim user will miss. `\zs` covers most of its uses.

Why: no library has Vim's pattern language, and a pattern that is half understood would change the wrong text.

## The host does what the engine does not know

Make an editor from text. Send a key: a character, a control key or a named key such as an arrow. Read the text, cursor with its unit, the wanted column that `j` and `k` aim for, mode, unfinished command, selection (other end and kind), the `:` or `/` line being typed, registers, marks, the last message, whether a macro records, and whether the text changed. An Ex line that the engine does not know, such as `:w` or `:q`, is handed to the host at once: the engine stops in front of the next key of a macro until the host has acted and says whether it worked. So `:w` in a macro saves the text as it is at that moment, and a `:w` that fails ends the macro, as in Neovim. A host that says nothing before the next typed key counts as ok. What would ask a person a question in Neovim, a backwards range or the flag `c`, is an error and changes nothing. Options are fixed at Neovim's defaults, but for one: the host can set the step of the indent for each editor, which is the width of a tab and of one shift, and whether indents and the Tab key give spaces only, as `tabstop`, `shiftwidth` and `expandtab` do. The columns of a line are asked from the editor, since they depend on that step. The host can read any register and set it. `+` and `*` are one register that stands for a clipboard, which the engine never touches: the host hands the text in and out. The host can put the cursor on any line and byte, as for a click of the mouse, and an operator that waits for its motion still starts where it was typed. The host can also ask where a pattern, or the one of the last search, matches in some lines, which changes nothing and has a budget of its own. Nothing else is public.

Why: a `:w` in a macro has to save the text as it is at that moment, and only the host can say whether that worked.
