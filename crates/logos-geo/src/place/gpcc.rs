//! GPCC rain for a place: the monthly rain of the area, 1891 to now, from the Global
//! Precipitation Climatology Centre's gauge analysis (version 2025, Deutscher Wetterdienst).
//! A rain source alongside CHIRPS; it reaches back to 1891, where CHIRPS starts in
//! 1981 (see `place::rainsources`).
//!
//! What the provider's open-data server (no account) serves: the files
//! of one grid are gzip-wrapped classic NetCDF (`CDF 002`, no HDF5) on a regular lat/lon grid
//! (1.0 degree: 360 by 180). Each holds many variables (rain, gauges per cell, errors, ...) in
//! record layout, 60 months for the 5-year files; the rain variable is `precip`, float32,
//! `mm/month`, fill value -99999.99, time in `hours since 1951-1-1`. A 1.0 degree 5-year file is
//! about 15 MB packed and 140 MB unpacked. The files are 5 years each for 1891 to 2020, one for
//! 2021 to 2024, then one a month (2025 on). The server accepts byte ranges but a gzip file
//! cannot be read in part, so a file is downloaded whole and unpacked as a stream: only the
//! rain of each month is kept, so memory stays small.
//!
//! At 1.0 degree a small place is one cell about 100 km wide: the series is the rain of the
//! region, not of the place. The series is written in the same form as the CHIRPS series (the
//! model reads one format): `data/series/rain-monthly.csv` and its dictionary.
//!
//! Nothing here opens a connection: the app supplies a [`Transport`], tests supply bytes.

use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use flate2::read::GzDecoder;

use crate::Envelope;
use crate::place::chirps::{
    Clock, Counts, DICTIONARY_FILE, Month, PARTIAL_FILE, Pace, Progress, RainError, Result,
    SERIES_DIR, SERIES_FILE,
};
use crate::place::fetch::{FetchError, Transport, human_bytes};
use crate::wind::transfer::{toml_float, toml_string};

/// The id the page and `want.rain.source` use.
pub const ID: &str = "gpcc";
/// The id recorded in the model's driver table.
pub const SOURCE_ID: &str = "src:dwd:gpcc-monthly@2025";
pub const NAME: &str = "GPCC Precipitation Analysis Monthly, version 2025";
pub const FIRST_YEAR: i32 = 1891;
pub const HOST: &str = "opendata.dwd.de (Deutscher Wetterdienst; no account)";
pub const DIR: &str = "https://opendata.dwd.de/climate_environment/GPCC/GPCC_Precipitation_Analysis_Monthly/Version_2025/";
pub const LICENSE: &str = "DWD's legal notice (the Terms of Use linked from the GPCC page, read \
2026-11-24) says the DWD's open spatial data may be re-used under CC BY 4.0 if the source is \
acknowledged. The GPCC page itself states no license, only to quote the citation; that this \
dataset falls under that wording is to verify";
pub const LICENSE_URL: &str = "https://www.dwd.de/EN/service/legal_notice/legal_notice.html";
/// As the provider's download page gives it (for the 1.0 degree files), then its credit line.
pub const CITATION: &str = "Ziese, Markus (2025): GPCC Precipitation Analysis Monthly Version \
2025 at DOI: 10.5676/DWD_GPCC/MONTHLY_V2025_100. Global Precipitation Climatology Centre (GPCC, \
http://gpcc.dwd.de/) at Deutscher Wetterdienst.";
pub const CREDIT: &str = "Rainfall: GPCC Precipitation Analysis Monthly Version 2025, Global \
Precipitation Climatology Centre at Deutscher Wetterdienst. Ziese, Markus (2025), DOI: \
10.5676/DWD_GPCC/MONTHLY_V2025_100.";
/// The newest year a request is accepted for.
pub const LAST_YEAR: i32 = 2100;
/// The most a downloaded file may weigh.
const MAX_FILE: usize = 400 * 1024 * 1024;
/// How much of the unpacked start is read to find the header.
const HEAD: usize = 64 * 1024;
/// The pause between two requests to the provider.
const GAP: Duration = Duration::from_secs(2);

