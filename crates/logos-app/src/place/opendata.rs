//! Open data that needs your own key: the credentials screen's logic and "Get live" for
//! elevation (OpenTopography) and rain (ERA5 through the Copernicus Climate Data Store).
//!
//! Rules (docs/open-data.md):
//!
//! - A key lives only in the credential store (`logos-secrets`, user scope). It is never written
//!   to a file, a log, a message or the page: the page learns only whether one is saved. It is
//!   held as a [`SecretValue`] (which prints `[hidden]`), sent as a request header, and every
//!   error text is scrubbed of it before anyone sees it.
//! - A key is never put in a URL. OpenTopography is the one provider that takes it only as a
//!   query parameter; [`KEY_IN_URL_ALLOWED`] is off, and with it off that
//!   source says so in words and sends nothing.
//! - Nothing is sent to a provider until the user has allowed that source once (the same
//!   pattern as the per-server consent for `llm:`: the answer is kept in Settings as
//!   `openDataApproved`, never in a model's folder).
//! - Nothing is fetched while a model runs: this is for authoring only. What is fetched goes
//!   into the model's `data/` folder with a dictionary and a credit line, as a plain file.
//! - A failure or no network changes nothing: the model keeps what it had.
//! - The user accepts each provider's terms on the provider's own page; Logos links to it.
//!
//! The network is the [`Http`] trait, so the tests run with a fake server and no key of value.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use logos_geo::Envelope;
use logos_geo::place::download::{DownloadError, FileTransport, Limits};
use logos_geo::place::fetch::{FetchError, Fetched, Transport, Want, sha256_hex};
use logos_geo::place::import::{self, Options};
use logos_geo::place::sources::SourceId;
use logos_geo::wind::dictionary::date_from_unix;
use logos_secrets::{Scope, SecretStore, SecretValue, Source as KeySource};
use serde::Serialize;

/// Whether a key may travel in a URL's query string. Off: the rule is that keys are never in
/// URLs. OpenTopography takes its key no other way; see docs/open-data.md, question 1.
pub const KEY_IN_URL_ALLOWED: bool = false;

/// What a source gives the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Elevation,
    Rain,
    /// Only the key is kept: nothing in Logos fetches from this one.
    KeyOnly,
}

/// How the key goes to the provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Auth {
    /// A request header: its name and what comes before the key (`Bearer `).
    Header(&'static str, &'static str),
    /// A query parameter. Only used when [`KEY_IN_URL_ALLOWED`].
    Query(&'static str),
}

/// One provider that needs a key.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    pub id: &'static str,
    pub name: &'static str,
    pub provider: &'static str,
    pub kind: Kind,
    /// What it gives, in a line for the card.
    pub gives: &'static str,
    /// The credential store name of the key (an environment variable name).
    pub secret: &'static str,
    pub auth: Auth,
    /// Where to get a key, on the provider's own site.
    pub key_url: &'static str,
    /// The terms the user accepts on the provider's page; Logos never clicks accept.
    pub terms_url: &'static str,
    pub key_steps: &'static str,
    /// The host Logos sends requests to.
    pub host: &'static str,
    /// What a request carries, for the consent question.
    pub sends: &'static str,
    pub license: &'static str,
    pub license_url: &'static str,
    /// The credit line written to `ATTRIBUTION.md`.
    pub credit: &'static str,
    pub citation: &'static str,
    /// Where the key stops working for a reason Logos can say.
    pub note: &'static str,
}

pub const OPENTOPOGRAPHY: Source = Source {
    id: "opentopography",
    name: "Copernicus 30 m elevation, through OpenTopography",
    provider: "OpenTopography",
    kind: Kind::Elevation,
    gives: "Elevation for the model's area (Copernicus DEM GLO-30, cut to the area by OpenTopography).",
    secret: "OPENTOPOGRAPHY_API_KEY",
    auth: Auth::Query("API_Key"),
    key_url: "https://portal.opentopography.org/myopentopo",
    terms_url: "https://opentopography.org/usageterms",
    key_steps: "Make a free OpenTopography account, open My OpenTopo, and ask for an API key there.",
    host: "portal.opentopography.org",
    sends: "the area's corners, and your key",
    license: "Copernicus DEM license: free of charge worldwide, with the producers credited",
    license_url: "https://opentopography.org/usageterms",
    credit: "Elevation: Copernicus DEM GLO-30 (produced using Copernicus WorldDEM-30 \u{a9} DLR e.V. 2010-2014 and \u{a9} Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved), accessed through OpenTopography.",
    citation: "European Space Agency, Sinergise (2021). Copernicus Global Digital Elevation Model. Distributed by OpenTopography. doi:10.5069/G9028PQB",
    note: "OpenTopography takes the key only in the address of the request, which Logos does not do.",
};

pub const CDS: Source = Source {
    id: "cds",
    name: "ERA5 rain, through the Copernicus Climate Data Store",
    provider: "Copernicus Climate Data Store (ECMWF)",
    kind: Kind::Rain,
    gives: "Monthly rain from 1940 on for the model's place (the ERA5 weather model, the grid point nearest the center).",
    secret: "CDSAPI_KEY",
    auth: Auth::Header("PRIVATE-TOKEN", ""),
    key_url: "https://cds.climate.copernicus.eu/profile",
    terms_url: "https://cds.climate.copernicus.eu/datasets/reanalysis-era5-single-levels-timeseries?tab=download#manage-licences",
    key_steps: "Make a free account, sign in, and copy the Personal Access Token from your profile page. Then open the dataset's page once and accept its licence there.",
    host: "cds.climate.copernicus.eu",
    sends: "the place's center point, the years, and your key",
    license: "Copernicus license: free of charge, with the attribution required",
    license_url: "https://cds.climate.copernicus.eu/",
    credit: "Contains modified Copernicus Climate Change Service information. Hersbach, H., and others (2020). The ERA5 global reanalysis. Quarterly Journal of the Royal Meteorological Society, 146, 1999-2049. doi:10.1002/qj.3803.",
    citation: "Hersbach, H., and others (2020). The ERA5 global reanalysis. Quarterly Journal of the Royal Meteorological Society, 146, 1999-2049. doi:10.1002/qj.3803.",
    note: "A weather model, not measured rain: it often rains too much in light drizzle and misses local storms.",
};

