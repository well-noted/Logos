//! The conformance models of tier 1 (turtles and patches only), tier 2 (links), tier 3
//! (lists and strings) and the project's own (AA4-Combined), from `corpus/conformance.toml`, on the evaluator, against their
//! recordings from NetLogo 7.0.4 (`corpus/reference/conformance/`): each model is opened with
//! its interface's values, seeded, set up and run, and its whole world is compared with each
//! recorded snapshot, numbers bit for bit.
//!
//! The models' code is committed in `corpus/conformance-models/` (copies of the NetLogo 7.0.4
//! Models Library files, CC BY-NC-SA 3.0, each checked against the hash its recording holds),
//! so the tests need no NetLogo and run with the others. A release build is much faster:
//!
//! ```text
//! cargo test -p logos-engine-native --release --test conformance -- --nocapture
//! ```
//!
//! `conformance_report` (also run by `cargo xtask conformance report`) writes the per-model
//! report to the file named by `LOGOS_CONFORMANCE_REPORT`.
//!
//! `LOGOS_CONFORMANCE_FILTER` limits the run to models whose id contains the text, and
//! `LOGOS_CONFORMANCE_ITERATIONS` compares only the snapshots up to that many `go` iterations
//! (all of them unless set). A model that ended its recording with its own `stop` must stop at
//! the same iteration. All 15 tier-1 models match every recorded snapshot,
//! through iteration 100 (Segregation and Rumor Mill stop at 54 and 86, as recorded), and so
//! did the 4 tier-2 models, through their last snapshots (100 for Preferential Attachment and
//! Team Assembly; Giant Component to its own stop when fully
//! connected, at 3161, and Small Worlds to 100, past its last rewiring), as do the 4 tier-3 models
//! (Sugarscape 3 and Bank Reserves through 100, Voting and Party to their stops at 27 and 8),
//! and AA4-Combined through 100. A model's primitives the engine lacks are printed under it,
//! and `all_conformance_models_use_only_supported_primitives` fails if any of the 24 has one.
//!
//! The other seeds (`seeds.json`, the second gate's recording): `tier_N_models_match_at_other_
//! seeds` run every model at 20 more seeds for 25 iterations and compare a digest of each part
//! of the world, bit for bit; the statistical gate compares distributions over those seeds
//! (`the_fast_mode_passes_the_statistical_gate`, `unrecorded_seeds_pass_the_statistical_gate`,
//! and `the_statistical_gate_fails_for_a_changed_model`, which shows it can fail). The test
//! itself and its hand-worked checks are in `src/gate.rs`, which Compare engines also uses.

mod common;

use std::path::PathBuf;

use common::{corpus, language, recordings, with_big_stack};
use logos_engine_native::gate::{GATE_LEVEL, all_the_same, ks_test, mean_sd};
use logos_engine_native::world::{LinkVar, PatchVar, TurtleVar};
use logos_engine_native::{Interface, Model, PatchId, Plot, Topology, Value, Who, World};
use logos_nlogox::Nlogox;
use logos_nlogox::widgets::WidgetData;
use serde_json::{Value as Json, json};

/// The models with turtles and patches only, in `corpus/conformance.toml`'s order.
const TIER_1: [&str; 15] = [
    "nl704.fire",
    "nl704.termites",
    "nl704.life",
    "nl704.diffusion-graphics",
    "nl704.segregation",
    "nl704.heatbugs",
    "nl704.ants",
    "nl704.flocking",
    "nl704.traffic-basic",
    "nl704.virus",
    "nl704.wolf-sheep-predation",
    "nl704.daisyworld",
    "nl704.rumor-mill",
    "nl704.el-farol",
    "nl704.wealth-distribution",
];

/// The models with links, in `corpus/conformance.toml`'s order.
const TIER_2: [&str; 4] = [
    "nl704.preferential-attachment",
    "nl704.giant-component",
    "nl704.small-worlds",
    "nl704.team-assembly",
];

/// The models that work most with lists and strings, in `corpus/conformance.toml`'s order.
const TIER_3: [&str; 4] = [
    "nl704.sugarscape-3-wealth-distribution",
    "nl704.voting",
    "nl704.party",
    "nl704.bank-reserves",
];

/// AA4-Combined, the project's own model: its code is in `corpus/own/`.
const OWN: [&str; 1] = ["aa4-combined"];

/// Where a recorded model's file is: the committed copy of a Models Library file, or the
/// corpus's own model.
fn model_file(id: &str, recorded_path: &str) -> PathBuf {
    match recorded_path.strip_prefix("models/") {
        Some(rest) => corpus().join("conformance-models").join(rest),
        None => {
            assert!(
                !id.starts_with("nl704."),
                "{id}: unexpected path {recorded_path}"
            );
            corpus().join(recorded_path)
        }
    }
}

/// The interface's globals with the values its widgets hold, and its plots' code.
fn interface(model: &Nlogox) -> Interface {
    let mut out = Interface::default();
    for w in model.typed_widgets() {
        if let WidgetData::Plot {
            x_min,
            x_max,
            y_min,
            y_max,
            auto_plot_x,
            auto_plot_y,
            legend,
            setup,
            update,
            pens,
            ..
        } = &w.data
        {
            out.plots.push(Plot {
                name: w.display.clone().unwrap_or_default(),
                x_range: (*x_min, *x_max),
                y_range: (*y_min, *y_max),
                setup: setup.clone(),
                update: update.clone(),
                pens: pens
                    .iter()
                    .map(|p| (p.setup.clone(), p.update.clone()))
                    .collect(),
                auto_plot: (*auto_plot_x, *auto_plot_y),
                legend: *legend,
                pen_specs: pens
                    .iter()
                    .map(|p| logos_engine_native::plots::PenSpec {
                        name: p.display.clone(),
                        color: p.color as u32,
                        mode: p.mode,
                        interval: p.interval,
                        in_legend: p.legend,
                    })
                    .collect(),
            });
            continue;
        }
        let value = match &w.data {
            WidgetData::Slider {
                variable, value, ..
            } => (variable, Value::Number(*value)),
            WidgetData::Switch { variable, on } => (variable, Value::Boolean(*on)),
            WidgetData::Chooser {
                variable,
                choices,
                current,
            } => {
                let c = &choices[*current];
                let v = match c.kind.as_str() {
                    "double" => Value::Number(c.label.parse().unwrap()),
                    "boolean" => Value::Boolean(c.label == "true"),
                    "string" => Value::string(&c.label),
                    other => panic!("chooser value of kind {other} in {variable}"),
                };
                (variable, v)
            }
            WidgetData::Input {
                variable,
                input_type,
                value,
                ..
            } => {
                let t = input_type.to_ascii_lowercase();
                let v = if t.starts_with("num") || t.starts_with("color") {
                    Value::Number(value.trim().parse().unwrap())
                } else {
                    Value::string(value)
                };
                (variable, v)
            }
            _ => continue,
        };
        if !value.0.is_empty() {
            out.globals.push((value.0.clone(), value.1));
        }
    }
    out
}

fn topology(model: &Nlogox) -> Topology {
    model
        .typed_widgets()
        .iter()
        .find_map(|w| match w.data {
            WidgetData::View {
                min_pxcor,
                max_pxcor,
                min_pycor,
                max_pycor,
                wrap_x,
                wrap_y,
                ..
            } => Some(
                Topology::new(
                    (min_pxcor, max_pxcor),
                    (min_pycor, max_pycor),
                    wrap_x,
                    wrap_y,
                )
                .unwrap(),
            ),
            _ => None,
        })
        .expect("a view")
}

