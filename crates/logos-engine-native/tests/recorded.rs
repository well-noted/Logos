//! The random number sequences recorded from NetLogo 7.0.4
//! (`corpus/reference/conformance/random.json`, format in that folder's `README.md`), made
//! again on the engine and compared bit for bit.
//!
//! Each sequence runs in a blank 33 by 33 wrapping world as `clear-all`, `random-seed <seed>`,
//! then its commands. `reproduce` does what each sequence's commands do with the engine's
//! functions. Sequences of primitives the engine doesn't have are listed as not
//! reproduced, not as failures.
//!
//! `LOGOS_CONFORMANCE_DIR` reads the recordings from another folder. A file recorded with the
//! mock bridge holds pretend values; it is refused unless `LOGOS_CONFORMANCE_ALLOW_MOCK` is set,
//! and then the comparison is printed but not required to match.

use std::collections::BTreeSet;
use std::path::PathBuf;

use logos_engine_native::random::{self, ShuffledOrder};
use logos_engine_native::world::TurtleVar;
use logos_engine_native::{Agent, AgentSet, BreedId, Layout, PatchId, Topology, Value, World};
use logos_protocol::NlValue;
use serde_json::{Value as Json, json};

/// The blank model's world after `clear-all` and `random-seed <seed>`.
fn blank_world(seed: i64) -> World {
    let structure = logos_syntax::structure_of(["globals [ result ]"]);
    let layout = Layout::new(&structure, &[]).unwrap();
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    let mut w = World::new(topology, layout, 0);
    w.clear_all();
    let seed = random::seed(seed as f64).expect("a recorded seed is in range");
    w.rng().set_seed(seed);
    w
}

fn number(n: f64) -> Value {
    Value::Number(n)
}

fn numbers(items: impl IntoIterator<Item = f64>) -> Value {
    Value::list(items.into_iter().map(Value::Number).collect())
}

/// `n-values n [ ... ]`: the reporter run `n` times in order.
fn n_values(w: &mut World, n: usize, mut each: impl FnMut(&mut World) -> Value) -> Value {
    Value::list((0..n).map(|_| each(w)).collect())
}

/// The recorded sequences of primitives the engine doesn't have.
const LATER: [&str; 5] = [
    "random-exponential",
    "random-poisson",
    "random-xcor",
    "random-pxcor",
    "shuffle",
];

fn who(agent: Agent) -> f64 {
    match agent {
        Agent::Turtle(w) => w.0 as f64,
        _ => unreachable!("only turtles here"),
    }
}

fn whos(agents: &[Agent]) -> Value {
    numbers(agents.iter().map(|a| who(*a)))
}

fn coords(w: &World, p: PatchId) -> Value {
    let (x, y) = w.topology().patch_coords(p);
    numbers([f64::from(x), f64::from(y)])
}

/// `[ ... ] of <agentset>`: the members in the shuffled order `of` visits them.
fn of_order(w: &mut World, members: Vec<Agent>) -> Vec<Agent> {
    random::shuffled(w.rng(), members)
}

