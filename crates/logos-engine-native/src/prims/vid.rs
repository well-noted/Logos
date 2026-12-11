//! The `vid` extension's primitives, from its documentation, research
//! into its source (facts only, no code taken) and NetLogo 7.0.4's answers
//! (`crates/logos-native-bridge/tests/vid.rs`). A video source is a movie or a camera, which
//! the host opens ([`VideoHost`], [`crate::Model::set_video_host`]): NetLogo opens them only
//! in its window, and run headless finds no camera and no movie, as the engine does without a
//! host. The recorder works everywhere: frames of the view or the source, scaled to its size,
//! saved as an MP4 file (`logos-video`).

use std::path::{Path, PathBuf};

use crate::code::Node;
use crate::eval::{Env, Error, Exec, Flow, Machine, Result, UserAnswer, UserRequest};
use crate::value::Value;

use super::Prim;
use super::exchange::failed;
use super::images::{Image, mul8};

/// A `vid:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VidOp {
    CameraNames,
    CameraOpen,
    CameraSelect,
    CaptureImage,
    Close,
    HidePlayer,
    MovieOpen,
    MovieOpenRemote,
    MovieSelect,
    RecorderStatus,
    RecordInterface,
    RecordSource,
    RecordView,
    ResetRecorder,
    SaveRecording,
    SetTime,
    ShowPlayer,
    Start,
    StartRecorder,
    Status,
    Stop,
}

const NAMES: &[(&str, VidOp)] = &[
    ("vid:camera-names", VidOp::CameraNames),
    ("vid:camera-open", VidOp::CameraOpen),
    ("vid:camera-select", VidOp::CameraSelect),
    ("vid:capture-image", VidOp::CaptureImage),
    ("vid:close", VidOp::Close),
    ("vid:hide-player", VidOp::HidePlayer),
    ("vid:movie-open", VidOp::MovieOpen),
    ("vid:movie-open-remote", VidOp::MovieOpenRemote),
    ("vid:movie-select", VidOp::MovieSelect),
    ("vid:recorder-status", VidOp::RecorderStatus),
    ("vid:record-interface", VidOp::RecordInterface),
    ("vid:record-source", VidOp::RecordSource),
    ("vid:record-view", VidOp::RecordView),
    ("vid:reset-recorder", VidOp::ResetRecorder),
    ("vid:save-recording", VidOp::SaveRecording),
    ("vid:set-time", VidOp::SetTime),
    ("vid:show-player", VidOp::ShowPlayer),
    ("vid:start", VidOp::Start),
    ("vid:start-recorder", VidOp::StartRecorder),
    ("vid:status", VidOp::Status),
    ("vid:stop", VidOp::Stop),
];

impl VidOp {
    /// The `vid:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<VidOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| *n)
            .expect("every op has a name")
    }
}

/// A picture from a video source: its width, height and RGBA pixels row by row from the
/// top, and whether it is opaque (a camera's frames are; a movie's frames are taken with
/// alpha).
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub opaque: bool,
}

/// A movie or a camera the host opened. A camera starts playing; a movie starts stopped.
pub trait VideoSource: Send {
    fn play(&mut self);
    /// Stops it: a stopped source gives the same picture each time.
    fn stop(&mut self);
    fn is_playing(&self) -> bool;
    /// The picture now.
    fn capture(&mut self) -> std::result::Result<Picture, String>;
    /// Moves a movie to `seconds` from its start; false when that is before its start or past
    /// its end. A camera takes no time.
    fn set_time(&mut self, seconds: f64) -> bool;
}

/// Why a movie can't be opened, besides its not being found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovieError {
    /// A file the system can't read as a movie.
    Format,
    /// An address of a kind the host doesn't open.
    Protocol,
}

/// What a movie's opening gives: the movie, or none found, or why it can't be read.
pub type Opened = std::result::Result<Option<Box<dyn VideoSource>>, MovieError>;

/// The host that opens the `vid` extension's movies and cameras (the app).
pub trait VideoHost: Send {
    /// The system's cameras, by name.
    fn camera_names(&mut self) -> Vec<String>;
    /// The camera `name`, started; `None` when there is none of that name or it won't open.
    fn open_camera(&mut self, name: &str) -> Option<Box<dyn VideoSource>>;
    /// The movie in the file at `path`; `None` when there is no such file.
    fn open_movie(&mut self, path: &Path) -> Opened;
    /// The movie at the address `uri`.
    fn open_remote(&mut self, uri: &str) -> Opened;
}

