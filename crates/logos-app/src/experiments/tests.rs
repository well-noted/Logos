use super::*;

#[test]
fn settings_file_round_trip_keeps_unknown_keys() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("AA4 Combined.nlogox");
    assert_eq!(
        settings_path(&model),
        dir.path().join("AA4 Combined.experiments.toml")
    );
    std::fs::write(
        settings_path(&model),
        "format = 1\nfuture = \"keep\"\n\n[experiments.\"N3-limit1\"]\nworkers = 4\nbudget = 10\n",
    )
    .unwrap();
    let f = SettingsFile::load(&model);
    let s = f.get("N3-limit1");
    assert_eq!(s.workers, 4);
    assert!(!s.update_plots);
    save_settings(
        &model,
        "N3-limit1",
        &LogosSettings {
            workers: 8,
            update_plots: true,
            outputs: vec!["parquet".into()],
            llm: logos_llm::LlmSettings {
                record: true,
                max_tokens: Some(5000),
                ..Default::default()
            },
            design: logos_experiment::design::Design::default(),
            analysis: logos_capabilities::notebook::AnalysisConfig::default(),
            structural: vec!["update-order".into()],
            skip_ineffective: true,
            ..Default::default()
        },
    )
    .unwrap();
    save_settings(&model, "other", &LogosSettings::default()).unwrap();
    let text = std::fs::read_to_string(settings_path(&model)).unwrap();
    assert!(text.contains("future = \"keep\""), "{text}");
    assert!(text.contains("budget = 10"), "{text}");
    let f = SettingsFile::load(&model);
    assert_eq!(f.get("N3-limit1").workers, 8);
    assert!(f.get("N3-limit1").update_plots);
    assert!(f.get("N3-limit1").llm.record);
    assert_eq!(f.get("N3-limit1").llm.max_tokens, Some(5000));
    // Structural variables and leaving out repeats are kept.
    assert_eq!(f.get("N3-limit1").structural, ["update-order"]);
    assert!(f.get("N3-limit1").skip_ineffective);
    assert!(
        !text.contains(
            "[experiments.other]
structural"
        ),
        "{text}"
    );
    // An experiment without language model settings gets no llm table.
    assert!(!text.contains("[experiments.other.llm]"), "{text}");
    assert_eq!(f.get("other"), LogosSettings::default());
    assert_eq!(f.get("missing"), LogosSettings::default());
}

#[test]
fn folder_names() {
    assert_eq!(folder_name("N3 limit/1"), "N3_limit_1");
    assert_eq!(folder_name(""), "experiment");
}

#[test]
fn lists_aa4_experiments() {
    let text = include_str!("../../../../corpus/own/aa4-combined/AA4-Combined.nlogox");
    let dir = tempfile::tempdir().unwrap();
    let list = list(&dir.path().join("AA4-Combined.nlogox"), text).unwrap();
    assert_eq!(list.len(), 8);
    let n3 = list.iter().find(|e| e.name == "N3-limit1").unwrap();
    assert_eq!(n3.run_count, 60);
}

/// Wolf Sheep Predation as NetLogo 7.0.4 ships it: all seven experiments are listed,
/// although they have pre-experiment and post-run commands and metrics conditions,
/// with the runs BehaviorSpace makes of them.
#[test]
fn lists_experiments_with_pre_experiment_commands() {
    let text = include_str!(
        "../../../../corpus/conformance-models/Sample Models/Biology/Wolf Sheep Predation.nlogox"
    );
    assert!(text.contains("<preExperiment>"));
    let dir = tempfile::tempdir().unwrap();
    let list = list(&dir.path().join("Wolf Sheep Predation.nlogox"), text).unwrap();
    assert_eq!(
        list.len(),
        7,
        "{:?}",
        list.iter().map(|e| &e.name).collect::<Vec<_>>()
    );
    for e in &list {
        let full = find_experiment_full(text, &e.name).unwrap();
        assert_eq!(e.run_count, full.runs().len(), "{}", e.name);
    }
    let features = list
        .iter()
        .find(|e| e.name == "New BehaviorSpace Features")
        .unwrap();
    assert!(features.run_count > 0);
}
const NATIVE_MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[to setup
  clear-all
  create-turtles 3 [ setxy random-xcor random-ycor ]
  reset-ticks
end
to go
  ask turtles [ fd 1 ]
  tick
end]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" minPxcor="-5" maxPxcor="5" minPycor="-5" maxPycor="5" wrappingAllowedX="true" wrappingAllowedY="true"></view>
  </widgets>
  <info></info>
  <experiments>
    <experiment name="count" repetitions="3" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="4">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>count turtles</metric><metric>ticks</metric></metrics>
    </experiment>
  </experiments>
</model>"#;

