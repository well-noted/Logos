# Widget colors: the `@widget-color` line

A small format for giving a model's sliders, switches, choosers, and input boxes a color of
their own, so an author can color-coordinate controls. For example, every wolf setting can be
violet and every sheep setting orange.

The color lives in the model's code as a comment. Any NetLogo-compatible tool can read it, and
a tool that doesn't know it loses nothing. Logos implements it. Part 1 is written so another
tool, NetLogo included, could adopt it as is.


## Part 1: the format

### The line

```
; @widget-color <variable> <color>
```

```
; @widget-color initial-number-wolves violet
; @widget-color wolf-gain-from-food violet
; @widget-color initial-number-sheep orange
; @widget-color grass-regrowth-time 55
; @widget-color show-energy? #2f7f78
```

- **Where it goes:** anywhere in the model's Code tab (not in included files). By convention it
  goes at the end of the code.

- **One color per line.**

- **What makes a line a color line:** after optional leading spaces, the line starts with one or
  more `;`. Then come optional spaces, the word `@widget-color`, and whitespace. Anything else is
  not a color line. That includes `@widget-colors`, and a `; @widget-color` that appears after
  code on the same line.

- **What follows the tag:**
  - `<variable>` is the widget's global variable, as in the widget's `variable` attribute. It
    contains no spaces and is matched ignoring case, as NetLogo matches names.
  - `<color>` is the rest of the line, trimmed, with case ignored.

- **Which widgets:** sliders, switches, choosers, and input boxes, the widgets that have a
  variable. Buttons, monitors, plots, notes, and the view are not colored this way.

### The colors

A color is one of three things.

**1. A NetLogo base color name.** There are fourteen, and their NetLogo numbers give the order:

| Name | NetLogo number |
| :--- | :--- |
| `gray` | 5 |
| `red` | 15 |
| `orange` | 25 |
| `brown` | 35 |
| `yellow` | 45 |
| `green` | 55 |
| `lime` | 65 |
| `turquoise` | 75 |
| `cyan` | 85 |
| `sky` | 95 |
| `blue` | 105 |
| `violet` | 115 |
| `magenta` | 125 |
| `pink` | 135 |

A reader also accepts three aliases: `grey` for `gray`, `teal` for `turquoise`, and `purple`
for `violet`. A writer writes the base name.

**2. A NetLogo color number.** Digits, with an optional leading `-` and an optional decimal
part: `105`, `15.5`, `-3`. Exponents and a bare `.5` are not color numbers.

A number stands for its **hue family**. Wrap the number into 0 up to 140, the way NetLogo
wraps colors: `n mod 140`, never negative. The family is the base name of its row of ten:

- `0` to `9.9` is gray;
- `10` to `19.9` is red;
- and so on, up to `130` to `139.9`, which is pink.

For example, `105` is blue, `15.5` red, `140` gray, and `-3` pink.

A number only picks the hue family. Its own shade is replaced by the theme's shade for that
family: `102`, `105` and `108` all draw exactly as `blue` does. The digits after the tens,
NetLogo's lightness, are not used, because a widget has to stay readable in light and dark
themes, and NetLogo's `101` (almost black) or `109` (almost white) would not. A writer keeps
the number as the author wrote it.

**3. `#rrggbb`.** Six hex digits, drawn as given in every theme. A reader may write it back in
lower case.

`black` and `white` are not widget colors, and neither is any other name or form.

### How a tool draws it

A name or a number gives a **hue**. The tool picks the shade, so that:

