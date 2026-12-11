//! Fetching wind records: named, opt-in presses over the same [`Transport`] as the other
//! real-place fetches (`place::fetch`), with a cache that works offline and pinned files.
//!
//! The flow is the other fetchers': [`plan`] says what would be fetched, from where and under
//! which license, without fetching any data; [`WindPlan::approve`] turns the presses the user
//! made into an [`Approved`]; [`fetch`] gets only those, checks each against its pin, and gives
//! the bytes with their SHA-256. A wind press sends a station's identifier (or a point) and a
//! period, never more.
//!
//! [`CachedTransport`] wraps any transport: it answers from a folder when it can and records
//! what it fetched, so a second plan of the same request needs no network, and a project
//! opened offline replays. A miss while offline is an error that says what is missing; nothing
//! is substituted.
//!
//! This module opens no connection: the app supplies the transport.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::place::fetch::{FetchError, Size, Transport, human_bytes, sha256_hex};
use crate::wind::series::Place;
use crate::wind::sources::{self, WindSource, WindSourceInfo};
use crate::{Error, Result};

// ---- The cache ---------------------------------------------------------------------------------

/// A transport with no network: every request fails. Wrapped in a [`CachedTransport`] it is a
/// project opened offline.
#[derive(Clone, Copy, Debug, Default)]
pub struct Offline;

impl Transport for Offline {
    fn head(&self, _url: &str) -> std::result::Result<Option<u64>, FetchError> {
        Err(FetchError::Other("the network is off".into()))
    }

    fn get(&self, _url: &str) -> std::result::Result<Vec<u8>, FetchError> {
        Err(FetchError::Other("the network is off".into()))
    }

    fn post(
        &self,
        _url: &str,
        _form: &str,
        _user_agent: &str,
    ) -> std::result::Result<Vec<u8>, FetchError> {
        Err(FetchError::Other("the network is off".into()))
    }
}

/// One answer the cache gave or kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheEntry {
    /// `GET` or `POST`.
    pub method: &'static str,
    pub url: String,
    /// The form of a post; empty for a get.
    pub form: String,
    pub bytes: u64,
    pub sha256: String,
    /// The answer was in the folder; nothing was sent.
    pub from_cache: bool,
}

/// A transport that keeps every answer in a folder and answers from it when it can.
///
/// An answer is kept under the SHA-256 of its request (the method, the address and, for a
/// post, the form text), as `<hash>.body`, with `<hash>.request` beside it holding the request
/// in words, so that a person can see what a file is. `head` is answered from a kept answer's
/// size and is otherwise passed on without being kept.
pub struct CachedTransport<T> {
    inner: T,
    dir: PathBuf,
    log: RefCell<Vec<CacheEntry>>,
}

impl<T: Transport> CachedTransport<T> {
    /// `inner` behind a cache in the folder `dir` (made when something is first kept).
    pub fn new(inner: T, dir: &Path) -> CachedTransport<T> {
        CachedTransport {
            inner,
            dir: dir.to_path_buf(),
            log: RefCell::new(Vec::new()),
        }
    }

    /// Every answer given since this transport was made, in order.
    pub fn log(&self) -> Vec<CacheEntry> {
        self.log.borrow().clone()
    }

    fn key(method: &str, url: &str, form: &str) -> String {
        sha256_hex(format!("{method} {url}\n{form}").as_bytes())
    }

