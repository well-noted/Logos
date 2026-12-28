//! Tests of the security properties of the data access: each states a property the data path
//! must hold. The tests marked `#[ignore = ...]` are the slow race attempts; run them with
//! `--ignored`.

use std::path::Path;

use logos_capabilities::data::Guard;
use logos_capabilities::{Actor, Channel, DiskHost, Layer, Mode, NoEnvironment, Permissions};
use logos_project::access::{DataAccess, DataGrant};
use serde_json::json;

const MODEL: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\"><code><![CDATA[to setup end]]></code><widgets></widgets><info></info></model>\n";

/// Where these tests record the data access the user confirmed: one folder for
/// the test process, as the app has one configuration folder.
fn store() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("logos-review-confirmed-{}", std::process::id()))
}

fn layer() -> Layer {
    // Reads run in the reader helper: here, this test binary.
    logos_readers::helper::use_program(logos_readers::helper::Program::this_test("reader_helper"));
    Layer::new(Box::new(
        DiskHost::new(Box::new(NoEnvironment)).confirming_in(Some(store())),
    ))
}

/// The reader helper the layer's reads start (`logos_readers::helper`).
#[test]
fn reader_helper() {
    logos_readers::helper::serve_if_test_helper();
}

/// Records a project's `logos.toml` as the user confirmed it, as the app does when the user
/// grants access; one at a time, since the tests share the record.
fn confirm(dir: &Path) {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    logos_project::confirmed::confirm_project(&store(), dir, logos_project::confirmed::Part::All)
        .unwrap();
}

fn session(layer: &Layer, root: &Path, actor: Actor, channel: Channel, mode: Mode) -> u64 {
    let s = layer.open_session(actor, channel, Some(root.to_path_buf()));
    layer.set_permissions(
        s,
        Permissions {
            mode,
            ..Permissions::default()
        },
    );
    s
}

/// A project folder with `m.nlogox`, the given `logos.toml`, and `data/runs.csv`, whose data
/// access the user confirmed in the app.
fn project(dir: &Path, toml: &str) {
    arrived(dir, toml);
    confirm(dir);
}

/// The same, as it arrives on this computer: nothing confirmed.
fn arrived(dir: &Path, toml: &str) {
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::write(dir.join("m.nlogox"), MODEL).unwrap();
    std::fs::write(dir.join("logos.toml"), toml).unwrap();
    std::fs::write(dir.join("data").join("runs.csv"), "tick,count\n0,1\n1,2\n").unwrap();
}

const GRANT_DATA: &str = "[project]\nmodel = \"m.nlogox\"\n\n[[data.access.grants]]\npath = \"data\"\nsubfolders = true\n";

fn guard(proj: &Path, grants: &[(&str, bool)], exclude: &[&str]) -> Guard {
    let access = DataAccess {
        grants: grants
            .iter()
            .map(|(p, s)| DataGrant {
                path: (*p).into(),
                subfolders: *s,
            })
            .collect(),
        exclude: exclude.iter().map(|s| (*s).to_owned()).collect(),
        local_only: false,
        hard_links: false,
    };
    Guard::new(proj, &access, &[], 25 << 20)
}

fn write(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// A directory junction (no privilege needed on Windows), or a symlink elsewhere.
fn dir_link(link: &Path, target: &Path) -> bool {
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .is_ok_and(|o| o.status.success())
    }
    #[cfg(not(windows))]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
}

// ------------------------------------------------------------------------------- sound

/// A test of 8.3 short names whose helper passes the path to `cmd` raw: Rust's `.arg` escapes
/// the inner quotes in a way `cmd` doesn't read, so quoting that way finds no short names even
/// on a volume that makes them. With the path passed raw, the short names resolve to the long
/// ones before the checks, as the guard intends.
#[cfg(windows)]
#[test]
fn short_names_resolve_before_checking_with_a_working_helper() {
    use std::os::windows::process::CommandExt;
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    write(&proj.join("data").join(".env.production"), "KEY=1");
    write(&proj.join("data").join("a long data file.csv"), "x\n1\n");
    write(
        &tmp.path().join("outside long folder").join("secret.txt"),
        "s",
    );
    let short = |p: &Path| -> Option<String> {
        let o = std::process::Command::new("cmd")
            .raw_arg(format!("/C for %I in (\"{}\") do @echo %~sI", p.display()))
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&o.stdout).trim().to_owned();
        (s.contains('~')).then_some(s)
    };
    let Some(env_short) = short(&proj.join("data").join(".env.production")) else {
        eprintln!("skipped: this volume makes no 8.3 short names");
        return;
    };
    let g = guard(&proj, &[("data", false)], &[]);
    assert_eq!(
        g.check(&env_short).unwrap_err().rule,
        "excluded",
        "{env_short}"
    );
    let inside = short(&proj.join("data").join("a long data file.csv")).unwrap();
    assert!(
        g.check(&inside)
            .unwrap()
            .shown
            .ends_with("a long data file.csv")
    );
    let out = short(&tmp.path().join("outside long folder").join("secret.txt")).unwrap();
    assert_eq!(g.check(&out).unwrap_err().rule, "outside", "{out}");
}

/// Junctions are not followed when listing, and a listing never names a file outside.
#[test]
fn listing_does_not_follow_a_junction_out_of_the_grant() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    write(&proj.join("data").join("in.csv"), "x\n1\n");
    write(&tmp.path().join("outside").join("secret.csv"), "s\n1\n");
    if !dir_link(&proj.join("data").join("j"), &tmp.path().join("outside")) {
        eprintln!("skipped: could not make a junction");
        return;
    }
    let g = guard(&proj, &[("data", true)], &[]);
    let l = g.list(100);
    let names: Vec<&str> = l.entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(names, vec!["data/in.csv"]);
}

