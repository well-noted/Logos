//! The region picker's requests and answers as plain data, for the app's commands: what the
//! user typed or drew, what is shown beside it, and what a named press says. Nothing here
//! touches the network.

use serde::{Deserialize, Serialize};

use std::path::Path;
use std::sync::atomic::AtomicBool;

use crate::place::download::{FileTransport, Limits};
use crate::place::fetch::{self, FetchPlan, Progress, Transport, Want};
use crate::place::import;
use crate::place::input::{self, Summary};
use crate::place::region::Region;
use crate::place::sources::{self, SourceId};
use crate::{Error, Result};

/// How the user gave the region.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RegionSpec {
    /// Two opposite corners as typed (decimal degrees, degrees and minutes, or UTM).
    #[serde(rename_all = "camelCase")]
    Corners { a: String, b: String },
    /// Edges in degrees.
    Bounds {
        west: f64,
        south: f64,
        east: f64,
        north: f64,
    },
    /// A center as typed and a radius in meters.
    #[serde(rename_all = "camelCase")]
    Circle { center: String, radius_m: f64 },
    /// A center as typed, and a width and height in meters.
    #[serde(rename_all = "camelCase")]
    Centered {
        center: String,
        width_m: f64,
        height_m: f64,
    },
    /// Corners drawn on the map, as [longitude, latitude].
    Polygon { points: Vec<[f64; 2]> },
    /// The grid of a world that exists: its UTM zone and `[min_x, max_x, min_y, max_y]` in
    /// meters (a model's own `[landscape.place]`).
    #[serde(rename_all = "camelCase")]
    UtmGrid {
        zone: u8,
        south: bool,
        envelope: [f64; 4],
    },
}

/// The widest an area may be, in degrees of longitude: one UTM zone, which the world's grid is
/// laid in. A box from 179.9 E to 179.9 W comes out 359.8 degrees wide and is refused here.
pub const WIDEST_DEGREES: f64 = 6.0;
/// Beyond these latitudes UTM and the elevation tiles stop being usable.
pub const MOST_NORTH: f64 = 84.0;
pub const MOST_SOUTH: f64 = -80.0;

/// Refuses an area that cannot be one world: wider than a zone (which includes a box across the
/// antimeridian), or into the polar caps.
pub fn check_region(region: &Region) -> Result<()> {
    let b = region.bbox();
    if b.max_x - b.min_x > WIDEST_DEGREES {
        return Err(Error::Invalid(format!(
            "that area is {:.1} degrees wide; a world fits one UTM zone, {WIDEST_DEGREES} degrees. An area across the 180 degree line can't be made yet. Pick a smaller one",
            b.max_x - b.min_x
        )));
    }
    if b.max_y > MOST_NORTH || b.min_y < MOST_SOUTH {
        return Err(Error::Invalid(format!(
            "that area reaches latitude {:.1}; the elevation data and UTM cover {MOST_SOUTH} to {MOST_NORTH}",
            if b.max_y > MOST_NORTH {
                b.max_y
            } else {
                b.min_y
            }
        )));
    }
    Ok(())
}

impl RegionSpec {
    pub fn region(&self) -> Result<Region> {
        let region = self.unchecked_region()?;
        check_region(&region)?;
        Ok(region)
    }

    fn unchecked_region(&self) -> Result<Region> {
        match self {
            RegionSpec::Corners { a, b } => input::rectangle_from_corners(a, b),
            RegionSpec::Bounds {
                west,
                south,
                east,
                north,
            } => Region::rectangle(*west, *south, *east, *north),
            RegionSpec::Circle { center, radius_m } => {
                let (lon, lat) = input::parse_point(center)?.lon_lat()?;
                Region::circle(lon, lat, *radius_m)
            }
            RegionSpec::Centered {
                center,
                width_m,
                height_m,
            } => {
                let (lon, lat) = input::parse_point(center)?.lon_lat()?;
                Region::centered(lon, lat, *width_m, *height_m)
            }
            RegionSpec::Polygon { points } => {
                Region::polygon(points.iter().map(|p| (p[0], p[1])).collect())
            }
            RegionSpec::UtmGrid {
                zone,
                south,
                envelope,
            } => Region::in_utm_grid(*zone, *south, *envelope),
        }
    }
}

