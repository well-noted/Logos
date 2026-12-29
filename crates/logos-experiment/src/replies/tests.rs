use super::*;

#[test]
fn portable_paths() {
    assert!(portable("model.nlogox"));
    assert!(portable("data/rain.csv"));
    assert!(!portable("../x"));
    assert!(!portable("/etc/passwd"));
    assert!(!portable("C:/x"));
    assert!(!portable("a\\b"));
    assert!(!portable(""));
}

use crate::provenance::{LlmRun, Provenance, RunRecord};
use logos_llm::{CallRecord, Store};
use serde_json::json;

const KEY: &str = "sk-replies-test-key";

fn call(run: u64, seq: u64, prompt: &str) -> CallRecord {
    serde_json::from_value(json!({
        "run": run, "seq": seq, "provider": "openai", "started": "2026-11-01T00:00:00Z",
        "elapsedMs": 3.0, "method": "POST", "path": "/chat/completions",
        "upstream": "http://127.0.0.1:8000/v1",
        "request": {"model": "m", "messages": [{"role": "user", "content": prompt}]},
        "status": 200, "response": format!("{{\"echo\": \"{KEY}\"}}"), "model": "m",
        "text": "graze", "tokens": {"input": 7, "output": 1},
    }))
    .unwrap()
}

/// A project with a model and a config file, and a results folder of two recorded runs.
fn recorded() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    std::fs::write(p.join("m.nlogox"), "<model/>").unwrap();
    std::fs::create_dir(p.join("data")).unwrap();
    std::fs::write(p.join("data/rain.csv"), "1,2\n").unwrap();
    let provenance = Provenance {
        logos_version: "0.0.0".into(),
        netlogo_version: "native-0.0.0".into(),
        engine: None,
        tool: None,
        tool_version: None,
        netlogo_let_quirk: None,
        bridge_version: "native".into(),
        java_version: String::new(),
        java_vendor: String::new(),
        os: "windows".into(),
        arch: "x86_64".into(),
        files: vec![
            HashedFile::new("m.nlogox", "model", &p.join("m.nlogox")),
            HashedFile::new("data/rain.csv", "input", &p.join("data/rain.csv")),
        ],
        secrets: Vec::new(),
    };
    let results = p.join("results/e-1");
    let meta = RunMeta {
        experiment: "e".into(),
        model: p.join("m.nlogox"),
        project: p.to_owned(),
        setup_file: None,
        netlogo_version: "native-0.0.0".into(),
        run_count: 2,
        variables: Vec::new(),
        metrics: vec!["count turtles".into()],
        update_plots: false,
        created: "2026-11-01T00:00:00Z".into(),
        provenance: Some(provenance.clone()),
        measuring: None,
    };
    ResultsDir::create(&results, meta).unwrap();
    let store = Store::new(&results);
    for run in 1..=2u64 {
        let record = RunRecord {
            run_number: run,
            started: "2026-11-01T00:00:00Z".into(),
            ended: "2026-11-01T00:00:01Z".into(),
            worker: 0,
            random_seed: None,
            seed: Some(run as i64 * 11),
            llm: Some(LlmRun {
                mode: "record".into(),
                calls: 2,
                input_tokens: 14,
                output_tokens: 2,
                cached_calls: 0,
                caching: false,
                replay_of: None,
                python_random: String::new(),
            }),
            design: None,
            provenance: provenance.clone(),
        };
        let result = json!({"runNumber": run, "settings": [], "reason": "completed",
            "steps": 3, "errors": [],
            "measurements": [{"step": 3, "values": [{"text": format!("{}", run * 2), "value": run as f64 * 2.0}]}]});
        std::fs::write(
            results.join(format!("runs/{run:06}.json")),
            serde_json::to_vec(&json!({"record": record, "result": result})).unwrap(),
        )
        .unwrap();
        store
            .save(run, &[call(run, 1, "a"), call(run, 2, "b")])
            .unwrap();
    }
    (dir, results)
}

fn options() -> ExportOptions {
    ExportOptions {
        with_model: false,
        folder: false,
        license: None,
        authors: Vec::new(),
        secrets: vec![("SOME_KEY".into(), KEY.into())],
    }
}