    fn body_path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.body"))
    }

    fn answer(
        &self,
        method: &'static str,
        url: &str,
        form: &str,
        ask: impl FnOnce() -> std::result::Result<Vec<u8>, FetchError>,
    ) -> std::result::Result<Vec<u8>, FetchError> {
        let key = Self::key(method, url, form);
        let path = self.body_path(&key);
        let (data, from_cache) = match std::fs::read(&path) {
            Ok(data) => (data, true),
            Err(_) => {
                let data = ask().map_err(|e| match e {
                    FetchError::NotFound => FetchError::NotFound,
                    busy @ FetchError::Busy(_) => busy,
                    FetchError::Other(message) => FetchError::Other(format!(
                        "{url} is not in the cache ({}), and {message}",
                        self.dir.display()
                    )),
                })?;
                let keep = || -> std::io::Result<()> {
                    std::fs::create_dir_all(&self.dir)?;
                    let part = path.with_extension("part");
                    std::fs::write(&part, &data)?;
                    std::fs::rename(&part, &path)?;
                    std::fs::write(
                        self.dir.join(format!("{key}.request")),
                        format!("{method} {url}\n{form}\n"),
                    )
                };
                keep().map_err(|e| {
                    FetchError::Other(format!("can't keep {url} in {}: {e}", self.dir.display()))
                })?;
                (data, false)
            }
        };
        self.log.borrow_mut().push(CacheEntry {
            method,
            url: url.to_string(),
            form: form.to_string(),
            bytes: data.len() as u64,
            sha256: sha256_hex(&data),
            from_cache,
        });
        Ok(data)
    }
}

impl<T: Transport> Transport for CachedTransport<T> {
    fn head(&self, url: &str) -> std::result::Result<Option<u64>, FetchError> {
        match std::fs::metadata(self.body_path(&Self::key("GET", url, ""))) {
            Ok(meta) => Ok(Some(meta.len())),
            Err(_) => self.inner.head(url),
        }
    }

    fn get(&self, url: &str) -> std::result::Result<Vec<u8>, FetchError> {
        self.answer("GET", url, "", || self.inner.get(url))
    }

    fn post(
        &self,
        url: &str,
        form: &str,
        user_agent: &str,
    ) -> std::result::Result<Vec<u8>, FetchError> {
        self.answer("POST", url, form, || self.inner.post(url, form, user_agent))
    }
}

// ---- Pins --------------------------------------------------------------------------------------

/// The SHA-256 a model's files are pinned at, by file name: what `logos.toml` records for a
/// reproducible model. A pinned file that comes back different is refused.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pins(pub BTreeMap<String, String>);

impl Pins {
    pub fn pin(&mut self, file_name: &str, sha256: &str) {
        self.0.insert(file_name.to_string(), sha256.to_lowercase());
    }

    /// Refuses `data` if `file_name` is pinned at another hash, showing both.
    pub fn check(&self, file_name: &str, data: &[u8]) -> Result<()> {
        let Some(pinned) = self.0.get(file_name) else {
            return Ok(());
        };
        let found = sha256_hex(data);
        if *pinned == found {
            Ok(())
        } else {
            Err(Error::Invalid(format!(
                "{file_name} is pinned at SHA-256 {pinned}, and what was fetched has {found}: \
                 the source's file has changed, or this is not the same file. It was not used."
            )))
        }
    }
}

// ---- Plan, approve, fetch ----------------------------------------------------------------------

/// What wind to get: a station's record over whole years.
#[derive(Clone, Debug, PartialEq)]
pub struct WindRequest {
    pub source: WindSource,
    /// The source's identifier of the station.
    pub station: String,
    /// Where the station is, for the series and the distance line.
    pub place: Place,
    /// The first and last year, inclusive.
    pub years: (i32, i32),
}

/// One file to fetch.
#[derive(Clone, Debug, PartialEq)]
pub struct WindItem {
    pub source: WindSource,
    pub station: String,
    pub place: Place,
    pub years: (i32, i32),
    pub url: String,
    /// The file's name in the model's data folder.
    pub file_name: String,
    pub size: Size,
}

/// A source the plan could not use, and why, for the greyed presses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Greyed {
    pub source: WindSource,
    pub why: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindPlan {
    pub items: Vec<WindItem>,
    pub greyed: Vec<Greyed>,
}

/// Items the user said yes to. Only [`WindPlan::approve`] makes one.
#[derive(Clone, Debug)]
pub struct Approved {
    items: Vec<WindItem>,
}

impl Approved {
    pub fn items(&self) -> &[WindItem] {
        &self.items
    }
}

/// A fetched file.
#[derive(Clone, Debug, PartialEq)]
pub struct FetchedWind {
    pub item: WindItem,
    pub data: Vec<u8>,
    pub bytes: u64,
    pub sha256: String,
}

