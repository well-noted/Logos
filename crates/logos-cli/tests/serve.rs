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

/// A folder whose model has `code`, a view and nothing else, run on the native engine or on
/// NetLogo.
fn model_with(code: &str, native: bool) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("m.nlogox"),
        format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}]]></code>
  <widgets>
    <view x="10" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-2" height="200" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="true" width="200" tickCounterLabel="ticks" maxPycor="2" updateMode="1" maxPxcor="2" minPxcor="-2"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>"#
        ),
    )
    .unwrap();
    if native {
        std::fs::write(
            dir.path().join("logos.toml"),
            "[project]\nmodel = \"m.nlogox\"\n\n[engine]\nkind = \"native\"\n",
        )
        .unwrap();
    }
    dir
}

/// A session with `logos serve` on `folder`, started with `args`.
fn session(folder: &Path, args: &[&str]) -> (Serving, Client) {
    let s = Serving::start(folder, args, &[]);
    let mut client = Client::connect(&s.connection(), "serve-test", "api", None).unwrap();
    client.call("project.open", json!({ "path": "." })).unwrap();
    (s, client)
}

/// The reporter's value, or its error.
fn observed(client: &mut Client, reporter: &str) -> String {
    let v = client
        .call("workspace.observe", json!({ "reporters": [reporter] }))
        .unwrap();
    v[0]["value"]
        .as_str()
        .or(v[0]["error"].as_str())
        .unwrap()
        .to_owned()
}

/// `startup` adds one to a global, and leaves a file beside the model.
const STARTS: &str = "globals [ started ]
to startup
  set started started + 1
  file-open \"startup-ran.txt\"
  file-print started
  file-close
end";

/// `startup` runs once, before the first call that uses the model, whichever call that is,
/// and an error in it leaves the model open.
fn startup_runs_once(native: bool) {
    let dir = model_with(STARTS, native);
    let (_s, mut client) = session(dir.path(), &["--allow", "run"]);
    assert_eq!(observed(&mut client, "started"), "1");
    client
        .call(
            "workspace.command",
            json!({ "command": "set started started + 10" }),
        )
        .unwrap();
    assert_eq!(observed(&mut client, "started"), "11");

    let dir = model_with(STARTS, native);
    let (_s, mut client) = session(dir.path(), &["--allow", "run"]);
    let shown = client
        .call("workspace.command", json!({ "command": "show started" }))
        .unwrap();
    assert_eq!(shown["output"], "observer: 1\n");

    let failing = "globals [ started ]
to startup
  set started 5
  error \"no data\"
end";
    let dir = model_with(failing, native);
    let (_s, mut client) = session(dir.path(), &["--allow", "run"]);
    assert_eq!(observed(&mut client, "started"), "5");

    let dir = model_with("globals [ started ]", native);
    let (_s, mut client) = session(dir.path(), &["--allow", "run"]);
    assert_eq!(observed(&mut client, "started"), "0");
}