pub const EARTHDATA: Source = Source {
    id: "earthdata",
    name: "NASA Earthdata",
    provider: "NASA Earthdata Login",
    kind: Kind::KeyOnly,
    gives: "Will give NASA GPM IMERG rain and NASA elevation. Not built yet: the key can be kept now.",
    secret: "EARTHDATA_TOKEN",
    auth: Auth::Header("Authorization", "Bearer "),
    key_url: "https://urs.earthdata.nasa.gov/profile",
    terms_url: "https://urs.earthdata.nasa.gov/documentation/for_users/data_access/data_access_requirements",
    key_steps: "Make a free Earthdata Login account, then open Generate Token on your profile page.",
    host: "urs.earthdata.nasa.gov",
    sends: "your key",
    license: "Not read yet",
    license_url: "https://earthdata.nasa.gov/earthdata-data-use-policy",
    credit: "",
    citation: "",
    note: "Logos cannot check an Earthdata token without using it for a download, so there is no test yet.",
};

pub const NCEI: Source = Source {
    id: "ncei",
    name: "NOAA NCEI Climate Data Online",
    provider: "NOAA National Centers for Environmental Information",
    kind: Kind::KeyOnly,
    gives: "Will give weather-station records. Not built yet: the key can be kept now.",
    secret: "NCEI_CDO_TOKEN",
    auth: Auth::Header("token", ""),
    key_url: "https://www.ncdc.noaa.gov/cdo-web/token",
    terms_url: "https://www.ncei.noaa.gov/access/metadata/landing-page/bin/iso?id=gov.noaa.ncdc:C00861",
    key_steps: "Ask for a free token with your email address on NOAA's token page; it is sent to you by email.",
    host: "www.ncei.noaa.gov",
    sends: "your key",
    license: "Not read yet",
    license_url: "https://www.ncei.noaa.gov/",
    credit: "",
    citation: "",
    note: "",
};

/// Every source that needs a key, in the order the screen lists them.
pub const ALL: [&Source; 4] = [&OPENTOPOGRAPHY, &CDS, &EARTHDATA, &NCEI];

pub fn source(id: &str) -> Option<&'static Source> {
    ALL.iter().copied().find(|s| s.id == id)
}

fn known(id: &str) -> Result<&'static Source, String> {
    source(id).ok_or_else(|| format!("\"{id}\" is not an open data source Logos knows."))
}

// ------------------------------------------------------------------------------------ the network

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// One request. The key is not in the URL or the headers: it is `key`, and the transport adds
/// it as the source's [`Auth`] says. `Debug` never shows it.
#[derive(Debug)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
    pub key: Option<(Auth, SecretValue)>,
}

#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

/// A failed request in words: no address, no key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpError {
    /// The server could not be reached: no network, or the host is down.
    Offline(String),
    /// Anything else, as plain text.
    Other(String),
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HttpError::Offline(host) => write!(
                f,
                "Logos could not reach {host}. Check that this computer is online."
            ),
            HttpError::Other(m) => f.write_str(m),
        }
    }
}

pub trait Http: Sync {
    fn send(&self, req: &Request) -> Result<Response, HttpError>;
    /// Waits between two looks at a queued job. A fake does not wait.
    fn pause(&self, seconds: u64) {
        std::thread::sleep(std::time::Duration::from_secs(seconds));
    }
}

/// The real network: `ureq`, the plain user agent. A request with a key follows no redirect, so
/// the key cannot be sent anywhere the source did not name.
pub struct UreqHttp {
    keyed: ureq::Agent,
    plain: ureq::Agent,
}

impl Default for UreqHttp {
    fn default() -> Self {
        let build = |redirects: u32| -> ureq::Agent {
            ureq::Agent::config_builder()
                .user_agent(logos_geo::place::sources::USER_AGENT)
                .http_status_as_error(false)
                .max_redirects(redirects)
                .timeout_connect(Some(std::time::Duration::from_secs(30)))
                .timeout_global(Some(std::time::Duration::from_secs(3600)))
                .build()
                .into()
        };
        UreqHttp {
            keyed: build(0),
            plain: build(5),
        }
    }
}

fn host_of(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or(url)
        .split(['/', '?'])
        .next()
        .unwrap_or("")
        .to_string()
}

impl Http for UreqHttp {
    fn send(&self, req: &Request) -> Result<Response, HttpError> {
        let agent = if req.key.is_some() {
            &self.keyed
        } else {
            &self.plain
        };
        let mut url = req.url.clone();
        let mut headers = req.headers.clone();
        match &req.key {
            Some((Auth::Header(name, prefix), v)) => {
                headers.push((name.to_string(), format!("{prefix}{}", v.reveal())));
            }
            Some((Auth::Query(name), v)) => {
                url.push(if url.contains('?') { '&' } else { '?' });
                url.push_str(&format!("{name}={}", v.reveal()));
            }
            None => {}
        }
        let host = host_of(&req.url);
        // ureq's own error texts carry the address, which may carry a key: they are not used.
        let sent = match req.method {
            Method::Get => {
                let mut r = agent.get(&url);
                for (k, v) in &headers {
                    r = r.header(k, v);
                }
                r.call()
            }
            Method::Post => {
                let mut r = agent.post(&url);
                for (k, v) in &headers {
                    r = r.header(k, v);
                }
                r.send(req.body.as_deref().unwrap_or(""))
            }
        };
        let mut resp = sent.map_err(|e| match e {
            ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Timeout(_) => {
                HttpError::Offline(host.clone())
            }
            ureq::Error::Io(_) => HttpError::Offline(host.clone()),
            _ => HttpError::Other(format!("The connection to {host} failed.")),
        })?;
        let status = resp.status().as_u16();
        let body = resp
            .body_mut()
            .with_config()
            .limit(MOST_BYTES)
            .read_to_vec()
            .map_err(|_| HttpError::Other(format!("The answer from {host} was cut off.")))?;
        Ok(Response { status, body })
    }
}

