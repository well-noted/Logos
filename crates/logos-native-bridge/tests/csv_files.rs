//! The `csv` extension's files, byte for byte, on the native engine (`prims/data.rs`) against
//! NetLogo 7.0.4 (FISHCODE: a `ByDay_*.csv` NetLogo wrote with CR LF line breaks, the last row's
//! too).
//!
//! What NetLogo 7.0.4 does:
//!
//! - `csv:to-file` ends every row, the last included, with the platform's line separator:
//!   CR LF on Windows, LF on Linux. A value that holds a line break is quoted and keeps it as it
//!   is (LF stays LF, CR LF stays CR LF) on both. No rows, no bytes; an empty row is a line
//!   separator alone.
//! - `csv:to-string` and `csv:to-row` do not depend on the platform: rows are joined by LF, with
//!   none after the last.
//! - `csv:from-file` and `csv:from-string` read CR LF, LF and CR alike, with or without a break
//!   after the last row, and skip empty lines; a line of spaces is a row of one field.
//!
//! The first two tests need no NetLogo (the bytes are the recorded ones); the last needs NetLogo
//! 7.0.4 and the bridge jar (`LOGOS_BRIDGE_JAR`) and compares the two engines on this machine:
//! `cargo test -p logos-native-bridge --test csv_files -- --ignored`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

const CODE: &str = "extensions [ csv ]\nto make\n  clear-all\nend";

