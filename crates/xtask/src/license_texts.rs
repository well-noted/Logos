//! The third-party license bundle: `THIRD-PARTY-LICENSES.txt`, written by
//! `cargo xtask licenses`.
//!
//! The licenses of MIT, Apache, BSD, ISC, Zlib, MPL, OFL and similar kinds ask that their text
//! and the copyright notice travel with a binary. This module reads those files from the
//! package sources (Rust crates from the cargo registry, npm packages from `app/node_modules`
//! or, when that is not installed, from the tarball named in `package-lock.json`, checked
//! against the lock file's integrity hash) and writes one reproducible file: every distinct
//! text once, with the packages it belongs to. A package with no text is listed, never
//! papered over, and `--check` fails on it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde_json::Value;
use sha2::{Digest, Sha512};

use crate::licenses::Pkg;

/// Where a package's text came from and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// "Rust" or "npm".
    pub eco: &'static str,
    pub name: String,
    pub version: String,
    /// (file name, normalized text) of each license or notice file.
    pub files: Vec<(String, String)>,
}

/// Who carries a text: (package, version, ecosystem, file name).
type Carrier<'a> = (String, String, &'a str, &'a str);

/// An npm package as the lock file names it.
#[derive(Debug, Clone)]
pub struct NpmSource {
    pub name: String,
    pub version: String,
    pub path: String,
    pub resolved: Option<String>,
    pub integrity: Option<String>,
}

pub fn npm_sources(lock: &Value) -> Result<Vec<NpmSource>> {
    let packages = lock["packages"].as_object().context("no `packages`")?;
    let mut out = Vec::new();
    for (path, p) in packages {
        if path.is_empty() || p["dev"].as_bool() == Some(true) {
            continue;
        }
        out.push(NpmSource {
            name: path
                .rsplit("node_modules/")
                .next()
                .unwrap_or(path)
                .to_string(),
            version: p["version"].as_str().unwrap_or("?").to_string(),
            path: path.clone(),
            resolved: p["resolved"].as_str().map(str::to_string),
            integrity: p["integrity"].as_str().map(str::to_string),
        });
    }
    out.sort_by(|a, b| (&a.name, &a.version, &a.path).cmp(&(&b.name, &b.version, &b.path)));
    Ok(out)
}

/// Whether a file name looks like a license or notice file.
pub fn is_license_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let (stem, ext) = match lower.rsplit_once('.') {
        // "LICENSE-2.0" has a dot that is not an extension.
        Some((s, e)) if matches!(e, "txt" | "md" | "markdown" | "rst" | "html") => (s, e),
        _ => (lower.as_str(), ""),
    };
    let _ = ext;
    [
        "license",
        "licence",
        "copying",
        "notice",
        "unlicense",
        "copyright",
        "patents",
        "ofl",
    ]
    .iter()
    .any(|p| stem.starts_with(p))
        && !lower.ends_with(".rs")
        && !lower.ends_with(".js")
        && !lower.ends_with(".json")
        && !lower.ends_with(".ts")
}

/// Line endings made `\n`, trailing blanks removed from each line and the end of the text.
pub fn normalize(text: &str) -> String {
    let mut out = String::new();
    for line in text
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .lines()
    {
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out.trim().to_string() + "\n"
}

/// The license and notice files in `dir` (and one level down in a `license(s)` folder), plus
/// `extra` (Cargo's `license-file`, which may name another folder).
pub fn read_license_files(dir: &Path, extra: Option<&str>) -> Vec<(String, String)> {
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    let mut add = |label: String, path: &Path| {
        if let Ok(bytes) = std::fs::read(path) {
            let text = normalize(&String::from_utf8_lossy(&bytes));
            if text.trim().len() > 20 {
                found.insert(label, text);
            }
        }
    };
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let p = e.path();
            if p.is_file() && is_license_name(&name) {
                add(name, &p);
            } else if p.is_dir()
                && matches!(
                    name.to_ascii_lowercase().as_str(),
                    "license" | "licenses" | "licence" | "licences"
                )
                && let Ok(rd2) = std::fs::read_dir(&p)
            {
                for e2 in rd2.flatten() {
                    let n2 = e2.file_name().to_string_lossy().to_string();
                    if e2.path().is_file() {
                        add(format!("{name}/{n2}"), &e2.path());
                    }
                }
            }
        }
    }
    if let Some(rel) = extra {
        let p = dir.join(rel);
        if p.is_file() {
            let label = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| rel.to_string());
            add(label, &p);
        }
    }
    found.into_iter().collect()
}

