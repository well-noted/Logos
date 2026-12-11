//! Movies and cameras on Windows, read through Media Foundation, the system's media framework:
//! its source reader decodes a movie file (any kind Windows plays: MP4 with H.264, and others)
//! or a camera's frames, converted to 32-bit RGB by its video processor.

use std::path::Path;
use std::time::{Duration, Instant};

use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFAttributes, IMFMediaSource, IMFSourceReader,
    MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE,
    MF_MT_GEOMETRIC_APERTURE, MF_MT_MAJOR_TYPE, MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_SUBTYPE,
    MF_PD_DURATION, MF_SOURCE_READER_ALL_STREAMS, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
    MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_SOURCE_READER_MEDIASOURCE,
    MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM,
    MF_SOURCE_READERF_ERROR, MF_VERSION, MFCreateAttributes, MFCreateMediaType,
    MFCreateSourceReaderFromMediaSource, MFCreateSourceReaderFromURL, MFEnumDeviceSources,
    MFMediaType_Video, MFSTARTUP_FULL, MFStartup, MFVideoFormat_RGB32,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::Variant::VT_I8;
use windows::core::{GUID, HSTRING, PWSTR};

/// A frame: its width, height, and RGBA pixels row by row from the top (opaque).
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Starts COM and Media Foundation on this thread, the first time a thread asks; they stay
/// started for the thread's life.
pub(crate) fn start() -> Result<(), String> {
    thread_local! {
        static STARTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if STARTED.get() {
        return Ok(());
    }
    unsafe {
        // A thread whose COM was started otherwise keeps it; Media Foundation works in either.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(|e| e.message())?;
    }
    STARTED.set(true);
    Ok(())
}

/// The pictures a source reader gives: their size and stride, and the part of them shown
/// (left, top, width, height).
#[derive(Debug, Clone, Copy)]
struct Format {
    width: u32,
    height: u32,
    stride: i32,
    shown: (u32, u32, u32, u32),
}

/// The part of a media type's pictures that is shown, from its aperture, when it has one: a
/// decoder gives whole macroblocks, 16 pixels a side, and the aperture crops them to the
/// movie's own size.
fn aperture(
    t: &windows::Win32::Media::MediaFoundation::IMFMediaType,
) -> Option<(u32, u32, u32, u32)> {
    // An MFVideoArea: the offsets as MFOffset (a fraction, then a whole i16), then a SIZE.
    let mut area = [0u8; 16];
    for key in [&MF_MT_MINIMUM_DISPLAY_APERTURE, &MF_MT_GEOMETRIC_APERTURE] {
        let mut len = 0u32;
        if unsafe { t.GetBlob(key, &mut area, Some(&mut len)) }.is_ok() && len == 16 {
            let x = i16::from_le_bytes([area[2], area[3]]);
            let y = i16::from_le_bytes([area[6], area[7]]);
            let w = i32::from_le_bytes(area[8..12].try_into().ok()?);
            let h = i32::from_le_bytes(area[12..16].try_into().ok()?);
            if x >= 0 && y >= 0 && w > 0 && h > 0 {
                return Some((x as u32, y as u32, w as u32, h as u32));
            }
        }
    }
    None
}

/// A source reader's first video stream, set to give 32-bit RGB: its size and stride.
fn rgb_output(reader: &IMFSourceReader) -> Result<Format, String> {
    let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    unsafe {
        reader
            .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
            .map_err(|e| e.message())?;
        reader
            .SetStreamSelection(stream, true)
            .map_err(|e| e.message())?;
        let wanted = MFCreateMediaType().map_err(|e| e.message())?;
        wanted
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| e.message())?;
        wanted
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
            .map_err(|e| e.message())?;
        reader
            .SetCurrentMediaType(stream, None, &wanted)
            .map_err(|e| e.message())?;
    }
    format(reader)
}

/// The size and stride of the frames a source reader's first video stream gives now, and the
/// part shown: the current type's aperture, else the stream's own (the decoder's), within the
/// pictures.
fn format(reader: &IMFSourceReader) -> Result<Format, String> {
    let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    unsafe {
        let current = reader
            .GetCurrentMediaType(stream)
            .map_err(|e| e.message())?;
        let size = current
            .GetUINT64(&MF_MT_FRAME_SIZE)
            .map_err(|e| e.message())?;
        let (width, height) = ((size >> 32) as u32, size as u32);
        let stride = current
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .map(|s| s as i32)
            .unwrap_or(4 * width as i32);
        let shown = aperture(&current)
            .or_else(|| {
                reader
                    .GetNativeMediaType(stream, 0)
                    .ok()
                    .and_then(|native| aperture(&native))
            })
            .filter(|&(x, y, w, h)| x + w <= width && y + h <= height)
            .unwrap_or((0, 0, width, height));
        Ok(Format {
            width,
            height,
            stride,
            shown,
        })
    }
}

