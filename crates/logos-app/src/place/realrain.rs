//! Real places: the rain half of the data panel. CHIRPS monthly rain for the model's area,
//! fetched into `data/series/rain-monthly.csv` (with its dictionary) through
//! `logos_geo::place::chirps`. This file only shapes what the page speaks: the `want.rain`
//! request, the press (one per source, with the size estimate), the progress events
//! (`real-places-progress`, one item per source, unit `months`) and the credit line. The
//! reading, the pacing and the 429 back-off are the library's.
//!
//! The press is the authorization, as for elevation: nothing is requested until the page has
//! shown [`press`] and the user pressed it (`approved` names `chirps3` or `chirps2`).

use std::path::Path;

use crate::place::rainlayer;
use std::sync::atomic::AtomicBool;

use logos_geo::Envelope;
use logos_geo::place::chirps::{
    self, Clock, DICTIONARY_FILE, Job, Pace, Progress, RainError, SERIES_DIR, SERIES_FILE, Version,
};
use logos_geo::place::fetch::Transport;
use logos_geo::wind::dictionary::date_from_unix;
use serde::{Deserialize, Serialize};

/// The source ids the page uses for the rain offers (`app/src/datastep/catalog.json`).
pub const CHIRPS3: &str = "chirps3";
pub const CHIRPS2: &str = "chirps2";

/// `want.rain` as the page sends it: the source and the first and last year.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RainWant {
    pub source: String,
    pub from: i32,
    pub to: i32,
}

impl RainWant {
    pub fn version(&self) -> Result<Version, String> {
        match self.source.as_str() {
            CHIRPS3 => Ok(Version::V3),
            CHIRPS2 => Ok(Version::V2),
            other => Err(format!("\"{other}\" isn't a rain source")),
        }
    }

    pub fn years(&self) -> (i32, i32) {
        (self.from, self.to)
    }
}

/// One press for the plan, in the shape the page's plan reads (`source`, `title`, `license`,
/// `bytes`, `estimate`) with what the terms sheet shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RainPress {
    pub source: String,
    pub title: String,
    pub license: String,
    /// The middle of the size estimate. Always an estimate: the files are read in pieces and
    /// their sizes are not known before.
    pub bytes: Option<u64>,
    pub estimate: bool,
    /// "2.5 MB to 4.8 MB in 24 requests, about 2 h 10 min", and "(whole files: heavy)" for v2.
    pub size: String,
    pub host: String,
    pub credit: String,
    pub license_url: String,
    /// The plain note a version needs (v2 ends after December 2026).
    pub note: Option<String>,
    pub files: usize,
    pub requests: usize,
    /// v2 months can only be downloaded whole: the page says the rain is heavy.
    pub whole_files: bool,
    pub seconds: u64,
}

/// What the press says for `want` over `area` (degrees). Arithmetic only; nothing is asked of
/// the network. Refused, in words, when the area is outside the version's latitudes or the
/// years are not the version's.
pub fn press(want: &RainWant, area: Envelope) -> Result<RainPress, String> {
    if want.source == crate::place::gpccrain::ID {
        return crate::place::gpccrain::press(want, area);
    }
    let version = want.version()?;
    let src = chirps::source(version);
    src.covers(area).map_err(|e| e.to_string())?;
    check_years(want, src)?;
    let est = chirps::estimate(version, area, want.years(), &Pace::default());
    Ok(RainPress {
        source: want.source.clone(),
        title: src.name.to_string(),
        license: src.license.to_string(),
        bytes: Some((est.bytes_low + est.bytes_high) / 2),
        estimate: true,
        size: est.text(),
        host: src.host.to_string(),
        credit: src.credit.to_string(),
        license_url: src.license_url.to_string(),
        note: src.note.map(str::to_string),
        files: est.files,
        requests: est.requests,
        whole_files: est.whole_files,
        seconds: est.seconds,
    })
}

fn check_years(want: &RainWant, src: &chirps::Source) -> Result<(), String> {
    if want.from > want.to {
        return Err("The rain's first year is after its last.".to_string());
    }
    if want.from < src.first_year {
        return Err(format!(
            "{} starts in {}; the first year asked for is {}.",
            src.name, src.first_year, want.from
        ));
    }
    if want.to > chirps::LAST_YEAR {
        return Err(format!(
            "The rain's last year is {}; {} is the latest year accepted.",
            want.to,
            chirps::LAST_YEAR
        ));
    }
    Ok(())
}