/// The grid of the files. Only [`Grid::Deg1`] is offered by the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grid {
    Deg1,
    Deg05,
    Deg025,
}

impl Grid {
    fn dir(self) -> &'static str {
        match self {
            Grid::Deg1 => "100_degree",
            Grid::Deg05 => "050_degree",
            Grid::Deg025 => "025_degree",
        }
    }
    fn suffix(self) -> &'static str {
        match self {
            Grid::Deg1 => "100",
            Grid::Deg05 => "050",
            Grid::Deg025 => "025",
        }
    }
    /// The size of one 5-year file as served: 1.0 degree measured on the 1951 to 1955 file,
    /// the others from the provider's folder listing (1891 to 1895).
    pub fn chunk_bytes(self) -> u64 {
        match self {
            Grid::Deg1 => 15_243_490,
            Grid::Deg05 => 49_113_279,
            Grid::Deg025 => 189_997_370,
        }
    }
}

/// One file of the archive and the months it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chunk {
    /// `1951_1955`, `2021_2024` or `2025_03`.
    pub name: String,
    pub first: (i32, u32),
    pub last: (i32, u32),
}

impl Chunk {
    pub fn url(&self, grid: Grid) -> String {
        format!(
            "{DIR}{}/gpcc_precipitation_analysis_monthly_{}_v2025_{}.nc.gz",
            grid.dir(),
            self.name,
            grid.suffix()
        )
    }
    fn holds(&self, y: i32, m: u32) -> bool {
        (y, m) >= self.first && (y, m) <= self.last
    }
}

/// The files that hold `years`, in order.
pub fn chunks_for(years: (i32, i32)) -> Vec<Chunk> {
    let mut out: Vec<Chunk> = Vec::new();
    for y in years.0.max(FIRST_YEAR)..=years.1.min(LAST_YEAR) {
        if y <= 2020 {
            let a = FIRST_YEAR + (y - FIRST_YEAR) / 5 * 5;
            if !matches!(out.last(), Some(c) if c.first.0 == a) {
                out.push(Chunk {
                    name: format!("{a}_{}", a + 4),
                    first: (a, 1),
                    last: (a + 4, 12),
                });
            }
        } else if y <= 2024 {
            if !matches!(out.last(), Some(c) if c.name == "2021_2024") {
                out.push(Chunk {
                    name: "2021_2024".into(),
                    first: (2021, 1),
                    last: (2024, 12),
                });
            }
        } else {
            for m in 1..=12 {
                out.push(Chunk {
                    name: format!("{y}_{m:02}"),
                    first: (y, m),
                    last: (y, m),
                });
            }
        }
    }
    out
}

/// What a fetch will cost, said before it starts.
#[derive(Clone, Debug, PartialEq)]
pub struct Estimate {
    pub files: usize,
    pub bytes_low: u64,
    pub bytes_high: u64,
    pub seconds: u64,
}

impl Estimate {
    /// "91 MB to 107 MB in 6 whole files".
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
        format!(
            "{size} in {} whole file{} (the rain of the whole world is downloaded, and the area is read from it)",
            self.files,
            if self.files == 1 { "" } else { "s" }
        )
    }
}

/// What `years` cost. Monthly files (2025 on) are a fifth of a 5-year file or less; counted at
/// their share, so this is an estimate.
pub fn estimate(grid: Grid, years: (i32, i32)) -> Estimate {
    let chunks = chunks_for(years);
    let mut low = 0u64;
    let mut high = 0u64;
    for c in &chunks {
        let months = u64::from(
            ((c.last.0 - c.first.0) * 12 + c.last.1 as i32 - c.first.1 as i32 + 1).unsigned_abs(),
        );
        let share = grid.chunk_bytes() * months / 60;
        low += share * 9 / 10;
        high += share * 11 / 10;
    }
    Estimate {
        files: chunks.len(),
        bytes_low: low,
        bytes_high: high,
        seconds: chunks.len() as u64 * (GAP.as_secs() + 10),
    }
}

// ---------------------------------------------------------------------------------------------
// Reading a classic NetCDF file as a stream
// ---------------------------------------------------------------------------------------------