/// A case: its name, the rows as NetLogo code, and the delimiter if not a comma.
type Write = (&'static str, &'static str, Option<&'static str>);

const WRITES: &[Write] = &[
    ("w1", r#"[[1 2] ["a b" "c,d"] [3 4]]"#, None),
    ("w2", "[[1]]", None),
    ("w3", "[]", None),
    (
        "w4",
        r#"(list (list (word "a" "\n" "b") 2) (list "q\"x" "p\r\nq"))"#,
        None,
    ),
    ("w5", "[[1 2] [3 4]]", Some(";")),
    ("w6", "[[]]", None),
    ("w7", "[[1 2] [] [3]]", None),
];

/// What NetLogo 7.0.4 wrote for each of [`WRITES`], on Windows and on Linux.
const WINDOWS: &[(&str, &[u8])] = &[
    ("w1", b"1,2\r\na b,\"c,d\"\r\n3,4\r\n"),
    ("w2", b"1\r\n"),
    ("w3", b""),
    ("w4", b"\"a\nb\",2\r\n\"q\"\"x\",\"p\r\nq\"\r\n"),
    ("w5", b"1;2\r\n3;4\r\n"),
    ("w6", b"\r\n"),
    ("w7", b"1,2\r\n\r\n3\r\n"),
];

const LINUX: &[(&str, &[u8])] = &[
    ("w1", b"1,2\na b,\"c,d\"\n3,4\n"),
    ("w2", b"1\n"),
    ("w3", b""),
    ("w4", b"\"a\nb\",2\n\"q\"\"x\",\"p\r\nq\"\n"),
    ("w5", b"1;2\n3;4\n"),
    ("w6", b"\n"),
    ("w7", b"1,2\n\n3\n"),
];

/// Files to read, as bytes, and what NetLogo 7.0.4 read from each (as `word` shows it).
const READS: &[(&str, &[u8], &str)] = &[
    ("r_crlf_final", b"1,2\r\n3,4\r\n", "[[1 2] [3 4]]"),
    ("r_crlf_nofinal", b"1,2\r\n3,4", "[[1 2] [3 4]]"),
    ("r_lf_final", b"1,2\n3,4\n", "[[1 2] [3 4]]"),
    ("r_lf_nofinal", b"1,2\n3,4", "[[1 2] [3 4]]"),
    ("r_cr_only", b"1,2\r3,4\r", "[[1 2] [3 4]]"),
    (
        "r_mixed",
        b"1,2\r\n3,4\n5,6\r7,8",
        "[[1 2] [3 4] [5 6] [7 8]]",
    ),
    ("r_blank_mid", b"1,2\n\n3,4\n", "[[1 2] [3 4]]"),
    ("r_blank_end", b"1,2\n3,4\n\n", "[[1 2] [3 4]]"),
    ("r_q_crlf", b"\"a\r\nb\",2\r\n3,4\r\n", "[[a\r\nb 2] [3 4]]"),
    ("r_q_lf", b"\"a\nb\",2\n3,4\n", "[[a\nb 2] [3 4]]"),
    ("r_q_cr", b"\"y\rz\",1\n", "[[y\rz 1]]"),
    (
        "r_q_blank",
        b"a,\"b\r\n\r\nc\"\r\nd\r\n",
        "[[a b\r\n\r\nc] [d]]",
    ),
    ("r_empty", b"", "[]"),
    ("r_only_nl", b"\n", "[]"),
    ("r_trail_comma", b"1,2,\n3,4,\n", "[[1 2 ] [3 4 ]]"),
    ("r_spaces", b" 1 , true ,x y\n", "[[ 1   true  x y]]"),
    ("r_spaces_line", b"1,2\n \n3\n", "[[1 2] [ ] [3]]"),
];

fn model() -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{CODE}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-16" height="439" showTickCounter="true" patchSize="13.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="16" updateMode="1" maxPxcor="16" minPxcor="-16"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("logos-csv-files-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A path as NetLogo code takes it: forward slashes, in quotes.
fn quoted(path: &Path) -> String {
    format!("\"{}\"", path.display().to_string().replace('\\', "/"))
}

/// Each of [`WRITES`] written to `dir` by the bridge's engine, as bytes.
fn written(bridge: &Bridge, dir: &Path) -> Vec<(String, Vec<u8>)> {
    let ws = bridge.open_string(&model()).expect("open").workspace;
    let mut out = Vec::new();
    for (name, rows, delimiter) in WRITES {
        let file = dir.join(format!("{name}.csv"));
        let _ = std::fs::remove_file(&file);
        let command = match delimiter {
            Some(d) => format!("(csv:to-file {} {rows} \"{d}\")", quoted(&file)),
            None => format!("csv:to-file {} {rows}", quoted(&file)),
        };
        bridge
            .command_with_timeout(ws, &command, Duration::from_secs(60))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        out.push(((*name).to_owned(), std::fs::read(&file).expect("the file")));
    }
    let _ = bridge.dispose(ws);
    out
}

/// What the bridge's engine reads from each of [`READS`] (placed in `dir`), as `word` shows it.
fn read(bridge: &Bridge, dir: &Path) -> Vec<Json> {
    let ws = bridge.open_string(&model()).expect("open").workspace;
    let mut reporters = Vec::new();
    for (name, bytes, _) in READS {
        let file = dir.join(format!("{name}.csv"));
        std::fs::write(&file, bytes).unwrap();
        reporters.push(format!("word csv:from-file {}", quoted(&file)));
    }
    let observed = bridge
        .call(
            "workspace.observe",
            json!({ "workspace": ws, "reporters": reporters }),
            Duration::from_secs(60),
        )
        .expect("observe");
    let _ = bridge.dispose(ws);
    observed["values"].as_array().unwrap().clone()
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn csv_to_file_writes_the_platforms_line_separator_after_every_row() {
    let dir = scratch("native-write");
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let want = if cfg!(windows) { WINDOWS } else { LINUX };
    let got = written(&bridge, &dir);
    for ((name, bytes), (want_name, want_bytes)) in got.iter().zip(want) {
        assert_eq!(name.as_str(), *want_name);
        assert_eq!(
            bytes.as_slice(),
            *want_bytes,
            "{name}: native wrote {:?}, NetLogo wrote {:?}",
            String::from_utf8_lossy(bytes),
            String::from_utf8_lossy(want_bytes)
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn csv_from_file_reads_line_breaks_as_netlogo_does() {
    let dir = scratch("native-read");
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = read(&bridge, &dir);
    for (value, (name, _, want)) in got.iter().zip(READS) {
        assert_eq!(
            value["ok"].as_str(),
            Some(*want),
            "{name}: native read {value}"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar (LOGOS_BRIDGE_JAR)"]
fn csv_files_are_the_same_bytes_as_netlogo_on_this_platform() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let netlogo = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    let native = logos_native_bridge::start().expect("the native bridge");
    let (a, b) = (scratch("nl-write"), scratch("native-write2"));
    assert_eq!(written(&netlogo, &a), written(&native, &b), "csv:to-file");
    let (a, b) = (scratch("nl-read"), scratch("native-read2"));
    assert_eq!(read(&netlogo, &a), read(&native, &b), "csv:from-file");
    let _ = netlogo.shutdown();
}
