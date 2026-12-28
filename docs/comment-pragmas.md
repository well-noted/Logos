# Comment lines a model's code can carry

Some settings of a model have no place in NetLogo's file format, so Logos keeps them as comment
lines in the model's code. NetLogo ignores a comment and keeps it, so the model opens and runs
there unchanged, and Logos reads the lines again when the model comes back.

The lines are named for what they set, not for the program that reads them, so another
program can read or write the same lines. Each starts with `;` (more are allowed), then the
tag, then its arguments, on a line of its own.

| Line | What it sets |
| :--- | :--- |
| `; @widget-label <variable> <label>` | A slider's or chooser's label, shown in Logos. NetLogo 7.0.4 names the widget's global from its label, so the file's own label is always the variable. |
| `; @widget-color <variable> <color>` | A widget's color (`docs/widget-colors.md`). |
| `; @interface-background #rrggbb` | The Interface tab's background color for this model. |
| `; @view-overlay <name> <kind> <values...>` | A layer drawn over the view from the model's patch values (`docs/view-overlays.md`). |
| `; @widget-wrap "<monitor's display name>"` | A monitor that shows its text on several lines (`docs/widget-wrap.md`). |
| `; @view-hover <agents> <reporter> "<label>"` | A row of the card shown when you point at (or tap) a turtle or a link (`docs/view-hover.md`). |
| `; @view3d ...`, `; @view3d-class ...`, and the other `@view3d-` lines | The 3D view's first height and color, legend and labels (the landscape view page). |

## Older spellings

Older models spell these `@logos:label`, `@logos:background`,
`@logos:overlay`, and `@logos:view3d...`. Logos still reads every one of them, in the same
places and with the same meaning, so no model needs changing. When Logos changes a line (a
label edited, a color chosen, a legend edited in the panel) it writes the neutral spelling,
replacing the older line in place. A line nobody changes stays as it is.

The markers that only Logos's own tools use, such as `@logos:native`, `@logos:plain`,
`@logos:section`, and `@logos:disabled`, keep their names.
