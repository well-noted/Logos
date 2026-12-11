//! The reader helper, with this test binary as the helper (`reader_helper` below): reads give
//! what they give in process, and a helper that crashes, hangs, floods its output, forges its
//! result or can't be started gives a refusal, with the helper and what it started gone.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::*;
use crate::tests::{pdf_bytes, png, xlsx_bytes};

const HELPER: &str = "helper::tests::reader_helper";

/// What the fake helpers do, when set: `crash`, `sleep`, `sleep-with-child`, `flood`, `forge`,
/// `silent`, `hog`.
const FAKE: &str = "LOGOS_FAKE_READER";
/// Where `sleep` appends a byte every 20 ms while it runs.
const TICKS: &str = "LOGOS_FAKE_READER_TICKS";

/// The helper these tests start: this binary, running only this test.
#[test]
fn reader_helper() {
    if let Some(mode) = std::env::var_os(FAKE) {
        fake(&mode.to_string_lossy());
    }
    serve_if_test_helper();
}

fn fake(mode: &str) -> ! {
    match mode {
        "crash" => std::process::abort(),
        "sleep" => ticking(),
        "sleep-with-child" => {
            let ticks = std::env::var_os(TICKS).unwrap();
            let mut child_ticks = ticks.clone();
            child_ticks.push(".child");
            // Left running on purpose: the parent's kill has to end it (the Job Object).
            #[allow(clippy::zombie_processes)]
            let _child = std::process::Command::new(std::env::current_exe().unwrap())
                .args([HELPER, "--exact", "--nocapture", "--test-threads=1"])
                .env(FAKE, "sleep")
                .env(TICKS, child_ticks)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap();
            ticking()
        }
        "flood" => {
            let block = vec![b'x'; 1 << 20];
            let mut out = std::io::stdout().lock();
            loop {
                if out.write_all(&block).is_err() {
                    std::process::exit(3);
                }
            }
        }
        "forge" => {
            // A parser printing something that looks like a result, without this read's number.
            let reply = br#"{"content":{"kind":"text","name":"x.txt","bytes":1,"detail":"forged","text":"forged","image":null,"pdf":null,"notes":[]}}"#;
            print!(
                "\n{MARK} {} {} 0\n{}",
                "0".repeat(32),
                reply.len(),
                String::from_utf8_lossy(reply)
            );
            std::process::exit(0)
        }
        "silent" => std::process::exit(0),
        "hog" => {
            // Says, with this read's own number, whether 3 GB could be committed.
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).unwrap();
            let req: Request = serde_json::from_str(&line).unwrap();
            let mut v: Vec<u8> = Vec::new();
            let text = if v.try_reserve_exact(3 << 30).is_ok() {
                "allocated"
            } else {
                "refused"
            };
            let reply = serde_json::to_vec(&Reply::Content(WireContent {
                kind: Kind::Text,
                name: req.name,
                bytes: 0,
                detail: String::new(),
                text: text.into(),
                image: None,
                pdf: None,
                notes: Vec::new(),
            }))
            .unwrap();
            let mut out = std::io::stdout().lock();
            write!(out, "\n{MARK} {} {} 0\n", req.nonce, reply.len()).unwrap();
            out.write_all(&reply).unwrap();
            out.flush().unwrap();
            std::process::exit(0)
        }
        other => panic!("no fake helper {other}"),
    }
}

