//! Protected inputs: the datasets a model reads, as their dictionaries (`<data file>.dictionary.toml`) classify them, and the egress
//! scan that keeps the raw values of their non-public columns out of anything Logos writes for others (packages, exported pages,
//! reply packages, recordings). The contract is `docs/protected-data-spec.md`.
//!
//! This crate is the one source of the protected-data rules. `logos-publish`, `logos-export`, `logos-experiment` and
//! `logos-landscape-record` re-export it as `protected`, and the native engine (the `llm` extension's egress gate) and `xtask`
//! (the tree check) depend on it directly. It is its own light crate because `logos-publish` depends on
//! `logos-experiment` and pulls in an HTTP client the others do not need. It needs only `std`, `serde`, `serde_json`, `sha2`,
//! `toml_edit` and `unicode-normalization`.
//!
//! What it does:
//! - [`ProtectedInputs::of_model_folder`] finds every `*.dictionary.toml` under the model's folder (every folder, hidden ones and
//!   earlier packages too; only the folders a caller names in `excluded` are left out), reads its `[sensitivity]` table and
//!   `[[column]]` sensitivities with [`parse_dictionary`] (the one parse; a key of the wrong type is an error, never a default),
//!   and, for each dataset with a class stricter than `unreviewed` in the file or any column, reads its raw file (beside the
//!   dictionary, in a `private/` folder beside it, or in a `data/private/` folder of the dictionary's folder or any folder above
//!   it) and keeps a *fingerprint* of each of its protected values: a salted SHA-256 of the normalized token, never the token.
//!   The salt is made fresh for each set, the set is cleared when it is dropped, and nothing here prints a value.
//! - [`ProtectedInputs::scan`] / [`ProtectedInputs::hits`] look for those fingerprints in a file or a text, and give the file, line,
//!   rule name, dataset and column of each hit: never the value, not even a part of it. When the inputs are protected, a file that
//!   is neither text nor a picture or video ([`Content`]) is a finding of its own ([`rules::FILE_UNSCANNABLE`]): a scan that cannot
//!   look must not say "clean". Pictures and video cannot be scanned either; they ship only beside the Info's acknowledgement text
//!   ([`g4_findings`]).
//! - [`ProtectedInputs::refusals`] are the datasets no tool may ship (withdrawn, restricted, community-controlled without recorded
//!   permission, unreviewed, a dictionary that cannot be read or names an unknown class, an older `answer` with no class) and the
//!   protected datasets that cannot be fingerprinted (no raw file found, or one that is not text).
//! - [`ProtectedInputs::datasets`] is the provenance list for `recording.json`, reply and published packages.
//! - [`fingerprints_for_tree`] and [`scan_text`] are the stable API of the tree check.
//!
//! Classes: one strictness table, [`vocabulary::BY_STRICTNESS`], for display only (`DatasetEntry::class`). Every gate is
//! tested against every class present (the file's and each column's), never against one "effective" class.
//!
//! Normalization, the same on both sides: the text is put in Unicode NFKC first (so a precomposed and a decomposed diacritic,
//! or a full-width digit, are the same). A *number* is a run of ASCII digits with at most one `.` inside (`-`/`+` are not part of
//! it, so a sign never hides a value); it is written without leading zeros in its whole part and without trailing zeros in its
//! decimals (`0034.5600` is `34.56`), and is kept when it then has [`NUMBER_MIN_DIGITS`] or more digits, or [`NUMBER_MIN_DECIMALS`]
//! or more decimals. A number grouped in threes by `,`, `_` or a space (`523,417.82`, `1_000_000`) is also read without the
//! separators, and one in scientific notation (`5.2341782e5`) also as its decimal (`523417.82`). A *text* is a cell's words (runs of
//! letters and digits), lowercased and joined by one space, kept when that is [`TEXT_MIN_CHARS`] characters or more and the column
//! is `site-location`, `personal` or `restricted`. Every cell of a protected column gives its numbers (a cell
//! `POINT(523417.82 3712345.1)` gives two); a text cell gives its text too. A file is read as UTF-8, or as UTF-16 (with a byte-order
//! mark, or when its zero bytes say so), with NUL characters removed; base 64 runs inside a text are decoded and scanned too when
//! they decode to text.
//!
//! What it cannot see (say so wherever a scan is relied on): values written at another precision (rounded) or in another form
//! (degrees-minutes-seconds, a sum, other units, `523.417,82`), text split over lines or with its words reordered, values inside
//! pictures, GIFs or video (they carry the provenance flag and need the acknowledgement text), and values in a protected dataset whose raw file
//! is not under the folder searched (its dictionary there with no raw file is refused, not passed). Archives, spreadsheets,
//! parquet, PDFs and other files that are not text are refused when the inputs are protected, not opened.

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

/// The vocabulary and thresholds, in one place (the spec's names; a change is one edit here).
pub mod vocabulary {
    pub const PUBLIC: &str = "public";
    pub const SITE_LOCATION: &str = "site-location";
    pub const PERSONAL: &str = "personal";
    pub const COMMUNITY_CONTROLLED: &str = "community-controlled";
    pub const RESTRICTED: &str = "restricted";
    pub const UNREVIEWED: &str = "unreviewed";
    /// The classes from least to most strict, for display only: gates test every class present. The one table is
    /// `logos-project`'s `sensitivity.rs`; it is copied here because this file is included in crates that do not depend on
    /// `logos-project`, and a test pins the order.
    pub const BY_STRICTNESS: [&str; 6] = [
        PUBLIC,
        UNREVIEWED,
        PERSONAL,
        SITE_LOCATION,
        COMMUNITY_CONTROLLED,
        RESTRICTED,
    ];
    /// The classes whose text cells are fingerprinted as well as their numbers.
    pub const TEXT_CLASSES: [&str; 3] = [SITE_LOCATION, PERSONAL, RESTRICTED];
    /// The `permission` value that lets a community-controlled dataset be used and shipped.
    pub const PERMISSION_RECORDED: &str = "recorded";
    /// The suffix of a dictionary file.
    pub const DICTIONARY_SUFFIX: &str = ".dictionary.toml";
    /// The answers of the older upload question (`[sensitivity] answer`) that say a dataset is protected: with no `class`, the
    /// dataset is gated as `restricted` until a person sets one.
    pub const LEGACY_PROTECTED_ANSWERS: [&str; 2] = ["yes", "unsure"];
    /// The extensions read as text even when they are not valid UTF-8 (a Latin-1 CSV, say).
    pub const TEXT_EXTENSIONS: [&str; 22] = [
        "csv", "tsv", "txt", "json", "jsonl", "geojson", "toml", "md", "nls", "nlogox", "nlogo",
        "nlogo3d", "info", "lgw", "ipynb", "html", "htm", "xml", "svg", "yaml", "yml", "asc",
    ];
    /// Pictures, video and sound: they cannot be scanned, and ship with protected inputs only beside the Info's acknowledgement text.
    pub const MEDIA_EXTENSIONS: [&str; 17] = [
        "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "avif", "tif", "tiff", "mp4", "webm",
        "mov", "m4v", "ogv", "mp3", "wav",
    ];
    /// The land acknowledgement's file, by path from the model's folder (as `publish/model_export.py` has it).
    pub const LAND_ACK_FILE: &str = "src/land-acknowledgement.txt";
    /// The CARE citation the Info must carry.
    pub const CARE_CITATION: &str = "Carroll, S. R. et al. (2020). The CARE Principles for Indigenous Data Governance. Data Science Journal, 19(1), 43.";
    /// The words the Info must carry.
    pub const CARE_WORDS: &str = "CARE Principles";
    /// The acknowledgement comes before this heading (compared without case).
    pub const INFO_WHAT_IS_IT: &str = "what is it?";
}

/// A number with this many digits or more (after normalization) is fingerprinted.
pub const NUMBER_MIN_DIGITS: usize = 4;
/// A number with this many decimals or more (after normalization) is fingerprinted.
pub const NUMBER_MIN_DECIMALS: usize = 5;
/// A text of this many characters or more (after normalization) is fingerprinted.
pub const TEXT_MIN_CHARS: usize = 6;
/// A digit run inside a run of letters and digits this long or longer, with a letter in it, is part of a hash, an identifier or
/// base 64, not a number.
const BLOB_CHARS: usize = 16;
/// The most words a fingerprinted text may have; longer cells keep their first this many words.
const TEXT_MAX_WORDS: usize = 16;
/// A run of base 64 characters this long or longer is decoded and scanned (when it decodes to text).
const BASE64_MIN_CHARS: usize = 40;
/// The most groups of three a number grouped with separators is read with (12 digits before the decimals).
const GROUPS_MAX: usize = 4;
/// The largest exponent read from scientific notation.
const MAX_EXPONENT: i64 = 400;
/// The sentence `logos-publish` writes in every package's `docs/README.md` ("A ... model, packaged with its results and their
/// evidence on <date>."): with a manifest and Logos's project file, it marks a package this tool wrote. A test in `logos-publish`
/// pins it to what `package.rs` writes.
pub const PACKAGE_README_MARK: &str = "packaged with its results and their evidence on";

/// Whether `folder` is a package this tool wrote: a manifest, Logos's project file in its place and the README sentence
/// ([`PACKAGE_README_MARK`]), in the RO-Crate form or CoMSES's. These are marks, not proof: a package received from another study
/// has them too, so the walk skips a package only when it is also this model's own ([`own_package`]).
pub fn written_package(folder: &Path) -> bool {
    let ro_crate = folder.join("manifest-sha256.txt").is_file()
        && folder.join("ro-crate-metadata.json").is_file()
        && folder.join("model/logos.toml").is_file();
    let comses = folder.join("results/manifest-sha256.txt").is_file()
        && folder.join("code/logos.toml").is_file();
    (ro_crate || comses)
        && std::fs::read_to_string(folder.join("docs/README.md"))
            .is_ok_and(|t| t.contains(PACKAGE_README_MARK))
}

/// The folder beside the model (`<model>/.logos/`) that holds the packager's ledger and its lock. It is looked up only at the top
/// of the model's own folder, so a received model folder placed under `data/` brings a ledger nobody reads.
pub const OWN_LEDGER_DIR: &str = ".logos";
/// The ledger inside [`OWN_LEDGER_DIR`]: a line `<sha256 of the package's manifest>  <package path from the model's folder>` each
/// (`packages/m-1.0.0`), like `sha256sum` writes. The marks of [`written_package`] are in any
/// package of this tool, including one received from another study; the ledger names only what this model's packager wrote, and
/// [`own_package`] also checks the package's files against its manifest. Pinned to Python by `publish/tests/skip-list.json`.
pub const OWN_LEDGER: &str = "own-packages.sha256";
const OWN_LEDGER_LOCK: &str = "own-packages.lock";

/// The ledger key of `folder` inside `base` (the model's folder): `<own output folder>/<name>`, with `/`. `None` when `folder` is
/// not directly inside one of [`OWN_OUTPUT_FOLDERS`] at the top of `base`, or its name is not UTF-8, holds a control character or
/// the two-space separator (a name that could forge another ledger line).
pub fn own_output_key(base: &Path, folder: &Path) -> Option<String> {
    let rel = match folder.strip_prefix(base) {
        Ok(r) => r.to_path_buf(),
        Err(_) => {
            // The same folder by another spelling (a link or a `..` in one of the paths).
            let (b, f) = (base.canonicalize().ok()?, folder.canonicalize().ok()?);
            f.strip_prefix(&b).ok()?.to_path_buf()
        }
    };
    let mut parts = rel.components();
    let (out, name) = (
        parts.next()?.as_os_str().to_str()?,
        parts.next()?.as_os_str().to_str()?,
    );
    let clean = !name.is_empty()
        && !name.contains("  ")
        && !name.chars().any(|c| c.is_control() || is_format_char(c))
        && name != "."
        && name != "..";
    (parts.next().is_none() && clean && OWN_OUTPUT_FOLDERS.contains(&out))
        .then(|| format!("{out}/{name}"))
}

/// A package's manifest: its path in the package (the RO-Crate form's place, else CoMSES's) and its bytes.
fn package_manifest(folder: &Path) -> Option<(&'static str, Vec<u8>)> {
    PACKAGE_MARKERS
        .iter()
        .filter(|m| m.ends_with("manifest-sha256.txt"))
        .find_map(|m| std::fs::read(folder.join(m)).ok().map(|b| (*m, b)))
}

