//! Probe for the process-exit crashes and hangs seen on NVIDIA Linux nodes: opens a GPU the
//! way the app or the tests do, uses it, then ends the process in one of several ways, printing which
//! threads used CPU in the half second before the end.
//!
//! ```text
//! cargo run --release -p logos-engine-native --features gpu --example gpu_exit_probe -- <open> <end> [<sleep_ms>]
//! ```
//!
//! `<open>`: `default` (one GPU, the high-performance adapter, as the app does) or `all` (every
//! adapter that is not a software renderer, as the tests do). `<end>`: `keep` (the GPU stays open
//! until the process ends, as in the app and the tests), `drop` (the GPU is dropped before `main`
//! returns), `quick` (`_exit`: the C library's exit handlers do not run). `<sleep_ms>` waits that
//! long before the end.

#[cfg(not(feature = "gpu"))]
fn main() {
    eprintln!("gpu_exit_probe needs --features gpu");
}

#[cfg(feature = "gpu")]
fn main() {
    use logos_engine_native::gpu::{Gpu, GpuOptions};
    use std::time::Duration;

    let args: Vec<String> = std::env::args().collect();
    let open = args.get(1).map(String::as_str).unwrap_or("default");
    let end = args.get(2).map(String::as_str).unwrap_or("keep");
    let sleep_ms: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);

    let mut opened = Vec::new();
    if open == "all" {
        for a in Gpu::adapters().into_iter().filter(|a| !a.software) {
            match Gpu::new(GpuOptions {
                adapter: Some(a.index),
                min_patches: 0,
            }) {
                Ok(g) => opened.push(g),
                Err(e) => println!("{} ({}): not opened: {e}", a.name, a.backend),
            }
        }
    } else {
        match Gpu::new(GpuOptions {
            adapter: None,
            min_patches: 0,
        }) {
            Ok(g) => opened.push(g),
            Err(e) => println!("no GPU: {e}"),
        }
    }
    for g in &opened {
        let sums = g.arithmetic(&[1.5, 2.25, -0.0, 0.0]).expect("the GPU adds");
        assert_eq!(sums.len(), 6);
        let a = g.adapter();
        println!("opened {} ({}, {})", a.name, a.backend, a.driver);
    }
    // PROBE_WORK=conc: one thread adds while another diffuses on the same GPU, as the `gpu`
    // test's threads do; PROBE_WORK=seq: the same work one after the other.
    if let (Ok(work), Some(g)) = (std::env::var("PROBE_WORK"), opened.first()) {
        let world =
            logos_engine_native::Topology::new((-50, 50), (-50, 50), true, true).expect("a world");
        let values: Vec<f64> = (0..world.patch_count()).map(|i| i as f64 * 0.37).collect();
        let add = {
            let g = g.clone();
            move || {
                for _ in 0..200 {
                    g.arithmetic(&[1.5, 2.25, 0.1, 3.0]).expect("the GPU adds");
                }
            }
        };
        let diffuse = {
            let g = g.clone();
            move || {
                let mut v = values;
                for _ in 0..100 {
                    v = g.diffuse(&v, &world, true, 0.5).expect("the GPU diffuses");
                }
            }
        };
        if work == "conc" {
            let a = std::thread::spawn(add);
            let d = std::thread::spawn(diffuse);
            a.join().expect("adds");
            d.join().expect("diffuses");
        } else {
            std::thread::spawn(add).join().expect("adds");
            std::thread::spawn(diffuse).join().expect("diffuses");
        }
        println!("work {work} done");
    }
    if sleep_ms > 0 {
        std::thread::sleep(Duration::from_millis(sleep_ms));
    }
    if end == "drop" {
        drop(std::mem::take(&mut opened));
    }
    busy_threads();
    match end {
        "quick" => {
            use std::io::Write;
            let _ = std::io::stdout().flush();
            unsafe extern "C" {
                fn _exit(code: i32) -> !;
            }
            // SAFETY: ends the process at once; nothing after this runs.
            unsafe { _exit(0) }
        }
        "drop" => {}
        _ => std::mem::forget(opened),
    }
    println!("main returns");
}

/// Prints every thread of this process with the CPU ticks it used over the next half second.
#[cfg(feature = "gpu")]
fn busy_threads() {
    fn sample() -> Vec<(String, String, u64)> {
        let mut out = Vec::new();
        let Ok(dir) = std::fs::read_dir("/proc/self/task") else {
            return out;
        };
        for t in dir.flatten() {
            let id = t.file_name().to_string_lossy().to_string();
            let comm = std::fs::read_to_string(t.path().join("comm"))
                .unwrap_or_default()
                .trim()
                .to_string();
            let stat = std::fs::read_to_string(t.path().join("stat")).unwrap_or_default();
            // Fields after the ")" that ends the name: state is field 3, utime 14, stime 15.
            let rest = stat.rsplit_once(')').map(|(_, r)| r).unwrap_or("");
            let f: Vec<&str> = rest.split_whitespace().collect();
            let ticks = f.get(11).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0)
                + f.get(12).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
            out.push((id, comm, ticks));
        }
        out
    }
    let before = sample();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let after = sample();
    let mut line = Vec::new();
    for (id, comm, t1) in &after {
        let t0 = before
            .iter()
            .find(|(i, _, _)| i == id)
            .map(|b| b.2)
            .unwrap_or(0);
        line.push(format!("{id}:{comm}:{}+{}", t0, t1.saturating_sub(t0)));
    }
    println!(
        "threads before the end ({}): {}",
        after.len(),
        line.join(" ")
    );
}
