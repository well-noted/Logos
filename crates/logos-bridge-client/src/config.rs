//! Where the bridge, NetLogo and Java are, and how to start the bridge process.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Environment variable naming the NetLogo install folder (docs/repo-layout.md).
pub const NETLOGO_HOME_ENV: &str = "LOGOS_NETLOGO_HOME";

/// Environment variable overriding the Java executable used to run the bridge. Normally unset:
/// the bridge runs on the Java runtime bundled with NetLogo.
pub const JAVA_ENV: &str = "LOGOS_JAVA";

/// Environment variable that, when set to anything but an empty string, makes Logos act as if
/// NetLogo were not installed: no install is found. For trying Logos as a machine without
/// NetLogo would run it; the native engine needs neither NetLogo nor Java.
pub const NO_NETLOGO_ENV: &str = "LOGOS_NO_NETLOGO";

/// Whether [`NO_NETLOGO_ENV`] hides NetLogo from this process.
pub fn netlogo_hidden() -> bool {
    std::env::var_os(NO_NETLOGO_ENV).is_some_and(|v| !v.is_empty())
}

#[derive(Debug, Clone)]
pub struct BridgeConfig {
    /// NetLogo install folder, for example `C:\Program Files\NetLogo 7.0.4`.
    pub netlogo_home: PathBuf,
    /// NetLogo version, used to find `app/netlogo-<version>.jar`.
    pub netlogo_version: String,
    /// The bridge jar built by `bridge/gradlew jar`.
    pub bridge_jar: PathBuf,
    /// Java executable. None means NetLogo's bundled runtime.
    pub java: Option<PathBuf>,
    /// Extra JVM options, added after the defaults.
    pub extra_jvm_args: Vec<String>,
    /// Environment variables for the bridge process, on top of the inherited environment:
    /// the project's secrets. NetLogo's `py` extension passes them on to Python.
    pub env: Vec<(String, EnvValue)>,
}

/// An environment variable value for the bridge. `Debug` never prints it, so a logged
/// configuration doesn't leak secrets.
#[derive(Clone)]
pub struct EnvValue(pub String);

impl std::fmt::Debug for EnvValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[hidden]")
    }
}

impl BridgeConfig {
    pub fn new(netlogo_home: PathBuf, netlogo_version: &str, bridge_jar: PathBuf) -> Self {
        BridgeConfig {
            netlogo_home,
            netlogo_version: netlogo_version.to_owned(),
            bridge_jar,
            java: std::env::var_os(JAVA_ENV).map(PathBuf::from),
            extra_jvm_args: Vec::new(),
            env: Vec::new(),
        }
    }

    pub fn netlogo_jar(&self) -> PathBuf {
        netlogo_jar(&self.netlogo_home, &self.netlogo_version)
    }

    /// The Java executable that will run the bridge.
    pub fn java_executable(&self) -> PathBuf {
        match &self.java {
            Some(java) => java.clone(),
            None => bundled_java(&self.netlogo_home),
        }
    }

    /// JVM options, matching NetLogo's own headless launcher (docs/repo-layout.md).
    pub fn jvm_args(&self) -> Vec<OsString> {
        let home = &self.netlogo_home;
        let mut args: Vec<OsString> = vec![
            "-XX:MaxRAMPercentage=50".into(),
            "-Dfile.encoding=UTF-8".into(),
            "-Djava.awt.headless=true".into(),
            property("netlogo.extensions.dir", &home.join("extensions")),
            property("netlogo.models.dir", &home.join("models")),
            property("netlogo.docs.dir", home),
        ];
        let natives = home.join("natives").join(natives_folder());
        if natives.is_dir() {
            args.push(property("java.library.path", &natives));
        }
        for export in [
            "java.base/java.lang",
            "java.desktop/sun.awt",
            "java.desktop/sun.java2d",
        ] {
            args.push(format!("--add-exports={export}=ALL-UNNAMED").into());
        }
        args.extend(self.extra_jvm_args.iter().map(OsString::from));
        args
    }

