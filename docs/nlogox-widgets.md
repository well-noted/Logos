# The widgets in a .nlogox file

This page describes the widget XML inside a NetLogo `.nlogox` model file, exactly as Logos reads and writes it. Everything here comes from Logos's own code and from real model files in the repository. Where the code does not say, the page says "not verified" instead of guessing.

You do not need to know XML to use this page. A short primer comes first.


## XML in one minute

An XML file is plain text made of **elements**. An element starts with a tag such as `<slider ...>` and ends with `</slider>`. An element with nothing inside can be written as one tag, `<view .../>`.

- **Attributes** are `name="value"` pairs inside the start tag, such as `x="10"`. Values are always in quotes (single or double quotes both work), and they are always text. Logos turns the text into a number or a true/false value when it reads it.
- **Child elements** sit between the start and end tags. A `<plot>` has `<pen>` elements inside it.
- **Text content** is what sits between the tags: the commands of a button, for example.
- **Special characters.** `<`, `>`, and `&` cannot appear as plain text. Write them as `&lt;`, `&gt;`, and `&amp;`, or wrap the text in a CDATA section, `<![CDATA[ ... ]]>`, where anything goes. Logos writes a CDATA section whenever new text contains `<`, `>`, or `&`.
- A mistake in the XML itself (a missing end tag, an attribute written twice, two root elements) makes the whole file unreadable. A mistake in a *value* does not: see "How Logos reads a bad value" below.

Source: `crates/logos-nlogox/src/tree.rs`, `crates/logos-nlogox/src/text.rs`.


## 1. What a .nlogox file is

A `.nlogox` file is NetLogo 7's model format. It is one XML document with a single root element, `<model>`, whose children are the sections of the model. The first line of the file is the XML declaration, `<?xml version="1.0" encoding="utf-8"?>`.

The root element in every file in the repository looks like this:

```xml
<model version="NetLogo 7.0.4" snapToGrid="true">
```

### The sections Logos knows

| Section | What it holds | If it is missing |
|---|---|---|
| `code` | The model's NetLogo code. Usually a CDATA section. | Reads as empty code. |
| `widgets` | The interface: one child element per widget (the rest of this page). | Reads as a model with no widgets. |
| `info` | The Info tab text. | Reads as empty text. |
| `turtleShapes` | The turtle shapes, one `<shape name="...">` per shape. | The shape list is just `default`. See below. |
| `linkShapes` | The link shapes, same structure. | The link shape list is just `default`. See below. |
| `experiments` | BehaviorSpace experiments, one `<experiment>` per experiment. | No experiments. |
| `systemDynamics` | A System Dynamics Modeler diagram. | The model has no stock-and-flow diagram. |
| `resources` | Files bundled in the model, one `<resource name="...">` each. | No bundled resources. |
| `hubNetClient` | The widgets of a HubNet client interface, read with the same rules as `widgets`. | No client interface. |

Logos keeps any other element it does not know (for example `previewCommands`) exactly as written when it edits and saves a file.

### Which are required

What the code shows:

- The file must be well-formed XML with exactly one root element. Logos does not check that the root element is called `model` (not verified anywhere else in the code).
- `code`, `widgets`, `info`, `turtleShapes`, and `linkShapes` are each looked up by name and each has a fallback when missing (table above). Reading a file without them does not fail.
- To **run a model on Logos's own engine**, the file needs a `view` widget: opening it without one stops with the message "the model has no view".
- **Missing `turtleShapes` or `linkShapes`.** Logos's engine builds its shape list from the `name` attributes of the `<shape>` elements. With no section, the list is the single name `default`; with a section, `default` is put first and the other names follow in alphabetical order. The app's File > New template and the example models include both sections; some other templates in the app omit them.
- **Does NetLogo 7.0.4 need `turtleShapes` and `linkShapes`?** Not known. Nothing in the Logos code says, and this page does not guess. Some Logos-made test files omit them (`crates/logos-project/src/check.rs` has one), but those files were not shown to open in NetLogo. A hand-written model without them compiled and ran on both of Logos's engines (the GUI build test of 2026-12-04); opening such a file in NetLogo's own window has not been tested. NetLogo itself writes both blocks, with its whole shape library (about 33 KB), into every model, and a model Logos saves keeps what it read.

### How Logos writes

Logos never rewrites a whole file from a model of its content. It keeps the file's text and replaces only the bytes of the part that changed. Attribute order, spacing, line endings (Unix or Windows), a byte order mark, comments, CDATA sections, and elements Logos does not know all stay as they were. A new widget is added at the end of `<widgets>`, on its own line, indented like its neighbors.

### The root attributes

