//! The run recorder: records a run's view
//! as a GIF, or as an MP4 when the path ends in `.mp4`, with the view as Logos draws it,
//! including the frames `display` makes in the middle of a procedure.
//!
//! # Interface
//!
//! * [`RecordSpec`] says what to record; [`ViewRecorder::new`] opens it (nothing is written
//!   until the first frame, which gives the size).
//! * A [`Shared`] recorder is what the hooks hold: `Arc<Mutex<Option<ViewRecorder>>>`, `None`
//!   when recording is off, so off costs one `lock` and `is_none()` at a `display` and
//!   nothing anywhere else.
//! * The frame sources: [`ViewRecorder::at_display`] (every `display` is a frame, however
//!   close together: the recorder is not a stream and has no `maxFps`),
//!   [`ViewRecorder::at_tick`] (the end of a tick or command, for [`Every::Ticks`] and
//!   [`Every::Auto`]) and [`ViewRecorder::at_end`] (the final state of a run).
//! * [`attach`] gives a [`Model`] without a workspace (the command line) the display hook;
//!   a [`crate::workspace`] does the same itself and answers `workspace.recordStart` and
//!   `workspace.recordStop` (PROTOCOL.md).
//! * [`ViewRecorder::finish`] writes the trailer and says what happened ([`Summary`]), among
//!   it `truncated` and `size_warning`.
//!
//! # What drawing a frame touches
//!
//! Nothing the model can see. The picture is made as `export-view` makes it: the drawing
//! layer, and what turtles drew since it was last folded in (`world.pending_drawing()`, which
//! stays where it is) drawn over it, and the view rendered from the world, read only. No random
//! number is drawn, no agent is reordered, and the world's drawing is never taken: the
//! recorder keeps its own copy of the layer with the pending events drawn so far, and starts
//! it again when the world's drawing was taken by someone else (`World::drawing_epoch`).
//!
//! The frame is encoded on the model's thread, so the pixels move once, from the renderer to
//! the encoder.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use logos_engine_native::eval::{AtDisplay, Perspective};
use logos_engine_native::{Model, MouseInput, World};
use tiny_skia::Pixmap;

use crate::click_pulse::ClickPulses;
use crate::gif_out::{GifError, GifOptions, GifRecorder, PushStatus, Truncation};
use crate::overlay_draw::{Bounds, Painter, Report};
use crate::render::Renderer;

/// The recorder the hooks hold: `None` while nothing is recording.
pub type Shared = Arc<Mutex<Option<ViewRecorder>>>;

/// When a frame is taken, besides at `display`'s calls it always takes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Every {
    /// Only at `display` (and the final state of a run).
    Display,
    /// Also at the end of a tick or command once this many ticks (or, with no tick counter,
    /// iterations) have passed since the last such frame.
    Ticks(f64),
    /// As [`Every::Display`] for a model whose `go` calls `display`, else as
    /// [`Every::Ticks`] with 1: such a model would otherwise leave only its final state. A
    /// `go` is an iteration of a run, or a command during which the tick counter went up (a
    /// "go once" button); `setup`'s `display`s don't count. Which it is shows only as the
    /// model runs, so the tick frames are held, compressed, until a `go` calls `display`
    /// (they are thrown away) or the recording ends (they are written).
    Auto,
}

/// What to record.
#[derive(Debug, Clone)]
pub struct RecordSpec {
    /// The file: `.gif`, or `.mp4` (uncompressed H.264 or Windows' encoder, at 25 frames a
    /// second whatever [`RecordSpec::fps`] says).
    pub path: PathBuf,
    pub every: Every,
    /// Frames before the rest are dropped (the GIF writer's default, 600).
    pub max_frames: usize,
    /// The picture's size relative to the view, up to 1: 0.5 is half as wide and high
    /// (whole blocks of pixels averaged: the factor is `round(1 / scale)`).
    pub scale: f64,
    /// Frames a second when played back.
    pub fps: f64,
    /// The file stops at this many bytes (64 MiB when `None`): a GIF takes no more frames
    /// once it has reached them; an MP4, whose size is known only when it is written, is cut
    /// after the last frame that fits.
    pub max_bytes: Option<u64>,
}

impl RecordSpec {
    pub fn new(path: impl Into<PathBuf>) -> RecordSpec {
        RecordSpec {
            path: path.into(),
            every: Every::Display,
            max_frames: GifOptions::default().max_frames,
            scale: 1.0,
            fps: 10.0,
            max_bytes: None,
        }
    }

    fn downscale(&self) -> u32 {
        if self.scale.is_finite() && self.scale > 0.0 && self.scale < 1.0 {
            ((1.0 / self.scale).round() as u32).max(1)
        } else {
            1
        }
    }

    fn is_mp4(&self) -> bool {
        self.path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
    }
}

/// The slowest and fastest playback a recording is made for, in frames a second.
pub const MIN_FPS: f64 = 0.01;
pub const MAX_FPS: f64 = 100.0;

