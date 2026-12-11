//! `cargo xtask licenses`: the dependency part of `THIRD-PARTY-NOTICES.md`, generated from
//! `cargo metadata` and `app/package-lock.json`, and a check that every licence is on the
//! allowed list.
//!
//! The hand-written part of the file stays; only the text between the two marker lines is
//! replaced. `licenses --check` fails when a dependency's licence is not allowed or when the
//! file is not what the command would write now. This is a list, not legal advice: which
//! licences are allowed is a choice for the maintainer and the reviewer.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::license_texts;

/// The license bundle the installer ships, at the repository root.
pub const BUNDLE_FILE: &str = "THIRD-PARTY-LICENSES.txt";

const BEGIN: &str = "<!-- BEGIN GENERATED: dependencies (cargo xtask licenses; do not edit) -->";
const END: &str = "<!-- END GENERATED: dependencies -->";

/// Licences that need no remark. A dependency is in order when its expression can be met with
/// these alone (`MIT OR LGPL-2.1-or-later` can: choose MIT).
const PERMISSIVE: &[&str] = &[
    "0BSD",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "BSL-1.0",
    "CC0-1.0",
    "ISC",
    "MIT",
    "MIT-0",
    "Unicode-3.0",
    "Unlicense",
    "Zlib",
];

/// Licences that are allowed but each use is listed under "needing attention": a file-level
/// copyleft (MPL-2.0), a font licence with its own notice (OFL-1.1), a data licence
/// (CDLA-Permissive-2.0).
const NOTED: &[&str] = &["CDLA-Permissive-2.0", "MPL-2.0", "OFL-1.1"];

/// Direct dependencies of the Python client (`python/pyproject.toml`), whose licences are
/// recorded by hand because no Python environment is read: the client is not part of the
/// shipped binaries. Checked against the same lists.
const PYTHON: &[(&str, &str, &str)] = &[
    ("websockets", ">=13", "BSD-3-Clause"),
    ("typing_extensions", ">=4.6, Python < 3.11", "PSF-2.0"),
    ("pyarrow", ">=14, optional", "Apache-2.0"),
    ("pandas", ">=2, optional", "BSD-3-Clause"),
];

/// Licences recorded by hand for Python that are not in the lists above.
const PYTHON_NOTED: &[&str] = &["PSF-2.0"];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pkg {
    pub name: String,
    pub version: String,
    pub license: Option<String>,
    /// Rust crates: the folder of the package's source (not set for npm packages).
    pub dir: Option<std::path::PathBuf>,
    /// Rust crates: the manifest's `license-file`, relative to `dir`.
    pub license_file: Option<String>,
    /// Rust crates: the manifest's `repository`.
    pub repository: Option<String>,
    /// Rust crates: the manifest's `authors`.
    pub authors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Met with permissive licences alone.
    Plain,
    /// Met only with a noted licence.
    Noted,
    /// Not met, or no licence given.
    Refused,
}

