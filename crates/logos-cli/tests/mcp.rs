//! `logos mcp` as a program on standard input and output: headless on a folder, and through a
//! running server.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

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

struct Mcp {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next: u64,
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Mcp {
    fn start(folder: &Path, args: &[&str], config: &Path) -> Mcp {
        Mcp::start_with_key(folder, args, config, None)
    }

    /// With a local agent's key in `LOGOS_MCP_KEY`, or none.
    fn start_with_key(folder: &Path, args: &[&str], config: &Path, key: Option<&str>) -> Mcp {
        let mut command = Command::new(env!("CARGO_BIN_EXE_logos"));
        command.env_remove(logos_api::local_clients::KEY_ENV);
        if let Some(k) = key {
            command.env(logos_api::local_clients::KEY_ENV, k);
        }
        let mut child = command
            .arg("mcp")
            .arg(folder)
            .args(args)
            .env("LOGOS_CONFIG_DIR", config)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Mcp {
            child,
            stdin: Some(stdin),
            stdout,
            next: 1,
        }
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let mut params = params;
        params["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientCapabilities": {},
            "io.modelcontextprotocol/clientInfo": { "name": "mcp-test", "version": "1" },
        });
        let id = self.next;
        self.next += 1;
        let msg = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{msg}").unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        // Every line on standard output is an MCP message.
        let v: Value = serde_json::from_str(&line).expect("an MCP message");
        assert_eq!(v["id"], id);
        v
    }

    fn tool(&mut self, name: &str, arguments: Value) -> Value {
        self.request(
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        )["result"]
            .clone()
    }
}

/// A 1 x 1 PNG.
const PNG: [u8; 70] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 218, 99, 100, 96, 248, 95, 15, 0, 2,
    135, 1, 128, 235, 71, 186, 146, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