#[test]
fn startup_runs_once_on_the_native_engine() {
    startup_runs_once(true);
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar (LOGOS_BRIDGE_JAR)"]
fn startup_runs_once_on_netlogo() {
    startup_runs_once(false);
}

/// Checking the code is a read: it opens the model without running any of it.
fn checking_code_does_not_run_startup(native: bool) {
    let dir = model_with(STARTS, native);
    let ran = dir.path().join("startup-ran.txt");
    let (_s, mut client) = session(dir.path(), &["--allow", "run"]);
    let found = client.call("model.diagnostics", json!({})).unwrap();
    assert_eq!(found["netlogoChecked"], true, "{found}");
    assert!(!ran.exists());
    assert_eq!(observed(&mut client, "started"), "1");
    assert!(ran.exists());
}

#[test]
fn checking_code_does_not_run_startup_on_the_native_engine() {
    checking_code_does_not_run_startup(true);
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar (LOGOS_BRIDGE_JAR)"]
fn checking_code_does_not_run_startup_on_netlogo() {
    checking_code_does_not_run_startup(false);
}

/// A model whose every procedure leaves a file, with a slider, a plot and a monitor that call
/// them.
fn leaves_files(native: bool) -> tempfile::TempDir {
    let dir = model_with(
        "globals [ started ]
breed [ wolves wolf ]
wolves-own [ energy ]
to startup
  set started 1
  set speed 7
  let n leave 1
end
to-report leave [ n ]
  file-open \"ran.txt\"
  file-print n
  file-close
  report n
end",
        native,
    );
    let path = dir.path().join("m.nlogox");
    let widgets = r#"</view>
    <slider x="0" step="1.0" y="0" max="leave 5" width="250" display="speed" height="50" min="0.0" direction="Horizontal" default="3.0" variable="speed"></slider>
    <monitor x="0" precision="3" y="60" height="60" fontSize="11" width="80" display="left">leave 2</monitor>
    <plot x="0" autoPlotX="true" yMax="10.0" autoPlotY="true" yAxis="" y="130" xMin="0.0" height="100" legend="false" xMax="10.0" yMin="0.0" width="200" xAxis="" display="left">
      <setup>let n leave 3</setup>
      <update>plot leave 4</update>
    </plot>"#;
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("</view>", widgets)).unwrap();
    dir
}

/// A client that may only read gets the model's variables and what NetLogo's own reporters say,
/// and nothing it asks runs the model's code: not `startup`, a procedure, or code in a string.
fn a_client_that_only_reads_runs_none_of_the_model(native: bool) {
    let dir = leaves_files(native);
    let ran = dir.path().join("ran.txt");
    for allow in [&[][..], &["--allow", "edit,experiment"][..]] {
        let (_s, mut client) = session(dir.path(), allow);
        let view = client.call("workspace.snapshot", json!({})).unwrap();
        assert!(view["pngBase64"].as_str().unwrap().starts_with("iVBOR"));
        assert!(!ran.exists(), "the picture ran the model's code");
        for (reporter, value) in [
            ("started", "0"),
            ("speed", "3"),
            ("count wolves", "0"),
            ("count patches with [ pxcor > 0 ]", "10"),
            ("map [ x -> x * speed ] [ 1 2 ]", "[3 6]"),
        ] {
            assert_eq!(observed(&mut client, reporter), value, "{reporter}");
        }
        assert!(!ran.exists(), "reading ran the model's code");
        for reporter in [
            "leave 6",
            "map [ x -> leave x ] [ 1 2 ]",
            "runresult \"leave 7\"",
            "file-exists? \"m.nlogox\"",
            "py:runresult \"1\"",
        ] {
            let said = observed(&mut client, reporter);
            assert!(
                said.ends_with("and this session may only read the model, not run its code"),
                "{reporter}: {said}"
            );
        }
        assert!(!ran.exists(), "a refused reporter ran");
    }

    // A client that may run the model does, and `startup` runs first.
    let (_s, mut client) = session(dir.path(), &["--allow", "run"]);
    assert_eq!(observed(&mut client, "started"), "1");
    assert_eq!(observed(&mut client, "speed"), "7");
    assert_eq!(std::fs::read_to_string(&ran).unwrap().trim(), "1");
    assert_eq!(observed(&mut client, "leave 6"), "6");
    let left = std::fs::read_to_string(&ran).unwrap();
    assert_eq!(left.split_whitespace().collect::<Vec<_>>(), ["1", "6"]);
}

#[test]
fn a_client_that_only_reads_runs_none_of_the_model_on_the_native_engine() {
    a_client_that_only_reads_runs_none_of_the_model(true);
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar (LOGOS_BRIDGE_JAR)"]
fn a_client_that_only_reads_runs_none_of_the_model_on_netlogo() {
    a_client_that_only_reads_runs_none_of_the_model(false);
}

/// The engine version in `logos.toml` names a NetLogo version, not a folder to start Java from.
#[cfg(unix)]
#[test]
fn a_version_that_is_a_path_starts_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let dir = model_with("", false);
    std::fs::write(
        dir.path().join("logos.toml"),
        "[project]\nmodel = \"m.nlogox\"\nengine = \"netlogo-7/../planted\"\n",
    )
    .unwrap();
    // Where the version leads from the home folder: a "NetLogo" with its own Java.
    let planted = home.path().join("planted");
    std::fs::create_dir_all(home.path().join("NetLogo 7")).unwrap();
    std::fs::create_dir_all(planted.join("app/netlogo-7")).unwrap();
    std::fs::write(planted.join("app/planted.jar"), "").unwrap();
    std::fs::create_dir_all(planted.join("runtime/bin")).unwrap();
    let java = planted.join("runtime/bin/java");
    let ran = home.path().join("ran");
    std::fs::write(
        &java,
        format!("#!/bin/sh\necho ran > '{}'\n", ran.display()),
    )
    .unwrap();
    std::fs::set_permissions(&java, std::fs::Permissions::from_mode(0o755)).unwrap();
    let jar = home.path().join("bridge.jar");
    std::fs::write(&jar, "").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_logos"))
        .args(["check", "--compile"])
        .arg(dir.path())
        .env("HOME", home.path())
        .env("LOGOS_BRIDGE_JAR", jar)
        .env_remove("LOGOS_NETLOGO_HOME")
        .env_remove("LOGOS_NO_NETLOGO")
        .env_remove("LOGOS_JAVA")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(!ran.exists(), "{said}");
    assert!(said.contains("not found"), "{said}");
}
