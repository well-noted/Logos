//! The packages for a model with experiments, an ODD and recorded replies:
//! every file in its place with matching hashes, the metadata files agreeing with the one
//! description, the RO-Crate's structure, the conversion from the RO-Crate to CoMSES's
//! layout, the GitHub route's repository and the Zenodo draft against a stub server.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use logos_experiment::provenance::{HashedFile, LlmRun, Provenance, RunRecord};
use logos_experiment::results::{ResultsDir, RunMeta};
use logos_llm::{CallRecord, Store};
use logos_project::odd::{Element, OddDoc, State};
use logos_publish::{Form, Layout, Options, build, convert_to_comses, package};
use serde_json::{Value, json};

const KEY: &str = "sk-publish-test-key-0123456789";
const DATE: &str = "2026-11-02";

const MODEL: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\"><code><![CDATA[extensions [ py ]\n__includes [ \"logos-llm.nls\" ]\nglobals [ rain ]\nto setup\n  clear-all\n  set rain 1\n  reset-ticks\nend\nto go\n  tick\nend\n]]></code><widgets></widgets><info><![CDATA[## WHAT IS IT?\n\nHerders share a pasture.\n\n## HOW TO CITE\n\n* Wilensky, U. (1997).  NetLogo Wolf Sheep Predation model.  http://ccl.northwestern.edu/netlogo/models/WolfSheepPredation.  Center for Connected Learning.\n\n## COPYRIGHT AND LICENSE\n\nThis work is licensed under the Creative Commons Attribution-NonCommercial-ShareAlike 3.0 License.\n]]></info></model>\n";

const PROJECT: &str = "[project]\nmodel = \"Commons.nlogox\"\n\n[[files]]\npath = \"data/rain.csv\"\nrole = \"input\"\ndictionary = \"data/rain.dictionary.toml\"\n\n[[files]]\npath = \"out/log.txt\"\nrole = \"output\"\n\n[python]\nrequirements = \"requirements.txt\"\n\n[[authors]]\nname = \"Ada Lovelace\"\norcid = \"0000-0002-1825-0097\"\n\n[[authors]]\nname = \"Herder, B.\"\n\n[publication]\ntitle = \"Commons with language model agents\"\ndescription = \"Herders share a pasture and ask a language model how many animals to graze.\"\nversion = \"1.2.0\"\nlicense = \"MIT\"\nresults-license = \"CC-BY-4.0\"\nkeywords = [\"commons\", \"GABM\"]\n\n[[publication.related]]\ncitation = \"Lovelace, A. (2027). Herding with language models.\"\ndoi = \"10.18564/jasss.0000\"\n";

fn call(run: u64, seq: u64) -> CallRecord {
    serde_json::from_value(json!({
        "run": run, "seq": seq, "provider": "openai", "started": "2026-11-01T00:00:00Z",
        "elapsedMs": 3.0, "method": "POST", "path": "/chat/completions",
        "upstream": "http://127.0.0.1:8000/v1",
        "request": {"model": "m", "messages": [{"role": "user", "content": "how many?"}]},
        "status": 200, "response": format!("{{\"echo\": \"{KEY}\"}}"), "model": "m",
        "text": "graze 3", "tokens": {"input": 7, "output": 2},
    }))
    .unwrap()
}

fn provenance(p: &Path, label: &str) -> Provenance {
    Provenance {
        logos_version: "0.0.0".into(),
        netlogo_version: label.into(),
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
            HashedFile::new("Commons.nlogox", "model", &p.join("Commons.nlogox")),
            HashedFile::new("logos.toml", "project", &p.join("logos.toml")),
            HashedFile::new("data/rain.csv", "input", &p.join("data/rain.csv")),
        ],
        secrets: Vec::new(),
    }
}

/// A results folder of `runs` runs, with recorded calls when `llm`.
fn results(p: &Path, name: &str, label: &str, runs: u64, llm: bool) -> PathBuf {
    let dir = p.join("results").join(name);
    let prov = provenance(p, label);
    ResultsDir::create(
        &dir,
        RunMeta {
            experiment: name.split('-').next().unwrap().into(),
            model: p.join("Commons.nlogox"),
            project: p.to_owned(),
            setup_file: None,
            netlogo_version: label.into(),
            run_count: runs,
            variables: Vec::new(),
            metrics: vec!["count turtles".into()],
            update_plots: false,
            created: "2026-11-01T10:00:00-07:00".into(),
            provenance: Some(prov.clone()),
            measuring: None,
        },
    )
    .unwrap();
    let store = Store::new(&dir);
    for run in 1..=runs {
        let record = RunRecord {
            run_number: run,
            started: format!("2026-11-01T10:00:0{run}-07:00"),
            ended: format!("2026-11-01T10:00:0{}-07:00", run + 1),
            worker: 0,
            random_seed: None,
            seed: Some(run as i64 * 11),
            llm: llm.then(|| LlmRun {
                mode: "record".into(),
                calls: 2,
                input_tokens: 14,
                output_tokens: 4,
                cached_calls: 0,
                caching: false,
                replay_of: None,
                python_random: String::new(),
            }),
            design: None,
            provenance: prov.clone(),
        };
        let result = json!({"runNumber": run, "settings": [], "reason": "completed",
            "steps": 3, "errors": [],
            "measurements": [{"step": 3, "values": [{"text": "2", "value": 2.0}]}]});
        std::fs::write(
            dir.join(format!("runs/{run:06}.json")),
            serde_json::to_vec(&json!({"record": record, "result": result})).unwrap(),
        )
        .unwrap();
        if llm {
            store.save(run, &[call(run, 1), call(run, 2)]).unwrap();
        }
    }
    std::fs::write(
        dir.join("table.csv"),
        "\"[run number]\",\"count turtles\"\n1,2\n",
    )
    .unwrap();
    dir
}

/// A project with a model that includes the LLM bridge and uses Python, an input with its
/// dictionary, an ODD with one drafted element, and two results folders: one with recorded
/// replies on the native engine, one without on NetLogo.
fn project() -> (tempfile::TempDir, Vec<PathBuf>) {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    std::fs::create_dir_all(p.join("data")).unwrap();
    for (name, text) in [
        ("Commons.nlogox", MODEL),
        ("logos.toml", PROJECT),
        ("logos-llm.nls", "to-report llm:ask [ q ] report \"\" end\n"),
        ("logos_llm.py", "def ask(q):\n    return ''\n"),
        ("logos-llm.toml", "[provider]\nname = \"openai\"\n"),
        ("requirements.txt", "openai>=1\n"),
        ("data/rain.csv", "year,rain\n1,2\n"),
        (
            "data/rain.dictionary.toml",
            "[sensitivity]\nclass = \"public\"\n\n[columns.rain]\nunit = \"mm\"\n",
        ),
        ("Commons.experiments.toml", "[experiments.e]\nruns = 2\n"),
        ("notes.txt", "not listed, not packaged\n"),
    ] {
        std::fs::write(p.join(name), text).unwrap();
    }
    let mut odd = OddDoc::default();
    for (id, title, state) in [
        ("purpose", "Purpose and patterns", State::Checked),
        (
            "entities",
            "Entities, state variables, and scales",
            State::Drafted,
        ),
    ] {
        odd.elements.push(Element {
            id: id.into(),
            title: title.into(),
            text: format!("The {title}."),
            state,
            sources: Vec::new(),
            changed: Vec::new(),
            draft: None,
            other: Default::default(),
        });
    }
    odd.save(&p.join("Commons.nlogox")).unwrap();
    let a = results(p, "e-2026-11-01", "native-0.0.0", 2, true);
    let b = results(p, "plain-2026-11-01", "7.0.4", 1, false);
    (dir, vec![a, b])
}

