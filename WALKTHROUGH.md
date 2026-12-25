# Walkthrough

## What it is

This is the editing engine of Vim as a Rust library, and `modal`, a small terminal program that opens, edits and saves one file with it. It does motions, operators, text objects, visual mode, registers, undo, search, substitute, macros and marks. It is for whoever wants to put Vim's keys into a program of their own, and `modal` is there to try them. The engine is checked against Neovim 0.11.5: on 7,918 fresh cases both ended in the same state in 7,903, which is 99.81%.

## How it is built

![A diagram. The terminal program and any other Rust program send keys to the engine and get text, cursor and mode back. The terminal program reads and saves one file. The checks send the same text and keys to the engine, through a replay program, and to Neovim, and compare the states.](docs/walkthrough/01-architecture.svg)

*A diagram, the one picture here that is not a run of the program.*

The engine takes one key at a time and holds all the state of editing: text, cursor, mode, registers, marks, undo and macros. A host sends the keys, reads the state and draws it. Lines such as `:w` go back to the host, since the engine knows no files.

`modal` is such a host. It keeps only what a screen needs, and the file as it last saw it. The checks are another: they type the same keys into the engine and into Neovim and compare everything after them.

Some things are left out on purpose. The engine has no dependencies and knows no screen, window or width, so commands that scroll are missing. `modal` has no configuration, no plugins and no second file.

## Set up

Everything here uses the checkout that is already on this Mac, `/Users/asaucedo/Programming/agentic/modal-editor-core`. Every shell block has absolute paths and needs nothing from an earlier shell, so you can paste it into a fresh one in any folder, and take the steps in any order. Two blocks belong to the one before them, since they look at or change the file it made: the one for a second pane in step 14, and the `diff` under "Try it on your own things".

You need Rust with `cargo`, `python3` and `git`, and Neovim at `/opt/homebrew/bin/nvim` for step 17 and for the last two blocks of the page. All four are on this Mac.

```sh
make -C /Users/asaucedo/Programming/agentic/modal-editor-core setup
make -C /Users/asaucedo/Programming/agentic/modal-editor-core build
```

- `setup` takes under a second. It installs nothing. It prints where the four tools are, or which one is missing.
- `build` prints nothing when it works. The first time takes about 13 s, and after that it is under a second. Every step builds what it needs, so you can also skip this.
- On another machine: `git clone git@github.com:axsaucedo/modal-editor-core.git`, and then put the path of that clone in the place of `/Users/asaucedo/Programming/agentic/modal-editor-core` in every block. The repository is private on your account.

## Feature tour

Every step makes its own small file in `/Users/asaucedo/Programming/agentic/modal-editor-core/tmp`, which git ignores, and opens it with the cursor on the first character. Then type the keys. A new line in the block of keys is only a pause to look: from step 2 on the picture shows the screen before the first line and after each one. Do not press Enter between them.

`<Esc>` is Escape, `<CR>` is Enter, `<C-v>` is Ctrl and v together. Leave each step with `<Esc>:q!<CR>`.

The pictures use a small terminal, so yours shows more rows and maybe more of a line. Apart from the second picture of step 1 they have the colours that `modal` sends in a ph pane, a pane of phactory. Its shader, which makes the neon glow, is not in them. The pictures are files in `/Users/asaucedo/Programming/agentic/modal-editor-core/docs/walkthrough`.

The keys of steps 2 to 13 also ran in Neovim, and it ends in the same state each time.

### 1. See the look

This opens a copy of a sample file, `/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/look.txt`, so change what you like. The keys go to the table and select its four lines. The status line shows the full path of the file. Where it does not fit, it is cut on the left, and the number of lines goes first.

```sh
make -C /Users/asaucedo/Programming/agentic/modal-editor-core look
```

Type:

```keys
15jVjjj
```

![The sample file with four table lines selected on dark purple, and V-LINE in neon purple in the status line. This is what the program sends inside a ph pane.](docs/walkthrough/02-look-ph.svg)

*`make -C /Users/asaucedo/Programming/agentic/modal-editor-core look` in a terminal of 80x24. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

![The same file and selection outside ph: V-LINE stands on a hot pink ground, and the status line and the selection are a greyer purple.](docs/walkthrough/03-look-plain.svg)

