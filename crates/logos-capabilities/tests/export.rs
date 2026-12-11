//! Export to NetLogo's files, and a model given continuous time running on the native engine's
//! queue.

use std::path::Path;
use std::sync::Arc;

use logos_capabilities::export::{
    export_nlogox, targets, with_continuous_time, write_export, write_time_file,
};
use logos_engine_native::prims::time::{SHIM, SHIM_FILE};
use logos_engine_native::{Interface, Model, Topology};
use logos_protocol::{NlValue, PrimitivesResult};
use logos_syntax::Language;

fn model_text(code: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n"
    )
}

fn read(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok()
}

#[test]
fn a_model_with_continuous_time_is_written_with_its_file() {
    let dir = tempfile::tempdir().unwrap();
    let code = with_continuous_time("to go\n  tick\nend\n");
    let model = dir.path().join("m.nlogox");
    std::fs::write(&model, model_text(&code)).unwrap();
    write_time_file(dir.path()).unwrap();

    let exported = export_nlogox(&model, &read).unwrap();
    assert_eq!(exported.files.len(), 1);
    assert_eq!(exported.report.translated_features.len(), 1);

    let out = dir.path().join("out").join("m-netlogo.nlogox");
    let written = write_export(&exported, &out, false).unwrap();
    assert_eq!(
        written,
        [out.clone(), dir.path().join("out").join(SHIM_FILE)]
    );
    assert!(
        std::fs::read_to_string(&out)
            .unwrap()
            .contains("__includes [ \"logos-time.nls\" ]")
    );
    assert_eq!(read(&dir.path().join("out").join(SHIM_FILE)).unwrap(), SHIM);

    // The same export again changes nothing; other content is not replaced without asking.
    assert!(write_export(&exported, &out, false).is_ok());
    std::fs::write(dir.path().join("out").join(SHIM_FILE), "; mine\n").unwrap();
    let t = targets(&exported, &out).unwrap();
    assert!(!t[0].conflict && t[1].conflict);
    assert!(write_export(&exported, &out, false).is_err());
    assert_eq!(
        read(&dir.path().join("out").join(SHIM_FILE)).unwrap(),
        "; mine\n"
    );
    write_export(&exported, &out, true).unwrap();
    assert_eq!(read(&dir.path().join("out").join(SHIM_FILE)).unwrap(), SHIM);
}

#[test]
fn the_time_file_is_written_once_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    assert!(write_time_file(dir.path()).unwrap());
    std::fs::write(dir.path().join(SHIM_FILE), "; edited\n").unwrap();
    assert!(!write_time_file(dir.path()).unwrap());
    assert_eq!(read(&dir.path().join(SHIM_FILE)).unwrap(), "; edited\n");
}

/// NetLogo 7.0.4's primitive table as the recorder saved it, or Logos's own where it isn't (it
/// is never published).
fn language() -> Arc<Language> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/reference/conformance/primitives.json");
    let table: PrimitivesResult = match read(&path) {
        Some(text) => {
            let file: serde_json::Value = serde_json::from_str(&text).unwrap();
            serde_json::from_value(file["primitives"].clone()).unwrap()
        }
        None => logos_syntax::builtin::table(),
    };
    Arc::new(Language::from_table(&table).unwrap())
}

/// A model given continuous time the way Model > Add continuous time does (the include added to
/// code that had none, the file as Logos writes it) runs on the engine's queue and gives the
/// order `tests/time.rs` records from NetLogo 7.0.4.
#[test]
fn a_model_given_continuous_time_runs_on_the_queue() {
    let program = "globals [ trace ]\n\
        to note [x] set trace lput (word ticks \" \" x) trace end\n\
        to setup\n\
        \x20 clear-all\n  random-seed 1\n  set trace []\n  reset-ticks\n  crt 3\n\
        \x20 schedule-at 2 [ [] -> note \"observer at 2\" ]\n\
        \x20 ask turtle 2 [ schedule-at 1 [ [] -> note \"turtle 2 at 1\" ] ]\n\
        \x20 ask turtle 0 [ schedule-at 1 [ [] -> note \"turtle 0 at 1\" ] ]\n\
        \x20 ask patch 0 0 [ schedule-at 1 [ [] -> note \"patch 0 0 at 1\" ] ]\n\
        \x20 ask patch -1 1 [ schedule-at 1 [ [] -> note \"patch -1 1 at 1\" ] ]\n\
        \x20 schedule-at 1 [ [] -> note \"observer at 1\" ]\n\
        \x20 schedule-at-priority 1 -1 [ [] -> note \"observer at 1, priority -1\" ]\n\
        \x20 schedule-at 0.5 [ [] -> note \"observer at 0.5\" ]\n\
        end\n";
    let code = with_continuous_time(program);
    let trace = std::thread::Builder::new()
        .stack_size(512 << 20)
        .spawn(move || {
            let mut model = Model::new(
                language(),
                &[&code, SHIM],
                &Interface::default(),
                Topology::new((-2, 2), (-2, 2), true, true).unwrap(),
                0,
            )
            .unwrap();
            assert!(model.unsupported().is_empty(), "{:?}", model.unsupported());
            model.run("setup").unwrap();
            model.run("run-until 10").unwrap();
            let trace = model.report("trace").unwrap();
            model.world().to_protocol(&trace)
        })
        .unwrap()
        .join()
        .unwrap();
    let NlValue::List(items) = trace else {
        panic!("the trace is not a list: {trace:?}");
    };
    let labels: Vec<String> = items
        .iter()
        .map(|i| match i {
            NlValue::String(s) => s.clone(),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        labels,
        [
            "0.5 observer at 0.5",
            "1 observer at 1, priority -1",
            "1 observer at 1",
            "1 turtle 0 at 1",
            "1 turtle 2 at 1",
            "1 patch -1 1 at 1",
            "1 patch 0 0 at 1",
            "2 observer at 2",
        ]
    );
}