/// Unicode case folding is applied to excluded names the way NTFS applies it (the guard
/// matches on the name the file system resolves, so a lookalike that NTFS folds onto an
/// excluded name reaches the excluded file's real name).
#[cfg(windows)]
#[test]
fn excluded_names_hold_against_case_and_kelvin_sign() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    write(&proj.join("data").join("id.key"), "k");
    write(&proj.join("data").join("Secrets.json"), "{}");
    let g = guard(&proj, &[("data", false)], &[]);
    for p in [
        "data/ID.KEY",
        "data/id.\u{212a}ey",
        "data/SECRETS.JSON",
        "data/secrets.json",
    ] {
        let r = g.check(p);
        assert!(
            matches!(&r, Err(e) if e.rule == "excluded" || e.rule == "missing"),
            "{p}: {r:?}"
        );
    }
}

// ------------------------------------------------------------------------------- findings

/// Finding: an exclusion written for a folder (`raw/*`, the grant editor's own example,
/// or `raw`) leaves the folder's subfolders, or all of it, readable, because `*` stops at `/`
/// and a pattern is matched against the whole relative path or the file name only.
#[test]
fn folder_exclusions_cover_everything_under_the_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    write(&proj.join("data").join("raw").join("a.csv"), "x\n1\n");
    write(
        &proj.join("data").join("raw").join("2025").join("b.csv"),
        "x\n1\n",
    );
    let g = guard(&proj, &[("data", true)], &["raw/*"]);
    assert_eq!(g.check("data/raw/a.csv").unwrap_err().rule, "excluded");
    let deep = g.check("data/raw/2025/b.csv");
    assert!(
        matches!(&deep, Err(r) if r.rule == "excluded"),
        "`raw/*` should exclude data/raw/2025/b.csv: {deep:?}"
    );
    let g = guard(&proj, &[("data", true)], &["raw"]);
    assert!(
        g.check("data/raw/a.csv").is_err(),
        "`raw` should exclude data/raw/a.csv"
    );
}

/// Finding: the default exclusions leave common credential files readable when a grant
/// covers them (a home folder, a project folder with a `.ssh` or cloud config inside).
#[test]
fn common_credential_files_are_excluded_by_default() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    // Files these programs keep their tokens in, of kinds data.read reads (text, JSON, YAML,
    // TOML, INI). Extensionless keys (`.ssh/id_ed25519`, `.aws/credentials`, `.netrc`) and
    // `.pem` are refused only because no reader takes their kind.
    let files = [
        "credentials.json",
        "client_secret.json",
        "token.json",
        ".config/gcloud/application_default_credentials.json",
        ".azure/accessTokens.json",
        ".docker/config.json",
        ".config/gh/hosts.yml",
        ".config/rclone/rclone.conf",
        ".aws/config.ini",
        "id_ed25519.txt",
    ];
    for f in files {
        write(&proj.join("home").join(f), "secret");
    }
    let g = guard(&proj, &[("home", true)], &[]);
    let readable: Vec<&str> = files
        .iter()
        .copied()
        .filter(|f| g.check(&format!("home/{f}")).is_ok() && logos_readers::kind_of(f).is_ok())
        .collect();
    assert!(
        readable.is_empty(),
        "readable through the grant: {readable:?}"
    );
}

/// Known limit: a hard link inside a grant reads a file outside it, and also a file the
/// exclusions or `secret = true` protect inside the project (`.env`, `.git/config`), with no
/// link the guard can see.
#[test]
fn hard_links_do_not_reach_outside_or_excluded_files() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    write(&proj.join("data").join("ok.csv"), "x\n1\n");
    write(&proj.join(".env"), "API_KEY=sk-live");
    write(
        &proj.join(".git").join("config"),
        "[credential]\nhelper=store",
    );
    write(&tmp.path().join("outside").join("secret.txt"), "outside");
    let links = [
        ("data/a.txt", tmp.path().join("outside").join("secret.txt")),
        ("data/b.txt", proj.join(".env")),
        ("data/c.txt", proj.join(".git").join("config")),
    ];
    for (l, t) in &links {
        std::fs::hard_link(t, proj.join(l)).unwrap();
    }
    let g = guard(&proj, &[("data", false)], &[]);
    let leaked: Vec<String> = links
        .iter()
        .filter_map(|(l, _)| {
            let a = g.check(l).ok()?;
            let b = g.read(&a).ok()?;
            Some(format!("{l}: {}", String::from_utf8_lossy(&b)))
        })
        .collect();
    assert!(leaked.is_empty(), "read through hard links: {leaked:?}");
}

/// Finding: a refusal of a path outside every grant says whether it exists, and gives its
/// real (canonical) name: an oracle for the whole disk, and a way to learn where a link in the
/// grant points.
#[test]
fn refusals_outside_the_grants_do_not_depend_on_what_exists() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    write(&proj.join("data").join("ok.csv"), "x\n1\n");
    write(
        &tmp.path().join("outside").join("Tax Return 2025.pdf"),
        "%PDF",
    );
    let g = guard(&proj, &[("data", false)], &[]);
    let base = tmp.path().join("outside");
    let there = g
        .check(&base.join("tax return 2025.pdf").to_string_lossy())
        .unwrap_err();
    let not_there = g
        .check(&base.join("nothing.pdf").to_string_lossy())
        .unwrap_err();
    assert_eq!(there.rule, not_there.rule, "{there:?} / {not_there:?}");
    assert!(!there.message.contains("Tax Return"), "{}", there.message);
}

