//! CHIRPS rain for a place: the monthly rain of the area, 1981 to now, from the Climate Hazards
//! Center's global files, read a few kilobytes at a time.
//!
//! One reader and a source table serve both versions ([`SOURCES`]): CHIRPS v3 (current, 60N to
//! 60S) and CHIRPS v2 (50N to 50S, its production ends after December 2026). The two are
//! different products, v3 wetter than v2, so a series is made from one version and says which;
//! the versions are never spliced.
//!
//! What the provider's files are like: they are float32
//! GeoTIFFs on a 0.05 degree grid in EPSG:4326, 7200 columns from longitude -180; the nodata
//! value is -9999 by value (no tag); a v3 monthly `.tif` is 21.7 MB with one row per LZW strip
//! and its strip tables at the END of the file; v2 monthly files are gzip-wrapped (`.tif.gz`)
//! and can only be read whole; the server answers `429` after a few quick requests.
//!
//! So the reader ([`read_window`]) asks for a window the way a person would with a ruler: the
//! tail of the file (the strip tables, about 20 KB), then the one run of strips that holds the
//! area's rows (a 1-degree window is 20 rows, about 0.2 to 0.35 MB). A 30-year monthly series
//! costs about 70 to 130 MB instead of 8 GB. The same reader handles tiled files (the `.cog`
//! variants, tables at the start) and uncompressed ones. A gzip file is downloaded whole,
//! unwrapped in memory, and read by the same code.
//!
//! The fetcher ([`fetch_series`]) is polite: a pause of 10 s between files and 2 s between a
//! file's two requests, a wait and a longer pause after every `429`, progress after each month,
//! cancel between requests and between the pieces of a large read, and a partial file so a
//! stopped fetch resumes at the month it stopped. The pauses can be changed in [`Pace`].
//!
//! The result is a monthly series for the area (the mean of the cells whose centers are inside
//! it), written as `data/series/rain-monthly.csv` (`date,value`, mm per month, `-9999` for a
//! month with no data) and its `.dictionary.toml` ([`write_series`]). At 0.05 degrees a 5 km
//! area is one to four cells: this is a series for the area, not a rain map.
//!
//! Nothing here opens a connection: the app supplies a [`Transport`] with `get_range` (and
//! `get` for v2), and tests supply one over local bytes.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::Envelope;
use crate::place::fetch::{ByteRange, FetchError, RangeBody, Transport, human_bytes};
use crate::wind::transfer::{toml_float, toml_string};

/// The value written for a month with no data (the model's `rain-missing?` tests for it).
pub const MISSING: f64 = -9999.0;

/// The folder of the series file in a model's folder, and its names.
pub const SERIES_DIR: &str = "data/series";
pub const SERIES_FILE: &str = "rain-monthly.csv";
pub const DICTIONARY_FILE: &str = "rain-monthly.dictionary.toml";
/// The resume file kept beside the series while a fetch is unfinished.
pub const PARTIAL_FILE: &str = "rain-monthly.partial";

const CELL: f64 = 0.05;
/// A tiny allowance for float32 cell sizes when deciding which cell centers are inside an area.
const EPS: f64 = 1e-9;
/// The largest single request: a larger read is split, with a cancel check between the pieces.
const PIECE: u64 = 2 * 1024 * 1024;
/// Strips closer than this are read in one request (the gap is read and dropped).
const MERGE_GAP: u64 = 16 * 1024;
/// The first read of a file whose tables' place is not known yet.
const FIRST_READ: u64 = 64 * 1024;
const MAX_TABLE: u64 = 8 * 1024 * 1024;
/// What the unwrapped v2 file may grow to (the file is 57.6 MB).
const MAX_UNZIPPED: u64 = 200 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum RainError {
    #[error("{0}")]
    OutsideCoverage(String),
    #[error("no such file on the server: {0}")]
    NotFound(String),
    #[error(
        "the server kept asking for a pause (HTTP 429) after {0} tries; try again later, or \
         start again: what was fetched is kept"
    )]
    Busy(u32),
    #[error("{0}")]
    Network(String),
    #[error("{0}")]
    Format(String),
    #[error("cancelled after {done} of {of} months; what was fetched is kept")]
    Cancelled { done: usize, of: usize },
    #[error("{path}: {message}")]
    Io { path: String, message: String },
}

pub type Result<T> = std::result::Result<T, RainError>;

fn format_err<T>(message: impl Into<String>) -> Result<T> {
    Err(RainError::Format(message.into()))
}

// ---------------------------------------------------------------------------------------------
// The source table
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Version {
    V2,
    V3,
}

/// What the user is told about one version, and where its files are.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    pub version: Version,
    /// The source id recorded in the model's driver table (`src:chc:chirps@3.0`).
    pub id: &'static str,
    /// "CHIRPS v3.0".
    pub name: &'static str,
    /// "3.0" or "2.0".
    pub release: &'static str,
    pub host: &'static str,
    /// The folder of the monthly files, ending in `/`.
    pub monthly_dir: &'static str,
    /// The start of a file's name: `chirps-v3.0` gives `chirps-v3.0.2020.01.tif`.
    pub file_stem: &'static str,
    /// The monthly files are `.tif.gz`: gunzip, no windowed read.
    pub gzip: bool,
    /// The rows of the global file, and the latitude of its top edge. The reader takes both from
    /// the file itself; these are for the coverage message before anything is fetched.
    pub rows: u32,
    pub top_lat: f64,
    pub first_year: i32,
    pub license: &'static str,
    pub license_url: &'static str,
    /// The credit to print with the data (the model's `ATTRIBUTION.md`).
    pub credit: &'static str,
    /// The citation the provider asks for.
    pub citation: &'static str,
    /// A plain note for the user, if the version needs one.
    pub note: Option<&'static str>,
    /// What the file size is for the user's size line: bytes of one monthly file as served.
    pub file_bytes: u64,
}

pub const V3: Source = Source {
    version: Version::V3,
    id: "src:chc:chirps@3.0",
    name: "CHIRPS v3.0",
    release: "3.0",
    host: "data.chc.ucsb.edu (Climate Hazards Center, UC Santa Barbara; no account)",
    monthly_dir: "https://data.chc.ucsb.edu/products/CHIRPS/v3.0/monthly/global/tifs/",
    file_stem: "chirps-v3.0",
    gzip: false,
    rows: 2400,
    top_lat: 60.0,
    first_year: 1981,
    license: "Public domain (the Climate Hazards Center waived its rights) and Creative Commons \
Attribution 4.0 International: credit the data",
    license_url: "https://www.chc.ucsb.edu/data/chirps3",
    credit: "Rainfall: Climate Hazards Center Infrared Precipitation with Stations version 3 \
(CHIRPS3), Climate Hazards Center, UC Santa Barbara. Data: https://doi.org/10.15780/G2JQ0P \
(2025). Paper: Funk, C., Peterson, P., Harrison, L., Saldivar, R., Landsfeld, M., Pedreros, D., \
Shukla, S., Fink, A. H., Davenport, F., Peterson, S., Turner, W., Sonnier, A., Budde, M., \
Tabor, K., Verdin, J., Hauzaree, N. D., Naim, M., Alaso, D., and Husak, G. (2026). The Climate \
Hazards Center Infrared Precipitation with Stations, Version 3. Scientific Data 13, 718. \
https://doi.org/10.1038/s41597-026-07096-4",
    citation: "Climate Hazards Center Infrared Precipitation with Stations version 3 (CHIRPS3) \
Data Repository: https://doi.org/10.15780/G2JQ0P (2025).",
    note: None,
    file_bytes: 21_719_760,
};

