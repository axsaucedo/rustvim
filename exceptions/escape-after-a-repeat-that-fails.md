# Escape after a repeated insert that fails

- **Case:** text `ab cd\n`, keys `a<C-r><C-p>/<Esc>4.<Esc><Esc><Esc>` with nothing in the register `/`.
- **Neovim:** the register fails in the middle of the repeat, which throws away the Escape at its end. It stays in insert mode and tries again at each Escape, so it takes as many as the count says. After `9.` seven Escapes are not enough.
- **Engine:** does the same for up to three Escapes and is then in normal mode. Our own rule is that three Escapes always lead there, and `make stress` holds us to it.
- **How often:** 2 of the 20 cases of `CTRL-R CTRL-O` in seed gate5 on 2026-12-25. With one case of a wide character at the window edge the row is at 85% there, and it had no miss in seed gate4.
- **Vim 9.1:** agrees with Neovim. Asked on 2026-12-25.
- **Seen by a person:** only as an Escape that works sooner.
- **To undo:** take the lines about the lost keys out of `fail` in `engine/src/lib.rs`, and the rule out of `check/stress.py`.