/// Opens a model file as NetLogo opens it: the code and its included files, the interface's
/// values, the view's world, its folder for the files its code reads, and `startup` if the
/// model has one.
fn open(file: &PathBuf) -> Model {
    let text = std::fs::read_to_string(file).unwrap();
    let nlogox = Nlogox::parse(text).unwrap();
    let code = nlogox.code().unwrap();
    let mut sources = vec![code.clone()];
    for include in logos_syntax::structure_of([code.as_str()]).includes {
        sources.push(std::fs::read_to_string(file.parent().unwrap().join(include)).unwrap());
    }
    let sources: Vec<&str> = sources.iter().map(String::as_str).collect();
    let mut model = Model::new(
        language(),
        &sources,
        &interface(&nlogox),
        topology(&nlogox),
        0,
    )
    .unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    model.set_directory(file.parent().unwrap());
    if model.program().procedure("startup").is_some() {
        model.run("startup").unwrap();
    }
    model
}

/// A value as the recordings write it (`corpus/reference/conformance/README.md`): agentsets
/// in a variable with their members in `sort` order, inside lists without them.
fn encode(world: &World, v: &Value, top: bool) -> Json {
    match v {
        Value::Number(n) => json!(n),
        Value::Boolean(b) => json!(b),
        Value::String(s) => json!(s.as_ref()),
        Value::List(items) => Json::Array(items.iter().map(|i| encode(world, i, false)).collect()),
        Value::Nobody => json!({"nobody": true}),
        Value::Turtle(w) if world.turtle_alive(*w) => json!({"turtle": w.0}),
        Value::Link(k) if world.link_alive(*k) => json!({
            "link": [k.end1.0, k.end2.0],
            "breed": world.layout().breed(k.breed).name.to_lowercase()
        }),
        Value::Turtle(_) | Value::Link(_) => json!({"nobody": true}),
        Value::Patch(p) => {
            let (x, y) = world.topology().patch_coords(*p);
            json!({"patch": [x, y]})
        }
        Value::AgentSet(set) => {
            let kind = match set.kind() {
                logos_engine_native::value::AgentKind::Patches => "patches",
                logos_engine_native::value::AgentKind::Links => "links",
                _ => "turtles",
            };
            let mut members = world.members(set);
            members.sort_by_key(|a| match a {
                logos_engine_native::Agent::Turtle(w) => (0, u64::from(w.0), 0),
                logos_engine_native::Agent::Patch(p) => (1, u64::from(p.0), 0),
                logos_engine_native::Agent::Link(k) => {
                    (2, u64::from(k.end1.0), u64::from(k.end2.0))
                }
                logos_engine_native::Agent::Observer => (3, 0, 0),
            });
            let count = members.len();
            if top {
                let members: Vec<Json> = members
                    .into_iter()
                    .map(|a| encode(world, &agent_value(a), false))
                    .collect();
                json!({"agentset": kind, "count": count, "members": members})
            } else {
                json!({"agentset": kind, "count": count})
            }
        }
        Value::Anonymous(c) => json!(c.lambda.text),
        // No conformance model uses the gis extension.
        Value::Gis(g) => json!(g.display()),
        Value::Ext(e) => json!(e.kind()),
    }
}

fn agent_value(a: logos_engine_native::Agent) -> Value {
    match a {
        logos_engine_native::Agent::Turtle(w) => Value::Turtle(w),
        logos_engine_native::Agent::Patch(p) => Value::Patch(p),
        logos_engine_native::Agent::Link(k) => Value::Link(k),
        logos_engine_native::Agent::Observer => Value::Nobody,
    }
}

/// Where a recorded value and the engine's first differ, numbers compared bit for bit.
fn difference(recorded: &Json, engine: &Json, at: &str) -> Option<String> {
    match (recorded, engine) {
        (Json::Number(a), Json::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            (a.to_bits() != b.to_bits()).then(|| format!("{at}: recorded {a:?}, engine {b:?}"))
        }
        (Json::Array(a), Json::Array(b)) => {
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                if let Some(d) = difference(x, y, &format!("{at}[{i}]")) {
                    return Some(d);
                }
            }
            (a.len() != b.len())
                .then(|| format!("{at}: recorded {} items, engine {}", a.len(), b.len()))
        }
        (Json::Object(a), Json::Object(b)) => {
            for (k, x) in a {
                match b.get(k) {
                    Some(y) => {
                        if let Some(d) = difference(x, y, &format!("{at}.{k}")) {
                            return Some(d);
                        }
                    }
                    None => return Some(format!("{at}: the engine has no {k}")),
                }
            }
            None
        }
        (a, b) if a == b => None,
        (a, b) => Some(format!(
            "{at}: recorded {}, engine {}",
            short(&a.to_string()),
            short(&b.to_string())
        )),
    }
}

fn short(text: &str) -> String {
    match text.char_indices().nth(100) {
        Some((cut, _)) => format!("{}...", &text[..cut]),
        None => text.to_owned(),
    }
}

/// The engine's world in the form of a recorded snapshot.
fn snapshot(model: &Model, recording: &Json) -> Json {
    let world = model.world();
    let vars = &recording["variables"];
    let names = |v: &Json| -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_str().unwrap().to_owned())
            .collect()
    };
    let globals: Vec<Json> = names(&vars["globals"])
        .iter()
        .map(|g| match world.global_index(g) {
            Some(i) => encode(world, world.global(i), true),
            None => json!(format!("(no global {g})")),
        })
        .collect();
    let layout = world.layout();
    let patch_vars: Vec<PatchVar> = names(&vars["patches"])
        .iter()
        .map(|n| layout.patch_var(n).unwrap())
        .collect();
    let patches: Vec<Json> = (0..world.patch_count())
        .map(|i| {
            let p = PatchId(i as u32);
            Json::Array(
                patch_vars
                    .iter()
                    .map(|v| encode(world, &world.get_patch(p, *v), true))
                    .collect(),
            )
        })
        .collect();
    let mut turtles = serde_json::Map::new();
    for (name, var_names) in vars["turtles"].as_object().unwrap() {
        let breed = layout.breed_id(name).unwrap();
        let tv: Vec<TurtleVar> = names(var_names)
            .iter()
            .map(|n| layout.turtle_var(breed, n).unwrap())
            .collect();
        let rows: Vec<Json> = world
            .members(&world.breed_set(breed))
            .into_iter()
            .filter_map(|a| match a {
                logos_engine_native::Agent::Turtle(w) if world.turtle_breed(w) == Some(breed) => {
                    Some(w)
                }
                _ => None,
            })
            .map(|w: Who| {
                Json::Array(
                    tv.iter()
                        .map(|v| match v {
                            TurtleVar::Breed => json!(name),
                            v => encode(world, &world.get_turtle(w, *v).unwrap(), true),
                        })
                        .collect(),
                )
            })
            .collect();
        turtles.insert(name.clone(), Json::Array(rows));
    }
    let mut links = serde_json::Map::new();
    for (name, var_names) in vars["links"].as_object().unwrap() {
        let breed = layout.breed_id(name).unwrap();
        let lv: Vec<LinkVar> = names(var_names)
            .iter()
            .map(|n| layout.link_var(breed, n).unwrap())
            .collect();
        let rows: Vec<Json> = world
            .members(&world.breed_set(breed))
            .into_iter()
            .filter_map(|a| match a {
                logos_engine_native::Agent::Link(k) if k.breed == breed => Some(k),
                _ => None,
            })
            .map(|k| {
                Json::Array(
                    lv.iter()
                        .map(|v| match v {
                            LinkVar::Breed => json!(name),
                            v => encode(world, &world.get_link(k, *v).unwrap(), true),
                        })
                        .collect(),
                )
            })
            .collect();
        links.insert(name.clone(), Json::Array(rows));
    }
    json!({
        "ticks": world.ticks(),
        "globals": globals,
        "patches": patches,
        "turtles": turtles,
        "links": links,
    })
}

/// How far a model matched its recording.
struct Outcome {
    id: String,
    /// The last snapshot that matched, by its count of `go` iterations.
    matched_through: Option<u64>,
    /// How many snapshots matched, and how many the recording holds.
    matched: usize,
    snapshots: usize,
    /// The first difference, or the error that stopped the run.
    problem: Option<String>,
    /// The primitives of the model's code the engine doesn't have.
    unsupported: Vec<String>,
}

