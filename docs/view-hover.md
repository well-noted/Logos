# Hover and tap cards

A model's author can say what a small card shows when you point at a turtle or a link in the view, or tap it on a touch screen. The author does this with comment lines in the model's code. NetLogo treats every one of them as a comment, so the model opens and runs in NetLogo 7.0.4 exactly as before: nothing is drawn there, and no number of a run changes.

This page describes the lines so that any NetLogo-compatible tool can read and draw them the same way.

## The line

```
; @view-hover <agents> <reporter> "<label>" ["<note>"] [decimals=<n>]
```

One line adds one row to the cards of one kind of agent.

| Part | Meaning |
| :--- | :--- |
| `<agents>` | `turtles`, `links`, a turtle breed's plural name, or a link breed's plural name. These are the names NetLogo's `breed`, `directed-link-breed` and `undirected-link-breed` declare. `patches` is reserved: the line is read, but no card is drawn for patches yet. Case does not matter. |
| `<reporter>` | A turtle or link variable (`wealth`), or a quoted reporter with no inputs, run in the agent's context (`"count my-links"`). It may only read the model. |
| `"<label>"` | The words before the value on the card. |
| `"<note>"` | Optional. Small text after the value, such as units. |
| `decimals=<n>` | Optional, a whole number from 0 to 10. The value is asked for as `precision (<reporter>) <n>`, so the digits are NetLogo's own. |

A quoted phrase is one word. A quote mark inside a phrase is written as an apostrophe. The line may start with any number of spaces and semicolons before `@view-hover`.

### Examples

```
breed [farmers farmer]
undirected-link-breed [exchanges exchange]

; @view-hover farmers wealth "Wealth" "bushels" decimals=0
; @view-hover farmers "count turtles-here" "Families on this patch"
; @view-hover turtles who "Number"
; @view-hover exchanges goods "Goods carried"
; @view-hover exchanges "link-length" "Length" "patches" decimals=1
```

## What a card shows

* **The title** is the agent as NetLogo prints it, without the parentheses: `farmer 12` for a turtle (its breed's singular name and its `who`), `exchange 3 17` for a link.
* **The rows** for the agent's own breed come first, in the order the lines appear in the code. The `turtles` rows (or `links` rows) follow.
* **An agent gets a card only if at least one row applies to it.** A model with no `@view-hover` lines gets no cards, and clicking still inspects as it always did.
* **The values** are exactly the text the engine returns. A tool does no number formatting of its own. A list is shown as NetLogo prints it, cut at 120 characters.
* **A value that cannot be read** shows `—`, and the engine's words are in the row's tip. The other rows still show.
* **An agent that died** between pointing and reading gives the card "This farmer is no longer in the world." for two seconds.

## Lines that are not understood

A line is kept as it is, and the view says so (in the corner of the 2D view, in the status line of the 3D tab): `View hover, line 14: "settlers" is not a breed in this model.` A line is not understood when:

* the agents are not `turtles`, `links`, `patches`, or a breed of the model;
* the reporter changes something (a command word such as `ask` or `set`, or a `;`);
* the reporter calls one of the model's own procedures or reporters (a tool keeps a run's random numbers when it reads, but cannot promise the world stays as it is if a procedure writes to it; built-in reporters and variables are always safe);
* the label is missing, or `decimals` is not a whole number from 0 to 10;
* it has an option the reader does not know, so that a later option is never silently dropped.

A reporter that draws random numbers (`random`, `one-of`) is accepted. Its value may differ each time you point.

## Reading never changes a run

A card's values are asked of the model between iterations, on a copy of the random number generator, so pointing at an agent can never change a run: the same seed gives the same numbers with or without cards. A tool that draws these cards must read the same way. Only the lines of the model's code that begin with `@view-hover` are ever changed by the tools that edit them.

## In Logos

* **The Landscape tab (3D).** Point at a turtle and rest there for a moment: the card shows beside it and follows the camera. A click inspects, as before. On a touch screen, tap a turtle to show its card (with an Inspect button), tap it again to inspect, tap anywhere else to clear it; a drag never shows or clears a card. A finger reaches 20 pixels, a mouse or pen 8.
* **The 2D view.** The same lines give cards for turtles and, within 4 pixels of a drawn link (12 for a finger), for links. A link that crosses the edge of a world that wraps is measured as NetLogo draws it, in two pieces. While its card shows, the link is drawn a little wider on a layer over the view; recordings and `export-view` are not affected. A turtle wins over a link.
* **The keyboard.** Tab to the view and press `]` or `[` to step through the agents that have cards (nearest the middle first, up to 50), Enter to inspect, Esc to clear.
* **Screen readers.** The card is a status region whose text is one sentence: "farmer 12. Wealth: 340 bushels. Household: 7 people."
* **A past tick.** When the timeline shows an earlier step, the card reads the values now and says so: "Values now (tick 412), not at the step shown."
* **Compare and Open.** The recording beside the live picture is not asked anything, so it has no cards.

## A note for models about people and places

A card makes it easy to put more text in front of a public picture. Keep site-level locations and culturally sensitive descriptions out of notes, and review a model's hover lines the way its place notes and its names file are reviewed before the model is shared.