/// Runs the study to its end and returns its final view.
fn finish(studies: &Arc<Studies>, req: StartRequest) -> StudyView {
    let id = studies.start(req, Arc::new(|_, _| {})).unwrap();
    // Up to five minutes: runs that call a language model start Python, slowly on a
    // busy machine.
    for _ in 0..6000 {
        let v = studies.get(id).unwrap();
        if matches!(v.state.as_str(), "finished" | "stopped" | "failed") {
            return v;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("the study didn't end");
}

fn request(model: &Path, engine: Option<EngineKind>) -> StartRequest {
    StartRequest {
        model: model.to_path_buf(),
        experiment: "count".into(),
        settings: LogosSettings {
            workers: 2,
            ..LogosSettings::default()
        },
        resume: None,
        replay: None,
        out_dir: None,
        config: Some(BridgeConfig::new(
            PathBuf::from("none"),
            "7.0.4",
            PathBuf::from("none.jar"),
        )),
        passphrase: None,
        engine,
        on_netlogo: false,
        parallel: None,
        gpu: None,
        jit: None,
        netlogo_let_quirk: None,
        python: None,
    }
}

/// A project folder inside the repository, where the saved primitive table is found.
fn native_project(code: &str, kind: Option<&str>) -> tempfile::TempDir {
    native_project_with(code, kind, "")
}

/// The same, with more keys in `[engine]`.
fn native_project_with(code: &str, kind: Option<&str>, keys: &str) -> tempfile::TempDir {
    let dir = tempfile::Builder::new()
        .tempdir_in(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"))
        .or_else(|_| tempfile::tempdir_in(Path::new(env!("CARGO_MANIFEST_DIR"))))
        .unwrap();
    std::fs::write(dir.path().join("m.nlogox"), code).unwrap();
    let engine = match (kind, keys) {
        (None, "") => String::new(),
        (kind, keys) => format!(
            "\n[engine]\n{}{keys}",
            kind.map_or(String::new(), |k| format!("kind = \"{k}\"\n"))
        ),
    };
    std::fs::write(
        dir.path().join(PROJECT_FILE),
        format!("[project]\nmodel = \"m.nlogox\"\n{engine}"),
    )
    .unwrap();
    dir
}

/// A swept value the code only uses where another rules it out repeats runs; the
/// experiment list says so and counts the runs without them when they are left out, and a
/// run leaves them out and records it.
#[test]
fn runs_that_only_repeat_others_are_found_and_can_be_left_out() {
    let code = NATIVE_MODEL
        .replace(
            "to setup\n  clear-all",
            "globals [ crowding-limit boost ]\nto setup\n  clear-all",
        )
        .replace(
            "  ask turtles [ fd 1 ]",
            "  if crowding-limit > 1 [ ask turtles [ fd boost ] ]",
        )
        .replace(
            "<metrics><metric>count turtles</metric><metric>ticks</metric></metrics>",
            "<metrics><metric>count turtles</metric><metric>ticks</metric></metrics>\
                 <constants><enumeratedValueSet variable=\"crowding-limit\"><value value=\"1\"></value><value value=\"2\"></value></enumeratedValueSet>\
                 <enumeratedValueSet variable=\"boost\"><value value=\"1\"></value><value value=\"2\"></value><value value=\"3\"></value></enumeratedValueSet></constants>",
        );
    let dir = native_project(&code, Some("native"));
    let model = dir.path().join("m.nlogox");
    let views = list(&model, &code).unwrap();
    let f = &views[0].ineffective;
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0].variable, "boost");
    // 2 × 3 combinations, 3 repetitions; boost 2 and 3 at crowding-limit 1 repeat.
    assert_eq!(f[0].repeats.len(), 2 * 3);
    assert_eq!(views[0].run_count, 18);
    let mut settings = LogosSettings {
        skip_ineffective: true,
        ..LogosSettings::default()
    };
    save_settings(&model, "count", &settings).unwrap();
    assert_eq!(list(&model, &code).unwrap()[0].run_count, 12);
    settings.workers = 2;
    let studies = Arc::new(Studies::default());
    let mut req = request(&model, None);
    req.settings = settings;
    let v = finish(&studies, req);
    assert_eq!(v.state, "finished", "{:?}", v.error);
    assert_eq!((v.total, v.done), (12, 12));
    let record: Json = serde_json::from_str(
        &std::fs::read_to_string(v.out_dir.join(logos_experiment::effects::RECORD_FILE)).unwrap(),
    )
    .unwrap();
    assert_eq!(record["leftOut"], true);
    assert_eq!(record["runCount"], 18);
    assert_eq!(record["findings"][0]["variable"], "boost");
}

/// The run page reads the first rows, and each run's last row from all of them.
#[test]
fn results_give_each_runs_last_row_beyond_the_rows_shown() {
    let studies = Arc::new(Studies::default());
    let dir = native_project(NATIVE_MODEL, Some("native"));
    let v = finish(&studies, request(&dir.path().join("m.nlogox"), None));
    assert_eq!(v.state, "finished", "{:?}", v.error);
    let r = read_results(&v.out_dir, 1).unwrap();
    assert_eq!(r["rows"].as_array().unwrap().len(), 1);
    assert_eq!(r["totalRows"], 3);
    let finals = r["finals"].as_array().unwrap();
    let runs: Vec<i64> = finals
        .iter()
        .map(|f| f[0].as_f64().unwrap() as i64)
        .collect();
    assert_eq!(runs, [1, 2, 3]);
    assert!(finals.iter().all(|f| f[1] == 4.0), "{finals:?}");
    // The chart gets every run's rows, here all of them.
    assert_eq!(r["chartRows"].as_array().unwrap().len(), 3);
    assert!(r["chartPerRun"].is_null());
}

#[test]
fn a_runs_rows_are_thinned_evenly_from_first_to_last() {
    assert_eq!(thin(5, 10).collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
    assert_eq!(thin(121, 5).collect::<Vec<_>>(), [0, 30, 60, 90, 120]);
    assert_eq!(thin(10, 4).collect::<Vec<_>>(), [0, 3, 6, 9]);
    assert_eq!(thin(1, 30).collect::<Vec<_>>(), [0]);
    assert_eq!(thin(0, 30).count(), 0);
}

#[test]
fn an_experiment_runs_on_the_native_engine_from_the_project_or_the_setting() {
    let studies = Arc::new(Studies::default());
    // The project asks; the setting alone also does.
    for (kind, setting) in [(Some("native"), None), (None, Some(EngineKind::Native))] {
        let dir = native_project(NATIVE_MODEL, kind);
        let v = finish(&studies, request(&dir.path().join("m.nlogox"), setting));
        assert_eq!(v.state, "finished", "{:?} {:?}", v.error, v.engine_note);
        assert_eq!(v.engine, "native");
        // The results name the engine, and no NetLogo workspace started (the bridge
        // configuration here points at nothing).
        let meta = logos_experiment::results::ResultsDir::open(&v.out_dir)
            .unwrap()
            .meta;
        let p = meta.provenance.expect("provenance is recorded");
        assert_eq!(p.engine.as_deref(), Some("native"));
        assert_eq!(p.tool.as_deref(), Some("NetLogo"));
        assert_eq!(p.tool_version.as_deref(), Some("7.0.4"));
        assert_eq!(p.bridge_version, "native");
        assert_eq!((v.total, v.done, v.failed), (3, 3, 0));
        let table = std::fs::read_to_string(v.out_dir.join("table.csv")).unwrap();
        assert!(table.contains("\"[run number]\",\"[step]\",\"count turtles\",\"ticks\""));
        assert!(table.contains("\"3\",\"4\",\"3\",\"4\""), "{table}");
        assert!(v.parquet.is_some());
    }
}

#[test]
fn an_engine_kind_logos_does_not_know_stops_the_run_with_a_message() {
    let studies = Arc::new(Studies::default());
    let dir = native_project(NATIVE_MODEL, Some("gpu"));
    let v = finish(&studies, request(&dir.path().join("m.nlogox"), None));
    assert_eq!(v.state, "failed");
    let msg = v.error.unwrap_or_default();
    assert!(
        msg.contains("\"gpu\"") && msg.contains("doesn't know"),
        "{msg}"
    );
}

#[test]
fn the_projects_engine_replaces_the_setting_and_a_missing_primitive_says_why() {
    let studies = Arc::new(Studies::default());
    // The project says NetLogo, the setting native: the project wins, so a NetLogo run is
    // tried (and fails here, where there is no bridge).
    let dir = native_project(NATIVE_MODEL, Some("netlogo"));
    let v = finish(
        &studies,
        request(&dir.path().join("m.nlogox"), Some(EngineKind::Native)),
    );
    assert_eq!(v.engine, "netlogo");
    assert_eq!(v.state, "failed");
    assert!(v.engine_note.is_none());
    // A model the native engine can't run falls back to NetLogo and the view says why.
    let linked = NATIVE_MODEL.replace(
        "to go\n",
        "to add-client\n  __hubnet-create-client\nend\nto go\n",
    );
    let dir = native_project(&linked, Some("native"));
    let v = finish(&studies, request(&dir.path().join("m.nlogox"), None));
    assert_eq!(v.engine, "netlogo");
    let note = v.engine_note.unwrap_or_default();
    assert!(note.contains("__hubnet-create-client"), "{note}");
}

/// an experiment on the native engine whose run reaches a primitive the engine lacks
/// stops, and the run page offers NetLogo; asked to, the experiment runs on NetLogo.
#[test]
fn a_native_run_that_stops_where_netlogo_would_not_offers_netlogo() {
    let studies = Arc::new(Studies::default());
    // `run` compiles its text when it runs, so the model looks Supported.
    let late = NATIVE_MODEL.replace(
        "  tick\n",
        "  if ticks = 1 [ run \"__hubnet-create-client\" ]\n  tick\n",
    );
    let dir = native_project(&late, Some("native"));
    let model = dir.path().join("m.nlogox");
    let v = finish(&studies, request(&model, None));
    assert_eq!(v.engine, "native");
    assert_eq!(v.state, "failed");
    let error = v.error.unwrap_or_default();
    assert!(
        error.starts_with("The native engine stopped at run ")
            && error.contains("__HUBNET-CREATE-CLIENT is not supported by the native engine"),
        "{error}"
    );
    let offer = v.netlogo_offer.expect("the offer");
    assert!(offer.reason.contains("__HUBNET-CREATE-CLIENT"), "{offer:?}");
    // The request's bridge configuration stands for NetLogo found.
    assert!(offer.netlogo);
    // Without it, the offer says NetLogo is needed.
    // Each run gets a folder of its own: the default one is named to the second.
    let mut without = request(&model, None);
    without.config = None;
    without.out_dir = Some(dir.path().join("results").join("without"));
    let v = finish(&studies, without);
    assert!(!v.netlogo_offer.expect("the offer").netlogo);
    // Asked to run on NetLogo, it does, whatever the project says (and fails here, where
    // there is no bridge).
    let mut again = request(&model, Some(EngineKind::Native));
    again.on_netlogo = true;
    again.out_dir = Some(dir.path().join("results").join("again"));
    let v = finish(&studies, again);
    assert_eq!(v.engine, "netlogo");
    assert!(v.netlogo_offer.is_none() && v.engine_note.is_none());
}

/// Parallel mode and the GPU: the project's `[engine]` keys replace the settings,
/// the run's log says how each ran, the exact mode gives the same table as no parallel
/// mode, and the fast mode is recorded in the results' engine version.
#[test]
fn parallel_mode_and_the_gpu_come_from_the_project_or_the_setting() {
    let studies = Arc::new(Studies::default());
    let table = |v: &StudyView| std::fs::read_to_string(v.out_dir.join("table.csv")).unwrap();
    // Rows in run order: two workers write them as their runs finish.
    let rows = |t: String| {
        let mut rows: Vec<String> = t.lines().skip(6).map(str::to_owned).collect();
        rows.sort();
        rows
    };
    let dir = native_project(NATIVE_MODEL, Some("native"));
    let plain = finish(&studies, request(&dir.path().join("m.nlogox"), None));
    assert_eq!(plain.state, "finished", "{:?}", plain.error);
    assert_eq!(plain.engine, "native");
    // Machine code says it is on, where it is on by default; nothing else is said.
    let said = |v: &StudyView| -> Vec<String> {
        let other = |l: &&String| !l.starts_with("Machine code");
        v.engine_log.iter().filter(other).cloned().collect()
    };
    assert!(said(&plain).is_empty(), "{:?}", plain.engine_log);
    // The setting asks for the exact mode and the GPU. (Another folder, as two studies
    // started in one second would get the same results folder.)
    let dir = native_project(NATIVE_MODEL, Some("native"));
    let mut req = request(&dir.path().join("m.nlogox"), None);
    req.parallel = Some(ParallelSetting::Exact);
    req.gpu = Some(true);
    let exact = finish(&studies, req);
    assert_eq!(exact.state, "finished", "{:?}", exact.error);
    let log = exact.engine_log.join("\n");
    assert!(log.contains("Parallel mode (exact)"), "{log}");
    assert!(log.contains("Parallel mode: "), "{log}");
    assert!(log.contains("GPU diffusion"), "{log}");
    assert_eq!(rows(table(&exact)), rows(table(&plain)));
    // The project's keys replace the settings: fast, and no GPU.
    let dir = native_project_with(
        NATIVE_MODEL,
        Some("native"),
        "parallel = \"fast\"\ngpu = false\n",
    );
    let mut req = request(&dir.path().join("m.nlogox"), None);
    req.parallel = Some(ParallelSetting::Exact);
    req.gpu = Some(true);
    let fast = finish(&studies, req);
    assert_eq!(fast.state, "finished", "{:?}", fast.error);
    let log = fast.engine_log.join("\n");
    assert!(log.contains("Parallel mode (fast)"), "{log}");
    assert!(!log.contains("GPU diffusion"), "{log}");
    let meta = std::fs::read_to_string(
        fast.out_dir
            .join(logos_experiment::results::EXPERIMENT_FILE),
    )
    .unwrap();
    assert!(meta.contains("-parallel-fast"), "{meta}");
}

// --- language model calls, as `crates/logos-cli/tests/gabm.rs` runs them

/// The key the bridge sends; it must reach the stand-in and no file of the results.
const LLM_KEY: &str = "sk-standin-app-0123456789-secret";

/// Herders, fishers and elders that ask a language model through the Logos LLM bridge,
/// as in `logos-cli`'s GABM tests.
const GABM_CODE: &str = r#"extensions [ py ]
__includes [ "logos-llm.nls" ]

breed [ herders herder ]
breed [ fishers fisher ]
breed [ elders elder ]
herders-own [ choice ]
fishers-own [ catch ]
elders-own [ said ]
patches-own [ grass ]
globals [ grazed ]

to setup
  clear-all
  llm-setup
  ask patches [ set grass 5 ]
  create-herders 2 [ setxy random-xcor random-ycor set choice "nothing" ]
  create-fishers 1 [ setxy random-xcor random-ycor set catch 0 ]
  create-elders 1 [ set said "" ]
  set grazed 0
  reset-ticks
end

to go
  ask herders [
    set choice llm-turn
    if choice = "graze" [ ask patch-here [ set grass grass - 1 ] set grazed grazed + 1 ]
    if choice = "move" [ rt random 360 fd 1 ]
  ]
  ask fishers [ set catch catch + llm-number "How many fish do you take today?" 0 5 ]
  ask elders [ set said llm-ask (word "The village grazed " grazed " times. What do you say?") ]
  llm-deliver
  tick
end"#;

fn gabm_model() -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{GABM_CODE}]]></code>
  <widgets>
    <view x="0" wrappingAllowedX="true" y="0" frameRate="30.0" minPycor="-4" height="100" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="true" width="100" tickCounterLabel="ticks" maxPycor="4" updateMode="1" maxPxcor="4" minPxcor="-4"></view>
  </widgets>
  <info></info>
  <experiments>
    <experiment name="commons" repetitions="3" sequentialRunOrder="true" runMetricsEveryStep="true" timeLimit="3">
      <setup>setup</setup>
      <go>go</go>
      <metrics>
        <metric>sum [grass] of patches</metric>
        <metric>grazed</metric>
        <metric>sum [catch] of fishers</metric>
        <metric>sum [length said] of elders</metric>
        <metric>[xcor] of herder 0</metric>
      </metrics>
    </experiment>
  </experiments>
