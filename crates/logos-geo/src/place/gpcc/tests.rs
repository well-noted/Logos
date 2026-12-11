//! No network: a small classic NetCDF file is built in memory, in the layout of the real GPCC
//! files (record variables, `precip` float32 mm/month, fill -99999.99, hours since 1951-1-1).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::Write;

use flate2::Compression;
use flate2::write::GzEncoder;

use super::*;

const NLON: usize = 100;
const NLAT: usize = 200;
const FILL: f32 = -99_999.99;

fn pad(b: &mut Vec<u8>) {
    while !b.len().is_multiple_of(4) {
        b.push(0);
    }
}
fn put_name(b: &mut Vec<u8>, s: &str) {
    b.extend((s.len() as u32).to_be_bytes());
    b.extend(s.as_bytes());
    pad(b);
}
fn text_attr(name: &str, v: &str) -> Vec<u8> {
    let mut b = Vec::new();
    put_name(&mut b, name);
    b.extend(2u32.to_be_bytes());
    b.extend((v.len() as u32).to_be_bytes());
    b.extend(v.as_bytes());
    pad(&mut b);
    b
}
fn float_attr(name: &str, v: f32) -> Vec<u8> {
    let mut b = Vec::new();
    put_name(&mut b, name);
    b.extend(5u32.to_be_bytes());
    b.extend(1u32.to_be_bytes());
    b.extend(v.to_be_bytes());
    b
}
fn attrs(items: Vec<Vec<u8>>) -> Vec<u8> {
    let mut b = Vec::new();
    if items.is_empty() {
        b.extend([0u8; 8]);
    } else {
        b.extend(12u32.to_be_bytes());
        b.extend((items.len() as u32).to_be_bytes());
        for i in items {
            b.extend(i);
        }
    }
    b
}

fn lons() -> Vec<f64> {
    (0..NLON).map(|j| j as f64 - 49.5).collect()
}
fn lats() -> Vec<f64> {
    (0..NLAT).map(|i| i as f64 * 0.5 - 49.75).collect()
}

/// The value of cell (row i, col j) in month k, unless it is a fill cell.
fn value(i: usize, j: usize, k: usize) -> f32 {
    if (i, j) == (110, 50) {
        return FILL;
    }
    (i * 10 + j) as f32 + k as f32 * 0.25
}

