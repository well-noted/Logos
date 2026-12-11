//! Bit-identity cases of the speed paths, against NetLogo 7.0.4's own values and error texts. `data/speed_risk_code.nls` (made
//! from `data/speed_risk.src` by `data/speed_risk_gen.py`) is the program that ran as a model's
//! setup in NetLogo through the bridge (the equality tool, `--dump-step 0`), and
//! `data/speed_risk_netlogo.txt` is its `out` from the exported world. Each `r1` .. `r9` marker in
//! `out` starts the notes for one risk:
//!
//! 1. `[ v ] of myself` in `compare_general`, for a breed-own variable on another breed and a
//!    patch variable read through a turtle;
//! 2. `set L lput x L` with locals around the call (the `k` programs; `in_place_lists.rs` runs
//!    again in machine code);
//! 3. `end1` and `end2` through `var_value`, for undirected, directed and re-bred links;
//! 4. `one-of` of a one-item list and the random numbers drawn after it, and `item` in a table;
//! 5. the constant string or list skip arm of `set` for turtle, patch and link variables;
//! 6. `set thickness -0.0` (NetLogo can't print a negative zero apart from zero, so the bits are
//!    compared between the ways the engine sets it);
//! 7. `in-radius` in tiny wrapping worlds;
//! 8. `set L replace-item n L (runresult "length L")` and its kin;
//! 9. what else the diffs hold: memoized `sin` and `cos`, `2 ^ n`, `word`, the errors of the
//!    list reporters.
//!
//! Whether the tree or the closures run a model is fixed for a process by its environment, so
//! the test runs itself again as child processes, one for each way, and each child compares
//! `out` with NetLogo's, three rounds (so code compiled after warming up is checked too).
//! `LOGOS_RISK_REPORT_DIR` names a folder where every way's list of differences is written.

mod common;

use common::with_big_stack;
use logos_engine_native::{Interface, Model, Topology, Value};

const CODE: &str = include_str!("data/speed_risk_code.nls");
const NETLOGO: &str = include_str!("data/speed_risk_netlogo.txt");
/// NetLogo's `out2`: what the engine is known to do differently (see `known_divergences`).
const NETLOGO2: &str = include_str!("data/speed_risk_netlogo2.txt");
/// Where a child's list of differences from `out` ends and that of `out2` begins.
const KNOWN: &str = "== known divergences ==";

/// The items of a list as NetLogo writes it, at its top level.
fn items(text: &str) -> Vec<String> {
    let inner = text.get(1..text.len().saturating_sub(1)).unwrap_or("");
    let (mut out, mut cur, mut depth, mut quoted, mut escaped) =
        (Vec::new(), String::new(), 0, false, false);
    for ch in inner.chars() {
        if quoted {
            cur.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                quoted = false;
            }
            continue;
        }
        match ch {
            '"' => quoted = true,
            '[' => depth += 1,
            ']' => depth -= 1,
            ' ' if depth == 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn model() -> Model {
    let topology = Topology::new((0, 19), (0, 19), true, true).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let mut m = Model::new(common::language(), &[CODE], &interface, topology, 0)
        .unwrap_or_else(|e| panic!("the code doesn't compile: {e}"));
    // The shapes the probe model has: "x" is a turtle shape and no link shape.
    m.set_shapes(["default", "x"].map(String::from));
    m.set_link_shapes(["default"].map(String::from));
    m
}

/// The native engine's `out` after `setup`, written as NetLogo's exported world writes it.
fn native(m: &mut Model) -> Result<(Vec<String>, Vec<String>), String> {
    m.run("setup").map_err(|e| format!("setup stopped: {e}"))?;
    let mut both = Vec::new();
    for name in ["out", "out2"] {
        let out = m.report(name).map_err(|e| e.to_string())?;
        both.push(items(&logos_engine_native::dump::dump(
            m.world(),
            &out,
            true,
        )));
    }
    let second = both.pop().unwrap();
    Ok((both.pop().unwrap(), second))
}

/// The differences of `got` from `want`, one line each, from round `round`.
fn differences(round: usize, want: &[String], got: &[String]) -> Vec<String> {
    let mut report = Vec::new();
    if got.len() != want.len() {
        report.push(format!(
            "round {round}: {} items, NetLogo {}",
            got.len(),
            want.len()
        ));
    }
    for i in 0..got.len().min(want.len()) {
        if got[i] != want[i] {
            report.push(format!(
                "round {round}: {} item {i}: native {}, NetLogo {}",
                risk_of(want, i),
                got[i],
                want[i]
            ));
        }
    }
    report
}

/// The risk (`r1` .. `r9`, with `r3-dead` and its kin) whose notes item `i` of `out` is among.
fn risk_of(want: &[String], i: usize) -> String {
    let is_marker = |s: &str| {
        s.strip_prefix("\"r")
            .and_then(|r| r.strip_suffix('"'))
            .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()) && !r.contains(' '))
    };
    (0..=i)
        .rev()
        .find(|j| is_marker(&want[*j]))
        .map(|j| want[j].trim_matches('"').to_string())
        .unwrap_or_else(|| "before r1".into())
}