*`make -C /Users/asaucedo/Programming/agentic/modal-editor-core look` in a terminal of 80x24. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** The selection covers four whole lines and the mode says `V-LINE`. In a ph pane the program sends the colours of the first picture and the light comes on top. In another terminal it looks like the second. `430000` stands further right than the other numbers, since `Switzerland` is longer than a tab stop. Outside ph the piece with the mode fades to its new colour when you type `i`, `v` or `<Esc>`. In a ph pane its word changes at once.
- **Broken:** The selection stops short of a line, letters on purple are hard to read, a coloured fringe stands around the neon, or the first three lines of the table do not line up.

### 2. Change a word and repeat it with a dot

The first line of keys changes `red` to `blue`. Each dot does the same on the next line.

```sh
mkdir -p /Users/asaucedo/Programming/agentic/modal-editor-core/tmp
printf 'let colour = red;\nlet border = red;\nlet shadow = red;\n' > /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/dot.txt
make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/dot.txt
```

Type:

```keys
$bciwblue<Esc>
jb.
jb.
```

![Four screens: red becomes blue on the first line, then on the second, then on the third.](docs/walkthrough/04-dot.svg)

*`make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/dot.txt` in a terminal of 60x11. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** All three lines say `blue`, and each dot takes one key.
- **Broken:** The dot changes only a letter, types `blue` beside `red`, or leaves you in `INSERT`.

### 3. Change what is inside quotes, brackets and tags

`ci"` works from the start of the line. You need not go to the quotes first.

```sh
mkdir -p /Users/asaucedo/Programming/agentic/modal-editor-core/tmp
printf 'say("hello there");\nkeep this (and drop this)\n<b>an old title</b>\n' > /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/objects.txt
make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/objects.txt
```

Type:

```keys
ci"goodbye<Esc>
jda(
jditiNew<Esc>
```

![Four screens: hello there becomes goodbye inside its quotes, the bracket with its content is gone, and the title inside the b tag becomes New.](docs/walkthrough/05-text-objects.svg)

*`make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/objects.txt` in a terminal of 60x11. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** `say("goodbye");` keeps both quotes, the brackets are gone with what was in them, and `New` stands between the two tags.
- **Broken:** A quote, a bracket or a tag is missing or left over at an edge, or `ci"` does nothing because the cursor is not inside the quotes.

### 4. Edit many lines at once with a block

`<C-v>` starts a block and `$` stretches it to the end of every line, however long it is.

```sh
mkdir -p /Users/asaucedo/Programming/agentic/modal-editor-core/tmp
printf 'apples\npears\nplums\nfigs\n' > /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/block.txt
make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/block.txt
```

Type:

```keys
<C-v>3j$
A, fresh<Esc>
0<C-v>3jI- <Esc>
```

![Four screens: a block over four fruits of different length, then ", fresh" behind each, then a dash in front of each.](docs/walkthrough/06-block.svg)

*`make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/block.txt` in a terminal of 60x11. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** After `<Esc>` the text is on all four lines, right behind each word.
- **Broken:** Only the first line changes, or the added text stands in one straight column with blanks before it.

### 5. Search, change a match, repeat on the next

`cgn` changes the match. `n` goes to the next one and `nn` skips one, so you decide which cats become dogs.

```sh
mkdir -p /Users/asaucedo/Programming/agentic/modal-editor-core/tmp
printf 'the cat sat\na cat ran and a cat hid\none more cat\n' > /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/search.txt
make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/search.txt
```

Type:

```keys
/cat
<CR>cgndog<Esc>
nn.
```

![Four screens: the search is typed, the first cat becomes dog, and after nn. the third cat is a dog while the second is still a cat.](docs/walkthrough/07-search.svg)

*`make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/search.txt` in a terminal of 60x11. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** The first and the third cat are dogs, the second and the fourth are still cats.
- **Broken:** The second cat changes, or the dot types `dog` in the middle of a word.

### 6. Substitute with groups and a change of case

Swap first name and surname on every line, with the surname in capitals. The cursor waits behind the command until you press `<CR>`. `u` takes all of it back.

```sh
mkdir -p /Users/asaucedo/Programming/agentic/modal-editor-core/tmp
printf 'Ada Lovelace\nGrace Hopper\nEdsger Dijkstra\n' > /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/names.txt
make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/names.txt
```

