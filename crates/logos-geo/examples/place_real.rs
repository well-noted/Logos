//! Checks and times the real-places path on real tiles already in a local cache folder. It
//! reads files only; it never touches the network.
//!
//! `cargo run --release -p logos-geo --example place_real -- <cache folder> <lon> <lat> <size m> <patch m>`
//!
//! The cache folder holds `copernicus-dem-glo30/*.tif` and `esa-worldcover-2021/*.tif`.

use std::path::Path;
use std::time::Instant;

use logos_geo::Envelope;
use logos_geo::place::geotiff::read_geotiff_window;
use logos_geo::place::grid::{Resampling, resample_to_grid};
use logos_geo::place::region::Region;
use logos_geo::{Raster, place::fetch::sha256_hex};

fn tiles(dir: &Path, window: Envelope) -> Vec<Raster> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).expect("cache folder").flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "tif") {
            let t = Instant::now();
            let g = read_geotiff_window(&p, window).expect("a readable GeoTIFF");
            let r = &g.raster;
            let sha = sha256_hex(&std::fs::read(&p).unwrap());
            println!(
                "{}: {} x {} cells, envelope {:?}, EPSG {:?}, nodata {:?}, read in {:.1} s, sha256 {}",
                p.file_name().unwrap().to_string_lossy(),
                r.width,
                r.height,
                r.envelope.to_list(),
                g.epsg,
                g.nodata,
                t.elapsed().as_secs_f64(),
                &sha[..16]
            );
            out.push(g.raster);
        }
    }
    out
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let cache = Path::new(&a[1]);
    let (lon, lat): (f64, f64) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let (size, patch): (f64, f64) = (a[4].parse().unwrap(), a[5].parse().unwrap());
    let region = Region::centered(lon, lat, size, size).unwrap();
    let b = region.bbox();
    let window = Envelope::new(
        b.min_x - 0.003,
        b.max_x + 0.003,
        b.min_y - 0.003,
        b.max_y + 0.003,
    );
    let dem = tiles(&cache.join("copernicus-dem-glo30"), window);
    let cover = tiles(&cache.join("esa-worldcover-2021"), window);
    let grid = region.patch_grid(patch).unwrap();
    println!(
        "area {:.1} km2, UTM {:?}, {} x {} = {} patches ({}), {} inside the outline",
        region.area_m2().unwrap() / 1e6,
        region.utm_zone(),
        grid.width,
        grid.height,
        grid.patch_count(),
        grid.size_class().name(),
        grid.inside_count()
    );
    let cell_m = logos_geo::place::grid::degrees_to_meters(dem[0].cell_width(), lat).0;
    let method = Resampling::for_elevation(patch, cell_m);
    println!("DEM cell about {cell_m:.1} m: {}", method.name());
    for (what, tiles, m) in [
        ("elevation", &dem, method),
        ("land cover", &cover, Resampling::Majority),
    ] {
        let t = Instant::now();
        let r = resample_to_grid(tiles, &grid, m).unwrap();
        let secs = t.elapsed().as_secs_f64();
        let ok: Vec<f64> = r.values.iter().copied().filter(|v| !v.is_nan()).collect();
        let (lo, hi) = ok
            .iter()
            .fold((f64::MAX, f64::MIN), |(l, h), &v| (l.min(v), h.max(v)));
        println!(
            "{what} ({}): {secs:.1} s, {} of {} patches have data, range {lo} to {hi}",
            m.name(),
            ok.len(),
            r.values.len()
        );
        if what == "land cover" {
            let mut raw = std::collections::BTreeMap::new();
            for v in tiles[0].values.iter().filter(|v| !v.is_nan()) {
                *raw.entry(*v as i64).or_insert(0u64) += 1;
            }
            let total: u64 = raw.values().sum();
            let shares: Vec<String> = raw
                .iter()
                .map(|(k, n)| format!("{k}: {:.1}%", 100.0 * *n as f64 / total as f64))
                .collect();
            println!("  source window shares: {}", shares.join(", "));
            let mut h = std::collections::BTreeMap::new();
            for v in &ok {
                *h.entry(*v as i64).or_insert(0u64) += 1;
            }
            println!("  classes: {h:?}");
        }
    }
}