pub const V2: Source = Source {
    version: Version::V2,
    id: "src:chc:chirps@2.0",
    name: "CHIRPS v2.0",
    release: "2.0",
    host: "data.chc.ucsb.edu (Climate Hazards Center, UC Santa Barbara; no account)",
    monthly_dir: "https://data.chc.ucsb.edu/products/CHIRPS/v2.0/global_monthly/tifs/",
    file_stem: "chirps-v2.0",
    gzip: true,
    rows: 2000,
    top_lat: 50.0,
    first_year: 1981,
    license: "Public domain (rights waived); the provider's README asks for the citation",
    license_url: "https://www.chc.ucsb.edu/data/chirps",
    credit: "Rainfall: Climate Hazards Group InfraRed Precipitation with Station data (CHIRPS) \
version 2.0, Climate Hazards Center, UC Santa Barbara. Funk, C.C., Peterson, P.J., Landsfeld, \
M.F., Pedreros, D.H., Verdin, J.P., Rowland, J.D., Romero, B.E., Husak, G.J., Michaelsen, J.C., \
and Verdin, A.P., 2014, A quasi-global precipitation time series for drought monitoring: U.S. \
Geological Survey Data Series 832, 4 p.",
    citation: "Funk, C.C., Peterson, P.J., Landsfeld, M.F., Pedreros, D.H., Verdin, J.P., \
Rowland, J.D., Romero, B.E., Husak, G.J., Michaelsen, J.C., and Verdin, A.P., 2014, A \
quasi-global precipitation time series for drought monitoring: U.S. Geological Survey Data \
Series 832, 4 p.",
    note: Some(
        "CHIRPS v2 production ends after December 2026; its files are not announced for removal, \
         but its newest months stop. It covers 50N to 50S only, and its monthly files can only \
         be downloaded whole (about 14.5 MB a month). CHIRPS v3 is the current version.",
    ),
    file_bytes: 14_474_246,
};

pub const SOURCES: [Source; 2] = [V3, V2];

pub fn source(version: Version) -> &'static Source {
    match version {
        Version::V3 => &SOURCES[0],
        Version::V2 => &SOURCES[1],
    }
}

impl Source {
    pub fn monthly_url(&self, year: i32, month: u32) -> String {
        format!(
            "{}{}.{year:04}.{month:02}.tif{}",
            self.monthly_dir,
            self.file_stem,
            if self.gzip { ".gz" } else { "" }
        )
    }

    /// The south edge of the coverage.
    pub fn bottom_lat(&self) -> f64 {
        self.top_lat - f64::from(self.rows) * CELL
    }

    /// Fails, in words, when the area reaches beyond this version's latitudes.
    pub fn covers(&self, area: Envelope) -> Result<()> {
        if area.max_y > self.top_lat + EPS || area.min_y < self.bottom_lat() - EPS {
            let other = if self.version == Version::V2 {
                " CHIRPS v3 covers 60N to 60S."
            } else {
                ""
            };
            return Err(RainError::OutsideCoverage(format!(
                "{} covers {:.0} N to {:.0} S; this area reaches from {:.2} to {:.2} degrees \
                 latitude.{other}",
                self.name,
                self.top_lat,
                -self.bottom_lat(),
                area.min_y,
                area.max_y
            )));
        }
        if area.min_x < -180.0 - EPS || area.max_x > 180.0 + EPS {
            return Err(RainError::OutsideCoverage(
                "the area is outside longitudes -180 to 180".to_string(),
            ));
        }
        Ok(())
    }

    /// The text of the press for the data panel: name, what it sends, the license.
    pub fn press_text(&self) -> String {
        format!(
            "{}: monthly rain for the area, {} onward, from {}. License: {}.{}",
            self.name,
            self.first_year,
            self.host,
            self.license,
            self.note.map(|n| format!(" {n}")).unwrap_or_default()
        )
    }
}

// ---------------------------------------------------------------------------------------------
// What a fetch will cost, said before it starts
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Estimate {
    pub files: usize,
    pub requests: usize,
    /// Bytes to download, lowest and highest guess.
    pub bytes_low: u64,
    pub bytes_high: u64,
    /// The whole files are downloaded (v2): heavy, and the press says so.
    pub whole_files: bool,
    /// Seconds at the given pace, without back-offs.
    pub seconds: u64,
}

impl Estimate {
    /// "70 MB to 130 MB in 720 requests, about 2 hours 20 minutes".
    pub fn text(&self) -> String {
        let size = if self.bytes_low == self.bytes_high {
            human_bytes(self.bytes_high)
        } else {
            format!(
                "{} to {}",
                human_bytes(self.bytes_low),
                human_bytes(self.bytes_high)
            )
        };
        let (h, m) = (self.seconds / 3600, self.seconds % 3600 / 60);
        let time = match (h, m) {
            (0, 0) => "under a minute".to_string(),
            (0, m) => format!("about {m} min"),
            (h, m) => format!("about {h} h {m} min"),
        };
        format!(
            "{size} in {} requests, {time}{}",
            self.requests,
            if self.whole_files {
                " (whole files: heavy)"
            } else {
                ""
            }
        )
    }
}

/// What `years` of monthly rain for `area` will cost at `pace`.
pub fn estimate(version: Version, area: Envelope, years: (i32, i32), pace: &Pace) -> Estimate {
    let src = source(version);
    let files = ((i64::from(years.1) - i64::from(years.0) + 1).clamp(0, 10_000) as usize) * 12;
    let rows = ((area.max_y - area.min_y) / CELL).ceil().max(1.0) as u64 + 1;
    let (requests, low, high, whole) = if src.gzip {
        (files, src.file_bytes, src.file_bytes, true)
    } else {
        // 20 KB of tables, and the rows: 9 to 18 KB each in the measured files.
        (
            files * 2,
            20_000 + rows * 9_000,
            20_000 + rows * 18_000,
            false,
        )
    };
    let per_file = pace.file_gap.as_secs() + if whole { 0 } else { pace.request_gap.as_secs() };
    Estimate {
        files,
        requests,
        bytes_low: low * files as u64,
        bytes_high: high * files as u64,
        whole_files: whole,
        seconds: per_file * files as u64,
    }
}

// ---------------------------------------------------------------------------------------------
// The polite session: pauses, back-off, counting, cancel
// ---------------------------------------------------------------------------------------------