/// Attributes that let the source reader convert the video to RGB.
fn processing() -> Result<IMFAttributes, String> {
    unsafe {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1).map_err(|e| e.message())?;
        let attributes = attributes.ok_or("no attributes")?;
        attributes
            .SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)
            .map_err(|e| e.message())?;
        Ok(attributes)
    }
}

/// A source reader giving RGB frames: the next frame, with its time from the start in
/// hundreds of nanoseconds; `None` at the end.
struct Reader {
    reader: IMFSourceReader,
    format: Format,
}

// Media Foundation's source reader may be used from any thread of the process; each thread
// that uses it starts COM first (`start`).
unsafe impl Send for Reader {}

impl Reader {
    fn new(reader: IMFSourceReader) -> Result<Reader, String> {
        let format = rgb_output(&reader)?;
        Ok(Reader { reader, format })
    }

    fn next(&mut self) -> Result<Option<(i64, Frame)>, String> {
        start()?;
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        loop {
            let (mut flags, mut time, mut sample) = (0u32, 0i64, None);
            unsafe {
                self.reader
                    .ReadSample(
                        stream,
                        0,
                        None,
                        Some(&mut flags),
                        Some(&mut time),
                        Some(&mut sample),
                    )
                    .map_err(|e| e.message())?;
            }
            if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
                return Err("the movie can't be read".into());
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Ok(None);
            }
            // The decoder settles the frames' format with the first: their size may change.
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                self.format = format(&self.reader)?;
            }
            // A sample may be missing (a gap in the stream); read on.
            let Some(sample) = sample else {
                continue;
            };
            let frame = unsafe { self.frame(&sample)? };
            return Ok(Some((time, frame)));
        }
    }

    /// The sample's pixels shown: BGRX rows, top-down for a positive stride, as RGBA.
    unsafe fn frame(
        &self,
        sample: &windows::Win32::Media::MediaFoundation::IMFSample,
    ) -> Result<Frame, String> {
        unsafe {
            let buffer = sample
                .ConvertToContiguousBuffer()
                .map_err(|e| e.message())?;
            let (mut data, mut len) = (std::ptr::null_mut(), 0u32);
            buffer
                .Lock(&mut data, None, Some(&mut len))
                .map_err(|e| e.message())?;
            let bytes = std::slice::from_raw_parts(data, len as usize);
            let f = self.format;
            let (full_w, full_h) = (f.width as usize, f.height as usize);
            let (x0, y0) = (f.shown.0 as usize, f.shown.1 as usize);
            let (w, h) = (f.shown.2 as usize, f.shown.3 as usize);
            let row = f.stride.unsigned_abs() as usize;
            let mut rgba = vec![0u8; 4 * w * h];
            if row >= 4 * full_w && bytes.len() >= row * full_h {
                for y in 0..h {
                    let from = if f.stride >= 0 {
                        y0 + y
                    } else {
                        full_h - 1 - (y0 + y)
                    };
                    let line = &bytes[from * row + 4 * x0..from * row + 4 * (x0 + w)];
                    for (out, bgrx) in rgba[4 * y * w..4 * (y + 1) * w]
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(line.as_chunks::<4>().0)
                    {
                        *out = [bgrx[2], bgrx[1], bgrx[0], 255];
                    }
                }
            }
            let _ = buffer.Unlock();
            Ok(Frame {
                width: w as u32,
                height: h as u32,
                rgba,
            })
        }
    }

    /// Moves the reader to `time`, in hundreds of nanoseconds.
    fn seek(&mut self, time: i64) -> Result<(), String> {
        start()?;
        let mut position = PROPVARIANT::default();
        unsafe {
            let inner = &mut *position.Anonymous.Anonymous;
            inner.vt = VT_I8;
            inner.Anonymous.hVal = time;
            self.reader
                .SetCurrentPosition(&GUID::zeroed(), &position)
                .map_err(|e| e.message())
        }
    }
}

/// A movie file, read a frame at a time at the time it is asked for.
pub struct Movie {
    reader: Reader,
    /// Its length, in hundreds of nanoseconds.
    length: i64,
    /// Where it was stopped, or when it was started from where.
    position: i64,
    started: Option<Instant>,
    /// The frame last read and its time, and the frame read after it, when that one's time
    /// hadn't come.
    last: Option<(i64, Frame)>,
    peeked: Option<(i64, Frame)>,
}

