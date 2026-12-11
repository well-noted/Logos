//! Tests for the CHIRPS reader and fetcher: a TIFF writer for fixtures, a fake server and
//! clock, the table of versions, the polite fetch, the written files, and one real file.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::io::Write;

use super::*;
use crate::place::fetch::FetchError;

// ---- a TIFF writer for fixtures -------------------------------------------------------------

#[derive(Clone, Copy)]
enum Lay {
    Strips(u32),
    Tiles(u32, u32),
}

#[derive(Clone, Copy, PartialEq)]
enum Comp {
    None,
    Lzw,
    Zlib,
}

struct Img {
    w: u32,
    h: u32,
    values: Vec<f32>,
    lay: Lay,
    comp: Comp,
    ifd_at_end: bool,
    west: f64,
    north: f64,
    cell: f64,
    epsg: u16,
}

impl Img {
    /// Pseudo-random rain (poorly compressible, so strips have real sizes), with three
    /// no-data columns on the left.
    fn new(w: u32, h: u32, seed: u32) -> Img {
        let mut s = seed.wrapping_mul(2_654_435_761).wrapping_add(12345);
        let values = (0..w * h)
            .map(|i| {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                if (i % w) < 3 {
                    -9999.0
                } else {
                    (s >> 8) as f32 / 65536.0
                }
            })
            .collect();
        Img {
            w,
            h,
            values,
            lay: Lay::Strips(1),
            comp: Comp::Lzw,
            ifd_at_end: true,
            west: -112.5,
            north: 34.5,
            cell: 0.05,
            epsg: 4326,
        }
    }
}

fn compress(comp: Comp, raw: &[u8]) -> Vec<u8> {
    match comp {
        Comp::None => raw.to_vec(),
        Comp::Lzw => weezl::encode::Encoder::with_tiff_size_switch(weezl::BitOrder::Msb, 8)
            .encode(raw)
            .unwrap(),
        Comp::Zlib => {
            let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            e.write_all(raw).unwrap();
            e.finish().unwrap()
        }
    }
}

type Entry = (u16, u16, u32, Vec<u8>);

