//! Writing a world's files, in the formats NetLogo's `gis` extension loads, and the record of
//! where everything came from.
//!
//! Written under the model's `data` folder (the caller picks it):
//!
//! | File | Content |
//! |---|---|
//! | `elevation.asc`, `elevation.prj` | The elevation grid in UTM meters, 0.01 m steps |
//! | `landcover.asc`, `landcover.prj`, `landcover.csv` | WorldCover classes, and the class table |
//! | `waterways.geojson`, `waterways.prj` | OSM waterway lines projected to UTM and clipped to the grid |
//! | `rivers.asc`, `rivers.prj` | On request: 1 where a waterway crosses a patch, else 0 |
//! | `ATTRIBUTION.md` | The notice each source used requires |
//!
//! Everything is staged in a temporary folder and moved into place only when all of it is
//! made, so a failure leaves no half-written world. A file that is already there is replaced
//! only if an earlier import wrote it and it hasn't been changed since (its SHA-256 matches
//! the earlier record): a user's own file is never overwritten.

use std::path::Path;

use crate::io::format_ascii_grid;
use crate::place::fetch::{Fetched, sha256_hex};
use crate::place::grid::Resampling;
use crate::place::osm;
use crate::place::region::{PatchGrid, utm_wkt};
use crate::place::sources::{self, SourceId, WORLDCOVER_CLASSES};
use crate::{Error, Raster, Result};

/// A line as its points, in the grid's coordinates.
pub type Line = Vec<(f64, f64)>;

/// What goes into a world.
pub struct WorldInputs<'a> {
    pub grid: &'a PatchGrid,
    /// On the grid, from [`crate::place::grid::resample_to_grid`].
    pub elevation: Option<&'a Raster>,
    pub elevation_method: Resampling,
    pub land_cover: Option<&'a Raster>,
    /// The Overpass answer already turned into GeoJSON in longitude and latitude (see
    /// [`crate::place::fetch::overpass_to_geojson`]).
    pub waterways_geojson: Option<&'a str>,
    /// Also write `rivers.asc`.
    pub rivers_grid: bool,
    /// The roads answer as GeoJSON in longitude and latitude (see
    /// [`crate::place::osm::roads_to_geojson`]); `roads.geojson` and `road-distance.asc`.
    pub roads_geojson: Option<&'a str>,
    /// The lakes answer as GeoJSON in longitude and latitude (see
    /// [`crate::place::osm::lakes_to_geojson`]); `lakes.geojson` and `lakes.asc`.
    pub lakes_geojson: Option<&'a str>,
    /// Every file the data came from, for the record.
    pub fetched: &'a [Fetched],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenFile {
    /// Relative to the folder written into, with `/`.
    pub path: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRecord {
    pub id: SourceId,
    pub files: Vec<Fetched>,
}

/// The record for `logos.toml`'s `[landscape.place]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Provenance {
    pub grid: PatchGrid,
    pub elevation_method: Option<Resampling>,
    pub sources: Vec<SourceRecord>,
    pub written: Vec<WrittenFile>,
}