/// A classic NetCDF file of `n` months from `year`-01, `wide` for the 64-bit offset format.
fn netcdf(wide: bool, year: i32, n: usize, units: &str) -> Vec<u8> {
    let header = |begins: [u64; 5]| -> Vec<u8> {
        let mut b = Vec::new();
        b.extend(if wide { *b"CDF\x02" } else { *b"CDF\x01" });
        b.extend((n as u32).to_be_bytes());
        b.extend(10u32.to_be_bytes());
        b.extend(3u32.to_be_bytes());
        for (name, len) in [("time", 0u32), ("lon", NLON as u32), ("lat", NLAT as u32)] {
            put_name(&mut b, name);
            b.extend(len.to_be_bytes());
        }
        b.extend(attrs(vec![text_attr("title", "GPCC test, 1.0 degree")]));
        b.extend(11u32.to_be_bytes());
        b.extend(5u32.to_be_bytes());
        type VarRow<'a> = (&'a str, &'a [u32], u32, Vec<Vec<u8>>, u32);
        let vars: [VarRow; 5] = [
            (
                "time",
                &[0],
                6,
                vec![text_attr("units", "hours since 1951-1-1 00:00:00")],
                8,
            ),
            ("lon", &[1], 6, vec![], (NLON * 8) as u32),
            ("lat", &[2], 6, vec![], (NLAT * 8) as u32),
            (
                "precip",
                &[0, 2, 1],
                5,
                vec![
                    text_attr("units", units),
                    float_attr("_FillValue", FILL),
                    float_attr("missing_value", FILL),
                ],
                (NLON * NLAT * 4) as u32,
            ),
            (
                "gauge",
                &[0, 2, 1],
                5,
                vec![text_attr("units", "number")],
                (NLON * NLAT * 4) as u32,
            ),
        ];
        for (k, (name, dims, ty, at, vsize)) in vars.into_iter().enumerate() {
            put_name(&mut b, name);
            b.extend((dims.len() as u32).to_be_bytes());
            for d in dims {
                b.extend(d.to_be_bytes());
            }
            b.extend(attrs(at));
            b.extend(ty.to_be_bytes());
            b.extend(vsize.to_be_bytes());
            if wide {
                b.extend(begins[k].to_be_bytes());
            } else {
                b.extend((begins[k] as u32).to_be_bytes());
            }
        }
        b
    };
    let hl = header([0; 5]).len() as u64;
    let lon_b = hl;
    let lat_b = lon_b + NLON as u64 * 8;
    let time_b = lat_b + NLAT as u64 * 8;
    let precip_b = time_b + 8;
    let gauge_b = precip_b + (NLON * NLAT * 4) as u64;
    let mut out = header([time_b, lon_b, lat_b, precip_b, gauge_b]);
    for x in lons() {
        out.extend(x.to_be_bytes());
    }
    for x in lats() {
        out.extend(x.to_be_bytes());
    }
    let origin = days_from_civil(1951, 1, 1);
    for k in 0..n {
        let (y, m) = (year + (k / 12) as i32, (k % 12) as u32 + 1);
        let hours = (days_from_civil(y, m, 1) - origin) * 24;
        out.extend((hours as f64).to_be_bytes());
        for i in 0..NLAT {
            for j in 0..NLON {
                out.extend(value(i, j, k).to_be_bytes());
            }
        }
        for _ in 0..NLAT * NLON {
            out.extend(7f32.to_be_bytes());
        }
    }
    out
}

fn gz(b: &[u8]) -> Vec<u8> {
    let mut e = GzEncoder::new(Vec::new(), Compression::fast());
    e.write_all(b).unwrap();
    e.finish().unwrap()
}

/// Rows 110 and 111 hold latitudes 5.25 and 5.75; columns 50 and 51 hold longitudes 0.5, 1.5.
fn area() -> Envelope {
    Envelope::new(0.0, 2.0, 5.0, 6.0)
}

/// The mean of the three non-fill cells of `area()` in the file's month `k`.
fn expected(k: usize) -> f64 {
    // (110,51) = 1151, (111,50) = 1160, (111,51) = 1161; (110,50) is fill.
    (1151.0 + 1160.0 + 1161.0) / 3.0 + k as f64 * 0.25
}

#[test]
fn the_area_mean_skips_fill_cells_and_reads_each_months_date() {
    let file = gz(&netcdf(true, 1951, 3, "mm/month"));
    let r = read_file(&file, area()).unwrap();
    assert_eq!((r.window.cols, r.window.rows), (2, 2));
    assert_eq!(r.window.cell_degrees, 1.0);
    assert_eq!(
        r.months
            .iter()
            .map(|m| (m.year, m.month))
            .collect::<Vec<_>>(),
        [(1951, 1), (1951, 2), (1951, 3)]
    );
    for (k, m) in r.months.iter().enumerate() {
        assert_eq!(m.valid, 3);
        assert!(
            (m.mean.unwrap() - expected(k)).abs() < 1e-3,
            "{k}: {:?}",
            m.mean
        );
    }
}

#[test]
fn the_old_offset_format_reads_the_same() {
    let a = read_file(&gz(&netcdf(true, 1951, 2, "mm/month")), area()).unwrap();
    let b = read_file(&gz(&netcdf(false, 1951, 2, "mm/month")), area()).unwrap();
    assert_eq!(a, b);
}

#[test]
fn a_place_smaller_than_a_cell_gets_the_cell_that_holds_it() {
    let tiny = Envelope::new(1.4, 1.45, 5.7, 5.8);
    let r = read_file(&gz(&netcdf(true, 1951, 1, "mm/month")), tiny).unwrap();
    assert_eq!((r.window.cols, r.window.rows), (1, 1));
    // The nearest center is lon 1.5 (col 51) and lat 5.75 (row 111).
    assert_eq!(r.months[0].mean, Some(1161.0));
}