pub fn run(args: &[&str]) -> Result<bool> {
    let check = match args {
        [] => false,
        ["--check"] => true,
        _ => bail!("usage: cargo xtask licenses [--check]"),
    };
    let root = crate::repo_root();
    let rust = rust_packages(&root)?;
    let npm = npm_packages(&root.join("app").join("package-lock.json"))?;

    let mut problems = refused(&rust, "Rust crate");
    problems.extend(refused(&npm, "npm package"));
    for (name, _, license) in PYTHON {
        if !(PYTHON_NOTED.contains(license) || standing(license, false) != Standing::Refused) {
            problems.push(format!(
                "Python package {name}: licence {license} is not allowed"
            ));
        }
    }
    for p in &problems {
        println!("{p}");
    }

    let notices = root.join("THIRD-PARTY-NOTICES.md");
    let current = std::fs::read_to_string(&notices)
        .with_context(|| format!("reading {}", notices.display()))?
        .replace("\r\n", "\n");
    let wanted = replace_generated(&current, &generate(&rust, &npm))?;

    // The license texts: read from the package sources, one bundle for the installer.
    let lock: Value = serde_json::from_str(&std::fs::read_to_string(
        root.join("app").join("package-lock.json"),
    )?)?;
    let mut found = license_texts::rust_found(&rust);
    found.extend(license_texts::npm_found(
        &root,
        &license_texts::npm_sources(&lock)?,
    )?);
    license_texts::supply_standard(&mut found, &rust);
    let gaps: Vec<String> = license_texts::missing(&found)
        .iter()
        .map(|f| {
            format!(
                "{} {} {}: no license or notice file found",
                f.eco, f.name, f.version
            )
        })
        .collect();
    for g in &gaps {
        println!("{g}");
    }
    problems.extend(gaps);
    let bundle_path = root.join(BUNDLE_FILE);
    let bundle = license_texts::bundle(&rust, &npm, &found, &current)?;
    let bundle_now = std::fs::read_to_string(&bundle_path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    if check {
        let mut ok = problems.is_empty();
        if bundle != bundle_now {
            println!("{BUNDLE_FILE} is out of date: run `cargo xtask licenses` and commit it");
            ok = false;
        }
        if wanted != current {
            println!(
                "THIRD-PARTY-NOTICES.md is out of date: run `cargo xtask licenses` and commit it"
            );
            ok = false;
        }
        if ok {
            println!(
                "Licences in order: {} Rust crates, {} npm packages.",
                rust.len(),
                npm.len()
            );
        }
        return Ok(ok);
    }
    if bundle != bundle_now {
        std::fs::write(&bundle_path, &bundle)
            .with_context(|| format!("writing {}", bundle_path.display()))?;
        println!("Wrote {BUNDLE_FILE}.");
    }
    if wanted != current {
        std::fs::write(&notices, &wanted)
            .with_context(|| format!("writing {}", notices.display()))?;
        println!(
            "Wrote the dependency part of THIRD-PARTY-NOTICES.md ({} Rust crates, {} npm packages).",
            rust.len(),
            npm.len()
        );
    } else {
        println!("THIRD-PARTY-NOTICES.md is up to date.");
    }
    Ok(problems.is_empty())
}

/// The shipped Rust crates: what the workspace's programs (everything but xtask) reach through
/// normal and build dependencies with the default features, on every target, not the
/// workspace's own crates.
fn rust_packages(root: &Path) -> Result<Vec<Pkg>> {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["metadata", "--format-version", "1", "--locked"])
        .current_dir(root)
        .output()
        .context("running cargo metadata")?;
    if !out.status.success() {
        bail!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let metadata: Value = serde_json::from_slice(&out.stdout).context("reading cargo metadata")?;
    rust_packages_of(&metadata)
}

pub fn rust_packages_of(metadata: &Value) -> Result<Vec<Pkg>> {
    let packages = metadata["packages"].as_array().context("no packages")?;
    let by_id: BTreeMap<&str, &Value> = packages
        .iter()
        .filter_map(|p| Some((p["id"].as_str()?, p)))
        .collect();
    let members: BTreeSet<&str> = metadata["workspace_members"]
        .as_array()
        .context("no workspace_members")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let nodes: BTreeMap<&str, &Value> = metadata["resolve"]["nodes"]
        .as_array()
        .context("no resolve")?
        .iter()
        .filter_map(|n| Some((n["id"].as_str()?, n)))
        .collect();

    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut stack: Vec<&str> = members
        .iter()
        .copied()
        .filter(|id| by_id.get(id).is_some_and(|p| p["name"] != "xtask"))
        .collect();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(node) = nodes.get(id) else { continue };
        for dep in node["deps"].as_array().into_iter().flatten() {
            let kinds = dep["dep_kinds"].as_array();
            let shipped = kinds.is_none_or(|k| k.iter().any(|d| d["kind"] != "dev"));
            if let (true, Some(dep_id)) = (shipped, dep["pkg"].as_str()) {
                stack.push(dep_id);
            }
        }
    }
    let mut out: Vec<Pkg> = seen
        .into_iter()
        .filter(|id| !members.contains(id))
        .filter_map(|id| by_id.get(id))
        .map(|p| Pkg {
            name: p["name"].as_str().unwrap_or("?").to_string(),
            version: p["version"].as_str().unwrap_or("?").to_string(),
            license: p["license"].as_str().map(str::to_string),
            dir: p["manifest_path"]
                .as_str()
                .and_then(|m| Path::new(m).parent().map(Path::to_path_buf)),
            license_file: p["license_file"].as_str().map(str::to_string),
            repository: p["repository"].as_str().map(str::to_string),
            authors: p["authors"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a.as_str().map(str::to_string))
                .collect(),
        })
        .collect();
    sort_pkgs(&mut out);
    Ok(out)
}

