use super::*;
use std::io::{Read, Write};
use std::net::TcpListener;

fn elevation_only() -> Layers {
    Want {
        elevation: true,
        ..Want::default()
    }
    .layers()
}

/// A server on the loopback that answers each request from a closure of (method, path,
/// the whole request text) and records the requests it saw. It serves `n` requests and
/// stops.
fn serve(
    n: usize,
    answer: impl Fn(&str, &str, &str) -> (u16, Vec<u8>) + Send + 'static,
) -> (String, std::thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let handle = std::thread::spawn(move || {
        let mut seen = Vec::new();
        for _ in 0..n {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = vec![0u8; 8192];
            let mut got = 0;
            // Read until the headers end, then as much body as Content-Length says.
            loop {
                let k = s.read(&mut buf[got..]).unwrap();
                got += k;
                let text = String::from_utf8_lossy(&buf[..got]).to_string();
                if let Some(end) = text.find("\r\n\r\n") {
                    let len = text
                        .to_lowercase()
                        .lines()
                        .find_map(|l| {
                            l.strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if got >= end + 4 + len || k == 0 {
                        break;
                    }
                } else if k == 0 {
                    break;
                }
            }
            let text = String::from_utf8_lossy(&buf[..got]).to_string();
            let mut first = text.lines().next().unwrap_or("").split(' ');
            let (method, path) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
            let body = text.split("\r\n\r\n").nth(1).unwrap_or("");
            seen.push(format!(
                "{method} {path} ua={} body={body} range={}",
                text.lines()
                    .find(|l| l.to_lowercase().starts_with("user-agent:"))
                    .map(|l| l["user-agent:".len()..].trim().to_string())
                    .unwrap_or_default(),
                text.lines()
                    .find(|l| l.to_lowercase().starts_with("range:"))
                    .map(|l| l["range:".len()..].trim().to_string())
                    .unwrap_or_default()
            ));
            let (status, data) = answer(method, path, &text);
            // A 206 says its size the way a real server does (the whole file is 9999 bytes).
            let range_line = if status == 206 {
                format!(
                    "Content-Range: bytes 0-{}/9999\r\n",
                    data.len().saturating_sub(1)
                )
            } else {
                String::new()
            };
            let head = format!(
                "HTTP/1.1 {status} X\r\n{range_line}Content-Length: {}\r\nConnection: close\r\n\r\n",
                data.len()
            );
            // The client may have hung up (a cancel): that is not the server's failure.
            let _ = s.write_all(head.as_bytes());
            if method != "HEAD" {
                let _ = s.write_all(&data);
            }
        }
        seen
    });
    (base, handle)
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("logos-realplaces-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn head_get_and_post_speak_plain_http_with_the_plain_user_agent() {
    let (base, server) = serve(5, |method, path, _| match (method, path) {
        ("HEAD", "/tile.tif") => (200, vec![7; 1234]),
        ("GET", "/tile.tif") => (200, vec![7; 1234]),
        ("POST", "/q") => (200, b"{\"elements\":[]}".to_vec()),
        _ => (403, Vec::new()),
    });
    let t = UreqTransport::default();
    assert_eq!(t.head(&format!("{base}/tile.tif")).unwrap(), Some(1234));
    assert_eq!(t.get(&format!("{base}/tile.tif")).unwrap().len(), 1234);
    assert_eq!(
        t.post(&format!("{base}/q"), "data=x", "Logos").unwrap(),
        b"{\"elements\":[]}"
    );
    // The open-data buckets answer 403 for a tile that isn't there.
    assert!(matches!(
        t.head(&format!("{base}/none.tif")),
        Err(FetchError::NotFound)
    ));
    assert!(matches!(
        t.get(&format!("{base}/none.tif")),
        Err(FetchError::NotFound)
    ));
    let seen = server.join().unwrap();
    assert!(seen[0].starts_with("HEAD /tile.tif ua=Logos"), "{seen:?}");
    assert!(seen[1].starts_with("GET /tile.tif ua=Logos"), "{seen:?}");
    assert!(
        seen[2].starts_with("POST /q ua=Logos body=data=x"),
        "{seen:?}"
    );
}

#[test]
fn a_range_is_a_206_with_its_size_and_a_200_is_refused() {
    let (base, server) = serve(4, |_, path, _| match path {
        "/ranged" => (206, vec![5; 20]),
        "/ignored" => (200, vec![5; 50]),
        "/busy" => (429, Vec::new()),
        _ => (404, Vec::new()),
    });
    let t = UreqTransport::default();
    let got = t
        .get_range(
            &format!("{base}/ranged"),
            ByteRange::From {
                start: 100,
                len: 20,
            },
        )
        .unwrap();
    assert_eq!((got.bytes.len(), got.total), (20, Some(9999)));
    let got = t
        .get_range(&format!("{base}/ranged"), ByteRange::Tail { len: 20 })
        .unwrap();
    assert_eq!(got.total, Some(9999));
    // A server that ignores Range and sends the whole file is not read as a range.
    let e = t
        .get_range(&format!("{base}/ignored"), ByteRange::Tail { len: 20 })
        .unwrap_err();
    assert!(e.to_string().contains("does not read byte ranges"), "{e}");
    // 429 is "slow down", not a failure of the file.
    assert!(matches!(
        t.get_range(&format!("{base}/busy"), ByteRange::Tail { len: 20 }),
        Err(FetchError::Busy(None))
    ));
    let seen = server.join().unwrap();
    assert!(seen[0].ends_with("range=bytes=100-119"), "{seen:?}");
    assert!(seen[1].ends_with("range=bytes=-20"), "{seen:?}");
}

#[test]
fn a_403_on_a_post_is_a_refusal_not_a_missing_file() {
    let (base, server) = serve(1, |_, _, _| (403, Vec::new()));
    let t = UreqTransport::default();
    let err = t.post(&format!("{base}/q"), "data=x", "Logos").unwrap_err();
    assert!(matches!(err, FetchError::Other(_)), "{err:?}");
    server.join().unwrap();
}

#[test]
fn a_file_streams_to_disk_and_a_cut_one_resumes_with_a_range() {
    let data: Vec<u8> = (0..700_000u32).map(|i| (i % 253) as u8).collect();
    let whole = data.clone();
    let (base, server) = serve(3, move |_, _, text| {
        let range = text
            .lines()
            .find(|l| l.to_lowercase().starts_with("range:"))
            .and_then(|l| l.split("bytes=").nth(1))
            .and_then(|r| r.trim_end_matches('-').parse::<usize>().ok());
        match range {
            Some(from) => (206, whole[from..].to_vec()),
            None => (200, whole.clone()),
        }
    });
    let t = UreqTransport::default();
    let dir = temp("stream");
    let part = dir.join("tile.part");
    let url = format!("{base}/tile.tif");
    let mut last = 0;
    let n = t
        .get_to_file(&url, &part, 0, &AtomicBool::new(false), &mut |d| last = d)
        .unwrap();
    assert_eq!((n, last), (700_000, 700_000));
    assert_eq!(std::fs::read(&part).unwrap(), data);
    // Cut it at 300,000 bytes: the rest is asked for and appended.
    std::fs::write(&part, &data[..300_000]).unwrap();
    let n = t
        .get_to_file(&url, &part, 300_000, &AtomicBool::new(false), &mut |_| {})
        .unwrap();
    assert_eq!(n, 700_000);
    assert_eq!(std::fs::read(&part).unwrap(), data);
    // A cancel stops it inside the file and keeps the bytes so far.
    let stop = AtomicBool::new(false);
    let err = t
        .get_to_file(&url, &part, 0, &stop, &mut |d| {
            if d >= 256 * 1024 {
                stop.store(true, Ordering::Relaxed);
            }
        })
        .unwrap_err();
    assert!(matches!(err, DownloadError::Cancelled));
    let kept = std::fs::metadata(&part).unwrap().len();
    assert!((256 * 1024..700_000).contains(&kept), "{kept}");
    let seen = server.join().unwrap();
    assert!(seen[1].ends_with("range=bytes=300000-"), "{seen:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// By hand, once: one real 1-degree tile (about 33 MB) from the Copernicus bucket, cut at
/// 8 MB and finished by a resume, then written as a world and read back.
///
/// `cargo test -p logos-app --features jit live_one_tile -- --ignored --nocapture`
#[test]
#[ignore = "downloads one 33 MB tile"]
fn live_one_tile_is_cut_resumed_and_made_into_a_world() {
    let spec = RegionSpec::Centered {
        center: "38.68, -0.40".into(),
        width_m: 1500.0,
        height_m: 1000.0,
    };
    let tmp = temp("live");
    let (folder, cache) = (tmp.join("model"), tmp.join("cache"));
    let t = UreqTransport::default();
    let plan = dto::plan(&spec, elevation_only(), &t).unwrap();
    println!("plan: {plan:?}");
    assert_eq!(plan.presses.len(), 1);
    let approved = vec!["copernicus-dem".to_string()];
    let guard = begin(&folder).unwrap();
    let job = |cancel_at: u64| {
        dto::import(
            &ImportJob {
                spec: &spec,
                patch_size_m: 30.0,
                layers: elevation_only(),
                approved: &approved,
                folder: &folder,
                cache: &cache,
                limits: Limits::default(),
            },
            &t,
            &guard.cancel,
            |p| {
                if p.done >= cancel_at {
                    guard.cancel.store(true, Ordering::Relaxed);
                }
            },
        )
    };
    let err = job(8_000_000).unwrap_err().to_string();
    assert!(err.contains("cancelled"), "{err}");
    let part = std::fs::read_dir(cache.join("copernicus-dem-glo30"))
        .unwrap()
        .flatten()
        .find(|e| e.path().extension().is_some_and(|x| x == "part"))
        .expect("the cut file is kept")
        .path();
    let kept = std::fs::metadata(&part).unwrap().len();
    println!("cut at {kept} bytes");
    assert!((8_000_000..20_000_000).contains(&kept));
    assert!(!folder.join("data").exists(), "a cancel writes nothing");
    guard.cancel.store(false, Ordering::Relaxed);
    let done = job(u64::MAX).unwrap();
    println!("done: {done:?}");
    assert_eq!(done.layers, vec!["relief".to_string()]);
    let asc = std::fs::read_to_string(folder.join("data").join("elevation.asc")).unwrap();
    let values: Vec<f64> = asc
        .lines()
        .skip(6)
        .flat_map(|l| l.split_whitespace().filter_map(|v| v.parse::<f64>().ok()))
        .collect();
    let (lo, hi) = values
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    println!("{} patches, elevation {lo} to {hi} m", values.len());
    assert_eq!(values.len() as u64, done.columns * done.rows);
    assert!(lo > -50.0 && hi < 2000.0 && hi > lo);
    let d = logos_geo::place::open::Descriptor::read(&folder).unwrap();
    assert!(d.layers.iter().any(|l| l.name == "relief"));
    let dict =
        std::fs::read_to_string(folder.join("data").join("elevation.dictionary.toml")).unwrap();
    println!("{}", &dict[..dict.len().min(900)]);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn a_new_place_and_an_open_model_resolve_to_a_folder_and_an_area() {
    let area = RegionSpec::Centered {
        center: "40.988, 10.016".into(),
        width_m: 1500.0,
        height_m: 1000.0,
    };
    let new = PlaceTarget::New {
        area: area.clone(),
        patch_size_m: 30.0,
        folder: PathBuf::from("somewhere/new"),
    };
    let r = resolve(&new, |_| Err("no model".into())).unwrap();
    assert_eq!(
        (r.patch_size_m, r.folder),
        (30.0, PathBuf::from("somewhere/new"))
    );
    // An area that cannot be a world is told at once.
    let across = PlaceTarget::New {
        area: RegionSpec::Corners {
            a: "-17, 179.9".into(),
            b: "-16, -179.9".into(),
        },
        patch_size_m: 30.0,
        folder: PathBuf::from("x"),
    };
    assert!(resolve(&across, |_| Err("no model".into())).is_err());
    // An open model: its folder from the host, its area from its own place block.
    let dir = temp("model");
    std::fs::write(
        dir.join("logos.toml"),
        "[landscape.place]\nzone = 32\nsouth = false\npatch_size_m = 30.0\nwidth = 1\nheight = 1\n\
envelope = [600000.0, 600030.0, 4535010.0, 4535040.0]\n",
    )
    .unwrap();
    let open = PlaceTarget::Model { id: 7 };
    let r = resolve(&open, |id| {
        assert_eq!(id, 7);
        Ok(dir.clone())
    })
    .unwrap();
    assert_eq!((r.patch_size_m, r.folder), (30.0, dir.clone()));
    assert!(resolve(&open, |_| Err("That model is not open.".into())).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A transport that has one file of any name, which is not a picture of land.
struct Junk;
impl Transport for Junk {
    fn head(&self, _: &str) -> Result<Option<u64>, FetchError> {
        Ok(Some(64))
    }
    fn get(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        Ok(vec![7; 64])
    }
    fn post(&self, _: &str, _: &str, _: &str) -> Result<Vec<u8>, FetchError> {
        Err(FetchError::NotFound)
    }
}
impl FileTransport for Junk {}

fn model_folder(name: &str) -> PathBuf {
    let dir = temp(name);
    std::fs::write(
        dir.join("logos.toml"),
        "[landscape.place]
zone = 32
south = false
patch_size_m = 30.0
width = 1
height = 1
envelope = [600000.0, 600030.0, 4535010.0, 4535040.0]
",
    )
    .unwrap();
    dir
}

#[test]
fn the_plan_has_the_shape_the_new_place_page_reads() {
    let dir = model_folder("plan");
    let r = resolve(&PlaceTarget::Model { id: 3 }, |_| Ok(dir.clone())).unwrap();
    let want: Want = serde_json::from_str(
        r#"{"elevation":true,"landCover":false,"rain":{"source":"chirps3","from":1990,"to":2020}}"#,
    )
    .unwrap();
    let p = plan(&r, &want, &Junk).unwrap();
    let v = serde_json::to_value(&p).unwrap();
    assert_eq!(v["presses"][0]["source"], "glo30");
    assert_eq!(v["presses"][0]["bytes"], 64);
    assert_eq!(v["presses"][0]["estimate"], false);
    // The wanted rain adds its press (an estimate, no server gave its size) to the total.
    assert_eq!(v["rain"][0]["source"], "chirps3");
    let rain_bytes = v["rain"][0]["bytes"].as_u64().unwrap();
    assert_eq!(
        (v["totalBytes"].as_u64(), v["unknownCount"].as_u64()),
        (Some(64 + rain_bytes), Some(1))
    );
    assert!(
        v["presses"][0]["credit"]
            .as_str()
            .unwrap()
            .contains("WorldDEM-30")
    );
    // No elevation wanted: nothing to ask.
    let none = plan(&r, &Want::default(), &Junk).unwrap();
    assert!(none.presses.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_job_reports_a_failed_source_in_the_events_the_page_reads() {
    let dir = model_folder("fail");
    let r = resolve(&PlaceTarget::Model { id: 3 }, |_| Ok(dir.clone())).unwrap();
    let cache = dir.join("cache");
    let want = Want {
        elevation: true,
        ..Want::default()
    };
    let job = begin(&dir).unwrap();
    let mut events = Vec::new();
    let done = run(
        &job,
        &r,
        &want,
        &["glo30".to_string(), "chirps3".to_string()],
        &cache,
        &Junk,
        |p| events.push(serde_json::to_value(&p).unwrap()),
    );
    assert!(!done.ok && !done.cancelled);
    assert_eq!(done.failed, vec!["glo30".to_string()]);
    let v = serde_json::to_value(&done).unwrap();
    assert_eq!(v["failed"][0], "glo30");
    assert!(done.written.is_empty(), "a failed job wrote nothing");
    assert_eq!(v["written"], serde_json::json!([]));
    assert!(
        events
            .iter()
            .all(|e| e["item"] == "glo30" && e["unit"] == "bytes")
    );
    assert!(events.iter().any(|e| e["state"] == "running"));
    let last = events.last().unwrap();
    assert_eq!(last["state"], "failed");
    assert!(last["reason"].is_string() && last["job"] == job.id);
    assert!(
        !dir.join("data").exists(),
        "a failed job adds nothing to the model"
    );
    // Rain alone is not this module's: it ends at once, ok, with nothing done.
    let rain = run(
        &job,
        &r,
        &want,
        &["chirps3".to_string()],
        &cache,
        &Junk,
        |_| {},
    );
    assert!(rain.ok && rain.result.is_none() && rain.failed.is_empty());
    // The page must not show a source as done unless the job names it as written.
    assert!(
        rain.written.is_empty(),
        "nothing was written for rain alone"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn one_job_per_folder_and_a_panic_frees_the_slot() {
    let folder = PathBuf::from("registry-test-folder");
    let first = begin(&folder).unwrap();
    assert!(
        begin(&folder)
            .unwrap_err()
            .contains("already being fetched")
    );
    let id = first.id;
    cancel(id);
    assert!(first.cancel.load(Ordering::Relaxed));
    drop(first);
    // A job that panics still drops its guard.
    let f2 = folder.clone();
    let _ = std::thread::spawn(move || {
        let _g = begin(&f2).unwrap();
        panic!("the import fell over");
    })
    .join();
    let again = begin(&folder).unwrap();
    assert!(again.id > id);
    // A job that has ended is not an error to cancel.
    drop(again);
    cancel(id);
}
