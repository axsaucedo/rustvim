# Modal editor core checked against Neovim

Portfolio candidate, written 2026-12-24. Grades: **measured** (we ran it, command given), **read** (primary source), **reported**. Estimates say so. Scripts are in [portfolio-products-scripts](portfolio-products-scripts/README.md). The earlier page on the whole editor is [modal-editor](../candidates/modal-editor.md); this one covers only the engine.

**In short:** the best-checked project of the four and the deepest. Neovim answers thousands of questions a second, for free, with the same answer every time. The price is that the owner gets nothing he uses daily for a long while.

## 1. What it is

A library that does Vim's editing: text, a cursor, registers and marks go in with a key sequence, and the changed text, cursor, registers and mode come out. A small terminal program around it opens one file, so that a person can try it. Its first user is the factory, as a line of work with a trustworthy check; the owner comes later, when a tool of his needs Vim keys in a text box or when it grows into an editor.

## 2. Why it matters to the software factories work

It is the cleanest test of the **sink**, and of the claim that small checkable items sustain volume.

- Run 2's weak point was that the building agent wrote the expected answer in 145 of 169 tests ([review](../runs/run-2-review.md)). Here Neovim writes it. An agent cannot be wrong about what `d2w` does and pass.
- The items are tiny and independent: one command, one count, one text object. That is the condition round 1 named for reaching high volume.
- It gives a number nobody can argue with: the share of random key sequences on which we agree with Neovim. A run can report it every hour with nobody present.
- It also tests the opposite lesson. The number can climb for weeks while nobody uses the product. If that happens, the factory learns that a perfect sink does not replace a source.

## 3. Version 1

1. You can move by character, word, line, sentence, paragraph and matching bracket, with counts.
2. You can jump to a character in the line and repeat the jump (`f`, `t`, `;`, `,`).
3. You can delete, change, copy, indent and change case with any motion.
4. You can use text objects for words, quotes, brackets, sentences, paragraphs and tags.
5. You can insert, append, open lines and replace, and correct yourself while typing as in Vim.
6. You can select by character, by line and by block, and act on the selection.
7. You can copy into named, numbered and small-delete registers and paste from them.
8. You can undo and redo, and get exactly the steps Vim would give you.
9. You can repeat the last change with `.`, with a new count.
10. You can search forward and back with Vim's patterns, and use a search as a motion.
11. You can substitute over a range, with groups and flags.
12. You can record a macro and play it back.
13. You can set marks and go back to where you were.
14. You can open, edit and save one file in a terminal, and see the mode and the cursor.
15. You can embed the engine in another Rust program with a small interface: send keys, read state.

## 4. The sink

| Features | Where the expected answer comes from | Reference and how it runs |
|---|---|---|
| 1 to 13 | A real program, run live | Neovim 0.11.5, installed. Same text and keys to both; compare text, cursor, mode, registers, marks. |
| 1 to 13, second opinion | A second real program | `/usr/bin/vim` 9.1, installed with macOS |
| 1 to 13, chosen hard cases | Published test suites | Vim's editing tests and Neovim's `test/functional/editor` |
| 14, saving a file | A real program | the bytes on disk against Neovim's after `:w` |
| 14, how it looks | The agent's own account | a snapshot of the screen |
| 15 | The agent's own account | its first outside user would be the real check |

**Share of version 1 with a non-agent source of truth: about 90%** (13 features fully, saving partly, of 15). This is a judgement from counting the list.

### What we measured about Neovim as a reference

- **It is fast.** 5,000 random sequences of 1 to 20 commands on random text take 0.6 seconds in one process, through `:normal!`. **measured**, `oracle.lua`.
- **It repeats itself.** Two runs with the same seed give identical files. **measured**, `cmp a.tsv b.tsv`.
- **The obvious way to ask is subtly wrong.** Of 2,000 cases, 202 (10%) end differently when the same keys are really typed into Neovim over RPC. 199 of the 202 contain the letter `u`. The examples we read show why: run from a script, one undo takes back the whole sequence, and even the text the test had just put in, so the buffer ends up empty. Typed, it takes back one change. So the harness must type keys. That is slower, about 330 cases a second, which still gives over a million an hour from one process. **measured**, `embed.lua`.
- **Two references agree once their options match.** With default settings Vim and Neovim agree on 3,651 of 5,000 cases (73%). After setting about 20 options alike (automatic indent, start of line, the `cpoptions` flags and so on) they agree on 14,962 of 15,000 (99.75%). **measured**, `replay.vim`, three seeds. We did not classify the 38 that are left; some may be knock-on effects of one difference, since a few pieces of state carry over between cases. Both sides were asked with `:normal!` here, so this figure says nothing about undo. The lesson is that every option is part of the question, and the run must write them down before the first comparison.

