//! Reprojecting and resampling source rasters (tiles in longitude and latitude) onto a
//! world's patch grid in UTM.
//!
//! Two ways, by what the values mean:
//!
//! - `Nearest` and `Bilinear` look up the source at each patch center (the source's cell
//!   centers are the sample positions, as in `gis:resample`). Right for a smooth surface when
//!   the patch is about the source's cell size or finer.
//! - `Average` and `Majority` bin every source cell into the patch it falls in, so a coarse
//!   patch uses all the cells under it. `Average` is for a surface when patches are coarser
//!   than the source (a 30 m elevation at 100 m patches); `Majority` is for classes (land
//!   cover): the most frequent class wins, the smaller value on a tie, and cells with no data
//!   don't vote.
//!
//! A patch no source covers has no data (NaN).

use crate::place::region::PatchGrid;
use crate::{Crs, Error, Raster, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resampling {
    Nearest,
    Bilinear,
    Average,
    Majority,
}

impl Resampling {
    pub fn name(self) -> &'static str {
        match self {
            Resampling::Nearest => "nearest",
            Resampling::Bilinear => "bilinear",
            Resampling::Average => "average",
            Resampling::Majority => "majority",
        }
    }

    /// For an elevation surface: bilinear when the patch is no more than 1.5 source cells
    /// wide, else the average of the cells under it. `source_cell_m` is the source's cell
    /// size in meters.
    pub fn for_elevation(patch_size_m: f64, source_cell_m: f64) -> Resampling {
        if patch_size_m <= 1.5 * source_cell_m {
            Resampling::Bilinear
        } else {
            Resampling::Average
        }
    }
}

/// A source cell's size in meters at a latitude, for a raster in degrees.
pub fn degrees_to_meters(cell_degrees: f64, lat: f64) -> (f64, f64) {
    use logos_landscape::strict::cos;
    let m_per_deg_lat = 111_132.0 - 559.8 * cos(2.0 * lat.to_radians());
    (
        cell_degrees * m_per_deg_lat * cos(lat.to_radians()),
        cell_degrees * m_per_deg_lat,
    )
}

/// Tiles of one data set that share a coordinate system, looked up as one surface.
struct Mosaic<'a> {
    tiles: &'a [Raster],
}

impl Mosaic<'_> {
    fn tile_at(&self, x: f64, y: f64) -> Option<&Raster> {
        self.tiles.iter().find(|t| {
            let e = t.envelope;
            x >= e.min_x && x < e.max_x && y > e.min_y && y <= e.max_y
        })
    }

    fn nearest(&self, x: f64, y: f64) -> f64 {
        let Some(t) = self.tile_at(x, y) else {
            return f64::NAN;
        };
        let c = ((x - t.envelope.min_x) / t.cell_width()).floor() as i64;
        let r = ((t.envelope.max_y - y) / t.cell_height()).floor() as i64;
        t.value(c, r).unwrap_or(f64::NAN)
    }

    /// Bilinear between the four cell centers around the point, each looked up across tile
    /// edges; a missing one is left out and the weights renormalized.
    fn bilinear(&self, x: f64, y: f64) -> f64 {
        let Some(t) = self.tile_at(x, y) else {
            return f64::NAN;
        };
        let (cw, ch) = (t.cell_width(), t.cell_height());
        let u = (x - t.envelope.min_x) / cw - 0.5;
        let v = (t.envelope.max_y - y) / ch - 0.5;
        let (c0, r0) = (u.floor(), v.floor());
        let (fu, fv) = (u - c0, v - r0);
        let (mut sum, mut weight) = (0.0, 0.0);
        for (dc, dr, w) in [
            (0.0, 0.0, (1.0 - fu) * (1.0 - fv)),
            (1.0, 0.0, fu * (1.0 - fv)),
            (0.0, 1.0, (1.0 - fu) * fv),
            (1.0, 1.0, fu * fv),
        ] {
            if w == 0.0 {
                continue;
            }
            let px = t.envelope.min_x + (c0 + dc + 0.5) * cw;
            let py = t.envelope.max_y - (r0 + dr + 0.5) * ch;
            let val = self.nearest(px, py);
            if !val.is_nan() {
                sum += w * val;
                weight += w;
            }
        }
        if weight > 0.0 { sum / weight } else { f64::NAN }
    }
}