/// A `real-places-progress` event for the rain item. `item` is the source id; `done` and
/// `total` count months.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RainEvent {
    pub job: u64,
    pub item: String,
    pub done: u64,
    pub total: u64,
    pub unit: &'static str,
    /// `running`, `waiting` (the server is busy: back-off), `done`, `failed` or `cancelled`.
    pub state: &'static str,
    pub reason: Option<String>,
    pub http: Option<u16>,
    pub wait_s: Option<u32>,
    pub try_n: Option<u32>,
    /// How many tries there are (the page may say "try 2 of 6").
    pub try_of: Option<u32>,
}

impl RainEvent {
    pub(crate) fn new(
        job: u64,
        item: &str,
        done: usize,
        total: usize,
        state: &'static str,
    ) -> RainEvent {
        RainEvent {
            job,
            item: item.to_string(),
            done: done as u64,
            total: total as u64,
            unit: "months",
            state,
            reason: None,
            http: None,
            wait_s: None,
            try_n: None,
            try_of: None,
        }
    }
}

/// How the rain ended.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RainResult {
    pub source: String,
    pub ok: bool,
    pub cancelled: bool,
    pub error: Option<String>,
    /// Files written, relative to the model's folder.
    pub files: Vec<String>,
    /// The credit line, as written to `data/ATTRIBUTION.md`.
    pub credit: Option<String>,
    pub months: usize,
    pub missing_months: usize,
    pub requests: u32,
    pub bytes: u64,
    /// First and last year of the series, for the rain table of the Data panel.
    pub years: Option<[i32; 2]>,
    /// The series is a layer of the model's world (`logos.toml`), so the model can read it.
    pub layer: bool,
    /// The model's code includes `rain.nls`: set by the host after the code edit.
    pub wired: bool,
    /// Why the model cannot read the rain yet, in words, when it cannot.
    pub read_note: Option<String>,
}

impl RainResult {
    pub(crate) fn failed(source: &str, error: String, cancelled: bool) -> RainResult {
        RainResult {
            source: source.to_string(),
            ok: false,
            cancelled,
            error: Some(error),
            files: Vec::new(),
            credit: None,
            months: 0,
            missing_months: 0,
            requests: 0,
            bytes: 0,
            years: None,
            layer: false,
            wired: false,
            read_note: None,
        }
    }
}

/// Fetches the rain of `want` for `area` into `folder`, reporting through `emit`. Ends with
/// exactly one event whose state is `done`, `failed` or `cancelled`. What was fetched before a
/// stop is kept in `data/series/rain-monthly.partial` and the next press resumes there.
#[allow(clippy::too_many_arguments)]
pub fn run(
    job: u64,
    cancel: &AtomicBool,
    want: &RainWant,
    area: Envelope,
    folder: &Path,
    transport: &dyn Transport,
    clock: &dyn Clock,
    pace: Pace,
    mut emit: impl FnMut(RainEvent),
) -> RainResult {
    if want.source == crate::place::gpccrain::ID {
        return crate::place::gpccrain::run(
            job, cancel, want, area, folder, transport, clock, pace, emit,
        );
    }
    let item = want.source.as_str();
    let total = ((i64::from(want.to) - i64::from(want.from) + 1).clamp(0, 10_000) as usize) * 12;
    let version = match want.version() {
        Ok(v) => v,
        Err(e) => return refuse(job, item, total, e, &mut emit),
    };
    if let Err(e) = check_years(want, chirps::source(version)) {
        return refuse(job, item, total, e, &mut emit);
    }
    emit(RainEvent::new(job, item, 0, total, "running"));
    let series_dir = folder.join(SERIES_DIR);
    let outcome = chirps::fetch_series(
        transport,
        clock,
        &Job {
            version,
            area,
            years: want.years(),
            pace,
            partial_dir: Some(&series_dir),
        },
        cancel,
        &mut |p: &Progress| match (p.waiting_secs, p.try_n) {
            // The server asked for a pause: say so, with the wait and the try.
            (Some(secs), Some(n)) => {
                let mut e = RainEvent::new(job, item, p.done, p.of, "waiting");
                e.http = p.http;
                e.wait_s = Some(secs.ceil() as u32);
                e.try_n = Some(n);
                e.try_of = Some(p.tries);
                emit(e);
            }
            // The plain pause between requests is not news.
            (Some(_), None) => {}
            (None, _) => emit(RainEvent::new(job, item, p.done, p.of, "running")),
        },
    );
    match outcome {
        Ok(series) => {
            let today = date_from_unix(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
            );
            if let Err(e) = chirps::write_series(folder, &series, &today) {
                return refuse(job, item, total, e.to_string(), &mut emit);
            }
            let credit = chirps::attribution_line(version, &today);
            if let Err(e) = add_credit(folder, version, &credit) {
                return refuse(job, item, total, e, &mut emit);
            }
            // The model reads the rain through a layer of its world: a model that has none
            // keeps the saved files, and the page says it cannot read them yet.
            let read_note = rainlayer::register(folder, &today).err();
            emit(RainEvent::new(job, item, total, total, "done"));
            RainResult {
                source: want.source.clone(),
                ok: true,
                cancelled: false,
                error: None,
                files: vec![
                    format!("{SERIES_DIR}/{SERIES_FILE}"),
                    format!("{SERIES_DIR}/{DICTIONARY_FILE}"),
                ],
                credit: Some(credit),
                months: series.months.len(),
                missing_months: series.months.iter().filter(|m| m.mean.is_none()).count(),
                requests: series.stats.counts.requests,
                bytes: series.stats.counts.bytes,
                years: Some([want.from, want.to]),
                layer: read_note.is_none(),
                wired: false,
                read_note,
            }
        }
        Err(RainError::Cancelled { done, of }) => {
            emit(RainEvent::new(job, item, done, of, "cancelled"));
            RainResult::failed(
                &want.source,
                "Stopped. What was downloaded is kept, and the next press continues from there."
                    .to_string(),
                true,
            )
        }
        Err(e) => {
            let mut ev = RainEvent::new(job, item, 0, total, "failed");
            ev.http = matches!(e, RainError::Busy(_)).then_some(429);
            ev.reason = Some(e.to_string());
            emit(ev);
            RainResult::failed(&want.source, e.to_string(), false)
        }
    }
}

