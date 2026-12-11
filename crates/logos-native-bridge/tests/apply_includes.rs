//! Apply (`workspace.recompile`) after the model's include files or its widgets changed, as
//! the Agent behavior panel changes them: every compile reads the include files as they are
//! now, and the interface's globals keep their values, as in NetLogo.

use std::path::{Path, PathBuf};

use logos_bridge_client::protocol::{NlValue, WorkspaceId};
use logos_bridge_client::{Bridge, ClientError};

/// A model file with this code, two sliders and a switch, in widget order that isn't
/// alphabetical (as when a panel adds widgets after the model's own).
fn model(code: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-5" height="439" showTickCounter="true" patchSize="4.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="5" updateMode="1" maxPxcor="5" minPxcor="-5"></view>
    <slider x="10" step="1.0" y="15" max="99.0" width="250" display="zeta" height="50" min="0.0" direction="Horizontal" default="10.0" variable="zeta"></slider>
    <slider x="10" step="0.01" y="75" max="1.0" width="250" display="alpha" height="50" min="0.0" direction="Horizontal" default="0.1" variable="alpha"></slider>
    <switch x="10" y="135" height="40" on="true" variable="beta?" width="119" display="beta?"></switch>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

/// A fresh folder for one test's model and include files.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "logos-apply-includes-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn open(bridge: &Bridge, dir: &Path, code: &str) -> WorkspaceId {
    let path = dir.join("model.nlogox");
    std::fs::write(&path, model(code)).unwrap();
    let open = bridge.open(&path).expect("open");
    assert!(open.compiled, "{:?}", open.errors);
    open.workspace
}

/// The widgets' globals as the app sends them: lower case and sorted, not in widget order.
fn globals(extra: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = ["zeta", "alpha", "beta?"]
        .iter()
        .chain(extra)
        .map(|s| s.to_string())
        .collect();
    v.sort();
    v
}

fn values(bridge: &Bridge, ws: WorkspaceId, reporters: &[&str]) -> Vec<NlValue> {
    bridge
        .observe(ws, reporters)
        .unwrap()
        .values
        .into_iter()
        .map(|v| v.unwrap_or_else(|e| panic!("{}", e.message)))
        .collect()
}

fn number(v: &NlValue) -> f64 {
    match v {
        NlValue::Number(n) => *n,
        other => panic!("not a number: {other:?}"),
    }
}

fn compile_message(e: ClientError) -> String {
    match e {
        ClientError::Rpc(e) => e.message,
        other => panic!("not an error response: {other}"),
    }
}