/// The most a single answer may hold.
const MOST_BYTES: u64 = 600_000_000;

/// Takes a key out of any text before the text is shown or kept.
pub fn scrub(text: &str, key: &str) -> String {
    if key.len() < 4 {
        return text.to_string();
    }
    text.replace(key, "[key]")
}

// ------------------------------------------------------------------------------ the credentials

/// One source as the screen shows it. Never the key, never part of it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: &'static str,
    pub name: &'static str,
    pub provider: &'static str,
    pub kind: Kind,
    pub gives: &'static str,
    pub secret: &'static str,
    pub key_url: &'static str,
    pub terms_url: &'static str,
    pub key_steps: &'static str,
    pub host: &'static str,
    pub sends: &'static str,
    pub license: &'static str,
    pub license_url: &'static str,
    pub note: &'static str,
    /// A key is saved (in the credential store, or in the environment Logos started with).
    pub saved: bool,
    /// The key comes from the environment, so it cannot be removed here.
    pub from_environment: bool,
    /// Whether Logos can use the key for a live download now, and if not, why in words.
    pub live: Option<&'static str>,
    pub can_test: bool,
}

/// Why a source cannot download yet, or `None` when it can.
fn live_blocker(s: &Source, key_in_url: bool) -> Option<&'static str> {
    match s.kind {
        Kind::KeyOnly => Some("Not built yet: Logos keeps the key but does not download with it."),
        _ if matches!(s.auth, Auth::Query(_)) && !key_in_url => Some(
            "Waiting for a decision: this provider takes the key only in the web address, and Logos never puts a key in an address.",
        ),
        _ => None,
    }
}

fn can_test(s: &Source) -> bool {
    matches!(s.id, "cds" | "ncei")
}

pub fn cards(store: &dyn SecretStore) -> Result<Vec<Card>, String> {
    let names: Vec<String> = ALL.iter().map(|s| s.secret.to_string()).collect();
    let found = logos_secrets::resolve(store, None, &names).map_err(|e| e.to_string())?;
    Ok(ALL
        .iter()
        .map(|s| {
            let hit = found.get(s.secret);
            Card {
                id: s.id,
                name: s.name,
                provider: s.provider,
                kind: s.kind,
                gives: s.gives,
                secret: s.secret,
                key_url: s.key_url,
                terms_url: s.terms_url,
                key_steps: s.key_steps,
                host: s.host,
                sends: s.sends,
                license: s.license,
                license_url: s.license_url,
                note: s.note,
                saved: hit.is_some(),
                from_environment: hit.is_some_and(|(_, src)| *src == KeySource::Environment),
                live: live_blocker(s, KEY_IN_URL_ALLOWED),
                can_test: can_test(s),
            }
        })
        .collect())
}

/// The cards when the credential store is locked (an encrypted file with no passphrase typed
/// yet): nothing is known to be saved.
pub fn cards_locked() -> Vec<Card> {
    struct Locked;
    impl SecretStore for Locked {
        fn describe(&self) -> String {
            "locked".into()
        }
        fn get(
            &self,
            _: &Scope,
            _: &str,
        ) -> Result<Option<SecretValue>, logos_secrets::SecretsError> {
            Ok(None)
        }
        fn set(
            &mut self,
            _: &Scope,
            _: &str,
            _: &SecretValue,
        ) -> Result<(), logos_secrets::SecretsError> {
            Ok(())
        }
        fn delete(&mut self, _: &Scope, _: &str) -> Result<bool, logos_secrets::SecretsError> {
            Ok(false)
        }
        fn names(&self, _: &Scope) -> Result<Vec<String>, logos_secrets::SecretsError> {
            Ok(Vec::new())
        }
    }
    cards(&Locked).unwrap_or_default()
}

/// Saves a key at user scope. The text is trimmed; an empty one is refused.
pub fn set_key(store: &mut dyn SecretStore, id: &str, value: &str) -> Result<(), String> {
    let s = known(id)?;
    let v = value.trim();
    if v.is_empty() {
        return Err("The key is empty. Paste the key from the provider's page.".into());
    }
    store
        .set(&Scope::User, s.secret, &SecretValue::new(v))
        .map_err(|e| e.to_string())
}

pub fn remove_key(store: &mut dyn SecretStore, id: &str) -> Result<bool, String> {
    let s = known(id)?;
    store
        .delete(&Scope::User, s.secret)
        .map_err(|e| e.to_string())
}

