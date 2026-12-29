//! Telling the user a newer Logos is out, and, for a copy installed by the Windows installer,
//! installing it once the user agrees.
//!
//! The check reads one file, `latest.json`, from the latest release of the public repository
//! (`well-noted/Logos`) over HTTPS. The address is fixed here at build time: nothing a model, a
//! project, the settings file or an environment variable holds can change it. The request carries
//! no cookie, no query string and nothing about the user or their work; its User-Agent is
//! [`USER_AGENT`]. A newer version is offered only when it is newer than this program
//! ([`read_manifest`]), so the file can never take a copy back to an older release.
//!
//! What each package gets ([`Packaging`]): the Windows installer's copy downloads the new
//! installer, checks its signature (the updater plugin, with the public key in
//! `tauri.conf.json`), and installs it, but only after the user agrees and the open model is
//! saved or closed (`app/src/update`). The Linux tarball, the macOS disk image and a copy that was
//! not installed (a development build, an unpacked folder) are told a newer version is out and
//! given the link to its release page; nothing is downloaded for them.
//!
//! The check runs once shortly after Logos starts and then once a day while it stays open, unless
//! the user turned it off in Settings (`updateCheck`). Without a network it fails quietly: the
//! next check is the next one due, and only a check the user asked for says what went wrong.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value as Json;

/// The release file the check reads: GitHub sends the newest release's copy.
pub const LATEST_URL: &str =
    "https://github.com/well-noted/Logos/releases/latest/download/latest.json";
/// A release's page, before its version (`.../tag/v0.1.4`).
pub const RELEASE_PAGE: &str = "https://github.com/well-noted/Logos/releases/tag/v";
/// Where an installer offered for download must be: a file of the release with that version
/// (`.../download/v0.1.4/...`). An offer pointing anywhere else is shown but not installed.
pub const DOWNLOAD_PREFIX: &str = "https://github.com/well-noted/Logos/releases/download/v";
/// The check's User-Agent: the program's name and nothing else.
pub const USER_AGENT: &str = "Logos";
/// The longest `latest.json` read; a bigger answer is not a release file.
const MAX_MANIFEST: u64 = 64 * 1024;
/// The longest release notes shown; the release page has the rest.
const MAX_NOTES: usize = 4000;
/// How long after start the first check waits, so it doesn't compete with opening a model.
const FIRST_CHECK: Duration = Duration::from_secs(30);
/// How often a copy left open checks again.
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// How this copy of Logos was installed, which decides what an update can do for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Packaging {
    /// The Windows installer (NSIS): the update downloads, checks and installs itself.
    WindowsInstaller,
    /// The Linux tarball (`bin/logos-app` beside `lib/Logos`): told, with a link.
    LinuxTarball,
    /// The macOS app from the disk image (`Logos.app`): told, with a link.
    MacApp,
    /// Anything else: a development build or a copy run from where it was built. No automatic
    /// check; Check now in Settings still works and links to the page.
    Other,
}

impl Packaging {
    /// Whether this copy installs an update itself.
    pub fn installs(self) -> bool {
        self == Packaging::WindowsInstaller
    }

    /// Whether this copy checks without being asked.
    pub fn checks_by_itself(self) -> bool {
        self != Packaging::Other
    }
}

/// This copy's packaging, from where the running program is.
pub fn packaging() -> Packaging {
    if cfg!(debug_assertions) {
        return Packaging::Other;
    }
    match std::env::current_exe() {
        Ok(exe) => packaging_of(&exe, std::env::consts::OS),
        Err(_) => Packaging::Other,
    }
}

/// The packaging of the program at `exe` on `os`: the Windows installer puts `uninstall.exe`
/// beside the program; the tarball keeps the program in `bin/` with `lib/Logos/` beside it; the
/// Mac app runs from `Logos.app/Contents/MacOS/`.
pub fn packaging_of(exe: &std::path::Path, os: &str) -> Packaging {
    let dir = exe.parent();
    match os {
        "windows" if dir.is_some_and(|d| d.join("uninstall.exe").is_file()) => {
            Packaging::WindowsInstaller
        }
        "linux"
            if dir.is_some_and(|d| {
                d.file_name().is_some_and(|n| n == "bin")
                    && d.parent().is_some_and(|p| p.join("lib/Logos").is_dir())
            }) =>
        {
            Packaging::LinuxTarball
        }
        "macos"
            if exe
                .ancestors()
                .any(|a| a.extension().is_some_and(|e| e == "app")) =>
        {
            Packaging::MacApp
        }
        _ => Packaging::Other,
    }
}