fn format_err<T>(m: impl Into<String>) -> Result<T> {
    Err(RainError::Format(m.into()))
}

struct Cursor<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Cursor<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.p.checked_add(n).filter(|e| *e <= self.b.len());
        let Some(end) = end else {
            return format_err("the file's header is cut short");
        };
        let s = &self.b[self.p..end];
        self.p = end;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(self.bytes(4)?.try_into().unwrap()))
    }
    fn offset(&mut self, wide: bool) -> Result<u64> {
        if wide {
            Ok(u64::from_be_bytes(self.bytes(8)?.try_into().unwrap()))
        } else {
            Ok(u64::from(self.u32()?))
        }
    }
    fn name(&mut self) -> Result<String> {
        let n = self.u32()? as usize;
        let s = String::from_utf8_lossy(self.bytes(n)?).into_owned();
        self.p += (4 - n % 4) % 4;
        Ok(s)
    }
}

#[derive(Debug)]
struct Var {
    name: String,
    dims: Vec<usize>,
    kind: u32,
    begin: u64,
    units: Option<String>,
    fill: Option<f64>,
}

#[derive(Debug)]
struct Header {
    numrecs: u64,
    dims: Vec<(String, u64)>,
    vars: Vec<Var>,
}

fn type_size(t: u32) -> Result<usize> {
    Ok(match t {
        1 | 2 => 1,
        3 => 2,
        4 | 5 => 4,
        6 => 8,
        _ => return format_err("the file has a variable of a type that is not NetCDF's"),
    })
}

fn number(kind: u32, b: &[u8]) -> Option<f64> {
    Some(match kind {
        3 => f64::from(i16::from_be_bytes(b.get(..2)?.try_into().ok()?)),
        4 => f64::from(i32::from_be_bytes(b.get(..4)?.try_into().ok()?)),
        5 => f64::from(f32::from_be_bytes(b.get(..4)?.try_into().ok()?)),
        6 => f64::from_be_bytes(b.get(..8)?.try_into().ok()?),
        _ => return None,
    })
}

fn read_attrs(c: &mut Cursor<'_>) -> Result<Vec<(String, u32, Vec<u8>)>> {
    let tag = c.u32()?;
    let n = c.u32()?;
    if tag == 0 {
        return Ok(Vec::new());
    }
    if tag != 12 {
        return format_err("the file's attribute list is not NetCDF's");
    }
    let mut out = Vec::new();
    for _ in 0..n.min(10_000) {
        let name = c.name()?;
        let kind = c.u32()?;
        let count = c.u32()? as usize;
        let size = type_size(kind)?.saturating_mul(count);
        let raw = c.bytes(size)?.to_vec();
        c.p += (4 - size % 4) % 4;
        out.push((name, kind, raw));
    }
    Ok(out)
}

fn parse_header(b: &[u8]) -> Result<Header> {
    if b.len() < 8 || &b[..3] != b"CDF" || !matches!(b[3], 1 | 2) {
        return format_err(
            "the file is not classic NetCDF (the GPCC files are); has the provider changed its format?",
        );
    }
    let wide = b[3] == 2;
    let mut c = Cursor { b, p: 4 };
    let numrecs = c.u32()?;
    if numrecs == u32::MAX {
        return format_err("the file's record count is not set");
    }
    let tag = c.u32()?;
    let nd = c.u32()?;
    let mut dims = Vec::new();
    if tag == 10 {
        for _ in 0..nd.min(1000) {
            let name = c.name()?;
            let len = c.u32()?;
            dims.push((name, u64::from(len)));
        }
    }
    read_attrs(&mut c)?;
    let tag = c.u32()?;
    let nv = c.u32()?;
    let mut vars = Vec::new();
    if tag == 11 {
        for _ in 0..nv.min(1000) {
            let name = c.name()?;
            let nd = c.u32()? as usize;
            let mut ids = Vec::new();
            for _ in 0..nd.min(16) {
                let id = c.u32()? as usize;
                if id >= dims.len() {
                    return format_err("a variable names a dimension the file does not have");
                }
                ids.push(id);
            }
            let attrs = read_attrs(&mut c)?;
            let kind = c.u32()?;
            let _vsize = c.offset(false)?;
            let begin = c.offset(wide)?;
            let units = attrs.iter().find(|a| a.0 == "units" && a.1 == 2).map(|a| {
                String::from_utf8_lossy(&a.2)
                    .trim_end_matches('\0')
                    .to_string()
            });
            let fill = attrs
                .iter()
                .find(|a| a.0 == "_FillValue" || a.0 == "missing_value")
                .and_then(|a| number(a.1, &a.2));
            vars.push(Var {
                name,
                dims: ids,
                kind,
                begin,
                units,
                fill,
            });
        }
    }
    Ok(Header {
        numrecs: u64::from(numrecs),
        dims,
        vars,
    })
}

