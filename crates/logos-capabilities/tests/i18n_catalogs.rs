//! The app translates some text that comes from this crate by looking up its exact English in
//! `app/src/i18n/en.json` (`app/src/hosttext.ts`): the analysis catalog of the Add an analysis
//! dialog, the summaries of the paradigm-library and analysis capabilities, and the resilience
//! indicators' labels, descriptions and expected change. This test fails when the two drift: a
//! string changed here must change in en.json (and so be translated again), and en.json keeps no
//! string this crate no longer sends. Text only: nothing here touches a simulation.
//!
//! `LOGOS_I18N_DUMP=<file> cargo test -p logos-capabilities --test i18n_catalogs` writes the
//! entries en.json should hold under these prefixes, to merge into it.

use std::collections::BTreeMap;
use std::path::PathBuf;

use logos_capabilities::{DiskHost, Layer, NoEnvironment, notebook, resilience_indicators};
use serde_json::Value;

/// The capabilities whose summary (their description, or a fixed `summary`) the app translates.
const SUMMARIZED: &[&str] = &[
    "noise_color",
    "fire_spread",
    "quantwealth",
    "economics",
    "memetics",
    "resilience_indicators",
];

const PREFIXES: &[&str] = &["analysiscat.", "capsummary.", "ews."];

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let out = out.trim_matches('_');
    // At most eight words keep the keys readable; a clash gets a number below.
    out.split('_').take(8).collect::<Vec<_>>().join("_")
}

fn put(map: &mut BTreeMap<String, String>, base: String, english: &str) {
    let prefix = &base[..=base.find('.').expect("a prefix")];
    let known = map
        .iter()
        .any(|(k, v)| k.starts_with(prefix) && v == english);
    if known && !base.contains(".title") && !base.contains(".purpose") {
        return; // the same English once is enough: the app looks it up by its text
    }
    let mut key = base.clone();
    let mut n = 2;
    while map.get(&key).is_some_and(|v| v != english) {
        key = format!("{base}_{n}");
        n += 1;
    }
    map.insert(key, english.to_string());
}

fn source(file: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join(file);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// What en.json should hold under the prefixes.
fn expected() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();

    let cat = notebook::analysis_catalog_with(&[]);
    for t in &cat.templates {
        put(&mut map, format!("analysiscat.{}.title", t.kind), &t.title);
        put(
            &mut map,
            format!("analysiscat.{}.purpose", t.kind),
            &t.purpose,
        );
    }
    for d in &cat.disciplines {
        put(&mut map, format!("analysiscat.discipline.{}", slug(d)), d);
    }
    for t in &cat.templates {
        for s in &t.slots {
            put(
                &mut map,
                format!("analysiscat.slot.{}", slug(&s.label)),
                &s.label,
            );
        }
    }

    let layer = Layer::new(Box::new(DiskHost::new(Box::new(NoEnvironment))));
    for info in layer.table() {
        let area = info.name.split('.').next().unwrap_or_default();
        let (in_area, action) = (
            SUMMARIZED.contains(&area),
            info.name.rsplit('.').next().unwrap_or_default(),
        );
        if (in_area && action != "apply") || area == "analysis" {
            put(
                &mut map,
                format!("capsummary.{}", info.name),
                &info.description,
            );
        }
    }
    // An apply's summary is a fixed string in its source: `const APPLY_SUMMARY: &str = "...";`.
    for area in SUMMARIZED {
        let src = source(&format!("{area}.rs"));
        let at = src
            .find("const APPLY_SUMMARY")
            .unwrap_or_else(|| panic!("{area}.rs has no APPLY_SUMMARY"));
        let rest = &src[at..];
        let open = rest.find('"').expect("a string") + 1;
        let close = open + rest[open..].find('"').expect("its end");
        put(
            &mut map,
            format!("capsummary.{area}.apply"),
            &rest[open..close],
        );
    }

    for i in resilience_indicators::catalog().indicators {
        map.insert(format!("ews.{}.label", i.name), i.label.clone());
        map.insert(format!("ews.{}.description", i.name), i.description.clone());
        map.insert(
            format!("ews.{}.expected", i.name),
            i.expected_near_transition.clone(),
        );
    }
    map
}

#[test]
fn the_app_catalog_holds_this_crates_english_exactly() {
    let want = expected();
    if let Ok(path) = std::env::var("LOGOS_I18N_DUMP") {
        std::fs::write(&path, serde_json::to_string_pretty(&want).unwrap()).unwrap();
    }
    for v in want.values() {
        assert!(
            !v.contains('{') && !v.contains('}'),
            "a message may not hold a brace: {v}"
        );
    }
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../app/src/i18n/en.json");
    let en: BTreeMap<String, Value> =
        serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    let have: BTreeMap<String, String> = en
        .into_iter()
        .filter(|(k, _)| PREFIXES.iter().any(|p| k.starts_with(p)))
        .map(|(k, v)| (k, v.as_str().unwrap_or_default().to_string()))
        .collect();
    let missing: Vec<_> = want
        .iter()
        .filter(|(k, v)| have.get(*k) != Some(v))
        .map(|(k, _)| k)
        .collect();
    let stale: Vec<_> = have.keys().filter(|k| !want.contains_key(*k)).collect();
    assert!(
        missing.is_empty() && stale.is_empty(),
        "en.json drifted from the host's English (run with LOGOS_I18N_DUMP=<file> and merge it).\nmissing or changed: {missing:?}\nstale: {stale:?}"
    );
}
