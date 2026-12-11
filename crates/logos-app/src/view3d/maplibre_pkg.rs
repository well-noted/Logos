//! The optional MapLibre package for the 3D landscape view's map. Logos ships without MapLibre. The Settings
//! page offers a button that downloads MapLibre's own release (maplibre/maplibre-gl-js, `dist.zip`), checks its SHA-256
//! against the digest pinned here, and installs it under `<app data>/landscape-maplibre/<version>`.
//! The install is atomic (unpacked beside the destination, then renamed) and records a
//! `manifest.json` with a SHA-256 for every file, so a damaged install can be told from a good one.
//! Nothing else is downloaded: the pmtiles reader and the offline style are part of the app.

use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// The MapLibre release Logos is tested with.
pub const VERSION: &str = "6.17.0";
pub const ENGINE_URL: &str =
    "https://github.com/maplibre/maplibre-gl-js/releases/download/v6.17.0/dist.zip";
/// The release asset's digest as GitHub's API lists it (`sha256:` removed).
pub const ENGINE_SHA256: &str = "be6be1435747278b70394724ffd609dea1bb50cbaa362abee667a14a3b3ab5d9";
pub const ENGINE_SIZE: u64 = 5_075_809;
pub const LICENSE: &str = "BSD-3-Clause";
pub const SOURCE_PAGE: &str = "https://github.com/maplibre/maplibre-gl-js/releases/tag/v6.17.0";

/// The files of the release that are installed, with the SHA-256 each must have: Logos's own copy
/// of the hashes of v6.17.0's `dist.zip`, not read from the install folder. The page runs these
/// files as scripts, so a file is served only under one of these names and only with these bytes.
pub const PINNED: &[(&str, &str)] = &[
    (
        "maplibre-gl.mjs",
        "e02cb08c572fd0950a75343cd558099c2a1dbbaf67f26b0c96f115431962d1ae",
    ),
    (
        "maplibre-gl-worker.mjs",
        "73d7a024a4efe1a46e49db193e18cfe33271e3ecc652ec7542c281a4ef5f0f04",
    ),
    (
        "maplibre-gl-shared.mjs",
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    ),
    (
        "maplibre-gl.css",
        "a90798a1953017790e590f7e1bd35ff103a8a4263972cb47290b78adf86f8c20",
    ),
];

/// The most the download may be and the most it may unpack to.
const MAX_DOWNLOAD: u64 = 40 * 1024 * 1024;
const MAX_UNPACKED: u64 = 200 * 1024 * 1024;

/// `<app data>/landscape-maplibre`.
pub fn root(data_dir: &Path) -> PathBuf {
    data_dir.join("landscape-maplibre")
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// What the Settings page shows.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// The installed version, if a complete one is there.
    pub installed: Option<String>,
    pub files: usize,
    pub bytes: u64,
    pub pinned_version: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub license: &'static str,
    pub sha256: &'static str,
    pub source_page: &'static str,
    /// The folder the files are in, when installed.
    pub dir: Option<String>,
}

fn manifest_of(dir: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(dir.join("manifest.json")).ok()?).ok()
}

/// The folder of the installed version, if one is installed (one with a readable manifest and its
/// engine file; a half-written install never has the final name).
pub fn installed_dir(data_dir: &Path) -> Option<(String, PathBuf)> {
    let dir = root(data_dir).join(VERSION);
    let m = manifest_of(&dir)?;
    (dir.join("maplibre-gl.mjs").is_file())
        .then(|| (m["version"].as_str().unwrap_or(VERSION).to_owned(), dir))
}

pub fn status(data_dir: &Path) -> Status {
    let (installed, dir, files, bytes) = match installed_dir(data_dir) {
        Some((v, d)) => {
            let m = manifest_of(&d).unwrap_or(Value::Null);
            let list = m["files"].as_array().cloned().unwrap_or_default();
            let bytes = list.iter().filter_map(|f| f["size"].as_u64()).sum();
            (Some(v), Some(d.display().to_string()), list.len(), bytes)
        }
        None => (None, None, 0, 0),
    };
    Status {
        installed,
        files,
        bytes,
        pinned_version: VERSION,
        url: ENGINE_URL,
        size: ENGINE_SIZE,
        license: LICENSE,
        sha256: ENGINE_SHA256,
        source_page: SOURCE_PAGE,
        dir,
    }
}

/// Whether a file of the release is installed: the engine, its worker, its shared chunk and its
/// style sheet. Source maps, type declarations and the development builds (about 17 MB of the
/// 20 MB unpacked) stay in the zip.
fn wanted(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    !(name.ends_with(".map") || name.ends_with(".d.ts") || name.contains("-dev."))
}