/// The layers the user ticked.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Layers {
    pub elevation: bool,
    pub land_cover: bool,
    pub waterways: bool,
    pub roads: bool,
    pub lakes: bool,
}

impl Layers {
    pub fn want(&self) -> Want {
        Want {
            elevation: self.elevation,
            land_cover: self.land_cover,
            waterways: self.waterways,
            roads: self.roads,
            lakes: self.lakes,
        }
    }
}

/// A source's name in requests and answers.
pub fn source_key(id: SourceId) -> &'static str {
    match id {
        SourceId::CopernicusDemGlo30 => "copernicus-dem",
        SourceId::CopernicusDemGlo90 => "copernicus-dem-90",
        SourceId::WorldCover2021 => "worldcover",
        SourceId::OsmWaterways => "osm-waterways",
        SourceId::OsmRoads => "osm-roads",
        SourceId::OsmLakes => "osm-lakes",
    }
}

pub fn source_from_key(key: &str) -> Option<SourceId> {
    [
        SourceId::CopernicusDemGlo30,
        SourceId::CopernicusDemGlo90,
        SourceId::WorldCover2021,
        SourceId::OsmWaterways,
        SourceId::OsmRoads,
        SourceId::OsmLakes,
    ]
    .into_iter()
    .find(|&id| source_key(id) == key)
}

/// The area and patch size of a model that already has a world: its own `[landscape.place]`
/// grid, as the four corners of its UTM rectangle. Refused unless the area makes back exactly
/// that grid (the data are made for the model's own patches, never a near miss).
pub fn spec_of_model(folder: &Path) -> Result<(RegionSpec, f64)> {
    let path = folder.join("logos.toml");
    let bad = |m: String| Error::Format {
        path: path.display().to_string(),
        message: m,
    };
    let text = std::fs::read_to_string(&path).map_err(|e| Error::Io {
        path: path.display().to_string(),
        source: e,
    })?;
    let doc: toml_edit::DocumentMut = text.parse().map_err(|e| bad(format!("{e}")))?;
    let place = doc
        .get("landscape")
        .and_then(|l| l.get("place"))
        .and_then(|p| p.as_table_like())
        .ok_or_else(|| {
            bad("it has no [landscape.place]: this model has no real place yet".into())
        })?;
    let num = |k: &str| {
        place
            .get(k)
            .and_then(|v| v.as_float().or(v.as_integer().map(|i| i as f64)))
            .ok_or_else(|| bad(format!("[landscape.place] needs {k}")))
    };
    let (zone, patch) = (num("zone")? as u8, num("patch_size_m")?);
    let south = place
        .get("south")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let env: Vec<f64> = place
        .get("envelope")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_float().or(x.as_integer().map(|i| i as f64)))
                .collect()
        })
        .unwrap_or_default();
    if env.len() != 4 {
        return Err(bad(
            "[landscape.place] needs envelope = [min_x, max_x, min_y, max_y]".into(),
        ));
    }
    let spec = RegionSpec::UtmGrid {
        zone,
        south,
        envelope: [env[0], env[1], env[2], env[3]],
    };
    let grid = spec.region()?.patch_grid(patch)?;
    let same = grid.zone == zone
        && grid.south == south
        && (grid.envelope.min_x - env[0]).abs() < 1e-6
        && (grid.envelope.max_x - env[1]).abs() < 1e-6
        && (grid.envelope.min_y - env[2]).abs() < 1e-6
        && (grid.envelope.max_y - env[3]).abs() < 1e-6;
    if !same {
        return Err(bad(
            "this model's world can't be matched to an area on the map (its zone or corner is not one Logos makes); the data cannot be made for it".into(),
        ));
    }
    Ok((spec, patch))
}