fn build(img: &Img) -> Vec<u8> {
    let at = |r: u32, c: u32| -> f32 {
        if r < img.h && c < img.w {
            img.values[(r * img.w + c) as usize]
        } else {
            0.0
        }
    };
    let mut blocks: Vec<Vec<u8>> = Vec::new();
    match img.lay {
        Lay::Strips(rps) => {
            for r0 in (0..img.h).step_by(rps as usize) {
                let mut raw = Vec::new();
                for r in r0..(r0 + rps).min(img.h) {
                    for c in 0..img.w {
                        raw.extend_from_slice(&at(r, c).to_le_bytes());
                    }
                }
                blocks.push(compress(img.comp, &raw));
            }
        }
        Lay::Tiles(tw, th) => {
            for ty in 0..img.h.div_ceil(th) {
                for tx in 0..img.w.div_ceil(tw) {
                    let mut raw = Vec::new();
                    for r in 0..th {
                        for c in 0..tw {
                            raw.extend_from_slice(&at(ty * th + r, tx * tw + c).to_le_bytes());
                        }
                    }
                    blocks.push(compress(img.comp, &raw));
                }
            }
        }
    }
    let data_len: usize = blocks.iter().map(|b| b.len() + b.len() % 2).sum();
    let le32s = |v: &[u32]| -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() };
    let le16s = |v: &[u16]| -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() };
    let f64s = |v: &[f64]| -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() };
    let keys: Vec<u16> = vec![
        1, 1, 0, 3, 1024, 0, 1, 2, 1025, 0, 1, 1, 2048, 0, 1, img.epsg,
    ];
    let entries = |data_start: usize| -> Vec<Entry> {
        let mut cursor = data_start as u32;
        let offsets: Vec<u32> = blocks
            .iter()
            .map(|b| {
                let o = cursor;
                cursor += (b.len() + b.len() % 2) as u32;
                o
            })
            .collect();
        let counts: Vec<u32> = blocks.iter().map(|b| b.len() as u32).collect();
        let n = blocks.len() as u32;
        let code = match img.comp {
            Comp::None => 1,
            Comp::Lzw => 5,
            Comp::Zlib => 8,
        };
        let mut e: Vec<Entry> = vec![
            (256, 4, 1, le32s(&[img.w])),
            (257, 4, 1, le32s(&[img.h])),
            (258, 3, 1, le16s(&[32])),
            (259, 3, 1, le16s(&[code])),
            (262, 3, 1, le16s(&[1])),
            (277, 3, 1, le16s(&[1])),
            (339, 3, 1, le16s(&[3])),
            (33550, 12, 3, f64s(&[img.cell, img.cell, 0.0])),
            (
                33922,
                12,
                6,
                f64s(&[0.0, 0.0, 0.0, img.west, img.north, 0.0]),
            ),
            (34735, 3, keys.len() as u32, le16s(&keys)),
        ];
        match img.lay {
            Lay::Strips(rps) => {
                e.push((273, 4, n, le32s(&offsets)));
                e.push((278, 4, 1, le32s(&[rps])));
                e.push((279, 4, n, le32s(&counts)));
            }
            Lay::Tiles(tw, th) => {
                e.push((322, 4, 1, le32s(&[tw])));
                e.push((323, 4, 1, le32s(&[th])));
                e.push((324, 4, n, le32s(&offsets)));
                e.push((325, 4, n, le32s(&counts)));
            }
        }
        e.sort_by_key(|x| x.0);
        e
    };
    let probe = entries(0);
    let ifd_size = 2 + probe.len() * 12 + 4;
    let extra_len: usize = probe
        .iter()
        .filter(|e| e.3.len() > 4)
        .map(|e| e.3.len() + e.3.len() % 2)
        .sum();
    let (ifd, extra_start, data_start) = if img.ifd_at_end {
        (8 + data_len, 8 + data_len + ifd_size, 8)
    } else {
        (8, 8 + ifd_size, 8 + ifd_size + extra_len)
    };
    let list = entries(data_start);
    let mut out = vec![b'I', b'I', 42, 0];
    out.extend_from_slice(&(ifd as u32).to_le_bytes());
    let mut data = Vec::new();
    for b in &blocks {
        data.extend_from_slice(b);
        if b.len() % 2 == 1 {
            data.push(0);
        }
    }
    let mut table = Vec::new();
    table.extend_from_slice(&(list.len() as u16).to_le_bytes());
    let mut extra = Vec::new();
    for (tag, typ, count, bytes) in &list {
        table.extend_from_slice(&tag.to_le_bytes());
        table.extend_from_slice(&typ.to_le_bytes());
        table.extend_from_slice(&count.to_le_bytes());
        if bytes.len() <= 4 {
            let mut field = bytes.clone();
            field.resize(4, 0);
            table.extend_from_slice(&field);
        } else {
            table.extend_from_slice(&((extra_start + extra.len()) as u32).to_le_bytes());
            extra.extend_from_slice(bytes);
            if bytes.len() % 2 == 1 {
                extra.push(0);
            }
        }
    }
    table.extend_from_slice(&0u32.to_le_bytes());
    if img.ifd_at_end {
        out.extend(data);
        out.extend(table);
        out.extend(extra);
    } else {
        out.extend(table);
        out.extend(extra);
        out.extend(data);
    }
    out
}

/// What the cells in the window `area` of `img` should be.
fn expected(img: &Img, area: Envelope) -> Vec<f32> {
    let mut out = Vec::new();
    for r in 0..img.h {
        let y = img.north - (f64::from(r) + 0.5) * img.cell;
        for c in 0..img.w {
            let x = img.west + (f64::from(c) + 0.5) * img.cell;
            if x >= area.min_x && x <= area.max_x && y >= area.min_y && y <= area.max_y {
                let v = img.values[(r * img.w + c) as usize];
                out.push(if v >= 0.0 { v } else { f32::NAN });
            }
        }
    }
    out
}

fn same(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x == y || (x.is_nan() && y.is_nan()))
}

fn area() -> Envelope {
    Envelope::new(-112.0, -111.0, 33.0, 34.0)
}

// ---- a server and a clock -------------------------------------------------------------------