fn options(dir: &Path, results: Vec<PathBuf>, form: Form) -> Options {
    Options {
        form,
        results,
        out: dir.join("packages"),
        date: Some(DATE.into()),
        secrets: vec![("SOME_KEY".into(), KEY.into())],
        runs: Vec::new(),
    }
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn paths(p: &logos_publish::Package) -> Vec<&str> {
    p.files.iter().map(|f| f.path.as_str()).collect()
}

/// The packager's ledger folder (`.logos/`) stays with the model, wherever it is: nothing under one is in a package.
#[test]
fn the_ledger_folder_is_never_packaged() {
    let (dir, res) = project();
    for rel in [
        ".logos/own-packages.sha256",
        "data/.logos/x.txt",
        "data/sub/.logos/y.csv",
    ] {
        let f = dir.path().join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(
            f, "x
1
",
        )
        .unwrap();
    }
    let built = build(dir.path(), &options(dir.path(), res, Form::Both)).unwrap();
    for p in &built.packages {
        assert!(
            paths(p)
                .iter()
                .all(|f| !f.split('/').any(|c| c == ".logos")),
            "{:?}",
            paths(p)
        );
        for e in std::fs::read_dir(&p.dir).unwrap() {
            assert_ne!(e.unwrap().file_name(), ".logos");
        }
    }
    // The packager recorded its own packages there, in the model's folder.
    assert!(dir.path().join(".logos/own-packages.sha256").is_file());
}

#[test]
fn both_forms_hold_every_file_in_its_place() {
    let (dir, res) = project();
    let built = build(dir.path(), &options(dir.path(), res, Form::Both)).unwrap();
    assert_eq!(built.packages.len(), 2);
    let a = &built.packages[0];
    let b = &built.packages[1];
    assert_eq!((a.layout, b.layout), (Layout::Comses, Layout::RoCrate));
    assert!(
        a.dir
            .ends_with("commons-with-language-model-agents-1.2.0-comses")
    );
    assert!(
        b.dir
            .ends_with("commons-with-language-model-agents-1.2.0-ro-crate")
    );

    let e = "e-2026-11-01";
    let expected_a = [
        ".zenodo.json".to_owned(),
        "CITATION.cff".into(),
        "LICENSE".into(),
        "code/Commons.experiments.toml".into(),
        "code/Commons.nlogox".into(),
        "code/Commons.odd.json".into(),
        "code/logos-llm.nls".into(),
        "code/logos-llm.toml".into(),
        "code/logos.toml".into(),
        "code/logos_llm.py".into(),
        "code/requirements.txt".into(),
        "codemeta.json".into(),
        "data/rain.csv".into(),
        "data/rain.dictionary.toml".into(),
        "docs/ODD.md".into(),
        "docs/README.md".into(),
        "docs/info.md".into(),
        format!("results/{e}/README.md"),
        format!("results/{e}/calls/run-000001.jsonl"),
        format!("results/{e}/calls/run-000002.jsonl"),
        format!("results/{e}/experiment.json"),
        format!("results/{e}/manifest.json"),
        format!("results/{e}/runs/000001.json"),
        format!("results/{e}/runs/000002.json"),
        format!("results/{e}/table.csv"),
        "results/manifest-sha256.txt".into(),
        "results/plain-2026-11-01/experiment.json".into(),
        "results/plain-2026-11-01/runs/000001.json".into(),
        "results/plain-2026-11-01/table.csv".into(),
        "results/ro-crate-metadata.json".into(),
    ];
    assert_eq!(
        paths(a),
        expected_a.iter().map(String::as_str).collect::<Vec<_>>()
    );
    let pb = paths(b);
    for f in [
        "model/Commons.nlogox",
        "model/data/rain.csv",
        "model/logos.toml",
        "ro-crate-metadata.json",
        "manifest-sha256.txt",
        "docs/ODD.md",
    ] {
        assert!(pb.contains(&f), "{f} missing from {pb:?}");
    }
    assert!(!pb.iter().any(|f| f.starts_with("results/ro-crate")));
    // Public inputs only: no datasets.toml, so the package is the bytes it always was.
    assert!(!paths(a).contains(&"datasets.toml") && !pb.contains(&"datasets.toml"));

    // Hashes match their manifest, nothing unlisted, no secret anywhere, no raw llm/ folder.
    for p in [a, b] {
        assert_eq!(
            package::verify(&p.dir, p.layout).unwrap(),
            Vec::<String>::new()
        );
        for f in &p.files {
            let bytes = std::fs::read(p.dir.join(&f.path)).unwrap();
            assert!(!String::from_utf8_lossy(&bytes).contains(KEY), "{}", f.path);
            assert!(!f.path.contains("/llm/"), "{}", f.path);
            assert!(!f.path.contains("notes.txt") && !f.path.contains("out/log"));
        }
    }
    // A changed file is caught.
    std::fs::write(a.dir.join("data/rain.csv"), "changed").unwrap();
    assert_eq!(
        package::verify(&a.dir, Layout::Comses).unwrap(),
        vec!["data/rain.csv differs from the manifest"]
    );

    // The ODD and the warnings about it, the replies' license and the source model.
    let odd = std::fs::read_to_string(a.dir.join("docs/ODD.md")).unwrap();
    assert!(odd.starts_with("# ODD protocol: Commons with language model agents"));
    assert!(odd.contains("Drafted by Logos"));
    let w = built.warnings.join("\n");
    assert!(w.contains("1 of the ODD's 2 elements"), "{w}");
    assert!(
        w.contains("Wolf Sheep Predation") && w.contains("derived-from"),
        "{w}"
    );
    assert!(w.contains("two packages"), "{w}");
    let replies = read_json(&a.dir.join(format!("results/{e}/manifest.json")));
    assert_eq!(replies["license"], "CC-BY-4.0");
    assert_eq!(replies["authors"][0]["orcid"], "0000-0002-1825-0097");
    assert_eq!(built.licenses.model.as_deref(), Some("MIT"));
    assert_eq!(built.licenses.results.as_deref(), Some("CC-BY-4.0"));

    // The checklist maps the folders to CoMSES's categories.
    let checklist = std::fs::read_to_string(built.checklist.as_ref().unwrap()).unwrap();
    for s in [
        "| `code/` | Code | 8 |",
        "| `data/` | Data | 2 |",
        "| `docs/` | Documentation | 3 |",
        "| `results/` | Results |",
        "https://www.comses.net/codebases/add/",
        "**License:** MIT",
    ] {
        assert!(checklist.contains(s), "{s} not in\n{checklist}");
    }
    let readme = std::fs::read_to_string(a.dir.join("docs/README.md")).unwrap();
    assert!(
        readme.contains("- `data/rain.csv` to `code/data/rain.csv`"),
        "{readme}"
    );
}

/// Every File entity's hash is its file's; each run is a CreateAction with its instrument,
/// what it read and what it wrote.
fn check_crate(crate_root: &Path, crate_json: &Value, model_id: &str) {
    let graph = crate_json["@graph"].as_array().unwrap();
    let by_id = |id: &str| graph.iter().find(|e| e["@id"] == id).cloned();
    assert_eq!(
        crate_json["@context"][0],
        "https://w3id.org/ro/crate/1.3/context"
    );
    let descriptor = by_id("ro-crate-metadata.json").unwrap();
    assert_eq!(
        descriptor["conformsTo"]["@id"],
        "https://w3id.org/ro/crate/1.3"
    );
    assert_eq!(descriptor["about"]["@id"], "./");
    let root = by_id("./").unwrap();
    assert_eq!(root["@type"], "Dataset");
    assert_eq!(
        root["conformsTo"]["@id"],
        "https://w3id.org/ro/wfrun/process/0.6"
    );
    let profile = by_id("https://w3id.org/ro/wfrun/process/0.6").unwrap();
    assert_eq!(profile["@type"], json!(["CreativeWork", "Profile"]));
    // Every entity a property refers to is in the graph, and every File says what it is.
    for e in graph {
        if e["@type"] == "File" || e["@type"] == json!(["File", "SoftwareSourceCode"]) {
            assert!(
                e["description"].as_str().is_some_and(|d| !d.is_empty()),
                "{e}"
            );
        }
    }
    let mut ids = std::collections::BTreeSet::new();
    for e in graph {
        assert!(
            ids.insert(e["@id"].as_str().unwrap().to_owned()),
            "{} twice",
            e["@id"]
        );
    }
    for part in root["hasPart"].as_array().unwrap() {
        let id = part["@id"].as_str().unwrap();
        let f = by_id(id).unwrap_or_else(|| panic!("{id} has no entity"));
        let bytes = std::fs::read(crate_root.join(id)).unwrap();
        assert_eq!(f["contentSize"], bytes.len().to_string(), "{id}");
        assert_eq!(
            f["sha256"].as_str().unwrap(),
            logos_experiment::provenance::hash_file(&crate_root.join(id)).unwrap(),
            "{id}"
        );
    }
    let actions: Vec<&Value> = graph
        .iter()
        .filter(|e| e["@type"] == "CreateAction")
        .collect();
    assert_eq!(actions.len(), 3);
    assert_eq!(root["mentions"].as_array().unwrap().len(), 3);
    for a in &actions {
        let instrument = by_id(a["instrument"]["@id"].as_str().unwrap()).unwrap();
        assert_eq!(instrument["@type"], "SoftwareApplication");
        assert!(
            a["object"]
                .as_array()
                .unwrap()
                .iter()
                .any(|o| o["@id"] == model_id)
        );
        // One result is given as itself, more as a list (RO-Crate 1.3's compact form).
        let results = match &a["result"] {
            Value::Array(v) => v.clone(),
            one => vec![one.clone()],
        };
        for r in &results {
            assert!(by_id(r["@id"].as_str().unwrap()).is_some());
        }
        assert_eq!(a["actionStatus"], "http://schema.org/CompletedActionStatus");
        assert!(a["description"].as_str().unwrap().starts_with("Run "));
        // RO-Crate 1.3 requires `version` and `url`; Process Run Crate asks for one version.
        assert!(instrument["version"].is_string() && instrument["url"].is_string());
        assert!(instrument.get("softwareVersion").is_none());
        assert!(a["startTime"].as_str().unwrap() < a["endTime"].as_str().unwrap());
    }
    let first = actions[0];
    assert_eq!(
        first["result"].as_array().unwrap().len(),
        2,
        "run file and calls"
    );
    let seed = by_id(
        first["object"].as_array().unwrap().last().unwrap()["@id"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        (seed["name"].as_str(), seed["value"].as_str()),
        (Some("random-seed"), Some("11"))
    );
    let engines: Vec<&str> = actions
        .iter()
        .map(|a| a["instrument"]["@id"].as_str().unwrap())
        .collect();
    assert!(engines.contains(&"#logos-native-engine-native-0.0.0"));
    assert!(engines.contains(&"#netlogo-7.0.4"));
}

#[test]
fn the_crates_describe_each_run() {
    let (dir, res) = project();
    let built = build(dir.path(), &options(dir.path(), res, Form::Both)).unwrap();
    let a = &built.packages[0];
    let b = &built.packages[1];
    let ca = read_json(&a.dir.join("results/ro-crate-metadata.json"));
    check_crate(&a.dir.join("results"), &ca, "#package/code/Commons.nlogox");
    let model = ca["@graph"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["@id"] == "#package/code/Commons.nlogox")
        .unwrap();
    assert_eq!(model["@type"], "CreativeWork");
    assert_eq!(model["encodingFormat"], "application/xml");
    let cb = read_json(&b.dir.join("ro-crate-metadata.json"));
    check_crate(&b.dir, &cb, "model/Commons.nlogox");
    let graph = cb["@graph"].as_array().unwrap();
    let by_id = |id: &str| graph.iter().find(|e| e["@id"] == id).unwrap();
    assert_eq!(
        by_id("model/Commons.nlogox")["@type"],
        json!(["File", "SoftwareSourceCode"])
    );
    assert_eq!(
        by_id("model/Commons.nlogox")["license"]["@id"],
        "https://spdx.org/licenses/MIT"
    );
    assert_eq!(
        by_id("results/e-2026-11-01/table.csv")["license"]["@id"],
        "https://spdx.org/licenses/CC-BY-4.0"
    );
    // The crate describes every file but itself and the manifest.
    let parts: Vec<&str> = by_id("./")["hasPart"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["@id"].as_str().unwrap())
        .collect();
    for f in &b.files {
        if f.path != "ro-crate-metadata.json" && f.path != "manifest-sha256.txt" {
            assert!(parts.contains(&f.path.as_str()), "{}", f.path);
        }
    }
}

#[test]
fn the_metadata_files_agree_with_the_description() {
    let (dir, res) = project();
    let built = build(dir.path(), &options(dir.path(), res, Form::RoCrate)).unwrap();
    let d = &built.description;
    let p = &built.packages[0];
    let codemeta = read_json(&p.dir.join("codemeta.json"));
    let zenodo = read_json(&p.dir.join(".zenodo.json"));
    let cff = std::fs::read_to_string(p.dir.join("CITATION.cff")).unwrap();
    let crate_json = read_json(&p.dir.join("ro-crate-metadata.json"));
    let root = crate_json["@graph"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["@id"] == "./")
        .unwrap()
        .clone();
    let cff_value = |key: &str| -> Option<String> {
        cff.lines()
            .find_map(|l| l.strip_prefix(&format!("{key}: ")))
            .map(|v| serde_json::from_str::<String>(v).unwrap())
    };

    assert_eq!(d.title, "Commons with language model agents");
    for title in [
        codemeta["name"].as_str().unwrap().to_owned(),
        zenodo["title"].as_str().unwrap().to_owned(),
        cff_value("title").unwrap(),
        root["name"]
            .as_str()
            .unwrap()
            .trim_end_matches(" 1.2.0")
            .to_owned(),
    ] {
        assert_eq!(title, d.title);
    }
    for version in [
        codemeta["version"].as_str().unwrap().to_owned(),
        zenodo["version"].as_str().unwrap().to_owned(),
        cff_value("version").unwrap(),
        root["version"].as_str().unwrap().to_owned(),
    ] {
        assert_eq!(version, "1.2.0");
    }
    for date in [
        codemeta["datePublished"].as_str().unwrap().to_owned(),
        zenodo["publication_date"].as_str().unwrap().to_owned(),
        cff_value("date-released").unwrap(),
        root["datePublished"].as_str().unwrap().to_owned(),
    ] {
        assert_eq!(date, DATE);
    }
    assert_eq!(codemeta["license"], "https://spdx.org/licenses/MIT");
    assert_eq!(zenodo["license"], "mit");
    assert_eq!(cff_value("license").as_deref(), Some("MIT"));
    assert_eq!(root["license"]["@id"], "https://spdx.org/licenses/MIT");
    assert_eq!(codemeta["description"], zenodo["description"]);
    assert_eq!(
        cff_value("abstract").as_deref(),
        codemeta["description"].as_str()
    );
    assert_eq!(root["description"], codemeta["description"]);
    assert_eq!(codemeta["keywords"], json!(["commons", "GABM"]));
    assert_eq!(zenodo["keywords"], codemeta["keywords"]);
    assert!(
        cff.contains("keywords:\n  - \"commons\"\n  - \"GABM\"\n"),
        "{cff}"
    );
    assert_eq!(root["keywords"], "commons, GABM");

    // The authors, in order, with their ORCID iDs, in all four.
    assert_eq!(codemeta["author"][0]["givenName"], "Ada");
    assert_eq!(codemeta["author"][0]["familyName"], "Lovelace");
    assert_eq!(
        codemeta["author"][0]["@id"],
        "https://orcid.org/0000-0002-1825-0097"
    );
    assert_eq!(codemeta["author"][1]["familyName"], "Herder");
    assert_eq!(codemeta["author"][1]["givenName"], "B.");
    assert_eq!(
        zenodo["creators"][0],
        json!({"name": "Lovelace, Ada", "orcid": "0000-0002-1825-0097"})
    );
    assert_eq!(zenodo["creators"][1], json!({"name": "Herder, B."}));
    assert!(cff.contains(
        "authors:\n  - family-names: \"Lovelace\"\n    given-names: \"Ada\"\n    orcid: \"https://orcid.org/0000-0002-1825-0097\"\n  - family-names: \"Herder\"\n    given-names: \"B.\"\n"
    ), "{cff}");
    assert_eq!(
        root["author"][0]["@id"],
        "https://orcid.org/0000-0002-1825-0097"
    );
    assert_eq!(root["author"][1]["@id"], "#author-2");

    // The related publication, by its DOI.
    assert_eq!(
        codemeta["referencePublication"][0]["@id"],
        "https://doi.org/10.18564/jasss.0000"
    );
    assert_eq!(
        zenodo["related_identifiers"][0]["identifier"],
        "https://doi.org/10.18564/jasss.0000"
    );
    // The tool and what it needs.
    assert_eq!(codemeta["programmingLanguage"]["name"], "NetLogo");
    assert_eq!(codemeta["programmingLanguage"]["version"], "7.0.4");
    assert_eq!(
        codemeta["softwareRequirements"],
        json!(["NetLogo 7.0.4", "NetLogo extension: py"])
    );
    // Both licenses are said, neither set from the other.
    let license = std::fs::read_to_string(p.dir.join("LICENSE")).unwrap();
    assert!(license.contains("licensed under MIT"));
    assert!(license.contains("separately from the model: https://spdx.org/licenses/CC-BY-4.0"));
    assert!(zenodo["notes"].as_str().unwrap().contains("CC-BY-4.0"));
}

#[test]
fn the_ro_crate_converts_to_comses_layout() {
    let (dir, res) = project();
    let built = build(dir.path(), &options(dir.path(), res, Form::Both)).unwrap();
    let a = &built.packages[0];
    let b = &built.packages[1];
    let out = dir.path().join("converted");
    // A crate whose inputs all have public dictionaries converts without its project.
    let converted = convert_to_comses(&b.dir, &out).unwrap();
    let c = &converted.packages[0];
    assert_eq!(c.layout, Layout::Comses);
    // The same files with the same bytes as the package built in CoMSES's layout directly.
    assert_eq!(c.files, a.files);
    assert_eq!(
        package::verify(&c.dir, Layout::Comses).unwrap(),
        Vec::<String>::new()
    );
    assert!(converted.checklist.unwrap().is_file());
}

#[test]
fn a_landscape_model_publishes_with_its_layers() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    std::fs::write(
        p.join("Terrain.nlogox"),
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\"><code><![CDATA[to setup
  clear-all
  reset-ticks
end
to go
  tick
end
]]></code><widgets></widgets><info></info></model>
",
    )
    .unwrap();
    // No [project] model line, as a landscape model's logos.toml has none.
    std::fs::write(
        p.join("logos.toml"),
        "[landscape]
width = 10
",
    )
    .unwrap();
    std::fs::write(p.join("ATTRIBUTION.md"), "Relief from a survey.").unwrap();
    std::fs::create_dir_all(p.join("data/relief")).unwrap();
    std::fs::write(
        p.join("data/relief/relief.asc"),
        "ncols 1
",
    )
    .unwrap();
    std::fs::write(
        p.join("data/relief/relief.dictionary.toml"),
        "[sensitivity]
class = \"public\"

[source]
name = \"survey\"
",
    )
    .unwrap();
    let built = build(p, &options(p, Vec::new(), Form::Both)).unwrap();
    let comses = built
        .packages
        .iter()
        .find(|x| x.layout == Layout::Comses)
        .unwrap();
    for f in [
        "data/relief/relief.asc",
        "data/relief/relief.dictionary.toml",
        "data/ATTRIBUTION.md",
        "code/logos.toml",
    ] {
        assert!(
            paths(comses).contains(&f),
            "{f} missing from {:?}",
            paths(comses)
        );
    }
    let crate_ = built
        .packages
        .iter()
        .find(|x| x.layout == Layout::RoCrate)
        .unwrap();
    assert!(
        paths(crate_).contains(&"model/data/relief/relief.asc"),
        "{:?}",
        paths(crate_)
    );
    // The package's logos.toml names the model, so the package opens as a project.
    let toml = std::fs::read_to_string(crate_.dir.join("model/logos.toml")).unwrap();
    assert!(
        toml.contains("model = \"Terrain.nlogox\"") && toml.contains("[landscape]"),
        "{toml}"
    );
}