/// What is shown beside a region.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryDto {
    pub area_km2: f64,
    pub utm_zone: u8,
    pub south: bool,
    pub patch_size_m: f64,
    pub columns: u64,
    pub rows: u64,
    pub patches: u64,
    pub patches_inside: u64,
    pub size_class: &'static str,
    pub dem_tiles: usize,
    pub worldcover_tiles: usize,
    pub estimated_bytes: u64,
    pub estimated_download: String,
    pub notes: Vec<String>,
    /// West, south, east, north in degrees.
    pub bbox: [f64; 4],
    /// The outline as [longitude, latitude], closed.
    pub outline: Vec<[f64; 2]>,
}

/// The summary for a region at a patch size (a pure calculation).
pub fn summary(spec: &RegionSpec, patch_size_m: f64, layers: Layers) -> Result<SummaryDto> {
    let region = spec.region()?;
    let s: Summary = input::summarize(&region, patch_size_m, layers.want())?;
    let grid = region.patch_grid(patch_size_m)?;
    let b = region.bbox();
    Ok(SummaryDto {
        area_km2: s.area_km2,
        utm_zone: s.utm_zone,
        south: s.south,
        patch_size_m: s.patch_size_m,
        columns: grid.width,
        rows: grid.height,
        patches: s.patches,
        patches_inside: s.patches_inside,
        size_class: s.size_class.name(),
        dem_tiles: s.dem_tiles,
        worldcover_tiles: s.worldcover_tiles,
        estimated_bytes: s.estimated_bytes,
        estimated_download: s.estimated_download_text(),
        notes: s.notes,
        bbox: [b.min_x, b.min_y, b.max_x, b.max_y],
        outline: region.outline().iter().map(|&(x, y)| [x, y]).collect(),
    })
}

/// One named press, as the user sees it before approving.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PressDto {
    pub key: &'static str,
    pub name: &'static str,
    pub host: &'static str,
    pub sends: &'static str,
    pub license: &'static str,
    pub share_alike: bool,
    pub files: usize,
    pub size: String,
    /// The sizes the servers gave, added up; an estimate when [`unknown_files`] is above zero.
    pub bytes: u64,
    pub unknown_files: usize,
    /// The credit line the license requires, as written to `ATTRIBUTION.md`.
    pub credit: &'static str,
    pub license_url: &'static str,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanDto {
    pub presses: Vec<PressDto>,
    pub absent: Vec<String>,
    pub notes: Vec<String>,
}

pub fn plan_dto(plan: &FetchPlan) -> PlanDto {
    PlanDto {
        presses: plan
            .presses()
            .into_iter()
            .map(|p| PressDto {
                key: source_key(p.source),
                name: p.name,
                host: p.host,
                sends: p.sends,
                license: p.license,
                share_alike: sources::info(p.source).share_alike,
                files: p.files,
                size: p.size_text(),
                bytes: p.known_bytes,
                unknown_files: p.unknown_files,
                credit: sources::info(p.source).notice,
                license_url: sources::info(p.source).license_url,
            })
            .collect(),
        absent: plan
            .absent
            .iter()
            .map(|a| {
                format!(
                    "{}: no tile {} here",
                    sources::info(a.source).name,
                    a.file_name
                )
            })
            .collect(),
        notes: plan.items.iter().filter_map(|i| i.note.clone()).collect(),
    }
}

/// Asks the servers how big each file is (a `HEAD` for each tile; nothing is downloaded and no
/// Overpass query is sent) and returns the named presses.
pub fn plan(spec: &RegionSpec, layers: Layers, transport: &dyn Transport) -> Result<PlanDto> {
    let region = spec.region()?;
    Ok(plan_dto(&fetch::plan(
        region.bbox(),
        layers.want(),
        transport,
    )?))
}

