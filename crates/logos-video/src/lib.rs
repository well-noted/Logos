//! Video for the `vid` extension: recordings saved as MP4 files of H.264
//! video ([`Recording`]), compressed by Windows' own encoder through Media Foundation where
//! there is one (the `media` feature), else written in Rust ([`mp4`]), uncompressed;
//! and, on Windows with the `media` feature, movies and cameras read through Media Foundation
//! ([`media`]).

pub mod mp4;

#[cfg(all(windows, feature = "media"))]
mod encode;
#[cfg(all(windows, feature = "media"))]
pub mod media;

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// What wrote a saved recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Writer {
    /// Windows' H.264 encoder, through Media Foundation: compressed.
    MediaFoundation,
    /// Logos's own writer ([`mp4`]): every frame's pixels uncompressed. `why` says why
    /// Windows' encoder didn't write it, when this system has one.
    Rust { why: Option<String> },
}

impl std::fmt::Display for Writer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Writer::MediaFoundation => {
                write!(
                    f,
                    "compressed H.264, written by Windows' encoder (Media Foundation)"
                )
            }
            Writer::Rust { why: None } => write!(
                f,
                "uncompressed H.264, written by Logos (this system has no encoder Logos uses)"
            ),
            Writer::Rust { why: Some(why) } => write!(
                f,
                "uncompressed H.264, written by Logos, as Windows' encoder failed: {why}"
            ),
        }
    }
}

/// A movie being recorded: its frames, all of one size, kept as they come in a file of its
/// own in the system's temporary folder, as H.264's 4:2:0 pictures (BT.601, limited range,
/// padded to whole macroblocks), until it is saved (or dropped, which deletes the file).
pub struct Recording {
    width: u32,
    height: u32,
    path: PathBuf,
    file: Option<BufWriter<File>>,
    frames: usize,
}

/// A frame as [`Recording`] keeps it: its luma, then its two chroma planes, of `mbw` by `mbh`
/// macroblocks.
pub(crate) struct Planes {
    pub mbw: u32,
    pub mbh: u32,
    pub bytes: Vec<u8>,
}

impl Planes {
    fn of(width: u32, height: u32) -> Planes {
        let (mbw, mbh) = (width.div_ceil(16), height.div_ceil(16));
        Planes {
            mbw,
            mbh,
            bytes: vec![0; 384 * (mbw * mbh) as usize],
        }
    }

    /// The luma plane, `16 * mbw` bytes a row, and the Cb and Cr planes, `8 * mbw` a row.
    pub fn split(&self) -> (&[u8], &[u8], &[u8]) {
        let luma = 256 * (self.mbw * self.mbh) as usize;
        let chroma = luma / 4;
        let (y, c) = self.bytes.split_at(luma);
        let (cb, cr) = c.split_at(chroma);
        (y, cb, cr)
    }
}