#[derive(Default)]
struct Http {
    files: HashMap<String, Vec<u8>>,
    /// One entry per request, front first: `Some(retry_after)` answers 429 instead.
    busy: RefCell<VecDeque<Option<Option<u64>>>>,
    log: RefCell<Vec<String>>,
    wholes: RefCell<usize>,
}

impl Transport for Http {
    fn head(&self, url: &str) -> std::result::Result<Option<u64>, FetchError> {
        self.files
            .get(url)
            .map(|b| Some(b.len() as u64))
            .ok_or(FetchError::NotFound)
    }
    fn get(&self, url: &str) -> std::result::Result<Vec<u8>, FetchError> {
        *self.wholes.borrow_mut() += 1;
        self.log.borrow_mut().push(format!("GET {url}"));
        if let Some(Some(retry)) = self.busy.borrow_mut().pop_front() {
            return Err(FetchError::Busy(retry));
        }
        self.files.get(url).cloned().ok_or(FetchError::NotFound)
    }
    fn post(&self, _: &str, _: &str, _: &str) -> std::result::Result<Vec<u8>, FetchError> {
        Err(FetchError::Other("no post".into()))
    }
    fn get_range(&self, url: &str, r: ByteRange) -> std::result::Result<RangeBody, FetchError> {
        self.log.borrow_mut().push(format!("{r:?} {url}"));
        if let Some(Some(retry)) = self.busy.borrow_mut().pop_front() {
            return Err(FetchError::Busy(retry));
        }
        let f = self.files.get(url).ok_or(FetchError::NotFound)?;
        let total = f.len() as u64;
        let (a, n) = match r {
            ByteRange::From { start, len } => (start.min(total), len.min(total - start.min(total))),
            ByteRange::Tail { len } => (total - len.min(total), len.min(total)),
        };
        Ok(RangeBody {
            bytes: f[a as usize..(a + n) as usize].to_vec(),
            total: Some(total),
        })
    }
}

#[derive(Default)]
struct Fake {
    now: Cell<Duration>,
    sleeps: RefCell<Vec<Duration>>,
}

impl Clock for Fake {
    fn now(&self) -> Duration {
        self.now.get()
    }
    fn sleep(&self, d: Duration) {
        self.now.set(self.now.get() + d);
        self.sleeps.borrow_mut().push(d);
    }
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("logos-chirps-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn run(
    http: &Http,
    clock: &Fake,
    version: Version,
    years: (i32, i32),
    dir: Option<&Path>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&Progress),
) -> Result<RainSeries> {
    let job = Job {
        version,
        area: area(),
        years,
        pace: Pace::default(),
        partial_dir: dir,
    };
    fetch_series(http, clock, &job, cancel, progress)
}

fn run_plain(http: &Http, clock: &Fake, version: Version, years: (i32, i32)) -> Result<RainSeries> {
    run(
        http,
        clock,
        version,
        years,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    )
}

/// A year of v3 files, 200 by 400 cells, each month with its own values.
fn year_of_v3(year: i32, lay: Lay) -> (Http, Vec<Img>) {
    let mut http = Http::default();
    let mut imgs = Vec::new();
    for m in 1..=12u32 {
        let mut img = Img::new(200, 400, year as u32 * 100 + m);
        img.lay = lay;
        http.files.insert(V3.monthly_url(year, m), build(&img));
        imgs.push(img);
    }
    (http, imgs)
}

fn mean_of(v: &[f32]) -> f64 {
    let ok: Vec<f64> = v
        .iter()
        .filter(|x| !x.is_nan())
        .map(|x| f64::from(*x))
        .collect();
    ok.iter().sum::<f64>() / ok.len() as f64
}

// ---- the reader -----------------------------------------------------------------------------

#[test]
fn every_layout_reads_the_same_cells() {
    for lay in [
        Lay::Strips(1),
        Lay::Strips(7),
        Lay::Tiles(32, 32),
        Lay::Tiles(64, 16),
    ] {
        for comp in [Comp::Lzw, Comp::None, Comp::Zlib] {
            for ifd_at_end in [true, false] {
                let mut img = Img::new(200, 400, 7);
                (img.lay, img.comp, img.ifd_at_end) = (lay, comp, ifd_at_end);
                let cells = read_window(build(&img), area()).unwrap();
                assert_eq!((cells.window.cols(), cells.window.rows()), (20, 20));
                assert!(same(&cells.values, &expected(&img, area())));
            }
        }
    }
}

