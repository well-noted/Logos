//! The "Get NetLogo 7.0.4" button: downloads NetLogo's own installer for this computer, checks
//! it, and leaves it for the user to run. NetLogo is separate software with its own license
//! (GPL); Logos doesn't bundle it. The version is pinned to the reference engine (results
//! must match 7.0.4 bit for bit), never "the newest".
//!
//! Nothing here runs at startup: the download starts when the user presses the button, and the
//! installer runs only when the user presses a second button.
//!
//! To move to another NetLogo version, change [`VERSION`], [`BASE_URL`] and the [`INSTALLERS`]
//! table (file name, size in bytes, SHA-256). NetLogo publishes no checksums, so the SHA-256
//! values are of the files as downloaded on 2026-11-26 from the URLs below (the sizes match the
//! `Content-Length` the server sent).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::netlogo::engine::{self, Install};

/// The NetLogo version the button downloads (the reference engine).
pub const VERSION: &str = engine::NETLOGO_VERSION;

/// Where NetLogo's official downloads are (linked from https://www.netlogo.org/download/).
pub const BASE_URL: &str = "https://downloads.netlogo.org/7.0.4/";

/// What kind of file an installer is, so the page can say what pressing the second button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Windows Installer package: opened with `msiexec`.
    WindowsMsi,
    /// macOS disk image: opened, which mounts it.
    MacDmg,
    /// Linux tarball (NetLogo has no Linux installer): the folder opens; the user unpacks it.
    LinuxTgz,
}

/// One official file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Installer {
    pub file_name: &'static str,
    pub kind: Kind,
    /// Exact size in bytes.
    pub size: u64,
    /// Lower-case hex SHA-256 of the whole file.
    pub sha256: &'static str,
}

impl Installer {
    pub fn url(&self) -> String {
        format!("{BASE_URL}{}", self.file_name)
    }
}

/// Every installer Logos knows. NetLogo 7.0.4 has 32-bit and 64-bit Windows and Linux builds and
/// a Mac disk image for each of Apple silicon and Intel; Logos is 64-bit only.
pub const INSTALLERS: [Installer; 4] = [
    Installer {
        file_name: "NetLogo-7.0.4-64.msi",
        kind: Kind::WindowsMsi,
        size: 377_868_813,
        sha256: "dbcb80a66946e4c27d9f0fe69f83eeafc62f2b6a89ca64bfb6d684ac3959c0e3",
    },
    Installer {
        file_name: "NetLogo-7.0.4-aarch64.dmg",
        kind: Kind::MacDmg,
        size: 379_898_548,
        sha256: "39c215b3f79e9fd66c4aac6f269c660763d111514c0ae37992d3c9d37d4b6b3c",
    },
    Installer {
        file_name: "NetLogo-7.0.4-x86_64.dmg",
        kind: Kind::MacDmg,
        size: 405_504_796,
        sha256: "18dc290f038505994e134cc89520c2988856e730dc3c8f7ecf7d692ce90cab87",
    },
    Installer {
        file_name: "NetLogo-7.0.4-64.tgz",
        kind: Kind::LinuxTgz,
        size: 404_024_315,
        sha256: "75636b8469ea4995ec051cfbc91e525f171be84b8f959b86bc080fbff702dfbc",
    },
];

fn by_name(name: &str) -> &'static Installer {
    INSTALLERS.iter().find(|i| i.file_name == name).unwrap()
}

/// The installer for an operating system and processor (`std::env::consts::OS` and `ARCH`), or
/// None when NetLogo 7.0.4 has none for them (for example Linux on ARM).
pub fn installer_for(os: &str, arch: &str) -> Option<&'static Installer> {
    match (os, arch) {
        // Windows on ARM runs the 64-bit Intel installer and program.
        ("windows", "x86_64" | "aarch64") => Some(by_name("NetLogo-7.0.4-64.msi")),
        ("macos", "aarch64") => Some(by_name("NetLogo-7.0.4-aarch64.dmg")),
        ("macos", "x86_64") => Some(by_name("NetLogo-7.0.4-x86_64.dmg")),
        ("linux", "x86_64") => Some(by_name("NetLogo-7.0.4-64.tgz")),
        _ => None,
    }
}

/// The installer for this computer.
pub fn installer_here() -> Option<&'static Installer> {
    installer_for(std::env::consts::OS, std::env::consts::ARCH)
}

/// Whether the button shows: no NetLogo install of the pinned version was found. The same
/// choice the engine makes ([`engine::choose`]), so after an install the button goes away
/// exactly when the bridge can start.
pub fn needed(installs: &[Install]) -> bool {
    engine::choose(installs).is_none()
}

/// The prefix of the folders a download is saved in.
const DIR_PREFIX: &str = "logos-netlogo-";