/// Writes the world into `dir` and returns its record. `previous` is the record of an earlier
/// import into the same folder, if any.
pub fn write_world(
    dir: &Path,
    inputs: &WorldInputs<'_>,
    previous: Option<&Provenance>,
) -> Result<Provenance> {
    let grid = inputs.grid;
    let prj = utm_wkt(grid.zone, grid.south);
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut used: Vec<SourceId> = Vec::new();
    let mut note_used = |id: SourceId| {
        if !used.contains(&id) {
            used.push(id);
        }
    };

    if let Some(e) = inputs.elevation {
        check_on_grid(e, grid, "elevation")?;
        let mut rounded = e.clone();
        for v in &mut rounded.values {
            if !v.is_nan() {
                *v = (*v * 100.0).round() / 100.0;
            }
        }
        files.push((
            "elevation.asc".into(),
            format_ascii_grid(&rounded).into_bytes(),
        ));
        files.push(("elevation.prj".into(), prj.clone().into_bytes()));
        files.push((
            "elevation.dictionary.toml".into(),
            elevation_dictionary(grid, inputs.elevation_method, inputs.fetched).into_bytes(),
        ));
        for f in inputs.fetched {
            if matches!(
                f.source,
                SourceId::CopernicusDemGlo30 | SourceId::CopernicusDemGlo90
            ) {
                note_used(f.source);
            }
        }
    }
    if let Some(c) = inputs.land_cover {
        check_on_grid(c, grid, "land cover")?;
        files.push(("landcover.asc".into(), format_ascii_grid(c).into_bytes()));
        files.push(("landcover.prj".into(), prj.clone().into_bytes()));
        let mut csv = String::from("code,class\n");
        for (code, name) in WORLDCOVER_CLASSES {
            csv.push_str(&format!("{code},{name}\n"));
        }
        files.push(("landcover.csv".into(), csv.into_bytes()));
        note_used(SourceId::WorldCover2021);
    }
    if let Some(text) = inputs.waterways_geojson {
        let (geojson, lines) = project_waterways(text, grid)?;
        files.push(("waterways.geojson".into(), geojson.into_bytes()));
        files.push(("waterways.prj".into(), prj.clone().into_bytes()));
        if inputs.rivers_grid {
            files.push((
                "rivers.asc".into(),
                format_ascii_grid(&rasterize_lines(&lines, grid)?).into_bytes(),
            ));
            files.push(("rivers.prj".into(), prj.clone().into_bytes()));
        }
        note_used(SourceId::OsmWaterways);
    }
    if let Some(text) = inputs.roads_geojson {
        let all = osm::project_lines(text, grid)?;
        let (clipped, _) = project_waterways(text, grid)?;
        files.push(("roads.geojson".into(), clipped.into_bytes()));
        files.push(("roads.prj".into(), prj.clone().into_bytes()));
        // Only when there is a road to measure to: a grid of NODATA says nothing.
        if all.iter().any(|l| l.len() >= 2) {
            files.push((
                "road-distance.asc".into(),
                format_ascii_grid(&osm::road_distance(&all, grid)?).into_bytes(),
            ));
            files.push(("road-distance.prj".into(), prj.clone().into_bytes()));
        }
        note_used(SourceId::OsmRoads);
    }
    if let Some(text) = inputs.lakes_geojson {
        let (geojson, polygons) = osm::project_lakes(text, grid)?;
        files.push(("lakes.geojson".into(), geojson.into_bytes()));
        files.push((
            "lakes.asc".into(),
            format_ascii_grid(&osm::lake_mask(&polygons, grid)?).into_bytes(),
        ));
        files.push(("lakes.prj".into(), prj.clone().into_bytes()));
        note_used(SourceId::OsmLakes);
    }
    if files.is_empty() {
        return Err(Error::Invalid("nothing to write".into()));
    }
    // The notice for a source goes in whenever one of its files was read.
    for f in inputs.fetched {
        if !used.contains(&f.source)
            && matches!(f.source, SourceId::CopernicusDemGlo90)
            && inputs.elevation.is_some()
        {
            used.push(f.source);
        }
    }
    // A source an earlier import into this folder used keeps its notice and its record when a
    // later import adds others (elevation first, roads another day): nothing is dropped.
    let earlier: Vec<&SourceRecord> = previous
        .map(|p| p.sources.iter().filter(|s| !used.contains(&s.id)).collect())
        .unwrap_or_default();
    let mut credited: Vec<SourceId> = earlier.iter().map(|s| s.id).collect();
    credited.extend(used.iter().copied());
    files.push(("ATTRIBUTION.md".into(), attribution(&credited).into_bytes()));

    let mut written: Vec<WrittenFile> = previous
        .map(|p| {
            p.written
                .iter()
                .filter(|w| !files.iter().any(|(n, _)| n == &w.path) && dir.join(&w.path).is_file())
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    written.extend(files.iter().map(|(p, b)| WrittenFile {
        path: p.clone(),
        sha256: sha256_hex(b),
    }));

    // A file that is there must be one an earlier import wrote and nobody changed.
    for (name, _) in &files {
        let target = dir.join(name);
        if let Ok(existing) = std::fs::read(&target) {
            let ours = previous
                .and_then(|p| p.written.iter().find(|w| &w.path == name))
                .is_some_and(|w| w.sha256 == sha256_hex(&existing));
            if !ours {
                return Err(Error::Invalid(format!(
                    "{} already exists and wasn't written by an earlier import, or was changed since; \
it is left alone",
                    target.display()
                )));
            }
        }
    }

    let io = |p: &Path| {
        let p = p.display().to_string();
        move |source| Error::Io { path: p, source }
    };
    std::fs::create_dir_all(dir).map_err(io(dir))?;
    let stage = dir.join(".logos-import-tmp");
    let _ = std::fs::remove_dir_all(&stage);
    std::fs::create_dir_all(&stage).map_err(io(&stage))?;
    let result = (|| -> Result<()> {
        for (name, bytes) in &files {
            std::fs::write(stage.join(name), bytes).map_err(io(&stage.join(name)))?;
        }
        for (name, _) in &files {
            std::fs::rename(stage.join(name), dir.join(name)).map_err(io(&dir.join(name)))?;
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&stage);
    result?;

    let mut sources: Vec<SourceRecord> = earlier.into_iter().cloned().collect();
    sources.extend(used.iter().map(|&id| {
        SourceRecord {
            id,
            files: inputs
                .fetched
                .iter()
                .filter(|f| f.source == id)
                .cloned()
                .collect(),
        }
    }));
    Ok(Provenance {
        grid: grid.clone(),
        elevation_method: inputs.elevation.map(|_| inputs.elevation_method),
        sources,
        written,
    })
}

fn check_on_grid(r: &Raster, grid: &PatchGrid, what: &str) -> Result<()> {
    if r.width as u64 != grid.width || r.height as u64 != grid.height || r.envelope != grid.envelope
    {
        return Err(Error::Invalid(format!(
            "the {what} raster isn't on the world's grid"
        )));
    }
    Ok(())
}

/// `ATTRIBUTION.md`: each source's notice and license, and the ODbL note for OSM.
pub fn attribution(used: &[SourceId]) -> String {
    let mut out = String::from(
        "# Attribution\n\nThis folder's data files were made by Logos from the public data sets below. \
Keep these notices with the files, and in any model or publication that uses them.\n",
    );
    for &id in used {
        let i = sources::info(id);
        out.push_str(&format!(
            "\n## {}\n\n- Version: {}\n- License: {} ({})\n- Notice: {}\n",
            i.name, i.version, i.license, i.license_url, i.notice
        ));
        if i.share_alike {
            let derived = match id {
                SourceId::OsmWaterways => "`waterways.geojson` (and `rivers.asc`, made from it)",
                SourceId::OsmRoads => "`roads.geojson` (and `road-distance.asc`, made from it)",
                SourceId::OsmLakes => "`lakes.geojson` (and `lakes.asc`, made from it)",
                _ => "The files made from it",
            };
            out.push_str(&format!(
                "- Share-alike: {derived} is a derived database. If you share it, share it under the ODbL and keep the notice above.
"
            ));
        }
    }
    out
}

/// OSM lines in longitude and latitude to GeoJSON in the grid's UTM coordinates, clipped to
/// the grid's envelope; and the same lines as point lists.
pub fn project_waterways(geojson: &str, grid: &PatchGrid) -> Result<(String, Vec<Line>)> {
    let v: serde_json::Value =
        serde_json::from_str(geojson).map_err(|e| Error::Invalid(e.to_string()))?;
    let wgs = crate::Crs::wgs84();
    let utm = grid.crs()?;
    let mut features = Vec::new();
    let mut all = Vec::new();
    for f in v["features"].as_array().into_iter().flatten() {
        let Some(coords) = f["geometry"]["coordinates"].as_array() else {
            continue;
        };
        let mut pts = Vec::new();
        for c in coords {
            if let (Some(x), Some(y)) = (c[0].as_f64(), c[1].as_f64()) {
                pts.push(wgs.transform(&utm, x, y)?);
            }
        }
        for piece in clip_line(&pts, grid) {
            features.push(serde_json::json!({
                "type": "Feature",
                "properties": f["properties"],
                "geometry": { "type": "LineString", "coordinates": piece.iter().map(|&(x, y)| [(x * 100.0).round() / 100.0, (y * 100.0).round() / 100.0]).collect::<Vec<_>>() },
            }));
            all.push(piece);
        }
    }
    let text = serde_json::to_string(
        &serde_json::json!({ "type": "FeatureCollection", "features": features }),
    )
    .map_err(|e| Error::Invalid(e.to_string()))?;
    Ok((text, all))
}

/// The parts of a line inside the grid's envelope (Liang-Barsky on each segment, pieces
/// joined where consecutive segments stay inside).
fn clip_line(pts: &[(f64, f64)], grid: &PatchGrid) -> Vec<Line> {
    let e = grid.envelope;
    let mut pieces: Vec<Line> = Vec::new();
    let mut current: Vec<(f64, f64)> = Vec::new();
    for w in pts.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        let (dx, dy) = (x1 - x0, y1 - y0);
        let (mut t0, mut t1) = (0.0f64, 1.0f64);
        let mut inside = true;
        for (p, q) in [
            (-dx, x0 - e.min_x),
            (dx, e.max_x - x0),
            (-dy, y0 - e.min_y),
            (dy, e.max_y - y0),
        ] {
            if p == 0.0 {
                if q < 0.0 {
                    inside = false;
                }
            } else {
                let r = q / p;
                if p < 0.0 {
                    t0 = t0.max(r)
                } else {
                    t1 = t1.min(r)
                }
            }
        }
        if !inside || t0 > t1 {
            if current.len() >= 2 {
                pieces.push(std::mem::take(&mut current));
            }
            current.clear();
            continue;
        }
        let a = (x0 + t0 * dx, y0 + t0 * dy);
        let b = (x0 + t1 * dx, y0 + t1 * dy);
        if current.last().is_some_and(|&l| l != a) {
            pieces.push(std::mem::take(&mut current));
        }
        if current.is_empty() {
            current.push(a);
        }
        current.push(b);
        if t1 < 1.0 {
            pieces.push(std::mem::take(&mut current));
        }
    }
    if current.len() >= 2 {
        pieces.push(current);
    }
    pieces
}

/// 1 on every patch a line crosses, 0 elsewhere.
pub fn rasterize_lines(lines: &[Vec<(f64, f64)>], grid: &PatchGrid) -> Result<Raster> {
    let (w, h) = (grid.width as usize, grid.height as usize);
    let mut r = Raster::filled(w, h, grid.envelope, 0.0)?;
    r.crs = Some(grid.crs()?);
    let ps = grid.patch_size_m;
    let e = grid.envelope;
    for line in lines {
        for seg in line.windows(2) {
            let ((x0, y0), (x1, y1)) = (seg[0], seg[1]);
            let steps = ((crate::length(x1 - x0, y1 - y0) / (ps / 4.0)).ceil() as usize).max(1);
            for i in 0..=steps {
                let t = i as f64 / steps as f64;
                let (x, y) = (x0 + t * (x1 - x0), y0 + t * (y1 - y0));
                let (c, rw) = (((x - e.min_x) / ps).floor(), ((e.max_y - y) / ps).floor());
                if c >= 0.0 && rw >= 0.0 && (c as usize) < w && (rw as usize) < h {
                    r.values[rw as usize * w + c as usize] = 1.0;
                }
            }
        }
    }
    Ok(r)
}

// ---- the record ----

/// `elevation.dictionary.toml`: what the grid is, where it came from, under which license and
/// with which credit line (GLO-30's, from its license text, article 6), and the tiles it was
/// made from with their hashes.
pub fn elevation_dictionary(grid: &PatchGrid, method: Resampling, fetched: &[Fetched]) -> String {
    let info = sources::info(SourceId::CopernicusDemGlo30);
    let tiles: Vec<&Fetched> = fetched
        .iter()
        .filter(|f| f.source == SourceId::CopernicusDemGlo30)
        .collect();
    let retrieved = tiles.iter().map(|f| f.fetched_unix).max().unwrap_or(0);
    let mut s = format!(
        "description = {}
source = {}
url = {}
retrieved = {}
format = \"ESRI ASCII grid\"
license = {}
",
        q(&format!(
            "Elevation of the area: one value for each patch of {} m in WGS 84 / UTM zone {}{}, the {} of the Copernicus GLO-30 cells under the patch, in meters, to the centimeter. GLO-30 is a surface model of 2011 to 2015: it is the top of buildings and trees, not the bare ground.",
            fl(grid.patch_size_m),
            grid.zone,
            if grid.south { "S" } else { "N" },
            method.name()
        )),
        q(&format!(
            "{} ({}), {}. Credit line: {}",
            info.name, info.version, info.host, info.notice
        )),
        q("https://registry.opendata.aws/copernicus-dem/"),
        q(&iso_utc(retrieved)),
        q(&format!(
            "{}. The credit line above is also in ATTRIBUTION.md beside this file; keep it with the data and in anything made from it. Terms: {}",
            info.license, info.license_url
        )),
    );
    s.push_str(&format!(
        "
[era]
from = 2011
to = 2015
basis = \"observed\"

[derived]
by = \"Logos, Get elevation (place::import)\"
resampling = {}
",
        q(method.name())
    ));
    for f in tiles {
        s.push_str(&format!(
            "
[[derived.sources]]
file = {}
url = {}
bytes = {}
sha256 = {}
",
            q(&f.file_name),
            q(&f.url),
            f.bytes,
            q(&f.sha256)
        ));
    }
    s
}

fn q(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// `1970-01-01T00:00:00Z` from seconds since the epoch (the civil-from-days algorithm).
pub fn iso_utc(unix: u64) -> String {
    let (days, secs) = ((unix / 86_400) as i64, unix % 86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

impl Provenance {
    /// The `[landscape.place]` tables of `logos.toml`: the area's grid, each source with its
    /// version and license, each fetched file's URL and SHA-256, and each written file's
    /// SHA-256.
    pub fn to_toml(&self) -> String {
        let g = &self.grid;
        let mut s = String::new();
        s.push_str("[landscape.place]\n");
        s.push_str(&format!(
            "crs = {}\nzone = {}\nsouth = {}\npatch_size_m = {}\nwidth = {}\nheight = {}\n",
            q(&format!(
                "WGS 84 / UTM zone {}{}",
                g.zone,
                if g.south { "S" } else { "N" }
            )),
            g.zone,
            g.south,
            fl(g.patch_size_m),
            g.width,
            g.height
        ));
        let e = g.envelope;
        s.push_str(&format!(
            "envelope = [{}, {}, {}, {}]\n",
            fl(e.min_x),
            fl(e.max_x),
            fl(e.min_y),
            fl(e.max_y)
        ));
        if let Some(m) = self.elevation_method {
            s.push_str(&format!("elevation_resampling = {}\n", q(m.name())));
        }
        for src in &self.sources {
            let i = sources::info(src.id);
            s.push_str(&format!(
                "\n[[landscape.place.sources]]\nname = {}\nversion = {}\nlicense = {}\nlicense_url = {}\n",
                q(i.name),
                q(i.version),
                q(i.license),
                q(i.license_url)
            ));
            for f in &src.files {
                s.push_str(&format!(
                    "\n[[landscape.place.sources.files]]\nurl = {}\nfile = {}\nbytes = {}\nsha256 = {}\nfetched = {}\n",
                    q(&f.url),
                    q(&f.file_name),
                    f.bytes,
                    q(&f.sha256),
                    q(&iso_utc(f.fetched_unix))
                ));
            }
        }
        for w in &self.written {
            s.push_str(&format!(
                "\n[[landscape.place.written]]\npath = {}\nsha256 = {}\n",
                q(&w.path),
                q(&w.sha256)
            ));
        }
        s
    }

    /// What a re-import changed, in words: a fetched file whose SHA-256 differs from the
    /// earlier one at the same URL (the provider changed it), files that are new or gone,
    /// and written files whose content differs.
    pub fn changes_since(&self, earlier: &Provenance) -> Vec<String> {
        let mut out = Vec::new();
        let urls = |p: &Provenance| -> Vec<(String, String)> {
            p.sources
                .iter()
                .flat_map(|s| s.files.iter().map(|f| (f.url.clone(), f.sha256.clone())))
                .collect()
        };
        let (new, old) = (urls(self), urls(earlier));
        for (url, sha) in &new {
            match old.iter().find(|(u, _)| u == url) {
                Some((_, o)) if o != sha => out.push(format!("the provider changed {url}")),
                None => out.push(format!("{url} is new")),
                _ => {}
            }
        }
        for (url, _) in &old {
            if !new.iter().any(|(u, _)| u == url) {
                out.push(format!("{url} is no longer used"));
            }
        }
        for w in &self.written {
            match earlier.written.iter().find(|o| o.path == w.path) {
                Some(o) if o.sha256 != w.sha256 => out.push(format!("{} differs", w.path)),
                None => out.push(format!("{} is new", w.path)),
                _ => {}
            }
        }
        out
    }
}

fn fl(x: f64) -> String {
    let s = x.to_string();
    if s.contains('.') || s.contains('e') {
        s
    } else {
        format!("{s}.0")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{read_ascii_grid, read_geojson};
    use crate::place::fetch::{Fetched, overpass_to_geojson};
    use crate::place::region::Region;
    use std::path::PathBuf;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("logos-geo-world-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn grid() -> PatchGrid {
        Region::centered(-0.3, 38.7, 3000.0, 2000.0)
            .unwrap()
            .patch_grid(100.0)
            .unwrap()
    }

    fn on_grid(g: &PatchGrid, f: impl Fn(usize, usize) -> f64) -> Raster {
        let (w, h) = (g.width as usize, g.height as usize);
        let mut r = Raster::filled(w, h, g.envelope, 0.0).unwrap();
        r.crs = Some(g.crs().unwrap());
        for row in 0..h {
            for col in 0..w {
                r.values[row * w + col] = f(col, row);
            }
        }
        r
    }

    fn fetched(source: SourceId, url: &str, sha: &str) -> Fetched {
        Fetched {
            source,
            url: url.into(),
            file_name: url.rsplit('/').next().unwrap().into(),
            path: PathBuf::new(),
            bytes: 10,
            sha256: sha.into(),
            from_cache: false,
            fetched_unix: 1_794_700_800,
        }
    }

    fn lines_json(g: &PatchGrid) -> String {
        // A stream through the middle of the grid, west to east, 2 km long, and one beyond it.
        let utm = g.crs().unwrap();
        let wgs = crate::Crs::wgs84();
        let (cx, cy) = (
            (g.envelope.min_x + g.envelope.max_x) / 2.0,
            (g.envelope.min_y + g.envelope.max_y) / 2.0,
        );
        let a = utm.transform(&wgs, cx - 1000.0, cy).unwrap();
        let b = utm.transform(&wgs, cx + 1000.0, cy).unwrap();
        let far = utm.transform(&wgs, cx + 50_000.0, cy).unwrap();
        let far2 = utm.transform(&wgs, cx + 51_000.0, cy).unwrap();
        let osm = serde_json::json!({"elements":[
            {"type":"way","id":1,"tags":{"waterway":"stream","name":"A"},
             "geometry":[{"lon":a.0,"lat":a.1},{"lon":b.0,"lat":b.1}]},
            {"type":"way","id":2,"tags":{"waterway":"river"},
             "geometry":[{"lon":far.0,"lat":far.1},{"lon":far2.0,"lat":far2.1}]}]});
        overpass_to_geojson(osm.to_string().as_bytes()).unwrap()
    }

    #[test]
    fn a_world_is_written_with_grids_prj_notices_and_a_record() {
        let g = grid();
        let (w, h) = (g.width as usize, g.height as usize);
        let elev = on_grid(&g, |c, r| 100.0 + c as f64 * 0.123456 + r as f64);
        let cover = on_grid(&g, |c, _| if c < w / 2 { 10.0 } else { 80.0 });
        let json = lines_json(&g);
        let dir = temp("write");
        let f = [
            fetched(SourceId::CopernicusDemGlo30, "https://x/dem.tif", "aa"),
            fetched(SourceId::WorldCover2021, "https://x/wc.tif", "bb"),
            fetched(SourceId::OsmWaterways, "https://overpass/q", "cc"),
        ];
        let prov = write_world(
            &dir,
            &WorldInputs {
                grid: &g,
                elevation: Some(&elev),
                elevation_method: Resampling::Bilinear,
                land_cover: Some(&cover),
                waterways_geojson: Some(&json),
                rivers_grid: true,
                roads_geojson: None,
                lakes_geojson: None,
                fetched: &f,
            },
            None,
        )
        .unwrap();

        // The grids read back through the same reader the gis extension's twin uses.
        let e = read_ascii_grid(&dir.join("elevation.asc")).unwrap();
        assert_eq!((e.width, e.height), (w, h));
        assert_eq!(e.envelope, g.envelope);
        assert_eq!(e.value(1, 0), Some(100.12)); // rounded to 0.01
        assert!(e.crs.as_ref().unwrap().proj_string().contains("tmerc"));
        let lc = read_ascii_grid(&dir.join("landcover.asc")).unwrap();
        assert_eq!(lc.value(0, 0), Some(10.0));
        assert_eq!(lc.value(w as i64 - 1, 0), Some(80.0));
        assert!(
            std::fs::read_to_string(dir.join("landcover.csv"))
                .unwrap()
                .contains("80,Permanent water bodies")
        );

        // The waterway is projected, clipped, and the far one dropped.
        let wv = read_geojson(&dir.join("waterways.geojson")).unwrap();
        assert_eq!(wv.features.len(), 1);
        let rivers = read_ascii_grid(&dir.join("rivers.asc")).unwrap();
        let crossed: Vec<usize> = rivers
            .values
            .iter()
            .enumerate()
            .filter(|(_, v)| **v == 1.0)
            .map(|(i, _)| i / w)
            .collect();
        // A 2 km west-east stream is 20 patches long, in one row (or two if it straddles a line).
        let n = crossed.len();
        assert!((20..=42).contains(&n), "{n}");

        // Notices.
        let a = std::fs::read_to_string(dir.join("ATTRIBUTION.md")).unwrap();
        assert!(
            a.contains("WorldDEM-30")
                && a.contains("ESA WorldCover project")
                && a.contains("OpenStreetMap contributors")
        );
        assert!(a.contains("Share-alike"));
        assert!(!dir.join(".logos-import-tmp").exists());

        // The record.
        assert_eq!(prov.written.len(), 11);
        let t = prov.to_toml();
        assert!(
            t.contains("[landscape.place]")
                && t.contains("zone = 30")
                && t.contains("patch_size_m = 100.0")
        );
        assert!(t.contains("sha256 = \"bb\"") && t.contains("fetched = \"2026-11-15T"));
        assert!(t.contains("path = \"elevation.asc\""));
        assert_eq!(prov.sources.len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_edited_or_foreign_file_is_never_overwritten() {
        let g = grid();
        let elev = on_grid(&g, |c, _| c as f64);
        let dir = temp("edit");
        let inputs = WorldInputs {
            grid: &g,
            elevation: Some(&elev),
            elevation_method: Resampling::Bilinear,
            land_cover: None,
            waterways_geojson: None,
            rivers_grid: false,
            roads_geojson: None,
            lakes_geojson: None,
            fetched: &[],
        };
        // A file of the user's, in the way.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("elevation.asc"), "mine").unwrap();
        let err = write_world(&dir, &inputs, None).unwrap_err();
        assert!(err.to_string().contains("left alone"));
        assert_eq!(
            std::fs::read_to_string(dir.join("elevation.asc")).unwrap(),
            "mine"
        );
        assert!(!dir.join("elevation.prj").exists());
        std::fs::remove_file(dir.join("elevation.asc")).unwrap();

        // Our own file can be replaced by a re-import ...
        let first = write_world(&dir, &inputs, None).unwrap();
        let again = write_world(&dir, &inputs, Some(&first)).unwrap();
        assert!(again.changes_since(&first).is_empty());
        // ... until the user edits it.
        std::fs::write(dir.join("elevation.asc"), "edited").unwrap();
        assert!(write_world(&dir, &inputs, Some(&first)).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_reimport_says_what_the_provider_changed() {
        let g = grid();
        let elev = on_grid(&g, |_, _| 1.0);
        let mk = |sha: &str| Provenance {
            grid: g.clone(),
            elevation_method: Some(Resampling::Bilinear),
            sources: vec![SourceRecord {
                id: SourceId::CopernicusDemGlo30,
                files: vec![fetched(
                    SourceId::CopernicusDemGlo30,
                    "https://x/a.tif",
                    sha,
                )],
            }],
            written: vec![WrittenFile {
                path: "elevation.asc".into(),
                sha256: sha.into(),
            }],
        };
        let _ = elev;
        let d = mk("2").changes_since(&mk("1"));
        assert_eq!(
            d,
            vec![
                "the provider changed https://x/a.tif",
                "elevation.asc differs"
            ]
        );
        assert!(mk("1").changes_since(&mk("1")).is_empty());
    }

    #[test]
    fn a_raster_off_the_grid_is_refused_and_nothing_is_written() {
        let g = grid();
        let other = Region::centered(-0.3, 38.7, 3000.0, 3000.0)
            .unwrap()
            .patch_grid(100.0)
            .unwrap();
        let wrong = on_grid(&other, |_, _| 0.0);
        let dir = temp("off");
        let err = write_world(
            &dir,
            &WorldInputs {
                grid: &g,
                elevation: Some(&wrong),
                elevation_method: Resampling::Bilinear,
                land_cover: None,
                waterways_geojson: None,
                rivers_grid: false,
                roads_geojson: None,
                lakes_geojson: None,
                fetched: &[],
            },
            None,
        );
        assert!(err.is_err());
        assert!(!dir.exists());
    }

    #[test]
    fn dates_are_written_in_utc() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(1_794_700_800 + 3661), "2026-11-15T01:01:01Z");
    }

    #[test]
    fn clipping_keeps_the_inside_and_splits_at_the_edge() {
        let g = grid();
        let e = g.envelope;
        let (y, ym) = ((e.min_y + e.max_y) / 2.0, e.max_y - 10.0);
        // Starts outside the west edge, runs through, leaves the east edge.
        let pieces = clip_line(&[(e.min_x - 500.0, y), (e.max_x + 500.0, y)], &g);
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0], vec![(e.min_x, y), (e.max_x, y)]);
        // Goes out and comes back: two pieces.
        let pieces = clip_line(
            &[
                (e.min_x + 100.0, ym),
                (e.min_x + 200.0, e.max_y + 300.0),
                (e.min_x + 300.0, ym),
            ],
            &g,
        );
        assert_eq!(pieces.len(), 2);
        assert!(clip_line(&[(e.max_x + 10.0, y), (e.max_x + 20.0, y)], &g).is_empty());
    }
}
