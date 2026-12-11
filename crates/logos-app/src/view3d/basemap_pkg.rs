//! The optional world basemaps for the 3D landscape view's map: Logos ships
//! without them. Settings offers each as a download from the public `well-noted/logos-maps` repository,
//! checks it against the SHA-256 pinned here, and keeps it under `<app data>/landscape-basemaps`.
//!
//! The pins live in this file, not on disk: a file is read only under a name listed here, and only while
//! its bytes still have the pinned hash. A 45 MB hash on every range read would make the map crawl, so
//! the check is made when the file is first read and again whenever its size or modification time has
//! changed since; a file replaced after that is caught the next time the map opens a tile. The tile bytes
//! are decoded as images and vector tiles, never run as scripts (the MapLibre engine files, which are,
//! are checked on every read: `maplibre_pkg.rs`).

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::Serialize;
use sha2::{Digest, Sha256};

/// One downloadable basemap.
#[derive(Debug, Clone, Copy)]
pub struct Package {
    pub id: &'static str,
    pub name: &'static str,
    /// The file's name in the install folder and in the release.
    pub file: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    pub license: &'static str,
    /// What the map must show while this basemap is on it.
    pub attribution: &'static str,
    /// "raster" or "vector".
    pub kind: &'static str,
    pub max_zoom: u8,
    pub source: &'static str,
}

pub const PACKAGES: &[Package] = &[
    Package {
        id: "relief",
        name: "World relief (Natural Earth)",
        file: "natural-earth-relief-z5.pmtiles",
        url: "https://github.com/well-noted/logos-maps/releases/download/natural-earth-relief-z5-v1/natural-earth-relief-z5.pmtiles",
        size: 4_398_081,
        sha256: "8bf6c421c396ec79a230561275a1bf887c227a520b820e01b732cd860fd828c2",
        license: "Public domain",
        attribution: "Made with Natural Earth",
        kind: "raster",
        max_zoom: 5,
        source: "Natural Earth II with shaded relief and water, 1:10m",
    },
    Package {
        id: "osm",
        name: "World map (OpenStreetMap)",
        file: "osm-protomaps-z6.pmtiles",
        url: "https://github.com/well-noted/logos-maps/releases/download/osm-protomaps-z6-v1/osm-protomaps-z6.pmtiles",
        size: 45_126_738,
        sha256: "4829a1fd06c2698bd21eeeb5c0474549e05fa7bc324549e7e5ec6c286097a74d",
        license: "ODbL 1.0 (OpenStreetMap data)",
        attribution: "© OpenStreetMap contributors",
        kind: "vector",
        max_zoom: 6,
        source: "Protomaps basemap build 20261109, zoom 0 to 6",
    },
];

pub fn package(id: &str) -> Result<&'static Package, String> {
    PACKAGES
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("{id} is not a Logos basemap"))
}

/// `<app data>/landscape-basemaps`.
pub fn root(data_dir: &Path) -> PathBuf {
    data_dir.join("landscape-basemaps")
}

fn path_of(data_dir: &Path, p: &Package) -> PathBuf {
    root(data_dir).join(p.file)
}

/// What the Settings page shows for one basemap.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    pub license: &'static str,
    pub attribution: &'static str,
    pub kind: &'static str,
    pub max_zoom: u8,
    pub source: &'static str,
    pub installed: bool,
}

pub fn status(data_dir: &Path) -> Vec<Status> {
    PACKAGES.iter().map(|p| status_of(data_dir, p)).collect()
}

