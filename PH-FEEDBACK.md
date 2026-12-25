# Feedback on phactory

A dated line whenever ph gets in the way, lacks something or surprises. Newest last.

- 2026-12-24. `ph ls` in a run of eleven orchestrators shows each pane as "working", but not how many helpers or processes hang below it. The overload of the laptop was found by the overseer and not by ph. A line with the load, or the number of processes under each pane, would have shown it early.
- 2026-12-24. This run's workers are subagents of the orchestrator's own session, so ph never sees them. It cannot say which of them is stuck or how long one has been at it.
- 2026-12-24. `ph wait --text exit_code=` returned at once on the marker that the command before had left on the screen, although `clear` was sent first. The skill's own example has this trap when a pane is used twice. A way to wait for text that is new since the last `ph send` would remove it. A fresh marker each time works.
- 2026-12-24. An orchestrator that waits for its helpers looks the same from outside as one whose shell command hangs. The pane says "working" for both. The overseer stopped this run for that reason. If ph showed what an agent waits for, and since when, nobody would have to guess.
- 2026-12-25. The same happened again: the pane said "working" for 58 minutes while the orchestrator waited for a worker, and the overseer had to press Escape. The time since the last output, shown in `ph ls`, would tell a wait from a hang.