#[test]
fn nodata_is_skipped_and_an_all_nodata_area_has_no_mean() {
    let img = Img::new(200, 400, 3);
    // Columns 0 to 2 are -9999: the area west of -112.5 + 3 * 0.05.
    let wet = read_window(build(&img), Envelope::new(-112.4, -112.0, 33.0, 33.5)).unwrap();
    let (mean, valid) = wet.mean();
    assert!(mean.unwrap() > 0.0 && valid > 0);
    let dry = read_window(build(&img), Envelope::new(-112.5, -112.36, 33.0, 33.5)).unwrap();
    assert_eq!(dry.mean(), (None, 0));
}

#[test]
fn a_small_area_takes_the_cell_that_holds_it() {
    let img = Img::new(200, 400, 5);
    let tiny = Envelope::new(-111.51, -111.5, 33.51, 33.52);
    let cells = read_window(build(&img), tiny).unwrap();
    assert_eq!(cells.values.len(), 1);
    let c = ((-111.505 - -112.5) / 0.05f64).floor() as u32;
    let r = ((34.5 - 33.515) / 0.05f64).floor() as u32;
    assert_eq!(cells.values[0], img.values[(r * 200 + c) as usize]);
}

#[test]
fn an_area_outside_the_file_is_not_clamped() {
    let img = Img::new(200, 400, 5);
    let e = read_window(build(&img), Envelope::new(-113.0, -112.0, 33.0, 34.0)).unwrap_err();
    assert!(matches!(e, RainError::OutsideCoverage(_)), "{e}");
}

#[test]
fn files_that_are_not_what_the_reader_expects_are_refused() {
    let mut img = Img::new(20, 20, 1);
    img.epsg = 32612;
    let e = read_window(build(&img), area()).unwrap_err().to_string();
    assert!(e.contains("32612"), "{e}");
    assert!(read_window(b"not a tiff at all".to_vec(), area()).is_err());
    let mut cut = build(&Img::new(20, 20, 1));
    cut.truncate(cut.len() / 2);
    assert!(read_window(cut, area()).is_err());
}

// ---- the table ------------------------------------------------------------------------------

#[test]
fn the_source_table_names_both_versions() {
    assert_eq!(
        V3.monthly_url(2020, 1),
        "https://data.chc.ucsb.edu/products/CHIRPS/v3.0/monthly/global/tifs/chirps-v3.0.2020.01.tif"
    );
    assert_eq!(
        V2.monthly_url(1999, 12),
        "https://data.chc.ucsb.edu/products/CHIRPS/v2.0/global_monthly/tifs/chirps-v2.0.1999.12.tif.gz"
    );
    assert!(!V2.monthly_url(1999, 12).contains("CHIRPS-2.0"));
    assert!(V3.credit.contains("10.15780/G2JQ0P") && V3.credit.contains("Scientific Data 13, 718"));
    assert!(V3.license.contains("Creative Commons Attribution 4.0"));
    assert!(V2.license.contains("Public domain") && !V2.license.contains("Attribution"));
    assert!(V2.note.unwrap().contains("ends after December 2026"));
    assert!(V3.note.is_none());
    assert_eq!(source(Version::V2).rows, 2000);
    assert_eq!(source(Version::V3).rows, 2400);
}

#[test]
fn v2_does_not_cover_north_of_50() {
    let alaska = Envelope::new(-150.0, -149.0, 61.0, 62.0);
    let e = V2.covers(alaska).unwrap_err().to_string();
    assert!(e.contains("v3") && e.contains("50"), "{e}");
    assert!(V3.covers(Envelope::new(-150.0, -149.0, 55.0, 56.0)).is_ok());
    assert!(V3.covers(alaska).is_err());
    assert!(V3.covers(Envelope::new(0.0, 1.0, 59.5, 60.5)).is_err());
    let http = Http::default();
    let job = Job {
        version: Version::V2,
        area: alaska,
        years: (2000, 2000),
        pace: Pace::default(),
        partial_dir: None,
    };
    let clock = Fake::default();
    let r = fetch_series(&http, &clock, &job, &AtomicBool::new(false), &mut |_| {});
    assert!(matches!(r, Err(RainError::OutsideCoverage(_))));
    assert!(
        http.log.borrow().is_empty(),
        "nothing is asked for an uncovered area"
    );
}

