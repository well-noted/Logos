# Recording a run on the NetLogo engine

How "Record the run" works when the model runs on the Java bridge (NetLogo 7.0.4), and why
it is built this way. The native engine's recorder is `crates/logos-native-bridge/src/recorder.rs`;
the user-facing description is `docs/record-run.md`.

## The route

1. **The Java bridge takes the pictures.** At each `display` the model's code runs, at the end
   of a tick or command when `everyTicks` is given, and at the end of a run, it calls
   `HeadlessWorkspace.exportView()`: the image NetLogo's own `export-view` writes. It is the
   call the bridge already makes for the live view stream, so the picture is NetLogo's, not a
   copy of it.
2. **The frames go to a spool file, not over the pipe.** Each frame is written as a PNG
   (lossless) into one file the app names, prefixed by its length. The bridge answers
   `workspace.recordFramesStop` only after the file is closed, so the app never encodes a
   half-written spool, and no frame races the reply on the bridge's two channels (JSON
   replies and binary data frames go through different queues in the client).
3. **The app encodes with the native recorder's encoder.** `recorder::encode_spool` reads
   the spool and pushes each frame through `ViewRecorder` (the same GIF writer, MP4 writer,
   `scale`, `fps`, 600-frame cap, and 64 MiB limit), and returns the same `Summary`. There is
   one encoder; the Java side only writes PNGs with the JDK's `ImageIO`.

When frames are taken is decided on the Java side, by the rules `ViewRecorder` uses
(`tick_due`, `end_due`, the frame cap): the bridge must not render frames it would throw
away, because rendering at every tick of a long run costs time.

## Why not the alternatives

* **A second encoder in Java:** two encoders would make two file formats drift apart; ruled out.
* **Binary data frames to the app:** needs a new data-frame type in `logos-protocol` (every
  match on `DataFrame` changes), encoding on the dispatcher thread (stalls the live view), and
  a flush handshake at stop because replies and data frames are read on separate queues.
* **Raw RGBA in the spool:** 600 frames of a 429 x 429 view would be about 440 MB.

## What the recording must not change

`exportView()` reads the world: it draws no random number, runs no NetLogo code, and changes
no agent or variable. The display hook (`DisplayWorkspace`) already runs at every `display`
during a run; outside a run it is installed only while a command runs with a recording on.
Writing the spool happens on NetLogo's job thread while the model waits, so it only adds
time. The on/off proof compares `export-world` output (which holds every agent, global,
plot, the drawing, and the random number generator's state) and reporter results of runs with
and without a recording.

## Limits, stated where the user sees them

* View overlays (`; @view-overlay`) are drawn into native recordings only.
* The picture is NetLogo's headless `export-view`, with the fonts this computer has; a GIF
  has at most 256 colors a frame and an MP4 is compressed, on both engines.
* The command line (`logos record --engine netlogo`) takes the same route: it starts the Java
  bridge, records to a spool in the system's temporary folder and encodes it when the run
  ends.
* Experiment runs (BehaviorSpace) are not recorded on either engine.