| Attribute | Type | What Logos does with it |
|---|---|---|
| `version` | text | Read and kept as the model's version string (`NetLogo 7.0.4` in every file in the repository). |
| `snapToGrid` | `true` or `false` | Written as `true` in models Logos creates (a few test files use `false`). **No Logos code reads it.** See the layout section. |

Source: `crates/logos-nlogox/src/lib.rs`, `crates/logos-nlogox/src/tree.rs`, `crates/logos-interface/src/open.rs`, `crates/logos-native-bridge/src/model_file.rs`, `crates/logos-engine-native/src/model.rs` (`default_first`), `crates/logos-app/src/session.rs` (the new-model template).


## 2. How Logos reads a widget

Every child of `<widgets>` is one widget. The element's name says what kind it is: `view`, `button`, `slider`, `switch`, `chooser`, `input`, `monitor`, `plot`, `output`, or `note`. Widgets stay in file order. File order is the widget's index, and it is also the drawing order: a later widget is drawn on top of an earlier one.

### How Logos reads a bad value

Reading is forgiving. Logos never refuses a widget because of a bad attribute. Instead:

- A **missing** attribute takes a default (given in each table below), and a note is added to that widget's list of problems.
- A value that **cannot be read** as the type the attribute needs also takes the default, with a note saying so.
- The types are strict:
  - *Integer*: whole numbers such as `10` or `-16`. `12.0` or `ten` is not an integer. Spaces around the number are ignored.
  - *Number*: a decimal number such as `0.5` or `13.0`.
  - *Boolean*: exactly `true` or `false`, in lower case. `True`, `yes`, and `1` are bad values.
  - *Text*: anything, kept as written.
- An element Logos does not know (for example `view3d`, or anything newer than NetLogo 7.0.4) becomes an "unknown" widget. It is listed, drawn as a labeled box, and kept unchanged when the file is saved.
- Every widget accepts `x`, `y`, `width`, and `height` (all integers, default `0` when missing), an optional `display` (text), and an optional `sizeVersion`. These are in the section on layout.

The list of problems is kept on each widget, and `logos check` prints it (see section 4).

Some bad values are caught later, when a model is opened on Logos's own engine. Those are named in the tables below.

### Names and labels for sliders and choosers

NetLogo 7.0.4 names the global variable of a slider or chooser from the widget's `display` text, not from its `variable`. A slider written `display="ridge-wear (assumption)" variable="ridge-wear"` makes NetLogo define a global with the long name, and the model's code then fails to compile there. So Logos keeps the file's `display` of a slider or chooser equal to its `variable` (ignoring case), and a friendlier label of the author's own is stored as a comment line in the code:

```
; @widget-label ridge-wear ridge-wear (assumption)
```

NetLogo ignores that comment, and Logos shows the label on the widget. Likewise a widget's color is stored as a comment line, `; @widget-color <variable> <color>`, for sliders, switches, choosers, and input boxes. Neither line is an attribute of the widget, so neither appears in the tables below. If a file has a slider or chooser whose `display` differs from its `variable`, Logos notes it as a problem and refuses to add such a widget; repairing an existing one is something the user asks for.

Source: `crates/logos-nlogox/src/widgets.rs` (`read_widget`, `Reader`), `crates/logos-nlogox/src/labels.rs`, `crates/logos-nlogox/src/colors.rs`, `app/src/widgetlabel.ts`, `docs/comment-pragmas.md`.


## 3. The widgets

All the widgets share these attributes. They are not repeated in each table.

| Attribute | Type | Default if missing | What it does |
|---|---|---|---|
| `x` | integer | `0` (problem noted) | Left edge, in pixels from the left of the Interface tab. |
| `y` | integer | `0` (problem noted) | Top edge, in pixels from the top of the Interface tab. |
| `width` | integer | `0` (problem noted) | Width in pixels. |
| `height` | integer | `0` (problem noted) | Height in pixels. |
| `display` | text | none | The label NetLogo shows. For a slider or chooser, see the note above. |
| `sizeVersion` | text | none | `0` marks a widget converted from a model saved before NetLogo 6.4, which keeps its old size. Any other value, or no attribute, is a normal widget. |

In the tables, "Default" is what Logos uses when the attribute is missing. "Bad value" is what happens when it is present but unreadable. Unless a row says otherwise, a missing or bad value adds a note to the widget's problem list and uses the default.


### 3.1 view

The square or rectangle where turtles and patches are drawn. A model has one. Logos does not let the app delete it.

