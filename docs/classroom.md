# Classroom experiments

Many NetLogo assignments ask students to set a slider by hand, run the model several times at
each value, copy a monitor into a table, average it, and then write a hypothesis and answers.
Logos does the clerical part: one sweep runs every value and repetition, the results page gives
the mean and spread per value with a chart, and one click writes a report with the student's
hypothesis, reasoning, and answers. Instructors can set an experiment up in advance with a
preset that locks the settings students shouldn't change.

An instructor can also hand out a whole assignment as one file, a **Logos assignment
(\*.lga)**, which a student opens, works through and hands back as a **Logos submission
(\*.lgs)**. A worked example on the Models Library's Wolf Sheep Predation is in
`examples/classroom/Wolf Sheep Predation`.

## For students: a sweep and its summary

1. Open the model and go to the **Experiments** panel (the flask on the left).
2. Press **New sweep...**.
3. Choose the **slider to vary**, then type its **values**, separated by commas or spaces
   (`1, 5, 20`).
4. Set **runs per value**. Each run gets its own seed (`random-seed` 1, 2, 3, ...), so every run
   can be repeated exactly and the report lists the seeds.
5. Choose when **each run stops**: at a tick (1000, say), or when the model stops itself (its
   `go` calls `stop`, for example when no agents are left).
6. Under **Record at the end of each run**, tick the monitors to record, and type any other reporters, one per
   line (`count turtles` for the agents remaining). The tick each run stopped at is recorded
   too.
7. Leave **Other sliders** set to hold them at their current values, so the report lists them.
8. Press **Create the experiment**, then **Run**. The model is saved first.

When the runs are done, open the **Results** tab of the run page. **Summary by `<slider>`** has,
for each monitor and for the final tick, a table with one row per value: the number of runs,
the mean, the standard deviation, the minimum and the maximum. Beside the table is a chart with
each run's final value as a point, the mean as a bar, and a dashed line through the means.

## For students: hypothesis, answers and the report

In the experiment's page, under **Hypothesis and answers**:

- write your **hypothesis** and its **reasoning**;
- answer the instructor's questions (an experiment made from a preset lists them), or press
  **Add an answer** for your own;
- where the assignment asks you to choose (the variable you record, the hypothesis you
  support), choose one of its options.

Everything is saved with the experiment as you type: a moment after you stop, when you leave
the field, on **Ctrl+S**, and before the window closes. A quiet line under the answers, and on
the assignment's card, says "All your work is saved" with the time. In an assignment the page
is called **Your answers**, and Add an answer and Make a report... stay out of the way.

