//! Real places: the host side of "get the land data for this place" (the data panel of the new
//! place page and the Landscape tab). It fetches real elevation, Copernicus
//! DEM GLO-30, into a model's folder: `data/elevation.asc`, its dictionary with the source,
//! license and credit line, `ATTRIBUTION.md`, and a `relief` layer in `logos.toml`.
//!
//! The press is the authorization: nothing is requested until the page has shown the plan
//! ([`plan`]: each source with its host, size, license and credit line) and the user pressed it
//! (`approved` names the sources). Summary and plan need no switch; there is none.
//!
//! An import runs on a thread of its own and is a job: it has a number, reports progress as
//! `real-places-progress` events, ends with one `real-places-done` event, and `cancel` stops it
//! inside the file it is on (what was downloaded of that file is kept to resume). The files are
//! streamed to disk in pieces, so a tile is never held in memory. All of the logic is in
//! `logos_geo::place`; this file supplies the network (`ureq`, the plain user agent `Logos`), the
//! job registry and the shapes the page reads.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use logos_geo::place::download::{DownloadError, FileTransport, Limits};
use logos_geo::place::dto::{
    self, ImportDto, ImportJob, Layers, PlanDto, PressDto, RegionSpec, SummaryDto,
};
use logos_geo::place::fetch::{ByteRange, FetchError, RangeBody, Transport};
use logos_geo::place::sources::USER_AGENT;

use crate::place::realrain::{self, RainPress, RainResult};
use serde::{Deserialize, Serialize};

/// The largest single file taken: a 1-degree elevation tile is 30 to 50 MB; the cap is for a
/// server that answers with something else.
const MOST_BYTES: u64 = 1_500_000_000;

/// What the page sends for the summary: an area and a patch size.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceRequest {
    pub region: RegionSpec,
    pub patch_size_m: f64,
    #[serde(default)]
    pub layers: Layers,
}

/// What the data are for: a model that is open, or one that is not made yet.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PlaceTarget {
    /// The open model: its area is the grid of its own `[landscape.place]`, its folder is where
    /// the model file is.
    Model { id: u64 },
    /// A model the Build step makes (the new place page asks for data before Create): the
    /// area as the picker has it, and the folder the model will live in, made when the data
    /// are written.
    #[serde(rename_all = "camelCase")]
    New {
        area: RegionSpec,
        patch_size_m: f64,
        folder: PathBuf,
    },
}

/// A target resolved to what the library takes.
pub struct Resolved {
    pub spec: RegionSpec,
    pub patch_size_m: f64,
    pub folder: PathBuf,
}

/// Resolves a target. `model_folder` gives the folder of an open model's file.
pub fn resolve(
    target: &PlaceTarget,
    model_folder: impl FnOnce(u64) -> Result<PathBuf, String>,
) -> Result<Resolved, String> {
    match target {
        PlaceTarget::Model { id } => {
            let folder = model_folder(*id)?;
            let (spec, patch_size_m) = dto::spec_of_model(&folder).map_err(|e| e.to_string())?;
            Ok(Resolved {
                spec,
                patch_size_m,
                folder,
            })
        }
        PlaceTarget::New {
            area,
            patch_size_m,
            folder,
        } => {
            // Check the area now, so a bad one is told before the page shows a plan.
            area.region().map_err(|e| e.to_string())?;
            Ok(Resolved {
                spec: area.clone(),
                patch_size_m: *patch_size_m,
                folder: folder.clone(),
            })
        }
    }
}

/// The source ids of the data panel's catalog (`app/src/datastep/catalog.json`) this module
/// serves. The rain sources (`chirps3`, `chirps2`) are another module's.
pub const GLO30: &str = "glo30";

/// The catalog ids of the two OpenStreetMap layers (the library's keys are the same words).
pub const OSM_ROADS: &str = "osm-roads";
pub const OSM_LAKES: &str = "osm-lakes";

/// The library's key for a catalog id.
fn library_key(offer: &str) -> Option<&'static str> {
    match offer {
        GLO30 => Some("copernicus-dem"),
        OSM_ROADS => Some("osm-roads"),
        OSM_LAKES => Some("osm-lakes"),
        _ => None,
    }
}

fn offer_id(key: &str) -> &str {
    if key == "copernicus-dem" { GLO30 } else { key }
}

/// What the page wants (`Want` of `app/src/newplace/logic.ts`). Elevation, roads and lakes are
/// served here; the other fields are read and left to their own modules.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Want {
    pub elevation: bool,
    pub land_cover: bool,
    pub waterways: bool,
    pub roads: bool,
    pub lakes: bool,
    pub rain: Option<realrain::RainWant>,
}