/// What a sequence's commands leave in `result`, made with the engine, or `None` when the
/// engine doesn't have its primitives.
fn reproduce(name: &str, seed: i64) -> Option<NlValue> {
    let mut w = blank_world(seed);
    let random_of =
        |bound: f64| move |w: &mut World| number(random::random(w.rng(), bound).unwrap());
    let value = match name {
        "random-100" => n_values(&mut w, 1000, random_of(100.0)),
        "random-7" => n_values(&mut w, 1000, random_of(7.0)),
        "random-2^31" => n_values(&mut w, 1000, random_of(2_147_483_648.0)),
        "random-1e12" => n_values(&mut w, 1000, random_of(1e12)),
        "random-negative" => n_values(&mut w, 1000, random_of(-50.0)),
        "random-float" => n_values(&mut w, 1000, |w| number(random::random_float(w.rng(), 1.0))),
        "random-normal" => n_values(&mut w, 1000, |w| {
            number(random::random_normal(w.rng(), 0.0, 1.0).unwrap())
        }),
        "random-gamma-mixed" => n_values(&mut w, 500, |w| {
            let rng = w.rng();
            numbers([
                random::random_gamma(rng, 0.7, 1.0).unwrap(),
                random::random_normal(rng, 0.0, 1.0).unwrap(),
                random::random_gamma(rng, 4.0, 2.0).unwrap(),
                random::random_normal(rng, 0.0, 1.0).unwrap(),
                random::random_float(rng, 1.0),
            ])
        }),
        "random-gamma-errors" => {
            // Each pair through `carefully`, then five `random-float 1`: an error draws nothing.
            let pairs = [
                (0.0, 1.0),
                (1.0, 0.0),
                (-1.0, 1.0),
                (1.0, -0.5),
                (0.0, 0.0),
                (1e-300, 1.0),
                (1e-300, 1e300),
            ];
            let mut items: Vec<Value> = pairs
                .into_iter()
                .map(|(a, l)| match random::random_gamma(w.rng(), a, l) {
                    Ok(x) => number(x),
                    Err(e) => Value::string(&e.to_string()),
                })
                .collect();
            items.push(n_values(&mut w, 5, |w| {
                number(random::random_float(w.rng(), 1.0))
            }));
            Value::list(items)
        }
        gamma if gamma.starts_with("random-gamma") => {
            let (alpha, lambda) = match gamma {
                "random-gamma" => (2.0, 0.5),
                "random-gamma-0.05" => (0.05, 2.0),
                "random-gamma-0.5" => (0.5, 1.0),
                "random-gamma-0.99" => (0.99, 3.0),
                "random-gamma-1" => (1.0, 1.0),
                "random-gamma-1.5" => (1.5, 0.2),
                "random-gamma-3.686" => (3.686, 1.0),
                "random-gamma-7" => (7.0, 4.0),
                "random-gamma-13.022" => (13.022, 1.0),
                "random-gamma-50" => (50.0, 0.1),
                "random-gamma-1e6" => (1e6, 1000.0),
                _ => return None,
            };
            n_values(&mut w, 1000, |w| {
                number(random::random_gamma(w.rng(), alpha, lambda).unwrap())
            })
        }
        // `one-of range 10` and `n-of 3 range 10`: the list's items are their positions.
        "one-of-list" => n_values(&mut w, 1000, |w| {
            number(random::one_of(w.rng(), 10).unwrap() as f64)
        }),
        "n-of-list" => n_values(&mut w, 200, |w| {
            numbers(
                random::n_of(w.rng(), 3, 10)
                    .unwrap()
                    .into_iter()
                    .map(|i| i as f64),
            )
        }),
        "create-turtles" => {
            let made = w.create_turtles(20, BreedId::TURTLES);
            Value::list(
                made.into_iter()
                    .map(|t| {
                        let get = |v| w.get_turtle(t, v).unwrap();
                        Value::list(vec![
                            get(TurtleVar::Who),
                            get(TurtleVar::Color),
                            get(TurtleVar::Heading),
                            get(TurtleVar::Xcor),
                            get(TurtleVar::Ycor),
                        ])
                    })
                    .collect(),
            )
        }
        "of-order" => {
            w.create_turtles(20, BreedId::TURTLES);
            n_values(&mut w, 20, |w| {
                let members = w.members(&AgentSet::Turtles);
                whos(&of_order(w, members))
            })
        }
        "ask-order" => {
            // `repeat 20 [ ... ask turtles [ set visited lput who visited ] ... ]`. The agents'
            // code draws nothing, so only the order's own draws happen.
            w.create_turtles(20, BreedId::TURTLES);
            n_values(&mut w, 20, |w| {
                let members = w.members(&AgentSet::Turtles);
                let mut order = ShuffledOrder::new(members, w.rng(), |_| true);
                let mut visited = Vec::new();
                while let Some(a) = order.next(w.rng(), |_| true) {
                    visited.push(a);
                }
                whos(&visited)
            })
        }
        "one-of-turtles" => {
            w.create_turtles(20, BreedId::TURTLES);
            n_values(&mut w, 200, |w| {
                let members = w.members(&AgentSet::Turtles);
                let i = random::one_of(w.rng(), members.len()).unwrap();
                number(who(members[i]))
            })
        }
        "n-of-turtles" => {
            // `[who] of n-of 5 turtles`: n-of chooses in who order, then `of` shuffles them.
            w.create_turtles(20, BreedId::TURTLES);
            n_values(&mut w, 100, |w| {
                let members = w.members(&AgentSet::Turtles);
                let chosen: Vec<Agent> = random::n_of(w.rng(), 5, members.len())
                    .unwrap()
                    .into_iter()
                    .map(|i| members[i])
                    .collect();
                whos(&of_order(w, chosen))
            })
        }
        "one-of-patches" => n_values(&mut w, 200, |w| {
            let count = w.patch_count();
            let i = random::one_of(w.rng(), count).unwrap();
            coords(w, PatchId(i as u32))
        }),
        "patches-of-order" => n_values(&mut w, 3, |w| {
            let members = w.members(&AgentSet::Patches);
            let order = of_order(w, members);
            Value::list(
                order
                    .into_iter()
                    .map(|a| match a {
                        Agent::Patch(p) => coords(w, p),
                        _ => unreachable!("only patches here"),
                    })
                    .collect(),
            )
        }),
        _ => return None,
    };
    Some(w.to_protocol(&value))
}