    /// The full command that starts the bridge. Arguments are passed as a list, so paths with
    /// spaces need no quoting.
    pub fn command(&self) -> Result<Command, std::env::JoinPathsError> {
        let classpath = std::env::join_paths([&self.bridge_jar, &self.netlogo_jar()])?;
        let mut cmd = Command::new(self.java_executable());
        cmd.args(self.jvm_args())
            .arg("-cp")
            .arg(classpath)
            .arg("org.logos.bridge.Main")
            .current_dir(&self.netlogo_home);
        for (name, value) in &self.env {
            cmd.env(name, &value.0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW: don't open a console window for the JVM.
            cmd.creation_flags(0x0800_0000);
        }
        Ok(cmd)
    }

    /// Checks that the files the command needs exist, so a missing install gives a clear
    /// message instead of a failed process start.
    pub fn check(&self) -> Result<(), String> {
        let java = self.java_executable();
        for (what, path) in [
            ("NetLogo jar", self.netlogo_jar()),
            (
                "bridge jar (run `gradlew jar` in bridge/)",
                self.bridge_jar.clone(),
            ),
            ("Java executable", java),
        ] {
            if !path.is_file() {
                return Err(format!("{what} not found at {}", path.display()));
            }
        }
        Ok(())
    }
}

fn property(name: &str, value: &Path) -> OsString {
    let mut s = OsString::from(format!("-D{name}="));
    s.push(value.as_os_str());
    s
}

fn natives_folder() -> &'static str {
    if cfg!(windows) {
        "windows-amd64"
    } else if cfg!(target_os = "macos") {
        "macosx-universal"
    } else {
        "linux-amd64"
    }
}

/// A folder of a NetLogo install: `app` and `runtime` sit in the install's top folder on
/// Windows and macOS, and under `lib` in NetLogo's Linux tarball.
fn install_dir(home: &Path, name: &str) -> PathBuf {
    let top = home.join(name);
    if top.is_dir() {
        return top;
    }
    let lib = home.join("lib").join(name);
    if lib.is_dir() { lib } else { top }
}

/// The folder with the install's jars (`app`, or `lib/app` on Linux).
pub fn app_dir(home: &Path) -> PathBuf {
    install_dir(home, "app")
}

pub fn netlogo_jar(home: &Path, version: &str) -> PathBuf {
    app_dir(home).join(format!("netlogo-{version}.jar"))
}

pub fn bundled_java(home: &Path) -> PathBuf {
    let exe = if cfg!(windows) { "java.exe" } else { "java" };
    install_dir(home, "runtime").join("bin").join(exe)
}

/// Environment variable naming the bridge jar.
pub const BRIDGE_JAR_ENV: &str = "LOGOS_BRIDGE_JAR";

const BRIDGE_JAR: &str = "logos-bridge-0.0.0.jar";

/// Folders an installed program keeps its resources in, relative to the folder of its
/// executable: beside it (Windows installer), `resources`, `../Resources` (a macOS app
/// bundle) and `../lib/Logos` (a Linux package).
pub fn resource_dirs_near(exe: &Path) -> Vec<PathBuf> {
    let Some(dir) = exe.parent() else {
        return Vec::new();
    };
    let mut dirs = vec![dir.to_path_buf(), dir.join("resources")];
    if let Some(up) = dir.parent() {
        dirs.push(up.join("Resources"));
        dirs.push(up.join("lib").join("Logos"));
    }
    dirs
}

/// Places a Logos install usually is, for a program that was started from somewhere else
/// (a copy of the executable, a shortcut to a build folder).
pub fn known_install_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(windows) {
        for var in ["LOCALAPPDATA", "ProgramFiles", "ProgramW6432"] {
            if let Some(base) = std::env::var_os(var).map(PathBuf::from) {
                dirs.push(base.join("Logos"));
                if var == "LOCALAPPDATA" {
                    dirs.push(base.join("Programs").join("Logos"));
                }
            }
        }
    } else if cfg!(target_os = "macos") {
        dirs.push(PathBuf::from("/Applications/Logos.app/Contents/Resources"));
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            dirs.push(home.join("Applications/Logos.app/Contents/Resources"));
        }
    } else {
        dirs.push(PathBuf::from("/usr/lib/Logos"));
        dirs.push(PathBuf::from("/usr/lib/logos"));
        dirs.push(PathBuf::from("/usr/share/logos"));
        dirs.push(PathBuf::from("/opt/Logos"));
    }
    dirs
}

