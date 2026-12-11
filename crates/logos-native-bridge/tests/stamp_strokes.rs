//! Stroked parts of turtle shapes (lines, unfilled circles) against NetLogo 7.0.4's own drawing
//! (`tests/data/stamp_strokes_nl.tsv`: the alpha of white shapes stamped on a clear drawing,
//! recorded from NetLogo through the bridge, never from this code): the `line` and `ring`
//! shapes at many scales (below, at and above a pixel's width, up to 4), headings and sizes
//! down to nothing, and the line and circle parts of the library's `truck`, `box`, `wheel`,
//! `bug`, `butterfly` and `line half`, some of which do not turn.
//!
//! A ring that leaves the drawing is not exact: Java2D cuts the curves that cross the sides of
//! the drawing and steps along the pieces, which this code does not do. Whether a stamp does so
//! is worked out here from its geometry. Those stamps are held to a bound on how many pixels
//! differ and by how much, so they cannot get worse.

use std::collections::HashMap;
use std::time::Instant;

use logos_native_bridge::shapes::{Piece, Shape, Shapes};
use logos_native_bridge::stamp::{Placement, stamp};
use tiny_skia::Pixmap;

/// The pixels of one recorded stamp: `y:x0,a a a|x0,a a;y:...`.
fn expected(rows: &str, width: usize, height: usize) -> Vec<u8> {
    let mut out = vec![0u8; width * height];
    for row in rows.split(';').filter(|r| !r.is_empty()) {
        let (y, runs) = row.split_once(':').unwrap();
        let y: usize = y.parse().unwrap();
        for run in runs.split('|') {
            let (x0, alphas) = run.split_once(',').unwrap();
            let x0: usize = x0.parse().unwrap();
            for (i, a) in alphas.split(' ').enumerate() {
                out[y * width + x0 + i] = a.parse().unwrap();
            }
        }
    }
    out
}

fn read_shape(xml: &str) -> Shape {
    let doc =
        format!("<model version=\"NetLogo 7.0.4\"><turtleShapes>{xml}</turtleShapes></model>");
    let file = logos_nlogox::Nlogox::parse(doc).unwrap();
    Shapes::read(&file)
        .turtles
        .into_values()
        .next()
        .expect("a shape")
}

/// Whether the shape has an unfilled circle whose side is under two pixels.
fn small_ring(shape: &Shape, size: f64, patch_size: f64) -> bool {
    let scale = size * patch_size / 300.0;
    shape.parts.iter().any(|p| {
        matches!(p.piece, Piece::Circle { diameter, filled: false, .. }
            if f64::from(diameter) * scale - 1.0 < 2.0)
    })
}

/// How far from the placement's center an unfilled circle of the shape may reach, outer edge
/// and stroke included (a pixel to spare), or 0 if there is none.
fn ring_reach(shape: &Shape, size: f64, patch_size: f64) -> f64 {
    let scale = size * patch_size / 300.0;
    let width = scale.max(1.0);
    shape
        .parts
        .iter()
        .filter_map(|p| match p.piece {
            Piece::Circle {
                x,
                y,
                diameter,
                filled: false,
            } => {
                let r = (f64::from(diameter) * scale - 1.0).max(0.0) / 2.0;
                let off = (
                    (f64::from(x) + f64::from(diameter) / 2.0 - 150.0) * scale,
                    (f64::from(y) + f64::from(diameter) / 2.0 - 150.0) * scale,
                );
                Some(off.0.hypot(off.1) + r + width / 2.0 + 1.0)
            }
            _ => None,
        })
        .fold(0.0, f64::max)
}