#[test]
fn a_manifest_that_recorded_only_the_bare_version_still_opens() {
    let (dir, results) = recorded();
    let folder = dir.path().join("old");
    let mut o = options();
    o.folder = true;
    export(&results, &folder, &o).unwrap();
    let path = folder.join(MANIFEST_FILE);
    let mut m: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(m["logosVersion"], build_id());
    m["logosVersion"] = json!("0.0.0");
    std::fs::write(&path, serde_json::to_vec_pretty(&m).unwrap()).unwrap();
    let p = open(&folder).unwrap();
    assert_eq!(p.manifest.logos_version, "0.0.0");
    assert_eq!(p.manifest.runs.len(), 2);
}

#[test]
fn a_manifest_from_another_build_opens_without_a_mismatch_error() {
    // The id is a record, never compared: a file made by a different commit, a dirty
    // build or an `unknown` build opens on this one.
    let (dir, results) = recorded();
    let folder = dir.path().join("other");
    let mut o = options();
    o.folder = true;
    export(&results, &folder, &o).unwrap();
    let path = folder.join(MANIFEST_FILE);
    let mut m: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for id in [
        "0.1.0 (0123456789ab)",
        "0.1.0 (0123456789ab-dirty)",
        "0.1.0 (unknown)",
        "9.9.9 (ffffffffffff)",
    ] {
        m["logosVersion"] = json!(id);
        std::fs::write(&path, serde_json::to_vec_pretty(&m).unwrap()).unwrap();
        let p = open(&folder).unwrap();
        assert_eq!(p.manifest.logos_version, id);
        assert_eq!(p.manifest.runs.len(), 2);
    }
}

#[test]
fn exports_and_imports() {
    let (dir, results) = recorded();
    let zip = dir.path().join("e.replies.zip");
    let e = export(&results, &zip, &options()).unwrap();
    assert_eq!((e.runs, e.calls), (2, 4));
    // The same results give the same bytes, and secrets are removed.
    let again = dir.path().join("again.replies.zip");
    export(&results, &again, &options()).unwrap();
    assert_eq!(std::fs::read(&zip).unwrap(), std::fs::read(&again).unwrap());
    let p = open(&zip).unwrap();
    assert_eq!(p.manifest.format, FORMAT);
    // The build id is the version and the short commit, as `logos --version` prints them.
    assert_eq!(p.manifest.logos_version, build_id());
    let (version, commit) = p.manifest.logos_version.split_once(" (").unwrap();
    assert_eq!(version, "0.1.4");
    let commit = commit.strip_suffix(')').unwrap();
    let id = commit.strip_suffix("-dirty").unwrap_or(commit);
    assert!(
        id == "unknown" || (id.len() <= 12 && id.chars().all(|c| c.is_ascii_hexdigit())),
        "{commit}"
    );
    assert_eq!(p.manifest.model, "m.nlogox");
    assert_eq!(p.manifest.runs[1].seed, Some(json!(22)));
    assert_eq!(
        (p.manifest.tool.as_str(), p.manifest.tool_version.as_str()),
        ("NetLogo", "7.0.4")
    );
    assert_eq!(
        (
            p.manifest.engine.as_str(),
            p.manifest.engine_version.as_str()
        ),
        ("native", "native-0.0.0")
    );
    assert_eq!(p.manifest.runs[0].models, vec!["openai/m".to_owned()]);
    assert_eq!(p.measurements(2).unwrap()[0]["values"][0]["value"], 4.0);
    for bytes in p.files.values() {
        assert!(!String::from_utf8_lossy(bytes).contains(KEY));
    }

    // Into a copy of the project: a results folder that opens, with the calls and runs.
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("m.nlogox"), "<model/>").unwrap();
    std::fs::create_dir(other.path().join("data")).unwrap();
    std::fs::write(other.path().join("data/rain.csv"), "1,2\n").unwrap();
    assert!(p.differences(other.path()).is_empty());
    let out = other.path().join("results/imported");
    p.import(other.path(), &out).unwrap();
    let r = ResultsDir::open(&out).unwrap();
    assert_eq!(r.meta.model, other.path().join("m.nlogox"));
    assert_eq!(r.saved().unwrap().len(), 2);
    assert_eq!(Store::new(&out).load(2).unwrap().len(), 2);
    assert!(
        p.import(other.path(), &out).is_err(),
        "refuses to write over results"
    );

    // A changed input and a missing one are named; nothing is written.
    std::fs::write(other.path().join("data/rain.csv"), "1,3\n").unwrap();
    std::fs::remove_file(other.path().join("m.nlogox")).unwrap();
    let d = p.differences(other.path());
    assert_eq!(d, vec!["m.nlogox is missing", "data/rain.csv changed"]);
    let err = p
        .import(other.path(), &other.path().join("results/x"))
        .unwrap_err();
    assert!(err.contains("data/rain.csv changed"), "{err}");
    assert!(!other.path().join("results/x").exists());
}

