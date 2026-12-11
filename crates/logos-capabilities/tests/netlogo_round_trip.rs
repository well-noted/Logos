//! a model that uses every row of the export's feature table goes to NetLogo
//! 7.0.4 and back. Logos exports it and NetLogo compiles the export; NetLogo opens it, runs 100
//! ticks and saves it with its own writer; Logos imports what NetLogo saved. The features come
//! back, and the results before the export (the native engine), in NetLogo and after the import
//! (the native engine again) are equal.
//!
//! Ignored: it needs NetLogo 7.0.4, the bridge jar (`LOGOS_BRIDGE_JAR`) and a JDK's `java` on
//! the path (for `tests/netlogo/SaveModel.java`), and it is best run on an otherwise quiet
//! machine. With `LOGOS_ROUND_TRIP_OUT` set, it leaves the files and a summary there.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use logos_bridge_client::protocol::NlValue;
use logos_bridge_client::{Bridge, BridgeConfig, find_bridge_jar, find_netlogo_home};
use logos_capabilities::export::{compile_in_netlogo, export_nlogox, write_export};
use logos_capabilities::features::{Target, table};
use logos_capabilities::{Actor, Channel, Layer, Mode, Permissions};
use logos_nlogox::Nlogox;
use logos_project::carry::{BlockRead, plan_import, read_block, write_restored};
use logos_project::{CodeSplit, FileEntry, Project, Role, SplitMode, split};
use serde_json::json;

mod common;
use common::*;

const MODEL: &str = "AA4-Combined.nlogox";
const OUT: &str = "Exported.nlogox";
const TICKS: u32 = 100;
const SEED: i32 = 7;
/// What is compared before, in NetLogo and after: the clock, the agents and their places, and
/// the patches' colors (which AA4 sets from its data every year).
const REPORTERS: &[&str] = &[
    "ticks",
    "count turtles",
    "map [ t -> [ (list who xcor ycor heading color) ] of t ] sort turtles",
    "sum [ pcolor ] of patches",
    "[ pcolor ] of patch 0 0",
];

fn read(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok()
}

fn code_of(model: &Path) -> String {
    Nlogox::parse(read(model).unwrap()).unwrap().code().unwrap()
}

fn set_code(model: &Path, code: &str) {
    let mut m = Nlogox::parse(read(model).unwrap()).unwrap();
    m.set_code(code).unwrap();
    std::fs::write(model, m.text()).unwrap();
}