/// The npm packages that are not development-only.
fn npm_packages(lock: &Path) -> Result<Vec<Pkg>> {
    let text =
        std::fs::read_to_string(lock).with_context(|| format!("reading {}", lock.display()))?;
    npm_packages_of(&serde_json::from_str(&text).context("reading package-lock.json")?)
}

pub fn npm_packages_of(lock: &Value) -> Result<Vec<Pkg>> {
    let packages = lock["packages"]
        .as_object()
        .context("package-lock.json has no `packages` (lockfileVersion 2 or 3)")?;
    let mut out = Vec::new();
    for (path, p) in packages {
        if path.is_empty() || p["dev"].as_bool() == Some(true) {
            continue;
        }
        let name = path.rsplit("node_modules/").next().unwrap_or(path);
        out.push(Pkg {
            name: name.to_string(),
            version: p["version"].as_str().unwrap_or("?").to_string(),
            license: p["license"].as_str().map(str::to_string),
            ..Pkg::default()
        });
    }
    sort_pkgs(&mut out);
    Ok(out)
}

fn sort_pkgs(v: &mut [Pkg]) {
    v.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
}

/// One line for each package whose licence is not allowed.
pub fn refused(pkgs: &[Pkg], what: &str) -> Vec<String> {
    pkgs.iter()
        .filter_map(|p| match p.license.as_deref() {
            None => Some(format!(
                "{what} {} {}: no licence is given",
                p.name, p.version
            )),
            Some(l) if standing(l, true) == Standing::Refused => Some(format!(
                "{what} {} {}: licence `{l}` is not on the allowed list",
                p.name, p.version
            )),
            Some(_) => None,
        })
        .collect()
}

/// Whether an SPDX expression is met by the permissive licences (`Plain`), by those and the
/// noted ones (`Noted`), or not (`Refused`). With `noted` false a `Noted` result is `Refused`.
pub fn standing(expr: &str, noted: bool) -> Standing {
    if meets(expr, false) {
        Standing::Plain
    } else if noted && meets(expr, true) {
        Standing::Noted
    } else {
        Standing::Refused
    }
}

fn meets(expr: &str, with_noted: bool) -> bool {
    let spaced = expr
        .replace('/', " OR ")
        .replace('(', " ( ")
        .replace(')', " ) ");
    let tokens: Vec<&str> = spaced.split_whitespace().collect();
    let mut pos = 0;
    // An expression that doesn't parse is not met.
    matches!(parse_or(&tokens, &mut pos, with_noted), Some(true)) && pos == tokens.len()
}

fn parse_or(t: &[&str], pos: &mut usize, noted: bool) -> Option<bool> {
    let mut ok = parse_and(t, pos, noted)?;
    while t.get(*pos) == Some(&"OR") {
        *pos += 1;
        let next = parse_and(t, pos, noted)?;
        ok = ok || next;
    }
    Some(ok)
}

fn parse_and(t: &[&str], pos: &mut usize, noted: bool) -> Option<bool> {
    let mut ok = parse_atom(t, pos, noted)?;
    while t.get(*pos) == Some(&"AND") {
        *pos += 1;
        let next = parse_atom(t, pos, noted)?;
        ok = ok && next;
    }
    Some(ok)
}