impl Movie {
    /// The movie in the file at `path`: an error when the system can't read it as one.
    pub fn open(path: &Path) -> Result<Movie, String> {
        start()?;
        let url = HSTRING::from(path.as_os_str());
        let attributes = processing()?;
        let reader =
            unsafe { MFCreateSourceReaderFromURL(&url, &attributes) }.map_err(|e| e.message())?;
        let length = unsafe {
            reader
                .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
                .map(|v| v.Anonymous.Anonymous.Anonymous.hVal)
                .unwrap_or(0)
        };
        Ok(Movie {
            reader: Reader::new(reader)?,
            length,
            position: 0,
            started: None,
            last: None,
            peeked: None,
        })
    }

    /// Its length.
    pub fn length(&self) -> Duration {
        Duration::from_nanos(self.length.max(0) as u64 * 100)
    }

    pub fn play(&mut self) {
        if self.started.is_none() {
            self.started = Some(Instant::now());
        }
    }

    pub fn stop(&mut self) {
        self.position = self.now();
        self.started = None;
    }

    pub fn is_playing(&self) -> bool {
        self.started.is_some()
    }

    /// Where it is now, in hundreds of nanoseconds: playing, it moves on with the clock, to
    /// its end.
    fn now(&self) -> i64 {
        let gone = self
            .started
            .map_or(0, |s| (s.elapsed().as_nanos() / 100) as i64);
        (self.position + gone).min(self.length.max(0))
    }

    /// Moves it to `seconds` from its start: false before its start or past its end.
    pub fn set_time(&mut self, seconds: f64) -> bool {
        let time = (seconds * 1e7) as i64;
        if seconds < 0.0 || time > self.length {
            return false;
        }
        self.position = time;
        if self.started.is_some() {
            self.started = Some(Instant::now());
        }
        true
    }

    /// The frame showing now: the last one at or before the time. The reader reads on from
    /// the frame before when the time is a little later; else it seeks (to the key frame
    /// before the time) and reads on from there.
    pub fn frame(&mut self) -> Result<Frame, String> {
        let now = self.now();
        let near = self
            .last
            .as_ref()
            .is_some_and(|(t, _)| *t <= now && now - t < 30_000_000);
        if !near {
            self.reader.seek(now)?;
            self.last = None;
            self.peeked = None;
        }
        loop {
            let next = match self.peeked.take() {
                Some(frame) => Some(frame),
                None => self.reader.next()?,
            };
            match next {
                Some((time, frame)) if time <= now || self.last.is_none() => {
                    self.last = Some((time, frame));
                    if time >= now {
                        break;
                    }
                }
                // The frame after the time: kept for a later time.
                Some(later) => {
                    self.peeked = Some(later);
                    break;
                }
                None => break,
            }
        }
        self.last
            .as_ref()
            .map(|(_, f)| f.clone())
            .ok_or_else(|| "the movie has no frames".to_string())
    }
}

/// The system's cameras: each one's name, and its activation object.
fn cameras() -> Result<Vec<(String, IMFActivate)>, String> {
    start()?;
    unsafe {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1).map_err(|e| e.message())?;
        let attributes = attributes.ok_or("no attributes")?;
        attributes
            .SetGUID(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
            )
            .map_err(|e| e.message())?;
        let (mut list, mut count) = (std::ptr::null_mut(), 0u32);
        MFEnumDeviceSources(&attributes, &mut list, &mut count).map_err(|e| e.message())?;
        let mut out = Vec::new();
        for i in 0..count as usize {
            if let Some(activate) = (*list.add(i)).take() {
                let (mut name, mut len) = (PWSTR::null(), 0u32);
                if activate
                    .GetAllocatedString(&MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, &mut name, &mut len)
                    .is_ok()
                {
                    out.push((name.to_string().unwrap_or_default(), activate));
                    CoTaskMemFree(Some(name.0 as *const _));
                }
            }
        }
        CoTaskMemFree(Some(list as *const _));
        Ok(out)
    }
}

/// The names of the system's cameras.
pub fn camera_names() -> Vec<String> {
    cameras()
        .map(|c| c.into_iter().map(|(name, _)| name).collect())
        .unwrap_or_default()
}

/// A camera, giving the frame it sees each time it is asked.
pub struct Camera {
    reader: Reader,
}