#[test]
fn every_apply_reads_the_include_files_as_they_are_now() {
    let bridge = logos_native_bridge::start().unwrap();
    let dir = folder("files");
    let ws = open(&bridge, &dir, "globals [ g ]\nto setup set g 0 end");
    let g = globals(&[]);
    // An include file written after the model opened, and the code that names it.
    std::fs::write(dir.join("behavior.nls"), "to init-behavior set g 1 end\n").unwrap();
    let with_include =
        "__includes [ \"behavior.nls\" ]\nglobals [ g ]\nto setup set g 0 init-behavior end";
    let check = bridge.recompile(ws, with_include, true, Some(&g)).unwrap();
    assert!(!check.applied);
    bridge.recompile(ws, with_include, false, Some(&g)).unwrap();
    bridge.command(ws, "setup").unwrap();
    assert_eq!(number(&values(&bridge, ws, &["g"])[0]), 1.0);
    // The file edited (another rule): the next Apply compiles the new text.
    std::fs::write(dir.join("behavior.nls"), "to init-behavior set g 2 end\n").unwrap();
    bridge.recompile(ws, with_include, false, Some(&g)).unwrap();
    bridge.command(ws, "setup").unwrap();
    assert_eq!(number(&values(&bridge, ws, &["g"])[0]), 2.0);
    // A procedure only the new text has.
    std::fs::write(
        dir.join("behavior.nls"),
        "to init-behavior set g q-index end\nto-report q-index report 3 end\n",
    )
    .unwrap();
    bridge.recompile(ws, with_include, false, Some(&g)).unwrap();
    bridge.command(ws, "setup").unwrap();
    assert_eq!(number(&values(&bridge, ws, &["g"])[0]), 3.0);
    // The include removed from the code: its procedures are gone.
    let without = "globals [ g ]\nto setup set g 0 init-behavior end";
    let message = compile_message(bridge.recompile(ws, without, false, Some(&g)).unwrap_err());
    assert!(message.contains("INIT-BEHAVIOR"), "{message}");
    bridge
        .recompile(ws, "globals [ g ]\nto setup set g 4 end", false, Some(&g))
        .unwrap();
    bridge.command(ws, "setup").unwrap();
    assert_eq!(number(&values(&bridge, ws, &["g"])[0]), 4.0);
    // A file the code names that isn't there is an error that says so.
    let missing = "__includes [ \"gone.nls\" ]\nglobals [ g ]\nto setup end";
    let message = compile_message(bridge.recompile(ws, missing, false, Some(&g)).unwrap_err());
    assert!(message.contains("gone.nls"), "{message}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn apply_keeps_the_interface_values_and_the_world() {
    let bridge = logos_native_bridge::start().unwrap();
    let dir = folder("values");
    let ws = open(&bridge, &dir, "to setup crt 3 end");
    bridge.command(ws, "setup set zeta 12").unwrap();
    let all = ["zeta", "alpha", "beta?", "count turtles"];
    // The code changed, its declarations didn't: the world and the values stay.
    let same = bridge
        .recompile(ws, "to setup crt 4 end", false, Some(&globals(&[])))
        .unwrap();
    assert!(same.applied && !same.world_cleared);
    let v = values(&bridge, ws, &all);
    assert_eq!(
        (number(&v[0]), number(&v[1]), &v[2], number(&v[3])),
        (12.0, 0.1, &NlValue::Boolean(true), 3.0)
    );
    // An include that declares globals changes the declarations: this engine builds the world
    // again, and the interface's values are still the widgets' values.
    std::fs::write(
        dir.join("behavior.nls"),
        "globals [ q-epsilon ]\nto init-behavior set q-epsilon alpha end\n",
    )
    .unwrap();
    bridge
        .recompile(
            ws,
            "__includes [ \"behavior.nls\" ]\nto setup crt zeta init-behavior end",
            false,
            Some(&globals(&[])),
        )
        .unwrap();
    bridge.command(ws, "setup").unwrap();
    let v = values(
        &bridge,
        ws,
        &["zeta", "alpha", "beta?", "count turtles", "q-epsilon"],
    );
    assert_eq!(
        (
            number(&v[0]),
            number(&v[1]),
            &v[2],
            number(&v[3]),
            number(&v[4])
        ),
        (12.0, 0.1, &NlValue::Boolean(true), 12.0, 0.1)
    );
    // A widget added since the last Apply: the others keep their values and the new global
    // starts at 0 for the client to set.
    bridge
        .recompile(
            ws,
            "__includes [ \"behavior.nls\" ]\nto setup crt zeta init-behavior end",
            false,
            Some(&globals(&["n-random"])),
        )
        .unwrap();
    let v = values(&bridge, ws, &["zeta", "alpha", "beta?", "n-random"]);
    assert_eq!(
        (number(&v[0]), number(&v[1]), &v[2], number(&v[3])),
        (12.0, 0.1, &NlValue::Boolean(true), 0.0)
    );
    bridge.command(ws, "set n-random 10").unwrap();
    // And Apply again keeps the new one's value too.
    let again = bridge
        .recompile(
            ws,
            "__includes [ \"behavior.nls\" ]\nto setup crt zeta + 1 init-behavior end",
            false,
            Some(&globals(&["n-random"])),
        )
        .unwrap();
    assert!(!again.world_cleared);
    let v = values(&bridge, ws, &["zeta", "n-random"]);
    assert_eq!((number(&v[0]), number(&v[1])), (12.0, 10.0));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A library model without includes whose widgets aren't in alphabetical order (Wolf Sheep
/// Predation): Apply with the widgets' globals as the app sends them, sorted, must not lay the
/// globals out afresh and build the world again with every slider, switch and chooser at
/// 0. The world and the values stay.
#[test]
fn apply_keeps_a_library_models_values_whatever_the_widget_order() {
    let bridge = logos_native_bridge::start().unwrap();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/conformance-models/Sample Models/Biology/Wolf Sheep Predation.nlogox");
    let text = std::fs::read_to_string(&path).unwrap();
    let file = logos_nlogox::Nlogox::parse(text).unwrap();
    let mut globals: Vec<String> = file
        .typed_widgets()
        .iter()
        .filter_map(|w| w.data.variable().map(str::to_ascii_lowercase))
        .collect();
    let widget_order = globals.clone();
    globals.sort();
    assert_ne!(globals, widget_order, "the test needs widgets out of order");
    let code = file.code().unwrap();
    let ws = bridge.open(&path).expect("open").workspace;
    bridge
        .command(ws, "random-seed 1 set initial-number-sheep 77 setup")
        .unwrap();
    let reporters = [
        "initial-number-sheep",
        "initial-number-wolves",
        "sheep-gain-from-food",
        "model-version",
        "show-energy?",
        "count sheep",
    ];
    let before = values(&bridge, ws, &reporters);
    assert_eq!(number(&before[0]), 77.0);
    assert_eq!(number(&before[5]), 77.0);
    let edited =
        format!("{code}\nto twice set initial-number-wolves initial-number-wolves * 2 end");
    let r = bridge
        .recompile(ws, &edited, false, Some(&globals))
        .unwrap();
    assert!(r.applied && !r.world_cleared);
    assert_eq!(values(&bridge, ws, &reporters), before);
    bridge.command(ws, "twice").unwrap();
    assert_eq!(
        number(&values(&bridge, ws, &["initial-number-wolves"])[0]),
        2.0 * number(&before[1])
    );
}