/// Time, so that tests need not wait.
pub trait Clock {
    fn now(&self) -> Duration;
    fn sleep(&self, d: Duration);
}

pub struct SystemClock {
    start: Instant,
}

impl Default for SystemClock {
    fn default() -> Self {
        Self {
            start: Instant::now(),
        }
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.start.elapsed()
    }
    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

/// How gently to ask. The server answered `429` after about four requests in a few seconds and
/// not at all with 10 to 20 s between them; the real limit is not known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    /// Before a file's first request.
    pub file_gap: Duration,
    /// Between the requests for one file.
    pub request_gap: Duration,
    /// The pauses grow after a `429`, up to this.
    pub max_gap: Duration,
    /// Tries after a `429` before giving up.
    pub retries: u32,
    /// The first wait after a `429` (doubling), unless the server said how long.
    pub backoff: Duration,
    pub backoff_cap: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            file_gap: Duration::from_secs(10),
            request_gap: Duration::from_secs(2),
            max_gap: Duration::from_secs(20),
            retries: 6,
            backoff: Duration::from_secs(30),
            backoff_cap: Duration::from_secs(600),
        }
    }
}

/// What the app shows while a fetch runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    pub done: usize,
    pub of: usize,
    /// The month just finished (or about to be fetched while waiting).
    pub year: i32,
    pub month: u32,
    pub bytes: u64,
    pub requests: u32,
    /// Set while the fetcher waits (a pause or a back-off), seconds.
    pub waiting_secs: Option<f64>,
    /// While waiting out a busy server (HTTP 429): which try this is (1 for the first wait) and
    /// how many tries there are. `None` for the plain pause between requests.
    pub try_n: Option<u32>,
    pub tries: u32,
    /// The HTTP status behind a busy wait (429).
    pub http: Option<u16>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub requests: u32,
    pub bytes: u64,
    pub busy: u32,
}

struct Session<'a> {
    transport: &'a dyn Transport,
    clock: &'a dyn Clock,
    pace: Pace,
    cancel: &'a AtomicBool,
    last: Option<Duration>,
    new_file: bool,
    /// The back-off try being waited out, for the progress.
    busy_try: Option<u32>,
    counts: Counts,
    /// Month being fetched, for progress.
    at: (usize, usize, i32, u32),
    progress: &'a mut dyn FnMut(&Progress),
}

impl Session<'_> {
    fn cancelled(&self) -> Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(RainError::Cancelled {
                done: self.at.0,
                of: self.at.1,
            });
        }
        Ok(())
    }

    fn report(&mut self, waiting: Option<f64>) {
        let p = Progress {
            done: self.at.0,
            of: self.at.1,
            year: self.at.2,
            month: self.at.3,
            bytes: self.counts.bytes,
            requests: self.counts.requests,
            waiting_secs: waiting,
            try_n: self.busy_try,
            tries: self.pace.retries,
            http: self.busy_try.map(|_| 429),
        };
        (self.progress)(&p);
    }

    /// Sleeps in slices so a cancel is noticed within a fraction of a second.
    fn sleep(&mut self, d: Duration) -> Result<()> {
        if d >= Duration::from_secs(1) {
            self.report(Some(d.as_secs_f64()));
        }
        let end = self.clock.now() + d;
        loop {
            self.cancelled()?;
            let now = self.clock.now();
            if now >= end {
                return Ok(());
            }
            self.clock
                .sleep((end - now).min(Duration::from_millis(250)));
        }
    }

    fn wait_gap(&mut self) -> Result<()> {
        self.cancelled()?;
        let gap = if self.new_file {
            self.pace.file_gap
        } else {
            self.pace.request_gap
        };
        self.new_file = false;
        if let Some(last) = self.last {
            let elapsed = self.clock.now().saturating_sub(last);
            if elapsed < gap {
                self.sleep(gap - elapsed)?;
            }
        }
        Ok(())
    }

    /// One request with the pauses, the back-off after a `429`, and the counting.
    fn call<T>(
        &mut self,
        url: &str,
        mut ask: impl FnMut(&dyn Transport) -> std::result::Result<T, FetchError>,
        size: impl Fn(&T) -> usize,
    ) -> Result<T> {
        let mut tries = 0u32;
        loop {
            self.wait_gap()?;
            let answer = ask(self.transport);
            self.last = Some(self.clock.now());
            self.counts.requests += 1;
            match answer {
                Ok(v) => {
                    self.counts.bytes += size(&v) as u64;
                    return Ok(v);
                }
                Err(FetchError::Busy(retry_after)) => {
                    self.counts.busy += 1;
                    tries += 1;
                    if tries > self.pace.retries {
                        return Err(RainError::Busy(tries));
                    }
                    let own = self
                        .pace
                        .backoff
                        .saturating_mul(1u32 << (tries - 1).min(10))
                        .min(self.pace.backoff_cap);
                    // A server may ask for a day: the wait never passes the cap.
                    let wait = retry_after.map_or(own, |s| {
                        own.max(Duration::from_secs(s)).min(self.pace.backoff_cap)
                    });
                    // Slower from now on.
                    self.pace.file_gap = (self.pace.file_gap * 2).min(self.pace.max_gap);
                    self.pace.request_gap = (self.pace.request_gap * 2).min(self.pace.max_gap);
                    self.busy_try = Some(tries);
                    let slept = self.sleep(wait);
                    self.busy_try = None;
                    slept?;
                }
                Err(FetchError::NotFound) => return Err(RainError::NotFound(url.to_string())),
                Err(FetchError::Other(m)) => return Err(RainError::Network(m)),
            }
        }
    }

    fn range(&mut self, url: &str, range: ByteRange) -> Result<RangeBody> {
        self.call(url, |t| t.get_range(url, range), |b| b.bytes.len())
    }

    fn whole(&mut self, url: &str) -> Result<Vec<u8>> {
        self.call(url, |t| t.get(url), Vec::len)
    }
}

// ---------------------------------------------------------------------------------------------
// Bytes of a file, from memory or from ranges
// ---------------------------------------------------------------------------------------------

trait Bytes {
    fn total(&self) -> u64;
    fn read(&mut self, off: u64, len: u64) -> Result<Vec<u8>>;
}

struct Mem(Vec<u8>);

impl Bytes for Mem {
    fn total(&self) -> u64 {
        self.0.len() as u64
    }
    fn read(&mut self, off: u64, len: u64) -> Result<Vec<u8>> {
        let end = off.checked_add(len).filter(|e| *e <= self.total());
        match end {
            Some(end) => Ok(self.0[off as usize..end as usize].to_vec()),
            None => format_err("the file ends before the bytes the tables point to"),
        }
    }
}

struct Remote<'s, 'a> {
    session: &'s mut Session<'a>,
    url: &'s str,
    total: u64,
}

