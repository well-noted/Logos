# Recording a run: `logos record`

`logos record` runs a model and writes its view as a GIF (or an MP4, when the file ends in
`.mp4`). It runs on the native engine by default, where the view is drawn as Logos draws it, or
on NetLogo with `--engine netlogo` (see [On NetLogo](#on-netlogo)). It is the command-line side
of the run recorder: the
same recorder the app and `workspace.recordStart` use (see `protocol/PROTOCOL.md`), with the same
view drawing, so a frame is made at every `display` the code runs, including those in the middle
of a procedure (a storm's streaks, say), and one more of the final state. A model whose `go`
calls no `display` gets a frame at every tick, so that it doesn't record as a single picture.

```
logos record MODEL OUT.gif|OUT.mp4 [--steps N] [--until REPORTER] [--seed S]
             [--set VAR=VALUE]... [--setup CMD] [--go CMD] [--every display|ticks=N]
             [--scale S] [--fps F] [--max-frames N] [--max-bytes N] [--report REPORTER]...
             [--engine native|netlogo]
```

* The run is `random-seed S`, then `set VAR VALUE` for each `--set`, then `setup` (or `--setup`),
  then `go` (or `--go`) repeated `--steps` times, or until `--until` reports true, whichever
  comes first. One of the two is needed.
* `--set` values are NetLogo code: `--set show-wind?=true`, `--set 'region="north"'`.
* Without `--every`, frames are taken at every `display` and at the end. When `go` calls no
  `display`, one is also taken after `setup` and at every tick (each `go`, for a model without
  ticks), as with `--every ticks=1`; a `display` in `setup` doesn't change that. A `go` that
  calls `display` even once is recorded at its `display`s and the end only.
* `--every display` takes frames at `display` and at the end only. `--every ticks=N` also takes
  a frame at the end of a `go` once N more ticks have passed.
* `--scale 0.5` makes the picture half as wide and high (whole blocks of pixels averaged).
  `--max-frames` (600) and `--max-bytes` (64 MiB) stop a recording that grows too long; the
  summary line says `truncated: frameCap` or `sizeLimit`. A GIF takes no more frames once it
  has reached the bytes. An MP4's size is known only once it is written, so frames are left off
  its end until it fits (the first is always kept).
* An MP4 is compressed by Windows' own H.264 encoder on Windows. On Linux and macOS Logos
  writes it uncompressed, about 1.5 bytes a pixel a frame: 64 MiB holds about 130 frames of a
  562x562 view. A GIF, or `--scale 0.5`, holds more.
* `--report R` prints the value of reporter R when the run ends.
* `--engine native` (the default) refuses a model the native engine can't run, with the reason;
  `--engine netlogo` records it on NetLogo 7.0.4, which `logos record` finds as `logos check`
  does (`LOGOS_NETLOGO_HOME`, and the bridge jar or `LOGOS_BRIDGE_JAR`). An existing output
  file is replaced.
* Recording never changes a run: it reads the world and draws no random number. The same seed
  gives the same numbers and the same next `random-float` with and without it
  (`crates/logos-cli/tests/record.rs`).

The last line printed is, for example:

```
recorded dust-76.gif (381 frames, 384x384, 37521.4 KiB, truncated: no) after 76 steps (completed) in 29.0 s (0.08 s a frame)
```

## Recording from the app

The Interface tab's run strip has a Record button (a circle, beside Step and Pause), and the
Run menu has Record the run… (F7). It records the open model's view, with the same recorder and
the same limits as `logos record`: 600 frames or 64 MiB, whichever comes first. It works on both
engines (see [On NetLogo](#on-netlogo) for the differences).

1. Open a model.
2. Press Record (or F7). Choose the format (GIF, or MP4 at 25 frames a second) and when to take
   a frame: at every `display` the code runs (at every tick when `go` calls none), or at the
   end of each tick. A `go` is Go, Step, or a button that advances the ticks.
3. Press Choose file and start…, and pick where to save. The save dialog starts in the model's
   folder, with a name such as `Fire-run.gif`. A name that doesn't end in `.gif` or `.mp4` gets
   the chosen format's ending.
4. The button turns red and shows "recording". Run the model as usual (setup, go, Step).
5. Press the button again (or F7) to stop. A message says where the file went, how many frames
   it holds and how big it is, and says so if a limit ended the recording early. Closing the
   model also ends and saves it.

Settings, Running models, Clicks in recordings can draw a fading ring where each click in the view was into the frames (`docs/mouse-input.md`). On the native engine the run's journal goes beside the file, as `<file>.run.json`: Run, Replay a recorded run... makes the run again from it, clicks included, and says whether it was exactly the same run (`docs/mouse-input.md`).

Starting a new recording while one is under way ends the first and saves it. Errors (a folder
that can't be written, say) are shown in the same message. As on the command line, recording
only reads the world and draws no random number, so the same seed gives the same numbers with
and without it.

## On NetLogo

A model that runs on NetLogo (the Java bridge) records the same way, in the app or with
`logos record --engine netlogo`, into the same kinds of file, with the same limits and the same
message or summary line at the end. Each frame is NetLogo's own
picture of the view, the one NetLogo's `export-view` writes, taken at the same moments: every
`display` (in a run or in a command such as `setup`), the end of each tick when you chose
"Every tick" (or when `go` calls no `display`, as above), and the end of a run. The pictures are handed to the native engine's GIF and MP4
writer, so the file is encoded the same way on both engines.

What differs:

* View overlays (`; @view-overlay`, docs/view-overlays.md) are drawn into native recordings
  only. The button's tooltip says so on a model that runs on NetLogo.
* The pictures are NetLogo's headless drawing, with the fonts this computer has for labels,
  as NetLogo's own `export-view` run headless makes them. A GIF holds at most 256 colors a
  frame and an MP4 is compressed, on either engine, so a frame of the file can differ in color
  from the PNG `export-view` writes; the PNG frames themselves are NetLogo's.
* Stopping a long recording takes a moment: the frames are written while the model runs and
  encoded when the recording ends.
* NetLogo 3D's models open only in NetLogo 3D, not in Logos, so there is no 3D view to record.

Recording on NetLogo also only reads the world: drawing a frame draws no random number and
runs no NetLogo code, so the same seed gives the same numbers, the same world, and the same
plots with and without it (`bridge/src/test/java/org/logos/bridge/RecordTest.java`, and
`crates/logos-cli/tests/record.rs` for `logos record --engine netlogo`). The design
is in `docs/record-run-netlogo-design.md`.

## Example: the Dust Bowl, October 1935 to April 1936

The real-place Dust Bowl model counts one tick per month; `go` is one month. Seed 1935, the
defaults, wind drawn, up to month 76 (April 1936):

```
logos record Dust-Bowl-real-place-native.nlogox dust-76.gif --engine native --seed 1935 --set show-wind?=true --steps 76 --report dust-days-this-month --report "count homesteads" --report "random-float 1"
```

In a shell that keeps quotes inside single quotes, add `--report 'count patches with [ land-use = "field" ]'` for the field patches (1156). The run reproduces NetLogo 7.0.4's numbers exactly: at month 70, 6 dust days, 75 families, 1156 field
patches, and next `random-float` 0.7723013824334888; at month 76, 15, 75, 1156, and 0.3445555335403564.
The GIF has about 5 frames a month (381 for 76 months, 37 MiB, and the wind-streak overlay
is drawn in them); `--scale 0.5` makes the pictures half as wide and high.