/// A reader that moves forward only: bytes at increasing offsets of the unpacked file.
struct Seq<R: Read> {
    r: R,
    head: Vec<u8>,
    pos: u64,
}

impl<R: Read> Seq<R> {
    fn new(mut r: R) -> Result<Seq<R>> {
        let mut head = Vec::new();
        (&mut r)
            .take(HEAD as u64)
            .read_to_end(&mut head)
            .map_err(|e| RainError::Format(format!("the file cannot be unpacked: {e}")))?;
        let pos = head.len() as u64;
        Ok(Seq { r, head, pos })
    }

    fn take(&mut self, at: u64, len: u64) -> Result<Vec<u8>> {
        let end = at + len;
        let hl = self.head.len() as u64;
        let mut out = Vec::with_capacity(len as usize);
        let mut cur = at;
        if cur < hl {
            let e = end.min(hl);
            out.extend_from_slice(&self.head[cur as usize..e as usize]);
            cur = e;
        }
        if cur < end {
            if cur < self.pos {
                return format_err("the file's variables are not in the order the reader expects");
            }
            let skip = cur - self.pos;
            let copied = std::io::copy(&mut (&mut self.r).take(skip), &mut std::io::sink())
                .map_err(|e| RainError::Format(format!("the file cannot be unpacked: {e}")))?;
            if copied != skip {
                return format_err("the file ends before its data do");
            }
            let before = out.len();
            out.resize(before + (end - cur) as usize, 0);
            self.r
                .read_exact(&mut out[before..])
                .map_err(|_| RainError::Format("the file ends before its data do".into()))?;
            self.pos = end;
        }
        Ok(out)
    }
}

fn doubles(kind: u32, raw: &[u8]) -> Vec<f64> {
    let s = type_size(kind).unwrap_or(8);
    raw.chunks_exact(s)
        .filter_map(|c| number(kind, c))
        .collect()
}

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((y + i64::from(m <= 2)) as i32, m, d)
}

fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(y) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = i64::from((m + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// "hours since 1951-1-1 00:00:00" -> (seconds per unit, the day number of the origin).
fn time_origin(units: &str) -> Result<(i64, i64)> {
    let mut w = units.split_whitespace();
    let per = match w.next() {
        Some("hours") => 3600,
        Some("days") => 86_400,
        _ => return format_err("the file's time is not in hours or days since a date"),
    };
    if w.next() != Some("since") {
        return format_err("the file's time units are not 'since' a date");
    }
    let date = w.next().unwrap_or("");
    let mut p = date.split('-').map(|x| x.parse::<i32>().ok());
    let (Some(Some(y)), Some(Some(m)), Some(Some(d))) = (p.next(), p.next(), p.next()) else {
        return format_err("the file's time origin is not a date");
    };
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return format_err("the file's time origin is not a date");
    }
    Ok((per, days_from_civil(y, m as u32, d as u32)))
}

/// The cells of the area on the file's grid.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// `(row, col)` indices into the lat and lon arrays.
    pub cells: Vec<(usize, usize)>,
    pub cols: u32,
    pub rows: u32,
    pub cell_degrees: f64,
}