impl Bytes for Remote<'_, '_> {
    fn total(&self) -> u64 {
        self.total
    }
    fn read(&mut self, off: u64, len: u64) -> Result<Vec<u8>> {
        if off.checked_add(len).is_none_or(|e| e > self.total) {
            return format_err("the file ends before the bytes the tables point to");
        }
        let mut out = Vec::with_capacity(len as usize);
        let mut at = off;
        while at < off + len {
            let n = PIECE.min(off + len - at);
            let body = self
                .session
                .range(self.url, ByteRange::From { start: at, len: n })?;
            if body.bytes.len() as u64 != n {
                return Err(RainError::Network(format!(
                    "asked for {n} bytes at {at}, the server sent {}",
                    body.bytes.len()
                )));
            }
            out.extend_from_slice(&body.bytes);
            at += n;
        }
        Ok(out)
    }
}

/// Bytes already in hand (the first read, or the tail) are served from there.
struct Cached<'b> {
    inner: &'b mut dyn Bytes,
    regions: Vec<(u64, Vec<u8>)>,
}

impl Bytes for Cached<'_> {
    fn total(&self) -> u64 {
        self.inner.total()
    }
    fn read(&mut self, off: u64, len: u64) -> Result<Vec<u8>> {
        for (start, buf) in &self.regions {
            if off >= *start && off + len <= *start + buf.len() as u64 {
                let a = (off - start) as usize;
                return Ok(buf[a..a + len as usize].to_vec());
            }
        }
        self.inner.read(off, len)
    }
}

// ---------------------------------------------------------------------------------------------
// The TIFF tables
// ---------------------------------------------------------------------------------------------

const T_WIDTH: u16 = 256;
const T_HEIGHT: u16 = 257;
const T_BITS: u16 = 258;
const T_COMPRESSION: u16 = 259;
const T_STRIP_OFFSETS: u16 = 273;
const T_SAMPLES: u16 = 277;
const T_ROWS_PER_STRIP: u16 = 278;
const T_STRIP_COUNTS: u16 = 279;
const T_PREDICTOR: u16 = 317;
const T_TILE_WIDTH: u16 = 322;
const T_TILE_LENGTH: u16 = 323;
const T_TILE_OFFSETS: u16 = 324;
const T_TILE_COUNTS: u16 = 325;
const T_SAMPLE_FORMAT: u16 = 339;
const T_PIXEL_SCALE: u16 = 33550;
const T_TIEPOINT: u16 = 33922;
const T_GEO_KEYS: u16 = 34735;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Blocks {
    Strips { rows: u32 },
    Tiles { w: u32, h: u32 },
}

/// What the file says about itself: size, compression, where each strip or tile is, and the
/// georeference. Read from the tables only; no pixel has been fetched.
#[derive(Clone, Debug)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    compression: u16,
    blocks: Blocks,
    offsets: Vec<u64>,
    counts: Vec<u64>,
    /// The cell size in degrees (from the file, not assumed).
    pub scale: (f64, f64),
    /// The coordinates of the top-left corner of the top-left cell.
    pub origin: (f64, f64),
    /// Where the tables sit, to the end of the file (for the next file's single tail request).
    ifd: u64,
}

fn le16(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from(u16::from_le_bytes(
        b.get(o..o + 2)?.try_into().ok()?,
    )))
}
fn le32(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from(u32::from_le_bytes(
        b.get(o..o + 4)?.try_into().ok()?,
    )))
}

fn type_size(t: u64) -> Option<u64> {
    match t {
        1 | 2 | 6 | 7 => Some(1),
        3 | 8 => Some(2),
        4 | 9 | 11 => Some(4),
        5 | 10 | 12 => Some(8),
        _ => None,
    }
}

impl Layout {
    /// Reads the tables of the first directory, starting from the header.
    fn read(src: &mut dyn Bytes) -> Result<Layout> {
        let head = src.read(0, 8.min(src.total()))?;
        if head.len() < 8 || &head[0..2] != b"II" || le16(&head, 2) != Some(42) {
            return format_err(
                "not a classic little-endian TIFF (CHIRPS files are; BigTIFF and big-endian \
                 files are not read)",
            );
        }
        let ifd = le32(&head, 4).unwrap_or(0);
        Self::read_at(src, ifd)
    }

