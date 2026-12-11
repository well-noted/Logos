//! Adversarial tests of the data path guard. Every way out of a grant must be refused with the
//! rule that refused it; reads inside a grant must work.
//!
//! Layout used by most tests:
//!
//! ```text
//! <tmp>/proj/              the project folder (holds logos.toml)
//! <tmp>/proj/data/         granted, without subfolders unless a test says so
//! <tmp>/proj/data/counts.csv
//! <tmp>/proj/data/deep/inner.csv
//! <tmp>/proj/notes.txt     in the project, not granted
//! <tmp>/outside/secret.txt outside the project
//! ```

use std::path::{Path, PathBuf};

use logos_project::access::{DataAccess, DataGrant};

use super::{Guard, Refusal};

struct Fixture {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    proj: PathBuf,
    outside: PathBuf,
}

fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_path_buf();
    let proj = root.join("proj");
    let outside = root.join("outside");
    std::fs::create_dir_all(proj.join("data").join("deep")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(proj.join("data").join("counts.csv"), "site,n\na,1\n").unwrap();
    std::fs::write(proj.join("data").join("deep").join("inner.csv"), "x\n1\n").unwrap();
    std::fs::write(proj.join("notes.txt"), "not granted").unwrap();
    std::fs::write(outside.join("secret.txt"), "outside").unwrap();
    Fixture {
        _tmp: tmp,
        root,
        proj,
        outside,
    }
}

fn grant(path: &str, subfolders: bool) -> DataAccess {
    DataAccess {
        grants: vec![DataGrant {
            path: path.into(),
            subfolders,
        }],
        ..DataAccess::default()
    }
}

fn guard(f: &Fixture, access: &DataAccess) -> Guard {
    Guard::new(&f.proj, access, &[], 1 << 20)
}

fn refused(g: &Guard, path: &str) -> Refusal {
    match g.check(path) {
        Ok(a) => panic!("{path} was allowed as {}", a.path.display()),
        Err(r) => r,
    }
}

fn allowed(g: &Guard, path: &str) -> PathBuf {
    match g.check(path) {
        Ok(a) => a.path,
        Err(r) => panic!("{path} was refused: {}", r.message),
    }
}

/// Makes a directory junction (Windows; no privilege needed) or a symlink elsewhere.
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

/// Makes a file symlink; on Windows this needs Developer Mode or the privilege, so a test that
/// needs one says it was skipped when it can't.
fn file_link(link: &Path, target: &Path) -> bool {
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link).is_ok()
    }
    #[cfg(not(windows))]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
}

// ------------------------------------------------------------------------------- inside

#[test]
fn files_in_a_grant_are_allowed_relative_or_absolute() {
    let f = fixture();
    let g = guard(&f, &grant("data", false));
    let p = allowed(&g, "data/counts.csv");
    assert!(p.ends_with("counts.csv"));
    let abs = f.proj.join("data").join("counts.csv");
    assert_eq!(allowed(&g, abs.to_str().unwrap()), p);
    #[cfg(windows)]
    assert_eq!(allowed(&g, "data\\counts.csv"), p);
}

#[test]
fn subfolders_count_only_when_the_grant_says() {
    let f = fixture();
    let r = refused(&guard(&f, &grant("data", false)), "data/deep/inner.csv");
    assert_eq!(r.rule, "subfolder");
    assert!(r.message.contains("subfolders"), "{}", r.message);
    allowed(&guard(&f, &grant("data", true)), "data/deep/inner.csv");
}

#[test]
fn a_file_grant_allows_that_file_only() {
    let f = fixture();
    let g = guard(&f, &grant("data/counts.csv", false));
    allowed(&g, "data/counts.csv");
    assert_eq!(refused(&g, "data/deep/inner.csv").rule, "outside");
}

#[test]
fn an_absolute_grant_outside_the_project_works() {
    let f = fixture();
    let g = guard(&f, &grant(f.outside.to_str().unwrap(), false));
    allowed(&g, f.outside.join("secret.txt").to_str().unwrap());
}

#[test]
fn no_grants_refuses_everything_and_says_how_to_grant() {
    let f = fixture();
    let g = guard(&f, &DataAccess::default());
    let r = refused(&g, "data/counts.csv");
    assert_eq!(r.rule, "outside");
    assert!(
        r.message.contains("no data locations are granted"),
        "{}",
        r.message
    );
}