/// Resamples `tiles` onto `grid`. All tiles need a coordinate system; for `Nearest` and
/// `Bilinear` they must share one.
pub fn resample_to_grid(tiles: &[Raster], grid: &PatchGrid, method: Resampling) -> Result<Raster> {
    let target = grid.crs()?;
    let (w, h) = (grid.width as usize, grid.height as usize);
    let mut out = Raster::filled(w, h, grid.envelope, f64::NAN)?;
    out.crs = Some(target.clone());
    if tiles.is_empty() {
        return Ok(out);
    }
    for t in tiles {
        if t.crs.is_none() {
            return Err(Error::Invalid(
                "a source tile has no coordinate system".into(),
            ));
        }
    }
    match method {
        Resampling::Nearest | Resampling::Bilinear => {
            let src = tiles[0].crs.clone().expect("checked above");
            if tiles.iter().any(|t| t.crs.as_ref() != Some(&src)) {
                return Err(Error::Invalid(
                    "tiles in different coordinate systems can't be sampled together".into(),
                ));
            }
            let mosaic = Mosaic { tiles };
            let ps = grid.patch_size_m;
            for row in 0..h {
                let y = grid.envelope.max_y - (row as f64 + 0.5) * ps;
                for col in 0..w {
                    let x = grid.envelope.min_x + (col as f64 + 0.5) * ps;
                    let (sx, sy) = target.transform(&src, x, y)?;
                    out.values[row * w + col] = if method == Resampling::Nearest {
                        mosaic.nearest(sx, sy)
                    } else {
                        mosaic.bilinear(sx, sy)
                    };
                }
            }
        }
        Resampling::Average | Resampling::Majority => {
            bin_cells(tiles, grid, &target, method, &mut out)?
        }
    }
    Ok(out)
}