fn file_sha256(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// What one answer of [`package_matches_manifest`] was about: the folder, the manifest's hash and each file's name, size and time.
type CacheKey = (PathBuf, String, Vec<(String, u64, u128)>);

/// Whether every file of the package at `folder` is the one its manifest lists, and the manifest lists nothing else: the files
/// are listed with their SHA-256, none is missing or unlisted, none is a link, and every name is UTF-8. The
/// manifest itself is checked by the ledger. A package edited after it was written (a restricted dictionary added, a
/// `datasets.toml` changed) is not its own any more.
pub fn package_matches_manifest(folder: &Path) -> bool {
    let Some((manifest_path, manifest)) = package_manifest(folder) else {
        return false;
    };
    let Ok(text) = String::from_utf8(manifest) else {
        return false;
    };
    let mut listed: HashMap<&str, &str> = HashMap::new();
    for line in text.lines() {
        let (Some(digest), Some(path)) = (line.get(..64), line.get(66..)) else {
            return false;
        };
        let sane = line.get(64..66) == Some("  ")
            && digest.bytes().all(|b| b.is_ascii_hexdigit())
            && !path.is_empty()
            && !path.starts_with('/')
            && path
                .split('/')
                .all(|c| !c.is_empty() && c != "." && c != "..");
        if !sane || listed.insert(path, digest).is_some() {
            return false;
        }
    }
    fn go(
        base: &Path,
        dir: &Path,
        depth: usize,
        seen: &mut usize,
        found: &mut Vec<(String, PathBuf)>,
    ) -> bool {
        if depth >= MAX_TREE_DEPTH {
            return false;
        }
        let Ok(list) = std::fs::read_dir(dir) else {
            return false;
        };
        for e in list {
            *seen += 1;
            let Ok(e) = e else { return false };
            let Ok(t) = e.file_type() else { return false };
            let path = e.path();
            if *seen > MAX_PACKAGE_ENTRIES || t.is_symlink() {
                return false;
            }
            if t.is_dir() {
                if !go(base, &path, depth + 1, seen, found) {
                    return false;
                }
            } else if t.is_file() {
                let Some(rel) = path.strip_prefix(base).ok().and_then(|r| {
                    r.components()
                        .map(|c| c.as_os_str().to_str())
                        .collect::<Option<Vec<_>>>()
                }) else {
                    return false;
                };
                found.push((rel.join("/"), path));
            } else {
                return false;
            }
        }
        true
    }
    let mut found = Vec::new();
    if !go(folder, folder, 0, &mut 0, &mut found) {
        return false;
    }
    // Hashing a whole package is slow, so one answer is kept for the run: it is reused while the manifest, and every file's name,
    // size and modification time, are as they were. Only the answer to "do the files match" is kept.
    let mut signature: Vec<(String, u64, u128)> = Vec::with_capacity(found.len());
    for (rel, path) in &found {
        let Ok(m) = std::fs::symlink_metadata(path) else {
            return false;
        };
        let stamp = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        signature.push((rel.clone(), m.len(), stamp));
    }
    signature.sort();
    let key = (folder.to_path_buf(), sha256_hex(text.as_bytes()), signature);
    static CACHE: std::sync::Mutex<Vec<(CacheKey, bool)>> = std::sync::Mutex::new(Vec::new());
    if let Ok(cache) = CACHE.lock()
        && let Some((_, answer)) = cache.iter().find(|(k, _)| *k == key)
    {
        return *answer;
    }
    let mut matched = 0;
    let mut answer = true;
    for (rel, path) in found {
        if rel == manifest_path {
            continue;
        }
        match listed.get(rel.as_str()) {
            Some(d) if file_sha256(&path).is_some_and(|h| h.eq_ignore_ascii_case(d)) => {
                matched += 1
            }
            _ => {
                answer = false;
                break;
            }
        }
    }
    answer = answer && matched == listed.len();
    if let Ok(mut cache) = CACHE.lock() {
        cache.retain(|(k, _)| k.0 != key.0);
        cache.push((key, answer));
    }
    answer
}

/// Whether `<base>/.logos` is a real folder (not a link, which a rename and `create_dir_all` would follow), or is absent.
fn ledger_dir_ok(base: &Path) -> bool {
    match std::fs::symlink_metadata(base.join(OWN_LEDGER_DIR)) {
        Ok(m) => m.is_dir(),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

fn ledger_path(base: &Path) -> PathBuf {
    base.join(OWN_LEDGER_DIR).join(OWN_LEDGER)
}

/// Whether `folder` is a package this model's packager wrote: it is `<own output folder>/<name>` at the top of `base` (the
/// model's folder), has the marks of one ([`written_package`]), its folder key and manifest hash are a line of the ledger
/// (`<base>/.logos/own-packages.sha256`, never a link) and every file in it is the one the manifest lists
/// ([`package_matches_manifest`]). A package received from another study, one edited since it was written, and an older one with no
/// ledger line ([`adopt_own_packages`]) are not: they are read as data (fail closed).
pub fn own_package(base: &Path, folder: &Path) -> bool {
    let Some(key) = own_output_key(base, folder) else {
        return false;
    };
    let ledger = ledger_path(base);
    if !ledger_dir_ok(base) || !std::fs::symlink_metadata(&ledger).is_ok_and(|m| m.is_file()) {
        return false;
    }
    let Ok(ledger) = std::fs::read_to_string(ledger) else {
        return false;
    };
    let Some((_, manifest)) = package_manifest(folder) else {
        return false;
    };
    let line = format!("{}  {key}", sha256_hex(&manifest));
    written_package(folder) && ledger.lines().any(|l| l == line) && package_matches_manifest(folder)
}

/// Records the package at `folder` in the model's ledger ([`OWN_LEDGER`] under `base`), replacing an earlier line for the same
/// key. The packager calls this after it has written a package. It refuses a folder that is not directly in an own output folder
/// of `base`, one that does not match its manifest, and a name that could forge a line. The ledger is updated under a lock file
/// (`File::try_lock`, a bounded wait) and replaced by renaming a complete new file, so concurrent packagers lose no line and a
/// crash leaves the old ledger whole. Every failure is an error; the caller must not treat the package as the model's own.
pub fn record_own_package(base: &Path, folder: &Path) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    let key = own_output_key(base, folder).ok_or_else(|| {
        Error::new(
            ErrorKind::InvalidInput,
            "the package is not directly inside an output folder of the model, or its name cannot be recorded",
        )
    })?;
    let (_, manifest) = package_manifest(folder)
        .ok_or_else(|| Error::other("the package has no manifest to record"))?;
    if !written_package(folder) || !package_matches_manifest(folder) {
        return Err(Error::other(
            "the package does not match its manifest, so it is not recorded",
        ));
    }
    let dir = base.join(OWN_LEDGER_DIR);
    if !ledger_dir_ok(base) {
        return Err(Error::other(
            ".logos is a link or a file, so no ledger is written there",
        ));
    }
    std::fs::create_dir_all(&dir)?;
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(OWN_LEDGER_LOCK))?;
    let mut waited = 0;
    loop {
        match lock.try_lock() {
            Ok(()) => break,
            Err(std::fs::TryLockError::WouldBlock) if waited < 200 => {
                waited += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err(Error::new(
                    ErrorKind::TimedOut,
                    "another packager holds the ledger lock and did not let go in 10 seconds",
                ));
            }
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
        }
    }
    let ledger = ledger_path(base);
    let old = match std::fs::read_to_string(&ledger) {
        Ok(t) => t,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let suffix = format!("  {key}");
    let mut text: String = old
        .lines()
        .filter(|l| !l.ends_with(&suffix))
        .map(|l| format!("{l}\n"))
        .collect();
    text.push_str(&format!("{}{suffix}\n", sha256_hex(&manifest)));
    let tmp = dir.join(format!("{OWN_LEDGER}.new"));
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, ledger)
}

/// The packages in the model's own output folders that have the marks of one and no ledger line, as (key, whether every file is the
/// one its manifest lists): what [`adopt_own_packages`] may be asked to record. Nothing is recorded by listing.
pub fn adoption_candidates(base: &Path) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for o in OWN_OUTPUT_FOLDERS {
        let Ok(list) = std::fs::read_dir(base.join(o)) else {
            continue;
        };
        let mut folders: Vec<PathBuf> = list
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
            .filter(|f| written_package(f) && !own_package(base, f))
            .collect();
        folders.sort();
        for f in folders {
            if let Some(key) = own_output_key(base, &f) {
                let ok = package_matches_manifest(&f);
                out.push((key, ok));
            }
        }
    }
    out
}

/// Records the packages named in `keys` (`packages/m-1.0.0`), one by one, for packages written before the ledger or recorded
/// nowhere: the user's explicit statement that this model's packager made them. It trusts that statement (a package received
/// from another study that is named here becomes the model's own), so it never records a package that was not named, and each
/// outcome is returned apart: Ok, or why it was not recorded (no such package, does not match its manifest, lock or I/O error).
pub fn adopt_own_packages(base: &Path, keys: &[String]) -> Vec<(String, Result<(), String>)> {
    keys.iter()
        .map(|key| {
            let folder = base.join(key);
            let result = if own_output_key(base, &folder).as_deref() != Some(key.as_str()) {
                Err("not a package folder directly inside an output folder of the model".to_owned())
            } else if !written_package(&folder) {
                Err("it does not have the marks of a package".to_owned())
            } else if !package_matches_manifest(&folder) {
                Err("its files are not the ones its manifest lists".to_owned())
            } else {
                record_own_package(base, &folder).map_err(|e| e.to_string())
            };
            (key.clone(), result)
        })
        .collect()
}

/// How deep the search for dictionaries goes: a guard against loops, not a limit models reach. Pinned to Python's
/// `MAX_TREE_DEPTH` by `publish/tests/skip-list.json`.
pub const MAX_TREE_DEPTH: usize = 32;
/// The most directory entries the search through a link's target looks at before it counts as holding a dictionary. Pinned the
/// same way.
pub const MAX_LINK_ENTRIES: usize = 100_000;
/// The most entries one own package may hold for [`package_matches_manifest`] (a package is much larger than a link's target, and a
/// valid package must never fail to be recorded for its size). Pinned the same way.
pub const MAX_PACKAGE_ENTRIES: usize = 10_000_000;
/// The folder names the search for dictionaries does not enter: git's store, build outputs and installed packages, which hold
/// no model data of their own (stale copies of dictionaries there would add datasets that are not the model's).
pub const TREE_SKIPPED_NAMES: [&str; 3] = [".git", "target", "node_modules"];
/// The folders of a model's own folder (by name, at its top level only) that this tool writes its packages and outputs into. In
/// one of them a package this model wrote ([`own_package`]) is not searched (its files were scanned when it was written); a
/// package anywhere else, or another study's package in one of them, is data and its dictionaries and `datasets.toml` are read.
/// `publish/model_export.py` has the same list (`OWN_OUTPUT_FOLDERS`);
/// `publish/tests/skip-list.json` pins both sides to the same literals.
pub const OWN_OUTPUT_FOLDERS: [&str; 2] = ["packages", "publish"];
/// The manifests of a package (`package.rs` writes them): a folder holding one is a package, and its [`DATASETS_FILE`] is read
/// when the package is not the model's own ([`own_package`]); a dataset delivered as an RO-Crate is searched like any folder.
pub const PACKAGE_MARKERS: [&str; 3] = [
    "manifest-sha256.txt",
    "results/manifest-sha256.txt",
    "ro-crate-metadata.json",
];
/// The project file a package carries (RO-Crate form, CoMSES form). A folder holding a manifest or one of these is a package
/// whose provenance list is read, so a received package whose manifests were removed is still read.
pub const PACKAGE_PROJECT_FILES: [&str; 2] = ["model/logos.toml", "code/logos.toml"];
/// The provenance list a package carries at its root (`package.rs` `DATASETS_FILE`).
pub const DATASETS_FILE: &str = "datasets.toml";

/// The rule names a finding carries.
pub mod rules {
    /// A raw number of a protected column.
    pub const PROTECTED_NUMBER: &str = "protected-number";
    /// A raw text cell of a site-location, personal or restricted column.
    pub const PROTECTED_TEXT: &str = "protected-text";
    pub const WITHDRAWN: &str = "dataset-withdrawn";
    pub const RESTRICTED: &str = "dataset-restricted";
    pub const COMMUNITY_WITHOUT_PERMISSION: &str = "community-controlled-without-permission";
    /// A dataset whose class (the file's or a column's) is `unreviewed`: refused for anything exported, packaged or published.
    pub const UNREVIEWED: &str = "dataset-unreviewed";
    /// A dictionary with the older `answer = "yes"` or `"unsure"` and no class: gated as restricted until a class is set.
    pub const CLASS_NOT_SET: &str = "sensitivity-class-not-set";
    pub const UNKNOWN_CLASS: &str = "unknown-sensitivity-class";
    /// A dictionary that cannot be read: missing, not UTF-8, not TOML, or a key of the wrong type.
    pub const DICTIONARY_UNREADABLE: &str = "dictionary-unreadable";
    /// A protected dataset whose raw file is not found, so its values cannot be fingerprinted.
    pub const SOURCE_MISSING: &str = "protected-source-missing";
    /// A protected dataset whose raw file is not text, so its values cannot be fingerprinted.
    pub const SOURCE_UNSCANNABLE: &str = "protected-source-unscannable";
    /// A file going out beside protected inputs that is neither text nor a picture or video, so it cannot be scanned.
    pub const FILE_UNSCANNABLE: &str = "file-unscannable";
    /// A folder the search for dictionaries could not read, so a dictionary in it would be missed.
    pub const FOLDER_UNREADABLE: &str = "folder-unreadable";
    /// A folder deeper than the search goes, so a dictionary in it would be missed.
    pub const FOLDER_TOO_DEEP: &str = "folder-too-deep";
    /// A symbolic link in the folder searched: the checks do not follow links, so what it points to would be missed.
    pub const SYMLINK: &str = "symlink";
    /// The model uses Indigenous or protected data but has no land acknowledgement file.
    pub const G4_NO_ACKNOWLEDGEMENT: &str = "info-g4-no-acknowledgement";
    /// The land acknowledgement is not in the Info word for word.
    pub const G4_ACKNOWLEDGEMENT_NOT_IN_INFO: &str = "info-g4-acknowledgement-not-in-info";
    /// The land acknowledgement comes after "What is it?".
    pub const G4_ACKNOWLEDGEMENT_LATE: &str = "info-g4-acknowledgement-after-what-is-it";
    /// The Info lacks the CARE citation or the words "CARE Principles".
    pub const G4_NO_CARE: &str = "info-g4-no-care-citation";
    /// A data file under `corpus/` that no dictionary covers and no entry of `corpus/NO-PROTECTED-DATA.toml` places.
    pub const CORPUS_NO_DICTIONARY: &str = "corpus-data-without-dictionary";
    /// The reviewed list `corpus/NO-PROTECTED-DATA.toml` is missing, a link, not UTF-8, not TOML or malformed.
    pub const CORPUS_LIST_UNREADABLE: &str = "corpus-exemptions-unreadable";
}

