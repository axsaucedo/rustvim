# The terminal program

`modal FILE` opens one file, edits it with the engine and saves it. This page is the contract that the builder and the holdout writer share.

## Opening

- A file that does not exist opens empty and is made by the first save.
- Text is UTF-8. A file that is not is refused with a message and exit code 1, before the screen changes, and is not touched. A folder or an unreadable file is refused the same way.
- When every line ends in CRLF the text is shown without the CR, and saving puts it back, as Neovim does. In a file with both kinds the CR stays in the text.
- Without a file, with more than one, or when the output is not a terminal, it prints one plain line on how to use it and exits with 2. `--help` prints it too and exits with 0. Neither has colour.

## Keys

Every key goes to the engine. Lines after `:` that the engine hands over are these, and any other is an error in the message line.

| Line | Meaning |
|---|---|
| `:w` | Save. A missing final newline is added, as Neovim does by default. An empty text saves 0 bytes. |
| `:q` | Leave. With unsaved changes it refuses and says so. |
| `:q!` | Leave and drop the changes. |
| `:wq`, `:x` | Save and leave. `:x` writes only when something changed. |

A save that fails, for example in a folder that may not be written, says why, keeps the text and does not leave. Saving keeps the file's permissions and follows a link to its target. Text counts as unsaved when it differs from what is on disk after the last save or load, so undoing back to it is clean again.

## The screen

- The text fills all rows but the last two. A long line is cut at the right edge and the view moves sideways with the cursor. Tabs stop at 8, wide characters take 2 columns, and a control character shows as `^X`.
- The row before the last is the status line. Plainly readable in it: the mode in words (`NORMAL`, `INSERT`, `REPLACE`, `VISUAL`, `V-LINE`, `V-BLOCK`, `COMMAND`), the file's name, `[+]` when there are unsaved changes, `recording @a` while a macro records, the unfinished command, and the cursor as `line:column`, both from 1 and the column counted in screen columns.
- The last row holds the line being typed after `:`, `/` or `?`, or else the last message.
- The terminal's own cursor is at the engine's cursor, or in the last row while a line is typed: a block in normal and visual mode, a bar in insert mode, an underline in replace mode.
- The selection stands on its own ground. A new size of the window is drawn at once. In a window that is too small it draws what fits and never crashes.
- On leaving, on an error and on a panic the terminal is as it was before: the main screen, a visible cursor, no raw mode, its colours.

## The look

As in `.github/adrs/001-modal-editor-core/research/look.md`. In a ph pane what glows is drawn in ph's two neon colours, elsewhere the program draws the same look itself. `NO_COLOR` gives plain text with no colour. `make look` opens a copy of a sample file in `./tmp`.
