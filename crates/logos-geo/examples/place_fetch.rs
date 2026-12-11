//! Fetches a real place without the app: prints the plan (each source named, with sizes from
//! HEAD requests) and, only with `--yes`, fetches and writes the model's folder.
//!
//! `cargo run --release -p logos-geo --example place_fetch -- --bbox W,S,E,N --patch 30 \
//!   --out <model folder> [--cache <folder>] [--layers elevation,waterways] [--yes]`
//!
//! Layers: elevation, land-cover, waterways, roads, lakes (default: elevation,waterways).
//! `--bbox` is decimal degrees west,south,east,north. Without `--yes` nothing is downloaded
//! beyond the HEAD requests of the plan. Keyless public sources only; one request at a time;
//! user agent `Logos`.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use logos_geo::place::download::{FileTransport, Limits};
use logos_geo::place::fetch::{self, FetchError, Progress, Transport, Want, human_bytes};
use logos_geo::place::import::{self, Options};
use logos_geo::place::region::Region;
use logos_geo::place::sources::USER_AGENT;

const MOST_BYTES: u64 = 1_500_000_000;

struct Http {
    agent: ureq::Agent,
}

fn failed(url: &str, e: ureq::Error) -> FetchError {
    match e {
        ureq::Error::StatusCode(403 | 404) => FetchError::NotFound,
        other => FetchError::Other(format!("{url}: {other}")),
    }
}

// The default writes the whole answer to disk; the example is not the app.
impl FileTransport for Http {}

impl Transport for Http {
    fn head(&self, url: &str) -> Result<Option<u64>, FetchError> {
        let r = self.agent.head(url).call().map_err(|e| failed(url, e))?;
        Ok(r.headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok()))
    }
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        let mut r = self.agent.get(url).call().map_err(|e| failed(url, e))?;
        r.body_mut()
            .with_config()
            .limit(MOST_BYTES)
            .read_to_vec()
            .map_err(|e| FetchError::Other(format!("{url}: {e}")))
    }
    fn post(&self, url: &str, form: &str, user_agent: &str) -> Result<Vec<u8>, FetchError> {
        let mut r = self
            .agent
            .post(url)
            .header("user-agent", user_agent)
            .header("content-type", "application/x-www-form-urlencoded")
            .send(form)
            .map_err(|e| failed(url, e))?;
        r.body_mut()
            .with_config()
            .limit(MOST_BYTES)
            .read_to_vec()
            .map_err(|e| FetchError::Other(format!("{url}: {e}")))
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let arg = |k: &str| {
        a.iter()
            .position(|x| x == k)
            .and_then(|i| a.get(i + 1))
            .cloned()
    };
    let bbox: Vec<f64> = arg("--bbox")
        .expect("--bbox W,S,E,N")
        .split(',')
        .map(|v| v.trim().parse().expect("a number"))
        .collect();
    assert_eq!(bbox.len(), 4, "--bbox W,S,E,N");
    let patch: f64 = arg("--patch").map_or(30.0, |v| v.parse().expect("--patch meters"));
    let out = PathBuf::from(arg("--out").expect("--out <model folder>"));
    let cache = arg("--cache")
        .map(PathBuf::from)
        .unwrap_or_else(|| out.join(".fetch-cache"));
    let layers = arg("--layers").unwrap_or_else(|| "elevation,waterways".into());
    let has = |k: &str| layers.split(',').any(|l| l.trim() == k);
    let want = Want {
        elevation: has("elevation"),
        land_cover: has("land-cover"),
        waterways: has("waterways"),
        roads: has("roads"),
        lakes: has("lakes"),
    };
    let yes = a.iter().any(|x| x == "--yes");

    let region = Region::rectangle(bbox[0], bbox[1], bbox[2], bbox[3]).expect("a valid region");
    let grid = region.patch_grid(patch).expect("a patch grid");
    println!(
        "Region: {:.4}..{:.4} E, {:.4}..{:.4} N, {:.1} km2, UTM zone {}{}, {} x {} patches of {} m",
        bbox[0],
        bbox[2],
        bbox[1],
        bbox[3],
        region.area_m2().unwrap() / 1e6,
        region.utm_zone().0,
        if region.utm_zone().1 { "S" } else { "N" },
        grid.width,
        grid.height,
        patch
    );
    let http = Http {
        agent: ureq::Agent::config_builder()
            .user_agent(USER_AGENT)
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_global(Some(Duration::from_secs(900)))
            .build()
            .into(),
    };
    let plan = fetch::plan(region.bbox(), want, &http).expect("the plan");
    for p in plan.presses() {
        println!(
            "Source: {} ({}); sends {}; license {}; {} file(s), {}",
            p.name,
            p.host,
            p.sends,
            p.license,
            p.files,
            p.size_text()
        );
    }
    for i in &plan.items {
        println!("  {} <- {} ({:?})", i.file_name, i.url, i.size);
    }
    for x in &plan.absent {
        println!("  absent: {} ({:?})", x.file_name, x.source);
    }
    if !yes {
        println!(
            "Plan only. Add --yes to fetch these into {}.",
            out.display()
        );
        return;
    }
    let approved = plan.sources();
    let cancel = AtomicBool::new(false);
    let report = import::run(
        &Options {
            region: &region,
            patch_size_m: patch,
            want,
            approved: &approved,
            folder: &out,
            cache: &cache,
            limits: Limits::default(),
        },
        &http,
        &cancel,
        |p| match p {
            Progress::Starting { index, of, item } => {
                println!("[{}/{}] fetching {}", index + 1, of, item.url)
            }
            Progress::Bytes { .. } | Progress::Waiting { .. } => {}
            Progress::Done { fetched, .. } => println!(
                "  done {} ({}, sha256 {})",
                fetched.file_name,
                human_bytes(fetched.bytes),
                fetched.sha256
            ),
        },
    )
    .expect("the import");
    println!(
        "Imported: {} downloaded ({}), {} from cache",
        report.downloaded_files,
        human_bytes(report.downloaded_bytes),
        report.from_cache
    );
    for n in report.notes {
        println!("Note: {n}");
    }
}
