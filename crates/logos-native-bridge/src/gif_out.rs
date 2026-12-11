//! A streaming GIF writer for recording a run's view.
//!
//! Pure encoding: RGBA frames in, GIF bytes out. No engine, workspace or clock is involved, so
//! the same frames always give the same bytes (nothing here is random, and no `HashMap` is
//! iterated).
//!
//! # Interface
//!
//! ```ignore
//! let mut rec = GifRecorder::create("run.gif", width, height, GifOptions::default())?;
//! for frame in frames {
//!     // `rgba` is width * height * 4 bytes, row-major; alpha is ignored (the view is opaque).
//!     rec.push_frame(&rgba, width, height, 3)?;       // delay in hundredths of a second
//! }
//! let summary = rec.finish_summary()?;                  // flushes and writes the trailer
//! if summary.truncated.is_some() { /* cap or size limit reached */ }
//! ```
//!
//! * [`GifRecorder::new`] writes to any `Write`; [`GifRecorder::create`] to a path.
//! * [`GifRecorder::push_frame`] encodes at once (streaming: only the previous frame's pixels
//!   and one not-yet-written frame are held) and says what happened in a [`PushStatus`].
//! * [`GifRecorder::finish`] returns the writer and a [`GifSummary`].
//!
//! # Behavior
//!
//! * **Fidelity.** Every frame has its own (local) palette. A frame with 256 colors or fewer
//!   keeps them exactly. With more, the colors of the changed pixels are quantized with
//!   `color_quant`'s NeuQuant (deterministic; [`GifOptions::quantize_quality`]).
//! * **Frame difference.** After the first frame, pixels equal (in RGB) to the same pixel of
//!   the previous input frame are written transparent, over the bounding box of the change
//!   only (disposal "keep"). A frame with no change adds its delay to the previous frame.
//!   Turn it off with [`GifOptions::frame_difference`].
//! * **Limits.** [`GifOptions::max_frames`] (default 600) counts frames accepted (merged ones
//!   too). [`GifOptions::max_bytes`] stops the recording once the bytes written reach it, so a
//!   file may pass it by at most two frames: the one that was held back to be written when the limit is seen, and the one held back after it. After either limit, further frames come back as
//!   [`PushStatus::Dropped`], the GIF written so far stays valid, and
//!   [`GifSummary::truncated`] says why. [`GifOptions::warn_bytes`] only sets
//!   [`GifSummary::size_warning`].
//! * **Downscale.** [`GifOptions::downscale`] = n averages n x n blocks (partial blocks at the
//!   right and bottom edges are averaged over the pixels they have; size is rounded up).
//! * **Delay.** In hundredths of a second; 0 is raised to 1. The loop count is infinite.
//! * Errors (never panics): a zero size, a frame whose size is not the recorder's, a pixel
//!   buffer of the wrong length, an output larger than 65535 pixels either way, I/O errors.

use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use color_quant::NeuQuant;
use gif::{DisposalMethod, Encoder, Frame, Repeat};

/// Options of a [`GifRecorder`].
#[derive(Debug, Clone)]
pub struct GifOptions {
    /// Frames accepted before further ones are dropped (default 600).
    pub max_frames: usize,
    /// Stop once this many bytes are written (default 64 MiB); `None` for no limit.
    pub max_bytes: Option<u64>,
    /// Set [`GifSummary::size_warning`] once this many bytes are written (default 16 MiB).
    pub warn_bytes: Option<u64>,
    /// Integer downscale factor, at least 1 (default 1).
    pub downscale: u32,
    /// Write unchanged pixels as transparent over the bounding box of the change (default true).
    pub frame_difference: bool,
    /// NeuQuant sampling factor for frames with more than 256 colors: 1 is best and slowest,
    /// 30 the fastest (default 3).
    pub quantize_quality: i32,
}

impl Default for GifOptions {
    fn default() -> Self {
        GifOptions {
            max_frames: 600,
            max_bytes: Some(64 * 1024 * 1024),
            warn_bytes: Some(16 * 1024 * 1024),
            downscale: 1,
            frame_difference: true,
            quantize_quality: 3,
        }
    }
}

/// Why a recording stopped taking frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Truncation {
    /// [`GifOptions::max_frames`] frames were accepted.
    FrameCap,
    /// [`GifOptions::max_bytes`] bytes were written.
    SizeLimit,
}

/// What [`GifRecorder::push_frame`] did with a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushStatus {
    /// Encoded as a new GIF frame.
    Added,
    /// Identical to the previous frame: its delay was added to the previous frame's.
    Merged,
    /// Not recorded, because a limit was reached.
    Dropped(Truncation),
}

