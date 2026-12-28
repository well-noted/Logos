# Writing a Logos walkthrough

A walkthrough is a guided tour of Logos. It opens the real tabs and panels, lights up the
control it talks about, and shows a card where it covers nothing the step is about. The user can
do every step for real: the dim lets clicks through. It works with AI off.

- **A goal card** comes first: what the user will be able to do, how long it takes, its chapters
  and what it needs.
- **Each step's card** moves to wherever it covers neither the control, nor the part of it the step
  is about, nor the controls around it, while such a place exists near the control. It never
  covers a control the step names: the `also:` ones, and any button or slider whose label the text
  sets in **bold** or `code` (Press **go**). When every spot would, the app makes room at the
  foot of the window, whatever the control's size, and the card sits there. When a step
  is about something that fills the page (a full-page chart), the app makes room at the foot of the
  window and the card sits there. The card glides from step to step, and fades only when the page
  changes. It holds still while the pointer is over it or the user types in the control.
- **On the card:** the step and its chapter, a progress bar by chapter, **Pause** (Esc
  does the same; a chip in the corner says how to go on), **Leave** (Logos keeps the user's place), **Back**, and **Next**. A step with checks has a live list
  instead of Next until it is done, with **Skip step** beside it.
- **Wandering off:** when the user goes elsewhere and the control is gone, the card folds into a
  chip by the way back, with **Take me back**.
- **A finish card** ends it: questions one at a time, and **Save a completion record…**, a text
  file listing each step, its checks and the answers, for an instructor.
- Help › Walkthroughs and the Welcome page list the walkthroughs; one left part way is offered
  again where the user left it.

A walkthrough is one small text file, `*.lgw`, that anyone can write, edit and share:

- **Help › Walkthroughs › Open a walkthrough file…** adds one to the list (one with the same title
  is replaced). Settings › Roles and walkthroughs lists those added, to start or remove.
- **An assignment can carry one** for its students: Make a Logos assignment › More. Students are
  offered it the first time they open the assignment, and it heads their Help › Walkthroughs.

Logos's own are in `app/src/tours/`. There are eight today, few on purpose, ten at most: each has to be kept current as the
app changes, and `app/tests/tours.test.ts` fails the build when one points at a control the app
no longer has.

## The file

```
---
title: Run your first model
for: student, researcher
summary: Open a model from the Models Library and run it.
format: 1
---

Text here, before the first step, is the goal card's: what the user will be able to do.

## Set it up
open: library Sample Models/Biology/Wolf Sheep Predation.nlogox
open: tab interface
point: widget:setup

Press **setup**. It clears the world and makes the agents.

## Run it
point: widget:go

Press **go**.

# Guide
```

**The header**, between the two `---` lines:

| Field | |
| --- | --- |
| `title:` | Required. The name in Help › Walkthroughs. |
| `for:` | Who it is for: `student`, `instructor`, `researcher`, several separated by commas, or `everyone` (the default). Those for the user's roles are listed first; the rest are still listed. |
| `summary:` | One line, shown in the lists. |
| `time:` | How long it takes, for the goal card and the lists (`10 minutes`). |
| `needs:` | What it needs first, for the goal card (`NetLogo 7, and Python for the notebook step`). |
| `format:` | `1`. A later Logos that reads a new format says so instead of misreading the file. |

**Each step** is a `## ` heading, its title. Right under it, before any text, come its fields:

- `open:` what to open before pointing, one per line, done in order:
  - `open: tab interface` (or `info`, `code`, `flowchart`): a tab of the open model;
  - `open: panel experiments` (or `model`, `files`, `search`, `results`, `git`): a side panel;
  - `open: library <path>`: a model from NetLogo's Models Library, by its path inside the library
    folder. A model that is open already isn't opened again;
  - `open: settings running` (or `appearance`, `flowchart`, `teaching`, `ai`, `providers`,
    `programs`, `companion`): a page of Settings. A later `tab` or `panel` closes Settings;
  - `open: command <id>`: a command that only shows or opens something (the View and Help menus,
    Open model, Make a Logos assignment, Settings, Agent behavior, Extensions). Nothing that saves,
    closes or changes a model: a walkthrough can come from anyone;
  - `open: mode build` (or `explore`, `experiment`, `analyze`): the Modern interface's mode; in
    the Classic interface it opens that mode's side panel and tab.
- `point:` the control the step points at, by its anchor (below). Without it, the card sits in
  the middle. Other anchors can follow with `or`, for when the first isn't on screen: `point:
  panel.experiments or mode.experiment` points at the Experiments button in the Classic interface
  and at the Experiment mode in the Modern one.

- `also:` the other controls the step tells the user to use, in the order its text names them,
  by anchor, separated by commas (`point: widget:go`, `also: widget:initial-number-sheep`). Each
  gets a ring numbered after the `point:` control, which is 1, so the rings read in the order of
  the text; the window isn't dimmed, so none looks switched off. A step that names several
  controls either rings them all this way or is split into steps of one each: every control a
  step asks for is pointed out.
- `write:` a question the learner answers in a box on the card, and `model:` right after it, a model
  answer shown when they ask for it (after a few words). Written answers are self-checked: nothing
  marks them. They are kept in the settings. A `write:` with no `model:` is a plain box.
- `open: starter <name>` (in `open:`) copies a starter model bundled with the app to the learner's
  Documents folder, once, and opens the copy (Learn ABM).
- A line of three backticks opens and closes a block of code in the text, drawn as typed with a Copy button.
- `focus:` the part of the control the step is about, by its anchor, when it is smaller than
  the control (`point: sweep.form` with `focus: sweep.vary`). The card never covers it. It can also
  stand alone, with no `point:`: `focus: page.content` on a step that asks you to read the page or
  a notebook keeps the card off it, with no ring. A step whose target opens a dialog keeps the card
  off that dialog's buttons.
- `near:` more controls to keep clear, by anchor, separated by commas (`near: widget:setup,
  widget:go`). The card already keeps off the controls around the one it points at; name here
  the ones the step talks about that are farther away.
- `check:` something the user has to have done, ticked live on the card. One line each:
  `check: <what> <comparison> <value> | <what the list says> | <what to say while it isn't>`.
  - Facts about the open model's code (Learn ABM): `code` (comments left out, brackets spaced: `check: code
    has breed [ wolves wolf ]`), `breeds` and `procedures` (counts), `comments` (how many `;`), `inspecting`
    (`yes` while an agent is inspected), `applied` (`yes` when the code is applied, none typed since Apply),
    `changed` (how many comment lines begin `; CHANGED`, so a walkthrough can ask the learner to mark what they changed whatever else the code holds), `ticks-since-setup` (the tick counter once a setup has happened since the step opened, else 0, so an earlier
    run cannot meet it) and `answer` (the text in the step's `write:` box). A value that
    starts with `@` is another control's number now: `check: answer = @widget:wolves`.
  - `<what>` is an anchor, whose control's value is read (a field's text, a list's choice, a
    checkbox's `on` or `off`, else the text it shows), or one of `engine` (`native` or
    `netlogo`), `tab`, `panel`, `mode`, `ticks`, `running` (`yes` or `no`), `model` (its
    name), `doc` (the kind of page open: `model`, `sweep`, `experiment`, …), `theme` (`light`
    or `dark`) and `style` (`classic` or `modern`).
  - The comparisons are `=`, `!=`, `>=`, `<=`, `>`, `<`, `has` (contains), and, for an
    anchor, `shown` and `gone`, which take no value. Numbers compare as numbers, lists ignore
    spaces (`50, 100, 150`), and words ignore case.
  - In the third part, `{value}` is what the app has now: `You have {value} run per value; make
    it 3.` It shows once the user has changed something, with **Show me where**.
  - A check only reads; it never changes anything. One that names a place the learner moves on from (`doc`, `tab`,
    `panel`, `mode`, and the `sweep.`, `run.`, `experiments.` anchors) stays ticked once met in the step, so closing the form or
    changing tab does not take the tick away; a value they set (a slider, a monitor) is live.
- `image:` a picture on the card: `image: media/runs.svg | Runs arriving one by one` (the text after the
  `|`, saying what it shows, is required), a path
  beside the walkthrough to an `.svg`, `.png`, `.jpg`, `.gif` or short muted `.webm`, then
  what it shows, for those who can't see it.

**The text** follows the fields: paragraphs, `- ` lists, `**bold**`, `*italic*`, and `` `code` ``.
It is drawn as text, never as HTML. Keep what the card shows to about eight lines (60 words): what
to do, and what it shows. A line holding only `...` folds the rest behind the card's **More**, for
the explanation a learner may want but doesn't need to do the step.

**Chapters** group steps: a `# ` heading over the `## ` steps that follow it, up to the next
`# ` heading (`# Set up`, `# Replicates`). The card says the chapter, the progress bar is
divided by chapter, and the goal card lists them. A walkthrough without chapters is one chapter.

**`# Finish`**, after the last step, is the finish card's: its text, then questions, each a
`question:` line, one `answer:` line (the right one), one or more `wrong:` lines, and a `why:`
line shown once the user has answered. They are asked one at a time, the choices in a fixed
shuffled order.

```
# Finish
You set up a sweep.

question: Why does each value get three runs, not one?
answer: The model is random, so one run of a value says little about it.
wrong: NetLogo needs three runs to warm up.
why: Each run has its own random seed, so runs of the same value differ.
```

**`# Guide`**, at the end, is kept for an AI guide that may come with a walkthrough later. Logos
reads it and doesn't use it; leave it out or empty.

A line Logos can't read is skipped, with its line number in the message when the file is opened.
A file without a title or a step can't be used.

## Anchors

Steps point at anchors, the `data-tour="…"` attributes on the app's controls, never at their place
on screen, so a walkthrough survives layout changes.

| Anchor | The control |
| --- | --- |
| `tab.interface`, `tab.info`, `tab.code`, `tab.flowchart` | The model's tabs |
| `code.apply` | The Code tab's Apply button |
| `interface.ticks` | The tick counter on the Interface |
| `panel.model`, `panel.files`, `panel.search`, `panel.experiments`, `panel.results`, `panel.git` | The activity bar's buttons |
| `menu.file`, `menu.edit`, `menu.view`, `menu.model`, `menu.run`, `menu.tools`, `menu.help` | The menus |
| `mode.explore`, `mode.build`, `mode.experiment`, `mode.analyze` | The Modern interface's modes |
| `widget:<name>` | An Interface widget by the name it shows (`widget:setup`, `widget:populations`); `widget:view` is the view |
| `interface.speed` | The Interface's speed slider |
| `page.content` | The page under the model's tabs (Interface, Info, Code…), as a whole (good as a `focus:` for a step that asks you to read it) |
| `experiments.list` | The Experiments panel's list of the model's experiments |
| `sweep.metrics` | The New sweep form's choice of what to record |
| `panel.content` | The open side panel's content, whichever panel it is (good as a `focus:`) |
| `interface.widgets` | The Interface's laid-out widgets and view, as a whole (good as a `focus:`) |
| `landscape.legend`, `landscape.legend-panel` | The 3D tab's Legend and labels button and its panel |
| `landscape.title`, `landscape.key`, `landscape.tilt`, `landscape.unset` | The natural look's title block, its key, the Tilt view button, and the card before setup |
| `landscape.player`, `landscape.setup`, `landscape.go`, `landscape.once`, `landscape.time`, `landscape.speed`, `landscape.compare` | The 3D tab's player bar: all of it, the model's setup, go (Pause while running) and go once, the timeline, Speed, and Compare |
| `landscape.end`, `landscape.keep` | The card at the end of a run, and its Keep this run |
| `landscape.compare-line` | The line above both sides while comparing (the month, the families, Gray out what is the same) |
| `landscape.runs`, `landscape.library`, `landscape.run-kept`, `landscape.run-reference`, `landscape.run-open`, `landscape.run-compare`, `landscape.run-delete` | Kept runs: the toolbar button, the panel, a kept run's card and an authors' run's card, and a card's Open, Compare with, and Delete |
| `landscape.panel-colors`, `landscape.panel-labels`, `landscape.panel-title`, `landscape.panel-water`, `landscape.panel-more`, `landscape.savebar`, `landscape.save`, `landscape.undo` | Legend and labels: its tabs, its save bar, Save model, and Undo |
| `landscape.add-label`, `landscape.add-rule`, `landscape.title-now`, `landscape.title-try`, `landscape.canals`, `landscape.river-number`, `landscape.river-optional` | In the panel: Add a label, Add a rule, the Right now box, Try it, the canals question, "draw it where water gathers", and the river's optional name and width |
| `status.engine` | The status bar's engine |
| `settings.<id>` | A row in Settings (`settings.engine`, `settings.roles`) |
| `experiments.new-sweep`, `experiments.new-preset` | The Experiments panel's buttons |
| `sweep.form`, `sweep.vary`, `sweep.values`, `sweep.runs`, `sweep.stop`, `sweep.stop-tick`, `sweep.record`, `sweep.create` | New sweep's form: all of it, the slider to vary, its values, the runs per value, when each run stops and its tick, what is recorded, and Create |
| `assignment.import`, `assignment.parts`, `assignment.more`, `assignment.save` | Make a Logos assignment |
| `start.assignments`, `start.open-assignment`, `start.open-model`, `start.library`, `start.walkthroughs` | The start page |
| `library.search`, `library.tree`, `library.preview`, `library.open` | The Models Library: its search box, its tree, the chosen model's picture and description, and Open |
| `experiments.vary`, `experiments.basics`, `experiments.settings`, `experiments.design`, `experiments.analysis`, `experiments.calibration`, `experiments.compare`, `experiments.run` | An experiment's page: the variables table, BehaviorSpace's fields, Logos settings (workers), the Design, Analysis, Calibration, and Compare engines sections, and Run |
| `run.progress`, `run.runs`, `run.results`, `run.next`, `run.notebook` | A run's page: the counts, the Runs table, the Results tab, the suggestion for the next experiment, and Open in new notebook |
| `run.stop-now` | A sweep's run page: Stop now, once a run hasn't finished its step 10 s after Stop |
| `behavior.page`, `behavior.breed`, `behavior.tab-rule`, `behavior.tab-code`, `behavior.tab-tournament`, `behavior.paradigms`, `behavior.payoff`, `behavior.payoff-reporter`, `behavior.wiring`, `behavior.apply`, `behavior.state` | Agent behavior: the page, the breed, its three tabs, the paradigm cards, the Payoff section and its field, the In the model rows, Apply, and the applied-or-not text beside it |
| `behavior.tournament-rules`, `behavior.tournament-size`, `behavior.tournament-setup`, `behavior.tournament-done` | Agent behavior's Tournament tab: the rules to compare, the replicates and steps, Set up tournament, and the card it shows when done (with Open experiment) |
| `experiments.metrics` | An experiment's page: the reporters it measures (a check reads the box) |
| `assistant.open`, `assistant.ask`, `assistant.panel`, `assistant.input`, `assistant.mode`, `assistant.approval` | The assistant: the activity bar's Assistant button (Classic), the Ask pill (Modern), the chat panel, its message box, its mode, and the card of a change waiting for approval |
| `approvals.tray` | The approval cards of other programs (MCP clients, scripts) |
| `llm.add` | The LLM panel's Add LLM bridge… |
| `preset.name`, `preset.vary`, `preset.values`, `preset.questions`, `preset.keys`, `preset.stop`, `preset.save`, `preset.start`, `preset.edit` | A preset's page: its name, the slider it varies and its values, the questions, the answer key (a check reads the first expected answer), the stop tick, Save the preset, Start an experiment from this preset, and Edit the preset |
| `assignment.card`, `assignment.start`, `assignment.name`, `assignment.submit`, `part.steps`, `part.notes` | An opened assignment: its card in the Experiments panel, a part's Start or Open, Your name, Submit…, and a part's page: its three steps and the hypothesis and answers |
| `submission.answers`, `submission.rerun` | Check a Logos submission: the answers marked against the key, and Run 3 runs of each part again |

When a step points at something not on screen yet (a page the step before asked the user to
open), its card says so and Next goes on.

For developers: `data-tour-keep` on an element keeps the card off it in every step (the 3D view's
title, key and player bar), and `data-tour-inset` marks a picture the card may sit over in a free
corner instead of making room (the 3D view). A new anchor is one `data-tour` attribute. Add the control's anchor before a
built-in walkthrough points at it; the test reads the app's code for them.