/// A one-page PDF whose content draws `/X0`, a Form XObject whose content draws `/X0`: it sends
/// pdf-extract into unbounded recursion.
fn self_drawing_pdf() -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources 5 0 R /Contents 4 0 R >>",
        "<< /Length 6 >>\nstream\n/X0 Do\nendstream",
        "<< /XObject << /X0 6 0 R >> >>",
        "<< /Type /XObject /Subtype /Form /BBox [0 0 100 100] /Resources 5 0 R /Length 6 >>\nstream\n/X0 Do\nendstream",
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        out.extend(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

/// an MCP client reads the project's data only under its grants, gets images as
/// image content, and gets nothing when the project's data may go only to local providers.
#[test]
fn data_through_mcp_follows_the_grants() {
    let model = aa4();
    let p = model.path();
    let toml =
        "[project]\nmodel = \"AA4-Combined.nlogox\"\n\n[[data.access.grants]]\npath = \"data\"\n";
    std::fs::write(p.join("logos.toml"), toml).unwrap();
    std::fs::create_dir_all(p.join("data")).unwrap();
    std::fs::write(p.join("data").join("counts.csv"), "site,n\na,1\nb,2\n").unwrap();
    std::fs::write(p.join("data").join("fig.png"), PNG).unwrap();
    std::fs::write(p.join("notes.txt"), "not granted").unwrap();
    let config = tempfile::tempdir().unwrap();
    // grants the user hasn't confirmed in the app (here, none ever were) don't
    // apply, and the refusal says why.
    let mut m = Mcp::start(p, &["--headless", "--no-netlogo"], config.path());
    m.tool("project_open", json!({ "path": "." }));
    let r = m.tool("data_read", json!({ "path": "data/counts.csv" }));
    assert_eq!(r["isError"], true, "{r}");
    assert!(
        r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("wait for the user's confirmation"),
        "{r}"
    );
    drop(m);
    logos_project::confirmed::confirm_project(
        config.path(),
        p,
        logos_project::confirmed::Part::Access,
    )
    .unwrap();
    let mut m = Mcp::start(p, &["--headless", "--no-netlogo"], config.path());
    let tools = m.request("tools/list", json!({}));
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for n in ["data_list", "data_read", "data_describe"] {
        assert!(names.contains(&n), "{n}");
    }
    assert_eq!(
        m.tool("project_open", json!({ "path": "." }))["isError"],
        false
    );
    let list = m.tool("data_list", json!({}));
    assert_eq!(list["isError"], false, "{list}");
    assert_eq!(
        list["structuredContent"]["entries"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let read = m.tool("data_read", json!({ "path": "data/counts.csv" }));
    assert_eq!(read["isError"], false, "{read}");
    assert!(
        read["structuredContent"]["text"]
            .as_str()
            .unwrap()
            .contains("2 rows, 2 columns")
    );
    let img = m.tool("data_read", json!({ "path": "data/fig.png" }));
    assert_eq!(img["content"][1]["type"], "image", "{img}");
    assert_eq!(img["content"][1]["mimeType"], "image/png");
    // a PDF that overflows the parser's stack ends this binary's
    // reader helper, not the server, which refuses it and goes on reading.
    std::fs::write(p.join("data").join("loop.pdf"), self_drawing_pdf()).unwrap();
    let r = m.tool("data_read", json!({ "path": "data/loop.pdf" }));
    assert_eq!(r["isError"], true, "{r}");
    assert!(
        r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("loop.pdf could not be read safely (the reader stopped)"),
        "{r}"
    );
    let again = m.tool("data_read", json!({ "path": "data/counts.csv" }));
    assert_eq!(again["isError"], false, "{again}");
    std::fs::remove_file(p.join("data").join("loop.pdf")).unwrap();
    let out = m.tool("data_read", json!({ "path": "notes.txt" }));
    assert_eq!(out["isError"], true);
    assert!(
        out["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("outside the granted data")
    );
    drop(m);

    std::fs::write(
        p.join("logos.toml"),
        "[project]\nmodel = \"AA4-Combined.nlogox\"\n\n[data.access]\nlocal-only = true\n\n[[data.access.grants]]\npath = \"data\"\n",
    )
    .unwrap();
    let mut m = Mcp::start(p, &["--headless", "--no-netlogo"], config.path());
    assert_eq!(
        m.tool("project_open", json!({ "path": "." }))["isError"],
        false
    );
    let r = m.tool("data_read", json!({ "path": "data/counts.csv" }));
    assert_eq!(r["isError"], true, "{r}");
    assert!(
        r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("set to local only")
    );
}

/// with local-only on, an MCP client gets data only when it gives the key of an
/// agent the user marked as local, and then only inside the grants. A client that takes the
/// marked agent's name without its key gets nothing, and a key Logos didn't make is refused.
/// Headless, and through a running `logos serve`, which checks the key in `logos.hello`.
#[test]
fn local_agents_read_under_local_only_by_their_key() {
    let model = aa4();
    let p = model.path();
    std::fs::write(
        p.join("logos.toml"),
        "[project]\nmodel = \"AA4-Combined.nlogox\"\n\n[data.access]\nlocal-only = true\n\n[[data.access.grants]]\npath = \"data\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(p.join("data")).unwrap();
    std::fs::write(p.join("data").join("counts.csv"), "site,n\na,1\nb,2\n").unwrap();
    std::fs::write(p.join("notes.txt"), "not granted").unwrap();
    let config = tempfile::tempdir().unwrap();
    logos_project::confirmed::confirm_project(
        config.path(),
        p,
        logos_project::confirmed::Part::Access,
    )
    .unwrap();
    let (_, key) = logos_api::local_clients::add(config.path(), "local-agent").unwrap();
    let text = |r: &Value| r["content"][0]["text"].as_str().unwrap_or("").to_owned();
    let headless = ["--headless", "--no-netlogo"];

    let mut m = Mcp::start_with_key(p, &headless, config.path(), Some(&key));
    assert_eq!(
        m.tool("project_open", json!({ "path": "." }))["isError"],
        false
    );
    let read = m.tool("data_read", json!({ "path": "data/counts.csv" }));
    assert_eq!(read["isError"], false, "{read}");
    assert!(text(&read).contains("2 rows, 2 columns"), "{read}");
    let out = m.tool("data_read", json!({ "path": "notes.txt" }));
    assert_eq!(out["isError"], true);
    assert!(text(&out).contains("outside the granted data"), "{out}");
    drop(m);

    // The marked agent's name, without its key.
    let mut m = Mcp::start(
        p,
        &["--headless", "--no-netlogo", "--name", "local-agent"],
        config.path(),
    );
    m.tool("project_open", json!({ "path": "." }));
    let r = m.tool("data_read", json!({ "path": "data/counts.csv" }));
    assert_eq!(r["isError"], true, "{r}");
    assert!(text(&r).contains("set to local only"), "{r}");
    drop(m);

    // A key Logos didn't make: refused at the first call, not quietly treated as no key.
    let mut m = Mcp::start_with_key(p, &headless, config.path(), Some("logos-local-0123"));
    let r = m.tool("project_open", json!({ "path": "." }));
    assert_eq!(r["isError"], true, "{r}");
    assert!(text(&r).contains("LOGOS_MCP_KEY"), "{r}");
    drop(m);

    // Through a running server: the key goes in logos.hello and the server checks it.
    struct Kill(Child);
    impl Drop for Kill {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let _serve = Kill(
        Command::new(env!("CARGO_BIN_EXE_logos"))
            .args(["serve"])
            .arg(p)
            .arg("--no-netlogo")
            .env("LOGOS_CONFIG_DIR", config.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let dir: PathBuf = config.path().join("api");
    let start = Instant::now();
    while logos_api::connection::list(&dir).is_empty() {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "no connection file"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut m = Mcp::start_with_key(p, &["--no-netlogo"], config.path(), Some(&key));
    m.tool("project_open", json!({ "path": "." }));
    let read = m.tool("data_read", json!({ "path": "data/counts.csv" }));
    assert_eq!(read["isError"], false, "{read}");
    let out = m.tool("data_read", json!({ "path": "notes.txt" }));
    assert!(text(&out).contains("outside the granted data"), "{out}");
    drop(m);
    let mut m = Mcp::start(p, &["--no-netlogo", "--name", "local-agent"], config.path());
    m.tool("project_open", json!({ "path": "." }));
    let r = m.tool("data_read", json!({ "path": "data/counts.csv" }));
    assert!(text(&r).contains("set to local only"), "{r}");
    drop(m);
    let mut m = Mcp::start_with_key(
        p,
        &["--no-netlogo"],
        config.path(),
        Some("logos-local-0123"),
    );
    let r = m.tool("project_open", json!({ "path": "." }));
    assert_eq!(r["isError"], true, "{r}");
    assert!(text(&r).contains("LOGOS_MCP_KEY"), "{r}");
}

#[test]
fn headless_on_a_folder() {
    let model = aa4();
    let config = tempfile::tempdir().unwrap();
    let mut m = Mcp::start(model.path(), &["--headless", "--no-netlogo"], config.path());
    let d = m.request("server/discover", json!({}));
    assert_eq!(d["result"]["supportedVersions"][0], "2026-07-28");
    let tools = m.request("tools/list", json!({}));
    assert!(tools["result"]["tools"].as_array().unwrap().len() > 20);
    let opened = m.tool("project_open", json!({ "path": "." }));
    assert_eq!(opened["isError"], false, "{opened}");
    let outline = m.tool("model_outline", json!({}));
    assert!(
        outline["structuredContent"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["name"] == "setup")
    );
    // Reads only by default: an edit is refused, and the refusal is in the result.
    let r = m.tool("model_set_info", json!({ "info": "Set by logos mcp." }));
    assert_eq!(r["isError"], true);
    assert!(
        r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("refused")
    );
    // End of input stops the server.
    drop(m.stdin.take());
    let start = Instant::now();
    while m.child.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(10), "still running");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Without `--allow run`, the tools that read run none of the model's code.
#[test]
fn reading_the_running_model_headless_runs_none_of_its_code() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("m.nlogox"),
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ started ]
to startup
  set started leave 1
end
to-report leave [ n ]
  file-open "ran.txt"
  file-print n
  file-close
  report n
end]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" minPxcor="-2" maxPxcor="2" minPycor="-2" maxPycor="2" wrappingAllowedX="true" wrappingAllowedY="true"></view>
  </widgets>
  <info></info>
</model>"#,
    )
    .unwrap();
    std::fs::write(
        dir.path().join("logos.toml"),
        "[project]\nmodel = \"m.nlogox\"\n\n[engine]\nkind = \"native\"\n",
    )
    .unwrap();
    let ran = dir.path().join("ran.txt");
    let config = tempfile::tempdir().unwrap();
    let ask = json!({ "reporters": ["started", "leave 2"] });

    let mut m = Mcp::start(dir.path(), &["--headless"], config.path());
    m.tool("project_open", json!({ "path": "." }));
    let view = m.tool("workspace_snapshot", json!({}));
    assert_eq!(view["isError"], false, "{view}");
    let seen = m.tool("workspace_observe", ask.clone()).to_string();
    assert!(seen.contains("may only read the model"), "{seen}");
    assert!(!ran.exists(), "{seen}");

    let mut m = Mcp::start(dir.path(), &["--headless", "--allow", "run"], config.path());
    m.tool("project_open", json!({ "path": "." }));
    let seen = m.tool("workspace_observe", ask).to_string();
    assert!(!seen.contains("may only read the model"), "{seen}");
    assert!(ran.exists(), "{seen}");
}

/// The 3D view's legend and labels as tools (`model.view_hints` and the edits): reading is allowed headless, an edit is refused without
/// `--allow edit`, and with it only the view's comment lines change.
#[test]
fn the_legend_and_label_tools_read_headless_and_edit_only_with_allow_edit() {
    let model = aa4();
    let file = model.path().join("AA4-Combined.nlogox");
    let before = std::fs::read_to_string(&file).unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut m = Mcp::start(model.path(), &["--headless", "--no-netlogo"], config.path());
    let opened = m.tool("project_open", json!({ "path": "." }));
    assert_eq!(opened["isError"], false, "{opened}");
    let hints = m.tool("model_view_hints", json!({}));
    assert_eq!(hints["isError"], false, "{hints}");
    assert_eq!(
        hints["structuredContent"]["hints"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    let add = json!({ "hint": { "kind": "place", "x": 10.0, "y": 20.0, "label": "Old mound", "note": "A raised platform." } });
    let refused = m.tool("model_add_view_hint", add.clone());
    assert_eq!(refused["isError"], true);
    assert!(
        refused["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("refused"),
        "{refused}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        before,
        "a refused call leaves the file byte for byte as it was"
    );
    drop(m);

    // With edits allowed: a guarded call is refused with its reason, a good one adds one comment line and nothing else.
    let mut m = Mcp::start(
        model.path(),
        &["--headless", "--no-netlogo", "--allow", "edit"],
        config.path(),
    );
    let opened = m.tool("project_open", json!({ "path": "." }));
    assert_eq!(opened["isError"], false, "{opened}");
    let bad = m.tool("model_add_view_hint", json!({ "hint": { "kind": "count", "label": "x", "part": "ask patches [ die ]", "whole": "count patches" } }));
    assert_eq!(bad["isError"], true);
    assert!(
        bad["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("only read"),
        "{bad}"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    let ok = m.tool("model_add_view_hint", add);
    assert_eq!(ok["isError"], false, "{ok}");
    let after = std::fs::read_to_string(&file).unwrap();
    assert_ne!(after, before);
    assert!(after.contains("@view3d-place 10 20 \"Old mound\" \"A raised platform.\""));
    // The model's code without the view's comment lines is what it was; and the file outside its code is byte for byte as it was.
    let code_of = |t: &str| {
        logos_nlogox::Nlogox::parse(t.to_owned())
            .unwrap()
            .code()
            .unwrap()
    };
    let strip = |c: String| {
        c.split('\n')
            .filter(|l| {
                let tag = l.trim_start().trim_start_matches(';').trim_start();
                !(tag.starts_with("@logos:view3d") || tag.starts_with("@view3d"))
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let (code_before, code_after) = (code_of(&before), code_of(&after));
    assert_eq!(
        strip(code_after.clone()),
        strip(code_before.clone()),
        "only the view's comment line was added"
    );
    assert_eq!(
        after.replacen(&code_after, "", 1),
        before.replacen(&code_before, "", 1),
        "nothing outside the code changed"
    );
    let again = m.tool("model_view_hints", json!({}));
    assert_eq!(again["structuredContent"]["hints"][0]["label"], "Old mound");
}

/// Headless without NetLogo, as in `logos serve`, code without extensions is parsed with
/// Logos's own primitive table. The table has no extensions' primitives, so code with
/// extensions is still parsed only for its declarations and procedures.
#[test]
fn headless_without_netlogo_code_without_extensions_uses_logos_own_table() {
    let models = two_models();
    let config = tempfile::tempdir().unwrap();
    let mut m = Mcp::start(
        models.path(),
        &["--headless", "--no-netlogo"],
        config.path(),
    );
    let opened = m.tool("project_open", json!({ "path": "plain.nlogox" }));
    assert_eq!(opened["isError"], false, "{opened}");
    let mut returns = |model: &str| {
        let outline = m.tool("model_outline", json!({ "model": model }));
        outline["structuredContent"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == "n")
            .expect("n in the outline")["returns"]
            .clone()
    };
    assert_eq!(returns("plain.nlogox"), "number");
    assert_eq!(returns("gis.nlogox"), Value::Null);
}

/// With a server running on the folder, calls go to it as an `mcp` client.
#[test]
fn through_a_running_server() {
    let model = aa4();
    let config = tempfile::tempdir().unwrap();
    let mut serve = Command::new(env!("CARGO_BIN_EXE_logos"))
        .args(["serve"])
        .arg(model.path())
        .args(["--no-netlogo", "--allow", "edit"])
        .env("LOGOS_CONFIG_DIR", config.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let dir: PathBuf = config.path().join("api");
    let start = Instant::now();
    while logos_api::connection::list(&dir).is_empty() {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "no connection file"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut m = Mcp::start(model.path(), &["--no-netlogo"], config.path());
    m.tool("project_open", json!({ "path": "." }));
    let r = m.tool("model_set_info", json!({ "info": "Set by logos mcp." }));
    assert_eq!(r["isError"], false, "{r}");
    let on_disk = std::fs::read_to_string(model.path().join("AA4-Combined.nlogox")).unwrap();
    assert!(on_disk.contains("Set by logos mcp."));
    // The server's Activity names the client.
    let activity = m.tool("activity_read", json!({}));
    assert!(
        activity["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("mcp-test")
    );
    let _ = serve.kill();
    let _ = serve.wait();
}