/// A new folder for one download, inside `base` (the user's temporary folder): its name is
/// random, it is created fresh (so nobody can have made it first or left a link there), and on
/// Unix only its owner can enter it. The installer is checked and run from here, not from a
/// shared Downloads folder.
pub fn private_dir(base: &Path) -> std::io::Result<PathBuf> {
    use std::hash::{BuildHasher, Hasher};
    std::fs::create_dir_all(base)?;
    for _ in 0..16 {
        // `RandomState` is seeded by the operating system for each value.
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
        );
        h.write_u32(std::process::id());
        let dir = base.join(format!("{DIR_PREFIX}{:016x}", h.finish()));
        #[allow(unused_mut)] // `mode` needs it on Unix only
        let mut b = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
        match b.create(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("couldn't make a private folder"))
}

/// Removes download folders in `base` that are older than `max_age` (left by a crash or an
/// earlier run), and `remove` as well when given, except `protect` (a folder an installer runs
/// from). Only folders with this module's prefix.
pub fn clean_old(
    base: &Path,
    max_age: std::time::Duration,
    remove: Option<&Path>,
    protect: Option<&Path>,
) {
    let Ok(entries) = std::fs::read_dir(base) else {
        return;
    };
    for e in entries.filter_map(Result::ok) {
        let path = e.path();
        let is_ours = e.file_name().to_string_lossy().starts_with(DIR_PREFIX)
            && e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink());
        if !is_ours {
            continue;
        }
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age >= max_age);
        if protect == Some(path.as_path()) {
            continue;
        }
        if old || remove == Some(path.as_path()) {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

/// Why a download did not produce a checked file. `Display` is the sentence for the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The user pressed Cancel.
    Cancelled,
    /// No connection, a refusal, or a server error.
    Network(String),
    /// The connection ended before the whole file arrived.
    Truncated { got: u64, want: u64 },
    /// More bytes arrived than the file has.
    TooLarge { want: u64 },
    /// The whole file arrived but isn't the file Logos expects.
    WrongHash,
    /// The folder or file couldn't be written.
    Disk(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Cancelled => write!(f, "The download was cancelled."),
            Failure::Network(e) => write!(
                f,
                "Couldn't download NetLogo: {e}. Check the internet connection and try again, or get it from https://www.netlogo.org/download/."
            ),
            Failure::Truncated { got, want } => write!(
                f,
                "The download stopped early ({got} of {want} bytes). Nothing was kept. Try again."
            ),
            Failure::TooLarge { want } => write!(
                f,
                "The server sent more than the {want} bytes the installer has, so the file was thrown away. Try again."
            ),
            Failure::WrongHash => write!(
                f,
                "The file doesn't match the NetLogo {VERSION} installer Logos expects (its SHA-256 differs), so it was thrown away and nothing will be run. Try again, or get NetLogo from https://www.netlogo.org/download/."
            ),
            Failure::Disk(e) => write!(f, "Couldn't save the installer: {e}"),
        }
    }
}

impl std::error::Error for Failure {}

/// Lower-case hex.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Reads `src` into `<dir>/<file name>`, through a `.part` file, and keeps the result only when
/// it has exactly the installer's size and SHA-256. `progress` gets the bytes read so far after
/// each piece; `cancel` is looked at after each piece. On any failure the partial file is
/// removed. Returns the file's path.
pub fn fetch_to(
    mut src: impl Read,
    installer: &Installer,
    dir: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<PathBuf, Failure> {
    let disk = |e: std::io::Error| Failure::Disk(e.to_string());
    std::fs::create_dir_all(dir).map_err(disk)?;
    let part = dir.join(format!("{}.part", installer.file_name));
    let result = (|| {
        let mut out = std::fs::File::create(&part).map_err(disk)?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        let mut got: u64 = 0;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Failure::Cancelled);
            }
            let n = src
                .read(&mut buf)
                .map_err(|e| Failure::Network(e.to_string()))?;
            if n == 0 {
                break;
            }
            got += n as u64;
            if got > installer.size {
                return Err(Failure::TooLarge {
                    want: installer.size,
                });
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n]).map_err(disk)?;
            progress(got);
        }
        if got != installer.size {
            return Err(Failure::Truncated {
                got,
                want: installer.size,
            });
        }
        out.flush().map_err(disk)?;
        drop(out);
        if hex(&hasher.finalize()) != installer.sha256 {
            return Err(Failure::WrongHash);
        }
        let path = dir.join(installer.file_name);
        std::fs::rename(&part, &path).map_err(disk)?;
        Ok(path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// Whether `path` is the whole, unaltered installer: right size, right SHA-256.
pub fn is_good_file(path: &Path, installer: &Installer) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if meta.len() != installer.size {
        return false;
    }
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(_) => return false,
        }
    }
    hex(&hasher.finalize()) == installer.sha256
}

