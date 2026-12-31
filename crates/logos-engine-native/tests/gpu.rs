//! `diffuse` and `diffuse4` on a GPU: the shader's arithmetic and its
//! diffusion give the same bits as the CPU on every GPU wgpu finds, through each interface it
//! offers (Vulkan, DirectX 12, Metal, OpenGL). Each test prints the GPUs it ran on; one that cannot be
//! opened is "not run", and with none opened a test fails unless `LOGOS_GPU_ALLOW_NONE=1`. Needs the `gpu` feature:
//!
//! ```text
//! cargo test -p logos-engine-native --release --features gpu --test gpu -- --nocapture
//! ```
//!
//! `conformance_models_give_the_same_worlds_with_gpu_diffusion` in `tests/conformance.rs` runs
//! the conformance models that diffuse.

#![cfg(feature = "gpu")]

mod common;

use std::sync::Arc;

use logos_engine_native::diffusion;
use logos_engine_native::gpu::{Fallback, Gpu, GpuOptions};
use logos_engine_native::{PatchId, Topology, Value};

/// Every GPU that opens, see `common::open_gpus`.
fn gpus() -> Vec<Arc<Gpu>> {
    common::open_gpus()
}

fn label(gpu: &Gpu) -> String {
    format!("{} ({})", gpu.adapter().name, gpu.adapter().backend)
}

/// SplitMix64, for test values that are the same on every run.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    /// A double with an exponent field from `low` to `high`, either sign, and a fraction that
    /// is random, all ones, all zeros or has a few bits set, so that rounding carries and ties
    /// come up often.
    fn double(&mut self, low: u64, high: u64) -> f64 {
        let sign = self.next() & 1;
        let exponent = low + self.below(high - low + 1);
        let fraction = match self.below(5) {
            0 => (1 << 52) - 1,
            1 => 0,
            2 => (1 << self.below(52)) | (1 << self.below(52)),
            3 => self.next() >> 12 & !((1 << self.below(40)) - 1),
            _ => self.next() >> 12,
        };
        f64::from_bits(sign << 63 | exponent << 52 | fraction)
    }

    /// Values like those models hold: small whole numbers, halves, tenths and their sums.
    fn model_value(&mut self) -> f64 {
        let whole = self.below(200) as f64 - 100.0;
        match self.below(4) {
            0 => whole,
            1 => whole / 2.0,
            2 => whole * 0.1,
            _ => whole * 0.1 + self.below(1000) as f64 / 7.0,
        }
    }
}

/// Pairs of every kind the shader's arithmetic must handle, none of whose sum, difference or
/// product can reach 2^1020 in size.
fn pairs() -> Vec<f64> {
    let mut n = Numbers(18);
    let mut out = Vec::new();
    for kind in 0..9 {
        for _ in 0..40_000 {
            let (a, b) = match kind {
                // Any sizes whose product can't overflow.
                0 => (n.double(0, 1530), n.double(0, 1530)),
                // Exponents close together, where subtraction cancels.
                1 => {
                    let a = n.double(1, 1500);
                    let e = ((a.to_bits() >> 52) & 0x7FF) + n.below(4);
                    (a, n.double(e.saturating_sub(3).max(1), e))
                }
                // Nearly opposite values: a few low bits apart.
                2 => {
                    let a = n.double(0, 1500);
                    let b = a.to_bits() ^ (n.next() & ((1 << n.below(53)) - 1)) ^ (1 << 63);
                    (a, f64::from_bits(b))
                }
                // Subnormal numbers and the smallest normal ones.
                3 => (n.double(0, 3), n.double(0, 3)),
                // Products that underflow to subnormal numbers or to zero.
                4 => (n.double(300, 700), n.double(300, 700)),
                // A subnormal number with a normal one.
                5 => (n.double(0, 0), n.double(1, 1100)),
                6 => (n.model_value(), n.model_value()),
                // Zeros of both signs, and a value with its own negation.
                7 => {
                    let a = n.double(0, 1500);
                    match n.below(4) {
                        0 => (0.0, a),
                        1 => (-0.0, a),
                        2 => (a, -a),
                        _ => (if n.below(2) == 0 { 0.0 } else { -0.0 }, -0.0),
                    }
                }
                // Exponents far apart, past the 64 bits a significand is shifted in.
                _ => (n.double(900, 1500), n.double(0, 800)),
            };
            out.extend([a, b]);
        }
    }
    out
}

