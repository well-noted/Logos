//! The drawing layer's Java2D rasterizer (`java2d.rs`) against pixels NetLogo 7.0.4's own
//! Java2D drew (bundled JRE 17.0.2, public API only; data in `tests/data/java2d_*.tsv`).

use logos_native_bridge::java2d;

/// Width-1 pen lines: every pixel, at random positions and sub-pixel starts, both ways, and
/// every run where Java's area falls short of the rule.
#[test]
fn pen_lines_are_java2ds_pixel_for_pixel() {
    let data = include_str!("data/java2d_lines.tsv");
    let mut checked = 0;
    for line in data.lines().filter(|l| !l.starts_with('#')) {
        let (ends, pixels) = line.split_once('\t').expect("two columns");
        let v: Vec<f64> = ends
            .split(' ')
            .map(|s| s.parse().expect("a number"))
            .collect();
        let mut want: Vec<(i64, i64, u8)> = pixels
            .split(';')
            .filter(|p| !p.is_empty())
            .map(|p| {
                let f: Vec<i64> = p
                    .split(',')
                    .map(|s| s.parse().expect("a whole number"))
                    .collect();
                (f[0], f[1], f[2] as u8)
            })
            .collect();
        let mut got = Vec::new();
        java2d::pen_line((v[0], v[1]), (v[2], v[3]), i64::MIN..i64::MAX, |x, y, a| {
            got.push((x, y, a))
        });
        want.sort_unstable();
        got.sort_unstable();
        assert_eq!(got, want, "line {ends}");
        checked += 1;
    }
    assert!(checked > 150, "{checked} lines");
}

/// Laying a color over a premultiplied pixel at a coverage, as Java2D blends.
#[test]
fn blending_is_java2ds() {
    let data = include_str!("data/java2d_blend.tsv");
    let four = |s: &str| -> [u8; 4] {
        let v: Vec<u8> = s.split(' ').map(|t| t.parse().expect("a byte")).collect();
        [v[0], v[1], v[2], v[3]]
    };
    let mut checked = 0;
    for line in data.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split('\t').collect();
        let coverage: u8 = f[2].parse().expect("a byte");
        assert_eq!(
            java2d::src_over(four(f[0]), four(f[1]), coverage),
            four(f[3]),
            "{line}"
        );
        checked += 1;
    }
    assert_eq!(checked, 2000);
}

/// Where the default stroke control moves an end: the threshold is 0.001 below a whole pixel.
#[test]
fn ends_move_at_a_thousandth_below_a_pixel() {
    assert_eq!(java2d::normalized_pixel(5.0 - 0.001), 5);
    assert_eq!(java2d::normalized_pixel(5.0 - 0.00101), 4);
    // Java's pixel at 250 and 1000 too, the bisection's other two places (7,985
    // values around the threshold up to 1,600 were checked).
    assert_eq!(java2d::normalized_pixel(250.0 - 0.001), 250);
    assert_eq!(java2d::normalized_pixel(250.0 - 0.00101), 249);
    assert_eq!(java2d::normalized_pixel(1000.0 - 0.001), 1000);
    assert_eq!(java2d::normalized_pixel(1000.0 - 0.00101), 999);
    assert_eq!(java2d::normalized_pixel(4.5), 4);
    assert_eq!(java2d::normalized_pixel(-0.5), -1);
}
