# The terminal program

Scope: `tui/`

`rustvim FILE` opens one file, edits it with the engine and saves it. `check/tui.py` and `holdout/tui.py` hold the program to this page. `crossterm` talks to the terminal, and `signal-hook` puts it back when the program is told to end.

## One file, UTF-8 or refused, before the screen changes

- A file that does not exist opens empty and is made by the first save.
- Text is UTF-8. A file that is not is refused with a message and exit code 1, before the screen changes, and is not touched. A folder or an unreadable file is refused the same way, and so is a file with characters from U+10FF80 on, which the engine has for bytes that are not UTF-8.
- Such bytes can only come from a macro that is recorded and pasted. They show as `<80>` and are saved as the bytes they are, as in Neovim. The file is then no longer UTF-8 and does not open again.
- When every line ends in CRLF the text is shown without the CR, and saving puts it back, as Neovim does. In a file with both kinds the CR stays in the text.
- Without a file, with more than one, or when the output is not a terminal, it prints one plain line on how to use it and exits with 2. `--help` prints it too and exits with 0. Neither has colour.
- A byte order mark is hidden and kept, as Neovim does.
- The cursor starts on the first character of line 1 that is not a blank, as in Neovim.

## Every key goes to the engine, and saving never loses somebody's work

Lines after `:` that the engine hands over are these, and any other is an error in the message line.

| Line | Meaning |
|---|---|
| `:w` | Save. When the file on disk is no longer what was last read or saved, it refuses and says so, so that nobody's work is lost. A missing final newline is added, as Neovim does by default. An empty text saves 0 bytes. |
| `:w!` | Save over whatever is on disk. A file without write permission is still refused. |
| `:q` | Leave. With unsaved changes it refuses and says so. |
| `:q!` | Leave and drop the changes. |
| `:wq`, `:x` | Save and leave. `:wq` always writes, `:x` only when something changed. |
| `:recover` | Show unsaved words that an earlier run left behind. |
| `:forget` | Delete them. |

A save that fails, for example in a folder that may not be written, says why, keeps the text and does not leave. Saving writes into the same file, so permissions, links to it and hard links stay. When the disk is full, the old bytes go back, or a file that the save has made goes away. If that fails too, the message says that the file is cut short, and the text counts as unsaved until a save works. The new bytes go over the old ones, and what is left of the old ones is cut off last, so a program that is killed as a save begins has lost nothing of the file. One that is killed later in a save can leave the new text with old bytes behind it. That and a crash of the whole machine in the middle of a write are not covered, which is accepted. A missing final newline alone is no change. In a macro each of these lines acts at once, and one that fails ends the macro. Every way out ends with 0. SIGTERM and SIGHUP keep the unsaved words, put the terminal back and leave the file alone. Without a controlling terminal no signal comes, so the program also looks twice a second whether its terminal is still there, and ends the same way when it is gone. Text counts as unsaved when it differs from what is on disk after the last save or load, so undoing back to it is clean again.

## Unsaved words lie in a second file until somebody says what becomes of them

- **Where.** In `$XDG_STATE_HOME/rustvim`, or else `~/.local/state/rustvim`, and only the owner can read it. Not beside the page, where `git add` would take unsaved words along. A file is named after the page, a number for its whole path, the time, and a number for the page that the words began from. It holds what a save would write and nothing else, so any editor opens it.
- **When.** Once the text differs from the page, and then at most once a second, by a thread of its own, so no key waits for the disk. When the terminal goes away and on SIGTERM and SIGHUP the last words are written first. A `kill -9` can take the last second, or more on a disk so slow that one write takes longer than a tenth of that. A crash of the whole machine is not covered.
- **How.** New words are written beside the last ones and then take their place, so a full disk leaves the last whole ones. The message line says that words are not kept until the first key after there is room, where no other message stands, and they are tried again once a second and at the end. A kill in the middle of a first write leaves a file that ends in `.new`, which is shown like any other.
- **When a file goes.** The program deletes its own file at `:w` and `:q!`, and when undo leads back to the page. A file that an earlier run left goes only at `:forget`, or when the page says exactly the same.
- **Opening the page again** shows the page as it is on disk and one line that says that there are words. `:recover` puts them on the screen and changes nothing on disk, and it refuses while there are other unsaved changes. The undo steps, registers, macros and marks start anew. With more than one text each `:recover` shows the next older one, and `:forget` deletes the one that was shown last, or the only one that the line at the start was about. It never deletes another, so when that one is gone or there are several, it refuses and says that `:recover` shows which one goes.
- **A page that changed meanwhile.** `:recover` says so, and `:w` refuses until `:w!`, as for any page that somebody else changed.
- **Two programs on one page** have a file each. Each holds a lock on its own, which the system lets go however the program ends. The second one says that there is another with unsaved words, and can neither show nor delete them.