/// One finding: which rule, where, and which dataset and column it is about. It never holds the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// The rule's name (see [`rules`]).
    pub name: &'static str,
    /// The file the finding is in (a package or page path, or the dictionary for a dataset finding); empty from [`scan_text`].
    pub file: String,
    /// The line (from 1) of a fingerprint hit; 0 for a dataset finding.
    pub line: usize,
    /// The dataset's data file, by path from the folder searched; empty for a finding about a file or the Info.
    pub dataset: String,
    /// The column the value belongs to; empty when the dataset is not a table or for a dataset finding.
    pub column: String,
}

impl Rule {
    fn about_file(name: &'static str, file: &str) -> Rule {
        Rule {
            name,
            file: file.to_owned(),
            line: 0,
            dataset: String::new(),
            column: String::new(),
        }
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let at = match (self.file.is_empty(), self.line) {
            (true, 0) => String::new(),
            (true, l) => format!("line {l}: "),
            (false, 0) => format!("{}: ", self.file),
            (false, l) => format!("{}:{l}: ", self.file),
        };
        let column = if self.column.is_empty() {
            String::new()
        } else {
            format!(", column {}", self.column)
        };
        let what = match self.name {
            rules::PROTECTED_NUMBER => "holds a raw number of a protected dataset",
            rules::PROTECTED_TEXT => "holds a raw text value of a protected dataset",
            rules::WITHDRAWN => "the dataset's authority has withdrawn it",
            rules::RESTRICTED => "the dataset is restricted: local reading only",
            rules::COMMUNITY_WITHOUT_PERMISSION => {
                "the dataset is community-controlled without recorded permission, authority and care statement"
            }
            rules::UNREVIEWED => {
                "the dataset's sensitivity is not reviewed (no class, or unreviewed, in the file or a column): set [sensitivity] class before it is exported, packaged or published"
            }
            rules::CLASS_NOT_SET => {
                "the dictionary answers \"yes\" or \"unsure\" and its class is not set or unreviewed: it is treated as restricted until a person sets [sensitivity] class"
            }
            rules::UNKNOWN_CLASS => {
                "the dictionary names a sensitivity class that is not in the vocabulary"
            }
            rules::DICTIONARY_UNREADABLE => {
                "the dictionary cannot be read (missing, not TOML, or a key of the wrong type)"
            }
            rules::SOURCE_MISSING => {
                "the dataset is protected but its raw file is not found (keep it under data/private/), so it cannot be checked"
            }
            rules::SOURCE_UNSCANNABLE => {
                "the dataset is protected but its raw file is not text (keep a CSV copy under data/private/), so it cannot be checked"
            }
            rules::FOLDER_UNREADABLE => {
                "the folder cannot be read, so a data dictionary in it could be missed"
            }
            rules::FOLDER_TOO_DEEP => {
                "the folder is deeper than the search for data dictionaries goes, so one in it could be missed"
            }
            rules::SYMLINK => {
                "the path is a symbolic link, and the protected-data checks do not follow links: copy the file or folder in instead"
            }
            rules::FILE_UNSCANNABLE => {
                "the file is not text, a picture or a video (an archive, a spreadsheet, parquet, a PDF), so it cannot be checked beside protected inputs"
            }
            rules::G4_NO_ACKNOWLEDGEMENT => {
                "the model uses Indigenous or protected data but has no src/land-acknowledgement.txt"
            }
            rules::G4_ACKNOWLEDGEMENT_NOT_IN_INFO => {
                "the land acknowledgement is not in the Info word for word"
            }
            rules::G4_ACKNOWLEDGEMENT_LATE => {
                "the land acknowledgement must come before \"What is it?\" in the Info"
            }
            rules::G4_NO_CARE => {
                "the Info lacks the CARE citation and the words \"CARE Principles\""
            }
            rules::CORPUS_NO_DICTIONARY => {
                "a data file under corpus/ has no dictionary and no reviewed exemption in corpus/NO-PROTECTED-DATA.toml: write a dictionary beside it, or list it there after reading it"
            }
            rules::CORPUS_LIST_UNREADABLE => {
                "the reviewed list of corpus/ paths without protected data cannot be read or is malformed, so no corpus/ file can be passed"
            }
            _ => "a protected-data rule",
        };
        if self.dataset.is_empty() {
            write!(f, "{at}{} ({what}{column})", self.name)
        } else {
            write!(
                f,
                "{at}{} ({what}; dataset {}{column})",
                self.name, self.dataset
            )
        }
    }
}

/// One dataset in a provenance list: the data file, the SHA-256 of its dictionary, its class (the strictest
/// present, for display), whether it concerns Indigenous peoples or lands, the transforms its dictionary records, its permission
/// and whether it was withdrawn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetEntry {
    pub file: String,
    pub dictionary_sha256: String,
    pub class: String,
    pub indigenous: bool,
    #[serde(default)]
    pub transforms: Vec<String>,
    pub permission: String,
    pub withdrawn: bool,
}

impl DatasetEntry {
    /// Whether the dataset is protected: a class other than `public` and `unreviewed` (the strictest present, so any class
    /// present), or withdrawn. An unreviewed dataset is not protected here; it is refused for anything that goes out
    /// ([`rules::UNREVIEWED`]).
    pub fn is_protected(&self) -> bool {
        self.withdrawn
            || !matches!(
                self.class.as_str(),
                vocabulary::PUBLIC | vocabulary::UNREVIEWED
            )
    }
}

/// A column as a dictionary describes it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ColumnSensitivity {
    pub name: String,
    /// The column's own class, when the dictionary gives one.
    pub class: Option<String>,
    /// `drop`, `coarsen`, `pseudonymize`, `aggregate` or `none`.
    pub transform: String,
}

/// What [`parse_dictionary`] reads from a dictionary.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sensitivity {
    /// The file's class (`unreviewed` when the dictionary has none; `restricted` for an older protected answer with none).
    pub class: String,
    /// The dictionary has the older `answer = "yes"` or `"unsure"` and no class, or the class `unreviewed`.
    pub class_not_set: bool,
    pub indigenous: bool,
    pub authority: String,
    pub permission: String,
    pub care_statement: String,
    pub withdrawn: bool,
    pub columns: Vec<ColumnSensitivity>,
    /// Transforms a derived dictionary records (`column:transform`).
    pub transforms: Vec<String>,
}

impl Sensitivity {
    /// A column's class: its own, else the file's.
    pub fn column_class(&self, column: &str) -> &str {
        self.columns
            .iter()
            .find(|c| c.name == column)
            .and_then(|c| c.class.as_deref())
            .unwrap_or(&self.class)
    }

    /// The strictest of the file's class and its columns', for display ([`DatasetEntry::class`]); gates use [`Self::classes`].
    pub fn strictest(&self) -> &str {
        let mut best = self.class.as_str();
        for c in self.classes() {
            if strictness(c) > strictness(best) {
                best = c;
            }
        }
        best
    }

    /// Every class present: the file's and each column's own.
    pub fn classes(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.class.as_str())
            .chain(self.columns.iter().filter_map(|c| c.class.as_deref()))
    }
}

/// A class's place in [`vocabulary::BY_STRICTNESS`]; an unknown class is the strictest of all.
pub fn strictness(class: &str) -> usize {
    vocabulary::BY_STRICTNESS
        .iter()
        .position(|c| *c == class)
        .unwrap_or(vocabulary::BY_STRICTNESS.len())
}

/// A string key of `t`: absent is `None`, a value of another type is an error.
fn string_key(t: Option<&toml_edit::Item>, k: &str, at: &str) -> Result<Option<String>, String> {
    match t.and_then(|t| t.get(k)) {
        None => Ok(None),
        Some(i) => i
            .as_str()
            .map(|v| Some(v.trim().to_owned()))
            .ok_or_else(|| format!("{at}{k} must be a string")),
    }
}

/// A true/false key of `t`: absent is `false`, a value of another type (`"true"`, `1`) is an error.
fn bool_key(t: Option<&toml_edit::Item>, k: &str, at: &str) -> Result<bool, String> {
    match t.and_then(|t| t.get(k)) {
        None => Ok(false),
        Some(i) => i
            .as_bool()
            .ok_or_else(|| format!("{at}{k} must be true or false")),
    }
}

/// The invisible format characters (Unicode category Cf) that can reorder or hide text in a message; Python's `FORMAT_CHARS` is the
/// same list.
fn is_format_char(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x0600..=0x0605 | 0x061C | 0x06DD | 0x070F | 0x180E | 0x200B..=0x200F
        | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF | 0xFFF9..=0xFFFB
        | 0x110BD | 0x110CD | 0x13430..=0x1343F | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A
        | 0xE0001 | 0xE0020..=0xE007F)
}

/// Whether `p` (empty is fine) is a path inside a package: relative, no `..` or empty component, no drive letter or backslash.
/// Python's `relative_path_ok` is the same rule.
fn relative_path_ok(p: &str) -> bool {
    !p.starts_with('/')
        && !p.contains('\\')
        && !p.contains(':')
        && (p.is_empty() || p.split('/').all(|c| !c.is_empty() && c != ".." && c != "."))
}

/// Reads a package's provenance list ([`DATASETS_FILE`], `package.rs` `datasets_toml`): `contains_protected_inputs` and the
/// `[[datasets]]` entries. A key of the wrong type, a `datasets` that is not a list of tables or an entry with no `class` is an
/// error that names the key, never a value (nothing is read as a safe default).
fn parse_provenance(text: &str) -> Result<(bool, Vec<DatasetEntry>), String> {
    let doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| e.message().to_owned())?;
    let flag = match doc.get("contains_protected_inputs") {
        None => false,
        Some(v) => v
            .as_bool()
            .ok_or("contains_protected_inputs must be true or false")?,
    };
    let mut tables: Vec<&dyn toml_edit::TableLike> = Vec::new();
    match doc.get("datasets") {
        None => {}
        Some(item) => {
            if let Some(list) = item.as_array_of_tables() {
                tables.extend(list.iter().map(|t| t as &dyn toml_edit::TableLike));
            } else if let Some(list) = item.as_array() {
                for v in list {
                    tables.push(
                        v.as_inline_table()
                            .ok_or("datasets must be [[datasets]] tables")?,
                    );
                }
            } else {
                return Err("datasets must be [[datasets]] tables".to_owned());
            }
        }
    }
    let mut entries = Vec::new();
    for (i, t) in tables.into_iter().enumerate() {
        let at = format!("datasets[{i}].");
        let text = |k: &str| -> Result<Option<String>, String> {
            match t.get(k) {
                None => Ok(None),
                Some(v) => {
                    let v = v
                        .as_str()
                        .ok_or_else(|| format!("{at}{k} must be a string"))?
                        .trim();
                    // Text from a package of another study reaches messages and the next provenance list: no control
                    // characters.
                    if v.chars().any(|c| c.is_control() || is_format_char(c)) {
                        return Err(format!("{at}{k} holds a control or direction character"));
                    }
                    if k == "file" && !relative_path_ok(v) {
                        return Err(format!(
                            "{at}{k} must be a relative path inside the package"
                        ));
                    }
                    Ok(Some(v.to_owned()))
                }
            }
        };
        let flag = |k: &str| -> Result<bool, String> {
            match t.get(k) {
                None => Ok(false),
                Some(v) => v
                    .as_bool()
                    .ok_or_else(|| format!("{at}{k} must be true or false")),
            }
        };
        let mut transforms = Vec::new();
        match t.get("transforms") {
            None => {}
            Some(v) => {
                for x in v
                    .as_array()
                    .ok_or_else(|| format!("{at}transforms must be a list of strings"))?
                {
                    transforms.push(
                        x.as_str()
                            .ok_or_else(|| format!("{at}transforms must be a list of strings"))?
                            .to_owned(),
                    );
                }
            }
        }
        entries.push(DatasetEntry {
            file: text("file")?.unwrap_or_default(),
            dictionary_sha256: text("dictionary_sha256")?.unwrap_or_default(),
            class: text("class")?.ok_or_else(|| format!("{at}class is missing"))?,
            indigenous: flag("indigenous")?,
            transforms,
            permission: text("permission")?.unwrap_or_default(),
            withdrawn: flag("withdrawn")?,
        });
    }
    Ok((flag, entries))
}