fn bits_of(m: &mut Model, procedure: &str) -> String {
    m.run("six-world").unwrap();
    m.run(procedure).unwrap();
    match m.report("sort [ thickness ] of links").unwrap() {
        Value::List(items) => items
            .iter()
            .map(|v| match v {
                Value::Number(x) => format!("{:016x}", x.to_bits()),
                other => format!("{other:?}"),
            })
            .collect::<Vec<_>>()
            .join(" "),
        other => format!("{other:?}"),
    }
}

/// As a child process: writes the ways the native engine's `out` parts from NetLogo's, one per
/// item, to the file `LOGOS_RISK_OUT` names; its first line holds the thickness bits.
#[test]
fn child_writes_its_differences() {
    let Some(path) = std::env::var_os("LOGOS_RISK_OUT") else {
        return;
    };
    with_big_stack(move || {
        let want = items(NETLOGO.trim());
        let want2 = items(NETLOGO2.trim());
        let mut m = model();
        let mut report = Vec::new();
        let mut known = Vec::new();
        for round in 0..3 {
            match native(&mut m) {
                Err(e) => report.push(format!("round {round}: {e}")),
                Ok((got, got2)) => {
                    if round == 0
                        && let Some(file) = std::env::var_os("LOGOS_RISK_NATIVE")
                    {
                        std::fs::write(&file, got.join("\n")).unwrap();
                        std::fs::write(format!("{}.2", file.to_string_lossy()), got2.join("\n"))
                            .unwrap();
                    }
                    report.extend(differences(round, &want, &got));
                    known.extend(differences(round, &want2, &got2));
                }
            }
        }
        let bits: Vec<String> = ["six-a", "six-b", "six-c"]
            .iter()
            .map(|p| bits_of(&mut m, p))
            .collect();
        let mut text = format!("bits {} | {} | {}\n", bits[0], bits[1], bits[2]);
        // -0.0 as the shortcut sets it and as the general path sets it are the same bits.
        if bits[0] != bits[1] {
            text.push_str(&format!(
                "risk 6: thickness -0.0 set directly {} against by runresult {}\n",
                bits[0], bits[1]
            ));
        }
        text.push_str(&report.join("\n"));
        text.push_str(&format!("\n{KNOWN}\n{}", known.join("\n")));
        std::fs::write(path, text).unwrap();
    });
}