fn compare(id: &str, limit: u64) -> Outcome {
    let rec_path = recordings().join(format!("{id}.json"));
    let recording: Json =
        serde_json::from_str(&std::fs::read_to_string(&rec_path).unwrap()).unwrap();
    let relative = recording["model"]["path"].as_str().unwrap();
    let file = model_file(id, relative);
    let mut model = open(&file);
    let mut unsupported: Vec<String> = model.unsupported().iter().map(|u| u.name.clone()).collect();
    unsupported.sort();
    unsupported.dedup();
    let mut outcome = Outcome {
        id: id.to_owned(),
        matched_through: None,
        matched: 0,
        snapshots: recording["snapshots"].as_array().unwrap().len(),
        problem: None,
        unsupported,
    };
    let seed = recording["seed"].as_i64().unwrap();
    let setup = recording["setup"].as_str().unwrap();
    let go = recording["go"].as_str().unwrap();
    if let Err(e) = model.run(&format!("random-seed {seed}")) {
        outcome.problem = Some(format!("random-seed: {e}"));
        return outcome;
    }
    if let Err(e) = model.run(setup) {
        outcome.problem = Some(format!("setup: {e}"));
        return outcome;
    }
    // A recording that ended with `go`'s own `stop` ends at that iteration; `go` must stop
    // there and not before.
    let stopped_at = (recording["end"]["reason"].as_str() == Some("stopped"))
        .then(|| recording["end"]["iterations"].as_u64().unwrap());
    let mut done = 0u64;
    for snap in recording["snapshots"].as_array().unwrap() {
        let iterations = snap["iterations"].as_u64().unwrap();
        if iterations > limit {
            break;
        }
        while done < iterations {
            match model.run(go) {
                Ok(stopped) => {
                    done += 1;
                    if stopped != (stopped_at == Some(done)) {
                        outcome.problem = Some(format!(
                            "go {} at iteration {done}; NetLogo {}",
                            if stopped { "stopped" } else { "didn't stop" },
                            match stopped_at {
                                Some(n) => format!("stopped at iteration {n}"),
                                None => "didn't stop".into(),
                            }
                        ));
                        return outcome;
                    }
                }
                Err(e) => {
                    outcome.problem = Some(format!("go, iteration {}: {e}", done + 1));
                    return outcome;
                }
            }
        }
        let ours = snapshot(&model, &recording);
        // The first difference in each part of the world.
        let mut found = Vec::new();
        for part in ["ticks", "globals", "patches", "turtles", "links"] {
            if let Some(d) = difference(&snap[part], &ours[part], &format!("{iterations}.{part}")) {
                found.push(d);
            }
        }
        if !found.is_empty() {
            // How much differs, as a hint to where to look.
            let count = |a: &Json, b: &Json| match (a.as_array(), b.as_array()) {
                (Some(a), Some(b)) => {
                    a.iter()
                        .zip(b)
                        .filter(|(x, y)| difference(x, y, "").is_some())
                        .count()
                        + a.len().abs_diff(b.len())
                }
                _ => 0,
            };
            found.push(format!(
                "{} patches differ",
                count(&snap["patches"], &ours["patches"])
            ));
            for kind in ["turtles", "links"] {
                for (breed, rows) in snap[kind].as_object().unwrap() {
                    found.push(format!(
                        "{} {breed} differ",
                        count(rows, &ours[kind][breed])
                    ));
                }
            }
            outcome.problem = Some(found.join("; "));
            return outcome;
        }
        outcome.matched_through = Some(iterations);
        outcome.matched += 1;
    }
    outcome
}

/// Runs the models of a list (those the filter keeps, up to the iteration limit).
fn run_models(models: &'static [&'static str]) -> Vec<Outcome> {
    let filter = std::env::var("LOGOS_CONFORMANCE_FILTER").unwrap_or_default();
    let limit: u64 = std::env::var("LOGOS_CONFORMANCE_ITERATIONS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(u64::MAX);
    with_big_stack(move || {
        models
            .iter()
            .filter(|id| id.contains(&filter))
            .map(|id| compare(id, limit))
            .collect()
    })
}

fn matches(o: &Outcome) -> bool {
    o.problem.is_none() && o.matched_through.is_some() && o.matched == o.snapshots
}

/// Runs a tier's models and fails if any differs from its recording.
fn check_tier(models: &'static [&'static str]) {
    let outcomes = run_models(models);
    for o in &outcomes {
        match (&o.matched_through, &o.problem) {
            (Some(n), None) => println!("{}: matches through iteration {n}", o.id),
            (m, Some(p)) => println!(
                "{}: matches through {}; then {p}",
                o.id,
                m.map_or("nothing".into(), |n| format!("iteration {n}"))
            ),
            (None, None) => println!("{}: nothing compared", o.id),
        }
        if !o.unsupported.is_empty() {
            println!("  unsupported: {}", o.unsupported.join(", "));
        }
    }
    let failed: Vec<&str> = outcomes
        .iter()
        .filter(|o| o.problem.is_some() || o.matched_through.is_none())
        .map(|o| o.id.as_str())
        .collect();
    assert!(
        failed.is_empty(),
        "these models differ from their recordings: {failed:?}"
    );
}

#[test]
fn tier_1_models_match_their_recordings() {
    if common::without_recordings("tier_1_models_match_their_recordings") {
        return;
    }
    check_tier(&TIER_1);
}

#[test]
fn tier_2_models_match_their_recordings() {
    if common::without_recordings("tier_2_models_match_their_recordings") {
        return;
    }
    check_tier(&TIER_2);
}

#[test]
fn tier_3_models_match_their_recordings() {
    if common::without_recordings("tier_3_models_match_their_recordings") {
        return;
    }
    check_tier(&TIER_3);
}

/// The ids in `corpus/conformance.toml`, in its order.
fn conformance_ids() -> Vec<String> {
    let text = std::fs::read_to_string(corpus().join("conformance.toml")).unwrap();
    let list: toml::Table = text.parse().unwrap();
    list["model"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap().to_owned())
        .collect()
}

/// Opens each model and fails if its code uses a primitive the engine lacks, wherever it is
///: an experiment on the native engine refuses such a model.
#[test]
fn all_conformance_models_use_only_supported_primitives() {
    if common::without_recordings("all_conformance_models_use_only_supported_primitives") {
        return;
    }
    let ids = conformance_ids();
    assert_eq!(ids.len(), 24, "corpus/conformance.toml's models");
    let missing = with_big_stack(move || {
        ids.iter()
            .filter_map(|id| {
                let rec_path = recordings().join(format!("{id}.json"));
                let recording: Json =
                    serde_json::from_str(&std::fs::read_to_string(&rec_path).unwrap()).unwrap();
                let file = model_file(id, recording["model"]["path"].as_str().unwrap());
                let mut names: Vec<String> = open(&file)
                    .unsupported()
                    .iter()
                    .map(|u| u.name.clone())
                    .collect();
                names.sort();
                names.dedup();
                (!names.is_empty()).then(|| format!("{id}: {}", names.join(", ")))
            })
            .collect::<Vec<_>>()
    });
    assert!(
        missing.is_empty(),
        "primitives the engine lacks: {missing:#?}"
    );
}

#[test]
fn own_models_match_their_recordings() {
    if common::without_recordings("own_models_match_their_recordings") {
        return;
    }
    check_tier(&OWN);
}