/// A guard of a mutex whose holder panicked is as good as any: nothing here keeps a state a
/// panic could leave half made.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Locks the recorder the hooks share. A recorder whose mutex was poisoned (a panic while a
/// frame was drawn) is taken out, so the run goes on without it.
pub fn lock_recorder<'a>(
    shared: &'a Shared,
    on: &std::sync::atomic::AtomicBool,
) -> MutexGuard<'a, Option<ViewRecorder>> {
    match shared.lock() {
        Ok(g) => g,
        Err(poisoned) => {
            let mut g = poisoned.into_inner();
            *g = None;
            on.store(false, std::sync::atomic::Ordering::Relaxed);
            g
        }
    }
}

/// What a recording came to.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub path: PathBuf,
    /// Frames accepted (a GIF merges identical neighbors into one frame written).
    pub frames: usize,
    pub frames_written: usize,
    /// Frames pushed after a limit was reached.
    pub frames_dropped: usize,
    /// Frames left out because the view's size changed after the first one.
    pub frames_skipped_resized: usize,
    pub width: u32,
    pub height: u32,
    /// Bytes of the file (a GIF's; an MP4's once saved).
    pub bytes: u64,
    /// A limit stopped the recording: the frame cap or the size limit.
    pub truncated: Option<Truncation>,
    /// The file passed the size at which the writer warns (16 MiB for a GIF).
    pub size_warning: bool,
    /// Says what wrote an MP4; `None` for a GIF.
    pub writer: Option<String>,
}

struct Cache {
    epoch: u64,
    seen: usize,
    layer: Option<Pixmap>,
}

enum Sink {
    Gif(Box<GifRecorder<Box<dyn Write + Send>>>),
    #[cfg(feature = "video")]
    Mp4(logos_video::Recording, usize),
}

/// A frame [`Every::Auto`] holds, as a PNG; `tick` frames are thrown away when the model
/// turns out to show its own.
struct HeldFrame {
    png: Vec<u8>,
    tick: bool,
}

/// What [`Every::Auto`] holds, in the order the frames came.
#[derive(Default)]
struct Held {
    frames: Vec<HeldFrame>,
    /// Frames here that are not tick frames.
    kept: usize,
    /// Tick frames not drawn because the frame cap was reached.
    over: usize,
}

/// Why a frame is taken.
#[derive(Clone, Copy, PartialEq)]
enum Source {
    Display,
    Tick,
    End,
}

/// A recording under way.
pub struct ViewRecorder {
    spec: RecordSpec,
    /// What draws the view; `None` for a recorder whose frames come drawn
    /// ([`ViewRecorder::for_frames`]).
    renderer: Option<Arc<Renderer>>,
    drawing: Arc<Mutex<Option<Pixmap>>>,
    sink: Option<Sink>,
    /// The size of the view's frames, from the first.
    size: Option<(u32, u32)>,
    /// Hundredths of a second not yet given to a frame's delay.
    carry: f64,
    /// For [`Every::Auto`]: whether a `display` came since the last end of a tick or command,
    /// whether a `go` has called it (no more tick frames), and the tick counter then.
    displayed: bool,
    shows: bool,
    ticks_seen: Option<f64>,
    /// The frames from the first tick frame of [`Every::Auto`] on, while `shows` is false.
    held: Option<Held>,
    /// The progress at the last tick frame.
    last_progress: Option<f64>,
    /// How many ends of ticks and commands ([`ViewRecorder::at_tick`]) there have been, and
    /// at which the last frame was taken when that was a tick or final frame.
    calls: u64,
    last_tick_frame: Option<u64>,
    /// The drawing as the recorder has it: the shared layer when the world's drawing was last
    /// taken, with the first `seen` of the events kept since drawn into it. The world's
    /// drawing is never taken from here.
    cache: Option<Cache>,
    resized: usize,
    dropped: usize,
    /// Where a GIF goes instead of the file at the path (tests).
    writer: Option<Box<dyn Write + Send>>,
    /// Encoding a frame panicked: the sink is not to be used or finished again.
    broken: bool,
    /// The model's view overlays, drawn into each frame ([`crate::overlay_draw`]).
    overlay: Option<Painter>,
    /// Rings where the view was clicked, drawn into each frame ([`crate::click_pulse`]).
    pulses: Option<ClickPulses>,
    error: Option<String>,
}

impl ViewRecorder {
    /// Starts a recording of the view `renderer` draws, with `drawing` as the drawing layer
    /// the host keeps. Fails when the path can't be made or an MP4 can't be written by this
    /// build.
    pub fn new(
        spec: RecordSpec,
        renderer: Arc<Renderer>,
        drawing: Arc<Mutex<Option<Pixmap>>>,
    ) -> Result<ViewRecorder, String> {
        Self::open_spec(spec, Some(renderer), drawing)
    }

    /// Starts a recording of frames drawn elsewhere, given to [`ViewRecorder::push_rgba`]: the
    /// Java bridge's, which are NetLogo's own `export-view` ([`encode_spool`]). The same checks,
    /// encoders and limits as [`ViewRecorder::new`].
    pub fn for_frames(spec: RecordSpec) -> Result<ViewRecorder, String> {
        Self::open_spec(spec, None, Arc::default())
    }