**Make a report...** (in the experiment's page, or on the results summary) writes:

- **HTML**: one page with its charts, which opens in any browser and prints to PDF;
- **Markdown**: with a chart file (`.svg`) per metric beside it.

The report has the model, the slider and its values, the runs per value, how each run stopped,
the metrics, the settings held constant, the hypothesis and reasoning, each metric's summary
table and chart, every run, and the answers. An appendix lets an instructor check the numbers:
the model file's SHA-256 when the runs started (and whether the file still has it), the engine,
and each run's seed.

## For instructors: the Instructor role

What only an instructor uses shows with the **Instructor role** (in place of the earlier
instructor mode): File > **Make a Logos assignment (\*.lga)...** and **Check a Logos submission
(\*.lgs)...**, **New preset...**, editing and deleting a preset with its locked settings, writing
and importing instructions, and **Edit this assignment...** on an assignment's card. The
first-launch setup asks "Which describe you? Pick as many as apply" (Student, Instructor,
Researcher), and **Settings > Roles and walkthroughs** changes it. Without the role, the two File
commands are in **Tools > More tools** and the command palette. Instructor mode turned on before
roles reads as Instructor and Researcher.

Everything a student needs works either way: opening a Logos assignment, its card, **Start** and
**Open** for each part, **Submit**, the greyed locked settings, and starting an experiment from
a preset.

The role tidies the menus. It is not a security boundary: a student can pick it too.
What keeps a submission honest is the check, which compares the model with the assignment's and
runs the runs again (see "Reading a submission" below).

When a model with presets opens without the Instructor role, and it didn't come from an
assignment, Logos asks once whether to add the role, so presets you made before don't lose their
Edit and Delete without a word.

**A walkthrough for students.** Under **More**, Make a Logos assignment takes a walkthrough file
(\*.lgw, `docs/walkthroughs.md`) from the model's folder. It goes into the package with the other
files, and students are offered it the first time they open the assignment; it heads their
Help > Walkthroughs. It changes nothing the check compares.

## For instructors: presets

A preset sets an experiment up for students. Make one with **New preset...** in the Experiments
panel (with the Instructor role):

- **Name** and **instructions** (shown at the top of the student's experiment and the report);
- the **slider to vary**, the **values to start with**, and the **values students may choose**
  (a range; leave it empty for any value);
- **locked** settings ("do not change"), each held at a value you choose;
- what each run **records**, the **runs per value**, the **stop tick** (0 lets the model stop
  itself);
- the **questions**, one per line.

Presets are saved in `<model>.experiments.toml` beside the model, so they travel with it.
A student opens the preset and presses **Start an experiment from this preset**.

### When the student chooses the setting

Where the assignment says "choose a parameter to change", choose **The student chooses one of
several** under **Who chooses the slider to vary**, and tick the settings the student may
choose from, each with its starting values, the range they may choose in, and the value it is
held at when another is chosen (the chart's value, usually).

Before the student chooses, none of those settings is locked or warned about. **Start** (on
the assignment's card, or Start... on the preset's page) opens the part's page, where the
student picks one under "Choose the setting you'll vary": the experiment then varies it, and
holds the others at the part's values, as "keep all other parameters the same" asks, so from
then on they count as locked like the rest. The experiment records the choice
(`chosen = "<setting>"` in its settings), and so do its runs' record (`assignment.json`), the
report and the submission; checking a submission reports each part's choice and checks the runs
against it. The handout shows such a part once, with the settings the student may choose.

Assignments with such a part are of format 2. Logos still opens format 1 assignments, whose
parts are each a preset of their own (six presets for "choose one of six", say).

### Locked settings

In an experiment made from a preset, a locked setting is shown greyed out with the reason. It
can still be changed on request: clicking it asks first ("Locked by the assignment"), saying
that changing it deviates from the assignment. **Cancel** leaves it; **Enable anyway** unlocks
it and records when. A value outside the allowed range asks the same way.

From then on, everything made from that experiment's runs says so at the top: the report (HTML
and Markdown), a notebook exported from the results, and the results folder's own record
(`assignment.json`), each listing every unlocked setting and every value that differs from the
assignment, with the assignment's value and the value used. When nothing deviated, the top says
"No settings deviated from the assignment." A setting changed outside the app (by editing the
model file, say) without being unlocked stops **Run**, which names it, so a deviation can't go
unrecorded.

### Observation parts

Where students should watch the model rather than run an experiment, choose **Observe the
model, with snapshots** under **What students do**. The student runs the model themselves on
the Interface tab (setup, go, the sliders the part leaves free; its locked settings stay locked)
and presses **Snapshot** at the moments the instructions name. List those moments, one per
line, with their questions after a colon ("At tick 200: How many wolves are there?; Why?"), or
leave the list empty for snapshots the student takes as they like, with the part's questions.

A snapshot keeps a picture of the view, the tick, every monitor's value and the student's note
and answers. So that the check can run it again, Logos also fixes the random seed when the
student presses setup, and keeps the settings then and what changed until the snapshot: each
slider, switch, or chooser change and each button pressed other than go, with its tick. None of
that shows to the student. The submission carries the snapshots with their pictures, and the
part's report shows them.

### What a part waits for

Under **More**, a preset says what the student does before **Run**: write a hypothesis, write a
reasoning, make the part's choices (the variable to record, the hypothesis to support), all
ticked unless you untick them; and what completes the part: its runs done (an observation part's
snapshots taken), the pictures of the view taken, every question answered, also all ticked. The
next part's button and Submit wait for a part to be completed; the card shows **Completed**.
**Keep the hypothesis once the runs start**, off unless ticked, makes the hypothesis and reasoning
read-only after Run, with **Change anyway...**. Logos keeps them as they were at Run in the runs'
record either way; with the switch on, a change shows in the exported document and in **Check a
Logos submission**, with both versions. Run's conditions apply in a model opened from an
assignment; in your own model Run goes as soon as it is pressed.

### Answer keys and tolerances

Under the questions, **Answer key** lists each question with an **Expected answer** and a
**Tolerance**. For a number, give the expected value and how far an answer may be from it: **±**
a value in the answer's units (`227 ± 5` takes 222 to 232), or **±** a percent of the expected
value (`200 ± 10 percent` takes 180 to 220). The bounds are inclusive, and a tolerance of 0 asks
for the number itself. Without a tolerance, the answer must match the expected words, ignoring
case, spaces and the punctuation around them ("No." matches `no`). Leave a question's expected answer empty to read its answers yourself.

The key is for you alone. It is saved with the preset in your `<model>.experiments.toml`, and
**Save the assignment...** leaves it out of the \*.lga, so students can't find it in the file.
Checking a submission against your own copy of the model (not the unpacked assignment) marks the
answers, below. An answer marked against a number must hold exactly one number: "about 227
sheep" is read as 227, while "between 200 and 250" or "a lot" is left for you to read, never
counted as right or wrong.

In the file, a preset's key is a list of inline tables, one per question, which Logos writes only
when some question has an expected answer; presets without one read as before:

```toml
[presets."Part A"]
questions = ["How many sheep at tick 200?", "What happens to the wolves?"]
keys = [
  { question = "How many sheep at tick 200?", expected = "227", tolerance = 5.0 },
  { question = "What happens to the wolves?", expected = "They die out" },
]
```

`tolerance` is in the answer's units, or a percent of `expected` with `percent = true`.

### Pictures of the view in an experiment part

An experiment part can also ask for pictures of the view, with the monitors, at a tick of some of
its runs: under **More**, **Pictures of the view**, one per line, in words:

- `At tick 500 of the first run of each value` (one picture per value of the setting varied);
- `At the end of run 3`, `At tick 0 of the first run`, `At tick 100 of every run`, `At tick 250
  of runs 1, 4`.

A tick is counted as BehaviorSpace counts a run's steps (one per go), and "the end" is where each
run stops. When the student's runs have finished, Logos takes the pictures by itself: each run they
are of runs again on the Interface tab, at full speed, from the settings and seed it had, and at
each tick Logos keeps the view's picture and every monitor's value. The part's experiment page says
how many are taken, with **Take the pictures** (or **Take them again**) beside Run. They go into the
results folder with the runs, the exported document and the submission: where the Word document
asks for them (its "take a screenshot" step, kept in the part's outline by the import), else under
the part's results: after the table of runs and the grid in a part with a form, after the summary
and charts in one without. A run that ends before a picture's tick has no picture at that tick, and
Logos says so.

## For instructors: making an assignment

1. Open the model and make a preset for each part (above).
2. **File > Make a Logos assignment (\*.lga)...**: give it a **title** and **instructions**, tick
   the presets that are its **parts** (in the order students do them), list any **data files**
   the model reads (its included `.nls` files go in by themselves). Under **More**, **Assignment
   by** says who made the assignment (your name, course, and institution), and **Model credit**
   who made the model when it isn't yours (its authors and license). Each is a line of its own
   under the assignment's card and at the end of the handout and the student's exported document.
3. **Save the assignment...** writes one file, a few hundred KB for most models.

What you type on the page is kept when you switch to another tab (the model, a preset) and back,
until Logos closes; so are an import review's edits and a preset's while you edit it. Nothing is
written into a package until **Save the assignment...**.

Under **More** there are two more choices, each off by default. The first is **Let students
change Logos settings**.
Off, a part's experiment shows students its instructions, their choice, the values they vary,
**Run** and their hypothesis and answers; Logos's own settings (workers, the sampling design,
the analysis, calibration and comparison, language model budgets) and the run page's engine
line, notebooks and results folder are left out, and the experiment's BehaviorSpace fields
(repetitions, metrics, setup and go commands, the time limit) fold under one **More**. Turn it
on for students who use Logos for their own work. The package carries the choice; instructor
mode on a student's computer doesn't change it.

The second is **Turn off the AI assistant for this assignment**. On, the model opened from the
package has no assistant at all: no assistant panel, no Assistant button, no Ctrl+Alt+I, and none
of the assistant's buttons elsewhere (Fix with the assistant on the concept chart, Fill in with
the assistant on the Flowchart, Write these observations as prose in a notebook). Logos itself
refuses any request to the assistant about that model, from the app or a paired phone, with "This
assignment has the assistant turned off." The student's settings can't turn it back on for that
model; their other models keep the assistant, and Settings says why it is off for this one. The
assignment's card says it too. The submission records that the assistant was off and how many
assistant chats about the student's copy Logos found when it was submitted, and the check reports
both (see "Reading a submission"). A package made with this switch and opened in an older Logos
that doesn't know it keeps the assistant there; the check then shows the chats.

The import review has the same switch, under the title. Where the document says students may not
use AI ("Do not use AI tools", "without ChatGPT"), the import turns it on as a guess, quoting
the words.

The file holds the model as it is saved, its parts' presets (not your own experiments or
notes), the files you listed, the pictures the instructions show, and the project's `logos.toml`
without its data grants, Python interpreter, or secret names. Nothing in it is tied to your
computer, so it travels like a PDF: email it, put it on the course site or LMS, a shared drive,
or a repository.