pub(crate) fn refuse(
    job: u64,
    item: &str,
    total: usize,
    reason: String,
    emit: &mut impl FnMut(RainEvent),
) -> RainResult {
    let mut ev = RainEvent::new(job, item, 0, total, "failed");
    ev.reason = Some(reason.clone());
    emit(ev);
    RainResult::failed(item, reason, false)
}

const MARKER: &str = "<!-- logos-rain:";

/// Adds the rain's credit to `data/ATTRIBUTION.md` (made if the elevation did not make it),
/// replacing the rain section of an earlier fetch and leaving the other sections as they are.
fn add_credit(folder: &Path, version: Version, credit: &str) -> Result<(), String> {
    let source = chirps::source(version);
    write_credit(folder, source.id, credit, source.citation)
}

/// The same for any rain source: its id, the credit line and the citation.
pub(crate) fn write_credit(
    folder: &Path,
    id: &str,
    credit: &str,
    citation: &str,
) -> Result<(), String> {
    let dir = folder.join("data");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join("ATTRIBUTION.md");
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    // The rain's section is always the last one: everything from our marker on is the rain's.
    let kept = match old.find(MARKER) {
        Some(i) => old[..i].trim_end().to_string(),
        None => old.trim_end().to_string(),
    };
    let section = format!(
        "{MARKER}{id} -->
## Rainfall

{credit}

Citation: {citation}
"
    );
    let text = if kept.is_empty() {
        section
    } else {
        format!(
            "{kept}

{section}"
        )
    };
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::time::Duration;

    use super::*;
    use logos_geo::place::fetch::{ByteRange, FetchError, RangeBody};

    fn area() -> Envelope {
        Envelope::new(-0.52, -0.20, 38.60, 38.85)
    }

    fn want(source: &str, from: i32, to: i32) -> RainWant {
        RainWant {
            source: source.into(),
            from,
            to,
        }
    }

    /// A clock that moves only when slept on.
    #[derive(Default)]
    struct Quick(std::cell::Cell<Duration>);
    impl Clock for Quick {
        fn now(&self) -> Duration {
            self.0.get()
        }
        fn sleep(&self, d: Duration) {
            self.0.set(self.0.get() + d);
        }
    }

    /// A server that answers every ask the same way.
    struct Always(Result<(), FetchError>, RefCell<usize>);
    impl Transport for Always {
        fn head(&self, _: &str) -> Result<Option<u64>, FetchError> {
            Ok(None)
        }
        fn get(&self, _: &str) -> Result<Vec<u8>, FetchError> {
            Err(FetchError::NotFound)
        }
        fn post(&self, _: &str, _: &str, _: &str) -> Result<Vec<u8>, FetchError> {
            Err(FetchError::NotFound)
        }
        fn get_range(&self, _: &str, _: ByteRange) -> Result<RangeBody, FetchError> {
            *self.1.borrow_mut() += 1;
            match &self.0 {
                Ok(()) => Err(FetchError::NotFound),
                Err(FetchError::Busy(r)) => Err(FetchError::Busy(*r)),
                Err(_) => Err(FetchError::Other("down".into())),
            }
        }
    }

    #[test]
    fn the_pages_want_reads_with_its_rain() {
        let w: crate::place::realplaces::Want = serde_json::from_str(
            r#"{"elevation":true,"landCover":false,"waterways":false,
                "rain":{"source":"chirps3","from":1990,"to":2019}}"#,
        )
        .unwrap();
        assert!(w.elevation);
        assert_eq!(w.rain, Some(want("chirps3", 1990, 2019)));
        let none: crate::place::realplaces::Want =
            serde_json::from_str(r#"{"elevation":true,"rain":null}"#).unwrap();
        assert_eq!(none.rain, None);
    }

    #[test]
    fn the_press_has_the_pages_fields_and_the_estimate() {
        let p = press(&want("chirps3", 1990, 2019), area()).unwrap();
        assert_eq!(
            (p.source.as_str(), p.title.as_str()),
            ("chirps3", "CHIRPS v3.0")
        );
        assert!(p.license.contains("Creative Commons Attribution 4.0"));
        assert!(p.estimate && p.bytes.unwrap() > 1_000_000 && p.bytes.unwrap() < 200_000_000);
        assert_eq!((p.files, p.requests), (360, 720));
        assert!(!p.whole_files && p.note.is_none());
        assert!(p.credit.contains("10.15780/G2JQ0P"));
        let json = serde_json::to_value(&p).unwrap();
        for k in [
            "source",
            "title",
            "license",
            "bytes",
            "estimate",
            "licenseUrl",
            "wholeFiles",
        ] {
            assert!(json.get(k).is_some(), "{k}");
        }
        // v2 says it ends, and that its months come whole.
        let p2 = press(&want("chirps2", 1990, 2019), area()).unwrap();
        assert!(p2.whole_files && p2.note.unwrap().contains("ends after December 2026"));
        assert!(p2.size.contains("heavy"));
        assert!(p2.bytes.unwrap() > 4_000_000_000);
    }

    #[test]
    fn the_press_refuses_what_the_version_does_not_cover() {
        let alaska = Envelope::new(-150.0, -149.0, 61.0, 62.0);
        assert!(
            press(&want("chirps2", 2000, 2010), alaska)
                .unwrap_err()
                .contains("v3")
        );
        assert!(
            press(&want("chirps3", 1970, 2010), area())
                .unwrap_err()
                .contains("1981")
        );
        assert!(press(&want("chirps3", 2010, 2000), area()).is_err());
        assert!(press(&want("glo30", 2000, 2010), area()).is_err());
    }

    #[test]
    fn a_busy_server_is_reported_as_waiting_with_its_try_and_then_as_failed() {
        let dir = std::env::temp_dir().join(format!("logos-realrain-busy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let t = Always(Err(FetchError::Busy(None)), RefCell::new(0));
        let mut events = Vec::new();
        let pace = Pace {
            file_gap: Duration::ZERO,
            request_gap: Duration::ZERO,
            retries: 3,
            backoff: Duration::from_secs(1),
            ..Pace::default()
        };
        let r = run(
            7,
            &AtomicBool::new(false),
            &want("chirps3", 2020, 2020),
            area(),
            &dir,
            &t,
            &Quick::default(),
            pace,
            |e| events.push(e),
        );
        assert!(!r.ok && !r.cancelled);
        let waits: Vec<_> = events.iter().filter(|e| e.state == "waiting").collect();
        assert_eq!(waits.len(), 3, "{events:?}");
        assert_eq!(
            (waits[0].try_n, waits[0].try_of, waits[0].http),
            (Some(1), Some(3), Some(429))
        );
        assert_eq!(waits[0].wait_s, Some(1));
        assert_eq!(waits[1].wait_s, Some(2));
        let last = events.last().unwrap();
        assert_eq!(
            (last.state, last.http, last.item.as_str(), last.job),
            ("failed", Some(429), "chirps3", 7)
        );
        assert!(last.reason.as_ref().unwrap().contains("429"));
        assert!(events.iter().all(|e| e.unit == "months"));
        // The json is what the page reads.
        let j = serde_json::to_value(waits[0]).unwrap();
        assert_eq!(j["waitS"], 1);
        assert_eq!(j["tryN"], 1);
        assert_eq!(j["state"], "waiting");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cancel_ends_with_one_cancelled_event_and_nothing_added() {
        let dir =
            std::env::temp_dir().join(format!("logos-realrain-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let t = Always(Ok(()), RefCell::new(0));
        let cancel = AtomicBool::new(true);
        let mut events = Vec::new();
        let r = run(
            1,
            &cancel,
            &want("chirps3", 2020, 2020),
            area(),
            &dir,
            &t,
            &Quick::default(),
            Pace::default(),
            |e| events.push(e),
        );
        assert!(r.cancelled && !r.ok);
        assert_eq!(events.last().unwrap().state, "cancelled");
        assert_eq!(events.iter().filter(|e| e.state == "cancelled").count(), 1);
        assert!(!dir.join(SERIES_DIR).join(SERIES_FILE).exists());
        assert_eq!(*t.1.borrow(), 0, "nothing was asked for");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_estimate_follows_the_span_and_places_outside_the_coverage_are_refused_before_any_request()
     {
        // The standard normal period against the whole record: files, requests and time scale.
        let normals = press(&want("chirps3", 1991, 2020), area()).unwrap();
        let whole = press(&want("chirps3", 1981, 2025), area()).unwrap();
        assert_eq!((normals.files, normals.requests), (360, 720));
        assert_eq!((whole.files, whole.requests), (540, 1080));
        assert_eq!(normals.seconds * 3, whole.seconds * 2);
        assert!(normals.bytes.unwrap() < whole.bytes.unwrap());
        // Paris (48.8 to 49.0 N) is inside both versions' latitudes.
        let paris = Envelope::new(2.2, 2.5, 48.8, 49.0);
        assert!(press(&want("chirps3", 1991, 2020), paris).is_ok());
        assert!(press(&want("chirps2", 1991, 2020), paris).is_ok());
        // Reykjavik (64 N) is outside both: a plain refusal in words, and a run asks the server
        // for nothing and ends `failed`, never with an empty series.
        let reykjavik = Envelope::new(-22.0, -21.8, 64.1, 64.2);
        let words = press(&want("chirps3", 1991, 2020), reykjavik).unwrap_err();
        assert!(words.contains("covers 60 N to 60 S"), "{words}");
        let dir =
            std::env::temp_dir().join(format!("logos-realrain-outside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let t = Always(Ok(()), RefCell::new(0));
        let mut events = Vec::new();
        let r = run(
            3,
            &AtomicBool::new(false),
            &want("chirps3", 1991, 2020),
            reykjavik,
            &dir,
            &t,
            &Quick::default(),
            Pace::default(),
            |e| events.push(e),
        );
        assert!(!r.ok && r.files.is_empty());
        assert_eq!(events.last().unwrap().state, "failed");
        assert_eq!(*t.1.borrow(), 0, "no request was made");
        assert!(!dir.join("data/series/rain-monthly.csv").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_month_on_the_server_is_a_plain_failure() {
        let dir = std::env::temp_dir().join(format!("logos-realrain-none-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let t = Always(Ok(()), RefCell::new(0));
        let mut events = Vec::new();
        let r = run(
            2,
            &AtomicBool::new(false),
            &want("chirps3", 2020, 2020),
            area(),
            &dir,
            &t,
            &Quick::default(),
            Pace::default(),
            |e| events.push(e),
        );
        assert!(!r.ok);
        assert_eq!(events.last().unwrap().state, "failed");
        assert!(r.error.unwrap().contains("no month"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_credit_is_added_once_and_replaced_not_piled_up() {
        let dir =
            std::env::temp_dir().join(format!("logos-realrain-credit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        std::fs::write(
            dir.join("data/ATTRIBUTION.md"),
            "# Attribution\n\nElevation credit.\n",
        )
        .unwrap();
        add_credit(&dir, Version::V3, "Rain credit v3.").unwrap();
        add_credit(&dir, Version::V2, "Rain credit v2.").unwrap();
        let text = std::fs::read_to_string(dir.join("data/ATTRIBUTION.md")).unwrap();
        assert!(text.contains("Elevation credit."));
        assert!(
            text.contains("Rain credit v2.") && !text.contains("Rain credit v3."),
            "{text}"
        );
        assert_eq!(text.matches("## Rainfall").count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
