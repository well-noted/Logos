# The Flowchart file: `<model>.flow.json`

This page describes the file Logos keeps for a model's Flowchart, exactly as the code reads and writes it. It is written for a researcher who wants to know what is in the file, edit it by hand, or check that a file from someone else will open.

Every claim here comes from the Rust code in `crates/logos-project/src/flow/` (and the app code in `crates/logos-app/src/flow.rs` where noted), or from a real file. Each section ends with a short Source note naming the file and function. Where something could not be verified, it is marked "not verified".

A few terms, explained once:

- **Block**: a box on the chart (an agent type, a process, a state, a decision, a note).
- **Edge**: a line between two blocks.
- **Planned**: drawn by the user (or by the assistant) with no code behind it yet. The file stores planned blocks and edges in full.
- **Bound**: a block that stands for something that is in the model's code right now.
- **Concept chart**: a flowchart of a system drawn before any code exists. Its blocks have ids that start with `concept:`.
- **Serde**: the Rust library that reads and writes the JSON. When this page says "the file can't be read," the error text comes from serde or from the checks in `FlowFile::parse`.

---

## 1. What the file is, where it lives, and what is in it

### What it is

A JSON file that holds only what the model's code cannot say: where the user put each block, which blocks are hidden, the user's notes, and the planned blocks and edges that have no code yet (plus the chart's settings and a few records of what Build code made).

The diagram itself is **not** saved. Each time the Flowchart opens, Logos reads the model's code, widgets, and experiments and draws the agent types, variables, procedures, calls, schedules, data files, and metrics from them, then lays the file's contents over that picture. Things like a block's width and height, whether it is bound, where it is defined in the code, which edges exist because of the code, and the schedules are worked out fresh each time and never written to the file.

### Where it lives

Beside the model file, with the model's file stem:

| Model file | First chart | Another chart named `annual` |
|---|---|---|
| `Wolf Sheep.nlogox` | `Wolf Sheep.flow.json` | `Wolf Sheep.annual.flow.json` |

- The **first chart** is always `<model>.flow.json`, whatever the chart is called. Its name is "Chart 1" until the researcher renames it; the name is then kept in the file's `title` field and the file name does not change.
- **Other charts** are `<model>.<name>.flow.json`. The name is read from the file name, so two charts of one model cannot share a name (the comparison ignores case).
- A chart name may be at most 60 characters, may not contain a control character (line break, tab) or any of `. / \ : * ? " < > |`, and may not equal another chart's name. A name is also refused when `<model>.<name>.nlogox` (or `.nlogo`, `.nlogo3d`) exists in the folder, because that file would be read as another model's first chart.
- One chart is the model's **main chart**: the one Build code and Fill in build from. It is the first chart unless another chart's file says `"main": true`.
- A new chart is a blank file, or a copy of an existing chart. A copy is never main, has no `title`, and has no `widgets` (those belong to the main chart).
- When a `logos.toml` project file sits beside the model and lists the first chart, a new chart is listed there too, with the description `Flowchart "<name>"`. If `logos.toml` is missing or cannot be read, the charts work without it.
- Save As copies the first chart's file and every other chart's file along with the model, replacing files the new name had.

A model with no Flowchart file simply has no saved layout. The file is created the first time the user changes something (moves a block, draws a planned block, and so on).

### Versions

| Version | Meaning |
|---|---|
| `1` | A file with none of the concept-chart features below. Written when the file has none of them, so earlier versions of Logos can still read it. |
| `2` | The file uses concept charts. Written when **any** of these is present: a `chart` object, a non-empty `widgets` list, a non-empty `parts` map, a planned block with a `concept:` id or with `role`, `description`, `slider`, or `conventions`, or a planned edge with a concept edge kind (`leadsTo`, `yes`, `no`, `outcome`, `influences`) or with `sign` or `slider`. |

- The version Logos writes is **recomputed on every save** from what the file holds. The number you type is only checked on reading.
- Reading accepts any `version` up to 2. A version 1 file reads fine; nothing in it is missing, because every version 2 field is optional.
- Reading a `version` above 2 fails with this text: `version 3 is newer than this version of Logos reads (2)`.
- `title`, `main`, a note's `style`, an edge's `fromSide` and `toSide`, an outcome's `label`, and a block's `code` do not by themselves raise the version. (In practice a note's style and a block's `code` only occur on `concept:` blocks, which do.)
- Earlier versions of Logos (whose newest version was 1) refuse a version 2 file by the same rule; this follows from the code comment on `VERSION` and is not verified against an older build.

Source: `flow/mod.rs`: `FORMAT`, `VERSION`, `file_for`, `FlowFile::parse`, `FlowFile::to_json`; `flow/concept.rs`: `FlowFile::uses_concepts`; `flow/charts.rs`: `list`, `check_name`, `create`, `rename`, `make_main`, `manifest`, `copy_others`.

---

## 2. Top-level fields

The file is one JSON object. Names are camelCase. The fields are those of `FlowFile`.

| Field | Type | If missing | Meaning |
|---|---|---|---|
| `format` | string | **Required.** The file cannot be read without it. | Must be exactly `"logos-flow"`. |
| `version` | whole number | **Required.** | See Versions above. |
| `blocks` | object, block id to saved block | `{}` | What the file keeps about blocks that are in the code (and positions of moved planned blocks). |
| `planned` | list of planned blocks | `[]` | Blocks drawn by the user with no code yet. |
| `plannedEdges` | list of planned edges | `[]` | Edges drawn by the user with no code yet. |
| `chart` | chart settings object | none | The concept chart's settings. Left out of the file when absent. |
| `widgets` | list of chart widgets | `[]` | Widgets Build code made from the concept chart, waiting in the Interface's drawer. Left out when empty. |
| `parts` | object, concept block id to list of code block ids | `{}` | For a concept block that stands for several blocks of the code (steps merged into one concept), their ids in order. Left out when empty. |
| `title` | string | none | The first chart's name, when the researcher gave it one. Left out when absent. Only the first chart's `title` is used; another chart is named by its file. |
| `main` | true or false | `false` | This chart is the model's main chart. Left out when false. |

When Logos writes the file it always writes `format`, `version`, `blocks`, `planned`, and `plannedEdges`, and leaves out `chart`, `widgets`, `parts`, `title`, and `main` when they are empty. The output is indented JSON with a final line break.

Keys that are not listed here are **silently ignored** in the top-level object, in `blocks` entries, in planned blocks, in planned edges, and in the chart settings. The two exceptions are the note style and its text runs (section 6), where an unknown key makes the whole file unreadable.

### `blocks`: saved blocks

The key is a block id as the diagram gives it, such as `proc:GO`, `agent:TURTLES`, `var:SHEEP:ENERGY`, `param:DENSITY`, or `concept:3`. The value has these fields, all optional:

| Field | Type | Default | Meaning |
|---|---|---|---|
| `x` | number | none | Left edge, where the user dragged the block. Used only when `y` is also present. |
| `y` | number | none | Top edge. |
| `hidden` | true or false | `false` | The block is hidden. Left out when false. |
| `note` | string | none | The user's note on the block. The app removes a note that is empty or only spaces. |

How the app applies them (`apply_saved`):

- A saved place moves the block. A moved **agent type takes its variables along**. The place of a **variable** is ignored, because a variable is a row of its owner's block.
- `hidden` and `note` apply to blocks that come from the code (and to bound blocks). For a **planned** block, only `x` and `y` in `blocks` are used (they override the planned block's own `x` and `y`, which is how a dragged planned block remembers its new place); a planned block's note is its own `note` field.
- An entry whose id is not in the diagram is not drawn. It is reported to the app as **missing** (renamed or deleted in the code) and kept in the file until the user chooses to forget missing blocks.
- When the app saves a change and an entry ends up empty (no place, not hidden, no note), it deletes the entry.

Source: `flow/mod.rs`: `FlowFile`, `SavedBlock`, `apply_saved`; `logos-app/src/flow.rs`: `change`, `forget_missing`.

---

## 3. Planned blocks (`planned`)

Each item is a block with no code yet, or a concept-chart block. Fields, from `PlannedBlock`:

| Field | Type | If missing | Meaning |
|---|---|---|---|
| `id` | string | **Required** | See "Ids" below. |
| `kind` | block kind | **Required** | See "Block kinds" below. |
| `name` | string | **Required** | The label. On a concept chart this is free text ("Fish stock"). |
| `x` | number | **Required** | Left edge on the chart. |
| `y` | number | **Required** | Top edge on the chart. |
| `owner` | string | none | The block that owns this one. See "The owner rule" (section 5). |
| `detail` | string | none | For an agent type: the singular name of one of them (`fisher`), which Build code uses as the breed's singular. For a code-chart parameter: its widget (`slider`). For other blocks it is kept as text; whether anything reads it is not verified. |
| `note` | string | none | The user's note. |
| `role` | `natural` or `social` | none | For a process in a concept chart. |
| `description` | string | none | What the block stands for, in the user's words. Build code writes it as a comment in the code and reads numbers from it ("20 at the start", "from 0 to 1"). |
| `code` | string | none | The id of the block of the code that Build code made from this concept block (`proc:FISH`, `var:OBSERVER:FISH-STOCK`). While that block is in the code, the concept block is bound to it and is not built again. |
| `slider` | true or false | `false` | For a state or an agent type: its starting value, or how many there are at the start, is a slider. Left out when false. |
| `conventions` | list of conventions | `[]` | For a process: modeling conventions the chart says it follows. Left out when empty. |
| `style` | note style object | none | For a note: how its text looks (section 6). |

### Ids

- A **concept chart** block has an id `concept:<n>`, where `<n>` is a whole number. The app picks the first unused number: one more than the largest `concept:` number in the file, or `concept:1`. A new block's id must start with `concept:` and must not already be in the file. Their names are free text, so a concept block never binds to a name in the code by accident.
- A planned block **in a diagram read from code** (not a concept chart) has "the id its code will give it", so writing the code binds it: for example `agent:SHEPHERDS`, `proc:HERD`, `var:SHEEP:WOOL`. The tests also use ids like `user:1`. When the code has a block with that id, the planned block is not drawn a second time; the code's block is drawn where the planned one was, unless the user moved it.

### Block kinds (`kind`)

Spelled exactly as in the file (camelCase):

`agent`, `variable`, `parameter`, `process`, `reporter`, `decision`, `metric`, `data`, `analysis`, `note`, `state`.

A concept chart uses only five of them: `process`, `state`, `decision`, `agent`, `note`. Adding any other kind to a concept chart is refused (see section 4).

### Concept kinds, and how they are stored

The Flowchart shows six concept kinds. The file stores each as a `kind` plus, for processes, a `role`:

| Concept kind | `kind` in the file | `role` in the file |
|---|---|---|
| Natural process | `process` | `natural` |
| Social process | `process` | `social` |
| State | `state` | none |
| Decision | `decision` | none |
| Agent type | `agent` | none |
| Note | `note` | none |

A `process` with no `role` is treated as a social process.

The concept kind names `natural`, `social`, `state`, `decision`, `agent`, `note` are also the keys used in the chart's `shapes` and `colors` objects.

### Conventions

`conventions` holds a list; the only value is `"random"`. It means the process varies at random (for example, weather: calm and stormy years): a state it changes takes a random value in its range each time step, or changes by a random amount instead of a fixed rate. Only natural and social processes can have it.

Source: `flow/mod.rs`: `PlannedBlock`, `BlockKind`; `flow/concept.rs`: `PREFIX`, `next_id`, `ConceptKind::of`, `ConceptKind::block_kind`, `Role`, `Convention`; `flow/build.rs`: module comment, `Link`/`links`; `logos-app/src/flow.rs`: `plan`.

---

## 4. Planned edges (`plannedEdges`) and the rules for them

Each item is a line between two blocks that has no code yet, or a concept-chart line. Fields, from `PlannedEdge`:

| Field | Type | If missing | Meaning |
|---|---|---|---|
| `from` | string | **Required** | Id of the block the line leaves. |
| `to` | string | **Required** | Id of the block it comes into. |
| `kind` | edge kind | **Required** | See below. |
| `after` | whole number | none | For a call in a code chart: the caller's step it comes after; none means the last step. |
| `sign` | `"+"` or `"-"` | none | For an influence: more of the source means more (`"+"`) or less (`"-"`) of the target. |
| `slider` | true or false | none | For an influence: whether its rate, or the threshold a decision compares the state with, is a slider. Left out lets the chart's `rateSliders` setting decide. |
| `label` | string | none | For a decision's outcome: the answer it stands for. |
| `fromSide` | `top`, `right`, `bottom`, `left` | none | The side of the `from` block the line leaves, when the user chose it. Left out leaves it to the layout. |
| `toSide` | `top`, `right`, `bottom`, `left` | none | The side of the `to` block it comes into. |

### Edge kinds (`kind`)

All eleven, spelled as in the file: `calls`, `reads`, `writes`, `runsAfter`, `creates`, `removes`, `leadsTo`, `yes`, `no`, `outcome`, `influences`.

The first six belong to a diagram read from code. The last five are concept-chart lines:

| Kind | Meaning |
|---|---|
| `leadsTo` | The next process or decision within one time step. |
| `yes` | What follows when a decision's answer is yes. |
| `no` | What follows when its answer is no. |
| `outcome` | What follows when a decision with more than two answers picks the answer the edge's `label` names (for example `"expand"`). |
| `influences` | A state acts on a process, a decision, or another state, or a process changes a state. |

### Signs and sides

`sign` is written as the text `"+"` or `"-"` (not the words plus and minus). `fromSide` and `toSide` are lowercase: `top`, `right`, `bottom`, `left`.

### What the app enforces when it applies chart edits

The app does not write concept chart edits straight into the file. It sends a batch of **chart edits**, each checked against the file's current contents. **A batch is all or nothing**: if any edit fails, the file is unchanged and the first failure's text is shown.

Blocks:

- **Add**: the id must start with `concept:` (error text: `a concept block's id starts with "concept:"`) and must not already be in the file (`<id> is already in the chart`). The kind must be one of `process`, `state`, `decision`, `agent`, `note` (otherwise `a concept chart has no <Kind> blocks`). The name must not be empty (`a block needs a name`). An agent type may not be named for the patches or the observer (the names `patch`, `patches`, `observer`, `observers`, `global`, `globals`, `world`, with or without "the" before and a number after; error text tells the user to use the patches block `agent:PATCHES` or the globals block `agent:OBSERVER` instead). A `style` is allowed only on a note.
- **Change**: only the fields sent change. A name is trimmed and may not be empty. An empty `owner`, `description`, or `detail` removes it. Changing a block's kind drops what the new kind cannot have: a note or agent type loses its owner, a block that cannot be a slider loses `slider`, and a conventions entry that does not fit is removed; a decision turned into a process turns its yes, no, and outcome edges into `leadsTo` edges, and a block turned into a decision gets its first two `leadsTo` edges as `yes` and `no`; a block turned into a note loses all its edges. `slider: true` is refused except on a state or an agent type (`only a state's starting value or an agent type's count can be a slider`). `random` is refused on anything but a process (`only a process can vary at random`). A `style` is checked as in section 6.
- **Remove**: every id must be a concept block. Removing a block also removes its edges, its saved place in `blocks`, and its entry in `parts`, and clears it as the owner of other blocks.

Edges:

- **Connect** (drawing a line):
  - If one end is an agent block (`agent:` anything, or a `concept:` agent type) and the other is not, no edge is made; the agent block becomes the other block's owner. Notes cannot be joined (`notes aren't joined to other blocks`).
  - Otherwise both ends must be blocks of the concept chart (`<id> is not a block of the concept chart`), a block cannot be joined to itself, and a note cannot be joined to anything.
  - The kind must be one of the five concept edge kinds (`a concept chart has no <Kind> edges` otherwise). With no kind given, the code picks one: from a decision, `outcome` if it already has outcomes, otherwise `yes`, then `no`, then `outcome` for a third line; to or from a state, `influences`; otherwise `leadsTo`.
  - **At most one concept edge goes from a given block to a given block**; a new one replaces the old.
  - A `sign` is kept only on an `influences` edge.
- **ChangeEdge**: changes an edge's kind, `sign` (or removes it with `clearSign`), `slider` (or removes it with `clearSlider`), or `label`. A `label` is allowed only on an outcome (`only a decision's outcome has a label`); a `slider` only on an influence (`only an influence has a rate or threshold to be a slider`). A sign or slider on an edge that is no longer an influence is dropped. A missing edge gives `no edge from <a> to <b>`.
- **Disconnect** removes an edge; a missing edge gives the same `no edge from ...` text.
- **Attach** sets `fromSide` and `toSide` on an existing edge; a side left out is cleared back to the layout's choice.

Decision outcomes:

- Only a decision has outcomes (`only a decision has outcomes`).
- An outcome's label is trimmed. It may not be empty, and may not contain a double quote, a backslash, or a line break (`an outcome's label can't have quotes, backslashes or line breaks`), because Build code writes it as a NetLogo string.
- A label must be unique among the decision's outcomes (`<decision> has an outcome "<label>" already`). With no label, the edge is named `outcome <n>`, the first number not taken.
- The first outcome added to a decision that answers yes and no turns its `yes` and `no` edges into outcomes labeled `yes` and `no`.
- A decision whose answers are outcomes cannot get a `yes` or `no` edge (`<decision>'s answers are outcomes, not yes and no: give it another outcome (addOutcome)`).
- Relabeling or removing an outcome that is not there gives `<decision> has no outcome "<label>"`.

### What happens on reading, whatever the file says

Reading the file (as opposed to editing through the app) runs **none** of the checks above. A hand-written file is not checked for these rules. On load:

- A planned edge whose `from` or `to` is not a block of the diagram is **silently skipped** (not drawn, not an error, not deleted from the file).
- A planned edge that duplicates an edge the code already has (same `from`, `to`, and `kind`) is silently skipped.
- A planned block whose id is already a block read from the code is silently skipped; the code's block is drawn.
- Duplicate ids in `planned` are not checked on reading (not verified how the chart then draws them).

Source: `flow/concept.rs`: `ConceptEdit`, `FlowFile::edit_concepts`, `edit_concept`, `check_branch`, `outcome_label`, `outcome_index`, `edge_kind`, `fix_edges`, `is_concept_edge`, `not_fixed_owner`, `note_style`; `logos-syntax/src/stand_in.rs`: `stand_in`; `flow/mod.rs`: `apply_saved`.

---

## 5. The owner rule

A state, process, or decision on a concept chart can name an **owner** in its `owner` field: the thing it belongs to.

In plain words:

- **No owner** (the field is missing, or empty): the block belongs to the **model's globals**, which is the block with the id `agent:OBSERVER` (NetLogo's observer). The diagram draws an ownerless state as a row of the globals block.
- **`"owner": "agent:PATCHES"`**: the block belongs to **the patches**.
- **`"owner": "concept:<n>"`** where that block is an agent type of the chart: the block belongs to **that agent type** (one breed).
- **`"owner": "agent:<NAME>"`** where that is a breed in the code or one planned with Add (`agent:SHEEP`, `agent:TURTLES`): it belongs to that breed. This is also how the chart reuses what the model already has instead of adding it again.

You normally do not type owners. Drawing a line between an agent block and another block in the app sets the owner and draws no edge. Patches and globals do not own each other or an agent type, and own no note (the app refuses those lines).

How **Build code** treats each (`build.rs`):

| Owner | A state becomes | A process or decision runs as |
|---|---|---|
| none, or `agent:OBSERVER` | a name in `globals`, set in `setup` with a `; from the flowchart:` comment (a slider's variable is defined by the slider instead of declared) | the observer |
| `agent:PATCHES` | a name in `patches-own`, set inside `ask patches [ ... ]` in `setup` | the patches (the procedure gets a `; patch ...` comment saying so) |
| an agent type of the chart (`concept:<n>`) | a name in `<breeds>-own`, set in the `create-<breeds> ... [ ... ]` block of `setup` when the breed is new, or in `ask <breeds> [ ... ]` when it already exists | that breed (the procedure gets a `; <singular> ...` comment saying so) |
| a breed block in the code (`agent:<NAME>`) | a name in that breed's `-own` list | that breed |
| an owner that is neither in the chart nor in the code | treated as the world: the same as no owner | the observer |

Two more rules from Build code:

- An agent type **named** like the patches or the observer ("patches", "globals", "the world") is not built as a breed; it stands for NetLogo's own, and the app refuses to add one in the first place. If one is already in a file, Build code treats it as the fixed owner unless it was already built.
- A state with the same name as a variable its owner already has is that variable, not a new one.

Source: `flow/concept.rs`: `is_owner`, `is_fixed_owner`, `fixed_owner_named`, `ConceptEdit::Connect`; `flow/mod.rs`: `contain`; `flow/build.rs`: `ctx_of` (the `Ctx` cases), `runs_as`, `plural`, the setup-line builder, `owner_id`, the `Added the state ... to globals` summary.

---

## 6. Chart settings (`chart`) and note styles

### Chart settings

An object, from `ChartSettings`:

| Field | Type | If missing | Meaning |
|---|---|---|---|
| `timeUnit` | string | `"year"` | What one step of the sequence stands for: "year", "day", "season". Becomes a comment in `go` and the view's tick label. |
| `direction` | `down` or `right` | `down` | Which way the sequence runs: top to bottom (a decision's branches side by side) or left to right (branches one above the other). |
| `shapes` | object, concept kind to shape | `{}` | A shape for each kind. A kind left out has its default. Always written. |
| `colors` | object, concept kind to text | `{}` | A CSS color for each kind (`#2e7d32`); a kind left out has the theme's color. Left out of the file when empty. The code does not check the color text. |
| `rateSliders` | true or false | `false` | Whether an influence's rate and a decision's threshold are sliders when their edge does not say. Left out when false. |

Keys for `shapes` and `colors` are the concept kinds: `natural`, `social`, `state`, `decision`, `agent`, `note`.

Allowed shapes: `rectangle`, `rounded`, `ellipse`, `diamond`, `hexagon`, `parallelogram`, `titled`, `note`.

Default shape for each kind: natural, `ellipse`; social, `rectangle`; state, `rounded`; decision, `diamond`; agent, `titled` (a box with a title bar); note, `note` (a sheet with a folded corner).

A chart with no `chart` object is drawn with these defaults. Blocks are all 180 wide; a diamond is 84 tall, other concept blocks 56.

### Widgets (`widgets`)

Build code does not place widgets. The sliders, switches, monitors, and plots it makes wait in the Interface's drawer, and the file records them. Each item:

| Field | Type | If missing | Meaning |
|---|---|---|---|
| `kind` | `slider`, `switch`, `monitor`, `plot` | **Required** | |
| `name` | string | **Required** | A slider's or switch's variable; a monitor's or plot's label. |
| `concept` | string | **Required** | The concept block it was made for. |
| `reason` | string | **Required** | What it is, from the chart. |
| `min`, `max`, `step`, `value` | numbers | none | A slider's range, step, and starting value. |
| `on` | true or false | none | Whether a switch starts on. |
| `source` | string | none | A monitor's reporter, or the command a plot's pen runs each step. |
| `xAxis`, `yAxis` | string | none | A plot's axis labels. |

These are written by Build code; there is rarely a reason to type one by hand.

### Note style (`style` on a note)

A concept chart's note can carry a style. Every field is optional, and `{}` means "drawn as notes were drawn before they had styles" (a sheet with a folded corner and small italic text). **Unknown keys here are an error**: the whole file then cannot be read (for example `unknown field ...`).

| Field | Type | Default | Meaning |
|---|---|---|---|
| `plain` | true or false | `false` | Plain text with no box around it. |
| `size` | number, 4 to 400 | 12 | Text size in pixels at 100% zoom. |
| `font` | `sans`, `system`, `serif`, `mono`, `hand` | `sans` | The app's sans serif, the system's interface font, the system's serif, the app's monospace, the system's handwriting font. |
| `bold` | true or false | `false` | |
| `italic` | true or false | boxed notes italic, plain text not | |
| `underline` | true or false | `false` | |
| `color` | text `#rrggbb` | the theme's text color | Exactly six hex digits after a `#`. |
| `align` | `left`, `center`, `right` | `center` | |
| `vertical` | `up`, `down` | none (reads across) | `up` reads bottom to top; `down` reads top to bottom. |
| `width` | number, 16 to 4000 | boxed: as wide as other blocks; plain: its longest line | Where lines wrap, before any turn. |
| `runs` | list of text runs | `[]` | The note's text in pieces with their own styles. |

A text run has `text` (required, not empty), and optional `bold`, `italic`, `underline`, `color` (`#rrggbb`), and `size` (4 to 400), each overriding the note's value for that piece. The `text` of all runs, joined, must equal the note's `name` exactly. Runs allow only these keys.

When the app applies a style it checks these ranges and the run rule and refuses with plain messages (for example `a note's text size is from 4 to 400 pixels, not 401`, `a note's color is written #rrggbb, not "red"`). A style that equals the empty style is stored as no style. If a note's words change without a new style, its runs are cleared. Checks happen when the app edits; reading a hand-written file does not run them (but unknown keys and wrong value types still fail).

Source: `flow/concept.rs`: `ChartSettings`, `Shape`, `Direction`, `ConceptKind`, `Shape::default_for`, `CONCEPT_HEIGHT`, `DIAMOND_HEIGHT`; `flow/build.rs`: `ChartWidget`, `WidgetKind`, `FlowFile::keep_built`, `waiting`; `flow/text.rs`: `NoteStyle`, `TextRun`, `NoteFont`, `TextAlign`, `Vertical`, `check`, `runs_fit` (and its tests `every_field_round_trips`, `check_refuses_what_cannot_be_drawn`).

---

## 7. What happens to a bad file

| Problem | What happens |
|---|---|
| File does not exist | Not a problem: the chart has no saved layout. |
| Not valid JSON, a required field missing (`format`, `version`, a planned block's `id`, `kind`, `name`, `x`, `y`, a planned edge's `from`, `to`, `kind`), a value of the wrong type, or a value not in an enumeration (for example `"kind": "Process"`) | The file **cannot be read**. serde's own message (for example `missing field ...`, `unknown variant ...`) is shown. |
| `format` is not `"logos-flow"` | `format is "<what it says>", not "logos-flow"` |
| `version` above 2 | `version <n> is newer than this version of Logos reads (2)` |
| An unknown key inside a note `style` or a text run | The file cannot be read (`unknown field ...`). |
| An unknown key anywhere else | Silently ignored (and lost the next time the app saves the file). |
| A planned edge to a block that is not there, a duplicate of a code edge, a planned block the code already has, a `blocks` entry for a block that is gone | Silently skipped when drawing. The gone-block entry is listed as missing. |

For a file that cannot be read, the app shows `<full path> can't be read: <message>`, then says the diagram is laid out from scratch and that moves are not saved until the file is fixed or removed. Logos draws the diagram from the code alone and does **not overwrite** the bad file. Every action that would change the file (moving a block, drawing, chart edits, "Lay out again") first reads it and stops with the same message. A chart file that cannot be read is also treated, when the app lists the model's charts, as having no `title` and not being main. (The `{}` file is bad for this reason: it has no `format` or `version`.)

Source: `flow/mod.rs`: `FlowFile::parse`; `logos-app/src/flow.rs`: `read_file`, `read_with`, `change`, `concept`, `plan`; `app/src/flowchart.tsx` (the message about moves not being saved); `flow/charts.rs`: `read`, `list`; test `diagram_file_checks`.

---

## 8. Example (a): a small valid file

This is a small fishery chart in the shape of the real example `app/dev/examples/fishery/Fishery.flow.json`. It has one agent type, two states (one owned by the agent type, one with no owner), two processes (one natural, one social), one decision with a yes and a no branch, a note, and edges of the kinds `leadsTo`, `yes`, `no`, and `influences`. (A decision's `outcome` edges cannot sit on the same decision as `yes` and `no`; they are shown after the example.)

```json
{
  "format": "logos-flow",
  "version": 2,
  "blocks": {
    "concept:2": { "x": 260.0, "y": 140.0 }
  },
  "planned": [
    {
      "id": "concept:1",
      "kind": "agent",
      "name": "Fishers",
      "detail": "fisher",
      "x": 0.0,
      "y": -120.0,
      "description": "Families who fish the bay. 20 at the start.",
      "slider": true
    },
    {
      "id": "concept:2",
      "kind": "process",
      "name": "Fish grow",
      "x": 240.0,
      "y": 380.0,
      "role": "natural",
      "description": "The stock regrows each year.",
      "conventions": ["random"]
    },
    {
      "id": "concept:3",
      "kind": "state",
      "name": "Fish stock",
      "x": -240.0,
      "y": 260.0,
      "description": "Tonnes of fish in the bay. Starts at 1000.",
      "slider": true
    },
    {
      "id": "concept:4",
      "kind": "decision",
      "name": "Go out fishing?",
      "owner": "concept:1",
      "x": 0.0,
      "y": 120.0
    },
    {
      "id": "concept:5",
      "kind": "process",
      "name": "Fish",
      "owner": "concept:1",
      "x": 0.0,
      "y": 260.0,
      "role": "social"
    },
    {
      "id": "concept:6",
      "kind": "state",
      "name": "Savings",
      "owner": "concept:1",
      "x": -240.0,
      "y": 380.0,
      "description": "Money each family has; starts at 100."
    },
    {
      "id": "concept:7",
      "kind": "note",
      "name": "Quotas start in year 10",
      "x": 480.0,
      "y": 120.0,
      "style": { "plain": true, "size": 14.0 }
    }
  ],
  "plannedEdges": [
    { "from": "concept:4", "to": "concept:5", "kind": "yes" },
    { "from": "concept:4", "to": "concept:2", "kind": "no", "fromSide": "right", "toSide": "top" },
    { "from": "concept:5", "to": "concept:2", "kind": "leadsTo" },
    { "from": "concept:5", "to": "concept:3", "kind": "influences", "sign": "-", "slider": true },
    { "from": "concept:2", "to": "concept:3", "kind": "influences", "sign": "+" },
    { "from": "concept:3", "to": "concept:4", "kind": "influences", "sign": "+" },
    { "from": "concept:5", "to": "concept:6", "kind": "influences", "sign": "+" }
  ],
  "chart": {
    "timeUnit": "year",
    "direction": "down",
    "shapes": {}
  }
}
```

Notes on each part:

- `"version": 2`: the file uses concept-chart features, so 2 is what Logos would write.
- `"blocks"`: `concept:2` was dragged; its saved `x` and `y` win over the planned `x` and `y` (240 and 380). Only the place is used for a planned block.
- `concept:1` (agent type): `detail` is the singular, so Build code makes the breed `fishers` with `fisher` as its singular. `slider: true` means how many there are at the start is a slider; Build code also reads "20 at the start" in `description` as the starting count.
- `concept:2` (natural process): `kind` is `process` and `role` is `natural`. It has no `owner`, so it runs as the observer. `conventions: ["random"]` says it varies at random.
- `concept:3` (state with **no owner**): it belongs to the globals (`agent:OBSERVER`), so Build code makes it a global; `slider: true` makes its starting value a slider.
- `concept:4` (decision): owned by the agent type `concept:1`, so each fisher decides. It has no `role`. Its two branches are the `yes` and `no` edges below.
- `concept:5` (social process): `role` is `social`, owned by `concept:1`.
- `concept:6` (state **owned** by an agent type): becomes a variable of the `fishers` breed.
- `concept:7` (note): `style` makes it plain text at size 14. Notes have no edges or owner.
- `plannedEdges`, in order: the decision's `yes` goes to Fish; its `no` goes to Fish grow, leaving the right side of the decision and entering the top of Fish grow (`fromSide`, `toSide`); Fish `leadsTo` Fish grow (both branches then meet at Fish grow); Fish `influences` Fish stock with sign `"-"` and its rate marked a slider; Fish grow `influences` Fish stock with `"+"`; Fish stock `influences` the decision with `"+"` (a threshold); Fish `influences` Savings with `"+"`.
- `"chart"`: the settings written when nothing has been changed. `shapes` is empty, so every kind has its default shape.

Checks made: the field names and spellings follow the real `Fishery.flow.json` (which the project's test `the_fishery_example_builds_with_only_the_real_gaps` parses and builds) and the serde definitions; the JSON is valid. The example was not run through Logos.

### Outcomes (a decision with more than two answers)

To give a decision more than two answers, use `outcome` edges with a `label` in place of `yes` and `no`. This replaces the two decision edges above:

```json
{ "from": "concept:4", "to": "concept:5", "kind": "outcome", "label": "fish" },
{ "from": "concept:4", "to": "concept:2", "kind": "outcome", "label": "wait" }
```

A label must be unique among that decision's outcomes, and may not hold a double quote, a backslash, or a line break.

### A saved block for a block in the code

This goes under `"blocks"` in a model whose code has a procedure `go` and the globals block:

```json
"proc:GO": { "x": 40.0, "y": 600.0, "hidden": true, "note": "Runs once per year." },
"agent:TURTLES": { "x": 800.0, "y": 100.0 }
```

Moving `agent:TURTLES` also moves its variable rows. If the code later renames or deletes `go`, the `proc:GO` entry is reported as missing and stays in the file until the user chooses to forget missing blocks.

Source: `app/dev/examples/fishery/Fishery.flow.json`; `flow/concept.rs` tests (`settings_round_trip_and_old_files_read`, `edits_read_as_the_app_sends_them`, `a_decision_can_have_more_than_two_outcomes`); `flow/text.rs` tests; `flow/mod.rs` test `diagram_file_checks`.

---

## 9. Example (b): writing one by hand, and what the app does with it

### The smallest file

```json
{ "format": "logos-flow", "version": 1 }
```

This is accepted and is the same as a chart with nothing saved (the test `diagram_file_checks` checks exactly this text). Save it as `<model>.flow.json` beside the model.

### Writing a concept chart

1. Start from the file in section 8, or the smallest file with `"version": 2`.
2. Give each block an id `concept:1`, `concept:2`, and so on, a `kind` (and a `role` for a process), a `name`, and an `x` and `y`. **All five of `id`, `kind`, `name`, `x`, and `y` are required** on a planned block; a block without them makes the whole file unreadable. If you do not care where blocks go, write `0` for `x` and `y` and use "Lay out again" in the Flowchart menu afterward. That forgets saved places and places the chart's blocks again. Notes stay where they are.
3. Spell kinds and edge kinds exactly as in sections 3 and 4, in camelCase and lowercase: `"leadsTo"`, not `"leads-to"`; `"process"`, not `"Process"`.
4. Remember the rules the app would have enforced: the file is not checked for them when read. Keep to one edge per ordered pair of blocks, no `yes` or `no` beside `outcome` on one decision, no edges on notes, an agent type not named for the patches or globals, and `slider` only on states and agent types. A file that breaks them still opens, but the chart can behave oddly and the next edit through the app may refuse.

### What the app does when it opens the file

- The Flowchart reads the file every time it is shown. There is no copy to refresh.
- It draws the diagram from the model's code, then lays your file over it: saved places, hidden blocks, and notes on code blocks; your planned blocks and edges; and your chart settings. Blocks read from the code that you have not placed go to the right of the concept chart so the two do not overlap.
- A concept block whose `code` names a block that is in the code is drawn as bound; one with no such block is drawn as planned.
- Planned edges with a missing end are not drawn but stay in the file.
- If the file cannot be read, the app shows `<path> can't be read: <message>` and draws from the code alone (section 7). Fix the message's cause or delete the file.
- Nothing is rewritten until you change something in the app. The first time the app saves, it writes the file in its own format: sorted `blocks` keys, indented JSON, version recomputed, fields it does not know dropped.

Source: `flow/mod.rs`: `diagram_with`, `apply_saved`, `lay_out_again`, `to_json`; `logos-app/src/flow.rs`: `read_with`, `reset_layout`; `app/src/flowchart.tsx`: the "Lay out again" menu item.

---

## What was not verified

- Behavior of older Logos builds on a version 2 file (inferred from the comment on `VERSION`).
- How the chart draws two planned blocks with the same id (the code does not check on reading).
- Whether anything reads a `detail` on blocks other than agent types (and code-chart parameters).
- The exact wording of serde's own error messages (`missing field`, `unknown variant`); the code passes them through unchanged, as shown by the test text `unknown field `runs``.
- Example (a) was checked by hand against the serde definitions, the real Fishery file, and the edit rules; it has not been run through a build of Logos.