pub fn rust_found(pkgs: &[Pkg]) -> Vec<Found> {
    pkgs.iter()
        .map(|p| Found {
            eco: "Rust",
            name: p.name.clone(),
            version: p.version.clone(),
            files: p
                .dir
                .as_deref()
                .map(|d| read_license_files(d, p.license_file.as_deref()))
                .unwrap_or_default(),
        })
        .collect()
}

pub fn npm_found(root: &Path, srcs: &[NpmSource]) -> Result<Vec<Found>> {
    let cache = root.join("target").join("license-cache").join("npm");
    let mut out = Vec::new();
    for s in srcs {
        let installed = root.join("app").join(&s.path);
        let dir = if installed.join("package.json").is_file() {
            installed
        } else {
            fetch_npm(&cache, s)?
        };
        out.push(Found {
            eco: "npm",
            name: s.name.clone(),
            version: s.version.clone(),
            files: read_license_files(&dir, None),
        });
    }
    Ok(out)
}

fn b64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                s.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

/// The folder of an npm package's files (the tarball's `package/`), downloaded once into
/// `cache` and checked against the lock file's integrity.
fn fetch_npm(cache: &Path, s: &NpmSource) -> Result<PathBuf> {
    let dir = cache.join(format!("{}-{}", s.name.replace('/', "__"), s.version));
    let pkg = dir.join("package");
    if pkg.is_dir() {
        return Ok(pkg);
    }
    let url = s.resolved.as_deref().with_context(|| {
        format!(
            "npm package {} has no `resolved` URL in the lock file",
            s.name
        )
    })?;
    let want = s
        .integrity
        .as_deref()
        .and_then(|i| i.strip_prefix("sha512-"))
        .with_context(|| format!("npm package {} has no sha512 integrity", s.name))?;
    if !url.starts_with("https://registry.npmjs.org/") {
        bail!("npm package {}: unexpected source {url}", s.name);
    }
    let mut resp = ureq::get(url)
        .call()
        .with_context(|| format!("downloading {url}"))?;
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_vec()
        .with_context(|| format!("reading {url}"))?;
    let got = b64(&Sha512::digest(&bytes));
    if got != want {
        bail!(
            "npm package {} {}: integrity does not match the lock file",
            s.name,
            s.version
        );
    }
    std::fs::create_dir_all(&dir)?;
    let tgz = dir.join("package.tgz");
    std::fs::write(&tgz, &bytes)?;
    let st = Command::new("tar")
        .arg("-xzf")
        .arg("package.tgz")
        .current_dir(&dir)
        .status()
        .context("running tar")?;
    if !st.success() {
        bail!("tar could not unpack {}", tgz.display());
    }
    std::fs::remove_file(&tgz).ok();
    Ok(pkg)
}

const MIT_TEMPLATE: &str = "MIT License\n\nCopyright (c) {HOLDER}\n\nPermission is hereby granted, free of charge, to any person obtaining a copy\nof this software and associated documentation files (the \"Software\"), to deal\nin the Software without restriction, including without limitation the rights\nto use, copy, modify, merge, publish, distribute, sublicense, and/or sell\ncopies of the Software, and to permit persons to whom the Software is\nfurnished to do so, subject to the following conditions:\n\nThe above copyright notice and this permission notice shall be included in all\ncopies or substantial portions of the Software.\n\nTHE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR\nIMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,\nFITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE\nAUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER\nLIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,\nOUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE\nSOFTWARE.\n";

const BSD3_TEMPLATE: &str = "BSD 3-Clause License\n\nCopyright (c) {HOLDER}\nAll rights reserved.\n\nRedistribution and use in source and binary forms, with or without\nmodification, are permitted provided that the following conditions are met:\n\n1. Redistributions of source code must retain the above copyright notice, this\n   list of conditions and the following disclaimer.\n\n2. Redistributions in binary form must reproduce the above copyright notice,\n   this list of conditions and the following disclaimer in the documentation\n   and/or other materials provided with the distribution.\n\n3. Neither the name of the copyright holder nor the names of its\n   contributors may be used to endorse or promote products derived from\n   this software without specific prior written permission.\n\nTHIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS \"AS IS\"\nAND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE\nIMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE\nDISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE\nFOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL\nDAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR\nSERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER\nCAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,\nOR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE\nOF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.\n";

/// File label for a text that is the license's standard text, not a file of the package.
pub const STANDARD: &str = "standard text: the package ships no license file";