    fn read_at(src: &mut dyn Bytes, ifd: u64) -> Result<Layout> {
        let total = src.total();
        if ifd < 8 || ifd + 2 > total {
            return format_err("the file's first directory is outside the file");
        }
        let count = le16(&src.read(ifd, 2)?, 0).unwrap_or(0);
        if !(5..=200).contains(&count) {
            return format_err("the file's first directory has an implausible size");
        }
        let entries = src.read(ifd + 2, count * 12)?;
        let mut tags: BTreeMap<u16, (u64, u64, [u8; 4])> = BTreeMap::new();
        for e in entries.as_chunks::<12>().0 {
            let tag = le16(e, 0).unwrap_or(0) as u16;
            let value: [u8; 4] = e[8..12].try_into().unwrap_or([0; 4]);
            tags.insert(
                tag,
                (le16(e, 2).unwrap_or(0), le32(e, 4).unwrap_or(0), value),
            );
        }
        let mut raw = |tag: u16| -> Result<Option<Vec<u8>>> {
            let Some(&(typ, n, field)) = tags.get(&tag) else {
                return Ok(None);
            };
            let Some(size) = type_size(typ) else {
                return format_err(format!("tag {tag} has an unknown type"));
            };
            let bytes = n * size;
            if bytes <= 4 {
                return Ok(Some(field[..bytes as usize].to_vec()));
            }
            if bytes > MAX_TABLE {
                return format_err(format!("tag {tag} is implausibly large"));
            }
            let at = u64::from(u32::from_le_bytes(field));
            src.read(at, bytes).map(Some)
        };
        let ints = |b: Vec<u8>, typ: u64| -> Vec<u64> {
            match typ {
                3 => b
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u64::from(u16::from_le_bytes(*c)))
                    .collect(),
                _ => b
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|c| u64::from(u32::from_le_bytes(*c)))
                    .collect(),
            }
        };
        let mut one = |tag: u16, default: Option<u64>| -> Result<u64> {
            let typ = tags.get(&tag).map_or(0, |t| t.0);
            match raw(tag)? {
                Some(b) => ints(b, typ)
                    .first()
                    .copied()
                    .ok_or_else(|| RainError::Format(format!("tag {tag} is empty"))),
                None => {
                    default.ok_or_else(|| RainError::Format(format!("the file has no tag {tag}")))
                }
            }
        };
        let width = one(T_WIDTH, None)? as u32;
        let height = one(T_HEIGHT, None)? as u32;
        if one(T_BITS, Some(1))? != 32 || one(T_SAMPLE_FORMAT, Some(1))? != 3 {
            return format_err("the file's cells are not 32-bit floating point numbers");
        }
        if one(T_SAMPLES, Some(1))? != 1 {
            return format_err("the file has more than one band");
        }
        let compression = one(T_COMPRESSION, Some(1))? as u16;
        if ![1, 5, 8, 32946].contains(&compression) {
            return format_err(format!("compression {compression} is not read"));
        }
        if one(T_PREDICTOR, Some(1))? != 1 {
            return format_err("a predictor is not read (CHIRPS files have none)");
        }
        let tiled = tags.contains_key(&T_TILE_WIDTH);
        let (blocks, off_tag, count_tag) = if tiled {
            (
                Blocks::Tiles {
                    w: one(T_TILE_WIDTH, None)? as u32,
                    h: one(T_TILE_LENGTH, None)? as u32,
                },
                T_TILE_OFFSETS,
                T_TILE_COUNTS,
            )
        } else {
            (
                Blocks::Strips {
                    rows: (one(T_ROWS_PER_STRIP, Some(u64::from(height)))? as u32).min(height),
                },
                T_STRIP_OFFSETS,
                T_STRIP_COUNTS,
            )
        };
        let (o_typ, c_typ) = (
            tags.get(&off_tag).map_or(0, |t| t.0),
            tags.get(&count_tag).map_or(0, |t| t.0),
        );
        let offsets = raw(off_tag)?
            .map(|b| ints(b, o_typ))
            .ok_or_else(|| RainError::Format("the file has no strip or tile offsets".into()))?;
        let counts = raw(count_tag)?
            .map(|b| ints(b, c_typ))
            .ok_or_else(|| RainError::Format("the file has no strip or tile sizes".into()))?;
        let expected = match blocks {
            Blocks::Strips { rows } => height.div_ceil(rows.max(1)) as usize,
            Blocks::Tiles { w, h } => {
                (width.div_ceil(w.max(1)) * height.div_ceil(h.max(1))) as usize
            }
        };
        if offsets.len() != expected || counts.len() != expected || expected == 0 {
            return format_err("the strip or tile tables do not match the image size");
        }
        let doubles = |b: Vec<u8>| -> Vec<f64> {
            b.as_chunks::<8>()
                .0
                .iter()
                .map(|c| f64::from_le_bytes(*c))
                .collect()
        };
        let scale = raw(T_PIXEL_SCALE)?.map(doubles).unwrap_or_default();
        let tie = raw(T_TIEPOINT)?.map(doubles).unwrap_or_default();
        if scale.len() < 2 || tie.len() < 6 {
            return format_err("the file has no georeference");
        }
        let (sx, sy) = (scale[0], scale[1]);
        if !(sx > 0.0 && sy > 0.0) {
            return format_err("the file's cell size is not positive");
        }
        // The EPSG code of a geographic file is key 2048; anything else is not WGS 84 degrees.
        if let Some(keys) = raw(T_GEO_KEYS)? {
            let k: Vec<u64> = keys
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u64::from(u16::from_le_bytes(*c)))
                .collect();
            for entry in k.as_chunks::<4>().0.iter().skip(1) {
                if entry[0] == 2048 && entry[3] != 4326 {
                    return format_err(format!("the file is in EPSG:{}, not EPSG:4326", entry[3]));
                }
                if entry[0] == 1024 && entry[3] != 2 {
                    return format_err("the file is not in a geographic (degrees) system");
                }
            }
        }
        Ok(Layout {
            width,
            height,
            compression,
            blocks,
            offsets,
            counts,
            scale: (sx, sy),
            origin: (tie[3] - tie[0] * sx, tie[4] + tie[1] * sy),
            ifd,
        })
    }

    /// The columns and rows whose cell centers are inside `area`; the cell holding the area's
    /// center if none is. `OutsideCoverage` if the area is not inside the file.
    pub fn window(&self, area: Envelope) -> Result<Window> {
        let (x0, y0) = self.origin;
        let (sx, sy) = self.scale;
        let span = |lo: f64, hi: f64, n: u32| -> Option<(u32, u32)> {
            // Cell i has its center at (i + 0.5); `lo` and `hi` are in cells from the origin.
            let first = (lo - 0.5 - EPS).ceil();
            let last = (hi - 0.5 + EPS).floor();
            let (a, b) = if last >= first {
                (first, last)
            } else {
                let c = ((lo + hi) / 2.0).floor();
                (c, c)
            };
            (a >= 0.0 && b < f64::from(n)).then_some((a as u32, b as u32))
        };
        let cols = span((area.min_x - x0) / sx, (area.max_x - x0) / sx, self.width);
        let rows = span((y0 - area.max_y) / sy, (y0 - area.min_y) / sy, self.height);
        match (cols, rows) {
            (Some((c0, c1)), Some((r0, r1))) => Ok(Window { c0, c1, r0, r1 }),
            _ => Err(RainError::OutsideCoverage(format!(
                "the area is outside this file, which covers {:.2} to {:.2} degrees latitude",
                y0 - f64::from(self.height) * sy,
                y0
            ))),
        }
    }

    fn block_geometry(&self, i: usize) -> (u32, u32, u32, u32, u32) {
        // (first column, first row, columns in the block, rows in the block, decoded row length)
        match self.blocks {
            Blocks::Strips { rows } => {
                let r = i as u32 * rows;
                (0, r, self.width, rows.min(self.height - r), self.width)
            }
            Blocks::Tiles { w, h } => {
                let across = self.width.div_ceil(w);
                let (tx, ty) = (i as u32 % across, i as u32 / across);
                (tx * w, ty * h, w, h, w)
            }
        }
    }

    fn blocks_for(&self, win: Window) -> Vec<usize> {
        match self.blocks {
            Blocks::Strips { rows } => {
                ((win.r0 / rows) as usize..=(win.r1 / rows) as usize).collect()
            }
            Blocks::Tiles { w, h } => {
                let across = self.width.div_ceil(w) as usize;
                let mut out = Vec::new();
                for ty in (win.r0 / h) as usize..=(win.r1 / h) as usize {
                    for tx in (win.c0 / w) as usize..=(win.c1 / w) as usize {
                        out.push(ty * across + tx);
                    }
                }
                out
            }
        }
    }
}

/// A block of cells: first and last column and row, inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub c0: u32,
    pub c1: u32,
    pub r0: u32,
    pub r1: u32,
}

impl Window {
    pub fn cols(&self) -> u32 {
        self.c1 - self.c0 + 1
    }
    pub fn rows(&self) -> u32 {
        self.r1 - self.r0 + 1
    }
}

fn decompress(compression: u16, data: &[u8], expect: usize) -> Result<Vec<u8>> {
    let out = match compression {
        1 => data.to_vec(),
        5 => weezl::decode::Decoder::with_tiff_size_switch(weezl::BitOrder::Msb, 8)
            .decode(data)
            .map_err(|e| RainError::Format(format!("a strip did not decompress: {e}")))?,
        _ => {
            let mut out = Vec::with_capacity(expect);
            flate2::read::ZlibDecoder::new(data)
                .take(expect as u64 + 1)
                .read_to_end(&mut out)
                .map_err(|e| RainError::Format(format!("a strip did not decompress: {e}")))?;
            out
        }
    };
    if out.len() < expect {
        return format_err(format!(
            "a strip decoded to {} bytes, {expect} were expected",
            out.len()
        ));
    }
    Ok(out)
}

