//! The `llm-and-publishing` switch in the `logos` program: the subcommand behind `llm-and-publishing` exists
//! only in a build with the feature, and is in no build's usage text.

use std::process::Command;

fn logos(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_logos"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn the_gated_subcommand_follows_the_feature() {
    let out = logos(&["build-features"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    if cfg!(feature = "llm-and-publishing") {
        assert!(out.status.success());
        assert_eq!(stdout.trim(), "llm-and-publishing");
    } else {
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("unknown command"));
    }
}

#[test]
fn no_build_lists_the_gated_subcommand_in_its_usage() {
    let out = logos(&["help"]);
    let usage = String::from_utf8_lossy(&out.stdout);
    assert!(!usage.contains("build-features"));
    assert!(!usage.contains("publish"));
}

#[test]
fn publishing_follows_the_feature() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("M.nlogox"),
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<model version=\"NetLogo 7.0.4\"><code><![CDATA[to setup end]]></code><widgets></widgets><info></info></model>
",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("logos.toml"),
        "[project]
model = \"M.nlogox\"

[[authors]]
name = \"Ada Lovelace\"

[publication]
title = \"M\"
license = \"MIT\"
",
    )
    .unwrap();
    let folder = dir.path().to_str().unwrap();
    let out = logos(&["publish", folder, "--form", "both", "--date", "2026-11-02"]);
    if cfg!(feature = "llm-and-publishing") {
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            stdout.contains("Still to choose before publishing: description"),
            "{stdout}"
        );
        for p in [
            "publish/m-1.0.0-comses/codemeta.json",
            "publish/m-1.0.0-ro-crate/ro-crate-metadata.json",
            "publish/m-1.0.0-comses-checklist.md",
        ] {
            assert!(dir.path().join(p).is_file(), "{p}");
        }
        let converted = dir.path().join("converted");
        let out = logos(&[
            "publish",
            "convert",
            dir.path()
                .join("publish/m-1.0.0-ro-crate")
                .to_str()
                .unwrap(),
            "--out",
            converted.to_str().unwrap(),
        ]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            converted
                .join("m-1.0.0-comses/results/manifest-sha256.txt")
                .is_file()
        );
    } else {
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("unknown command"));
        assert!(!dir.path().join("publish").exists());
    }
}
