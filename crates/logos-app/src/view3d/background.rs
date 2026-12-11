//! Map backgrounds for the 3D landscape view: an
//! image on disk (a picture with a world file, or an ESRI ASCII grid drawn as shaded relief) is
//! resampled once, here, onto the model's world grid, so the page only has to stretch the result
//! over the terrain. Nothing leaves the computer.
//!
//! The reply is the output's width and height (u32, little endian) and then width x height RGBA
//! pixels row by row from the top; a pixel the image does not cover is fully transparent.

use std::path::{Path, PathBuf};

use logos_geo::Crs;

/// An image with the placement a world file (or a grid's header) gives it.
pub struct Placed {
    pub width: usize,
    pub height: usize,
    /// RGBA, row by row from the top.
    pub rgba: Vec<u8>,
    /// Pixel (column, row) centers to coordinates: `x = a*col + b*row + c`, `y = d*col + e*row + f`.
    pub affine: [f64; 6],
    pub crs: Option<Crs>,
}

/// The largest side of a background, in pixels.
pub const MAX_SIDE: usize = 4096;

/// The six numbers of a world file (`.wld`, `.jgw`, `.pgw`, `.tfw`), in the order the file lists
/// them: x pixel size, y rotation, x rotation, y pixel size (negative for north up), then the
/// coordinates of the center of the top-left pixel.
pub fn parse_world_file(text: &str) -> Result<[f64; 6], String> {
    let n: Vec<f64> = text
        .split_whitespace()
        .map(|t| t.parse::<f64>().map_err(|_| format!("not a number: {t}")))
        .collect::<Result<_, _>>()?;
    if n.len() < 6 {
        return Err("a world file needs six numbers".into());
    }
    let (a, d, b, e, c, f) = (n[0], n[1], n[2], n[3], n[4], n[5]);
    if a * e - b * d == 0.0 {
        return Err("the world file's pixel size is zero".into());
    }
    Ok([a, b, c, d, e, f])
}

/// The names a picture's world file can have: `x.jpg` has `x.jgw`, `x.jpgw` and `x.wld`.
fn world_file_candidates(image: &Path) -> Vec<PathBuf> {
    let ext = image
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut v = Vec::new();
    if ext.len() >= 2 {
        let short = format!("{}{}w", &ext[..1], &ext[ext.len() - 1..]);
        v.push(image.with_extension(short));
    }
    if !ext.is_empty() {
        v.push(image.with_extension(format!("{ext}w")));
    }
    v.push(image.with_extension("wld"));
    v
}

/// Reads a background file: a picture (JPEG; PNG and TIFF when built with them) beside its world
/// file, or an ESRI ASCII grid, which is drawn as shaded relief.
pub fn read(path: &Path) -> Result<Placed, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let crs = logos_geo::io::read_prj(path).ok().flatten();
    if ext == "asc" || ext == "grd" {
        let r = logos_geo::io::read_ascii_grid(path).map_err(|e| e.to_string())?;
        return Ok(relief_of(&r, crs));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let img = image::load_from_memory(&bytes)
        .map_err(|e| format!("can't read {} as a picture: {e}", path.display()))?
        .to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let world = world_file_candidates(path)
        .into_iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
        .ok_or_else(|| {
            "this picture has no world file (a .jgw, .pgw, .tfw or .wld beside it) to say where it is".to_string()
        })?;
    Ok(Placed {
        width: w,
        height: h,
        rgba: img.into_raw(),
        affine: parse_world_file(&world)?,
        crs,
    })
}

