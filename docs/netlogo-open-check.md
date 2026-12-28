# Models must open in NetLogo: the label rule and the open check

The rule: every model Logos makes or ships must open in NetLogo, even
if degraded. This page is the rule for widget labels, what guards it in Logos, and a proposal for
a check that opens models in NetLogo's own application in CI.

## What went wrong

`Dust-Bowl-fixed.nlogox` did not open in NetLogo 7.0.4: its Code tab said "Nothing named RIDGE-WEAR
has been defined". Six of its sliders were written as `display="ridge-wear (assumption)"
variable="ridge-wear"`. NetLogo names a slider's global from the `display` text, so it defined
`RIDGE-WEAR (ASSUMPTION)`. Logos reads `variable`, so it ran the model without a complaint, and a
headless compile skips the interface, so neither showed it. The sister model for Morton County was
built from the same file and had the same six sliders.

## What NetLogo 7.0.4 does, widget by widget

Measured by opening one small model per case in NetLogo's own application
(`org.nlogo.app.App`, its full loader, interface included) and reading the Code tab's compile
result and the interface globals it defined:

| Widget, with `display` different from `variable` | NetLogo 7.0.4 | Rule in Logos |
| :--- | :--- | :--- |
| Slider | Names the global from `display`; the code fails to compile | The file's `display` is the variable (case aside: NetLogo ignores case, and `V` for `v` compiles); the user's own label is a Logos-only label |
| Chooser | Names the global from `display`; the code fails to compile | The same |
| Switch | Names the global from `variable`; compiles | Label is free |
| Input box | Has no `display`; one written anyway is ignored; compiles | Nothing to guard |
| Monitor, plot, button | The label is free text and defines no global; compiles | Label is free |

## A label of the user's own: the Logos-only label

Logos allows labels on sliders and choosers, but they load only in
Logos; in NetLogo the widget shows the variable name and the label is dropped. So the file's
`display` is always the variable, and the label is a comment line in the model's code:

```
; @widget-label ridge-wear ridge-wear (assumption)
```

The line is the variable, then the label to the end of the line. NetLogo keeps it and ignores it
(it is a comment, like `; @interface-background` and `; @view-overlay`), so the model compiles
there, the label travels with the model through an export and comes back when the model is opened
in Logos (the `widget-labels` row of the feature table: export "carry as comments", import "as
it is"), and changing one is no change to Apply. It follows the variable when that is renamed and
goes when the widget is removed. Logos shows it on the widget and in the property sheet's Label
field ("Shown in Logos; NetLogo shows the variable name."). It changes nothing the model
computes (a test runs a model with and without it and compares every patch and the next random
number).

## What guards it in Logos

- **The edit path** (`crates/logos-nlogox/src/labels.rs`, used by the property sheet, the
  `model.set_widget_attribute` tool, the local API, MCP, and Python): setting a slider's or
  chooser's `display` sets its Logos-only label and leaves the file's `display` alone (setting it
  to the variable, or to nothing, takes the label off); setting its `variable` sets `display` with
  it (unless it already differed, which is left for the repair below) and moves the label to the
  new name; removing the widget removes its label; `add_widget` refuses a slider or chooser whose
  `display` isn't its variable and leaves the file as it was.
- **The loader**: a model that already has a different `display` lists it in the widget's
  `problems`, and the Interface tab shows a warning naming the widgets, with a **Repair labels**
  button. The repair sets each `display` to its variable and keeps the old text as the Logos
  label, so the widget looks the same in Logos and NetLogo can open the model; it is one undo
  step, and it is never done without the user asking.
- **The repo scan** (`crates/logos-nlogox/tests/labels_repo.rs`, in `cargo test`): every
  `.nlogox` file git tracks must have no mismatch. It runs in every CI run at
  no extra cost, and it fails with the file, the widget, and the label. It does not need NetLogo.