Why: a closed terminal took everything since the last save. Neovim gets it back from a swap file.

## Pasted text is text and never a command

The terminal is asked to mark it (bracketed paste). In insert and replace mode it is typed, without its control characters, on the line after `:`, `/` or `?` only its first line, and anywhere else a message says that it needs insert mode. It is typed key by key, so it gets automatic indent on top of its own. That is a known limit, and so is a terminal that does not mark a paste: there it counts as typed keys.

## The text has the screen, and two rows are for the status and the message

- The text fills all rows but the last two. A long line is cut at the right edge and the view moves sideways with the cursor. Tabs stop at 8, wide characters take 2 columns, a control character shows as `^X` and one from 128 to 159 as `<85>`. The same goes for the file's name.
- The row before the last is the status line. Plainly readable in it: the mode in words (`NORMAL`, `INSERT`, `REPLACE`, `VISUAL`, `V-LINE`, `V-BLOCK`, `COMMAND`), the file's name, `[+]` when there are unsaved changes, `recording @a` while a macro records, the unfinished command, and the cursor as `line:column`, both from 1 and the column counted in screen columns. On a tab the cursor stands on its last cell in normal mode and on its first in insert mode, and the status line gives the column where it stands. After insert CTRL-O the mode reads `(INSERT)`, and while `r` waits it stays `NORMAL`.
- The last row holds the line being typed after `:`, `/` or `?`, or else the last message, which goes away with the next key.
- The terminal's own cursor is at the engine's cursor, or in the last row while a line is typed: a block in normal and visual mode, a bar in insert mode and while a line is typed, an underline in replace mode.
- The selection stands on its own ground. A new size of the window is drawn at once. In a window that is too small it draws what fits and never crashes.
- On leaving, on an error and on a panic the terminal is as it was before: the main screen, a visible cursor, no raw mode, its colours.

## The look is purple neon, and output that is not a terminal is plain

`tui/src/look.rs` holds the colours, and nothing else has any. `NO_COLOR` gives plain text with no colour, and the selection is then reversed. The mode's piece of the status line and the ground of the selection carry the neon. There is no separate line above the status line, since the text fills every row but the last two. When the mode changes, its piece of the status line goes to its new width and colour in 200 ms. Nothing else moves, and an idle program draws nothing. `make look` opens a copy of a sample file in `./tmp`.

Why: the program looks like phactory, the terminal multiplexer it was made beside. In one of its panes phactory's shader adds the glow, so the program draws there in the two colours that the shader looks for.

| Use | Value |
|---|---|
| Neon, in a ph pane | `184;44;255` in 24-bit colour, exactly |
| Neon as a ground, in a ph pane | `55;13;77` exactly |
| Purple, the leading colour | `168;112;255` |
| Blue | `0;176;255` |
| Hot pink | `255;94;135` |
| Ground of what is selected | `50;34;77`, and `55;13;77` in a ph pane with only neon or bright letters on it |
| Very dark purple, the ground of the status line | `30;20;48`. In a ph pane `55;13;77` |
| Blocked, done, error | amber `251;183;41`, green `41;201;121`, red `255;92;92`. Never used for decoration |
| Bright, name and dim text | `230;230;230`, `176;176;186`, `150;150;150` |

- **In a ph pane** (`PH_PANE` is set, only tested, never shown) the program draws what should glow in the two neon colours and nothing else near their hue. ph's shader turns the colours and adds the light. On a neon ground only plain neon or bright letters stand, since other grounds give a fringe.
- **Elsewhere** the program draws the same look itself. A line takes its colour from its place, `(x + y) / 56` turns through purple, blue, hot pink and back, so lines that meet agree.
- **Lines** are thin, with round corners. A title sits in the line with a blank on both sides. No blank row above the status line.
- **Motion.** A thing goes from where it was to where it goes in 200 ms on the curve `1 - (1 - t)^4`. The state changes first and the drawing follows, so no key waits for it. Nothing moves when nothing changed, and then nothing is drawn.
- **Plain output stays plain.** Whatever goes to a pipe or a file holds no colour: `make parity`, `make count`, the replay program and `--json`. The program that draws refuses to start when its output is not a terminal.