    fn open_spec(
        spec: RecordSpec,
        renderer: Option<Arc<Renderer>>,
        drawing: Arc<Mutex<Option<Pixmap>>>,
    ) -> Result<ViewRecorder, String> {
        if !spec.is_mp4()
            && !spec
                .path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("gif"))
        {
            return Err("the file's name must end in .gif or .mp4".into());
        }
        if !spec.fps.is_finite() || !(MIN_FPS..=MAX_FPS).contains(&spec.fps) {
            return Err(format!(
                "the frame rate must be from {MIN_FPS} to {MAX_FPS} a second"
            ));
        }
        if spec.max_bytes == Some(0) {
            return Err("the most bytes must be more than 0".into());
        }
        if !spec.scale.is_finite() || spec.scale <= 0.0 || spec.scale > 1.0 {
            return Err("the scale must be more than 0 and at most 1".into());
        }
        if spec.max_frames == 0 {
            return Err("the most frames must be at least 1".into());
        }
        if let Every::Ticks(n) = spec.every
            && (!n.is_finite() || n <= 0.0)
        {
            return Err("the ticks between frames must be more than 0".into());
        }
        #[cfg(not(feature = "video"))]
        if spec.is_mp4() {
            return Err("this build can't write MP4 files; use a .gif path".into());
        }
        if let Some(dir) = spec.path.parent().filter(|d| !d.as_os_str().is_empty())
            && !dir.is_dir()
        {
            return Err(format!("the folder {} doesn't exist", dir.display()));
        }
        Ok(ViewRecorder {
            spec,
            renderer,
            drawing,
            sink: None,
            size: None,
            carry: 0.0,
            displayed: false,
            shows: false,
            ticks_seen: None,
            held: None,
            last_progress: None,
            calls: 0,
            last_tick_frame: None,
            cache: None,
            resized: 0,
            dropped: 0,
            writer: None,
            broken: false,
            overlay: None,
            pulses: None,
            error: None,
        })
    }

    /// Writes a GIF to `writer` in place of the file at the path (for tests of what happens
    /// when writing fails).
    #[doc(hidden)]
    pub fn with_writer(mut self, writer: Box<dyn Write + Send>) -> ViewRecorder {
        self.writer = Some(writer);
        self
    }

    /// Something may have changed since the last end of a tick without one (a run that ended
    /// in an error part way through its iteration): the end of the run takes its state.
    pub fn mark_changed(&mut self) {
        self.calls += 1;
        if std::mem::take(&mut self.displayed) {
            self.model_shows();
        }
    }

    /// A `go` called `display`: under [`Every::Auto`] the tick frames held are thrown away,
    /// and no more are taken.
    fn model_shows(&mut self) {
        if self.spec.every == Every::Auto && !self.shows {
            self.shows = true;
            self.release(false);
        }
    }

    /// Draws the view overlays the model's `code` declares (`; @view-overlay ...`) into each
    /// frame, as the app's view draws them (docs/view-overlays.md). Before a frame the host
    /// calls [`ViewRecorder::sample_overlay`]; a model with no overlay costs nothing.
    pub fn with_overlay(mut self, code: &str) -> ViewRecorder {
        self.overlay = Painter::new(code);
        self
    }

    /// Draws a ring that grows and fades where each click in the view was, from the presses
    /// the host gives `mouse` from now on. The model never sees the rings.
    pub fn with_click_pulses(mut self, mouse: Arc<MouseInput>) -> ViewRecorder {
        self.pulses = Some(ClickPulses::new(mouse));
        self
    }

    /// Whether the frame sources need [`ViewRecorder::sample_overlay`] first.
    pub fn wants_overlay(&self) -> bool {
        self.overlay.is_some() && self.error.is_none()
    }

    /// Samples the overlays' patch values and `show` reporters with `report`, which must
    /// leave the random numbers as they were (`AtDisplay::report`, `observe`); the next frame
    /// draws them.
    pub fn sample_overlay(&mut self, bounds: Bounds, report: &mut Report) {
        if let Some(p) = self.overlay.as_mut() {
            p.sample(bounds, report);
        }
    }

    /// The bounds of `world`'s patches, for [`ViewRecorder::sample_overlay`].
    pub fn bounds_of(world: &World) -> Bounds {
        let t = world.topology();
        Bounds {
            min_pxcor: t.min_pxcor,
            max_pxcor: t.max_pxcor,
            min_pycor: t.min_pycor,
            max_pycor: t.max_pycor,
        }
    }

    pub fn path(&self) -> &Path {
        &self.spec.path
    }

    pub fn every(&self) -> Every {
        self.spec.every
    }

    /// The first error that stopped the recording, if any (the run goes on).
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Frames taken so far.
    pub fn frames(&self) -> usize {
        self.encoded() + self.held.as_ref().map_or(0, |h| h.frames.len())
    }

    fn encoded(&self) -> usize {
        match &self.sink {
            Some(Sink::Gif(g)) => g.frames_accepted(),
            #[cfg(feature = "video")]
            Some(Sink::Mp4(_, n)) => *n,
            None => 0,
        }
    }

    /// A `display` in the model's code: a frame, always, as the view is now.
    pub fn at_display(&mut self, world: &World, perspective: Perspective) {
        self.displayed = true;
        self.frame(world, perspective, Source::Display);
    }

    /// The end of a tick or command, with how far the run has got (ticks, else iterations)
    /// and whether it was an iteration of a run: a frame for [`Every::Ticks`] and
    /// [`Every::Auto`] when enough has passed.
    pub fn at_tick(
        &mut self,
        world: &World,
        perspective: Perspective,
        progress: Option<f64>,
        iteration: bool,
    ) {
        self.calls += 1;
        let ticks = world.ticks();
        let went_up = matches!((self.ticks_seen, ticks), (Some(a), Some(b)) if b > a);
        self.ticks_seen = ticks;
        if std::mem::take(&mut self.displayed) && (iteration || went_up) {
            self.model_shows();
        }
        if self.tick_due(progress) {
            self.last_progress = progress;
            self.frame(world, perspective, Source::Tick);
        }
    }

    /// Whether [`ViewRecorder::at_tick`] with this progress takes a frame: enough has passed
    /// since the last tick frame, or the progress went back (after `setup`, or in a new run
    /// counting iterations).
    pub fn tick_due(&self, progress: Option<f64>) -> bool {
        let n = match self.spec.every {
            Every::Ticks(n) => n,
            Every::Auto if !self.shows => 1.0,
            _ => return false,
        };
        match (progress, self.last_progress) {
            (None, _) => false,
            (Some(_), None) => true,
            (Some(p), Some(last)) => p < last || p - last >= n,
        }
    }

    /// Whether [`ViewRecorder::at_end`] takes a frame: not when the last frame was taken at
    /// the end of the last tick or command (or of the run).
    pub fn end_due(&self) -> bool {
        self.last_tick_frame != Some(self.calls)
    }

    /// The end of a run: its final state, unless the last frame is that.
    pub fn at_end(&mut self, world: &World, perspective: Perspective) {
        if self.end_due() {
            self.frame(world, perspective, Source::End);
        }
    }

    /// How long a frame shows when the file plays: `1 / fps` for a GIF, and an MP4's fixed
    /// rate whatever `fps` says, so a click's ring lasts the same time in either file.
    fn seconds_a_frame_plays(&self) -> f64 {
        #[cfg(feature = "video")]
        if self.spec.is_mp4() {
            return 1.0 / f64::from(logos_video::mp4::FRAME_RATE);
        }
        1.0 / self.spec.fps
    }

    /// Draws the frame, and turns a panic in drawing into the end of the recording, so the
    /// run goes on as it would without one.
    fn frame(&mut self, world: &World, perspective: Perspective, source: Source) {
        if self.error.is_some() {
            return;
        }
        let Some(renderer) = self.renderer.clone() else {
            self.error = Some("this recording takes frames drawn elsewhere".into());
            return;
        };
        // Past a limit nothing more is drawn: the writer would drop the frame.
        let held_tick = source == Source::Tick && self.spec.every == Every::Auto;
        if let Some(h) = self.held.as_mut() {
            let waiting = if held_tick { h.frames.len() } else { h.kept };
            let full = match &self.sink {
                Some(Sink::Gif(g)) => g.frames_accepted() + waiting,
                #[cfg(feature = "video")]
                Some(Sink::Mp4(_, n)) => *n + waiting,
                None => waiting,
            } >= self.spec.max_frames;
            if full {
                if held_tick {
                    h.over += 1;
                } else {
                    self.dropped += 1;
                }
                return;
            }
        } else if self.limit_reached() {
            self.dropped += 1;
            return;
        }
        let drawn = catch_unwind(AssertUnwindSafe(|| {
            let (width, height, rgba) = self.draw(&renderer, world, perspective);
            let dt = 1.0 / self.spec.fps;
            let rgba = match self.overlay.as_mut() {
                Some(p) => p.paint(rgba, width, height, dt),
                None => rgba,
            };
            let shown_for = self.seconds_a_frame_plays();
            let rgba = match self.pulses.as_mut() {
                Some(p) => p.paint(rgba, width, height, Self::bounds_of(world), shown_for),
                None => rgba,
            };
            (width, height, rgba)
        }));
        match drawn {
            Ok((width, height, rgba)) => {
                self.last_tick_frame = (source != Source::Display).then_some(self.calls);
                if held_tick || self.held.is_some() {
                    self.hold(width, height, &rgba, held_tick);
                } else {
                    self.push_guarded(width, height, rgba);
                }
            }
            Err(_) => self.error = Some("drawing a frame failed".into()),
        }
    }

    /// Keeps a frame of [`Every::Auto`] until it is known which frames the file has.
    fn hold(&mut self, width: u32, height: u32, rgba: &[u8], tick: bool) {
        match rgba_png(width, height, rgba) {
            Ok(png) => {
                let held = self.held.get_or_insert_default();
                held.kept += usize::from(!tick);
                held.frames.push(HeldFrame { png, tick });
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Encodes the frames held, in order, with the tick frames or without them.
    fn release(&mut self, ticks: bool) {
        let Some(held) = self.held.take() else {
            return;
        };
        if ticks {
            self.dropped += held.over;
        }
        // An error from before doesn't keep the frames taken before it out of the file.
        let earlier = self.error.take();
        for f in held.frames {
            if f.tick && !ticks {
                continue;
            }
            match png_rgba(&f.png) {
                Some((width, height, rgba)) => self.push_guarded(width, height, rgba),
                None => self.error = Some("a frame held back can't be read".into()),
            }
            if self.error.is_some() {
                break;
            }
        }
        self.error = earlier.or_else(|| self.error.take());
    }

    /// The view as `export-view` draws it: the drawing layer with what was drawn since it
    /// was last folded (`pending_drawing`, which stays where it is) drawn over it. What the
    /// recorder drew of the pending events before is kept, until the world's drawing is
    /// taken by whoever takes it.
    fn draw(
        &mut self,
        renderer: &Renderer,
        world: &World,
        perspective: Perspective,
    ) -> (u32, u32, Vec<u8>) {
        let epoch = world.drawing_epoch();
        let pending = world.pending_drawing();
        if self
            .cache
            .as_ref()
            .is_none_or(|c| c.epoch != epoch || c.seen > pending.len())
        {
            self.cache = Some(Cache {
                epoch,
                seen: 0,
                layer: lock(&self.drawing).clone(),
            });
        }
        let cache = self.cache.as_mut().unwrap();
        if pending.len() > cache.seen {
            renderer.draw_into(&mut cache.layer, world, pending[cache.seen..].to_vec());
            cache.seen = pending.len();
        }
        renderer.render(world, cache.layer.as_ref(), perspective)
    }

    /// A frame drawn elsewhere, as RGBA bytes row by row from the top left: encoded as a
    /// drawn one is, with the same limits (a frame past one is counted as dropped).
    pub fn push_rgba(&mut self, width: u32, height: u32, rgba: Vec<u8>) {
        if self.error.is_some() {
            return;
        }
        if rgba.len() != width as usize * height as usize * 4 {
            self.error = Some("a frame's size doesn't match its pixels".into());
            return;
        }
        if self.limit_reached() {
            self.dropped += 1;
            return;
        }
        self.push_guarded(width, height, rgba);
    }

    /// Counts frames that were never drawn because a limit was reached before them (the Java
    /// bridge stops drawing at the frame cap): the summary says the recording was truncated.
    pub fn count_dropped(&mut self, frames: usize) {
        self.dropped += frames;
    }

    /// Encodes a frame; an error or a panic ends the recording (the run goes on as it would
    /// without one), and after a panic the sink is not touched again.
    fn push_guarded(&mut self, width: u32, height: u32, rgba: Vec<u8>) {
        match catch_unwind(AssertUnwindSafe(|| self.push(width, height, rgba))) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => self.error = Some(e),
            Err(_) => {
                self.broken = true;
                self.error = Some("encoding a frame failed".into());
            }
        }
    }

    fn limit_reached(&self) -> bool {
        match &self.sink {
            Some(Sink::Gif(g)) => {
                g.truncated().is_some() || g.frames_accepted() >= self.spec.max_frames
            }
            #[cfg(feature = "video")]
            Some(Sink::Mp4(_, n)) => *n >= self.spec.max_frames,
            None => false,
        }
    }

    fn delay(&mut self) -> u16 {
        let each = 100.0 / self.spec.fps;
        self.carry += each;
        let cs = (self.carry.floor() as u32).clamp(1, u32::from(u16::MAX));
        self.carry = (self.carry - f64::from(cs)).max(-1.0);
        cs as u16
    }

    fn push(&mut self, width: u32, height: u32, rgba: Vec<u8>) -> Result<(), String> {
        match self.size {
            None => {
                self.size = Some((width, height));
                self.open(width, height)?;
            }
            Some(first) if first != (width, height) => {
                self.resized += 1;
                return Ok(());
            }
            Some(_) => {}
        }
        let delay = self.delay();
        match self.sink.as_mut() {
            Some(Sink::Gif(g)) => {
                let status = g
                    .push_frame(&rgba, width as usize, height as usize, delay)
                    .map_err(|e: GifError| e.to_string())?;
                if matches!(status, PushStatus::Dropped(_)) {
                    self.dropped += 1;
                }
                Ok(())
            }
            #[cfg(feature = "video")]
            Some(Sink::Mp4(rec, n)) => {
                let rgb = to_even_rgb(&rgba, width, height, self.spec.downscale());
                rec.add(&rgb.0).map_err(|e| e.to_string())?;
                *n += 1;
                Ok(())
            }
            None => Ok(()),
        }
    }

    fn open(&mut self, width: u32, height: u32) -> Result<(), String> {
        if self.spec.is_mp4() {
            #[cfg(feature = "video")]
            {
                let (_, w, h) = to_even_rgb(&[], width, height, self.spec.downscale());
                let rec = logos_video::Recording::new(w, h).map_err(|e| e.to_string())?;
                self.sink = Some(Sink::Mp4(rec, 0));
                return Ok(());
            }
            #[cfg(not(feature = "video"))]
            return Err("this build can't write MP4 files; use a .gif path".into());
        }
        let opts = GifOptions {
            max_frames: self.spec.max_frames,
            max_bytes: self.spec.max_bytes.or(GifOptions::default().max_bytes),
            downscale: self.spec.downscale(),
            ..GifOptions::default()
        };
        let writer: Box<dyn Write + Send> = match self.writer.take() {
            Some(w) => w,
            None => Box::new(BufWriter::new(
                File::create(&self.spec.path).map_err(|e| e.to_string())?,
            )),
        };
        let rec = GifRecorder::new(writer, width as usize, height as usize, opts)
            .map_err(|e| e.to_string())?;
        self.sink = Some(Sink::Gif(Box::new(rec)));
        Ok(())
    }

    /// Ends the recording and writes the file. An error when nothing could be written; a
    /// recording that stopped at a limit is still a file, and says so in the summary.
    pub fn finish(mut self) -> Result<Summary, String> {
        self.finish_inner()
    }

    fn finish_inner(&mut self) -> Result<Summary, String> {
        if !self.broken {
            self.release(true);
        }
        let path = self.spec.path.clone();
        #[cfg(feature = "video")]
        let max_bytes = self
            .spec
            .max_bytes
            .or(GifOptions::default().max_bytes)
            .unwrap_or(u64::MAX);
        let (resized, dropped) = (self.resized, self.dropped);
        let error = self.error.take();
        let sink = self.sink.take();
        if self.broken {
            // A panic in the encoder: the file is left as it is, and the sink is dropped
            // without being finished.
            if let Some(sink) = sink {
                let _ = catch_unwind(AssertUnwindSafe(|| drop(sink)));
            }
            return Err(error.unwrap_or_else(|| "encoding a frame failed".into()));
        }
        match catch_unwind(AssertUnwindSafe(|| {
            finish_sink(
                sink,
                path,
                resized,
                dropped,
                error,
                #[cfg(feature = "video")]
                max_bytes,
            )
        })) {
            Ok(r) => r,
            Err(_) => Err("writing the file failed".into()),
        }
    }
}

/// Writes what a sink has and says what came of it.
fn finish_sink(
    sink: Option<Sink>,
    path: PathBuf,
    resized: usize,
    dropped: usize,
    error: Option<String>,
    #[cfg(feature = "video")] max_bytes: u64,
) -> Result<Summary, String> {
    {
        match sink {
            Some(Sink::Gif(g)) => {
                let s = (*g).finish_summary().map_err(|e| e.to_string())?;
                if let Some(e) = error {
                    return Err(e);
                }
                Ok(Summary {
                    path,
                    frames: s.frames_accepted,
                    frames_written: s.frames_written,
                    frames_dropped: dropped,
                    frames_skipped_resized: resized,
                    width: u32::from(s.width),
                    height: u32::from(s.height),
                    bytes: s.bytes,
                    truncated: s
                        .truncated
                        .or_else(|| (dropped > 0).then_some(Truncation::FrameCap)),
                    size_warning: s.size_warning,
                    writer: None,
                })
            }
            #[cfg(feature = "video")]
            Some(Sink::Mp4(rec, n)) => {
                if let Some(e) = error {
                    return Err(e);
                }
                let (w, h) = rec.size();
                let (writer, kept) = rec
                    .save_within(&path, max_bytes)
                    .map_err(|e| e.to_string())?;
                let cut = n - kept;
                let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
                Ok(Summary {
                    path,
                    frames: kept,
                    frames_written: kept,
                    frames_dropped: dropped + cut,
                    frames_skipped_resized: resized,
                    width: w,
                    height: h,
                    bytes,
                    truncated: if cut > 0 {
                        Some(Truncation::SizeLimit)
                    } else {
                        (dropped > 0).then_some(Truncation::FrameCap)
                    },
                    size_warning: false,
                    writer: Some(writer.to_string()),
                })
            }
            None => Err(error.unwrap_or_else(|| "no frames were recorded".into())),
        }
    }
}

/// A recording dropped without `finish` (its workspace was disposed) still writes the frames
/// it has, with the one held back and the trailer.
impl Drop for ViewRecorder {
    fn drop(&mut self) {
        if self.sink.is_some() || self.held.is_some() {
            let _ = catch_unwind(AssertUnwindSafe(|| self.finish_inner()));
        }
    }
}

/// RGB of an RGBA picture, averaged in blocks of `n` by `n` and made even in both sizes by
/// repeating the last row and column, which an MP4 needs. Returns the size too; with no
/// pixels, only the size is worked out.
#[cfg(feature = "video")]
fn to_even_rgb(rgba: &[u8], width: u32, height: u32, n: u32) -> (Vec<u8>, u32, u32) {
    let (w, h) = (width.div_ceil(n) as usize, height.div_ceil(n) as usize);
    let (ew, eh) = (w + w % 2, h + h % 2);
    if rgba.is_empty() {
        return (Vec::new(), ew as u32, eh as u32);
    }
    let (n, width, height) = (n as usize, width as usize, height as usize);
    let mut out = vec![0u8; ew * eh * 3];
    for y in 0..eh {
        let by = y.min(h - 1);
        for x in 0..ew {
            let bx = x.min(w - 1);
            let mut sum = [0u32; 3];
            let mut count = 0u32;
            for yy in by * n..((by + 1) * n).min(height) {
                for xx in bx * n..((bx + 1) * n).min(width) {
                    let p = (yy * width + xx) * 4;
                    sum[0] += u32::from(rgba[p]);
                    sum[1] += u32::from(rgba[p + 1]);
                    sum[2] += u32::from(rgba[p + 2]);
                    count += 1;
                }
            }
            let o = (y * ew + x) * 3;
            for c in 0..3 {
                out[o + c] = ((sum[c] + count / 2) / count) as u8;
            }
        }
    }
    (out, ew as u32, eh as u32)
}

/// RGBA pixels as a PNG, compressed quickly.
fn rgba_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let done = encoder.write_header().and_then(|mut w| {
        w.write_image_data(rgba)?;
        w.finish()
    });
    done.map_err(|e| format!("a frame can't be kept: {e}"))?;
    Ok(out)
}