/// The shader's addition, subtraction and multiplication give the CPU's bits for 360,000 pairs
/// of every kind.
#[test]
fn arithmetic_matches_the_cpu() {
    let pairs = pairs();
    for gpu in gpus() {
        let results = gpu.arithmetic(&pairs).unwrap();
        let mut wrong = Vec::new();
        for (i, &[a, b]) in pairs.as_chunks::<2>().0.iter().enumerate() {
            for (k, (op, cpu)) in ["+", "-", "*"]
                .iter()
                .zip([a + b, a - b, a * b])
                .enumerate()
            {
                let ours = results[3 * i + k];
                if ours.to_bits() != cpu.to_bits() {
                    wrong.push(format!(
                        "{:016x} {op} {:016x}: CPU {:016x}, GPU {:016x}",
                        a.to_bits(),
                        b.to_bits(),
                        cpu.to_bits(),
                        ours.to_bits()
                    ));
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "{}: {} of {} results differ, first: {:#?}",
            label(&gpu),
            wrong.len(),
            pairs.len() / 2 * 3,
            &wrong[..wrong.len().min(10)]
        );
        println!(
            "{}: all {} results the same",
            label(&gpu),
            pairs.len() / 2 * 3
        );
    }
}

/// Worlds of several shapes and edges, each diffused 12 times in a row with `diffuse` and
/// with `diffuse4` at several amounts, from values of every size, give the CPU's bits.
#[test]
fn diffusion_matches_the_cpu() {
    let shapes: [((i32, i32), (i32, i32)); 6] = [
        ((-16, 16), (-16, 16)),
        ((0, 0), (0, 0)),
        ((0, 40), (0, 0)),
        ((-3, 0), (-50, 7)),
        ((-70, 70), (-35, 35)),
        ((0, 1), (-1, 0)),
    ];
    let gpus = gpus();
    let mut n = Numbers(1018);
    let mut checked = 0;
    for (xs, ys) in shapes {
        for (wrap_x, wrap_y) in [(true, true), (false, false), (true, false), (false, true)] {
            let t = Topology::new(xs, ys, wrap_x, wrap_y).unwrap();
            for kind in 0..4 {
                let start: Vec<f64> = (0..t.patch_count())
                    .map(|_| match kind {
                        // Under 2^1019: a value just under 2^1020 can round up to it,
                        // which would send the next diffusion to the CPU.
                        0 => n.double(0, 2041),
                        1 => n.model_value(),
                        2 => n.double(0, 2),
                        _ => {
                            if n.below(10) == 0 {
                                n.model_value() * 1000.0
                            } else {
                                0.0
                            }
                        }
                    })
                    .collect();
                for amount in [0.0, 1.0, 0.5, 0.123, n.below(1000) as f64 / 999.0] {
                    for eight in [true, false] {
                        let mut cpu = start.clone();
                        let mut ours: Vec<_> = gpus.iter().map(|_| start.clone()).collect();
                        for _ in 0..12 {
                            cpu = diffusion::diffuse(&cpu, &t, eight, amount);
                            for (gpu, values) in gpus.iter().zip(&mut ours) {
                                *values = gpu.diffuse(values, &t, eight, amount).unwrap();
                            }
                        }
                        for (gpu, values) in gpus.iter().zip(&ours) {
                            let first = cpu
                                .iter()
                                .zip(values)
                                .position(|(a, b)| a.to_bits() != b.to_bits());
                            assert!(
                                first.is_none(),
                                "{}: {t:?}, values of kind {kind}, amount {amount}, eight {eight}: \
                                 patch {first:?} differs",
                                label(gpu)
                            );
                        }
                        checked += 1;
                    }
                }
            }
        }
    }
    println!("{checked} worlds diffused 12 times each, the same on every GPU");
}

/// A world of 4,410,000 patches needs more workgroups than one row of a dispatch holds.
#[test]
fn a_large_world_matches_the_cpu() {
    let t = Topology::new((-1050, 1049), (-1050, 1049), true, false).unwrap();
    let mut n = Numbers(4);
    let old: Vec<f64> = (0..t.patch_count()).map(|_| n.model_value()).collect();
    let cpu = diffusion::diffuse(&old, &t, true, 0.7);
    for gpu in gpus() {
        match gpu.diffuse(&old, &t, true, 0.7) {
            Ok(ours) => {
                let differ: Vec<usize> = (0..cpu.len())
                    .filter(|&i| ours[i].to_bits() != cpu[i].to_bits())
                    .collect();
                assert!(
                    differ.is_empty(),
                    "{}: {} patches differ, the first {:?}, the last {:?}; patch {}: CPU {}, GPU {}",
                    label(&gpu),
                    differ.len(),
                    differ.first(),
                    differ.last(),
                    differ[0],
                    cpu[differ[0]],
                    ours[differ[0]]
                );
                println!("{}: same", label(&gpu));
            }
            Err(Fallback::LargeWorld) => println!("{}: too large for this GPU", label(&gpu)),
            Err(e) => panic!("{}: {e:?}", label(&gpu)),
        }
    }
}

/// Software renderers either pass `Gpu::new`'s check against the CPU or are refused by it.
/// Microsoft Basic Render Driver is refused, and on Windows on ARM isn't opened. Slow (minutes for that one, which
/// compiles the shader when it first runs).
///
/// ```text
/// cargo test -p logos-engine-native --release --features gpu --test gpu -- --ignored software --nocapture
/// ```
#[test]
#[ignore = "slow; run by hand"]
fn software_renderers_match_or_are_refused() {
    for a in Gpu::adapters().into_iter().filter(|a| a.software) {
        let options = GpuOptions {
            adapter: Some(a.index),
            min_patches: 0,
        };
        match Gpu::new(options) {
            Ok(_) => println!("{} ({}): passed the check", a.name, a.backend),
            Err(
                e @ (logos_engine_native::gpu::GpuError::WrongResults(_)
                | logos_engine_native::gpu::GpuError::Software(_)),
            ) => {
                println!("{} ({}): refused, {e}", a.name, a.backend)
            }
            Err(e) => panic!("{}: {e}", a.name),
        }
    }
}

/// Small worlds and values of 2^1020 or more in size go to the CPU, with the same results.
#[test]
fn fallbacks_give_the_same_world() {
    let Some(first) = gpus().first().map(|g| g.adapter().index) else {
        return;
    };
    let code = "patches-own [heat]
        to setup ask patches [ set heat pxcor * pycor / 7 ] ask patch 3 4 [ set heat 1.5e308 ] end
        to small ask patches [ set heat pxcor * pycor / 7 ] end
        to go diffuse heat 0.6 diffuse4 heat 0.3 end";
    let heat = |m: &logos_engine_native::Model| -> Vec<u64> {
        let var = m.world().patch_var("heat").unwrap();
        (0..m.world().patch_count())
            .map(|i| match m.world().get_patch(PatchId(i as u32), var) {
                Value::Number(n) => n.to_bits(),
                other => panic!("{other:?}"),
            })
            .collect()
    };
    for (setup, min_patches) in [("setup", 0), ("small", 10_000), ("small", 0)] {
        let mut cpu = common::blank(code);
        let mut ours = common::blank(code);
        ours.set_gpu(Some(
            Gpu::new(GpuOptions {
                adapter: Some(first),
                min_patches,
            })
            .unwrap(),
        ));
        for m in [&mut cpu, &mut ours] {
            m.run(setup).unwrap();
            for _ in 0..5 {
                m.run("go").unwrap();
            }
        }
        assert_eq!(heat(&cpu), heat(&ours), "{setup}, {min_patches}");
        let stats = ours.gpu_stats().unwrap();
        // The large value spreads out and falls under 2^1020 after a few diffusions.
        match (setup, min_patches) {
            ("setup", _) => assert!(
                stats.large_values > 0 && stats.large_values + stats.on_gpu == 10,
                "{stats:?}"
            ),
            (_, 10_000) => assert_eq!((stats.few_patches, stats.on_gpu), (10, 0), "{stats:?}"),
            _ => assert_eq!(stats.on_gpu, 10, "{stats:?}"),
        }
    }
}

/// How long one `diffuse` takes on the CPU and on each GPU, by world size, best of five, with
/// the values copied to the GPU and back. Prints the times and checks nothing.
///
/// ```text
/// cargo test -p logos-engine-native --release --features gpu --test gpu -- --ignored speed --nocapture
/// ```
#[test]
#[ignore = "timings, run by hand"]
fn speed() {
    use std::time::{Duration, Instant};
    let gpus = gpus();
    let best = |f: &mut dyn FnMut()| -> Duration {
        f();
        (0..5)
            .map(|_| {
                let start = Instant::now();
                f();
                start.elapsed()
            })
            .min()
            .unwrap()
    };
    let ms = |d: Duration| format!("{:.2} ms", d.as_secs_f64() * 1000.0);
    let mut header = "| Patches | CPU |".to_owned();
    for gpu in &gpus {
        header.push_str(&format!(" {} |", label(gpu)));
    }
    println!("{header}");
    for half in [16, 50, 100, 200, 500, 1000] {
        let t = Topology::new((-half, half), (-half, half), true, true).unwrap();
        let mut n = Numbers(7);
        let old: Vec<f64> = (0..t.patch_count()).map(|_| n.model_value()).collect();
        let mut line = format!(
            "| {} | {} |",
            t.patch_count(),
            ms(best(&mut || {
                diffusion::diffuse(&old, &t, true, 0.5);
            }))
        );
        for gpu in &gpus {
            line.push_str(&format!(
                " {} |",
                ms(best(&mut || {
                    gpu.diffuse(&old, &t, true, 0.5).unwrap();
                }))
            ));
        }
        println!("{line}");
    }
}
