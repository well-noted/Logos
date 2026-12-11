//! The process must end cleanly after the GPU was used. On two clusters (NVIDIA
//! 615.71.09) test processes on NVIDIA nodes crashed (SIGSEGV, or SIGABRT on a corrupted heap) or spun at
//! exit after every test had passed: the driver's exit handlers (`libEGL_nvidia`, `libnvidia-eglcore`)
//! ran while a Vulkan device was still open, and freed into a heap that `libnvidia-gpucomp` had
//! corrupted (every process that had tried the OpenGL adapter), or raced one of the driver's shader
//! compiler threads. `gpu.rs` destroys every open device in an `atexit` handler first
//! (`close_at_exit`); `LOGOS_GPU_KEEP_AT_EXIT=1` turns that off. Needs the `gpu` feature; a machine
//! without a GPU passes because the child opens nothing:
//!
//! ```text
//! cargo test -p logos-engine-native --features gpu --test gpu_exit -- --nocapture
//! ```
//!
//! The test starts this test binary again as child processes that open every GPU, use it and return,
//! in each of several ways of ending (`LOGOS_GPU_EXIT_MODES`, a comma list, default `keep,drop`):
//!
//! - `keep`: the GPU stays open until the process ends (what the app and the other tests do),
//! - `drop`: the GPU is dropped (polled, then its device and pipelines destroyed) before the process ends,
//! - `wait`: as `keep` after 5 seconds of waiting, so a driver thread that was still compiling can finish.
//!
//! The parent counts the children that crashed, hung for a minute or exited with an error, per mode,
//! and fails if any did. `LOGOS_GPU_EXIT_RUNS` sets the children per mode (default 5);
//! `LOGOS_GPU_EXIT_WRAP` puts a command in front of the child (for example
//! `gdb -batch -ex run -ex bt --args`), which slows it down and made the crash likelier.

#![cfg(feature = "gpu")]

use std::process::Command;
use std::time::{Duration, Instant};

use logos_engine_native::gpu::{Gpu, GpuOptions};

const CHILD: &str = "LOGOS_GPU_EXIT_CHILD";

/// The child: open every GPU that is not a software renderer, use it, end as `mode` says.
fn child(mode: &str) {
    let mut opened = Vec::new();
    for a in Gpu::adapters().into_iter().filter(|a| !a.software) {
        let options = GpuOptions {
            adapter: Some(a.index),
            min_patches: 0,
        };
        // An adapter that cannot be opened is not run (as in the other GPU tests).
        if let Ok(gpu) = Gpu::new(options) {
            println!("{} ({}) opened", a.name, a.backend);
            let sums = gpu
                .arithmetic(&[1.5, 2.25, -0.0, 0.0])
                .expect("the GPU adds");
            assert_eq!(sums.len(), 6);
            opened.push(gpu);
        }
    }
    match mode {
        "drop" => drop(opened),
        "wait" => {
            std::thread::sleep(Duration::from_secs(5));
            std::mem::forget(opened);
        }
        _ => std::mem::forget(opened),
    }
}

#[test]
fn the_process_ends_cleanly_after_using_the_gpu() {
    if let Ok(mode) = std::env::var(CHILD) {
        child(&mode);
        return;
    }
    let runs: usize = std::env::var("LOGOS_GPU_EXIT_RUNS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5);
    let modes = std::env::var("LOGOS_GPU_EXIT_MODES").unwrap_or_else(|_| "keep,drop".to_string());
    let wrap: Vec<String> = std::env::var("LOGOS_GPU_EXIT_WRAP")
        .map(|w| w.split_whitespace().map(String::from).collect())
        .unwrap_or_default();
    let exe = std::env::current_exe().expect("this test binary");
    let mut failures = Vec::new();
    for mode in modes.split(',').map(str::trim).filter(|m| !m.is_empty()) {
        let mut failed = 0;
        for run in 1..=runs {
            let mut command = match wrap.split_first() {
                Some((program, args)) => {
                    let mut c = Command::new(program);
                    c.args(args).arg(&exe);
                    c
                }
                None => Command::new(&exe),
            };
            let mut child = command
                .args([
                    "--exact",
                    "the_process_ends_cleanly_after_using_the_gpu",
                    "--nocapture",
                ])
                .env(CHILD, mode)
                .spawn()
                .expect("starts the child");
            let start = Instant::now();
            let outcome = loop {
                if let Some(status) = child.try_wait().expect("waits") {
                    break if status.success() {
                        None
                    } else {
                        Some(format!("ended with {status}"))
                    };
                }
                if start.elapsed() > Duration::from_secs(60) {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Some("did not end within 60 s".to_string());
                }
                std::thread::sleep(Duration::from_millis(50));
            };
            if let Some(what) = outcome {
                failed += 1;
                failures.push(format!("mode {mode}, run {run}: the process {what}"));
            }
        }
        println!("exit mode {mode}: {failed} of {runs} processes failed");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// OpenGL is not looked at on Linux unless `LOGOS_GPU_BACKENDS` asks for it.
#[cfg(target_os = "linux")]
#[test]
fn opengl_is_not_listed_on_linux_unless_asked() {
    if std::env::var("LOGOS_GPU_BACKENDS").is_ok() || std::env::var(CHILD).is_ok() {
        return;
    }
    for a in Gpu::adapters() {
        assert_ne!(a.backend, "Gl", "{} was listed through OpenGL", a.name);
    }
}
