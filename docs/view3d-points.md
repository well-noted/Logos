# The conversation view: a bubble for each turn

A model can ask the 3D tab to draw a conversation: each turn is a bubble, the places come from the model's own numbers, and the picture opens on **Meaning over time** (two meaning axes on the floor, the turns rising). **Meaning space** (three meaning axes) is one click away when the model gives a third axis. The request is a few comment lines in the model's code, so NetLogo 7.0.4 ignores them and every model still opens and runs there unchanged.

```
; @view3d-points x=<reporter> y=<reporter> [z=<reporter>] [group=<reporter>] [label=<reporter>] [keep=<n>] [open=time|space]
; @view3d-marker "<label>" <x reporter> <y reporter> [<z reporter>]
; @view3d-measure <reporter> "<words>"
; @view3d-agents "A turn"
```

Each reporter is a name with no inputs. The five on the `points` line report **a list with one entry for each turn so far, in turn order, all of one length**: the first meaning axis, the second, the third (`z`, optional), the speaker (`group`: a word or a number; each different one gets a color) and the text shown on hover (`label`). The `measure` reporter is a list of numbers too: what the model measured for each turn, such as the gap to the turn before. The `marker` reporters (the topic, say) report one number each.

- `keep`: how many of the newest turns show at the start (default 40, 0 for all). The panel's **Show** list changes it: the last 20, 40, or 80 turns, or all.
- `open`: the view the tab opens on. `time` (the default) is Meaning over time. `open=space` needs a `z`; without one the line is not understood.
- Meaning space is offered only when `z` is given and the turns do not all stand at one value (a model with two axes may report zeros).
- A name must be a plain name that only reads the model. A line with a command word, an unknown key, a repeated key, a missing `x` or `y`, or a `keep` that is not a number is not understood: it is kept as it is and ignored. A second `points` or `measure` line is ignored; `marker` lines may be many.
- `; @logos:view3d-points` and the other `; @logos:` spellings are read as well.
- `; @view3d off` and `; @view3d-points` together are fine: `off` says the patches mean nothing, and covers the terrain only. The tab then opens on the conversation, with **Show the patches anyway** beside it.

## What is drawn

- A bubble for each shown turn, colored by speaker, the newest large and named; older ones fade toward the background. A thread joins consecutive turns.
- A ring at the center of each speaker's last 5 shown turns, labeled "center of X's last 5 turns". The view computes these centers (the mean of those turns' places) and says so.
- Each `marker` is a cone with a dashed trail of where it stood on the turns seen while the tab was open.
- A ruler joins the newest turn to the turn before, with the model's **measure** printed with 2 decimals ("0.615" shows as "0.62"). It is the model's number, not the distance you see: the caption says so.
- On the back wall of Meaning over time, a bar for each turn as long as its measure (the **Bars on the wall** box).
- Height in Meaning over time: `(turn - first) * 26 / span`, where `span` is `keep - 1`, or `max(20, turns so far)` when all are kept.
- Below the picture, a live line (`aria-live`) with the speaker, the text, and the measured number for the turn hovered, or the newest.

**Play** steps through the turns: Start (back to the first), the two arrows, Play, a speed (1, 2, 4, or 8 turns a second), and **Follow the model** to go back to the newest turn. Because the model reports every turn it has taken in its lists, no turn is missed between two reads; the tab keeps no history of its own, except the trails of the markers.

## What it never does

It only reads. The host command `model_list_columns` reads through `workspace.observe` on a copy of the random numbers, so the same seed gives the same numbers with the tab open or closed (test `the_conversation_views_reads_do_not_change_a_runs_numbers`). Every number shown is the model's own, scaled by one factor on every axis so shapes are not stretched. A hint reporter that uses `random` gives a different number at each read; the panel says so.

## The host command

`model_list_columns { id, reporters: [{ text, kind: "nums" | "words" | "one" }] } -> { ticks, columns: [...] }`. Each column is `{ kind: "nums", values: [number or null] }`, `{ kind: "words", values: [string] }`, `{ kind: "one", value }`, or `{ error }` when the reporter failed or did not report what was asked. At most 32 reporters and 50,000 entries a list, and a word is cut at 400 characters. A value that is not a number is -1e308 while it crosses the bridge (a NaN in a list once made `workspace.observe` on NetLogo never answer) and null in the reply.

## Why lists, not agents

Drawing a point for each agent of a breed, kept by `who` and time, does not fit models like Pink Noise, which keeps its turns in lists (`turn-log`, and in transcript mode the kept turns), not as agents, and its drawing bubbles are made again each turn; the model has reporters that give the turns as lists, with the text. Lists give the whole history at every read, so a turn is never missed, and the text comes with them. A line whose first word is a breed (the agent form) is not understood and is kept as it is, so it can be given a meaning later.

## Keys and touch

With the picture focused: arrows turn, Shift and arrows move, `+` and `-` zoom, `0` resets, `[` and `]` step a turn. Hover or tap a bubble to read its turn; the **List** button lists the turns shown (speaker, text, measure) without a pointer. Two fingers pinch and move.