/// What an import did, for the page.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportDto {
    /// Files written, relative to the model's folder.
    pub files: Vec<String>,
    /// The layers added to the model's `[landscape.layers]`.
    pub layers: Vec<String>,
    /// The credit lines the licenses require, as written to `ATTRIBUTION.md` and the dictionary.
    pub credits: Vec<String>,
    pub columns: u64,
    pub rows: u64,
    pub downloaded_files: usize,
    pub downloaded_bytes: u64,
    pub from_cache: usize,
    pub changes: Vec<String>,
    pub notes: Vec<String>,
}

/// Where an import is, for the progress the page shows.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportProgress {
    /// Which file (from 0) of `of`.
    pub item: usize,
    pub of: usize,
    pub file: String,
    /// The source's key ([`source_key`]).
    pub source: &'static str,
    /// Bytes of this file so far, and its size if the server gave one.
    pub done: u64,
    pub total: Option<u64>,
    /// This file is whole.
    pub finished: bool,
    /// `running`, `waiting` (a try failed and the next waits `wait_s`), or `done`.
    pub state: &'static str,
    /// Why a try failed, while `waiting`.
    pub reason: Option<String>,
    pub wait_s: Option<u32>,
    pub try_n: Option<u32>,
}

/// What to import: the picker's request with the approved presses and the folders.
pub struct ImportJob<'a> {
    pub spec: &'a RegionSpec,
    pub patch_size_m: f64,
    pub layers: Layers,
    /// Source keys ([`source_key`]) the user approved.
    pub approved: &'a [String],
    /// The model's folder.
    pub folder: &'a Path,
    /// The download cache.
    pub cache: &'a Path,
    pub limits: Limits,
}

/// Fetches the approved presses, writes the world into `<folder>/data` and its record into
/// `<folder>/logos.toml` ([`crate::place::import::run`]). `progress` hears of each file as it
/// starts, as its bytes arrive and when it is whole.
pub fn import(
    job: &ImportJob<'_>,
    transport: &dyn FileTransport,
    cancel: &AtomicBool,
    mut progress: impl FnMut(ImportProgress),
) -> Result<ImportDto> {
    let region = job.spec.region()?;
    let approved = approved_sources(job.approved)?;
    let report = import::run(
        &import::Options {
            region: &region,
            patch_size_m: job.patch_size_m,
            want: job.layers.want(),
            approved: &approved,
            folder: job.folder,
            cache: job.cache,
            limits: job.limits,
        },
        transport,
        cancel,
        |p| {
            let (item, of, it, done, total, finished) = match p {
                Progress::Waiting {
                    index,
                    of,
                    item,
                    wait_s,
                    try_n,
                    reason,
                } => {
                    progress(ImportProgress {
                        item: index,
                        of,
                        file: item.file_name.clone(),
                        source: source_key(item.source),
                        done: 0,
                        total: None,
                        finished: false,
                        state: "waiting",
                        reason: Some(reason),
                        wait_s: Some(wait_s),
                        try_n: Some(try_n),
                    });
                    return;
                }
                Progress::Starting { index, of, item } => (index, of, item, 0, None, false),
                Progress::Bytes {
                    index,
                    of,
                    item,
                    done,
                    total,
                } => (index, of, item, done, total, false),
                Progress::Done { index, of, fetched } => {
                    progress(ImportProgress {
                        item: index,
                        of,
                        file: fetched.file_name.clone(),
                        source: source_key(fetched.source),
                        done: fetched.bytes,
                        total: Some(fetched.bytes),
                        finished: true,
                        state: "done",
                        reason: None,
                        wait_s: None,
                        try_n: None,
                    });
                    return;
                }
            };
            progress(ImportProgress {
                item,
                of,
                file: it.file_name.clone(),
                source: source_key(it.source),
                done,
                total,
                finished,
                state: "running",
                reason: None,
                wait_s: None,
                try_n: None,
            });
        },
    )?;
    let g = &report.provenance.grid;
    Ok(ImportDto {
        files: report
            .provenance
            .written
            .iter()
            .map(|w| format!("data/{}", w.path))
            .collect(),
        layers: report.layers,
        credits: report.credits,
        columns: g.width,
        rows: g.height,
        downloaded_files: report.downloaded_files,
        downloaded_bytes: report.downloaded_bytes,
        from_cache: report.from_cache,
        changes: report.changes,
        notes: report.notes,
    })
}

