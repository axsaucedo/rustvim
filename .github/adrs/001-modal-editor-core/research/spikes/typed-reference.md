# Spike 1: typed-reference

**Question.** Do keys sent with `nvim_input` over RPC to `nvim --embed --headless` give the same answer as keys typed into a real terminal, every time?

**Answer.** Yes, if the driver feeds one key at a time and waits in the right way. All at once is wrong, and asking Neovim something between two keys is wrong too. One process can serve many cases, with the reset below. `:normal!` is not usable.

Reference: Neovim 0.11.5, `-u NONE -i NONE -n`, 80 by 24. Scripts are in [typed-reference/](typed-reference/): `ref.py` (routes, barrier, reset, state), `gen.py` (14 families, one case in five cut at a random key), `run.py` (record and compare), `hard.py` (cases from the help), `probes.py` (small questions).

## Results

| Comparison | Cases | Differ |
|---|---|---|
| RPC against a terminal that nobody asks anything, 20 ms between keys | 2,100 | 3, all explained |
| the same 3, with 1.2 s between keys | 3 | 0 |
| RPC against a terminal asked over a socket after keys | 2,100 | 1, the asking is the fault |
| one process with the reset, in order against shuffled | 4,000 | 0 |
| one process with the reset against a fresh process each | 400 | 0 |
| all keys in one `nvim_input` | 2,100 | 155 (7%) |
| `nvim_get_mode` after every key | 2,100 | 2 |
| `silent! normal!` | 2,100 | 1,695 (81%); text in 269 (13%), undo walk in 1,272 (61%) |
| chosen cases with the answer from the help | 94 | 0 |

The seed is 1798146216. The gate asks for 10,000 cases in order and shuffled. This page has 4,000, because the machine is overloaded and a run of 10,000 stopped on a fault in my reset (the command-line window, below). An earlier 10,000 cases run twice in fresh processes, on two seeds, gave 0 differences, but with the older barrier that asks after every key. The machine was shared and very busy (load 30 to 250), so the runs use two jobs, and speeds are low.

**The 3 terminal differences.** All are the "last change" mark after an error while a macro is recorded. Neovim then pauses for 1 second, the keys typed in the pause wait together, and Neovim inserts them as one change. Someone who waits gets the RPC answer.

**The 1 socket difference** (case 1300, register 1 and undo). The terminal that nobody asks agrees with RPC in 3 of 3 runs, and RPC gives one answer in 16 of 16. Asking with `nvim_get_mode` after every key over plain RPC gives a difference in the same case.

**Escape as Alt.** A lone Escape needs more than 50 ms (`ttimeoutlen`) before the next key on a terminal. The runs leave 200 ms after it. RPC has no such problem.

## 1. The barrier

- A normal request does not overtake keys while Neovim is idle: 0 of 5,000 reads came too early when keys and reads went out in one write. Neovim's source says why: events wait until no key is left (`state_enter`).
- In the middle of a command (`f`, `"`, a count, CTRL-V) Neovim is blocked. A normal request then hangs. `nvim_get_mode` answers at once, but if it travels with the next key the answer is stale: 5,000 of 5,000. Sent after the reply to `nvim_input`: 0 of 5,000.
- A queued request counts as an event between two keys. After a cursor key in Insert mode it changes the result. `<C-v>jIx<Right>ab<Esc>` on two lines `abc def` gives `xaaabc def` on line 2 in a terminal and `ababbc def` when asked between keys.
- A key sent too early, while a macro plays or a character is inserted, changes undo steps and the last-change mark. My first two barriers had this race. They looked right on thousands of cases and failed under load.

The barrier that holds, `idle()` in `ref.py`: count typed keys with `vim.on_key`, and send a notification with that count from a `SafeState` autocommand. The count makes an old signal harmless. SafeState does not come inside a command, so after 10 ms ask `nvim_get_mode`, but wait 2.5 s first when typing plain text in Insert mode. This is argued from the source and tested, not proven: the 10 ms path still makes an event if Neovim turns out not to be blocked.

Also needed:

- Check that `nvim_input` took every byte. It took 21,000 of 21,000. The buffer holds about 16 KB.
- CTRL-C throws away all keys before it that still wait. It does stop an endless macro. Then use a new process.
- Send control keys as control bytes. `<C-w>` works, but a recorded register keeps it in another spelling than a terminal does.
- Remove the built-in mappings of two or more keys (`gc`, `gr..`, `]d` and so on). With them `g` and `]` wait a second.
- `set noshowmode cmdheight=3 messagesopt=wait:0,history:500` removes most pauses after errors (up to 4 s each) and the "Press ENTER" prompt. A 1 s pause stays after an error while recording.

