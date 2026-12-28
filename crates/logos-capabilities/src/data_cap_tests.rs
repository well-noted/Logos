//! `data.list`, `data.read` and `data.describe` as clients call them, through the layer: the
//! limits and refusals, the activity log, and the privacy setting for MCP clients.

use std::path::Path;

use serde_json::{Value, json};

use crate::host::{DiskHost, NoEnvironment};
use crate::{Actor, Channel, ErrorKind, Layer, Outcome};

const TOML: &str = "[project]\nmodel = \"m.nlogox\"\n\n[[data.access.grants]]\npath = \"data\"\n";

/// Where these tests keep the record of confirmed data access.
fn store(dir: &Path) -> std::path::PathBuf {
    dir.join(".config")
}

/// A project whose `logos.toml` the user confirmed, as the app records it.
fn project(toml: &str) -> (tempfile::TempDir, Layer) {
    let (dir, layer) = unconfirmed(toml);
    logos_project::confirmed::confirm_project(
        &store(dir.path()),
        dir.path(),
        logos_project::confirmed::Part::All,
    )
    .unwrap();
    (dir, layer)
}

/// The reader helper these tests' reads start: this test binary, running only this test
/// (`logos_readers::helper`).
#[test]
fn reader_helper() {
    logos_readers::helper::serve_if_test_helper();
}

/// A project as it arrives, with nothing confirmed.
fn unconfirmed(toml: &str) -> (tempfile::TempDir, Layer) {
    logos_readers::helper::use_program(logos_readers::helper::Program::this_test(
        "data::cap_tests::reader_helper",
    ));
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    std::fs::write(p.join("logos.toml"), toml).unwrap();
    std::fs::create_dir_all(p.join("data")).unwrap();
    let mut csv = String::from("tick,count\n");
    for i in 0..500 {
        csv.push_str(&format!("{i},{}\n", i * 2));
    }
    std::fs::write(p.join("data").join("runs.csv"), csv).unwrap();
    std::fs::write(
        p.join("data").join("notes.md"),
        "# Field notes\n".repeat(10_000),
    )
    .unwrap();
    std::fs::write(p.join("data").join(".env"), "KEY=1").unwrap();
    std::fs::write(p.join("private.txt"), "not granted").unwrap();
    let host = DiskHost::new(Box::new(NoEnvironment)).confirming_in(Some(store(p)));
    (dir, Layer::new(Box::new(host)))
}

/// A project that arrives with grants, or whose grants were made before Logos kept a record
/// of confirmations (an old project), has none confirmed and reads nothing; the
/// refusal says why. Once confirmed, a change written outside the app waits, and the grants
/// confirmed last apply meanwhile.
#[test]
fn grants_apply_only_once_the_user_confirms_them() {
    let (dir, layer) = unconfirmed(TOML);
    let s = session(&layer, dir.path(), Channel::App);
    let e = layer
        .call(s, "data.read", json!({ "path": "data/runs.csv" }))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Refused);
    assert!(
        e.message.contains("no data locations are granted")
            && e.message.contains("grants `data`")
            && e.message.contains("hasn't confirmed on this computer"),
        "{}",
        e.message
    );
    let v = layer.call(s, "data.list", Value::Null).unwrap();
    assert_eq!(v["entries"], json!([]));
    assert!(
        v["summary"]
            .as_str()
            .unwrap()
            .contains("wait for the user's confirmation")
    );

    // The user allows it in the app.
    let store = store(dir.path());
    logos_project::confirmed::confirm_project(
        &store,
        dir.path(),
        logos_project::confirmed::Part::All,
    )
    .unwrap();
    layer
        .call(s, "data.read", json!({ "path": "data/runs.csv" }))
        .unwrap();

    // Model code adds the project folder: refused, with what waits, and `data` still reads.
    std::fs::write(
        dir.path().join("logos.toml"),
        format!("{TOML}\n[[data.access.grants]]\npath = \".\"\n"),
    )
    .unwrap();
    let e = layer
        .call(s, "data.read", json!({ "path": "private.txt" }))
        .unwrap_err();
    assert!(
        e.message.contains("grants `.`") && e.message.contains("a change made outside Logos"),
        "{}",
        e.message
    );
    layer
        .call(s, "data.read", json!({ "path": "data/runs.csv" }))
        .unwrap();
    let v = layer.call(s, "data.list", Value::Null).unwrap();
    assert_eq!(v["grants"], json!(["data"]));
}