fn bin_cells(
    tiles: &[Raster],
    grid: &PatchGrid,
    target: &Crs,
    method: Resampling,
    out: &mut Raster,
) -> Result<()> {
    let (w, h) = (grid.width as usize, grid.height as usize);
    let ps = grid.patch_size_m;
    // Sum and count for the average; a small list of (class, count) for the majority.
    let mut sums = vec![
        (0.0f64, 0u32);
        if method == Resampling::Average {
            w * h
        } else {
            0
        }
    ];
    let mut votes: Vec<Vec<(f64, u32)>> = vec![
        Vec::new();
        if method == Resampling::Majority {
            w * h
        } else {
            0
        }
    ];
    for tile in tiles {
        let src = tile.crs.clone().expect("checked by the caller");
        // The source cells that can fall in the grid: the grid's edge, in the source's
        // coordinates, with a cell of margin.
        let e = grid.envelope;
        let mut lo = (f64::MAX, f64::MAX);
        let mut hi = (f64::MIN, f64::MIN);
        let n = 16;
        for i in 0..=n {
            let f = i as f64 / n as f64;
            for (x, y) in [
                (e.min_x + f * e.width(), e.min_y),
                (e.min_x + f * e.width(), e.max_y),
                (e.min_x, e.min_y + f * e.height()),
                (e.max_x, e.min_y + f * e.height()),
            ] {
                let (sx, sy) = target.transform(&src, x, y)?;
                lo = (lo.0.min(sx), lo.1.min(sy));
                hi = (hi.0.max(sx), hi.1.max(sy));
            }
        }
        let (cw, ch) = (tile.cell_width(), tile.cell_height());
        let te = tile.envelope;
        let c0 = (((lo.0 - te.min_x) / cw).floor() - 1.0).max(0.0) as usize;
        let c1 = ((((hi.0 - te.min_x) / cw).ceil() + 1.0).max(0.0) as usize).min(tile.width);
        let r0 = (((te.max_y - hi.1) / ch).floor() - 1.0).max(0.0) as usize;
        let r1 = ((((te.max_y - lo.1) / ch).ceil() + 1.0).max(0.0) as usize).min(tile.height);
        for r in r0..r1 {
            let sy = te.max_y - (r as f64 + 0.5) * ch;
            for c in c0..c1 {
                let v = tile.values[r * tile.width + c];
                if v.is_nan() {
                    continue;
                }
                let sx = te.min_x + (c as f64 + 0.5) * cw;
                let (x, y) = src.transform(target, sx, sy)?;
                let (fx, fy) = ((x - e.min_x) / ps, (e.max_y - y) / ps);
                if fx < 0.0 || fy < 0.0 || fx >= w as f64 || fy >= h as f64 {
                    continue;
                }
                let i = fy as usize * w + fx as usize;
                if method == Resampling::Average {
                    sums[i].0 += v;
                    sums[i].1 += 1;
                } else if let Some(slot) = votes[i].iter_mut().find(|(k, _)| *k == v) {
                    slot.1 += 1;
                } else {
                    votes[i].push((v, 1));
                }
            }
        }
    }
    for i in 0..w * h {
        out.values[i] = if method == Resampling::Average {
            if sums[i].1 > 0 {
                sums[i].0 / sums[i].1 as f64
            } else {
                f64::NAN
            }
        } else {
            votes[i]
                .iter()
                .fold(None::<(f64, u32)>, |best, &(k, n)| match best {
                    Some((bk, bn)) if bn > n || (bn == n && bk < k) => Some((bk, bn)),
                    _ => Some((k, n)),
                })
                .map_or(f64::NAN, |(k, _)| k)
        };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Envelope;
    use crate::place::region::Region;

    /// A tile in degrees over [west, east] x [south, north] whose value is a plane
    /// `a + b*lon + c*lat` at cell centers.
    fn plane_tile(
        west: f64,
        south: f64,
        east: f64,
        north: f64,
        n: usize,
        f: impl Fn(f64, f64) -> f64,
    ) -> Raster {
        let mut t = Raster::filled(n, n, Envelope::new(west, east, south, north), 0.0).unwrap();
        t.crs = Some(Crs::wgs84());
        let (cw, ch) = (t.cell_width(), t.cell_height());
        for r in 0..n {
            for c in 0..n {
                t.values[r * n + c] =
                    f(west + (c as f64 + 0.5) * cw, north - (r as f64 + 0.5) * ch);
            }
        }
        t
    }

    #[test]
    fn bilinear_reproduces_a_plane_even_across_a_tile_seam() {
        let f = |lon: f64, lat: f64| 100.0 + 50.0 * lon + 80.0 * lat;
        let tiles = [
            plane_tile(0.0, 40.0, 1.0, 41.0, 200, f),
            plane_tile(1.0, 40.0, 2.0, 41.0, 200, f),
        ];
        // Around lon 1.0, lat 40.5: centered on the seam, 3 km on a side.
        let region = Region::centered(1.0, 40.5, 3000.0, 3000.0).unwrap();
        let grid = region.patch_grid(100.0).unwrap();
        let out = resample_to_grid(&tiles, &grid, Resampling::Bilinear).unwrap();
        let utm = grid.crs().unwrap();
        let wgs = Crs::wgs84();
        for (c, r) in [(0usize, 0usize), (15, 15), (29, 3), (14, 29)] {
            let x = grid.envelope.min_x + (c as f64 + 0.5) * 100.0;
            let y = grid.envelope.max_y - (r as f64 + 0.5) * 100.0;
            let (lon, lat) = utm.transform(&wgs, x, y).unwrap();
            let got = out.values[r * out.width + c];
            assert!(
                (got - f(lon, lat)).abs() < 1e-6 * 100.0 + 0.01,
                "{got} vs {}",
                f(lon, lat)
            );
        }
        assert!(out.values.iter().all(|v| !v.is_nan()));
    }

    #[test]
    fn a_patch_with_no_source_has_no_data() {
        let f = |_: f64, _: f64| 5.0;
        let tiles = [plane_tile(0.0, 40.0, 1.0, 41.0, 50, f)];
        let region = Region::centered(1.0, 40.5, 4000.0, 2000.0).unwrap();
        let grid = region.patch_grid(200.0).unwrap();
        let out = resample_to_grid(&tiles, &grid, Resampling::Nearest).unwrap();
        let (nan, ok) =
            out.values.iter().fold(
                (0, 0),
                |(n, o), v| if v.is_nan() { (n + 1, o) } else { (n, o + 1) },
            );
        assert!(nan > 0 && ok > 0);
        // The left part of the grid is on the tile, the right part is not.
        assert_eq!(out.values[out.width / 4], 5.0);
        assert!(out.values[out.width * 3 / 4].is_nan());
    }

    #[test]
    fn the_average_of_a_plane_is_the_plane_at_the_patch_center() {
        let f = |lon: f64, lat: f64| 10.0 * lon + 20.0 * lat;
        // 0.01-degree-ish cells (about 1 km) in a 0.5 degree tile, patches of 5 km.
        let tiles = [plane_tile(9.5, 44.5, 10.5, 45.5, 100, f)];
        let region = Region::centered(10.0, 45.0, 20_000.0, 20_000.0).unwrap();
        let grid = region.patch_grid(5000.0).unwrap();
        let out = resample_to_grid(&tiles, &grid, Resampling::Average).unwrap();
        let utm = grid.crs().unwrap();
        let wgs = Crs::wgs84();
        let (c, r) = (2usize, 2usize);
        let x = grid.envelope.min_x + (c as f64 + 0.5) * 5000.0;
        let y = grid.envelope.max_y - (r as f64 + 0.5) * 5000.0;
        let (lon, lat) = utm.transform(&wgs, x, y).unwrap();
        let got = out.values[r * out.width + c];
        assert!((got - f(lon, lat)).abs() < 0.2, "{got} vs {}", f(lon, lat));
    }

    #[test]
    fn the_majority_class_wins_and_ties_go_to_the_smaller() {
        // Left half class 10, right half class 40, over 2 km of longitude; patches of 1 km
        // in two columns: each patch holds one class only, except one made from a 3:1 mix.
        let mut t = plane_tile(10.0, 45.0, 10.03, 45.03, 30, |lon, _| {
            if lon < 10.015 { 10.0 } else { 40.0 }
        });
        let region = Region::centered(10.015, 45.015, 2000.0, 1000.0).unwrap();
        let grid = region.patch_grid(1000.0).unwrap();
        let out = resample_to_grid(std::slice::from_ref(&t), &grid, Resampling::Majority).unwrap();
        let vals: std::collections::BTreeSet<i64> = out
            .values
            .iter()
            .filter(|v| !v.is_nan())
            .map(|&v| v as i64)
            .collect();
        assert!(vals.is_subset(&[10, 40].into_iter().collect()), "{vals:?}");
        assert!(vals.contains(&10) && vals.contains(&40));
        // No-data cells don't vote.
        for v in &mut t.values {
            if *v == 10.0 {
                *v = f64::NAN;
            }
        }
        let out = resample_to_grid(&[t], &grid, Resampling::Majority).unwrap();
        assert!(out.values.iter().all(|v| v.is_nan() || *v == 40.0));
    }

    #[test]
    fn elevation_method_follows_the_patch_size() {
        assert_eq!(Resampling::for_elevation(30.0, 30.0), Resampling::Bilinear);
        assert_eq!(Resampling::for_elevation(100.0, 30.0), Resampling::Average);
        let (x, y) = degrees_to_meters(1.0 / 3600.0 * 1.0, 0.0);
        assert!((x - 30.9).abs() < 0.2 && (y - 30.7).abs() < 0.2, "{x} {y}");
    }
}