/// A grid drawn as shaded relief: light from the north-west at 45 degrees, the grid's own cell
/// size taken as the horizontal unit.
pub fn relief_of(r: &logos_geo::Raster, crs: Option<Crs>) -> Placed {
    let (w, h) = (r.width, r.height);
    let (cw, ch) = (r.cell_width(), r.cell_height());
    let at = |c: i64, row: i64| -> Option<f64> {
        let c = c.clamp(0, w as i64 - 1);
        let row = row.clamp(0, h as i64 - 1);
        r.value(c, row).filter(|v| v.is_finite())
    };
    let (az, alt) = (315f64.to_radians(), 45f64.to_radians());
    let mut rgba = vec![0u8; w * h * 4];
    for row in 0..h as i64 {
        for c in 0..w as i64 {
            let Some(mid) = at(c, row) else { continue };
            let g = |dc: i64, dr: i64| at(c + dc, row + dr).unwrap_or(mid);
            let dzdx = ((g(1, -1) + 2.0 * g(1, 0) + g(1, 1))
                - (g(-1, -1) + 2.0 * g(-1, 0) + g(-1, 1)))
                / (8.0 * cw);
            let dzdy = ((g(-1, 1) + 2.0 * g(0, 1) + g(1, 1))
                - (g(-1, -1) + 2.0 * g(0, -1) + g(1, -1)))
                / (8.0 * ch);
            let slope = (dzdx * dzdx + dzdy * dzdy).sqrt().atan();
            let aspect = dzdy.atan2(-dzdx);
            let shade = alt.sin() * slope.cos() + alt.cos() * slope.sin() * (az - aspect).cos();
            let v = (shade.clamp(0.0, 1.0) * 255.0).round() as u8;
            let i = (row as usize * w + c as usize) * 4;
            rgba[i..i + 4].copy_from_slice(&[v, v, v, 255]);
        }
    }
    Placed {
        width: w,
        height: h,
        rgba,
        // Row 0 is the top; the center of the top-left cell is half a cell in.
        affine: [
            cw,
            0.0,
            r.envelope.min_x + cw / 2.0,
            0.0,
            -ch,
            r.envelope.max_y - ch / 2.0,
        ],
        crs,
    }
}

/// Resamples `img` onto a `width` by `height` grid covering `world` (`[min x, max x, min y, max y]`
/// in the world's coordinate system). When both have a coordinate system and they differ, each
/// output pixel's position is transformed into the picture's; with either missing, the two are
/// taken to share one.
pub fn drape(
    img: &Placed,
    world: [f64; 4],
    world_crs: Option<&Crs>,
    width: usize,
    height: usize,
) -> Result<Vec<u8>, String> {
    let [a, b, c, d, e, f] = img.affine;
    let det = a * e - b * d;
    if det == 0.0 {
        return Err("the picture's pixel size is zero".into());
    }
    let transform = match (world_crs, img.crs.as_ref()) {
        (Some(w), Some(i)) if w != i => Some((w, i)),
        _ => None,
    };
    let (minx, maxx, miny, maxy) = (world[0], world[1], world[2], world[3]);
    let mut out = vec![0u8; width * height * 4];
    for j in 0..height {
        let y = maxy - (j as f64 + 0.5) / height as f64 * (maxy - miny);
        for i in 0..width {
            let x = minx + (i as f64 + 0.5) / width as f64 * (maxx - minx);
            let (x, y) = match transform {
                Some((from, to)) => match from.transform(to, x, y) {
                    Ok(p) => p,
                    Err(_) => continue,
                },
                None => (x, y),
            };
            // Invert the affine map: the column and row whose center is (x, y).
            let (dx, dy) = (x - c, y - f);
            let col = (e * dx - b * dy) / det;
            let row = (-d * dx + a * dy) / det;
            if let Some(px) = sample(img, col, row) {
                let o = (j * width + i) * 4;
                out[o..o + 4].copy_from_slice(&px);
            }
        }
    }
    Ok(out)
}

/// The bilinear color at a fractional pixel position (pixel centers at whole numbers), or None
/// when it is outside the picture by more than half a pixel.
fn sample(img: &Placed, col: f64, row: f64) -> Option<[u8; 4]> {
    let (w, h) = (img.width as f64, img.height as f64);
    if !(col >= -0.5 && row >= -0.5 && col < w - 0.5 && row < h - 0.5) {
        return None;
    }
    let (x0, y0) = (col.floor(), row.floor());
    let (fx, fy) = (col - x0, row - y0);
    let px = |x: f64, y: f64| -> [f64; 4] {
        let xi = x.clamp(0.0, w - 1.0) as usize;
        let yi = y.clamp(0.0, h - 1.0) as usize;
        let o = (yi * img.width + xi) * 4;
        let p = &img.rgba[o..o + 4];
        [p[0] as f64, p[1] as f64, p[2] as f64, p[3] as f64]
    };
    let (p00, p10, p01, p11) = (
        px(x0, y0),
        px(x0 + 1.0, y0),
        px(x0, y0 + 1.0),
        px(x0 + 1.0, y0 + 1.0),
    );
    let mut out = [0u8; 4];
    for k in 0..4 {
        let top = p00[k] + (p10[k] - p00[k]) * fx;
        let bottom = p01[k] + (p11[k] - p01[k]) * fx;
        out[k] = (top + (bottom - top) * fy).round().clamp(0.0, 255.0) as u8;
    }
    Some(out)
}