/// What the Java bridge says of the frames it wrote (`workspace.recordFramesStop`,
/// PROTOCOL.md).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpoolReport {
    /// Frames it did not draw because a limit was reached first.
    pub dropped: usize,
    /// Frames of the spool, counting from 0 and in order, that are not to be encoded: the
    /// tick frames of a `go` that turned out to call `display`.
    pub skip: Vec<usize>,
    /// The spool's own size limit stopped it (else a dropped frame was the frame cap).
    pub size_limit: bool,
    /// Drawing or writing a frame failed; the frames before it are in the spool.
    pub error: Option<String>,
}

impl SpoolReport {
    /// Reads the Java bridge's answer (`workspace.recordFramesStop`, or the `ended` of
    /// `workspace.recordFramesStart`); a missing or empty answer reports nothing.
    pub fn from_reply(r: &serde_json::Value) -> SpoolReport {
        SpoolReport {
            dropped: r["dropped"]
                .as_u64()
                .map_or(0, |n| usize::try_from(n).unwrap_or(usize::MAX)),
            skip: r["skip"].as_array().map_or_else(Vec::new, |a| {
                a.iter()
                    .filter_map(|n| n.as_u64().and_then(|n| usize::try_from(n).ok()))
                    .collect()
            }),
            size_limit: r["truncated"].as_str() == Some("sizeLimit"),
            error: r["error"].as_str().map(str::to_owned),
        }
    }
}

