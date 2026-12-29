// SPDX-License-Identifier: GPL-3.0-or-later
//! `recorder::encode_spool`: the frames the Java bridge writes for a recording on NetLogo
//! (each a PNG after its length) are encoded by the native recorder's encoder, with its limits
//! and summary (docs/record-run-netlogo-design.md).

use std::path::{Path, PathBuf};

use logos_native_bridge::gif_out::Truncation;
use logos_native_bridge::recorder::{RecordSpec, SpoolReport, encode_spool, summary_json};

fn out_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("logos-spool-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A `width` by `height` picture: the left half `left`, the right half `right`, opaque.
fn picture(width: u32, height: u32, left: [u8; 3], right: [u8; 3]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..height {
        for x in 0..width {
            let c = if x < width / 2 { left } else { right };
            rgba.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    rgba
}

fn png_of(width: u32, height: u32, rgba: &[u8], color: png::ColorType) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, width, height);
        e.set_color(color);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().unwrap();
        let data: Vec<u8> = match color {
            png::ColorType::Rgb => rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect(),
            _ => rgba.to_vec(),
        };
        w.write_image_data(&data).unwrap();
    }
    out
}

/// A spool as the Java bridge writes it: each frame's PNG after its length.
fn spool(path: &Path, frames: &[Vec<u8>]) {
    let mut bytes = Vec::new();
    for f in frames {
        bytes.extend_from_slice(&(f.len() as u32).to_le_bytes());
        bytes.extend_from_slice(f);
    }
    std::fs::write(path, bytes).unwrap();
}

/// A GIF's frames as whole pictures (RGBA), each drawn over the one before.
fn gif_frames(path: &Path) -> (usize, usize, Vec<Vec<u8>>) {
    let mut opts = gif::DecodeOptions::new();
    opts.set_color_output(gif::ColorOutput::RGBA);
    let mut d = opts
        .read_info(std::fs::File::open(path).expect("the file"))
        .expect("a GIF");
    let (w, h) = (d.width() as usize, d.height() as usize);
    let mut canvas = vec![0u8; w * h * 4];
    let mut frames = Vec::new();
    while let Some(f) = d.read_next_frame().expect("a frame") {
        for row in 0..f.height as usize {
            for col in 0..f.width as usize {
                let s = (row * f.width as usize + col) * 4;
                if f.buffer[s + 3] != 0 {
                    let o = ((f.top as usize + row) * w + f.left as usize + col) * 4;
                    canvas[o..o + 4].copy_from_slice(&f.buffer[s..s + 4]);
                }
            }
        }
        frames.push(canvas.clone());
    }
    (w, h, frames)
}

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const BLACK: [u8; 3] = [0, 0, 0];

fn three_frames() -> Vec<(Vec<u8>, png::ColorType)> {
    vec![
        (picture(20, 10, RED, BLACK), png::ColorType::Rgba),
        (picture(20, 10, GREEN, BLUE), png::ColorType::Rgb),
        (picture(20, 10, BLACK, RED), png::ColorType::Rgba),
    ]
}

fn write_three(path: &Path) -> Vec<Vec<u8>> {
    let frames = three_frames();
    spool(
        path,
        &frames
            .iter()
            .map(|(rgba, c)| png_of(20, 10, rgba, *c))
            .collect::<Vec<_>>(),
    );
    frames.into_iter().map(|(rgba, _)| rgba).collect()
}

#[test]
fn a_spool_becomes_a_gif_with_its_frames() {
    let dir = out_dir("gif");
    let sp = dir.join("a.frames");
    let pictures = write_three(&sp);
    let gif = dir.join("a.gif");
    let s = encode_spool(&sp, RecordSpec::new(&gif), &SpoolReport::default()).unwrap();
    assert_eq!((s.frames, s.width, s.height), (3, 20, 10));
    assert_eq!(s.frames_dropped, 0);
    assert_eq!(s.truncated, None);
    assert_eq!(s.bytes, std::fs::metadata(&gif).unwrap().len());
    let (w, h, frames) = gif_frames(&gif);
    assert_eq!((w, h, frames.len()), (20, 10, 3));
    // Pure colors survive the palette exactly: each frame is the picture it was given.
    for (got, want) in frames.iter().zip(&pictures) {
        assert_eq!(got, want);
    }
    // The summary is the one `workspace.recordStop` gives on the native engine.
    let j = summary_json(Ok(s));
    assert_eq!(j["frames"], 3);
    assert_eq!(j["truncated"], serde_json::Value::Null);
    assert_eq!(j["error"], serde_json::Value::Null);
}