/// Runs this test program again as a child with this environment: what it wrote.
fn child(name: &str, env: &[(&str, &str)]) -> String {
    let out = std::env::temp_dir().join(format!("logos-risk-{}-{name}.txt", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let exe = std::env::current_exe().unwrap();
    let runner = std::env::var("LOGOS_TEST_RUNNER").unwrap_or_default();
    let mut words = runner.split_whitespace();
    let mut command = match words.next() {
        Some(program) => {
            let mut command = std::process::Command::new(program);
            command.args(words).arg(&exe);
            command
        }
        None => std::process::Command::new(&exe),
    };
    command
        .args([
            "--exact",
            "child_writes_its_differences",
            "--test-threads",
            "1",
        ])
        .env("LOGOS_RISK_OUT", &out);
    for name in [
        "LOGOS_JIT",
        "LOGOS_NATIVE_CLOSURES",
        "LOGOS_JIT_WARM",
        "LOGOS_JIT_SYNC",
        "LOGOS_JIT_SET",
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
    let wrote = std::fs::read_to_string(&out)
        .unwrap_or_else(|e| panic!("the child {name} wrote nothing: {e}"));
    let _ = std::fs::remove_file(&out);
    if let Some(dir) = std::env::var_os("LOGOS_RISK_REPORT_DIR") {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(
            std::path::Path::new(&dir).join(format!("{name}.txt")),
            &wrote,
        );
    }
    wrote
}

/// A child's differences from `out` (which must be none) and from `out2` (the known ones).
fn check(name: &str, env: &[(&str, &str)]) -> String {
    let wrote = child(name, env);
    let (bits, rest) = wrote.split_once('\n').unwrap_or((&wrote, ""));
    let (differences, known) = rest.split_once(KNOWN).unwrap_or((rest, ""));
    assert!(
        NETLOGO.trim().len() > 2,
        "NetLogo's values are not recorded yet (data/speed_risk_netlogo.txt)"
    );
    assert!(
        differences.trim().is_empty(),
        "{name}: {bits}\nthe native engine parts from NetLogo:\n{differences}"
    );
    known.trim().to_string()
}

/// What the tree's child lists as known differences from NetLogo.
fn known_of_tree() -> String {
    static KNOWN_OF_TREE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    KNOWN_OF_TREE
        .get_or_init(|| {
            let wrote = child("tree-known", TREE);
            let rest = wrote.split_once('\n').map_or("", |(_, rest)| rest);
            rest.split_once(KNOWN)
                .map_or("", |(_, k)| k)
                .trim()
                .to_string()
        })
        .clone()
}

const TREE: &[(&str, &str)] = &[("LOGOS_NATIVE_CLOSURES", "0")];
const CLOSURES: &[(&str, &str)] = &[("LOGOS_NATIVE_CLOSURES", "1"), ("LOGOS_JIT", "0")];
#[cfg(feature = "jit")]
const AT_ONCE: &[(&str, &str)] = &[
    ("LOGOS_NATIVE_CLOSURES", "1"),
    ("LOGOS_JIT", "1"),
    ("LOGOS_JIT_WARM", "0"),
    ("LOGOS_JIT_SYNC", "1"),
];

#[test]
fn the_tree_gives_netlogos_values() {
    let known = check("tree", TREE);
    // Where the engine still parts from NetLogo it does so in the same words in every way it
    // runs: the other tests compare their known differences with these.
    if let Some(dir) = std::env::var_os("LOGOS_RISK_REPORT_DIR") {
        let _ = std::fs::write(std::path::Path::new(&dir).join("known-tree.txt"), &known);
    }
}

/// The words of NetLogo's own for what `known_divergences_are_the_same_in_every_way` lists:
/// the dead link's breed in "That bond is dead.", "OF expected input to be a link agentset or
/// link", the element number of an index past an int ("2,147,483,647"), `set shape` with a
/// shape no model has, the texts of `set breed` to a string, of `die` run by a patch and of
/// `set breed` of a link, and the order of the turtles `in-radius` finds in worlds 4 and 5
/// patches wide and 2 high. Every one is NetLogo's.
#[test]
fn known_divergences_are_gone() {
    let known = check("known", TREE);
    assert!(known.is_empty(), "{known}");
}

#[test]
fn the_closures_give_netlogos_values() {
    let known = check("closures", CLOSURES);
    assert_eq!(
        known,
        known_of_tree(),
        "the closures part from NetLogo as the tree does"
    );
}

#[test]
fn the_default_environment_gives_netlogos_values() {
    let known = check("default", &[]);
    assert_eq!(
        known,
        known_of_tree(),
        "the default way parts from NetLogo as the tree does"
    );
}

#[cfg(feature = "jit")]
#[test]
fn machine_code_gives_netlogos_values() {
    let known = check("at-once", AT_ONCE);
    assert_eq!(
        known,
        known_of_tree(),
        "machine code parts from NetLogo as the tree does"
    );
}

/// A negative zero thickness is the same bits however it is set, in every way the engine runs.
#[test]
fn thickness_bits_are_the_same_in_every_way() {
    #[allow(unused_mut)]
    let mut ways: Vec<(&str, &[(&str, &str)])> =
        vec![("bits-tree", TREE), ("bits-closures", CLOSURES)];
    #[cfg(feature = "jit")]
    ways.push(("bits-at-once", AT_ONCE));
    let mut seen: Vec<(String, String)> = Vec::new();
    for (name, env) in &ways {
        let wrote = child(name, env);
        let first = wrote.lines().next().unwrap_or("").to_string();
        seen.push((name.to_string(), first));
    }
    for (name, bits) in &seen {
        assert_eq!(bits, &seen[0].1, "{name} against {}", seen[0].0);
    }
    // -0.0 set directly and by runresult are the same, and `0 - 0` is +0.0.
    let parts: Vec<&str> = seen[0].1.trim_start_matches("bits ").split(" | ").collect();
    assert_eq!(parts[0], parts[1], "{}", seen[0].1);
}
