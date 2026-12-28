//! Named, opt-in fetches: nothing is fetched without the user's say-so.
//!
//! The flow has three steps, and the types enforce the order:
//!
//! 1. [`plan`] asks the [`Transport`] for each file's size (a `HEAD` request: no data), and
//!    returns a [`FetchPlan`] that says, per source, what will be fetched, from where, how big
//!    it is and under which license. The user sees this as a named press.
//! 2. [`FetchPlan::approve`] turns the sources the user pressed into an [`Approved`].
//! 3. [`fetch`] downloads only what is approved, into a cache folder, writing each file under a
//!    temporary name and renaming it when whole, so a cancel leaves nothing half-written and
//!    keeps what was already fetched. Each file's SHA-256 is recorded.
//!
//! This module never opens a connection: the app supplies a [`Transport`] (over `ureq`, as
//! other crates do), and tests supply one that reads local fixture files.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::place::sources::{self, SourceId, Tile};
use crate::{Envelope, Error, Result};

#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    /// The server has no such file (an ocean tile, or one withheld from the public release).
    #[error("not found")]
    NotFound,
    /// The server asked the client to slow down (HTTP 429, or 503 with a wait): the seconds it
    /// said to wait (`Retry-After`), if it said. A polite fetcher waits and tries again.
    #[error("the server is busy and asked for a pause (retry after {0:?} s)")]
    Busy(Option<u64>),
    #[error("{0}")]
    Other(String),
}

/// Which bytes of a file to ask for (an HTTP `Range` request).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteRange {
    /// `len` bytes from `start`.
    From { start: u64, len: u64 },
    /// The last `len` bytes (`Range: bytes=-len`); the answer says the file's whole size.
    Tail { len: u64 },
}

/// The bytes of a ranged answer and the file's whole size (from `Content-Range`), if given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangeBody {
    pub bytes: Vec<u8>,
    pub total: Option<u64>,
}

/// What the network can do for this module. Implemented by the app over HTTP; by a map of
/// local files in tests.
pub trait Transport {
    /// The size in bytes of the file at `url`, without downloading it (`None` if the server
    /// doesn't say).
    fn head(&self, url: &str) -> std::result::Result<Option<u64>, FetchError>;
    fn get(&self, url: &str) -> std::result::Result<Vec<u8>, FetchError>;
    /// Part of a file (an HTTP `Range` request, answered `206`). Optional: a transport that
    /// can't says so, and a reader that needs it (`place::chirps`) reports that plainly. A
    /// server that ignores `Range` and sends the whole file must be answered as an error, not
    /// as a range.
    fn get_range(&self, url: &str, range: ByteRange) -> std::result::Result<RangeBody, FetchError> {
        let _ = (url, range);
        Err(FetchError::Other(
            "this transport cannot read a byte range".to_string(),
        ))
    }
    /// A form post (`application/x-www-form-urlencoded`), as the Overpass API takes queries.
    fn post(
        &self,
        url: &str,
        form: &str,
        user_agent: &str,
    ) -> std::result::Result<Vec<u8>, FetchError>;
}

/// The most one-degree elevation tiles one request may touch (a 100 km square touches 2 to 6).
pub const MOST_DEM_TILES: usize = 12;

/// What an area needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Want {
    pub elevation: bool,
    pub land_cover: bool,
    pub waterways: bool,
    /// OpenStreetMap highways, with the distance-to-road raster made from them.
    pub roads: bool,
    /// OpenStreetMap lakes and other water bodies, as polygons and a mask.
    pub lakes: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Size {
    Known(u64),
    /// The server doesn't say (always so for an Overpass query).
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Get,
    Post { form: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedItem {
    pub source: SourceId,
    pub url: String,
    pub file_name: String,
    pub request: Request,
    pub size: Size,
    /// For example "GLO-90 stands in: GLO-30 has no tile here".
    pub note: Option<String>,
}

/// A tile the provider doesn't have: open ocean, or withheld.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Absent {
    pub source: SourceId,
    pub file_name: String,
}

#[derive(Clone, Debug, Default)]
pub struct FetchPlan {
    pub items: Vec<PlannedItem>,
    pub absent: Vec<Absent>,
}

/// The text of one named press: what is fetched, from where, how big, under which license.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PressInfo {
    pub source: SourceId,
    pub name: &'static str,
    pub host: &'static str,
    pub sends: &'static str,
    pub license: &'static str,
    pub files: usize,
    /// Total of the sizes the servers gave.
    pub known_bytes: u64,
    /// Files whose size the server didn't give.
    pub unknown_files: usize,
}