fn status_of(data_dir: &Path, p: &Package) -> Status {
    let installed = std::fs::metadata(path_of(data_dir, p)).is_ok_and(|m| m.len() == p.size);
    Status {
        id: p.id,
        name: p.name,
        url: p.url,
        size: p.size,
        sha256: p.sha256,
        license: p.license,
        attribution: p.attribution,
        kind: p.kind,
        max_zoom: p.max_zoom,
        source: p.source,
        installed,
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}

/// Writes `bytes` as the package's file after checking its size and SHA-256. Nothing is left behind
/// when it fails: the bytes go to a temporary name first and are renamed into place.
pub fn install_bytes(data_dir: &Path, p: &Package, bytes: &[u8]) -> Result<PathBuf, String> {
    if bytes.len() as u64 != p.size {
        return Err(format!(
            "the download is {} bytes and {} is {}; nothing was installed",
            bytes.len(),
            p.file,
            p.size
        ));
    }
    let got = sha256_hex(bytes);
    if !got.eq_ignore_ascii_case(p.sha256) {
        return Err(format!(
            "the download doesn't match the digest Logos expects for {} (got {got}); nothing was installed",
            p.file
        ));
    }
    let dir = root(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let tmp = dir.join(format!(".{}.installing", p.file));
    std::fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let dest = dir.join(p.file);
    let _ = std::fs::remove_file(&dest);
    std::fs::rename(&tmp, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", dest.display())
    })?;
    forget(&dest);
    Ok(dest)
}

pub fn remove(data_dir: &Path, p: &Package) -> Result<(), String> {
    let path = path_of(data_dir, p);
    forget(&path);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{} couldn't be removed: {e}", path.display())),
    }
}

type Stamp = (u64, SystemTime);
static VERIFIED: Mutex<Option<HashMap<PathBuf, Stamp>>> = Mutex::new(None);

fn forget(path: &Path) {
    if let Some(m) = VERIFIED.lock().unwrap().as_mut() {
        m.remove(path);
    }
}

/// Checks the whole file against the pinned hash unless it was checked already and has not changed.
fn ensure_verified(path: &Path, p: &Package) -> Result<(), String> {
    let meta = std::fs::metadata(path).map_err(|_| format!("{} isn't installed", p.name))?;
    let stamp = (
        meta.len(),
        meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
    );
    if VERIFIED.lock().unwrap().as_ref().and_then(|m| m.get(path)) == Some(&stamp) {
        return Ok(());
    }
    let reinstall = format!(
        "{} is not the file Logos installed (it changed); install it again in Settings",
        p.file
    );
    if meta.len() != p.size {
        forget(path);
        return Err(reinstall);
    }
    let got = hash_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !got.eq_ignore_ascii_case(p.sha256) {
        forget(path);
        return Err(reinstall);
    }
    VERIFIED
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(path.to_owned(), stamp);
    Ok(())
}