/// The bridge jar was not found anywhere. Its message names every place that was looked at,
/// and says what the jar needs on the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeJarNotFound {
    /// The places looked at, in the order they were tried.
    pub looked: Vec<PathBuf>,
    /// `LOGOS_BRIDGE_JAR` was set, to this, but there is no file there.
    pub env_pointed_at: Option<PathBuf>,
}

impl std::fmt::Display for BridgeJarNotFound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "The NetLogo bridge jar ({BRIDGE_JAR}) wasn't found.")?;
        if let Some(p) = &self.env_pointed_at {
            write!(
                f,
                " {BRIDGE_JAR_ENV} is set to {}, which isn't a file.",
                p.display()
            )?;
        }
        write!(f, " Looked in:")?;
        for p in &self.looked {
            write!(f, "\n  {}", p.display())?;
        }
        write!(
            f,
            "\nTo fix it: reinstall Logos (the installer puts the jar beside the program), or \
             build it with `cd bridge; gradlew jar` (needs a JDK 17 or later), or set \
             {BRIDGE_JAR_ENV} to the jar's path. The bridge runs on the Java runtime of NetLogo \
             7.0.4, which must be installed (or set {JAVA_ENV} to a Java 17 or later); the native \
             engine needs neither."
        )
    }
}

impl std::error::Error for BridgeJarNotFound {}

/// The bridge jar, as [`locate_bridge_jar`], without the reason it wasn't found.
pub fn find_bridge_jar() -> Option<PathBuf> {
    locate_bridge_jar().ok()
}

/// The bridge jar, looked for without any setting: `LOGOS_BRIDGE_JAR` first (when it names a
/// file), then the program's own resource folders ([`resource_dirs_near`]), then a checkout
/// the program was built in or sits under (`bridge/build/libs`), then the known install
/// folders ([`known_install_dirs`]).
pub fn locate_bridge_jar() -> Result<PathBuf, BridgeJarNotFound> {
    let env = std::env::var_os(BRIDGE_JAR_ENV).map(PathBuf::from);
    let exe = std::env::current_exe().ok();
    // The source tree this was built from; none in a release package, which carries no path of
    // the computer that built it (`cargo xtask release-build`).
    const CHECKOUT: Option<&str> = match option_env!("LOGOS_PACKAGED") {
        None => Some(env!("CARGO_MANIFEST_DIR")),
        Some(_) => None,
    };
    let built = CHECKOUT.map(|c| Path::new(c).join("../../bridge/build/libs"));
    search_bridge_jar(
        env.as_deref(),
        exe.as_deref(),
        built.as_slice(),
        &known_install_dirs(),
    )
}

/// The lookup behind [`locate_bridge_jar`], with its places given: `env` is the override,
/// `exe` the running program, `checkout_libs` folders where a build leaves the jar, and
/// `installs` the known install folders.
pub fn search_bridge_jar(
    env: Option<&Path>,
    exe: Option<&Path>,
    checkout_libs: &[PathBuf],
    installs: &[PathBuf],
) -> Result<PathBuf, BridgeJarNotFound> {
    let mut looked = Vec::new();
    let mut env_pointed_at = None;
    if let Some(p) = env.filter(|p| !p.as_os_str().is_empty()) {
        if p.is_file() {
            return Ok(p.to_path_buf());
        }
        looked.push(p.to_path_buf());
        env_pointed_at = Some(p.to_path_buf());
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(exe) = exe {
        candidates.extend(
            resource_dirs_near(exe)
                .into_iter()
                .map(|d| d.join(BRIDGE_JAR)),
        );
        // A build in another checkout's `target` folder (`CARGO_TARGET_DIR`) finds that
        // checkout's jar.
        candidates.extend(
            exe.ancestors()
                .skip(1)
                .map(|a| a.join("bridge/build/libs").join(BRIDGE_JAR)),
        );
    }
    candidates.extend(checkout_libs.iter().map(|d| d.join(BRIDGE_JAR)));
    candidates.extend(installs.iter().map(|d| d.join(BRIDGE_JAR)));
    for p in candidates {
        if p.is_file() {
            return Ok(p);
        }
        if !looked.contains(&p) {
            looked.push(p);
        }
    }
    Err(BridgeJarNotFound {
        looked,
        env_pointed_at,
    })
}

/// The jar beside `exe` (an installed app), or in `bridge/build/libs` of a checkout above it.
pub fn bridge_jar_near(exe: &Path) -> Option<PathBuf> {
    search_bridge_jar(None, Some(exe), &[], &[]).ok()
}

/// Whether `version` is written as NetLogo's versions are (`7.0.4`, `7.0.0-beta1`), so that a
/// folder named with it is that folder and not one a path in it leads to.
fn is_version(version: &str) -> bool {
    !version.is_empty()
        && !version.contains("..")
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' '))
}