impl Want {
    fn layers(&self) -> Layers {
        Layers {
            elevation: self.elevation,
            roads: self.roads,
            lakes: self.lakes,
            ..Layers::default()
        }
    }

    /// Something this module fetches is wanted.
    fn any_land(&self) -> bool {
        self.elevation || self.roads || self.lakes
    }
}

pub fn summary(req: &PlaceRequest) -> Result<SummaryDto, String> {
    dto::summary(&req.region, req.patch_size_m, req.layers).map_err(|e| e.to_string())
}

/// One source on the press, as `FetchPlanDto` of `app/src/newplace/host.ts` has it, with the
/// host, credit line and license link the press card also shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Press {
    /// The catalog id (`glo30`).
    pub source: String,
    pub title: &'static str,
    pub license: &'static str,
    pub license_url: &'static str,
    pub credit: &'static str,
    pub host: &'static str,
    pub sends: &'static str,
    pub files: usize,
    /// The sizes the servers gave added up; `None` when no server gave one.
    pub bytes: Option<u64>,
    /// Some file's size was not given, so `bytes` is a lower bound.
    pub estimate: bool,
}

/// What the page shows before the press.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchPlanDto {
    pub presses: Vec<Press>,
    /// The rain's press, when the page asked for rain (`want.rain`): its size is an estimate.
    pub rain: Vec<RainPress>,
    pub total_bytes: u64,
    /// Files whose size the server did not give: the total is an estimate when above zero.
    pub unknown_count: usize,
    /// Tiles the provider does not have (open water, or withheld).
    pub absent: Vec<String>,
    pub notes: Vec<String>,
}

pub fn plan_dto(plan: PlanDto) -> FetchPlanDto {
    let presses: Vec<Press> = plan
        .presses
        .iter()
        .map(|p: &PressDto| Press {
            source: offer_id(p.key).to_string(),
            title: p.name,
            license: p.license,
            license_url: p.license_url,
            credit: p.credit,
            host: p.host,
            sends: p.sends,
            files: p.files,
            bytes: (p.unknown_files < p.files).then_some(p.bytes),
            estimate: p.unknown_files > 0,
        })
        .collect();
    FetchPlanDto {
        total_bytes: plan.presses.iter().map(|p| p.bytes).sum(),
        unknown_count: plan.presses.iter().map(|p| p.unknown_files).sum(),
        presses,
        rain: Vec::new(),
        absent: plan.absent,
        notes: plan.notes,
    }
}

/// Asks the servers how big the files are (a `HEAD` for each tile; nothing is downloaded), and
/// adds the rain's press when the page wants rain: its size is the library's estimate, since
/// the rain files are read in pieces (arithmetic, no request). With no elevation wanted there
/// is nothing to ask for the land.
pub fn plan(
    target: &Resolved,
    want: &Want,
    transport: &dyn Transport,
) -> Result<FetchPlanDto, String> {
    let mut out = if want.any_land() {
        dto::plan(&target.spec, want.layers(), transport)
            .map(plan_dto)
            .map_err(|e| e.to_string())?
    } else {
        FetchPlanDto {
            presses: Vec::new(),
            rain: Vec::new(),
            total_bytes: 0,
            unknown_count: 0,
            absent: Vec::new(),
            notes: Vec::new(),
        }
    };
    if let Some(rain) = want.rain.as_ref() {
        let area = target.spec.region().map_err(|e| e.to_string())?.bbox();
        let press = realrain::press(rain, area)?;
        out.total_bytes += press.bytes.unwrap_or(0);
        // The rain's size is not given by a server: the total is an estimate.
        out.unknown_count += 1;
        out.rain.push(press);
    }
    Ok(out)
}

// ------------------------------------------------------------------------------ the jobs

/// The running imports: each one's cancel flag, and the folders they write to (one import at a
/// time into a folder).
#[derive(Default)]
struct Registry {
    cancels: HashMap<u64, Arc<AtomicBool>>,
    folders: HashSet<PathBuf>,
}

static JOBS: LazyLock<Mutex<Registry>> = LazyLock::new(|| Mutex::new(Registry::default()));
static NEXT_JOB: AtomicU64 = AtomicU64::new(1);

/// A job's place in the registry, released when it is dropped, however the job ends (a panic
/// included).
#[derive(Debug)]
pub struct JobGuard {
    pub id: u64,
    pub cancel: Arc<AtomicBool>,
    folder: PathBuf,
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        let mut r = JOBS.lock().unwrap_or_else(|e| e.into_inner());
        r.cancels.remove(&self.id);
        r.folders.remove(&self.folder);
    }
}