/// The video host [`crate::eval::Io`] keeps.
pub struct VideoHostBox(pub Box<dyn VideoHost>);

impl std::fmt::Debug for VideoHostBox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VideoHost")
    }
}

/// The extension's state in a model: its source, and its recorder.
#[derive(Default)]
pub(crate) struct Vid {
    source: Option<Box<dyn VideoSource>>,
    recorder: Recorder,
}

impl std::fmt::Debug for Vid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vid")
            .field("source", &self.source.is_some())
            .field("recording", &self.recorder.recording)
            .finish()
    }
}

/// The recorder: whether it is recording, the size of its frames (the first frame's, or the
/// size it was started with, each rounded up to even), and the recording so far.
#[derive(Default)]
struct Recorder {
    recording: bool,
    size: Option<(u32, u32)>,
    movie: Option<logos_video::Recording>,
}

impl Recorder {
    fn reset(&mut self) {
        *self = Recorder::default();
    }

    /// A frame: the picture scaled to the recording's size (each pixel the nearest), over
    /// black where it isn't opaque.
    fn add(&mut self, picture: &Image) -> Result<()> {
        if !self.recording {
            return Err(failed("vid: recorder not started"));
        }
        let (width, height) = *self
            .size
            .get_or_insert((even(picture.width), even(picture.height)));
        let mut rgb = Vec::with_capacity(3 * width as usize * height as usize);
        for y in 0..height {
            let sy = nearest(y, height, picture.height);
            for x in 0..width {
                let sx = nearest(x, width, picture.width);
                let [r, g, b, a] = picture.pixel(sx, sy);
                rgb.extend_from_slice(&[mul8(r, a), mul8(g, a), mul8(b, a)]);
            }
        }
        let movie = match &mut self.movie {
            Some(movie) => movie,
            None => self.movie.insert(
                logos_video::Recording::new(width, height)
                    .map_err(|e| failed(format!("vid: {e}")))?,
            ),
        };
        movie.add(&rgb).map_err(|e| failed(format!("vid: {e}")))
    }
}

/// A size rounded up to even, as H.264's pictures need.
fn even(n: u32) -> u32 {
    n + n % 2
}

/// The source pixel nearest the center of pixel `d` of `to`, from `from`.
fn nearest(d: u32, to: u32, from: u32) -> u32 {
    ((u64::from(d) * 2 + 1) * u64::from(from) / (2 * u64::from(to))).min(u64::from(from) - 1) as u32
}

fn no_source() -> Error {
    failed("vid: no selected source")
}