/// Where two values first differ, with numbers compared bit for bit.
fn first_difference(recorded: &NlValue, engine: &NlValue, at: &str) -> Option<String> {
    match (recorded, engine) {
        (NlValue::Number(a), NlValue::Number(b)) if a.to_bits() == b.to_bits() => None,
        (NlValue::List(a), NlValue::List(b)) => {
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                if let Some(d) = first_difference(x, y, &format!("{at}[{i}]")) {
                    return Some(d);
                }
            }
            (a.len() != b.len())
                .then(|| format!("{at}: recorded {} items, engine {}", a.len(), b.len()))
        }
        (a, b) if a == b && !matches!(a, NlValue::Number(_)) => None,
        (a, b) => Some(format!(
            "{at}: recorded {}, engine {}",
            short(&format!("{a:?}")),
            short(&format!("{b:?}"))
        )),
    }
}

/// The start of a long value, for messages.
fn short(text: &str) -> String {
    match text.char_indices().nth(80) {
        Some((cut, _)) => format!("{}...", &text[..cut]),
        None => text.to_owned(),
    }
}

#[derive(Debug, Default)]
struct Report {
    matched: Vec<String>,
    mismatched: Vec<String>,
    not_reproduced: BTreeSet<String>,
}

fn compare(file: &Json) -> Report {
    let mut report = Report::default();
    let sequences = file["sequences"]
        .as_array()
        .expect("random.json has a sequences list");
    for s in sequences {
        let name = s["name"].as_str().expect("a sequence has a name");
        let seed = s["seed"]
            .as_i64()
            .expect("a sequence has a whole-number seed");
        let label = format!("{name} (seed {seed})");
        let recorded = NlValue::from_json(&s["value"])
            .unwrap_or_else(|e| panic!("{label}: the recorded value doesn't decode: {e}"));
        match reproduce(name, seed) {
            None => {
                report.not_reproduced.insert(name.to_owned());
            }
            Some(engine) => match first_difference(&recorded, &engine, "value") {
                None => report.matched.push(label),
                Some(d) => report.mismatched.push(format!("{label}: {d}")),
            },
        }
    }
    report
}

fn recordings() -> PathBuf {
    std::env::var_os("LOGOS_CONFORMANCE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/reference/conformance")
        })
        .join("random.json")
}

/// Against the committed recording, made on Windows with NetLogo 7.0.4 on 2026-10-26.
#[test]
fn reproduces_the_recorded_sequences() {
    let path = recordings();
    if !path.is_file() {
        // The recordings aren't published with the source (`corpus/reference/README.md`).
        eprintln!(
            "skipped: reproduces_the_recorded_sequences: NetLogo 7.0.4's recordings \
             (corpus/reference/conformance) aren't in this tree; they aren't published yet"
        );
        return;
    }
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let file: Json = serde_json::from_str(&text).expect("random.json is JSON");
    let source = file["netlogo"].as_str().unwrap_or_default();
    let mock = source.contains("mock");
    if mock && std::env::var_os("LOGOS_CONFORMANCE_ALLOW_MOCK").is_none() {
        panic!(
            "{} was recorded with the mock bridge ({source}); its values are pretend",
            path.display()
        );
    }
    let report = compare(&file);
    println!("recorded with: {source}");
    println!("matched {}:", report.matched.len());
    for m in &report.matched {
        println!("  {m}");
    }
    println!("different {}:", report.mismatched.len());
    for m in &report.mismatched {
        println!("  {m}");
    }
    println!(
        "not reproduced (primitives for Step 12d): {:?}",
        report.not_reproduced
    );
    let unknown: Vec<&String> = report
        .not_reproduced
        .iter()
        .filter(|n| !LATER.contains(&n.as_str()))
        .collect();
    assert!(
        unknown.is_empty(),
        "sequences this test neither reproduces nor leaves for Step 12d: {unknown:?}"
    );
    if !mock {
        assert!(
            report.mismatched.is_empty(),
            "{} sequences differ from NetLogo:\n{}",
            report.mismatched.len(),
            report.mismatched.join("\n")
        );
    }
}