impl PressInfo {
    /// "31.4 MB", or "31.4 MB and 1 file of unknown size".
    pub fn size_text(&self) -> String {
        let known = human_bytes(self.known_bytes);
        match self.unknown_files {
            0 => known,
            n if self.known_bytes == 0 => format!(
                "size not given ({n} request{})",
                if n == 1 { "" } else { "s" }
            ),
            n => format!("{known} and {n} of unknown size"),
        }
    }
}

pub fn human_bytes(n: u64) -> String {
    let n = n as f64;
    if n >= 1e9 {
        format!("{:.1} GB", n / 1e9)
    } else if n >= 1e6 {
        format!("{:.1} MB", n / 1e6)
    } else if n >= 1e3 {
        format!("{:.0} KB", n / 1e3)
    } else {
        format!("{n:.0} bytes")
    }
}

impl FetchPlan {
    pub fn sources(&self) -> Vec<SourceId> {
        let mut out = Vec::new();
        for i in &self.items {
            if !out.contains(&i.source) {
                out.push(i.source);
            }
        }
        out
    }

    /// The press for each source in the plan, in plan order. Copernicus DEM's GLO-30 and its
    /// GLO-90 stand-ins are one press, named for the first.
    pub fn presses(&self) -> Vec<PressInfo> {
        let mut out: Vec<PressInfo> = Vec::new();
        for item in &self.items {
            let info = sources::info(item.source);
            let slot = out.iter().position(|p| same_press(p.source, item.source));
            let p = match slot {
                Some(i) => &mut out[i],
                None => {
                    out.push(PressInfo {
                        source: item.source,
                        name: info.name,
                        host: info.host,
                        sends: info.sends,
                        license: info.license,
                        files: 0,
                        known_bytes: 0,
                        unknown_files: 0,
                    });
                    out.last_mut().expect("just pushed")
                }
            };
            p.files += 1;
            match item.size {
                Size::Known(n) => p.known_bytes += n,
                Size::Unknown => p.unknown_files += 1,
            }
        }
        out
    }

    /// What the user approved: the items of these sources (a DEM press covers both the
    /// resolutions in the plan).
    pub fn approve(&self, sources: &[SourceId]) -> Approved {
        Approved {
            items: self
                .items
                .iter()
                .filter(|i| sources.iter().any(|&s| same_press(s, i.source)))
                .cloned()
                .collect(),
        }
    }
}

fn same_press(a: SourceId, b: SourceId) -> bool {
    use SourceId::*;
    a == b
        || matches!(
            (a, b),
            (CopernicusDemGlo30, CopernicusDemGlo90) | (CopernicusDemGlo90, CopernicusDemGlo30)
        )
}

/// Items the user said yes to. Only [`FetchPlan::approve`] makes one.
#[derive(Clone, Debug)]
pub struct Approved {
    items: Vec<PlannedItem>,
}

impl Approved {
    pub fn items(&self) -> &[PlannedItem] {
        &self.items
    }
}

