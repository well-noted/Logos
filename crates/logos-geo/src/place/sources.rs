//! The first data set: Copernicus DEM GLO-30 (elevation), ESA WorldCover 2021 (land cover)
//! and OpenStreetMap waterways. Which tiles cover an area, where they live, and each source's
//! license and required notice.
//!
//! Tile layouts and notice wording follow each source's own pages (the AWS Open Data
//! registry pages, the Copernicus DEM readme in its bucket, ESA's WorldCover data-access page,
//! OpenStreetMap's copyright page); a detail that comes from the bucket documentation or from
//! memory is marked below as unconfirmed until a real fetch shows it. Nothing here touches
//! the network.

use crate::Envelope;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceId {
    CopernicusDemGlo30,
    CopernicusDemGlo90,
    WorldCover2021,
    OsmWaterways,
    OsmRoads,
    OsmLakes,
}

/// What the user is told before anything is fetched, and what goes into `ATTRIBUTION.md` and
/// the provenance record.
#[derive(Clone, Copy, Debug)]
pub struct SourceInfo {
    pub id: SourceId,
    /// The name on the "Get this area" press and in the provenance record.
    pub name: &'static str,
    pub version: &'static str,
    pub license: &'static str,
    pub license_url: &'static str,
    /// The notice the license requires, written to `ATTRIBUTION.md` verbatim.
    pub notice: &'static str,
    /// Where the data comes from, for the user.
    pub host: &'static str,
    /// What the user's press sends: the area only (tiles), or the area in a query (OSM).
    pub sends: &'static str,
    /// Whether the files are a derived database that must be shared under the same license
    /// (ODbL's share-alike).
    pub share_alike: bool,
}

pub const GLO30: SourceInfo = SourceInfo {
    id: SourceId::CopernicusDemGlo30,
    name: "Copernicus DEM GLO-30",
    version: "GLO-30 Public (COG)",
    license: "Copernicus DEM license: free of charge worldwide, with the producers credited",
    license_url: "https://dataspace.copernicus.eu/",
    // Article 6 (b) and (c) of the license for COP-DEM-GLO-30-F (the EULA in the bucket): the notice
    // for adapted data (our grids are resampled)
    // and the liability sentence a distributor must add; (d) is the endorsement line.
    notice: "produced using Copernicus WorldDEM-30 \u{a9} DLR e.V. 2010-2014 and \u{a9} Airbus \
Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all \
rights reserved. The organisations in charge of the Copernicus programme by law or by delegation \
do not incur any liability for any use of the Copernicus WorldDEM-30. This data is not endorsed \
by the provider or by the organisations in charge of the Copernicus programme.",
    host: "copernicus-dem-30m.s3.amazonaws.com (AWS Open Data, no account)",
    sends: "the tile files' names, from your computer's address",
    share_alike: false,
};

// GLO-90 has its own license text (WorldDEM-90); this notice follows GLO-30's and has not been
// checked against it.
pub const GLO90: SourceInfo = SourceInfo {
    id: SourceId::CopernicusDemGlo90,
    name: "Copernicus DEM GLO-90",
    version: "GLO-90 Public (COG)",
    license: GLO30.license,
    license_url: GLO30.license_url,
    notice: "produced using Copernicus WorldDEM-90 \u{a9} DLR e.V. 2010-2014 and \u{a9} Airbus \
Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all \
rights reserved. The organisations in charge of the Copernicus programme by law or by delegation \
do not incur any liability for any use of the Copernicus WorldDEM-90. This data is not endorsed \
by the provider or by the organisations in charge of the Copernicus programme.",
    host: "copernicus-dem-90m.s3.amazonaws.com (AWS Open Data, no account)",
    sends: GLO30.sends,
    share_alike: false,
};

pub const WORLDCOVER: SourceInfo = SourceInfo {
    id: SourceId::WorldCover2021,
    name: "ESA WorldCover 10 m 2021",
    version: "v200",
    license: "CC BY 4.0",
    license_url: "https://creativecommons.org/licenses/by/4.0/",
    notice: "\u{a9} ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data \
(2021) processed by ESA WorldCover consortium. Zanaga, D., et al. (2022), ESA WorldCover 10 m \
2021 v200, https://doi.org/10.5281/zenodo.7254221. Accessed from \
https://registry.opendata.aws/esa-worldcover-vito.",
    host: "esa-worldcover.s3.eu-central-1.amazonaws.com (AWS Open Data, no account)",
    sends: "the tile files' names, from your computer's address",
    share_alike: false,
};

pub const OSM: SourceInfo = SourceInfo {
    id: SourceId::OsmWaterways,
    name: "OpenStreetMap waterways",
    version: "Overpass API, current data",
    license: "Open Database License (ODbL) 1.0",
    license_url: "https://opendatacommons.org/licenses/odbl/1-0/",
    notice: "\u{a9} OpenStreetMap contributors. The data is available under the Open Database \
License (https://www.openstreetmap.org/copyright). A database derived from it that is \
distributed must be offered under the same license.",
    host: "overpass-api.de (the public Overpass API; usage policy: one request at a time)",
    sends: "the area's bounding box, and the app's name as the user agent",
    share_alike: true,
};