fn parse_atom(t: &[&str], pos: &mut usize, noted: bool) -> Option<bool> {
    let id = *t.get(*pos)?;
    *pos += 1;
    // `MPL-2.0+` is the old SPDX spelling of "or later"; the license is the one listed.
    let id = id
        .strip_suffix('+')
        .filter(|b| *b == "MPL-2.0")
        .unwrap_or(id);
    match id {
        "(" => {
            let ok = parse_or(t, pos, noted)?;
            if t.get(*pos) == Some(&")") {
                *pos += 1;
                Some(ok)
            } else {
                None
            }
        }
        "OR" | "AND" | "WITH" | ")" => None,
        _ => {
            let ok = PERMISSIVE.contains(&id) || (noted && NOTED.contains(&id));
            if t.get(*pos) == Some(&"WITH") {
                // An exception only widens what the licence allows.
                t.get(*pos + 1)?;
                *pos += 2;
            }
            Some(ok)
        }
    }
}

/// The text between the markers, with the markers.
pub fn generate(rust: &[Pkg], npm: &[Pkg]) -> String {
    let mut s = String::new();
    s.push_str(BEGIN);
    s.push('\n');
    s.push_str(
        "### Dependencies (generated)\n\n\
         Made by `cargo xtask licenses` from `cargo metadata --locked` (the crates the programs in\n\
         `crates/` reach through normal and build dependencies with the default features, which\n\
         include the GPU through `wgpu`, on every target, so more than any one build) and\n\
         `app/package-lock.json` (packages that are not development-only). The licence is what the\n\
         package says. The texts and copyright notices themselves are in `THIRD-PARTY-LICENSES.txt`\n\
         (written by the same command), which goes with every binary build. `cargo xtask licenses\n\
         --check` fails when a licence is not on the allowed list, a package has no license text,\n\
         or either file is out of date. Not legal advice.\n\n",
    );

    let attention: Vec<(&str, &Pkg)> = rust
        .iter()
        .map(|p| ("Rust", p))
        .chain(npm.iter().map(|p| ("npm", p)))
        .filter(|(_, p)| {
            p.license
                .as_deref()
                .is_some_and(|l| standing(l, true) == Standing::Noted)
        })
        .collect();
    s.push_str("#### Needing attention\n\n");
    s.push_str(
        "Allowed, but each is listed because its licence asks for more than a notice: MPL-2.0 is a\n\
         file-level copyleft (the source of those files must stay available, and changes to them\n\
         are shared under it); OFL-1.1 is a font licence with its own notice; CDLA-Permissive-2.0\n\
         is a data licence.\n\n",
    );
    if attention.is_empty() {
        s.push_str("None.\n\n");
    } else {
        for (eco, p) in &attention {
            let _ = writeln!(
                s,
                "- {eco} `{}` {}: {}",
                p.name,
                p.version,
                p.license.as_deref().unwrap_or("")
            );
        }
        s.push('\n');
    }
    let choices: Vec<&Pkg> = rust
        .iter()
        .filter(|p| {
            p.license.as_deref().is_some_and(|l| {
                (l.contains("GPL") || l.contains("MPL")) && standing(l, false) == Standing::Plain
            })
        })
        .collect();
    if !choices.is_empty() {
        s.push_str("Offered under a choice that includes a copyleft licence; the permissive choice is taken:\n\n");
        for p in choices {
            let _ = writeln!(
                s,
                "- Rust `{}` {}: {}",
                p.name,
                p.version,
                p.license.as_deref().unwrap_or("")
            );
        }
        s.push('\n');
    }

    s.push_str("#### The GPU (`wgpu`)\n\n");
    s.push_str(
        "The preview build has the GPU (the `gpu` feature is a default of the app and the CLI).\n\
         `wgpu` and the crates it brings:\n\n",
    );
    for p in rust.iter().filter(|p| {
        p.name.starts_with("wgpu")
            || p.name == "naga"
            || p.name == "pollster"
            || p.name == "gpu-allocator"
    }) {
        let _ = writeln!(
            s,
            "- `{}` {}: {}",
            p.name,
            p.version,
            p.license.as_deref().unwrap_or("(none)")
        );
    }
    s.push('\n');

    s.push_str("#### JVM\n\n");
    s.push_str(
        "The bridge (`bridge/`, GPL-3.0-or-later) is compiled against the jars of an installed\n\
         NetLogo 7.0.4 and uses them at run time from that install; no jar is bundled in it\n\
         (`bridge/build.gradle.kts`, `compileOnly`). NetLogo and the libraries in its install are\n\
         under their own licences, which come with NetLogo. The bridge's tests use JUnit 5\n\
         (EPL-2.0), which is not shipped.\n\n",
    );

    s.push_str("#### Python (the client, `python/`)\n\n");
    s.push_str(
        "Recorded by hand from `python/pyproject.toml` (no Python environment is read); the\n\
         client is not part of the app's binaries.\n\n",
    );
    for (name, req, license) in PYTHON {
        let _ = writeln!(s, "- `{name}` {req}: {license}");
    }
    s.push('\n');

    let mut by_license: BTreeMap<&str, usize> = BTreeMap::new();
    for p in rust {
        *by_license
            .entry(p.license.as_deref().unwrap_or("(none)"))
            .or_default() += 1;
    }
    let _ = writeln!(s, "#### Rust crates ({})\n", rust.len());
    s.push_str("By licence:\n\n");
    for (l, n) in &by_license {
        let _ = writeln!(s, "- {l}: {n}");
    }
    s.push_str("\nAll:\n\n");
    for p in rust {
        let _ = writeln!(
            s,
            "- {} {}: {}",
            p.name,
            p.version,
            p.license.as_deref().unwrap_or("(none)")
        );
    }
    s.push('\n');
    let _ = writeln!(s, "#### npm packages ({})\n", npm.len());
    for p in npm {
        let _ = writeln!(
            s,
            "- {} {}: {}",
            p.name,
            p.version,
            p.license.as_deref().unwrap_or("(none)")
        );
    }
    s.push_str(END);
    s.push('\n');
    s
}

