//! Tests for the open data sources that need a key. No network and no real key: a fake server
//! answers, and the "key" is a made-up string the tests look for in everything they can see.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use logos_geo::Envelope;
use logos_geo::place::dto::RegionSpec;
use logos_geo::place::region::Region;
use logos_secrets::{Scope, SecretStore, SecretValue, SecretsError};

use super::*;

const KEY: &str = "test-key-0123456789-abcdef";

// ---------------------------------------------------------------------------------- fixtures

#[derive(Default)]
struct Mem(BTreeMap<(String, String), String>);

impl SecretStore for Mem {
    fn describe(&self) -> String {
        "memory".into()
    }
    fn get(&self, scope: &Scope, name: &str) -> Result<Option<SecretValue>, SecretsError> {
        Ok(self
            .0
            .get(&(scope.key(), name.to_string()))
            .map(|v| SecretValue::new(v.clone())))
    }
    fn set(&mut self, scope: &Scope, name: &str, v: &SecretValue) -> Result<(), SecretsError> {
        self.0
            .insert((scope.key(), name.to_string()), v.reveal().to_string());
        Ok(())
    }
    fn delete(&mut self, scope: &Scope, name: &str) -> Result<bool, SecretsError> {
        Ok(self.0.remove(&(scope.key(), name.to_string())).is_some())
    }
    fn names(&self, scope: &Scope) -> Result<Vec<String>, SecretsError> {
        Ok(self
            .0
            .keys()
            .filter(|(s, _)| *s == scope.key())
            .map(|(_, n)| n.clone())
            .collect())
    }
}

fn keyed_store() -> Mem {
    let mut m = Mem::default();
    for s in ALL {
        set_key(&mut m, s.id, KEY).unwrap();
    }
    m
}

/// What the fake server saw of a request (never the key's text, only whether and how it came).
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    method: Method,
    url: String,
    header: Option<(String, String)>,
    query_key: bool,
    body: Option<String>,
}

type Handler = Box<dyn Fn(&Request, usize) -> Result<Response, HttpError> + Sync>;

struct Fake {
    seen: Mutex<Vec<Seen>>,
    handler: Handler,
}