/// What was written, from [`GifRecorder::finish`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GifSummary {
    /// Frames accepted (added or merged).
    pub frames_accepted: usize,
    /// Frames in the file (merged ones are not separate frames).
    pub frames_written: usize,
    /// Frames pushed after a limit was reached and dropped.
    pub frames_dropped: usize,
    /// Bytes written, the trailer included.
    pub bytes: u64,
    /// Output size in pixels (after downscale).
    pub width: u16,
    /// Output size in pixels (after downscale).
    pub height: u16,
    /// Set when a limit stopped the recording.
    pub truncated: Option<Truncation>,
    /// Set when [`GifOptions::warn_bytes`] was reached.
    pub size_warning: bool,
    /// Frames that had more colors than a palette holds and were quantized.
    pub frames_quantized: usize,
}

/// Errors of the recorder.
#[derive(Debug)]
pub enum GifError {
    /// A width or height of 0, or one over 65535 pixels after downscale.
    BadSize(String),
    /// An option out of range (downscale 0, max_frames 0).
    BadOption(String),
    /// A frame whose size or pixel buffer does not match the recorder.
    BadFrame(String),
    /// The writer failed.
    Io(io::Error),
    /// The GIF encoder failed.
    Encoding(String),
}

impl fmt::Display for GifError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GifError::BadSize(m) => write!(f, "GIF size: {m}"),
            GifError::BadOption(m) => write!(f, "GIF option: {m}"),
            GifError::BadFrame(m) => write!(f, "GIF frame: {m}"),
            GifError::Io(e) => write!(f, "GIF write failed: {e}"),
            GifError::Encoding(m) => write!(f, "GIF encoding failed: {m}"),
        }
    }
}

impl std::error::Error for GifError {}

impl From<io::Error> for GifError {
    fn from(e: io::Error) -> Self {
        GifError::Io(e)
    }
}

fn enc_err(e: gif::EncodingError) -> GifError {
    match e {
        gif::EncodingError::Io(e) => GifError::Io(e),
        other => GifError::Encoding(other.to_string()),
    }
}

/// Counts the bytes that pass through.
struct Counting<W: Write> {
    inner: W,
    bytes: u64,
}

impl<W: Write> Write for Counting<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.bytes += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// A frame encoded to indices and a palette, held until the next frame shows whether it is
/// to be extended.
struct Pending {
    left: u16,
    top: u16,
    width: u16,
    height: u16,
    indices: Vec<u8>,
    palette: Vec<u8>,
    transparent: Option<u8>,
    delay: u32,
}

/// Writes a GIF frame by frame.
pub struct GifRecorder<W: Write> {
    enc: Option<Encoder<Counting<W>>>,
    src_w: usize,
    src_h: usize,
    out_w: usize,
    out_h: usize,
    opts: GifOptions,
    /// RGB of the previous accepted frame, at output size.
    prev: Option<Vec<u8>>,
    pending: Option<Pending>,
    accepted: usize,
    written: usize,
    dropped: usize,
    quantized: usize,
    truncated: Option<Truncation>,
    size_warning: bool,
}

impl GifRecorder<BufWriter<File>> {
    /// Creates the file at `path` and records into it.
    pub fn create(
        path: impl AsRef<Path>,
        width: usize,
        height: usize,
        opts: GifOptions,
    ) -> Result<Self, GifError> {
        let file = File::create(path)?;
        GifRecorder::new(BufWriter::new(file), width, height, opts)
    }
}

impl<W: Write> GifRecorder<W> {
    /// Starts a GIF of frames of `width` x `height` pixels (before downscale) on `writer`.
    pub fn new(writer: W, width: usize, height: usize, opts: GifOptions) -> Result<Self, GifError> {
        if opts.downscale == 0 {
            return Err(GifError::BadOption("downscale must be at least 1".into()));
        }
        if opts.max_frames == 0 {
            return Err(GifError::BadOption("max_frames must be at least 1".into()));
        }
        if width == 0 || height == 0 {
            return Err(GifError::BadSize(format!("{width}x{height} has no pixels")));
        }
        let f = opts.downscale as usize;
        let out_w = width.div_ceil(f);
        let out_h = height.div_ceil(f);
        if out_w > u16::MAX as usize || out_h > u16::MAX as usize {
            return Err(GifError::BadSize(format!(
                "{out_w}x{out_h} is over 65535 pixels a side"
            )));
        }
        let counting = Counting {
            inner: writer,
            bytes: 0,
        };
        let mut enc = Encoder::new(counting, out_w as u16, out_h as u16, &[]).map_err(enc_err)?;
        enc.set_repeat(Repeat::Infinite).map_err(enc_err)?;
        Ok(GifRecorder {
            enc: Some(enc),
            src_w: width,
            src_h: height,
            out_w,
            out_h,
            opts,
            prev: None,
            pending: None,
            accepted: 0,
            written: 0,
            dropped: 0,
            quantized: 0,
            truncated: None,
            size_warning: false,
        })
    }