/// The cells of a window, row by row from the top, `NaN` where the file has no data.
#[derive(Clone, Debug, PartialEq)]
pub struct Cells {
    pub window: Window,
    pub values: Vec<f32>,
}

impl Cells {
    /// The mean of the cells with data, and how many there are. A cell is "no data" when it is
    /// not a number or is negative (the files use -9999; rain is never below 0).
    pub fn mean(&self) -> (Option<f64>, u32) {
        let (mut sum, mut n) = (0.0f64, 0u32);
        for &v in &self.values {
            if v.is_finite() && v >= 0.0 {
                sum += f64::from(v);
                n += 1;
            }
        }
        (
            if n > 0 {
                Some(sum / f64::from(n))
            } else {
                None
            },
            n,
        )
    }
}

/// Reads the cells of `window` through `src`, fetching only the strips or tiles that hold them,
/// merged into as few runs as possible. `between` is called before each run (cancel check).
fn read_cells(src: &mut dyn Bytes, layout: &Layout, win: Window) -> Result<Cells> {
    let mut wanted: Vec<usize> = layout.blocks_for(win);
    wanted.sort_by_key(|&i| layout.offsets[i]);
    let total = src.total();
    // Merge neighbors into runs: (start, end, [block ids]).
    let mut runs: Vec<(u64, u64, Vec<usize>)> = Vec::new();
    for i in wanted {
        let (a, n) = (layout.offsets[i], layout.counts[i]);
        if n == 0 || a.checked_add(n).is_none_or(|e| e > total) {
            return format_err("a strip points outside the file");
        }
        match runs.last_mut() {
            Some(run) if a <= run.1 + MERGE_GAP => {
                run.1 = run.1.max(a + n);
                run.2.push(i);
            }
            _ => runs.push((a, a + n, vec![i])),
        }
    }
    let (cols, rows) = (win.cols() as usize, win.rows() as usize);
    let mut values = vec![f32::NAN; cols * rows];
    for (start, end, ids) in runs {
        let bytes = src.read(start, end - start)?;
        for i in ids {
            let (a, n) = (layout.offsets[i] - start, layout.counts[i]);
            let (bc, br, bw, bh, stride) = layout.block_geometry(i);
            let expect = bw as usize * bh as usize * 4;
            let data = decompress(
                layout.compression,
                &bytes[a as usize..(a + n) as usize],
                expect,
            )?;
            let (c_from, c_to) = (win.c0.max(bc), win.c1.min(bc + bw - 1));
            let (r_from, r_to) = (win.r0.max(br), win.r1.min(br + bh - 1));
            for r in r_from..=r_to {
                for c in c_from..=c_to {
                    let at = ((r - br) as usize * stride as usize + (c - bc) as usize) * 4;
                    let v =
                        f32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
                    values[(r - win.r0) as usize * cols + (c - win.c0) as usize] =
                        if v.is_finite() && v >= 0.0 {
                            v
                        } else {
                            f32::NAN
                        };
                }
            }
        }
    }
    Ok(Cells {
        window: win,
        values,
    })
}

/// Reads the cells of `area` from a whole file in memory (a downloaded or unwrapped file, or a
/// test fixture): the same reader the ranged route uses.
pub fn read_window(bytes: Vec<u8>, area: Envelope) -> Result<Cells> {
    let mut mem = Mem(bytes);
    let layout = Layout::read(&mut mem)?;
    let win = layout.window(area)?;
    read_cells(&mut mem, &layout, win)
}

/// What the ranged route learned about a version's files, so the next file takes two requests
/// instead of three: where the tables sit counted from the end of the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hint {
    tail_len: Option<u64>,
    shape: Option<(u32, u32)>,
}

fn read_remote(
    session: &mut Session<'_>,
    url: &str,
    area: Envelope,
    hint: &mut Hint,
) -> Result<(Cells, Layout)> {
    session.new_file = true;
    // The quick way: the tables are where the last file's were, counted from the end.
    if let Some(t) = hint.tail_len {
        let body = session.range(url, ByteRange::Tail { len: t + 64 })?;
        let n = body.bytes.len() as u64;
        if let Some(total) = body.total.filter(|total| *total >= t && n >= t) {
            let mut remote = Remote {
                session,
                url,
                total,
            };
            let mut cached = Cached {
                inner: &mut remote,
                regions: vec![(total - n, body.bytes)],
            };
            if let Ok(layout) = Layout::read_at(&mut cached, total - t)
                && Some((layout.width, layout.height)) == hint.shape
            {
                let win = layout.window(area)?;
                let cells = read_cells(&mut cached, &layout, win)?;
                return Ok((cells, layout));
            }
        }
        // The guess was wrong for this file: forget it and read the file's own header.
        hint.tail_len = None;
    }
    let first = session.range(
        url,
        ByteRange::From {
            start: 0,
            len: FIRST_READ,
        },
    )?;
    let total = first.total.ok_or_else(|| {
        RainError::Network("the server did not say how large the file is".to_string())
    })?;
    let mut remote = Remote {
        session,
        url,
        total,
    };
    let mut cached = Cached {
        inner: &mut remote,
        regions: vec![(0, first.bytes)],
    };
    let head = cached.read(0, 8.min(total))?;
    let ifd = le32(&head, 4).unwrap_or(0);
    // Tables near the end of the file: one read of the whole tail serves the tables and
    // the lookups they need.
    if ifd >= FIRST_READ.min(total) && total - ifd <= MAX_TABLE {
        let tail = cached.inner.read(ifd, total - ifd)?;
        cached.regions.push((ifd, tail));
    }
    let layout = Layout::read(&mut cached)?;
    if layout.ifd > total / 2 {
        hint.tail_len = Some(total - layout.ifd);
        hint.shape = Some((layout.width, layout.height));
    }
    let win = layout.window(area)?;
    let cells = read_cells(&mut cached, &layout, win)?;
    Ok((cells, layout))
}