## 2. State that leaks

With only a new buffer, 994 of 1,000 cases differ from a fresh process. With every register, search, f/t, history, jump list and visual mode cleared, 870 of 1,000 still do. `run.py leaks` shows what no command clears: the last change, last insert (`".`, CTRL-A), last substitute and its string, last command line (`":`, `@:`) and the visual size for `1v`.

The recipe (`RESET` and `PRIME` in `ref.py`):

1. On a scratch text `xxx`, type `qaq@a:s/x/x/<CR>vdix<Esc>`. This sets what cannot be cleared to a known value.
2. Set every register to an empty charwise text, then empty it. Without the first step an emptied register still remembers that it was linewise, which changed 2 of 1,000 cases.
3. If the last case ended in the command-line window, start a new process, since Neovim refuses `:edit` there. This stopped one long run.
4. Clear `"/`, search direction, f/t, histories. Wipe the buffers, open the new text from a file, clear the jump list and `visualmode()`, put the cursor and the jump mark on 1,1.

So a case starts from the state after step 1, and our engine must start from the same one, for example `.` inserts an `x`. "Nothing to repeat yet" needs a fresh process and its own few cases.

The first two leak numbers come from the older barrier.

Speed: fresh processes gave 100 cases a second with 16 jobs, and 8 a second with 2 jobs on the overloaded machine. The shared process gave 9 with 2 jobs. Most of the time is the 1 s pauses.

## 5. :normal!

1,282 of 10,000 finished cases end with another text or cursor (seed 1766600001, measured with an earlier barrier). I shrank the first 100. In 42 `q` records nothing, since `:normal!` keys are not typed. In 24 undo takes back everything at once. 22 have a Visual or mapped key, and `:normal!` skips the built-in mappings. 12 are other small cases. Without `silent!` the first error drops the rest of the keys, and 9,052 of 10,000 differ in some part.

## 6. The state

`READ` and `WALK` in `ref.py` return everything in the gate's list. Use `getcurpos()` for the wanted column and `getreginfo()` for registers.

- Compared: text, cursor with `coladd` and wanted column, mode, visual start, `visualmode()`, registers with types, what `""` points to, marks `a` to `z` and `[ ] < > ^ . '`, recording state, undo and redo walk.
- One full read after a random key, in every mode that came up, changed the end of 0 of 591 cases. Asking after every key did change 2 of 2,100. So read once, at the end.

- When Neovim is blocked, reads hang. The answer is "pending". Then an Escape always frees it, and the rest can be read as well.
- The undo walk by script equals a walk with typed keys on 400 of 400 cases. It must come last, since it changes the state.
- The stray bytes after `f`, `t` or `r` and its character in a recorded register are `80 fd 35` (KE_IGNORE). They are the same on every route.

## Does each family do something

Counted by leaving the command out and comparing. On 10,000 cases (seed 1766600001, earlier barrier) every family changes the state in more than 270 cases, except `find` with 94, because later commands move the cursor again and many characters are not on the line. A run of 1,500 cases with only that family (seed 1798146217) gives 232. With the new barrier and 4,000 cases, the other families have between 120 and 244, so 10,000 cases are needed for 200 in each.

## Not covered

- Commands that scroll, on texts longer than the window: 60 cases, no difference between routes. That is a small sample.
- Endless macros: 1 of 4,000 cases (3104) still runs after 45 s alone. An earlier 10,000 had 5 that ran for more than 30 s. They have no answer to compare. In the table such a case counts as equal when both sides time out.
- The live preview of `:s` (`inccommand`) leaves traces in the marks, jump list and flags after half-typed commands: switching it off changed 24 of 700 cases. Vim has no such preview. I suggest `set inccommand=` in the reference. The runs here keep the default.

## Repeat it

```
cd .github/adrs/001-modal-editor-core/research/spikes/typed-reference
python3 hard.py
python3 probes.py
python3 run.py leaks
S=$(date +%s)  # fresh cases; use 1798146216 for the numbers above
python3 run.py record rpc $S 2100; python3 run.py record blindpty $S 2100
python3 run.py compare $S rpc blindpty 10; python3 run.py patient $S blindpty 1.2
python3 run.py record primed $S 4000; python3 run.py record primedshuffled $S 4000
python3 run.py compare $S primed primedshuffled 10
python3 run.py record primedfresh $S 400; python3 run.py compare $S primed primedfresh 10
python3 run.py record without $S 4000; python3 run.py effect $S
```

Recordings go to `tmp/typed-reference/`. Runs longer than a minute belong in the background with a time limit.
