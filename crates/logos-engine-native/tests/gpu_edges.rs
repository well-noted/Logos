//! GPU diffusion: edge values, odd worlds and the fallbacks,
//! on every GPU wgpu finds. Needs the `gpu` feature:
//!
//! ```text
//! cargo test -p logos-engine-native --features gpu --test gpu_edges -- --nocapture
//! ```
//!
//! A value the GPU takes must give the CPU's bits; a value it does not take (NaN, infinity,
//! 2^1020 or more in size) must come back as a fallback, never as a different number.

#![cfg(feature = "gpu")]

mod common;

use std::sync::Arc;

use logos_engine_native::Topology;
use logos_engine_native::diffusion;
use logos_engine_native::gpu::{Fallback, Gpu};

fn gpus() -> Vec<Arc<Gpu>> {
    common::open_gpus()
}

fn two(e: i32) -> f64 {
    2f64.powi(e)
}

/// Values the GPU takes: zeros of both signs, subnormals, the smallest normal numbers, ones
/// next to 2^1020, large values of both signs.
fn taken() -> Vec<f64> {
    let below = f64::from_bits(two(1020).to_bits() - 1);
    vec![
        0.0,
        -0.0,
        5e-324,
        -5e-324,
        f64::MIN_POSITIVE / 2.0,
        f64::MIN_POSITIVE,
        -f64::MIN_POSITIVE,
        1.0,
        -1.0,
        0.1,
        1.0 / 3.0,
        two(-1022),
        two(52),
        two(53) + 2.0,
        two(1000),
        -two(1000),
        two(1019),
        -two(1019),
        below,
        -below,
        1e300,
        -1e300,
    ]
}

/// Values the GPU must hand back to the CPU.
fn refused() -> Vec<f64> {
    vec![
        two(1020),
        -two(1020),
        two(1021),
        1.5e308,
        f64::MAX,
        f64::MIN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        -f64::NAN,
        f64::from_bits(0x7FF0_0000_0000_0001),
    ]
}

fn worlds() -> Vec<Topology> {
    let mut out = Vec::new();
    // Not square, one patch wide, one patch tall, and with the origin off the middle.
    for (xs, ys) in [
        ((-3, 4), (-1, 1)),
        ((0, 0), (-4, 5)),
        ((-6, 0), (0, 2)),
        ((0, 1), (0, 1)),
        ((-2, 7), (-5, 0)),
    ] {
        for (wx, wy) in [(true, true), (false, false), (true, false), (false, true)] {
            out.push(Topology::new(xs, ys, wx, wy).unwrap());
        }
    }
    out
}

fn bits(v: &[f64]) -> Vec<u64> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// Every taken value, alone and next to every other, in every world, with several amounts: the
/// GPU gives the CPU's bits, including the sign of zero.
#[test]
#[ignore = "slow: about 16 minutes in a debug build, 484,000 diffusions on 5 adapters"]
fn special_values_give_the_cpus_bits() {
    let gpus = gpus();
    let values = taken();
    let mut compared = 0u64;
    for t in worlds() {
        let n = t.patch_count();
        for (a, &x) in values.iter().enumerate() {
            for (b, &y) in values.iter().enumerate() {
                // x on even patches, y on odd ones, the rest cycling through the values.
                let old: Vec<f64> = (0..n)
                    .map(|i| match i % 3 {
                        0 => x,
                        1 => y,
                        _ => values[(i + a + b) % values.len()],
                    })
                    .collect();
                for amount in [0.0, 1.0, 0.5, 1.0 / 3.0, 0.999999] {
                    for eight in [true, false] {
                        let cpu = diffusion::diffuse(&old, &t, eight, amount);
                        for gpu in &gpus {
                            match gpu.diffuse(&old, &t, eight, amount) {
                                Ok(ours) => {
                                    assert_eq!(
                                        bits(&ours),
                                        bits(&cpu),
                                        "{}: {t:?} x {x:e} y {y:e} amount {amount} eight {eight}",
                                        gpu.adapter().name
                                    );
                                    compared += 1;
                                }
                                Err(Fallback::LargeValue) => {
                                    // The CPU result is never refused, but a result that
                                    // reaches 2^1020 may send the next diffusion there.
                                }
                                Err(e) => panic!("{}: {e:?}", gpu.adapter().name),
                            }
                        }
                    }
                }
            }
        }
    }
    println!("{compared} diffusions compared");
    assert!(compared > 0 || gpus.is_empty());
}

/// A value the GPU does not take is handed back, wherever it sits and however many of the
/// other patches are ordinary.
#[test]
fn refused_values_fall_back_wherever_they_are() {
    let gpus = gpus();
    for t in worlds() {
        let n = t.patch_count();
        for bad in refused() {
            for at in [0, n / 2, n - 1] {
                let mut old: Vec<f64> = (0..n).map(|i| i as f64 * 0.37 - 3.0).collect();
                old[at] = bad;
                for gpu in &gpus {
                    for eight in [true, false] {
                        match gpu.diffuse(&old, &t, eight, 0.5) {
                            Err(Fallback::LargeValue) => {}
                            other => panic!(
                                "{}: {bad:e} at patch {at} of {t:?}: {:?}",
                                gpu.adapter().name,
                                other.map(|v| v.len())
                            ),
                        }
                    }
                }
            }
        }
    }
}

/// Twelve diffusions in a row from values near 2^1019 (where a result can reach 2^1020 and
/// the next diffusion falls back): the chain of CPU results is the same whichever side runs.
#[test]
fn a_chain_near_the_limit_stays_the_same() {
    let gpus = gpus();
    let t = Topology::new((-4, 5), (-2, 3), true, false).unwrap();
    let n = t.patch_count();
    let start: Vec<f64> = (0..n)
        .map(|i| match i % 4 {
            0 => two(1019),
            1 => -two(1019),
            2 => f64::from_bits(two(1019).to_bits() + i as u64),
            _ => 1.0,
        })
        .collect();
    for gpu in &gpus {
        let mut cpu = start.clone();
        let mut mixed = start.clone();
        for step in 0..12 {
            cpu = diffusion::diffuse(&cpu, &t, true, 0.9);
            mixed = match gpu.diffuse(&mixed, &t, true, 0.9) {
                Ok(v) => v,
                Err(Fallback::LargeValue) => diffusion::diffuse(&mixed, &t, true, 0.9),
                Err(e) => panic!("{e:?}"),
            };
            assert_eq!(
                bits(&cpu),
                bits(&mixed),
                "{}: step {step}",
                gpu.adapter().name
            );
        }
    }
}