#[test]
fn a_package_without_results_or_license_says_what_is_missing() {
    let (dir, _) = project();
    let toml = PROJECT
        .replace("license = \"MIT\"\n", "")
        .replace("description = \"Herders share a pasture and ask a language model how many animals to graze.\"\n", "");
    std::fs::write(dir.path().join("logos.toml"), toml).unwrap();
    let built = build(dir.path(), &options(dir.path(), Vec::new(), Form::Comses)).unwrap();
    assert_eq!(built.missing.required, ["license", "description"]);
    let p = &built.packages[0];
    assert!(!paths(p).contains(&"results/ro-crate-metadata.json"));
    assert!(paths(p).contains(&"results/manifest-sha256.txt"));
    assert!(
        built
            .warnings
            .iter()
            .any(|w| w.contains("No results were chosen"))
    );
    let checklist = std::fs::read_to_string(built.checklist.as_ref().unwrap()).unwrap();
    assert!(checklist.contains("**Still to choose before publishing:** license, description"));
    assert!(
        !read_json(&p.dir.join("codemeta.json"))
            .as_object()
            .unwrap()
            .contains_key("license")
    );
    // Writing over a package is refused.
    let again = build(dir.path(), &options(dir.path(), Vec::new(), Form::Comses));
    assert!(again.unwrap_err().contains("isn't empty"));
}