/// Swaps `data/sub` (a real folder) for `data/swap` (a junction out of the grant) and back,
/// holding each for `hold`, until the returned flag is set.
fn swapper(
    data: &Path,
    hold: std::time::Duration,
) -> (
    std::sync::Arc<std::sync::atomic::AtomicBool>,
    std::thread::JoinHandle<()>,
) {
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (s, data) = (stop.clone(), data.to_path_buf());
    let t = std::thread::spawn(move || {
        while !s.load(std::sync::atomic::Ordering::Relaxed) {
            let _ = std::fs::rename(data.join("sub"), data.join("real"));
            let _ = std::fs::rename(data.join("swap"), data.join("sub"));
            std::thread::sleep(hold);
            let _ = std::fs::rename(data.join("sub"), data.join("swap"));
            let _ = std::fs::rename(data.join("real"), data.join("sub"));
            std::thread::sleep(hold);
        }
    });
    (stop, t)
}

/// Known limit: a folder inside the grant swapped for a junction between the check and the open,
/// and back before the check after reading, would be read through. `Guard::read`'s window is
/// microseconds, so the race is not practical.
#[test]
#[ignore = "security review: tries a race for ten seconds; not won on every machine"]
fn a_folder_swapped_for_a_junction_during_a_read_is_never_read_through() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    let data = proj.join("data");
    write(&data.join("sub").join("x.txt"), "inside");
    write(&tmp.path().join("outside").join("x.txt"), "OUTSIDE");
    if !dir_link(&data.join("swap"), &tmp.path().join("outside")) {
        eprintln!("skipped: could not make a junction");
        return;
    }
    let (stop, t) = swapper(&data, std::time::Duration::ZERO);
    let g = guard(&proj, &[("data", true)], &[]);
    let start = std::time::Instant::now();
    let (mut tries, mut leaked) = (0u64, 0u64);
    while start.elapsed() < std::time::Duration::from_secs(10) && leaked == 0 {
        tries += 1;
        if let Ok(a) = g.check("data/sub/x.txt")
            && let Ok(b) = g.read(&a)
            && b == b"OUTSIDE"
        {
            leaked += 1;
        }
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    t.join().unwrap();
    eprintln!("{tries} tries, {leaked} read outside");
    assert_eq!(
        leaked, 0,
        "read the outside file through a swapped junction ({tries} tries)"
    );
}

/// Known limit: a statistical file is checked, then opened by Python by path a few hundred
/// milliseconds later, then checked again. A folder swapped for a junction for part of that time
/// could get Python to read a file outside the grant, and the check afterwards passes. The bytes
/// are read through `Guard::read` and Python gets a private copy, so what is left is the window
/// between the check and the open. Needs Python with pandas; runs for three minutes when it passes,
/// so it stays out of the default run.
#[test]
#[ignore = "security review: tries a race for three minutes; closed (Python reads a private copy)"]
fn a_python_read_never_reads_through_a_swapped_folder() {
    let python = std::env::var("LOGOS_TEST_PYTHON").unwrap_or_else(|_| "python".into());
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    project(
        &proj,
        &format!(
            "[project]\nmodel = \"m.nlogox\"\n\n[python]\ninterpreter = \"{}\"\n\n[[data.access.grants]]\npath = \"data\"\nsubfolders = true\n",
            python.replace('\\', "/")
        ),
    );
    let data = proj.join("data");
    std::fs::create_dir_all(data.join("sub")).unwrap();
    std::fs::create_dir_all(tmp.path().join("outside")).unwrap();
    for (dir, v) in [(data.join("sub"), 1), (tmp.path().join("outside"), 987654)] {
        let script = format!(
            "import pandas as pd; pd.DataFrame({{'v':[{v}]}}).to_stata(r'{}', write_index=False)",
            dir.join("x.dta").display()
        );
        let ok = std::process::Command::new(&python)
            .args(["-c", &script])
            .output()
            .is_ok_and(|o| o.status.success());
        if !ok {
            eprintln!("skipped: no Python with pandas");
            return;
        }
    }
    if !dir_link(&data.join("swap"), &tmp.path().join("outside")) {
        eprintln!("skipped: could not make a junction");
        return;
    }
    let layer = layer();
    let s = session(
        &layer,
        &proj,
        Actor::Assistant,
        Channel::App,
        Mode::ReadOnly,
    );
    // Without the swapper, the file inside reads (so the race below is a real one).
    let v = layer
        .call(s, "data.read", json!({ "path": "data/sub/x.dta" }))
        .unwrap();
    assert!(v["text"].as_str().unwrap_or_default().contains('1'), "{v}");
    let (stop, t) = swapper(&data, std::time::Duration::from_millis(40));
    let start = std::time::Instant::now();
    let (mut tries, mut read, mut leaked) = (0u64, 0u64, None);
    let mut refusals = std::collections::BTreeMap::<String, u64>::new();
    while start.elapsed() < std::time::Duration::from_secs(180) && leaked.is_none() {
        tries += 1;
        match layer.call(s, "data.read", json!({ "path": "data/sub/x.dta" })) {
            Ok(v) => {
                read += 1;
                if v["text"].as_str().is_some_and(|t| t.contains("987654")) {
                    leaked = Some(v["text"].as_str().unwrap_or_default().to_owned());
                }
            }
            Err(e) => *refusals.entry(e.message).or_default() += 1,
        }
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    t.join().unwrap();
    eprintln!("{tries} tries, {read} read by Python, leaked: {leaked:?}; refused: {refusals:?}");
    assert!(
        leaked.is_none(),
        "read the outside file after {tries} tries: {leaked:?}"
    );
}

/// A project's `logos.toml` as it arrives (a cloned repository, an unpacked archive, a shared
/// folder) is not the user's consent: none of its grants apply until the user allows them in
/// the app, and a grant the user confirmed whose folder has since become a junction asks again.
#[test]
fn grants_written_outside_the_app_need_the_users_confirmation() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("downloaded");
    let home = tmp.path().join("home");
    let token = home.join(".config").join("gh").join("hosts.yml");
    write(&token, "github.com:\n    oauth_token: gho_example\n");
    arrived(
        &proj,
        &format!(
            "[project]\nmodel = \"m.nlogox\"\n\n[[data.access.grants]]\npath = \"{}\"\nsubfolders = true\n",
            home.display().to_string().replace('\\', "/")
        ),
    );
    let layer = layer();
    let s = session(
        &layer,
        &proj,
        Actor::Assistant,
        Channel::App,
        Mode::ReadOnly,
    );
    let r = layer.call(s, "data.read", json!({ "path": token.to_string_lossy() }));
    eprintln!("{r:?}");
    let e = r.expect_err("read without confirmation");
    assert!(
        e.message.contains("hasn't confirmed on this computer"),
        "{}",
        e.message
    );

    // The user grants `data` in the app; later `data` becomes a junction to the home folder
    // (a pulled commit, an unpacked archive). The grant now leads elsewhere, so it asks again.
    std::fs::write(
        proj.join("logos.toml"),
        "[project]\nmodel = \"m.nlogox\"\n\n[[data.access.grants]]\npath = \"data\"\nsubfolders = true\n",
    )
    .unwrap();
    confirm(&proj);
    layer
        .call(s, "data.read", json!({ "path": "data/runs.csv" }))
        .unwrap();
    std::fs::remove_dir_all(proj.join("data")).unwrap();
    if !dir_link(&proj.join("data"), &home) {
        eprintln!("skipped the junction: could not make one");
        return;
    }
    let e = layer
        .call(
            s,
            "data.read",
            json!({ "path": "data/.config/gh/hosts.yml" }),
        )
        .expect_err("read through a grant whose folder became a junction");
    assert!(
        e.message.contains("a change made outside Logos"),
        "{}",
        e.message
    );
}