#[test]
fn the_estimate_says_what_a_fetch_costs() {
    let e = estimate(Version::V3, area(), (1990, 2019), &Pace::default());
    assert_eq!((e.files, e.requests), (360, 720));
    assert!(
        e.bytes_low > 60_000_000 && e.bytes_high < 160_000_000,
        "{e:?}"
    );
    assert!(!e.whole_files);
    assert!(e.text().contains("720 requests"), "{}", e.text());
    let w = estimate(Version::V2, area(), (1990, 2019), &Pace::default());
    assert!(w.whole_files && w.bytes_high > 5_000_000_000);
    assert!(w.text().contains("heavy"));
}

// ---- the polite fetch -----------------------------------------------------------------------

#[test]
fn a_year_of_months_takes_two_requests_a_file_after_the_first() {
    let (http, imgs) = year_of_v3(2020, Lay::Strips(1));
    let whole: usize = http.files.values().map(Vec::len).sum();
    let clock = Fake::default();
    let mut shown = Vec::new();
    let s = run(
        &http,
        &clock,
        Version::V3,
        (2020, 2020),
        None,
        &AtomicBool::new(false),
        &mut |p| shown.push(p.clone()),
    )
    .unwrap();
    assert_eq!(s.months.len(), 12);
    for (m, img) in s.months.iter().zip(&imgs) {
        let want = mean_of(&expected(img, area()));
        assert!((m.mean.unwrap() - want).abs() < 1e-3, "{m:?} {want}");
        assert_eq!(m.valid, 400);
    }
    assert_eq!((s.cols, s.rows), (20, 20));
    // The first file reads its header, its tables and its rows; each later file reads its
    // tail and its rows.
    // (The first file's rows lie inside its first 64 KB read in this small fixture.)
    assert!(
        (24..=25).contains(&s.stats.counts.requests),
        "{:?}",
        http.log.borrow()
    );
    assert!(
        (s.stats.counts.bytes as usize) < whole / 4,
        "{} of {whole}",
        s.stats.counts.bytes
    );
    // Pauses: 10 s before each file after the first, and 2 s before each file's second request.
    let slept = clock.now.get().as_secs();
    assert!(slept >= 11 * 10, "{slept}");
    // Progress after each month, ending at 12 of 12.
    let last = shown.iter().rfind(|p| p.waiting_secs.is_none()).unwrap();
    assert_eq!((last.done, last.of), (12, 12));
    assert_eq!(s.csv().lines().count(), 13);
    assert!(s.csv().starts_with("date,value\n2020-01,"));
}

#[test]
fn a_tiled_file_with_its_tables_at_the_start_is_read_by_ranges_too() {
    let mut http = Http::default();
    let mut img = Img::new(200, 400, 9);
    (img.lay, img.ifd_at_end) = (Lay::Tiles(64, 64), false);
    for m in 1..=7 {
        http.files.insert(V3.monthly_url(2020, m), build(&img));
    }
    let s = run_plain(&http, &Fake::default(), Version::V3, (2020, 2020)).unwrap();
    let want = mean_of(&expected(&img, area()));
    assert!((s.months[0].mean.unwrap() - want).abs() < 1e-3);
    // The other five months are not on this server.
    assert_eq!(s.stats.missing_files, 5);
}

#[test]
fn a_run_that_is_mostly_missing_fails_and_hostile_years_are_refused() {
    let mut http = Http::default();
    let img = Img::new(200, 400, 9);
    http.files.insert(V3.monthly_url(2020, 1), build(&img));
    let e = run_plain(&http, &Fake::default(), Version::V3, (2020, 2020)).unwrap_err();
    assert!(e.to_string().contains("11 of the 12"), "{e}");
    for years in [(2020, i32::MAX), (i32::MIN, 2020), (2020, 2101)] {
        let e = run_plain(&http, &Fake::default(), Version::V3, years).unwrap_err();
        assert!(matches!(e, RainError::OutsideCoverage(_)), "{years:?}");
    }
}