| Attribute | Type | Default | What it does |
|---|---|---|---|
| `minPxcor` | integer | `-16` | Smallest patch x coordinate. |
| `maxPxcor` | integer | `16` | Largest patch x coordinate. |
| `minPycor` | integer | `-16` | Smallest patch y coordinate. |
| `maxPycor` | integer | `16` | Largest patch y coordinate. |
| `patchSize` | number | `13.0` | Pixels per patch. |
| `wrappingAllowedX` | boolean | `true` | Whether the world wraps left to right. |
| `wrappingAllowedY` | boolean | `true` | Whether the world wraps top to bottom. |
| `fontSize` | integer | `10` | Font size for turtle labels. |
| `updateMode` | integer | `1` | `0` redraws continuously; `1` redraws on ticks. |
| `showTickCounter` | boolean | `true` | Whether the tick counter is shown. |
| `tickCounterLabel` | text | none | The tick counter's name (for example `year`). |
| `frameRate` | number | `30.0` | Frames per second. |

Bad value: noted, default used. For a model run on Logos's own engine, the world must contain the origin (the minimums at most `0`, the maximums at least `0`) and the patch size must be positive; that is enforced when Logos changes the world through its settings, and the engine reports an error if it cannot build the world from the view.

```xml
<view x="240" y="10" width="408" height="408" minPxcor="-25" maxPxcor="25" minPycor="-25" maxPycor="25"
      patchSize="8.0" wrappingAllowedX="true" wrappingAllowedY="true" fontSize="10" updateMode="1"
      showTickCounter="true" tickCounterLabel="ticks" frameRate="30.0"></view>
```

Source: `crates/logos-nlogox/src/widgets.rs` (`WidgetData::View`, `set_world`), `crates/logos-interface/src/open.rs` (`view`, `topology`).


### 3.2 button

Runs NetLogo commands when pressed, once or (a "forever" button) over and over.

| Attribute or child | Type | Default | What it does |
|---|---|---|---|
| text content | NetLogo commands | empty | The commands the button runs. |
| `kind` | `Observer`, `Turtle`, `Patch`, or `Link` | `Observer` | Which agents run the commands. |
| `forever` | boolean | `false` | Repeats until pressed again. |
| `disableUntilTicks` | boolean | `false` | Grays the button out until the model has started its ticks (`reset-ticks`). |
| `actionKey` | text | none | A keyboard shortcut. Only the first character is used. |
| `display` | text | none | The button's label. Without it, the app shows the first line of the commands. |

Bad value: a missing `kind` is read as `Observer` without a note; any other word is noted as unknown and read as `Observer`. For `Turtle`, `Patch`, and `Link`, Logos wraps the commands as `ask turtles [ ... ]`, `ask patches [ ... ]`, or `ask links [ ... ]` when it runs them. For booleans: noted, default used. An empty `actionKey` counts as no key.

```xml
<button x="120" y="10" width="105" height="40" kind="Observer" forever="true" disableUntilTicks="true" display="go">go</button>
```

Source: `crates/logos-nlogox/src/widgets.rs`, `crates/logos-interface/src/commands.rs` (`for_agents`), `app/src/interface.tsx`.


### 3.3 slider

A control that sets a global variable to a number between a minimum and a maximum.

| Attribute | Type | Default | What it does |
|---|---|---|---|
| `variable` | text | empty text (noted) | The global variable the slider sets. |
| `min` | text | `0` | The smallest value. |
| `max` | text | `100` | The largest value. |
| `step` | text | `1` | The increment. |
| `default` | number | `50.0` | The slider's current value, which is also the variable's starting value. |
| `units` | text | none | Units shown beside the value, such as `%`. |
| `direction` | text | horizontal | `Vertical` draws a vertical slider. Any other text, or none, is horizontal, with no note. |

Things to know:

- `min`, `max`, and `step` are kept **as text, exactly as written**. They are not read as numbers, because in NetLogo they are *reporters*: a slider's maximum can be an expression such as `world-width`. Logos never checks that they are numeric.
- `default` is the one numeric value. When Logos stores a slider's current value it writes it the way NetLogo does (`34.0`, `0.155`).
- A slider with an empty `variable` is listed, but sets no global when a model is opened on Logos's own engine.
- `display` should equal `variable` (see "Names and labels" above).

```xml
<slider x="10" y="60" width="215" height="50" variable="density" display="density"
        min="10" max="99" step="1" default="80" units="%" direction="Horizontal"></slider>
```

Source: `crates/logos-nlogox/src/widgets.rs`, `crates/logos-interface/src/open.rs`, `crates/logos-capabilities/src/interface.rs` (`sliders_naming`, which notes that NetLogo evaluates the bounds as code).


### 3.4 switch

An on/off control for a true/false global variable.

| Attribute | Type | Default | What it does |
|---|---|---|---|
| `variable` | text | empty text (noted) | The global variable it sets. |
| `on` | boolean | `false` | Whether the switch is on. Also the variable's starting value. |

NetLogo names a switch by its `variable`; `display` is the label.