/// A statistical read starts the interpreter `logos.toml` names only when the user
/// confirmed it; otherwise it is refused with the reason, and nothing is started.
#[test]
fn an_unconfirmed_interpreter_is_not_started() {
    let toml = "[project]\nmodel = \"m.nlogox\"\n\n[[data.access.grants]]\npath = \"data\"\n";
    let (dir, layer) = project(toml);
    std::fs::write(dir.path().join("data").join("survey.dta"), b"x").unwrap();
    std::fs::write(
        dir.path().join("logos.toml"),
        format!("{toml}\n[python]\ninterpreter = \"C:/elsewhere/tool.exe\"\n"),
    )
    .unwrap();
    let s = session(&layer, dir.path(), Channel::App);
    for cap in ["data.read", "data.describe"] {
        let e = layer
            .call(s, cap, json!({ "path": "data/survey.dta" }))
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Refused, "{cap}");
        assert!(
            e.message.contains("C:/elsewhere/tool.exe") && e.message.contains("won't start it"),
            "{cap}: {}",
            e.message
        );
    }
    // The grants are unchanged, so other files still read.
    layer
        .call(s, "data.read", json!({ "path": "data/runs.csv" }))
        .unwrap();
}

fn session(layer: &Layer, root: &Path, channel: Channel) -> u64 {
    let actor = match channel {
        Channel::App => Actor::Assistant,
        _ => Actor::Client("agent".into()),
    };
    layer.open_session(actor, channel, Some(root.to_path_buf()))
}

#[test]
fn reads_a_table_with_its_limits_and_logs_the_range() {
    let (dir, layer) = project(TOML);
    let s = session(&layer, dir.path(), Channel::App);
    let v = layer
        .call(
            s,
            "data.read",
            json!({ "path": "data/runs.csv", "firstRow": 10, "rows": 1000 }),
        )
        .unwrap();
    assert_eq!(v["kind"], "table");
    let text = v["text"].as_str().unwrap();
    assert!(text.contains("500 rows, 2 columns"), "{text}");
    assert!(text.contains("Rows 11 to 210"), "{text}");
    assert!(
        v["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n == "showing 200 of 500 rows")
    );
    assert!(v["summary"].as_str().unwrap().contains("rows 11 to 210"));
    let log = layer.call(s, "activity.read", Value::Null).unwrap();
    let last = log.as_array().unwrap().last().unwrap();
    assert_eq!(last["capability"], "data.read");
    assert_eq!(last["actor"], "assistant");
    assert!(last["summary"].as_str().unwrap().contains("data/runs.csv"));
}

#[test]
fn text_is_capped_per_call_with_a_note() {
    let (dir, layer) = project(TOML);
    let s = session(&layer, dir.path(), Channel::App);
    let v = layer
        .call(s, "data.read", json!({ "path": "data/notes.md" }))
        .unwrap();
    assert_eq!(v["text"].as_str().unwrap().len(), super::READ_TEXT_BYTES);
    assert!(
        v["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n.as_str().unwrap().contains("more bytes not sent"))
    );
    // The file is 140,000 bytes: the last 14 are one line.
    let v = layer
        .call(
            s,
            "data.read",
            json!({ "path": "data/notes.md", "offset": 139_986 }),
        )
        .unwrap();
    assert_eq!(v["text"], "# Field notes\n");
    assert!(v["summary"].as_str().unwrap().contains("bytes 139986 to"));
}

#[test]
fn refusals_name_the_rule_and_are_logged() {
    let (dir, layer) = project(TOML);
    let s = session(&layer, dir.path(), Channel::App);
    let e = layer
        .call(s, "data.read", json!({ "path": "private.txt" }))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Refused);
    assert!(
        e.message.contains("outside the granted data"),
        "{}",
        e.message
    );
    assert!(
        e.message.contains("Granting the project folder"),
        "{}",
        e.message
    );
    let e = layer
        .call(s, "data.read", json!({ "path": "data/.env" }))
        .unwrap_err();
    assert!(e.message.contains("excluded"), "{}", e.message);
    let e = layer
        .call(s, "data.read", json!({ "path": "data/../private.txt" }))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Refused);
    let e = layer
        .call(s, "data.read", json!({ "path": "data/none.csv" }))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotFound);
    let log = layer.call(s, "activity.read", Value::Null).unwrap();
    let refused = log
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["outcome"] == serde_json::to_value(Outcome::Refused).unwrap())
        .count();
    assert_eq!(refused, 4);
}