### Importing a whole assignment from Word

An assignment already written in Word can fill in Make a Logos assignment by itself: **Import a
whole assignment from Word...** at the top of the page reads the document and makes its parts'
presets. Logos reads it by rules, not with a language model:

- the **title** from the first heading, and the **instructions** from the text before the
  first part;
- a **part** for each heading that starts like `A)`, `B)`, `Part 1`, `Part B`, or `Experiment 1`,
  with its text as the preset's instructions;
- a **settings table** whose rows name the model's sliders, switches, choosers, or number inputs
  gives the locked values, "do not change" included. Names match loosely: any case, spaces for
  hyphens, with what follows in brackets left out (`Init foragers (number of foragers) | 10`),
  and "50%" is 50. A later part that says "the values listed in the chart above" takes the
  same table;
- the slider a part **varies**: one it names (`init-foragers`) with values written as "from 1 to
  5 to 20"; or, where students "choose a parameter to change", one part where the student
  chooses among the table's sliders not marked "do not change" (above), each starting at its
  lowest, the chart's, and its highest value, held at the chart's value when not chosen;
- the **runs per value** ("run the simulation 4 times", "4 times each") and the **stop**
  ("1000 ticks", "max-ticks to 500"). Numbers read from the text are always marked as guesses;
- what each run **records**: quoted names matched to the model's monitors by their words
  ("average time in patch" is the Time in Patch monitor), a table of values to record, the
  tick count, and "number of foragers remaining" as `count foragers`;