</model>"#
    )
}

/// The bridge's settings: herders on Anthropic's API with memory, fishers on an
/// OpenAI-compatible server, elders on Ollama, all at the stand-in.
fn gabm_settings(url: &str) -> String {
    format!(
        r#"format = 1

[provider]
kind = "anthropic"
model = "stand-in-sonnet"
address = "{url}"
key = "LOGOS_APP_STANDIN_KEY"
max_tokens = 60

[agents.herders]
system = "You are a herder sharing a pasture."
prompt = "The grass here is [grass]. Last time you chose [choice]."
memory = 1
response = "choice"
options = ["graze", "rest", "move"]
on_failure = "retry"
retries = 1

[agents.fishers]
response = "number"
range = [0, 5]
on_failure = "default"
default = 1

[agents.fishers.provider]
kind = "openai"
model = "stand-in-vllm"
address = "{url}/v1"
key = "LOGOS_APP_STANDIN_KEY"

[agents.elders]
response = "text"

[agents.elders.provider]
kind = "ollama"
model = "stand-in-gemma"
address = "{url}"
"#
    )
}

/// The GABM project, inside the repository (where the saved primitive table is found),
/// on the native engine.
fn gabm_project(url: &str) -> tempfile::TempDir {
    let dir = native_project(&gabm_model(), Some("native"));
    let d = dir.path();
    std::fs::remove_file(d.join("m.nlogox")).unwrap();
    std::fs::write(d.join("commons.nlogox"), gabm_model()).unwrap();
    std::fs::write(d.join("logos-llm.toml"), gabm_settings(url)).unwrap();
    let bridge = Path::new(env!("CARGO_MANIFEST_DIR")).join("../logos-llm/bridge");
    for f in ["logos-llm.nls", "logos_llm.py"] {
        std::fs::copy(bridge.join(f), d.join(f)).unwrap();
    }
    std::fs::write(
        d.join(PROJECT_FILE),
        "[project]\nmodel = \"commons.nlogox\"\n\n[engine]\nkind = \"native\"\n\n\
             [[files]]\npath = \"logos-llm.nls\"\nrole = \"code\"\n\n\
             [[files]]\npath = \"logos_llm.py\"\nrole = \"code\"\n\n\
             [[files]]\npath = \"logos-llm.toml\"\nrole = \"config\"\n",
    )
    .unwrap();
    dir
}

