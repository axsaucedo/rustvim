# Learnings: phase 1, the harness

- 2026-12-24. A read between two keys can change the answer, so every step of a session is typed again from the start. It costs little, since a case takes about 20 ms.
- 2026-12-24. What no reset can clear is set to a marked character. A case that shows the mark reached for something from before its start and is asked again in a new Neovim. This catches leaks by itself.
- 2026-12-24. The first leak that the mark cannot show: after `zy` Neovim leaves out trailing blanks from every block it deletes, until the next `y`. The engine has to do the same. One of 2,000 cases found it, and only in order and not shuffled.
- 2026-12-24. `3A<C-r>a<Esc>` with nothing in register a never leaves insert mode in Neovim, since the error drops the `<Esc>` each time.
- 2026-12-24. A visual `@` waits for its register without telling `on_key`. The driver took each one for an endless macro until it looked at the mode.
- 2026-12-24. Neovim limits its bell to three in half a second, so bells cannot count failed commands. A command counts as doing nothing if the case ends the same without it.
- 2026-12-24. An answer from Neovim does not mean that it waits. It answers in the middle of a macro too, and a key sent then changes undo steps. The driver waits for `SafeState`, as the spike found, and asks for the mode only in the middle of a command.
- 2026-12-24. Python starts pool workers from the file again on macOS. A random seed at the top of a file is then another one in each worker, and the proof compared different cases. A proof that planted faults are caught must also show that no fault gives 100%.
- 2026-12-24. The `".` register spells a character with the byte 80 in another way, such as U+E000. The typed text of the generator has none.
- 2026-12-24. An empty text and a text of one empty line differ only in `wordcount().bytes`. The buffer lines and `line2byte` are the same. Checked against what `:w` writes in 16 cases.
- 2026-12-24. The overseeing session stopped the orchestrator because `check.py one ... | head` seemed to hang for 28 minutes. The call had answered in under 7 seconds and left no process. What waited was the orchestrator's own wait for its two workers, which from outside looks like the last command still running.
- 2026-12-24. The scare still found something. The harness had a limit for each key but none for a whole case. With a frozen editor on purpose, an engine that hangs with unsent keys crashed the harness as it closed the pipe. Now a case ends after 120 seconds and fails, and closing survives a broken pipe.
