//! A difference found by the cluster fuzz: NetLogo's
//! value of `3.14159 * 1.0E20 * -2147483648` came back one unit in the last place above the
//! engine's. It was not the engine: NetLogo 7.0.4 holds the same double (0xc62107d4fa03a7f1,
//! the IEEE product), but the bridge wrote it with Java 17's `Double.toString`, which gives
//! `-6.74651315372032E29`, the decimal exactly halfway to the next double, and that text reads
//! back as the next double. The bridge writes text that reads back (`bridge/.../Json.java`).
//!
//! This test keeps the engine's side of it: in every mode the product is that double, it shows
//! as NetLogo shows it, and the comparisons NetLogo answered (through its bridge,
//! Java 17.0.2, 2026-12-06; booleans and text travel exactly) come out the same.

// 3.14159 is the fuzz program's literal, not an approximation of pi.
#![allow(clippy::approx_constant)]

mod common;

use common::with_big_stack;
use logos_engine_native::{Interface, Model, Topology, Value};

const CODE: &str = "globals [ res ]
turtles-own [ val ]
patches-own [ pv ]
to setup [ n ]
  clear-all
  crt n [ setxy random-xcor random-ycor set val random 100 ]
  ask patches [ set pv random 50 ]
  set res 0
end";

const PROGRAM: &str = "random-seed 1942571480 setup 1 ask patch 0 0 [ set res (map [ q_ -> q_ * -2147483648 ] (map [ q_ -> q_ * 1.0E20 ] (list 3.14159 359.9 15))) ]";

/// (reporter, NetLogo 7.0.4's answer as `(word ...)` shows it).
const ANSWERS: &[(&str, &str)] = &[
    (
        "res",
        "[-6.74651315372032E29 -7.728793649152E31 -3.221225472E30]",
    ),
    ("item 0 res = -6.746513153720319E29", "true"),
    ("item 0 res = -6.74651315372032E29", "false"),
    ("(3.14159 * 1.0E20) = 3.1415899999999997E20", "true"),
    ("(3.14159 * 1.0E20) - 3.14159E20", "-65536"),
    ("-6.746513153720319E29 = -6.74651315372032E29", "false"),
    ("(word 1.024E26 \" \" 8.388608E29)", "1.024E26 8.388608E29"),
];

/// The bits of each item of `res`, then each answer, one per line.
fn results() -> String {
    let topology = Topology::new((-5, 5), (-5, 5), true, true).unwrap();
    let mut m = Model::new(
        common::language(),
        &[CODE],
        &Interface::default(),
        topology,
        0,
    )
    .unwrap();
    m.run(PROGRAM).unwrap();
    let mut out = String::new();
    match m.report("res").unwrap() {
        Value::List(items) => {
            for v in items.iter() {
                match v {
                    Value::Number(x) => out.push_str(&format!("{:016x}\n", x.to_bits())),
                    other => out.push_str(&format!("{other:?}\n")),
                }
            }
        }
        other => out.push_str(&format!("{other:?}\n")),
    }
    for (reporter, _) in ANSWERS {
        match m.report(&format!("(word ({reporter}))")) {
            Ok(Value::String(s)) => out.push_str(&format!("{s}\n")),
            other => out.push_str(&format!("{other:?}\n")),
        }
    }
    out
}

/// What every mode must write: the IEEE products, then NetLogo's answers.
fn wanted() -> String {
    let mut want = String::new();
    for x in [3.14159f64, 359.9, 15.0] {
        want.push_str(&format!(
            "{:016x}\n",
            (x * 1.0E20 * -2147483648.0).to_bits()
        ));
    }
    for (_, answer) in ANSWERS {
        want.push_str(answer);
        want.push('\n');
    }
    want
}

#[test]
fn product_is_netlogos_double() {
    assert_eq!(
        (3.14159f64 * 1.0E20 * -2147483648.0).to_bits(),
        0xc621_07d4_fa03_a7f1
    );
    let got = with_big_stack(results);
    assert_eq!(got, wanted());
}

/// Written by the child.
#[test]
fn child_writes_the_results() {
    let Some(path) = std::env::var_os("LOGOS_SOL12_OUT") else {
        return;
    };
    let s = with_big_stack(results);
    std::fs::write(path, s).unwrap();
}

fn child(name: &str, env: &[(&str, &str)]) -> String {
    let out = std::env::temp_dir().join(format!("logos-sol12-{}-{name}.txt", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "child_writes_the_results", "--test-threads", "1"])
        .env("LOGOS_SOL12_OUT", &out);
    for name in [
        "LOGOS_JIT",
        "LOGOS_NATIVE_CLOSURES",
        "LOGOS_JIT_WARM",
        "LOGOS_JIT_SYNC",
        "LOGOS_JIT_LEAST",
        "LOGOS_INLINE_LAMBDAS",
    ] {
        command.env_remove(name);
    }
    command.envs(env.iter().copied());
    let ran = command.output().unwrap();
    assert!(
        ran.status.success(),
        "the child {name} failed:\n{}\n{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    let wrote = std::fs::read_to_string(&out).unwrap_or_else(|e| panic!("the child {name}: {e}"));
    let _ = std::fs::remove_file(&out);
    wrote
}

#[test]
fn every_mode_gives_netlogos_answers() {
    let want = wanted();
    assert_eq!(
        child("tree", &[("LOGOS_NATIVE_CLOSURES", "0")]),
        want,
        "tree"
    );
    assert_eq!(
        child("closures", &[("LOGOS_NATIVE_CLOSURES", "1")]),
        want,
        "closures"
    );
    #[cfg(feature = "jit")]
    assert_eq!(
        child(
            "jit",
            &[
                ("LOGOS_NATIVE_CLOSURES", "1"),
                ("LOGOS_JIT", "1"),
                ("LOGOS_JIT_WARM", "0"),
                ("LOGOS_JIT_SYNC", "1"),
                ("LOGOS_JIT_LEAST", "1"),
            ],
        ),
        want,
        "jit"
    );
}