/// `dodge-city` for "Dodge City Regional Airport, KS US": letters and digits, lower case, the
/// rest as single hyphens.
pub fn file_slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    slug.trim_end_matches('-').to_string()
}

/// Says what each request would fetch, asking the servers only for sizes. A source that needs
/// a key, or that this crate can't read yet, is greyed with the reason and never planned.
pub fn plan(requests: &[WindRequest], transport: &dyn Transport) -> Result<WindPlan> {
    let mut plan = WindPlan::default();
    for request in requests {
        let source = sources::info(request.source);
        if request.years.0 > request.years.1 {
            return Err(Error::Invalid(format!(
                "the first year, {}, is after the last, {}",
                request.years.0, request.years.1
            )));
        }
        if source.needs_key {
            plan.greyed.push(Greyed {
                source: request.source,
                why: format!("Bring your own key. {}.", source.key_note),
            });
            continue;
        }
        // The files of the request: one for a station's daily record, one a year for its
        // hourly record.
        let files: Vec<(String, (i32, i32), &'static str)> = match request.source {
            WindSource::GhcnDaily => vec![(
                sources::ghcn_daily_url(&request.station, request.years.0, request.years.1),
                request.years,
                "csv",
            )],
            WindSource::Ghcnh => (request.years.0..=request.years.1)
                .map(|year| {
                    (
                        sources::ghcnh_year_url(&request.station, year),
                        (year, year),
                        "psv",
                    )
                })
                .collect(),
            _ => {
                plan.greyed.push(Greyed {
                    source: request.source,
                    why: format!("{} can't be fetched by this version yet.", source.name),
                });
                continue;
            }
        };
        for (url, years, ending) in files {
            // A query's answer has no size until it is made; a server that won't say is no
            // error. A year the hourly record doesn't have is left out, and said.
            let size = match transport.head(&url) {
                Ok(Some(bytes)) => Size::Known(bytes),
                Err(FetchError::NotFound) if request.source == WindSource::Ghcnh => {
                    plan.greyed.push(Greyed {
                        source: request.source,
                        why: format!(
                            "{} has no file for {} at {}.",
                            source.name, years.0, request.place.name
                        ),
                    });
                    continue;
                }
                _ => Size::Unknown,
            };
            plan.items.push(WindItem {
                source: request.source,
                station: request.station.clone(),
                place: request.place.clone(),
                years,
                file_name: format!(
                    "wind_{}_{}_{}_{}.source.{ending}",
                    sources::slug(request.source),
                    file_slug(&request.place.name),
                    years.0,
                    years.1
                ),
                url,
                size,
            });
        }
    }
    Ok(plan)
}

impl WindItem {
    /// The words on the press: "NOAA GHCN-Daily, a weather station's daily wind at Dodge City,
    /// 2013 to 2022, 1.2 MB".
    pub fn press(&self) -> String {
        let source: &WindSourceInfo = sources::info(self.source);
        let size = match self.size {
            Size::Known(bytes) => human_bytes(bytes),
            Size::Unknown => "size not given".to_string(),
        };
        let years = if self.years.0 == self.years.1 {
            self.years.0.to_string()
        } else {
            format!("{} to {}", self.years.0, self.years.1)
        };
        format!(
            "{}, {} at {}, {years}, {size}",
            source.name, source.kind, self.place.name
        )
    }
}

impl WindPlan {
    /// The items of the sources the user pressed.
    pub fn approve(&self, pressed: &[WindSource]) -> Approved {
        Approved {
            items: self
                .items
                .iter()
                .filter(|item| pressed.contains(&item.source))
                .cloned()
                .collect(),
        }
    }
}

