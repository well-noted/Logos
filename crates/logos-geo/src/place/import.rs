//! The import step: from an approved press to a world's files.
//!
//! [`run`] does what the app's "Get this area" button does after the user has seen the named
//! presses ([`crate::place::fetch::plan`]) and approved some of them:
//!
//! 1. fetch what was approved into the download cache (cancellable between files; nothing is
//!    ever half-written, and what was fetched stays in the cache);
//! 2. read the tiles' cells under the area, reproject them to the area's UTM zone and resample
//!    them onto the patches;
//! 3. write the world's files under `<folder>/data` ([`crate::place::world::write_world`]);
//! 4. record the grid, the sources and every file's SHA-256 under `[landscape.place]` in
//!    `<folder>/logos.toml`, keeping the file's other tables.
//!
//! The network is the caller's [`Transport`]; this module opens no connection.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use toml_edit::{DocumentMut, Item, Table};

use crate::place::download::{self, FileTransport, Limits};
use crate::place::fetch::{self, Fetched, Progress, Want};
use crate::place::geotiff::read_geotiff_window;
use crate::place::grid::{Resampling, resample_to_grid};
use crate::place::osm;
use crate::place::region::{PatchGrid, Region};
use crate::place::sources::{self, SourceId};
use crate::place::world::{Provenance, SourceRecord, WorldInputs, WrittenFile, write_world};
use crate::{Envelope, Error, Result};

/// What to import.
pub struct Options<'a> {
    pub region: &'a Region,
    pub patch_size_m: f64,
    /// The layers the user ticked.
    pub want: Want,
    /// The presses the user approved: every ticked layer needs its press approved.
    pub approved: &'a [SourceId],
    /// The model's folder: `data/` and `logos.toml` go in it.
    pub folder: &'a Path,
    /// The download cache, kept between imports.
    pub cache: &'a Path,
    pub limits: Limits,
}

/// What an import did.
#[derive(Debug)]
pub struct Report {
    pub provenance: Provenance,
    /// Files fetched from the network (not the cache) and their bytes.
    pub downloaded_files: usize,
    pub downloaded_bytes: u64,
    pub from_cache: usize,
    /// For a re-import: what the providers changed since the last one.
    pub changes: Vec<String>,
    /// Plain-words things the user should know (a tile the provider lacks, no roads found).
    pub notes: Vec<String>,
    /// The layers added to the model's `[landscape.layers]`.
    pub layers: Vec<String>,
    /// The credit lines the sources' licenses ask for, one per source used.
    pub credits: Vec<String>,
}

/// The layer name and file an elevation import writes in `[landscape.layers]`.
pub const RELIEF_LAYER: &str = "relief";
const RELIEF_FILE: &str = "data/elevation.asc";

fn press_of(source: SourceId) -> SourceId {
    match source {
        SourceId::CopernicusDemGlo90 => SourceId::CopernicusDemGlo30,
        s => s,
    }
}

/// Which presses a want needs.
pub fn presses_needed(want: Want) -> Vec<SourceId> {
    let mut out = Vec::new();
    for (on, id) in [
        (want.elevation, SourceId::CopernicusDemGlo30),
        (want.land_cover, SourceId::WorldCover2021),
        (want.waterways, SourceId::OsmWaterways),
        (want.roads, SourceId::OsmRoads),
        (want.lakes, SourceId::OsmLakes),
    ] {
        if on {
            out.push(id);
        }
    }
    out
}

/// The longitude and latitude box around the four corners of the patch grid.
fn grid_bbox_degrees(region: &Region, grid: &PatchGrid) -> Result<Envelope> {
    let (utm, wgs) = (region.utm_crs()?, crate::Crs::wgs84());
    let e = grid.envelope;
    let mut out = region.bbox();
    for (x, y) in [
        (e.min_x, e.min_y),
        (e.min_x, e.max_y),
        (e.max_x, e.min_y),
        (e.max_x, e.max_y),
    ] {
        let (lon, lat) = utm.transform(&wgs, x, y)?;
        out = Envelope::new(
            out.min_x.min(lon),
            out.max_x.max(lon),
            out.min_y.min(lat),
            out.max_y.max(lat),
        );
    }
    Ok(out)
}

/// The longitude and latitude box a world's patch grid covers: what a provider that cuts its
/// own area (rather than whole tiles) is asked for.
pub fn data_bbox(region: &Region, patch_size_m: f64) -> Result<Envelope> {
    let grid = region.patch_grid(patch_size_m)?;
    grid_bbox_degrees(region, &grid)
}

fn cancelled() -> Error {
    Error::Invalid("cancelled; nothing was written and what was fetched is kept".into())
}