/// Python 3 for the model's `py` (`LOGOS_TEST_PYTHON`, else `python` on the path), or
/// `None`: the test then says so and checks nothing. The key is set for the bridge too,
/// in the environment, as a secret the credential store doesn't hold is found.
///
/// Where the system has no keychain, the app opens the encrypted secrets file with the
/// passphrase the user typed (`gabm_request` gives one). The file is pointed at one that
/// doesn't exist, so the store starts empty and a user's own secrets file is never read.
fn gabm_python() -> Option<String> {
    let secrets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/no-secrets.enc");
    // SAFETY: the variables are set to the same values each time, and no other test
    // depends on them.
    unsafe {
        std::env::set_var("LOGOS_APP_STANDIN_KEY", LLM_KEY);
        std::env::set_var("LOGOS_SECRETS_FILE", secrets);
    }
    if let Some(p) = std::env::var_os("LOGOS_TEST_PYTHON") {
        return Some(p.to_string_lossy().into_owned());
    }
    let ok = std::process::Command::new("python")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("no Python 3 for the model's py extension: nothing checked");
    }
    ok.then(|| "python".to_owned())
}

fn gabm_request(dir: &Path, python: &str, llm: logos_llm::LlmSettings) -> StartRequest {
    let mut req = request(&dir.join("commons.nlogox"), None);
    req.experiment = "commons".into();
    req.settings.llm = llm;
    req.python = Some(python.to_owned());
    req.passphrase = Some("stand-in".into());
    req
}