/// Reads the sensitivity fields of a dictionary's text: the one place they are parsed here (`logos-project` reads the same fields
/// into its types; this does not depend on it). Missing keys take the spec's defaults; a key of the wrong type, a `[sensitivity]`
/// that is not a table or a `column` that is not `[[column]]` tables is an error, never a default. The error names the key,
/// never a value.
pub fn parse_dictionary(text: &str) -> Result<Sensitivity, String> {
    let doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| e.message().to_owned())?;
    let table = match doc.get("sensitivity") {
        None => None,
        Some(i) if i.is_table_like() => Some(i),
        Some(_) => return Err("sensitivity must be a [sensitivity] table".to_owned()),
    };
    let at = "sensitivity.";
    let answer = string_key(table, "answer", at)?;
    let legacy = answer.as_deref().is_some_and(|a| {
        vocabulary::LEGACY_PROTECTED_ANSWERS
            .iter()
            .any(|w| a.eq_ignore_ascii_case(w))
    });
    // The answer "yes" or "unsure" gates as restricted until a person sets a class: when the class is absent, and when it is
    // "unreviewed" (what the upload writes beside such an answer; as `logos-project` reads it).
    let (class, class_not_set) = match string_key(table, "class", at)? {
        // An empty class is an unknown one (refused as such, as Python's reading does), never "unreviewed".
        Some(c) if legacy && c == vocabulary::UNREVIEWED => {
            (vocabulary::RESTRICTED.to_owned(), true)
        }
        Some(c) => (c, false),
        None if legacy => (vocabulary::RESTRICTED.to_owned(), true),
        None => (vocabulary::UNREVIEWED.to_owned(), false),
    };
    let mut columns = Vec::new();
    if let Some(item) = doc.get("column") {
        let list = item
            .as_array_of_tables()
            .ok_or("column must be [[column]] tables")?;
        for (i, c) in list.iter().enumerate() {
            let at = format!("column[{i}].");
            let get = |k: &str| -> Result<Option<String>, String> {
                match c.get(k) {
                    None => Ok(None),
                    Some(v) => v
                        .as_str()
                        .map(|v| Some(v.trim().to_owned()))
                        .ok_or_else(|| format!("{at}{k} must be a string")),
                }
            };
            columns.push(ColumnSensitivity {
                name: get("name")?.ok_or_else(|| format!("{at}name is missing"))?,
                class: match get("sensitivity")? {
                    Some(v) if v.is_empty() => return Err(format!("{at}sensitivity is empty")),
                    other => other,
                },
                transform: get("transform")?.unwrap_or_else(|| "none".to_owned()),
            });
        }
    }
    // A `[columns.<name>]` table is not how a column's class is written; one that tries is refused, not ignored.
    if let Some(tables) = doc.get("columns").and_then(|i| i.as_table_like())
        && tables.iter().any(|(_, t)| {
            t.as_table_like()
                .is_some_and(|t| t.contains_key("sensitivity"))
        })
    {
        return Err(
            "a column's sensitivity goes in [[column]] tables, not [columns.<name>]".to_owned(),
        );
    }
    let mut transforms: Vec<String> = columns
        .iter()
        .filter(|c| !c.transform.is_empty() && c.transform != "none")
        .map(|c| format!("{}:{}", c.name, c.transform))
        .collect();
    // A derived dictionary's `transforms`: a list of strings, or of tables with `column` and `transform`.
    for item in [
        doc.get("transforms"),
        table.and_then(|t| t.get("transforms")),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(a) = item.as_array() {
            transforms.extend(a.iter().filter_map(|v| v.as_str()).map(str::to_owned));
            for v in a.iter().filter_map(|v| v.as_inline_table()) {
                let get = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("");
                transforms.push(format!("{}:{}", get("column"), get("transform")));
            }
        } else if let Some(a) = item.as_array_of_tables() {
            for t in a {
                let get = |k: &str| t.get(k).and_then(|x| x.as_str()).unwrap_or("");
                transforms.push(format!("{}:{}", get("column"), get("transform")));
            }
        }
    }
    transforms.dedup();
    Ok(Sensitivity {
        class,
        class_not_set,
        indigenous: bool_key(table, "indigenous", at)?,
        authority: string_key(table, "authority", at)?.unwrap_or_default(),
        permission: string_key(table, "permission", at)?.unwrap_or_else(|| "none".to_owned()),
        care_statement: string_key(table, "care_statement", at)?.unwrap_or_default(),
        withdrawn: bool_key(table, "withdrawn", at)?,
        columns,
        transforms,
    })
}

/// A fingerprint: the first 16 bytes of SHA-256(salt, kind, token).
type Print = [u8; 16];

/// The datasets of a model's folder (or a tree), their findings, and the fingerprints of their protected values. Its `Debug`
/// shows counts only.
pub struct ProtectedInputs {
    datasets: Vec<DatasetEntry>,
    refusals: Vec<Rule>,
    salt: [u8; 32],
    /// Fingerprint -> index into `sources`.
    numbers: HashMap<Print, u32>,
    texts: HashMap<Print, u32>,
    /// The word counts of the texts fingerprinted.
    text_words: BTreeSet<usize>,
    /// (dataset, column) of each fingerprint.
    sources: Vec<(String, String)>,
    /// A package that is not the model's own records `contains_protected_inputs = true`: the model reads
    /// protected inputs whatever its dictionaries say.
    foreign_protected: bool,
}

/// The fingerprint set of a tree ([`fingerprints_for_tree`]): the same type as a model folder's.
pub type FingerprintSet = ProtectedInputs;

impl fmt::Debug for ProtectedInputs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProtectedInputs")
            .field("datasets", &self.datasets.len())
            .field("refusals", &self.refusals.len())
            .field("fingerprints", &(self.numbers.len() + self.texts.len()))
            .finish()
    }
}

impl Drop for ProtectedInputs {
    fn drop(&mut self) {
        self.salt = [0; 32];
        self.numbers.clear();
        self.texts.clear();
    }
}

fn fresh_salt() -> [u8; 32] {
    use std::hash::{BuildHasher, Hasher};
    let mut h = Sha256::new();
    // `RandomState` is seeded from the operating system's randomness once per process and varied per instance.
    for i in 0..4u64 {
        let mut s = std::collections::hash_map::RandomState::new().build_hasher();
        s.write_u64(i);
        h.update(s.finish().to_le_bytes());
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    h.update(now.to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    h.finalize().into()
}

/// `text` in Unicode NFKC, the first step of normalization on both sides.
fn nfkc(text: &str) -> String {
    text.nfkc().collect()
}

/// The numbers in `text` as normalized tokens: each digit run with its decimals (and, in scientific notation, its decimal too),
/// then each run grouped in threes read without its separators.
fn number_tokens(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        let whole = &text[start..i];
        let mut frac = "";
        if i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
            let fs = i + 1;
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            frac = &text[fs..i];
        }
        let number_end = i;
        // Scientific notation: `e` or `E`, a sign, digits.
        let mut exponent = None;
        if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
            let mut j = i + 1;
            let negative = j < bytes.len() && bytes[j] == b'-';
            if j < bytes.len() && (bytes[j] == b'-' || bytes[j] == b'+') {
                j += 1;
            }
            let es = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > es && j - es <= 3 {
                let e: i64 = text[es..j].parse().unwrap_or(0);
                exponent = Some(if negative { -e } else { e });
                i = j;
            }
        }
        // A digit run inside a long run of letters and digits (a hash, an identifier, base 64) is not a number.
        let alnum = |b: u8| b.is_ascii_alphanumeric();
        let mut left = start;
        while left > 0 && alnum(bytes[left - 1]) {
            left -= 1;
        }
        let whole_end = start + whole.len();
        let mut right = number_end;
        while right < bytes.len() && alnum(bytes[right]) {
            right += 1;
        }
        let in_blob = |a: usize, b: usize| {
            b - a >= BLOB_CHARS && bytes[a..b].iter().any(u8::is_ascii_alphabetic)
        };
        let frac_start = if frac.is_empty() {
            whole_end
        } else {
            number_end - frac.len()
        };
        let blob = in_blob(left, if frac.is_empty() { right } else { whole_end })
            || (!frac.is_empty() && in_blob(frac_start, right));
        if blob {
            continue;
        }
        if let Some(t) = normalize_number(whole, frac) {
            out.push(t);
        }
        if let Some(e) = exponent
            && let Some(t) = shifted(whole, frac, e)
        {
            out.push(t);
        }
    }
    out.extend(grouped_tokens(text));
    out
}

/// `whole.frac` times ten to the `exponent`, as a normalized token (exactly, on the digits; never through a float).
fn shifted(whole: &str, frac: &str, exponent: i64) -> Option<String> {
    if exponent == 0 || exponent.abs() > MAX_EXPONENT {
        return None;
    }
    let digits = format!("{whole}{frac}");
    let point = whole.len() as i64 + exponent;
    let (w, f) = if point <= 0 {
        (
            "0".to_owned(),
            format!("{}{digits}", "0".repeat((-point) as usize)),
        )
    } else if point as usize >= digits.len() {
        (
            format!("{digits}{}", "0".repeat(point as usize - digits.len())),
            String::new(),
        )
    } else {
        (
            digits[..point as usize].to_owned(),
            digits[point as usize..].to_owned(),
        )
    };
    normalize_number(&w, &f)
}

/// The numbers grouped in threes in `text` (`523,417.82`, `1_000_000`, `523 417.82`), read without their separators: one to three
/// digits, then one or more groups of a separator and exactly three digits (the same separator throughout), then decimals.
fn grouped_tokens(text: &str) -> Vec<String> {
    let b = text.as_bytes();
    let digit = |k: usize| k < b.len() && b[k].is_ascii_digit();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if !digit(i) || (i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'.')) {
            i += 1;
            continue;
        }
        let start = i;
        while digit(i) {
            i += 1;
        }
        if i - start > 3 {
            continue;
        }
        let mut parts = vec![&text[start..i]];
        let mut sep = None;
        while i < b.len()
            && matches!(b[i], b',' | b'_' | b' ')
            && sep.is_none_or(|s| s == b[i])
            && digit(i + 1)
            && digit(i + 2)
            && digit(i + 3)
            && !digit(i + 4)
        {
            sep = Some(b[i]);
            parts.push(&text[i + 1..i + 4]);
            i += 4;
        }
        if parts.len() < 2 {
            continue;
        }
        let mut frac = "";
        if i + 1 < b.len() && b[i] == b'.' && digit(i + 1) {
            let fs = i + 1;
            i += 1;
            while digit(i) {
                i += 1;
            }
            frac = &text[fs..i];
        }
        // Every run of two to GROUPS_MAX groups (a cell before or after the number may be in the chain: `12 523 417.82`), the
        // decimals going with the last group only.
        let last = parts.len();
        for s in 0..last {
            for e in (s + 2)..=last.min(s + GROUPS_MAX) {
                let f = if e == last { frac } else { "" };
                if let Some(t) = normalize_number(&parts[s..e].concat(), f) {
                    out.push(t);
                }
            }
        }
    }
    out
}

/// A number's normalized token, when it is long enough to fingerprint.
fn normalize_number(whole: &str, frac: &str) -> Option<String> {
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let frac = frac.trim_end_matches('0');
    let digits = whole.len() + frac.len();
    if digits < NUMBER_MIN_DIGITS && frac.len() < NUMBER_MIN_DECIMALS {
        return None;
    }
    Some(if frac.is_empty() {
        whole.to_owned()
    } else {
        format!("{whole}.{frac}")
    })
}

/// A text's words, lowercased (the text is NFKC already).
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// A cell's normalized text, when it is long enough to fingerprint, and its word count.
fn normalize_text(cell: &str) -> Option<(String, usize)> {
    let mut w = words(cell);
    w.truncate(TEXT_MAX_WORDS);
    let joined = w.join(" ");
    (joined.chars().count() >= TEXT_MIN_CHARS).then_some((joined, w.len()))
}

/// The cells of a CSV or TSV text, row by row (quotes as RFC 4180 has them).
fn table_rows(text: &str, sep: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cell.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                cell.push(c);
            }
        } else if c == '"' {
            quoted = true;
        } else if c == sep {
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' {
            row.push(std::mem::take(&mut cell));
            if row.iter().any(|c| !c.trim().is_empty()) {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
        } else if c != '\r' {
            cell.push(c);
        }
    }
    row.push(cell);
    if row.iter().any(|c| !c.trim().is_empty()) {
        rows.push(row);
    }
    rows
}

fn extension(path: &str) -> String {
    Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// Whether `path` names a picture, video or sound ([`vocabulary::MEDIA_EXTENSIONS`]). A name only: what a file is to the scan is
/// decided by its bytes ([`content_of`]).
pub fn is_media(path: &str) -> bool {
    vocabulary::MEDIA_EXTENSIONS.contains(&extension(path).as_str())
}

/// What a file is to the scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// Text, decoded and with NUL characters removed (not yet NFKC).
    Text(String),
    /// A picture, video, sound or font, by its magic bytes ([`media_magic`]): it cannot be scanned, and needs the Info's acknowledgement text
    /// beside protected inputs.
    Media,
    /// Anything else (an archive, a spreadsheet, parquet, a PDF, other bytes): it cannot be scanned.
    Unscannable,
}

/// The magic numbers of archives and containers: never read as text or media, whatever the file is called.
fn is_container(bytes: &[u8]) -> bool {
    const MAGIC: [&[u8]; 9] = [
        b"PK\x03\x04",
        b"PK\x05\x06",
        b"\x1f\x8b",
        b"\xfd7zXZ",
        b"7z\xbc\xaf",
        b"PAR1",
        b"%PDF-",
        b"\x28\xb5\x2f\xfd",
        b"Rar!\x1a\x07",
    ];
    MAGIC.iter().any(|m| bytes.starts_with(m))
        || (bytes.starts_with(b"BZh") && bytes.get(4..10) == Some(b"1AY&SY".as_slice()))
}

/// Whether `bytes` start with the magic of a picture, video, sound or font format: PNG, JPEG, GIF, RIFF (WEBP, WAV, AVI), ISO
/// base media (`ftyp`: MP4, MOV, M4V, AVIF, HEIC), OGG, WOFF, WOFF2, TrueType or OpenType. Not PDF: a PDF holds text, so it is
/// refused as a container. The file's name plays no part (a file called `.png` without this magic is not media).
pub fn media_magic(bytes: &[u8]) -> bool {
    const MAGIC: [&[u8]; 11] = [
        b"\x89PNG\r\n\x1a\n",
        b"\xff\xd8\xff",
        b"GIF87a",
        b"GIF89a",
        b"RIFF",
        b"OggS",
        b"wOFF",
        b"wOF2",
        b"\x00\x01\x00\x00",
        b"OTTO",
        b"true",
    ];
    MAGIC.iter().any(|m| bytes.starts_with(m)) || bytes.get(4..8) == Some(b"ftyp".as_slice())
}

/// The runs of `min` or more printable ASCII characters in `bytes` (what `strings` shows; a line break ends a run), one per line:
/// the text a picture could carry inside it.
fn printable_runs(bytes: &[u8], min: usize) -> String {
    let mut out = String::new();
    let mut run = String::new();
    for &b in bytes.iter().chain(std::iter::once(&0u8)) {
        if b == b'\t' || (0x20..0x7f).contains(&b) {
            run.push(char::from(b));
        } else {
            if run.len() >= min {
                out.push_str(&run);
                out.push('\n');
            }
            run.clear();
        }
    }
    out
}

/// The shortest printable run inside a picture that is scanned (a `523417.82,1` line is 11 characters).
const MEDIA_RUN_MIN: usize = 4;
/// Inside a picture, a run shorter than this gives only numbers with decimals or of six digits or more: random bytes make short
/// runs of a few digits often, and a four-digit year or count would refuse real pictures.
const MEDIA_RUN_ALL_NUMBERS: usize = 16;

