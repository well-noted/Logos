# View overlays

A view overlay is a layer Logos draws over NetLogo's view from the model's own patch values:
wind as moving streaks, or dust as a translucent heat map. NetLogo's renderer draws patches,
turtles, and links once per frame the model asks for, so a field that changes once a tick can
only change once a tick there, and a vector field can only be drawn as turtles or patch colors.
When one tick is a month, wind drawn that way is a still picture that changes twelve times a
year. An overlay draws the same field at the screen's frame rate: the field changes when the
model changes it, and the particles that show it keep moving between ticks.

## Declaring an overlay

A model declares an overlay with a comment in its code, on a line of its own:

```
; @view-overlay wind vector wind-x wind-y color=white show=show-wind?
; @view-overlay gust heading wind-dir wind-speed
; @view-overlay dust scalar dust-in-air max=1 color=#c8a165
```

The words are: the overlay's name (used in messages about it), its kind, the patch
values it reads, then options as `name=value`. Each value is a patch variable or a patch
reporter without inputs, so a model can show a field it computes without storing it. Plain
NetLogo reads the line as a comment, so the model runs there unchanged. The directive belongs
to the model, not to `logos.toml`, because it names the model's own variables and has to move
with the model when it is copied or saved elsewhere, as the `@logos:section` markers do.

Kinds:
- **vector** `<x> <y>`: the field's east and north parts, in patches per tick or any unit.
- **heading** `<heading> <speed>`: a NetLogo heading (0 is north, 90 east) the field points
  toward, and its size. The host turns it into the two parts.
- **scalar** `<value>`: one number per patch, meant to be drawn as a heat map. It is declared and sampled, but
  nothing draws it yet.

Options (all optional):
- `color`: a CSS color for the streaks or the heat map's high end (white for vectors).
- `max`: the size drawn as full speed or full color. Without it, the largest in the field at
  each sample, so the field's shape shows but not how strong it is against other months. A
  model that wants months compared gives `max`.
- `min`: the scalar value drawn transparent (0).
- `speed`: how far a streak moves in a second at `max`, in patches (6).
- `particles`: streaks per patch (0.5, at most 4000 in all).
- `opacity`: the heat map's opacity at `max` (0.6).
- `show`: a reporter without inputs, sampled with the overlay; the overlay is drawn only while
  it reports true. Without it the overlay is always drawn. It can be a switch's variable, so
  the model's interface turns the overlay on and off (the view has no toggle of its own), or a reporter of the model's state, so the overlay shows only
  while something happens in the world (see "Showing an overlay only during an event"). A
  global the model hasn't set yet is 0 in NetLogo, as before setup; that counts as false. Any
  other value that isn't true or false is reported in the corner of the view.

A line Logos can't read (an unknown kind, too few values) is skipped, and so is an overlay whose
values or `show` can't be read; a note in the corner of the view says why. The note appears only
when something is wrong.

## Showing an overlay only during an event

`show` is asked with every sample, and during a run a sample is taken at each `display` inside
`go` as well as after each iteration. So a model whose tick is long (a month, say) can show an
overlay for just the part of the tick an event takes, as long as it draws the event with
`display`, as it would for NetLogo's own view.

Dust-Bowl's month with dust storms is one `go`. Inside it the storm's dust clouds are turtles
that fly downwind, with a `display` at each step, and die when the storm is over. Its overlay is

```
; @view-overlay dust vector wind-x wind-y max=2 speed=9 particles=1.5 color=#c8a165 show=dust-wind?

to-report dust-wind?
  report show-wind? and any? dust-clouds
end
```

and the procedure that blows the dust sets the storm's wind into `wind-x` and `wind-y` before its
first `display`. The streaks then come with the storm's first `display`, follow the storm's
wind, and fade when the first sample after the storm reports false. A reporter over the whole
tick, such as `dust-days-this-month > 0`, is true for every sample of a month with any storm,
and in the 1930s that is three months in four (every month from 1934 on), so the dust would
seem to blow all the time.

What this needs from the model:
- the event is drawn with `display` while a forever button or the run strip's Step runs `go`.
  A once-button's commands are sent as one command, which shows the world only when it is done,
  so an event inside it isn't seen;
- the reporter is true between the event's first and last `display`, and false again by the end
  of the iteration;
- the patch values hold the event's field by its first `display`.

When `show` turns false the streaks fade out in a third of a second rather than vanishing, in
both views. They fade even when the model has just stopped.

## The stream

The agent state the host streams carries each patch's color, not its variables, and adding
variables to it would change both bridges (NetLogo's and the native engine's). Instead the host
samples the overlays itself with `workspace.observe`, which both bridges already run between two
iterations during a run, on a copy of the random number generator, so sampling never changes
the run's results. For each value it asks

```
map [ p -> [ <value> ] of p ] sort patches
```

which lists the patches row by row from the top left, the order of the agent state's patch
colors. A heading overlay asks for `(<speed>) * sin (<heading>)` and `(<speed>) * cos (<heading>)`.