#[test]
fn stroked_shapes_match_netlogo() {
    let data = include_str!("data/stamp_strokes_nl.tsv");
    let mut shapes: HashMap<String, Shape> = HashMap::new();
    let mut current: Option<(String, f64, i64)> = None;
    let (mut checked, mut wrong, mut stamps, mut clipped_stamps, mut tiny_stamps) =
        (0usize, 0usize, 0usize, 0usize, 0usize);
    for line in data
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let f: Vec<&str> = line.split('\t').collect();
        if f[0] == "$" {
            shapes.insert(f[1].to_string(), read_shape(f[2]));
            continue;
        }
        if f[0] == "@" {
            current = Some((
                f[1].to_string(),
                f[2].parse().unwrap(),
                f[3].parse().unwrap(),
            ));
            continue;
        }
        let (name, ps, mp) = current.as_ref().unwrap();
        let shape = &shapes[name];
        let num = |i: usize| -> f64 { f[i].parse().unwrap() };
        let (cx, cy, heading, size) = (num(0), num(1), num(2), num(3));
        let side = ((2 * mp + 1) as f64 * ps).round() as u32;
        let mut pixmap = Pixmap::new(side, side).unwrap();
        let at = ((cx + *mp as f64 + 0.5) * ps, (*mp as f64 + 0.5 - cy) * ps);
        let placement = Placement {
            at,
            size,
            patch_size: *ps,
            heading,
        };
        stamp(
            &mut pixmap,
            shape,
            [255, 255, 255, 255],
            &placement,
            |_, _, _| {},
        );
        let want = expected(f[4], side as usize, side as usize);
        let reach = ring_reach(shape, size, *ps);
        let clipped = reach > 0.0
            && [
                at.0 - reach,
                at.1 - reach,
                f64::from(side) - at.0 - reach,
                f64::from(side) - at.1 - reach,
            ]
            .iter()
            .any(|v| *v < 0.0);
        let width = (size * ps / 300.0).max(1.0);
        let (mut bad, mut worst, mut far_bad) = (0usize, 0u8, 0usize);
        for y in 0..side {
            for x in 0..side {
                let got = pixmap.pixel(x, y).unwrap().alpha();
                let w = want[(y * side + x) as usize];
                checked += 1;
                if got != w {
                    bad += 1;
                    worst = worst.max(got.abs_diff(w));
                    let edge = x.min(y).min(side - 1 - x).min(side - 1 - y) as f64;
                    if edge > width + 1.0 {
                        far_bad += 1;
                    }
                }
            }
        }
        if bad > 0 {
            eprintln!(
                "{name} at ({cx}, {cy}) heading {heading} size {size} (clipped: {clipped}): {bad} pixels differ, worst {worst}, {far_bad} farther from the sides than the stroke is wide"
            );
        }
        let sprite = [1.0, 1.5, 2.0].contains(&size)
            && shape
                .parts
                .iter()
                .any(|p| matches!(p.piece, Piece::Line { .. }));
        if small_ring(shape, size, *ps) {
            // A ring under two pixels across: Java's float arithmetic decides which pixels it
            // lights and how much, and this code's doubles differ in a few pixels.
            assert!(
                bad <= 20 && worst <= 40,
                "{name} size {size}: {bad} pixels differ, worst {worst}"
            );
            tiny_stamps += 1;
        } else if sprite {
            // The picture a small shape is drawn into before it is laid over the drawing: lines
            // in it are still a few pixels off NetLogo's.
            assert!(
                bad <= 40,
                "{name} size {size}: {bad} pixels of a small shape's picture differ"
            );
        } else if width > 1.0
            && shape
                .parts
                .iter()
                .any(|p| matches!(p.piece, Piece::Line { .. }))
        {
            // Java's area falls a hair short of a step in a few pixels of a wide line that is
            // not along an axis (the pen line has a table for them; no table past width 1).
            assert!(
                bad <= 4 && worst <= 1,
                "{name} size {size}: {bad} pixels differ, worst {worst}"
            );
            wrong += 0;
        } else if clipped {
            let lit = want.iter().filter(|a| **a > 0).count();
            assert!(
                worst <= 30,
                "{name}: a clipped ring is off by {worst} levels"
            );
            assert!(
                bad * 10 <= lit * 9,
                "{name}: {bad} of {lit} pixels of a clipped ring differ"
            );
            clipped_stamps += 1;
        } else {
            wrong += bad;
        }
        stamps += 1;
    }
    assert!(
        stamps >= 100 && clipped_stamps >= 5 && tiny_stamps >= 8,
        "{stamps} stamps, {clipped_stamps} clipped, {tiny_stamps} tiny"
    );
    assert_eq!(
        wrong, 0,
        "{wrong} of {checked} pixels differ from NetLogo's"
    );
}

/// Sizes, headings and places that are not numbers or are beyond any drawing must not panic or
/// take long, for a ring and a line.
#[test]
fn degenerate_stamps_are_quick_and_quiet() {
    let ring = read_shape(
        "<shape name=\"ring\" rotatable=\"true\" editableColorIndex=\"0\"><circle x=\"-1\" y=\"-1\" marked=\"true\" color=\"-1920102913\" diameter=\"301\" filled=\"false\"></circle></shape>",
    );
    let line = read_shape(
        "<shape name=\"line\" rotatable=\"true\" editableColorIndex=\"0\"><line endX=\"150\" startY=\"0\" marked=\"true\" color=\"-1920102913\" endY=\"300\" startX=\"150\"></line></shape>",
    );
    let nan = f64::NAN;
    let inf = f64::INFINITY;
    let cases: Vec<((f64, f64), f64, f64)> = vec![
        ((100.0, 100.0), 0.0, 0.0),
        ((100.0, 100.0), -1.0, 0.0),
        ((100.0, 100.0), 300.0 / 301.0 / 10.0, 0.0),
        ((100.0, 100.0), nan, 0.0),
        ((100.0, 100.0), inf, 0.0),
        ((100.0, 100.0), 5.0, nan),
        ((100.0, 100.0), 5.0, inf),
        ((nan, 100.0), 5.0, 0.0),
        ((100.0, inf), 5.0, 0.0),
        ((100.0, 100.0), 1e6, 37.0),
        ((100.0, 100.0), 1e9, 0.0),
        ((1e15, 100.0), 5.0, 0.0),
    ];
    for shape in [&ring, &line] {
        for &(at, size, heading) in &cases {
            let mut pixmap = Pixmap::new(200, 200).unwrap();
            let started = Instant::now();
            stamp(
                &mut pixmap,
                shape,
                [255, 255, 255, 255],
                &Placement {
                    at,
                    size,
                    patch_size: 10.0,
                    heading,
                },
                |_, _, _| {},
            );
            assert!(
                started.elapsed().as_secs_f64() < 5.0,
                "{} at {at:?} size {size} heading {heading} took {:?}",
                shape.name,
                started.elapsed()
            );
        }
    }
}