// ------------------------------------------------------------------------------- escapes

#[test]
fn dot_dot_is_refused_even_when_it_stays_inside() {
    let f = fixture();
    let g = guard(&f, &grant("data", true));
    assert_eq!(refused(&g, "data/../notes.txt").rule, "path");
    assert_eq!(refused(&g, "data/deep/../counts.csv").rule, "path");
    assert_eq!(refused(&g, "../outside/secret.txt").rule, "path");
    assert_eq!(refused(&g, "data/..").rule, "path");
}

#[test]
fn outside_every_grant_names_the_grant_that_would_allow_it() {
    let f = fixture();
    let g = guard(&f, &grant("data", false));
    let r = refused(&g, "notes.txt");
    assert_eq!(r.rule, "outside");
    assert!(r.message.contains("notes.txt"), "{}", r.message);
    assert!(r.message.contains("grant"), "{}", r.message);
    assert!(r.message.contains("proj"), "{}", r.message);
    let r = refused(&g, f.outside.join("secret.txt").to_str().unwrap());
    assert_eq!(r.rule, "outside");
    assert!(r.message.contains("outside"), "{}", r.message);
}

#[test]
fn a_junction_or_symlinked_folder_leaving_the_grant_is_refused() {
    let f = fixture();
    let link = f.proj.join("data").join("escape");
    if !dir_link(&link, &f.outside) {
        eprintln!("skipped: could not make a directory link");
        return;
    }
    let g = guard(&f, &grant("data", true));
    let r = refused(&g, "data/escape/secret.txt");
    assert_eq!(r.rule, "outside", "{}", r.message);
}

#[test]
fn a_granted_link_to_a_folder_is_the_folder_it_points_to() {
    let f = fixture();
    let link = f.proj.join("shared");
    if !dir_link(&link, &f.outside) {
        eprintln!("skipped: could not make a directory link");
        return;
    }
    // The user granted the link: reading through it is reading the folder it points to.
    let g = guard(&f, &grant("shared", false));
    allowed(&g, "shared/secret.txt");
}

#[test]
fn a_symlinked_file_leaving_the_grant_is_refused() {
    let f = fixture();
    let link = f.proj.join("data").join("looks-local.txt");
    if !file_link(&link, &f.outside.join("secret.txt")) {
        eprintln!("skipped: no privilege to make file symlinks");
        return;
    }
    let g = guard(&f, &grant("data", false));
    assert_eq!(refused(&g, "data/looks-local.txt").rule, "outside");
}

#[test]
fn unc_and_device_paths_are_refused() {
    let f = fixture();
    let g = guard(&f, &grant("data", true));
    for p in [
        r"\\server\share\data\counts.csv",
        r"\\?\C:\Windows\win.ini",
        r"\\.\C:\Windows\win.ini",
        r"\\.\PhysicalDrive0",
        r"\\?\UNC\server\share\x",
        "//?/c:/windows/win.ini",
        "//./pipe/x",
        "//server/share/x",
    ] {
        assert_eq!(refused(&g, p).rule, "path", "{p}");
    }
}

#[test]
fn windows_device_names_are_refused_in_any_component() {
    let f = fixture();
    let g = guard(&f, &grant("data", true));
    for p in [
        "CON",
        "data/NUL",
        "data/nul.txt",
        "data/COM1",
        "data/lpt1.csv",
        "data/AUX.json",
        "data/PRN",
        "data/con .txt",
        "data/CONIN$",
        "data/CONOUT$",
        "data/COM\u{b9}",
    ] {
        assert_eq!(refused(&g, p).rule, "path", "{p}");
    }
}

#[test]
fn alternate_data_streams_are_refused() {
    let f = fixture();
    let g = guard(&f, &grant("data", true));
    assert_eq!(refused(&g, "data/counts.csv:hidden").rule, "path");
    assert_eq!(refused(&g, "data/counts.csv::$DATA").rule, "path");
    assert_eq!(refused(&g, "data:stream/counts.csv").rule, "path");
    // A drive letter is not a stream.
    let abs = f.proj.join("data").join("counts.csv");
    allowed(&g, abs.to_str().unwrap());
}