/// What a response must be to be streamed: status exactly 200, and when the server says how
/// long the body is, exactly the installer's size (so a wrong file isn't downloaded in full).
pub fn check_response(
    status: u16,
    content_length: Option<u64>,
    installer: &Installer,
) -> Result<(), Failure> {
    if status != 200 {
        return Err(Failure::Network(format!("the server answered {status}")));
    }
    match content_length {
        Some(n) if n != installer.size => Err(Failure::Network(format!(
            "the server says the file is {n} bytes, not {}",
            installer.size
        ))),
        _ => Ok(()),
    }
}

/// Opens the connection to the installer's URL: https only, on every redirect too, and at most
/// three redirects.
pub fn open_stream(url: &str, installer: &Installer) -> Result<Box<dyn Read + Send>, Failure> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(3)
        .timeout_connect(Some(std::time::Duration::from_secs(20)))
        .timeout_recv_response(Some(std::time::Duration::from_secs(30)))
        // A stalled connection ends the download instead of waiting forever.
        .timeout_recv_body(Some(std::time::Duration::from_secs(60)))
        .build()
        .into();
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| Failure::Network(e.to_string()))?;
    check_response(
        resp.status().as_u16(),
        resp.body().content_length(),
        installer,
    )?;
    Ok(Box::new(resp.into_body().into_reader()))
}

/// The full download: reuses a good copy already in `dir`, else fetches `url`.
pub fn download(
    installer: &Installer,
    url: &str,
    dir: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<PathBuf, Failure> {
    let existing = dir.join(installer.file_name);
    if is_good_file(&existing, installer) {
        progress(installer.size);
        return Ok(existing);
    }
    let src = open_stream(url, installer)?;
    fetch_to(src, installer, dir, cancel, progress)
}

/// The one download at a time, and what it left. All access goes through here so that a panic
/// anywhere can't leave the button stuck: the lock ignores poisoning, and the slot a download
/// holds is released when its guard is dropped, however the job ends.
pub struct Jobs {
    state: std::sync::Mutex<JobState>,
}

struct JobState {
    cancel: Option<std::sync::Arc<AtomicBool>>,
    /// The checked installer.
    done: Option<PathBuf>,
    /// The private folder of the latest download.
    dir: Option<PathBuf>,
    /// A folder an installer was started from: not deleted while it may still be read.
    running: Option<PathBuf>,
    job: u64,
}

/// What [`Jobs::begin`] hands out: the job, its cancel flag, the slot, and a folder of an
/// earlier download that the caller should remove (outside any lock).
pub struct Begun {
    pub job: u64,
    pub cancel: std::sync::Arc<AtomicBool>,
    pub slot: Slot,
    pub old_dir: Option<PathBuf>,
}

/// Holds the download slot; dropping it frees the slot.
pub struct Slot(&'static Jobs);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.lock().cancel = None;
    }
}

impl Jobs {
    pub const fn new() -> Jobs {
        Jobs {
            state: std::sync::Mutex::new(JobState {
                cancel: None,
                done: None,
                dir: None,
                running: None,
                job: 0,
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, JobState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Takes the slot for a new download, or says one is going.
    pub fn begin(&'static self) -> Result<Begun, &'static str> {
        let mut s = self.lock();
        if s.cancel.is_some() {
            return Err("NetLogo is already downloading.");
        }
        s.job += 1;
        s.done = None;
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        s.cancel = Some(cancel.clone());
        let old = s.dir.take();
        // A folder an installer was started from stays until the app next starts.
        let old_dir = old.filter(|d| s.running.as_ref() != Some(d));
        Ok(Begun {
            job: s.job,
            cancel,
            slot: Slot(self),
            old_dir,
        })
    }

    pub fn set_dir(&self, dir: PathBuf) {
        self.lock().dir = Some(dir);
    }

    pub fn set_done(&self, path: PathBuf) {
        self.lock().done = Some(path);
    }

    pub fn clear_done(&self) {
        self.lock().done = None;
    }

    /// The checked file, and whether a download is going.
    pub fn snapshot(&self) -> (Option<PathBuf>, bool, Option<PathBuf>) {
        let s = self.lock();
        (s.done.clone(), s.cancel.is_some(), s.dir.clone())
    }

    pub fn cancel(&self) {
        if let Some(c) = &self.lock().cancel {
            c.store(true, Ordering::Relaxed);
        }
    }

    /// Notes that the installer in the file's folder was started.
    pub fn mark_running(&self) {
        let mut s = self.lock();
        s.running = s
            .done
            .as_ref()
            .and_then(|p| p.parent().map(Path::to_path_buf));
    }

    pub fn running(&self) -> Option<PathBuf> {
        self.lock().running.clone()
    }
}

#[cfg(test)]
mod tests;