```xml
<switch x="305" y="75" width="147" height="40" variable="historic-view?" display="historic-view?" on="true"></switch>
```

Source: `crates/logos-nlogox/src/widgets.rs`, `crates/logos-nlogox/src/labels.rs` (the module notes a switch is named by its variable).


### 3.5 chooser

A drop-down list that sets a global variable to one of several values.

| Attribute or child | Type | Default | What it does |
|---|---|---|---|
| `variable` | text | empty text (noted) | The global variable it sets. |
| `current` | integer | `0` | The position of the chosen item, counting from 0. A negative number is read as `0`. |
| `<choice>` children | elements | none | One per item, in order. |

Each `<choice>` has:

| Attribute or text | Type | Default | What it does |
|---|---|---|---|
| `type` | text | `string` | `string`, `double`, `boolean`, or `list`. |
| `value` | text | empty | The item's value, for every type except `list`. |
| text content | NetLogo list | empty | The item's value when `type="list"`. |

Logos turns each choice into NetLogo code: a `string` is put in quotes (`"zones"`), a `double` or `boolean` is used as written, and a `list` is the text as written. A `<choice>` attribute is not checked, and a missing `type` or `value` produces no note.

Bad value on Logos's own engine: opening the model fails if `current` points past the last choice ("no current choice"), if a `double` choice is not a number, or if a choice has any `type` other than `string`, `double`, or `boolean` (this includes `list`). A `boolean` choice is true only when its value is exactly `true`.

```xml
<chooser x="310" y="120" width="147" height="60" variable="map-view" display="map-view" current="1">
  <choice type="string" value="zones"></choice>
  <choice type="double" value="2.5"></choice>
  <choice type="list">[1 2]</choice>
</chooser>
```

Source: `crates/logos-nlogox/src/widgets.rs` (`Choice`, the `chooser` case in `read_widget`), `crates/logos-interface/src/open.rs`.


### 3.6 input (input box)

A box where the user types a value for a global variable.

| Attribute or text | Type | Default | What it does |
|---|---|---|---|
| `variable` | text | empty text (noted) | The global variable it sets. |
| `type` | text | `string` | `string`, `number`, `color`, `reporter`, or `command`. These are the choices the app offers; any text is accepted when reading. |
| `multiline` | text | `false` | Only the exact text `true` makes a multi-line box. Any other text is `false`, with no note. |
| text content | text | empty | The box's current value. |

Bad value on Logos's own engine: for a type that starts with `num` or `color` (compared without regard to case), opening the model fails if the text is not a number. Any other type holds the text as a string. When the app sets a value, `number` and `color` are written as numbers and other types as quoted strings.

An input box has no label; it is named by its variable.

```xml
<input x="8" y="996" width="208" height="80" variable="prompt" type="string" multiline="true">Hello &amp; welcome</input>
```

Source: `crates/logos-nlogox/src/widgets.rs`, `crates/logos-interface/src/open.rs`, `crates/logos-interface/src/commands.rs` (`set_command`).


### 3.7 monitor

A box that shows the value of a NetLogo reporter.

| Attribute or text | Type | Default | What it does |
|---|---|---|---|
| text content | NetLogo reporter | empty | The reporter, such as `count turtles`. |
| `precision` | integer | `17` | Decimal places shown. |
| `fontSize` | integer | `11` | Font size. |
| `units` | text | none | Units shown beside the value. |
| `display` | text | none | The monitor's label. Without it, the app shows the reporter text. |

```xml
<monitor x="240" y="430" width="120" height="45" precision="1" fontSize="11" display="percent-orange">percent-orange</monitor>
```

Source: `crates/logos-nlogox/src/widgets.rs`, `app/src/widgetlabel.ts`.


### 3.8 plot, with pens

A line, bar, or point chart that updates as the model runs.

The plot element:

| Attribute or child | Type | Default | What it does |
|---|---|---|---|
| `display` | text | none | The plot's name. Logos matches the plot's data by this name, so give each plot its own. |
| `xAxis` | text | none | The label under the x axis. |
| `yAxis` | text | none | The label beside the y axis. |
| `xMin` | number | `0.0` | Lowest x value shown. |
| `xMax` | number | `10.0` | Highest x value shown. |
| `yMin` | number | `0.0` | Lowest y value shown. |
| `yMax` | number | `10.0` | Highest y value shown. |
| `autoPlotX` | boolean | `true` | Whether the x range grows to fit the data. |
| `autoPlotY` | boolean | `true` | Whether the y range grows to fit the data. |
| `legend` | boolean | `false` | Whether the legend is shown. |
| `<setup>` child | NetLogo commands | empty | Run when the plot is set up. |
| `<update>` child | NetLogo commands | empty | Run at each update. |
| `<pen>` children | elements | none | One per pen. |