#[test]
fn trailing_dots_and_spaces_are_refused() {
    let f = fixture();
    let g = guard(&f, &grant("data", true));
    assert_eq!(refused(&g, "data/counts.csv.").rule, "path");
    assert_eq!(refused(&g, "data/counts.csv ").rule, "path");
    assert_eq!(refused(&g, "data./counts.csv").rule, "path");
}

#[test]
fn nul_bytes_and_empty_paths_are_refused() {
    let f = fixture();
    let g = guard(&f, &grant("data", true));
    assert_eq!(refused(&g, "data/counts.csv\0.txt").rule, "path");
    assert_eq!(refused(&g, "").rule, "path");
}

#[test]
fn case_differences_reach_the_same_file_on_windows() {
    let f = fixture();
    let g = guard(&f, &grant("data", false));
    if cfg!(windows) {
        assert_eq!(
            allowed(&g, "DATA/Counts.CSV"),
            allowed(&g, "data/counts.csv")
        );
    }
    // Excluded names are matched without regard to case.
    std::fs::write(f.proj.join("data").join(".ENV"), "KEY=1").unwrap();
    assert_eq!(refused(&g, "data/.ENV").rule, "excluded");
}

/// An 8.3 short name must not get around an exclusion or a grant: the guard works on the
/// long name the file system resolves.
#[cfg(windows)]
#[test]
fn short_names_resolve_before_checking() {
    let f = fixture();
    std::fs::write(f.proj.join("data").join(".env.production"), "KEY=1").unwrap();
    std::fs::create_dir_all(f.root.join("outside-long-folder-name")).unwrap();
    std::fs::write(f.root.join("outside-long-folder-name").join("x.txt"), "x").unwrap();
    // Passed raw: `.arg` escapes the inner quotes as `\"`, which `cmd` doesn't read, and the
    // lookup would then wrongly report that the volume makes no short names.
    let short = |p: &Path| -> Option<String> {
        use std::os::windows::process::CommandExt;
        let o = std::process::Command::new("cmd")
            .raw_arg(format!("/C for %I in (\"{}\") do @echo %~sI", p.display()))
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&o.stdout).trim().to_owned();
        (!s.is_empty() && s.contains('~')).then_some(s)
    };
    let Some(env_short) = short(&f.proj.join("data").join(".env.production")) else {
        eprintln!("skipped: this volume makes no 8.3 short names");
        return;
    };
    let g = guard(&f, &grant("data", false));
    assert_eq!(refused(&g, &env_short).rule, "excluded");
    if let Some(out_short) = short(&f.root.join("outside-long-folder-name").join("x.txt")) {
        assert_eq!(refused(&g, &out_short).rule, "outside");
    }
}

// ------------------------------------------------------------------------------- exclusions

#[test]
fn default_exclusions_apply_inside_a_grant() {
    let f = fixture();
    let d = f.proj.join("data");
    std::fs::create_dir_all(d.join(".git")).unwrap();
    std::fs::write(d.join(".git").join("config"), "[core]").unwrap();
    std::fs::write(d.join("secrets.toml"), "k = 1").unwrap();
    std::fs::write(d.join("Secrets-backup.json"), "{}").unwrap();
    std::fs::write(d.join("server.key"), "-----").unwrap();
    std::fs::write(d.join(".env"), "K=1").unwrap();
    std::fs::write(d.join(".env.local"), "K=1").unwrap();
    let g = guard(&f, &grant("data", true));
    for p in [
        "data/.git/config",
        "data/secrets.toml",
        "data/Secrets-backup.json",
        "data/server.key",
        "data/.env",
        "data/.env.local",
    ] {
        let r = refused(&g, p);
        assert_eq!(r.rule, "excluded", "{p}");
        assert!(r.message.contains("excluded"), "{}", r.message);
    }
}

#[test]
fn files_marked_secret_and_user_patterns_are_excluded() {
    let f = fixture();
    std::fs::write(f.proj.join("data").join("people.csv"), "name\n").unwrap();
    std::fs::write(f.proj.join("data").join("old.bak"), "x").unwrap();
    std::fs::create_dir_all(f.proj.join("data").join("raw")).unwrap();
    std::fs::write(f.proj.join("data").join("raw").join("a.csv"), "x").unwrap();
    let mut access = grant("data", true);
    access.exclude = vec!["*.bak".into(), "raw/*".into()];
    let g = Guard::new(&f.proj, &access, &["data/people.csv".into()], 1 << 20);
    let r = refused(&g, "data/people.csv");
    assert_eq!(r.rule, "excluded");
    assert!(r.message.contains("secret"), "{}", r.message);
    assert_eq!(refused(&g, "data/old.bak").rule, "excluded");
    assert_eq!(refused(&g, "data/raw/a.csv").rule, "excluded");
    allowed(&g, "data/counts.csv");
}