- the widget's text stays readable (WCAG 2.2 AA, 4.5:1);
- the colored parts (the slider's bar and thumb, a switch that is on) stand out from the
  widget's background (3:1);

in each of its themes. This is why a name, not a hex, is the portable choice.

What a widget's color colors is the tool's choice. Logos's choices are in Part 2. A tool that
draws widgets in fixed colors, as NetLogo 7.0.4 does today, may ignore the line.

### Precedence

When several lines name the same variable (ignoring case), the **first** one counts. That
holds even when its color can't be read, so a later line never silently takes over.

A widget with no line, or with a line a reader ignores, takes the tool's default.

### Unknown values

A reader ignores, and never removes, a line whose color it can't read.

A writer refuses to write one. Logos says which colors it takes instead.

### Renaming and deleting

A tool that edits widgets keeps the lines in step:

- When a widget's variable is renamed, its line is renamed with it, keeping the color. If a
  line for the new name already exists, the moving line replaces it.

- When a widget is deleted, its line goes with it.

- A change of case alone is not a rename.

### It never changes results

The line is a comment.

- NetLogo's compiler skips it.
- A model gives the same numbers with the line and without it.
- Saving the model in NetLogo keeps it, because NetLogo keeps comments.

A tool that fingerprints a model for reproducibility should leave color lines out. Logos's
model stamp does.

**Checked** with NetLogo 7.0.4's own application. The
model was Wolf Sheep Predation (`examples/classroom`) with nine `@widget-color` lines on six
sliders, a switch, and a chooser: names, an alias, numbers (`25`, `27.5`, `55`, `-3`), and a hex.

| | As shipped | With color lines |
| :--- | :--- | :--- |
| Code tab | compiled | compiled |
| Dialogs | none | none |
| Interface globals | the same 9 | the same 9 |
| Widgets loaded | 33 | 33 |
| `random-seed 7 setup`, then 100 `go`: ticks, sheep, wolves, total energy | `[100, 311, 262, 9234.212371826172]` | `[100, 311, 262, 9234.212371826172]` |

### Why a comment, and why this name

**A comment rather than an attribute on the widget's element in the `.nlogox`.** NetLogo keeps
comments when it saves a model. It drops attributes it doesn't know, so a color stored as an
attribute would vanish the first time the model was saved in NetLogo.

**`@widget-color` rather than `@color`.** In NetLogo, `color` is an agent's color, so a line
reading `; @color wolves violet` would look as if it colored the wolves.

The `@tag` style is a familiar convention for annotations in comments. The name names no tool,
says what is colored, and leaves room for a matching `@widget-label`.


## Part 2: Logos

### The defaults

Sliders, switches, choosers, and input boxes share the theme's `control` color. A soft tint of
it is the widget's background. It also fills the slider's bar, rings the slider's thumb and
lights a switch that is on. A widget with a `@widget-color` line uses that color instead.

The default is NetLogo green, measured from what
NetLogo 6.0.4 draws: widget bodies `#82bcb7` and slider tracks `#415e5b`, a muted teal-green
with a hue of about 175°.

| Theme | `control` |
| :--- | :--- |
| Light, Classic blue | `#2f7f78` |
| Dark | `#6cc4bb` |
| High contrast light | `#00308a`, no tint |
| High contrast dark | `#9cc3ff`, no tint |

The tint is 9% in light themes and 16% in dark themes. The widget's text uses the theme's
widget text color.

Each NetLogo name has a light and a dark shade in its own hue (`--wc-<name>` in
`app/src/styles.css`). The tests (`app/tests/themes.test.ts` and
`app/tests/widgetcolors.test.ts`) hold every theme's `control` and every shade to the AA
ratios in Part 1.

### Setting it in the app

Select the widget in Edit mode. The property sheet's **Color** field offers:

- **Theme color**, the default;
- the fourteen NetLogo names;
- **Custom…**, a color picker that writes a hex.

A NetLogo number already in a line shows with its family, as in "105 (blue)". The field
writes or removes the line, as one undo step. Typing the line in the Code tab works too.
Neither one is a change to Apply.

The assistant, MCP clients, Python and the local API use `model.set_widget_attribute` with the
attribute `logosColor`. Its value is a name, a number, a hex, or empty to remove the color.
Logos writes the comment line, never an attribute in the file.

### Elsewhere in Logos

- **The export.** The export's feature table lists the line as `widget-colors`: export "carry
  as comments", import "as it is". The export report tells the user that NetLogo draws the
  widget in its own colors.

- **The model stamp.** The stamp leaves color lines out, beside the 3D view's hint lines. Only
  Logos's own first draft, `; @logos:color`, ever existed before this, and no model used it, so
  no recorded stamp changes. That draft form is not read.

- **The code.**
  - `crates/logos-nlogox/src/colors.rs`: reading, writing, renaming, and removing lines;
    `Widget.color`.
  - `app/src/widgetcolors.ts`: the front end's reading, and the names' CSS variables.
  - `app/src/styles.css`: the `.w-value` rules and the shades.
  - `app/src/themes.ts`: the `control` token.