    /// The size of the GIF in pixels (after downscale).
    pub fn output_size(&self) -> (usize, usize) {
        (self.out_w, self.out_h)
    }

    /// Frames accepted so far.
    pub fn frames_accepted(&self) -> usize {
        self.accepted
    }

    /// Whether a limit has stopped the recording.
    pub fn truncated(&self) -> Option<Truncation> {
        self.truncated
    }

    fn bytes(&self) -> u64 {
        self.enc.as_ref().map_or(0, |e| e.get_ref().bytes)
    }

    /// Adds a frame: `rgba` is `width * height * 4` bytes (alpha ignored), shown for
    /// `delay_cs` hundredths of a second.
    pub fn push_frame(
        &mut self,
        rgba: &[u8],
        width: usize,
        height: usize,
        delay_cs: u16,
    ) -> Result<PushStatus, GifError> {
        if width != self.src_w || height != self.src_h {
            return Err(GifError::BadFrame(format!(
                "frame is {width}x{height}, the recording is {}x{}",
                self.src_w, self.src_h
            )));
        }
        if rgba.len() != width * height * 4 {
            return Err(GifError::BadFrame(format!(
                "{} bytes for {width}x{height} RGBA (expected {})",
                rgba.len(),
                width * height * 4
            )));
        }
        if let Some(t) = self.truncated {
            self.dropped += 1;
            return Ok(PushStatus::Dropped(t));
        }
        if self.accepted >= self.opts.max_frames {
            return Ok(self.truncate(Truncation::FrameCap));
        }
        if let Some(limit) = self.opts.max_bytes
            && self.bytes() >= limit
        {
            return Ok(self.truncate(Truncation::SizeLimit));
        }
        let delay = u32::from(delay_cs.max(1));
        let rgb = self.to_output_rgb(rgba);
        self.accepted += 1;

        // The bounding box of what changed, and the changed pixels' mask.
        let (left, top, bw, bh, mask) = match (&self.prev, self.opts.frame_difference) {
            (Some(prev), true) => match changed_box(prev, &rgb, self.out_w, self.out_h) {
                None => {
                    // Identical: extend the previous frame.
                    self.prev = Some(rgb);
                    self.extend_pending(delay)?;
                    return Ok(PushStatus::Merged);
                }
                Some((l, t, w, h)) => {
                    let mut mask = Vec::with_capacity(w * h);
                    for y in t..t + h {
                        for x in l..l + w {
                            let i = (y * self.out_w + x) * 3;
                            mask.push(prev[i..i + 3] != rgb[i..i + 3]);
                        }
                    }
                    (l, t, w, h, Some(mask))
                }
            },
            _ => (0, 0, self.out_w, self.out_h, None),
        };
        let (indices, palette, transparent, quantized) =
            self.build_frame(&rgb, left, top, bw, bh, mask.as_deref());
        if quantized {
            self.quantized += 1;
        }
        let new = Pending {
            left: left as u16,
            top: top as u16,
            width: bw as u16,
            height: bh as u16,
            indices,
            palette,
            transparent,
            delay,
        };
        self.flush_pending()?;
        self.pending = Some(new);
        self.prev = Some(rgb);
        Ok(PushStatus::Added)
    }

    fn truncate(&mut self, why: Truncation) -> PushStatus {
        self.truncated = Some(why);
        self.dropped += 1;
        PushStatus::Dropped(why)
    }

    /// RGB at output size: a copy without alpha, or the n x n block averages.
    fn to_output_rgb(&self, rgba: &[u8]) -> Vec<u8> {
        let f = self.opts.downscale as usize;
        let mut out = Vec::with_capacity(self.out_w * self.out_h * 3);
        if f == 1 {
            for p in rgba.as_chunks::<4>().0 {
                out.extend_from_slice(&p[..3]);
            }
            return out;
        }
        for oy in 0..self.out_h {
            let y0 = oy * f;
            let y1 = (y0 + f).min(self.src_h);
            for ox in 0..self.out_w {
                let x0 = ox * f;
                let x1 = (x0 + f).min(self.src_w);
                let mut sum = [0u32; 3];
                for y in y0..y1 {
                    for x in x0..x1 {
                        let i = (y * self.src_w + x) * 4;
                        sum[0] += u32::from(rgba[i]);
                        sum[1] += u32::from(rgba[i + 1]);
                        sum[2] += u32::from(rgba[i + 2]);
                    }
                }
                let n = ((y1 - y0) * (x1 - x0)) as u32;
                for s in sum {
                    out.push(((s + n / 2) / n) as u8);
                }
            }
        }
        out
    }