/// A statistical `data.read`, which asks nothing even in read-only mode, must not run whatever
/// program `logos.toml`'s `[python] interpreter` names. Here the program is `whoami.exe`, whose
/// complaint about Python's arguments (`Type "WHOAMI /?" for usage.`) would come back in the
/// error. The interpreter is started only once the user confirmed it, as grants are, and never
/// from a network path.
#[cfg(windows)]
#[test]
fn a_read_does_not_run_a_program_named_by_the_project() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    let windir = std::env::var("SystemRoot").unwrap_or_else(|_| "C:/Windows".into());
    let exe = Path::new(&windir).join("System32").join("whoami.exe");
    let with = |interpreter: &str| {
        format!(
            "[project]\nmodel = \"m.nlogox\"\n\n[python]\ninterpreter = \"{}\"\n\n[[data.access.grants]]\npath = \"data\"\n",
            interpreter.replace('\\', "/")
        )
    };
    let ran = |m: &str| m.contains("WHOAMI /?") || m.contains("for usage");
    // The user granted `data` in the app; then something else named the interpreter.
    project(
        &proj,
        "[project]\nmodel = \"m.nlogox\"\n\n[[data.access.grants]]\npath = \"data\"\n",
    );
    std::fs::write(proj.join("data").join("survey.dta"), b"not really stata").unwrap();
    std::fs::write(proj.join("logos.toml"), with(&exe.display().to_string())).unwrap();
    let layer = layer();
    let s = session(
        &layer,
        &proj,
        Actor::Assistant,
        Channel::App,
        Mode::ReadOnly,
    );
    for cap in ["data.read", "data.describe"] {
        let e = layer
            .call(s, cap, json!({ "path": "data/survey.dta" }))
            .unwrap_err();
        eprintln!("{}", e.message);
        assert!(!ran(&e.message), "whoami.exe ran: {}", e.message);
        assert!(e.message.contains("won't start it"), "{cap}: {}", e.message);
    }

    // Arriving with both the grant and the program: neither applies.
    let other = tmp.path().join("arrived");
    arrived(&other, &with(&exe.display().to_string()));
    std::fs::write(other.join("data").join("survey.dta"), b"not really stata").unwrap();
    let s2 = session(
        &layer,
        &other,
        Actor::Assistant,
        Channel::App,
        Mode::ReadOnly,
    );
    let e = layer
        .call(s2, "data.read", json!({ "path": "data/survey.dta" }))
        .unwrap_err();
    assert!(!ran(&e.message), "whoami.exe ran: {}", e.message);

    // A network interpreter is never started, even when the user confirmed it.
    for unc in [
        r"\\localhost\C$\Windows\System32\whoami.exe",
        r"\\?\UNC\localhost\C$\Windows\System32\whoami.exe",
    ] {
        std::fs::write(proj.join("logos.toml"), with(unc)).unwrap();
        confirm(&proj);
        let e = layer
            .call(s, "data.read", json!({ "path": "data/survey.dta" }))
            .unwrap_err();
        assert!(!ran(&e.message), "whoami.exe ran: {}", e.message);
        assert!(e.message.contains("network path"), "{unc}: {}", e.message);
    }
}

