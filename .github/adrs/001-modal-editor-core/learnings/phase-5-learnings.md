# Learnings: phase 5, the terminal program

- 2026-12-25. crossterm starts to listen for a new window size with its first poll or read. A size that changes before that is lost for good. Poll once with no wait, then ask for the size.
- 2026-12-25. By default crossterm loses a key or a new size when both come while the program is busy, since it returns at the first of two events and is never told of the second again. Its feature `use-dev-tty` waits in another way and keeps both. With that a poll of no time at all never looks, so ours waits 1 ms.
- 2026-12-25. Neither std nor crossterm lets a program catch SIGTERM, and the rules forbade every other way. The builder asked instead of slipping past the lint, and `signal-hook` was allowed. A contract that names signals needs its dependency named with it.
- 2026-12-25. A value that moves by steps must be set to its end exactly. With a sum of floating point numbers it can miss the end by a hair, and a program that should be idle then draws for ever.
- 2026-12-25. A holdout group that fails one time in three without details still paid off. Looking for what depends on time in our own code found two real faults, a lost window size and a mode with its last letter missing for one frame.
- 2026-12-25. A check that writes a paste into a pty and does not read the picture at the same time hangs both sides, since each buffer holds about a thousand bytes. A real terminal does both at once.
- 2026-12-25. macOS sets the flag PENDIN by itself when a terminal leaves raw mode. A comparison of the terminal before and after has to leave it out.
- 2026-12-25. `virtcol('.')` gives the last column of a wide or a control character, but the cursor stands on the first. Only on a tab it stands on the last. `wincol()` without wrapping gives the place where it is drawn.
- 2026-12-25. When the terminal is gone without a SIGHUP, as after the end of a checker, crossterm reads the end of its input over and over and uses a whole processor. A real terminal sends SIGHUP, which ends the program. A checker must stop what it started, by pid.
- 2026-12-25. An Escape and a capital O that arrive in one read look like the start of a function key to crossterm, which waits for more and then drops them. Typed by hand they come apart. A paste or a very busy machine can lose an `Esc O`. It cannot be helped without a reader of keys of our own.
- 2026-12-25. The engine has no commands that scroll, such as CTRL-D, CTRL-F, `zz` or the page keys, since it knows no window. In the terminal program they do nothing. A person will miss them first.