/// The key of a source, for a request. `None` when there is none.
fn key_of(store: &dyn SecretStore, s: &Source) -> Result<Option<SecretValue>, String> {
    let mut found =
        logos_secrets::resolve(store, None, &[s.secret.to_string()]).map_err(|e| e.to_string())?;
    Ok(found.remove(s.secret).map(|(v, _)| v))
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TestOutcome {
    pub ok: bool,
    pub words: String,
}

fn bad(words: impl Into<String>) -> TestOutcome {
    TestOutcome {
        ok: false,
        words: words.into(),
    }
}

/// Asks the provider whether the saved key is accepted, with the smallest request that needs
/// one. Nothing is downloaded.
pub fn test(http: &dyn Http, store: &dyn SecretStore, id: &str) -> Result<TestOutcome, String> {
    let s = known(id)?;
    let Some(key) = key_of(store, s)? else {
        return Ok(bad(format!(
            "No key is saved for {}. Add one first.",
            s.provider
        )));
    };
    let url = match s.id {
        "cds" => "https://cds.climate.copernicus.eu/api/retrieve/v1/jobs?limit=1",
        "ncei" => "https://www.ncei.noaa.gov/cdo-web/api/v2/datacategories?limit=1",
        _ => {
            return Ok(bad(if s.kind == Kind::KeyOnly {
                format!("Logos cannot check this key yet. {}", s.note)
            } else {
                format!(
                    "Logos cannot test this key without sending it. {} No request was sent.",
                    s.note
                )
            }));
        }
    };
    let req = Request {
        method: Method::Get,
        url: url.into(),
        headers: vec![("accept".into(), "application/json".into())],
        body: None,
        key: Some((s.auth, key.clone())),
    };
    Ok(match http.send(&req) {
        Ok(r) if (200..300).contains(&r.status) => TestOutcome {
            ok: true,
            words: format!("{} accepted the key.", s.provider),
        },
        Ok(r) if matches!(r.status, 401 | 403) => bad(format!(
            "{} refused the key. Check that it was copied whole, and that it has not expired.",
            s.provider
        )),
        Ok(r) if r.status == 429 => bad(format!(
            "{} says too many requests just now. Try again in a minute.",
            s.provider
        )),
        Ok(r) => bad(format!(
            "{} answered with an unexpected code ({}). The key was not confirmed.",
            s.provider, r.status
        )),
        Err(e) => bad(scrub(&e.to_string(), key.reveal())),
    })
}

// ----------------------------------------------------------------------------------- consent

/// What the consent question shows for a source, before anything is sent.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Consent {
    pub id: &'static str,
    pub host: &'static str,
    pub provider: &'static str,
    pub question: String,
}

pub fn consent_question(id: &str) -> Result<Consent, String> {
    let s = known(id)?;
    Ok(Consent {
        id: s.id,
        host: s.host,
        provider: s.provider,
        question: format!(
            "Logos is about to connect to {} ({}) and send {}. Logos asks once for each source; you can take the answer back in Settings, Open data. Nothing is sent while a model runs.",
            s.host, s.provider, s.sends
        ),
    })
}

/// Whether the user has allowed this source (the list is Settings' `openDataApproved`).
pub fn is_approved(list: &[String], id: &str) -> bool {
    list.iter().any(|a| a == id)
}

/// The ids in a settings value: text entries naming a known source.
pub fn approved_from(value: Option<&serde_json::Value>) -> Vec<String> {
    value
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .filter(|id| source(id).is_some())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

// --------------------------------------------------------------------------------- Get live

/// A line of progress for the page, in words.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub job: u64,
    pub source: String,
    /// `running`, `waiting`, `done`, `failed` or `cancelled`.
    pub state: &'static str,
    pub text: String,
}

/// How a live fetch ended.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub source: String,
    pub ok: bool,
    pub cancelled: bool,
    /// Plain words: what happened and what the model has now.
    pub text: String,
    /// Files written, relative to the model's folder.
    pub files: Vec<String>,
    pub credit: Option<String>,
    pub bytes: u64,
    /// The failure left the model as it was.
    pub unchanged: bool,
}

/// What the model keeps when a fetch does not finish, in a sentence.
fn kept(folder: &Path, kind: Kind) -> &'static str {
    let file = match kind {
        Kind::Rain => "data/series/rain-monthly.csv",
        _ => "data/elevation.asc",
    };
    let have = folder.join(file).exists();
    match (kind, have) {
        (Kind::Rain, true) => "Nothing was changed: the model keeps the rain it already has.",
        (Kind::Rain, false) => {
            "Nothing was changed. The model has no rain yet; the free sources in the list above need no key."
        }
        (_, true) => "Nothing was changed: the model keeps the elevation it already has.",
        (_, false) => {
            "Nothing was changed. The model has no elevation yet; Get this area, above, uses the free Copernicus tiles and needs no key."
        }
    }
}