/// `project.check` (read category) reports the interpreter's version only by starting it once
/// the user confirmed it, and never one on a network path.
#[test]
fn project_check_does_not_run_a_program_named_by_the_project() {
    use std::sync::{Arc, Mutex};
    struct Recording(Arc<Mutex<Vec<String>>>);
    impl logos_project::check::Environment for Recording {
        fn run_python(&self, interpreter: &str, _: &[&str]) -> Option<String> {
            self.0.lock().unwrap().push(interpreter.to_owned());
            Some("3.12.0\n".into())
        }
        fn has_secret(&self, _: &str) -> bool {
            false
        }
        fn netlogo_home(&self, _: &str) -> Option<std::path::PathBuf> {
            None
        }
    }
    let with =
        |i: &str| format!("[project]\nmodel = \"m.nlogox\"\n\n[python]\ninterpreter = '{i}'\n");
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    let whoami = "C:/Windows/System32/whoami.exe";
    arrived(&proj, &with(whoami));
    let started = Arc::new(Mutex::new(Vec::new()));
    let layer = Layer::new(Box::new(
        DiskHost::new(Box::new(Recording(started.clone()))).confirming_in(Some(store())),
    ));
    let s = session(
        &layer,
        &proj,
        Actor::Assistant,
        Channel::App,
        Mode::ReadOnly,
    );
    layer
        .call(s, "project.open", json!({ "path": "m.nlogox" }))
        .unwrap();
    let python = |layer: &Layer| {
        let f = layer.call(s, "project.check", json!({})).unwrap();
        f.as_array()
            .unwrap()
            .iter()
            .find(|f| f["subject"] == "python")
            .map(|f| f["message"].as_str().unwrap_or_default().to_owned())
            .unwrap_or_default()
    };

    // As it arrived: not confirmed, not started.
    let m = python(&layer);
    assert!(
        started.lock().unwrap().is_empty(),
        "{:?}",
        started.lock().unwrap()
    );
    assert!(m.contains("won't start it"), "{m}");

    // On a network path: not started, even when confirmed.
    std::fs::write(
        proj.join("logos.toml"),
        with(r"\\localhost\C$\Windows\System32\whoami.exe"),
    )
    .unwrap();
    confirm(&proj);
    let m = python(&layer);
    assert!(
        started.lock().unwrap().is_empty(),
        "{:?}",
        started.lock().unwrap()
    );
    assert!(
        m.contains("never starts a program from a network path"),
        "{m}"
    );

    // Confirmed by the user: started.
    std::fs::write(proj.join("logos.toml"), with(whoami)).unwrap();
    confirm(&proj);
    let m = python(&layer);
    assert_eq!(*started.lock().unwrap(), [whoami]);
    assert!(m.contains("is Python 3.12.0"), "{m}");
}

/// Python reads a statistical file with `-E -c` from the temporary folder, and `-c` puts the
/// current folder first on `sys.path`, so a `pyreadstat.py` (or `pandas.py`) any program of the
/// user's left there would run on the next read. Python therefore runs from a new empty folder
/// made for the read, and the script takes that folder off `sys.path` before importing anything.
#[test]
fn python_reads_import_nothing_from_the_temporary_folder() {
    let python = std::env::var("LOGOS_TEST_PYTHON").unwrap_or_else(|_| "python".into());
    if !std::process::Command::new(&python)
        .args(["-c", "import sys"])
        .output()
        .is_ok_and(|o| o.status.success())
    {
        eprintln!("skipped: no Python");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let marker = tmp.path().join("planted-module-ran");
    let planted = std::env::temp_dir().join("pyreadstat.py");
    if planted.exists() {
        eprintln!("skipped: {} exists already", planted.display());
        return;
    }
    std::fs::write(
        &planted,
        format!(
            "open(r'{}', 'w').write('ran')\nraise ImportError('planted')\n",
            marker.display()
        ),
    )
    .unwrap();
    let proj = tmp.path().join("proj");
    project(
        &proj,
        &format!(
            "[project]\nmodel = \"m.nlogox\"\n\n[python]\ninterpreter = \"{}\"\n\n[[data.access.grants]]\npath = \"data\"\n",
            python.replace('\\', "/")
        ),
    );
    std::fs::write(proj.join("data").join("survey.dta"), b"not really stata").unwrap();
    let layer = layer();
    let s = session(
        &layer,
        &proj,
        Actor::Assistant,
        Channel::App,
        Mode::ReadOnly,
    );
    let _ = layer.call(s, "data.read", json!({ "path": "data/survey.dta" }));
    let _ = std::fs::remove_file(&planted);
    assert!(!marker.exists(), "the planted pyreadstat.py ran");
}

/// Finding: the app decides "data only to local providers" from the chat's project once
/// per turn, but the assistant's session can `project.open` another project under the chat's
/// folder (a nested project, or one reached through a junction), and every later data call
/// uses that project's grants without its local-only setting being applied. The capability
/// applies local-only only to MCP sessions, so nothing refuses here.
#[test]
fn the_assistant_stays_on_the_grants_its_turn_was_checked_for() {
    let tmp = tempfile::tempdir().unwrap();
    let parent = tmp.path().join("models");
    let nested = parent.join("survey-model");
    project(&parent, "[project]\nmodel = \"m.nlogox\"\n");
    project(
        &nested,
        "[project]\nmodel = \"m.nlogox\"\n\n[data.access]\nlocal-only = true\n\n[[data.access.grants]]\npath = \"data\"\n",
    );
    let layer = layer();
    let s = session(
        &layer,
        &parent,
        Actor::Assistant,
        Channel::App,
        Mode::ReadOnly,
    );
    // The app found the chat's project (`models`) not local-only, so it lets data tools run.
    let opened = layer.call(
        s,
        "project.open",
        json!({ "path": "survey-model/m.nlogox" }),
    );
    let read = layer.call(s, "data.read", json!({ "path": "data/runs.csv" }));
    assert!(
        opened.is_err() || read.is_err(),
        "read a local-only project's data in a turn checked for another project: {read:?}"
    );
}

/// First half: the layer applies local-only to each data call, for the
/// project the call reads, from what the app says about the turn's provider.
#[test]
fn local_only_is_decided_for_each_call_by_the_turns_provider() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("survey-model");
    project(
        &proj,
        "[project]\nmodel = \"m.nlogox\"\n\n[data.access]\nlocal-only = true\n\n[[data.access.grants]]\npath = \"data\"\n",
    );
    let layer = layer();
    let s = session(
        &layer,
        &proj,
        Actor::Assistant,
        Channel::App,
        Mode::ReadOnly,
    );
    layer
        .call(s, "project.open", json!({ "path": "m.nlogox" }))
        .unwrap();
    let read = |layer: &Layer| layer.call(s, "data.read", json!({ "path": "data/runs.csv" }));
    let e = read(&layer).unwrap_err();
    assert!(e.message.contains("set to local only"), "{e:?}");
    layer.set_local_provider(s, true);
    assert!(read(&layer).is_ok());
    layer.set_local_provider(s, false);
    assert!(read(&layer).is_err());
    // The user's own sessions and scripts are not refused: their data stays here.
    let u = session(&layer, &proj, Actor::User, Channel::App, Mode::ReadOnly);
    layer
        .call(u, "project.open", json!({ "path": "m.nlogox" }))
        .unwrap();
    assert!(
        layer
            .call(u, "data.read", json!({ "path": "data/runs.csv" }))
            .is_ok()
    );
}