/// Asks the servers how big each file is, and returns the plan. No file's data is requested
/// (the Overpass query is not sent either: its size is `Unknown`).
pub fn plan(bbox: Envelope, want: Want, transport: &dyn Transport) -> Result<FetchPlan> {
    let mut plan = FetchPlan::default();
    let head = |t: &Tile| -> Result<Option<Option<u64>>> {
        match transport.head(&t.url) {
            Ok(size) => Ok(Some(size)),
            Err(FetchError::NotFound) => Ok(None),
            Err(e @ (FetchError::Other(_) | FetchError::Busy(_))) => {
                Err(Error::Invalid(format!("{}: {e}", t.url)))
            }
        }
    };
    let item = |t: Tile, size: Option<u64>, note: Option<String>| PlannedItem {
        source: t.source,
        url: t.url,
        file_name: t.file_name,
        request: Request::Get,
        size: size.map_or(Size::Unknown, Size::Known),
        note,
    };
    if want.elevation {
        let tiles = sources::dem_tiles_for(SourceId::CopernicusDemGlo30, bbox);
        if tiles.len() > MOST_DEM_TILES {
            return Err(Error::Invalid(format!(
                "this area touches {} elevation tiles of one degree (about {} to download); the most Logos fetches at once is {MOST_DEM_TILES}. Pick a smaller area",
                tiles.len(),
                human_bytes(tiles.len() as u64 * 35_000_000)
            )));
        }
        // GLO-90 is not used as a stand-in: its license is a different one (ESA's terms for
        // WorldDEM-90), whose credit line is not settled. A tile GLO-30 does not
        // have is absent, and the import says so.
        for t in tiles {
            match head(&t)? {
                Some(size) => plan.items.push(item(t, size, None)),
                None => plan.absent.push(Absent {
                    source: t.source,
                    file_name: t.file_name,
                }),
            }
        }
    }
    if want.land_cover {
        for t in sources::worldcover_tiles_for(bbox) {
            match head(&t)? {
                Some(size) => plan.items.push(item(t, size, None)),
                None => plan.absent.push(Absent {
                    source: t.source,
                    file_name: t.file_name,
                }),
            }
        }
    }
    if want.waterways {
        let query = sources::overpass_query(bbox);
        plan.items.push(PlannedItem {
            source: SourceId::OsmWaterways,
            url: sources::OVERPASS_ENDPOINT.to_string(),
            file_name: format!("waterways-{}.json", &sha256_hex(query.as_bytes())[..12]),
            request: Request::Post {
                form: format!("data={}", url_encode(&query)),
            },
            size: Size::Unknown,
            note: None,
        });
    }
    if want.roads {
        plan.items.push(overpass_item(
            SourceId::OsmRoads,
            "roads",
            sources::osm_roads_query(bbox),
        ));
    }
    if want.lakes {
        plan.items.push(overpass_item(
            SourceId::OsmLakes,
            "lakes",
            sources::osm_lakes_query(bbox),
        ));
    }
    Ok(plan)
}

fn overpass_item(source: SourceId, what: &str, query: String) -> PlannedItem {
    PlannedItem {
        source,
        url: sources::OVERPASS_ENDPOINT.to_string(),
        file_name: format!("{what}-{}.json", &sha256_hex(query.as_bytes())[..12]),
        request: Request::Post {
            form: format!("data={}", url_encode(&query)),
        },
        size: Size::Unknown,
        note: None,
    }
}

/// One file in the cache.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fetched {
    pub source: SourceId,
    pub url: String,
    pub file_name: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub sha256: String,
    /// The file was already in the cache and its size matched; nothing was downloaded.
    pub from_cache: bool,
    /// Seconds since 1970-01-01 UTC when it was fetched (or first seen in the cache).
    pub fetched_unix: u64,
}

pub enum Progress<'a> {
    Starting {
        index: usize,
        of: usize,
        item: &'a PlannedItem,
    },
    /// Bytes of the file so far, from [`crate::place::download::fetch_files`] (a query's answer
    /// reports once, whole). `total` is the size the server gave, if it did.
    Bytes {
        index: usize,
        of: usize,
        item: &'a PlannedItem,
        done: u64,
        total: Option<u64>,
    },
    /// A try failed and the next one waits `wait_s` seconds (the server was busy, or the
    /// connection dropped); `try_n` is the try that is coming (2 for the first retry).
    Waiting {
        index: usize,
        of: usize,
        item: &'a PlannedItem,
        wait_s: u32,
        try_n: u32,
        reason: String,
    },
    Done {
        index: usize,
        of: usize,
        fetched: &'a Fetched,
    },
}

/// Downloads what the user approved into `cache`, one source's files in a folder of its own.
/// `cancel` is checked before each file: a cancel returns what was fetched so far with an
/// error, and leaves no partial file.
pub fn fetch(
    approved: &Approved,
    cache: &Path,
    transport: &dyn Transport,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress<'_>),
) -> Result<Vec<Fetched>> {
    let mut out = Vec::new();
    let of = approved.items.len();
    for (index, item) in approved.items.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Invalid(format!(
                "cancelled after {} of {of} files; what was fetched is kept",
                out.len()
            )));
        }
        progress(Progress::Starting { index, of, item });
        let dir = cache.join(source_dir(item.source));
        let path = dir.join(&item.file_name);
        let existing = std::fs::read(&path).ok().filter(|b| match item.size {
            Size::Known(n) => b.len() as u64 == n,
            // A query's answer is kept: the cache name holds the query's hash.
            Size::Unknown => matches!(item.request, Request::Post { .. }) && !b.is_empty(),
        });
        let (bytes, from_cache) = match existing {
            Some(b) => (b, true),
            None => {
                let data = match &item.request {
                    Request::Get => transport.get(&item.url),
                    Request::Post { form } => transport.post(&item.url, form, sources::USER_AGENT),
                }
                .map_err(|e| Error::Invalid(format!("{}: {e}", item.url)))?;
                if let Size::Known(n) = item.size
                    && data.len() as u64 != n
                {
                    return Err(Error::Invalid(format!(
                        "{}: expected {n} bytes, got {}",
                        item.url,
                        data.len()
                    )));
                }
                write_whole(&dir, &path, &data)?;
                (data, false)
            }
        };
        // When the file was downloaded, which for a cached file was an earlier run: what is
        // written from it then says the same date every time.
        let fetched_unix = modified_unix(&path).unwrap_or_else(now_unix);
        let fetched = Fetched {
            source: item.source,
            url: item.url.clone(),
            file_name: item.file_name.clone(),
            path,
            bytes: bytes.len() as u64,
            sha256: sha256_hex(&bytes),
            from_cache,
            fetched_unix,
        };
        progress(Progress::Done {
            index,
            of,
            fetched: &fetched,
        });
        out.push(fetched);
    }
    Ok(out)
}