/// Registers a job for `folder`, refusing a second one into the same folder.
pub fn begin(folder: &Path) -> Result<JobGuard, String> {
    let mut r = JOBS.lock().unwrap_or_else(|e| e.into_inner());
    let key = folder.to_path_buf();
    if !r.folders.insert(key.clone()) {
        return Err("The land data for this place is already being fetched.".into());
    }
    let id = NEXT_JOB.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    r.cancels.insert(id, cancel.clone());
    Ok(JobGuard {
        id,
        cancel,
        folder: key,
    })
}

/// Stops a job inside the file it is on. A job that has ended is not an error.
pub fn cancel(job: u64) {
    let r = JOBS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(c) = r.cancels.get(&job) {
        c.store(true, Ordering::Relaxed);
    }
}

/// How the job ended, the `real-places-done` event: `failed` names the sources that did not
/// arrive (none for a cancel).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finished {
    pub job: u64,
    pub ok: bool,
    pub cancelled: bool,
    pub failed: Vec<String>,
    pub error: Option<String>,
    pub result: Option<ImportDto>,
    pub folder: PathBuf,
    /// How the rain ended, when the job fetched rain.
    pub rain: Option<RainResult>,
    /// The catalog ids of the sources this job really wrote into the model's folder (`glo30` once its files are in, a rain
    /// source once its series is). The page shows a source as done only when it is named here.
    pub written: Vec<String>,
}

/// The `real-places-progress` event for one source: `item` is its catalog id, `done` and
/// `total` count `unit`, and `bytes` is all the bytes of this job so far.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub job: u64,
    pub item: String,
    pub done: u64,
    pub total: u64,
    pub unit: &'static str,
    /// `running`, `waiting` (a try failed; the next is in `wait_s`), `done`, `failed` or
    /// `cancelled`.
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_s: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub try_n: Option<u32>,
    /// Which file of how many, and its name (elevation has one file for each degree tile).
    pub file_index: usize,
    pub files: usize,
    pub file: String,
    pub bytes: u64,
}

/// Runs an import to its end. `approved` are the catalog ids the user pressed; only `glo30` is
/// served here, and with nothing of this module's wanted and approved the job ends at once.
/// Progress is passed on at most every 100 ms, and always when a file starts, waits or ends.
pub fn run(
    job: &JobGuard,
    target: &Resolved,
    want: &Want,
    approved: &[String],
    cache: &Path,
    transport: &dyn FileTransport,
    mut emit_progress: impl FnMut(Progress),
) -> Finished {
    let keys: Vec<String> = approved
        .iter()
        .filter_map(|a| library_key(a))
        .map(str::to_string)
        .collect();
    // What this job fetches: what the page wants and the user pressed (the press is the
    // authorization, so a layer wanted but not pressed is left out).
    let pressed = |id: &str| approved.iter().any(|a| a == id);
    let land = Want {
        elevation: want.elevation && pressed(GLO30),
        roads: want.roads && pressed(OSM_ROADS),
        lakes: want.lakes && pressed(OSM_LAKES),
        ..Want::default()
    };
    let names: Vec<String> = [
        (land.elevation, GLO30),
        (land.roads, OSM_ROADS),
        (land.lakes, OSM_LAKES),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, id)| id.to_string())
    .collect();
    let ended = |ok: bool, cancelled: bool, error: Option<String>, result: Option<ImportDto>| {
        // Named before `result` moves into the event: the layers are written when the import returned its result.
        let written = if ok && result.is_some() {
            names.clone()
        } else {
            Vec::new()
        };
        Finished {
            job: job.id,
            ok,
            cancelled,
            failed: if ok || cancelled {
                Vec::new()
            } else {
                names.clone()
            },
            error,
            result,
            folder: target.folder.clone(),
            rain: None,
            written,
        }
    };
    if !land.any_land() || keys.is_empty() {
        return ended(true, false, None, None);
    }
    let mut finished_bytes = 0u64;
    let (mut last_total, mut last_file) = (0u64, (0usize, 1usize, String::new()));
    let mut last_item = names.first().cloned().unwrap_or_default();
    let mut last = Instant::now()
        .checked_sub(Duration::from_secs(1))
        .unwrap_or_else(Instant::now);
    let result = dto::import(
        &ImportJob {
            spec: &target.spec,
            patch_size_m: target.patch_size_m,
            layers: land.layers(),
            approved: &keys,
            folder: &target.folder,
            cache,
            limits: Limits::default(),
        },
        transport,
        &job.cancel,
        |p| {
            let bytes = finished_bytes + p.done;
            if p.finished {
                finished_bytes += p.done;
            }
            let edge = p.finished || p.done == 0 || p.state == "waiting";
            last_total = bytes;
            last_file = (p.item, p.of, p.file.clone());
            last_item = offer_id(p.source).to_string();
            if edge || last.elapsed() >= Duration::from_millis(100) {
                last = Instant::now();
                emit_progress(Progress {
                    job: job.id,
                    item: offer_id(p.source).to_string(),
                    done: p.done,
                    total: p.total.unwrap_or(p.done),
                    unit: "bytes",
                    state: p.state,
                    reason: p.reason,
                    wait_s: p.wait_s,
                    try_n: p.try_n,
                    file_index: p.item,
                    files: p.of,
                    file: p.file,
                    bytes,
                });
            }
        },
    );
    let cancelled = job.cancel.load(Ordering::Relaxed);
    let closing = |state: &'static str, reason: Option<String>| Progress {
        job: job.id,
        item: last_item.clone(),
        done: last_total,
        total: last_total,
        unit: "bytes",
        state,
        reason,
        wait_s: None,
        try_n: None,
        file_index: last_file.0,
        files: last_file.1,
        file: last_file.2.clone(),
        bytes: last_total,
    };
    match result {
        Ok(r) => ended(true, false, None, Some(r)),
        Err(e) if cancelled => {
            emit_progress(closing("cancelled", None));
            let _ = e;
            ended(
                false,
                true,
                Some(
                    "Stopped. What was downloaded is kept, and nothing was added to the model."
                        .into(),
                ),
                None,
            )
        }
        Err(e) => {
            let text = e.to_string();
            emit_progress(closing("failed", Some(text.clone())));
            ended(false, false, Some(text), None)
        }
    }
}