/// Every model in `corpus/conformance.toml` has a tier here, and the other way around.
#[test]
fn every_conformance_model_is_in_a_tier() {
    let text = std::fs::read_to_string(corpus().join("conformance.toml")).unwrap();
    let config: toml::Value = toml::from_str(&text).unwrap();
    let mut listed: Vec<&str> = config["model"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect();
    let mut tiers: Vec<&str> = [&TIER_1[..], &TIER_2, &TIER_3, &OWN].concat();
    listed.sort();
    tiers.sort();
    assert_eq!(listed, tiers);
}

/// The committed copy of each model is the file the recording was made from.
#[test]
fn committed_models_are_the_recorded_files() {
    if common::without_recordings("committed_models_are_the_recorded_files") {
        return;
    }
    use sha2::{Digest, Sha256};
    for id in [&TIER_1[..], &TIER_2, &TIER_3, &OWN].concat() {
        let rec: Json = serde_json::from_str(
            &std::fs::read_to_string(recordings().join(format!("{id}.json"))).unwrap(),
        )
        .unwrap();
        let file = model_file(id, rec["model"]["path"].as_str().unwrap());
        let bytes = std::fs::read(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let hash: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            hash,
            rec["model"]["sha256"].as_str().unwrap(),
            "{id}: {} is not the file that was recorded",
            file.display()
        );
    }
}

// --- The other seeds and the statistical second gate ------------------------------

/// A SHA-256 digest of a value, numbers by their 64-bit pattern and objects by sorted keys.
/// `crates/xtask/src/conformance.rs` has the same function, which wrote the recorded digests;
/// the two must agree.
fn digest(v: &Json) -> String {
    use sha2::{Digest, Sha256};
    fn feed(h: &mut Sha256, v: &Json) {
        match v {
            Json::Null => h.update(b"n"),
            Json::Bool(b) => h.update([b'b', u8::from(*b)]),
            Json::Number(n) => {
                h.update(b"d");
                h.update(n.as_f64().unwrap().to_bits().to_le_bytes());
            }
            Json::String(s) => {
                h.update(b"s");
                h.update((s.len() as u64).to_le_bytes());
                h.update(s.as_bytes());
            }
            Json::Array(a) => {
                h.update(b"[");
                h.update((a.len() as u64).to_le_bytes());
                for x in a {
                    feed(h, x);
                }
            }
            Json::Object(o) => {
                h.update(b"{");
                h.update((o.len() as u64).to_le_bytes());
                let mut keys: Vec<&String> = o.keys().collect();
                keys.sort();
                for k in keys {
                    h.update((k.len() as u64).to_le_bytes());
                    h.update(k.as_bytes());
                    feed(h, &o[k]);
                }
            }
        }
    }
    let mut h = Sha256::new();
    feed(&mut h, v);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// What `seeds.json` keeps of a world, made from the engine's world the way the recorder made
/// it from NetLogo's.
fn summarize(world: &Json, globals: &[String]) -> Json {
    let counts = |part: &Json| -> serde_json::Map<String, Json> {
        part.as_object()
            .unwrap()
            .iter()
            .map(|(k, rows)| (k.clone(), json!(rows.as_array().unwrap().len())))
            .collect()
    };
    let mut numeric = serde_json::Map::new();
    for (name, v) in globals.iter().zip(world["globals"].as_array().unwrap()) {
        if v.is_number() || v.is_boolean() {
            numeric.insert(name.clone(), v.clone());
        }
    }
    let by_breed = |part: &Json| -> serde_json::Map<String, Json> {
        part.as_object()
            .unwrap()
            .iter()
            .map(|(k, rows)| (k.clone(), json!(digest(rows))))
            .collect()
    };
    json!({
        "ticks": world["ticks"],
        "turtles": counts(&world["turtles"]),
        "links": counts(&world["links"]),
        "patches": world["patches"].as_array().unwrap().len(),
        "globals": numeric,
        "digests": {
            "globals": digest(&world["globals"]),
            "patches": digest(&world["patches"]),
            "turtles": by_breed(&world["turtles"]),
            "links": by_breed(&world["links"]),
        },
    })
}

/// How a model runs at a seed: as NetLogo does, in a parallel mode, or with commands run before
/// setup that change the model on purpose.
#[derive(Clone, Copy)]
struct SeedRun<'a> {
    parallel: Option<logos_engine_native::Parallel>,
    before_setup: &'a str,
}

const AS_NETLOGO: SeedRun<'static> = SeedRun {
    parallel: None,
    before_setup: "",
};

/// One model at one seed for at most `limit` iterations of `go` (fewer when it stops itself):
/// the engine's summary, and whether `go` stopped.
fn run_at_seed(
    entry: &Json,
    recording: &Json,
    seed: i64,
    limit: u64,
    how: SeedRun,
) -> Result<(Json, bool), String> {
    let id = entry["model"]["id"].as_str().unwrap();
    let file = model_file(id, entry["model"]["path"].as_str().unwrap());
    let mut model = open(&file);
    model.set_parallel(how.parallel).unwrap();
    if let Some(g) = entry["seed_global"].as_str() {
        model
            .run(&format!("set {g} {seed}"))
            .map_err(|e| format!("set {g}: {e}"))?;
    }
    model
        .run(&format!("random-seed {seed}"))
        .map_err(|e| format!("random-seed: {e}"))?;
    if !how.before_setup.is_empty() {
        model
            .run(how.before_setup)
            .map_err(|e| format!("{}: {e}", how.before_setup))?;
    }
    model
        .run(entry["setup"].as_str().unwrap())
        .map_err(|e| format!("setup: {e}"))?;
    let go = entry["go"].as_str().unwrap();
    let (mut done, mut stopped) = (0, false);
    while done < limit && !stopped {
        stopped = model
            .run(go)
            .map_err(|e| format!("go, iteration {}: {e}", done + 1))?;
        done += 1;
    }
    let world = snapshot(&model, recording);
    let names: Vec<String> = recording["variables"]["globals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_str().unwrap().to_owned())
        .collect();
    let mut summary = summarize(&world, &names);
    summary["end"] = json!({
        "reason": if stopped { "stopped" } else { "completed" },
        "iterations": done,
    });
    Ok((summary, stopped))
}

/// Where the engine's summary differs from the recorded one, as the parts that differ.
fn summary_differences(recorded: &Json, ours: &Json) -> Vec<String> {
    let mut out = Vec::new();
    if recorded["end"] != ours["end"] {
        out.push(format!(
            "the end ({} against {})",
            ours["end"], recorded["end"]
        ));
    }
    if difference(&recorded["ticks"], &ours["ticks"], "ticks").is_some() {
        out.push("ticks".to_owned());
    }
    for part in ["turtles", "links", "patches"] {
        if recorded[part] != ours[part] {
            out.push(format!("{part} counts"));
        }
    }
    if difference(&recorded["globals"], &ours["globals"], "globals").is_some() {
        out.push("numeric globals".to_owned());
    }
    let (r, o) = (&recorded["digests"], &ours["digests"]);
    if r["globals"] != o["globals"] {
        out.push("globals".to_owned());
    }
    if r["patches"] != o["patches"] {
        out.push("patches".to_owned());
    }
    for kind in ["turtles", "links"] {
        for (breed, d) in r[kind].as_object().unwrap() {
            if o[kind].get(breed) != Some(d) {
                out.push(format!("{kind} {breed}"));
            }
        }
    }
    out
}

fn seeds_file() -> Json {
    serde_json::from_str(&std::fs::read_to_string(recordings().join("seeds.json")).unwrap())
        .unwrap()
}

fn recording_of(id: &str) -> Json {
    serde_json::from_str(&std::fs::read_to_string(recordings().join(format!("{id}.json"))).unwrap())
        .unwrap()
}

/// A model at the recorded other seeds, compared exactly.
struct SeedOutcome {
    id: String,
    seeds: usize,
    /// How many seeds' worlds match exactly, and for the others why not.
    exact: usize,
    problems: Vec<(i64, String)>,
}

fn compare_seeds(id: &str, entry: &Json) -> SeedOutcome {
    let recording = recording_of(id);
    let mut out = SeedOutcome {
        id: id.to_owned(),
        seeds: 0,
        exact: 0,
        problems: Vec::new(),
    };
    for run in entry["runs"].as_array().unwrap() {
        out.seeds += 1;
        let seed = run["seed"].as_i64().unwrap();
        let limit = run["end"]["iterations"].as_u64().unwrap();
        match run_at_seed(entry, &recording, seed, limit, AS_NETLOGO) {
            Err(e) => out.problems.push((seed, e)),
            Ok((ours, _)) => {
                let diff = summary_differences(run, &ours);
                if diff.is_empty() {
                    out.exact += 1;
                } else {
                    out.problems
                        .push((seed, format!("differs in {}", diff.join(", "))));
                }
            }
        }
    }
    out
}

/// The models of a list, each at the recorded other seeds, compared exactly.
fn run_seeds(models: &'static [&'static str]) -> Vec<SeedOutcome> {
    let filter = std::env::var("LOGOS_CONFORMANCE_FILTER").unwrap_or_default();
    with_big_stack(move || {
        let file = seeds_file();
        models
            .iter()
            .filter(|id| id.contains(&filter))
            .map(|id| compare_seeds(id, &file["models"][*id]))
            .collect()
    })
}