/// AA4 with every Logos feature the table lists.
fn every_feature(dir: &Path) {
    let layer = Layer::new(Box::new(TestHost::new()));
    let s = layer.open_session(
        Actor::Client("test".into()),
        Channel::Api,
        Some(dir.to_path_buf()),
    );
    layer.set_permissions(
        s,
        Permissions {
            mode: Mode::AskBeforeRunningOrSpending,
            ..Permissions::default()
        },
    );
    call(&layer, s, "project.open", json!({ "path": MODEL }));
    // The behavior and ecology libraries, and the LLM bridge (each writes its files and
    // includes its code; none is called from go, so the run is AA4's).
    call(
        &layer,
        s,
        "behavior.apply",
        json!({
            "breed": "households",
            "config": {
                "paradigm": "satisficing",
                "topology": "moore-radius",
                "options": [
                    { "name": "stay", "utility": "1.0" },
                    { "name": "migrate", "utility": "0.5" }
                ]
            }
        }),
    );
    call(
        &layer,
        s,
        "ecology.apply",
        json!({
            "process": "wind-erosion",
            "config": {
                "model": "owen-1964",
                "inputs": { "wind-speed": "6", "vegetation-cover": "0.2" },
            },
        }),
    );
    call(
        &layer,
        s,
        "llm_bridge.add",
        json!({ "provider": { "kind": "anthropic" }, "agent_type": "households" }),
    );
    let model = dir.join(MODEL);
    let code = code_of(&model);
    // Continuous time, an included file of the model's own, a view overlay and fetch.
    std::fs::write(
        dir.join("logos-time.nls"),
        logos_engine_native::prims::time::SHIM,
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::write(
        dir.join("lib/helpers.nls"),
        "to-report helper-half [ x ]\n  report x / 2\nend\n",
    )
    .unwrap();
    let code = logos_project::split::add_includes(
        &logos_capabilities::export::with_continuous_time(&code),
        &["lib/helpers.nls".to_owned()],
    );
    // The LLM bridge declared `extensions [ py ]`; fetch and multiplex (Logos's own, which
    // NetLogo doesn't have, so the export disables what uses it) join it.
    assert!(code.contains("extensions [ py ]"), "{}", &code[..300]);
    let code = code.replacen("extensions [ py ]", "extensions [ py fetch multiplex ]", 1);
    let code = format!(
        "; @logos:overlay water scalar pcolor\n{code}\n\
         to-report remote-text [ address ]\n  report fetch:url address\nend\n\
         to-report layers-of-the-context\n  report multiplex:layers\nend\n"
    );
    set_code(&model, &split::join(&split::propose(&code)));
    // logos.toml: the split, a data file with its dictionary, the engine.
    let mut p = Project::new(dir, MODEL).unwrap();
    p.set_code_split(Some(&CodeSplit {
        mode: SplitMode::Sections,
        folder: String::new(),
    }));
    let mut water = FileEntry::new("data/water.txt", Role::Input);
    water.dictionary = Some("data/water.dictionary.toml".into());
    p.set_file(&water).unwrap();
    p.save().unwrap();
    std::fs::write(
        dir.join("data/water.dictionary.toml"),
        "[columns.year]\ndescription = \"The year\"\n",
    )
    .unwrap();
    // A diagram with a second chart, and an experiment design.
    std::fs::write(
        dir.join("AA4-Combined.flow.json"),
        "{\n  \"format\": \"logos-flow\",\n  \"version\": 1,\n  \"blocks\": {\n    \"proc:GO\": { \"x\": 40.0, \"y\": 80.0, \"note\": \"the yearly loop\" }\n  }\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("AA4-Combined.annual.flow.json"),
        "{ \"format\": \"logos-flow\", \"version\": 1, \"title\": \"Annual\" }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("AA4-Combined.experiments.toml"),
        "[experiments.sobol.design]\nmethod = \"sobol\"\nsamples = 64\n",
    )
    .unwrap();
    // The ODD kept as data.
    #[cfg(feature = "llm-and-publishing")]
    std::fs::write(
        dir.join("AA4-Combined.odd.json"),
        "{\n  \"format\": \"logos-odd\",\n  \"version\": 1,\n  \"protocol\": \"ODD 2020\",\n  \"elements\": []\n}\n",
    )
    .unwrap();
}

/// Opens `model` on `bridge`, runs setup and 100 ticks at the seed, and reads the reporters.
fn run(bridge: &Bridge, model: &Path) -> Vec<String> {
    let opened = bridge.open(model).unwrap();
    assert!(opened.compiled, "{}: {:?}", model.display(), opened.errors);
    let ws = opened.workspace;
    bridge
        .command_with_timeout(
            ws,
            &format!("random-seed {SEED} setup repeat {TICKS} [ go ]"),
            Duration::from_secs(600),
        )
        .unwrap();
    let observed = bridge.observe(ws, REPORTERS).unwrap();
    let _ = bridge.dispose(ws);
    observed
        .values
        .into_iter()
        .map(|v| match v {
            Ok(NlValue::String(s)) => s,
            Ok(v) => format!("{v:?}"),
            Err(e) => panic!("{}: {e:?}", model.display()),
        })
        .collect()
}

fn netlogo_bridge() -> Bridge {
    let home = find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = find_bridge_jar().expect("the bridge jar (LOGOS_BRIDGE_JAR)");
    Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("NetLogo's bridge")
}

/// Saves `model` with NetLogo 7.0.4's own reader and writer, in place.
fn save_in_netlogo(model: &Path) {
    let home = find_netlogo_home("7.0.4").unwrap();
    let saver = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/netlogo/SaveModel.java");
    let saved = model.with_extension("saved.nlogox");
    let out = Command::new("java")
        .arg("-cp")
        .arg(home.join("app").join("netlogo-7.0.4.jar"))
        .arg(format!(
            "-Dnetlogo.extensions.dir={}",
            home.join("extensions").display()
        ))
        .arg(saver)
        .arg(model)
        .arg(&saved)
        .current_dir(&home)
        .output()
        .expect("java from a JDK on the path");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::rename(&saved, model).unwrap();
}

fn copy_into(out: &Option<PathBuf>, name: &str, from: &Path) {
    if let Some(o) = out {
        std::fs::create_dir_all(o).unwrap();
        std::fs::copy(from, o.join(name)).unwrap();
    }
}

#[test]
#[ignore = "needs NetLogo 7.0.4, the bridge jar and a JDK; run once with the PC quiet"]
fn a_model_with_every_feature_goes_to_netlogo_and_back() {
    let keep = std::env::var_os("LOGOS_ROUND_TRIP_OUT").map(PathBuf::from);
    let dir = aa4();
    every_feature(dir.path());
    let model = dir.path().join(MODEL);
    let original_code = code_of(&model);

    // Runs the model on the native engine.
    let native = logos_native_bridge::start().unwrap();
    let before = run(&native, &model);

    // The export, compiled in NetLogo.
    let netlogo = netlogo_bridge();
    let mut exported = export_nlogox(&model, &read).unwrap();
    compile_in_netlogo(&mut exported, "NetLogo 7.0.4", &|m| {
        let r = netlogo.open(m).map_err(|e| e.to_string())?;
        let _ = netlogo.dispose(r.workspace);
        Ok(r)
    });
    let report = &exported.report;
    let all: Vec<&str> = table(Target::NetLogo).iter().map(|f| f.id).collect();
    assert_eq!(report.features, all, "the model uses every row");
    assert_eq!(
        report.compile, "compiles in NetLogo 7.0.4",
        "{:?}",
        report.compile_errors
    );

    let other = tempfile::tempdir().unwrap();
    let out = other.path().join(OUT);
    // The data AA4 reads goes with it, as a person would copy it.
    std::fs::create_dir_all(other.path().join("data")).unwrap();
    for f in std::fs::read_dir(dir.path().join("data")).unwrap() {
        let f = f.unwrap().path();
        if f.extension().is_some_and(|e| e == "txt") {
            std::fs::copy(&f, other.path().join("data").join(f.file_name().unwrap())).unwrap();
        }
    }
    write_export(&exported, &out, false).unwrap();
    copy_into(&keep, "exported.nlogox", &out);

    // In NetLogo: 100 ticks, then NetLogo saves it.
    let in_netlogo = run(&netlogo, &out);
    let _ = netlogo.shutdown();
    let exported_code = code_of(&out);
    save_in_netlogo(&out);
    copy_into(&keep, "saved-by-netlogo.nlogox", &out);
    let saved_code = code_of(&out);
    let block_kept = matches!(read_block(&saved_code), BlockRead::Intact(_));
    let code_kept = saved_code == exported_code;

    // Imports the saved model into Logos.
    let plan = plan_import(&out, &saved_code, &read);
    write_restored(&out, &plan).unwrap();
    set_code(&out, &plan.code);
    copy_into(&keep, "imported.nlogox", &out);
    let after = run(&native, &out);

    let mut restored = Vec::new();
    #[cfg(feature = "llm-and-publishing")]
    {
        let (a, b) = (
            read(&dir.path().join("AA4-Combined.odd.json")),
            read(&other.path().join("Exported.odd.json")),
        );
        restored.push(("Exported.odd.json", a.is_some() && a == b));
    }
    for (from, to) in [
        ("logos.toml", "logos.toml"),
        ("AA4-Combined.flow.json", "Exported.flow.json"),
        ("AA4-Combined.annual.flow.json", "Exported.annual.flow.json"),
        ("AA4-Combined.experiments.toml", "Exported.experiments.toml"),
        ("logos-behavior.toml", "logos-behavior.toml"),
        ("logos-ecology.toml", "logos-ecology.toml"),
        ("data/water.dictionary.toml", "data/water.dictionary.toml"),
        ("logos-behavior.nls", "logos-behavior.nls"),
        ("logos-ecology.nls", "logos-ecology.nls"),
        ("logos-llm.nls", "logos-llm.nls"),
        ("logos_llm.py", "logos_llm.py"),
        ("logos-llm.toml", "logos-llm.toml"),
        ("logos-time.nls", "logos-time.nls"),
        ("lib/helpers.nls", "lib/helpers.nls"),
    ] {
        let a = read(&dir.path().join(from)).unwrap();
        let b = read(&other.path().join(to));
        // logos.toml names the model it is for, here Exported.nlogox.
        let a = if from == "logos.toml" {
            a.replace(MODEL, OUT)
        } else {
            a
        };
        restored.push((to, b.as_deref() == Some(a.as_str())));
    }
    let summary = json!({
        "features": report.features,
        "compile": report.compile,
        "compileErrors": report.compile_errors,
        "reporters": REPORTERS,
        "seed": SEED,
        "ticks": TICKS,
        "before": before,
        "inNetLogo": in_netlogo,
        "after": after,
        "netlogoKeptTheCode": code_kept,
        "netlogoKeptTheBlock": block_kept,
        "codeBack": plan.code == original_code,
        "importNotes": plan.notes,
        "restored": restored.iter().map(|(f, ok)| json!({ "file": f, "same": ok })).collect::<Vec<_>>(),
    });
    if let Some(o) = &keep {
        std::fs::write(
            o.join("summary.json"),
            serde_json::to_string_pretty(&summary).unwrap(),
        )
        .unwrap();
    }
    println!("{}", serde_json::to_string_pretty(&summary).unwrap());

    assert!(block_kept, "NetLogo dropped or changed the Logos block");
    assert_eq!(plan.code, original_code, "the code comes back as it was");
    for (f, ok) in &restored {
        assert!(ok, "{f} did not come back as it was");
    }
    assert_eq!(
        in_netlogo, before,
        "NetLogo's results differ from the native engine's"
    );
    assert_eq!(after, before, "the imported model's results differ");
}
