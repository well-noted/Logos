# The network view: floors

A model can ask the 3D tab to draw its network as floors: one translucent floor per layer, every node in the same place on every floor, links as arcs. The request is two kinds of comment line in the model's code, so NetLogo 7.0.4 ignores them and every model still opens and runs there unchanged.

```
; @view3d-network [of=<turtle breed>] [floors=breed|<link variable>] [weight=<link variable>]
;                 [size=<turtle variable>] [height=<turtle variable>] [order=listed|value|weight|links|group] [top=<1 to 5000>]
; @view3d-floor <link breed or value> "<label>" [#rrggbb] [<group word>]
```

- `of`: the nodes, a turtle breed (default `turtles`).
- `floors=breed`: one floor per link breed. `floors=<link variable>`: one floor per distinct value (years, say); the earliest is at the bottom. Left out, all links lie on one floor.
- `weight`: a link variable. It sets how thick an arc is and which links count as the top links. Left out, every link weighs 1.
- `size`: a turtle variable (or a reporter with no inputs). Radius = 0.1 + 0.36 sqrt(value / largest value).
- `order`: how floors stack, bottom first. `listed` (the default for breeds) keeps the order the model lists them; `value` for a variable; `weight` and `links` put the floor with the most at the bottom; `group` keeps floors with the same group word together.
- `top`: how many links per floor are drawn at the start (default 60). The panel's slider changes it.
- `height` gives the **lifted** view: one ground plane at the model's own node places, each node rising to `16 · sqrt(v / max v)` with a faint stem to the ground, and arcs colored by layer. With a `floors` key the tab opens on floors and offers Lifted; with none it opens on Lifted.

Two more lines belong to the 3D tab's front door:

- `; @view3d off` (alone on its line) says the model has no meaningful 3D picture of its patches. The tab then says so in one line and offers **Show the patches anyway**, a choice kept for the session only and never written into the model. It does not turn off a network view the model also declares.
- Hint lines in the `.nls` files a model includes (`__includes`) are read beside the model's own, for reading only: the host sends them as `viewHintLines`, `model.view_hints` lists them as `included` with their file, and an edit changes only the model's own code. A kind the model's own code has once wins over an included file's.
- A name must be a plain name that only reads the model. A line with a command word, an unknown key or a number out of range is not understood: it is kept as it is and ignored. A second `network` line is ignored.
- `; @logos:view3d-network` and `; @logos:view3d-floor` are read as well.

An arrowhead is drawn only for directed link breeds. Undirected links get an even color, so the view never invents a direction.

## What it never does

It only reads. The host commands `model_network_columns` (the nodes and the links in ONE observe, so a link never names a node the same moment does not list) and `model_agent_columns` (one list) read through `workspace.observe` on a copy of the random numbers, so the same seed gives the same numbers with the tab open or closed (test `the_network_views_reads_do_not_change_a_runs_numbers`). Every number shown is the model's own. Ring orders other than "as in the model" move nodes for the eye only. A hint reporter that uses `random` gives a different number at each read; the panel says so.

## The host command

`model_network_columns { id, nodeAgents, nodeReporters, breeds, linkReporters }` answers the length (u64) of the nodes' bytes, the nodes' bytes, then the links' bytes. `model_agent_columns { id, agents: "links" | "turtles" | <breed>, breeds: [link breed names], reporters: [{ text, kind: "num" | "cat" }] }`. At most 200,000 agents, 64 reporters and 10,000 different words in a word column. A value that is not a number is -1e308 while it crosses the bridge (a NaN in a list once made `workspace.observe` on NetLogo never answer) and NaN in the reply. The byte layout is documented at `encode` in `crates/logos-app/src/agentcols.rs` and read by `decodeAgentColumns` in `app/src/network3dlogic.ts`; both are tested against `app/tests/fixtures/agent-columns-links.hex`.

## Keys and touch

With the picture focused: arrows turn, Shift and arrows move, `+` and `-` zoom, `0` resets, `[` and `]` step the ticks seen. Hover or tap a node to light its column and fade the links that do not touch it; the **Focus node** list and the **List** button do the same without a pointer. Two fingers pinch and move.

The view draws at most 96 floors. Over that, the floors with the fewest links are left out (a tie: the one listed later) and the panel names them. Many floors start closer together (not below a spacing of 3), and a floor's label is hidden when it would lie on the one drawn just above it; "only" and the list reach every floor.