fn fail(
    s: &Source,
    folder: &Path,
    why: String,
    cancelled: bool,
    emit: &mut dyn FnMut(&'static str, String),
) -> Outcome {
    let text = if cancelled {
        format!("Stopped. {}", kept(folder, s.kind))
    } else {
        format!("{why} {}", kept(folder, s.kind))
    };
    emit(if cancelled { "cancelled" } else { "failed" }, text.clone());
    Outcome {
        source: s.id.into(),
        ok: false,
        cancelled,
        text,
        files: Vec::new(),
        credit: None,
        bytes: 0,
        unchanged: true,
    }
}

fn today() -> String {
    date_from_unix(unix_now())
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// What a live fetch needs from the app.
pub struct Live<'a> {
    pub http: &'a dyn Http,
    pub store: &'a dyn SecretStore,
    pub cancel: &'a AtomicBool,
    /// Where downloaded files are kept between presses (outside the model's folder).
    pub cache: &'a Path,
    /// Whether a key may go in a URL: [`KEY_IN_URL_ALLOWED`] in the app; a test turns it on.
    pub key_in_url: bool,
}

/// The explanation for a response that is not a success, in words, with no key in it.
fn refusal(s: &Source, r: &Response, key: &str) -> String {
    let detail = serde_json::from_slice::<serde_json::Value>(&r.body)
        .ok()
        .and_then(|v| {
            ["detail", "message", "title", "error"]
                .iter()
                .find_map(|k| v.get(k).and_then(|d| d.as_str()).map(str::to_string))
        })
        .or_else(|| {
            let t = String::from_utf8_lossy(&r.body);
            let t = t.trim();
            (!t.is_empty() && t.len() < 300 && !t.starts_with('<')).then(|| t.to_string())
        })
        .map(|d| scrub(&d, key));
    let head = match r.status {
        401 | 403 => format!(
            "{} refused the request. Check the key in Settings, Open data (Test checks it), and that you accepted the provider's terms on its page.",
            s.provider
        ),
        404 => format!("{} has no data for this request.", s.provider),
        429 => format!(
            "{} says too many requests just now. Try again in a few minutes.",
            s.provider
        ),
        500..=599 => format!(
            "{} is having trouble just now. Try again later.",
            s.provider
        ),
        c => format!("{} answered with an unexpected code ({c}).", s.provider),
    };
    match detail {
        Some(d) => format!("{head} It said: {d}"),
        None => head,
    }
}

// ----- elevation

/// The most elevation cells one request may ask for (4 bytes each when sent: about 400 MB).
const MOST_DEM_CELLS: f64 = 100_000_000.0;

fn elevation_url(b: Envelope) -> String {
    format!(
        "https://portal.opentopography.org/API/globaldem?demtype=COP30&south={:.5}&north={:.5}&west={:.5}&east={:.5}&outputFormat=GTiff",
        b.min_y, b.max_y, b.min_x, b.max_x
    )
}

/// An import's transport that never goes on the network: the elevation is already in hand.
struct Offline;

impl Transport for Offline {
    fn head(&self, _: &str) -> Result<Option<u64>, FetchError> {
        Err(FetchError::Other("not used".into()))
    }
    fn get(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        Err(FetchError::Other("not used".into()))
    }
    fn post(&self, _: &str, _: &str, _: &str) -> Result<Vec<u8>, FetchError> {
        Err(FetchError::Other("not used".into()))
    }
}

impl FileTransport for Offline {
    fn get_to_file(
        &self,
        _: &str,
        _: &Path,
        _: u64,
        _: &AtomicBool,
        _: &mut dyn FnMut(u64),
    ) -> Result<u64, DownloadError> {
        Err(DownloadError::Failed(FetchError::Other("not used".into())))
    }
}

fn is_tiff(b: &[u8]) -> bool {
    b.starts_with(&[b'I', b'I', 42, 0])
        || b.starts_with(&[b'M', b'M', 0, 42])
        || b.starts_with(&[b'I', b'I', 43, 0])
        || b.starts_with(&[b'M', b'M', 0, 43])
}

/// Gets the elevation of the model's area from OpenTopography with the saved key, and writes
/// the world's elevation layer as the free Copernicus tiles would (`data/elevation.asc`, its
/// dictionary, `ATTRIBUTION.md`, the `relief` layer). The same dataset, a different route.
pub fn live_elevation(
    live: &Live<'_>,
    job: u64,
    spec: &logos_geo::place::dto::RegionSpec,
    patch_size_m: f64,
    folder: &Path,
    emit: &mut dyn FnMut(Event),
) -> Outcome {
    let s = &OPENTOPOGRAPHY;
    let mut say = |state: &'static str, text: String| {
        emit(Event {
            job,
            source: s.id.into(),
            state,
            text,
        })
    };
    if let Some(why) = live_blocker(s, live.key_in_url) {
        return fail(s, folder, why.to_string(), false, &mut say);
    }
    let key = match key_of(live.store, s) {
        Ok(Some(k)) => k,
        Ok(None) => {
            return fail(
                s,
                folder,
                "No OpenTopography key is saved. Add one in Settings, Open data.".into(),
                false,
                &mut say,
            );
        }
        Err(e) => return fail(s, folder, e, false, &mut say),
    };
    let region = match spec.region() {
        Ok(r) => r,
        Err(e) => return fail(s, folder, e.to_string(), false, &mut say),
    };
    let area = match import::data_bbox(&region, patch_size_m) {
        Ok(b) => Envelope::new(
            b.min_x - 0.01,
            b.max_x + 0.01,
            b.min_y - 0.01,
            b.max_y + 0.01,
        ),
        Err(e) => return fail(s, folder, e.to_string(), false, &mut say),
    };
    let cells = (area.max_x - area.min_x) * 3600.0 * (area.max_y - area.min_y) * 3600.0;
    if cells > MOST_DEM_CELLS {
        return fail(
            s,
            folder,
            "This area is too large for one request (more than about 400 MB of elevation). Choose a smaller area.".into(),
            false,
            &mut say,
        );
    }
    say(
        "running",
        format!("Asking {} for the elevation of this area.", s.provider),
    );
    let url = elevation_url(area);
    let req = Request {
        method: Method::Get,
        url: url.clone(),
        headers: Vec::new(),
        body: None,
        key: Some((s.auth, key.clone())),
    };
    let resp = match live.http.send(&req) {
        Ok(r) => r,
        Err(e) => {
            return fail(
                s,
                folder,
                scrub(&e.to_string(), key.reveal()),
                false,
                &mut say,
            );
        }
    };
    if live.cancel.load(Ordering::Relaxed) {
        return fail(s, folder, String::new(), true, &mut say);
    }
    if !(200..300).contains(&resp.status) {
        return fail(s, folder, refusal(s, &resp, key.reveal()), false, &mut say);
    }
    if !is_tiff(&resp.body) {
        return fail(
            s,
            folder,
            format!(
                "{} did not send an elevation file. {}",
                s.provider,
                refusal(s, &resp, key.reveal())
                    .split(" It said: ")
                    .nth(1)
                    .map_or(String::new(), |d| format!("It said: {d}"))
            )
            .trim_end()
            .to_string(),
            false,
            &mut say,
        );
    }
    say(
        "running",
        format!(
            "Downloaded {} of elevation. Making the model's grid from it.",
            human(resp.body.len() as u64)
        ),
    );
    let dir = live.cache.join("opentopography");
    let file_name = format!(
        "cop30_{:.4}_{:.4}_{:.4}_{:.4}.tif",
        area.min_x, area.min_y, area.max_x, area.max_y
    );
    let path = dir.join(&file_name);
    let wrote = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, &resp.body));
    if let Err(e) = wrote {
        return fail(
            s,
            folder,
            format!("The download could not be saved ({e})."),
            false,
            &mut say,
        );
    }
    let fetched = Fetched {
        source: SourceId::CopernicusDemGlo30,
        url,
        file_name,
        path,
        bytes: resp.body.len() as u64,
        sha256: sha256_hex(&resp.body),
        from_cache: false,
        fetched_unix: unix_now(),
    };
    let opts = Options {
        region: &region,
        patch_size_m,
        want: Want {
            elevation: true,
            land_cover: false,
            waterways: false,
            roads: false,
            lakes: false,
        },
        approved: &[],
        folder,
        cache: live.cache,
        limits: Limits::default(),
    };
    match import::run_with_dem(
        &opts,
        std::slice::from_ref(&fetched),
        &Offline,
        live.cancel,
        |_| {},
    ) {
        Ok(report) => {
            let mut credits = report.credits.clone();
            credits.push(s.credit.to_string());
            let text = format!(
                "Elevation saved from {} ({}). The model's elevation layer is now this data. The credit is in data/ATTRIBUTION.md.",
                s.provider,
                human(fetched.bytes)
            );
            say("done", text.clone());
            Outcome {
                source: s.id.into(),
                ok: true,
                cancelled: false,
                text,
                files: vec![
                    "data/elevation.asc".into(),
                    "data/elevation.dictionary.toml".into(),
                    "data/ATTRIBUTION.md".into(),
                ],
                credit: Some(s.credit.to_string()),
                bytes: fetched.bytes,
                unchanged: false,
            }
        }
        Err(e) => fail(
            s,
            folder,
            format!(
                "The file came, but could not be made into the model's grid: {}.",
                scrub(&e.to_string(), key.reveal())
            ),
            live.cancel.load(Ordering::Relaxed),
            &mut say,
        ),
    }
}