#[test]
fn a_share_alike_source_is_named_with_its_license() {
    let (dir, res) = project();
    let toml = format!(
        "{PROJECT}\n[publication.derived-from]\ntitle = \"Wolf Sheep Predation\"\ncitation = \"Wilensky, U. (1997). NetLogo Wolf Sheep Predation model.\"\nurl = \"http://ccl.northwestern.edu/netlogo/models/WolfSheepPredation\"\nlicense = \"CC-BY-NC-SA-3.0\"\n"
    );
    std::fs::write(dir.path().join("logos.toml"), toml).unwrap();
    let built = build(
        dir.path(),
        &options(dir.path(), res[1..].to_vec(), Form::Comses),
    )
    .unwrap();
    let w = built.warnings.join("\n");
    assert!(
        w.contains("licensed CC-BY-NC-SA-3.0") && w.contains("the model's license is MIT"),
        "{w}"
    );
    assert_eq!(built.licenses.source.as_deref(), Some("CC-BY-NC-SA-3.0"));
    let p = &built.packages[0];
    let license = std::fs::read_to_string(p.dir.join("LICENSE")).unwrap();
    assert!(license.contains("based on Wolf Sheep Predation"));
    assert!(license.contains("Wilensky, U. (1997)"));
    let codemeta = read_json(&p.dir.join("codemeta.json"));
    assert_eq!(
        codemeta["isBasedOn"]["license"],
        "https://spdx.org/licenses/CC-BY-NC-SA-3.0"
    );
    let zenodo = read_json(&p.dir.join(".zenodo.json"));
    assert!(
        zenodo["related_identifiers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["relation"] == "isDerivedFrom")
    );
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[test]
fn the_github_route_makes_a_tagged_repository_and_no_remote() {
    let (dir, res) = project();
    let built = build(dir.path(), &options(dir.path(), res, Form::Comses)).unwrap();
    let a = &built.packages[0];
    let repo_dir = dir.path().join("repo");
    let identity = logos_publish::github::Identity {
        name: "Ada Lovelace".into(),
        email: "ada@example.org".into(),
    };
    let repo =
        logos_publish::github::prepare(a, &built.description, &repo_dir, Some(&identity)).unwrap();
    assert_eq!(repo.tag, "v1.2.0");
    assert_eq!(git(&repo_dir, &["tag", "--list"]), "v1.2.0");
    assert_eq!(git(&repo_dir, &["rev-list", "--count", "HEAD"]), "1");
    assert_eq!(
        git(&repo_dir, &["rev-parse", "v1.2.0^{commit}"]),
        repo.commit
    );
    assert_eq!(git(&repo_dir, &["remote"]), "", "never adds a remote");
    let tracked = git(&repo_dir, &["ls-files"]);
    let tracked: Vec<&str> = tracked.lines().collect();
    for f in &a.files {
        assert!(tracked.contains(&f.path.as_str()), "{}", f.path);
    }
    assert!(
        tracked.contains(&"README.md")
            && tracked.contains(&"codemeta.json")
            && tracked.contains(&"CITATION.cff")
    );
    assert_eq!(tracked.len(), a.files.len() + 1);
    assert!(
        repo.next
            .iter()
            .any(|s| s.contains("git push origin main v1.2.0"))
    );
    assert!(
        logos_publish::github::prepare(a, &built.description, &repo_dir, Some(&identity)).is_err()
    );
}

/// A fake `gh` and `git`: records every call and answers by a rule, so no test reaches GitHub.
struct Fake {
    calls: Mutex<Vec<String>>,
    signed_in: bool,
    exists: bool,
    create_error: Option<&'static str>,
    tag_push_fails: bool,
}

impl Fake {
    fn ok() -> Fake {
        Fake {
            calls: Mutex::new(Vec::new()),
            signed_in: true,
            exists: false,
            create_error: None,
            tag_push_fails: false,
        }
    }
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl logos_publish::push::Runner for Fake {
    fn run(
        &self,
        program: &str,
        _dir: &Path,
        args: &[&str],
    ) -> Result<logos_publish::push::Ran, String> {
        use logos_publish::push::Ran;
        let line = format!("{program} {}", args.join(" "));
        self.calls.lock().unwrap().push(line);
        let say = |ok: bool, out: &str, err: &str| {
            Ok(Ran {
                ok,
                stdout: out.into(),
                stderr: err.into(),
            })
        };
        match args {
            ["auth", "status"] => say(self.signed_in, "", "not logged in"),
            ["api", "user", ..] => say(true, "ada", ""),
            ["repo", "view", ..] => say(self.exists, "", "not found"),
            ["repo", "create", ..] => match self.create_error {
                Some(e) => say(false, "", e),
                None => say(true, "", ""),
            },
            ["push", "origin", _] => {
                if self.tag_push_fails {
                    say(false, "", "rejected")
                } else {
                    say(true, "", "")
                }
            }
            ["release", "create", ..] => say(
                true,
                "notes\nhttps://github.com/ada/commons/releases/tag/v1.2.0",
                "",
            ),
            _ => say(false, "", "unexpected call"),
        }
    }
}

fn repo_for_push() -> (
    tempfile::TempDir,
    logos_publish::Built,
    logos_publish::github::Repository,
) {
    let (dir, res) = project();
    let built = build(dir.path(), &options(dir.path(), res, Form::Comses)).unwrap();
    let identity = logos_publish::github::Identity {
        name: "Ada Lovelace".into(),
        email: "ada@example.org".into(),
    };
    let repo = logos_publish::github::prepare(
        &built.packages[0],
        &built.description,
        &dir.path().join("repo"),
        Some(&identity),
    )
    .unwrap();
    (dir, built, repo)
}

#[test]
fn pushing_creates_a_private_repository_and_pushes_the_branch_and_tag() {
    use logos_publish::push::{PushPlan, push};
    let (_dir, built, repo) = repo_for_push();
    let fake = Fake::ok();
    let plan = PushPlan::parse("ada/commons", true).unwrap();
    let done = push(&fake, &repo, &built.packages[0], &built.description, &plan).unwrap();
    assert_eq!(done.url, "https://github.com/ada/commons");
    assert!(done.private);
    assert_eq!(
        done.release_url.as_deref(),
        Some("https://github.com/ada/commons/releases/tag/v1.2.0")
    );
    let calls = fake.calls();
    let create = calls.iter().find(|c| c.contains("repo create")).unwrap();
    assert!(create.contains("--private") && create.contains("--push"));
    assert!(
        calls
            .iter()
            .all(|c| !c.contains("--public") && !c.contains("visibility"))
    );
    assert!(calls.contains(&"git push origin v1.2.0".to_owned()));
    assert!(
        calls
            .iter()
            .any(|c| c.starts_with("gh release create v1.2.0"))
    );
    let text = plan.confirmation(&repo.tag, &repo.dir);
    assert!(text.contains("PRIVATE") && text.contains("ada/commons") && text.contains("v1.2.0"));
}

#[test]
fn pushing_without_a_release_makes_none() {
    use logos_publish::push::{PushPlan, push};
    let (_dir, built, repo) = repo_for_push();
    let fake = Fake::ok();
    let plan = PushPlan::parse("ada/commons", false).unwrap();
    let done = push(&fake, &repo, &built.packages[0], &built.description, &plan).unwrap();
    assert!(done.release_url.is_none());
    assert!(fake.calls().iter().all(|c| !c.contains("release")));
}

#[test]
fn not_signed_in_says_to_run_gh_auth_login_and_creates_nothing() {
    use logos_publish::push::{PushPlan, push};
    let (_dir, built, repo) = repo_for_push();
    let mut fake = Fake::ok();
    fake.signed_in = false;
    let plan = PushPlan::parse("ada/commons", false).unwrap();
    let err = push(&fake, &repo, &built.packages[0], &built.description, &plan).unwrap_err();
    assert!(err.contains("gh auth login"), "{err}");
    assert!(fake.calls().iter().all(|c| !c.contains("repo create")));
}

#[test]
fn an_existing_repository_is_refused_before_creating() {
    use logos_publish::push::{PushPlan, push};
    let (_dir, built, repo) = repo_for_push();
    let mut fake = Fake::ok();
    fake.exists = true;
    let plan = PushPlan::parse("ada/commons", false).unwrap();
    let err = push(&fake, &repo, &built.packages[0], &built.description, &plan).unwrap_err();
    assert!(err.contains("already exists"), "{err}");
    assert!(fake.calls().iter().all(|c| !c.contains("repo create")));

    // A race: free at the check, taken by the time gh creates it.
    let mut fake = Fake::ok();
    fake.create_error = Some("GraphQL: Name already exists on this account");
    let err = push(&fake, &repo, &built.packages[0], &built.description, &plan).unwrap_err();
    assert!(err.contains("already exists"), "{err}");
}

#[test]
fn a_failed_push_reports_what_happened_and_makes_no_release() {
    use logos_publish::push::{PushPlan, push};
    let (_dir, built, repo) = repo_for_push();
    let mut fake = Fake::ok();
    fake.tag_push_fails = true;
    let plan = PushPlan::parse("ada/commons", true).unwrap();
    let err = push(&fake, &repo, &built.packages[0], &built.description, &plan).unwrap_err();
    assert!(err.contains("v1.2.0") && err.contains("rejected"), "{err}");
    assert!(fake.calls().iter().all(|c| !c.contains("release create")));

    let mut fake = Fake::ok();
    fake.create_error = Some("HTTP 502");
    let err = push(&fake, &repo, &built.packages[0], &built.description, &plan).unwrap_err();
    assert!(
        err.contains("gh repo create failed") && err.contains("502"),
        "{err}"
    );
}

#[test]
fn names_are_checked_and_slugified() {
    use logos_publish::push::{PushPlan, default_owner, slugify};
    assert_eq!(
        slugify("Commons with LLM agents!"),
        "commons-with-llm-agents"
    );
    assert_eq!(slugify("***"), "model");
    assert!(PushPlan::parse("ada", false).is_err());
    assert!(PushPlan::parse("ada/bad name", false).is_err());
    assert!(PushPlan::parse("ada/--x", false).is_err());
    assert_eq!(default_owner(&Fake::ok(), Path::new(".")).unwrap(), "ada");
}

/// A request the stub Zenodo received.
#[derive(Debug, Clone)]
struct Seen {
    method: String,
    path: String,
    authorization: String,
    body: Vec<u8>,
}

/// A stand-in for Zenodo's deposit API on 127.0.0.1: answers creating a deposition, a file
/// upload to its bucket and the metadata, as Zenodo's documentation shows, and 404 to anything
/// else. `bucket_host` is the host its answer names for the bucket.
fn stub(bucket_host: Option<&str>) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (b, s) = (base.clone(), seen.clone());
    let bucket_base = bucket_host
        .map(str::to_owned)
        .unwrap_or_else(|| base.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                continue;
            }
            let mut parts = line.split_whitespace();
            let method = parts.next().unwrap_or_default().to_owned();
            let path = parts.next().unwrap_or_default().to_owned();
            let mut length = 0;
            let mut authorization = String::new();
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                let h = h.trim_end();
                if h.is_empty() {
                    break;
                }
                let (k, v) = h.split_once(':').unwrap();
                match k.to_ascii_lowercase().as_str() {
                    "content-length" => length = v.trim().parse().unwrap(),
                    "authorization" => authorization = v.trim().to_owned(),
                    _ => {}
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            s.lock().unwrap().push(Seen {
                method: method.clone(),
                path: path.clone(),
                authorization,
                body: body.clone(),
            });
            let (status, answer) = match (method.as_str(), path.as_str()) {
                ("POST", "/api/deposit/depositions") => (
                    "201 Created",
                    json!({"id": 4242, "submitted": false, "state": "unsubmitted",
                        "links": {"bucket": format!("{bucket_base}/api/files/b-1"),
                                  "html": format!("{b}/deposit/4242"),
                                  "publish": format!("{b}/api/deposit/depositions/4242/actions/publish")}}),
                ),
                ("PUT", p) if p.starts_with("/api/files/b-1/") => (
                    "201 Created",
                    json!({"key": p.trim_start_matches("/api/files/b-1/"), "size": body.len()}),
                ),
                ("PUT", "/api/deposit/depositions/4242") => {
                    let m: Value = serde_json::from_slice(&body).unwrap();
                    (
                        "200 OK",
                        json!({"id": 4242, "submitted": false, "metadata": m["metadata"]}),
                    )
                }
                _ => (
                    "404 Not Found",
                    json!({"message": "no such thing", "status": 404}),
                ),
            };
            let text = answer.to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
        }
    });
    (base, seen)
}