// ---------------------------------------------------------------------------------------------
// The series
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Month {
    pub year: i32,
    pub month: u32,
    /// The area mean, mm; `None` when no cell of the area has data that month, or the file is
    /// not on the server.
    pub mean: Option<f64>,
    /// Cells with data.
    pub valid: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stats {
    pub files: usize,
    pub counts: Counts,
    /// Months with no file on the server (the newest months, usually).
    pub missing_files: usize,
    /// Months taken from a partial file of an earlier fetch.
    pub resumed: usize,
}

#[derive(Clone, Debug)]
pub struct RainSeries {
    pub version: Version,
    pub area: Envelope,
    pub years: (i32, i32),
    /// The cells of the area: columns and rows, the cell size, and the area they cover.
    pub cols: u32,
    pub rows: u32,
    pub cell_degrees: f64,
    pub months: Vec<Month>,
    pub stats: Stats,
}

impl RainSeries {
    /// `date,value` lines: `1990-01,35.020`; `-9999` for a month with no data.
    pub fn csv(&self) -> String {
        let mut out = String::from("date,value\n");
        for m in &self.months {
            out.push_str(&format!(
                "{:04}-{:02},{}\n",
                m.year,
                m.month,
                m.mean
                    .map_or_else(|| "-9999".to_string(), |v| format!("{v:.3}"))
            ));
        }
        out
    }
}

/// The last year the reader accepts (a bound against hostile or mistyped years).
pub const LAST_YEAR: i32 = 2100;

fn months_of(years: (i32, i32)) -> Vec<(i32, u32)> {
    (years.0..=years.1)
        .flat_map(|y| (1..=12u32).map(move |m| (y, m)))
        .collect()
}

fn partial_key(version: Version, area: Envelope, years: (i32, i32)) -> String {
    format!(
        "# chirps {} area {:.6},{:.6},{:.6},{:.6} years {}-{}",
        source(version).release,
        area.min_x,
        area.min_y,
        area.max_x,
        area.max_y,
        years.0,
        years.1
    )
}

/// What a resume file holds: the finished months (mean and cells with data) and the window.
type Partial = (BTreeMap<(i32, u32), (Option<f64>, u32)>, Option<(u32, u32)>);

/// The months an earlier, stopped fetch of the same version, area and years already has.
fn read_partial(path: &Path, key: &str) -> Partial {
    let mut done = BTreeMap::new();
    let mut shape = None;
    let Ok(text) = std::fs::read_to_string(path) else {
        return (done, shape);
    };
    let mut lines = text.lines();
    if lines.next() != Some(key) {
        return (done, shape);
    }
    for line in lines {
        if let Some(rest) = line.strip_prefix("#window ") {
            let mut p = rest.split(',').filter_map(|s| s.parse::<u32>().ok());
            if let (Some(c), Some(r)) = (p.next(), p.next()) {
                shape = Some((c, r));
            }
            continue;
        }
        let mut p = line.split(',');
        let (Some(date), Some(value), Some(valid)) = (p.next(), p.next(), p.next()) else {
            continue; // a line cut short by a crash
        };
        let (Some(y), Some(m)) = (date.get(0..4), date.get(5..7)) else {
            continue;
        };
        if let (Ok(y), Ok(m), Ok(valid)) = (y.parse(), m.parse(), valid.parse::<u32>()) {
            let mean = value.parse::<f64>().ok().filter(|v| *v != MISSING);
            done.insert((y, m), (mean, valid));
        }
    }
    (done, shape)
}

fn io_err(path: &Path, e: std::io::Error) -> RainError {
    RainError::Io {
        path: path.display().to_string(),
        message: e.to_string(),
    }
}

/// Everything a fetch needs to be told.
pub struct Job<'a> {
    pub version: Version,
    /// The area in degrees (west, east, south, north as `min_x`, `max_x`, `min_y`, `max_y`).
    pub area: Envelope,
    /// First and last year, inclusive; both within the version's years.
    pub years: (i32, i32),
    pub pace: Pace,
    /// Where the resume file lives (the model's `data/series`), if resume is wanted.
    pub partial_dir: Option<&'a Path>,
}

/// Fetches the monthly series of one version for the area. Returns when every month is in, with
/// `Cancelled` if `cancel` was set (what was fetched is in the partial file).
pub fn fetch_series(
    transport: &dyn Transport,
    clock: &dyn Clock,
    job: &Job<'_>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&Progress),
) -> Result<RainSeries> {
    let src = source(job.version);
    src.covers(job.area)?;
    if job.years.0 > job.years.1 || job.years.0 < src.first_year || job.years.1 > LAST_YEAR {
        return Err(RainError::OutsideCoverage(format!(
            "{} covers {} to {}; the years asked for are {} to {}",
            src.name, src.first_year, LAST_YEAR, job.years.0, job.years.1
        )));
    }
    let list = months_of(job.years);
    let key = partial_key(job.version, job.area, job.years);
    let partial_path = job.partial_dir.map(|d| d.join(PARTIAL_FILE));
    let (mut done, mut shape) = partial_path
        .as_deref()
        .map_or((BTreeMap::new(), None), |p| read_partial(p, &key));
    let resumed = list.iter().filter(|k| done.contains_key(k)).count();
    let mut partial = match &partial_path {
        Some(p) => {
            if let Some(dir) = p.parent() {
                std::fs::create_dir_all(dir).map_err(|e| io_err(dir, e))?;
            }
            // Rewritten from what was read, so a line cut short by a crash is dropped.
            let mut text = format!("{key}\n");
            if let Some((c, r)) = shape {
                text.push_str(&format!("#window {c},{r}\n"));
            }
            for ((y, m), (mean, valid)) in &done {
                text.push_str(&format!(
                    "{y:04}-{m:02},{},{valid}\n",
                    mean.map_or_else(|| "-9999".to_string(), |v| format!("{v:.6}"))
                ));
            }
            std::fs::write(p, text).map_err(|e| io_err(p, e))?;
            Some(
                std::fs::OpenOptions::new()
                    .append(true)
                    .open(p)
                    .map_err(|e| io_err(p, e))?,
            )
        }
        None => None,
    };
    let mut session = Session {
        transport,
        clock,
        pace: job.pace,
        cancel,
        last: None,
        new_file: true,
        busy_try: None,
        counts: Counts::default(),
        at: (resumed, list.len(), job.years.0, 1),
        progress,
    };
    let mut hint = Hint::default();
    let mut missing = 0usize;
    let mut finished = resumed;
    for &(year, month) in &list {
        if done.contains_key(&(year, month)) {
            continue;
        }
        session.at = (finished, list.len(), year, month);
        session.cancelled()?;
        let url = src.monthly_url(year, month);
        let read = if src.gzip {
            session.new_file = true;
            session
                .whole(&url)
                .and_then(|zipped| unzip(&zipped))
                .and_then(|tif| {
                    let mut mem = Mem(tif);
                    let layout = Layout::read(&mut mem)?;
                    let win = layout.window(job.area)?;
                    read_cells(&mut mem, &layout, win)
                })
        } else {
            read_remote(&mut session, &url, job.area, &mut hint).map(|(c, _)| c)
        };
        let (mean, valid) = match read {
            Ok(cells) => {
                if shape.is_none() {
                    shape = Some((cells.window.cols(), cells.window.rows()));
                    if let Some(f) = partial.as_mut() {
                        use std::io::Write;
                        let _ =
                            writeln!(f, "#window {},{}", cells.window.cols(), cells.window.rows());
                    }
                }
                cells.mean()
            }
            Err(RainError::NotFound(_)) => {
                missing += 1;
                (None, 0)
            }
            Err(e) => return Err(e),
        };
        if let Some(f) = partial.as_mut() {
            use std::io::Write;
            let _ = writeln!(
                f,
                "{year:04}-{month:02},{},{valid}",
                mean.map_or_else(|| "-9999".to_string(), |v| format!("{v:.6}"))
            );
            let _ = f.flush();
        }
        done.insert((year, month), (mean, valid));
        finished += 1;
        session.at = (finished, list.len(), year, month);
        session.report(None);
    }
    let (cols, rows) = shape.ok_or_else(|| {
        RainError::OutsideCoverage("no month of the years asked for is on the server".to_string())
    })?;
    // Months the server did not have are kept as missing, but a run that is mostly missing is a
    // failure (a wrong address or a blocked client), not a series.
    if missing * 2 > list.len() {
        return Err(RainError::Network(format!(
            "{missing} of the {} monthly files were not on the server; the rain was not written",
            list.len()
        )));
    }
    let months = list
        .iter()
        .map(|&(year, month)| {
            let (mean, valid) = done[&(year, month)];
            Month {
                year,
                month,
                mean,
                valid,
            }
        })
        .collect();
    Ok(RainSeries {
        version: job.version,
        area: job.area,
        years: job.years,
        cols,
        rows,
        cell_degrees: CELL,
        months,
        stats: Stats {
            files: list.len() - resumed,
            counts: session.counts,
            missing_files: missing,
            resumed,
        },
    })
}