The host samples when an agent-state frame arrives (during a run, and once after each command)
and when a run's view frame does, one sample at a time and at most ten a second. During a run
a sample waits for the iteration to end or for the next `display` inside it (PROTOCOL.md,
`workspace.run`, "`display` inside an iteration"), so a model whose ticks take longer than a
tenth of a second is sampled every tick, and one that draws with `display` is sampled while it
draws. Both engines send a frame at each `display` of a run, paced as NetLogo's window paces
its redraws, so the view shows what the model draws there too (a storm's dust clouds). Dust-Bowl's 33 by 33 world samples
in about 8 ms in a debug build; a 400 by 400 world's `sort patches` takes longer, which a fast
model would feel. The values go to the view as a binary message of their own
(kind 3, beside the view frame's 1 and the agent state's 2): the usual 32-byte header; the
world's min and max pxcor and pycor (4 × i32); the length of a JSON description and the number
of columns (2 × u32); the description (UTF-8, padded to 4 bytes); then one f32 column per
value, a value per patch. The description lists each overlay's name, kind, options, an error
when its reporter failed, and whether it is shown (its `show` reporter, asked after the
columns). A value that isn't a number (a patch without wind) is NaN.

## Drawing

Each view (the Interface tab's and the pop-out) has a second canvas over NetLogo's frame, the
same size, transparent, and not taking the mouse, so clicks still inspect agents. On each
animation frame it:
- fades what it drew before a little (a translucent erase over the whole canvas), so streaks
  leave short trails;
- moves each particle by the field at its place, read between the four nearest patch centers,
  at `speed` patches a second times its size over `max`;
- draws each move as a short line, brighter where the field is stronger;
- starts a particle again at a random place when it is old, leaves the world, or stands where
  the field is zero or not a number.

When a new sample comes, the field blends from the old one to the new one over the time since
the sample before (at most a third of a second), so a new month's wind turns the streaks rather
than jumping them, and quick ticks aren't drawn late. The particles move only as the model does:
while it runs they move on every animation frame, from the moment it starts; when it stops they
hold still at once, and the run's last samples (up to half a second after it stops) don't move
them; while it is stopped, a sample whose ticks advanced (go once) moves them for 0.8 seconds,
and one that didn't (setup, a command) shows the new field as a still picture of short streaks.

The cost per frame is one erase of the canvas and one path of a few hundred to a few thousand
short lines, well under a millisecond at 60 frames a second; the field is read from typed
arrays without copying. Animation stops when the view isn't on screen (the browser doesn't run
animation frames for it). With the system's reduced-motion setting, the overlay draws still
arrows on a grid instead of moving streaks.

Scalar overlays are not drawn yet: the host samples them, but the views draw only vector and
heading overlays. The design is an image the size of the world (a pixel per patch, colored from
transparent at `min` to `color` at `opacity` at `max`), scaled over the view smoothly and blending
between samples the same way.

## The 3D view

The Landscape tab draws the same vector overlays over its terrain: each particle as a short
ribbon lying a little above the ground (a quarter of a patch, more on a large world), clear at
its tail and as bright as the field is strong at its head, hidden behind the hills in front of
it. The particles are the 2D view's: `OverlayMotion` in `overlays.ts` holds them and decides
when they move, fade or hold still, from the same samples, and both views draw from it. So
`show`, `max`, `speed`, `particles`, and `color` mean the same in both, and an overlay is on in
one exactly when it is on in the other. What differs is the drawing: the canvas keeps what it
drew and fades it, which leaves trails; the 3D view draws each particle's last 0.3 seconds of
travel as its streak, every frame. The terrain itself follows the ticks, so a storm's turtles
flying within a tick are seen in the 2D view only. With reduced motion the 3D view draws still
streaks.

## Recording and NetLogo

Overlays are the app's drawing, not the engine's. `vid:record-view` records the view as the
engine renders it, NetLogo's or the native engine's, so `vid` recordings and `export-view`
images don't show overlays. A screen recording of the app does, and so does the run recorder's
GIF or MP4 (see "In a recording" below). Drawing overlays into `vid`
recordings would need the app to draw each recorded frame, which `vid` (run inside the engine,
often faster than the screen) can't wait for.

In NetLogo the directive is a comment and nothing is drawn. A model that should show its wind
there too draws it with turtles or patch colors as before (Dust-Bowl's vane and dust clouds);
the overlay adds the moving picture in Logos. A `show` reporter is an ordinary reporter of the
model's, so the model compiles and runs in NetLogo unchanged.

## Not covered: overlays in exported images and `vid` recordings

The run recorder ("In a recording" below) draws vector and heading overlays into its own GIF and MP4
frames. Overlays are not drawn into `vid` recordings or into `export-view` images.

## In a recording

The run recorder (`workspace.recordStart`, PROTOCOL.md) draws vector and heading overlays into
its GIF and MP4 frames, in Rust (`crates/logos-native-bridge/src/overlay_draw.rs`), so a
recording shows the streaks the view shows. At each frame the overlay's patch values and its
`show` reporter are sampled (with the random numbers left as they were); the overlay is drawn
only while `show` reports true, and not at all otherwise.

It is the same picture as the view's in what is drawn: the field read between the four nearest
patch centers, particles of 1 to 3 seconds that move `speed * field / max` patches a second and
start again when they leave the world or sit in no wind, and streaks of the overlay's `color`
in four strengths (alpha 0.3 to 1) with round ends. It differs where the view uses the wall
clock, which a recording must not (the same run is the same file, byte for byte):

- the particles move by the recording's time: each frame moves them `1 / fps` seconds on,
  whatever the time between the model's displays was;
- the view lets the canvas fade what was drawn a second ago; a frame draws each particle's last
  0.3 seconds of travel in three pieces, fainter the older (alpha 0.79, 0.50, 0.32 of the
  strength's), which is about the tail the canvas shows;
- the particles' places come from a generator of the recorder's own, seeded by the overlay's name;
- a new sample takes the place of the old at once (the view blends over a third of a second at
  most), and an overlay whose `show` turns false is gone from the next frame (the view fades it
  out in a third of a second);
- scalar overlays (heat maps) are not drawn in recordings yet.