#[test]
fn a_cell_of_fill_is_no_data_not_zero() {
    // Only the fill cell (110,50): lon 0.5, lat 5.25.
    let only = Envelope::new(0.4, 0.6, 5.2, 5.3);
    let r = read_file(&gz(&netcdf(true, 1951, 1, "mm/month")), only).unwrap();
    assert_eq!((r.months[0].mean, r.months[0].valid), (None, 0));
}

#[test]
fn a_changed_format_is_refused_in_words() {
    let wrong_units = read_file(&gz(&netcdf(true, 1951, 1, "inches")), area()).unwrap_err();
    assert!(
        wrong_units.to_string().contains("not mm/month"),
        "{wrong_units}"
    );
    let not_nc = read_file(&gz(b"<html>not a file</html>"), area()).unwrap_err();
    assert!(
        not_nc.to_string().contains("not classic NetCDF"),
        "{not_nc}"
    );
    let cut = netcdf(true, 1951, 3, "mm/month");
    let short = read_file(&gz(&cut[..cut.len() - 100_000]), area()).unwrap_err();
    assert!(short.to_string().contains("ends before"), "{short}");
}

#[test]
fn the_files_that_hold_the_years() {
    let names = |y| {
        chunks_for(y)
            .into_iter()
            .map(|c| c.name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names((1991, 2020)),
        [
            "1991_1995",
            "1996_2000",
            "2001_2005",
            "2006_2010",
            "2011_2015",
            "2016_2020"
        ]
    );
    // Before 1891 there is nothing; the first file starts there.
    assert_eq!(names((1850, 1900)), ["1891_1895", "1896_1900"]);
    assert_eq!(names((1893, 1893)), ["1891_1895"]);
    let late = names((2020, 2025));
    assert_eq!(late[..2], ["2016_2020", "2021_2024"]);
    assert_eq!(late[2], "2025_01");
    assert_eq!(late.len(), 2 + 12);
    assert_eq!(
        chunks_for((1951, 1955))[0].url(Grid::Deg1),
        "https://opendata.dwd.de/climate_environment/GPCC/GPCC_Precipitation_Analysis_Monthly/Version_2025/100_degree/gpcc_precipitation_analysis_monthly_1951_1955_v2025_100.nc.gz"
    );
}

#[test]
fn the_estimate_counts_whole_files() {
    let e = estimate(Grid::Deg1, (1991, 2020));
    assert_eq!(e.files, 6);
    assert_eq!(e.bytes_low, 6 * 15_243_490 * 9 / 10);
    assert!(e.text().contains("6 whole files"), "{}", e.text());
}

#[derive(Default)]
struct Quick(Cell<Duration>);
impl Clock for Quick {
    fn now(&self) -> Duration {
        self.0.get()
    }
    fn sleep(&self, d: Duration) {
        self.0.set(self.0.get() + d);
    }
}

/// A server of the files it is given; `busy` answers that many first asks with 429.
struct Server {
    files: HashMap<String, Vec<u8>>,
    busy: Cell<u32>,
    asked: RefCell<Vec<String>>,
}
impl Transport for Server {
    fn head(&self, _: &str) -> std::result::Result<Option<u64>, FetchError> {
        Ok(None)
    }
    fn get(&self, url: &str) -> std::result::Result<Vec<u8>, FetchError> {
        self.asked.borrow_mut().push(url.to_string());
        if self.busy.get() > 0 {
            self.busy.set(self.busy.get() - 1);
            return Err(FetchError::Busy(Some(7)));
        }
        self.files.get(url).cloned().ok_or(FetchError::NotFound)
    }
    fn post(&self, _: &str, _: &str, _: &str) -> std::result::Result<Vec<u8>, FetchError> {
        Err(FetchError::NotFound)
    }
}

fn server(years: &[(i32, usize)], busy: u32) -> Server {
    let mut files = HashMap::new();
    for (y, n) in years {
        let c = &chunks_for((*y, *y))[0];
        files.insert(
            c.url(Grid::Deg1),
            gz(&netcdf(true, c.first.0, *n, "mm/month")),
        );
    }
    Server {
        files,
        busy: Cell::new(busy),
        asked: RefCell::new(Vec::new()),
    }
}

fn job(years: (i32, i32)) -> Job {
    Job {
        cache_dir: None,
        grid: Grid::Deg1,
        area: area(),
        years,
        pace: Pace::default(),
    }
}

fn go(s: &Server, years: (i32, i32)) -> Result<Series> {
    fetch_series(
        s,
        &Quick::default(),
        &job(years),
        &AtomicBool::new(false),
        &mut |_| {},
    )
}

#[test]
fn a_series_is_cut_to_the_years_and_missing_files_are_said() {
    // 1951-1955 is served (60 months); 1956-1960 is not.
    let s = server(&[(1951, 60)], 0);
    let mut last = (0, 0);
    let series = fetch_series(
        &s,
        &Quick::default(),
        &job((1953, 1957)),
        &AtomicBool::new(false),
        &mut |p| last = (p.done, p.of),
    )
    .unwrap();
    assert_eq!(series.months.len(), 60);
    assert_eq!((series.files, series.missing_files), (2, 1));
    // 1953 to 1955 have data, 1956 and 1957 do not: no month is made up.
    let with: Vec<_> = series.months.iter().filter(|m| m.mean.is_some()).collect();
    assert_eq!(with.len(), 36);
    assert_eq!((with[0].year, with[0].month), (1953, 1));
    assert_eq!(series.months[36].mean, None);
    assert_eq!(last, (60, 60));
    // 1953-01 is the file's 25th month (k = 24).
    assert!((with[0].mean.unwrap() - expected(24)).abs() < 1e-3);
    let csv = series.csv();
    assert!(csv.starts_with("date,value\n1953-01,"), "{csv}");
    assert!(csv.contains("\n1956-01,-9999\n"), "{csv}");
}

#[test]
fn no_file_at_all_is_an_error_not_an_empty_series() {
    let e = go(&server(&[], 0), (1951, 1955)).unwrap_err();
    assert!(matches!(e, RainError::NotFound(_)), "{e}");
}

#[test]
fn a_busy_server_is_waited_for_and_asked_again() {
    let s = server(&[(1951, 60)], 2);
    let clock = Quick::default();
    let mut waits = Vec::new();
    let series = fetch_series(
        &s,
        &clock,
        &job((1951, 1955)),
        &AtomicBool::new(false),
        &mut |p| {
            if let (Some(w), Some(n)) = (p.waiting_secs, p.try_n) {
                waits.push((w as u64, n));
            }
        },
    )
    .unwrap();
    assert_eq!(waits, [(7, 1), (7, 2)]);
    assert_eq!(series.counts.busy, 2);
    assert_eq!(series.counts.requests, 3);
    assert!(clock.now() >= Duration::from_secs(14));
}

#[test]
fn a_server_that_stays_busy_ends_in_words() {
    let e = go(&server(&[(1951, 60)], 100), (1951, 1955)).unwrap_err();
    assert!(matches!(e, RainError::Busy(_)), "{e}");
}

#[test]
fn years_before_1891_are_refused_and_cancel_stops_between_files() {
    let s = server(&[(1951, 60)], 0);
    let e = go(&s, (1850, 1900)).unwrap_err();
    assert!(e.to_string().contains("1891"), "{e}");
    assert!(s.asked.borrow().is_empty());
    let stop = AtomicBool::new(true);
    let e = fetch_series(
        &s,
        &Quick::default(),
        &job((1951, 1960)),
        &stop,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(matches!(e, RainError::Cancelled { .. }));
    assert!(s.asked.borrow().is_empty());
}

#[test]
fn the_written_files_are_the_series_format_the_model_reads() {
    let series = go(&server(&[(1951, 60)], 0), (1951, 1952)).unwrap();
    let dir = std::env::temp_dir().join(format!("logos-gpcc-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    write_series(&dir, &series, "2026-11-24").unwrap();
    let csv = std::fs::read_to_string(dir.join("data/series/rain-monthly.csv")).unwrap();
    assert_eq!(csv.lines().count(), 1 + 24);
    assert!(csv.lines().nth(1).unwrap().starts_with("1951-01,"));
    let dict =
        std::fs::read_to_string(dir.join("data/series/rain-monthly.dictionary.toml")).unwrap();
    for key in [
        "source_id = \"src:dwd:gpcc-monthly@2025\"",
        "version = \"2025\"",
        "to verify",
        "[derived]",
        "[area]",
        "[[column]]",
        "nodata =",
    ] {
        assert!(dict.contains(key), "missing {key}\n{dict}");
    }
    let doc: toml_edit::DocumentMut = dict.parse().unwrap_or_else(|e| panic!("{e}\n{dict}"));
    assert_eq!(doc["derived"]["rows"].as_integer(), Some(24));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(attribution_line("2026-11-24").contains("10.5676/DWD_GPCC/MONTHLY_V2025_100"));
}

#[test]
fn a_finished_file_is_kept_and_not_asked_for_again() {
    let dir = std::env::temp_dir().join(format!("logos-gpcc-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let s = server(&[(1951, 60)], 0);
    let mut j = job((1951, 1955));
    j.cache_dir = Some(dir.clone());
    let clock = Quick::default();
    let first = fetch_series(&s, &clock, &j, &AtomicBool::new(false), &mut |_| {}).unwrap();
    assert_eq!((s.asked.borrow().len(), first.counts.requests), (1, 1));
    assert!(first.counts.bytes > 0);
    assert!(dir.join("100_degree-1951_1955.nc.gz").exists());
    // Again, with a server that has nothing: the series comes from the kept file, with no request.
    let empty = server(&[], 0);
    let second = fetch_series(&empty, &clock, &j, &AtomicBool::new(false), &mut |_| {}).unwrap();
    assert_eq!(empty.asked.borrow().len(), 0);
    assert_eq!((second.counts.requests, second.counts.bytes), (0, 0));
    assert_eq!(second.csv(), first.csv());
    // Months from 2025 on are never kept: they may be revised.
    assert!(chunks_for((2025, 2025)).iter().all(|c| c.last.0 > 2024));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn two_files_are_asked_for_with_a_pause_between_them() {
    let s = server(&[(1951, 60), (1956, 60)], 0);
    let clock = Quick::default();
    let series = fetch_series(
        &s,
        &clock,
        &job((1951, 1960)),
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(series.counts.requests, 2);
    assert!(clock.now() >= Duration::from_secs(2), "{:?}", clock.now());
}

/// A real file, for a check by hand: `LOGOS_GPCC_FILE=path.nc.gz cargo test -p logos-geo --
/// --ignored reads_a_real_gpcc_file --nocapture`. Prints what the reader makes of Paris.
#[test]
#[ignore]
fn reads_a_real_gpcc_file() {
    // Without the file there is nothing to check.
    let Ok(path) = std::env::var("LOGOS_GPCC_FILE") else {
        eprintln!("skipped: set LOGOS_GPCC_FILE to a GPCC file to run this check");
        return;
    };
    let bytes = std::fs::read(&path).unwrap();
    let r = read_file(&bytes, Envelope::new(2.25, 2.45, 48.8, 49.0)).unwrap();
    println!(
        "{} bytes; cells {}x{} of {} degrees; months {}",
        bytes.len(),
        r.window.cols,
        r.window.rows,
        r.window.cell_degrees,
        r.months.len()
    );
    for m in r.months.iter().take(3) {
        println!("{}-{:02} {:?} ({} cells)", m.year, m.month, m.mean, m.valid);
    }
    assert!(!r.months.is_empty());
    assert!(
        r.months
            .iter()
            .any(|m| m.mean.is_some_and(|v| v > 0.0 && v < 1000.0))
    );
}
