//! The build id the replay manifest records: `LOGOS_COMMIT` (the same build-time mechanism
//! `logos --version` uses, shared from logos-cli) and `LOGOS_VERSION`, the program's version
//! (logos-cli's, which is what `logos --version` prints; the environment variable `LOGOS_VERSION`
//! overrides it for a build without that crate's manifest).

include!("../logos-cli/build_commit.rs");

fn main() {
    emit_commit();
    println!("cargo:rerun-if-env-changed=LOGOS_VERSION");
    println!("cargo:rerun-if-changed=../logos-cli/Cargo.toml");
    let version = std::env::var("LOGOS_VERSION")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| {
            let toml = std::fs::read_to_string("../logos-cli/Cargo.toml").ok()?;
            let line = toml
                .lines()
                .find(|l| l.trim_start().starts_with("version = \""))?;
            Some(line.split('"').nth(1)?.to_owned())
        })
        .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap());
    println!("cargo:rustc-env=LOGOS_VERSION={version}");
}