Type:

```keys
:%s/\v(\w+) (\w+)/\U\2\E, \1/
<CR>
u
```

![Four screens: the command in the last row, then LOVELACE, Ada and the other two names swapped, then the old text again.](docs/walkthrough/08-substitute.svg)

*`make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/names.txt` in a terminal of 60x11. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** Three lines like `LOVELACE, Ada`, and a single `u` brings all three back.
- **Broken:** The first name is in capitals too, `\U` stands in the text, or `u` restores only one line.

### 7. Record a macro and play it three times

`qa` starts to record, `q` ends it. The macro puts one line in quotes and goes down a line.

```sh
mkdir -p /Users/asaucedo/Programming/agentic/modal-editor-core/tmp
printf 'red\ngreen\nblue\nwhite\n' > /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/macro.txt
make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/macro.txt
```

Type:

```keys
qaI"<Esc>A",<Esc>j
q
3@a
```

![Four screens: the first line in quotes with "recording @a" in the status line, the end of the recording, then all four lines in quotes.](docs/walkthrough/09-macro.svg)

*`make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/macro.txt` in a terminal of 60x11. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** `recording @a` shows until you press `q`. After `3@a` all four lines are in quotes, each with one comma.
- **Broken:** A line has doubled quotes, one line is left out, or `recording @a` stays.

### 8. Move, and join a motion to an operator

`%` jumps to the matching bracket, `>i{` indents what is inside it, `gUw` makes a word upper case, `d2w` deletes two words, and a comma counts as one.

```sh
mkdir -p /Users/asaucedo/Programming/agentic/modal-editor-core/tmp
printf 'fn area(w: u32, h: u32) {\nlet a = w * h;\nprint(a);\n}\n' > /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/motions.txt
make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/motions.txt
```

Type:

```keys
$%
>i{
ggwgUw
2wd2w
```

![Five screens: the jump to the closing brace, the two inner lines indented, the parameter in capitals, and two words deleted.](docs/walkthrough/10-operators.svg)

*`make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/motions.txt` in a terminal of 60x11. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** The two inner lines move by one tab and the braces stay. `d2w` removes `u32, ` and the cursor stands on `h`.
- **Broken:** The line of a brace moves too, `gUw` changes more than the `w`, or `d2w` leaves the comma or takes the `h` too.

### 9. Jump to a character on the line

`f,` goes to a comma, `;` to the next one, `,` back. `dt,` deletes up to the next comma and leaves it.

```sh
mkdir -p /Users/asaucedo/Programming/agentic/modal-editor-core/tmp
printf 'one, two, three, four\n' > /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/find.txt
make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/find.txt
```

Type:

```keys
f,;
,
dt,
```

![Four screens: the cursor on the second comma, back on the first, then the word two is gone.](docs/walkthrough/11-find.svg)

*`make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/find.txt` in a terminal of 60x11. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** The line reads `one, three, four`.
- **Broken:** Two commas in a row are left, or none.

### 10. Keep two texts in registers

The first line is yanked into register `a`. The second is deleted, which must not touch `a`.

```sh
mkdir -p /Users/asaucedo/Programming/agentic/modal-editor-core/tmp
printf 'first\nsecond\nthird\n' > /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/registers.txt
make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/registers.txt
```

Type:

```keys
"ayyjdd
"ap
p
```

![Four screens: the second line deleted, then the line first pasted from register a, then the line second pasted.](docs/walkthrough/12-registers.svg)

*`make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/registers.txt` in a terminal of 60x11. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** `"ap` gives `first` and plain `p` gives `second`.
- **Broken:** Both pastes give the same line, or the text lands in the middle of a line instead of below it.

### 11. Undo and redo in Vim's steps

Two changes, so two undos: everything typed in one insert is one step. Watch `[+]`, the sign for unsaved changes.

```sh
mkdir -p /Users/asaucedo/Programming/agentic/modal-editor-core/tmp
printf 'one two three\n' > /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/undo.txt
make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/undo.txt
```

Type:

```keys
dwA and four<Esc>
u
u
<C-r><C-r>
```

![Five screens: two changes, the first undo removes the typed text, the second brings back the deleted word and the plus sign is gone, two redos bring both changes back.](docs/walkthrough/13-undo.svg)