### What the suites really offer

- Vim has about 8,200 test functions in 323 files. The files that are about editing (normal, visual, text objects, registers, undo, search, substitute, put, increment and 20 more) hold about 860. **measured** on a shallow clone, `grep -cE '^\s*(func|def)!? (g:)?Test_'` per file; the choice of files is ours. This closes a gap that the earlier editor page left open: the usable part is about a tenth.
- Neovim has 8,374 cases in 491 files, of which 528 are in `test/functional/editor`. **measured** the same way.
- Both suites are written in the editor's own script or API, so they do not run against our engine as they are. Their value is as a list of hard cases to turn into key sequences, and then Neovim gives the answer again.

So the live program is the sink, and the 8,000 tests are mostly a source of ideas. The brief's headline number is about ten times too generous as a count of ready checks.

## 5. The source

- **The disagreement list.** A generator makes random cases, the harness shrinks each failure to its shortest form, and each distinct one is an item. It refills itself until parity is near.
- **The command index.** Vim's own help lists every normal-mode command. Each row not yet done is an item.
- **The two suites,** as above.
- **The owner's own use** exists only if the engine lands in something he opens. The best route is phactory, whose copy mode, search boxes and quick prompt all take typed text (see section 7).

## 6. What exists already

Sizes are lines of code from `cloc` on shallow clones, main language only. Stars and licences from `gh api`. All **measured** 2026-12-24.

| Tool | Size | Licence | What to learn |
|---|---|---|---|
| Neovim | 262,018 C, 354,154 Lua | Apache-2.0 and Vim | The reference. Can be driven headless over RPC. |
| Vim | 427,970 C | Vim | Second reference |
| Helix | 84,967 Rust | MPL-2.0 | A clean Rust text core. Not Vim: it selects first, then acts. |
| evil-helix | fork of Helix | MPL-2.0 | Its README lists only a handful of Vim commands and motions, after years. Bending another model to Vim is hard. **read** https://github.com/usagi-flow/evil-helix |
| Kakoune | 24,142 C++ | Unlicense | 702 tests, each a folder with input, keys and expected output. The best format to copy. |
| vis | 22,963 C | ISC | Runs the same keys through Vim and itself and compares. The oldest example of this idea we found. **read** `test/vim/README.md` |
| IdeaVim | not measured | MIT | Runs its tests in Neovim as well. **read** `CONTRIBUTING.md` |
| Zed's Vim mode | not measured | GPL (licence file in the crate) | Records Neovim's answers in files and replays them in CI: 298 recordings, 460 KB. **read** https://github.com/zed-industries/zed/tree/main/crates/vim |

Three things follow.

1. **The method is proven, not new.** vis, IdeaVim and Zed all compare with a real Vim or Neovim. Ours would be new in generating the cases at scale and letting them drive the work. IdeaVim has property tests too, and calls them "flaky by nature".
2. **Zed's record-and-replay is the shape to use.** The fast check reads recorded answers; a slower one asks the live program and refreshes them. That also stops the engine from quietly calling Neovim at run time.
3. **The list of exceptions is where it goes soft.** A code search finds IdeaVim's marker for "Vim behaves differently here" in 105 files and "test without Neovim" in 408. Search hits, not test counts, and many will be honest. But this is how a differential check dies: one exemption at a time.

We found no Vim engine written by agents with measured parity, which agrees with the earlier page.

## 7. Overlap