/// Reads `length` bytes from `offset` of an installed basemap, for the map's PMTiles reader.
pub fn read_range(
    data_dir: &Path,
    p: &Package,
    offset: u64,
    length: u64,
) -> Result<Vec<u8>, String> {
    if length > 64 * 1024 * 1024 {
        return Err("that is too much to read at once".into());
    }
    if offset.saturating_add(length) > p.size {
        return Err(format!("{} ends before byte {}", p.file, offset + length));
    }
    let path = path_of(data_dir, p);
    ensure_verified(&path, p)?;
    let mut f = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    f.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; length as usize];
    f.read_exact(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

/// The package's bytes: downloaded from its release, or (debug builds only) read from the folder
/// `LOGOS_BASEMAP_LOCAL` names, under the same file name. Either way they must match the pinned
/// digest to be installed, so the override changes where the bytes come from and nothing else.
pub fn fetch(p: &Package) -> Result<Vec<u8>, String> {
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("LOGOS_BASEMAP_LOCAL") {
        let path = Path::new(&dir).join(p.file);
        return std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(600)))
        .build()
        .into();
    let mut resp = agent
        .get(p.url)
        .call()
        .map_err(|e| format!("{}: {e}", p.url))?;
    resp.body_mut()
        .with_config()
        .limit(p.size + 1024 * 1024)
        .read_to_vec()
        .map_err(|e| format!("{}: {e}", p.url))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg(bytes: &[u8]) -> Package {
        Package {
            id: "t",
            name: "Test basemap",
            file: "t.pmtiles",
            url: "https://example.invalid/t.pmtiles",
            size: bytes.len() as u64,
            sha256: Box::leak(sha256_hex(bytes).into_boxed_str()),
            license: "test",
            attribution: "test",
            kind: "raster",
            max_zoom: 1,
            source: "test",
        }
    }

    #[test]
    fn the_real_pins_are_well_formed() {
        assert_eq!(PACKAGES.len(), 2);
        for p in PACKAGES {
            assert_eq!(p.sha256.len(), 64, "{}", p.id);
            assert!(p.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(
                p.url
                    .starts_with("https://github.com/well-noted/logos-maps/releases/download/"),
                "{}",
                p.url
            );
            assert!(p.url.ends_with(p.file));
            assert!(p.file.ends_with(".pmtiles"));
        }
        assert_eq!(
            package("relief").unwrap().attribution,
            "Made with Natural Earth"
        );
        assert_eq!(
            package("osm").unwrap().attribution,
            "© OpenStreetMap contributors"
        );
        assert!(package("nope").is_err());
    }

    #[test]
    fn installs_reads_and_removes() {
        let dir = tempfile::tempdir().unwrap();
        let data: Vec<u8> = (0..200u8).collect();
        let p = pkg(&data);
        assert!(!status_of(dir.path(), &p).installed);
        install_bytes(dir.path(), &p, &data).unwrap();
        assert!(status_of(dir.path(), &p).installed);
        assert_eq!(read_range(dir.path(), &p, 10, 5).unwrap(), &data[10..15]);
        assert!(
            read_range(dir.path(), &p, 198, 5)
                .unwrap_err()
                .contains("ends before")
        );
        assert!(
            read_range(dir.path(), &p, 0, 1 << 30)
                .unwrap_err()
                .contains("too much")
        );
        remove(dir.path(), &p).unwrap();
        assert!(!status_of(dir.path(), &p).installed);
        remove(dir.path(), &p).unwrap();
        assert!(
            read_range(dir.path(), &p, 0, 1)
                .unwrap_err()
                .contains("isn't installed")
        );
    }

    #[test]
    fn a_wrong_size_or_digest_installs_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let data = vec![7u8; 64];
        let p = pkg(&data);
        let e = install_bytes(dir.path(), &p, &data[..63]).unwrap_err();
        assert!(e.contains("63 bytes"), "{e}");
        let mut other = data.clone();
        other[3] = 8;
        let e = install_bytes(dir.path(), &p, &other).unwrap_err();
        assert!(e.contains("doesn't match"), "{e}");
        assert!(
            !root(dir.path()).exists() || std::fs::read_dir(root(dir.path())).unwrap().count() == 0
        );
    }

    #[test]
    fn a_file_changed_after_the_install_is_refused_and_a_reinstall_fixes_it() {
        let dir = tempfile::tempdir().unwrap();
        let data = vec![1u8; 4096];
        let p = pkg(&data);
        let at = install_bytes(dir.path(), &p, &data).unwrap();
        assert!(read_range(dir.path(), &p, 0, 16).is_ok());
        // Same size, different bytes, later modification time.
        let mut changed = data.clone();
        changed[100] = 9;
        std::fs::write(&at, &changed).unwrap();
        let f = std::fs::OpenOptions::new().write(true).open(&at).unwrap();
        f.set_modified(SystemTime::now() + std::time::Duration::from_secs(5))
            .unwrap();
        let e = read_range(dir.path(), &p, 0, 16).unwrap_err();
        assert!(e.contains("install it again"), "{e}");
        // A different size is refused too.
        std::fs::write(&at, &changed[..100]).unwrap();
        assert!(
            read_range(dir.path(), &p, 0, 16)
                .unwrap_err()
                .contains("install it again")
        );
        install_bytes(dir.path(), &p, &data).unwrap();
        assert_eq!(read_range(dir.path(), &p, 0, 4).unwrap(), &data[..4]);
    }

    #[test]
    fn only_the_pinned_files_are_served() {
        // The names come from the table, never from the page: an id that isn't listed is refused.
        assert!(package("../x").is_err());
        assert!(package("relief.pmtiles").is_err());
    }
}
