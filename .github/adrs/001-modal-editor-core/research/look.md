# The look of what this project draws

The owner wants every screen to follow the purple neon look of phactory. This page holds the exact values, read on 2026-12-24 from phactory's `docs/look.md`, `adrs/client.md`, `src/look.rs` and `src/draw.rs`. Those files are its source of truth.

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
- **Marks for agent states** do not apply, since this program shows no agents.
- **Plain output stays plain.** Whatever goes to a pipe or a file holds no colour: `make parity`, `make count`, the replay program and `--json`. The program that draws refuses to start when its output is not a terminal.
