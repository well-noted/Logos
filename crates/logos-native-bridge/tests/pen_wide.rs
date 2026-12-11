//! Pen lines wider than 1 against NetLogo 7.0.4's own drawing (`tests/data/pen_wide_nl.tsv`,
//! recorded from NetLogo): round caps cut into steps, ends at `floor(v) + 0.5`, and the line
//! drawn twice for each direction the world wraps in (the recorded world wraps both ways).

use logos_native_bridge::java2d::{fill, round_cap_outline};
use logos_native_bridge::stamp::blend;
use tiny_skia::Pixmap;

#[test]
fn wide_pen_lines_match_netlogo() {
    let data = include_str!("data/pen_wide_nl.tsv");
    let (mut checked, mut wrong) = (0, 0);
    let mut world: Option<(f64, f64)> = None;
    for line in data
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let f: Vec<&str> = line.split('\t').collect();
        if f[0] == "@" {
            world = Some((f[1].parse().unwrap(), f[2].parse().unwrap()));
            continue;
        }
        let (ps, mp) = world.unwrap();
        let num = |i: usize| -> f64 { f[i].parse().unwrap() };
        let (cx, cy, heading, length, width) = (num(0), num(1), num(2), num(3), num(4));
        let (x0, y0, w, h) = (num(5) as i64, num(6) as i64, num(7) as i64, num(8) as i64);
        // `fd` draws one segment per unit step, then the rest.
        let (dx, dy) = (heading.to_radians().sin(), heading.to_radians().cos());
        let mut points = vec![(cx, cy)];
        let (mut x, mut y, mut left) = (cx, cy, length);
        while left >= 1.0 {
            x += dx;
            y += dy;
            points.push((x, y));
            left -= 1.0;
        }
        if left > 0.0 {
            points.push((x + dx * left, y + dy * left));
        }
        // NetLogo's call coordinates: (x - min-pxcor + 0.5) * patch-size - 0.5.
        let device = |x: f64, y: f64| ((x + mp + 0.5) * ps - 0.5, (mp + 0.5 - y) * ps - 0.5);
        let size = ((2.0 * mp + 1.0) * ps).round() as u32;
        let mut pixmap = Pixmap::new(size, size).unwrap();
        for pair in points.windows(2) {
            let mask = fill(&round_cap_outline(
                device(pair[0].0, pair[0].1),
                device(pair[1].0, pair[1].1),
                width,
            ));
            for _ in 0..4 {
                blend(&mut pixmap, &mask, [255, 255, 255, 255]);
            }
        }
        let expected: Vec<u8> = f[9].split(' ').map(|v| v.parse().unwrap()).collect();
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