/// UTF-16 text without a byte-order mark: zero bytes in nine tenths or more of the odd (little-endian) or even (big-endian)
/// positions and almost none in the others (UTF-16 Latin text). Other UTF-16 text without a mark is not UTF-8 either, so it is
/// refused, not read wrongly.
fn utf16_without_mark(bytes: &[u8]) -> Option<bool> {
    if bytes.len() < 4 || !bytes.len().is_multiple_of(2) {
        return None;
    }
    let half = bytes.len() / 2;
    let even = bytes.iter().step_by(2).filter(|b| **b == 0).count();
    let odd = bytes.iter().skip(1).step_by(2).filter(|b| **b == 0).count();
    if odd * 10 >= half * 9 && even * 20 <= half {
        Some(true)
    } else if even * 10 >= half * 9 && odd * 20 <= half {
        Some(false)
    } else {
        None
    }
}

fn decode_utf16(bytes: &[u8], little: bool) -> Option<String> {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| {
            if little {
                u16::from_le_bytes(*c)
            } else {
                u16::from_be_bytes(*c)
            }
        })
        .collect();
    String::from_utf16(&units).ok()
}

/// What `bytes` (the file `path`) is to the scan, by its content: a container (archive, PDF, parquet) is unscannable; text is UTF-8,
/// UTF-16 with or without a byte-order mark, or, for a text extension and no control bytes, Latin-1; a file with a media magic
/// ([`media_magic`]) is media; anything else is unscannable, whatever it is called. Stable API.
pub fn content_of(path: &str, bytes: &[u8]) -> Content {
    let clean = |t: String| {
        Content::Text(if t.contains('\0') {
            t.replace('\0', "")
        } else {
            t
        })
    };
    if is_container(bytes) {
        return Content::Unscannable;
    }
    if let Some(rest) = bytes.strip_prefix(b"\xef\xbb\xbf") {
        return std::str::from_utf8(rest).map_or(Content::Unscannable, |t| clean(t.to_owned()));
    }
    for (mark, little) in [(b"\xff\xfe", true), (b"\xfe\xff", false)] {
        if let Some(rest) = bytes.strip_prefix(mark) {
            return decode_utf16(rest, little).map_or(Content::Unscannable, clean);
        }
    }
    if let Some(little) = utf16_without_mark(bytes)
        && let Some(t) = decode_utf16(bytes, little)
    {
        return clean(t);
    }
    if let Ok(t) = std::str::from_utf8(bytes) {
        return clean(t.to_owned());
    }
    // A text name and no control bytes: Latin-1 (every byte a character, so no digit is lost), before any media magic
    // (a Latin-1 CSV starting `true,` or `RIFF` is text). A binary file with a text name has control bytes and is not read.
    if vocabulary::TEXT_EXTENSIONS.contains(&extension(path).as_str())
        && !bytes
            .iter()
            .any(|b| *b < 0x20 && !matches!(*b, b'\n' | b'\r' | b'\t'))
    {
        return Content::Text(bytes.iter().map(|&b| char::from(b)).collect());
    }
    if media_magic(bytes) {
        return Content::Media;
    }
    Content::Unscannable
}

/// A file's text for the scan ([`content_of`]): `None` for pictures, video and files that cannot be scanned.
pub fn scannable_text(path: &str, bytes: &[u8]) -> Option<String> {
    match content_of(path, bytes) {
        Content::Text(t) => Some(t),
        _ => None,
    }
}

/// Decodes base 64 (standard or URL-safe, padding optional); `None` when `s` is not base 64.
fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits = 0;
    for c in s.bytes().take_while(|c| *c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// The runs of base 64 characters in `line` that are long enough to decode.
fn base64_runs(line: &str) -> Vec<&str> {
    let is_b64 = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'-' | b'_' | b'=');
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if !is_b64(b[i]) {
            i += 1;
            continue;
        }
        let s = i;
        while i < b.len() && is_b64(b[i]) {
            i += 1;
        }
        if i - s >= BASE64_MIN_CHARS {
            out.push(&line[s..i]);
        }
    }
    out
}

/// What one search of a model's folder found ([`dictionaries`]).
#[derive(Default)]
struct Found {
    /// The `*.dictionary.toml` files, by path from the folder searched with `/`, in name order.
    dictionaries: Vec<String>,
    /// The [`DATASETS_FILE`] of every package folder that is not the model's own, by path from the folder searched.
    provenance: Vec<String>,
    findings: Vec<Rule>,
}

/// The state of one search: what it leaves out and what it has already worked out about links (one answer per link target, so a
/// large tree behind a link is walked once).
struct Walk<'a> {
    base: &'a Path,
    excluded: &'a [PathBuf],
    links: HashMap<PathBuf, bool>,
    found: Found,
}

impl Walk<'_> {
    fn rel(&self, p: &Path) -> String {
        p.strip_prefix(self.base)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default()
    }

    fn unreadable(&mut self, p: &Path) {
        let f = Rule::about_file(rules::FOLDER_UNREADABLE, &self.rel(p));
        self.found.findings.push(f);
    }

    /// Whether the link at `link` hides dictionaries ([`link_holds_unseen_dictionaries`]), asked once per target.
    fn link_hides(&mut self, link: &Path) -> bool {
        let Ok(target) = link.canonicalize() else {
            return true;
        };
        if let Some(known) = self.links.get(&target) {
            return *known;
        }
        let answer = link_holds_unseen_dictionaries(link, self.base, self.excluded);
        self.links.insert(target, answer);
        answer
    }

    fn go(&mut self, dir: &Path, depth: usize, own_output: bool) {
        let mut entries = Vec::new();
        match std::fs::read_dir(dir) {
            Ok(list) => {
                for e in list {
                    match e {
                        Ok(e) => entries.push(e),
                        Err(_) => self.unreadable(dir),
                    }
                }
            }
            Err(_) => return self.unreadable(dir),
        }
        entries.sort_by_key(|e| e.file_name());
        let is_package = PACKAGE_MARKERS
            .iter()
            .chain(PACKAGE_PROJECT_FILES.iter())
            .any(|m| dir.join(m).is_file());
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            let Ok(t) = e.file_type() else {
                self.unreadable(&path);
                continue;
            };
            if t.is_symlink() {
                let finding = Rule::about_file(rules::SYMLINK, &self.rel(&path));
                // A link named like a dictionary, or like a package's provenance list, cannot be read as one: a finding.
                if name.ends_with(vocabulary::DICTIONARY_SUFFIX)
                    || (is_package && name == DATASETS_FILE)
                    || (!std::fs::metadata(&path).is_ok_and(|m| m.is_file())
                        && self.link_hides(&path))
                {
                    self.found.findings.push(finding);
                }
                // Any other link is a file that is not a dictionary (what it covers is [`covered_by`]'s) or a folder that holds
                // none this search does not see, which changes nothing.
                continue;
            }
            if t.is_dir() {
                if TREE_SKIPPED_NAMES.contains(&name.as_str())
                    || self.excluded.iter().any(|x| same_folder(x, &path))
                    || (own_output && own_package(self.base, &path))
                {
                    continue;
                }
                if depth + 1 >= MAX_TREE_DEPTH {
                    let f = Rule::about_file(rules::FOLDER_TOO_DEEP, &self.rel(&path));
                    self.found.findings.push(f);
                    continue;
                }
                let own = depth == 0 && OWN_OUTPUT_FOLDERS.contains(&name.as_str());
                self.go(&path, depth + 1, own);
            } else if !t.is_file() {
                // Symbolic links were handled above (the `is_symlink` branch: `symlink` findings). Here is what is neither a link, a
                // folder nor a regular file: a FIFO, socket or device named like a dictionary or a provenance list cannot be read as
                // one and is never opened. Python's `unreadable` channel (`disk_unreadable`) gives the same refusal.
                if name.ends_with(vocabulary::DICTIONARY_SUFFIX) || name == DATASETS_FILE {
                    let f = Rule::about_file(rules::DICTIONARY_UNREADABLE, &self.rel(&path));
                    self.found.findings.push(f);
                }
            } else if t.is_file() {
                if name.ends_with(vocabulary::DICTIONARY_SUFFIX) {
                    let rel = self.rel(&path);
                    self.found.dictionaries.push(rel);
                } else if is_package && name == DATASETS_FILE {
                    // A package that is not this model's own: its provenance list counts, whatever its dictionaries say.
                    let rel = self.rel(&path);
                    self.found.provenance.push(rel);
                }
            }
        }
    }
}

/// The `*.dictionary.toml` files under `dir` (and the provenance lists of the packages in it that are not the model's own), by
/// path from it with `/`, in name order, and the findings of the search. It does not enter the folders `excluded`, folders
/// named in [`TREE_SKIPPED_NAMES`] or, inside the model's own output folders ([`OWN_OUTPUT_FOLDERS`]), packages this model wrote
/// ([`own_package`]). A folder it cannot read and one deeper than [`MAX_TREE_DEPTH`] are findings, never a silent skip.
/// A symbolic link is never followed: a link that is a dictionary is always a finding (what it holds cannot be read as one), and
/// so is a link to a folder that holds dictionaries this search does not otherwise see ([`link_holds_unseen_dictionaries`]); any
/// other link (a `data/latest` pointing at a folder of the model, a `.venv`) is not one (it changes nothing for a
/// model of public data).
fn dictionaries(dir: &Path, excluded: &[PathBuf]) -> Found {
    let mut walk = Walk {
        base: dir,
        excluded,
        links: HashMap::new(),
        found: Found::default(),
    };
    walk.go(dir, 0, false);
    walk.found
}

/// Whether the folder a symbolic link points to holds a dictionary the search of the model's folder does not see: it is outside
/// `base`, or inside a folder the search leaves out, and it has a `*.dictionary.toml` at any depth. A target that cannot be read,
/// is too deep or is too big to look through counts as holding one (fail closed).
fn link_holds_unseen_dictionaries(link: &Path, base: &Path, excluded: &[PathBuf]) -> bool {
    fn holds(dir: &Path, depth: usize, seen: &mut usize) -> bool {
        if depth >= MAX_TREE_DEPTH {
            return true;
        }
        let Ok(list) = std::fs::read_dir(dir) else {
            return true;
        };
        for e in list {
            *seen += 1;
            let Ok(e) = e else { return true };
            if *seen > MAX_LINK_ENTRIES {
                return true;
            }
            match e.file_type() {
                Ok(t) if t.is_dir() => {
                    if holds(&e.path(), depth + 1, seen) {
                        return true;
                    }
                }
                Ok(_) => {
                    if e.file_name()
                        .to_string_lossy()
                        .ends_with(vocabulary::DICTIONARY_SUFFIX)
                    {
                        return true;
                    }
                }
                Err(_) => return true,
            }
        }
        false
    }
    let (Ok(target), Ok(base)) = (link.canonicalize(), base.canonicalize()) else {
        return true;
    };
    if let Ok(rel) = target.strip_prefix(&base) {
        let skipped = rel
            .components()
            .any(|c| TREE_SKIPPED_NAMES.iter().any(|n| c.as_os_str() == *n));
        let left_out = excluded
            .iter()
            .any(|x| x.canonicalize().is_ok_and(|x| target.starts_with(x)));
        if !skipped && !left_out {
            return false;
        }
    }
    holds(&target, 0, &mut 0)
}