/// The sources named in an approval, refused if one is unknown.
pub fn approved_sources(keys: &[String]) -> Result<Vec<SourceId>> {
    keys.iter()
        .map(|k| {
            source_from_key(k).ok_or_else(|| Error::Invalid(format!("\"{k}\" isn't a source")))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_read_from_the_pages_json() {
        let spec: RegionSpec =
            serde_json::from_str(r#"{"kind":"corners","a":"48.6, -114.1","b":"48.4, -113.9"}"#)
                .unwrap();
        let b = spec.region().unwrap().bbox();
        assert_eq!(
            (b.min_x, b.max_x, b.min_y, b.max_y),
            (-114.1, -113.9, 48.4, 48.6)
        );
        let spec: RegionSpec =
            serde_json::from_str(r#"{"kind":"circle","center":"48.5N 114W","radiusM":1000}"#)
                .unwrap();
        let r = spec.region().unwrap();
        assert!((r.area_m2().unwrap() / 1e6 - std::f64::consts::PI).abs() < 0.02);
        let spec: RegionSpec =
            serde_json::from_str(r#"{"kind":"polygon","points":[[-114,48],[-113,48],[-113,49]]}"#)
                .unwrap();
        assert!(spec.region().is_ok());
        let layers: Layers = serde_json::from_str(r#"{"elevation":true,"roads":true}"#).unwrap();
        let w = layers.want();
        assert!(w.elevation && w.roads && !w.lakes && !w.land_cover);
    }

    #[test]
    fn a_bad_corner_says_why() {
        let spec = RegionSpec::Corners {
            a: "somewhere".into(),
            b: "48, -114".into(),
        };
        let e = spec.region().unwrap_err().to_string();
        assert!(e.contains("somewhere"), "{e}");
    }

    // A 10 km square at 100 m patches is about 100 by 100.
    #[test]
    fn the_summary_is_what_the_picker_shows() {
        let spec = RegionSpec::Corners {
            a: "12T 520000 5000000".into(),
            b: "12T 530000 5010000".into(),
        };
        let layers = Layers {
            elevation: true,
            land_cover: true,
            ..Layers::default()
        };
        let s = summary(&spec, 100.0, layers).unwrap();
        assert!((s.area_km2 - 100.0).abs() < 0.01);
        assert!((100..=102).contains(&s.columns) && (100..=102).contains(&s.rows));
        assert_eq!(s.patches, s.columns * s.rows);
        assert_eq!(s.size_class, "runs well");
        assert_eq!(s.estimated_download, "about 130.0 MB");
        assert_eq!(s.outline.first(), s.outline.last());
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["utmZone"], 12);
        assert!(json["estimatedBytes"].is_u64());
    }

    #[test]
    fn source_keys_round_trip_and_unknown_ones_are_refused() {
        for id in [
            SourceId::CopernicusDemGlo30,
            SourceId::CopernicusDemGlo90,
            SourceId::WorldCover2021,
            SourceId::OsmWaterways,
            SourceId::OsmRoads,
            SourceId::OsmLakes,
        ] {
            assert_eq!(source_from_key(source_key(id)), Some(id));
        }
        assert!(approved_sources(&["osm-roads".into(), "nope".into()]).is_err());
        assert_eq!(
            approved_sources(&["osm-roads".into()]).unwrap(),
            vec![SourceId::OsmRoads]
        );
    }
}