fn human(n: u64) -> String {
    logos_geo::place::fetch::human_bytes(n)
}

// ----- rain

const CDS_API: &str = "https://cds.climate.copernicus.eu/api/retrieve/v1";
const ERA5_DATASET: &str = "reanalysis-era5-single-levels-timeseries";
/// How long a queued request is waited for: 5 s a look, 360 looks.
const POLL_SECONDS: u64 = 5;
const POLL_LOOKS: u32 = 360;
pub const ERA5_FIRST_YEAR: i32 = 1940;

/// The request ERA5 is asked for, as text (it goes into the dictionary, with no key in it).
pub fn era5_request(lon: f64, lat: f64, from: i32, to: i32) -> String {
    serde_json::json!({
        "inputs": {
            "variable": ["total_precipitation"],
            "location": { "longitude": round4(lon), "latitude": round4(lat) },
            "date": [format!("{from:04}-01-01/{to:04}-12-31")],
            "data_format": "csv"
        }
    })
    .to_string()
}

fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

fn days_in(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
    }
}

/// Monthly rain in millimeters from ERA5's hourly CSV (`tp` is meters of water in the hour). A
/// month missing hours is `None`: it is never a sum of part of a month.
pub fn monthly_from_csv(
    csv: &str,
    from: i32,
    to: i32,
) -> Result<Vec<(i32, u32, Option<f64>)>, String> {
    let mut lines = csv
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    let head = lines.next().ok_or("The rain file is empty.")?;
    let cols: Vec<String> = head.split(',').map(|c| c.trim().to_lowercase()).collect();
    let tcol = cols
        .iter()
        .position(|c| c.contains("time") || c.contains("date"))
        .ok_or("The rain file has no time column.")?;
    let vcol = cols
        .iter()
        .position(|c| c == "tp" || c.contains("precip"))
        .ok_or("The rain file has no precipitation column (tp).")?;
    use std::collections::BTreeMap;
    let mut sums: BTreeMap<(i32, u32), (f64, u32)> = BTreeMap::new();
    for line in lines {
        let f: Vec<&str> = line.split(',').collect();
        let (Some(t), Some(v)) = (f.get(tcol), f.get(vcol)) else {
            continue;
        };
        let t = t.trim();
        let (Some(y), Some(m)) = (
            t.get(0..4).and_then(|y| y.parse::<i32>().ok()),
            t.get(5..7).and_then(|m| m.parse::<u32>().ok()),
        ) else {
            continue;
        };
        let Ok(v) = v.trim().parse::<f64>() else {
            continue;
        };
        if !v.is_finite() {
            continue;
        }
        let e = sums.entry((y, m)).or_insert((0.0, 0));
        e.0 += v.max(0.0);
        e.1 += 1;
    }
    if sums.is_empty() {
        return Err("The rain file held no hourly values.".into());
    }
    let mut out = Vec::new();
    for y in from..=to {
        for m in 1..=12u32 {
            let want = days_in(y, m) * 24;
            let v = sums
                .get(&(y, m))
                .filter(|(_, n)| *n == want)
                .map(|(s, _)| s * 1000.0);
            out.push((y, m, v));
        }
    }
    Ok(out)
}

/// The series file in the format every rain source writes: `date,value`, `-9999` for no data.
fn series_csv(months: &[(i32, u32, Option<f64>)]) -> String {
    let mut out = String::from("date,value\n");
    for (y, m, v) in months {
        out.push_str(&format!(
            "{y:04}-{m:02},{}\n",
            v.map_or_else(|| "-9999".to_string(), |v| format!("{v:.3}"))
        ));
    }
    out
}

fn toml_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