pub const OSM_ROADS: SourceInfo = SourceInfo {
    id: SourceId::OsmRoads,
    name: "OpenStreetMap roads",
    version: "Overpass API, current data",
    license: OSM.license,
    license_url: OSM.license_url,
    notice: OSM.notice,
    host: OSM.host,
    sends: "the area's bounding box, widened by about 5 km, and the app's name as the user agent",
    share_alike: true,
};

pub const OSM_LAKES: SourceInfo = SourceInfo {
    id: SourceId::OsmLakes,
    name: "OpenStreetMap lakes and water bodies",
    version: "Overpass API, current data",
    license: OSM.license,
    license_url: OSM.license_url,
    notice: OSM.notice,
    host: OSM.host,
    sends: OSM.sends,
    share_alike: true,
};

pub fn info(id: SourceId) -> &'static SourceInfo {
    match id {
        SourceId::CopernicusDemGlo30 => &GLO30,
        SourceId::CopernicusDemGlo90 => &GLO90,
        SourceId::WorldCover2021 => &WORLDCOVER,
        SourceId::OsmWaterways => &OSM,
        SourceId::OsmRoads => &OSM_ROADS,
        SourceId::OsmLakes => &OSM_LAKES,
    }
}

/// One tile file of a data set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    pub source: SourceId,
    /// The file's name, also its name in the cache.
    pub file_name: String,
    pub url: String,
    /// The tile's south-west corner, whole degrees.
    pub sw: (i32, i32),
}

fn ns(lat: i32) -> char {
    if lat < 0 { 'S' } else { 'N' }
}

fn ew(lon: i32) -> char {
    if lon < 0 { 'W' } else { 'E' }
}

/// The one-degree DEM tile whose south-west corner is (`lon`, `lat`), in whole degrees. The
/// bucket's layout (`Copernicus_DSM_COG_{10|30}_{N|S}dd_00_{E|W}ddd_00_DEM/<same>.tif`, 10 for
/// 30 m and 30 for 90 m, per the bucket's readme) is as documented there; the file's full URL
/// has not been checked against a live fetch.
pub fn dem_tile(source: SourceId, lon: i32, lat: i32) -> Tile {
    let (res, bucket) = match source {
        SourceId::CopernicusDemGlo90 => (30, "copernicus-dem-90m"),
        _ => (10, "copernicus-dem-30m"),
    };
    let stem = format!(
        "Copernicus_DSM_COG_{res}_{}{:02}_00_{}{:03}_00_DEM",
        ns(lat),
        lat.abs(),
        ew(lon),
        lon.abs()
    );
    Tile {
        source,
        url: format!("https://{bucket}.s3.amazonaws.com/{stem}/{stem}.tif"),
        file_name: format!("{stem}.tif"),
        sw: (lon, lat),
    }
}

/// The 3-degree WorldCover tile whose south-west corner is (`lon`, `lat`), both multiples of
/// 3 (`ESA_WorldCover_10m_2021_v200_{N|S}dd{E|W}ddd_Map.tif` under `v200/2021/map/`, from
/// ESA's published layout; not checked against a live fetch).
pub fn worldcover_tile(lon: i32, lat: i32) -> Tile {
    let name = format!(
        "ESA_WorldCover_10m_2021_v200_{}{:02}{}{:03}_Map.tif",
        ns(lat),
        lat.abs(),
        ew(lon),
        lon.abs()
    );
    Tile {
        source: SourceId::WorldCover2021,
        url: format!("https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/{name}"),
        file_name: name,
        sw: (lon, lat),
    }
}

/// The DEM tiles whose one-degree squares overlap `bbox` (degrees).
pub fn dem_tiles_for(source: SourceId, bbox: Envelope) -> Vec<Tile> {
    let mut out = Vec::new();
    for lat in span(bbox.min_y, bbox.max_y, 1) {
        for lon in span(bbox.min_x, bbox.max_x, 1) {
            out.push(dem_tile(source, lon, lat));
        }
    }
    out
}

pub fn worldcover_tiles_for(bbox: Envelope) -> Vec<Tile> {
    let mut out = Vec::new();
    for lat in span(bbox.min_y, bbox.max_y, 3) {
        for lon in span(bbox.min_x, bbox.max_x, 3) {
            out.push(worldcover_tile(lon, lat));
        }
    }
    out
}

/// South-west corners (multiples of `step`) of the squares that overlap [lo, hi]; an edge
/// that falls exactly on a square's boundary doesn't pull in the next square.
fn span(lo: f64, hi: f64, step: i32) -> Vec<i32> {
    let s = step as f64;
    let first = (lo / s).floor() as i32 * step;
    let last = ((hi / s).ceil() as i32 - 1).max(first / step) * step;
    (first / step..=last / step).map(|i| i * step).collect()
}