impl Fake {
    fn new(f: impl Fn(&Request, usize) -> Result<Response, HttpError> + Sync + 'static) -> Fake {
        Fake {
            seen: Mutex::new(Vec::new()),
            handler: Box::new(f),
        }
    }
    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

impl Http for Fake {
    fn send(&self, req: &Request) -> Result<Response, HttpError> {
        // The key is never in the address or the headers Logos built.
        assert!(!req.url.contains(KEY), "the key is in the URL: {}", req.url);
        assert!(req.headers.iter().all(|(_, v)| !v.contains(KEY)));
        let (header, query_key) = match &req.key {
            Some((Auth::Header(n, prefix), v)) => {
                assert_eq!(v.reveal(), KEY);
                (Some((n.to_string(), prefix.to_string())), false)
            }
            Some((Auth::Query(_), _)) => (None, true),
            None => (None, false),
        };
        let n = {
            let mut seen = self.seen.lock().unwrap();
            seen.push(Seen {
                method: req.method,
                url: req.url.clone(),
                header,
                query_key,
                body: req.body.clone(),
            });
            seen.len() - 1
        };
        (self.handler)(req, n)
    }
    fn pause(&self, _: u64) {}
}

fn ok(body: &str) -> Result<Response, HttpError> {
    Ok(Response {
        status: 200,
        body: body.as_bytes().to_vec(),
    })
}

fn status(code: u16, body: &str) -> Result<Response, HttpError> {
    Ok(Response {
        status: code,
        body: body.as_bytes().to_vec(),
    })
}

fn temp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("logos-opendata-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

// ---------------------------------------------------------------------------- the credentials

#[test]
fn the_cards_say_whether_a_key_is_saved_and_never_show_it() {
    let mut m = Mem::default();
    let before = cards(&m).unwrap();
    assert_eq!(before.len(), ALL.len());
    assert!(before.iter().all(|c| !c.saved));
    set_key(&mut m, "cds", &format!("  {KEY}\n")).unwrap();
    let after = cards(&m).unwrap();
    let cds = after.iter().find(|c| c.id == "cds").unwrap();
    assert!(cds.saved && !cds.from_environment && cds.can_test);
    assert!(after.iter().filter(|c| c.saved).count() == 1);
    // Nothing the page is sent holds the key or a piece of it.
    let json = serde_json::to_string(&after).unwrap();
    assert!(!json.contains(KEY) && !json.contains("test-key"), "{json}");
    assert!(!format!("{after:?}").contains(KEY));
    // The saved value was trimmed and went to the user's scope under the source's name.
    assert_eq!(
        m.get(&Scope::User, "CDSAPI_KEY").unwrap().unwrap().reveal(),
        KEY
    );
}

#[test]
fn an_empty_key_and_an_unknown_source_are_refused_in_words() {
    let mut m = Mem::default();
    assert!(set_key(&mut m, "cds", "   ").unwrap_err().contains("empty"));
    assert!(
        set_key(&mut m, "nope", KEY)
            .unwrap_err()
            .contains("not an open data source")
    );
    assert!(m.names(&Scope::User).unwrap().is_empty());
}

#[test]
fn a_key_is_removed_and_the_card_says_so() {
    let mut m = keyed_store();
    assert!(remove_key(&mut m, "ncei").unwrap());
    assert!(!remove_key(&mut m, "ncei").unwrap());
    let c = cards(&m).unwrap();
    assert!(!c.iter().find(|c| c.id == "ncei").unwrap().saved);
    assert!(c.iter().find(|c| c.id == "cds").unwrap().saved);
}

#[test]
fn every_card_has_a_page_to_get_the_key_and_the_terms_to_read() {
    for s in ALL {
        assert!(s.key_url.starts_with("https://"), "{}", s.id);
        assert!(s.terms_url.starts_with("https://"), "{}", s.id);
        assert!(!s.key_steps.is_empty() && !s.host.is_empty());
        logos_secrets::check_name(s.secret).unwrap();
    }
    // Where the key lives is one name each.
    let names: std::collections::BTreeSet<_> = ALL.iter().map(|s| s.secret).collect();
    assert_eq!(names.len(), ALL.len());
}

#[test]
fn the_cards_say_what_cannot_download_yet_and_why() {
    let c = cards(&Mem::default()).unwrap();
    let live = |id: &str| c.iter().find(|c| c.id == id).unwrap().live;
    assert!(live("cds").is_none());
    assert!(
        live("opentopography")
            .unwrap()
            .contains("never puts a key in an address")
    );
    assert!(live("earthdata").unwrap().contains("Not built yet"));
    assert!(live("ncei").unwrap().contains("Not built yet"));
}

// ------------------------------------------------------------------------------------ test

#[test]
fn a_test_sends_the_key_as_a_header_and_reads_the_answer() {
    let m = keyed_store();
    let fake = Fake::new(|_, _| ok("{}"));
    let r = test(&fake, &m, "cds").unwrap();
    assert!(r.ok, "{}", r.words);
    let seen = fake.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(
        seen[0].header,
        Some(("PRIVATE-TOKEN".into(), String::new()))
    );
    assert!(
        !seen[0].query_key
            && seen[0]
                .url
                .starts_with("https://cds.climate.copernicus.eu/")
    );
    // NCEI's header is `token`.
    let r = test(&fake, &m, "ncei").unwrap();
    assert!(r.ok);
    assert_eq!(fake.seen()[1].header.as_ref().unwrap().0, "token");
}

#[test]
fn a_refused_key_is_said_plainly_and_without_the_key() {
    let m = keyed_store();
    let fake = Fake::new(|_, _| status(401, &format!("bad key {KEY}")));
    let r = test(&fake, &m, "cds").unwrap();
    assert!(!r.ok);
    assert!(r.words.contains("refused the key"), "{}", r.words);
    assert!(!r.words.contains(KEY));
    let busy = Fake::new(|_, _| status(429, ""));
    assert!(
        test(&busy, &m, "cds")
            .unwrap()
            .words
            .contains("too many requests")
    );
    let odd = Fake::new(|_, _| status(418, ""));
    assert!(test(&odd, &m, "cds").unwrap().words.contains("418"));
}

#[test]
fn a_test_offline_says_the_computer_cannot_reach_the_host() {
    let m = keyed_store();
    let fake = Fake::new(|_, _| Err(HttpError::Offline("cds.climate.copernicus.eu".into())));
    let r = test(&fake, &m, "cds").unwrap();
    assert!(!r.ok);
    assert!(
        r.words
            .contains("could not reach cds.climate.copernicus.eu"),
        "{}",
        r.words
    );
}

#[test]
fn without_a_key_a_test_sends_nothing() {
    let fake = Fake::new(|_, _| ok("{}"));
    let r = test(&fake, &Mem::default(), "cds").unwrap();
    assert!(!r.ok && r.words.contains("No key is saved"));
    assert!(fake.seen().is_empty());
}

#[test]
fn a_key_that_would_go_in_a_url_is_never_tested_and_nothing_is_sent() {
    let m = keyed_store();
    let fake = Fake::new(|_, _| ok("{}"));
    for id in ["opentopography", "earthdata"] {
        let r = test(&fake, &m, id).unwrap();
        assert!(!r.ok, "{id}");
    }
    assert!(fake.seen().is_empty());
}

#[test]
fn scrub_takes_a_key_out_of_text() {
    assert_eq!(scrub(&format!("a {KEY} b {KEY}"), KEY), "a [key] b [key]");
    // A very short value is not scrubbed (it would eat ordinary words).
    assert_eq!(scrub("abc", "ab"), "abc");
}

#[test]
fn a_key_never_prints_through_debug() {
    let req = Request {
        method: Method::Get,
        url: "https://x.example/".into(),
        headers: Vec::new(),
        body: None,
        key: Some((Auth::Header("token", ""), SecretValue::new(KEY))),
    };
    assert!(!format!("{req:?}").contains(KEY));
}

// ----------------------------------------------------------------------------------- consent

#[test]
fn the_consent_question_names_the_host_and_what_is_sent() {
    let q = consent_question("cds").unwrap();
    assert_eq!(q.host, "cds.climate.copernicus.eu");
    assert!(q.question.contains("cds.climate.copernicus.eu"));
    assert!(q.question.contains("center point"));
    assert!(q.question.contains("once"));
    assert!(consent_question("nope").is_err());
}

#[test]
fn consent_is_per_source_and_only_known_ids_count() {
    let v = serde_json::json!(["cds", "nope", 7, "opentopography"]);
    let list = approved_from(Some(&v));
    assert_eq!(list, vec!["cds".to_string(), "opentopography".to_string()]);
    assert!(is_approved(&list, "cds"));
    assert!(!is_approved(&list, "ncei"));
    assert!(approved_from(None).is_empty());
    assert!(approved_from(Some(&serde_json::json!("cds"))).is_empty());
}

// ------------------------------------------------------------------------------------- rain

fn hourly(from: i32, to: i32, skip: Option<(i32, u32)>, per_hour_m: f64) -> String {
    let mut s = String::from("# ERA5 time series\nvalid_time,latitude,longitude,tp\n");
    for y in from..=to {
        for m in 1..=12u32 {
            if skip == Some((y, m)) {
                continue;
            }
            for d in 1..=days_in(y, m) {
                for h in 0..24 {
                    s.push_str(&format!(
                        "{y:04}-{m:02}-{d:02} {h:02}:00:00,33.45,-112.07,{per_hour_m}\n"
                    ));
                }
            }
        }
    }
    s
}

#[test]
fn the_hourly_file_becomes_monthly_millimeters_and_a_short_month_is_no_data() {
    // 0.0001 m an hour: January has 744 hours = 74.4 mm; February 1999 has 672 = 67.2.
    let csv = hourly(1999, 2000, Some((2000, 3)), 0.0001);
    let m = monthly_from_csv(&csv, 1999, 2000).unwrap();
    assert_eq!(m.len(), 24);
    assert_eq!(m[0].0, 1999);
    assert!((m[0].2.unwrap() - 74.4).abs() < 1e-6);
    assert!((m[1].2.unwrap() - 67.2).abs() < 1e-6);
    // 2000 is a leap year.
    assert!((m[13].2.unwrap() - 69.6).abs() < 1e-6);
    assert_eq!(m[14], (2000, 3, None));
    assert!(series_csv(&m).contains("2000-03,-9999\n"));
    assert!(series_csv(&m).starts_with("date,value\n1999-01,74.400\n"));
}

#[test]
fn a_file_that_is_not_the_series_is_refused_in_words() {
    assert!(
        monthly_from_csv("", 2000, 2000)
            .unwrap_err()
            .contains("empty")
    );
    assert!(
        monthly_from_csv("a,b\n1,2\n", 2000, 2000)
            .unwrap_err()
            .contains("time column")
    );
    assert!(
        monthly_from_csv("time,x\n2000-01-01 00:00:00,1\n", 2000, 2000)
            .unwrap_err()
            .contains("precipitation")
    );
    assert!(
        monthly_from_csv("time,tp\nnonsense\n", 2000, 2000)
            .unwrap_err()
            .contains("no hourly values")
    );
}

/// A model folder with a `logos.toml` that has a world, so the rain layer can be registered.
fn model(name: &str) -> std::path::PathBuf {
    let dir = temp(name);
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::write(
        dir.join("logos.toml"),
        "[landscape.place]\ncrs = \"EPSG:32612\"\nwidth = 2\nheight = 2\n",
    )
    .unwrap();
    dir
}

fn cds_server(file: String) -> Fake {
    Fake::new(move |req, n| {
        let u = req.url.as_str();
        if u.ends_with("/execution") {
            // The page's own request is in the body, with no key in it.
            assert!(req.body.as_ref().unwrap().contains("total_precipitation"));
            status(201, r#"{"status":"accepted","jobID":"job-1"}"#)
        } else if u.ends_with("/jobs/job-1") {
            // Queued first, then running, then done.
            match n {
                0..=1 => ok(r#"{"status":"accepted"}"#),
                2 => ok(r#"{"status":"running"}"#),
                _ => ok(r#"{"status":"successful"}"#),
            }
        } else if u.ends_with("/jobs/job-1/results") {
            ok(r#"{"asset":{"value":{"href":"https://store.example.invalid/era5.csv"}}}"#)
        } else if u.starts_with("https://store.example.invalid/") {
            assert!(req.key.is_none(), "the key went to the file store");
            ok(&file)
        } else {
            status(404, "")
        }
    })
}

fn collect() -> (Mutex<Vec<Event>>, AtomicBool) {
    (Mutex::new(Vec::new()), AtomicBool::new(false))
}

#[test]
fn live_rain_writes_the_series_its_dictionary_the_credit_and_the_layer() {
    let dir = model("rain-ok");
    let store = keyed_store();
    let fake = cds_server(hourly(1999, 2000, None, 0.0001));
    let (events, cancel) = collect();
    let cache = dir.join("cache");
    let live = Live {
        http: &fake,
        store: &store,
        cancel: &cancel,
        cache: &cache,
        key_in_url: false,
    };
    let area = Envelope::new(-112.1, -112.0, 33.4, 33.5);
    let out = live_rain(&live, 7, area, 1999, 2000, &dir, &mut |e| {
        events.lock().unwrap().push(e)
    });
    assert!(out.ok, "{}", out.text);
    assert!(!out.unchanged && out.files.len() == 3);
    let csv = std::fs::read_to_string(dir.join("data/series/rain-monthly.csv")).unwrap();
    assert!(csv.starts_with("date,value\n1999-01,74.400\n"));
    assert_eq!(csv.lines().count(), 25);
    let dict =
        std::fs::read_to_string(dir.join("data/series/rain-monthly.dictionary.toml")).unwrap();
    for needle in [
        "source_id = \"era5\"",
        "total_precipitation",
        "sha256_of_download",
        "retrieved",
        "license",
    ] {
        assert!(dict.contains(needle), "{needle}\n{dict}");
    }
    assert!(!dict.contains(KEY));
    let credit = std::fs::read_to_string(dir.join("data/ATTRIBUTION.md")).unwrap();
    assert!(
        credit.contains("Copernicus Climate Change Service"),
        "{credit}"
    );
    // The model reads it through its world's `rain` layer.
    let toml = std::fs::read_to_string(dir.join("logos.toml")).unwrap();
    assert!(toml.contains("rain"), "{toml}");
    // The request: one POST with the header, the polls, the results, then the file with no key.
    let seen = fake.seen();
    assert_eq!(seen[0].method, Method::Post);
    assert!(
        seen[0]
            .body
            .as_ref()
            .unwrap()
            .contains("1999-01-01/2000-12-31")
    );
    assert!(seen[..seen.len() - 1].iter().all(|s| s.header.is_some()));
    assert!(seen.last().unwrap().header.is_none());
    // Progress in words, ending in one `done`.
    let ev = events.lock().unwrap();
    assert!(
        ev.iter()
            .any(|e| e.state == "waiting" && e.text.contains("several minutes"))
    );
    assert_eq!(ev.last().unwrap().state, "done");
    assert_eq!(ev.iter().filter(|e| e.state == "done").count(), 1);
    let all = serde_json::to_string(&*ev).unwrap();
    assert!(!all.contains(KEY));
}

#[test]
fn a_refused_request_changes_nothing_and_says_what_the_model_keeps() {
    let dir = model("rain-refused");
    std::fs::create_dir_all(dir.join("data/series")).unwrap();
    std::fs::write(
        dir.join("data/series/rain-monthly.csv"),
        "date,value\n1999-01,1.000\n",
    )
    .unwrap();
    let store = keyed_store();
    let fake = Fake::new(|_, _| status(403, r#"{"detail":"required licences not accepted"}"#));
    let (_, cancel) = collect();
    let cache = dir.join("cache");
    let live = Live {
        http: &fake,
        store: &store,
        cancel: &cancel,
        cache: &cache,
        key_in_url: false,
    };
    let area = Envelope::new(-112.1, -112.0, 33.4, 33.5);
    let out = live_rain(&live, 1, area, 1999, 1999, &dir, &mut |_| {});
    assert!(!out.ok && out.unchanged && !out.cancelled);
    assert!(out.text.contains("refused the request"), "{}", out.text);
    assert!(
        out.text.contains("required licences not accepted"),
        "{}",
        out.text
    );
    assert!(
        out.text.contains("keeps the rain it already has"),
        "{}",
        out.text
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("data/series/rain-monthly.csv")).unwrap(),
        "date,value\n1999-01,1.000\n"
    );
}

#[test]
fn offline_changes_nothing_and_says_so() {
    let dir = model("rain-offline");
    let store = keyed_store();
    let fake = Fake::new(|_, _| Err(HttpError::Offline("cds.climate.copernicus.eu".into())));
    let (_, cancel) = collect();
    let cache = dir.join("cache");
    let live = Live {
        http: &fake,
        store: &store,
        cancel: &cancel,
        cache: &cache,
        key_in_url: false,
    };
    let out = live_rain(
        &live,
        1,
        Envelope::new(-112.1, -112.0, 33.4, 33.5),
        1999,
        1999,
        &dir,
        &mut |_| {},
    );
    assert!(!out.ok && out.unchanged);
    assert!(
        out.text
            .contains("could not reach cds.climate.copernicus.eu"),
        "{}",
        out.text
    );
    assert!(out.text.contains("model has no rain yet"), "{}", out.text);
    assert!(!dir.join("data/series/rain-monthly.csv").exists());
}

#[test]
fn a_failed_job_in_the_queue_is_reported_in_words() {
    let dir = model("rain-failed");
    let store = keyed_store();
    let fake = Fake::new(|req, _| {
        if req.url.ends_with("/execution") {
            status(201, r#"{"jobID":"job-1"}"#)
        } else {
            ok(&format!(
                r#"{{"status":"failed","reason":"too much data {KEY}"}}"#
            ))
        }
    });
    let (_, cancel) = collect();
    let cache = dir.join("cache");
    let live = Live {
        http: &fake,
        store: &store,
        cancel: &cancel,
        cache: &cache,
        key_in_url: false,
    };
    let out = live_rain(
        &live,
        1,
        Envelope::new(-112.1, -112.0, 33.4, 33.5),
        1950,
        2000,
        &dir,
        &mut |_| {},
    );
    assert!(!out.ok);
    assert!(
        out.text
            .contains("could not make the file: too much data [key]"),
        "{}",
        out.text
    );
}

#[test]
fn a_stop_between_looks_is_a_cancel_and_writes_nothing() {
    let dir = model("rain-cancel");
    let store = keyed_store();
    let cancel = AtomicBool::new(false);
    let fake = Fake::new(|req, _| {
        if req.url.ends_with("/execution") {
            status(201, r#"{"jobID":"job-1"}"#)
        } else {
            ok(r#"{"status":"running"}"#)
        }
    });
    // Stop as soon as the first look is made.
    struct Stopping<'a>(&'a Fake, &'a AtomicBool);
    impl Http for Stopping<'_> {
        fn send(&self, r: &Request) -> Result<Response, HttpError> {
            let out = self.0.send(r);
            if r.method == Method::Get {
                self.1.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            out
        }
        fn pause(&self, _: u64) {}
    }
    let http = Stopping(&fake, &cancel);
    let cache = dir.join("cache");
    let live = Live {
        http: &http,
        store: &store,
        cancel: &cancel,
        cache: &cache,
        key_in_url: false,
    };
    let out = live_rain(
        &live,
        1,
        Envelope::new(-112.1, -112.0, 33.4, 33.5),
        1999,
        1999,
        &dir,
        &mut |_| {},
    );
    assert!(out.cancelled && !out.ok && out.unchanged);
    assert!(out.text.starts_with("Stopped."));
    assert!(!dir.join("data/series").exists());
}

#[test]
fn years_outside_era5_and_no_key_are_refused_before_anything_is_sent() {
    let dir = model("rain-refuse");
    let fake = Fake::new(|_, _| ok("{}"));
    let (_, cancel) = collect();
    let cache = dir.join("cache");
    let area = Envelope::new(-112.1, -112.0, 33.4, 33.5);
    let with = keyed_store();
    let live = Live {
        http: &fake,
        store: &with,
        cancel: &cancel,
        cache: &cache,
        key_in_url: false,
    };
    let o = live_rain(&live, 1, area, 1900, 1950, &dir, &mut |_| {});
    assert!(o.text.contains("ERA5 covers 1940"), "{}", o.text);
    let o = live_rain(&live, 1, area, 2000, 1990, &dir, &mut |_| {});
    assert!(
        o.text.contains("first year is after the last"),
        "{}",
        o.text
    );
    let none = Mem::default();
    let live = Live {
        http: &fake,
        store: &none,
        cancel: &cancel,
        cache: &cache,
        key_in_url: false,
    };
    let o = live_rain(&live, 1, area, 1990, 2000, &dir, &mut |_| {});
    assert!(o.text.contains("No Copernicus key is saved"), "{}", o.text);
    assert!(fake.seen().is_empty());
}

#[test]
fn a_job_name_that_is_not_plain_is_not_trusted() {
    let dir = model("rain-badjob");
    let store = keyed_store();
    let fake = Fake::new(|_, _| status(201, r#"{"jobID":"../../x"}"#));
    let (_, cancel) = collect();
    let cache = dir.join("cache");
    let live = Live {
        http: &fake,
        store: &store,
        cancel: &cancel,
        cache: &cache,
        key_in_url: false,
    };
    let o = live_rain(
        &live,
        1,
        Envelope::new(-112.1, -112.0, 33.4, 33.5),
        1999,
        1999,
        &dir,
        &mut |_| {},
    );
    assert!(!o.ok && o.text.contains("does not trust"), "{}", o.text);
    assert_eq!(fake.seen().len(), 1);
}

#[test]
fn a_download_address_that_is_not_https_is_refused() {
    let dir = model("rain-http");
    let store = keyed_store();
    let fake = Fake::new(|req, _| {
        if req.url.ends_with("/execution") {
            status(201, r#"{"jobID":"j"}"#)
        } else if req.url.ends_with("/results") {
            ok(r#"{"asset":{"value":{"href":"http://elsewhere.example/x.csv"}}}"#)
        } else {
            ok(r#"{"status":"successful"}"#)
        }
    });
    let (_, cancel) = collect();
    let cache = dir.join("cache");
    let live = Live {
        http: &fake,
        store: &store,
        cancel: &cancel,
        cache: &cache,
        key_in_url: false,
    };
    let o = live_rain(
        &live,
        1,
        Envelope::new(-112.1, -112.0, 33.4, 33.5),
        1999,
        1999,
        &dir,
        &mut |_| {},
    );
    assert!(!o.ok && o.text.contains("secure place"), "{}", o.text);
}

// ------------------------------------------------------------------------------- elevation

fn dem_fixture() -> Vec<u8> {
    include_bytes!("../../../../logos-geo/tests/fixtures/glo30_like.tif").to_vec()
}

fn place_model(name: &str, region: &Region, patch: f64) -> std::path::PathBuf {
    let dir = temp(name);
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::write(dir.join("data/place.prj"), "PRJ").unwrap();
    let g = region.patch_grid(patch).unwrap();
    let e = g.envelope;
    std::fs::write(
        dir.join("logos.toml"),
        format!(
            "[engine]\nkind = \"native\"\n\n[landscape.place]\ncrs = \"WGS 84 / UTM zone {z}{n}\"\nzone = {z}\n\
south = {s}\npatch_size_m = {patch}\nwidth = {w}\nheight = {h}\nmin_pxcor = 0\nmin_pycor = 0\n\
envelope = [{a}, {b}, {c}, {d}]\nprj = \"data/place.prj\"\n",
            z = g.zone,
            n = if g.south { "S" } else { "N" },
            s = g.south,
            w = g.width,
            h = g.height,
            a = e.min_x,
            b = e.max_x,
            c = e.min_y,
            d = e.max_y,
        ),
    )
    .unwrap();
    dir
}

fn spec_of(region: &Region, patch: f64) -> RegionSpec {
    let g = region.patch_grid(patch).unwrap();
    RegionSpec::UtmGrid {
        zone: g.zone,
        south: g.south,
        envelope: [
            g.envelope.min_x,
            g.envelope.max_x,
            g.envelope.min_y,
            g.envelope.max_y,
        ],
    }
}

#[test]
fn while_the_key_would_go_in_a_url_elevation_sends_nothing_and_says_why() {
    let region = Region::centered(10.016, 40.988, 1500.0, 1000.0).unwrap();
    let dir = place_model("dem-blocked", &region, 30.0);
    let store = keyed_store();
    let fake = Fake::new(|_, _| ok("{}"));
    let (events, cancel) = collect();
    let cache = dir.join("cache");
    let live = Live {
        http: &fake,
        store: &store,
        cancel: &cancel,
        cache: &cache,
        key_in_url: KEY_IN_URL_ALLOWED,
    };
    const { assert!(!KEY_IN_URL_ALLOWED, "the rule: a key is never in a URL") };
    let out = live_elevation(&live, 1, &spec_of(&region, 30.0), 30.0, &dir, &mut |e| {
        events.lock().unwrap().push(e)
    });
    assert!(!out.ok && out.unchanged);
    assert!(
        out.text.contains("never puts a key in an address"),
        "{}",
        out.text
    );
    assert!(fake.seen().is_empty());
    assert_eq!(events.lock().unwrap().last().unwrap().state, "failed");
}

#[test]
fn elevation_from_opentopography_becomes_the_models_elevation_layer() {
    let region = Region::centered(10.016, 40.988, 1500.0, 1000.0).unwrap();
    let dir = place_model("dem-ok", &region, 30.0);
    let store = keyed_store();
    let fake = Fake::new(|req, _| {
        assert!(
            req.url
                .starts_with("https://portal.opentopography.org/API/globaldem?demtype=COP30")
        );
        assert!(req.url.contains("outputFormat=GTiff"));
        Ok(Response {
            status: 200,
            body: dem_fixture(),
        })
    });
    let (events, cancel) = collect();
    let cache = dir.join("cache");
    let live = Live {
        http: &fake,
        store: &store,
        cancel: &cancel,
        cache: &cache,
        key_in_url: true,
    };
    let out = live_elevation(&live, 2, &spec_of(&region, 30.0), 30.0, &dir, &mut |e| {
        events.lock().unwrap().push(e)
    });
    assert!(out.ok, "{}", out.text);
    let seen = fake.seen();
    assert_eq!(seen.len(), 1);
    // The key was handed to the transport to add; the address Logos built has none.
    assert!(seen[0].query_key && !seen[0].url.contains(KEY));
    assert!(dir.join("data/elevation.asc").exists());
    let toml = std::fs::read_to_string(dir.join("logos.toml")).unwrap();
    assert!(toml.contains("relief"), "{toml}");
    // The provenance names OpenTopography's address, never a key.
    assert!(toml.contains("portal.opentopography.org"), "{toml}");
    assert!(!toml.contains(KEY));
    let credit = std::fs::read_to_string(dir.join("data/ATTRIBUTION.md")).unwrap();
    assert!(credit.contains("WorldDEM-30"), "{credit}");
    assert_eq!(events.lock().unwrap().last().unwrap().state, "done");
    // Nothing written anywhere holds the key.
    for f in [
        "data/elevation.dictionary.toml",
        "data/ATTRIBUTION.md",
        "logos.toml",
    ] {
        if let Ok(t) = std::fs::read_to_string(dir.join(f)) {
            assert!(!t.contains(KEY), "{f}");
        }
    }
}

#[test]
fn an_answer_that_is_not_an_elevation_file_is_said_in_words_and_changes_nothing() {
    let region = Region::centered(10.016, 40.988, 1500.0, 1000.0).unwrap();
    let dir = place_model("dem-text", &region, 30.0);
    let before = std::fs::read_to_string(dir.join("logos.toml")).unwrap();
    let store = keyed_store();
    let fake = Fake::new(|_, _| ok(r#"{"error":"daily limit reached"}"#));
    let (_, cancel) = collect();
    let cache = dir.join("cache");
    let live = Live {
        http: &fake,
        store: &store,
        cancel: &cancel,
        cache: &cache,
        key_in_url: true,
    };
    let out = live_elevation(&live, 2, &spec_of(&region, 30.0), 30.0, &dir, &mut |_| {});
    assert!(!out.ok && out.unchanged);
    assert!(
        out.text.contains("did not send an elevation file"),
        "{}",
        out.text
    );
    assert!(out.text.contains("daily limit reached"), "{}", out.text);
    assert_eq!(
        std::fs::read_to_string(dir.join("logos.toml")).unwrap(),
        before
    );
    assert!(!dir.join("data/elevation.asc").exists());
}

#[test]
fn a_refused_elevation_key_says_so_and_the_model_keeps_its_elevation() {
    let region = Region::centered(10.016, 40.988, 1500.0, 1000.0).unwrap();
    let dir = place_model("dem-401", &region, 30.0);
    std::fs::write(dir.join("data/elevation.asc"), "old").unwrap();
    let store = keyed_store();
    let fake = Fake::new(|_, _| status(401, "Unauthorized"));
    let (_, cancel) = collect();
    let cache = dir.join("cache");
    let live = Live {
        http: &fake,
        store: &store,
        cancel: &cancel,
        cache: &cache,
        key_in_url: true,
    };
    let out = live_elevation(&live, 2, &spec_of(&region, 30.0), 30.0, &dir, &mut |_| {});
    assert!(out.text.contains("refused the request"), "{}", out.text);
    assert!(
        out.text.contains("keeps the elevation it already has"),
        "{}",
        out.text
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("data/elevation.asc")).unwrap(),
        "old"
    );
}

#[test]
fn an_area_too_large_for_one_request_is_refused_before_asking() {
    let region = Region::rectangle(10.0, 40.0, 15.5, 45.5).unwrap();
    let dir = temp("dem-big");
    let store = keyed_store();
    let fake = Fake::new(|_, _| ok("{}"));
    let (_, cancel) = collect();
    let cache = dir.join("cache");
    let live = Live {
        http: &fake,
        store: &store,
        cancel: &cancel,
        cache: &cache,
        key_in_url: true,
    };
    let spec = RegionSpec::Bounds {
        west: 10.0,
        south: 40.0,
        east: 15.5,
        north: 45.5,
    };
    let _ = region;
    let out = live_elevation(&live, 2, &spec, 1000.0, &dir, &mut |_| {});
    assert!(
        out.text.contains("too large for one request"),
        "{}",
        out.text
    );
    assert!(fake.seen().is_empty());
}