#[test]
fn a_busy_server_is_waited_for_and_asked_more_slowly() {
    let (http, imgs) = year_of_v3(2020, Lay::Strips(1));
    // The 2nd and 3rd requests are turned away, the 3rd with a long wait said.
    *http.busy.borrow_mut() = VecDeque::from([None, Some(None), Some(Some(100))]);
    let clock = Fake::default();
    let s = run_plain(&http, &clock, Version::V3, (2020, 2020)).unwrap();
    assert_eq!(s.stats.counts.busy, 2);
    // 30 s after the first 429; then the server's 100 s beats the back-off.
    assert!(clock.now.get().as_secs() >= 130, "{:?}", clock.now.get());
    let want = mean_of(&expected(&imgs[0], area()));
    assert!((s.months[0].mean.unwrap() - want).abs() < 1e-3);
}

#[test]
fn a_server_that_never_stops_saying_429_ends_the_fetch_with_a_plain_error() {
    let (http, _) = year_of_v3(2020, Lay::Strips(1));
    *http.busy.borrow_mut() = std::iter::repeat_n(Some(None), 50).collect();
    let clock = Fake::default();
    let e = run_plain(&http, &clock, Version::V3, (2020, 2020)).unwrap_err();
    assert!(matches!(e, RainError::Busy(7)), "{e}");
    assert!(e.to_string().contains("429"));
    // 30, 60, 120, 240, 480, 600 s.
    let total = clock.now.get().as_secs();
    assert!(total >= 30 + 60 + 120 + 240 + 480 + 600, "{total}");
}

