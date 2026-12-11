//! `logos serve` as a program: the connection file, reads and edits on disk, grants, and the
//! engine.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use logos_api::{Client, ClientError, Connection};
use serde_json::{Value, json};

fn aa4() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/own/aa4-combined");
    std::fs::copy(
        src.join("AA4-Combined.nlogox"),
        dir.path().join("AA4-Combined.nlogox"),
    )
    .unwrap();
    dir
}

/// A folder with two models whose code is one reporter, which only a primitive table gives
/// a return type: `plain.nlogox` uses no extensions and `gis.nlogox` uses one.
fn two_models() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let aa4 = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/own/aa4-combined/AA4-Combined.nlogox");
    let text = std::fs::read_to_string(aa4).unwrap();
    for (name, extensions) in [("plain", ""), ("gis", "extensions [ gis ]\n")] {
        let mut m = logos_nlogox::Nlogox::parse(text.clone()).unwrap();
        m.set_code(&format!(
            "{extensions}to-report n report count turtles + 1 end\n"
        ))
        .unwrap();
        std::fs::write(dir.path().join(format!("{name}.nlogox")), m.into_text()).unwrap();
    }
    dir
}

struct Serving {
    child: Child,
    config: tempfile::TempDir,
}

impl Drop for Serving {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Serving {
    fn start(folder: &Path, args: &[&str], env: &[(&str, PathBuf)]) -> Serving {
        let config = tempfile::tempdir().unwrap();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_logos"));
        cmd.arg("serve")
            .arg(folder)
            .args(args)
            .env("LOGOS_CONFIG_DIR", config.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let child = cmd.spawn().unwrap();
        Serving { child, config }
    }

    /// The connection file, once the server has written it.
    fn connection(&self) -> Connection {
        let dir = self.config.path().join("api");
        let start = Instant::now();
        loop {
            if let Some(c) = logos_api::connection::list(&dir).into_iter().next() {
                return c;
            }
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "no connection file"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn code_of(e: ClientError) -> i64 {
    match e {
        ClientError::Rpc(e) => e.code,
        other => panic!("{other:?}"),
    }
}

#[test]
fn serves_a_folder_without_netlogo() {
    let model = aa4();
    let s = Serving::start(model.path(), &["--no-netlogo", "--allow", "edit"], &[]);
    let c = s.connection();
    assert_eq!(c.host, "serve");
    assert_eq!(
        logos_lsp::program::normalize(c.folder.as_deref().unwrap()),
        logos_lsp::program::normalize(&std::path::absolute(model.path()).unwrap())
    );
    let mut client = Client::connect(&c, "serve-test", "api", None).unwrap();
    client.call("project.open", json!({ "path": "." })).unwrap();
    let outline = client.call("model.outline", json!({})).unwrap();
    assert!(
        outline
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["name"] == "setup")
    );
    client
        .call("model.set_info", json!({ "info": "Set by logos serve." }))
        .unwrap();
    let on_disk = std::fs::read_to_string(model.path().join("AA4-Combined.nlogox")).unwrap();
    assert!(on_disk.contains("Set by logos serve."));
    // Not granted: refused. Granted but no engine: an engine error.
    assert_eq!(
        code_of(
            client
                .call("experiment.start", json!({ "experiment": "N3-limit1" }))
                .unwrap_err()
        ),
        logos_api::protocol::code::REFUSED
    );
    assert_eq!(
        code_of(
            client
                .call("workspace.observe", json!({ "reporters": ["ticks"] }))
                .unwrap_err()
        ),
        logos_api::protocol::code::ENGINE
    );
    // The session can't leave the folder.
    assert_eq!(
        code_of(
            client
                .call("project.open", json!({ "path": ".." }))
                .unwrap_err()
        ),
        logos_api::protocol::code::REFUSED
    );
}

/// The return type `model.outline` gives the reporter `n` in `model`.
fn returns(client: &mut Client, model: &str) -> Value {
    let outline = client
        .call("model.outline", json!({ "model": model }))
        .unwrap();
    outline
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "n")
        .expect("n in the outline")["returns"]
        .clone()
}

/// Without NetLogo, code without extensions is parsed with Logos's own primitive table.
/// The table has no extensions' primitives, so code with extensions is still parsed
/// only for its declarations and procedures.
#[test]
fn without_netlogo_code_without_extensions_uses_logos_own_table() {
    let models = two_models();
    let s = Serving::start(models.path(), &["--no-netlogo"], &[]);
    let mut client = Client::connect(&s.connection(), "serve-test", "api", None).unwrap();
    client
        .call("project.open", json!({ "path": "plain.nlogox" }))
        .unwrap();
    assert_eq!(returns(&mut client, "plain.nlogox"), "number");
    assert_eq!(returns(&mut client, "gis.nlogox"), Value::Null);
}

/// The engine's wiring through the mock bridge: commands, output, observing and a run. The
/// mock doesn't run NetLogo code, so this checks Logos's plumbing, not NetLogo's behavior.
#[test]
#[ignore = "needs python3; uses app/dev/mock-bridge.py"]
fn runs_through_the_bridge() {
    let model = aa4();
    let scratch = tempfile::tempdir().unwrap();
    let java = scratch.path().join("java");
    std::fs::write(
        &java,
        format!(
            "#!/bin/sh\nexec python3 {} \"$@\"\n",
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../app/dev/mock-bridge.py")
                .display()
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&java, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let home = scratch.path().join("netlogo");
    std::fs::create_dir_all(home.join("app")).unwrap();
    std::fs::write(home.join("app/netlogo-7.0.4.jar"), "").unwrap();
    let jar = scratch.path().join("bridge.jar");
    std::fs::write(&jar, "").unwrap();
    let s = Serving::start(
        model.path(),
        &["--allow", "run"],
        &[
            ("LOGOS_JAVA", java),
            ("LOGOS_NETLOGO_HOME", home),
            ("LOGOS_BRIDGE_JAR", jar),
        ],
    );
    let mut client = Client::connect(&s.connection(), "serve-test", "api", None).unwrap();
    client.call("project.open", json!({ "path": "." })).unwrap();
    client
        .call("workspace.command", json!({ "command": "setup" }))
        .unwrap();
    let shown = client
        .call("workspace.command", json!({ "command": "show 42" }))
        .unwrap();
    assert_eq!(shown["output"], "observer: 42\n");
    let v = client
        .call("workspace.observe", json!({ "reporters": ["ticks"] }))
        .unwrap();
    assert_eq!(v[0]["value"], "0");
    let r = client.call("workspace.run", json!({ "ticks": 3 })).unwrap();
    assert_eq!(r["iterations"], 3);
    assert_eq!(r["reason"], "ticks");
    let log = client.call("activity.read", json!({})).unwrap();
    assert_eq!(log[0]["summary"], "Run in the model: setup");
    assert_eq!(log[2]["summary"], "Run go for 3 iterations");
}