/// Encodes the frames the Java bridge wrote to `spool` (each a PNG after its length, 4 bytes
/// little-endian: NetLogo's own `export-view` of the view) into the file `spec` names, with
/// the encoder, limits and summary of [`ViewRecorder`], so a recording on NetLogo is the same
/// kind of file as one on the native engine (docs/record-run-netlogo-design.md). The spool is
/// left where it is.
pub fn encode_spool(
    spool: &Path,
    spec: RecordSpec,
    report: &SpoolReport,
) -> Result<Summary, String> {
    let mut r = ViewRecorder::for_frames(spec)?;
    let bytes = std::fs::read(spool).map_err(|e| format!("the frames can't be read: {e}"))?;
    let mut rest = bytes.as_slice();
    let mut index = 0;
    let mut skip = report.skip.iter().copied().peekable();
    while !rest.is_empty() {
        let Some((len, tail)) = rest.split_first_chunk::<4>() else {
            return Err("the frames end part way through one".into());
        };
        let len = u32::from_le_bytes(*len) as usize;
        if tail.len() < len {
            return Err("the frames end part way through one".into());
        }
        let (png, tail) = tail.split_at(len);
        rest = tail;
        index += 1;
        if skip.next_if_eq(&(index - 1)).is_some() {
            continue;
        }
        let (width, height, rgba) =
            png_rgba(png).ok_or_else(|| "a frame isn't a picture this can read".to_string())?;
        r.push_rgba(width, height, rgba);
    }
    r.count_dropped(report.dropped);
    if let Some(e) = &report.error {
        // The frames before the failure are kept: the file is written, and then the summary
        // says what stopped it, as a native recording that failed part way does.
        r.error.get_or_insert_with(|| e.clone());
    }
    let mut summary = r.finish()?;
    if report.size_limit && report.dropped > 0 && summary.truncated != Some(Truncation::SizeLimit) {
        summary.truncated = Some(Truncation::SizeLimit);
    }
    Ok(summary)
}