/// The most common text among the shipped files that satisfies `want` (the standard text of a
/// license, taken from the packages that ship it, never retyped here).
fn common_text(found: &[Found], want: impl Fn(&str) -> bool) -> Option<&str> {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for f in found {
        for (_, t) in &f.files {
            if want(t) {
                *count.entry(t.as_str()).or_default() += 1;
            }
        }
    }
    count
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(t, _)| t)
}

/// For Rust crates that ship no license file: the standard text of a license they offer, with
/// the manifest's authors as the copyright holder. Only MIT, BSD-3-Clause, Apache-2.0 (also
/// with the LLVM exception) and MPL-2.0 are supplied, the last three from the texts other
/// packages ship; a crate offering none of these stays in the missing list.
pub fn supply_standard(found: &mut [Found], pkgs: &[Pkg]) {
    let apache = common_text(found, |t| {
        t.contains("Apache License")
            && t.contains("Version 2.0, January 2004")
            && !t.contains("LLVM")
    })
    .map(str::to_string);
    let apache_llvm = common_text(found, |t| {
        t.contains("Apache License") && t.contains("LLVM Exception")
    })
    .map(str::to_string);
    let mpl = common_text(found, |t| t.contains("Mozilla Public License Version 2.0"))
        .map(str::to_string);
    let boost = common_text(found, |t| t.contains("Boost Software License")).map(str::to_string);
    let by_key: BTreeMap<(&str, &str), &Pkg> = pkgs
        .iter()
        .map(|p| ((p.name.as_str(), p.version.as_str()), p))
        .collect();
    for f in found
        .iter_mut()
        .filter(|f| f.eco == "Rust" && f.files.is_empty())
    {
        let Some(p) = by_key.get(&(f.name.as_str(), f.version.as_str())) else {
            continue;
        };
        let expr = p.license.clone().unwrap_or_default();
        let holder = if p.authors.is_empty() {
            format!(
                "the authors of {} (the package names no copyright holder)",
                p.name
            )
        } else {
            p.authors.join(", ")
        };
        let spaced = expr.replace(['(', ')'], " ");
        let ids: Vec<&str> = spaced
            .split_whitespace()
            .filter(|t| !matches!(*t, "OR" | "AND" | "/"))
            .collect::<Vec<_>>();
        let has_llvm = ids.contains(&"LLVM-exception");
        for id in &ids {
            let text = match *id {
                "MIT" => Some(MIT_TEMPLATE.replace("{HOLDER}", &holder)),
                "BSD-3-Clause" => Some(BSD3_TEMPLATE.replace("{HOLDER}", &holder)),
                "Apache-2.0" if has_llvm => apache_llvm.clone(),
                "Apache-2.0" => apache.clone(),
                "MPL-2.0" | "MPL-2.0+" => mpl.clone(),
                "BSL-1.0" => boost.clone(),
                _ => None,
            };
            if let Some(t) = text {
                f.files.push((format!("{id}, {STANDARD}"), normalize(&t)));
            }
        }
        // "MIT/Apache-2.0" has no spaces.
        if f.files.is_empty() {
            for id in expr.split('/') {
                let text = match id.trim() {
                    "MIT" => Some(MIT_TEMPLATE.replace("{HOLDER}", &holder)),
                    "Apache-2.0" => apache.clone(),
                    _ => None,
                };
                if let Some(t) = text {
                    f.files
                        .push((format!("{}, {STANDARD}", id.trim()), normalize(&t)));
                }
            }
        }
    }
}

/// Packages with no license or notice file.
pub fn missing(found: &[Found]) -> Vec<&Found> {
    found.iter().filter(|f| f.files.is_empty()).collect()
}

/// The text of a quoted notice (`> ` lines) under the `## heading` in THIRD-PARTY-NOTICES.md.
pub fn quoted_notice(notices: &str, heading: &str) -> Result<String> {
    let mut lines = notices.lines();
    let want = format!("## {heading}");
    if !lines.any(|l| l.trim_end() == want) {
        bail!("THIRD-PARTY-NOTICES.md has no section `{want}`");
    }
    let mut out = String::new();
    for l in lines {
        if l.starts_with("## ") {
            break;
        }
        if let Some(q) = l.strip_prefix('>') {
            out.push_str(q.strip_prefix(' ').unwrap_or(q));
            out.push('\n');
        }
    }
    if out.trim().is_empty() {
        bail!("section `{want}` has no quoted notice");
    }
    Ok(out.trim_end().to_string() + "\n")
}