fn window(lat: &[f64], lon: &[f64], area: Envelope) -> Result<Window> {
    if lat.is_empty() || lon.is_empty() {
        return format_err("the file has no grid");
    }
    // Longitudes may run 0 to 360.
    let lon: Vec<f64> = lon
        .iter()
        .map(|x| if *x > 180.0 { x - 360.0 } else { *x })
        .collect();
    let rows: Vec<usize> = (0..lat.len())
        .filter(|&i| lat[i] >= area.min_y && lat[i] <= area.max_y)
        .collect();
    let cols: Vec<usize> = (0..lon.len())
        .filter(|&j| lon[j] >= area.min_x && lon[j] <= area.max_x)
        .collect();
    let cell = if lon.len() > 1 {
        (lon[1] - lon[0]).abs()
    } else {
        1.0
    };
    let (rows, cols) = if rows.is_empty() || cols.is_empty() {
        // The area is smaller than a cell: the one cell that holds its center.
        let cy = (area.min_y + area.max_y) / 2.0;
        let cx = (area.min_x + area.max_x) / 2.0;
        let near = |v: &[f64], x: f64| {
            (0..v.len())
                .min_by(|&a, &b| (v[a] - x).abs().total_cmp(&(v[b] - x).abs()))
                .unwrap_or(0)
        };
        (vec![near(lat, cy)], vec![near(&lon, cx)])
    } else {
        (rows, cols)
    };
    let mut cells = Vec::new();
    for &r in &rows {
        for &c in &cols {
            cells.push((r, c));
        }
    }
    Ok(Window {
        cols: cols.len() as u32,
        rows: rows.len() as u32,
        cells,
        cell_degrees: cell,
    })
}

/// One month read from a file.
#[derive(Clone, Debug, PartialEq)]
pub struct FileMonth {
    pub year: i32,
    pub month: u32,
    pub mean: Option<f64>,
    pub valid: u32,
}

/// What one file gave for the area.
#[derive(Clone, Debug, PartialEq)]
pub struct FileRead {
    pub window: Window,
    pub months: Vec<FileMonth>,
}

/// Reads the area's rain from one gzip-wrapped file, a month at a time.
pub fn read_file(gz: &[u8], area: Envelope) -> Result<FileRead> {
    let mut seq = Seq::new(GzDecoder::new(gz))?;
    let h = parse_header(&seq.head)?;
    let var = |n: &str| h.vars.iter().find(|v| v.name == n);
    let (Some(lat), Some(lon), Some(time), Some(rain)) =
        (var("lat"), var("lon"), var("time"), var("precip"))
    else {
        return format_err(
            "the file lacks lat, lon, time or precip: has the provider changed its format?",
        );
    };
    let size = |v: &Var| -> Result<usize> {
        v.dims
            .first()
            .map(|d| h.dims[*d].1 as usize)
            .ok_or_else(|| RainError::Format(format!("{} has no size", v.name)))
    };
    let (nlat, nlon) = (size(lat)?, size(lon)?);
    if nlat == 0 || nlon == 0 || nlat > 20_000 || nlon > 20_000 {
        return format_err("the file's grid is not a sensible size");
    }
    // precip is (time, lat, lon), time the record dimension (size 0 in the dimension list).
    let ok = rain.kind == 5
        && rain.dims.len() == 3
        && h.dims[rain.dims[0]].1 == 0
        && h.dims[rain.dims[1]].1 as usize == nlat
        && h.dims[rain.dims[2]].1 as usize == nlon;
    if !ok {
        return format_err(
            "precip is not float32 by time, lat and lon: has the provider changed its format?",
        );
    }
    let units = rain.units.as_deref().unwrap_or("");
    if !units.starts_with("mm/month") {
        return format_err(format!(
            "the file's rain is in '{units}', not mm/month: has the provider changed its units?"
        ));
    }
    let width = |v: &Var| type_size(v.kind).map(|s| s as u64);
    let rec_vars: Vec<&Var> = h
        .vars
        .iter()
        .filter(|v| v.dims.first().is_some_and(|d| h.dims[*d].1 == 0))
        .collect();
    let rec_size: u64 = {
        let mut t = 0u64;
        for v in &rec_vars {
            let cells: u64 = v.dims[1..].iter().map(|d| h.dims[*d].1).product();
            t += (cells * width(v)?).div_ceil(4) * 4;
        }
        t
    };
    if rec_size == 0 || h.numrecs > 12_000 {
        return format_err("the file's records are not what the reader expects");
    }
    let la = doubles(lat.kind, &seq.take(lat.begin, nlat as u64 * width(lat)?)?);
    let lo = doubles(lon.kind, &seq.take(lon.begin, nlon as u64 * width(lon)?)?);
    if la.len() != nlat || lo.len() != nlon {
        return format_err("the file's grid cannot be read");
    }
    let win = window(&la, &lo, area)?;
    let (per, origin) = time_origin(time.units.as_deref().unwrap_or(""))?;
    let fill = rain.fill.unwrap_or(-99_999.99);
    let mut months = Vec::new();
    for r in 0..h.numrecs {
        let t = seq.take(time.begin + r * rec_size, width(time)?)?;
        let tv = doubles(time.kind, &t).first().copied().unwrap_or(f64::NAN);
        if !tv.is_finite() {
            return format_err("the file's time cannot be read");
        }
        let day = origin + (tv * per as f64 / 86_400.0).round() as i64;
        let (year, month, _) = civil_from_days(day);
        let slab = seq.take(rain.begin + r * rec_size, (nlat * nlon * 4) as u64)?;
        let (mut sum, mut valid) = (0.0, 0u32);
        for &(i, j) in &win.cells {
            let o = (i * nlon + j) * 4;
            let v = f64::from(f32::from_be_bytes(slab[o..o + 4].try_into().unwrap()));
            if v.is_finite() && (v - fill).abs() > 1.0 && v > -1000.0 {
                sum += v;
                valid += 1;
            }
        }
        months.push(FileMonth {
            year,
            month,
            mean: (valid > 0).then(|| sum / f64::from(valid)),
            valid,
        });
    }
    Ok(FileRead {
        window: win,
        months,
    })
}