/// Invented camps (no real place or person), as a site-location dataset kept under `data/private/`.
fn protect(p: &Path, extra: &str) {
    std::fs::create_dir_all(p.join("data/private")).unwrap();
    std::fs::write(
        p.join("data/private/camps.csv"),
        "camp,x,y\nAlpha Hollow,523417.82,3712345.1\n",
    )
    .unwrap();
    std::fs::write(
        p.join("data/private/camps.dictionary.toml"),
        format!("[sensitivity]\nclass = \"site-location\"\n{extra}"),
    )
    .unwrap();
}

#[test]
fn replies_carry_the_datasets_and_refuse_a_raw_value() {
    let (dir, results) = recorded();
    // Without dictionaries the manifest says nothing of datasets.
    let plain = dir.path().join("plain.replies.zip");
    export(&results, &plain, &options()).unwrap();
    let m = String::from_utf8(entry(&plain, MANIFEST_FILE)).unwrap();
    assert!(!m.contains("datasets") && !m.contains("containsProtectedInputs"));

    protect(dir.path(), "");
    let zip = dir.path().join("e.replies.zip");
    export(&results, &zip, &options()).unwrap();
    let p = open(&zip).unwrap();
    assert!(p.manifest.contains_protected_inputs);
    assert_eq!(p.manifest.datasets[0].file, "data/private/camps.csv");
    assert_eq!(p.manifest.datasets[0].class, "site-location");

    // A prompt that quotes a raw value: the export is refused, and the value is not shown.
    Store::new(&results)
        .save(
            1,
            &[call(1, 1, "The camp at 523417.82: graze?"), call(1, 2, "b")],
        )
        .unwrap();
    let e = export(&results, &dir.path().join("leak.zip"), &options()).unwrap_err();
    assert!(
        e.contains("protected-number") && e.contains("run-000001.jsonl") && !e.contains("523417"),
        "{e}"
    );
    assert!(!dir.path().join("leak.zip").exists());
}

#[test]
fn a_withdrawn_dataset_refuses_the_replies() {
    let (dir, results) = recorded();
    protect(dir.path(), "withdrawn = true\n");
    let e = export(&results, &dir.path().join("w.zip"), &options()).unwrap_err();
    assert!(e.contains("dataset-withdrawn"), "{e}");
}

#[test]
fn carries_the_project_and_refuses_damage() {
    let (dir, results) = recorded();
    let zip = dir.path().join("whole.replies.zip");
    let mut o = options();
    o.with_model = true;
    export(&results, &zip, &o).unwrap();
    let p = open(&zip).unwrap();
    let empty = tempfile::tempdir().unwrap();
    let mut written = p.unpack_project(empty.path()).unwrap();
    written.sort();
    assert_eq!(written, vec!["data/rain.csv", "m.nlogox"]);
    assert!(p.differences(empty.path()).is_empty());
    assert!(
        p.unpack_project(empty.path()).is_err(),
        "never writes over files"
    );

    // A file changed inside the zip is refused.
    let mut bytes = std::fs::read(&zip).unwrap();
    let n = bytes.len();
    bytes[n / 3] ^= 0xff;
    let bad = dir.path().join("bad.replies.zip");
    std::fs::write(&bad, &bytes).unwrap();
    assert!(open(&bad).is_err());

    // The model's own license is said to travel with it.
    assert!(readme_of(&zip).contains("keep their own license"));

    // Results with no recorded calls aren't exported.
    std::fs::remove_dir_all(results.join("llm")).unwrap();
    let err = export(&results, &dir.path().join("none.zip"), &o).unwrap_err();
    assert!(err.contains("no recorded language model calls"), "{err}");
}

#[test]
fn a_folder_name_taken_gets_a_number() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("e-20261101-120000");
    assert_eq!(crate::results::unused_path(base.clone()), base);
    std::fs::create_dir(&base).unwrap();
    std::fs::create_dir(dir.path().join("e-20261101-120000-2")).unwrap();
    assert_eq!(
        crate::results::unused_path(base),
        dir.path().join("e-20261101-120000-3")
    );
}

