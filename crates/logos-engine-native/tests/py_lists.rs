//! Lists crossing between Python and the native engine through the `py` extension: every item
//! arrives, in order, repeated values and empty lists included, at any depth, and a list given
//! to Python with `py:set` comes back the same. NetLogo's own answers for these shapes are
//! compared in `crates/logos-native-bridge/tests/py.rs` (`lists-from-python`,
//! `lists-round-trip`).
//!
//! The tests need Python 3: `LOGOS_TEST_PYTHON` names one, else `python3` or `python` on the
//! path; without one each says so and checks nothing.

mod common;

use std::process::Command;
use std::sync::Arc;

use logos_engine_native::{Interface, Model, Topology, Value};
use logos_syntax::Language;

fn python() -> Option<String> {
    if let Some(p) = std::env::var_os("LOGOS_TEST_PYTHON") {
        return Some(p.to_string_lossy().replace('\\', "/"));
    }
    let found = ["python3", "python"].into_iter().find(|name| {
        Command::new(name)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    });
    if found.is_none() {
        eprintln!("no Python 3 to run the py tests with: nothing checked");
    }
    found.map(String::from)
}

/// A blank model that uses `py`, its Python started.
fn model(python: &str) -> Model {
    let language =
        Language::from_table(&logos_syntax::builtin::with_extensions(common::table())).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    let mut m = Model::new(
        Arc::new(language),
        &["extensions [ py ]"],
        &interface,
        topology,
        0,
    )
    .unwrap();
    m.run(&format!("py:setup \"{python}\"")).expect("py:setup");
    m
}

fn n(x: f64) -> Value {
    Value::Number(x)
}

fn list(items: Vec<Value>) -> Value {
    Value::list(items)
}

fn numbers(xs: impl IntoIterator<Item = i32>) -> Value {
    list(xs.into_iter().map(|x| n(f64::from(x))).collect())
}

/// Each `[x, y]` for x and y from `-r` to `r`, x the slower.
fn pairs(r: i32) -> Value {
    list(
        (-r..=r)
            .flat_map(|x| (-r..=r).map(move |y| numbers([x, y])))
            .collect(),
    )
}

/// What `py:runresult` reports for the Python expression.
fn runresult(m: &mut Model, expr: &str) -> Value {
    m.report(&format!("py:runresult \"{expr}\""))
        .unwrap_or_else(|e| panic!("py:runresult {expr}: {e:?}"))
}

#[test]
fn an_empty_list_beside_a_list_of_pairs() {
    let Some(python) = python() else { return };
    let mut m = model(&python);
    assert_eq!(
        runresult(&mut m, "[[], [[1, 1], [1, 2]]]"),
        list(vec![
            list(vec![]),
            list(vec![numbers([1, 1]), numbers([1, 2])])
        ])
    );
    assert_eq!(
        runresult(
            &mut m,
            "[[], [[x, y] for x in range(-4, 5) for y in range(-4, 5)]]"
        ),
        list(vec![list(vec![]), pairs(4)])
    );
    assert_eq!(
        runresult(&mut m, "[[], [], [[0, 0]]]"),
        list(vec![
            list(vec![]),
            list(vec![]),
            list(vec![numbers([0, 0])])
        ])
    );
}

#[test]
fn repeated_values_all_arrive() {
    let Some(python) = python() else { return };
    let mut m = model(&python);
    assert_eq!(runresult(&mut m, "[1, 1, 2]"), numbers([1, 1, 2]));
    assert_eq!(
        runresult(&mut m, "[[], [1, 1, 2, 2, 2], [3, 3, 3]]"),
        list(vec![
            list(vec![]),
            numbers([1, 1, 2, 2, 2]),
            numbers([3, 3, 3])
        ])
    );
    // Flat lists of 81, each value nine times: x the slower, y the faster.
    let xs = numbers((-4..=4).flat_map(|x| std::iter::repeat_n(x, 9)));
    let ys = numbers((0..9).flat_map(|_| -4..=4));
    assert_eq!(
        runresult(
            &mut m,
            "[[], [x for x in range(-4, 5) for y in range(-4, 5)], [y for x in range(-4, 5) for y in range(-4, 5)]]"
        ),
        list(vec![list(vec![]), xs, ys])
    );
    assert_eq!(
        runresult(&mut m, "['a', 'a', 1.5, 1.5, True, True, None, None]"),
        list(vec![
            Value::string("a"),
            Value::string("a"),
            n(1.5),
            n(1.5),
            Value::Boolean(true),
            Value::Boolean(true),
            Value::Nobody,
            Value::Nobody,
        ])
    );
}

#[test]
fn nested_pairs_and_tuples_keep_their_shape() {
    let Some(python) = python() else { return };
    let mut m = model(&python);
    assert_eq!(
        runresult(&mut m, "[[[-4, -4]]]"),
        list(vec![list(vec![numbers([-4, -4])])])
    );
    assert_eq!(
        runresult(&mut m, "(1, 1, (2, 2), ())"),
        list(vec![n(1.0), n(1.0), numbers([2, 2]), list(vec![])])
    );
    assert_eq!(
        runresult(
            &mut m,
            "[(x, y) for x in range(-1, 2) for y in range(-1, 2)]"
        ),
        pairs(1)
    );
}

#[test]
fn long_lists_of_pairs_arrive_whole() {
    let Some(python) = python() else { return };
    let mut m = model(&python);
    for (r, len) in [(4, 81.0), (8, 289.0)] {
        let expr = format!(
            "[[x, y] for x in range(-{r}, {}) for y in range(-{r}, {})]",
            r + 1,
            r + 1
        );
        assert_eq!(runresult(&mut m, &expr), pairs(r));
        assert_eq!(
            m.report(&format!("length py:runresult \"{expr}\""))
                .unwrap(),
            n(len)
        );
    }
}

#[test]
fn a_list_set_in_python_comes_back_the_same() {
    let Some(python) = python() else { return };
    let mut m = model(&python);
    let netlogo = "[[] [1 1 2] [[1 1] [1 1]] [\"a\" \"a\"] [true true]]";
    m.run(&format!("py:set \"v\" {netlogo}")).unwrap();
    assert_eq!(
        runresult(&mut m, "repr(v)"),
        Value::string("[[], [1, 1, 2], [[1, 1], [1, 1]], ['a', 'a'], [True, True]]")
    );
    assert_eq!(runresult(&mut m, "v"), m.report(netlogo).unwrap());
    m.run("py:set \"p\" n-values 289 [ i -> (list (floor (i / 17) - 8) (i mod 17 - 8)) ]")
        .unwrap();
    assert_eq!(runresult(&mut m, "p"), pairs(8));
}