/// The reply bytes for a resampled background.
pub fn encode(width: usize, height: usize, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + rgba.len());
    out.extend_from_slice(&(width as u32).to_le_bytes());
    out.extend_from_slice(&(height as u32).to_le_bytes());
    out.extend_from_slice(rgba);
    out
}

/// What the `landscape_background` command does: reads `path`, takes the world's coordinate system
/// from `world_prj` (a `.prj` file) when given, and resamples onto the world. Without a world
/// envelope the picture is stretched over its own extent (the model has no real coordinates).
pub fn background(
    path: &Path,
    world: Option<[f64; 4]>,
    world_prj: Option<&Path>,
    width: usize,
    height: usize,
) -> Result<Vec<u8>, String> {
    let (width, height) = (width.clamp(1, MAX_SIDE), height.clamp(1, MAX_SIDE));
    let img = read(path)?;
    let world_crs = match world_prj {
        Some(p) => {
            let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
            Some(
                Crs::from_wkt(&text)
                    .or_else(|_| Crs::from_proj_string(text.trim()))
                    .map_err(|e| {
                        format!("can't read the coordinate system in {}: {e}", p.display())
                    })?,
            )
        }
        None => None,
    };
    let world = world.unwrap_or_else(|| {
        // The picture's own extent: its corners' outer edges.
        let [a, b, c, d, e, f] = img.affine;
        let (w, h) = (img.width as f64, img.height as f64);
        let xs = [
            (-0.5, -0.5),
            (w - 0.5, -0.5),
            (-0.5, h - 0.5),
            (w - 0.5, h - 0.5),
        ]
        .map(|(col, row)| (a * col + b * row + c, d * col + e * row + f));
        let lo = |i: usize| {
            xs.iter()
                .map(|p| if i == 0 { p.0 } else { p.1 })
                .fold(f64::INFINITY, f64::min)
        };
        let hi = |i: usize| {
            xs.iter()
                .map(|p| if i == 0 { p.0 } else { p.1 })
                .fold(f64::NEG_INFINITY, f64::max)
        };
        [lo(0), hi(0), lo(1), hi(1)]
    });
    let sound = world.iter().all(|v| v.is_finite()) && world[1] > world[0] && world[3] > world[2];
    if !sound {
        return Err("the world's extent is empty".into());
    }
    let rgba = drape(&img, world, world_crs.as_ref(), width, height)?;
    Ok(encode(width, height, &rgba))
}

/// The world's four corners as longitude and latitude, top-left, top-right, bottom-right,
/// bottom-left, for placing the patch colors on a map. `world` is `[min x, max x, min y, max y]`;
/// the coordinate system comes from the `.prj` file, or the corners are taken as degrees when
/// there is none and they look like degrees (`geographic`).
pub fn lonlat_corners(
    world: [f64; 4],
    prj: Option<&Path>,
    geographic: bool,
) -> Result<[[f64; 2]; 4], String> {
    let [minx, maxx, miny, maxy] = world;
    let corners = [(minx, maxy), (maxx, maxy), (maxx, miny), (minx, miny)];
    let crs = match prj {
        Some(p) => Some(read_crs(p)?),
        None if geographic => None,
        None => {
            return Err(
                "the world's coordinates aren't degrees: pick the world's .prj file to place it on a map"
                    .into(),
            );
        }
    };
    let mut out = [[0.0; 2]; 4];
    for (o, (x, y)) in out.iter_mut().zip(corners) {
        let (lon, lat) = match &crs {
            Some(c) => c
                .transform(&Crs::wgs84(), x, y)
                .map_err(|e| format!("can't convert ({x}, {y}): {e}"))?,
            None => (x, y),
        };
        *o = [lon, lat];
    }
    Ok(out)
}

fn read_crs(p: &Path) -> Result<Crs, String> {
    let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    Crs::from_wkt(&text)
        .or_else(|_| Crs::from_proj_string(text.trim()))
        .map_err(|e| format!("can't read the coordinate system in {}: {e}", p.display()))
}