/// Opens a gzip file (the v2 monthly files) in memory.
fn unzip(zipped: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(zipped)
        .take(MAX_UNZIPPED + 1)
        .read_to_end(&mut out)
        .map_err(|e| RainError::Format(format!("the file is not a gzip file: {e}")))?;
    if out.len() as u64 > MAX_UNZIPPED {
        return format_err("the unwrapped file is larger than a CHIRPS file can be");
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Writing the series and its dictionary
// ---------------------------------------------------------------------------------------------

/// The text of `rain-monthly.dictionary.toml`: the data's source, version, license, credit and
/// the error notes, in the form the models' other data files use. `retrieved` is `YYYY-MM-DD`.
pub fn dictionary_toml(series: &RainSeries, retrieved: &str) -> String {
    let src = source(series.version);
    let first = series.months.first();
    let last = series.months.last();
    let with_data = series.months.iter().filter(|m| m.mean.is_some()).count();
    let mut t = String::new();
    let mut kv = |k: &str, v: String| t.push_str(&format!("{k} = {v}\n"));
    kv(
        "description",
        toml_string(&format!(
            "Monthly rain for the area from {} to {}, the mean of the {} grid cell{} of {} degrees \
             whose centers are inside the area, in millimeters per month. A month with no data is \
             written -9999.",
            first.map_or(String::new(), |m| format!("{:04}-{:02}", m.year, m.month)),
            last.map_or(String::new(), |m| format!("{:04}-{:02}", m.year, m.month)),
            series.cols * series.rows,
            if series.cols * series.rows == 1 {
                ""
            } else {
                "s"
            },
            toml_float(series.cell_degrees)
        )),
    );
    kv("source", toml_string(src.credit));
    kv("citation", toml_string(src.citation));
    kv("source_id", toml_string(src.id));
    kv("version", toml_string(src.release));
    kv("url", toml_string(src.monthly_dir));
    kv("retrieved", toml_string(retrieved));
    kv("format", toml_string("csv"));
    kv("license", toml_string(src.license));
    kv("license_url", toml_string(src.license_url));
    if let Some(note) = src.note {
        kv("note", toml_string(note));
    }
    kv(
        "error_notes",
        toml_string(&format!(
            "A satellite and weather-station blend on a {CELL} degree grid (about 5.5 km), not \
             rain-gauge readings: the area mean of {} cell{} hides the rain at any one place, and \
             small areas see one to four cells. Cells are weighted equally. Individual months \
             can be wrong by tens of percent, more in mountains and where few stations report. \
             The values of CHIRPS v3 are wetter than those of v2 (gauge undercatch correction), \
             so this series was made from version {} only; never splice it with the other \
             version's series. The newest month or two may be missing or preliminary. \
             The source marks cells without data -9999 (ocean, and outside its land mask); the \
             area mean skips them.",
            series.cols * series.rows,
            if series.cols * series.rows == 1 {
                ""
            } else {
                "s"
            },
            src.release
        )),
    );
    kv(
        "nodata",
        toml_string("-9999 (a month with no cell of data)"),
    );
    t.push_str("\n[derived]\n");
    t.push_str("by = \"logos-geo place::chirps\"\n");
    t.push_str(&format!("rows = {}\n", series.months.len()));
    t.push_str(&format!("months_with_data = {with_data}\n"));
    t.push_str(&format!("files = {}\n", series.months.len()));
    t.push_str(&format!("missing_files = {}\n", series.stats.missing_files));
    t.push_str(&format!("requests = {}\n", series.stats.counts.requests));
    t.push_str(&format!(
        "bytes_downloaded = {}\n",
        series.stats.counts.bytes
    ));
    t.push_str("\n[area]\n");
    for (k, v) in [
        ("west", series.area.min_x),
        ("east", series.area.max_x),
        ("south", series.area.min_y),
        ("north", series.area.max_y),
    ] {
        t.push_str(&format!("{k} = {}\n", toml_float(v)));
    }
    t.push_str(&format!(
        "cell_columns = {}\ncell_rows = {}\n",
        series.cols, series.rows
    ));
    for (name, kind, unit, description) in [
        (
            "date",
            "string",
            "",
            "The month, YYYY-MM.".to_string(),
        ),
        (
            "value",
            "number",
            "mm",
            "The month's rain, millimeters, the mean over the area's cells; -9999 where there is no data."
                .to_string(),
        ),
    ] {
        t.push_str("\n[[column]]\n");
        t.push_str(&format!("name = {}\ntype = {}\n", toml_string(name), toml_string(kind)));
        if !unit.is_empty() {
            t.push_str(&format!("unit = {}\n", toml_string(unit)));
        }
        t.push_str(&format!("description = {}\n", toml_string(&description)));
    }
    t
}

/// The paths a written series has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    pub csv: PathBuf,
    pub dictionary: PathBuf,
}

/// Writes `data/series/rain-monthly.csv` and its dictionary under `model_dir`, and removes the
/// resume file.
pub fn write_series(model_dir: &Path, series: &RainSeries, retrieved: &str) -> Result<Written> {
    let dir = model_dir.join(SERIES_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| io_err(&dir, e))?;
    let csv = dir.join(SERIES_FILE);
    let dictionary = dir.join(DICTIONARY_FILE);
    std::fs::write(&csv, series.csv()).map_err(|e| io_err(&csv, e))?;
    std::fs::write(&dictionary, dictionary_toml(series, retrieved))
        .map_err(|e| io_err(&dictionary, e))?;
    let _ = std::fs::remove_file(dir.join(PARTIAL_FILE));
    Ok(Written { csv, dictionary })
}

/// The `ATTRIBUTION.md` line for a version's rain.
pub fn attribution_line(version: Version, retrieved: &str) -> String {
    let src = source(version);
    format!(
        "{} Data accessed {retrieved}. License: {}.",
        src.credit, src.license
    )
}

#[cfg(test)]
mod tests;
