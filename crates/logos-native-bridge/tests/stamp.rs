//! Turtle-shape stamps against NetLogo 7.0.4's own drawing (`tests/data/stamp_nl.tsv`: the
//! alpha of white shapes stamped on a clear drawing, recorded from NetLogo, never from this
//! code): rectangles by exact area, polygons, circles cut into steps, and the pictures kept
//! for shapes of size 1, 1.5 and 2 (placed at a whole pixel, turned in steps).

use logos_native_bridge::shapes::{Part, Piece, Shape};
use logos_native_bridge::stamp::{Placement, stamp};
use tiny_skia::Pixmap;

fn shape(name: &str) -> Shape {
    let (rotatable, piece) = match name {
        "default" => (
            true,
            Piece::Polygon {
                points: vec![(150.0, 5.0), (40.0, 250.0), (150.0, 205.0), (260.0, 250.0)],
                filled: true,
            },
        ),
        "circle" => (
            false,
            Piece::Circle {
                x: 0.0,
                y: 0.0,
                diameter: 300.0,
                filled: true,
            },
        ),
        "square" => (
            false,
            Piece::Rectangle {
                x0: 30.0,
                y0: 30.0,
                x1: 270.0,
                y1: 270.0,
                filled: true,
            },
        ),
        other => panic!("no shape {other}"),
    };
    Shape {
        name: name.into(),
        rotatable,
        parts: vec![Part {
            piece,
            rgba: [255, 255, 255, 255],
            marked: true,
        }],
    }
}

#[test]
fn stamps_match_netlogo() {
    let data = include_str!("data/stamp_nl.tsv");
    let (mut checked, mut wrong) = (0, 0);
    let mut current: Option<(Shape, f64, i64)> = None;
    for line in data
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let f: Vec<&str> = line.split('\t').collect();
        if f[0] == "@" {
            current = Some((shape(f[1]), f[2].parse().unwrap(), f[3].parse().unwrap()));
            continue;
        }
        let (shape, ps, mp) = current.as_ref().unwrap();
        let num = |i: usize| -> f64 { f[i].parse().unwrap() };
        let (cx, cy, heading, size) = (num(0), num(1), num(2), num(3));
        let (x0, y0, w, h) = (num(4) as i64, num(5) as i64, num(6) as i64, num(7) as i64);
        let width = ((2 * mp + 1) as f64 * ps).round() as u32;
        let mut pixmap = Pixmap::new(width, width).unwrap();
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
        let expected: Vec<u8> = f[8].split(' ').map(|v| v.parse().unwrap()).collect();
        for j in 0..h {
            for i in 0..w {
                let got = pixmap
                    .pixel((x0 + i) as u32, (y0 + j) as u32)
                    .unwrap()
                    .alpha();
                checked += 1;
                if got != expected[(j * w + i) as usize] {
                    wrong += 1;
                }
            }
        }
    }
    assert!(checked > 10_000, "{checked}");
    assert_eq!(
        wrong, 0,
        "{wrong} of {checked} pixels differ from NetLogo's"
    );
}