#[allow(clippy::too_many_arguments)]
fn era5_dictionary(
    months: &[(i32, u32, Option<f64>)],
    lon: f64,
    lat: f64,
    request: &str,
    raw_sha: &str,
    raw_bytes: u64,
    retrieved: &str,
) -> String {
    let s = &CDS;
    let with = months.iter().filter(|m| m.2.is_some()).count();
    let first = months
        .first()
        .map_or(String::new(), |m| format!("{:04}-{:02}", m.0, m.1));
    let last = months
        .last()
        .map_or(String::new(), |m| format!("{:04}-{:02}", m.0, m.1));
    let mut t = String::new();
    let mut kv = |k: &str, v: String| t.push_str(&format!("{k} = {v}\n"));
    kv(
        "description",
        toml_str(&format!(
            "Monthly rain for the place from {first} to {last}: ERA5's hourly total precipitation \
             at the grid point nearest ({lat:.4}, {lon:.4}), summed to millimeters per month. \
             A month with any hour missing is written -9999."
        )),
    );
    kv("source", toml_str(s.credit));
    kv("citation", toml_str(s.citation));
    kv("source_id", toml_str("era5"));
    kv(
        "version",
        toml_str("ERA5 hourly time series on single levels"),
    );
    kv(
        "url",
        toml_str(&format!("{CDS_API}/processes/{ERA5_DATASET}")),
    );
    kv("request", toml_str(request));
    kv("retrieved", toml_str(retrieved));
    kv("sha256_of_download", toml_str(raw_sha));
    kv("format", toml_str("csv"));
    kv("license", toml_str(s.license));
    kv("license_url", toml_str(s.license_url));
    kv("note", toml_str(s.note));
    kv(
        "error_notes",
        toml_str(
            "A weather model on a 0.25 degree grid (about 25 km), not rain-gauge readings: the value \
             is the one grid point nearest the center, so a small place has one rain series and every \
             patch gets it. It often rains too much in light drizzle and misses local storms. Never \
             splice this series with another source's.",
        ),
    );
    kv("nodata", toml_str("-9999 (a month with an hour missing)"));
    t.push_str("\n[derived]\nby = \"logos opendata\"\n");
    t.push_str(&format!(
        "rows = {}\nmonths_with_data = {with}\n",
        months.len()
    ));
    t.push_str(&format!("bytes_downloaded = {raw_bytes}\n"));
    t.push_str("\n[area]\n");
    t.push_str(&format!(
        "west = {lon}\neast = {lon}\nsouth = {lat}\nnorth = {lat}\n"
    ));
    for (name, kind, unit, d) in [
        ("date", "string", "", "The month, YYYY-MM."),
        (
            "value",
            "number",
            "mm",
            "The month's rain, millimeters; -9999 where there is no data.",
        ),
    ] {
        t.push_str(&format!(
            "\n[[column]]\nname = {}\ntype = {}\n",
            toml_str(name),
            toml_str(kind)
        ));
        if !unit.is_empty() {
            t.push_str(&format!("unit = {}\n", toml_str(unit)));
        }
        t.push_str(&format!("description = {}\n", toml_str(d)));
    }
    t
}