/// The key of this platform's entry in `latest.json` (Tauri's `{os}-{arch}`).
pub fn platform_key() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    format!("{os}-{}", std::env::consts::ARCH)
}

/// A newer version, as the front end shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    /// The new version, without a leading `v` (`0.1.4`).
    pub version: String,
    /// The release notes as plain text (shown as text, never as HTML), at most [`MAX_NOTES`]
    /// characters.
    pub notes: String,
    /// When it was published (RFC 3339), if the file says.
    pub date: Option<String>,
    /// The release's page, made here from the version, never taken from the file.
    pub page: String,
    /// Whether this copy can install it itself: the Windows installer's copy, and the file names
    /// an installer at the release's own download address.
    pub installable: bool,
}

/// Reads `latest.json` (Tauri's static update file). `None` when its version is not newer than
/// `current`, so nothing older or equal is ever offered. `installable` needs `packaging` to
/// install, and an entry for `platform` (or `{platform}-nsis`) whose URL is a file of that very
/// release and which carries a signature; the signature itself is checked by the updater plugin
/// when the file is downloaded.
pub fn read_manifest(
    text: &str,
    current: &semver::Version,
    platform: &str,
    packaging: Packaging,
) -> Result<Option<Offer>, String> {
    let json: Json =
        serde_json::from_str(text).map_err(|e| format!("the release file is not JSON: {e}"))?;
    let raw = json
        .get("version")
        .and_then(Json::as_str)
        .ok_or("the release file has no version")?;
    let version = semver::Version::parse(raw.trim().trim_start_matches('v'))
        .map_err(|e| format!("the release file's version {raw:?} is not a version: {e}"))?;
    if version <= *current {
        return Ok(None);
    }
    let notes: String = json
        .get("notes")
        .and_then(Json::as_str)
        .unwrap_or("")
        .trim()
        .chars()
        .take(MAX_NOTES)
        .collect();
    let date = json
        .get("pub_date")
        .and_then(Json::as_str)
        .map(str::to_owned);
    let platforms = json.get("platforms");
    let entry = platforms
        .and_then(|p| p.get(format!("{platform}-nsis")))
        .or_else(|| platforms.and_then(|p| p.get(platform)));
    let installable = packaging.installs()
        && entry.is_some_and(|e| {
            e.get("url")
                .and_then(Json::as_str)
                .is_some_and(|u| installer_at_release(u, &version.to_string()))
                && e.get("signature")
                    .and_then(Json::as_str)
                    .is_some_and(|s| !s.trim().is_empty())
        });
    Ok(Some(Offer {
        page: format!("{RELEASE_PAGE}{version}"),
        version: version.to_string(),
        notes,
        date,
        installable,
    }))
}

/// This program's version.
pub fn current_version() -> semver::Version {
    semver::Version::parse(env!("CARGO_PKG_VERSION")).expect("the crate's version is a version")
}

/// Fetches `latest.json`: HTTPS only, on every redirect too; no cookies; short timeouts so an
/// offline computer gives up quickly.
pub fn fetch_manifest() -> Result<String, String> {
    use std::io::Read;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(5)
        .user_agent(USER_AGENT)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into();
    let resp = agent
        .get(LATEST_URL)
        .call()
        .map_err(|e| format!("couldn't reach GitHub: {e}"))?;
    let mut text = String::new();
    resp.into_body()
        .into_reader()
        .take(MAX_MANIFEST)
        .read_to_string(&mut text)
        .map_err(|e| format!("couldn't read the release file: {e}"))?;
    Ok(text)
}

/// What the updater knows, for the front end.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub packaging: Option<Packaging>,
    pub current: String,
    /// A newer version, if the last check found one.
    pub offer: Option<Offer>,
    /// When the last check finished, in seconds since 1970.
    pub checked_at: Option<i64>,
    /// Why the last check failed, if it did.
    pub error: Option<String>,
}

/// The updater's state, managed by Tauri.
#[derive(Default)]
pub struct Updater {
    status: Mutex<Status>,
    /// Whether the updater plugin is running ([`register_plugin`]): without it nothing installs.
    plugin: AtomicBool,
}

/// Whether the updater plugin's config (`plugins.updater` in `tauri.conf.json`) carries a public
/// key. The plugin refuses to start without one, and with it Logos, so a build made before the
/// key exists runs without the plugin.
pub fn has_public_key(updater_config: Option<&Json>) -> bool {
    updater_config
        .and_then(|c| c.get("pubkey"))
        .and_then(Json::as_str)
        .is_some_and(|k| !k.trim().is_empty())
}

