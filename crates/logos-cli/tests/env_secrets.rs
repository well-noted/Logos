//! `logos run` on a machine with no credential store: secrets the project declares and the
//! environment already holds need no store, so no passphrase is asked for; a required secret
//! with no value anywhere is still an error.

use std::path::Path;
use std::process::{Command, Output};

const MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[;; Mentions anthropic, so the run counts language model calls and reads the secrets.
to setup
  clear-all
  reset-ticks
end
to go
  tick
end]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" minPxcor="-5" maxPxcor="5" minPycor="-5" maxPycor="5" wrappingAllowedX="true" wrappingAllowedY="true"></view>
  </widgets>
  <info></info>
  <experiments>
    <experiment name="ticks" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="3">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>ticks</metric></metrics>
    </experiment>
  </experiments>
</model>"#;

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("m.nlogox"), MODEL).unwrap();
    std::fs::write(
        dir.path().join("logos.toml"),
        "[project]\nmodel = \"m.nlogox\"\n\n[engine]\nkind = \"native\"\n\n\
         [secrets]\nrequired = [\"LOGOS_TEST_REQUIRED_KEY\"]\n",
    )
    .unwrap();
    dir
}

/// A run with no credential store (the file store is forced, in a folder where no file
/// exists), no passphrase, and no terminal.
fn run(dir: &Path, key: Option<&str>) -> Output {
    let config = dir.join("config");
    let mut c = Command::new(env!("CARGO_BIN_EXE_logos"));
    c.arg("run")
        .arg("ticks")
        .arg(dir)
        .env("LOGOS_CONFIG_DIR", &config)
        .env("LOGOS_SECRETS_STORE", "file")
        .env("LOGOS_SECRETS_FILE", config.join("secrets.bin"))
        .env_remove("LOGOS_SECRETS_PASSPHRASE")
        .env_remove("LOGOS_PRIMITIVES")
        .env("LOGOS_NETLOGO_HOME", dir.join("no-netlogo"))
        .stdin(std::process::Stdio::null());
    match key {
        Some(v) => c.env("LOGOS_TEST_REQUIRED_KEY", v),
        None => c.env_remove("LOGOS_TEST_REQUIRED_KEY"),
    };
    c.output().unwrap()
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn a_secret_in_the_environment_needs_no_store_file_and_no_passphrase() {
    let dir = project();
    let out = run(dir.path(), Some("test-value"));
    assert!(out.status.success(), "{}", text(&out));
    assert!(!text(&out).contains("passphrase"), "{}", text(&out));
    assert!(!dir.path().join("config/secrets.bin").exists());
}

#[test]
fn a_required_secret_with_no_value_is_still_an_error() {
    let dir = project();
    let out = run(dir.path(), None);
    assert!(!out.status.success(), "{}", text(&out));
    let t = text(&out);
    assert!(
        t.contains("the required secret LOGOS_TEST_REQUIRED_KEY has no value"),
        "{t}"
    );
    assert!(!t.contains("passphrase"), "{t}");
}
