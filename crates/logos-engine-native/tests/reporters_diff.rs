//! The reporters the closures work out themselves (`reporter_code`, `light_number` and the
//! `can-move?` condition in `src/closure.rs`: `world-width` and its kin, `dx`, `dy`, `self`,
//! `patch-here`, `patch`, `patch-ahead`, `can-move?`, `fput`, `lput`, `replace-item`, `word`,
//! `links`, `link-neighbors` and `my-links` and their breeds) give what the tree gives: the same
//! value to the last bit, the same error text, and the same random number next, from random
//! inputs of every type, in every kind of agent, a dead agent included.
//!
//! Whether the tree or the closures run a model is fixed for a process by its environment, so
//! the test runs itself again as child processes, one for each way, and compares what they
//! write. `LOGOS_REP_SEED` and `LOGOS_REP_CASES` choose the cases made (the seed is 1 and the
//! number 1200 where they aren't set).

mod common;

use common::{language, with_big_stack};
use logos_engine_native::{Interface, Model, Topology, Value};

const STATE: &str = "
    globals [ res ]
    directed-link-breed [ arrows arrow ]
    undirected-link-breed [ bonds bond ]
    turtles-own [ tag ]
    to setup-plain
      clear-all
      crt 6 [ setxy random-xcor random-ycor set heading random 360 set tag who ]
      ask turtle 0 [ create-link-to turtle 1 create-link-to turtle 2 create-link-from turtle 3 ]
      ask turtle 1 [ create-link-from turtle 4 create-link-to turtle 2 ]
      ask turtle 5 [ die ]
      set res 0
    end
    to setup-breeded
      clear-all
      crt 6 [ setxy random-xcor random-ycor set heading random 360 set tag who ]
      ask turtle 0 [ create-bond-with turtle 1 create-arrow-to turtle 2 create-arrow-from turtle 3 ]
      ask turtle 1 [ create-bond-with turtle 4 create-arrow-to turtle 2 ]
      ask turtle 5 [ die ]
      set res 0
    end
";

const NUMBERS: &[&str] = &[
    "0",
    "1",
    "-1",
    "2",
    "3",
    "7",
    "-7",
    "0.5",
    "-0.5",
    "2.5",
    "359.9",
    "360",
    "1e3",
    "1e-9",
    "(0 * -1)",
    "(- 0)",
    "(random 4)",
    "(random 9 - 4)",
    "(random-float 3 - 1.5)",
    "max-pxcor",
    "min-pycor",
    "dx",
    "dy",
    "heading",
    "xcor",
    "ycor",
    "(xcor * 3)",
    "[heading] of turtle 1",
    "(1 / 3)",
    "100",
    "-100",
    "1e10",
    "(1e300 * 1e300)",
    "(1 / 0)",
];

const OTHERS: &[&str] = &[
    "\"abc\"",
    "\"\"",
    "\"7\"",
    "[]",
    "[1 2 3]",
    "[\"a\" 1 \"b\"]",
    "nobody",
    "turtle 1",
    "turtle 5",
    "turtle 99",
    "patch 0 0",
    "patch 1 -1",
    "turtles",
    "no-turtles",
    "patches",
    "true",
    "false",
    "(list random 3 random 3)",
    "(word 1 2)",
    "one-of turtles",
    "self",
    "links",
    "my-links",
    "(list 1 (list 2 3))",
];

const LISTS: &[&str] = &[
    "[]",
    "[1 2 3]",
    "[\"a\" 1]",
    "(list random 5 random 5 random 5)",
    "(list)",
    "(n-values 3 [ i -> i * i ])",
    "nobody",
    "5",
    "\"abc\"",
    "turtles",
    "(list 0 (0 * -1))",
    "(list 1 (list 2 3))",
    "(list turtle 1 patch 0 0 nobody)",
];

const STRINGS: &[&str] = &["\"abc\"", "\"\"", "\"héllo\"", "\"a b\""];

/// Reporters whose answer is a number, as `light_number` makes them.
const NUMERIC: &[&str] = &[
    "world-width",
    "world-height",
    "max-pxcor",
    "min-pxcor",
    "max-pycor",
    "min-pycor",
    "dx",
    "dy",
    "one-of [1 2 3]",
    "item (random 5 - 1) [4 5 6]",
    "item heading [1.5 2.5 -0.5]",
];