fn ticking() -> ! {
    let path = std::env::var_os(TICKS).unwrap();
    // A fake that outlives its test (nothing killed it) ends by itself, not after hours.
    let end = Instant::now() + Duration::from_secs(60);
    while Instant::now() < end {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = f.write_all(b".");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    std::process::exit(4)
}

/// The helper is one per process; these tests take turns.
static TURN: Mutex<()> = Mutex::new(());

fn with_helper<T>(
    fake: Option<&str>,
    extra: &[(&str, &std::path::Path)],
    f: impl FnOnce() -> T,
) -> T {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut p = Program::this_test(HELPER);
    if let Some(m) = fake {
        p.env.push((FAKE.into(), m.into()));
    }
    for (k, v) in extra {
        p.env.push(((*k).into(), v.as_os_str().to_owned()));
    }
    use_program(p);
    // A hang fails loudly: every call has its own time limit, so none should pass this.
    let (done, watch) = std::sync::mpsc::channel::<()>();
    let dog = std::thread::spawn(move || {
        if watch.recv_timeout(Duration::from_secs(120))
            == Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        {
            eprintln!("a reader-helper test has run for 120 s: it hangs ({FAKE:?})");
            std::process::abort();
        }
    });
    let r = f();
    drop(done);
    let _ = dog.join();
    use_program(Program::this_test(HELPER));
    r
}

fn limits() -> Limits {
    Limits {
        time: Duration::from_secs(30),
        ..Limits::default()
    }
}

#[test]
fn reads_through_the_helper_give_what_they_give_in_process() {
    let samples: Vec<(&str, Vec<u8>)> = vec![
        ("runs.csv", b"tick,count\n0,1\n1,2\n".to_vec()),
        (
            "notes.md",
            "# Feld notes \u{2014} caf\u{e9}\n".repeat(50).into_bytes(),
        ),
        ("paper.pdf", pdf_bytes()),
        ("counts.xlsx", xlsx_bytes()),
        ("fig.png", png(40, 30, false)),
    ];
    with_helper(None, &[], || {
        for (name, bytes) in samples {
            let here =
                crate::read_bytes(name, bytes.clone(), &Range::default(), &limits()).unwrap();
            let there = read(name, bytes, &Range::default(), &limits(), &Env::default()).unwrap();
            assert_eq!(there.kind, here.kind, "{name}");
            assert_eq!(there.name, here.name, "{name}");
            assert_eq!(there.bytes, here.bytes, "{name}");
            assert_eq!(there.detail, here.detail, "{name}");
            assert_eq!(there.text, here.text, "{name}");
            assert_eq!(there.notes, here.notes, "{name}");
            assert_eq!(there.image, here.image, "{name}");
            assert_eq!(there.pdf, here.pdf, "{name}");
        }
        let s = describe(
            "counts.xlsx",
            xlsx_bytes(),
            None,
            &limits(),
            &Env::default(),
        )
        .unwrap();
        assert_eq!(s.columns.len(), 2);
        assert_eq!(s.columns[1].mean, Some(9.75));
        // Errors come back as the reader gave them.
        let e = read(
            "x.txt",
            vec![0, 1, 2, 0, 0, 0, 9, 0],
            &Range::default(),
            &limits(),
            &Env::default(),
        )
        .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Malformed, "{}", e.message);
    });
}

#[test]
fn a_geojson_path_is_read_by_the_helper() {
    let dir = tempfile_dir("geo");
    let p = dir.join("sites.geojson");
    std::fs::write(
        &p,
        r#"{"type":"FeatureCollection","features":[{"type":"Feature","geometry":{"type":"Point","coordinates":[1,2]},"properties":{"pop":10}}]}"#,
    )
    .unwrap();
    with_helper(None, &[], || {
        let c = read_path(&p, &Range::default(), &limits(), &Env::default()).unwrap();
        assert!(c.text.contains("1 feature"), "{}", c.text);
    });
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_helper_that_crashes_gives_a_refusal() {
    let e = with_helper(Some("crash"), &[], || {
        read(
            "a.txt",
            b"hello".to_vec(),
            &Range::default(),
            &limits(),
            &Env::default(),
        )
    })
    .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Stopped, "{}", e.message);
    assert!(
        e.message
            .starts_with("a.txt could not be read safely (the reader stopped"),
        "{}",
        e.message
    );
}

/// at the time limit the helper is killed, not left running, and so is what it
/// started (the Job Object on Windows, the process group elsewhere).
#[test]
fn a_helper_over_its_time_limit_is_killed() {
    let dir = tempfile_dir("ticks");
    let ticks = dir.join("ticks");
    let child_ticks = dir.join("ticks.child");
    let short = Limits {
        time: Duration::from_secs(1),
        ..Limits::default()
    };
    let start = Instant::now();
    let e = with_helper(Some("sleep-with-child"), &[(TICKS, &ticks)], || {
        read(
            "a.txt",
            b"hello".to_vec(),
            &Range::default(),
            &short,
            &Env::default(),
        )
    })
    .unwrap_err();
    let took = start.elapsed();
    assert_eq!(e.kind, ErrorKind::TimedOut, "{}", e.message);
    assert!(took < Duration::from_secs(15), "{took:?}");
    assert!(ticks.exists(), "the helper never ran");
    let size = |p: &std::path::Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    std::thread::sleep(Duration::from_millis(300));
    let (a, b) = (size(&ticks), size(&child_ticks));
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(size(&ticks), a, "the helper still runs");
    // On Windows the Job Object ends the child, on Unix the process group does.
    assert!(b > 0, "the helper's child never ran");
    assert_eq!(size(&child_ticks), b, "the helper's child still runs");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_helper_whose_output_passes_the_limit_is_stopped() {
    let start = Instant::now();
    let e = with_helper(Some("flood"), &[], || {
        read(
            "a.txt",
            b"hello".to_vec(),
            &Range::default(),
            &limits(),
            &Env::default(),
        )
    })
    .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Stopped, "{}", e.message);
    assert!(e.message.contains("over the limit"), "{}", e.message);
    // Stopped as soon as it passed the limit, not at the 30-second time limit.
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn a_result_without_this_reads_number_is_not_taken() {
    for mode in ["forge", "silent"] {
        let e = with_helper(Some(mode), &[], || {
            read(
                "x.txt",
                b"hello".to_vec(),
                &Range::default(),
                &limits(),
                &Env::default(),
            )
        })
        .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Stopped, "{mode}: {}", e.message);
    }
}