impl Camera {
    /// The camera `name`, started.
    pub fn open(name: &str) -> Result<Camera, String> {
        let (_, activate) = cameras()?
            .into_iter()
            .find(|(n, _)| n == name)
            .ok_or_else(|| format!("no camera named {name}"))?;
        unsafe {
            let source: IMFMediaSource = activate.ActivateObject().map_err(|e| e.message())?;
            let attributes = processing()?;
            let reader = MFCreateSourceReaderFromMediaSource(&source, &attributes)
                .map_err(|e| e.message())?;
            Ok(Camera {
                reader: Reader::new(reader)?,
            })
        }
    }

    /// The frame the camera sees now.
    pub fn frame(&mut self) -> Result<Frame, String> {
        self.reader
            .next()?
            .map(|(_, f)| f)
            .ok_or_else(|| "the camera stopped".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mp4;

    #[test]
    fn a_movie_read_back_at_its_times() {
        // Four frames a 25th of a second each: red, green, blue, and a gradient; 64 by 48, as
        // Windows' H.264 decoder reads no pictures much smaller (ours of any size play
        // elsewhere).
        let (w, h) = (64u32, 48u32);
        let colors: Vec<Vec<u8>> = (0..4)
            .map(|f| {
                (0..w * h)
                    .flat_map(|i| match f {
                        0 => [220, 20, 20],
                        1 => [20, 220, 20],
                        2 => [20, 20, 220],
                        _ => [(i % w * 4) as u8, (i / w * 5) as u8, 128],
                    })
                    .collect()
            })
            .collect();
        let frames: Vec<mp4::Frame> = colors
            .iter()
            .map(|rgb| mp4::Frame {
                width: w,
                height: h,
                rgb,
            })
            .collect();
        let path =
            std::env::temp_dir().join(format!("logos-media-test-{}.mp4", std::process::id()));
        std::fs::write(&path, mp4::mp4(w, h, &frames)).unwrap();
        let mut movie = Movie::open(&path).expect("Media Foundation reads the movie");
        assert_eq!(movie.length(), Duration::from_millis(160));
        let near = |a: u8, b: u8| a.abs_diff(b) <= 6;
        let check = |frame: &Frame, rgb: &[u8]| {
            assert_eq!((frame.width, frame.height), (w, h));
            for (i, px) in frame.rgba.as_chunks::<4>().0.iter().enumerate() {
                let want = &rgb[3 * i..3 * i + 3];
                assert!(
                    near(px[0], want[0]) && near(px[1], want[1]) && near(px[2], want[2]),
                    "pixel {i}: {px:?} for {want:?}"
                );
            }
        };
        check(&movie.frame().unwrap(), &colors[0]);
        assert!(movie.set_time(0.1));
        check(&movie.frame().unwrap(), &colors[2]);
        assert!(movie.set_time(0.05));
        check(&movie.frame().unwrap(), &colors[1]);
        assert!(movie.set_time(0.13));
        check(&movie.frame().unwrap(), &colors[3]);
        assert!(!movie.set_time(-1.0));
        assert!(!movie.set_time(1.0));
        assert!(!movie.is_playing());
        movie.play();
        assert!(movie.is_playing());
        drop(movie);
        let _ = std::fs::remove_file(&path);
        assert!(Movie::open(Path::new("C:/no/such/movie.mp4")).is_err());
    }

    /// A movie whose size isn't whole macroblocks is read at its own size, not the decoder's.
    #[test]
    fn a_movie_is_read_at_its_own_size() {
        let (w, h) = (100u32, 62u32);
        let rgb: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                if i % w < 50 {
                    [200, 30, 30]
                } else {
                    [30, 30, 200]
                }
            })
            .collect();
        let frame = mp4::Frame {
            width: w,
            height: h,
            rgb: &rgb,
        };
        let path =
            std::env::temp_dir().join(format!("logos-media-size-{}.mp4", std::process::id()));
        std::fs::write(&path, mp4::mp4(w, h, &[frame])).unwrap();
        let got = Movie::open(&path).unwrap().frame().unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!((got.width, got.height), (w, h));
        // The right edge is the right half's blue, not the decoder's padding.
        let edge = &got.rgba[4 * (w as usize * 30 + 99)..][..3];
        assert!(edge[2] > 150 && edge[0] < 80, "{edge:?}");
    }

    /// Lists the cameras without opening any.
    #[test]
    fn camera_names_are_listed() {
        let names = camera_names();
        assert!(names.iter().all(|n| !n.is_empty()), "{names:?}");
    }
}