    /// Indices, palette (RGB triples), transparent index and whether it was quantized, for the
    /// box. `mask` (box-sized) says which pixels are written; the others become transparent.
    fn build_frame(
        &self,
        rgb: &[u8],
        left: usize,
        top: usize,
        w: usize,
        h: usize,
        mask: Option<&[bool]>,
    ) -> (Vec<u8>, Vec<u8>, Option<u8>, bool) {
        let px = |k: usize| -> &[u8] {
            let (x, y) = (k % w, k / w);
            let i = ((top + y) * self.out_w + left + x) * 3;
            &rgb[i..i + 3]
        };
        let n = w * h;
        let needs_transparent = mask.is_some_and(|m| m.iter().any(|c| !c));
        let capacity = if needs_transparent { 255 } else { 256 };

        // Exact: colors in order of first appearance.
        let mut lookup: HashMap<[u8; 3], u8> = HashMap::new();
        let mut palette: Vec<u8> = Vec::new();
        let mut indices = vec![0u8; n];
        let mut exact = true;
        for k in 0..n {
            if mask.is_some_and(|m| !m[k]) {
                continue;
            }
            let p = px(k);
            let key = [p[0], p[1], p[2]];
            let idx = match lookup.get(&key) {
                Some(&i) => i,
                None => {
                    if lookup.len() == capacity {
                        exact = false;
                        break;
                    }
                    let i = lookup.len() as u8;
                    lookup.insert(key, i);
                    palette.extend_from_slice(&key);
                    i
                }
            };
            indices[k] = idx;
        }

        let mut quantized = false;
        if !exact {
            quantized = true;
            let mut train: Vec<u8> = Vec::new();
            for k in 0..n {
                if mask.is_some_and(|m| !m[k]) {
                    continue;
                }
                let p = px(k);
                train.extend_from_slice(&[p[0], p[1], p[2], 255]);
            }
            let nq = NeuQuant::new(self.opts.quantize_quality.clamp(1, 30), capacity, &train);
            palette = nq.color_map_rgb();
            let mut cache: HashMap<[u8; 3], u8> = HashMap::new();
            for k in 0..n {
                if mask.is_some_and(|m| !m[k]) {
                    continue;
                }
                let p = px(k);
                let key = [p[0], p[1], p[2]];
                indices[k] = *cache
                    .entry(key)
                    .or_insert_with(|| nq.index_of(&[p[0], p[1], p[2], 255]) as u8);
            }
        }

        let transparent = if needs_transparent {
            let t = (palette.len() / 3) as u8;
            palette.extend_from_slice(&[0, 0, 0]);
            if let Some(m) = mask {
                for (k, changed) in m.iter().enumerate() {
                    if !changed {
                        indices[k] = t;
                    }
                }
            }
            Some(t)
        } else {
            None
        };
        (indices, palette, transparent, quantized)
    }

    /// Adds `delay` to the pending frame; past 65535 the pending one is written and the rest
    /// goes on a one-pixel transparent frame.
    fn extend_pending(&mut self, delay: u32) -> Result<(), GifError> {
        let Some(p) = self.pending.as_mut() else {
            return Ok(());
        };
        p.delay += delay;
        if p.delay > u32::from(u16::MAX) {
            let rest = p.delay - u32::from(u16::MAX);
            p.delay = u32::from(u16::MAX);
            self.flush_pending()?;
            self.pending = Some(Pending {
                left: 0,
                top: 0,
                width: 1,
                height: 1,
                indices: vec![0],
                palette: vec![0, 0, 0],
                transparent: Some(0),
                delay: rest,
            });
        }
        Ok(())
    }

