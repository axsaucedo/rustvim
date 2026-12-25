# ADR-002: One small engine with no dependencies

Status: accepted 2026-12-24 by the orchestrator after a separate review.

The engine is one Rust crate that uses only the standard library. Text, cursor and mode go in and come out, and nothing in it knows about a terminal, a file or a test.

## Text and positions

- Text is a list of lines, not a rope, since Vim's own rules are about lines and the files are small. Whether the text ends in a newline is kept beside it.
- A position is a line and a byte offset, as Neovim reports it. One shared function turns a byte offset into a screen column (tab stops at 8, wide characters 2). `j`, `k` and blocks work in screen columns, and `$` keeps an endless wanted column.
- A text may hold bytes that are not UTF-8, since Neovim records such bytes in a macro after `f`, `t` and `r` and we follow it. The engine keeps each as one private character, `U+10FF80` for byte 80 and so on, and the documentation of `text()` says so. A host that writes bytes turns them back.
- A character is a base with its combining marks, everywhere, patterns included.

## Keys

- Keys are fed one at a time. An unfinished command waits in the engine, and the state can be read after every key.
- The queue knows typed keys from keys that a macro or a mapping puts in. An undo step closes only when a typed key is read, so one `u` takes back a whole macro.
- Every command ends in ok or failed. A failed one drops the rest of the macro and its counts.
- Each fed key has a budget of steps. When a macro or a pattern uses it up, the engine stops, reports an error and stays usable. It ends as CTRL-C would: normal mode, the queue empty, and what was changed so far is one undo step. Nothing can hang the caller.
- Neovim's built-in mappings (`Y`, `&`, insert CTRL-U and CTRL-W, visual `*`, `#` and `@`, `Q`) are part of the engine.

## Repeat and undo

- `.` replays a recorded command: register, count, operator, motion or the size of the selection, and the insert keys. It is never a difference between two texts. A new count replaces both old counts. CTRL-O in insert mode ends that record and the undo step.
- `.` follows Neovim where that surprises: after a visual `p` or `P` it deletes the same size and pastes nothing. A `u` inside a macro takes back all that the macro has done so far.
- A command can cost an undo step and change no text, so steps are never worked out from a difference between two texts.
- An undo step holds the line changes, the cursor before, and the marks and visual area it moved, so undo brings a deleted line's mark back. `U` keeps its own copy of the line.

## Patterns

Our own backtracking matcher over the whole text, so `a\nb` crosses lines. It remembers failed pairs of node and position in patterns without back references, which keeps `\(a*\)*b` from growing without end.

- **In:** literals and escapes, `.` `^` `$` `\<` `\>` `\zs` `\ze`; `*` `\+` `\=` `\?` `\{n,m}` `\{-n,m}`; `\|` `\(\)` `\%(\)` `\1` to `\9`; `[]` with ranges, `^` and `[:name:]`; `\s \d \w \a \l \u \x \o \h \k`, their capitals, and `\_` before them; `\n \t \e \r \_. \_^ \_$ \_[]`; `\c \C \v \m \M \V`; `\@=` `\@!` `~`. An empty pattern means the last one. Offsets are `e s b + -` with counts, and `;`.
- **In a replacement:** `&` `\0` to `\9` `~` `\r \n \t \\ \& \u \U \l \L \e \E`.
- **Out, and reported as an error rather than matched as text:** lookbehind, `\@>`, `\&`, `\%[]`, the `\%` position items, `\%d` and its kind, `\Z`, equivalence classes, `\i \f \p` and their capitals, `\b`, and `\=` in a replacement. Lookbehind is the one a Vim user will miss. `\zs` covers most of its uses.

## What a host sees

Make an editor from text. Send a key: a character, a control key or a named key such as an arrow. Read the text, cursor with its unit, the wanted column that `j` and `k` aim for, mode, unfinished command, selection (other end and kind), the `:` or `/` line being typed, registers, marks, the last message, whether a macro records, and whether the text changed. An Ex line that the engine does not know, such as `:w` or `:q`, is handed to the host at once: the engine stops in front of the next key of a macro until the host has acted and says whether it worked. So `:w` in a macro saves the text as it is at that moment, and a `:w` that fails ends the macro, as in Neovim. A host that says nothing before the next typed key counts as ok. What would ask a person a question in Neovim, a backwards range or the flag `c`, is an error and changes nothing. Options are fixed at Neovim's defaults. Nothing else is public.

## Folders

```
engine/      the library, and a small program that replays cases from its input
tui/         the terminal program, with crossterm for the terminal alone
check/       generator, Neovim driver, comparer, shrinker, in Python
recorded/    Neovim's answers
holdout/     checks by a separate worker
exceptions/  accepted differences, one file each
```

`FORBIDDEN.md` names what may not be borrowed.