#[test]
fn the_limits_and_the_bridges_dropped_frames_are_in_the_summary() {
    let dir = out_dir("limits");
    let sp = dir.join("b.frames");
    write_three(&sp);
    // The recorder's own frame cap.
    let mut spec = RecordSpec::new(dir.join("cap.gif"));
    spec.max_frames = 2;
    let s = encode_spool(&sp, spec, &SpoolReport::default()).unwrap();
    assert_eq!((s.frames, s.frames_dropped), (2, 1));
    assert_eq!(s.truncated, Some(Truncation::FrameCap));
    // Frames the bridge didn't draw at its cap.
    let report = SpoolReport {
        dropped: 4,
        ..SpoolReport::default()
    };
    let s = encode_spool(&sp, RecordSpec::new(dir.join("dropped.gif")), &report).unwrap();
    assert_eq!((s.frames, s.frames_dropped), (3, 4));
    assert_eq!(s.truncated, Some(Truncation::FrameCap));
    // The spool's own size limit.
    let report = SpoolReport {
        dropped: 1,
        size_limit: true,
        ..SpoolReport::default()
    };
    let s = encode_spool(&sp, RecordSpec::new(dir.join("size.gif")), &report).unwrap();
    assert_eq!(s.truncated, Some(Truncation::SizeLimit));
}

#[test]
fn a_frame_that_failed_or_a_broken_spool_is_an_error() {
    let dir = out_dir("errors");
    let sp = dir.join("c.frames");
    write_three(&sp);
    let report = SpoolReport {
        error: Some("drawing a frame failed: out of memory".into()),
        ..SpoolReport::default()
    };
    let gif = dir.join("failed.gif");
    let e = encode_spool(&sp, RecordSpec::new(&gif), &report).unwrap_err();
    assert!(e.contains("out of memory"), "{e}");
    // The frames before the failure are still written.
    assert_eq!(gif_frames(&gif).2.len(), 3);

    // A spool that ends part way through a frame.
    let bytes = std::fs::read(&sp).unwrap();
    std::fs::write(&sp, &bytes[..bytes.len() - 5]).unwrap();
    let e = encode_spool(
        &sp,
        RecordSpec::new(dir.join("cut.gif")),
        &SpoolReport::default(),
    );
    assert!(e.is_err());
    // A spool that is not frames at all.
    std::fs::write(&sp, b"\x04\x00\x00\x00nope").unwrap();
    let e = encode_spool(
        &sp,
        RecordSpec::new(dir.join("junk.gif")),
        &SpoolReport::default(),
    );
    assert!(e.is_err());
    // An empty spool: nothing was recorded.
    std::fs::write(&sp, b"").unwrap();
    let e = encode_spool(
        &sp,
        RecordSpec::new(dir.join("none.gif")),
        &SpoolReport::default(),
    );
    assert!(e.is_err());
    // A file name that is not a .gif or .mp4 is refused before anything is read.
    let e = encode_spool(
        &sp,
        RecordSpec::new(dir.join("model.nlogox")),
        &SpoolReport::default(),
    );
    assert!(e.unwrap_err().contains(".gif or .mp4"));
}

#[test]
fn a_frame_of_another_size_is_left_out_as_on_the_native_engine() {
    let dir = out_dir("resized");
    let sp = dir.join("d.frames");
    let big = picture(30, 10, RED, GREEN);
    spool(
        &sp,
        &[
            png_of(20, 10, &picture(20, 10, RED, BLACK), png::ColorType::Rgba),
            png_of(30, 10, &big, png::ColorType::Rgba),
        ],
    );
    let s = encode_spool(
        &sp,
        RecordSpec::new(dir.join("d.gif")),
        &SpoolReport::default(),
    )
    .unwrap();
    assert_eq!((s.frames, s.frames_skipped_resized), (1, 1));
}

#[cfg(feature = "video")]
#[test]
fn a_spool_becomes_an_mp4() {
    let dir = out_dir("mp4");
    let sp = dir.join("e.frames");
    write_three(&sp);
    let mp4 = dir.join("e.mp4");
    match encode_spool(&sp, RecordSpec::new(&mp4), &SpoolReport::default()) {
        Ok(s) => {
            assert_eq!((s.frames, s.width, s.height), (3, 20, 10));
            assert!(s.writer.is_some());
            assert!(std::fs::metadata(&mp4).unwrap().len() > 0);
        }
        // A system without an MP4 writer says so, as on the native engine.
        Err(e) => assert!(!e.is_empty()),
    }
}