    #[allow(clippy::field_reassign_with_default)] // `Frame` is non-exhaustive.
    fn flush_pending(&mut self) -> Result<(), GifError> {
        let Some(p) = self.pending.take() else {
            return Ok(());
        };
        let mut frame = Frame::default();
        frame.left = p.left;
        frame.top = p.top;
        frame.width = p.width;
        frame.height = p.height;
        frame.delay = p.delay as u16;
        frame.dispose = DisposalMethod::Keep;
        frame.transparent = p.transparent;
        frame.palette = Some(p.palette);
        frame.buffer = std::borrow::Cow::Owned(p.indices);
        let enc = self
            .enc
            .as_mut()
            .ok_or_else(|| GifError::Encoding("recorder already finished".into()))?;
        enc.write_frame(&frame).map_err(enc_err)?;
        self.written += 1;
        if let Some(w) = self.opts.warn_bytes
            && enc.get_ref().bytes >= w
        {
            self.size_warning = true;
        }
        Ok(())
    }

    /// Writes the last frame and the trailer, flushes, and gives back the writer.
    pub fn finish(mut self) -> Result<(W, GifSummary), GifError> {
        self.flush_pending()?;
        let enc = self
            .enc
            .take()
            .ok_or_else(|| GifError::Encoding("recorder already finished".into()))?;
        let mut counting = enc.into_inner().map_err(enc_err)?;
        counting.flush()?;
        let summary = GifSummary {
            frames_accepted: self.accepted,
            frames_written: self.written,
            frames_dropped: self.dropped,
            bytes: counting.bytes,
            width: self.out_w as u16,
            height: self.out_h as u16,
            truncated: self.truncated,
            size_warning: self.size_warning
                || self.opts.warn_bytes.is_some_and(|w| counting.bytes >= w),
            frames_quantized: self.quantized,
        };
        Ok((counting.inner, summary))
    }

    /// [`finish`](Self::finish) when the writer is not needed back.
    pub fn finish_summary(self) -> Result<GifSummary, GifError> {
        self.finish().map(|(_, s)| s)
    }
}

/// The bounding box (left, top, width, height) of the pixels that differ, or `None`.
fn changed_box(
    prev: &[u8],
    cur: &[u8],
    w: usize,
    h: usize,
) -> Option<(usize, usize, usize, usize)> {
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
    let mut any = false;
    for y in 0..h {
        let row = y * w * 3;
        let a = &prev[row..row + w * 3];
        let b = &cur[row..row + w * 3];
        if a == b {
            continue;
        }
        any = true;
        y0 = y0.min(y);
        y1 = y1.max(y);
        let first = (0..w)
            .find(|&x| a[x * 3..x * 3 + 3] != b[x * 3..x * 3 + 3])
            .unwrap_or(0);
        let last = (0..w)
            .rev()
            .find(|&x| a[x * 3..x * 3 + 3] != b[x * 3..x * 3 + 3])
            .unwrap_or(0);
        x0 = x0.min(first);
        x1 = x1.max(last);
    }
    any.then(|| (x0, y0, x1 - x0 + 1, y1 - y0 + 1))
}

#[cfg(test)]
#[allow(clippy::chunks_exact_to_as_chunks, clippy::identity_op)]
mod tests {
    use super::*;

    /// A decoded GIF: the picture after each GIF frame (RGBA, transparent pixels keep the
    /// previous picture, as a viewer shows it) and that frame's delay.
    fn decode(bytes: &[u8]) -> (u16, u16, Vec<(Vec<u8>, u16)>) {
        let mut opts = gif::DecodeOptions::new();
        opts.set_color_output(gif::ColorOutput::RGBA);
        let mut dec = opts.read_info(bytes).expect("valid GIF");
        let (w, h) = (dec.width() as usize, dec.height() as usize);
        let mut canvas = vec![0u8; w * h * 4];
        let mut out = Vec::new();
        while let Some(f) = dec.read_next_frame().expect("frame") {
            for y in 0..f.height as usize {
                for x in 0..f.width as usize {
                    let s = (y * f.width as usize + x) * 4;
                    if f.buffer[s + 3] == 0 {
                        continue;
                    }
                    let d = ((f.top as usize + y) * w + f.left as usize + x) * 4;
                    canvas[d..d + 4].copy_from_slice(&f.buffer[s..s + 4]);
                }
            }
            out.push((canvas.clone(), f.delay));
        }
        (w as u16, h as u16, out)
    }

