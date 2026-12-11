//! A model whose native block can't be used (its hash no longer matches: someone edited it) runs the
//! block's plain half, and the engine says so in the output when the model opens
//! (`logos_syntax::native`); a model whose blocks are intact says nothing.

use std::time::Duration;

use logos_syntax::native::block;

fn model(code: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n    <view x=\"210\" wrappingAllowedX=\"false\" y=\"10\" frameRate=\"30.0\" minPycor=\"-2\" height=\"50\" showTickCounter=\"true\" patchSize=\"10.0\" fontSize=\"10\" wrappingAllowedY=\"false\" width=\"50\" tickCounterLabel=\"ticks\" maxPycor=\"2\" updateMode=\"1\" maxPxcor=\"2\" minPxcor=\"-2\"></view>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n"
    )
}

fn notes(code: &str) -> Vec<String> {
    let bridge = logos_native_bridge::start().unwrap();
    let open = bridge.open_string(&model(code)).expect("open");
    assert!(open.compiled, "{:?}", open.errors);
    let mut seen = Vec::new();
    while let Some(n) = bridge.next_notification(Duration::from_millis(300)) {
        if n.method == "workspace.output" {
            seen.push(n.params["text"].as_str().unwrap().to_owned());
        }
    }
    seen
}

fn code(native: &str, plain: &str) -> String {
    format!(
        "globals [ g ]\nto setup\n  clear-all\n{}  reset-ticks\nend\n",
        block("landscape", native, plain)
    )
}

#[test]
fn an_intact_block_says_nothing() {
    assert!(notes(&code("set g 1", "set g 2")).is_empty());
}

#[test]
fn a_block_edited_since_it_was_written_says_its_plain_version_runs() {
    let edited = code("set g 1", "set g 2").replace("set g 2", "set g 3");
    let seen = notes(&edited);
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert!(
        seen[0].contains("native landscape block at line 4 of the Code tab is not used")
            && seen[0].contains("plain version runs")
            && seen[0].contains("hash"),
        "{}",
        seen[0]
    );
}