/// Starts the updater plugin when the config carries a public key; else leaves it off, and
/// offers the link to the release page instead of installing.
pub fn register_plugin(app: &tauri::AppHandle) {
    use tauri::Manager;
    if !has_public_key(app.config().plugins.0.get("updater")) {
        return;
    }
    match app.plugin(tauri_plugin_updater::Builder::new().build()) {
        Ok(()) => app.state::<Updater>().plugin.store(true, Ordering::SeqCst),
        Err(e) => eprintln!("logos: the updater didn't start: {e}"),
    }
}

impl Updater {
    pub fn status(&self) -> Status {
        let mut s = self.status.lock().unwrap().clone();
        s.packaging = Some(packaging());
        s.current = env!("CARGO_PKG_VERSION").to_owned();
        s
    }

    /// Checks now and remembers the answer.
    pub fn check(&self) -> Status {
        let plugin = self.plugin.load(Ordering::SeqCst);
        let result = fetch_manifest()
            .and_then(|text| read_manifest(&text, &current_version(), &platform_key(), packaging()))
            // Without the plugin (no public key in this build) the offer links to the page.
            .map(|o| {
                o.map(|o| Offer {
                    installable: o.installable && plugin,
                    ..o
                })
            });
        {
            let mut s = self.status.lock().unwrap();
            s.checked_at = Some(chrono::Utc::now().timestamp());
            match result {
                Ok(offer) => {
                    s.offer = offer;
                    s.error = None;
                }
                Err(e) => s.error = Some(e),
            }
        }
        self.status()
    }
}

/// Starts the background check: first after [`FIRST_CHECK`], then every [`CHECK_EVERY`], each
/// time only if the setting is on. A newer version the user hasn't skipped is announced with the
/// `update-available` event. A copy that is not installed never checks by itself.
pub fn start(app: tauri::AppHandle, core: std::sync::Arc<crate::state::Core>) {
    use tauri::{Emitter, Manager};
    if !packaging().checks_by_itself() {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_CHECK);
        loop {
            let (on, skipped) = {
                let s = core.settings.lock().unwrap();
                (s.update_check(), s.update_skipped())
            };
            if on {
                let status = app.state::<Updater>().check();
                if let Some(offer) = status.offer
                    && skipped.as_deref() != Some(offer.version.as_str())
                {
                    let _ = app.emit("update-available", offer);
                }
            }
            std::thread::sleep(CHECK_EVERY);
        }
    });
}

/// The updater's state for Settings and the notice.
#[tauri::command]
pub(crate) fn update_status(updater: tauri::State<'_, Updater>) -> Status {
    updater.status()
}

/// Check now, from Settings: runs even with the automatic check off, since the user asked.
#[tauri::command]
pub(crate) async fn update_check_now(app: tauri::AppHandle) -> Result<Status, String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || app.state::<Updater>().check())
        .await
        .map_err(|e| e.to_string())
}

/// Install and restart, after the user agreed and the open model was saved or closed: downloads
/// `version` (the one the user was shown, and no other), checks its signature, and runs the
/// installer, which starts Logos again. Only the Windows installer's copy installs.
#[tauri::command]
pub(crate) async fn update_install(app: tauri::AppHandle, version: String) -> Result<(), String> {
    use tauri::Manager;
    if !packaging().installs() {
        return Err("this copy of Logos is updated from the release page".to_owned());
    }
    if !app.state::<Updater>().plugin.load(Ordering::SeqCst) {
        return Err("this build of Logos has no update key".to_owned());
    }
    install(app, version).await
}

