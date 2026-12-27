# The terminal program

`rustvim FILE` opens one file, edits it with the engine and saves it. This page is the contract that the builder and the holdout writer share.

## Opening

- A file that does not exist opens empty and is made by the first save.
- Text is UTF-8. A file that is not is refused with a message and exit code 1, before the screen changes, and is not touched. A folder or an unreadable file is refused the same way, and so is a file with characters from U+10FF80 on, which the engine has for bytes that are not UTF-8.
- Such bytes can only come from a macro that is recorded and pasted. They show as `<80>` and are saved as the bytes they are, as in Neovim. The file is then no longer UTF-8 and does not open again.
- When every line ends in CRLF the text is shown without the CR, and saving puts it back, as Neovim does. In a file with both kinds the CR stays in the text.
- Without a file, with more than one, or when the output is not a terminal, it prints one plain line on how to use it and exits with 2. `--help` prints it too and exits with 0. Neither has colour.
- A byte order mark is hidden and kept, as Neovim does.
- The cursor starts on the first character of line 1 that is not a blank, as in Neovim.

## Keys

Every key goes to the engine. Lines after `:` that the engine hands over are these, and any other is an error in the message line.

| Line | Meaning |
|---|---|
| `:w` | Save. When the file on disk is no longer what was last read or saved, it refuses and says so, so that nobody's work is lost. A missing final newline is added, as Neovim does by default. An empty text saves 0 bytes. |
| `:w!` | Save over whatever is on disk. A file without write permission is still refused. |
| `:q` | Leave. With unsaved changes it refuses and says so. |
| `:q!` | Leave and drop the changes. |
| `:wq`, `:x` | Save and leave. `:wq` always writes, `:x` only when something changed. |

A save that fails, for example in a folder that may not be written, says why, keeps the text and does not leave. Saving writes into the same file, so permissions, links to it and hard links stay. That is not safe against a crash in the middle of a write, which is accepted. A missing final newline alone is no change. In a macro each of these lines acts at once, and one that fails ends the macro. Every way out ends with 0. SIGTERM and SIGHUP put the terminal back and save nothing. Text counts as unsaved when it differs from what is on disk after the last save or load, so undoing back to it is clean again.

Pasted text counts as typed keys, so a paste in insert mode gets automatic indent on top of its own. That is a known limit.

## The screen

- The text fills all rows but the last two. A long line is cut at the right edge and the view moves sideways with the cursor. Tabs stop at 8, wide characters take 2 columns, a control character shows as `^X` and one from 128 to 159 as `<85>`. The same goes for the file's name.
- The row before the last is the status line. Plainly readable in it: the mode in words (`NORMAL`, `INSERT`, `REPLACE`, `VISUAL`, `V-LINE`, `V-BLOCK`, `COMMAND`), the file's name, `[+]` when there are unsaved changes, `recording @a` while a macro records, the unfinished command, and the cursor as `line:column`, both from 1 and the column counted in screen columns. On a tab the cursor stands on its last cell in normal mode and on its first in insert mode, and the status line gives the column where it stands. After insert CTRL-O the mode reads `(INSERT)`, and while `r` waits it stays `NORMAL`.
- The last row holds the line being typed after `:`, `/` or `?`, or else the last message, which goes away with the next key.
- The terminal's own cursor is at the engine's cursor, or in the last row while a line is typed: a block in normal and visual mode, a bar in insert mode and while a line is typed, an underline in replace mode.
- The selection stands on its own ground. A new size of the window is drawn at once. In a window that is too small it draws what fits and never crashes.
- On leaving, on an error and on a panic the terminal is as it was before: the main screen, a visible cursor, no raw mode, its colours.

## The look

As in `.github/adrs/001-modal-editor-core/research/look.md`. In a ph pane what glows is drawn in ph's two neon colours, elsewhere the program draws the same look itself. `NO_COLOR` gives plain text with no colour, and the selection is then reversed. The mode's piece of the status line and the ground of the selection carry the neon. There is no separate line above the status line, since the text fills every row but the last two. When the mode changes, its piece of the status line goes to its new width and colour in 200 ms. Nothing else moves, and an idle program draws nothing. `make look` opens a copy of a sample file in `./tmp`.
