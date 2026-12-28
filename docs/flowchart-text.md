# Writing a flowchart as text

The Flowchart's **List...** button (next to Add) adds many blocks and lines to a concept chart at
once from a list of text lines. Pasting such a list onto the Flowchart (Ctrl+V) opens the same box. The box
says how many blocks and lines it will add and which lines it can't read, and adding is one step
that Undo takes back. **Write out this chart** in the box turns the chart you have back into the
same form, to copy, edit, or keep as a plain-text outline.

The code is `app/src/flowoutline.ts`; the box is `app/src/flowimport.tsx`.

## Blocks

One block to a line: its kind, a colon, and its name.

| Kind word | Block | Also accepted |
| :--- | :--- | :--- |
| `natural` | natural process | `nature`, `natural process` |
| `social` | social process | `process`, `step`, `social process` |
| `decision` | decision | `choice`, `question` |
| `state` | state (a quantity) | `variable`, `stock` |
| `agent` | agent type | `agent type`, `agents`, `agent-type` |
| `note` | note | `text` |

A state can say whose it is after an at sign: `state: Debt @ Households` makes Debt a row of the agent
type Households. `@ globals` and `@ patches` name the model's globals and the patches. A state with no
`@` has no owner, which means globals (see `docs/flow-file.md`, "The owner rule"). A description goes
after a bar: `state: Debt @ Households | what the household owes`. Only a state can have an owner.

A block name must not repeat one already in the chart (notes may repeat).

## Lines

A line from one block to another is written with an arrow, with a space before and after it:

```
Evidence base -> Rebate design
Evidence base -> Rebate design -> Permitting
```

A chain joins each block to the next. What kind of line it is follows from the blocks it joins, as when you drag
one in the app. Words on the arrow pick the kind:

| Written | Meaning |
| :--- | :--- |
| `a -yes-> b`, `a -no-> b` | a decision's yes or no branch (`a` must be a decision) |
| `a -expand-> b` | one answer, "expand", of a decision with more than two answers (`a` must be a decision) |
| `a -+-> b`, `a -plus-> b` | an influence that raises (a sign of plus) |
| `a -minus-> b` | an influence that lowers |
| `a -influences-> b`, `a -leads-> b` | that kind of line, without a sign |

A name that a line uses but no block line declared is the chart's block of that name if it has one, and
otherwise a new social process. The box tells you how many it made that way. Matching ignores capitals.
A hyphen inside a name is fine (`tree-bonus -> Water price`); only a space, dashes, and a `>` make an arrow.

Free text on a line other than a decision's answers is not stored: the chart has no label for it.

## Comments and mistakes

A line that starts with `#` is a comment, and blank lines are skipped. A line the box can't read is listed
with its number and the reason, and left out; the rest is still added.

## Where the blocks go

In a chart with no blocks, the chart is laid out as Lay out again does. In a chart that has blocks, the new
ones go in rows below the existing ones, and nothing that is already there moves.

## Example

```
# Households and rebates
agent: Households
social: Evidence base
decision: Eligible?
state: Debt @ Households | what the household owes
state: Rainfall
Evidence base -> Eligible? -yes-> Pay rebate
Eligible? -no-> Stop
Debt -+-> Eligible?
Rainfall -minus-> Debt
```

This adds five declared blocks and two that only a line names (Pay rebate and Stop, made social processes),
and four lines.

The text form is not a file format: the chart is saved in `<model>.flow.json` ([flow-file.md](flow-file.md)).
