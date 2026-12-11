//! `logos run --strict`: a run that finishes with runtime errors exits 1, where without the
//! flag it exits 0 as NetLogo's BehaviorSpace does. The output and the files are the same
//! either way.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// `go` fails on its second call, so each run ends with a runtime error after tick 2.
const MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[to setup
  clear-all
  create-turtles 3
  reset-ticks
end
to go
  tick
  if ticks = 2 [ error "boom" ]
end]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" minPxcor="-5" maxPxcor="5" minPycor="-5" maxPycor="5" wrappingAllowedX="true" wrappingAllowedY="true"></view>
  </widgets>
  <info></info>
  <experiments>
    <experiment name="fails" repetitions="2" sequentialRunOrder="true" runMetricsEveryStep="true" timeLimit="5">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>count turtles</metric></metrics>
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

fn run(dir: &Path, out: &Path, strict: bool) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_logos"));
    c.args(["run", "fails"]).arg(dir).arg("--workers").arg("1");
    c.arg("--out").arg(out);
    if strict {
        c.arg("--strict");
    }
    c.env("LOGOS_NETLOGO_HOME", dir.join("no-netlogo"));
    c.output().unwrap()
}

/// The text of a results file without the lines that hold the date, time or the folder.
fn stable(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| !l.contains("20") || l.starts_with("\"1\"") || l.starts_with("\"2\""))
        .collect::<Vec<_>>()
        .join("\n")
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path().strip_prefix(dir).unwrap().to_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn strict_fails_a_run_with_runtime_errors_and_changes_nothing_else() {
    let dir = project();
    let plain_out = dir.path().join("plain");
    let strict_out = dir.path().join("strict");
    let plain = run(dir.path(), &plain_out, false);
    let strict = run(dir.path(), &strict_out, true);
    let plain_text = String::from_utf8_lossy(&plain.stdout).into_owned();
    assert!(plain.status.success(), "{plain_text}");
    assert!(plain_text.contains("with runtime errors"), "{plain_text}");
    assert_eq!(strict.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&strict.stderr);
    assert!(stderr.contains("--strict"), "{stderr}");
    // Everything but the paths and the timing is the same with the flag.
    let strip = |s: &str, folder: &Path| {
        s.replace(&folder.display().to_string(), "OUT")
            .lines()
            .map(|l| match l.find(" run(s) done in ") {
                Some(i) => format!("{}{}", &l[..i], l[i..].split_once(" s").map_or("", |x| x.1)),
                None => l.to_owned(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(
        strip(&plain_text, &plain_out),
        strip(&String::from_utf8_lossy(&strict.stdout), &strict_out)
    );
    assert_eq!(files(&plain_out), files(&strict_out));
    assert_eq!(
        stable(&plain_out.join("table.csv")),
        stable(&strict_out.join("table.csv"))
    );
}

#[test]
fn strict_exits_0_when_no_run_has_errors() {
    let dir = project();
    let fixed = MODEL.replace("if ticks = 2 [ error \"boom\" ]", "if ticks = 2 [ ]");
    std::fs::write(dir.path().join("m.nlogox"), fixed).unwrap();
    let o = run(dir.path(), &dir.path().join("ok"), true);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}