fn llm_calls(folder: &Path, run: u64) -> Vec<Json> {
    std::fs::read_to_string(folder.join(format!("llm/run-{run:06}.jsonl")))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn run_file(folder: &Path, run: u64) -> Json {
    let text = std::fs::read_to_string(folder.join(format!("runs/{run:06}.json"))).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(files_in(&p));
        } else {
            out.push(p);
        }
    }
    out
}

/// The app records an experiment's language model calls on the native engine, each
/// worker's Python through its own proxy, as `logos run --record-llm` does: the same
/// calls in the same files, no key in any of them; a replay with the provider gone gives
/// the same measurements.
#[test]
fn a_native_experiment_records_and_replays_its_language_model_calls() {
    let Some(python) = gabm_python() else { return };
    let stand_in = logos_llm::standin::StandIn::start(7).unwrap();
    let dir = gabm_project(&stand_in.url());
    let studies = Arc::new(Studies::default());
    let record = logos_llm::LlmSettings {
        record: true,
        ..Default::default()
    };
    let v = finish(&studies, gabm_request(dir.path(), &python, record));
    assert_eq!(v.state, "finished", "{:?} {:?}", v.error, v.engine_log);
    // On the native engine, which the run page names, with no reason to fall back.
    assert_eq!(v.engine, "native", "{:?}", v.engine_note);
    assert_eq!(v.engine_note, None);
    assert_eq!(v.llm.as_deref(), Some("record"));
    let recorded = v.out_dir.clone();

    let mut total = 0;
    for run in 1..=3u64 {
        // A run that stopped on a runtime error made fewer calls: say why before counting
        // (the model's Python missing a deadline on a loaded machine, a call the stand-in
        // couldn't answer), so a failure names its cause instead of only a short count.
        let rec = run_file(&recorded, run);
        assert_eq!(
            rec["result"]["errors"],
            json!([]),
            "run {run} had runtime errors: {}\nengine log: {:?}",
            rec["result"]["errors"],
            v.engine_log
        );
        let c = llm_calls(&recorded, run);
        // Per step: two herders, one fisher, one elder.
        assert_eq!(c.len(), 12, "run {run}: {c:?}\nrun record: {rec}");
        total += c.len();
        for (i, call) in c.iter().enumerate() {
            assert_eq!(call["run"], run);
            assert_eq!(call["seq"], i as u64 + 1);
            assert_eq!(call["status"], 200, "{call}");
            assert!(call["tokens"]["input"].as_u64().unwrap() > 0, "{call}");
            assert!(call["text"].is_string(), "{call}");
        }
        let providers: Vec<&str> = c.iter().map(|x| x["provider"].as_str().unwrap()).collect();
        for p in ["anthropic", "openai", "ollama"] {
            assert!(providers.contains(&p), "{providers:?}");
        }
        let herder = c.iter().find(|x| x["provider"] == "anthropic").unwrap();
        assert_eq!(herder["model"], "stand-in-sonnet");
        assert!(
            herder["agent"].as_str().unwrap().starts_with("herders "),
            "{herder}"
        );
        assert_eq!(c.last().unwrap()["step"], "2");
        assert!(rec["record"]["seed"].is_i64(), "{rec}");
        assert_eq!(rec["record"]["llm"]["mode"], "record");
        assert_eq!(rec["record"]["llm"]["calls"], 12);
    }
    assert_eq!(stand_in.calls(), total);
    // The key reached the stand-in and is in no file of the results.
    assert!(
        stand_in
            .received()
            .iter()
            .filter(|r| r.path.ends_with("/v1/messages"))
            .all(|r| r
                .headers
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case("x-api-key") && v == LLM_KEY))
    );
    for f in files_in(&recorded) {
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        assert!(!text.contains(LLM_KEY), "{} holds the key", f.display());
    }

    // Replay with the stand-in stopped: no network, same seeds, same measurements.
    stand_in.stop();
    let answered = stand_in.calls();
    let mut req = gabm_request(dir.path(), &python, logos_llm::LlmSettings::default());
    req.replay = Some(recorded.clone());
    let r = finish(&studies, req);
    assert_eq!(r.state, "finished", "{:?} {:?}", r.error, r.engine_log);
    assert_eq!(r.engine, "native");
    assert_eq!(r.llm.as_deref(), Some("replay"));
    assert_eq!(r.replay_result.as_deref(), Some("identical"));
    assert_eq!(stand_in.calls(), answered);
    for run in 1..=3u64 {
        let a = run_file(&recorded, run);
        let b = run_file(&r.out_dir, run);
        assert_eq!(a["record"]["seed"], b["record"]["seed"]);
        assert_eq!(a["result"]["measurements"], b["result"]["measurements"]);
        assert_eq!(b["record"]["llm"]["mode"], "replay");
        assert!(
            llm_calls(&r.out_dir, run)
                .iter()
                .all(|c| c["replayed"] == true)
        );
    }
}

