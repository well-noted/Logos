//! Recordings compressed by Windows' own H.264 encoder, through Media Foundation's sink
//! writer: it takes the frames as NV12 pictures, encodes them in the Baseline profile, 25 a
//! second, and writes the MP4 file. The codec comes with Windows, not with Logos.

use std::path::Path;

use windows::Win32::Media::MediaFoundation::{
    IMFMediaType, IMFSinkWriter, MF_MT_AVG_BITRATE, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE,
    MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_MPEG2_PROFILE,
    MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_YUV_MATRIX,
    MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample, MFCreateSinkWriterFromURL,
    MFMediaType_Video, MFNominalRange_16_235, MFVideoFormat_H264, MFVideoFormat_NV12,
    MFVideoInterlace_Progressive, MFVideoTransferMatrix_BT601, eAVEncH264VProfile_Base,
};
use windows::core::HSTRING;

use crate::Recording;
use crate::mp4::FRAME_RATE;

/// A frame's length in hundreds of nanoseconds.
const FRAME: i64 = 10_000_000 / FRAME_RATE as i64;

/// The bit rate asked of the encoder for pictures `width` by `height`: a quarter of a bit a
/// pixel, which keeps a model's view (flat colors, thin lines) sharp at a small fraction of
/// the uncompressed size; at least 500 kbit/s for small views.
fn bit_rate(width: u32, height: u32) -> u32 {
    (u64::from(width) * u64::from(height) * u64::from(FRAME_RATE) / 4).clamp(500_000, 50_000_000)
        as u32
}

fn err(e: windows::core::Error) -> String {
    e.message()
}

/// A video media type of `subtype` for pictures `width` by `height`, 25 a second, square
/// pixels, progressive, colors as BT.601 in the limited range (as the frames are kept).
fn video_type(
    subtype: &windows::core::GUID,
    width: u32,
    height: u32,
) -> Result<IMFMediaType, String> {
    unsafe {
        let t = MFCreateMediaType().map_err(err)?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(err)?;
        t.SetGUID(&MF_MT_SUBTYPE, subtype).map_err(err)?;
        t.SetUINT64(
            &MF_MT_FRAME_SIZE,
            (u64::from(width) << 32) | u64::from(height),
        )
        .map_err(err)?;
        t.SetUINT64(&MF_MT_FRAME_RATE, (u64::from(FRAME_RATE) << 32) | 1)
            .map_err(err)?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1)
            .map_err(err)?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            .map_err(err)?;
        t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT601.0 as u32)
            .map_err(err)?;
        t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)
            .map_err(err)?;
        Ok(t)
    }
}

/// The sink writer for an MP4 file at `path`, its one stream H.264 from NV12 frames.
fn writer(path: &Path, width: u32, height: u32) -> Result<IMFSinkWriter, String> {
    unsafe {
        let url = HSTRING::from(path.as_os_str());
        let writer = MFCreateSinkWriterFromURL(&url, None, None).map_err(err)?;
        let output = video_type(&MFVideoFormat_H264, width, height)?;
        output
            .SetUINT32(&MF_MT_AVG_BITRATE, bit_rate(width, height))
            .map_err(err)?;
        output
            .SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Base.0 as u32)
            .map_err(err)?;
        let stream = writer.AddStream(&output).map_err(err)?;
        let input = video_type(&MFVideoFormat_NV12, width, height)?;
        input.SetUINT32(&MF_MT_DEFAULT_STRIDE, width).map_err(err)?;
        writer
            .SetInputMediaType(stream, &input, None)
            .map_err(err)?;
        writer.BeginWriting().map_err(err)?;
        Ok(writer)
    }
}

/// Encodes the recording's frames into an MP4 file at `path`; why not, when Windows' encoder
/// isn't there or fails.
pub(crate) fn save(recording: &mut Recording, path: &Path) -> Result<(), String> {
    crate::media::start()?;
    let (width, height) = recording.size();
    let (w, h) = (width as usize, height as usize);
    let writer = writer(path, width, height)?;
    let mut nv12 = vec![0u8; w * h * 3 / 2];
    let mut failed = None;
    recording
        .each_frame(|i, planes| {
            let (luma, cb, cr) = planes.split();
            let (row, chroma_row) = (16 * planes.mbw as usize, 8 * planes.mbw as usize);
            for y in 0..h {
                nv12[y * w..(y + 1) * w].copy_from_slice(&luma[y * row..y * row + w]);
            }
            let uv = &mut nv12[w * h..];
            for y in 0..h / 2 {
                for x in 0..w / 2 {
                    uv[y * w + 2 * x] = cb[y * chroma_row + x];
                    uv[y * w + 2 * x + 1] = cr[y * chroma_row + x];
                }
            }
            if let Err(e) = write_frame(&writer, &nv12, i) {
                failed = Some(e);
                return Err(std::io::Error::other("the encoder failed"));
            }
            Ok(())
        })
        .map_err(|e| failed.take().unwrap_or_else(|| e.to_string()))?;
    unsafe { writer.Finalize() }.map_err(err)
}