/// Runs a list's models at the other seeds and fails if any seed's world differs from NetLogo's
/// in any bit.
fn check_seeds(models: &'static [&'static str]) {
    let outcomes = run_seeds(models);
    for o in &outcomes {
        println!("{}: {}/{} seeds match exactly", o.id, o.exact, o.seeds);
        for (seed, p) in &o.problems {
            println!("  seed {seed}: {p}");
        }
    }
    let failed: Vec<&str> = outcomes
        .iter()
        .filter(|o| o.exact != o.seeds)
        .map(|o| o.id.as_str())
        .collect();
    assert!(
        failed.is_empty(),
        "these models differ from NetLogo at other seeds: {failed:?}"
    );
}

/// Beyond seed 42: every model at 20 more seeds (1 to 20) for 25 iterations of `go`, or to
/// its own `stop`, must give NetLogo's world: the same end, tick counter, agent counts, numeric
/// globals and a digest of every part of the world, numbers bit for bit (`seeds.json`).
#[test]
fn tier_1_models_match_at_other_seeds() {
    if common::without_recordings("tier_1_models_match_at_other_seeds") {
        return;
    }
    check_seeds(&TIER_1);
}

#[test]
fn tier_2_models_match_at_other_seeds() {
    if common::without_recordings("tier_2_models_match_at_other_seeds") {
        return;
    }
    check_seeds(&TIER_2);
}

#[test]
fn tier_3_models_match_at_other_seeds() {
    if common::without_recordings("tier_3_models_match_at_other_seeds") {
        return;
    }
    check_seeds(&TIER_3);
}

#[test]
fn own_models_match_at_other_seeds() {
    if common::without_recordings("own_models_match_at_other_seeds") {
        return;
    }
    check_seeds(&OWN);
}

/// The recorded seeds belong to the models the recordings were made from.
#[test]
fn seeds_were_recorded_from_the_recorded_models() {
    if common::without_recordings("seeds_were_recorded_from_the_recorded_models") {
        return;
    }
    let file = seeds_file();
    for id in [&TIER_1[..], &TIER_2, &TIER_3, &OWN].concat() {
        assert_eq!(
            file["models"][id]["model"],
            recording_of(id)["model"],
            "{id}: seeds.json was recorded from another file"
        );
        assert_eq!(file["models"][id]["runs"].as_array().unwrap().len(), 20);
    }
}

/// The values of a summary the statistical gate compares: the tick counter (where `go`
/// stopped), each breed's count of turtles and links, and the numeric globals (true and false
/// as 1 and 0).
fn metrics(summary: &Json) -> std::collections::BTreeMap<String, f64> {
    let mut out = std::collections::BTreeMap::new();
    if let Some(t) = summary["ticks"].as_f64() {
        out.insert("ticks".to_owned(), t);
    }
    for kind in ["turtles", "links"] {
        for (breed, n) in summary[kind].as_object().unwrap() {
            out.insert(format!("count of {kind} {breed}"), n.as_f64().unwrap());
        }
    }
    for (g, v) in summary["globals"].as_object().unwrap() {
        if let Some(x) = v.as_f64().or(v.as_bool().map(|b| f64::from(u8::from(b)))) {
            out.insert(g.clone(), x);
        }
    }
    out
}

/// One metric of one model compared: its means and standard deviations in NetLogo's sample and
/// the engine's, the Kolmogorov-Smirnov statistic and its p-value.
struct MetricTest {
    model: String,
    metric: String,
    mean: (f64, f64),
    sd: (f64, f64),
    ks: f64,
    p: f64,
}

/// The engine's sample of a model's metrics at these seeds, run as `how` says, beside
/// NetLogo's at the recorded ones, compared metric by metric. A metric that is the same in
/// every run of both is left out; the samples must be of the same size.
fn gate_model(
    id: &str,
    entry: &Json,
    seeds: &[i64],
    how: SeedRun,
) -> Result<Vec<MetricTest>, String> {
    let recording = recording_of(id);
    let limit = seeds_file()["iterations"].as_u64().unwrap();
    let netlogo: Vec<_> = entry["runs"]
        .as_array()
        .unwrap()
        .iter()
        .map(metrics)
        .collect();
    let mut ours = Vec::new();
    for &seed in seeds {
        let (summary, _) = run_at_seed(entry, &recording, seed, limit, how)
            .map_err(|e| format!("{id}, seed {seed}: {e}"))?;
        ours.push(metrics(&summary));
    }
    assert_eq!(netlogo.len(), ours.len(), "{id}: the samples' sizes");
    let mut out = Vec::new();
    // A global the model seeds itself from (AA4-Combined's `run-seed`) holds the seed itself.
    let seed_global = entry["seed_global"].as_str();
    for name in netlogo[0]
        .keys()
        .filter(|n| Some(n.as_str()) != seed_global)
    {
        let a: Vec<f64> = netlogo.iter().map(|m| m[name]).collect();
        let b: Vec<f64> = ours
            .iter()
            .map(|m| m.get(name).copied().unwrap_or(f64::NAN))
            .collect();
        if all_the_same(&a, &b) {
            continue;
        }
        let test = ks_test(&a, &b);
        let (ma, sa) = mean_sd(&a);
        let (mb, sb) = mean_sd(&b);
        out.push(MetricTest {
            model: id.to_owned(),
            metric: name.clone(),
            mean: (ma, mb),
            sd: (sa, sb),
            ks: test.statistic,
            p: test.p_value,
        });
    }
    Ok(out)
}

/// What the gate found for these models: the metrics compared, and those whose p-value is under
/// [`GATE_LEVEL`] (1%, over all the metrics it compares together) divided by the number
/// compared.
fn gate(
    models: &[&'static str],
    seeds: Vec<i64>,
    how: SeedRun<'static>,
) -> (Vec<MetricTest>, Vec<String>) {
    let models = models.to_vec();
    let tests: Vec<MetricTest> = with_big_stack(move || {
        let file = seeds_file();
        models
            .iter()
            .flat_map(|id| {
                gate_model(id, &file["models"][*id], &seeds, how).unwrap_or_else(|e| panic!("{e}"))
            })
            .collect()
    });
    let threshold = GATE_LEVEL / tests.len().max(1) as f64;
    let mut failed = Vec::new();
    for t in &tests {
        let line = format!(
            "{} {}: mean {:.4} (NetLogo) and {:.4}, sd {:.4} and {:.4}, KS {:.2}, p {:.2e}",
            t.model, t.metric, t.mean.0, t.mean.1, t.sd.0, t.sd.1, t.ks, t.p
        );
        println!("{line}");
        if t.p < threshold {
            failed.push(line);
        }
    }
    println!(
        "{} metrics compared; a p-value under {threshold:.2e} fails",
        tests.len()
    );
    (tests, failed)
}

/// The seeds the gate runs the engine at when it should not use NetLogo's own: 20 seeds no
/// recording has.
fn unrecorded_seeds() -> Vec<i64> {
    (101..=120).collect()
}

fn all_models() -> Vec<&'static str> {
    [&TIER_1[..], &TIER_2, &TIER_3, &OWN].concat()
}