fn same_folder(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

/// The data a dictionary named `<name>.dictionary.toml` covers in `folder` (both relative to `dir`), by path from `dir`, in name
/// order: the dictionary resolver, the same as the Python one in the publishing package.
/// 1. File form: `<name>` when it is a file whose name has an extension (`sites.csv.dictionary.toml` covers `sites.csv`).
/// 2. Stem form: every file `<name>.<ext>` with one extension that is not a dictionary (`sites.dictionary.toml` covers
///    `sites.csv`, never `sites.derived.csv`).
/// 3. Folder form: when `<name>/` is a folder, every file under it at any depth but dictionaries (`fitness-runs.dictionary.toml`
///    covers `fitness-runs/**`).
///
/// The three add up. A folder that cannot be read is a finding.
fn covered_by(dir: &Path, folder: &Path, name: &str, findings: &mut Vec<Rule>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let here = dir.join(folder);
    let shown = |p: &Path| p.to_string_lossy().replace('\\', "/");
    // A link is a finding and is never followed.
    let target = std::fs::symlink_metadata(here.join(name)).ok();
    if !name.is_empty() && target.as_ref().is_some_and(|m| m.file_type().is_symlink()) {
        findings.push(Rule::about_file(rules::SYMLINK, &shown(&folder.join(name))));
    }
    let target = target.filter(|m| !m.file_type().is_symlink());
    if !name.is_empty()
        && target.as_ref().is_some_and(|m| m.is_file())
        && Path::new(name).extension().is_some()
    {
        out.push(folder.join(name));
    }
    if let Ok(list) = std::fs::read_dir(&here) {
        for e in list.filter_map(Result::ok) {
            let n = e.file_name().to_string_lossy().into_owned();
            let stem_form = !n.ends_with(vocabulary::DICTIONARY_SUFFIX)
                && n.strip_prefix(name)
                    .and_then(|rest| rest.strip_prefix('.'))
                    .is_some_and(|ext| !ext.is_empty() && !ext.contains('.'));
            if !stem_form {
                continue;
            }
            match e.file_type() {
                Ok(t) if t.is_symlink() => {
                    findings.push(Rule::about_file(rules::SYMLINK, &shown(&folder.join(&n))))
                }
                Ok(t) if t.is_file() => out.push(folder.join(&n)),
                _ => {}
            }
        }
    }
    if !name.is_empty() && target.as_ref().is_some_and(|m| m.is_dir()) {
        fn walk(
            dir: &Path,
            rel: &Path,
            depth: usize,
            out: &mut Vec<PathBuf>,
            findings: &mut Vec<Rule>,
        ) {
            let shown = || rel.to_string_lossy().replace('\\', "/");
            if depth >= MAX_TREE_DEPTH {
                return findings.push(Rule::about_file(rules::FOLDER_TOO_DEEP, &shown()));
            }
            let Ok(list) = std::fs::read_dir(dir.join(rel)) else {
                return findings.push(Rule::about_file(rules::FOLDER_UNREADABLE, &shown()));
            };
            for e in list {
                let Ok(e) = e else {
                    findings.push(Rule::about_file(rules::FOLDER_UNREADABLE, &shown()));
                    continue;
                };
                let n = e.file_name().to_string_lossy().into_owned();
                match e.file_type() {
                    Ok(t) if t.is_symlink() => findings.push(Rule::about_file(
                        rules::SYMLINK,
                        &rel.join(&n).to_string_lossy().replace('\\', "/"),
                    )),
                    Ok(t) if t.is_dir() => walk(dir, &rel.join(&n), depth + 1, out, findings),
                    Ok(t) if t.is_file() && !n.ends_with(vocabulary::DICTIONARY_SUFFIX) => {
                        out.push(rel.join(&n))
                    }
                    Ok(_) => {}
                    Err(_) => findings.push(Rule::about_file(rules::FOLDER_UNREADABLE, &shown())),
                }
            }
        }
        walk(dir, &folder.join(name), 0, &mut out, findings);
    }
    out.sort();
    out.dedup();
    out
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl ProtectedInputs {
    /// Reads the dictionaries under `dir` (a model's folder, every folder in it) and fingerprints the raw values of their
    /// protected datasets. It does not fail: what it cannot read is a refusal.
    pub fn of_model_folder(dir: &Path) -> ProtectedInputs {
        Self::of_model_folder_excluding(dir, &[])
    }

    /// [`Self::of_model_folder`] without the folders `excluded` (a package being written inside the project, so that the files it
    /// carries are not read back as datasets of their own). Only these folders are left out.
    pub fn of_model_folder_excluding(dir: &Path, excluded: &[PathBuf]) -> ProtectedInputs {
        Self::build(dir, excluded)
    }

    fn build(dir: &Path, excluded: &[PathBuf]) -> ProtectedInputs {
        // The parent of a bare file name is empty: it is the current folder.
        let dir = if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        };
        let mut me = ProtectedInputs {
            datasets: Vec::new(),
            refusals: Vec::new(),
            salt: fresh_salt(),
            numbers: HashMap::new(),
            texts: HashMap::new(),
            text_words: BTreeSet::new(),
            sources: Vec::new(),
            foreign_protected: false,
        };
        let found = dictionaries(dir, excluded);
        me.refusals.extend(found.findings);
        for rel in found.dictionaries {
            me.add_dataset(dir, &rel);
        }
        for rel in found.provenance {
            me.add_provenance(dir, &rel);
        }
        let mut seen = Vec::new();
        me.refusals.retain(|r| {
            let new = !seen.contains(r);
            if new {
                seen.push(r.clone());
            }
            new
        });
        me
    }

    fn refuse(&mut self, name: &'static str, dictionary: &str, dataset: &str) {
        self.refusals.push(Rule {
            name,
            file: dictionary.to_owned(),
            line: 0,
            dataset: dataset.to_owned(),
            column: String::new(),
        });
    }

    /// The `datasets.toml` of a package that is not the model's own ([`own_package`]): its entries count as datasets of the model
    /// (class, Indigenous flag, withdrawn, permission), whatever the dictionaries the package ships say or whether it ships any. The
    /// file is read as strictly as a dictionary: a file that does not parse, a mistyped key or an entry without a class is
    /// [`rules::DICTIONARY_UNREADABLE`]. The raw values of a protected entry are not in a package, so one with a class above
    /// `unreviewed` is [`rules::SOURCE_MISSING`], as a dictionary with no raw file is.
    fn add_provenance(&mut self, dir: &Path, file: &str) {
        let folder = Path::new(file)
            .parent()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let bytes = match std::fs::read(dir.join(file)) {
            Ok(b) => b,
            Err(_) => return self.refuse(rules::DICTIONARY_UNREADABLE, file, file),
        };
        let Ok(entries) = std::str::from_utf8(&bytes)
            .map_err(|e| e.to_string())
            .and_then(parse_provenance)
        else {
            return self.refuse(rules::DICTIONARY_UNREADABLE, file, file);
        };
        self.foreign_protected |= entries.0;
        for mut e in entries.1 {
            e.file = if folder.is_empty() {
                e.file
            } else {
                format!("{folder}/{}", e.file)
            };
            let data = if e.file.is_empty() {
                file.to_owned()
            } else {
                e.file.clone()
            };
            if strictness(&e.class) >= vocabulary::BY_STRICTNESS.len() {
                self.refuse(rules::UNKNOWN_CLASS, file, &data);
            }
            if e.withdrawn {
                self.refuse(rules::WITHDRAWN, file, &data);
            }
            if e.class == vocabulary::RESTRICTED {
                self.refuse(rules::RESTRICTED, file, &data);
            }
            if e.class == vocabulary::COMMUNITY_CONTROLLED
                && e.permission != vocabulary::PERMISSION_RECORDED
            {
                self.refuse(rules::COMMUNITY_WITHOUT_PERMISSION, file, &data);
            }
            if e.class == vocabulary::UNREVIEWED {
                self.refuse(rules::UNREVIEWED, file, &data);
            }
            if strictness(&e.class) > strictness(vocabulary::UNREVIEWED)
                && strictness(&e.class) < vocabulary::BY_STRICTNESS.len()
            {
                self.refuse(rules::SOURCE_MISSING, file, &data);
            }
            self.datasets.push(e);
        }
    }

    fn add_dataset(&mut self, dir: &Path, dictionary: &str) {
        // The data: what the dictionary covers ([`covered_by`]) beside it, in a `private/` beside it, and in the `data/private/` of
        // the dictionary's folder and of every folder above it, up to `dir`: all of it (a note beside the dictionary
        // must not hide the raw file kept back).
        let base = dictionary.trim_end_matches(vocabulary::DICTIONARY_SUFFIX);
        let name = Path::new(base)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let beside = Path::new(base)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let rel = |p: &Path| p.to_string_lossy().replace('\\', "/");
        let mut folders = vec![beside.clone(), beside.join("private")];
        let mut up = Some(beside.as_path());
        while let Some(a) = up {
            folders.push(a.join("data").join("private"));
            up = a.parent();
        }
        let mut findings = Vec::new();
        let mut files: Vec<PathBuf> = Vec::new();
        let mut at: Option<PathBuf> = None;
        for folder in &folders {
            let c = covered_by(dir, folder, &name, &mut findings);
            if !c.is_empty() {
                at.get_or_insert_with(|| folder.clone());
                files.extend(c);
            }
        }
        files.sort();
        files.dedup();
        let at = at.unwrap_or_default();
        self.refusals.extend(findings);
        // The provenance name: the folder (with a `/`) for the folder form, else the first file covered.
        let data = if !files.is_empty() && dir.join(&at).join(&name).is_dir() {
            format!("{}/", rel(&at.join(&name)))
        } else {
            files.first().map_or_else(|| base.to_owned(), |f| rel(f))
        };
        let bytes = match std::fs::read(dir.join(dictionary)) {
            Ok(b) => b,
            Err(_) => return self.refuse(rules::DICTIONARY_UNREADABLE, dictionary, &data),
        };
        let parsed = std::str::from_utf8(&bytes)
            .map_err(|e| e.to_string())
            .and_then(parse_dictionary);
        let Ok(sens) = parsed else {
            return self.refuse(rules::DICTIONARY_UNREADABLE, dictionary, &data);
        };
        self.datasets.push(DatasetEntry {
            file: data.clone(),
            dictionary_sha256: sha256_hex(&bytes),
            class: sens.strictest().to_owned(),
            indigenous: sens.indigenous,
            transforms: sens.transforms.clone(),
            permission: sens.permission.clone(),
            withdrawn: sens.withdrawn,
        });
        // Every gate against every class present.
        if sens
            .classes()
            .any(|c| strictness(c) >= vocabulary::BY_STRICTNESS.len())
        {
            self.refuse(rules::UNKNOWN_CLASS, dictionary, &data);
        }
        if sens.class_not_set {
            self.refuse(rules::CLASS_NOT_SET, dictionary, &data);
        }
        if sens.withdrawn {
            self.refuse(rules::WITHDRAWN, dictionary, &data);
        }
        if sens.classes().any(|c| c == vocabulary::RESTRICTED) {
            self.refuse(rules::RESTRICTED, dictionary, &data);
        }
        if sens
            .classes()
            .any(|c| c == vocabulary::COMMUNITY_CONTROLLED)
            && (sens.permission != vocabulary::PERMISSION_RECORDED
                || sens.authority.is_empty()
                || sens.care_statement.is_empty())
        {
            self.refuse(rules::COMMUNITY_WITHOUT_PERMISSION, dictionary, &data);
        }
        if sens.classes().any(|c| c == vocabulary::UNREVIEWED) {
            self.refuse(rules::UNREVIEWED, dictionary, &data);
        }
        if !sens
            .classes()
            .any(|c| strictness(c) > strictness(vocabulary::UNREVIEWED))
        {
            return;
        }
        if files.is_empty() {
            return self.refuse(rules::SOURCE_MISSING, dictionary, &data);
        }
        for f in &files {
            let file = rel(f);
            let Ok(raw_bytes) = std::fs::read(dir.join(f)) else {
                self.refuse(rules::SOURCE_MISSING, dictionary, &file);
                continue;
            };
            let Some(text) = scannable_text(&file, &raw_bytes) else {
                self.refuse(rules::SOURCE_UNSCANNABLE, dictionary, &file);
                continue;
            };
            drop(raw_bytes);
            self.add_raw(&file, &sens, &nfkc(&text));
        }
    }

    /// The fingerprints of one raw file of a protected dataset (`file`, by path from the folder searched), from its text (NFKC).
    fn add_raw(&mut self, file: &str, sens: &Sensitivity, text: &str) {
        match extension(file).as_str() {
            "csv" | "tsv" => self.add_table(file, sens, text, file),
            ext => {
                let text_too = sens
                    .classes()
                    .any(|c| vocabulary::TEXT_CLASSES.contains(&c));
                let source = self.source(file, "");
                for t in number_tokens(text) {
                    let p = self.print(b'n', &t);
                    self.numbers.insert(p, source);
                }
                if text_too && matches!(ext, "json" | "geojson") {
                    let mut strings = Vec::new();
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(text) {
                        json_strings(&v, &mut strings);
                    }
                    for s in strings {
                        self.add_text(&s, source);
                    }
                }
            }
        }
    }

    fn source(&mut self, dataset: &str, column: &str) -> u32 {
        if let Some(i) = self
            .sources
            .iter()
            .position(|(d, c)| d == dataset && c == column)
        {
            return i as u32;
        }
        self.sources.push((dataset.to_owned(), column.to_owned()));
        (self.sources.len() - 1) as u32
    }

    fn print(&self, kind: u8, token: &str) -> Print {
        let mut h = Sha256::new();
        h.update(self.salt);
        h.update([kind]);
        h.update(token.as_bytes());
        let d = h.finalize();
        let mut p = [0u8; 16];
        p.copy_from_slice(&d[..16]);
        p
    }

    fn add_text(&mut self, cell: &str, source: u32) {
        if let Some((t, n)) = normalize_text(cell) {
            let p = self.print(b't', &t);
            self.texts.insert(p, source);
            self.text_words.insert(n);
        }
    }

    fn add_table(&mut self, data: &str, sens: &Sensitivity, text: &str, name: &str) {
        let sep = if extension(name) == "tsv"
            || text
                .lines()
                .next()
                .is_some_and(|l| l.contains('\t') && !l.contains(','))
        {
            '\t'
        } else {
            ','
        };
        let mut rows = table_rows(text, sep).into_iter();
        let header: Vec<String> = rows
            .next()
            .unwrap_or_default()
            .into_iter()
            .map(|h| h.trim().to_owned())
            .collect();
        let classes: Vec<String> = header
            .iter()
            .map(|h| sens.column_class(h).to_owned())
            .collect();
        let sources: Vec<Option<u32>> = header
            .iter()
            .zip(&classes)
            .map(|(h, c)| {
                (strictness(c) > strictness(vocabulary::UNREVIEWED)).then(|| self.source(data, h))
            })
            .collect();
        let file_source = (strictness(&sens.class) > strictness(vocabulary::UNREVIEWED))
            .then(|| self.source(data, ""));
        for row in rows {
            for (i, cell) in row.iter().enumerate() {
                // A cell past the header's columns takes the file's class.
                let (source, class) = match sources.get(i) {
                    Some(s) => (*s, classes[i].as_str()),
                    None => (file_source, sens.class.as_str()),
                };
                let Some(source) = source else { continue };
                for t in number_tokens(cell) {
                    let p = self.print(b'n', &t);
                    self.numbers.insert(p, source);
                }
                if vocabulary::TEXT_CLASSES.contains(&class) {
                    self.add_text(cell, source);
                }
            }
        }
    }

    /// The datasets found, for a provenance list, in path order.
    pub fn datasets(&self) -> &[DatasetEntry] {
        &self.datasets
    }

    /// Whether any dataset is protected ([`DatasetEntry::is_protected`]): a run record then says `contains_protected_inputs = true`.
    pub fn contains_protected_inputs(&self) -> bool {
        self.foreign_protected || self.datasets.iter().any(DatasetEntry::is_protected)
    }

    /// Whether the Info must carry the acknowledgement text: a dataset is protected or concerns Indigenous peoples or lands.
    pub fn needs_g4(&self) -> bool {
        self.contains_protected_inputs() || self.datasets.iter().any(|d| d.indigenous)
    }

    /// The findings about the datasets themselves: those no tool may ship (unreviewed ones included), and the protected ones that
    /// cannot be checked. Packages, pages and reply exports refuse on any of them.
    pub fn refusals(&self) -> &[Rule] {
        &self.refusals
    }

    /// The refusals that stop a recording: all of them but [`rules::UNREVIEWED`] (a recording is made locally; what it writes is
    /// scanned, so a protected dataset that cannot be checked stops it too).
    pub fn recording_refusals(&self) -> Vec<Rule> {
        self.refusals
            .iter()
            .filter(|r| r.name != rules::UNREVIEWED)
            .cloned()
            .collect()
    }

    /// The refusals that mean the fingerprint set is not complete: a dictionary that cannot be read or names an unknown class, a
    /// protected dataset whose raw file is missing or not text.
    pub fn incomplete(&self) -> Vec<Rule> {
        self.refusals
            .iter()
            .filter(|r| {
                matches!(
                    r.name,
                    rules::DICTIONARY_UNREADABLE
                        | rules::UNKNOWN_CLASS
                        | rules::SOURCE_MISSING
                        | rules::SOURCE_UNSCANNABLE
                        | rules::FOLDER_UNREADABLE
                        | rules::FOLDER_TOO_DEEP
                        | rules::SYMLINK
                )
            })
            .cloned()
            .collect()
    }

    /// Whether there is nothing to look for (no protected values).
    pub fn has_fingerprints(&self) -> bool {
        !self.numbers.is_empty() || !self.texts.is_empty()
    }

    /// The fingerprint hits in `text`, which is the file `file`: one finding per rule, line and column. The text is put in NFKC
    /// first, and base 64 runs that decode to text are scanned too (their findings at the run's line).
    pub fn hits(&self, file: &str, text: &str) -> Vec<Rule> {
        self.hits_in(file, text, Strictness::Every)
    }

    /// [`Self::hits`] for the tree check, which reads every file of a source tree: in a data file ([`is_data_file`]) every
    /// protected value counts; anywhere else (prose, code, a model's text) only a distinctive one does ([`Strictness::Distinctive`]),
    /// since a short number or a common word in a sentence is not a leak of the column it also appears in.
    pub fn hits_in_tree(&self, file: &str, text: &str) -> Vec<Rule> {
        let how = if is_data_file(file) {
            Strictness::Data
        } else {
            Strictness::Distinctive
        };
        self.hits_in(file, text, how)
    }

    fn hits_in(&self, file: &str, text: &str, how: Strictness) -> Vec<Rule> {
        let mut out: Vec<Rule> = Vec::new();
        if !self.has_fingerprints() {
            return out;
        }
        let text = nfkc(text);
        for (n, line) in text.lines().enumerate() {
            self.line_hits_in(file, n + 1, line, false, how, &mut out);
            for run in base64_runs(line) {
                if let Some(Content::Text(inner)) = base64_decode(run).map(|b| content_of("", &b)) {
                    for inner_line in nfkc(&inner).lines() {
                        self.line_hits_in(file, n + 1, inner_line, false, how, &mut out);
                    }
                }
            }
        }
        out
    }

    /// The hits in the printable runs of a picture's bytes ([`MEDIA_RUN_MIN`], [`MEDIA_RUN_ALL_NUMBERS`]); their line is 0.
    fn media_hits(&self, file: &str, bytes: &[u8]) -> Vec<Rule> {
        let mut out = Vec::new();
        if !self.has_fingerprints() {
            return out;
        }
        for run in printable_runs(bytes, MEDIA_RUN_MIN).lines() {
            let short = run.len() < MEDIA_RUN_ALL_NUMBERS;
            self.line_hits_in(file, 0, &nfkc(run), short, Strictness::Every, &mut out);
        }
        out
    }

    /// [`Self::line_hits`]; `short` keeps only numbers with decimals or of six digits or more (a short run inside a picture), and
    /// the 4 and 5 digit whole numbers that stand alone between `,`, `;` or tab (a row of numbers).
    fn line_hits_in(
        &self,
        file: &str,
        line_number: usize,
        line: &str,
        short: bool,
        how: Strictness,
        out: &mut Vec<Rule>,
    ) {
        let mut push = |name: &'static str, source: u32| {
            let (dataset, column) = &self.sources[source as usize];
            if !out.iter().any(|r| {
                r.name == name
                    && r.line == line_number
                    && &r.dataset == dataset
                    && &r.column == column
            }) {
                out.push(Rule {
                    name,
                    file: file.to_owned(),
                    line: line_number,
                    dataset: dataset.clone(),
                    column: column.clone(),
                });
            }
        };
        if !self.numbers.is_empty() {
            // A short run keeps a 4 or 5 digit whole number that stands alone: between `,`, `;` or tab; when the run is only that
            // number; or when whitespace bounds it in a run with no letters.
            let run = line.trim();
            let no_letters = !run.chars().any(char::is_alphabetic);
            let kept = |t: &str| {
                (line.contains([',', ';', '\t'])
                    && line.split([',', ';', '\t']).any(|f| f.trim() == t))
                    || run == t
                    || (no_letters && run.split_whitespace().any(|w| w == t))
            };
            for t in number_tokens(line) {
                if how == Strictness::Distinctive && !distinctive_number(&t) {
                    continue;
                }
                if how != Strictness::Every && is_no_data_marker(&t) {
                    continue;
                }
                if short && !t.contains('.') && t.len() < 6 && !kept(&t) {
                    continue;
                }
                if let Some(s) = self.numbers.get(&self.print(b'n', &t)) {
                    push(rules::PROTECTED_NUMBER, *s);
                }
            }
        }
        if !self.texts.is_empty() {
            let w = words(line);
            for &k in &self.text_words {
                for window in w.windows(k) {
                    let joined = window.join(" ");
                    if how == Strictness::Distinctive && !distinctive_text(&joined) {
                        continue;
                    }
                    if let Some(s) = self.texts.get(&self.print(b't', &joined)) {
                        push(rules::PROTECTED_TEXT, *s);
                    }
                }
            }
        }
    }

    /// The findings for a file's bytes going out beside these inputs. With no protected dataset, none. Otherwise: a text file's
    /// fingerprint hits ([`Self::hits`]); nothing for a picture or video (the caller needs the acknowledgement text, [`g4_findings`]); and
    /// [`rules::FILE_UNSCANNABLE`] for anything else (a file that cannot be scanned is refused, not passed).
    pub fn scan(&self, file: &str, bytes: &[u8]) -> Vec<Rule> {
        if !self.contains_protected_inputs() {
            return Vec::new();
        }
        match content_of(file, bytes) {
            Content::Text(t) => self.hits(file, &t),
            // A picture cannot be read, but text hidden in one can: its printable runs are scanned. The acknowledgement text is the caller's
            // to require.
            Content::Media => self.media_hits(file, bytes),
            Content::Unscannable => vec![Rule::about_file(rules::FILE_UNSCANNABLE, file)],
        }
    }
}