- **phactory:** it already has its own small copy mode with vi keys, one part of which is checked against real tmux (`c02`). That is the only overlap. The engine could later replace it and serve its text boxes. That is a suggestion, not a request the owner has made.
- **Generic differential harness (candidate):** strong overlap. The harness here is "generate, run both, compare, shrink, record". Build it inside this repository first, and lift it out when a second project needs it. If the harness is run as its own project, this is its best first customer.
- **Record-and-replay fakes (candidate):** the recorded answers are the same idea on a smaller scale.
- **Its own repository:** yes. It is a library with no tie to anything else.

## 8. Stack and shape

Rust, because phactory is Rust and the most likely first user, and because speed matters when a check means a million cases. The text structure can be an existing rope crate or a plain list of lines; start with the list of lines, since it is simpler and files in tests are small.

```
engine/      the library: text, motions, operators, registers, undo, search
tui/         the one-file terminal program
check/       generator, Neovim driver, comparer, shrinker (shares no code with engine/)
recorded/    Neovim's answers, by command
exceptions/  every accepted difference, one file each, with a reason
adrs/        design record
Makefile     help, setup, run, test, parity
```

`make test` replays the recordings in seconds. `make parity` runs live for a set time and prints one number.

## 9. How phactory helps build it, and what feedback that produces

- One tab for the project (`ph new -n editor-core`), with a worker per family of commands beside it (`ph new --right`) and the parity run in its own pane.
- The orchestrator uses `ph wait <panes> --any --timeout` in place of sleeping, `ph read` for the last lines, and `ph ls --json` to see who is blocked.
- **What it exercises in ph:** long unattended waits, many workers for days, a pane that prints a lot for hours, and a full-screen program being started and killed over and over. phactory's own feature list says that its blocked and error states, and every Codex state, are proven only with fake programs (**read**, `adrs/features.md`). A run of several days with real agents would be the first real evidence.
- **Likely requests:** a wait that also reports how long each pane has been in its state, a record of finished workers, and a view of one number over time.

## 10. Autonomy

**High.** A machine can judge nearly all of it.

| Question the run would ask | Default |
|---|---|
| Vim or Neovim where they differ? | Neovim, the one he uses |
| Which options? | Neovim's defaults, written in one file, the same for both sides |
| Vim's regular expressions or a Rust crate's? | Vim's syntax, for the common subset; list what is missing |
| What about commands that need a window, folds or plugins? | Out of version 1, listed |
| May a difference be accepted? | Only with a file in `exceptions/`; more than 20 stops the run's claim of success |
| When is it done? | 99.5% on fresh random cases, by command family, with no family below 98% |

**Needs the owner:** whether it should ever become an editor, which look the terminal program has, and whether phactory takes it in. None of these blocks version 1.

## 11. Size and time

**Estimates.** They rest on phactory (about 22,100 lines of Rust in 5 days, with the owner there up to 10 hours a day) and on vis, a complete small editor in 22,963 lines of C.

- Engine 8,000 to 11,000 lines, checks 2,000 to 3,000, terminal program 500 to 800.
- 4 to 6 days of autonomous work. The first 90% of parity should come in one or two days, and the rest is slow: round 1 found that parity work is fast up to 97 to 99% and slow after.
- 200 to 350 commits that touch the engine or its checks, plus 60 to 100 for records. phactory made 231 product or test commits for its 22,100 lines, about 96 lines each. This assumes smaller ones.
- Undo steps, block selection and Vim's patterns are the likely time sinks.

## 12. Risks

- **The generator avoids the hard cases.** Random keys rarely make a meaningful macro or a block paste over short lines. A high number then means little. Defence: report the number per command family, and count how often each command really changed something.
- **The engine learns to satisfy the comparison.** Defence: fresh seeds for every run, seeds chosen outside the builder's reach, and Neovim missing from the path when the engine is built and tested.
- **Exceptions pile up.** Defence: the limit above.
- **Success without use.** This is the real one. If nothing adopts the engine within a month of version 1, stop.
- **Licences.** Do not copy Zed's recordings or code (GPL). Record our own from Neovim. Copying Vim or Neovim test text brings their licence with it.
- **Never touch:** his Neovim settings, plugins, history or undo files. Every reference process runs with `--clean`, no swap file, no shada file and its state folders inside the project. The random generator must never include commands that run a shell or write files (`:!`, `!` as an operator, `ZZ`, `:w`), because it would run them for real.