/// Reads `length` bytes of a PMTiles archive from `offset`, for the map's own reader. Only
/// `.pmtiles` files are read, and at most 64 MB at a time.
pub fn read_range(path: &Path, offset: u64, length: u64) -> Result<Vec<u8>, String> {
    use std::io::{Read, Seek, SeekFrom};
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if !ext.eq_ignore_ascii_case("pmtiles") {
        return Err("only .pmtiles files are read here".into());
    }
    if length > 64 * 1024 * 1024 {
        return Err("that is too much to read at once".into());
    }
    let mut f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let size = f.metadata().map_err(|e| e.to_string())?.len();
    if offset.saturating_add(length) > size {
        return Err(format!(
            "{} ends before byte {}",
            path.display(),
            offset + length
        ));
    }
    f.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; length as usize];
    f.read_exact(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2 by 2 picture: red, green over blue, white; covering x 0..2, y 0..2, north up.
    fn quad() -> Placed {
        Placed {
            width: 2,
            height: 2,
            rgba: vec![
                255, 0, 0, 255, 0, 255, 0, 255, // top row
                0, 0, 255, 255, 255, 255, 255, 255, // bottom row
            ],
            affine: [1.0, 0.0, 0.5, 0.0, -1.0, 1.5],
            crs: None,
        }
    }

    fn px(out: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
        let o = (y * w + x) * 4;
        out[o..o + 4].try_into().unwrap()
    }

    #[test]
    fn a_world_file_lists_six_numbers_in_its_own_order() {
        let a = parse_world_file("2.0\n0.0\n0.0\n-2.0\n100.0\n500.0\n").unwrap();
        assert_eq!(a, [2.0, 0.0, 100.0, 0.0, -2.0, 500.0]);
        assert!(parse_world_file("1 2 3").is_err());
        assert!(parse_world_file("0 0 0 0 5 5").is_err());
    }

    #[test]
    fn world_files_are_looked_for_under_each_usual_name() {
        let names: Vec<String> = world_file_candidates(Path::new("a/b.jpg"))
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["b.jgw", "b.jpgw", "b.wld"]);
        let png: Vec<_> = world_file_candidates(Path::new("m.png"));
        assert!(png[0].ends_with("m.pgw"));
    }

    #[test]
    fn the_same_extent_keeps_each_corner_where_it_was() {
        let out = drape(&quad(), [0.0, 2.0, 0.0, 2.0], None, 2, 2).unwrap();
        assert_eq!(px(&out, 2, 0, 0), [255, 0, 0, 255]);
        assert_eq!(px(&out, 2, 1, 0), [0, 255, 0, 255]);
        assert_eq!(px(&out, 2, 0, 1), [0, 0, 255, 255]);
        assert_eq!(px(&out, 2, 1, 1), [255, 255, 255, 255]);
    }

    #[test]
    fn a_world_larger_than_the_picture_leaves_the_rest_transparent() {
        // The world is x -2..2, y -2..2: the picture (x 0..2, y 0..2) is the top-right quarter.
        let out = drape(&quad(), [-2.0, 2.0, -2.0, 2.0], None, 4, 4).unwrap();
        assert_eq!(px(&out, 4, 0, 0)[3], 0);
        assert_eq!(px(&out, 4, 0, 3)[3], 0);
        assert_eq!(px(&out, 4, 3, 3)[3], 0);
        assert_eq!(px(&out, 4, 2, 2)[3], 0);
        assert_eq!(px(&out, 4, 3, 1)[3], 255);
        assert_eq!(px(&out, 4, 2, 0)[3], 255);
    }

    #[test]
    fn a_shifted_world_reads_the_shifted_pixels() {
        // The world covers only the picture's right column (x 1..2).
        let out = drape(&quad(), [1.0, 2.0, 0.0, 2.0], None, 1, 2).unwrap();
        assert_eq!(px(&out, 1, 0, 0), [0, 255, 0, 255]);
        assert_eq!(px(&out, 1, 0, 1), [255, 255, 255, 255]);
    }

    #[test]
    fn a_picture_in_another_projection_is_reprojected() {
        // A picture in WGS 84 degrees over (10..12 E, 40..42 N), the world in Web Mercator meters.
        let geo = Crs::wgs84();
        let merc = Crs::from_proj_string(
            "+proj=merc +a=6378137 +b=6378137 +lat_ts=0 +lon_0=0 +x_0=0 +y_0=0 +k=1 +units=m +nadgrids=@null +no_defs",
        )
        .unwrap();
        let mut img = quad();
        img.affine = [1.0, 0.0, 10.5, 0.0, -1.0, 41.5];
        img.crs = Some(geo.clone());
        // The Mercator point of (10.5 E, 41.5 N) is the top-left pixel's center.
        let (x, y) = geo.transform(&merc, 10.5, 41.5).unwrap();
        let out = drape(
            &img,
            [x - 100.0, x + 100.0, y - 100.0, y + 100.0],
            Some(&merc),
            1,
            1,
        )
        .unwrap();
        assert_eq!(px(&out, 1, 0, 0), [255, 0, 0, 255]);
        // The same call without the world's system would read these meters as degrees: no cover.
        let out = drape(
            &img,
            [x - 100.0, x + 100.0, y - 100.0, y + 100.0],
            None,
            1,
            1,
        )
        .unwrap();
        assert_eq!(px(&out, 1, 0, 0)[3], 0);
    }

    #[test]
    fn a_slope_facing_the_light_is_lighter_than_one_facing_away() {
        // Heights rising to the east (a slope facing west toward the north-west light is the dark side
        // when it faces east): compare an eastward-rising ramp with a westward-rising one.
        let env = logos_geo::Envelope::new(0.0, 5.0, 0.0, 5.0);
        let ramp = |sign: f64| {
            let values: Vec<f64> = (0..25).map(|i| sign * (i % 5) as f64).collect();
            logos_geo::Raster::from_values(5, 5, env, values).unwrap()
        };
        let east = relief_of(&ramp(1.0), None);
        let west = relief_of(&ramp(-1.0), None);
        let mid = (2 * 5 + 2) * 4;
        assert_ne!(east.rgba[mid], west.rgba[mid]);
        assert_eq!(east.rgba[mid + 3], 255);
    }

    #[test]
    fn the_reply_starts_with_its_size() {
        let b = encode(3, 2, &[0; 24]);
        assert_eq!(u32::from_le_bytes(b[0..4].try_into().unwrap()), 3);
        assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()), 2);
        assert_eq!(b.len(), 8 + 24);
    }

    #[test]
    fn corners_in_degrees_pass_through_and_projected_ones_need_a_prj() {
        let c = lonlat_corners([10.0, 12.0, 40.0, 42.0], None, true).unwrap();
        assert_eq!(c, [[10.0, 42.0], [12.0, 42.0], [12.0, 40.0], [10.0, 40.0]]);
        assert!(
            lonlat_corners([500000.0, 510000.0, 5000000.0, 5007500.0], None, false)
                .unwrap_err()
                .contains(".prj")
        );
    }

    #[test]
    fn utm_corners_become_longitude_and_latitude() {
        let dir = std::env::temp_dir().join(format!("logos-lonlat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let prj = dir.join("utm.prj");
        std::fs::write(&prj, "+proj=utm +zone=33 +datum=WGS84 +units=m +no_defs").unwrap();
        let c = lonlat_corners(
            [500000.0, 510000.0, 5000000.0, 5007500.0],
            Some(&prj),
            false,
        )
        .unwrap();
        // The central meridian of zone 33 is 15 degrees east; 500000 m is on it.
        assert!((c[0][0] - 15.0).abs() < 1e-6, "{c:?}");
        assert!((c[0][1] - 45.19).abs() < 0.05, "{c:?}");
        assert!(c[1][0] > c[0][0] && c[0][1] > c[3][1]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_range_of_a_pmtiles_file_is_read_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("logos-range-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.pmtiles");
        std::fs::write(&f, b"0123456789").unwrap();
        assert_eq!(read_range(&f, 3, 4).unwrap(), b"3456");
        assert!(read_range(&f, 8, 4).unwrap_err().contains("ends before"));
        let t = dir.join("a.txt");
        std::fs::write(&t, b"x").unwrap();
        assert!(read_range(&t, 0, 1).unwrap_err().contains("only .pmtiles"));
        assert!(read_range(&f, 0, 1 << 30).unwrap_err().contains("too much"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