/// Gets monthly rain for the place's center point from ERA5 with the saved key and writes the
/// series the way every rain source does (`data/series/rain-monthly.csv`, its dictionary, the
/// credit in `ATTRIBUTION.md`, the `rain` layer). Replaces the rain the model already has, and
/// only once the whole series is in hand.
pub fn live_rain(
    live: &Live<'_>,
    job: u64,
    area: Envelope,
    from: i32,
    to: i32,
    folder: &Path,
    emit: &mut dyn FnMut(Event),
) -> Outcome {
    let s = &CDS;
    let mut say = |state: &'static str, text: String| {
        emit(Event {
            job,
            source: s.id.into(),
            state,
            text,
        })
    };
    let last_year: i32 = today()
        .get(0..4)
        .and_then(|y| y.parse().ok())
        .unwrap_or(2100);
    if from > to {
        return fail(
            s,
            folder,
            "The first year is after the last.".into(),
            false,
            &mut say,
        );
    }
    if from < ERA5_FIRST_YEAR || to > last_year {
        return fail(
            s,
            folder,
            format!(
                "ERA5 covers {ERA5_FIRST_YEAR} to {last_year}; the years asked for are {from} to {to}."
            ),
            false,
            &mut say,
        );
    }
    let key = match key_of(live.store, s) {
        Ok(Some(k)) => k,
        Ok(None) => {
            return fail(
                s,
                folder,
                "No Copernicus key is saved. Add one in Settings, Open data.".into(),
                false,
                &mut say,
            );
        }
        Err(e) => return fail(s, folder, e, false, &mut say),
    };
    let (lon, lat) = (
        (area.min_x + area.max_x) / 2.0,
        (area.min_y + area.max_y) / 2.0,
    );
    let request = era5_request(lon, lat, from, to);
    let keyed = |method: Method, url: String, body: Option<String>| Request {
        method,
        url,
        headers: vec![
            ("accept".into(), "application/json".into()),
            ("content-type".into(), "application/json".into()),
        ],
        body,
        key: Some((s.auth, key.clone())),
    };
    let stop =
        |say: &mut dyn FnMut(&'static str, String)| fail(s, folder, String::new(), true, say);
    let plain_err = |e: HttpError| scrub(&e.to_string(), key.reveal());

    say(
        "running",
        format!("Sending the request for {from} to {to} to the Copernicus Climate Data Store."),
    );
    let sent = match live.http.send(&keyed(
        Method::Post,
        format!("{CDS_API}/processes/{ERA5_DATASET}/execution"),
        Some(request.clone()),
    )) {
        Ok(r) => r,
        Err(e) => return fail(s, folder, plain_err(e), false, &mut say),
    };
    if !(200..300).contains(&sent.status) {
        return fail(s, folder, refusal(s, &sent, key.reveal()), false, &mut say);
    }
    let Some(job_id) = serde_json::from_slice::<serde_json::Value>(&sent.body)
        .ok()
        .and_then(|v| v.get("jobID").and_then(|j| j.as_str()).map(str::to_string))
    else {
        return fail(
            s,
            folder,
            "The Copernicus service did not say which job it made.".into(),
            false,
            &mut say,
        );
    };
    if job_id.is_empty()
        || !job_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return fail(
            s,
            folder,
            "The Copernicus service sent a job name Logos does not trust.".into(),
            false,
            &mut say,
        );
    }
    // Wait in the service's queue. It is free and shared: it can take minutes.
    let mut waited = 0u64;
    let mut state_seen = String::new();
    for look in 0..POLL_LOOKS {
        if live.cancel.load(Ordering::Relaxed) {
            return stop(&mut say);
        }
        let r = match live.http.send(&keyed(
            Method::Get,
            format!("{CDS_API}/jobs/{job_id}"),
            None,
        )) {
            Ok(r) => r,
            Err(e) => return fail(s, folder, plain_err(e), false, &mut say),
        };
        if !(200..300).contains(&r.status) {
            return fail(s, folder, refusal(s, &r, key.reveal()), false, &mut say);
        }
        let status = serde_json::from_slice::<serde_json::Value>(&r.body)
            .ok()
            .and_then(|v| v.get("status").and_then(|j| j.as_str()).map(str::to_string))
            .unwrap_or_default();
        match status.as_str() {
            "successful" => break,
            "failed" | "dismissed" | "rejected" => {
                let why = serde_json::from_slice::<serde_json::Value>(&r.body)
                    .ok()
                    .and_then(|v| {
                        v.pointer("/reason")
                            .or_else(|| v.pointer("/message"))
                            .and_then(|m| m.as_str())
                            .map(|m| scrub(m, key.reveal()))
                    });
                return fail(
                    s,
                    folder,
                    format!(
                        "The Copernicus service could not make the file{}.",
                        why.map_or(String::new(), |w| format!(": {w}"))
                    ),
                    false,
                    &mut say,
                );
            }
            other => {
                if other != state_seen || look % 6 == 0 {
                    say(
                        "waiting",
                        format!(
                            "The Copernicus service has the request ({}). Waited {} s; this can take several minutes.",
                            if other == "running" {
                                "running"
                            } else {
                                "queued"
                            },
                            waited
                        ),
                    );
                    state_seen = other.to_string();
                }
                live.http.pause(POLL_SECONDS);
                waited += POLL_SECONDS;
            }
        }
        if look + 1 == POLL_LOOKS {
            return fail(
                s,
                folder,
                "The Copernicus service is still working after half an hour. Try again later; its queue is busy.".into(),
                false,
                &mut say,
            );
        }
    }
    let results = match live.http.send(&keyed(
        Method::Get,
        format!("{CDS_API}/jobs/{job_id}/results"),
        None,
    )) {
        Ok(r) => r,
        Err(e) => return fail(s, folder, plain_err(e), false, &mut say),
    };
    if !(200..300).contains(&results.status) {
        return fail(
            s,
            folder,
            refusal(s, &results, key.reveal()),
            false,
            &mut say,
        );
    }
    let href = serde_json::from_slice::<serde_json::Value>(&results.body)
        .ok()
        .and_then(|v| {
            v.pointer("/asset/value/href")
                .and_then(|h| h.as_str())
                .map(str::to_string)
        });
    let Some(href) = href.filter(|h| h.starts_with("https://")) else {
        return fail(
            s,
            folder,
            "The Copernicus service did not give a secure place to download the file.".into(),
            false,
            &mut say,
        );
    };
    say("running", "Downloading the rain file.".into());
    // The file store takes no key, so none is sent there.
    let file = match live.http.send(&Request {
        method: Method::Get,
        url: href,
        headers: Vec::new(),
        body: None,
        key: None,
    }) {
        Ok(r) if (200..300).contains(&r.status) => r,
        Ok(r) => return fail(s, folder, refusal(s, &r, key.reveal()), false, &mut say),
        Err(e) => return fail(s, folder, plain_err(e), false, &mut say),
    };
    if live.cancel.load(Ordering::Relaxed) {
        return stop(&mut say);
    }
    let text = String::from_utf8_lossy(&file.body).into_owned();
    let months = match monthly_from_csv(&text, from, to) {
        Ok(m) => m,
        Err(e) => {
            return fail(
                s,
                folder,
                format!("The file came, but is not what was expected: {e}"),
                false,
                &mut say,
            );
        }
    };
    let missing = months.iter().filter(|m| m.2.is_none()).count();
    if missing == months.len() {
        return fail(
            s,
            folder,
            "The file held no complete month.".into(),
            false,
            &mut say,
        );
    }
    say("running", "Making the monthly series.".into());
    let retrieved = today();
    let raw_sha = sha256_hex(&file.body);
    let dict = era5_dictionary(
        &months,
        lon,
        lat,
        &request,
        &raw_sha,
        file.body.len() as u64,
        &retrieved,
    );
    if let Err(e) = write_series_files(folder, &series_csv(&months), &dict) {
        return fail(s, folder, e, false, &mut say);
    }
    let credit = format!(
        "{} Data accessed {retrieved}. License: {}.",
        s.credit, s.license
    );
    if let Err(e) = crate::place::realrain::write_credit(folder, "era5", &credit, s.citation) {
        return fail(s, folder, e, false, &mut say);
    }
    let read_note = crate::place::rainlayer::register(folder, &retrieved).err();
    let tail = read_note.map_or(String::new(), |n| format!(" {n}"));
    let text = format!(
        "Rain saved from ERA5: {} months{}. The credit is in data/ATTRIBUTION.md.{tail}",
        months.len(),
        if missing > 0 {
            format!(", {missing} without data")
        } else {
            String::new()
        }
    );
    say("done", text.clone());
    Outcome {
        source: s.id.into(),
        ok: true,
        cancelled: false,
        text,
        files: vec![
            "data/series/rain-monthly.csv".into(),
            "data/series/rain-monthly.dictionary.toml".into(),
            "data/ATTRIBUTION.md".into(),
        ],
        credit: Some(credit),
        bytes: file.body.len() as u64,
        unchanged: false,
    }
}

/// Writes the two series files, each to a temporary name and then into place, so a failure in
/// between leaves the old pair.
fn write_series_files(folder: &Path, csv: &str, dictionary: &str) -> Result<(), String> {
    let dir: PathBuf = folder.join("data/series");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let put = |name: &str, text: &str| -> Result<(PathBuf, PathBuf), String> {
        let tmp = dir.join(format!("{name}.opendata-part"));
        std::fs::write(&tmp, text).map_err(|e| format!("The series could not be saved ({e})."))?;
        Ok((tmp, dir.join(name)))
    };
    let a = put("rain-monthly.csv", csv)?;
    let b = put("rain-monthly.dictionary.toml", dictionary)?;
    for (tmp, to) in [a, b] {
        std::fs::rename(&tmp, &to).map_err(|e| format!("The series could not be saved ({e})."))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