impl Recording {
    /// A recording of frames `width` by `height` (even, at least 2).
    pub fn new(width: u32, height: u32) -> io::Result<Recording> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        if width < 2
            || height < 2
            || width % 2 == 1
            || height % 2 == 1
            || width > 16_384
            || height > 16_384
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("a recording can't be {width} by {height}"),
            ));
        }
        let path = std::env::temp_dir().join(format!(
            "logos-vid-{}-{}.yuv",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let file = BufWriter::new(File::create(&path)?);
        Ok(Recording {
            width,
            height,
            path,
            file: Some(file),
            frames: 0,
        })
    }

    /// The size of its frames.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// How many frames it has.
    pub fn frames(&self) -> usize {
        self.frames
    }

    /// A frame of the recording's size, RGB row by row from the top.
    pub fn add(&mut self, rgb: &[u8]) -> io::Result<()> {
        if rgb.len() != 3 * self.width as usize * self.height as usize {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a frame of another size",
            ));
        }
        let frame = mp4::Frame {
            width: self.width,
            height: self.height,
            rgb,
        };
        let (mbw, mbh) = (self.width.div_ceil(16), self.height.div_ceil(16));
        let (luma, cb, cr) = mp4::ycbcr(&frame, mbw, mbh);
        let file = self.file.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        file.write_all(&luma)?;
        file.write_all(&cb)?;
        file.write_all(&cr)?;
        self.frames += 1;
        Ok(())
    }

    /// The frames kept so far, in order, each given to `each`.
    fn each_frame(
        &mut self,
        mut each: impl FnMut(usize, &Planes) -> io::Result<()>,
    ) -> io::Result<()> {
        if let Some(file) = self.file.as_mut() {
            file.flush()?;
        }
        let mut planes = Planes::of(self.width, self.height);
        let mut file = BufReader::new(File::open(&self.path)?);
        for i in 0..self.frames {
            file.read_exact(&mut planes.bytes)?;
            each(i, &planes)?;
        }
        Ok(())
    }

    /// Writes the recording as an MP4 file at `path` (an error when it has no frames):
    /// compressed by Windows' encoder where there is one, else, or when the encoder fails,
    /// uncompressed by Logos's own writer. Says which wrote it.
    pub fn save(self, path: &Path) -> io::Result<Writer> {
        #[cfg(all(windows, feature = "media"))]
        {
            self.save_trying(path, encode::save)
        }
        #[cfg(not(all(windows, feature = "media")))]
        {
            self.save_uncompressed(path)?;
            Ok(Writer::Rust { why: None })
        }
    }

    /// As [`Recording::save`], with `encoder` in place of Windows' encoder.
    #[cfg_attr(not(all(windows, feature = "media")), allow(dead_code))]
    fn save_trying(
        mut self,
        path: &Path,
        encoder: impl FnOnce(&mut Recording, &Path) -> Result<(), String>,
    ) -> io::Result<Writer> {
        self.check()?;
        match encoder(&mut self, path) {
            Ok(()) => Ok(Writer::MediaFoundation),
            Err(why) => {
                self.save_uncompressed(path)?;
                Ok(Writer::Rust { why: Some(why) })
            }
        }
    }

    fn check(&self) -> io::Result<()> {
        if self.frames == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "no frames recorded",
            ));
        }
        Ok(())
    }

    /// Writes the recording as an MP4 file at `path` with Logos's own writer, every frame's
    /// pixels uncompressed ([`mp4`]); an error when it has no frames.
    pub fn save_uncompressed(mut self, path: &Path) -> io::Result<()> {
        self.check()?;
        let mut sizes = Vec::with_capacity(self.frames);
        self.each_frame(|i, p| {
            sizes.push(mp4::planes_sample(p.split(), (p.mbw, p.mbh), i).len() as u32);
            Ok(())
        })?;
        let (head, tail) = mp4::container(self.width, self.height, &sizes);
        let mut out = BufWriter::new(File::create(path)?);
        out.write_all(&head)?;
        self.each_frame(|i, p| out.write_all(&mp4::planes_sample(p.split(), (p.mbw, p.mbh), i)))?;
        out.write_all(&tail)?;
        out.flush()
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.file = None;
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "logos-video-test-{name}-{}.mp4",
            std::process::id()
        ))
    }

    #[test]
    fn a_recording_saved_is_the_file_of_its_frames() {
        let red = [200u8, 10, 10].repeat(6 * 4);
        let blue = [10u8, 10, 200].repeat(6 * 4);
        let mut recording = Recording::new(6, 4).unwrap();
        recording.add(&red).unwrap();
        recording.add(&blue).unwrap();
        assert_eq!(recording.frames(), 2);
        assert!(recording.add(&red[3..]).is_err());
        let path = test_path("frames");
        recording.save_uncompressed(&path).unwrap();
        let saved = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let frames = [
            mp4::Frame {
                width: 6,
                height: 4,
                rgb: &red,
            },
            mp4::Frame {
                width: 6,
                height: 4,
                rgb: &blue,
            },
        ];
        assert_eq!(saved, mp4::mp4(6, 4, &frames));
        assert!(Recording::new(5, 4).is_err());
        assert!(Recording::new(6, 4).unwrap().save(&path).is_err());
        assert!(
            Recording::new(6, 4)
                .unwrap()
                .save_uncompressed(&path)
                .is_err()
        );
    }

    /// An encoder that fails leaves the file to Logos's writer, which says why.
    #[test]
    fn an_encoder_error_falls_back_to_logoss_writer() {
        let gray = [128u8; 3 * 34 * 18];
        let mut recording = Recording::new(34, 18).unwrap();
        for _ in 0..3 {
            recording.add(&gray).unwrap();
        }
        let path = test_path("fallback");
        let writer = recording
            .save_trying(&path, |r, p| {
                assert_eq!(r.frames(), 3);
                std::fs::write(p, b"half a file").unwrap();
                Err("no encoder".into())
            })
            .unwrap();
        assert_eq!(
            writer,
            Writer::Rust {
                why: Some("no encoder".into())
            }
        );
        assert!(writer.to_string().contains("no encoder"), "{writer}");
        let saved = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let frame = || mp4::Frame {
            width: 34,
            height: 18,
            rgb: &gray,
        };
        assert_eq!(saved, mp4::mp4(34, 18, &[frame(), frame(), frame()]));
    }
}