/// How much of a protected value counts as a hit ([`ProtectedInputs::hits_in_tree`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Strictness {
    /// Every value the set holds (the egress scan).
    Every,
    /// Every value but a no-data marker (a run of 9s: `-9999` in a grid says nothing), for a data file in the tree check.
    Data,
    /// Only a distinctive value: a number of [`DISTINCTIVE_NUMBER_DIGITS`] digits or more with at least
    /// [`DISTINCTIVE_NUMBER_SIGNIFICANT`] significant ones (not a round number), and a text of two words or more or one that holds
    /// a digit; never a single word of letters, however long (a file format's keyword, a common name).
    Distinctive,
}

/// A number needs this many digits, counting its decimals, to be distinctive: shorter ones are years, counts, ids and the
/// elevations of a grid.
pub const DISTINCTIVE_NUMBER_DIGITS: usize = 6;
/// ... and this many significant digits (leading and trailing zeros left out): `5000000` is a round number, `3712345` is not.
pub const DISTINCTIVE_NUMBER_SIGNIFICANT: usize = 4;

fn distinctive_number(t: &str) -> bool {
    let digits: String = t.chars().filter(char::is_ascii_digit).collect();
    let significant = digits.trim_matches('0').len();
    digits.len() >= DISTINCTIVE_NUMBER_DIGITS && significant >= DISTINCTIVE_NUMBER_SIGNIFICANT
}

/// `9999`, `99999` and so on: the marker a grid or a table uses for a missing value.
fn is_no_data_marker(t: &str) -> bool {
    t.len() >= 3 && t.bytes().all(|b| b == b'9')
}

fn distinctive_text(t: &str) -> bool {
    t.contains(' ') || t.chars().any(|c| c.is_ascii_digit())
}

/// Whether a file of a source tree is a data file, where every protected value counts: a table or a grid by its extension, or
/// a text or JSON file in a folder named data.
pub fn is_data_file(file: &str) -> bool {
    let lower = file.to_lowercase();
    let ext = lower.rsplit_once('.').map_or("", |(_, e)| e);
    if matches!(
        ext,
        "csv"
            | "tsv"
            | "asc"
            | "geojson"
            | "jsonl"
            | "dat"
            | "edges"
            | "layers"
            | "xyz"
            | "kml"
            | "gpx"
            | "shp"
            | "dbf"
    ) {
        return true;
    }
    matches!(ext, "txt" | "json" | "xml")
        && lower
            .split('/')
            .rev()
            .skip(1)
            .any(|d| d == "data" || d.ends_with("-data") || d.ends_with("_data"))
}

fn json_strings(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::String(s) => out.push(s.clone()),
        serde_json::Value::Array(a) => a.iter().for_each(|x| json_strings(x, out)),
        serde_json::Value::Object(o) => o.values().for_each(|x| json_strings(x, out)),
        _ => {}
    }
}

/// Why a fingerprint set could not be made complete: the findings, which never hold a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtectedError {
    pub findings: Vec<Rule>,
}

impl fmt::Display for ProtectedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&refusal_text("The fingerprint set", &self.findings))
    }
}

impl std::error::Error for ProtectedError {}

/// The fingerprints of every protected dataset under `root` (a source tree: every dictionary in it, in every folder but those named
/// in [`TREE_SKIPPED_NAMES`]), for the tree check. An error when the set would be incomplete ([`ProtectedInputs::incomplete`]:
/// a dictionary that cannot be read or names an unknown class, a protected dataset whose raw file is missing or not text), so the
/// check fails rather than passing on an empty set. The policy findings (withdrawn, restricted, unreviewed and the rest) are in
/// the set's [`ProtectedInputs::refusals`] for the caller to judge. Stable API.
pub fn fingerprints_for_tree(root: &Path) -> Result<FingerprintSet, ProtectedError> {
    let set = ProtectedInputs::build(root, &[]);
    let findings = set.incomplete();
    if findings.is_empty() {
        Ok(set)
    } else {
        Err(ProtectedError { findings })
    }
}

/// The fingerprint hits of `set` in `text` (the file name left empty; lines from 1). Stable API; for a file's bytes, with the
/// unscannable rule, use [`ProtectedInputs::scan`].
pub fn scan_text(set: &FingerprintSet, text: &str) -> Vec<Rule> {
    set.hits("", text)
}

/// The fingerprint hits of the protected datasets under `model_folder` in `file_text`, plus the model's dataset refusals
/// but the unreviewed ones. This reads and fingerprints the folder on every call; to scan many files, use
/// [`fingerprints_for_tree`] once and [`scan_text`] for each.
pub fn fingerprint_hits(model_folder: &Path, file_text: &str) -> Vec<Rule> {
    let inputs = ProtectedInputs::of_model_folder(model_folder);
    let mut out = inputs.recording_refusals();
    out.extend(inputs.hits("", file_text));
    out
}

/// The words of a text as a reader sees them, for comparing an acknowledgement with an Info that formats it: the common HTML
/// entities (`&amp; &lt; &gt; &quot; &apos; &nbsp;` and numbers) unescaped, `[words](address)` as `words`, the `*` marks dropped,
/// and every run of spaces, tabs and line breaks one space. `plain_words` in `publish/model_export.py` does the same.
pub fn plain_words(text: &str) -> String {
    let chars: Vec<char> = unescape_entities(text).chars().collect();
    let mut linked = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            let close = chars[i + 1..]
                .iter()
                .position(|&c| c == ']')
                .map(|p| p + i + 1);
            let end = close
                .filter(|&j| chars.get(j + 1) == Some(&'('))
                .and_then(|j| {
                    chars[j + 2..]
                        .iter()
                        .position(|&c| c == ')')
                        .map(|p| p + j + 2)
                });
            if let (Some(j), Some(k)) = (close, end) {
                linked.extend(&chars[i + 1..j]);
                i = k + 1;
                continue;
            }
        }
        linked.push(chars[i]);
        i += 1;
    }
    let is_blank = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{a0}');
    let mut out = String::new();
    let mut blank = false;
    for c in linked.chars().filter(|&c| c != '*') {
        if is_blank(c) {
            blank = true;
        } else {
            if blank && !out.is_empty() {
                out.push(' ');
            }
            blank = false;
            out.push(c);
        }
    }
    out
}

