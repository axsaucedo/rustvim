# Learnings: research

- 2026-12-24. `--clean` is not a plain Neovim. It loads matchit, which remaps `%`. `-u NONE` still keeps the built-in mappings, and we want those.
- 2026-12-24. The portfolio page is right that keys replayed by script answer undo wrongly. `-s` has the same fault, and so has sending all keys at once, which moves the mark `'.`. Keys go one at a time.
- 2026-12-24. The page's 99.75% agreement between Vim and Neovim came from about 60 commands. Over all families, with marks and undo, it is 96.09%. One Vim fault, a small delete into a named register that also fills `"1`, is 172 of the 197 differences.
- 2026-12-24. `nvim_input` holds a plain `<` as the start of a key name. A harness that misses this never tests a left shift.
- 2026-12-24. Both editors record a stray internal key after `f` in a macro. The comparison takes those bytes out.
- 2026-12-24. A review before the build paid for itself twice. The first showed that random cases could pass the gate without one real macro. The second found six rules that shape the engine's core, such as when an undo step closes.
- 2026-12-24. The holdout writer had 10 of 116 answers wrong on the first try, against 0 cases of Neovim breaking its own help. An agent that writes expected answers alone would have put those 10 into the checks.
- 2026-12-24. A spike that used 16 to 24 processes slowed ten other runs on the same laptop. With two jobs the spikes took hours in place of minutes. A shared machine needs its limit in the first brief.
- 2026-12-24. Asking Neovim for its mode between two keys changes some answers. An early "0 differ" against the terminal hid this, because both sides asked. A comparison proves nothing about a fault that both sides share.
- 2026-12-24. Two ways to wait for Neovim looked right on thousands of cases and then failed on a busy machine. Load is a test of its own.