fn rule(s: &mut String, title: &str) {
    s.push('\n');
    s.push_str(&"=".repeat(78));
    s.push('\n');
    s.push_str(title);
    s.push('\n');
    s.push_str(&"=".repeat(78));
    s.push_str("\n\n");
}

/// The bundle's text. `rust` and `npm` give each package's license, `found` its files,
/// `notices` is THIRD-PARTY-NOTICES.md.
pub fn bundle(rust: &[Pkg], npm: &[Pkg], found: &[Found], notices: &str) -> Result<String> {
    // Every distinct text, with the packages that carry it.
    let mut groups: BTreeMap<&str, BTreeSet<Carrier>> = BTreeMap::new();
    let mut texts: Vec<&str> = Vec::new();
    for f in found {
        for (file, text) in &f.files {
            groups.entry(text.as_str()).or_default().insert((
                f.name.clone(),
                f.version.clone(),
                f.eco,
                file.as_str(),
            ));
            texts.push(text.as_str());
        }
    }
    // Largest groups first, then by the first package name: stable and readable.
    let mut ordered: Vec<(&str, &BTreeSet<Carrier>)> =
        groups.iter().map(|(t, g)| (*t, g)).collect();
    ordered.sort_by(|a, b| {
        b.1.len()
            .cmp(&a.1.len())
            .then_with(|| a.1.iter().next().cmp(&b.1.iter().next()))
            .then_with(|| a.0.cmp(b.0))
    });

    let mut s = String::new();
    s.push_str(
        "THIRD-PARTY LICENSES\n\
         \n\
         The licenses and copyright notices of the software Logos is built from, as the packages\n\
         ship them. Made by `cargo xtask licenses` from the Rust crates the programs in `crates/`\n\
         reach (cargo metadata --locked) and the npm packages in `app/package-lock.json` that are\n\
         not development-only; each distinct text appears once, with the packages that carry it.\n\
         Logos's own licenses (MIT or Apache-2.0; the JVM bridge GPL-3.0-or-later) are in\n\
         LICENSE-MIT, LICENSE-APACHE and the bridge's LICENSE; other notices (fdlibm, ColorBrewer,\n\
         the NetLogo LLM extension, the models) are in THIRD-PARTY-NOTICES.md and repeated below.\n",
    );
    let _ = writeln!(
        s,
        "\nRust crates: {}. npm packages: {}. Distinct license texts: {}.",
        rust.len(),
        npm.len(),
        ordered.len()
    );

    rule(&mut s, "Packages with no license text found");
    let gone = missing(found);
    if gone.is_empty() {
        s.push_str("None: every package ships at least one license or notice file.\n");
    } else {
        for f in gone {
            let _ = writeln!(s, "- {} {} {}", f.eco, f.name, f.version);
        }
    }

    rule(&mut s, "Packages whose text is the license's standard text");
    s.push_str(
        "These packages ship no license file. The text below is the standard text of a license\n",
    );
    s.push_str(
        "they offer (MIT and BSD-3-Clause with the manifest's authors as the copyright holder;\n",
    );
    s.push_str("Apache-2.0 and MPL-2.0 as other packages ship them):\n\n");
    for f in found
        .iter()
        .filter(|f| f.files.iter().any(|(n, _)| n.ends_with(STANDARD)))
    {
        let _ = writeln!(s, "- {} {} {}", f.eco, f.name, f.version);
    }

    rule(&mut s, "Special notices");
    let mpl: Vec<&Pkg> = rust
        .iter()
        .chain(npm.iter())
        .filter(|p| {
            p.license
                .as_deref()
                .is_some_and(|l| l.contains("MPL-2.0") && !l.contains(" OR "))
        })
        .collect();
    s.push_str(
        "MPL-2.0 (Mozilla Public License 2.0). The source code of these packages, unmodified\n",
    );
    s.push_str(
        "by Logos, is available from crates.io (https://crates.io/crates/<name>/<version>,\n",
    );
    s.push_str(
        "download: https://static.crates.io/crates/<name>/<name>-<version>.crate) and from the\n",
    );
    s.push_str("repository named below; the exact versions are pinned in Cargo.lock in the Logos source.\n\n");
    for p in &mpl {
        let _ = writeln!(
            s,
            "- {} {} ({}): {}",
            p.name,
            p.version,
            p.license.as_deref().unwrap_or(""),
            p.repository
                .as_deref()
                .unwrap_or("repository not stated in the manifest")
        );
    }
    s.push_str(
        "\nOFL-1.1 (SIL Open Font License 1.1). The fonts below are used as shipped by their\n",
    );
    s.push_str(
        "packages, with the copyright notice and reserved font name statement in the license\n",
    );
    s.push_str("text listed under each:\n\n");
    for p in npm
        .iter()
        .filter(|p| p.license.as_deref() == Some("OFL-1.1"))
    {
        let _ = writeln!(s, "- {} {}", p.name, p.version);
    }
    s.push_str("\nCDLA-Permissive-2.0: the `webpki-roots` crate holds Mozilla's list of root\n");
    s.push_str("certificates as data; its license text is among those below.\n");
    s.push_str("\nfdlibm 5.3 (the native engine's StrictMath functions):\n\n");
    for l in quoted_notice(notices, "fdlibm 5.3")?.lines() {
        let _ = writeln!(s, "    {l}");
    }
    s.push_str("\nThe Independent JPEG Group's libjpeg:\n\n");
    for l in quoted_notice(notices, "The Independent JPEG Group's libjpeg")?.lines() {
        let _ = writeln!(s, "    {l}");
    }
    s.push_str("\nColorBrewer color schemes:\n\n");
    for l in quoted_notice(notices, "ColorBrewer's color schemes")?.lines() {
        let _ = writeln!(s, "    {l}");
    }
    s.push_str("\nNetLogo's LLM extension (text it reproduces; BSD 3-Clause):\n\n");
    for l in quoted_notice(notices, "NetLogo's LLM extension")?.lines() {
        let _ = writeln!(s, "    {l}");
    }

    rule(&mut s, "License texts");
    for (i, (text, group)) in ordered.iter().enumerate() {
        let _ = writeln!(s, "----- Text {} of {} -----", i + 1, ordered.len());
        s.push_str("Used by:\n");
        for (name, version, eco, file) in group.iter() {
            let _ = writeln!(s, "  {eco} {name} {version} ({file})");
        }
        s.push('\n');
        s.push_str(text);
        s.push_str("\n\n");
    }
    let _ = texts;
    Ok(s.trim_end().to_string() + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn license_file_names() {
        for n in [
            "LICENSE",
            "LICENSE-MIT",
            "LICENSE-APACHE",
            "license.md",
            "LICENSE.txt",
            "COPYING",
            "COPYING.LIB",
            "NOTICE",
            "UNLICENSE",
            "LICENCE",
            "LICENSE-2.0.txt",
            "OFL.txt",
        ] {
            assert!(is_license_name(n), "{n}");
        }
        for n in [
            "license.rs",
            "README.md",
            "Cargo.toml",
            "licenses.json",
            "build.rs",
        ] {
            assert!(!is_license_name(n), "{n}");
        }
    }

    #[test]
    fn text_is_normalized() {
        assert_eq!(normalize("\u{feff}a  \r\nb\r\n\r\n"), "a\nb\n");
    }

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(b64(b"Man"), "TWFu");
        assert_eq!(b64(b"Ma"), "TWE=");
        assert_eq!(b64(b"M"), "TQ==");
    }

    #[test]
    fn quoted_notice_reads_the_block() {
        let n = "## A\n\ntext\n\n> one\n>\n> two\n\n## B\n\n> other\n";
        assert_eq!(quoted_notice(n, "A").unwrap(), "one\n\ntwo\n");
        assert!(quoted_notice(n, "C").is_err());
    }

    #[test]
    fn identical_texts_are_listed_once_and_gaps_are_named() {
        let f = |name: &str, files: Vec<(&str, &str)>| Found {
            eco: "Rust",
            name: name.into(),
            version: "1.0.0".into(),
            files: files
                .into_iter()
                .map(|(a, b)| (a.into(), b.into()))
                .collect(),
        };
        let found = vec![
            f("a", vec![("LICENSE", "Same text here, long enough.\n")]),
            f("b", vec![("LICENSE-MIT", "Same text here, long enough.\n")]),
            f("c", vec![]),
        ];
        let notices = "## fdlibm 5.3\n> x\n## The Independent JPEG Group's libjpeg\n> x\n## ColorBrewer's color schemes\n> x\n## NetLogo's LLM extension\n> x\n";
        let out = bundle(&[], &[], &found, notices).unwrap();
        assert_eq!(out.matches("Same text here").count(), 1);
        assert!(
            out.contains("Rust a 1.0.0 (LICENSE)") && out.contains("Rust b 1.0.0 (LICENSE-MIT)")
        );
        assert!(out.contains("- Rust c 1.0.0"));
        assert_eq!(missing(&found).len(), 1);
    }
}