/// `current` with the text between the markers (markers included) replaced by `generated`.
pub fn replace_generated(current: &str, generated: &str) -> Result<String> {
    let start = current
        .find(BEGIN)
        .with_context(|| format!("THIRD-PARTY-NOTICES.md has no line `{BEGIN}`"))?;
    let end = current
        .find(END)
        .with_context(|| format!("THIRD-PARTY-NOTICES.md has no line `{END}`"))?;
    if end < start {
        bail!("the markers in THIRD-PARTY-NOTICES.md are in the wrong order");
    }
    let after = &current[end + END.len()..];
    let after = after.strip_prefix('\n').unwrap_or(after);
    Ok(format!("{}{generated}{after}", &current[..start]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pkg(name: &str, license: Option<&str>) -> Pkg {
        Pkg {
            name: name.into(),
            version: "1.0.0".into(),
            license: license.map(str::to_string),
            ..Pkg::default()
        }
    }

    #[test]
    fn expressions_are_met_by_allowed_licences() {
        for e in [
            "MIT",
            "MIT OR Apache-2.0",
            "MIT/Apache-2.0",
            "Apache-2.0 / MIT",
            "Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT",
            "(MIT OR Apache-2.0) AND Unicode-3.0",
            "MIT OR Apache-2.0 OR LGPL-2.1-or-later",
        ] {
            assert_eq!(standing(e, true), Standing::Plain, "{e}");
        }
    }

    #[test]
    fn noted_licences_are_flagged_not_refused() {
        assert_eq!(standing("MPL-2.0", true), Standing::Noted);
        assert_eq!(standing("OFL-1.1", true), Standing::Noted);
        assert_eq!(standing("MPL-2.0", false), Standing::Refused);
    }

    #[test]
    fn unlisted_licences_are_refused() {
        for e in [
            "GPL-3.0-only",
            "LGPL-2.1-or-later",
            "AGPL-3.0",
            "MIT AND GPL-2.0",
            "CC-BY-NC-4.0",
            "SSPL-1.0",
            "",
            "MIT OR",
            "(MIT",
        ] {
            assert_eq!(standing(e, true), Standing::Refused, "{e}");
        }
    }

    #[test]
    fn a_dependency_with_an_unlisted_licence_fails_the_check() {
        let ok = [pkg("a", Some("MIT")), pkg("b", Some("Apache-2.0 OR MIT"))];
        assert!(refused(&ok, "Rust crate").is_empty());
        let bad = [
            pkg("a", Some("MIT")),
            pkg("copyleft", Some("GPL-3.0-or-later")),
            pkg("unlicensed", None),
        ];
        let problems = refused(&bad, "Rust crate");
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("copyleft") && problems[0].contains("GPL-3.0-or-later"));
        assert!(problems[1].contains("unlicensed") && problems[1].contains("no licence"));
    }

    fn metadata(license: &str) -> Value {
        json!({
            "packages": [
                {"id": "app 0.0.0", "name": "app", "version": "0.0.0", "license": "MIT OR Apache-2.0"},
                {"id": "xtask 0.0.0", "name": "xtask", "version": "0.0.0", "license": "MIT OR Apache-2.0"},
                {"id": "lib 1.0.0", "name": "lib", "version": "1.0.0", "license": "MIT"},
                {"id": "newdep 2.0.0", "name": "newdep", "version": "2.0.0", "license": license},
                {"id": "devonly 1.0.0", "name": "devonly", "version": "1.0.0", "license": "GPL-3.0-only"},
                {"id": "toolonly 1.0.0", "name": "toolonly", "version": "1.0.0", "license": "GPL-3.0-only"}
            ],
            "workspace_members": ["app 0.0.0", "xtask 0.0.0"],
            "resolve": {"nodes": [
                {"id": "app 0.0.0", "deps": [
                    {"pkg": "lib 1.0.0", "dep_kinds": [{"kind": null, "target": null}]},
                    {"pkg": "newdep 2.0.0", "dep_kinds": [{"kind": "build", "target": null}]},
                    {"pkg": "devonly 1.0.0", "dep_kinds": [{"kind": "dev", "target": null}]}
                ]},
                {"id": "xtask 0.0.0", "deps": [
                    {"pkg": "toolonly 1.0.0", "dep_kinds": [{"kind": null, "target": null}]}
                ]},
                {"id": "lib 1.0.0", "deps": []},
                {"id": "newdep 2.0.0", "deps": []},
                {"id": "devonly 1.0.0", "deps": []},
                {"id": "toolonly 1.0.0", "deps": []}
            ]}
        })
    }

    #[test]
    fn only_shipped_crates_are_listed_and_a_new_unlisted_one_is_caught() {
        let pkgs = rust_packages_of(&metadata("MIT")).unwrap();
        let names: Vec<&str> = pkgs.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["lib", "newdep"]);
        assert!(refused(&pkgs, "Rust crate").is_empty());

        // Adding a dependency with a licence that is not allowed makes the check fail.
        let pkgs = rust_packages_of(&metadata("GPL-3.0-only")).unwrap();
        let problems = refused(&pkgs, "Rust crate");
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("newdep"));
    }

    #[test]
    fn npm_development_packages_are_left_out() {
        let lock = json!({"packages": {
            "": {"name": "root"},
            "node_modules/@scope/a": {"version": "1.0.0", "license": "MIT"},
            "node_modules/b": {"version": "2.0.0", "license": "OFL-1.1"},
            "node_modules/tool": {"version": "3.0.0", "license": "GPL-3.0-only", "dev": true},
            "node_modules/c": {"version": "4.0.0"}
        }});
        let pkgs = npm_packages_of(&lock).unwrap();
        let names: Vec<&str> = pkgs.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["@scope/a", "b", "c"]);
        let problems = refused(&pkgs, "npm package");
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("c 4.0.0"));
    }

    #[test]
    fn the_generated_part_replaces_only_what_is_between_the_markers() {
        let before = format!("hand written\n\n{BEGIN}\nold\n{END}\n\nmore by hand\n");
        let generated = generate(&[pkg("a", Some("MIT"))], &[pkg("b", Some("MPL-2.0"))]);
        let after = replace_generated(&before, &generated).unwrap();
        assert!(after.starts_with("hand written\n\n"));
        assert!(after.ends_with("\n\nmore by hand\n"));
        assert!(after.contains("- a 1.0.0: MIT"));
        assert!(after.contains("- npm `b` 1.0.0: MPL-2.0"));
        assert!(!after.contains("\nold\n"));
        // Running it again changes nothing.
        assert_eq!(replace_generated(&after, &generated).unwrap(), after);
        assert!(replace_generated("no markers", &generated).is_err());
    }
}