pub(crate) fn source_dir(id: SourceId) -> &'static str {
    match id {
        SourceId::CopernicusDemGlo30 => "copernicus-dem-glo30",
        SourceId::CopernicusDemGlo90 => "copernicus-dem-glo90",
        SourceId::WorldCover2021 => "esa-worldcover-2021",
        SourceId::OsmWaterways => "osm-waterways",
        SourceId::OsmRoads => "osm-roads",
        SourceId::OsmLakes => "osm-lakes",
    }
}

pub(crate) fn write_whole(dir: &Path, path: &Path, data: &[u8]) -> Result<()> {
    let io = |p: &Path| {
        let p = p.display().to_string();
        move |source| Error::Io { path: p, source }
    };
    std::fs::create_dir_all(dir).map_err(io(dir))?;
    let part = path.with_extension("part");
    std::fs::write(&part, data).map_err(io(&part))?;
    std::fs::rename(&part, path).map_err(io(path))
}

pub(crate) fn modified_unix(path: &Path) -> Option<u64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let since = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(since.as_secs())
}

pub(crate) fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// An Overpass `out geom` JSON answer as GeoJSON lines in longitude and latitude, one feature
/// per way, with the properties `waterway` and `name` (when set) and the way's `osm_id`.
pub fn overpass_to_geojson(json: &[u8]) -> Result<String> {
    let v: serde_json::Value = serde_json::from_slice(json)
        .map_err(|e| Error::Invalid(format!("the Overpass answer isn't JSON: {e}")))?;
    let elements = v
        .get("elements")
        .and_then(|e| e.as_array())
        .ok_or_else(|| Error::Invalid("the Overpass answer has no elements".into()))?;
    let mut features = Vec::new();
    for el in elements {
        if el.get("type").and_then(|t| t.as_str()) != Some("way") {
            continue;
        }
        let coords: Vec<serde_json::Value> = el
            .get("geometry")
            .and_then(|g| g.as_array())
            .map(|g| {
                g.iter()
                    .filter_map(|p| {
                        Some(serde_json::json!([
                            p.get("lon")?.as_f64()?,
                            p.get("lat")?.as_f64()?
                        ]))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if coords.len() < 2 {
            continue;
        }
        let tags = el.get("tags");
        let tag = |k: &str| {
            tags.and_then(|t| t.get(k))
                .and_then(|s| s.as_str())
                .unwrap_or("")
        };
        features.push(serde_json::json!({
            "type": "Feature",
            "properties": {
                "waterway": tag("waterway"),
                "name": tag("name"),
                "osm_id": el.get("id").cloned().unwrap_or(serde_json::Value::Null),
            },
            "geometry": { "type": "LineString", "coordinates": coords },
        }));
    }
    serde_json::to_string(&serde_json::json!({ "type": "FeatureCollection", "features": features }))
        .map_err(|e| Error::Invalid(e.to_string()))
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// A transport over in-memory files that counts what was asked of it.
    #[derive(Default)]
    pub struct Fixtures {
        pub files: HashMap<String, Vec<u8>>,
        pub heads: RefCell<usize>,
        pub gets: RefCell<Vec<String>>,
        pub posts: RefCell<Vec<(String, String, String)>>,
        pub post_answer: Vec<u8>,
        /// Heads that answer with no size.
        pub hide_sizes: bool,
    }

    impl Transport for Fixtures {
        fn head(&self, url: &str) -> std::result::Result<Option<u64>, FetchError> {
            *self.heads.borrow_mut() += 1;
            match self.files.get(url) {
                Some(b) if self.hide_sizes => {
                    let _ = b;
                    Ok(None)
                }
                Some(b) => Ok(Some(b.len() as u64)),
                None => Err(FetchError::NotFound),
            }
        }

        fn get(&self, url: &str) -> std::result::Result<Vec<u8>, FetchError> {
            self.gets.borrow_mut().push(url.to_string());
            self.files.get(url).cloned().ok_or(FetchError::NotFound)
        }

        fn post(
            &self,
            url: &str,
            form: &str,
            ua: &str,
        ) -> std::result::Result<Vec<u8>, FetchError> {
            self.posts
                .borrow_mut()
                .push((url.to_string(), form.to_string(), ua.to_string()));
            Ok(self.post_answer.clone())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::Fixtures;
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("logos-geo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn fixtures() -> (Fixtures, Envelope) {
        let bbox = Envelope::new(-0.45, 0.15, 38.6, 38.8);
        let mut f = Fixtures::default();
        for t in sources::dem_tiles_for(SourceId::CopernicusDemGlo30, bbox) {
            f.files.insert(t.url, vec![1; 1000]);
        }
        for t in sources::worldcover_tiles_for(bbox) {
            f.files.insert(t.url, vec![2; 500]);
        }
        f.post_answer = br#"{"elements":[{"type":"way","id":7,"tags":{"waterway":"stream","name":"Rio X"},"geometry":[{"lat":38.7,"lon":-0.3},{"lat":38.71,"lon":-0.31}]},{"type":"node","id":1},{"type":"way","id":8,"geometry":[{"lat":1,"lon":1}]}]}"#.to_vec();
        (f, bbox)
    }

    const ALL: Want = Want {
        elevation: true,
        land_cover: true,
        waterways: true,
        roads: false,
        lakes: false,
    };

    #[test]
    fn planning_asks_for_sizes_and_downloads_nothing() {
        let (f, bbox) = fixtures();
        let plan = plan(bbox, ALL, &f).unwrap();
        assert!(f.gets.borrow().is_empty() && f.posts.borrow().is_empty());
        let presses = plan.presses();
        assert_eq!(presses.len(), 3);
        assert_eq!((presses[0].files, presses[0].known_bytes), (2, 2000));
        assert_eq!(presses[0].size_text(), "2 KB");
        assert_eq!((presses[1].files, presses[1].known_bytes), (2, 1000));
        assert_eq!(presses[2].source, SourceId::OsmWaterways);
        assert_eq!(presses[2].size_text(), "size not given (1 request)");
        assert_eq!(presses[2].host.split(' ').next(), Some("overpass-api.de"));
    }

    #[test]
    fn a_missing_glo30_tile_is_absent_and_glo90_does_not_stand_in() {
        let bbox = Envelope::new(-0.45, 0.15, 38.6, 38.8);
        let mut f = Fixtures::default();
        // Only a GLO-90 tile exists for the western degree: it is not used.
        let b = sources::dem_tile(SourceId::CopernicusDemGlo90, -1, 38);
        f.files.insert(b.url.clone(), vec![0; 10]);
        let p = plan(
            bbox,
            Want {
                elevation: true,
                land_cover: false,
                waterways: false,
                roads: false,
                lakes: false,
            },
            &f,
        )
        .unwrap();
        assert!(p.items.is_empty());
        assert_eq!(p.absent.len(), 2);
        assert!(p.absent.iter().any(|a| a.file_name.contains("E000")));
    }

    #[test]
    fn an_area_of_too_many_tiles_is_refused_before_any_request() {
        let f = Fixtures::default();
        let e = plan(
            Envelope::new(-10.0, 10.0, 30.0, 40.0),
            Want {
                elevation: true,
                land_cover: false,
                waterways: false,
                roads: false,
                lakes: false,
            },
            &f,
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("most Logos fetches at once is 12"), "{e}");
        assert_eq!(*f.heads.borrow(), 0);
    }

    #[test]
    fn only_approved_sources_are_fetched_and_their_hashes_recorded() {
        let (f, bbox) = fixtures();
        let plan = plan(bbox, ALL, &f).unwrap();
        let cache = temp("approve");
        let approved = plan.approve(&[SourceId::WorldCover2021, SourceId::OsmWaterways]);
        let cancel = AtomicBool::new(false);
        let mut seen = 0;
        let got = fetch(&approved, &cache, &f, &cancel, |_| seen += 1).unwrap();
        assert_eq!(seen, 6);
        assert_eq!(got.len(), 3);
        // The DEM press wasn't approved: its tiles were never requested.
        assert_eq!(f.gets.borrow().len(), 2);
        assert!(f.gets.borrow()[0].contains("esa-worldcover"));
        let (url, form, ua) = f.posts.borrow()[0].clone();
        assert_eq!(url, sources::OVERPASS_ENDPOINT);
        assert!(form.starts_with("data=%5Bout%3Ajson%5D"));
        assert_eq!(ua, "Logos");
        assert_eq!(got[0].sha256, sha256_hex(&[2; 500]));
        assert_eq!(got[0].sha256.len(), 64);
        assert!(got[0].path.exists() && !got[0].from_cache);
        assert!(!got[0].path.with_extension("part").exists());
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn a_second_fetch_comes_from_the_cache() {
        let (f, bbox) = fixtures();
        let plan = plan(bbox, ALL, &f).unwrap();
        let cache = temp("cache");
        let approved = plan.approve(&plan.sources());
        let cancel = AtomicBool::new(false);
        let first = fetch(&approved, &cache, &f, &cancel, |_| {}).unwrap();
        let (gets, posts) = (f.gets.borrow().len(), f.posts.borrow().len());
        let second = fetch(&approved, &cache, &f, &cancel, |_| {}).unwrap();
        assert_eq!(
            (f.gets.borrow().len(), f.posts.borrow().len()),
            (gets, posts)
        );
        assert!(second.iter().all(|x| x.from_cache));
        assert_eq!(
            first.iter().map(|x| &x.sha256).collect::<Vec<_>>(),
            second.iter().map(|x| &x.sha256).collect::<Vec<_>>()
        );
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn a_cancel_keeps_what_was_fetched_and_leaves_no_part_file() {
        let (f, bbox) = fixtures();
        let plan = plan(bbox, ALL, &f).unwrap();
        let cache = temp("cancel");
        let approved = plan.approve(&plan.sources());
        let cancel = AtomicBool::new(false);
        let err = fetch(&approved, &cache, &f, &cancel, |p| {
            if let Progress::Done { index: 1, .. } = p {
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap_err();
        assert!(err.to_string().contains("cancelled after 2 of 5"));
        assert_eq!(f.gets.borrow().len(), 2);
        let parts = walk(&cache)
            .into_iter()
            .filter(|p| p.extension().is_some_and(|e| e == "part"))
            .count();
        assert_eq!(parts, 0);
        // Fetching again finishes the rest and takes the two from the cache.
        let again = fetch(&approved, &cache, &f, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(again.iter().filter(|x| x.from_cache).count(), 2);
        assert_eq!(again.len(), 5);
        let _ = std::fs::remove_dir_all(&cache);
    }

    fn walk(d: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p))
            } else {
                out.push(p)
            }
        }
        out
    }

    #[test]
    fn a_size_that_differs_from_the_head_is_an_error() {
        let (mut f, bbox) = fixtures();
        let plan = plan(bbox, ALL, &f).unwrap();
        let t = sources::worldcover_tiles_for(bbox).remove(0);
        f.files.insert(t.url, vec![2; 499]);
        let cache = temp("size");
        let approved = plan.approve(&[SourceId::WorldCover2021]);
        let err = fetch(&approved, &cache, &f, &AtomicBool::new(false), |_| {}).unwrap_err();
        assert!(err.to_string().contains("expected 500 bytes, got 499"));
        assert!(walk(&cache).is_empty());
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn overpass_answers_become_geojson_lines() {
        let (f, _) = fixtures();
        let g = overpass_to_geojson(&f.post_answer).unwrap();
        let v: serde_json::Value = serde_json::from_str(&g).unwrap();
        let feats = v["features"].as_array().unwrap();
        assert_eq!(feats.len(), 1);
        assert_eq!(feats[0]["properties"]["name"], "Rio X");
        assert_eq!(feats[0]["geometry"]["coordinates"][1][0], -0.31);
        assert!(overpass_to_geojson(b"<html>busy</html>").is_err());
    }

    #[test]
    fn human_sizes() {
        assert_eq!(human_bytes(31_400_000), "31.4 MB");
        assert_eq!(human_bytes(1_900_000_000), "1.9 GB");
        assert_eq!(human_bytes(512), "512 bytes");
    }
}