/// The download and install, through the updater plugin (`tauri-plugin-updater`). It reads the
/// release file again from the address in `tauri.conf.json` (the same as [`LATEST_URL`]), and goes
/// on only if it offers the very version the user agreed to, from that release's own download
/// address. The plugin refuses an older or equal version and a package whose signature doesn't
/// match the public key, and on Windows runs the installer (`/UPDATE /P /R`), which starts Logos
/// again; Logos stops its engines and the local API first.
async fn install(app: tauri::AppHandle, version: String) -> Result<(), String> {
    use tauri::{Emitter, Manager};
    use tauri_plugin_updater::UpdaterExt;
    let core = app
        .state::<std::sync::Arc<crate::state::Core>>()
        .inner()
        .clone();
    let update = app
        .updater_builder()
        .timeout(Duration::from_secs(30))
        .on_before_exit(move || crate::shut_down(&core))
        .build()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| format!("couldn't reach GitHub: {e}"))?
        .ok_or_else(|| "the release is no longer newer than this copy".to_owned())?;
    if update.version != version {
        return Err(format!(
            "the release now offers {}, not {version}; check again",
            update.version
        ));
    }
    if !installer_at_release(update.download_url.as_str(), &version) {
        return Err("the release file names an installer outside the release".to_owned());
    }
    let progress = app.clone();
    let done = app.clone();
    let mut received: u64 = 0;
    update
        .download_and_install(
            move |chunk, total| {
                received += chunk as u64;
                let _ = progress.emit(
                    "update-progress",
                    serde_json::json!({ "received": received, "total": total }),
                );
            },
            move || {
                let _ = done.emit(
                    "update-progress",
                    serde_json::json!({ "received": 1, "total": 1 }),
                );
            },
        )
        .await
        .map_err(|e| e.to_string())
}