#[test]
fn the_zenodo_route_leaves_a_draft() {
    let (dir, res) = project();
    let built = build(dir.path(), &options(dir.path(), res, Form::RoCrate)).unwrap();
    let b = &built.packages[0];
    let (base, seen) = stub(None);
    let zip = logos_publish::zenodo::zip_path(b);
    let metadata = read_json(&b.dir.join(".zenodo.json"));
    let draft = logos_publish::zenodo::draft(&base, "stand-in-token", b, &metadata, &zip).unwrap();
    assert_eq!(draft.id, "4242");
    assert_eq!(draft.html, format!("{base}/deposit/4242"));
    assert!(!draft.submitted);
    let seen = seen.lock().unwrap().clone();
    let lines: Vec<(&str, &str)> = seen
        .iter()
        .map(|s| (s.method.as_str(), s.path.as_str()))
        .collect();
    let zip_name = zip.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(
        lines,
        vec![
            ("POST", "/api/deposit/depositions"),
            ("PUT", format!("/api/files/b-1/{zip_name}").as_str()),
            ("PUT", "/api/deposit/depositions/4242"),
        ]
    );
    assert!(
        seen.iter()
            .all(|s| s.authorization == "Bearer stand-in-token")
    );
    assert!(
        !seen.iter().any(|s| s.path.contains("actions")),
        "never publishes"
    );
    // The file is the package zipped, every file under the package's folder name.
    assert_eq!(seen[1].body, std::fs::read(&zip).unwrap());
    let mut z = zip::ZipArchive::new(std::fs::File::open(&zip).unwrap()).unwrap();
    assert_eq!(z.len(), b.files.len());
    let name = b.dir.file_name().unwrap().to_string_lossy().into_owned();
    assert!(z.by_name(&format!("{name}/ro-crate-metadata.json")).is_ok());
    // The metadata is .zenodo.json's.
    let sent: Value = serde_json::from_slice(&seen[2].body).unwrap();
    assert_eq!(sent["metadata"], read_json(&b.dir.join(".zenodo.json")));
}

