use super::*;
use std::io::Cursor;

fn tiny(bytes: &[u8]) -> Installer {
    // A leaked name and hash are fine in a test.
    let sha: &'static str = Box::leak(hex(&Sha256::digest(bytes)).into_boxed_str());
    Installer {
        file_name: "NetLogo-test.msi",
        kind: Kind::WindowsMsi,
        size: bytes.len() as u64,
        sha256: sha,
    }
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("logos-nlget-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn each_system_gets_its_own_pinned_installer() {
    let w = installer_for("windows", "x86_64").unwrap();
    assert_eq!(w.file_name, "NetLogo-7.0.4-64.msi");
    assert_eq!(w.kind, Kind::WindowsMsi);
    assert_eq!(installer_for("windows", "aarch64"), Some(w));
    assert_eq!(
        installer_for("macos", "aarch64").unwrap().file_name,
        "NetLogo-7.0.4-aarch64.dmg"
    );
    assert_eq!(
        installer_for("macos", "x86_64").unwrap().file_name,
        "NetLogo-7.0.4-x86_64.dmg"
    );
    assert_eq!(
        installer_for("linux", "x86_64").unwrap().kind,
        Kind::LinuxTgz
    );
    // No NetLogo 7.0.4 Linux build for ARM, and no other systems.
    assert_eq!(installer_for("linux", "aarch64"), None);
    assert_eq!(installer_for("freebsd", "x86_64"), None);
}

#[test]
fn every_url_is_the_pinned_version_on_netlogos_server() {
    for i in &INSTALLERS {
        let url = i.url();
        assert!(
            url.starts_with("https://downloads.netlogo.org/7.0.4/NetLogo-7.0.4-"),
            "{url}"
        );
        assert!(i.file_name.contains(VERSION));
        assert_eq!(i.sha256.len(), 64);
        assert!(
            i.sha256
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        assert!(i.size > 100_000_000);
    }
    assert_eq!(VERSION, "7.0.4");
    assert!(BASE_URL.contains(VERSION));
}

#[test]
fn the_button_shows_until_the_pinned_version_is_found() {
    let install = |version: &str| Install {
        path: PathBuf::from(format!("/opt/NetLogo {version}")),
        version: version.into(),
        source: "default".into(),
    };
    assert!(needed(&[]));
    // A different version doesn't count: results must match 7.0.4.
    assert!(needed(&[install("6.4.0"), install("7.0.3")]));
    assert!(!needed(&[install("6.4.0"), install("7.0.4")]));
}

#[test]
fn after_an_install_the_same_lookup_finds_it_and_the_button_goes() {
    let root = temp("relookup");
    let parent = root.join("apps");
    std::fs::create_dir_all(&parent).unwrap();
    let found = |saved: Option<&Path>| engine::find_installs(saved);
    // The lookup reads the real default folders too; scope the claim to the saved folder.
    let home = parent.join("NetLogo 7.0.4");
    let has = |installs: &[Install]| installs.iter().any(|i| i.path == home);
    assert!(!has(&found(Some(&home))));
    std::fs::create_dir_all(home.join("app")).unwrap();
    std::fs::write(home.join("app").join("netlogo-7.0.4.jar"), "").unwrap();
    let installs = found(Some(&home));
    assert!(has(&installs));
    assert!(!needed(&installs));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn each_download_gets_a_fresh_private_folder_and_old_ones_are_cleaned() {
    let root = temp("private");
    let a = private_dir(&root).unwrap();
    let b = private_dir(&root).unwrap();
    assert_ne!(a, b);
    assert!(a.is_dir() && a.starts_with(&root));
    assert!(
        a.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("logos-netlogo-")
    );
    assert_ne!(
        a.file_name().unwrap().to_string_lossy(),
        "logos-netlogo-download"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(a.metadata().unwrap().permissions().mode() & 0o777, 0o700);
    }
    // A stale partial file, and a folder that isn't ours, beside them.
    std::fs::write(a.join("NetLogo-7.0.4-64.msi.part"), "x").unwrap();
    let other = root.join("someone-elses");
    std::fs::create_dir_all(&other).unwrap();
    // Nothing is older than a day: only `keep` goes.
    clean_old(
        &root,
        std::time::Duration::from_secs(86_400),
        Some(&a),
        None,
    );
    assert!(!a.exists() && b.exists() && other.exists());
    // A folder an installer runs from is kept, however old.
    clean_old(&root, std::time::Duration::ZERO, None, Some(&b));
    assert!(b.exists() && other.exists());
    // Everything else of ours is older than zero seconds.
    clean_old(&root, std::time::Duration::ZERO, None, None);
    assert!(!b.exists() && other.exists());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_response_must_be_200_and_the_pinned_length() {
    let i = &INSTALLERS[0];
    assert_eq!(check_response(200, Some(i.size), i), Ok(()));
    assert_eq!(check_response(200, None, i), Ok(()));
    for status in [201, 206, 301, 404, 500] {
        assert!(
            matches!(check_response(status, Some(i.size), i), Err(Failure::Network(e)) if e.contains(&status.to_string()))
        );
    }
    let err = check_response(200, Some(i.size + 1), i).unwrap_err();
    assert!(err.to_string().contains("not 377868813"), "{err}");
}

#[test]
fn plain_http_is_refused_before_any_connection() {
    let err = open_stream(
        "http://downloads.netlogo.org/7.0.4/NetLogo-7.0.4-64.msi",
        &INSTALLERS[0],
    )
    .err()
    .expect("refused");
    assert!(matches!(err, Failure::Network(_)), "{err:?}");
}

#[test]
fn a_whole_file_is_kept_with_progress() {
    let bytes: Vec<u8> = (0..700_000u32).map(|n| (n % 251) as u8).collect();
    let i = tiny(&bytes);
    let dir = temp("ok");
    let mut seen = Vec::new();
    let path = fetch_to(
        Cursor::new(bytes.clone()),
        &i,
        &dir,
        &AtomicBool::new(false),
        &mut |n| seen.push(n),
    )
    .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(*seen.last().unwrap(), bytes.len() as u64);
    assert!(seen.windows(2).all(|w| w[0] < w[1]));
    assert!(!dir.join("NetLogo-test.msi.part").exists());
    assert!(is_good_file(&path, &i));
    // A good copy already there is reused without any connection.
    let again = download(
        &i,
        "http://127.0.0.1:1/never",
        &dir,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert_eq!(again.unwrap(), path);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_truncated_download_is_refused_and_leaves_nothing() {
    let bytes = vec![7u8; 500_000];
    let i = tiny(&bytes);
    let dir = temp("short");
    let err = fetch_to(
        Cursor::new(bytes[..400_000].to_vec()),
        &i,
        &dir,
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap_err();
    assert_eq!(
        err,
        Failure::Truncated {
            got: 400_000,
            want: 500_000
        }
    );
    assert!(err.to_string().contains("Nothing was kept"));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn extra_bytes_and_a_wrong_hash_are_refused() {
    let bytes = vec![1u8; 300_000];
    let i = tiny(&bytes);
    let dir = temp("bad");
    let mut longer = bytes.clone();
    longer.push(0);
    let err = fetch_to(
        Cursor::new(longer),
        &i,
        &dir,
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap_err();
    assert_eq!(err, Failure::TooLarge { want: 300_000 });
    // Same size, one byte different.
    let mut altered = bytes.clone();
    altered[1000] ^= 1;
    let err = fetch_to(
        Cursor::new(altered),
        &i,
        &dir,
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap_err();
    assert_eq!(err, Failure::WrongHash);
    assert!(err.to_string().contains("nothing will be run"));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    // A damaged copy already in the folder isn't reused.
    let bad = dir.join("NetLogo-test.msi");
    std::fs::write(&bad, vec![1u8; 299_999]).unwrap();
    assert!(!is_good_file(&bad, &i));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn cancel_stops_between_pieces_and_removes_the_partial_file() {
    struct Endless;
    impl Read for Endless {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            buf.fill(0);
            Ok(buf.len())
        }
    }
    let i = Installer {
        size: 1 << 40,
        ..tiny(b"x")
    };
    let dir = temp("cancel");
    let cancel = AtomicBool::new(false);
    let mut pieces = 0;
    let err = fetch_to(Endless, &i, &dir, &cancel, &mut |_| {
        pieces += 1;
        if pieces == 3 {
            cancel.store(true, Ordering::Relaxed);
        }
    })
    .unwrap_err();
    assert_eq!(err, Failure::Cancelled);
    assert_eq!(pieces, 3);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_connection_that_breaks_or_never_opens_is_a_network_failure() {
    struct Breaks(bool);
    impl Read for Breaks {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.0 {
                return Err(std::io::Error::other("connection reset"));
            }
            self.0 = true;
            buf[..10].fill(1);
            Ok(10)
        }
    }
    let i = tiny(&[1u8; 100]);
    let dir = temp("net");
    let err = fetch_to(
        Breaks(false),
        &i,
        &dir,
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap_err();
    assert!(matches!(&err, Failure::Network(e) if e.contains("connection reset")));
    assert!(err.to_string().contains("internet connection"));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    // Nothing listens on port 1: no network at all looks the same.
    let err = download(
        &i,
        "http://127.0.0.1:1/x",
        &dir,
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap_err();
    assert!(matches!(err, Failure::Network(_)), "{err:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// The real file from NetLogo's server, for this computer: run by hand with
/// `LOGOS_TEST_REAL_DOWNLOAD=1 cargo test -p logos-app netlogo_get::tests::real_download -- --ignored --nocapture`.
/// Without that variable it does nothing, so CI runs of ignored tests (`--ignored`) never
/// fetch 400 MB.
/// Saved in the temporary folder and deleted; the installer is not run.
#[test]
#[ignore = "downloads the real NetLogo installer; needs LOGOS_TEST_REAL_DOWNLOAD=1 and --ignored"]
fn real_download() {
    if std::env::var_os("LOGOS_TEST_REAL_DOWNLOAD").is_none_or(|v| v != "1") {
        eprintln!("skipped: set LOGOS_TEST_REAL_DOWNLOAD=1 to download the real installer");
        return;
    }
    let i = installer_here().expect("an installer for this system");
    let dir = temp("real");
    let started = std::time::Instant::now();
    let mut last = 0u64;
    let mut ticks = 0u32;
    let path = download(i, &i.url(), &dir, &AtomicBool::new(false), &mut |n| {
        if n - last >= 50_000_000 {
            last = n;
            ticks += 1;
            println!("progress {n} of {}", i.size);
        }
    })
    .expect("the download");
    println!(
        "saved {} in {:?}, {ticks} progress ticks",
        path.display(),
        started.elapsed()
    );
    assert!(is_good_file(&path, i));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_dropped_slot_frees_the_download_even_after_a_panic() {
    static JOBS: Jobs = Jobs::new();
    let first = JOBS.begin().unwrap();
    assert_eq!(first.job, 1);
    assert_eq!(JOBS.begin().err(), Some("NetLogo is already downloading."));
    assert!(JOBS.snapshot().1);
    // A job that panics while holding the slot, and the lock.
    let crashed = std::thread::spawn(move || {
        let _slot = first.slot;
        let _lock = JOBS.state.lock().unwrap();
        panic!("the job crashed");
    })
    .join();
    assert!(crashed.is_err());
    // Neither the slot nor the poisoned lock stays stuck.
    assert!(!JOBS.snapshot().1);
    let second = JOBS.begin().unwrap();
    assert_eq!(second.job, 2);
    JOBS.cancel();
    assert!(second.cancel.load(Ordering::Relaxed));
}

#[test]
fn the_folder_an_installer_runs_from_is_not_handed_out_for_removal() {
    static JOBS: Jobs = Jobs::new();
    let first = JOBS.begin().unwrap();
    assert_eq!(first.old_dir, None);
    let dir = PathBuf::from("/tmp/logos-netlogo-aaaa");
    JOBS.set_dir(dir.clone());
    JOBS.set_done(dir.join("NetLogo-7.0.4-64.msi"));
    drop(first);
    assert_eq!(JOBS.snapshot().0, Some(dir.join("NetLogo-7.0.4-64.msi")));
    // A new download offers the old folder for removal...
    let second = JOBS.begin().unwrap();
    assert_eq!(second.old_dir, Some(dir.clone()));
    assert_eq!(JOBS.snapshot().0, None);
    // ...unless an installer was started from it.
    JOBS.set_dir(dir.clone());
    JOBS.set_done(dir.join("NetLogo-7.0.4-64.msi"));
    JOBS.mark_running();
    drop(second);
    let third = JOBS.begin().unwrap();
    assert_eq!(third.old_dir, None);
    assert_eq!(JOBS.running(), Some(dir));
}