/// A token budget on the native engine stops starting runs once it is used up, as
/// `logos run --budget-tokens` does.
#[test]
fn a_native_experiment_stops_starting_runs_at_its_token_budget() {
    let Some(python) = gabm_python() else { return };
    let stand_in = logos_llm::standin::StandIn::start(11).unwrap();
    let dir = gabm_project(&stand_in.url());
    let studies = Arc::new(Studies::default());
    let mut req = gabm_request(
        dir.path(),
        &python,
        logos_llm::LlmSettings {
            max_tokens: Some(100),
            ..Default::default()
        },
    );
    req.settings.workers = 1;
    let v = finish(&studies, req);
    // A study that fails before it starts still names the default engine: its error says why.
    assert_ne!(v.state, "failed", "{:?} {:?}", v.error, v.engine_log);
    assert_eq!(v.engine, "native", "{:?}", v.engine_note);
    let skipped: Json =
        serde_json::from_str(&std::fs::read_to_string(v.out_dir.join("skipped.json")).unwrap())
            .unwrap();
    assert_eq!(skipped["runs"], json!([2, 3]));
    assert!(v.out_dir.join("runs/000001.json").is_file());
    assert!(!v.out_dir.join("runs/000002.json").exists());
}

/// The key in the model's own configuration file for NetLogo's LLM extension: it must
/// reach the stand-in and nothing Logos writes.
#[cfg(feature = "llm-and-publishing")]
const EXTENSION_KEY: &str = "sk-standin-app-extension-0123456789-secret";