#[test]
fn the_folder_form_holds_the_same_files() {
    let (dir, results) = recorded();
    let folder = dir.path().join("e.replies");
    let mut o = options();
    o.folder = true;
    let e = export(&results, &folder, &o).unwrap();
    assert_eq!((e.runs, e.calls), (2, 4));
    assert!(folder.join(MANIFEST_FILE).is_file());
    assert!(folder.join("calls/run-000002.jsonl").is_file());
    assert!(
        !folder.join(RO_CRATE_FILE).exists(),
        "the package's crate describes it"
    );
    // The same manifest as the zip's, and it imports the same way.
    let zip = dir.path().join("e.replies.zip");
    export(&results, &zip, &options()).unwrap();
    let (a, b) = (open(&folder).unwrap(), open(&zip).unwrap());
    assert_eq!(a.manifest, b.manifest);
    assert_eq!(a.files, b.files);
    // Extra files in the package are ignored; a changed listed file is refused.
    std::fs::write(folder.join("notes.txt"), "the package's own").unwrap();
    assert!(open(&folder).is_ok());
    std::fs::write(folder.join("calls/run-000001.jsonl"), "{}\n").unwrap();
    let err = open(&folder).err().expect("refused");
    assert!(err.contains("calls/run-000001.jsonl"), "{err}");
    // It doesn't write into a folder that holds anything.
    assert!(export(&results, &folder, &o).is_err());
}

fn entry(zip: &Path, name: &str) -> Vec<u8> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(zip).unwrap()).unwrap();
    let mut f = z.by_name(name).unwrap();
    let mut out = Vec::new();
    f.read_to_end(&mut out).unwrap();
    out
}

fn readme_of(zip: &Path) -> String {
    String::from_utf8(entry(zip, README_FILE)).unwrap()
}

#[test]
fn describes_itself_as_an_ro_crate() {
    let (dir, results) = recorded();
    let zip = dir.path().join("crate.replies.zip");
    let mut o = options();
    o.license = Some(SUGGESTED_LICENSE.into());
    o.authors = vec![
        Person {
            name: "Ada Lovelace".into(),
            orcid: Some("0000-0002-1825-0097".into()),
        },
        Person {
            name: "B. Herder".into(),
            orcid: None,
        },
    ];
    export(&results, &zip, &o).unwrap();
    let rc: Value = serde_json::from_slice(&entry(&zip, RO_CRATE_FILE)).unwrap();
    assert_eq!(rc["@context"][0], "https://w3id.org/ro/crate/1.1/context");
    let graph = rc["@graph"].as_array().unwrap();
    let by_id = |id: &str| graph.iter().find(|e| e["@id"] == id).cloned();
    let meta = by_id(RO_CRATE_FILE).unwrap();
    assert_eq!(meta["about"]["@id"], "./");
    assert_eq!(meta["conformsTo"]["@id"], "https://w3id.org/ro/crate/1.1");
    let root = by_id("./").unwrap();
    assert_eq!(root["@type"], "Dataset");
    assert_eq!(root["datePublished"], "2026-11-01");
    assert!(root["description"].as_str().unwrap().contains("e"));
    assert_eq!(
        root["license"]["@id"],
        "https://spdx.org/licenses/CC-BY-4.0"
    );
    assert_eq!(
        root["author"],
        json!([{"@id": "https://orcid.org/0000-0002-1825-0097"}, {"@id": "#author-2"}])
    );
    assert_eq!(by_id("#author-2").unwrap()["name"], "B. Herder");
    // Every file the zip holds besides the crate itself is a part, with its true hash.
    let p = open(&zip).unwrap();
    let parts: Vec<&str> = root["hasPart"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["@id"].as_str().unwrap())
        .collect();
    assert!(parts.contains(&MANIFEST_FILE) && parts.contains(&README_FILE));
    for c in &p.manifest.contents {
        assert!(parts.contains(&c.path.as_str()), "{}", c.path);
        let f = by_id(&c.path).unwrap();
        assert_eq!(f["sha256"], c.sha256);
        assert_eq!(f["contentSize"], c.bytes.to_string());
    }
    assert!(parts.contains(&"calls/run-000001.jsonl"));
    assert_eq!(
        by_id("manifest.json").unwrap()["sha256"],
        sha256(&entry(&zip, MANIFEST_FILE))
    );
    // The model, published separately, is named by its hash.
    let model = by_id("#model").unwrap();
    assert!(model["identifier"].as_str().unwrap().starts_with("sha256:"));
    assert_eq!(p.manifest.license.as_deref(), Some("CC-BY-4.0"));
    assert_eq!(p.manifest.authors, o.authors);
    let readme = readme_of(&zip);
    assert!(readme.contains("offered under CC-BY-4.0"), "{readme}");
    assert!(
        readme.contains("https://orcid.org/0000-0002-1825-0097"),
        "{readme}"
    );

    // Unlicensed by default: no license in the crate, and the README says so.
    let plain = dir.path().join("plain.replies.zip");
    export(&results, &plain, &options()).unwrap();
    let rc: Value = serde_json::from_slice(&entry(&plain, RO_CRATE_FILE)).unwrap();
    let root = rc["@graph"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["@id"] == "./")
        .unwrap()
        .clone();
    assert!(root.get("license").is_none());
    assert!(readme_of(&plain).contains("No license was chosen"));
}