/// Adds the rain to a job's end. The elevation part (`done`, from [`run`], or an empty one when
/// only rain was pressed) is kept; the rain runs after it unless the job was cancelled, into
/// the same folder under the same job number. `emit` hears the rain's events (state `waiting`
/// while the server is busy).
pub fn run_rain(
    job: &JobGuard,
    target: &Resolved,
    want: &realrain::RainWant,
    transport: &dyn Transport,
    mut done: Finished,
    emit: impl FnMut(realrain::RainEvent),
) -> Finished {
    if done.cancelled || job.cancel.load(Ordering::Relaxed) {
        done.cancelled = true;
        done.ok = false;
        return done;
    }
    let area = match target.spec.region() {
        Ok(r) => r.bbox(),
        Err(e) => {
            done.ok = false;
            done.error.get_or_insert(e.to_string());
            done.failed.push(want.source.clone());
            return done;
        }
    };
    let result = realrain::run(
        job.id,
        &job.cancel,
        want,
        area,
        &target.folder,
        transport,
        &logos_geo::place::chirps::SystemClock::default(),
        logos_geo::place::chirps::Pace::default(),
        emit,
    );
    if result.cancelled {
        done.cancelled = true;
    }
    if !result.ok {
        done.ok = false;
        // A stop the user asked for is not a failure: the page must not say the server did not answer.
        if !result.cancelled {
            done.failed.push(want.source.clone());
        }
        if done.error.is_none() {
            done.error = result.error.clone();
        }
    }
    if result.ok && !result.files.is_empty() {
        done.written.push(want.source.clone());
    }
    done.rain = Some(result);
    done
}

// ------------------------------------------------------------------------------ the network

/// The network: `ureq` with the plain user agent. A status of 403 or 404 on a `GET` or `HEAD`
/// is read as "no such file" (the open-data buckets answer 403 for a key that isn't there); on
/// a `POST` it is an error like any other.
pub struct UreqTransport {
    agent: ureq::Agent,
}

impl Default for UreqTransport {
    fn default() -> Self {
        UreqTransport {
            agent: ureq::Agent::config_builder()
                .user_agent(USER_AGENT)
                .timeout_connect(Some(Duration::from_secs(30)))
                // A tile takes as long as the connection needs: no overall limit, but a body
                // that has gone quiet for a minute is given up (the next try resumes it).
                .timeout_global(None)
                .timeout_recv_body(Some(Duration::from_secs(3600)))
                .build()
                .into(),
        }
    }
}

fn failed(url: &str, e: ureq::Error, lookup: bool) -> FetchError {
    match e {
        ureq::Error::StatusCode(403 | 404) if lookup => FetchError::NotFound,
        // The server asks for a pause (CHIRPS answers 429 after a few quick requests). ureq does
        // not hand over `Retry-After`, so no wait is given and the caller's back-off decides.
        ureq::Error::StatusCode(429 | 503) => FetchError::Busy(None),
        other => FetchError::Other(format!("{url}: {other}")),
    }
}