#[test]
fn cancel_keeps_what_was_fetched_and_the_next_run_resumes() {
    let (http, imgs) = year_of_v3(2020, Lay::Strips(1));
    let dir = temp("resume");
    let clock = Fake::default();
    let cancel = AtomicBool::new(false);
    let mut seen = 0;
    let e = run(
        &http,
        &clock,
        Version::V3,
        (2020, 2020),
        Some(&dir),
        &cancel,
        &mut |p| {
            if p.waiting_secs.is_none() {
                seen += 1;
                if seen == 4 {
                    cancel.store(true, Ordering::Relaxed);
                }
            }
        },
    )
    .unwrap_err();
    assert!(matches!(e, RainError::Cancelled { done: 4, of: 12 }), "{e}");
    assert!(dir.join(PARTIAL_FILE).exists());

    let http2 = Http {
        files: http.files.clone(),
        ..Default::default()
    };
    let s = run(
        &http2,
        &Fake::default(),
        Version::V3,
        (2020, 2020),
        Some(&dir),
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(s.stats.resumed, 4);
    assert_eq!(s.stats.files, 8);
    // The four are not asked for again.
    assert!(
        http2
            .log
            .borrow()
            .iter()
            .all(|l| !l.contains("2020.01.") && !l.contains("2020.04."))
    );
    for (m, img) in s.months.iter().zip(&imgs) {
        let want = mean_of(&expected(img, area()));
        assert!((m.mean.unwrap() - want).abs() < 1e-3, "{m:?}");
    }
    // A partial file of another version or area is not used.
    let key_v2 = partial_key(Version::V2, area(), (2020, 2020));
    assert_ne!(key_v2, partial_key(Version::V3, area(), (2020, 2020)));
    assert!(read_partial(&dir.join(PARTIAL_FILE), &key_v2).0.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_cancel_while_waiting_is_noticed_without_waiting_it_out() {
    let (http, _) = year_of_v3(2020, Lay::Strips(1));
    *http.busy.borrow_mut() = VecDeque::from([None]);
    let clock = Fake::default();
    let cancel = AtomicBool::new(false);
    let e = run(
        &http,
        &clock,
        Version::V3,
        (2020, 2020),
        None,
        &cancel,
        &mut |p| {
            if p.waiting_secs.is_some() {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    )
    .unwrap_err();
    assert!(matches!(e, RainError::Cancelled { .. }));
    assert!(
        clock.now.get() < Duration::from_secs(2),
        "{:?}",
        clock.now.get()
    );
}

#[test]
fn a_missing_month_is_minus_9999_and_counted() {
    let (mut http, _) = year_of_v3(2020, Lay::Strips(1));
    http.files.remove(&V3.monthly_url(2020, 12));
    let s = run_plain(&http, &Fake::default(), Version::V3, (2020, 2020)).unwrap();
    assert_eq!(s.stats.missing_files, 1);
    assert!(s.csv().ends_with("2020-12,-9999\n"));
    assert!(dictionary_toml(&s, "2026-11-24").contains("missing_files = 1"));
}

#[test]
fn version_two_months_are_downloaded_whole_unwrapped_and_read_by_the_same_reader() {
    let mut http = Http::default();
    let img = Img::new(200, 400, 11);
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&build(&img)).unwrap();
    let gz = gz.finish().unwrap();
    for m in 1..=7 {
        http.files.insert(V2.monthly_url(1995, m), gz.clone());
    }
    let s = run_plain(&http, &Fake::default(), Version::V2, (1995, 1995)).unwrap();
    let want = mean_of(&expected(&img, area()));
    assert!((s.months[0].mean.unwrap() - want).abs() < 1e-3);
    assert_eq!(*http.wholes.borrow(), 12, "one whole file a month");
    assert_eq!(s.stats.missing_files, 5);
    assert!(dictionary_toml(&s, "2026-11-24").contains("version = \"2.0\""));
}

#[test]
fn a_transport_without_ranges_says_so() {
    struct NoRange;
    impl Transport for NoRange {
        fn head(&self, _: &str) -> std::result::Result<Option<u64>, FetchError> {
            Ok(None)
        }
        fn get(&self, _: &str) -> std::result::Result<Vec<u8>, FetchError> {
            Ok(vec![])
        }
        fn post(&self, _: &str, _: &str, _: &str) -> std::result::Result<Vec<u8>, FetchError> {
            Ok(vec![])
        }
    }
    let job = Job {
        version: Version::V3,
        area: area(),
        years: (2020, 2020),
        pace: Pace::default(),
        partial_dir: None,
    };
    let e = fetch_series(
        &NoRange,
        &Fake::default(),
        &job,
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap_err();
    assert!(e.to_string().contains("cannot read a byte range"), "{e}");
}

// ---- the files written ------------------------------------------------------------------------

#[test]
fn the_series_and_its_dictionary_are_written_into_the_models_data_folder() {
    let (http, _) = year_of_v3(2020, Lay::Strips(1));
    let model = temp("model");
    let s = run(
        &http,
        &Fake::default(),
        Version::V3,
        (2020, 2020),
        Some(&model.join(SERIES_DIR)),
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap();
    assert!(model.join(SERIES_DIR).join(PARTIAL_FILE).exists());
    let w = write_series(&model, &s, "2026-11-24").unwrap();
    assert!(w.csv.ends_with(Path::new("data/series/rain-monthly.csv")));
    assert!(!model.join(SERIES_DIR).join(PARTIAL_FILE).exists());
    let csv = std::fs::read_to_string(&w.csv).unwrap();
    assert_eq!(csv.lines().next(), Some("date,value"));
    assert_eq!(csv.lines().count(), 13);
    let dict = std::fs::read_to_string(&w.dictionary).unwrap();
    let parsed: toml_edit::DocumentMut = dict.parse().expect("the dictionary is TOML");
    assert_eq!(parsed["version"].as_str(), Some("3.0"));
    assert_eq!(parsed["source_id"].as_str(), Some("src:chc:chirps@3.0"));
    assert_eq!(parsed["retrieved"].as_str(), Some("2026-11-24"));
    assert_eq!(parsed["format"].as_str(), Some("csv"));
    assert!(
        parsed["license"]
            .as_str()
            .unwrap()
            .contains("Creative Commons Attribution 4.0")
    );
    assert!(
        parsed["source"]
            .as_str()
            .unwrap()
            .contains("10.15780/G2JQ0P")
    );
    assert!(
        parsed["error_notes"]
            .as_str()
            .unwrap()
            .contains("never splice")
    );
    assert!(parsed["error_notes"].as_str().unwrap().contains("-9999"));
    assert_eq!(parsed["derived"]["rows"].as_integer(), Some(12));
    assert_eq!(parsed["area"]["cell_columns"].as_integer(), Some(20));
    assert_eq!(parsed["column"].as_array_of_tables().unwrap().len(), 2);
    assert!(attribution_line(Version::V2, "2026-11-24").contains("Data Series 832"));
    let _ = std::fs::remove_dir_all(&model);
}

// ---- the one real file ----------------------------------------------------------------------

fn real_file() -> Option<Vec<u8>> {
    let path = std::env::var("LOGOS_CHIRPS_FIXTURE").unwrap_or_else(|_| {
        "C:/Users/someone/chirps-check/chirps-v3.0.2020.01.tif".into()
    });
    std::fs::read(path).ok()
}

/// January 2020 from the real v3 file, as Pillow reads those windows.
#[test]
fn the_real_january_2020_file_gives_the_measured_windows() {
    let Some(bytes) = real_file() else {
        eprintln!("skipped: the one downloaded CHIRPS file is not here");
        return;
    };
    assert_eq!(bytes.len(), 21_719_760);
    for (name, a, mean) in [
        (
            "Phoenix",
            Envelope::new(-112.0, -111.0, 33.0, 34.0),
            Some(35.0),
        ),
        (
            "Amazon",
            Envelope::new(-61.0, -60.0, -4.0, -3.0),
            Some(276.8),
        ),
        ("Sahara", Envelope::new(20.0, 21.0, 24.0, 25.0), Some(0.019)),
        ("mid-Atlantic", Envelope::new(-30.0, -29.0, 0.0, 1.0), None),
    ] {
        let cells = read_window(bytes.clone(), a).unwrap();
        assert_eq!(
            (cells.window.cols(), cells.window.rows()),
            (20, 20),
            "{name}"
        );
        match (cells.mean().0, mean) {
            (Some(got), Some(want)) => {
                assert!(
                    (got - want).abs() < want.max(1.0) * 0.003,
                    "{name}: {got} vs {want}"
                );
            }
            (None, None) => {}
            other => panic!("{name}: {other:?}"),
        }
    }
    // The same cells as the `tiff` crate's own decoder gives.
    let a = Envelope::new(-112.0, -111.0, 33.0, 34.0);
    let ours = read_window(bytes.clone(), a).unwrap();
    let theirs = crate::place::geotiff::parse_geotiff_window(&bytes, Some(a)).unwrap();
    let r = &theirs.raster;
    let (cw, ch) = (r.cell_width(), r.cell_height());
    // Our cell (i, j) of the window has its center at (-112 + (i + 0.5) * 0.05, 34 - (j + 0.5) * 0.05).
    let mut compared = 0;
    for j in 0..20 {
        for i in 0..20 {
            let x = -112.0 + (f64::from(i) + 0.5) * 0.05;
            let y = 34.0 - (f64::from(j) + 0.5) * 0.05;
            let col = ((x - r.envelope.min_x) / cw).floor() as i64;
            let row = ((r.envelope.max_y - y) / ch).floor() as i64;
            let theirs_v = r.value(col, row).unwrap();
            let ours_v = ours.values[j as usize * 20 + i as usize];
            if theirs_v >= 0.0 {
                assert_eq!(f64::from(ours_v), theirs_v, "cell {i},{j}");
                compared += 1;
            } else {
                assert!(ours_v.is_nan(), "cell {i},{j}");
            }
        }
    }
    assert!(compared > 300, "{compared}");
}

#[test]
fn the_real_file_by_ranges_costs_a_few_hundred_kilobytes() {
    let Some(bytes) = real_file() else {
        eprintln!("skipped: the one downloaded CHIRPS file is not here");
        return;
    };
    let mut http = Http::default();
    http.files.insert(V3.monthly_url(2020, 1), bytes);
    let s = run_plain(&http, &Fake::default(), Version::V3, (2020, 2020)).unwrap();
    let got = s.months[0].mean.unwrap();
    assert!((got - 35.0).abs() < 0.1, "{got}");
    // The tail is about 20 KB and 20 rows are 193 to 352 KB.
    let n = s.stats.counts.bytes;
    assert!(n > 100_000 && n < 450_000, "{n}");
    // Three requests for the file (header, tables, rows), one for each absent month.
    assert_eq!(http.log.borrow().len(), 3 + 11);
}
