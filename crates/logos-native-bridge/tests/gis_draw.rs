//! `gis:draw` lines against NetLogo 7.0.4's own drawing (`tests/data/gis_draw_nl.tsv`: the roads
//! and tracts of Ticket Sales that touch a 60 by 60 window, and NetLogo's pixels there):
//! butt caps, bevel joins, width 1, each vertex moved to the pixel center nearest it.

use logos_native_bridge::java2d::stroke_bevel_rings;
use logos_native_bridge::stamp::blend;
use tiny_skia::Pixmap;

#[test]
fn gis_lines_match_netlogo() {
    let data = include_str!("data/gis_draw_nl.tsv");
    let mut pixmap = Pixmap::new(505, 755).unwrap();
    let colors = [[215u8, 50, 41, 255], [52, 93, 169, 255]];
    let (mut x0, mut y0, mut w, mut h) = (0usize, 0usize, 0usize, 0usize);
    let mut event = 0usize;
    let mut alpha: Vec<u8> = Vec::new();
    let mut rgb: Vec<u8> = Vec::new();
    for line in data
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "@" => {
                x0 = f[1].parse().unwrap();
                y0 = f[2].parse().unwrap();
                w = f[3].parse().unwrap();
                h = f[4].parse().unwrap();
            }
            "E" => event = f[1].parse().unwrap(),
            "P" => {
                let v: Vec<f64> = f[1].split(' ').map(|s| s.parse().unwrap()).collect();
                let ring: Vec<(f64, f64)> = v
                    .chunks(2)
                    .map(|c| {
                        (
                            (c[0] + 0.5 - 1e-6).floor() + 0.5,
                            (c[1] + 0.5).floor() + 0.5,
                        )
                    })
                    .collect();
                let mask = stroke_bevel_rings(&[ring], false, 1.0);
                blend(&mut pixmap, &mask, colors[event]);
            }
            "A" => alpha = f[1].split(' ').map(|s| s.parse().unwrap()).collect(),
            "C" => rgb = f[1].split(' ').map(|s| s.parse().unwrap()).collect(),
            _ => {}
        }
    }
    let mut wrong = 0;
    for j in 0..h {
        for i in 0..w {
            let p = pixmap.pixel((x0 + i) as u32, (y0 + j) as u32).unwrap();
            let got = logos_native_bridge::render::demultiplied(p);
            let at = j * w + i;
            let want = [rgb[3 * at], rgb[3 * at + 1], rgb[3 * at + 2], alpha[at]];
            if got[3] != want[3] || (want[3] > 0 && got[..3] != want[..3]) {
                wrong += 1;
            }
        }
    }
    assert_eq!(
        wrong,
        0,
        "{wrong} of {} pixels differ from NetLogo's",
        w * h
    );
}