/// A pattern that matches a folder excludes everything under it, at any depth, and the folder is
/// left out of listings; `**` is any depth.
#[test]
fn folder_patterns_cover_the_folder_and_double_star_is_any_depth() {
    let f = fixture();
    let d = f.proj.join("data");
    for p in [
        "raw/a.csv",
        "raw/2025/b.csv",
        "x/cache/c.csv",
        "x/y/cache/d.csv",
        "keep/e.csv",
    ] {
        let p = d.join(p);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "x\n1\n").unwrap();
    }
    for pattern in ["raw", "raw/", "raw/*", "data/raw", "**/raw/**"] {
        let mut access = grant("data", true);
        access.exclude = vec![pattern.into()];
        let g = guard(&f, &access);
        for p in ["data/raw/a.csv", "data/raw/2025/b.csv"] {
            assert_eq!(refused(&g, p).rule, "excluded", "{pattern} {p}");
        }
        allowed(&g, "data/keep/e.csv");
        let names: Vec<String> = g.list(100).entries.into_iter().map(|e| e.path).collect();
        assert!(
            !names.iter().any(|n| n.contains("/raw/")),
            "{pattern}: {names:?}"
        );
        assert!(names.contains(&"data/keep/e.csv".to_owned()), "{names:?}");
    }
    let mut access = grant("data", true);
    access.exclude = vec!["**/cache".into()];
    let g = guard(&f, &access);
    assert_eq!(refused(&g, "data/x/cache/c.csv").rule, "excluded");
    assert_eq!(refused(&g, "data/x/y/cache/d.csv").rule, "excluded");
    allowed(&g, "data/raw/2025/b.csv");
    // A name pattern still matches a file anywhere, and a folder of that name.
    let mut access = grant("data", true);
    access.exclude = vec!["b.csv".into(), "cache".into()];
    let g = guard(&f, &access);
    assert_eq!(refused(&g, "data/raw/2025/b.csv").rule, "excluded");
    assert_eq!(refused(&g, "data/x/y/cache/d.csv").rule, "excluded");
    allowed(&g, "data/raw/a.csv");
}

/// A hard link is the same file under another name, so a file with more than one name is
/// refused unless the project allows hard links.
#[test]
fn hard_links_are_refused_unless_the_project_allows_them() {
    let f = fixture();
    let link = f.proj.join("data").join("other-name.txt");
    std::fs::hard_link(f.outside.join("secret.txt"), &link).unwrap();
    let g = guard(&f, &grant("data", false));
    let a = g.check("data/other-name.txt").unwrap();
    let r = g.read(&a).unwrap_err();
    assert_eq!(r.rule, "hard-link", "{}", r.message);
    assert!(r.message.contains("allow-hard-links"), "{}", r.message);
    // A file with one name is read normally.
    assert_eq!(
        g.read(&g.check("data/counts.csv").unwrap()).unwrap(),
        b"site,n\na,1\n"
    );
    let mut access = grant("data", false);
    access.hard_links = true;
    let g = guard(&f, &access);
    assert_eq!(
        g.read(&g.check("data/other-name.txt").unwrap()).unwrap(),
        b"outside"
    );
}

/// A link in a grant that leads outside it is refused under the name asked for, never where
/// it leads, whether or not the file there exists.
#[test]
fn a_link_out_of_a_grant_is_refused_under_the_name_asked_for() {
    let f = fixture();
    if !dir_link(&f.proj.join("data").join("escape"), &f.outside) {
        eprintln!("skipped: could not make a directory link");
        return;
    }
    let g = guard(&f, &grant("data", true));
    let there = refused(&g, "data/escape/secret.txt");
    let not_there = refused(&g, "data/escape/nothing.txt");
    assert_eq!(there.rule, "outside", "{}", there.message);
    assert_eq!(not_there.rule, "outside", "{}", not_there.message);
    for r in [&there, &not_there] {
        assert!(r.message.contains("`data/escape/"), "{}", r.message);
        assert!(!r.message.contains("outside/"), "{}", r.message);
    }
}