*`make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/undo.txt` in a terminal of 60x11. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** The first `u` removes ` and four` as a whole. After the second `u` the `[+]` is gone, since the text is what is on disk again. Two `<C-r>` bring both changes back.
- **Broken:** `u` takes away single letters or both changes at once, or `[+]` stays when the text is the old one.

### 12. Set a mark and come back

`ma` marks the place, `G` leaves it, `` `a `` returns to the exact character. ``d'a`` deletes from here to the line of the mark.

```sh
mkdir -p /Users/asaucedo/Programming/agentic/modal-editor-core/tmp
printf 'keep one\ndrop two\ndrop three\ndrop four\nkeep five\n' > /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/marks.txt
make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/marks.txt
```

Type:

```keys
jwmaG
`a
jjd'a
```

![Four screens: the cursor at the end of the file, back on the marked word, then the three marked lines are gone.](docs/walkthrough/14-marks.svg)

*`make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/marks.txt` in a terminal of 60x11. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** `` `a `` lands on the `t` of `two`, and only the two `keep` lines are left.
- **Broken:** You land at the start of the line, or a `keep` line is deleted or a `drop` line stays.

### 13. Correct yourself while typing

While you type, `<C-w>` deletes the word before the cursor and `<C-r>"` puts in what was last yanked, here `green`.

```sh
mkdir -p /Users/asaucedo/Programming/agentic/modal-editor-core/tmp
printf 'green tea\n' > /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/insert.txt
make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/insert.txt
```

Type:

```keys
yiwoI like black
<C-w>
<C-r>" tea<Esc>
```

![Four screens: I like black is typed, black is taken away, and green tea stands there instead.](docs/walkthrough/15-insert.svg)

*`make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/insert.txt` in a terminal of 60x11. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** The new line reads `I like green tea`, and you never left `INSERT` to fix it.
- **Broken:** `<C-w>` takes the whole line, or `<C-r>"` types a quote.

### 14. Save, and be refused when the file changed

The block in the middle is for a second pane. It adds a line to the file behind the back of the program.

```sh
mkdir -p /Users/asaucedo/Programming/agentic/modal-editor-core/tmp
printf 'milk\nbread\n' > /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/save.txt
make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/save.txt
```

Type:

```keys
A, two litres<Esc>:w<CR>
```

In a second pane:

```sh
echo eggs >> /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/save.txt
```

Back in the first pane, type:

```keys
jA, sliced<Esc>:w<CR>
:w!<CR>
```

![Four screens: the first save says 23 bytes, the second is refused in red because the file changed on disk, and w with an exclamation mark saves.](docs/walkthrough/16-save.svg)

*`make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/save.txt` in a terminal of 60x11. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** The first `:w` says `saved, 23 bytes`. The second is refused in red and `[+]` stays. `:w!` saves over the file, so `eggs` is gone: `cat /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/save.txt` in the second pane shows the two lines on the screen.
- **Broken:** The second `:w` says `saved`. Then the program throws away what somebody else wrote, without a word.

### 15. Leave with unsaved changes

The first `:q` is refused. After the undo there is nothing to lose, so the second one leaves. The last screen is the one before it leaves.

```sh
mkdir -p /Users/asaucedo/Programming/agentic/modal-editor-core/tmp
printf 'do not lose me\n' > /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/quit.txt
make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/quit.txt
```

Type:

```keys
dw
:q<CR>
u
:q<CR>
```

![Four screens: a word deleted, quitting refused in red because the change is not saved, then the word back and no plus sign.](docs/walkthrough/17-quit.svg)

*`make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/quit.txt` in a terminal of 60x11. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** The first `:q` says `not saved` and stays. The second leaves, your prompt is back as it was, and `cat /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/quit.txt` shows the old line.
- **Broken:** It leaves at the first `:q`, or your shell afterwards shows no typed letters, a wrong cursor or odd colours.

`:wq` and `:x` save and leave. `:q!` leaves and drops the changes.

### 16. Use the engine in a program of your own

The engine is a library. This makes a small program in `/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/embed` and runs it. The first run also builds the engine once more, which takes a few seconds.