/// Turtles that ask through NetLogo's LLM extension, as in `logos-cli`'s
/// `llm_extension.rs`.
#[cfg(feature = "llm-and-publishing")]
fn extension_model() -> String {
    let code = r#"extensions [ llm ]
turtles-own [ mood ]
globals [ said ]

to setup
  clear-all
  llm:load-config "config.txt"
  create-turtles 3
  set said 0
  reset-ticks
end

to go
  ask turtles [ set mood llm:chat (word "Turtle " who " at tick " ticks ": how are you?") ]
  let replies llm:chat-all turtles [ -> (word "Batch " who " at " ticks) ]
  set said said + sum map [ r -> length item 1 r ] replies
  tick
end"#;
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}]]></code>
  <widgets>
    <view x="0" wrappingAllowedX="true" y="0" frameRate="30.0" minPycor="-4" height="100" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="true" width="100" tickCounterLabel="ticks" maxPycor="4" updateMode="1" maxPxcor="4" minPxcor="-4"></view>
  </widgets>
  <info></info>
  <experiments>
    <experiment name="agents" repetitions="2" sequentialRunOrder="true" runMetricsEveryStep="true" timeLimit="2">
      <setup>setup</setup>
      <go>go</go>
      <metrics>
        <metric>said</metric>
        <metric>sum [length mood] of turtles</metric>
      </metrics>
    </experiment>
  </experiments>
</model>"#
    )
}