#[test]
fn list_and_describe() {
    let (dir, layer) = project(TOML);
    let s = session(&layer, dir.path(), Channel::App);
    let v = layer.call(s, "data.list", Value::Null).unwrap();
    let paths: Vec<&str> = v["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, vec!["data/notes.md", "data/runs.csv"]);
    assert_eq!(v["grants"], json!(["data"]));
    let d = layer
        .call(s, "data.describe", json!({ "path": "data/runs.csv" }))
        .unwrap();
    assert_eq!(d["rowsRead"], 500);
    assert_eq!(d["columns"][1]["name"], "count");
    assert_eq!(d["columns"][1]["max"], 998.0);
    assert!(d["summary"].as_str().unwrap().contains("2 columns"));
}

#[test]
fn no_grants_means_nothing_is_read() {
    let (dir, layer) = project("[project]\nmodel = \"m.nlogox\"\n");
    let s = session(&layer, dir.path(), Channel::App);
    let v = layer.call(s, "data.list", Value::Null).unwrap();
    assert_eq!(v["entries"], json!([]));
    assert!(
        v["summary"]
            .as_str()
            .unwrap()
            .contains("No data locations are granted")
    );
    let e = layer
        .call(s, "data.read", json!({ "path": "data/runs.csv" }))
        .unwrap_err();
    assert!(
        e.message.contains("no data locations are granted"),
        "{}",
        e.message
    );
}

#[test]
fn local_only_refuses_mcp_clients_and_the_assistant_with_a_provider_elsewhere() {
    let (dir, layer) = project(
        "[project]\nmodel = \"m.nlogox\"\n\n[data.access]\nlocal-only = true\n\n[[data.access.grants]]\npath = \"data\"\n",
    );
    let mcp = session(&layer, dir.path(), Channel::Mcp);
    let e = layer
        .call(mcp, "data.read", json!({ "path": "data/runs.csv" }))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Refused);
    assert!(e.message.contains("set to local only"), "{}", e.message);
    // The app's assistant reads only while its turn's provider is local, which the app says
    // for each turn.
    let app = session(&layer, dir.path(), Channel::App);
    let e = layer
        .call(app, "data.read", json!({ "path": "data/runs.csv" }))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Refused);
    layer.set_local_provider(app, true);
    layer
        .call(app, "data.read", json!({ "path": "data/runs.csv" }))
        .unwrap();
}

/// an MCP client the user marked as local (the host sets `Permissions::local`
/// from the key it gave) reads under the grants, and only inside them; one with the same name
/// and no mark is still refused.
#[test]
fn local_only_gives_data_to_mcp_clients_marked_local_under_the_grants() {
    let (dir, layer) = project(
        "[project]\nmodel = \"m.nlogox\"\n\n[data.access]\nlocal-only = true\n\n[[data.access.grants]]\npath = \"data\"\n",
    );
    let marked = session(&layer, dir.path(), Channel::Mcp);
    layer.set_permissions(
        marked,
        crate::Permissions {
            local: Some("a1".into()),
            ..crate::Permissions::default()
        },
    );
    let v = layer
        .call(marked, "data.read", json!({ "path": "data/runs.csv" }))
        .unwrap();
    assert_eq!(v["kind"], "table");
    let listed = layer.call(marked, "data.list", json!({})).unwrap();
    assert!(listed.to_string().contains("runs.csv"), "{listed}");
    for outside in ["private.txt", "data/.env"] {
        let e = layer
            .call(marked, "data.read", json!({ "path": outside }))
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Refused, "{outside}: {}", e.message);
        assert!(!e.message.contains("set to local only"), "{}", e.message);
    }
    // The same name ("agent") without the mark gets nothing.
    let unmarked = session(&layer, dir.path(), Channel::Mcp);
    let e = layer
        .call(unmarked, "data.read", json!({ "path": "data/runs.csv" }))
        .unwrap_err();
    assert!(e.message.contains("local agent's key"), "{}", e.message);
}

/// Under local-only, a client that says
/// it is a script on the local API (`api`) needs a local agent's key too, since the channel is
/// only what its handshake says. The user's own sessions in the app and the companion are not
/// asked for one.
#[test]
fn local_only_asks_every_client_but_the_app_for_a_local_agents_key() {
    let (dir, layer) = project(
        "[project]\nmodel = \"m.nlogox\"\n\n[data.access]\nlocal-only = true\n\n[[data.access.grants]]\npath = \"data\"\n",
    );
    let script = session(&layer, dir.path(), Channel::Api);
    let e = layer
        .call(script, "data.read", json!({ "path": "data/runs.csv" }))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Refused);
    assert!(e.message.contains("local agent's key"), "{}", e.message);
    layer.set_permissions(
        script,
        crate::Permissions {
            local: Some("a1".into()),
            ..crate::Permissions::default()
        },
    );
    let v = layer
        .call(script, "data.read", json!({ "path": "data/runs.csv" }))
        .unwrap();
    assert_eq!(v["kind"], "table");
    for (actor, channel) in [
        (Actor::User, Channel::App),
        (Actor::Notebook, Channel::App),
        (Actor::User, Channel::Companion),
    ] {
        let s = layer.open_session(actor.clone(), channel, Some(dir.path().to_path_buf()));
        layer
            .call(s, "data.read", json!({ "path": "data/runs.csv" }))
            .unwrap_or_else(|e| panic!("{actor:?} on {channel:?}: {}", e.message));
    }
}

#[test]
fn data_capabilities_are_reads_and_listed() {
    let (_dir, layer) = project(TOML);
    for name in ["data.list", "data.read", "data.describe"] {
        let info = layer.table().into_iter().find(|i| i.name == name).unwrap();
        assert_eq!(info.categories, vec![crate::Category::Read], "{name}");
    }
}
