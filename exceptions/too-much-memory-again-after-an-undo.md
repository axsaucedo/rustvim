# Neovim says E363 again after an undo

- **Recorded:** found.tsv 185
- **Case:** text `aab`, keys `:%s/\(a\|^\)*b/[&]/` and Enter, then `u`.
- **Neovim:** says "E363: Pattern uses more memory than 'maxmempattern'" for the substitute, and once more after the undo. It colours the matches when it draws the text again, and searches for them with the same pattern. Asked of 0.11.5 on 2027-01-02.
- **Engine:** reports it for the substitute only. It draws nothing, so an undo searches for nothing.
- **How often:** only for a pattern in which a loop runs in circles, such as the one above.
- **To undo:** let the host ask for the matches after an undo, and report what that search says.