/// Whether `url` is a file of the release `version` itself, as an installer must be.
fn installer_at_release(url: &str, version: &str) -> bool {
    url.starts_with(&format!("{DOWNLOAD_PREFIX}{version}/")) && !url.contains("..")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> semver::Version {
        semver::Version::parse(s).unwrap()
    }

    fn manifest(version: &str, url: &str, sig: &str) -> String {
        serde_json::json!({
            "version": version,
            "notes": "  Faster runs.  ",
            "pub_date": "2027-01-15T12:00:00Z",
            "platforms": {
                "windows-x86_64": { "url": url, "signature": sig },
                "linux-x86_64": { "url": "https://example.org/x.tar.gz", "signature": "s" }
            }
        })
        .to_string()
    }

    const URL: &str =
        "https://github.com/well-noted/Logos/releases/download/v0.1.4/Logos_0.1.4_x64-setup.exe";

    #[test]
    fn a_newer_version_is_offered_with_its_page_made_from_the_version() {
        let o = read_manifest(
            &manifest("0.1.4", URL, "sig"),
            &v("0.1.3"),
            "windows-x86_64",
            Packaging::WindowsInstaller,
        )
        .unwrap()
        .unwrap();
        assert_eq!(o.version, "0.1.4");
        assert_eq!(o.notes, "Faster runs.");
        assert_eq!(
            o.page,
            "https://github.com/well-noted/Logos/releases/tag/v0.1.4"
        );
        assert_eq!(o.date.as_deref(), Some("2027-01-15T12:00:00Z"));
        assert!(o.installable);
    }

    #[test]
    fn the_same_or_an_older_version_is_never_offered() {
        for old in ["0.1.3", "0.1.2", "v0.0.9", "0.1.3-rc.1"] {
            let r = read_manifest(
                &manifest(old, URL, "sig"),
                &v("0.1.3"),
                "windows-x86_64",
                Packaging::WindowsInstaller,
            )
            .unwrap();
            assert_eq!(r, None, "{old}");
        }
    }

    #[test]
    fn a_leading_v_is_read() {
        let o = read_manifest(
            &manifest("v0.2.0", URL, "s"),
            &v("0.1.3"),
            "x",
            Packaging::Other,
        )
        .unwrap()
        .unwrap();
        assert_eq!(o.version, "0.2.0");
        assert!(!o.installable);
    }

    #[test]
    fn an_installer_elsewhere_or_unsigned_is_shown_but_not_installed() {
        let elsewhere = [
            "https://example.org/v0.1.4/Logos_0.1.4_x64-setup.exe",
            "http://github.com/well-noted/Logos/releases/download/v0.1.4/a.exe",
            "https://github.com/well-noted/Logos/releases/download/v0.1.3/a.exe",
            "https://github.com/well-noted/Logos/releases/download/v0.1.4/../v0.1.2/a.exe",
            "https://github.com/someone-else/Logos/releases/download/v0.1.4/a.exe",
        ];
        for url in elsewhere {
            let o = read_manifest(
                &manifest("0.1.4", url, "sig"),
                &v("0.1.3"),
                "windows-x86_64",
                Packaging::WindowsInstaller,
            )
            .unwrap()
            .unwrap();
            assert!(!o.installable, "{url}");
            assert_eq!(
                o.page,
                "https://github.com/well-noted/Logos/releases/tag/v0.1.4"
            );
        }
        let unsigned = read_manifest(
            &manifest("0.1.4", URL, " "),
            &v("0.1.3"),
            "windows-x86_64",
            Packaging::WindowsInstaller,
        )
        .unwrap()
        .unwrap();
        assert!(!unsigned.installable);
    }

    #[test]
    fn only_the_windows_installer_installs() {
        for p in [Packaging::LinuxTarball, Packaging::MacApp, Packaging::Other] {
            let o = read_manifest(
                &manifest("0.1.4", URL, "sig"),
                &v("0.1.3"),
                "windows-x86_64",
                p,
            )
            .unwrap()
            .unwrap();
            assert!(!o.installable, "{p:?}");
        }
    }

    #[test]
    fn the_nsis_entry_wins_over_the_plain_one() {
        let text = serde_json::json!({
            "version": "0.1.4",
            "platforms": {
                "windows-x86_64-nsis": { "url": URL, "signature": "sig" },
                "windows-x86_64": { "url": "https://example.org/a.msi", "signature": "sig" }
            }
        })
        .to_string();
        let o = read_manifest(
            &text,
            &v("0.1.3"),
            "windows-x86_64",
            Packaging::WindowsInstaller,
        )
        .unwrap()
        .unwrap();
        assert!(o.installable);
    }

    #[test]
    fn a_broken_file_is_an_error_not_an_offer() {
        for text in [
            "",
            "<html>",
            "{}",
            r#"{"version": "soon"}"#,
            r#"{"version": 4}"#,
        ] {
            assert!(
                read_manifest(
                    text,
                    &v("0.1.3"),
                    "windows-x86_64",
                    Packaging::WindowsInstaller
                )
                .is_err(),
                "{text}"
            );
        }
    }

    #[test]
    fn long_notes_are_cut() {
        let text =
            serde_json::json!({ "version": "9.0.0", "notes": "x".repeat(10_000) }).to_string();
        let o = read_manifest(&text, &v("0.1.3"), "linux-x86_64", Packaging::LinuxTarball)
            .unwrap()
            .unwrap();
        assert_eq!(o.notes.chars().count(), MAX_NOTES);
    }

    #[test]
    fn packaging_is_read_from_where_the_program_is() {
        let tmp = tempfile::tempdir().unwrap();
        let win = tmp.path().join("win");
        std::fs::create_dir_all(&win).unwrap();
        std::fs::write(win.join("uninstall.exe"), b"").unwrap();
        assert_eq!(
            packaging_of(&win.join("logos-app.exe"), "windows"),
            Packaging::WindowsInstaller
        );
        assert_eq!(
            packaging_of(&tmp.path().join("logos-app.exe"), "windows"),
            Packaging::Other
        );
        let tar = tmp.path().join("logos-0.1.4-linux-x86_64");
        std::fs::create_dir_all(tar.join("bin")).unwrap();
        std::fs::create_dir_all(tar.join("lib/Logos")).unwrap();
        assert_eq!(
            packaging_of(&tar.join("bin/logos-app"), "linux"),
            Packaging::LinuxTarball
        );
        assert_eq!(
            packaging_of(&tmp.path().join("target/release/logos-app"), "linux"),
            Packaging::Other
        );
        assert_eq!(
            packaging_of(
                std::path::Path::new("/Applications/Logos.app/Contents/MacOS/logos-app"),
                "macos"
            ),
            Packaging::MacApp
        );
    }

    #[test]
    fn the_plugin_starts_only_with_a_public_key() {
        assert!(!has_public_key(None));
        for c in [
            serde_json::json!({}),
            serde_json::json!({ "pubkey": "" }),
            serde_json::json!({ "pubkey": "  " }),
            serde_json::json!({ "pubkey": 7 }),
        ] {
            assert!(!has_public_key(Some(&c)), "{c}");
        }
        assert!(has_public_key(Some(
            &serde_json::json!({ "pubkey": "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWdu" })
        )));
    }

    #[test]
    fn the_shipped_config_has_the_fixed_address_and_allows_no_downgrade() {
        let conf: Json = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let updater = &conf["plugins"]["updater"];
        assert_eq!(updater["endpoints"], serde_json::json!([LATEST_URL]));
        assert!(updater.get("dangerousInsecureTransportProtocol").is_none());
        assert!(updater.get("allowDowngrades").is_none());
    }

    #[test]
    fn the_address_is_fixed_https_on_the_public_repository() {
        for u in [LATEST_URL, RELEASE_PAGE, DOWNLOAD_PREFIX] {
            assert!(
                u.starts_with("https://github.com/well-noted/Logos/releases/"),
                "{u}"
            );
        }
    }
}