- the **questions**: numbered questions in a part, the fields students fill in ("Variable Chosen
  (in Step 3):"), and the questions after the last part, which go to the last part. Hypothesis
  and Reasoning are the experiment's own fields, Name and Date are Submit's, and an empty table
  of results is left out of the instructions, since the summary gives each run's value and the
  average;
- what the student **chooses from a list**: "Choose one of the variables below" followed by the
  variables becomes a choice of the variable to record (each matched to its monitor), and
  "Choose which one of the following hypotheses" a choice of the hypothesis. The student picks
  one on the experiment page, and the results and the exported document lead with the variable
  chosen;
- the **pictures of the view** an experiment part asks for: a sentence that says to take a
  screenshot, a snapshot, a picture, or an image, at a tick or at the end ("Take a screenshot of
  the view at tick 500", "Include a picture at the end of run 2"). Without a run named, it is the
  first run of each value; each is marked as a guess, and the place in the document where it is
  asked for is kept in the part's outline, so the exported document puts the pictures there. A
  part with no setting to vary that asks for screenshots is an observation part (above);
- the **form** the document has the student fill in, in its order: the fields (Name, Date,
  Parameter Chosen, Variable Chosen, Hypothesis, Reasoning), the empty table of runs (its
  column and row labels), a table of values to record (each row matched to its measure) and the
  questions. The exported document follows it (below). A part with nothing to fill in but its
  questions keeps the plain layout.

A setting the student may choose whose chart value is at an end of its range (move-dist 1, from
1 to 10) starts with the middle of the range as well, so it has three values like the others;
where the document asks for more values than a choice has ("3 different values"), the review
says so.

The review also marks, **To check**, text that describes doing by hand what Logos does (set the
sliders, press setup and run, set max-ticks, record the values in the chart, perform it again
with another value) and a chart that is in another part ("the chart above" in Part B is Part A's).
Each comes with a short note, "In Logos: ...", and **Add this note** puts it under that step,
quoted. Nothing in the instructor's text changes unless the note is added or the text edited.

Settings the document doesn't name are held at the model's values. Before anything is saved, a
review lists each preset with what was **found**, **guessed**, and **missing**. **Edit** on a part
changes its name, the slider it varies and its values, the runs, the stop, what it records, the
locked settings, the questions and its instructions; the title and the overall instructions can
be changed there too. A preset with the same name as one the model has is marked, since saving
replaces it; untick a part to leave it out. **Save** makes the presets and fills in the title,
the instructions, and the parts, which you can then change as usual.

Make a Logos assignment fills in from the last one: the title, the instructions with their
pictures, the parts ticked in order, the data files, who made the assignment and the model's credit. Change what you need and
**Save the assignment...** again; it writes a new file and leaves the old one as it was.

- In your own folder, Logos keeps what you last made the model into an assignment with, as an
  `[assignment_draft]` table in `<model>.experiments.toml`. It isn't packaged: the assignment's own
  settings carry only its parts' presets.
- Open someone's `.lga` (or your own) and the assignment's card has **Edit this assignment...**
  with the Instructor role. It opens Make a Logos assignment filled in from that assignment.

A part whose preset the model no longer has is named in red; untick it, or make the preset
again.

### Writing the instructions

The assignment's instructions, and each preset's, are written in Markdown: the source on the
left, the page as students see it on the right, as it changes. The toolbar above them makes a
**heading**, **bold**, _italic_, a bulleted or numbered **list**, a **link** to a web page, and a
**picture**. A picture can also be pasted or dropped into the text. Each picture is copied into a
folder beside the model (`<model> files`), the Markdown names it there, and the assignment
carries it.

The instructions render the same way everywhere: the assignment card, the part's experiment
page, the reports, the submission and the handout. Raw HTML in the text shows as text and runs
nothing, a link goes to a web page or mail address only and opens in the system browser, and
pictures come only from the files beside the model (one on the web shows as a link).

**Import from Word or PDF...** starts the instructions from a document you have:

- a **Word** document (`.docx`) keeps its headings, bulleted and numbered lists, bold, italic,
  links, tables and pictures, those in line with the text and floating ones alike, where they
  are anchored; a picture in the page header (a course logo, say) goes at the top of the
  instructions, and one in the footer at the end. Paragraphs indented under a numbered item
  are that item's: lines lettered by hand ("(a) Set the sliders...") become a list inside it,
  shown (a), (b), (c), and the rest its paragraphs, so the next item keeps counting;
- a **PDF** gives its text, as paragraphs, and its pictures; its layout (columns, tables, fonts,
  spacing) is lost, so check the headings and lists after.

The imported text replaces what is written there; edit it from there.

### The handout

**Save the handout as PDF...** (when making the assignment) and **Handout (PDF)...** (on the
student's assignment card) lay out the assignment as one document: the title and instructions,
then each part with its instructions, the setting it varies and its values, the runs per value,
how each run stops, the locked settings with their values and the numbered questions, and at
the end who made the assignment and the model's credit, a line each. On Windows, Logos asks where to save it and writes the PDF itself, with no
browser header or footer. On other systems it opens in the print dialog; choose **Save as PDF**
as the printer.

## For students: opening, working and submitting

What you need: Logos. A model that needs NetLogo, Python or R says so when it opens; most run
on Logos's own engine.

1. **File > Open model...**, choose "Logos assignment (\*.lga)" and pick the file (or start
   Logos with the file). Logos unpacks it into a folder beside it, named after it, and opens the
   model. Opening it again later finds the same folder with your work in it. Opening runs
   nothing and grants nothing.
2. The **Experiments** panel opens with the **assignment** in front: the instructions and the
   parts, each with where it stands (not started, set up and not run yet, or the runs done).
   A part's name, or **Start**, opens its page; **Open** goes back to its experiment. The
   part (or experiment) open when you last closed it opens again. When Logos starts with an
   assignment, its first-launch walkthrough waits for a later start (Help opens it any time),
   and the Command Center below is folded away. In a student's assignment the panel shows only
   the card and the results; the model's own experiments, New sweep..., and the presets are an
   instructor's.
3. A part opens in a tab of its own, which goes through its steps; the buttons at its top go
   back to an earlier one. **1. Choose** shows its instructions. Where you choose the setting to
   vary, choose it there, under "Choose the setting you'll vary"; each choice says its starting
   values and range. The rest of the part fills in from it: the values you vary (change them
   within the range if you like), the runs per value, and when each run stops. **Set up the
   experiment** makes it. Nothing runs yet.
4. **2. Hypothesis and Run**: make the part's choices (the variable you record, say), write your
   hypothesis and reasoning, and press **Run**. Run waits until the part has what it asks for
   first, and says what is missing ("Before Run, write your hypothesis and your reasoning").
   Where the part keeps the hypothesis once the runs start, the hypothesis and reasoning can't be
   changed after Run unless you choose **Change anyway...**, which asks first; your submission
   and its check then show both versions.
5. **3. Results and answers**: the summary of the runs, the pictures the part asks for, and its
   questions. When the part is completed, the step says "Part A is done" with **Start Part B**,
   which opens the next part in this tab's place; until then, Start Part B is greyed and the step
   says what is left ("1 answer"). The assignment's card says **Completed** beside each completed
   part, and still opens any part. The experiment's own page (every setting it holds) and the
   run page with every run are a click away from steps 2 and 3.

   To see the model as it runs, tick **Watch the first run** beside Run first. Run 1 then plays on
   the Interface tab, the view and the plots moving at NetLogo's normal speed (the speed slider
   changes it, and **Stop watching** ends it), while the other runs go on at full speed in the
   background. Once the runs are done, **Watch run** with a run's number (and its value) plays any
   of them again the same way. A run you watch runs again from the settings and seed it has in
   the experiment, in the model you see, apart from the experiment's own runs: nothing from it goes
   into the results, so watching changes no number. When it ends, Logos compares its measures with
   the experiment's run of the same number and says whether they are the same (they are, on the
   same engine). Where the part asks for pictures of the view, Logos takes them on the Interface
   tab when the runs have finished.

   Until it has run, you can go back to the part's page, choose another setting and set it up
   again. Once it has runs, the choice stays; **Start over with another setting...** asks
   first, keeps the runs you have (they stay on record), and sets up a new experiment with the
   new choice, which Submit takes once it has run.
6. Once every part is completed, type your name and press **Submit...** to save a Logos
   submission (\*.lgs), and hand it in the way your instructor asks. Until then Submit is greyed,
   and pointing at it says which parts are left.

At any point, **Export...** on the assignment saves the whole assignment with your work so far.
Logos asks first whether you want a **PDF** (to hand in or print) or a **web page (HTML)**,
then where to save it, starting in the folder the `.lga` is in. The document has the title and
instructions, then each part:

- **A part whose document is a form to fill in** (the import found its fields and tables) reads
  as that form filled in, in the document's order: your name and the date, the setting you
  chose with its values, the variable you chose, your hypothesis and reasoning, the table of
  runs with each run's value of your variable at each value of the setting and their average,
  a grid of measures by value (Part B's three measures by 1, 5 and 20 foragers) and each
  answer under its question. Logos's charts and the other measures follow all the parts, as
  an appendix on a page of its own: each run's value of every measure that changed, and a chart of each.
- **Any other part** has its instructions, the setting you chose, your hypothesis and reasoning,
  the results (the summary and chart of each measure, or your snapshots with their pictures,
  ticks and notes), and each answer under its question.
- **The pictures of the view** a part asks for go where its document asks for them, else under its
  results: each named for its run and tick ("Run 3 at tick 500"), with the run's value and seed,
  the picture and the monitors. Pictures not taken yet say so.

A measure that is the same in every run is named with its value, not charted. Numbers are
rounded by their size: two decimals, one from 100, none from 1000 or when they are whole. A
question not answered yet says so, and a part not done is marked. Printed, each page has your
name and the title at the top and its number at the bottom. On Windows Logos writes the PDF
itself; elsewhere the print dialog opens, and its Save as PDF writes it. Submit also starts in
the `.lga`'s folder.

The submission holds the same whole-assignment page, a report of each part (HTML and Markdown,
with the charts), your notes and answers, and each part's newest complete runs with their seeds and records. It leaves the
model out: your instructor has it. A part with no finished runs is left out, and Submit says
which.

Settings the assignment locks are greyed on the Interface tab as well as in the experiment:
those the part last opened locks, as your choice makes it, or before you open a part, only
those every part locks at the same value. A locked slider, switch, chooser, or input shows the
value the part holds it at (Part B's food-value 16, regrow-rate 1.5, max-ticks 500), and the
model's world has that value, so pressing setup and go by hand runs the part's model, as its
experiment does. The model file keeps its own values, so the assignment's model is unchanged.
Changing one there asks first in the same way, and the submission and every report list it.

## For instructors: reading a submission

Open the assignment's model (the one you packaged, or the unpacked assignment), then
**File > Check a Logos submission (\*.lgs)...**. For each part it shows:

- the number of runs, and whether **every run came from the unmodified model**. Starting a
  part adds its experiment to the model file, so the check compares the model without its
  BehaviorSpace experiments: its code, interface, and info, as a SHA-256 the assignment records
  when it is made and each part's runs record when they start (a change of whitespace alone
  doesn't count). The experiments themselves are checked against the presets, as the
  deviations;
- the **deviations** from the assignment (unlocked settings and values outside the allowed
  range, with the assignment's value and the value used), or that nothing deviated;
- the **answers** to the questions with a key (in your own copy's presets): each part's question,
  the answer, the expected answer with its tolerance, and **In tolerance**, **Out of tolerance**
  (with how far off), **Matches** or **Doesn't match** for a text key, **To read** (no number, or several), or **No answer**. A line above the table
  says how many to check. Against the unpacked assignment, which has no key, it says so;
- for an assignment with the **assistant turned off**, that it was off, and whether any assistant
  chat about the student's copy was recorded (none, unless the student got round it);
- for an observation part, its **snapshots**, held to the part's locked settings. **Run 3 runs
  of each part again** runs each snapshot again from its seed and settings to its tick on the
  engine the student used, replaying what changed since setup, and compares the monitors as
  they were shown. A run that can't be repeated faithfully (a command typed in the Command
  Center, say, or a run not set up in Logos) says "changed during the run: not re-runnable"
  rather than reporting a mismatch. The check runs only your model's own code: a snapshot that
  used a button or monitor your model doesn't have, or holds other code or a setting the
  interface couldn't give, says "not run again" and why. The same holds for runs and pictures;
- for an experiment part with **pictures of the view**, each picture against the run it names: the
  run's recorded settings and seed must be the picture's ("not its run" otherwise). **Run 3 runs of
  each part again** also runs the first three pictures again from their seeds to their ticks, on
  the engine they were taken on, and compares the monitors as they were shown;
- **the assignment with the answers**: the student's whole assignment as Export makes it, shown on
  the check page itself, with **Save as PDF...** and **Show the file**. It is for reading; the
  check works from the runs and records, not this page;
- the **reports** (each part's own, with every run's seed), unpacked into a folder beside the
  submission; choosing one shows it on the page in place of the assignment.

**Run 3 runs of each part again** takes each part's first, middle and last run, runs each
again from its recorded settings and seed in a copy of the open model (in a temporary folder),
and shows a table per part: which runs were taken, what each varied, and each measure by name
(the document's words where it has them) with the submitted value, rounded, and the new one
after an arrow where it differs. The same engine gives the same
numbers, so edited numbers show; a different engine (NetLogo against Logos's own) may differ in
the last digits.

The check is tamper-evident, not tamper-proof: files can be edited by hand, and a student who
also changed the seeds and the hashes would have to make numbers the model really gives.

## Where things are kept

| What | Where |
| :--- | :--- |
| The experiment (values, runs, stop, metrics) | The model's BehaviorSpace experiments, in the `.nlogox` |
| Notes, presets, the preset an experiment came from, unlocks | `<model>.experiments.toml` beside the model |
| Answer keys | The presets' `keys` in your `<model>.experiments.toml`; left out of the \*.lga |
| Runs, their seeds and records, the assignment record | The results folder (`results/<experiment>-<time>/`) |
| Pictures of the view an experiment part asked for | `pictures.json` and `pictures/` in that results folder |
| Reports | Wherever you save them |
| An assignment: title, instructions, parts, the model's SHA-256 | `assignment.toml`, in the \*.lga and beside the unpacked model |
| Unlocks made on the Interface tab | `[assignment] unlocked` in `<model>.experiments.toml` |
| A submission: the student, the time, each part's runs | `submission.toml` in the \*.lgs |

Export to NetLogo carries the presets, notes and unlocks in the Logos block at the end of the
code, which NetLogo ignores and Logos restores.