/// Runs the import. `progress` hears of each file as it starts and finishes.
pub fn run(
    opts: &Options<'_>,
    transport: &dyn FileTransport,
    cancel: &AtomicBool,
    progress: impl FnMut(Progress<'_>),
) -> Result<Report> {
    run_with_dem(opts, &[], transport, cancel, progress)
}

/// [`run`] with the elevation tiles already in hand: `dem` are GeoTIFF files of Copernicus DEM
/// GLO-30 that the caller fetched itself (from a provider that wants a key, which this module
/// never sees). When there are some, elevation is read from them, no elevation press is needed
/// and no tile is asked of `transport`; their `url` and hash go in the provenance as given.
pub fn run_with_dem(
    opts: &Options<'_>,
    dem: &[Fetched],
    transport: &dyn FileTransport,
    cancel: &AtomicBool,
    progress: impl FnMut(Progress<'_>),
) -> Result<Report> {
    let own_dem = !dem.is_empty();
    let mut fetch_want = opts.want;
    if own_dem {
        fetch_want.elevation = false;
    }
    for needed in presses_needed(fetch_want) {
        if !opts
            .approved
            .iter()
            .any(|&a| press_of(a) == press_of(needed))
        {
            return Err(Error::Invalid(format!(
                "{} is ticked but its press wasn't approved, so nothing was fetched",
                sources::info(needed).name
            )));
        }
    }
    let grid = opts.region.patch_grid(opts.patch_size_m)?;
    // The grid is the UTM box around the region, whose corners lie outside the region's
    // longitude and latitude box (the zone's grid is tilted toward its edges); the data
    // covers the whole grid so no corner cell is left without a value.
    let bbox = grid_bbox_degrees(opts.region, &grid)?;
    // Everything that can be refused is refused before a byte is downloaded.
    check_folder(opts.folder, &grid)?;
    let plan = fetch::plan(bbox, fetch_want, transport)?;
    let approved = plan.approve(opts.approved);
    let mut got = download::fetch_files(
        &approved,
        opts.cache,
        transport,
        cancel,
        &opts.limits,
        progress,
    )?;
    if cancel.load(Ordering::Relaxed) {
        return Err(cancelled());
    }
    got.extend(dem.iter().cloned());
    let mut notes: Vec<String> = plan.items.iter().filter_map(|i| i.note.clone()).collect();
    for a in &plan.absent {
        notes.push(format!(
            "{} has no tile {} here (open water, or withheld by the provider)",
            sources::info(a.source).name,
            a.file_name
        ));
    }

    let window = Envelope::new(
        bbox.min_x - 0.002,
        bbox.max_x + 0.002,
        bbox.min_y - 0.002,
        bbox.max_y + 0.002,
    );
    let tiles = |is: &dyn Fn(SourceId) -> bool| -> Result<Vec<crate::Raster>> {
        let mut out = Vec::new();
        for f in got.iter().filter(|f| is(f.source)) {
            out.push(read_geotiff_window(&f.path, window)?.raster);
        }
        Ok(out)
    };
    let elevation = if opts.want.elevation {
        let rasters = tiles(&|s| {
            matches!(
                s,
                SourceId::CopernicusDemGlo30 | SourceId::CopernicusDemGlo90
            )
        })?;
        let cell = if got.iter().any(|f| f.source == SourceId::CopernicusDemGlo90) {
            90.0
        } else {
            30.0
        };
        let method = Resampling::for_elevation(opts.patch_size_m, cell);
        Some((resample_to_grid(&rasters, &grid, method)?, method))
    } else {
        None
    };
    let land_cover = if opts.want.land_cover {
        let rasters = tiles(&|s| s == SourceId::WorldCover2021)?;
        // WorldCover's cells are 10 m: bins of them vote when a patch is coarser.
        let method = if opts.patch_size_m < 10.0 {
            Resampling::Nearest
        } else {
            Resampling::Majority
        };
        Some(resample_to_grid(&rasters, &grid, method)?)
    } else {
        None
    };
    let read = |source: SourceId, convert: fn(&[u8]) -> Result<String>| -> Result<Option<String>> {
        match got.iter().find(|f| f.source == source) {
            Some(f) => {
                let bytes = std::fs::read(&f.path).map_err(|e| Error::Io {
                    path: f.path.display().to_string(),
                    source: e,
                })?;
                convert(&bytes).map(Some)
            }
            None => Ok(None),
        }
    };
    let waterways = read(SourceId::OsmWaterways, fetch::overpass_to_geojson)?;
    let roads = read(SourceId::OsmRoads, osm::roads_to_geojson)?;
    let lakes = read(SourceId::OsmLakes, osm::lakes_to_geojson)?;
    if roads
        .as_deref()
        .is_some_and(|t| !t.contains("\"LineString\""))
    {
        notes.push(
            "OpenStreetMap has no road near this area, so there is no road-distance grid".into(),
        );
    }
    if lakes
        .as_deref()
        .is_some_and(|t| !t.contains("\"MultiPolygon\""))
    {
        notes.push("OpenStreetMap has no lake or pond in this area".into());
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(cancelled());
    }

    let previous = read_previous(opts.folder, &grid);
    let data = opts.folder.join("data");
    let provenance = write_world(
        &data,
        &WorldInputs {
            grid: &grid,
            elevation: elevation.as_ref().map(|(r, _)| r),
            elevation_method: elevation.as_ref().map_or(Resampling::Bilinear, |(_, m)| *m),
            land_cover: land_cover.as_ref(),
            waterways_geojson: waterways.as_deref(),
            rivers_grid: false,
            roads_geojson: roads.as_deref(),
            lakes_geojson: lakes.as_deref(),
            fetched: &got,
        },
        previous.as_ref(),
    )?;
    let changes = previous
        .as_ref()
        .map(|p| provenance.changes_since(p))
        .unwrap_or_default();
    let layers = layer_entries(&provenance);
    write_place_record(opts.folder, &provenance, "data", &layers)?;
    let (mut downloaded_files, mut downloaded_bytes, mut from_cache) = (0, 0, 0);
    for f in &got {
        if f.from_cache {
            from_cache += 1;
        } else {
            downloaded_files += 1;
            downloaded_bytes += f.bytes;
        }
    }
    let credits = credits(&provenance);
    Ok(Report {
        provenance,
        downloaded_files,
        downloaded_bytes,
        from_cache,
        changes,
        notes,
        layers: layers.iter().map(|l| l.name.to_string()).collect(),
        credits,
    })
}

/// The credit line of each source whose files were used, as `ATTRIBUTION.md` carries it.
fn credits(provenance: &Provenance) -> Vec<String> {
    provenance
        .sources
        .iter()
        .map(|s| {
            let i = sources::info(s.id);
            format!("{}: {}", i.name, i.notice)
        })
        .collect()
}

/// A `[landscape.layers.<name>]` table an import adds.
struct LayerEntry {
    name: &'static str,
    kind: &'static str,
    group: &'static str,
    file: String,
    basis: &'static str,
    sha256: String,
    /// What the layer holds and where it came from, when the layer says (the OSM layers do).
    units: Option<&'static str>,
    source: Option<&'static str>,
    license: Option<&'static str>,
}

/// The layer name and file of the distance to the nearest road, and of the lake mask.
pub const ROAD_DISTANCE_LAYER: &str = "road-distance";
pub const LAKES_LAYER: &str = "lakes";

/// The layers an import's written files make: the elevation grid, as the `relief` layer of the
/// `land` group, observed (GLO-30 is a surface model of 2011 to 2015); the distance to the
/// nearest road (`road-distance`, `built`) and the lake mask (`lakes`, `water`), observed as
/// OpenStreetMap has them now. No confidence is written for these, so
/// the page shows a basis chip and no number.
fn layer_entries(provenance: &Provenance) -> Vec<LayerEntry> {
    let osm = |name: &'static str, kind, group, file: &str, sha: &str, units, what: SourceId| {
        let info = sources::info(what);
        LayerEntry {
            name,
            kind,
            group,
            file: format!("data/{file}"),
            basis: "observed",
            sha256: sha.to_string(),
            units,
            source: Some(info.name),
            license: Some(info.license),
        }
    };
    let mut out = Vec::new();
    for w in &provenance.written {
        match w.path.as_str() {
            "elevation.asc" => out.push(LayerEntry {
                name: RELIEF_LAYER,
                kind: "relief",
                group: "land",
                file: RELIEF_FILE.to_string(),
                basis: "observed",
                sha256: w.sha256.clone(),
                units: None,
                source: None,
                license: None,
            }),
            "road-distance.asc" => out.push(osm(
                ROAD_DISTANCE_LAYER,
                "built",
                "built",
                &w.path,
                &w.sha256,
                Some("m"),
                SourceId::OsmRoads,
            )),
            "lakes.asc" => out.push(osm(
                LAKES_LAYER,
                "hydrology",
                "water",
                &w.path,
                &w.sha256,
                Some("1 = lake"),
                SourceId::OsmLakes,
            )),
            _ => {}
        }
    }
    out
}

fn number(item: &Item) -> Option<f64> {
    item.as_float().or(item.as_integer().map(|i| i as f64))
}

/// What the folder's `logos.toml` must allow, checked before anything is fetched or written:
/// it parses; a `[landscape.place]` already there is this very grid (a model made from a place
/// has one, and its world is that size); and a `relief` layer already there is ours.
fn check_folder(folder: &Path, grid: &PatchGrid) -> Result<()> {
    let path = folder.join("logos.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => {
            return Err(Error::Io {
                path: path.display().to_string(),
                source: e,
            });
        }
    };
    let doc: DocumentMut = text.parse().map_err(|e| Error::Format {
        path: path.display().to_string(),
        message: format!("{e}"),
    })?;
    let Some(landscape) = doc.get("landscape").and_then(Item::as_table_like) else {
        return Ok(());
    };
    if let Some(place) = landscape.get("place").and_then(Item::as_table_like) {
        let num = |k: &str| place.get(k).and_then(number);
        let same_size = num("width").is_none_or(|w| w as u64 == grid.width)
            && num("height").is_none_or(|h| h as u64 == grid.height)
            && num("patch_size_m").is_none_or(|p| (p - grid.patch_size_m).abs() < 1e-9)
            && num("zone").is_none_or(|z| z as u8 == grid.zone);
        let same_corner = place
            .get("envelope")
            .and_then(Item::as_array)
            .map(|a| {
                let v: Vec<f64> = a
                    .iter()
                    .filter_map(|x| x.as_float().or(x.as_integer().map(|i| i as f64)))
                    .collect();
                v.len() == 4
                    && (v[0] - grid.envelope.min_x).abs() < 1e-6
                    && (v[2] - grid.envelope.min_y).abs() < 1e-6
            })
            .unwrap_or(true);
        if !same_size || !same_corner {
            return Err(Error::Invalid(format!(
                "this model's world is not the grid of the area you picked (its logos.toml has \
the place with another size or corner). The data are made for the model's own grid: pick the \
same area and patch size, or make a new model. {}",
                path.display()
            )));
        }
    }
    if let Some(relief) = landscape
        .get("layers")
        .and_then(Item::as_table_like)
        .and_then(|l| l.get(RELIEF_LAYER))
        .and_then(Item::as_table_like)
    {
        let file = relief.get("file").and_then(Item::as_str).unwrap_or("");
        if file != RELIEF_FILE {
            return Err(Error::Invalid(format!(
                "this model already has a {RELIEF_LAYER} layer from {file}; it is left alone. \
Remove it from logos.toml first if you want the Copernicus elevation instead"
            )));
        }
    }
    Ok(())
}