#[test]
fn a_recording_with_missing_or_cut_calls_is_not_replayed() {
    use crate::llm::Recorded;
    let (_dir, results) = recorded();
    let file = results.join("llm/run-000002.jsonl");
    let whole = std::fs::read_to_string(&file).unwrap();
    let refused = || {
        Recorded::open(&ResultsDir::open(&results).unwrap())
            .err()
            .expect("refused")
    };
    assert_eq!(
        Recorded::open(&ResultsDir::open(&results).unwrap())
            .unwrap()
            .runs(),
        [1, 2]
    );

    // Cut inside the last line.
    std::fs::write(&file, &whole[..whole.len() - 9]).unwrap();
    assert!(refused().contains("run 2 is damaged"));
    // Cut between two lines, then empty, then gone.
    let first = whole.lines().next().unwrap();
    std::fs::write(&file, format!("{first}\n")).unwrap();
    assert!(refused().contains("run 2 is incomplete"));
    std::fs::write(&file, "").unwrap();
    assert!(refused().contains("run 2 is incomplete"));
    std::fs::remove_file(&file).unwrap();
    assert!(refused().contains("run 2 is incomplete"));

    // No finished run at all.
    for run in 1..=2 {
        std::fs::remove_file(results.join(format!("runs/{run:06}.json"))).unwrap();
    }
    assert!(refused().contains("nothing to replay"));
}

#[test]
fn a_file_that_lacks_a_listed_run_or_call_is_not_imported() {
    let (dir, results) = recorded();
    let zip = dir.path().join("e.replies.zip");
    export(&results, &zip, &options()).unwrap();
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("m.nlogox"), "<model/>").unwrap();
    std::fs::create_dir(other.path().join("data")).unwrap();
    std::fs::write(other.path().join("data/rain.csv"), "1,2\n").unwrap();
    let out = other.path().join("results/in");
    let refused = |damage: &dyn Fn(&mut Package)| {
        let mut p = open(&zip).unwrap();
        damage(&mut p);
        let e = p.import(other.path(), &out).unwrap_err();
        assert!(!out.exists(), "nothing is written");
        e
    };
    let calls = "calls/run-000002.jsonl";
    let e = refused(&|p| {
        let bytes = p.files.get_mut(calls).unwrap();
        let first = bytes.iter().position(|&b| b == b'\n').unwrap();
        bytes.truncate(first + 1);
    });
    assert!(e.contains("2 call(s) for run 2 and holds 1"), "{e}");
    let e = refused(&|p| {
        p.files.remove(calls);
    });
    assert!(e.contains("2 call(s) for run 2 and holds 0"), "{e}");
    let e = refused(&|p| {
        p.files.remove("runs/000002.json");
    });
    assert!(e.contains("lists run 2 and has no record"), "{e}");
    let e = refused(&|p| p.manifest.outside_runs = 1);
    assert!(e.contains("outside runs"), "{e}");
}

#[test]
fn a_replay_is_complete_only_with_every_recorded_run() {
    use crate::llm::incomplete_replay;
    assert_eq!(incomplete_replay(&[1, 2], &[1, 2], None), None);
    let e = incomplete_replay(&[1], &[], Some("EOF")).unwrap();
    assert!(e.contains("0 of 1") && e.contains("(EOF)"), "{e}");
    let e = incomplete_replay(&[1, 3], &[1], None).unwrap();
    assert!(
        e.contains("1 of 2") && e.ends_with("not replayed: 3"),
        "{e}"
    );
    assert!(incomplete_replay(&[], &[], None).is_some());
}