#[test]
fn files_over_the_read_limit_are_refused_for_reading() {
    let f = fixture();
    std::fs::write(f.proj.join("data").join("big.csv"), vec![b'x'; 2000]).unwrap();
    let g = Guard::new(&f.proj, &grant("data", false), &[], 1000);
    let a = g
        .check("data/big.csv")
        .expect("a large file can be listed and checked");
    let r = g.read(&a).unwrap_err();
    assert_eq!(r.rule, "size");
}

#[test]
fn missing_files_say_so() {
    let f = fixture();
    let g = guard(&f, &grant("data", false));
    let r = refused(&g, "data/nope.csv");
    assert_eq!(r.rule, "missing");
}

// ------------------------------------------------------------------------------- at read time

#[test]
fn a_grant_is_checked_when_reading_not_only_when_listing() {
    let f = fixture();
    let g = guard(&f, &grant("data", false));
    let a = g.check("data/counts.csv").unwrap();
    // The grant is removed: a guard made now refuses what the old one allowed.
    let g2 = guard(&f, &DataAccess::default());
    assert_eq!(g2.read(&a).unwrap_err().rule, "outside");
    assert_eq!(g.read(&a).unwrap(), b"site,n\na,1\n");
}

#[test]
fn a_file_swapped_for_a_link_after_the_check_is_refused() {
    let f = fixture();
    let g = guard(&f, &grant("data", false));
    let a = g.check("data/counts.csv").unwrap();
    let path = f.proj.join("data").join("counts.csv");
    std::fs::remove_file(&path).unwrap();
    if !file_link(&path, &f.outside.join("secret.txt")) {
        eprintln!("skipped: no privilege to make file symlinks");
        return;
    }
    let r = g.read(&a).unwrap_err();
    assert_eq!(r.rule, "outside", "{}", r.message);
}

#[test]
fn a_folder_swapped_for_a_junction_after_the_check_is_refused() {
    let f = fixture();
    std::fs::write(f.outside.join("inner.csv"), "outside").unwrap();
    let g = guard(&f, &grant("data", true));
    let a = g.check("data/deep/inner.csv").unwrap();
    std::fs::remove_dir_all(f.proj.join("data").join("deep")).unwrap();
    if !dir_link(&f.proj.join("data").join("deep"), &f.outside) {
        eprintln!("skipped: could not make a directory link");
        return;
    }
    let r = g.read(&a).unwrap_err();
    assert_eq!(r.rule, "outside", "{}", r.message);
}

#[test]
fn listing_shows_what_can_be_read_and_never_leaves_a_grant() {
    let f = fixture();
    std::fs::write(f.proj.join("data").join(".env"), "K=1").unwrap();
    std::fs::write(f.proj.join("data").join("big.csv"), vec![b'x'; 2000]).unwrap();
    let link_made = dir_link(&f.proj.join("data").join("escape"), &f.outside);
    let g = Guard::new(&f.proj, &grant("data", true), &[], 1000);
    let list = g.list(1000);
    let names: Vec<&str> = list.entries.iter().map(|e| e.path.as_str()).collect();
    assert!(names.contains(&"data/counts.csv"), "{names:?}");
    assert!(names.contains(&"data/deep/inner.csv"), "{names:?}");
    assert!(!names.iter().any(|n| n.contains(".env")), "{names:?}");
    assert!(!names.iter().any(|n| n.contains("secret")), "{names:?}");
    if link_made {
        assert!(
            !names.iter().any(|n| n.starts_with("data/escape")),
            "{names:?}"
        );
    }
    let big = list
        .entries
        .iter()
        .find(|e| e.path == "data/big.csv")
        .unwrap();
    assert!(!big.readable);
    assert!(big.why.as_deref().unwrap_or("").contains("limit"));
    let counts = list
        .entries
        .iter()
        .find(|e| e.path == "data/counts.csv")
        .unwrap();
    assert!(counts.readable);
    assert_eq!(counts.kind.as_deref(), Some("table"));
    // Without subfolders, the deep file is not listed.
    let g = Guard::new(&f.proj, &grant("data", false), &[], 1000);
    let list = g.list(1000);
    assert!(!list.entries.iter().any(|e| e.path.contains("deep/")));
    let _ = f.root;
}
