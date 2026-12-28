# Mouse input and replaying a run with its clicks

## In the app

A model's 2D view takes the mouse as NetLogo's does. A press, a drag, and a release with the left
button go to the model's `mouse-down?`, `mouse-inside?`, `mouse-xcor` and `mouse-ycor`, so a
model that lights a fire or picks a house where you click works.

- **Right-click** (or press and hold on a touch screen, or Shift+F10 on the view) opens the view's
  menu, as in NetLogo:
  - Edit... and Select (the view widget);
  - Switch to 3D View;
  - inspect globals;
  - inspect patch X Y (the patch under the pointer);
  - one entry for each turtle under the pointer, named as NetLogo prints it (`house 13`), whose
    submenu inspects it in the Inspectors panel.

  NetLogo's Copy View, Export View..., and Copy Widget aren't in the menu: the app has no
  function for them yet.
- **A tap** on a touch screen is a click for the model. A hover card's Inspect button still
  inspects its turtle.
- **The keyboard:**
  - the arrow keys choose a patch;
  - Space presses the mouse there (held while the key is);
  - Enter inspects it;
  - Shift+F10 (or the Menu key) opens the menu there.

The rules are NetLogo's (its dictionary):

- `mouse-down?` is true while the button is held with the pointer over the view, and false
  outside it.
- `mouse-inside?` says whether the pointer is over the view.
- `mouse-xcor` and `mouse-ycor` are turtle coordinates, not rounded. Outside the view they keep
  the last place inside.
- A point on the picture's top or right edge counts as outside, so `patch mouse-xcor mouse-ycor`
  is always a patch of the world.

On the NetLogo engine, and anywhere without a view (`logos run`, experiments, BehaviorSpace, the
comparisons with NetLogo), the four report false, false, 0, and 0, as headless NetLogo does. Equality
with headless NetLogo is unchanged.

## Replaying a run

Run, **Replay the run** makes the run since the last setup again, in the same view, with the same
buttons, commands, slider changes, and clicks. At the end a message says whether it was exactly the
same run: the same commands and iterations, the same mouse reads, and the same world, compared by its
hash.

Recording the view (Record the run..., `docs/record-run.md`) also writes the run's journal beside the
picture file, as `<file>.run.json`. Run, **Replay a recorded run...** opens such a file and replays
it on the same model. It refuses a model whose code has changed since.

## Clicks in recordings

Settings, Running models, **Clicks in recordings** chooses how the clicks look in the GIF or MP4
the Record button makes:

- **Invisible** (the default): the frames are the view as it was.
- **Pulse where each click was**: each press in the view starts a ring at the click point that
  spreads and fades over the next frames (about 0.8 seconds of the recording, and at least three
  frames), light with a dark edge so it shows on any patch color.

The ring is drawn only into the recorded frames, by the recorder
(`crates/logos-native-bridge/src/click_pulse.rs`), from the presses the app gave the view's mouse.
It is not drawn over the live view, and the model never sees it: a run gives the same numbers with
either setting. A press shows in the first frame taken after it. Only the native engine's view takes
clicks, so on NetLogo the setting does nothing.

## How a replay is exact

The engine counts the reads of the four primitives. When a read sees a state that differs from the
one the previous read saw, it keeps the change with the read's number (`src/mouse.rs` in
`logos-engine-native`). A replay gives read *k* the state the journal had at read *k*. Everything a
model does before a read is fixed by its seed and inputs, so the replay makes the same reads in the
same order and sees the same values.

That holds however long a `while [ mouse-down? ] [ ]` loop spun or however quickly the user clicked.
Neither the clock nor the ticks are used. A change no read saw changed nothing, and isn't kept.

Three rules keep the read numbers the same:

- A read keeps an `ask` sequential in parallel mode.
- Reads made to look at the world aren't counted: monitors, inspectors, hover cards, and reporters
  run at a `display`.
- The bridge journals the rest of the run in the model's own terms (`workspace.journal`,
  `protocol/PROTOCOL.md`):
  - the interface's globals at setup;
  - each command;
  - each run of a button, as the number of iterations it made, split where a command came between
    two of them.

What the journal can't make again it notes, and the replay then says it wasn't the same run:

- code halted part way through an iteration;
- code changed during the run.

Answers to `user-input` and the other `user-*` questions aren't in the journal yet. A run that asked
one is compared at the end like any other. A model that reads the clock (`timer`, `every`,
`date-and-time`) can differ on a replay, as it can on any run made again.