    /// A 40x30 picture: a few background colors and a square at `x`, with `n_extra` more colors
    /// in a block so tests can set the color count.
    fn scene(x: usize, shade: u8) -> Vec<u8> {
        let (w, h) = (40, 30);
        let mut v = Vec::with_capacity(w * h * 4);
        for yy in 0..h {
            for xx in 0..w {
                let c = if (x..x + 8).contains(&xx) && (10..18).contains(&yy) {
                    [255, shade, 0]
                } else if yy < 5 {
                    [10, 20, 200]
                } else {
                    [30 + (xx / 10) as u8 * 20, 120, 40]
                };
                v.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        v
    }

    fn encode(
        frames: &[(Vec<u8>, u16)],
        w: usize,
        h: usize,
        opts: GifOptions,
    ) -> (Vec<u8>, GifSummary) {
        let mut rec = GifRecorder::new(Vec::new(), w, h, opts).unwrap();
        for (f, d) in frames {
            rec.push_frame(f, w, h, *d).unwrap();
        }
        rec.finish().unwrap()
    }

    fn rgb_eq_exact(a: &[u8], b: &[u8]) -> bool {
        a.chunks_exact(4)
            .zip(b.chunks_exact(4))
            .all(|(p, q)| p[..3] == q[..3])
    }

    #[test]
    fn round_trip_is_exact_for_few_colors() {
        let frames: Vec<_> = (0..6)
            .map(|i| (scene(i * 3, 100 + i as u8), 5u16))
            .collect();
        let (bytes, s) = encode(&frames, 40, 30, GifOptions::default());
        assert_eq!(s.frames_quantized, 0);
        assert_eq!(s.truncated, None);
        let (w, h, dec) = decode(&bytes);
        assert_eq!((w, h), (40, 30));
        assert_eq!(dec.len(), 6);
        for (i, (canvas, delay)) in dec.iter().enumerate() {
            assert_eq!(*delay, 5);
            assert!(rgb_eq_exact(canvas, &frames[i].0), "frame {i} differs");
        }
        // The difference frames are smaller than the picture.
        assert!(s.bytes < 6 * 40 * 30);
    }

    #[test]
    fn round_trip_without_frame_difference() {
        let frames: Vec<_> = (0..4).map(|i| (scene(i * 5, 50), 2u16)).collect();
        let opts = GifOptions {
            frame_difference: false,
            ..GifOptions::default()
        };
        let (bytes, _) = encode(&frames, 40, 30, opts);
        let (_, _, dec) = decode(&bytes);
        assert_eq!(dec.len(), 4);
        for (i, (canvas, _)) in dec.iter().enumerate() {
            assert!(rgb_eq_exact(canvas, &frames[i].0));
        }
    }

    #[test]
    fn exactly_256_colors_is_exact() {
        let (w, h) = (16, 16);
        let mut f = Vec::new();
        for i in 0..256usize {
            f.extend_from_slice(&[i as u8, (255 - i) as u8, (i * 7 % 256) as u8, 255]);
        }
        // Second frame: change every pixel to another set of 256 colors (no transparency needed).
        let mut g = Vec::new();
        for i in 0..256usize {
            g.extend_from_slice(&[(i * 3 % 256) as u8, i as u8, 9, 255]);
        }
        let (bytes, s) = encode(
            &[(f.clone(), 3), (g.clone(), 3)],
            w,
            h,
            GifOptions::default(),
        );
        assert_eq!(s.frames_quantized, 0);
        let (_, _, dec) = decode(&bytes);
        assert!(rgb_eq_exact(&dec[0].0, &f));
        assert!(rgb_eq_exact(&dec[1].0, &g));
    }

    #[test]
    fn many_colors_are_quantized_within_a_stated_error() {
        // 64 x 64 smooth gradient with 4096 different colors.
        let (w, h) = (64usize, 64usize);
        let mut f = Vec::new();
        for y in 0..h {
            for x in 0..w {
                f.extend_from_slice(&[(x * 4) as u8, (y * 4) as u8, ((x + y) * 2) as u8, 255]);
            }
        }
        let (bytes, s) = encode(&[(f.clone(), 4)], w, h, GifOptions::default());
        assert_eq!(s.frames_quantized, 1);
        let (_, _, dec) = decode(&bytes);
        let max_err = dec[0]
            .0
            .chunks_exact(4)
            .zip(f.chunks_exact(4))
            .flat_map(|(p, q)| (0..3).map(move |c| (i32::from(p[c]) - i32::from(q[c])).abs()))
            .max()
            .unwrap();
        assert!(max_err <= MAX_QUANT_ERR, "max per-channel error {max_err}");
    }

    /// The per-channel error a 4096-color gradient may have after quantizing to 256 colors.
    const MAX_QUANT_ERR: i32 = 40;

    #[test]
    fn identical_frames_extend_the_delay() {
        let a = scene(0, 80);
        let b = scene(9, 80);
        let frames = vec![
            (a.clone(), 4),
            (a.clone(), 6),
            (a.clone(), 2),
            (b.clone(), 5),
            (b.clone(), 5),
        ];
        let (bytes, s) = encode(&frames, 40, 30, GifOptions::default());
        assert_eq!(s.frames_accepted, 5);
        assert_eq!(s.frames_written, 2);
        let (_, _, dec) = decode(&bytes);
        assert_eq!(dec.iter().map(|d| d.1).collect::<Vec<_>>(), vec![12, 10]);
        assert!(rgb_eq_exact(&dec[0].0, &a));
        assert!(rgb_eq_exact(&dec[1].0, &b));
    }

    #[test]
    fn a_very_long_hold_keeps_its_total() {
        let a = scene(0, 80);
        let frames: Vec<_> = (0..3).map(|_| (a.clone(), 40_000u16)).collect();
        let (bytes, _) = encode(&frames, 40, 30, GifOptions::default());
        let (_, _, dec) = decode(&bytes);
        let total: u32 = dec.iter().map(|d| u32::from(d.1)).sum();
        assert_eq!(total, 120_000);
        assert!(rgb_eq_exact(&dec.last().unwrap().0, &a));
    }

    #[test]
    fn zero_delay_becomes_one() {
        let (bytes, _) = encode(&[(scene(0, 1), 0)], 40, 30, GifOptions::default());
        assert_eq!(decode(&bytes).2[0].1, 1);
    }

    #[test]
    fn same_input_gives_the_same_bytes() {
        // Includes a quantized frame and difference frames.
        let (w, h) = (64usize, 64usize);
        let mut grad = Vec::new();
        for y in 0..h {
            for x in 0..w {
                grad.extend_from_slice(&[(x * 4) as u8, (y * 4) as u8, ((x + y) * 2) as u8, 255]);
            }
        }
        let mut grad2 = grad.clone();
        for p in grad2.chunks_exact_mut(4).take(500) {
            p[0] = p[0].wrapping_add(13);
        }
        let frames = vec![(grad.clone(), 3), (grad2, 3), (grad, 3)];
        let (a, _) = encode(&frames, w, h, GifOptions::default());
        let (b, _) = encode(&frames, w, h, GifOptions::default());
        assert_eq!(a, b);
    }

    #[test]
    fn frame_cap_truncates_and_keeps_a_valid_file() {
        let opts = GifOptions {
            max_frames: 3,
            ..GifOptions::default()
        };
        let mut rec = GifRecorder::new(Vec::new(), 40, 30, opts).unwrap();
        let mut statuses = Vec::new();
        for i in 0..5 {
            statuses.push(rec.push_frame(&scene(i, 7), 40, 30, 2).unwrap());
        }
        assert_eq!(statuses[2], PushStatus::Added);
        assert_eq!(statuses[3], PushStatus::Dropped(Truncation::FrameCap));
        assert_eq!(statuses[4], PushStatus::Dropped(Truncation::FrameCap));
        let (bytes, s) = rec.finish().unwrap();
        assert_eq!(s.truncated, Some(Truncation::FrameCap));
        assert_eq!((s.frames_accepted, s.frames_dropped), (3, 2));
        assert_eq!(decode(&bytes).2.len(), 3);
    }

    #[test]
    fn size_limit_truncates() {
        let opts = GifOptions {
            max_bytes: Some(300),
            warn_bytes: Some(100),
            ..GifOptions::default()
        };
        let mut rec = GifRecorder::new(Vec::new(), 40, 30, opts).unwrap();
        let mut dropped = false;
        for i in 0..30 {
            if let PushStatus::Dropped(why) = rec
                .push_frame(&scene(i % 30, (i * 5) as u8), 40, 30, 2)
                .unwrap()
            {
                assert_eq!(why, Truncation::SizeLimit);
                dropped = true;
            }
        }
        assert!(dropped);
        let (bytes, s) = rec.finish().unwrap();
        assert_eq!(s.truncated, Some(Truncation::SizeLimit));
        assert!(s.size_warning);
        assert_eq!(s.bytes as usize, bytes.len());
        assert!(!decode(&bytes).2.is_empty());
    }

    /// A file passes the size limit by at most two frames (the one written when the limit is
    /// seen and the one held back after it).
    #[test]
    fn size_limit_is_passed_by_at_most_two_frames() {
        let noise = |i: u32| -> Vec<u8> {
            let mut x = 0x9e37_79b9_u32.wrapping_mul(i + 1) | 1;
            (0..40 * 30 * 4)
                .map(|n| {
                    x ^= x << 13;
                    x ^= x >> 17;
                    x ^= x << 5;
                    if n % 4 == 3 {
                        255
                    } else {
                        (x >> 24) as u8 & 0xc0
                    }
                })
                .collect()
        };
        // The size of a frame, from a recording with no limit.
        let mut free = GifRecorder::new(Vec::new(), 40, 30, GifOptions::default()).unwrap();
        for i in 0..8 {
            free.push_frame(&noise(i), 40, 30, 2).unwrap();
        }
        let (all, _) = free.finish().unwrap();
        let frame = all.len() / 8 + 1;
        for limit in [frame as u64, 2 * frame as u64 + 10, 3 * frame as u64 - 5] {
            let opts = GifOptions {
                max_bytes: Some(limit),
                ..GifOptions::default()
            };
            let mut rec = GifRecorder::new(Vec::new(), 40, 30, opts).unwrap();
            for i in 0..8 {
                rec.push_frame(&noise(i), 40, 30, 2).unwrap();
            }
            let (bytes, s) = rec.finish().unwrap();
            assert_eq!(s.truncated, Some(Truncation::SizeLimit));
            assert!(
                bytes.len() as u64 <= limit + 2 * frame as u64,
                "limit {limit}: {} bytes, a frame is about {frame}",
                bytes.len()
            );
        }
    }

    #[test]
    fn bad_input_is_an_error_not_a_panic() {
        assert!(matches!(
            GifRecorder::new(Vec::new(), 0, 10, GifOptions::default()),
            Err(GifError::BadSize(_))
        ));
        assert!(matches!(
            GifRecorder::new(Vec::new(), 10, 0, GifOptions::default()),
            Err(GifError::BadSize(_))
        ));
        assert!(matches!(
            GifRecorder::new(Vec::new(), 70_000, 10, GifOptions::default()),
            Err(GifError::BadSize(_))
        ));
        let zero = GifOptions {
            downscale: 0,
            ..GifOptions::default()
        };
        assert!(matches!(
            GifRecorder::new(Vec::new(), 10, 10, zero),
            Err(GifError::BadOption(_))
        ));
        let mut rec = GifRecorder::new(Vec::new(), 4, 4, GifOptions::default()).unwrap();
        assert!(matches!(
            rec.push_frame(&[0; 3 * 3 * 4], 3, 3, 1),
            Err(GifError::BadFrame(_))
        ));
        assert!(matches!(
            rec.push_frame(&[0; 10], 4, 4, 1),
            Err(GifError::BadFrame(_))
        ));
        assert!(matches!(
            rec.push_frame(&[], 0, 0, 1),
            Err(GifError::BadFrame(_))
        ));
        // Still usable afterward.
        assert_eq!(
            rec.push_frame(&[9; 4 * 4 * 4], 4, 4, 1).unwrap(),
            PushStatus::Added
        );
        rec.finish().unwrap();
    }

    #[test]
    fn downscale_averages_blocks() {
        // 5 x 3 input, factor 2 -> 3 x 2 output; the last column and row are partial blocks.
        let (w, h) = (5usize, 3usize);
        let mut f = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let v = if (x + y) % 2 == 0 { 200 } else { 100 };
                f.extend_from_slice(&[v, v, v, 255]);
            }
        }
        let opts = GifOptions {
            downscale: 2,
            ..GifOptions::default()
        };
        let (bytes, s) = encode(&[(f, 1)], w, h, opts);
        assert_eq!((s.width, s.height), (3, 2));
        let (dw, dh, dec) = decode(&bytes);
        assert_eq!((dw, dh), (3, 2));
        // Top-left block is 200,100,100,200: average 150.
        assert_eq!(&dec[0].0[..3], &[150, 150, 150]);
        // Right edge, top: pixels (4,0)=200 and (4,1)=100: average 150.
        assert_eq!(&dec[0].0[2 * 4..2 * 4 + 3], &[150, 150, 150]);
        // Corner block is the single pixel (4,2) = 200.
        let last = (1 * 3 + 2) * 4;
        assert_eq!(&dec[0].0[last..last + 3], &[200, 200, 200]);
    }

    #[test]
    fn writes_a_file() {
        let dir = std::env::temp_dir().join(format!("logos-gif-out-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.gif");
        let mut rec = GifRecorder::create(&path, 40, 30, GifOptions::default()).unwrap();
        rec.push_frame(&scene(0, 1), 40, 30, 3).unwrap();
        rec.push_frame(&scene(4, 1), 40, 30, 3).unwrap();
        let s = rec.finish_summary().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(s.bytes as usize, bytes.len());
        assert_eq!(decode(&bytes).2.len(), 2);
        std::fs::remove_dir_all(&dir).ok();
    }
}
