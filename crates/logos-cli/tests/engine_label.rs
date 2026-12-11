//! `logos check` prints the model's engine label and its reason.

use std::path::Path;
use std::process::Command;

fn check(model: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("m.nlogox"), model).unwrap();
    std::fs::write(
        dir.path().join("logos.toml"),
        "[project]\nmodel = \"m.nlogox\"\n\n[engine]\nkind = \"native\"\n",
    )
    .unwrap();
    let config = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_logos"))
        .args(["check", "--no-derive"])
        .arg(dir.path())
        .env("LOGOS_NO_NETLOGO", "1")
        .env("LOGOS_CONFIG_DIR", config.path())
        .env_remove("LOGOS_PRIMITIVES")
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

fn fire() -> String {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/conformance-models/Sample Models/Earth Science/Fire.nlogox");
    std::fs::read_to_string(file).unwrap()
}

#[test]
fn check_says_verified_for_a_conformance_model() {
    let text = check(&fire());
    assert!(text.contains("Engine label: Verified: "), "{text}");
}

#[test]
fn check_says_supported_for_an_edited_model() {
    let text = check(&(fire() + "\n"));
    assert!(text.contains("Engine label: Supported: "), "{text}");
}

#[test]
fn check_says_supported_for_a_model_using_random_gamma() {
    let model = fire().replacen(
        "to setup",
        "to gamma-draw
  print random-gamma 1 1
end

to setup",
        1,
    );
    let text = check(&model);
    assert!(text.contains("Engine label: Supported: "), "{text}");
}

#[test]
fn check_names_the_primitive_that_makes_a_model_netlogo_only() {
    let model = fire().replacen(
        "to setup",
        "to client-plot
  __hubnet-create-client
end

to setup",
        1,
    );
    let text = check(&model);
    assert!(
        text.contains("Engine label: NetLogo only: uses the primitive `__hubnet-create-client`"),
        "{text}"
    );
}