/// Gets what the user approved. Each file is checked against its pin before it is given;
/// `cancel` is checked before each file. With a [`CachedTransport`] a file already fetched is
/// read from its folder.
pub fn fetch(
    approved: &Approved,
    transport: &dyn Transport,
    pins: &Pins,
    cancel: &AtomicBool,
) -> Result<Vec<FetchedWind>> {
    let mut out = Vec::new();
    for item in approved.items() {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Invalid(format!(
                "cancelled after {} of {} files; what was fetched is kept",
                out.len(),
                approved.items().len()
            )));
        }
        let data = transport
            .get(&item.url)
            .map_err(|e| Error::Invalid(format!("{}: {e}", item.url)))?;
        pins.check(&item.file_name, &data)?;
        out.push(FetchedWind {
            item: item.clone(),
            bytes: data.len() as u64,
            sha256: sha256_hex(&data),
            data,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::fetch::fake::Fixtures;
    use crate::wind::sources::{ghcn_daily_url, read_ghcn_daily};

    const DAILY: &str = "\"STATION\",\"NAME\",\"DATE\",\"AWND\",\"WDF2\"\n\
                         \"USW00013985\",\"DODGE CITY REGIONAL AIRPORT, KS US\",\"2013-01-01\",\"3.2\",\"360\"\n";

    fn dodge() -> Place {
        Place::new("Dodge City", 37.77, -99.97)
    }

    fn request(source: WindSource) -> WindRequest {
        WindRequest {
            source,
            station: "USW00013985".into(),
            place: dodge(),
            years: (2013, 2022),
        }
    }

    fn network() -> Fixtures {
        let mut fixtures = Fixtures::default();
        fixtures.files.insert(
            ghcn_daily_url("USW00013985", 2013, 2022),
            DAILY.as_bytes().to_vec(),
        );
        fixtures
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "logos-geo-wind-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_plan_names_its_presses_and_fetches_nothing() {
        let network = network();
        let requests = [
            request(WindSource::GhcnDaily),
            request(WindSource::Era5),
            request(WindSource::Reanalysis20c),
        ];
        let plan = plan(&requests, &network).unwrap();
        assert!(network.gets.borrow().is_empty());
        assert_eq!(plan.items.len(), 1);
        let item = &plan.items[0];
        assert_eq!(
            item.file_name,
            "wind_ghcn-daily_dodge-city_2013_2022.source.csv"
        );
        assert_eq!(
            item.press(),
            format!(
                "NOAA GHCN-Daily, a weather station's daily wind at Dodge City, 2013 to 2022, {} bytes",
                DAILY.len()
            )
        );
        // The source with a key is greyed with a line about the key; the one not built says so.
        assert_eq!(plan.greyed.len(), 2);
        assert_eq!(plan.greyed[0].source, WindSource::Era5);
        assert!(plan.greyed[0].why.starts_with("Bring your own key."));
        assert!(plan.greyed[1].why.contains("can't be fetched"));
        // Only what was pressed is approved.
        assert!(plan.approve(&[]).items().is_empty());
        assert!(plan.approve(&[WindSource::Era5]).items().is_empty());
        assert_eq!(plan.approve(&[WindSource::GhcnDaily]).items().len(), 1);
        // A server that doesn't give a size is no error.
        let mut shy = network;
        shy.hide_sizes = true;
        let plan = super::plan(&requests[..1], &shy).unwrap();
        assert_eq!(plan.items[0].size, Size::Unknown);
        assert!(plan.items[0].press().ends_with("size not given"));
        let mut backwards = request(WindSource::GhcnDaily);
        backwards.years = (2022, 2013);
        assert!(super::plan(&[backwards], &shy).is_err());
        assert_eq!(
            file_slug("Dodge City Regional Airport, KS US"),
            "dodge-city-regional-airport-ks-us"
        );
        assert_eq!(file_slug("  Elkhart!"), "elkhart");
    }

    #[test]
    fn a_fetch_gets_what_was_approved_and_checks_its_pin() {
        let network = network();
        let plan = plan(&[request(WindSource::GhcnDaily)], &network).unwrap();
        let approved = plan.approve(&[WindSource::GhcnDaily]);
        let cancel = AtomicBool::new(false);
        let got = fetch(&approved, &network, &Pins::default(), &cancel).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].sha256, sha256_hex(DAILY.as_bytes()));
        assert_eq!(got[0].bytes, DAILY.len() as u64);
        let series = read_ghcn_daily(
            std::str::from_utf8(&got[0].data).unwrap(),
            "USW00013985",
            dodge(),
            &got[0].item.file_name,
        )
        .unwrap();
        assert_eq!(series.records[0].speed, Some(3.2));
        // Pinned at the hash it has, it passes; at another, it is refused with both shown.
        let mut pins = Pins::default();
        pins.pin(&got[0].item.file_name, &got[0].sha256.to_uppercase());
        assert!(fetch(&approved, &network, &pins, &cancel).is_ok());
        pins.pin(&got[0].item.file_name, &"0".repeat(64));
        let error = fetch(&approved, &network, &pins, &cancel)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(&"0".repeat(64)) && error.contains(&got[0].sha256),
            "{error}"
        );
        // A cancel fetches nothing.
        cancel.store(true, Ordering::Relaxed);
        let before = network.gets.borrow().len();
        assert!(fetch(&approved, &network, &Pins::default(), &cancel).is_err());
        assert_eq!(network.gets.borrow().len(), before);
    }

    #[test]
    fn the_cache_answers_a_second_time_and_offline() {
        let dir = temp("cache");
        let url = ghcn_daily_url("USW00013985", 2013, 2022);
        {
            let cached = CachedTransport::new(network(), &dir);
            assert_eq!(cached.head(&url).unwrap(), Some(DAILY.len() as u64));
            assert_eq!(cached.get(&url).unwrap(), DAILY.as_bytes());
            assert_eq!(cached.get(&url).unwrap(), DAILY.as_bytes());
            // The network was asked once.
            assert_eq!(cached.inner.gets.borrow().len(), 1);
            let log = cached.log();
            assert_eq!(log.len(), 2);
            assert!(!log[0].from_cache && log[1].from_cache);
            assert_eq!(log[0].sha256, sha256_hex(DAILY.as_bytes()));
            // A post is kept under its form.
            let mut posting = network();
            posting.post_answer = b"answer".to_vec();
            let cached = CachedTransport::new(posting, &dir);
            assert_eq!(
                cached
                    .post("https://example.test/q", "a=1", "logos")
                    .unwrap(),
                b"answer"
            );
            assert_eq!(
                cached
                    .post("https://example.test/q", "a=1", "logos")
                    .unwrap(),
                b"answer"
            );
            assert_eq!(
                cached
                    .post("https://example.test/q", "a=2", "logos")
                    .unwrap(),
                b"answer"
            );
            assert_eq!(cached.inner.posts.borrow().len(), 2);
        }
        // Offline: what was kept is given, with its size; what wasn't is an error that names it.
        let offline = CachedTransport::new(Offline, &dir);
        assert_eq!(offline.get(&url).unwrap(), DAILY.as_bytes());
        assert_eq!(offline.head(&url).unwrap(), Some(DAILY.len() as u64));
        assert_eq!(
            offline
                .post("https://example.test/q", "a=1", "logos")
                .unwrap(),
            b"answer"
        );
        let missing = "https://example.test/not-kept.csv";
        let error = offline.get(missing).unwrap_err().to_string();
        assert!(
            error.contains(missing) && error.contains("the network is off"),
            "{error}"
        );
        assert!(offline.head(missing).is_err());
        // The whole flow replays offline.
        let plan = plan(&[request(WindSource::GhcnDaily)], &offline).unwrap();
        assert_eq!(plan.items[0].size, Size::Known(DAILY.len() as u64));
        let got = fetch(
            &plan.approve(&[WindSource::GhcnDaily]),
            &offline,
            &Pins::default(),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(got[0].data, DAILY.as_bytes());
        // Each kept answer has its request beside it, in words.
        let requests: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "request"))
            .map(|e| std::fs::read_to_string(e.path()).unwrap())
            .collect();
        assert_eq!(requests.len(), 3);
        assert!(
            requests
                .iter()
                .any(|r| r.starts_with(&format!("GET {url}\n")))
        );
        assert!(
            requests
                .iter()
                .any(|r| r == "POST https://example.test/q\na=2\n")
        );
        // A file the server doesn't have is "not found" through the cache too.
        let cached = CachedTransport::new(network(), &dir);
        assert!(matches!(cached.get(missing), Err(FetchError::NotFound)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