/// `text` with `&amp; &lt; &gt; &quot; &apos; &nbsp;` and `&#N;` / `&#xH;` replaced by their characters; a number that is not a
/// character stays as written.
fn unescape_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest.find(';').and_then(|semi| {
            let name = &rest[1..semi];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                _ => name.strip_prefix('#').and_then(|n| {
                    let code = match n.strip_prefix(['x', 'X']) {
                        Some(h) if !h.is_empty() && h.chars().all(|c| c.is_ascii_hexdigit()) => {
                            u32::from_str_radix(h, 16).ok()
                        }
                        None if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => {
                            n.parse().ok()
                        }
                        _ => None,
                    };
                    code.and_then(char::from_u32)
                }),
            };
            c.map(|c| (c, semi + 1))
        });
        match decoded {
            Some((c, used)) => {
                out.push(c);
                rest = &rest[used..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The Info rule for a model in `model_dir` whose Info is `info`: the land acknowledgement from
/// [`vocabulary::LAND_ACK_FILE`] in the Info word for word, whatever the Info's bold marks, links, entities and line breaks (see
/// [`plain_words`]), before "What is it?", and the CARE citation and words. The same checks as `publish/model_export.py`. Call it
/// when [`ProtectedInputs::needs_g4`].
pub fn g4_findings(model_dir: &Path, info: &str) -> Vec<Rule> {
    let mut out = Vec::new();
    let ack = std::fs::read_to_string(model_dir.join(vocabulary::LAND_ACK_FILE))
        .map(|t| t.trim().to_owned())
        .unwrap_or_default();
    if ack.is_empty() {
        out.push(Rule::about_file(
            rules::G4_NO_ACKNOWLEDGEMENT,
            vocabulary::LAND_ACK_FILE,
        ));
    } else {
        let (plain_info, plain_ack) = (plain_words(info), plain_words(&ack));
        let found = if plain_ack.is_empty() {
            None
        } else {
            plain_info.find(&plain_ack)
        };
        match (
            found,
            plain_info.to_lowercase().find(vocabulary::INFO_WHAT_IS_IT),
        ) {
            (None, _) => out.push(Rule::about_file(
                rules::G4_ACKNOWLEDGEMENT_NOT_IN_INFO,
                "Info",
            )),
            (Some(pos), Some(at)) if pos > at => {
                out.push(Rule::about_file(rules::G4_ACKNOWLEDGEMENT_LATE, "Info"))
            }
            _ => {}
        }
    }
    if !info.contains(vocabulary::CARE_CITATION) || !info.contains(vocabulary::CARE_WORDS) {
        out.push(Rule::about_file(rules::G4_NO_CARE, "Info"));
    }
    out
}

/// The error text of refused findings: what was refused, then each finding on a line (at most 40).
pub fn refusal_text(what: &str, findings: &[Rule]) -> String {
    let mut text = format!(
        "{what} refused: {} protected-data finding{} (no value is shown; see docs/protected-data-spec.md):",
        findings.len(),
        if findings.len() == 1 { "" } else { "s" }
    );
    for f in findings.iter().take(40) {
        text.push_str(&format!("\n  {f}"));
    }
    if findings.len() > 40 {
        text.push_str(&format!("\n  and {} more", findings.len() - 40));
    }
    text
}

// ---- The corpus rule ------------------------------------------------------------------------
//
// Under `corpus/` a dictionary is required only for Indigenous or personal data. So that this is never a silent skip, every
// shipped file under `corpus/` that is a data file must be covered by a dictionary (the one resolver) or by an entry of the
// reviewed list `corpus/NO-PROTECTED-DATA.toml`: path patterns, who reviewed, the date and a one-line reason. An unreadable or
// malformed list refuses. `publish/model_export.py` has the same parse and the same match rules (`corpus_findings`);
// `publish/tests/corpus-cases.json` and `skip-list.json` pin the two sides to the same answers and literals.

/// The reviewed list of `corpus/` paths that hold neither Indigenous nor personal data.
pub const CORPUS_EXEMPTIONS_FILE: &str = "corpus/NO-PROTECTED-DATA.toml";

/// The corpus rule's folder (with the slash): only files below it are looked at.
pub const CORPUS_PREFIX: &str = "corpus/";

/// Files with these extensions (lower case) under `corpus/` are code or documentation, not data files. Anything else, a file
/// without an extension included, is a data file. Pinned to Python by `publish/tests/skip-list.json`.
pub const CORPUS_NOT_DATA_EXTENSIONS: [&str; 6] = ["md", "nls", "nlogo", "nlogox", "py", "sh"];

/// The only keys of one entry of the list.
pub const CORPUS_ENTRY_KEYS: [&str; 4] = ["path", "reviewer", "date", "reason"];

/// One reviewed exemption: a path pattern (see [`corpus_glob`]), who looked, when, and why nothing protected is in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorpusExemption {
    pub path: String,
    pub reviewer: String,
    pub date: String,
    pub reason: String,
}

/// A path pattern of the list: `corpus/` then segments; `*` inside a segment stands for any run of characters but `/`; a segment
/// that is just `**` stands for any number of segments (none included). Nothing else is special, and a pattern with `?`, `[`, `]`,
/// `{`, `}`, `\`, a `**` mixed into a longer segment, an empty, `.` or `..` segment or a control character is refused.
fn corpus_pattern_problem(p: &str) -> Option<&'static str> {
    if p != p.trim() || p.chars().any(char::is_control) {
        return Some("has surrounding spaces or a control character");
    }
    if !p.starts_with(CORPUS_PREFIX) || p.len() == CORPUS_PREFIX.len() {
        return Some("does not start with corpus/ and name something below it");
    }
    if p.contains(['?', '[', ']', '{', '}', '\\']) {
        return Some("uses a character the patterns do not have (? [ ] { } \\)");
    }
    for seg in p.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Some("has an empty, . or .. segment");
        }
        if seg.contains("**") && seg != "**" {
            return Some("mixes ** into a longer segment");
        }
    }
    None
}

fn corpus_date_ok(d: &str) -> bool {
    let b = d.as_bytes();
    if !d.is_ascii() || b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |s: &str| s.bytes().all(|c| c.is_ascii_digit());
    let (y, m, day) = (&d[0..4], &d[5..7], &d[8..10]);
    if !(num(y) && num(m) && num(day)) {
        return false;
    }
    let (m, day): (u32, u32) = (m.parse().unwrap_or(0), day.parse().unwrap_or(0));
    (1..=12).contains(&m) && (1..=31).contains(&day)
}

/// The list's text as its entries, or why it is refused. Fail closed: a TOML error, a key that is not `version` or `exempt`, a
/// `version` other than 1, an entry with a missing, extra, mistyped, empty or control-character key, a date that is not
/// `YYYY-MM-DD`, a bad or repeated pattern are each an error. No `exempt` entry at all is a valid (empty) list.
pub fn parse_corpus_exemptions(text: &str) -> Result<Vec<CorpusExemption>, String> {
    let doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| format!("not valid TOML: {}", e.message()))?;
    for (k, _) in doc.iter() {
        if k != "version" && k != "exempt" {
            return Err(format!("unknown key `{k}` (only version and exempt)"));
        }
    }
    match doc.get("version").and_then(|v| v.as_integer()) {
        Some(1) => {}
        _ => return Err("version must be the integer 1".to_owned()),
    }
    let mut out: Vec<CorpusExemption> = Vec::new();
    let Some(item) = doc.get("exempt") else {
        return Ok(out);
    };
    // `[[exempt]]` tables or an inline array of inline tables: Python's reader cannot tell the two apart, so neither can this one.
    let tables: Vec<&dyn toml_edit::TableLike> = if let Some(a) = item.as_array_of_tables() {
        a.iter().map(|t| t as &dyn toml_edit::TableLike).collect()
    } else if let Some(a) = item.as_array() {
        let mut v: Vec<&dyn toml_edit::TableLike> = Vec::new();
        for x in a.iter() {
            v.push(
                x.as_inline_table().ok_or("exempt must hold tables")? as &dyn toml_edit::TableLike
            );
        }
        v
    } else {
        return Err("exempt must be [[exempt]] tables".to_owned());
    };
    for (i, t) in tables.into_iter().enumerate() {
        let at = format!("exempt[{i}]");
        for (k, _) in t.iter() {
            if !CORPUS_ENTRY_KEYS.contains(&k) {
                return Err(format!("{at}: unknown key `{k}`"));
            }
        }
        let get = |k: &str| -> Result<String, String> {
            let v = t
                .get(k)
                .ok_or_else(|| format!("{at}: `{k}` is missing"))?
                .as_str()
                .ok_or_else(|| format!("{at}: `{k}` must be a string"))?;
            if v.trim().is_empty() || v.chars().any(char::is_control) {
                return Err(format!("{at}: `{k}` is empty or has a control character"));
            }
            Ok(v.to_owned())
        };
        let e = CorpusExemption {
            path: get("path")?,
            reviewer: get("reviewer")?,
            date: get("date")?,
            reason: get("reason")?,
        };
        if let Some(why) = corpus_pattern_problem(&e.path) {
            return Err(format!("{at}: the path {why}"));
        }
        if !corpus_date_ok(&e.date) {
            return Err(format!("{at}: `date` must be YYYY-MM-DD"));
        }
        if out.iter().any(|o| o.path == e.path) {
            return Err(format!("{at}: the path is listed twice"));
        }
        out.push(e);
    }
    Ok(out)
}

fn corpus_segment_match(p: &[char], s: &[char]) -> bool {
    match p.split_first() {
        None => s.is_empty(),
        Some(('*', rest)) => (0..=s.len()).any(|k| corpus_segment_match(rest, &s[k..])),
        Some((c, rest)) => s.first() == Some(c) && corpus_segment_match(rest, &s[1..]),
    }
}

fn corpus_segments_match(pat: &[&str], path: &[&str]) -> bool {
    match pat.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|k| corpus_segments_match(rest, &path[k..])),
        Some((p, rest)) => {
            let (pc, sc): (Vec<char>, Vec<char>) = match path.first() {
                Some(s) => (p.chars().collect(), s.chars().collect()),
                None => return false,
            };
            corpus_segment_match(&pc, &sc) && corpus_segments_match(rest, &path[1..])
        }
    }
}

/// Whether the pattern places the path (both with `/`, case-sensitive). The one match rule of the list, equal in Python.
pub fn corpus_glob(pattern: &str, path: &str) -> bool {
    let pat: Vec<&str> = pattern.split('/').collect();
    let segs: Vec<&str> = path.split('/').collect();
    corpus_segments_match(&pat, &segs)
}

/// The extension of a file name: after its last dot, when that dot is neither first nor last.
fn corpus_extension(name: &str) -> Option<&str> {
    let i = name.rfind('.')?;
    (i > 0 && i + 1 < name.len()).then(|| &name[i + 1..])
}

/// Whether a dictionary of `files` covers `file` (the one resolver: file form, stem form, folder form).
fn corpus_covered(file: &str, files: &std::collections::HashSet<&str>) -> bool {
    let (dir, name) = match file.rfind('/') {
        Some(i) => (&file[..=i], &file[i + 1..]),
        None => ("", file),
    };
    let suffix = vocabulary::DICTIONARY_SUFFIX;
    if corpus_extension(name).is_some() {
        if files.contains(format!("{file}{suffix}").as_str()) {
            return true;
        }
        let stem = &name[..name.rfind('.').unwrap_or(name.len())];
        if files.contains(format!("{dir}{stem}{suffix}").as_str()) {
            return true;
        }
    }
    let mut at = 0;
    while let Some(i) = file[at..].find('/') {
        let ancestor = &file[..at + i];
        if !ancestor.is_empty() && files.contains(format!("{ancestor}{suffix}").as_str()) {
            return true;
        }
        at += i + 1;
    }
    false
}

/// The corpus rule over the tracked files of a tree (paths with `/` from its root): `list` is the text of
/// [`CORPUS_EXEMPTIONS_FILE`] or why it could not be read. A tree with no file under `corpus/` has nothing to say; otherwise an
/// unreadable or malformed list is one finding, and each data file under `corpus/` that no dictionary covers and no entry places
/// is a finding of its own. Findings are sorted by file. The matched value is never in a finding, only the path.
pub fn corpus_findings(list: Result<&str, &str>, files: &[String]) -> Vec<Rule> {
    if !files.iter().any(|f| f.starts_with(CORPUS_PREFIX)) {
        return Vec::new();
    }
    let exemptions = match list
        .map_err(str::to_owned)
        .and_then(parse_corpus_exemptions)
    {
        Ok(e) => e,
        Err(why) => {
            let mut r = Rule::about_file(rules::CORPUS_LIST_UNREADABLE, CORPUS_EXEMPTIONS_FILE);
            r.dataset = why;
            return vec![r];
        }
    };
    let all: std::collections::HashSet<&str> = files.iter().map(String::as_str).collect();
    let mut out: Vec<Rule> = files
        .iter()
        .filter(|f| f.starts_with(CORPUS_PREFIX))
        .filter(|f| {
            f.as_str() != CORPUS_EXEMPTIONS_FILE && !f.ends_with(vocabulary::DICTIONARY_SUFFIX)
        })
        .filter(|f| {
            let name = f.rsplit('/').next().unwrap_or(f);
            !corpus_extension(name).is_some_and(|e| {
                CORPUS_NOT_DATA_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str())
            })
        })
        .filter(|f| !corpus_covered(f, &all))
        .filter(|f| !exemptions.iter().any(|e| corpus_glob(&e.path, f)))
        .map(|f| Rule::about_file(rules::CORPUS_NO_DICTIONARY, f))
        .collect();
    out.sort_by(|a, b| a.file.cmp(&b.file));
    out
}

/// [`corpus_findings`] for the tree at `root`: reads the list there (a missing, linked, non-UTF-8 or unreadable list is
/// an unreadable one).
pub fn corpus_findings_in(root: &Path, files: &[String]) -> Vec<Rule> {
    let path = root.join(CORPUS_EXEMPTIONS_FILE);
    let text = match std::fs::symlink_metadata(&path) {
        Ok(m) if m.file_type().is_symlink() => Err("the list is a symbolic link".to_owned()),
        Ok(_) => std::fs::read(&path)
            .map_err(|e| format!("the list cannot be read: {}", e.kind()))
            .and_then(|b| String::from_utf8(b).map_err(|_| "the list is not UTF-8".to_owned())),
        Err(e) => Err(format!("the list cannot be read: {}", e.kind())),
    };
    corpus_findings(text.as_deref().map_err(String::as_str), files)
}

#[cfg(test)]
mod tests;