/// Merges the import's `[landscape.place]` tables into `<folder>/logos.toml`, replacing an
/// earlier record and keeping every other table. Written whole beside the file and renamed.
/// The record names each file relative to the data folder; `data_dir` is that folder's name
/// under `folder`, put in front so the paths are the model's own.
fn write_place_record(
    folder: &Path,
    provenance: &Provenance,
    data_dir: &str,
    layers: &[LayerEntry],
) -> Result<()> {
    let path = folder.join("logos.toml");
    let io = |p: &Path| {
        let p = p.display().to_string();
        move |source| Error::Io { path: p, source }
    };
    let existing = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(io(&path)(e)),
    };
    let mut doc: DocumentMut = existing.parse().map_err(|e| Error::Format {
        path: path.display().to_string(),
        message: format!("{e}"),
    })?;
    let mut prov = provenance.clone();
    for w in &mut prov.written {
        w.path = format!("{data_dir}/{}", w.path);
    }
    let fresh: DocumentMut = prov
        .to_toml()
        .parse()
        .map_err(|e| Error::Invalid(format!("the place record didn't parse: {e}")))?;
    let mut place = fresh
        .get("landscape")
        .and_then(|l| l.get("place"))
        .cloned()
        .ok_or_else(|| Error::Invalid("the place record has no [landscape.place]".into()))?;
    if doc.get("landscape").is_none() {
        let mut t = Table::new();
        t.set_implicit(true);
        doc.insert("landscape", Item::Table(t));
    }
    let landscape = doc["landscape"]
        .as_table_mut()
        .ok_or_else(|| Error::Invalid("[landscape] in logos.toml isn't a table".into()))?;
    // Keys the model's own place block has that the import's record has not (the .prj, the
    // origin patch) are kept: the record replaces the block, it does not shrink it.
    if let (Some(old), Some(new)) = (
        landscape.get("place").and_then(Item::as_table),
        place.as_table_mut(),
    ) {
        for (k, v) in old.iter() {
            if !new.contains_key(k) {
                new.insert(k, v.clone());
            }
        }
    }
    landscape.insert("place", place);
    for l in layers {
        if landscape.get("layers").is_none() {
            let mut t = Table::new();
            t.set_implicit(true);
            landscape.insert("layers", Item::Table(t));
        }
        let table = landscape["layers"]
            .as_table_mut()
            .ok_or_else(|| Error::Invalid("[landscape.layers] isn't a table".into()))?;
        let mut t = Table::new();
        t.insert("kind", toml_edit::value(l.kind));
        t.insert("group", toml_edit::value(l.group));
        t.insert("file", toml_edit::value(l.file.as_str()));
        t.insert("basis", toml_edit::value(l.basis));
        t.insert("sha256", toml_edit::value(l.sha256.as_str()));
        for (k, v) in [
            ("units", l.units),
            ("source", l.source),
            ("license", l.license),
        ] {
            if let Some(v) = v {
                t.insert(k, toml_edit::value(v));
            }
        }
        table.insert(l.name, Item::Table(t));
    }
    let part: PathBuf = path.with_extension("toml.part");
    std::fs::write(&part, doc.to_string()).map_err(io(&part))?;
    std::fs::rename(&part, &path).map_err(io(&path))
}