#[test]
fn the_zenodo_route_keeps_the_token_on_its_host() {
    let (dir, res) = project();
    let built = build(dir.path(), &options(dir.path(), res, Form::Comses)).unwrap();
    let a = &built.packages[0];
    let (base, seen) = stub(Some("http://127.0.0.2:9"));
    let zip = dir.path().join("a.zip");
    let metadata = read_json(&a.dir.join(".zenodo.json"));
    let err =
        logos_publish::zenodo::draft(&base, "stand-in-token", a, &metadata, &zip).unwrap_err();
    assert!(err.contains("another host"), "{err}");
    assert_eq!(
        seen.lock().unwrap().len(),
        1,
        "only the deposition was asked for"
    );
    // Nothing is asked of Zenodo for a package it would refuse.
    let mut bare = metadata.clone();
    bare.as_object_mut().unwrap().remove("license");
    bare["creators"] = json!([]);
    let err = logos_publish::zenodo::draft(&base, "stand-in-token", a, &bare, &zip).unwrap_err();
    assert!(err.contains("requires a license, authors"), "{err}");
    assert_eq!(seen.lock().unwrap().len(), 1);
}

/// Both forms' crates through an RO-Crate validator (crs4's `rocrate-validator`, an
/// install of its own). `LOGOS_ROCRATE_VALIDATOR` names the program and
/// `LOGOS_ROCRATE_VALIDATOR_ARGS` any options to give after `validate`; without the first the
/// test skips. It passes with roc-validator 0.13.1 and
/// `-p ro-crate-1.3 --no-auto-profile -l required`. The validator exits 0 for a valid
/// crate, 1 for an invalid one and 2 for a usage error.
#[test]
#[ignore = "needs an RO-Crate validator, named by LOGOS_ROCRATE_VALIDATOR"]
fn the_crates_pass_an_ro_crate_validator() {
    let Some(program) = std::env::var_os("LOGOS_ROCRATE_VALIDATOR") else {
        eprintln!("skipped: LOGOS_ROCRATE_VALIDATOR names no validator");
        return;
    };
    let extra = std::env::var("LOGOS_ROCRATE_VALIDATOR_ARGS").unwrap_or_default();
    let (dir, res) = project();
    let built = build(dir.path(), &options(dir.path(), res, Form::Both)).unwrap();
    let crates = [
        built.packages[1].dir.clone(),
        built.packages[0].dir.join("results"),
    ];
    for c in crates {
        let out = std::process::Command::new(&program)
            .arg("validate")
            .args(extra.split_whitespace())
            .arg(&c)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}: {}\n{}",
            c.display(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// A model's recorded runs: its reference recordings always go, and the kept runs chosen; each is a dataset in the RO-Crate, with its
/// files, when it was kept, its settings in words, the model it is based on and the model's stamp.
#[test]
fn recorded_runs_go_with_the_model() {
    let (dir, res) = project();
    let p = dir.path();
    let write = |rel: &str, text: &str| {
        let f = p.join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    };
    write(
        "reference/usual/recording.json",
        "{\n  \"format\": 1,\n  \"label\": \"A usual year\",\n  \"model_sha256\": \"aa\",\n  \"seed\": 7,\n  \"settings\": {\n    \"rain\": 8.0\n  },\n  \"steps\": 12\n}\n",
    );
    write("reference/usual/grids/kind.asc", "ncols 1\n");
    write(
        "runs/dry/recording.json",
        "{\n  \"format\": 1,\n  \"label\": \"Dry\",\n  \"seed\": 99,\n  \"settings\": {\n    \"mode\": \"heavy\",\n    \"rain\": 2.0\n  },\n  \"steps\": 24\n}\n",
    );
    write(
        "runs/dry/run.toml",
        "name = \"A dry year\"\ncreated = \"2026-11-13T10:00:00Z\"\nmodel_sha256 = \"bb\"\nstamp = 2\nseed = 99\nsteps = 24\n",
    );
    write("runs/dry/frames/kind.txt", "0\n");
    write("runs/other/run.toml", "name = \"Not chosen\"\n");
    let mut o = options(p, res, Form::Both);
    o.runs = vec![
        "runs/dry".into(),
        "runs/../reference".into(),
        "runs/gone".into(),
    ];
    let built = build(p, &o).unwrap();
    assert!(
        built
            .warnings
            .iter()
            .any(|w| w.starts_with("runs/../reference is not a kept run")),
        "{:?}",
        built.warnings
    );
    assert!(
        built
            .warnings
            .iter()
            .any(|w| w.starts_with("runs/gone wasn't found"))
    );
    let (a, b) = (&built.packages[0], &built.packages[1]);
    let pa = paths(a);
    for f in [
        "data/reference/usual/recording.json",
        "data/reference/usual/grids/kind.asc",
        "data/runs/dry/run.toml",
        "data/runs/dry/frames/kind.txt",
    ] {
        assert!(pa.contains(&f), "{f} missing from {pa:?}");
    }
    let pb = paths(b);
    assert!(pb.contains(&"model/runs/dry/recording.json"), "{pb:?}");
    assert!(
        pb.contains(&"model/reference/usual/recording.json"),
        "{pb:?}"
    );
    assert!(!pb.iter().any(|f| f.contains("runs/other")), "{pb:?}");
    for p in [a, b] {
        assert_eq!(
            package::verify(&p.dir, p.layout).unwrap(),
            Vec::<String>::new()
        );
    }
    let crate_json = read_json(&b.dir.join("ro-crate-metadata.json"));
    let graph = crate_json["@graph"].as_array().unwrap();
    let find = |id: &str| {
        graph
            .iter()
            .find(|e| e["@id"] == id)
            .unwrap_or_else(|| panic!("{id}"))
    };
    let dry = find("model/runs/dry/");
    assert_eq!(dry["@type"], "Dataset");
    assert_eq!(dry["name"], "A dry year");
    assert_eq!(dry["dateCreated"], "2026-11-13T10:00:00Z");
    assert_eq!(dry["isBasedOn"]["@id"], "model/Commons.nlogox");
    let parts: Vec<&str> = dry["hasPart"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["@id"].as_str().unwrap())
        .collect();
    assert_eq!(
        parts,
        [
            "model/runs/dry/frames/kind.txt",
            "model/runs/dry/recording.json",
            "model/runs/dry/run.toml"
        ]
    );
    let d = dry["description"].as_str().unwrap();
    assert!(
        d.contains("Random seed 99") && d.contains("24 steps") && d.contains("mode \"heavy\""),
        "{d}"
    );
    let stamp = find(dry["additionalProperty"]["@id"].as_str().unwrap());
    assert_eq!(stamp["@type"], "PropertyValue");
    assert_eq!(stamp["name"], "model_sha256");
    assert_eq!(stamp["value"], "bb");
    assert!(stamp["description"].as_str().unwrap().contains("version 2"));
    let usual = find("model/reference/usual/");
    assert_eq!(usual["name"], "A usual year");
    assert!(usual.get("dateCreated").is_none());
    let root = find("./");
    let has: Vec<&str> = root["hasPart"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["@id"].as_str().unwrap())
        .collect();
    assert!(
        has.contains(&"model/runs/dry/") && has.contains(&"model/reference/usual/"),
        "{has:?}"
    );
}

/// The instructor-view safety net: a model whose settings file holds a preset with an
/// answer key goes into both packages, their zips and the GitHub repository without the key.
#[test]
fn a_presets_answer_keys_are_in_no_package() {
    const CANARY: &str = "CANARY-9d3b7e51";
    let (dir, res) = project();
    std::fs::write(
        dir.path().join("Commons.experiments.toml"),
        format!(
            "[experiments.e]\nruns = 2\n\n[presets.\"Part A\"]\nquestions = [\"How many?\"]\n\
             keys = [\n  {{ question = \"How many?\", expected = \"{CANARY}\", tolerance = 5.0 }},\n]\n"
        ),
    )
    .unwrap();
    let built = build(dir.path(), &options(dir.path(), res, Form::Both)).unwrap();
    let out = dir.path().join("share");
    std::fs::create_dir_all(&out).unwrap();
    let mut seen = 0;
    let mut scan = |name: &str, bytes: &[u8]| {
        let text = String::from_utf8_lossy(bytes);
        assert!(!text.contains(CANARY), "{name} holds the canary");
        if name.ends_with(".toml") || name.ends_with(".json") {
            assert!(
                !text.contains("expected =")
                    && !text.contains("\"expected\"")
                    && !text.contains("keys = ["),
                "{name} holds an answer key: {text}"
            );
        }
        seen += 1;
    };
    let mut settings = 0;
    for p in &built.packages {
        for f in &p.files {
            let bytes = std::fs::read(p.dir.join(&f.path)).unwrap();
            if f.path.ends_with("Commons.experiments.toml") {
                settings += 1;
                let t = String::from_utf8_lossy(&bytes).into_owned();
                assert!(
                    t.contains("[presets.\"Part A\"]") && t.contains("questions"),
                    "{t}"
                );
            }
            scan(&f.path, &bytes);
        }
        // The zip that is uploaded.
        let zip = out.join(format!("{}.zip", p.layout.suffix()));
        logos_publish::zenodo::zip_package(p, &zip).unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&zip).unwrap()).unwrap();
        for i in 0..z.len() {
            let mut member = z.by_index(i).unwrap();
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut member, &mut bytes).unwrap();
            let name = member.name().map(|n| n.into_owned()).unwrap_or_default();
            scan(&name, &bytes);
        }
    }
    assert!(
        settings >= 1,
        "the settings file is in a package, without its keys"
    );
    assert!(seen > 10, "{seen}");
}