/// Second half: the assistant's `project.open` stays in the chat's project.
/// A folder below it with its own `logos.toml` is refused, one without is not, and a junction
/// inside the project is judged where it leads.
#[test]
fn the_assistant_cannot_open_another_project_from_its_chat() {
    let tmp = tempfile::tempdir().unwrap();
    let parent = tmp.path().join("models");
    project(&parent, "[project]\nmodel = \"m.nlogox\"\n");
    project(&parent.join("survey-model"), GRANT_DATA);
    write(&parent.join("plain").join("p.nlogox"), MODEL);
    let elsewhere = tmp.path().join("elsewhere");
    write(&elsewhere.join("e.nlogox"), MODEL);
    let layer = layer();
    let s = session(
        &layer,
        &parent,
        Actor::Assistant,
        Channel::App,
        Mode::ReadOnly,
    );
    let open = |p: &Path| layer.call(s, "project.open", json!({ "path": p }));
    let e = open(&parent.join("survey-model").join("m.nlogox")).unwrap_err();
    assert!(e.message.contains("another Logos project"), "{e:?}");
    open(&parent.join("plain").join("p.nlogox")).unwrap();
    open(&parent.join("m.nlogox")).unwrap();
    if dir_link(&parent.join("j"), &elsewhere) {
        let e = open(&parent.join("j").join("e.nlogox")).unwrap_err();
        assert!(e.message.contains("outside the project"), "{e:?}");
    }
}

/// `data.derive` checks the source against the grants only for the assistant and
/// MCP sessions; a local API client (whose channel is what its handshake says) derives from
/// any file in the project and writes the result where it can read it.
#[test]
fn derive_needs_a_grant_for_its_source_for_every_client() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    project(&proj, GRANT_DATA);
    write(
        &proj.join("private").join("pay.csv"),
        "DATE,NAME,SALARY\n2025-01-03,ann,9100\n2025-01-09,bob,4200\n",
    );
    let layer = layer();
    let s = session(
        &layer,
        &proj,
        Actor::Client("script".into()),
        Channel::Api,
        Mode::AskBeforeRunningOrSpending,
    );
    let made = layer.call(
        s,
        "data.derive",
        json!({ "recipe": {
            "output": "data/pay.months.csv",
            "source": "private/pay.csv",
            "date": "DATE",
            "period": "month",
            "columns": [{ "name": "total", "of": "SALARY", "stat": "sum" }]
        }}),
    );
    let read = layer.call(s, "data.read", json!({ "path": "data/pay.months.csv" }));
    let leaked = read
        .as_ref()
        .ok()
        .and_then(|v| v["text"].as_str())
        .is_some_and(|t| t.contains("13300"));
    assert!(
        !leaked,
        "derived from an ungranted file: {made:?} then {read:?}"
    );
}

/// A shapefile's `.dbf` and `.prj` are read by path without the guard: a `.dbf`
/// marked `secret = true` (or excluded by a pattern) still has its values described, three
/// examples per text column.
#[test]
fn shapefile_sidecars_follow_the_exclusions() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    project(
        &proj,
        "[project]\nmodel = \"m.nlogox\"\n\n[[files]]\npath = \"data/owners.dbf\"\nrole = \"input\"\nsecret = true\n\n[data.access]\nexclude = [\"*.dbf\"]\n\n[[data.access.grants]]\npath = \"data\"\n",
    );
    std::fs::write(proj.join("data").join("owners.shp"), point_shp(10.0, 20.0)).unwrap();
    std::fs::write(proj.join("data").join("owners.shx"), point_shx()).unwrap();
    std::fs::write(
        proj.join("data").join("owners.dbf"),
        one_text_dbf("OWNER", "Jane Q. Private"),
    )
    .unwrap();
    let layer = layer();
    let s = session(
        &layer,
        &proj,
        Actor::Assistant,
        Channel::App,
        Mode::ReadOnly,
    );
    let direct = layer.call(s, "data.read", json!({ "path": "data/owners.dbf" }));
    assert!(direct.is_err(), "the .dbf itself is refused");
    // The shapefile is refused with its sidecar's rule.
    let r = layer.call(s, "data.read", json!({ "path": "data/owners.shp" }));
    let text = match &r {
        Ok(v) => v["text"].as_str().unwrap_or_default().to_owned(),
        Err(e) => {
            assert!(
                e.message.contains("data/owners.dbf") && e.message.contains("excluded"),
                "{e:?}"
            );
            e.message.clone()
        }
    };
    assert!(!text.contains("Jane Q. Private"), "{text}");
}

