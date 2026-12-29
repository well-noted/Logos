//! A machine with neither NetLogo nor Java: `logos` runs with
//! NetLogo hidden from its process (`LOGOS_NO_NETLOGO`, which no install search gets past),
//! with no Java on its path and none named, and a project on the native engine can be checked,
//! run as an experiment on four workers, and opened, set up, run, observed and drawn through
//! `logos mcp`.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

const MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ moved ]
to setup
  clear-all
  create-turtles 30 [ setxy random-xcor random-ycor set color red ]
  reset-ticks
end
to go
  ask turtles [ fd 1 set moved moved + 1 ]
  tick
end]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" minPxcor="-5" maxPxcor="5" minPycor="-5" maxPycor="5" wrappingAllowedX="true" wrappingAllowedY="true"></view>
  </widgets>
  <info></info>
  <experiments>
    <experiment name="count" repetitions="8" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="5">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>moved</metric></metrics>
    </experiment>
  </experiments>
</model>"#;

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("m.nlogox"), MODEL).unwrap();
    std::fs::write(
        dir.path().join("logos.toml"),
        "[project]\nmodel = \"m.nlogox\"\n\n[engine]\nkind = \"native\"\n",
    )
    .unwrap();
    dir
}

/// The path without any folder that holds a Java runtime or is part of a NetLogo install.
fn path_without_java() -> OsString {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let kept: Vec<PathBuf> = std::env::split_paths(&path)
        .filter(|d| {
            let java = ["java", "java.exe", "javaw.exe"]
                .iter()
                .any(|j| d.join(j).exists());
            !java && !d.to_string_lossy().contains("NetLogo")
        })
        .collect();
    std::env::join_paths(kept).unwrap()
}

/// `logos` with NetLogo and Java hidden from it.
fn logos(dir: &Path, config: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_logos"));
    c.current_dir(dir)
        .env("LOGOS_NO_NETLOGO", "1")
        .env("LOGOS_CONFIG_DIR", config)
        .env("PATH", path_without_java())
        .env_remove("LOGOS_NETLOGO_HOME")
        .env_remove("LOGOS_JAVA")
        .env_remove("JAVA_HOME")
        .env_remove("LOGOS_BRIDGE_JAR")
        .env_remove("LOGOS_PRIMITIVES");
    c
}

#[test]
fn the_process_finds_neither_netlogo_nor_java() {
    assert!(
        std::env::split_paths(&path_without_java())
            .all(|d| !d.join("java.exe").exists() && !d.join("java").exists())
    );
}

#[test]
fn a_native_project_checks_and_runs_its_experiment_without_netlogo() {
    let dir = project();
    let config = tempfile::tempdir().unwrap();
    let out = logos(dir.path(), config.path())
        .args(["check"])
        .arg(dir.path())
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("native engine"), "{text}");

    let out = logos(dir.path(), config.path())
        .args(["run", "count", "--workers", "4"])
        .arg(dir.path())
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}");
    let results = dir.path().join("results");
    let folder = std::fs::read_dir(&results)
        .unwrap()
        .flatten()
        .next()
        .expect("a results folder")
        .path();
    let table = std::fs::read_to_string(folder.join("table.csv")).unwrap();
    assert!(
        table.contains("Experiment results (Logos native-"),
        "{table}"
    );
    // Eight runs of five steps, each moving 30 turtles a step: 150.
    let rows: Vec<&str> = table.lines().filter(|l| l.ends_with("\"150\"")).collect();
    assert_eq!(rows.len(), 8, "{table}");
}

#[test]
fn without_netlogo_the_default_engine_says_how_to_use_the_native_one() {
    let dir = project();
    std::fs::write(
        dir.path().join("logos.toml"),
        "[project]\nmodel = \"m.nlogox\"\n",
    )
    .unwrap();
    let config = tempfile::tempdir().unwrap();
    for args in [&["check"][..], &["run", "count"][..]] {
        let out = logos(dir.path(), config.path())
            .args(args)
            .arg(dir.path())
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{text}");
        assert!(text.contains("--engine native"), "{text}");
    }
    let out = logos(dir.path(), config.path())
        .args(["run", "count", "--engine", "native"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success());
}

#[test]
fn logos_mcp_runs_a_native_model_without_netlogo() {
    let dir = project();
    let config = tempfile::tempdir().unwrap();
    let mut child = logos(dir.path(), config.path())
        .arg("mcp")
        .arg(dir.path())
        .args(["--headless", "--allow", "run"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut next = 1;
    let mut tool = |name: &str, arguments: Value| -> Value {
        let msg = json!({
            "jsonrpc": "2.0", "id": next, "method": "tools/call",
            "params": {
                "name": name, "arguments": arguments,
                "_meta": {
                    "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                    "io.modelcontextprotocol/clientCapabilities": {},
                    "io.modelcontextprotocol/clientInfo": { "name": "no-netlogo", "version": "1" },
                },
            },
        });
        next += 1;
        writeln!(stdin, "{msg}").unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).expect("an MCP message");
        v["result"].clone()
    };
    let opened = tool("project_open", json!({ "path": "." }));
    assert_eq!(opened["isError"], false, "{opened}");
    let setup = tool(
        "workspace_command",
        json!({ "command": "random-seed 1 setup" }),
    );
    assert_eq!(setup["isError"], false, "{setup}");
    let run = tool("workspace_run", json!({ "ticks": 10 }));
    assert_eq!(run["isError"], false, "{run}");
    let seen = tool(
        "workspace_observe",
        json!({ "reporters": ["ticks", "moved"] }),
    );
    assert_eq!(seen["isError"], false, "{seen}");
    let text = seen.to_string();
    assert!(text.contains("300"), "{text}");
    // The view, drawn by the native engine (`export-view`), as a PNG.
    let view = tool("workspace_snapshot", json!({}));
    assert_eq!(view["isError"], false, "{view}");
    // A PNG file starts with these bytes, which base64 writes as "iVBOR".
    let png = view["structuredContent"]["pngBase64"]
        .as_str()
        .unwrap_or("");
    assert!(png.starts_with("iVBOR"), "{view}");
    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
}
