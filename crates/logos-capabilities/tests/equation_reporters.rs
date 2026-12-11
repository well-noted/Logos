//! The library reporters (`equations/catalog.jsonl`) on the native engine against NetLogo 7.0.4, bit
//! for bit: one generic check for every equation, so an equation costs a data entry, not a test.
//!
//! For each reporter of the catalog it reads `equations/golden/<id>.txt` (written on a machine
//! with NetLogo by `python tools/equations/golden.py <id>`: the case's arguments as NetLogo
//! literals, then the bits NetLogo reported, or `error`), opens a model that includes the library
//! file beside it, runs the reporter with the same literals and compares the bits. A reporter
//! that draws random numbers runs each case after `random-seed 42`, as the golden script does.
//! It prints one `PASS <id>` or `FAIL <id>` line per equation;
//! the test fails if any equation fails or has no golden file.

use std::path::{Path, PathBuf};

use logos_bridge_client::Bridge;
use logos_capabilities::equation::{EquationKind, call_argument, library_entries};
use logos_protocol::{NlValue, codes};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const SEED: u32 = 42;

/// What NetLogo reported for one case.
#[derive(Debug, Clone, PartialEq)]
enum Expected {
    Number(u64),
    List(Vec<u64>),
    Error,
}

struct Case {
    args: Vec<String>,
    expected: Expected,
    line: String,
}

struct Golden {
    file: String,
    reporter: String,
    uses_random: bool,
    cases: Vec<Case>,
}

fn hex(token: &str) -> Result<u64, String> {
    let t = token.trim();
    let digits = t
        .strip_prefix("0x")
        .ok_or_else(|| format!("`{t}` is not 0x<hex>"))?;
    u64::from_str_radix(digits, 16).map_err(|e| format!("`{t}`: {e}"))
}

fn parse_golden(text: &str) -> Result<Golden, String> {
    let mut g = Golden {
        file: String::new(),
        reporter: String::new(),
        uses_random: false,
        cases: Vec::new(),
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(h) = line.strip_prefix('#') {
            if let Some((k, v)) = h.split_once(':') {
                let v = v.trim().to_owned();
                match k.trim() {
                    "file" => g.file = v,
                    "reporter" => g.reporter = v,
                    "uses-random" => g.uses_random = v == "true",
                    _ => {}
                }
            }
            continue;
        }
        let (args, result) = line
            .split_once(" => ")
            .ok_or_else(|| format!("no ` => ` in `{line}`"))?;
        let result = result.trim();
        // `error: <NetLogo's message>`: the message is for people; any runtime error matches it.
        let expected = if result == "error" || result.starts_with("error:") {
            Expected::Error
        } else if let Some(items) = result.strip_prefix('[') {
            Expected::List(
                items
                    .trim_end_matches(']')
                    .split_whitespace()
                    .map(hex)
                    .collect::<Result<_, _>>()?,
            )
        } else {
            Expected::Number(hex(result)?)
        };
        g.cases.push(Case {
            args: args.split('|').map(|a| a.trim().to_owned()).collect(),
            expected,
            line: line.to_owned(),
        });
    }
    Ok(g)
}

/// The call as NetLogo saw it in the golden script (the same rule: `call_argument`).
fn call_text(reporter: &str, args: &[String]) -> String {
    let mut parts = vec![reporter.to_owned()];
    parts.extend(args.iter().map(|a| call_argument(a)));
    parts.join(" ")
}

/// The bits compared. A zero is compared without its sign: NetLogo 7.0.4 prints -0 as `0` and no
/// primitive shows the sign of a zero (division by zero is an error; `atan` folds the sign away),
/// so the golden file cannot record it. This is the one place the check is not bit for bit; it is
/// listed as a known gap in docs/equations-in-code.md.
fn bits(x: f64) -> u64 {
    if x == 0.0 { 0 } else { x.to_bits() }
}

fn model_text(code: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n    <view x=\"210\" wrappingAllowedX=\"false\" y=\"10\" frameRate=\"30.0\" minPycor=\"-5\" height=\"280\" showTickCounter=\"true\" patchSize=\"25.0\" fontSize=\"10\" wrappingAllowedY=\"false\" width=\"280\" tickCounterLabel=\"ticks\" maxPycor=\"5\" updateMode=\"1\" maxPxcor=\"5\" minPxcor=\"-5\"></view>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n"
    )
}