impl Transport for UreqTransport {
    fn head(&self, url: &str) -> Result<Option<u64>, FetchError> {
        let resp = self
            .agent
            .head(url)
            .call()
            .map_err(|e| failed(url, e, true))?;
        Ok(resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok()))
    }

    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        let mut resp = self
            .agent
            .get(url)
            .call()
            .map_err(|e| failed(url, e, true))?;
        resp.body_mut()
            .with_config()
            .limit(MOST_BYTES)
            .read_to_vec()
            .map_err(|e| FetchError::Other(format!("{url}: {e}")))
    }

    /// A `Range` request. Only a `206` is a range: a `200` means the server ignored the header and
    /// is sending the whole file, which this refuses rather than reads.
    fn get_range(&self, url: &str, range: ByteRange) -> Result<RangeBody, FetchError> {
        let spec = match range {
            ByteRange::From { start, len } => {
                format!(
                    "bytes={start}-{}",
                    start.saturating_add(len).saturating_sub(1)
                )
            }
            ByteRange::Tail { len } => format!("bytes=-{len}"),
        };
        let mut resp = self
            .agent
            .get(url)
            .header("range", &spec)
            .call()
            .map_err(|e| match e {
                // Only a 404 is a missing file. A 403 on a range is a rate limit or a firewall:
                // an error, never a month stored as missing.
                ureq::Error::StatusCode(404) => FetchError::NotFound,
                other => failed(url, other, false),
            })?;
        if resp.status().as_u16() != 206 {
            return Err(FetchError::Other(format!(
                "{url}: asked for {spec} and the server answered {} (it does not read byte ranges)",
                resp.status()
            )));
        }
        let total = resp
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit('/').next())
            .and_then(|v| v.parse::<u64>().ok());
        let bytes = resp
            .body_mut()
            .with_config()
            // A range asks for a few kilobytes to a few megabytes; the cap is for a server that
            // sends something else.
            .limit(64 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| FetchError::Other(format!("{url}: {e}")))?;
        Ok(RangeBody { bytes, total })
    }

    fn post(&self, url: &str, form: &str, user_agent: &str) -> Result<Vec<u8>, FetchError> {
        let mut resp = self
            .agent
            .post(url)
            .header("user-agent", user_agent)
            .header("content-type", "application/x-www-form-urlencoded")
            .send(form)
            .map_err(|e| failed(url, e, false))?;
        resp.body_mut()
            .with_config()
            .limit(MOST_BYTES)
            .read_to_vec()
            .map_err(|e| FetchError::Other(format!("{url}: {e}")))
    }
}

impl FileTransport for UreqTransport {
    fn get_to_file(
        &self,
        url: &str,
        part: &Path,
        resume_from: u64,
        cancel: &AtomicBool,
        on_bytes: &mut dyn FnMut(u64),
    ) -> Result<u64, DownloadError> {
        let other = |m: String| DownloadError::Failed(FetchError::Other(m));
        if cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        let mut req = self.agent.get(url);
        if resume_from > 0 {
            req = req.header("Range", format!("bytes={resume_from}-"));
        }
        let mut resp = match req.call() {
            Ok(r) => r,
            // The server will not give the rest of a file it no longer has the start of.
            Err(ureq::Error::StatusCode(416)) => {
                let _ = std::fs::remove_file(part);
                return Err(other(format!(
                    "{url}: the server refused to resume; starting over"
                )));
            }
            Err(e) => return Err(DownloadError::Failed(failed(url, e, true))),
        };
        // 206: the rest, to append. 200: the whole file again (the server ignored the range).
        let resumed = resume_from > 0 && resp.status().as_u16() == 206;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(!resumed)
            .append(resumed)
            .open(part)
            .map_err(|e| other(format!("{}: {e}", part.display())))?;
        let mut done = if resumed { resume_from } else { 0 };
        let mut body = resp.body_mut().with_config().limit(MOST_BYTES).reader();
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = file.flush();
                return Err(DownloadError::Cancelled);
            }
            let n = body
                .read(&mut buf)
                .map_err(|e| other(format!("{url}: {e}")))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])
                .map_err(|e| other(format!("{}: {e}", part.display())))?;
            done += n as u64;
            on_bytes(done);
        }
        file.flush()
            .map_err(|e| other(format!("{}: {e}", part.display())))?;
        Ok(done)
    }
}

#[cfg(test)]
mod tests;