```sh
mkdir -p /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/embed/src
cat > /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/embed/Cargo.toml <<'EOF'
[package]
name = "embed"
edition = "2024"

[dependencies]
engine = { path = "/Users/asaucedo/Programming/agentic/modal-editor-core/engine" }

[workspace]
EOF
cat > /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/embed/src/main.rs <<'EOF'
use engine::{Editor, Key};

fn main() {
    let mut editor = Editor::new("one two\nthree\n");
    for key in [Key::Char('d'), Key::Char('w'), Key::Char(':'), Key::Char('w'), Key::Enter] {
        editor.key(key);
        // The engine has no files, so it hands lines such as :w to its host.
        while let Some(line) = editor.host_line().map(str::to_string) {
            println!("the engine asks for :{line}");
            editor.host_done(line == "w");
        }
    }
    println!("the text is now {:?}", editor.text());
    println!("mode {}, cursor {:?}", editor.mode(), editor.cursor());
}
EOF
cargo run --quiet --manifest-path /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/embed/Cargo.toml
```

![Three lines of output: the engine asks for :w, the text is now two and three, and the mode is n with the cursor at line 1, column 0.](docs/walkthrough/18-embed.svg)

*What `cargo run --quiet --manifest-path /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/embed/Cargo.toml` prints, in full. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** `dw` took `one ` away, and the engine asks its host to save instead of doing it.
- **Broken:** The text still starts with `one`, or the line about `:w` is missing, so a host never learns that it should save.

This opens the documentation of the library in the browser:

```sh
cargo doc --manifest-path /Users/asaucedo/Programming/agentic/modal-editor-core/Cargo.toml --no-deps -p engine --open
```

### 17. Let Neovim judge

This makes 800 new cases of text and keys, types each into Neovim and into the engine, and compares text, cursor, mode, registers, marks and undo. It takes about a minute, and up to four when the machine is busy. It reads nothing of your Neovim setup.

```sh
make -C /Users/asaucedo/Programming/agentic/modal-editor-core parity
```

![The last lines of the output: a table with the agreement for each family of commands, such as motion, operator and text-object, and the total.](docs/walkthrough/19-parity.svg)

*The last 24 lines that `make -C /Users/asaucedo/Programming/agentic/modal-editor-core parity` prints. A rendering of the program's real output, not a photograph of a window. The shader of ph is not in it.*

- **Right:** The cases are new each time, so your numbers differ a little. Most families are at 100%, a few single misses in all are normal, and the line `OVERALL` says more than 99%.
- **Broken:** Several misses in one family, or `OVERALL` under 99%. A family with few cases falls far with one miss, so look at the count and not only at the percentage.

Above the part in the picture stands a long list by command. With 800 cases each command has only one or two, so one miss shows there as 50%. Ignore the list in a short run.

The output names two commands in a short form. From any folder, `make parity SEED=...` is `make -C /Users/asaucedo/Programming/agentic/modal-editor-core parity SEED=...`, and `python3 check/check.py one TEXT KEYS` is `python3 /Users/asaucedo/Programming/agentic/modal-editor-core/check/check.py one TEXT KEYS`.

This is quicker, but it does not reach every family. It names those without a case.

```sh
make -C /Users/asaucedo/Programming/agentic/modal-editor-core parity COUNT=100
```

## Try it on your own things

Nobody has typed in `modal` yet, and it has never opened one of your files. Only sample files and generated texts went through it. So start with a copy:

```sh
mkdir -p /Users/asaucedo/Programming/agentic/modal-editor-core/tmp
cp /Users/asaucedo/Programming/agentic/modal-editor-core/README.md /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/mine.md
make -C /Users/asaucedo/Programming/agentic/modal-editor-core run FILE=/Users/asaucedo/Programming/agentic/modal-editor-core/tmp/mine.md
```

Put a note or a source file of yours in the place of `/Users/asaucedo/Programming/agentic/modal-editor-core/README.md`, here and in the next block. Edit for a few minutes as you normally do, save with `:w`, leave with `:q`, and look at what changed:

```sh
diff /Users/asaucedo/Programming/agentic/modal-editor-core/README.md /Users/asaucedo/Programming/agentic/modal-editor-core/tmp/mine.md
```

Only your edits should be there. The next step is a file in a git repository with nothing uncommitted: `git -C REPO diff` shows what `modal` did, and `git -C REPO restore FILE` undoes it, where `REPO` is the absolute path of that repository. Give `modal` the absolute path of the file too.