/// Runs one equation's golden cases on `bridge`; the problems found (none: it passes).
fn check(bridge: &Bridge, id: &str, golden: &Golden) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let lib = repo().join("equations/nls").join(&golden.file);
    std::fs::copy(&lib, dir.path().join(&golden.file)).unwrap();
    let model = dir.path().join("stub.nlogox");
    std::fs::write(
        &model,
        model_text(&format!(
            "__includes [ \"{}\" ]\n\nto setup\n  clear-all\n  reset-ticks\nend\n",
            golden.file
        )),
    )
    .unwrap();
    let opened = bridge.open(&model).unwrap();
    if !opened.compiled {
        return vec![format!(
            "{} does not compile on the native engine: {:?}",
            golden.file, opened.errors
        )];
    }
    let ws = opened.workspace;
    bridge.command(ws, "setup").unwrap();
    let mut bad = Vec::new();
    for case in &golden.cases {
        if golden.uses_random {
            bridge.command(ws, &format!("random-seed {SEED}")).unwrap();
        }
        let call = call_text(&golden.reporter, &case.args);
        let got = bridge
            .observe(ws, &[call.as_str()])
            .map_err(|e| format!("{e:?}"))
            .and_then(|r| {
                r.values
                    .into_iter()
                    .next()
                    .ok_or_else(|| "no value".to_owned())
            });
        let got = match got {
            Ok(Ok(NlValue::Number(x))) => Expected::Number(bits(x)),
            Ok(Ok(NlValue::List(items))) => {
                let nums: Option<Vec<u64>> = items
                    .iter()
                    .map(|v| match v {
                        NlValue::Number(x) => Some(bits(*x)),
                        _ => None,
                    })
                    .collect();
                match nums {
                    Some(n) => Expected::List(n),
                    None => {
                        bad.push(format!("{}: a list that is not all numbers", case.line));
                        continue;
                    }
                }
            }
            Ok(Ok(other)) => {
                bad.push(format!("{}: reported {other:?}", case.line));
                continue;
            }
            // Only a NetLogo runtime error (a math error, a division by zero ...) stands for
            // NetLogo's `error`; a compile error, a bridge failure or a timeout fails the case.
            Ok(Err(e)) if e.code == codes::RUNTIME_ERROR => Expected::Error,
            Ok(Err(e)) => {
                bad.push(format!(
                    "{id}: {}: the engine could not run it (code {}): {}",
                    case.line, e.code, e.message
                ));
                continue;
            }
            Err(e) => {
                bad.push(format!("{id}: {}: the bridge failed: {e}", case.line));
                continue;
            }
        };
        if got != case.expected {
            let show = |e: &Expected| match e {
                Expected::Number(b) => format!("{:e} (0x{b:016x})", f64::from_bits(*b)),
                Expected::List(v) => format!(
                    "[{}]",
                    v.iter()
                        .map(|b| format!("0x{b:016x}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
                Expected::Error => "error".into(),
            };
            bad.push(format!(
                "{id}: {call}: NetLogo {}, Logos {}",
                show(&case.expected),
                show(&got)
            ));
        }
    }
    let _ = bridge.dispose(ws);
    bad
}

#[test]
fn every_library_reporter_gives_netlogos_bits_on_the_native_engine() {
    let bridge = logos_native_bridge::start().unwrap();
    let mut failed = Vec::new();
    let mut checked = 0;
    for e in library_entries()
        .iter()
        .filter(|e| e.kind == EquationKind::Reporter)
    {
        let path = repo()
            .join("equations/golden")
            .join(format!("{}.txt", e.id));
        let golden = match std::fs::read_to_string(&path)
            .map_err(|err| {
                format!(
                    "{}: {err} (run tools/equations/golden.py {})",
                    path.display(),
                    e.id
                )
            })
            .and_then(|t| parse_golden(&t))
        {
            Ok(g) => g,
            Err(err) => {
                println!("FAIL {}: {err}", e.id);
                failed.push(e.id.clone());
                continue;
            }
        };
        let mut problems = Vec::new();
        if Some(&golden.file) != e.library_file.as_ref()
            || Some(&golden.reporter) != e.reporter.as_ref()
            || golden.uses_random != e.uses_random
        {
            problems.push(format!(
                "the golden file is for {} in {} (uses-random {}), the catalog says {:?} in {:?} ({}): run tools/equations/golden.py {}",
                golden.reporter,
                golden.file,
                golden.uses_random,
                e.reporter,
                e.library_file,
                e.uses_random,
                e.id
            ));
        }
        if golden.cases.is_empty() {
            problems.push("the golden file has no cases".into());
        }
        for c in &golden.cases {
            if c.args.len() != e.arguments.len() {
                problems.push(format!(
                    "{}: {} arguments, the reporter takes {}",
                    c.line,
                    c.args.len(),
                    e.arguments.len()
                ));
            }
        }
        if problems.is_empty() {
            problems = check(&bridge, &e.id, &golden);
        }
        checked += 1;
        if problems.is_empty() {
            println!("PASS {} ({} cases)", e.id, golden.cases.len());
        } else {
            println!("FAIL {} ({} cases)", e.id, golden.cases.len());
            for p in &problems {
                println!("  {p}");
            }
            failed.push(e.id.clone());
        }
    }
    assert!(
        checked >= 2,
        "the catalog has the logistic and Fermi reporters"
    );
    assert!(
        failed.is_empty(),
        "not the same bits as NetLogo: {failed:?}"
    );
}

#[test]
fn the_golden_parser_reads_numbers_lists_and_errors() {
    let g = parse_golden(
        "# file: eq-x.nls\n# reporter: f\n# uses-random: true\n1 | -2.5 | [1 2] => 0x3ff0000000000000\n0 | 0 | [] => [0x0000000000000000 0x4000000000000000]\n1 | 0 | [3] => error\n",
    )
    .unwrap();
    assert_eq!((g.file.as_str(), g.reporter.as_str()), ("eq-x.nls", "f"));
    assert!(g.uses_random);
    assert_eq!(g.cases.len(), 3);
    assert_eq!(g.cases[0].args, ["1", "-2.5", "[1 2]"]);
    assert_eq!(g.cases[0].expected, Expected::Number(1.0f64.to_bits()));
    assert_eq!(
        g.cases[1].expected,
        Expected::List(vec![0, 2.0f64.to_bits()])
    );
    assert_eq!(g.cases[2].expected, Expected::Error);
    assert_eq!(
        call_text("f", &["1".into(), "count turtles".into(), "[1 2]".into()]),
        "f 1 (count turtles) [1 2]"
    );
    assert_eq!(
        call_text("f", &["[x] of turtle 0".into(), "(a) + (b)".into()]),
        "f ([x] of turtle 0) ((a) + (b))"
    );
    let g = parse_golden("1 => error: Division by zero.\n").unwrap();
    assert_eq!(g.cases[0].expected, Expected::Error);
    assert_eq!(bits(-0.0), 0);
}