/// The reporters, with `$N` a number, `$A` anything, `$L` a list and `$S` a list or a string.
const TEMPLATES: &[&str] = &[
    "one-of [1 2 3]",
    "one-of [0.5 -2 7 (0 * -1)]",
    "one-of []",
    "one-of [1 \"a\"]",
    "item $N [10 20 30]",
    "item $A [1.5 2.5]",
    "item $N []",
    "item (random 4) [3 4 5]",
    "item $N [1 \"a\"]",
    "(item $N [1 2 3] + one-of [1 2])",
    "self",
    "patch-here",
    "patch $N $N",
    "patch $A $N",
    "patch $N $A",
    "patch (random 20 - 10) (random 20 - 10)",
    "patch-ahead $N",
    "patch-ahead $A",
    "patch-ahead (random 5)",
    "can-move? $N",
    "can-move? $A",
    "fput $A $L",
    "lput $A $L",
    "fput $A $A",
    "lput (random 100) $L",
    "replace-item $N $S $A",
    "replace-item $A $S $A",
    "replace-item $N $A $A",
    "replace-item (random 3) [1 2 3] (random 100)",
    "replace-item 1 \"abc\" \"x\"",
    "replace-item 1 \"abc\" $A",
    "(word)",
    "(word $A)",
    "word $A $A",
    "(word $A $A $A $A)",
    "(word (random 10) \"-\" (random 10))",
    "links",
    "link-neighbors",
    "my-links",
    "in-link-neighbors",
    "out-link-neighbors",
    "my-in-links",
    "my-out-links",
    "bond-neighbors",
    "my-bonds",
    "out-arrow-neighbors",
    "in-arrow-neighbors",
    "arrow-neighbors",
    "my-out-arrows",
    "my-in-arrows",
    "my-arrows",
];

/// Numbers that are the same in every process (xorshift64).
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }

    fn number(&mut self) -> &'static str {
        self.pick(NUMBERS)
    }

    fn any(&mut self) -> &'static str {
        if self.below(3) == 0 {
            self.pick(OTHERS)
        } else {
            self.pick(NUMBERS)
        }
    }

    fn list(&mut self) -> &'static str {
        self.pick(LISTS)
    }

    fn seq(&mut self) -> &'static str {
        if self.below(5) == 0 {
            self.pick(STRINGS)
        } else {
            self.pick(LISTS)
        }
    }

    fn fill(&mut self, template: &str) -> String {
        let mut out = String::new();
        let mut chars = template.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '$' {
                let part = match chars.next() {
                    Some('N') => self.number(),
                    Some('A') => self.any(),
                    Some('L') => self.list(),
                    _ => self.seq(),
                };
                out.push_str(part);
            } else {
                out.push(c);
            }
        }
        out
    }

    /// One reporter, on its own or inside something that reads it.
    fn reporter(&mut self) -> String {
        if self.below(4) == 0 {
            let t = self.pick(NUMERIC);
            return match self.below(6) {
                0 => t.to_string(),
                1 => format!("({t} + {})", self.number()),
                2 => format!("({} - {t})", self.number()),
                3 => format!("({t} * {t})"),
                4 => format!("(random 5 + {t})"),
                _ => format!("({t} < {})", self.number()),
            };
        }
        let t = self.pick(TEMPLATES);
        let t = self.fill(t);
        match self.below(9) {
            0..=3 => t,
            4 => format!("(list {t} {})", self.any()),
            5 => format!("(list {} {t})", self.any()),
            6 => format!("(ifelse-value ({t} = {}) [ 1 ] [ 0 ])", self.any()),
            7 => format!("(item 0 (list {t}))"),
            _ => format!("(ifelse-value ({t}) [ 1 ] [ 0 ])"),
        }
    }

    /// A command that sets `res` to a reporter, in an agent or in none.
    fn command(&mut self) -> String {
        let r = self.reporter();
        let headings = ["0", "90", "45", "180.5", "359", "270", "13.7", "0.001"];
        match self.below(9) {
            0 => format!("set res {r}"),
            1 => format!("ask turtle 1 [ set res {r} ]"),
            2 => format!(
                "ask turtle 0 [ set heading {} set res {r} ]",
                self.pick(&headings)
            ),
            3 => format!("ask patch 1 1 [ set res {r} ]"),
            4 => format!("ask turtles [ set res {r} ]"),
            5 => format!(
                "ask turtle 4 [ set heading {} setxy max-pxcor 0 set res {r} ]",
                self.pick(&headings)
            ),
            6 => format!("ask one-of links [ set res {r} ]"),
            7 => format!("ask turtle 1 [ die set res {r} ]"),
            _ => format!("ask patches [ set res {r} ]"),
        }
    }
}

/// The cases made from the environment: the commands each procedure holds.
fn cases() -> Vec<String> {
    let seed: u64 = std::env::var("LOGOS_REP_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let count: usize = std::env::var("LOGOS_REP_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1200);
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15 ^ seed.wrapping_mul(0x2545_F491_4F6C_DD1D));
    for _ in 0..8 {
        dice.next();
    }
    (0..count).map(|_| dice.command()).collect()
}

fn model_of(code: &str, wraps: bool) -> Result<Model, String> {
    let topology = Topology::new((-3, 3), (-2, 2), wraps, wraps).unwrap();
    Model::new(language(), &[code], &Interface::default(), topology, 0).map_err(|e| e.to_string())
}