impl Machine<'_> {
    fn vid(&mut self) -> &mut Vid {
        self.io.vid.get_or_insert_default()
    }

    /// Replaces the source, closing the one before, as the extension's sources are set.
    fn set_source(&mut self, source: Option<Box<dyn VideoSource>>) {
        self.vid().source = source;
    }

    fn camera_names(&mut self) -> Vec<String> {
        self.io
            .video_host
            .as_mut()
            .map(|h| h.0.camera_names())
            .unwrap_or_default()
    }

    fn open_camera(&mut self, name: &str) -> Option<Box<dyn VideoSource>> {
        self.io.video_host.as_mut()?.0.open_camera(name)
    }

    /// A movie at `path` as the source, or the extension's error.
    fn open_movie(&mut self, path: &Path) -> Result<()> {
        let opened = match self.io.video_host.as_mut() {
            Some(host) => host.0.open_movie(path),
            None => Ok(None),
        };
        self.movie_opened(opened)
    }

    fn movie_opened(&mut self, opened: Opened) -> Result<()> {
        match opened {
            Ok(movie) => {
                let found = movie.is_some();
                self.set_source(movie);
                if found {
                    Ok(())
                } else {
                    Err(failed("vid: no movie found"))
                }
            }
            Err(MovieError::Format) => Err(failed("vid: format not supported")),
            Err(MovieError::Protocol) => Err(failed("vid: protocol not supported")),
        }
    }

    /// The source's picture now, as a picture of the engine's.
    fn capture(&mut self) -> Result<(Image, bool)> {
        let source = self.vid().source.as_mut().ok_or_else(no_source)?;
        let picture = source.capture().map_err(|e| failed(format!("vid: {e}")))?;
        Ok((
            Image {
                width: picture.width,
                height: picture.height,
                rgba: picture.rgba,
                gray: false,
            },
            picture.opaque,
        ))
    }

    /// The width and height given to `capture-image`, `start-recorder` or `show-player`: none,
    /// or both; any other number of inputs is `bad`.
    fn size_args(
        &mut self,
        prim: Prim,
        args: &[Node],
        env: Env,
        bad: &str,
    ) -> Result<Option<(f64, f64)>> {
        match args.len() {
            0 => Ok(None),
            2 => Ok(Some((
                self.number_arg(prim, args, 0, env)?,
                self.number_arg(prim, args, 1, env)?,
            ))),
            _ => Err(failed(bad)),
        }
    }

    pub(super) fn exec_vid(&mut self, op: VidOp, args: &[Node], env: Env) -> Exec {
        let prim = Prim::Vid(op);
        match op {
            VidOp::CameraOpen => {
                let name = match args.len() {
                    0 => match self.camera_names().into_iter().next() {
                        Some(name) => name,
                        None => return Err(failed("vid: no cameras found")),
                    },
                    _ => self.string_arg(prim, args, 0, env)?.to_string(),
                };
                self.vid().source = None;
                match self.open_camera(&name) {
                    Some(camera) => self.set_source(Some(camera)),
                    None => return Err(failed(format!("vid: camera \"{name}\" not found"))),
                }
            }
            // NetLogo asks in its window; run headless, as here without one, it asks nothing.
            VidOp::CameraSelect => {
                let names = self.camera_names();
                if names.is_empty() {
                    return Err(failed("vid: no cameras found"));
                }
                self.vid().source = None;
                let Some(dialog) = self.io.user_dialog.as_mut() else {
                    return Ok(Flow::Next);
                };
                let request =
                    UserRequest::OneOf("Choose a camera from the list".into(), names.clone());
                match (dialog.0)(request) {
                    UserAnswer::Choice(i) => {
                        let camera = names.get(i).and_then(|name| self.open_camera(name));
                        self.set_source(camera);
                    }
                    UserAnswer::Halt => return Err(Error::Halted),
                    _ => {}
                }
            }
            VidOp::MovieOpen => {
                let given = self.string_arg(prim, args, 0, env)?;
                let path = self.path(&given);
                self.open_movie(&path)?;
            }
            VidOp::MovieOpenRemote => {
                let uri = self.string_arg(prim, args, 0, env)?;
                let opened = match self.io.video_host.as_mut() {
                    Some(host) => host.0.open_remote(&uri),
                    None => Ok(None),
                };
                self.movie_opened(opened)?;
            }
            VidOp::MovieSelect => {
                let Some(dialog) = self.io.user_dialog.as_mut() else {
                    return Ok(Flow::Next);
                };
                match (dialog.0)(UserRequest::File) {
                    UserAnswer::Path(Some(path)) => {
                        let path = PathBuf::from(path);
                        let opened = match self.io.video_host.as_mut() {
                            Some(host) => host.0.open_movie(&path),
                            None => Ok(None),
                        };
                        match opened {
                            Ok(movie) => self.set_source(movie),
                            Err(MovieError::Format) => {
                                return Err(failed("vid: format not supported"));
                            }
                            Err(MovieError::Protocol) => {
                                return Err(failed("vid: protocol not supported"));
                            }
                        }
                    }
                    UserAnswer::Halt => return Err(Error::Halted),
                    _ => {}
                }
            }
            VidOp::Close => self.set_source(None),
            VidOp::Start => self.vid().source.as_mut().ok_or_else(no_source)?.play(),
            VidOp::Stop => {
                if let Some(source) = self.vid().source.as_mut() {
                    source.stop();
                }
            }
            // Whole seconds, toward 0.
            VidOp::SetTime => {
                if self.vid().source.is_none() {
                    return Err(no_source());
                }
                let seconds = self.number_arg(prim, args, 0, env)?;
                let whole = seconds as i64 as f64;
                let source = self.vid().source.as_mut().ok_or_else(no_source)?;
                if !source.set_time(whole) {
                    return Err(failed("vid: invalid time"));
                }
            }
            // The player is a window of NetLogo's; the engine has none, as NetLogo run
            // headless shows none.
            VidOp::ShowPlayer => {
                if let Some((w, h)) =
                    self.size_args(prim, args, env, "show-player expected 2 arguments")?
                    && (w <= 0.0 || h <= 0.0)
                {
                    return Err(failed("vid: invalid dimensions"));
                }
            }
            VidOp::HidePlayer => {}
            VidOp::StartRecorder => {
                let recorder = &mut self.vid().recorder;
                if recorder.recording {
                    return Err(failed("vid: recorder already started"));
                }
                recorder.recording = true;
                if args.len() >= 2 {
                    let w = self.number_arg(prim, args, 0, env)? as i32;
                    let h = self.number_arg(prim, args, 1, env)? as i32;
                    if w <= 0 || h <= 0 {
                        return Err(failed("vid: invalid dimensions"));
                    }
                    let recorder = &mut self.vid().recorder;
                    recorder
                        .size
                        .get_or_insert((even(w as u32), even(h as u32)));
                }
            }
            VidOp::ResetRecorder => self.vid().recorder.reset(),
            VidOp::RecordView => {
                if !self.vid().recorder.recording {
                    return Err(failed("vid: recorder not started"));
                }
                let view = self.view_picture(prim)?;
                self.vid().recorder.add(&view)?;
            }
            VidOp::RecordSource => {
                if !self.vid().recorder.recording {
                    return Err(failed("vid: recorder not started"));
                }
                let (picture, _) = self.capture()?;
                self.vid().recorder.add(&picture)?;
            }
            // The interface's picture needs NetLogo's window.
            VidOp::RecordInterface => {
                if !self.vid().recorder.recording {
                    return Err(failed("vid: recorder not started"));
                }
                return Err(failed("vid: export interface not supported"));
            }
            VidOp::SaveRecording => {
                let given = self.string_arg(prim, args, 0, env)?;
                let name = format!("{}.mp4", given.strip_suffix(".mp4").unwrap_or(&given));
                let path = self.path(&name);
                let recorder = &mut self.vid().recorder;
                if !recorder.recording {
                    return Err(failed("vid: recorder not started"));
                }
                let folder = std::path::absolute(&path)
                    .ok()
                    .and_then(|p| p.parent().map(Path::to_path_buf));
                if !folder.is_some_and(|f| f.is_dir()) {
                    return Err(failed("vid: no such directory"));
                }
                let movie = recorder.movie.take();
                recorder.reset();
                let Some(movie) = movie else {
                    return Err(failed("vid: no frames recorded"));
                };
                // Windows' encoder compresses it where there is one, else Logos's own
                // writer saves it uncompressed; the output says which.
                let writer = movie.save(&path).map_err(|e| failed(format!("vid: {e}")))?;
                self.io.print(
                    &format!("vid: saved {} as {writer}.\n", path.display()),
                    false,
                );
            }
            _ => unreachable!("{op:?} is a reporter"),
        }
        Ok(Flow::Next)
    }

    pub(super) fn eval_vid(&mut self, op: VidOp, args: &[Node], env: Env) -> Result<Value> {
        let prim = Prim::Vid(op);
        Ok(match op {
            VidOp::CameraNames => Value::list(
                self.camera_names()
                    .iter()
                    .map(|n| Value::string(n))
                    .collect(),
            ),
            VidOp::Status => Value::string(match &self.vid().source {
                Some(source) if source.is_playing() => "playing",
                Some(_) => "stopped",
                None => "inactive",
            }),
            VidOp::RecorderStatus => Value::string(if self.vid().recorder.recording {
                "recording"
            } else {
                "inactive"
            }),
            // Scaled, each pixel the nearest, to a picture with alpha, as Java scales it by
            // default.
            VidOp::CaptureImage => {
                let (picture, opaque) = self.capture()?;
                match self.size_args(prim, args, env, "vid: invalid dimensions")? {
                    None => super::bitmap::picture_value(picture, opaque),
                    Some((w, h)) if w > 0.0 && h > 0.0 => {
                        let (w, h) = ((w as i32).max(1) as u32, (h as i32).max(1) as u32);
                        let mut rgba = Vec::with_capacity(4 * w as usize * h as usize);
                        for y in 0..h {
                            let sy = nearest(y, h, picture.height);
                            for x in 0..w {
                                let sx = nearest(x, w, picture.width);
                                rgba.extend_from_slice(&picture.pixel(sx, sy));
                            }
                        }
                        let scaled = Image {
                            width: w,
                            height: h,
                            rgba,
                            gray: false,
                        };
                        super::bitmap::picture_value(scaled, false)
                    }
                    Some(_) => return Err(failed("vid: invalid dimensions")),
                }
            }
            _ => unreachable!("{op:?} is a command"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_pixels_and_even_sizes() {
        assert_eq!(
            (0..4).map(|d| nearest(d, 4, 2)).collect::<Vec<_>>(),
            [0, 0, 1, 1]
        );
        assert_eq!((0..2).map(|d| nearest(d, 2, 5)).collect::<Vec<_>>(), [1, 3]);
        assert_eq!((even(5), even(6)), (6, 6));
    }
}