/// A PNG as its width, height and RGBA pixels.
fn png_rgba(png: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    let pixels = &buffer[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => pixels.to_vec(),
        png::ColorType::Rgb => pixels
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|[r, g, b]| [*r, *g, *b, 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => pixels
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|[v, a]| [*v, *v, *v, *a])
            .collect(),
        png::ColorType::Grayscale => pixels.iter().flat_map(|g| [*g, *g, *g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some((info.width, info.height, rgba))
}

/// A recording's summary as `workspace.recordStop` answers it (PROTOCOL.md); an error is
/// `{ "error": message }`.
pub fn summary_json(done: Result<Summary, String>) -> serde_json::Value {
    match done {
        Ok(s) => serde_json::json!({
            "path": s.path.display().to_string(),
            "frames": s.frames,
            "framesWritten": s.frames_written,
            "framesDropped": s.frames_dropped,
            "framesSkippedResized": s.frames_skipped_resized,
            "width": s.width,
            "height": s.height,
            "bytes": s.bytes,
            "truncated": s.truncated.map(|t| match t {
                Truncation::FrameCap => "frameCap",
                Truncation::SizeLimit => "sizeLimit",
            }),
            "sizeWarning": s.size_warning,
            "writer": s.writer,
            "error": serde_json::Value::Null,
        }),
        Err(message) => serde_json::json!({ "error": message }),
    }
}

/// Gives a model that has no workspace (the command line) the recorder's display hook: every
/// `display` its code runs is a frame. The caller makes the model's drawing keep what turtles
/// draw (`world_mut().record_drawing(true)`, as [`crate::equality::Drawing::keep`] does),
/// calls [`ViewRecorder::at_tick`] and [`ViewRecorder::at_end`] between commands, and
/// `finish`es the recorder it takes out of `shared`.
pub fn attach(model: &mut Model, shared: Shared) -> bool {
    // The recorder reads what turtles drew from the world, which keeps it only when asked. A
    // host that keeps it already (a view stream) keeps its events: they are not replaced.
    let turned_on = !model.world().drawing_kept();
    if turned_on {
        model.world_mut().record_drawing(true);
    }
    model.set_display_hook(Some(display_hook(shared)));
    turned_on
}

/// Undoes [`attach`]: the display hook goes, and the drawing stops being kept when `attach`
/// turned it on (`turned_on` is what it gave back), so the events don't pile up.
pub fn detach(model: &mut Model, turned_on: bool) {
    model.set_display_hook(None);
    if turned_on {
        model.world_mut().record_drawing(false);
    }
}

/// The recorder's part of a display hook: a frame when one is recording. It comes before
/// anything else a hook does, and has no pace.
pub fn display_hook(shared: Shared) -> logos_engine_native::eval::Display {
    Box::new(move |at: &mut dyn AtDisplay| {
        // The same way as a workspace's hooks: a poisoned recorder is taken out.
        let on = std::sync::atomic::AtomicBool::new(true);
        let mut guard = lock_recorder(&shared, &on);
        if let Some(r) = guard.as_mut() {
            if r.wants_overlay() {
                let bounds = ViewRecorder::bounds_of(at.world());
                r.sample_overlay(bounds, &mut |rep| at.report(rep).map_err(|e| e.to_string()));
            }
            let perspective = at.perspective();
            r.at_display(at.world(), perspective);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// A recorder whose mutex a panic poisoned is taken out, and the hooks go on.
    #[test]
    fn a_poisoned_recorder_is_taken_out() {
        let shared: Shared = Arc::default();
        let on = AtomicBool::new(true);
        let s2 = shared.clone();
        let _ = std::thread::spawn(move || {
            let _g = s2.lock().unwrap();
            panic!("a frame failed");
        })
        .join();
        assert!(shared.is_poisoned());
        let g = lock_recorder(&shared, &on);
        assert!(g.is_none());
        assert!(!on.load(Ordering::Relaxed));
    }

    /// The frames the Java bridge lists in `skip` are not encoded.
    #[test]
    fn skipped_frames_of_a_spool_are_left_out() {
        let dir = std::env::temp_dir().join(format!("logos-skip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut spool = Vec::new();
        for shade in [0u8, 80, 160, 240] {
            let png = rgba_png(8, 8, &[shade, shade, shade, 255].repeat(64)).unwrap();
            spool.extend_from_slice(&(png.len() as u32).to_le_bytes());
            spool.extend_from_slice(&png);
        }
        std::fs::write(dir.join("s.frames"), spool).unwrap();
        let report = SpoolReport::from_reply(&serde_json::json!({ "skip": [0, 2] }));
        let done = encode_spool(
            &dir.join("s.frames"),
            RecordSpec::new(dir.join("o.gif")),
            &report,
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(done.unwrap().frames, 2);
    }

    /// A writer that fails by panicking once, after a few writes (a panic again in a
    /// destructor of an encoder that is being unwound would abort the process whatever the
    /// recorder does), and by errors after that.
    struct Panicky(usize, bool);

    impl Write for Panicky {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if self.1 {
                return Err(std::io::Error::other("the disk is gone"));
            }
            if self.0 == 0 {
                self.1 = true;
                panic!("the disk fell over");
            }
            self.0 -= 1;
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn recorder_into(writer: Box<dyn Write + Send>) -> ViewRecorder {
        let text = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-5" height="44" showTickCounter="true" patchSize="4.0" fontSize="10" wrappingAllowedY="true" width="44" minPxcor="-5" maxPycor="5" maxPxcor="5"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#;
        let file = crate::model_file::ModelFile::read(None, text.to_string()).unwrap();
        let renderer = Arc::new(Renderer::new(&file));
        ViewRecorder::new(RecordSpec::new("nowhere.gif"), renderer, Arc::default())
            .unwrap()
            .with_writer(writer)
    }

    /// Encoding that panics ends the recording and nothing else: no panic gets out, the
    /// sink isn't used or finished again, and finishing says what happened.
    #[test]
    fn a_panic_in_the_encoder_ends_the_recording_quietly() {
        for after in [0, 1, 3] {
            let mut r = recorder_into(Box::new(Panicky(after, false)));
            for i in 0..8u8 {
                let rgba: Vec<u8> = (0..44 * 44 * 4)
                    .map(|n| {
                        if n % 4 == 3 {
                            255
                        } else {
                            i.wrapping_mul(37) ^ (n as u8)
                        }
                    })
                    .collect();
                r.push_guarded(44, 44, rgba);
            }
            assert!(r.error().is_some(), "writer panicking after {after} writes");
            assert!(r.finish().is_err());
        }
        // And dropping one that broke doesn't panic either.
        let mut r = recorder_into(Box::new(Panicky(0, false)));
        r.push_guarded(44, 44, vec![255; 44 * 44 * 4]);
        r.push_guarded(44, 44, vec![0; 44 * 44 * 4]);
        drop(r);
    }
}