/// Unpacks `bytes` (a zip) as the installed package after checking its SHA-256 against `expected`.
/// A single top-level folder in the zip is dropped. Nothing is left behind when it fails.
pub fn install_bytes(
    bytes: &[u8],
    expected_sha256: &str,
    version: &str,
    source: &str,
    data_dir: &Path,
) -> Result<PathBuf, String> {
    let got = sha256_hex(bytes);
    if !got.eq_ignore_ascii_case(expected_sha256) {
        return Err(format!(
            "the download doesn't match the digest Logos expects (got {got}); nothing was installed"
        ));
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| format!("the download isn't a zip file: {e}"))?;
    let mut names = Vec::new();
    for i in 0..zip.len() {
        let f = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = f
            .enclosed_name()
            .ok_or_else(|| "the zip has a file outside its folder".to_owned())?;
        if !f.is_dir() && wanted(&name) {
            names.push((i, name, f.size()));
        }
    }
    if names.iter().map(|n| n.2).sum::<u64>() > MAX_UNPACKED {
        return Err("the zip unpacks to more than Logos allows".into());
    }
    // Drop one common top folder (`dist/maplibre-gl.mjs` is installed as `maplibre-gl.mjs`).
    let first = |p: &Path| -> Option<std::ffi::OsString> {
        let mut c = p.components();
        let a = c.next()?;
        c.next()?;
        match a {
            Component::Normal(s) => Some(s.to_owned()),
            _ => None,
        }
    };
    let strip = names
        .first()
        .and_then(|n| first(&n.1))
        .filter(|top| names.iter().all(|n| first(&n.1).as_ref() == Some(top)));
    let root = root(data_dir);
    std::fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    let staging = root.join(format!(".{version}.installing"));
    let _ = std::fs::remove_dir_all(&staging);
    let mut unpack = || -> Result<Vec<Value>, String> {
        let mut files = Vec::new();
        for (i, name, _) in &names {
            let rel = match &strip {
                Some(top) => name
                    .strip_prefix(top)
                    .map_err(|e| e.to_string())?
                    .to_path_buf(),
                None => name.clone(),
            };
            let mut f = zip.by_index(*i).map_err(|e| e.to_string())?;
            let mut data = Vec::new();
            f.read_to_end(&mut data).map_err(|e| e.to_string())?;
            let out = staging.join(&rel);
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(&out, &data).map_err(|e| format!("{}: {e}", out.display()))?;
            files.push(json!({
                "path": rel.to_string_lossy().replace('\\', "/"),
                "sha256": sha256_hex(&data),
                "size": data.len(),
            }));
        }
        if !staging.join("maplibre-gl.mjs").is_file() {
            return Err("the zip has no maplibre-gl.mjs".into());
        }
        let manifest =
            json!({ "version": version, "source": source, "sha256": got, "files": files });
        std::fs::write(
            staging.join("manifest.json"),
            serde_json::to_string_pretty(&manifest).unwrap_or_default() + "\n",
        )
        .map_err(|e| e.to_string())?;
        Ok(files)
    };
    if let Err(e) = unpack() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    let dest = root.join(version);
    if dest.exists() {
        std::fs::remove_dir_all(&dest).map_err(|e| {
            let _ = std::fs::remove_dir_all(&staging);
            format!("{} couldn't be replaced: {e}", dest.display())
        })?;
    }
    std::fs::rename(&staging, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    Ok(dest)
}

/// Checks every installed file against the hashes pinned in Logos; returns how many were checked.
pub fn verify(data_dir: &Path) -> Result<usize, String> {
    verify_with(data_dir, PINNED)
}

fn verify_with(data_dir: &Path, pinned: &[(&str, &str)]) -> Result<usize, String> {
    let (_, dir) = installed_dir(data_dir).ok_or("MapLibre isn't installed")?;
    for (name, sha) in pinned {
        let data = std::fs::read(dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
        if !sha256_hex(&data).eq_ignore_ascii_case(sha) {
            return Err(format!(
                "{name} is not the file MapLibre released; install MapLibre again"
            ));
        }
    }
    Ok(pinned.len())
}

/// Reads one installed file for the page (`maplibre_file`): only a pinned name, and only if its
/// bytes still have the pinned hash, so a file changed after it was installed is never run.
pub fn read_file(data_dir: &Path, rel: &str) -> Result<Vec<u8>, String> {
    read_file_with(data_dir, rel, PINNED)
}

fn read_file_with(data_dir: &Path, rel: &str, pinned: &[(&str, &str)]) -> Result<Vec<u8>, String> {
    let sha = pinned
        .iter()
        .find(|(name, _)| *name == rel)
        .map(|(_, sha)| *sha)
        .ok_or_else(|| format!("{rel} is not a MapLibre file"))?;
    let (_, dir) = installed_dir(data_dir).ok_or("MapLibre isn't installed")?;
    let data = std::fs::read(dir.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
    if !sha256_hex(&data).eq_ignore_ascii_case(sha) {
        return Err(format!(
            "{rel} is not the file MapLibre released (it changed after it was installed); install MapLibre again"
        ));
    }
    Ok(data)
}

/// Removes the installed package (every version).
pub fn remove(data_dir: &Path) -> Result<(), String> {
    let root = root(data_dir);
    if !root.exists() {
        return Ok(());
    }
    std::fs::remove_dir_all(&root)
        .map_err(|e| format!("{} couldn't be removed: {e}", root.display()))
}

/// Downloads `url`, up to [`MAX_DOWNLOAD`] bytes. A `file://`-less local path is read from disk
/// (debug builds only, through `LOGOS_MAPLIBRE_ZIP`, for tests against local files).
pub fn download(url: &str) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(300)))
        .build()
        .into();
    let mut resp = agent.get(url).call().map_err(|e| format!("{url}: {e}"))?;
    resp.body_mut()
        .with_config()
        .limit(MAX_DOWNLOAD)
        .read_to_vec()
        .map_err(|e| format!("{url}: {e}"))
}

