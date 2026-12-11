//! Fetches the monthly CHIRPS rain of an area into a model folder, through `curl`, with the
//! pauses and back-off of `place::chirps`. A development check, not the app's transport.
//!
//! ```text
//! cargo run -p logos-geo --release --example chirps_fetch -- \
//!     3 -112 -111 33 34 2020 2020 OUT_DIR
//! ```
//!
//! Arguments: version (2 or 3), west, east, south, north (degrees), first year, last year, the
//! model folder to write `data/series/rain-monthly.csv` (and its dictionary) into. Set
//! `CHIRPS_FILE_GAP` and `CHIRPS_REQUEST_GAP` (seconds) to change the pauses. It is polite by
//! default: 10 s before each file and 2 s between a file's requests.

use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use logos_geo::Envelope;
use logos_geo::place::chirps::{self, Job, Pace, SystemClock, Version};
use logos_geo::place::fetch::{ByteRange, FetchError, RangeBody, Transport, human_bytes};
use logos_geo::wind::dictionary::date_from_unix;

const USER_AGENT: &str = "logos-geo-example (curl)";

struct Curl;

struct Answer {
    status: u32,
    headers: String,
    body: Vec<u8>,
}

impl Curl {
    fn run(url: &str, range: Option<&str>) -> std::result::Result<Answer, FetchError> {
        let mut cmd = Command::new("curl");
        cmd.args(["-sS", "-i", "--max-time", "600", "-A", USER_AGENT]);
        if let Some(r) = range {
            cmd.args(["-r", r]);
        }
        let out = cmd
            .arg(url)
            .output()
            .map_err(|e| FetchError::Other(format!("curl did not start: {e}")))?;
        if !out.status.success() {
            return Err(FetchError::Other(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ));
        }
        let all = out.stdout;
        let end = all
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .ok_or_else(|| FetchError::Other("no HTTP headers in the answer".to_string()))?;
        let headers = String::from_utf8_lossy(&all[..end]).to_string();
        let status = headers
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
            .unwrap_or(0);
        Ok(Answer {
            status,
            headers,
            body: all[end + 4..].to_vec(),
        })
    }

    fn header(a: &Answer, name: &str) -> Option<String> {
        a.headers.lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case(name).then(|| v.trim().to_string())
        })
    }

    fn check(a: &Answer, ok: &[u32]) -> std::result::Result<(), FetchError> {
        match a.status {
            s if ok.contains(&s) => Ok(()),
            404 => Err(FetchError::NotFound),
            429 | 503 => Err(FetchError::Busy(
                Curl::header(a, "retry-after").and_then(|v| v.parse().ok()),
            )),
            s => Err(FetchError::Other(format!("the server answered {s}"))),
        }
    }
}

impl Transport for Curl {
    fn head(&self, _url: &str) -> std::result::Result<Option<u64>, FetchError> {
        Ok(None)
    }

    fn get(&self, url: &str) -> std::result::Result<Vec<u8>, FetchError> {
        let a = Curl::run(url, None)?;
        Curl::check(&a, &[200])?;
        Ok(a.body)
    }

    fn post(&self, _: &str, _: &str, _: &str) -> std::result::Result<Vec<u8>, FetchError> {
        Err(FetchError::Other("not used here".to_string()))
    }

    fn get_range(&self, url: &str, range: ByteRange) -> std::result::Result<RangeBody, FetchError> {
        let spec = match range {
            ByteRange::From { start, len } => format!("{start}-{}", start + len - 1),
            ByteRange::Tail { len } => format!("-{len}"),
        };
        let a = Curl::run(url, Some(&spec))?;
        // A 200 means the server ignored the range and sent the whole file: not a range.
        Curl::check(&a, &[206])?;
        let total = Curl::header(&a, "content-range")
            .and_then(|v| v.rsplit('/').next()?.parse::<u64>().ok());
        Ok(RangeBody {
            bytes: a.body,
            total,
        })
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 8 {
        eprintln!("usage: chirps_fetch VERSION WEST EAST SOUTH NORTH FIRST_YEAR LAST_YEAR OUT_DIR");
        std::process::exit(2);
    }
    let num = |i: usize| -> f64 { args[i].parse().expect("a number") };
    let version = if args[0] == "2" {
        Version::V2
    } else {
        Version::V3
    };
    let area = Envelope::new(num(1), num(2), num(3), num(4));
    let years = (num(5) as i32, num(6) as i32);
    let secs = |name: &str, default: u64| {
        Duration::from_secs(
            std::env::var(name)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(default),
        )
    };
    let pace = Pace {
        file_gap: secs("CHIRPS_FILE_GAP", 10),
        request_gap: secs("CHIRPS_REQUEST_GAP", 2),
        ..Pace::default()
    };
    let out_dir = Path::new(&args[7]);
    let est = chirps::estimate(version, area, years, &pace);
    eprintln!("{}", chirps::source(version).press_text());
    eprintln!("Will fetch: {}", est.text());
    let job = Job {
        version,
        area,
        years,
        pace,
        partial_dir: Some(&out_dir.join(chirps::SERIES_DIR)),
    };
    // CHIRPS_MAX_MONTHS=1 stops after that many months (a small live check; the partial file
    // keeps them).
    let max: Option<usize> = std::env::var("CHIRPS_MAX_MONTHS")
        .ok()
        .and_then(|v| v.parse().ok());
    let cancel = AtomicBool::new(false);
    let series = chirps::fetch_series(&Curl, &SystemClock::default(), &job, &cancel, &mut |p| {
        if p.waiting_secs.is_none() && max.is_some_and(|m| p.done >= m) {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        match p.waiting_secs {
            Some(s) => eprintln!("  waiting {s:.0} s ({} of {})", p.done, p.of),
            None => eprintln!(
                "  {:04}-{:02} done ({} of {}, {} requests, {})",
                p.year,
                p.month,
                p.done,
                p.of,
                p.requests,
                human_bytes(p.bytes)
            ),
        }
    })
    .unwrap_or_else(|e| {
        eprintln!("error: {e}");
        std::process::exit(1);
    });
    let today = date_from_unix(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    );
    let written = chirps::write_series(out_dir, &series, &today).expect("written");
    eprintln!(
        "{} months, {} requests, {} downloaded, {} cells; wrote {}",
        series.months.len(),
        series.stats.counts.requests,
        human_bytes(series.stats.counts.bytes),
        series.cols * series.rows,
        written.csv.display()
    );
    print!("{}", series.csv());
}