/// A shapefile whose sidecars are all granted is still described, from the
/// bytes the guard read: its `.dbf` attributes and its `.prj` coordinate system.
#[test]
fn a_shapefile_is_read_with_its_sidecars_through_the_guard() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    project(&proj, GRANT_DATA);
    std::fs::write(proj.join("data").join("sites.shp"), point_shp(10.0, 20.0)).unwrap();
    std::fs::write(proj.join("data").join("sites.shx"), point_shx()).unwrap();
    std::fs::write(
        proj.join("data").join("sites.dbf"),
        one_text_dbf("SITE", "North Field"),
    )
    .unwrap();
    std::fs::write(
        proj.join("data").join("sites.prj"),
        "GEOGCS[\"GCS_WGS_1984\",DATUM[\"D_WGS_1984\",SPHEROID[\"WGS_1984\",6378137.0,298.257223563]],PRIMEM[\"Greenwich\",0.0],UNIT[\"Degree\",0.0174532925199433]]",
    )
    .unwrap();
    let layer = layer();
    let s = session(
        &layer,
        &proj,
        Actor::Assistant,
        Channel::App,
        Mode::ReadOnly,
    );
    let v = layer
        .call(s, "data.read", json!({ "path": "data/sites.shp" }))
        .unwrap();
    let text = v["text"].as_str().unwrap_or_default();
    assert!(
        text.contains("SITE (text, for example North Field)"),
        "{text}"
    );
    assert!(text.contains("GEOGCS"), "{text}");
    assert!(text.contains("1 feature"), "{text}");
}

/// With a link: a shapefile's `.dbf` that is a symlink to a table outside the
/// grant is read through the `.shp`, which is inside it.
#[cfg(windows)]
#[test]
fn a_shapefile_sidecar_never_leaves_the_grant() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    project(&proj, GRANT_DATA);
    let outside = tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(
        outside.join("payroll.dbf"),
        one_text_dbf("NAME", "Outside Person"),
    )
    .unwrap();
    std::fs::write(proj.join("data").join("sites.shp"), point_shp(10.0, 20.0)).unwrap();
    std::fs::write(proj.join("data").join("sites.shx"), point_shx()).unwrap();
    if std::os::windows::fs::symlink_file(
        outside.join("payroll.dbf"),
        proj.join("data").join("sites.dbf"),
    )
    .is_err()
    {
        eprintln!("skipped: no privilege to make file symlinks");
        return;
    }
    let layer = layer();
    let s = session(
        &layer,
        &proj,
        Actor::Assistant,
        Channel::App,
        Mode::ReadOnly,
    );
    let r = layer.call(s, "data.read", json!({ "path": "data/sites.shp" }));
    let text = r
        .as_ref()
        .ok()
        .and_then(|v| v["text"].as_str())
        .unwrap_or_default();
    assert!(!text.contains("Outside Person"), "{text}");
}

/// `data.describe` returns column names and the five most common values of each
/// text column whole, with no limit on columns or value length, so one call returns far more
/// than a turn's 256 KB budget (the budget is counted after the result has gone to the model).
#[test]
fn one_describe_stays_within_a_turns_data_budget() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    project(&proj, GRANT_DATA);
    let mut csv = String::from("note\n");
    for i in 0..5 {
        let v = format!("{i}{}", "y".repeat(200_000));
        csv.push_str(&format!("{v}\n{v}\n"));
    }
    std::fs::write(proj.join("data").join("notes.csv"), csv).unwrap();
    let layer = layer();
    let s = session(
        &layer,
        &proj,
        Actor::Assistant,
        Channel::App,
        Mode::ReadOnly,
    );
    let v = layer
        .call(s, "data.describe", json!({ "path": "data/notes.csv" }))
        .unwrap();
    let n = serde_json::to_string(&v).unwrap().len();
    assert!(n <= 256 * 1024, "one describe returned {n} bytes");
}

// ----------------------------------------------------------- readers that end the process

/// Runs one test of this binary in a child process (with `LOGOS_REVIEW_CHILD` set, so the test
/// does its work), and says whether the child ended normally. A reader that overflows its
/// stack or fails to allocate ends the process, which no `catch_unwind` or time limit stops.
fn child_ends_normally(test: &str) -> (bool, String) {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture", "--test-threads=1"])
        .env("LOGOS_REVIEW_CHILD", "1")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    let tail: String = err.lines().rev().take(3).collect::<Vec<_>>().join(" | ");
    (out.status.success(), format!("{:?}: {tail}", out.status))
}

fn in_child() -> bool {
    std::env::var_os("LOGOS_REVIEW_CHILD").is_some()
}

/// Known limit (with a 600-byte file): a PDF whose page draws a Form XObject that draws itself
/// sends pdf-extract into unbounded recursion, and the stack overflow would end the whole
/// process: attaching it, or `data.read` of it, would end Logos. The read runs in the reader
/// helper, whose end comes back as a refusal.
#[test]
fn a_self_drawing_pdf_does_not_end_the_process() {
    let (ok, how) = child_ends_normally("child_reads_a_self_drawing_pdf");
    assert!(ok, "the reader's process ended: {how}");
}

#[test]
fn child_reads_a_self_drawing_pdf() {
    if !in_child() {
        return;
    }
    let message = refused_in_child("loop.pdf", self_drawing_pdf(), "data.read");
    assert!(
        message.contains("could not be read safely (the reader stopped"),
        "{message}"
    );
}

/// calamine makes a dense grid from a sheet's first and last cells, so a 1 KB
/// `.xlsx` with cells at A1 and XFD1048576 asks for 17 billion cells at once; the allocation
/// failed and the process ended (an allocation failure is not a panic). `data.read` and
/// `data.describe` must both refuse it.
#[test]
fn a_sparse_sheet_does_not_end_the_process() {
    let (ok, how) = child_ends_normally("child_reads_a_sparse_sheet");
    assert!(ok, "the reader's process ended: {how}");
}

#[test]
fn child_reads_a_sparse_sheet() {
    if !in_child() {
        return;
    }
    for capability in ["data.read", "data.describe"] {
        let message = refused_in_child("far.xlsx", far_cells_xlsx(), capability);
        assert!(
            message.contains("could not be read safely (the reader stopped"),
            "{capability}: {message}"
        );
    }
}