// ---------------------------------------------------------------------------------------------
// The series
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Series {
    pub grid: Grid,
    pub area: Envelope,
    pub years: (i32, i32),
    pub cols: u32,
    pub rows: u32,
    pub cell_degrees: f64,
    pub months: Vec<Month>,
    pub files: usize,
    /// Files the server did not have (the newest months).
    pub missing_files: usize,
    pub counts: Counts,
}

impl Series {
    /// `date,value` lines, as the CHIRPS series writes them.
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

pub struct Job {
    /// Where finished files are kept, so that a second press (or another model) does not
    /// download them again. Only files that hold complete years (to 2024) are kept: the monthly
    /// files of 2025 on may be revised. `None` for no cache.
    pub cache_dir: Option<std::path::PathBuf>,
    pub grid: Grid,
    pub area: Envelope,
    /// First and last year, inclusive; the first not before 1891.
    pub years: (i32, i32),
    pub pace: Pace,
}

/// Fetches the monthly series for the area. A stopped fetch starts over (the files are small
/// enough that resuming is not worth the bookkeeping).
pub fn fetch_series(
    transport: &dyn Transport,
    clock: &dyn Clock,
    job: &Job,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&Progress),
) -> Result<Series> {
    if job.years.0 > job.years.1 || job.years.0 < FIRST_YEAR || job.years.1 > LAST_YEAR {
        return Err(RainError::OutsideCoverage(format!(
            "GPCC covers {FIRST_YEAR} to the present; the years asked for are {} to {}",
            job.years.0, job.years.1
        )));
    }
    let chunks = chunks_for(job.years);
    let total = ((job.years.1 - job.years.0 + 1) * 12) as usize;
    let mut counts = Counts::default();
    let mut got: std::collections::BTreeMap<(i32, u32), (Option<f64>, u32)> = Default::default();
    let mut shape: Option<Window> = None;
    let mut missing_files = 0usize;
    let mut done = 0usize;
    for (n, chunk) in chunks.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(RainError::Cancelled { done, of: total });
        }
        let url = chunk.url(job.grid);
        let cache_path = job
            .cache_dir
            .as_ref()
            .filter(|_| chunk.last.0 <= 2024)
            .map(|d| d.join(format!("{}-{}.nc.gz", job.grid.dir(), chunk.name)));
        let cached = cache_path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .filter(|b| !b.is_empty());
        let from_cache = cached.is_some();
        // Politeness: a pause before every request to the provider, none before a file we hold.
        if n > 0 && !from_cache {
            clock.sleep(GAP);
        }
        let mut tries = 0u32;
        let bytes = if let Some(b) = cached {
            Some(b)
        } else {
            loop {
                counts.requests += 1;
                match transport.get(&url) {
                    Ok(b) => break Some(b),
                    Err(FetchError::NotFound) => break None,
                    Err(FetchError::Busy(after)) => {
                        counts.busy += 1;
                        tries += 1;
                        if tries > job.pace.retries {
                            return Err(RainError::Busy(tries - 1));
                        }
                        let wait = after.map_or_else(
                            || {
                                job.pace
                                    .backoff
                                    .saturating_mul(1 << (tries - 1).min(8))
                                    .min(job.pace.backoff_cap)
                            },
                            Duration::from_secs,
                        );
                        progress(&Progress {
                            done,
                            of: total,
                            year: chunk.first.0,
                            month: chunk.first.1,
                            bytes: counts.bytes,
                            requests: counts.requests,
                            waiting_secs: Some(wait.as_secs_f64()),
                            try_n: Some(tries),
                            tries: job.pace.retries,
                            http: Some(429),
                        });
                        clock.sleep(wait);
                        if cancel.load(Ordering::Relaxed) {
                            return Err(RainError::Cancelled { done, of: total });
                        }
                    }
                    Err(FetchError::Other(m)) => return Err(RainError::Network(m)),
                }
            }
        };
        match bytes {
            None => missing_files += 1,
            Some(b) => {
                if b.len() > MAX_FILE {
                    return format_err(format!("{url} is larger than {} MB", MAX_FILE >> 20));
                }
                if !from_cache {
                    counts.bytes += b.len() as u64;
                }
                let read = read_file(&b, job.area)?;
                if let (false, Some(p)) = (from_cache, cache_path.as_ref()) {
                    // Kept only once it has been read whole; written aside and renamed, so a
                    // stopped fetch never leaves half a file under the real name.
                    if let Some(dir) = p.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let part = p.with_extension("part");
                    if std::fs::write(&part, &b).is_ok() {
                        let _ = std::fs::rename(&part, p);
                    }
                }
                shape.get_or_insert(read.window);
                for m in read.months {
                    if chunk.holds(m.year, m.month) {
                        got.insert((m.year, m.month), (m.mean, m.valid));
                    }
                }
            }
        }
        done = ((chunk.last.0 - job.years.0) * 12 + chunk.last.1 as i32).clamp(0, total as i32)
            as usize;
        progress(&Progress {
            done,
            of: total,
            year: chunk.last.0,
            month: chunk.last.1,
            bytes: counts.bytes,
            requests: counts.requests,
            waiting_secs: None,
            try_n: None,
            tries: job.pace.retries,
            http: None,
        });
    }
    let Some(shape) = shape else {
        return Err(RainError::NotFound(format!(
            "GPCC has no file for {} to {}",
            job.years.0, job.years.1
        )));
    };
    let mut months = Vec::new();
    for y in job.years.0..=job.years.1 {
        for m in 1..=12u32 {
            let (mean, valid) = got.get(&(y, m)).copied().unwrap_or((None, 0));
            months.push(Month {
                year: y,
                month: m,
                mean,
                valid,
            });
        }
    }
    Ok(Series {
        grid: job.grid,
        area: job.area,
        years: job.years,
        cols: shape.cols,
        rows: shape.rows,
        cell_degrees: shape.cell_degrees,
        months,
        files: chunks.len(),
        missing_files,
        counts,
    })
}