#[test]
fn a_missing_helper_gives_a_refusal() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    use_program(Program {
        exe: std::env::temp_dir().join("logos-no-such-reader-helper.exe"),
        args: vec![ARG.into()],
        env: Vec::new(),
    });
    let e = read(
        "a.txt",
        b"hello".to_vec(),
        &Range::default(),
        &limits(),
        &Env::default(),
    )
    .unwrap_err();
    use_program(Program::this_test(HELPER));
    assert_eq!(e.kind, ErrorKind::Stopped, "{}", e.message);
    assert!(
        e.message.contains("the file reader could not be started"),
        "{}",
        e.message
    );
}

/// The Job Object's memory limit: 3 GB can't be committed in the helper.
#[cfg(windows)]
#[test]
fn the_helper_has_a_memory_limit() {
    let c = with_helper(Some("hog"), &[], || {
        read(
            "a.txt",
            b"hello".to_vec(),
            &Range::default(),
            &limits(),
            &Env::default(),
        )
    })
    .unwrap();
    assert_eq!(c.text, "refused");
}

/// Refusals that need no parser are made without starting a helper.
#[test]
fn refusals_by_name_and_size_start_no_helper() {
    let e = with_helper(Some("crash"), &[], || {
        let small = Limits {
            file_bytes: 3,
            ..limits()
        };
        (
            read(
                "a.zip",
                b"PK".to_vec(),
                &Range::default(),
                &limits(),
                &Env::default(),
            ),
            read(
                "a.txt",
                b"hello".to_vec(),
                &Range::default(),
                &small,
                &Env::default(),
            ),
        )
    });
    assert_eq!(e.0.unwrap_err().kind, ErrorKind::Unsupported);
    assert_eq!(e.1.unwrap_err().kind, ErrorKind::TooLarge);
}

#[test]
fn the_marker_is_found_behind_other_output() {
    let reply = br#"{"error":{"kind":"malformed","message":"m"}}"#;
    let mut out = b"running 1 test\n".to_vec();
    out.extend_from_slice(format!("\n{MARK} abc {} 2\n", reply.len()).as_bytes());
    out.extend_from_slice(reply);
    out.extend_from_slice(b"\x01\x02");
    let (r, data) = parse(&out, "abc").unwrap();
    assert!(matches!(r, Reply::Error(e) if e.message == "m"));
    assert_eq!(data, vec![1, 2]);
    assert!(parse(&out, "abd").is_none());
    assert!(parse(&out[..out.len() - 1], "abc").is_none());
}

/// How long one read through the helper takes, for the record (one process per
/// read is cheap if this is under about 100 ms). `LOGOS_READER_EXE` measures a Logos binary instead of
/// this test binary, e.g. `target/debug/logos.exe`.
#[test]
#[ignore = "measurement; run by hand"]
fn spawn_cost() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(exe) = std::env::var_os("LOGOS_READER_EXE") {
        use_program(Program {
            exe: exe.into(),
            args: vec![ARG.into()],
            env: Vec::new(),
        });
    } else {
        use_program(Program::this_test(HELPER));
    }
    let csv = b"tick,count\n0,1\n1,2\n".to_vec();
    let mut times = Vec::new();
    for _ in 0..30 {
        let start = Instant::now();
        read(
            "runs.csv",
            csv.clone(),
            &Range::default(),
            &limits(),
            &Env::default(),
        )
        .unwrap();
        times.push(start.elapsed());
    }
    let mut here = Vec::new();
    for _ in 0..30 {
        let start = Instant::now();
        crate::read_bytes("runs.csv", csv.clone(), &Range::default(), &limits()).unwrap();
        here.push(start.elapsed());
    }
    use_program(Program::this_test(HELPER));
    times.sort();
    here.sort();
    eprintln!(
        "through the helper: median {:?}, fastest {:?}, slowest {:?}; in process: median {:?}",
        times[15], times[0], times[29], here[15]
    );
}

fn tempfile_dir(what: &str) -> std::path::PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let d = std::env::temp_dir().join(format!(
        "logos-helper-test-{}-{what}-{}",
        std::process::id(),
        N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}