/// Whether NetLogo 7.0.4 has the LLM extension: in the user's extensions folder, where
/// NetLogo's Extensions Manager installs it, or in NetLogo's own.
#[cfg(feature = "llm-and-publishing")]
fn llm_extension_installed(home: &Path) -> bool {
    let user = std::env::var_os("APPDATA")
        .map(|a| PathBuf::from(a).join("NetLogo/7.0/extensions/llm"))
        .or_else(|| {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".netlogo/7.0/extensions/llm"))
        });
    user.is_some_and(|d| d.is_dir()) || home.join("extensions/llm").is_dir()
}

/// In a `llm-and-publishing` build the app records NetLogo's LLM extension on NetLogo as
/// `logos run --record-llm` does: each worker's calls through its own proxy by
/// overlays of the model's configuration file, the model file unchanged, no key in any
/// file; a replay with the provider gone gives the recorded measurements.
#[cfg(feature = "llm-and-publishing")]
#[test]
#[ignore = "needs NetLogo 7.0.4 with the LLM extension 1.1.0 and the bridge jar (LOGOS_BRIDGE_JAR)"]
fn netlogo_records_the_llm_extension_from_the_app() {
    let installs = crate::netlogo::engine::find_installs(None);
    let Some(install) = crate::netlogo::engine::choose(&installs) else {
        eprintln!("NetLogo 7.0.4 wasn't found: nothing checked");
        return;
    };
    let Some(jar) = crate::netlogo::engine::bridge_jar().filter(|j| j.is_file()) else {
        eprintln!("the bridge jar wasn't found: nothing checked");
        return;
    };
    if !llm_extension_installed(&install.path) {
        eprintln!("NetLogo's LLM extension isn't installed: nothing checked");
        return;
    }
    let config = crate::netlogo::engine::run_config(&install.path, &install.version, jar, 0);
    let stand_in = logos_llm::standin::StandIn::start(29).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    std::fs::write(d.join("agents.nlogox"), extension_model()).unwrap();
    std::fs::write(
        d.join("config.txt"),
        format!(
            "provider=openai\nmodel=gpt-4o-mini\nopenai_api_key={EXTENSION_KEY}\nopenai_base_url={}/v1\n",
            stand_in.url()
        ),
    )
    .unwrap();
    std::fs::write(
        d.join(PROJECT_FILE),
        "[project]\nmodel = \"agents.nlogox\"\n\n[[files]]\npath = \"config.txt\"\nrole = \"config\"\n",
    )
    .unwrap();
    let model_before = std::fs::read_to_string(d.join("agents.nlogox")).unwrap();
    let keyless = |folder: &Path| {
        for f in files_in(folder) {
            let bytes = std::fs::read(&f).unwrap();
            assert!(
                !String::from_utf8_lossy(&bytes).contains(EXTENSION_KEY),
                "{} holds the key",
                f.display()
            );
        }
    };
    let measurements =
        |folder: &Path, run: u64| run_file(folder, run)["result"]["measurements"].clone();
    let studies = Arc::new(Studies::default());
    let mut req = request(&d.join("agents.nlogox"), Some(EngineKind::NetLogo));
    req.experiment = "agents".into();
    req.config = Some(config.clone());
    req.settings.llm.record = true;
    let v = finish(&studies, req);
    assert_eq!(v.state, "finished", "{:?} {:?}", v.error, v.engine_log);
    assert_eq!(v.engine, "netlogo");
    assert_eq!(v.llm.as_deref(), Some("record"));
    let recorded = v.out_dir.clone();
    // 2 runs of 2 ticks, 3 turtles asking and a batch of 3: 24 calls, all through the proxy.
    let calls: usize = files_in(&recorded.join("llm"))
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .map(|p| std::fs::read_to_string(p).unwrap().lines().count())
        .sum();
    assert_eq!(calls, 24, "{:?}", v.engine_log);
    assert_eq!(stand_in.calls(), 24);
    assert!(recorded.join("llm/netlogo/worker-0").is_dir());
    keyless(&recorded);
    assert_eq!(
        std::fs::read_to_string(d.join("agents.nlogox")).unwrap(),
        model_before
    );

    // The provider gone: the replay gives the recorded measurements.
    stand_in.stop();
    let mut req = request(&d.join("agents.nlogox"), Some(EngineKind::NetLogo));
    req.experiment = "agents".into();
    req.config = Some(config);
    req.replay = Some(recorded.clone());
    let r = finish(&studies, req);
    assert_eq!(r.state, "finished", "{:?} {:?}", r.error, r.engine_log);
    assert_eq!(r.replay_result.as_deref(), Some("identical"));
    assert_eq!(stand_in.calls(), 24);
    for run in 1..=2 {
        assert_eq!(measurements(&recorded, run), measurements(&r.out_dir, run));
    }
    keyless(&r.out_dir);
}