// ---------------------------------------------------------------------------------------------
// Writing the series and its dictionary
// ---------------------------------------------------------------------------------------------

/// The text of `rain-monthly.dictionary.toml`, in the form the CHIRPS series uses.
pub fn dictionary_toml(series: &Series, retrieved: &str) -> String {
    let first = series.months.first();
    let last = series.months.last();
    let with_data = series.months.iter().filter(|m| m.mean.is_some()).count();
    let cells = series.cols * series.rows;
    let mut t = String::new();
    let mut kv = |k: &str, v: String| t.push_str(&format!("{k} = {v}\n"));
    kv(
        "description",
        toml_string(&format!(
            "Monthly rain for the area from {} to {}, the mean of the {cells} grid cell{} of {} \
             degrees whose centers are inside the area (the one cell that holds the area, when it \
             is smaller than a cell), in millimeters per month. A month with no data is written \
             -9999.",
            first.map_or(String::new(), |m| format!("{:04}-{:02}", m.year, m.month)),
            last.map_or(String::new(), |m| format!("{:04}-{:02}", m.year, m.month)),
            if cells == 1 { "" } else { "s" },
            toml_float(series.cell_degrees)
        )),
    );
    kv("source", toml_string(CREDIT));
    kv("citation", toml_string(CITATION));
    kv("source_id", toml_string(SOURCE_ID));
    kv("version", toml_string("2025"));
    kv("url", toml_string(DIR));
    kv("retrieved", toml_string(retrieved));
    kv("format", toml_string("csv"));
    kv("license", toml_string(LICENSE));
    kv("license_url", toml_string(LICENSE_URL));
    kv(
        "error_notes",
        toml_string(&format!(
            "A gridded analysis of rain-gauge readings on a {} degree grid (about {} km at the \
             equator), land only: the value is the rain of the whole cell, a region and not the \
             place. Few stations reported before about 1900, so the early years are less certain; \
             where no gauge is near a cell the analysis is a smooth guess. Months differ from \
             CHIRPS (satellite and station blend) and the two are never spliced into one series. \
             The newest month or two may be missing.",
            toml_float(series.cell_degrees),
            (series.cell_degrees * 111.0).round()
        )),
    );
    kv(
        "nodata",
        toml_string("-9999 (a month with no cell of data)"),
    );
    t.push_str("\n[derived]\n");
    t.push_str("by = \"logos-geo place::gpcc\"\n");
    t.push_str(&format!("rows = {}\n", series.months.len()));
    t.push_str(&format!("months_with_data = {with_data}\n"));
    t.push_str(&format!("files = {}\n", series.files));
    t.push_str(&format!("missing_files = {}\n", series.missing_files));
    t.push_str(&format!("requests = {}\n", series.counts.requests));
    t.push_str(&format!("bytes_downloaded = {}\n", series.counts.bytes));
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
        ("date", "string", "", "The month, YYYY-MM."),
        (
            "value",
            "number",
            "mm",
            "The month's rain, millimeters, the mean over the area's cells; -9999 where there is no data.",
        ),
    ] {
        t.push_str("\n[[column]]\n");
        t.push_str(&format!(
            "name = {}\ntype = {}\n",
            toml_string(name),
            toml_string(kind)
        ));
        if !unit.is_empty() {
            t.push_str(&format!("unit = {}\n", toml_string(unit)));
        }
        t.push_str(&format!("description = {}\n", toml_string(description)));
    }
    t
}

/// Writes `data/series/rain-monthly.csv` and its dictionary under `model_dir` (the same files
/// and names as CHIRPS), and removes the CHIRPS resume file if there is one.
pub fn write_series(model_dir: &Path, series: &Series, retrieved: &str) -> Result<()> {
    let io = |p: &Path, e: std::io::Error| RainError::Io {
        path: p.display().to_string(),
        message: e.to_string(),
    };
    let dir = model_dir.join(SERIES_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| io(&dir, e))?;
    let csv = dir.join(SERIES_FILE);
    let dict = dir.join(DICTIONARY_FILE);
    std::fs::write(&csv, series.csv()).map_err(|e| io(&csv, e))?;
    std::fs::write(&dict, dictionary_toml(series, retrieved)).map_err(|e| io(&dict, e))?;
    let _ = std::fs::remove_file(dir.join(PARTIAL_FILE));
    Ok(())
}

/// The `ATTRIBUTION.md` line for the rain.
pub fn attribution_line(retrieved: &str) -> String {
    format!("{CREDIT} Data accessed {retrieved}. License: {LICENSE}.")
}

#[cfg(test)]
mod tests;