/// The comparison itself, on a file in the recorder's format made here: one sequence as the
/// engine makes it, one with a single value one step of the number format off, and one the
/// engine doesn't reproduce.
#[test]
fn the_comparison_finds_one_bit_and_lists_what_it_skips() {
    fn to_json(v: &NlValue) -> Json {
        match v {
            NlValue::Number(n) => json!(n),
            NlValue::List(items) => Json::Array(items.iter().map(to_json).collect()),
            other => panic!("not used here: {other:?}"),
        }
    }
    let exact = to_json(&reproduce("random-float", 42).unwrap());
    let mut off = exact.clone();
    let x = off[500].as_f64().unwrap();
    off[500] = json!(f64::from_bits(x.to_bits() + 1));
    let file = json!({
        "format": 1,
        "netlogo": "7.0.4",
        "sequences": [
            {"name": "random-float", "seed": 42, "commands": "", "value": exact},
            {"name": "random-float", "seed": 42, "commands": "", "value": off},
            {"name": "random-poisson", "seed": 42, "commands": "", "value": [1.0, 2.0]},
        ],
    });
    let report = compare(&file);
    assert_eq!(report.matched, ["random-float (seed 42)"]);
    assert_eq!(report.mismatched.len(), 1);
    assert!(
        report.mismatched[0].starts_with("random-float (seed 42): value[500]: recorded"),
        "{:?}",
        report.mismatched
    );
    assert_eq!(
        report.not_reproduced.into_iter().collect::<Vec<_>>(),
        ["random-poisson"]
    );
}

/// Each reproduction has the shape and range its commands give, so a wrong recipe shows up
/// before any recording exists.
#[test]
fn reproductions_have_the_shapes_their_commands_give() {
    fn items(v: NlValue) -> Vec<NlValue> {
        match v {
            NlValue::List(items) => items,
            other => panic!("expected a list, got {other:?}"),
        }
    }
    fn num(v: &NlValue) -> f64 {
        match v {
            NlValue::Number(n) => *n,
            other => panic!("expected a number, got {other:?}"),
        }
    }
    let run = |name: &str| items(reproduce(name, 42).unwrap());
    let whole_in = |name: &str, n: usize, low: f64, high: f64| {
        let values = run(name);
        assert_eq!(values.len(), n, "{name}");
        for v in &values {
            let x = num(v);
            assert!(x.fract() == 0.0 && (low..high).contains(&x), "{name}: {x}");
        }
    };
    whole_in("random-100", 1000, 0.0, 100.0);
    whole_in("random-7", 1000, 0.0, 7.0);
    whole_in("random-2^31", 1000, 0.0, 2_147_483_648.0);
    whole_in("random-1e12", 1000, 0.0, 1e12);
    whole_in("random-negative", 1000, -49.0, 1.0);
    whole_in("one-of-list", 1000, 0.0, 10.0);
    whole_in("one-of-turtles", 200, 0.0, 20.0);
    assert!(
        run("random-float")
            .iter()
            .all(|v| (0.0..1.0).contains(&num(v)))
    );
    let normal: Vec<f64> = run("random-normal").iter().map(num).collect();
    let mean = normal.iter().sum::<f64>() / normal.len() as f64;
    assert!(mean.abs() < 0.15, "{mean}");
    for pick in run("n-of-list") {
        let p: Vec<f64> = items(pick).iter().map(num).collect();
        assert!(p.len() == 3 && p.windows(2).all(|w| w[0] < w[1]) && p[2] < 10.0);
    }
    for pick in run("n-of-turtles") {
        let mut p: Vec<f64> = items(pick).iter().map(num).collect();
        p.sort_by(f64::total_cmp);
        p.dedup();
        assert!(p.len() == 5 && p[4] < 20.0);
    }
    let permutation_of_20 = |name: &str, n: usize| {
        let orders = run(name);
        assert_eq!(orders.len(), n);
        for order in orders {
            let mut o: Vec<f64> = items(order).iter().map(num).collect();
            o.sort_by(f64::total_cmp);
            assert_eq!(o, (0..20).map(f64::from).collect::<Vec<_>>(), "{name}");
        }
    };
    permutation_of_20("of-order", 20);
    permutation_of_20("ask-order", 20);
    for order in run("patches-of-order") {
        let mut cells: Vec<(i64, i64)> = items(order)
            .into_iter()
            .map(|c| {
                let c = items(c);
                (num(&c[0]) as i64, num(&c[1]) as i64)
            })
            .collect();
        cells.sort();
        cells.dedup();
        assert_eq!(cells.len(), 33 * 33);
        assert_eq!((cells[0], cells[1088]), ((-16, -16), (16, 16)));
    }
    let turtles = run("create-turtles");
    assert_eq!(turtles.len(), 20);
    for (i, t) in turtles.into_iter().enumerate() {
        let t: Vec<f64> = items(t).iter().map(num).collect();
        assert_eq!(t[0], i as f64);
        assert!(t[1] % 10.0 == 5.0 && t[1] < 140.0);
        assert!(t[2].fract() == 0.0 && (0.0..360.0).contains(&t[2]));
        assert_eq!((t[3], t[4]), (0.0, 0.0));
    }
}