/// Frame `index` of the movie, an NV12 picture, to the encoder.
fn write_frame(writer: &IMFSinkWriter, nv12: &[u8], index: usize) -> Result<(), String> {
    unsafe {
        let buffer = MFCreateMemoryBuffer(nv12.len() as u32).map_err(err)?;
        let mut data = std::ptr::null_mut();
        buffer.Lock(&mut data, None, None).map_err(err)?;
        std::ptr::copy_nonoverlapping(nv12.as_ptr(), data, nv12.len());
        buffer.Unlock().map_err(err)?;
        buffer.SetCurrentLength(nv12.len() as u32).map_err(err)?;
        let sample = MFCreateSample().map_err(err)?;
        sample.AddBuffer(&buffer).map_err(err)?;
        sample.SetSampleTime(index as i64 * FRAME).map_err(err)?;
        sample.SetSampleDuration(FRAME).map_err(err)?;
        writer.WriteSample(0, &sample).map_err(err)
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::time::Duration;

    use crate::media::Movie;
    use crate::{Recording, Writer};

    /// What ffprobe says of the movie's video stream, when ffprobe is on the path.
    fn ffprobe(path: &std::path::Path) -> Option<String> {
        let out = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-count_frames",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=codec_name,profile,width,height,r_frame_rate,nb_read_frames",
                "-of",
                "default=noprint_wrappers=1",
            ])
            .arg(path)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"))
    }

    #[test]
    #[ignore = "needs Windows' H.264 encoder (Media Foundation): run on Windows with --ignored"]
    fn windows_encoder_compresses_a_recording() {
        // 50 frames, two seconds: a square moving over a gradient, in a view's odd size made
        // even.
        let (w, h) = (330u32, 250u32);
        let frame = |f: u32| -> Vec<u8> {
            (0..w * h)
                .flat_map(|i| {
                    let (x, y) = (i % w, i / w);
                    if x.abs_diff(20 + 5 * f) < 20 && y.abs_diff(120) < 20 {
                        [230, 30, 30]
                    } else {
                        [(x * 255 / w) as u8, 90, (y * 255 / h) as u8]
                    }
                })
                .collect()
        };
        let mut recording = Recording::new(w, h).unwrap();
        for f in 0..50 {
            recording.add(&frame(f)).unwrap();
        }
        let path =
            std::env::temp_dir().join(format!("logos-encode-test-{}.mp4", std::process::id()));
        let uncompressed = 50 * (w * h * 3 / 2) as u64;
        assert_eq!(recording.save(&path).unwrap(), Writer::MediaFoundation);
        let size = std::fs::metadata(&path).unwrap().len();
        assert!(
            size < uncompressed / 10,
            "{size} bytes, uncompressed {uncompressed}"
        );
        // Read back: its length, and the square where it was, colors near what was written.
        let mut movie = Movie::open(&path).expect("Media Foundation reads the movie");
        assert_eq!(movie.length(), Duration::from_secs(2));
        for (at, f) in [(0.0, 0u32), (1.0, 25)] {
            assert!(movie.set_time(at));
            let got = movie.frame().unwrap();
            assert_eq!((got.width, got.height), (w, h));
            let want = frame(f);
            let mut far = 0;
            for (i, px) in got.rgba.as_chunks::<4>().0.iter().enumerate() {
                let rgb = &want[3 * i..3 * i + 3];
                if (0..3).any(|c| px[c].abs_diff(rgb[c]) > 24) {
                    far += 1;
                }
            }
            assert!(
                far < (w * h / 100) as usize,
                "{far} pixels far off at {at} s"
            );
        }
        drop(movie);
        if let Some(probe) = ffprobe(&path) {
            println!("{probe}");
            for line in [
                "codec_name=h264",
                "width=330",
                "height=250",
                "r_frame_rate=25/1",
                "nb_read_frames=50",
            ] {
                assert!(probe.lines().any(|l| l == line), "{line} in\n{probe}");
            }
        } else {
            println!("no ffprobe on the path: not checked with it");
        }
        let _ = std::fs::remove_file(&path);
    }
}