/// Finds an install of `version`: `LOGOS_NETLOGO_HOME` first, then the default folders. The
/// version may come from a project's `logos.toml`, and Java is started from the folder found.
pub fn find_netlogo_home(version: &str) -> Option<PathBuf> {
    if netlogo_hidden() || !is_version(version) {
        return None;
    }
    let is_install = |p: &Path| netlogo_jar(p, version).is_file();
    if let Some(home) = std::env::var_os(NETLOGO_HOME_ENV).map(PathBuf::from)
        && is_install(&home)
    {
        return Some(home);
    }
    let name = format!("NetLogo {version}");
    let mut candidates = Vec::new();
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramW6432", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(var) {
                candidates.push(PathBuf::from(base).join(&name));
            }
        }
        candidates.push(PathBuf::from(r"C:\Program Files").join(&name));
    } else if cfg!(target_os = "macos") {
        candidates.push(PathBuf::from("/Applications").join(&name));
    } else {
        if let Some(home) = std::env::var_os("HOME") {
            candidates.push(PathBuf::from(home).join(&name));
        }
        candidates.push(PathBuf::from("/opt").join(&name));
    }
    candidates.into_iter().find(|p| is_install(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> BridgeConfig {
        let mut c = BridgeConfig::new(
            PathBuf::from("/Program Files/NetLogo 7.0.4"),
            "7.0.4",
            PathBuf::from("/repo/bridge/build/libs/logos-bridge-0.0.0.jar"),
        );
        c.java = None;
        c
    }

    #[test]
    fn uses_the_bundled_runtime_by_default() {
        let c = config();
        let java = c.java_executable();
        assert!(java.starts_with("/Program Files/NetLogo 7.0.4/runtime/bin"));
    }

    #[test]
    fn a_version_is_not_a_path() {
        for v in ["7.0.4", "6.4.0", "7.0.0-beta1", "7.0.0-internal1_2"] {
            assert!(is_version(v), "{v}");
        }
        for v in ["", "..", "7/../../x", r"7\..\x", "C:7", "7.0.4..", "7\0"] {
            assert!(!is_version(v), "{v}");
        }
    }

    #[test]
    fn command_passes_paths_with_spaces_as_single_arguments() {
        let cmd = config().command().unwrap();
        let args: Vec<_> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let cp = args.iter().position(|a| a == "-cp").unwrap();
        let classpath = &args[cp + 1];
        assert!(classpath.contains("NetLogo 7.0.4"));
        assert!(classpath.contains("netlogo-7.0.4.jar"));
        assert!(classpath.contains("logos-bridge-0.0.0.jar"));
        assert_eq!(args.last().unwrap(), "org.logos.bridge.Main");
        assert!(
            args.iter()
                .any(|a| a.starts_with("-Dnetlogo.extensions.dir=") && a.contains("NetLogo 7.0.4"))
        );
        assert!(args.contains(&"-Djava.awt.headless=true".to_owned()));
    }

    #[test]
    fn secrets_reach_the_process_but_not_debug_output() {
        let mut c = config();
        c.env.push((
            "ANTHROPIC_API_KEY".into(),
            EnvValue("sk-secret-value".into()),
        ));
        let cmd = c.command().unwrap();
        let envs: Vec<_> = cmd.get_envs().collect();
        assert!(envs.iter().any(|(k, v)| *k == "ANTHROPIC_API_KEY"
            && v.map(|v| v == "sk-secret-value").unwrap_or(false)));
        let shown = format!("{c:?}");
        assert!(shown.contains("ANTHROPIC_API_KEY") && !shown.contains("sk-secret-value"));
    }

    #[test]
    fn the_bridge_jar_is_found_beside_the_program_or_in_a_checkout_above_it() {
        let root = std::env::temp_dir().join(format!("logos-jar-{}", std::process::id()));
        let exe = root.join("repo/target/release/logos-app.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        assert_eq!(bridge_jar_near(&exe), None);
        let libs = root.join("repo/bridge/build/libs");
        std::fs::create_dir_all(&libs).unwrap();
        std::fs::write(libs.join(BRIDGE_JAR), "").unwrap();
        assert_eq!(bridge_jar_near(&exe), Some(libs.join(BRIDGE_JAR)));
        // An installed app's own copy comes first.
        std::fs::write(exe.with_file_name(BRIDGE_JAR), "").unwrap();
        assert_eq!(bridge_jar_near(&exe), Some(exe.with_file_name(BRIDGE_JAR)));
        let _ = std::fs::remove_dir_all(root);
    }

    fn touch(p: &Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "").unwrap();
    }

    #[test]
    fn the_jar_lookup_order_is_env_then_program_then_checkout_then_installs() {
        let root = std::env::temp_dir().join(format!("logos-order-{}", std::process::id()));
        let exe = root.join("app/Logos.exe");
        let env_jar = root.join("elsewhere/mine.jar");
        let libs = root.join("checkout/bridge/build/libs");
        let installs = vec![root.join("installA"), root.join("installB")];
        let find = |env: Option<&Path>| {
            search_bridge_jar(env, Some(&exe), std::slice::from_ref(&libs), &installs)
        };
        // Nothing anywhere: the error names every place.
        let err = find(Some(&env_jar)).unwrap_err();
        assert_eq!(err.env_pointed_at, Some(env_jar.clone()));
        assert_eq!(err.looked[0], env_jar);
        for place in [
            exe.with_file_name(BRIDGE_JAR),
            exe.parent().unwrap().join("resources").join(BRIDGE_JAR),
            libs.join(BRIDGE_JAR),
            installs[0].join(BRIDGE_JAR),
            installs[1].join(BRIDGE_JAR),
        ] {
            assert!(err.looked.contains(&place), "{place:?} not listed");
        }
        let shown = err.to_string();
        assert!(
            shown.contains(BRIDGE_JAR_ENV) && shown.contains("Java") && shown.contains("installB")
        );
        // Last: an install folder.
        touch(&installs[1].join(BRIDGE_JAR));
        assert_eq!(find(None).unwrap(), installs[1].join(BRIDGE_JAR));
        touch(&installs[0].join(BRIDGE_JAR));
        assert_eq!(find(None).unwrap(), installs[0].join(BRIDGE_JAR));
        // A checkout beats an install.
        touch(&libs.join(BRIDGE_JAR));
        assert_eq!(find(None).unwrap(), libs.join(BRIDGE_JAR));
        // The program's resources folder beats the checkout.
        touch(&exe.parent().unwrap().join("resources").join(BRIDGE_JAR));
        assert_eq!(
            find(None).unwrap(),
            exe.parent().unwrap().join("resources").join(BRIDGE_JAR)
        );
        // Beside the program beats resources.
        touch(&exe.with_file_name(BRIDGE_JAR));
        assert_eq!(find(None).unwrap(), exe.with_file_name(BRIDGE_JAR));
        // The override beats everything, but only when it is a file.
        assert_eq!(
            find(Some(&env_jar)).unwrap(),
            exe.with_file_name(BRIDGE_JAR)
        );
        touch(&env_jar);
        assert_eq!(find(Some(&env_jar)).unwrap(), env_jar);
        assert_eq!(
            find(Some(Path::new(""))).unwrap(),
            exe.with_file_name(BRIDGE_JAR)
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_macos_bundle_keeps_the_jar_in_resources() {
        let root = std::env::temp_dir().join(format!("logos-mac-{}", std::process::id()));
        let exe = root.join("Logos.app/Contents/MacOS/Logos");
        touch(&root.join("Logos.app/Contents/Resources").join(BRIDGE_JAR));
        assert_eq!(
            bridge_jar_near(&exe),
            Some(root.join("Logos.app/Contents/Resources").join(BRIDGE_JAR))
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn check_reports_missing_files() {
        let err = config().check().unwrap_err();
        assert!(err.contains("not found"), "{err}");
    }
}