/// The Overpass query for the area's waterway lines: rivers, streams, canals, drains and
/// ditches (the lines water flows along; `waterway=dam`, `weir` and the like are left out).
pub fn overpass_query(bbox: Envelope) -> String {
    format!(
        "[out:json][timeout:90];way[\"waterway\"~\"^(river|stream|canal|drain|ditch)$\"]({:.6},{:.6},{:.6},{:.6});out geom;",
        bbox.min_y, bbox.min_x, bbox.max_y, bbox.max_x
    )
}

pub fn osm_roads_query(bbox: Envelope) -> String {
    crate::place::osm::roads_query(bbox)
}

pub fn osm_lakes_query(bbox: Envelope) -> String {
    crate::place::osm::lakes_query(bbox)
}

pub const OVERPASS_ENDPOINT: &str = "https://overpass-api.de/api/interpreter";

/// The user agent Logos sends: the plain app name, with no personal details.
pub const USER_AGENT: &str = "Logos";

/// ESA WorldCover's classes (the map's legend: Product User Manual, v2.0).
pub const WORLDCOVER_CLASSES: [(u8, &str); 11] = [
    (10, "Tree cover"),
    (20, "Shrubland"),
    (30, "Grassland"),
    (40, "Cropland"),
    (50, "Built-up"),
    (60, "Bare / sparse vegetation"),
    (70, "Snow and ice"),
    (80, "Permanent water bodies"),
    (90, "Herbaceous wetland"),
    (95, "Mangroves"),
    (100, "Moss and lichen"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dem_tiles_are_named_by_their_south_west_corner() {
        let t = dem_tile(SourceId::CopernicusDemGlo30, -1, 38);
        assert_eq!(t.file_name, "Copernicus_DSM_COG_10_N38_00_W001_00_DEM.tif");
        assert_eq!(
            t.url,
            "https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N38_00_W001_00_DEM/Copernicus_DSM_COG_10_N38_00_W001_00_DEM.tif"
        );
        let t = dem_tile(SourceId::CopernicusDemGlo90, 35, -2);
        assert!(t.file_name.contains("_30_S02_00_E035_00_"));
        assert!(t.url.starts_with("https://copernicus-dem-90m."));
    }

    #[test]
    fn tiles_cover_the_box_and_edges_on_a_boundary_add_nothing() {
        // Penaguila's valley: about 38.7 N, 0.3 W.
        let b = Envelope::new(-0.45, -0.15, 38.6, 38.8);
        let t = dem_tiles_for(SourceId::CopernicusDemGlo30, b);
        assert_eq!(t.iter().map(|t| t.sw).collect::<Vec<_>>(), vec![(-1, 38)]);
        let b = Envelope::new(-0.45, 0.15, 38.6, 38.8);
        let t = dem_tiles_for(SourceId::CopernicusDemGlo30, b);
        assert_eq!(
            t.iter().map(|t| t.sw).collect::<Vec<_>>(),
            vec![(-1, 38), (0, 38)]
        );
        let exact = Envelope::new(1.0, 2.0, 40.0, 41.0);
        assert_eq!(dem_tiles_for(SourceId::CopernicusDemGlo30, exact).len(), 1);
        let across = Envelope::new(-0.5, 0.5, -0.5, 0.5);
        assert_eq!(dem_tiles_for(SourceId::CopernicusDemGlo30, across).len(), 4);
    }

    #[test]
    fn worldcover_tiles_are_three_degrees() {
        let b = Envelope::new(-0.45, -0.15, 38.6, 38.8);
        let t = worldcover_tiles_for(b);
        assert_eq!(t.len(), 1);
        assert_eq!(
            t[0].file_name,
            "ESA_WorldCover_10m_2021_v200_N36W003_Map.tif"
        );
        assert_eq!(t[0].sw, (-3, 36));
        let across = Envelope::new(2.5, 3.5, 38.0, 38.5);
        assert_eq!(worldcover_tiles_for(across).len(), 2);
        let sw = worldcover_tile(-72, -45);
        assert!(sw.file_name.ends_with("S45W072_Map.tif"));
    }

    #[test]
    fn the_overpass_query_names_the_waterway_kinds_and_orders_the_box_south_west_first() {
        let q = overpass_query(Envelope::new(-0.4, -0.2, 38.6, 38.8));
        assert!(q.contains("river|stream|canal|drain|ditch"));
        assert!(q.contains("(38.600000,-0.400000,38.800000,-0.200000)"));
        assert!(q.ends_with("out geom;"));
    }

    #[test]
    fn every_source_has_a_notice_and_a_license() {
        for id in [
            SourceId::CopernicusDemGlo30,
            SourceId::CopernicusDemGlo90,
            SourceId::WorldCover2021,
            SourceId::OsmWaterways,
            SourceId::OsmRoads,
            SourceId::OsmLakes,
        ] {
            let i = info(id);
            assert!(
                !i.notice.is_empty()
                    && !i.license.is_empty()
                    && i.license_url.starts_with("https://")
            );
            assert_eq!(i.id, id);
        }
        assert!(info(SourceId::OsmWaterways).share_alike);
        assert!(!info(SourceId::WorldCover2021).share_alike);
    }
}