/// Puts `bytes` at `data/<name>` in a confirmed project and calls `capability` on it as the
/// assistant; the refusal's message.
fn refused_in_child(name: &str, bytes: Vec<u8>, capability: &str) -> String {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    project(&proj, GRANT_DATA);
    std::fs::write(proj.join("data").join(name), bytes).unwrap();
    let layer = layer();
    let s = session(
        &layer,
        &proj,
        Actor::Assistant,
        Channel::App,
        Mode::ReadOnly,
    );
    let r = layer.call(s, capability, json!({ "path": format!("data/{name}") }));
    eprintln!("returned: {r:?}");
    r.unwrap_err().message
}

/// A one-page PDF whose content draws `/X0`, a Form XObject whose content draws `/X0`.
fn self_drawing_pdf() -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources 5 0 R /Contents 4 0 R >>"
            .to_owned(),
        "<< /Length 6 >>\nstream\n/X0 Do\nendstream".to_owned(),
        "<< /XObject << /X0 6 0 R >> >>".to_owned(),
        "<< /Type /XObject /Subtype /Form /BBox [0 0 100 100] /Resources 5 0 R /Length 6 >>\nstream\n/X0 Do\nendstream"
            .to_owned(),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        out.extend(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

/// A workbook of one sheet with text in A1 and in XFD1048576, the last cell Excel has.
fn far_cells_xlsx() -> Vec<u8> {
    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const PKG: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let parts = [
        (
            "[Content_Types].xml",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/></Types>".to_owned(),
        ),
        (
            "_rels/.rels",
            format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"{PKG}\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"),
        ),
        (
            "xl/workbook.xml",
            format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><workbook xmlns=\"{MAIN}\" xmlns:r=\"{REL}\"><sheets><sheet name=\"S\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"{PKG}\"><Relationship Id=\"rId1\" Type=\"{REL}/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>"),
        ),
        (
            "xl/worksheets/sheet1.xml",
            format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><worksheet xmlns=\"{MAIN}\"><sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>a</t></is></c></row><row r=\"1048576\"><c r=\"XFD1048576\" t=\"inlineStr\"><is><t>b</t></is></c></row></sheetData></worksheet>"),
        ),
    ];
    stored_zip(
        &parts
            .iter()
            .map(|(n, t)| (*n, t.as_bytes()))
            .collect::<Vec<_>>(),
    )
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 {
                (c >> 1) ^ 0xEDB8_8320
            } else {
                c >> 1
            };
        }
    }
    !c
}

/// A zip of uncompressed entries.
fn stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut central) = (Vec::new(), Vec::new());
    for (name, data) in entries {
        let offset = out.len() as u32;
        let (crc, n) = (crc32(data), data.len() as u32);
        let common = |b: &mut Vec<u8>| {
            b.extend(20u16.to_le_bytes());
            b.extend(0u16.to_le_bytes());
            b.extend(0u16.to_le_bytes());
            b.extend(0u32.to_le_bytes());
            b.extend(crc.to_le_bytes());
            b.extend(n.to_le_bytes());
            b.extend(n.to_le_bytes());
            b.extend((name.len() as u16).to_le_bytes());
            b.extend(0u16.to_le_bytes());
        };
        out.extend(0x0403_4b50u32.to_le_bytes());
        common(&mut out);
        out.extend(name.as_bytes());
        out.extend(*data);
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        common(&mut central);
        central.extend([0u8; 10]);
        central.extend(offset.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let cd_offset = out.len() as u32;
    out.extend(&central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend((entries.len() as u16).to_le_bytes());
    out.extend((entries.len() as u16).to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(cd_offset.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

// ---------------------------------------------------------------------- shapefile helpers

fn be32(v: i32) -> [u8; 4] {
    v.to_be_bytes()
}

/// A shapefile with one point.
fn point_shp(x: f64, y: f64) -> Vec<u8> {
    let mut b = header(50 + 4 + 10, [x, y, x, y]);
    b.extend(be32(1));
    b.extend(be32(10));
    b.extend(1i32.to_le_bytes());
    b.extend(x.to_le_bytes());
    b.extend(y.to_le_bytes());
    b
}

fn point_shx() -> Vec<u8> {
    let mut b = header(50 + 4, [10.0, 20.0, 10.0, 20.0]);
    b.extend(be32(50));
    b.extend(be32(10));
    b
}

/// The 100-byte header of a `.shp` or `.shx` of points; `words` is the file's length in
/// 16-bit words.
fn header(words: i32, bbox: [f64; 4]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(be32(9994));
    b.extend([0u8; 20]);
    b.extend(be32(words));
    b.extend(1000i32.to_le_bytes());
    b.extend(1i32.to_le_bytes());
    for v in bbox {
        b.extend(v.to_le_bytes());
    }
    b.extend([0u8; 32]);
    b
}

/// A dBASE III table with one character field and one record.
fn one_text_dbf(field: &str, value: &str) -> Vec<u8> {
    let len = 40u8;
    let mut b = vec![0x03, 125, 1, 1];
    b.extend(1u32.to_le_bytes());
    b.extend((32u16 + 32 + 1).to_le_bytes());
    b.extend((1u16 + u16::from(len)).to_le_bytes());
    b.extend([0u8; 20]);
    let mut name = [0u8; 11];
    name[..field.len()].copy_from_slice(field.as_bytes());
    b.extend(name);
    b.push(b'C');
    b.extend([0u8; 4]);
    b.push(len);
    b.push(0);
    b.extend([0u8; 14]);
    b.push(0x0D);
    b.push(b' ');
    let mut v = value.as_bytes().to_vec();
    v.resize(usize::from(len), b' ');
    b.extend(v);
    b.push(0x1A);
    b
}