- **What it reads:** the one file you name, and nothing else. No configuration, and not your Neovim setup.
- **What it refuses:** a file that is not UTF-8, with a message and without touching it. `make` then adds an error line of its own.
- **Mind the name:** a file that does not exist opens as an empty one, without a word. A wrong name looks like an empty file.
- **What it writes:** the same file, only at `:w`, `:w!`, `:wq` and `:x`. No swap file, no backup, no undo file. A file whose last line has no line end gets one, as in Neovim.
- **How to undo it:** `u` while it is open. After you leave, only your copy or git brings the old text back.

## What is not there

**Take care with three missing commands, since the keys after them still count and can change your text.** `=` is ignored, so `=ip` inserts a `p` and stays in `INSERT`. `gq` is ignored too, so `gqip` pastes. `CTRL-W s` deletes a character and starts to insert. `u` takes it back.

The other keys here do nothing unless the line says otherwise.

- **Scrolling.** `CTRL-D`, `CTRL-U`, `CTRL-F`, `CTRL-B`, `CTRL-E`, `CTRL-Y`, `zz`, `zt`, `zb`, `H`, `M` and `L`. The view follows the cursor. You will miss this first.
- **Numbers and layout.** `CTRL-A`, `CTRL-X`, `gq` and `=`.
- **Windows and more than one file.** No `:e`, no `:split`, no `CTRL-W`.
- **Most lines after `:`.** There are `:s` with its repeats, a line number, `:w`, `:w!`, `:q`, `:q!`, `:wq` and `:x`. The rest, such as `:g`, `:d`, `:sort`, `:set`, `:noh` and `:!`, says `no such command here`.
- **The system clipboard.** `"+` and `"*` are ordinary registers inside the program, so nothing reaches other programs.
- **Other habits.** `ZZ`, `CTRL-Z`, folds, completion with `CTRL-N`, spelling and `gf`.
- **On the screen.** No mouse, no syntax colours, no line numbers, no marking of all matches of a search. Long lines are cut at the edge and not wrapped.
- **Configuration.** None at all. A tab is 8 columns wide.
- **Paste from the terminal.** It counts as typed keys. In insert mode, indented text gets more indent on every line. In normal mode, the text runs as commands.
- **Safety in a crash.** Saving writes into the file itself. If the machine stops in the middle of it, the file can be cut short.

Where the engine differs from Neovim, `/Users/asaucedo/Programming/agentic/modal-editor-core/exceptions` says how and why.

Only you can judge these:

- **The look** in a real ph pane with the shader on, and in your own terminal. Nobody has seen either.
- **The feel.** Whether your fingers find what they expect.

## If something looks wrong

This is the one command:

```sh
make -C /Users/asaucedo/Programming/agentic/modal-editor-core test
```

It takes about 75 to 90 seconds and does not need Neovim. It ends with a table in which only the patterns are not complete, 438 of 440. The line above the table names the two, `pattern 26` and `pattern 73`, which are accepted. Anything else that misses is a fault.

To ask Neovim about the exact thing you saw, give it the text and the keys:

```sh
python3 /Users/asaucedo/Programming/agentic/modal-editor-core/check/check.py one 'one two\n' dwu
```

It prints the state in both and says whether they agree. If they do, it is what Neovim does too. If they do not, that line is all a report needs.

- Read `/Users/asaucedo/Programming/agentic/modal-editor-core/exceptions/README.md` first. That folder has the differences we know.
- The checks are in `/Users/asaucedo/Programming/agentic/modal-editor-core/check` and the answers of Neovim in `/Users/asaucedo/Programming/agentic/modal-editor-core/recorded`.
- For the screen, the colours and saving, read `/Users/asaucedo/Programming/agentic/modal-editor-core/tui/README.md`. It says what `modal` should do.
- `/Users/asaucedo/Programming/agentic/modal-editor-core/REPORT.md` says how well all of this is checked, and where it is not.
- This draws the pictures of this page again. It takes a minute and a half or more. The picture of step 17 changes each time, since its cases are new:

```sh
python3 /Users/asaucedo/Programming/agentic/modal-editor-core/docs/walkthrough/render.py
```