A missing `<setup>` or `<update>` child reads as empty, with no note.

Each `<pen>` has:

| Attribute or child | Type | Default | What it does |
|---|---|---|---|
| `display` | text | `default` | The pen's name, shown in the legend. |
| `interval` | number | `1.0` | The x distance between plotted points. |
| `mode` | integer | `0` | `0` line, `1` bar, `2` point. The code does not check that the number is one of these. |
| `color` | integer | `-16777216` (black) | A color as a Java ARGB integer, such as `-11498296`. |
| `legend` | boolean | `true` | Whether the pen is listed in the legend. |
| `<setup>` child | NetLogo commands | empty | Run when the pen is set up. |
| `<update>` child | NetLogo commands | empty | Run at each update, usually `plot` followed by a value. |

A bad value in a pen is noted on the plot with the prefix "pen:". The code that builds the plot on Logos's own engine takes the pens in file order.

The app's plot editor changes pens through three edits, and each writes values the way NetLogo does. **Add a pen** writes a line pen with `interval="1.0"` and `legend="true"`, empty `<setup>` and `<update>`, after the plot's other pens; its `display` must not be empty and must differ from every other pen's name, ignoring capitals. **Delete a pen** removes the element. **Set a pen's attribute** accepts `display` (the same name rule), `interval` (a number above 0), `mode` (`0`, `1`, or `2`), `color` (a whole number, NetLogo's color as a Java ARGB integer), and `legend` (`true` or `false`); anything else is refused with the reason, and the file is not changed.

```xml
<plot x="10" y="120" width="215" height="250" display="households" xAxis="ticks" yAxis="percent"
      xMin="0.0" xMax="100.0" yMin="0.0" yMax="100.0" autoPlotX="true" autoPlotY="true" legend="true">
  <setup></setup>
  <update></update>
  <pen display="orange" interval="1.0" mode="0" color="-11498296" legend="true">
    <setup></setup>
    <update>plot percent-orange</update>
  </pen>
</plot>
```

Source: `crates/logos-nlogox/src/widgets.rs` (`Pen`, the `plot` case, `add_pen`, `delete_pen`, `set_pen_attribute`, `check_pen_name`), `crates/logos-interface/src/open.rs`, `app/src/interface.tsx` (`PlotWidget`).


### 3.9 output

A text area for the model's output. A model that has one is treated as having an output area.

| Attribute | Type | Default | What it does |
|---|---|---|---|
| `fontSize` | integer | `12` | Font size. |

```xml
<output x="10" y="400" width="250" height="120" fontSize="12"></output>
```

Source: `crates/logos-nlogox/src/widgets.rs`, `crates/logos-native-bridge/src/model_file.rs` (a model with an `output` widget has an output area).


### 3.10 note (text label)

A piece of fixed text on the interface. NetLogo's own name for it is "note"; the element is `<note>`.

| Attribute or text | Type | Default | What it does |
|---|---|---|---|
| text content | text | empty | The note's text. |
| `fontSize` | integer | `12` | Font size. |
| `markdown` | text | `false` | Only the exact text `true` shows the text as Markdown; anything else is plain text, with no note. |
| `textColorLight` | integer | none | Text color for the light theme, as a Java ARGB integer. |
| `textColorDark` | integer | none | Text color for the dark theme. |
| `backgroundLight` | integer | none | Background color for the light theme. |
| `backgroundDark` | integer | none | Background color for the dark theme. |

For the four color attributes: when missing, nothing is set and no note is made. When present but not an integer, the attribute is ignored and a note is made. The app uses the two text colors; whether it uses the two background colors is not verified.

```xml
<note x="1" y="2" width="150" height="40" fontSize="12" markdown="true">**bold**</note>
```

Source: `crates/logos-nlogox/src/widgets.rs`, `app/src/interface.tsx`.


### 3.11 Anything else

Any other element inside `<widgets>` (the code names `view3d`) is read as an unknown widget: its `x`, `y`, `width`, `height`, and `display` are read, nothing else, and it is kept unchanged on save.


### 3.12 What new widgets look like

When you add a widget in the app, Logos writes it with these sizes, in the attribute order NetLogo 7.0.4 uses. This is also a handy template when you write a file by hand.

| Widget | `width` | `height` | Other values it starts with |
|---|---|---|---|
| button | `90` | `40` | `kind="Observer"`, `forever="false"`, `disableUntilTicks="false"` |
| slider | `170` | `50` | `min="0"`, `max="100"`, `step="1"`, `default="50.0"`, `direction="Horizontal"` |
| switch | `150` | `40` | `on="false"` |
| chooser | `150` | `60` | `current="0"`, two choices (`first`, `second`) |
| input | `170` | `60` | `type="string"`, `multiline="false"` |
| monitor | `100` | `60` | `precision="17"`, `fontSize="11"` |
| plot | `230` | `160` | `xMax="10.0"`, `yMax="10.0"`, one pen named `default` |
| output | `250` | `120` | `fontSize="12"` |
| note | `150` | `40` | `fontSize="12"`, `markdown="false"` |

There is no template for a view; a model's view comes with the model.

Source: `crates/logos-nlogox/src/widgets.rs` (`new_widget_xml`).


## 4. What `logos check` and Apply check about widgets

Run it as `logos check [FOLDER-OR-FILE] [--compile] [--no-derive]`. Point it at a `.nlogox` file, and it checks that model in the file's folder. A `.nlogo` file is refused with a message to convert it first. In the app, **Apply** (Model > Apply code changes) runs the same widget rules and the same compile of the widgets' code, described below.

Each problem names its widget the way the interface does, as `slider "rate" (widget 4)`: the element, its variable (or its `display` text when it has none), and its place in the `<widgets>` list counted from 1. `logos check` prints it as a line of its own, tagged `widgets`.

What `logos check` does for a model:

1. **Reads the file as XML and reads its code.** If the XML is not well-formed (see the primer), or the code section cannot be read, it reports an error for `model`. If both work, it reports `<file> reads as a NetLogo model`.
2. **Checks the widgets without an engine** (the rules below). With no problem it prints `the interface widgets read correctly`.
3. Checks that NetLogo (or the native engine) is available, that files listed in `logos.toml` exist, data dictionaries and derived data, Python and its packages (if the code uses `py:`), and required secrets. None of this concerns widgets.
4. With `--compile`, also opens the model in NetLogo through the bridge. A compile error of the model's code is reported with its line. When the code compiles, it also compiles the code the widgets hold, together with the model's code: monitor reporters, button commands, plot and pen setup and update commands, and slider limits that are written as reporters. Each piece that does not compile is one error naming its widget, for example `monitor "rate" (widget 6): reporter does not compile: Nothing named TREES-ALIVE has been defined.`; with none, `the monitors, buttons and plots' code compiles`. A button's commands are compiled as they run: inside `ask turtles`, `ask patches`, or `ask links` for a turtle, patch, or link button.

### The rules

An **error** means the widget cannot work. A **warning** means it is probably not what the modeler meant.

Errors:

- a slider, switch, chooser, or input box with no `variable`, or one that is not a valid name (no spaces, brackets, quotes, or semicolons), or a `variable` that another widget already uses (compared ignoring capitals);
- a slider whose `min`, `max`, or `step` is empty, not a finite number, or a bare name (such as `four`) that is neither a number nor a global or procedure the model defines or another widget's variable; any other text is a NetLogo expression, which is left to the compile (`--compile`, Apply);
- a slider whose numeric `min` is greater than its `max`, whose `default` is outside them, or whose numeric `step` is not above 0;
- a chooser with no choices, a `current` past the last choice, a `double` choice that is not a number, or a `boolean` choice that is not `true` or `false`;
- an input box with a `type` other than `number`, `color`, `string`, `reporter`, or `command`, or a `number` or `color` box whose value is not a number;
- a monitor with decimal places (`precision`) outside 0 to 17;
- a view whose world does not contain the origin (0, 0), or whose `patchSize` is not above 0;
- a plot with no name (`display`), with the same name as another plot (ignoring capitals), with `xMin` not below `xMax` or `yMin` not below `yMax`, or with a pen that has no name or two pens with one name;
- an attribute that is present but unreadable (`width="wide"`: not an integer, not a number, not `true` or `false`, or an unknown button `kind`).

Warnings:

- a monitor with no reporter, a button with no commands, and a plot with no pens;
- a pen with no update command in a plot that has no update command either (nothing is drawn unless the code plots into it);
- an attribute that is missing and reads as its default.

If the model includes other files (`__includes`), the names they define are not known, so a bare-name slider limit is not reported as missing.

### What Apply does with them

Before it installs the code, Apply stops on the errors above and lists them in the Problems panel, one for each widget problem; warnings are not listed there. After the code is installed it compiles the widgets' code as `--compile` does and lists a piece that does not compile.

### Not checked

- A widget variable that the model's code also declares in `globals` (a second definition) is not reported.
- Zero or negative sizes, negative coordinates, and widgets that overlap.
- A slider or chooser whose `display` differs from its `variable`.
- Whether a plot's pen colors and modes are in range.
- Without `--compile` (and outside Apply), the code in buttons, monitors and plots is not looked at.

Source: `crates/logos-nlogox/src/validate.rs` (`validate_widgets`, `widget_code`, `check_widget_code`), `crates/logos-project/src/check.rs` (`widget_findings`, `code_names`), `crates/logos-cli/src/check.rs` (the compile step), `crates/logos-app/src/session.rs` (`apply`, `widget_errors`, `widget_code_errors`).


## 5. A complete worked example

The model below has a view, two buttons, a slider, a monitor, and a plot with one pen. Its widget lines are taken from a real model in the repository (`examples/learn-abm/unit-2/neighbors.nlogox`), with the code, Info text, and extra shapes cut down to keep the example short. The widgets use exactly the attributes that file uses. The code was written for this page and has not been run in NetLogo.

```xml
<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ percent-orange ]

to setup
  clear-all
  ask patches [
    if random 100 < density [
      sprout 1 [ set color one-of [ orange sky ] ]
    ]
  ]
  update-totals
  reset-ticks
end

to go
  ask turtles [ move-to one-of patches ]
  update-totals
  tick
end

to update-totals
  set percent-orange 100 * count turtles with [ color = orange ] / count turtles
end
]]></code>
  <widgets>
    <button x="10" y="10" height="40" disableUntilTicks="false" forever="false" kind="Observer" width="100" display="setup">setup</button>
    <button x="120" y="10" height="40" disableUntilTicks="true" forever="true" kind="Observer" width="105" display="go">go</button>
    <slider x="10" step="1" y="60" max="99" width="215" display="density" height="50" min="10" direction="Horizontal" default="80" variable="density" units="%"></slider>
    <view x="240" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-25" height="408" showTickCounter="true" patchSize="8.0" fontSize="10" wrappingAllowedY="true" width="408" tickCounterLabel="ticks" maxPycor="25" updateMode="1" maxPxcor="25" minPxcor="-25"></view>
    <monitor x="240" precision="1" y="430" height="45" fontSize="11" width="120" display="percent-orange">percent-orange</monitor>
    <plot x="10" autoPlotX="true" yMax="100.0" autoPlotY="true" yAxis="percent" y="120" xMin="0.0" height="250" legend="true" xMax="100.0" yMin="0.0" width="215" xAxis="ticks" display="households">
      <setup></setup>
      <update></update>
      <pen interval="1.0" mode="0" display="orange" color="-11498296" legend="true">
        <setup></setup>
        <update>plot percent-orange</update>
      </pen>
    </plot>
  </widgets>
  <info><![CDATA[## What is it?

A small example for the widget documentation.
]]></info>
  <turtleShapes>
    <shape name="default" rotatable="true" editableColorIndex="0">
      <polygon color="-1920102913" filled="true" marked="true">
        <point x="150" y="5"></point>
        <point x="40" y="250"></point>
        <point x="150" y="205"></point>
        <point x="260" y="250"></point>
      </polygon>
    </shape>
  </turtleShapes>
  <linkShapes>
    <shape name="default" curviness="0.0">
      <lines>
        <line x="0.0" visible="true">
          <dash value="1.0"></dash>
          <dash value="0.0"></dash>
        </line>
      </lines>
      <indicator>
        <shape name="link direction" rotatable="true" editableColorIndex="0">
          <line endX="90" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
        </shape>
      </indicator>
    </shape>
  </linkShapes>
</model>
```

The notes below walk through it from the top. They name each part of the file, not file line numbers, so they stay right if you edit the file.

1. **The XML declaration** (`<?xml ... ?>`): says the file is XML text in UTF-8. Files Logos writes start with it.
2. **`<model version="NetLogo 7.0.4" snapToGrid="true">`**: the root element. Everything else is inside it. Logos reads `version`; nothing reads `snapToGrid`. The matching `</model>` on the last line closes it.
3. **`<code><![CDATA[ ... ]]></code>`**: the model's NetLogo code. The CDATA wrapper lets the code contain `<` (as in `random 100 < density`) without writing `&lt;`. The `globals` line declares `percent-orange`, which the monitor and the pen read.
4. **`<widgets> ... </widgets>`**: the interface. Each child is one widget, in the order they are drawn.
5. **The two buttons.** `setup` has `kind="Observer"` (the observer runs the commands), `forever="false"` (runs once), and `disableUntilTicks="false"` (always available). Its commands are the text between the tags, `setup`. `go` is the same with `forever="true"` (keeps running until pressed again) and `disableUntilTicks="true"` (grayed out until `setup` has called `reset-ticks`). `display` is the label on the button. The two buttons sit side by side at `y="10"`: `setup` covers `x` 10 to 110, `go` covers `x` 120 to 225.
6. **The slider.** `variable="density"` is the global the slider sets, and the code reads it as `density`. `display="density"` equals the variable, as NetLogo 7.0.4 needs for a slider. `min="10"`, `max="99"`, `step="1"` are text that NetLogo reads as reporters; `default="80"` is the starting value. `units="%"` appears next to the value. `direction="Horizontal"` is the default direction, written out. Its top edge (`y="60"`) is below the buttons (they end at `y` 50).
7. **The view.** Patch coordinates run from -25 to 25 in both directions, which is 51 patches each way. With `patchSize="8.0"`, the world is 51 times 8, which is 408 pixels, and that is why `width` and `height` are `408`. The world wraps in both directions. `tickCounterLabel="ticks"` names the counter. `updateMode="1"` redraws the view on ticks. It starts at `x="240"`, to the right of the controls, which end at `x` 225.
8. **The monitor.** The text between the tags, `percent-orange`, is the reporter; `display` is its label; `precision="1"` shows one decimal place. It sits under the view: the view ends at `y` 418, and the monitor starts at `y="430"`.
9. **The plot.** `display="households"` is the plot's name. The axis range is 0 to 100 on both axes; `autoPlotX` and `autoPlotY` let the range grow if the data go past it. `xAxis` and `yAxis` are the axis labels. The empty `<setup>` and `<update>` run nothing for the plot as a whole.
10. **The pen.** `mode="0"` draws a line. `color="-11498296"` is a Java color integer (the line's color). `interval="1.0"` moves one step along x per update. The pen's `<update>` has the command `plot percent-orange`, which adds one point each time the plot updates. Its empty `<setup>` runs nothing.
11. **`<info>`**: the text of the Info tab, here a short Markdown heading and sentence in CDATA.
12. **`<turtleShapes>`**: the `default` turtle shape, drawn as a polygon with four points. Turtles use this shape unless the code sets another (`set shape`). `rotatable="true"` means it turns with the turtle's heading.
13. **`<linkShapes>`**: the `default` link shape, a plain line with an arrow-shaped direction indicator. Neither shape section is read by the widget code; they are shown so the file is complete.

Logos's own list for the model's turtle shapes would be `default` only, since only one `<shape>` is given.


## 6. Layout: coordinates, sizes, and overlap

### Coordinates and units

- **Origin.** `x` and `y` are measured in pixels from the **top-left corner** of the Interface tab. `x` grows to the right and `y` grows **down**. This is the opposite of the world's patch coordinates inside the view, where `pycor` grows up.
- **Size.** `width` and `height` are in pixels, and `x`, `y`, `width`, and `height` are whole numbers. A value such as `12.5` is not an integer: it is noted as a problem and read as `0`.
- **A widget's rectangle** is `x` to `x + width` across and `y` to `y + height` down.
- **The view's size follows the world.** A view's pixel size is its number of patches times `patchSize`, plus any frame the model has. In the example, `(25 - (-25) + 1) * 8.0 = 408`, and `width` is `408`, so the frame is zero. When Logos changes a world's size or patch size it keeps whatever frame the view already had (the difference between its width and the world's pixel width) and resizes the view to match.
- **The page grows to fit.** The app draws the Interface tab at least 600 pixels wide and 400 pixels tall. If a widget's right edge plus 40 pixels is beyond that width, the page gets wider; the same for the bottom edge and the height.

### Overlap and bounds

- Logos **does not check for overlap** when it reads or writes a file. Overlapping widgets are all drawn, in file order, so a later widget covers an earlier one; clicking at a spot picks the widget drawn last there. No code moves, rejects, or warns about overlap.
- Logos **does not check bounds** when it reads a file: a negative `x` or `y`, or a zero width or height, is read as written. How such a widget looks on screen is not verified.
- The app's editing tools do keep widgets in a sane range: moving a widget in the app never writes an `x` or `y` below `0`, and resizing never writes a `width` or `height` below `10`.

### snapToGrid

- `snapToGrid` is an attribute of the `<model>` element, `true` or `false`.
- Logos writes it as `true` in the models it creates. **No Logos code reads it**, so changing it does not change how Logos places or moves widgets. What NetLogo does with it is not verified here.
- Logos has its own, separate snapping: while you drag or resize a widget in the app with Shift held, an edge jumps to a nearby edge of another widget when it comes within 8 pixels, and a guide line is drawn. This does not depend on `snapToGrid`.

### Moving widgets

The app moves a widget by the arrow keys (1 pixel; 10 with Shift held) or by dragging. It resizes with Alt and the arrow keys or by dragging the corner. Each change writes the four values `x`, `y`, `width`, and `height` back into the widget's element, and nothing else in the file changes.

Source: `crates/logos-nlogox/src/widgets.rs` (`set_widget_bounds`, `set_world`), `app/src/interface.tsx`, `app/src/editor.tsx` (`EditFrame`), `app/src/snap.ts`, `crates/logos-app/src/main.rs` (the bounds edit).