/// The package bytes and the digest they must have: MapLibre's release, or (debug builds only) a
/// local zip named by `LOGOS_MAPLIBRE_ZIP` with its digest in `LOGOS_MAPLIBRE_SHA256`.
pub fn fetch() -> Result<(Vec<u8>, String, String), String> {
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("LOGOS_MAPLIBRE_ZIP") {
        let sha = std::env::var("LOGOS_MAPLIBRE_SHA256")
            .map_err(|_| "LOGOS_MAPLIBRE_SHA256 isn't set")?;
        let bytes =
            std::fs::read(&path).map_err(|e| format!("{}: {e}", Path::new(&path).display()))?;
        return Ok((
            bytes,
            sha,
            format!("local file {}", Path::new(&path).display()),
        ));
    }
    Ok((
        download(ENGINE_URL)?,
        ENGINE_SHA256.to_owned(),
        ENGINE_URL.to_owned(),
    ))
}

/// The newest MapLibre release tag on GitHub, for the "Check for updates" button.
pub fn latest_release() -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .build()
        .into();
    let mut resp = agent
        .get("https://api.github.com/repos/maplibre/maplibre-gl-js/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "logos-app")
        .call()
        .map_err(|e| e.to_string())?;
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    v["tag_name"]
        .as_str()
        .map(|t| t.trim_start_matches('v').to_owned())
        .ok_or_else(|| "GitHub gave no release".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    /// The pinned table for a test's own files.
    fn pins(files: &[(&'static str, &[u8])]) -> Vec<(&'static str, String)> {
        files.iter().map(|(n, d)| (*n, sha256_hex(d))).collect()
    }

    fn as_refs<'a>(p: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
        p.iter().map(|(n, s)| (*n, s.as_str())).collect()
    }

    #[test]
    fn the_release_files_are_pinned_by_hash() {
        assert_eq!(PINNED.len(), 4);
        for (name, sha) in PINNED {
            assert!(name.starts_with("maplibre-gl"), "{name}");
            assert_eq!(sha.len(), 64);
            assert!(sha.bytes().all(|b| b.is_ascii_hexdigit()));
        }
        // The shared chunk is an empty file in this release.
        assert_eq!(PINNED[2].1, sha256_hex(b""));
    }

    /// With `LOGOS_MAPLIBRE_ZIP` naming MapLibre's real v6.17.0 `dist.zip`: its digest and every pinned
    /// file's hash are the ones in this file (`cargo test -- --ignored the_real_release`).
    #[test]
    #[ignore = "needs the real dist.zip"]
    fn the_real_release_matches_its_pins() {
        let path = std::env::var("LOGOS_MAPLIBRE_ZIP").expect("LOGOS_MAPLIBRE_ZIP names dist.zip");
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(sha256_hex(&bytes), ENGINE_SHA256);
        let dir = tempfile::tempdir().unwrap();
        install_bytes(&bytes, ENGINE_SHA256, VERSION, "test", dir.path()).unwrap();
        assert_eq!(verify(dir.path()).unwrap(), PINNED.len());
        assert!(!read_file(dir.path(), "maplibre-gl.mjs").unwrap().is_empty());
    }

    #[test]
    fn the_pinned_digest_is_a_sha256() {
        assert_eq!(ENGINE_SHA256.len(), 64);
        assert!(ENGINE_SHA256.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn installs_checks_and_removes_with_a_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let z = zip_of(&[
            ("dist/maplibre-gl.mjs", b"export default 1;"),
            ("dist/maplibre-gl-worker.mjs", b"// worker"),
            ("dist/maplibre-gl.css", b".a{}"),
            ("dist/maplibre-gl.mjs.map", b"{}"),
            ("dist/maplibre-gl.d.ts", b"declare"),
            ("dist/maplibre-gl-dev.mjs", b"dev"),
        ]);
        assert!(status(dir.path()).installed.is_none());
        let at = install_bytes(&z, &sha256_hex(&z), VERSION, "a test", dir.path()).unwrap();
        assert!(
            at.join("maplibre-gl.mjs").is_file(),
            "the top folder is dropped"
        );
        let s = status(dir.path());
        assert_eq!(s.installed.as_deref(), Some(VERSION));
        assert_eq!(
            s.files, 3,
            "maps, declarations and development builds are left out"
        );
        assert_eq!(s.bytes, 17 + 9 + 4);
        assert!(!at.join("maplibre-gl.mjs.map").exists());
        let p = pins(&[
            ("maplibre-gl.mjs", b"export default 1;"),
            ("maplibre-gl-worker.mjs", b"// worker"),
            ("maplibre-gl.css", b".a{}"),
        ]);
        let pinned = as_refs(&p);
        assert_eq!(verify_with(dir.path(), &pinned).unwrap(), 3);
        assert_eq!(
            read_file_with(dir.path(), "maplibre-gl.css", &pinned).unwrap(),
            b".a{}"
        );
        // Only the pinned names are served: nothing else in the folder, and no path out of it.
        assert!(
            read_file_with(dir.path(), "manifest.json", &pinned)
                .unwrap_err()
                .contains("not a MapLibre file")
        );
        assert!(read_file_with(dir.path(), "../x", &pinned).is_err());
        assert!(read_file_with(dir.path(), "/etc/passwd", &pinned).is_err());
        // A file changed after the install is refused, by the pinned hash and not the manifest's.
        std::fs::write(at.join("maplibre-gl.css"), b".b{}").unwrap();
        let e = read_file_with(dir.path(), "maplibre-gl.css", &pinned).unwrap_err();
        assert!(e.contains("install MapLibre again"), "{e}");
        assert!(
            verify_with(dir.path(), &pinned)
                .unwrap_err()
                .contains("maplibre-gl.css")
        );
        // Rewriting the manifest to match does not help.
        let m = at.join("manifest.json");
        let text = std::fs::read_to_string(&m)
            .unwrap()
            .replace(&sha256_hex(b".a{}"), &sha256_hex(b".b{}"));
        std::fs::write(&m, text).unwrap();
        assert!(read_file_with(dir.path(), "maplibre-gl.css", &pinned).is_err());
        remove(dir.path()).unwrap();
        assert!(status(dir.path()).installed.is_none());
        remove(dir.path()).unwrap();
    }

    #[test]
    fn a_wrong_digest_installs_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let z = zip_of(&[("maplibre-gl.mjs", b"x")]);
        let e = install_bytes(&z, &sha256_hex(b"other"), VERSION, "t", dir.path()).unwrap_err();
        assert!(e.contains("doesn't match"), "{e}");
        assert!(
            !root(dir.path()).exists() || std::fs::read_dir(root(dir.path())).unwrap().count() == 0
        );
    }

    #[test]
    fn a_zip_without_the_engine_or_that_isnt_a_zip_installs_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let z = zip_of(&[("readme.txt", b"hi")]);
        assert!(
            install_bytes(&z, &sha256_hex(&z), VERSION, "t", dir.path())
                .unwrap_err()
                .contains("no maplibre-gl.mjs")
        );
        assert!(
            install_bytes(b"nope", &sha256_hex(b"nope"), VERSION, "t", dir.path())
                .unwrap_err()
                .contains("isn't a zip")
        );
        // Nothing half-installed is left.
        assert!(installed_dir(dir.path()).is_none());
        let left: Vec<_> = std::fs::read_dir(root(dir.path())).unwrap().collect();
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn a_reinstall_replaces_the_old_files() {
        let dir = tempfile::tempdir().unwrap();
        let a = zip_of(&[("maplibre-gl.mjs", b"one"), ("old.txt", b"o")]);
        install_bytes(&a, &sha256_hex(&a), VERSION, "t", dir.path()).unwrap();
        let b = zip_of(&[("maplibre-gl.mjs", b"two")]);
        install_bytes(&b, &sha256_hex(&b), VERSION, "t", dir.path()).unwrap();
        let p = pins(&[("maplibre-gl.mjs", b"two"), ("old.txt", b"o")]);
        let pinned = as_refs(&p);
        assert_eq!(
            read_file_with(dir.path(), "maplibre-gl.mjs", &pinned).unwrap(),
            b"two"
        );
        assert!(read_file_with(dir.path(), "old.txt", &pinned).is_err());
    }
}