/// A value to the last bit: numbers by their bits, anything else as `dump` shows it.
fn exact(m: &Model, v: &Value) -> String {
    match v {
        Value::Number(x) => format!("n{:016x}", x.to_bits()),
        Value::List(items) => {
            let parts: Vec<String> = items.iter().map(|i| exact(m, i)).collect();
            format!("[{}]", parts.join(" "))
        }
        other => logos_engine_native::dump::dump(m.world(), other, true),
    }
}

/// What running each case in each world gives: whether it failed and how, `res`, then the
/// next random number.
fn outcomes() -> Vec<String> {
    let commands = cases();
    // The cases that compile, found one by one: a literal of the wrong type may not.
    let mut kept: Vec<&String> = Vec::new();
    for c in &commands {
        let code = format!("{STATE}\nto probe {c} end\n");
        if model_of(&code, true).is_ok() {
            kept.push(c);
        }
    }
    let procedures: String = kept
        .iter()
        .enumerate()
        .map(|(i, c)| format!("to case{i} {c} end\n"))
        .collect();
    let code = format!("{STATE}\n{procedures}");
    let mut all = vec![format!("{} of {} compile", kept.len(), commands.len())];
    for wraps in [true, false] {
        let mut m = model_of(&code, wraps).unwrap_or_else(|e| panic!("the code: {e}"));
        for setup in ["setup-plain", "setup-breeded"] {
            for (i, c) in kept.iter().enumerate() {
                m.run(&format!("random-seed {} {setup}", 11 + i % 7))
                    .unwrap();
                let ran = match m.run(&format!("case{i}")) {
                    Ok(_) => "ran".to_string(),
                    Err(e) => format!("error: {e}"),
                };
                let res = match m.report("res") {
                    Ok(v) => exact(&m, &v),
                    Err(e) => format!("res: {e}"),
                };
                let next = match m.report("random 1000000") {
                    Ok(v) => exact(&m, &v),
                    Err(e) => format!("random: {e}"),
                };
                all.push(format!("{wraps} {setup} {c}\n{ran}\n{res}\n{next}"));
            }
        }
    }
    all
}

/// What separates one case's outcome from the next in a child's file.
const BREAK: &str = "\n\u{1}\n";

/// As a child process: writes every case's outcome to the file `LOGOS_REP_OUT` names.
#[test]
fn child_writes_its_outcomes() {
    let Some(path) = std::env::var_os("LOGOS_REP_OUT") else {
        return;
    };
    with_big_stack(move || {
        let all = outcomes();
        std::fs::write(path, all.join(BREAK)).unwrap();
    });
}

/// Runs this test program again as a child with this environment: what it wrote.
fn child(name: &str, env: &[(&str, &str)]) -> Vec<String> {
    // One file for each call: the tests run on threads of one process, and two children of the
    // same name (the tree's, for each comparison) must not write and remove one file.
    static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let out = std::env::temp_dir().join(format!(
        "logos-rep-{}-{call}-{name}.txt",
        std::process::id()
    ));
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
            "child_writes_its_outcomes",
            "--test-threads",
            "1",
        ])
        .env("LOGOS_REP_OUT", &out);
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
    wrote.split(BREAK).map(str::to_string).collect()
}

fn compare(what: &str, got: &[String], want: &[String]) {
    assert_eq!(got.len(), want.len(), "{what}: how many cases ran");
    let wrong: Vec<String> = got
        .iter()
        .zip(want)
        .filter(|(g, w)| g != w)
        .take(12)
        .map(|(g, w)| format!("got:\n{g}\nwant:\n{w}"))
        .collect();
    assert!(
        wrong.is_empty(),
        "{what}: cases differ\n{}",
        wrong.join("\n--\n")
    );
}

const TREE: &[(&str, &str)] = &[("LOGOS_NATIVE_CLOSURES", "0")];
const CLOSURES: &[(&str, &str)] = &[("LOGOS_NATIVE_CLOSURES", "1"), ("LOGOS_JIT", "0")];

#[test]
fn closures_give_what_the_tree_gives() {
    let tree = child("tree", TREE);
    // Enough ran, and enough failed, for the comparison to mean something.
    let ran = tree.iter().filter(|c| c.contains("\nran\n")).count();
    let failed = tree.iter().filter(|c| c.contains("\nerror: ")).count();
    assert!(ran > tree.len() / 5, "only {ran} of {} ran", tree.len());
    assert!(
        failed > tree.len() / 5,
        "only {failed} of {} failed",
        tree.len()
    );
    compare("closures", &child("closures", CLOSURES), &tree);
}

#[cfg(feature = "jit")]
#[test]
fn machine_code_gives_what_the_tree_gives_for_these_reporters() {
    let tree = child("tree", TREE);
    compare(
        "machine code",
        &child(
            "at-once",
            &[
                ("LOGOS_NATIVE_CLOSURES", "1"),
                ("LOGOS_JIT", "1"),
                ("LOGOS_JIT_WARM", "0"),
                ("LOGOS_JIT_SYNC", "1"),
            ],
        ),
        &tree,
    );
}