/// The record of an earlier import in `<folder>/logos.toml`, as far as a re-import needs it:
/// the files written and the fetched files' URLs and hashes. `None` when there is none.
pub fn read_previous(folder: &Path, grid: &PatchGrid) -> Option<Provenance> {
    let text = std::fs::read_to_string(folder.join("logos.toml")).ok()?;
    let doc: DocumentMut = text.parse().ok()?;
    let place = doc.get("landscape")?.get("place")?.as_table()?;
    let s = |t: &Table, k: &str| t.get(k).and_then(Item::as_str).map(str::to_string);
    let written: Vec<WrittenFile> = place
        .get("written")?
        .as_array_of_tables()?
        .iter()
        .filter_map(|t| {
            let path = s(t, "path")?;
            Some(WrittenFile {
                // The record names files from the model's folder; write_world names them from
                // the data folder.
                path: path.strip_prefix("data/").unwrap_or(&path).to_string(),
                sha256: s(t, "sha256")?,
            })
        })
        .collect();
    let mut sources_read = Vec::new();
    for t in place.get("sources")?.as_array_of_tables()?.iter() {
        let name = s(t, "name")?;
        let id = [
            SourceId::CopernicusDemGlo30,
            SourceId::CopernicusDemGlo90,
            SourceId::WorldCover2021,
            SourceId::OsmWaterways,
            SourceId::OsmRoads,
            SourceId::OsmLakes,
        ]
        .into_iter()
        .find(|&id| sources::info(id).name == name)?;
        let files = t
            .get("files")
            .and_then(Item::as_array_of_tables)
            .map(|files| {
                files
                    .iter()
                    .filter_map(|f| {
                        Some(Fetched {
                            source: id,
                            url: s(f, "url")?,
                            file_name: s(f, "file")?,
                            path: PathBuf::new(),
                            bytes: f.get("bytes")?.as_integer()? as u64,
                            sha256: s(f, "sha256")?,
                            from_cache: false,
                            fetched_unix: 0,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        sources_read.push(SourceRecord { id, files });
    }
    Some(Provenance {
        grid: grid.clone(),
        elevation_method: None,
        sources: sources_read,
        written,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_box_covers_every_corner_of_the_patch_grid() {
        // Penaguila, Spain: zone 30's grid is tilted there, so the UTM box around the region
        // reaches past its longitude and latitude box at two corners.
        let region = Region::rectangle(-0.448, 38.646, -0.360, 38.712).unwrap();
        let grid = region.patch_grid(30.0).unwrap();
        let b = grid_bbox_degrees(&region, &grid).unwrap();
        let r = region.bbox();
        assert!(
            b.min_x <= r.min_x && b.max_x >= r.max_x && b.min_y <= r.min_y && b.max_y >= r.max_y
        );
        assert!(b.min_x < r.min_x || b.max_x > r.max_x || b.min_y < r.min_y || b.max_y > r.max_y);
        let (utm, wgs) = (region.utm_crs().unwrap(), crate::Crs::wgs84());
        let e = grid.envelope;
        for (x, y) in [
            (e.min_x, e.min_y),
            (e.max_x, e.max_y),
            (e.min_x, e.max_y),
            (e.max_x, e.min_y),
        ] {
            let (lon, lat) = utm.transform(&wgs, x, y).unwrap();
            assert!(lon >= b.min_x && lon <= b.max_x && lat >= b.min_y && lat <= b.max_y);
        }
    }
}