/// The statistical second gate for parallel mode's fast mode, whose results are not
/// NetLogo's bit for bit: at the 20 recorded seeds, every metric of every model has NetLogo's
/// distribution, by the two-sample Kolmogorov-Smirnov test at a level of 1% over all the
/// metrics (on 1 thread, which gives the same worlds as 8).
#[test]
fn the_fast_mode_passes_the_statistical_gate() {
    if common::without_recordings("the_fast_mode_passes_the_statistical_gate") {
        return;
    }
    let fast = SeedRun {
        parallel: Some(logos_engine_native::Parallel {
            threads: 1,
            min_agents: 1,
            mode: logos_engine_native::ParallelMode::Fast,
        }),
        before_setup: "",
    };
    let seeds: Vec<i64> = seeds_file()["seeds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_i64().unwrap())
        .collect();
    let (tests, failed) = gate(&all_models(), seeds, fast);
    // 45 metrics vary over the 24 models, and none should vanish.
    assert!(tests.len() >= 40, "only {} metrics vary", tests.len());
    assert!(
        failed.is_empty(),
        "the fast mode's distributions differ: {failed:#?}"
    );
}

/// The gate as a check on what the recorded seeds don't reach: the engine, as NetLogo runs a
/// model, at 20 seeds no recording has, against NetLogo's distributions at the recorded ones.
#[test]
fn unrecorded_seeds_pass_the_statistical_gate() {
    if common::without_recordings("unrecorded_seeds_pass_the_statistical_gate") {
        return;
    }
    let (tests, failed) = gate(&all_models(), unrecorded_seeds(), AS_NETLOGO);
    // 45 metrics vary over the 24 models, and none should vanish.
    assert!(tests.len() >= 40, "only {} metrics vary", tests.len());
    assert!(
        failed.is_empty(),
        "distributions differ at unrecorded seeds: {failed:#?}"
    );
}

/// The gate fails when a model's distributions are changed on purpose: Fire with a forest of
/// 65% density in place of its slider's 57%, and Wolf Sheep Predation with wolves gaining 30
/// from each sheep in place of 20. The metrics checked are what the change does, not the
/// changed slider itself. (In 25 iterations the extra wolves move the sheep's count too little
/// for 20 seeds to show: KS 0.50, p 0.012, as measured.)
#[test]
fn the_statistical_gate_fails_for_a_changed_model() {
    if common::without_recordings("the_statistical_gate_fails_for_a_changed_model") {
        return;
    }
    for (id, change, shows) in [
        (
            "nl704.fire",
            "set density 65",
            &["burned-trees", "initial-trees", "count of turtles embers"][..],
        ),
        (
            "nl704.wolf-sheep-predation",
            "set wolf-gain-from-food 30",
            &["count of turtles wolves"][..],
        ),
    ] {
        let changed = SeedRun {
            parallel: None,
            before_setup: change,
        };
        let (_, failed) = gate(&[id], unrecorded_seeds(), changed);
        for metric in shows {
            assert!(
                failed
                    .iter()
                    .any(|f| f.starts_with(&format!("{id} {metric}:"))),
                "{id} with `{change}`: the gate didn't fail on {metric}: {failed:#?}"
            );
        }
    }
}

/// The per-model report (`cargo xtask conformance report`): writes a Markdown table to the file
/// named by `LOGOS_CONFORMANCE_REPORT`, or prints it. Fails if the file can't be written; a
/// model that differs is reported, not a failure here (the tier tests fail for it).
#[test]
#[ignore = "run by `cargo xtask conformance report`"]
fn conformance_report() {
    if common::without_recordings("conformance_report") {
        return;
    }
    let tiers: [(&str, &'static [&'static str]); 4] = [
        ("1 turtles and patches", &TIER_1),
        ("2 links", &TIER_2),
        ("3 lists and strings", &TIER_3),
        ("own", &OWN),
    ];
    let mut rows = String::new();
    let (mut total, mut ok) = (0, 0);
    for (tier, models) in tiers {
        for o in run_models(models) {
            total += 1;
            ok += usize::from(matches(&o));
            let result = if matches(&o) { "Matches" } else { "Differs" };
            let through = o.matched_through.map_or("-".to_owned(), |n| n.to_string());
            let first = o.problem.as_deref().unwrap_or("").replace('|', "/");
            let missing = o.unsupported.join(", ");
            rows += &format!(
                "| `{}` | {tier} | {result} | {}/{} | {through} | {missing} | {first} |
",
                o.id, o.matched, o.snapshots
            );
        }
    }
    let mut seed_rows = String::new();
    let (mut seed_total, mut seed_ok) = (0, 0);
    for (_, models) in tiers {
        for o in run_seeds(models) {
            seed_total += 1;
            seed_ok += usize::from(o.exact == o.seeds);
            let result = if o.exact == o.seeds {
                "Matches"
            } else {
                "Differs"
            };
            let first = o
                .problems
                .first()
                .map_or(String::new(), |(seed, p)| format!("seed {seed}: {p}"))
                .replace('|', "/");
            seed_rows += &format!(
                "| `{}` | {result} | {}/{} | {first} |\n",
                o.id, o.exact, o.seeds
            );
        }
    }
    let verdict = if ok == total {
        "**Exact gate: passed.** Every model matches every recorded snapshot."
    } else {
        "**Exact gate: failed.** At least one model differs from its recording."
    };
    let report = [
        "# Conformance report".to_owned(),
        String::new(),
        "Generated by `cargo xtask conformance report`. The native engine against the recordings of NetLogo 7.0.4: each model is seeded, set up and run, and its whole world is compared with each recorded snapshot, numbers bit for bit.".to_owned(),
        String::new(),
        format!("{verdict} {ok} of {total} models match."),
        String::new(),
        "| Model | Tier | Result | Snapshots matched | Matched through iteration | Primitives the engine lacks | First difference |".to_owned(),
        "| :--- | :--- | :--- | :--- | :--- | :--- | :--- |".to_owned(),
        rows.trim_end().to_owned(),
        String::new(),
        "\"Primitives the engine lacks\" are in the model's code, wherever it is; a model that has any can't run on the native engine.".to_owned(),
        String::new(),
        "## Other seeds".to_owned(),
        String::new(),
        format!("Each model at 20 other seeds (1 to 20) for 25 iterations of `go`, or to its own `stop`, against NetLogo 7.0.4's summaries in `seeds.json`: the end, the tick counter, the agent counts, the numeric globals and a digest of every part of the world, numbers bit for bit. **{seed_ok} of {seed_total} models match at all 20 seeds.**"),
        String::new(),
        "| Model | Result | Seeds matching | First difference |".to_owned(),
        "| :--- | :--- | :--- | :--- |".to_owned(),
        seed_rows.trim_end().to_owned(),
        String::new(),
        "## The statistical second gate".to_owned(),
        String::new(),
        "Not in this report, as it takes several minutes: the tests `the_fast_mode_passes_the_statistical_gate` (parallel mode's fast mode at the 20 recorded seeds) and `unrecorded_seeds_pass_the_statistical_gate` (the engine as NetLogo runs it, at 20 seeds no recording has) compare, for every model, each metric that varies (the tick counter, the agent counts and the numeric globals) with NetLogo's 20 values by the exact two-sample Kolmogorov-Smirnov test, and fail when a p-value is under 1% divided by the number of metrics compared. `the_statistical_gate_fails_for_a_changed_model` checks that a model changed on purpose fails it.".to_owned(),
        String::new(),
    ]
    .join("
");
    match std::env::var_os("LOGOS_CONFORMANCE_REPORT") {
        Some(path) => std::fs::write(path, &report).unwrap(),
        None => println!("{report}"),
    }
}

// --- Parallel mode ---------------------------------------------------------

/// A model's run in parallel mode or on a GPU: its world at each recorded snapshot it
/// reached, with the iterations of `go` run and whether `go` stopped itself, and the error
/// that ended the run early, if one did.
struct ModeRun {
    worlds: Vec<(u64, bool, Json)>,
    problem: Option<String>,
    /// How many of the recorded snapshots the run still matches, from the first.
    matches_netlogo: usize,
}

/// A run in parallel mode, and how its asks ran.
struct ParallelRun {
    worlds: Vec<(u64, bool, Json)>,
    stats: logos_engine_native::ParallelStats,
    problem: Option<String>,
    matches_netlogo: usize,
}

/// Runs a conformance model in parallel mode with these settings ([`run_mode`]).
fn run_parallel(id: &str, settings: logos_engine_native::Parallel, limit: u64) -> ParallelRun {
    let (run, model) = run_mode(id, limit, |m| m.set_parallel(Some(settings)).unwrap());
    ParallelRun {
        worlds: run.worlds,
        stats: model.parallel_stats().unwrap(),
        problem: run.problem,
        matches_netlogo: run.matches_netlogo,
    }
}

/// How many of a model's recorded snapshots are within the iteration limit.
fn recorded_snapshots(id: &str, limit: u64) -> usize {
    let rec_path = recordings().join(format!("{id}.json"));
    let recording: Json =
        serde_json::from_str(&std::fs::read_to_string(&rec_path).unwrap()).unwrap();
    recording["snapshots"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["iterations"].as_u64().unwrap() <= limit)
        .count()
}

/// Runs a conformance model as `compare` does, seeded, set up and run to each recorded
/// snapshot, after `prepare` sets the mode. In parallel mode its agents' draws may differ
/// from NetLogo's, so the run may stop at another iteration than the recording; it ends there.
fn run_mode(id: &str, limit: u64, prepare: impl FnOnce(&mut Model)) -> (ModeRun, Model) {
    let rec_path = recordings().join(format!("{id}.json"));
    let recording: Json =
        serde_json::from_str(&std::fs::read_to_string(&rec_path).unwrap()).unwrap();
    let file = model_file(id, recording["model"]["path"].as_str().unwrap());
    let mut model = open(&file);
    prepare(&mut model);
    let mut run = ModeRun {
        worlds: Vec::new(),
        problem: None,
        matches_netlogo: 0,
    };
    let seed = recording["seed"].as_i64().unwrap();
    let setup = recording["setup"].as_str().unwrap();
    let go = recording["go"].as_str().unwrap();
    let started = model
        .run(&format!("random-seed {seed}"))
        .and_then(|_| model.run(setup));
    if let Err(e) = started {
        run.problem = Some(format!("setup: {e}"));
        return (run, model);
    }
    let (mut done, mut stopped, mut matching) = (0u64, false, true);
    for snap in recording["snapshots"].as_array().unwrap() {
        let iterations = snap["iterations"].as_u64().unwrap();
        if iterations > limit || stopped {
            break;
        }
        while done < iterations && !stopped {
            match model.run(go) {
                Ok(s) => {
                    done += 1;
                    stopped = s;
                }
                Err(e) => {
                    run.problem = Some(format!("go, iteration {}: {e}", done + 1));
                    return (run, model);
                }
            }
        }
        let ours = snapshot(&model, &recording);
        matching = matching
            && done == iterations
            && ["ticks", "globals", "patches", "turtles", "links"]
                .iter()
                .all(|part| difference(&snap[part], &ours[part], part).is_none());
        run.matches_netlogo += usize::from(matching);
        run.worlds.push((done, stopped, ours));
    }
    (run, model)
}

/// The exact mode: every conformance model matches its NetLogo recording, bit for
/// bit, at every snapshot, whether parallel mode runs its asks on 1 thread or on 8 (with a
/// thread given as few as one agent, so every independent ask of two or more agents is
/// split), and its asks run the same way. No ask had to run again because its agents drew
/// after all. Each model's line says how its asks ran and the reasons its other asks ran as in
/// NetLogo.
#[test]
fn conformance_models_match_netlogo_in_the_exact_mode_on_1_and_8_threads() {
    if common::without_recordings(
        "conformance_models_match_netlogo_in_the_exact_mode_on_1_and_8_threads",
    ) {
        return;
    }
    one_and_eight_threads(logos_engine_native::ParallelMode::Exact);
}

/// The fast mode: every conformance model gives the same world, bit for bit, at
/// every recorded snapshot, on 1 thread and on 8, and its asks run the same way. Each model's
/// line also says whether it still matches its NetLogo recording, which it does when no
/// independent ask's agents draw random numbers.
#[test]
fn conformance_models_give_the_same_worlds_on_1_and_8_threads_in_the_fast_mode() {
    if common::without_recordings(
        "conformance_models_give_the_same_worlds_on_1_and_8_threads_in_the_fast_mode",
    ) {
        return;
    }
    one_and_eight_threads(logos_engine_native::ParallelMode::Fast);
}

fn one_and_eight_threads(mode: logos_engine_native::ParallelMode) {
    use logos_engine_native::{Parallel, ParallelMode};
    let exact = mode == ParallelMode::Exact;
    let filter = std::env::var("LOGOS_CONFORMANCE_FILTER").unwrap_or_default();
    let limit: u64 = std::env::var("LOGOS_CONFORMANCE_ITERATIONS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(u64::MAX);
    let ids: Vec<String> = conformance_ids()
        .into_iter()
        .filter(|id| id.contains(&filter))
        .collect();
    let (lines, failures, threaded) = with_big_stack(move || {
        let (mut lines, mut failures, mut threaded) = (Vec::new(), Vec::new(), 0u64);
        for id in &ids {
            let one = run_parallel(
                id,
                Parallel {
                    threads: 1,
                    min_agents: 1,
                    mode,
                },
                limit,
            );
            let eight = run_parallel(
                id,
                Parallel {
                    threads: 8,
                    min_agents: 1,
                    mode,
                },
                limit,
            );
            let mut differs = Vec::new();
            if exact {
                let recorded = recorded_snapshots(id, limit);
                for (threads, run) in [(1, &one), (8, &eight)] {
                    if run.problem.is_some() || run.matches_netlogo != recorded {
                        differs.push(format!(
                                "on {threads} threads NetLogo's recording matched for {} of {recorded}{}",
                                run.matches_netlogo,
                                run.problem
                                    .as_ref()
                                    .map_or(String::new(), |p| format!(", ended by {p}"))
                            ));
                    }
                    if run.stats.redone_asks > 0 {
                        differs.push(format!(
                            "on {threads} threads {} asks drew after all",
                            run.stats.redone_asks
                        ));
                    }
                }
            }
            if one.problem != eight.problem {
                differs.push(format!("{:?} against {:?}", one.problem, eight.problem));
            }
            if one.worlds.len() != eight.worlds.len() {
                differs.push(format!(
                    "{} snapshots against {}",
                    one.worlds.len(),
                    eight.worlds.len()
                ));
            }
            for ((n1, s1, w1), (n8, s8, w8)) in one.worlds.iter().zip(&eight.worlds) {
                if (n1, s1) != (n8, s8) {
                    differs.push(format!("iteration {n1} ({s1}) against {n8} ({s8})"));
                    break;
                }
                if let Some(d) = difference(w1, w8, &n1.to_string()) {
                    differs.push(d);
                    break;
                }
            }
            let (s1, s8) = (&one.stats, &eight.stats);
            if (s1.independent_asks, &s1.dependent_asks)
                != (s8.independent_asks, &s8.dependent_asks)
            {
                differs.push(format!("asks ran differently: {s1:?} against {s8:?}"));
            }
            threaded += s8.threaded_asks;
            let mut reasons: Vec<(&String, &u64)> = s8.dependent_asks.iter().collect();
            reasons.sort_by(|a, b| b.1.cmp(a.1));
            let reasons: Vec<String> = reasons.iter().map(|(r, n)| format!("{r} ({n})")).collect();
            let snapshots = one.worlds.len();
            lines.push(format!(
                "{id}: {} {snapshots} snapshots; {} independent asks, {} on 8 threads ({} agents); \
                 NetLogo's recording matched for {} of {}{}; dependent: {}",
                if differs.is_empty() {
                    "same at"
                } else {
                    "DIFFERS at"
                },
                s8.independent_asks,
                s8.threaded_asks,
                s8.threaded_agents,
                eight.matches_netlogo,
                snapshots,
                eight
                    .problem
                    .as_ref()
                    .map_or(String::new(), |p| format!(", ended by {p}")),
                if reasons.is_empty() {
                    "none".to_owned()
                } else {
                    reasons.join("; ")
                },
            ));
            if !differs.is_empty() {
                failures.push(format!("{id}: {}", differs.join("; ")));
            }
        }
        (lines, failures, threaded)
    });
    for line in &lines {
        println!("{line}");
    }
    assert!(
        failures.is_empty(),
        "{mode:?}: 1 and 8 threads differ, or differ from NetLogo: {failures:#?}"
    );
    // With every model, some asks must have run on more than one thread, or nothing was shown.
    assert!(
        !filter.is_empty() || threaded > 0,
        "no ask ran on more than one thread"
    );
}

/// How long each conformance model takes to set up and run its recorded iterations as NetLogo
/// runs it, and in parallel mode on 1 and on 8 threads (with the default agents per thread),
/// best of three. Timings depend on the machine; this prints them and checks nothing.
///
/// ```text
/// cargo test -p logos-engine-native --release --test conformance -- --ignored parallel_speed --nocapture
/// ```
#[test]
#[ignore = "timings, run by hand"]
fn parallel_speed() {
    if common::without_recordings("parallel_speed") {
        return;
    }
    use logos_engine_native::Parallel;
    use std::time::{Duration, Instant};
    let filter = std::env::var("LOGOS_CONFORMANCE_FILTER").unwrap_or_default();
    let ids: Vec<String> = conformance_ids()
        .into_iter()
        .filter(|id| id.contains(&filter))
        .collect();
    let lines = with_big_stack(move || {
        let time = |id: &str, parallel: Option<Parallel>| -> Duration {
            let rec_path = recordings().join(format!("{id}.json"));
            let recording: Json =
                serde_json::from_str(&std::fs::read_to_string(&rec_path).unwrap()).unwrap();
            let file = model_file(id, recording["model"]["path"].as_str().unwrap());
            let iterations = recording["end"]["iterations"].as_u64().unwrap();
            (0..3)
                .map(|_| {
                    let mut model = open(&file);
                    model.set_parallel(parallel).unwrap();
                    let start = Instant::now();
                    model
                        .run(&format!("random-seed {}", recording["seed"]))
                        .unwrap();
                    model.run(recording["setup"].as_str().unwrap()).unwrap();
                    for _ in 0..iterations {
                        if model.run(recording["go"].as_str().unwrap()).unwrap() {
                            break;
                        }
                    }
                    start.elapsed()
                })
                .min()
                .unwrap()
        };
        let mut lines = vec![
            "| Model | NetLogo mode | 1 thread | 8 threads |".to_owned(),
            "| :--- | ---: | ---: | ---: |".to_owned(),
        ];
        for id in &ids {
            let ms = |d: Duration| format!("{:.0} ms", d.as_secs_f64() * 1000.0);
            lines.push(format!(
                "| `{id}` | {} | {} | {} |",
                ms(time(id, None)),
                ms(time(id, Some(Parallel::threads(1)))),
                ms(time(id, Some(Parallel::threads(8)))),
            ));
        }
        lines
    });
    for line in lines {
        println!("{line}");
    }
}

// --- GPU diffusion ---------------------------------------------------------

/// The GPU half: every conformance model whose code uses `diffuse` or `diffuse4`
/// gives the same world, bit for bit, at every recorded snapshot with its diffusions on each
/// GPU wgpu finds (through each interface it offers) as on the CPU, and still matches its
/// NetLogo recording. Every diffusion must run on the GPU, none falling back to the CPU. With
/// no GPU the test prints so and passes. Needs the `gpu` feature:
///
/// ```text
/// cargo test -p logos-engine-native --release --features gpu --test conformance -- gpu --nocapture
/// ```
#[cfg(feature = "gpu")]
#[test]
fn conformance_models_give_the_same_worlds_with_gpu_diffusion() {
    if common::without_recordings("conformance_models_give_the_same_worlds_with_gpu_diffusion") {
        return;
    }
    use logos_engine_native::gpu::{Gpu, GpuOptions};
    let filter = std::env::var("LOGOS_CONFORMANCE_FILTER").unwrap_or_default();
    let limit: u64 = std::env::var("LOGOS_CONFORMANCE_ITERATIONS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(u64::MAX);
    let ids: Vec<String> = conformance_ids()
        .into_iter()
        .filter(|id| id.contains(&filter))
        .filter(|id| {
            let rec_path = recordings().join(format!("{id}.json"));
            let recording: Json =
                serde_json::from_str(&std::fs::read_to_string(&rec_path).unwrap()).unwrap();
            let file = model_file(id, recording["model"]["path"].as_str().unwrap());
            std::fs::read_to_string(file).unwrap().contains("diffuse")
        })
        .collect();
    // Software renderers are left out: see `software_renderers_match_or_are_refused` in
    // `tests/gpu.rs`.
    let adapters: Vec<_> = Gpu::adapters()
        .into_iter()
        .filter(|a| !a.software)
        .collect();
    if adapters.is_empty() {
        println!("no GPU found; nothing to compare");
        return;
    }
    let (lines, failures) = with_big_stack(move || {
        let (mut lines, mut failures) = (Vec::new(), Vec::new());
        let gpus: Vec<_> = adapters
            .iter()
            .map(|a| {
                let options = GpuOptions {
                    adapter: Some(a.index),
                    min_patches: 0,
                };
                (a, Gpu::new(options))
            })
            .collect();
        for id in &ids {
            let (cpu, _) = run_mode(id, limit, |_| {});
            for (adapter, gpu) in &gpus {
                let label = format!("{id} on {} ({})", adapter.name, adapter.backend);
                let gpu = match gpu {
                    Ok(gpu) => gpu.clone(),
                    Err(e) => {
                        lines.push(format!("{label}: not run, {e}"));
                        continue;
                    }
                };
                let (run, model) = run_mode(id, limit, |m| m.set_gpu(Some(gpu)));
                let stats = model.gpu_stats().unwrap();
                let mut differs = Vec::new();
                if run.problem != cpu.problem {
                    differs.push(format!("{:?} against {:?}", run.problem, cpu.problem));
                }
                if run.worlds.len() != cpu.worlds.len() {
                    differs.push(format!(
                        "{} snapshots against {}",
                        run.worlds.len(),
                        cpu.worlds.len()
                    ));
                }
                for ((n1, s1, w1), (n2, s2, w2)) in run.worlds.iter().zip(&cpu.worlds) {
                    if (n1, s1) != (n2, s2) {
                        differs.push(format!("iteration {n1} ({s1}) against {n2} ({s2})"));
                        break;
                    }
                    if let Some(d) = difference(w1, w2, &n1.to_string()) {
                        differs.push(d);
                        break;
                    }
                }
                let fallbacks = stats.few_patches + stats.large_values + stats.large_worlds;
                if stats.on_gpu == 0 || fallbacks + stats.failed > 0 {
                    differs.push(format!("not every diffusion ran on the GPU: {stats:?}"));
                }
                if run.matches_netlogo != run.worlds.len() {
                    differs.push(format!(
                        "NetLogo's recording matched for {} of {}",
                        run.matches_netlogo,
                        run.worlds.len()
                    ));
                }
                lines.push(format!(
                    "{label}: {} {} snapshots; {} diffusions on the GPU",
                    if differs.is_empty() {
                        "same at"
                    } else {
                        "DIFFERS at"
                    },
                    run.worlds.len(),
                    stats.on_gpu
                ));
                if !differs.is_empty() {
                    failures.push(format!("{label}: {}", differs.join("; ")));
                }
            }
        }
        (lines, failures)
    });
    for line in &lines {
        println!("{line}");
    }
    assert!(
        failures.is_empty(),
        "the GPU and the CPU differ: {failures:#?}"
    );
}
