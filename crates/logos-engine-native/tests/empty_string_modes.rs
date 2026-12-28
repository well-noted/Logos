//! The error of `but-first` or `but-last` of an empty string the code computes (not one it
//! writes) names the instruction that was running in NetLogo 7.0.4: `report` for a reporter
//! someone asks for, `set` or `let` in those statements. The answers are NetLogo's, recorded
//! through its bridge. The same words must come out of the tree, the compiled closures and
//! machine code, each run in a process of its own, because the mode is chosen once for a
//! process.

mod common;

use logos_engine_native::{Interface, Model, Topology};

const CODE: &str = "globals [ g1 s1 ]
to setter
  set g1 (but-first s1)
end
to setter-last
  set g1 (but-last s1)
end
to letter
  let z (but-first s1)
end
to nested
  set g1 length (but-first s1)
end";

/// (the reporter asked for, or the command run, NetLogo's error).
const CASES: &[(&str, &str)] = &[
    ("but-first s1", "report got an empty string as input."),
    ("but-last s1", "report got an empty string as input."),
    (
        "but-first (word s1)",
        "report got an empty string as input.",
    ),
    (
        "(word (but-first s1))",
        "report got an empty string as input.",
    ),
    (
        "length (but-first s1)",
        "report got an empty string as input.",
    ),
    (
        "(but-last s1) < \"a\"",
        "report got an empty string as input.",
    ),
    (
        "item 0 (but-first s1)",
        "report got an empty string as input.",
    ),
    ("setter", "set got an empty string as input."),
    ("setter-last", "set got an empty string as input."),
    ("letter", "let got an empty string as input."),
    ("nested", "set got an empty string as input."),
];

fn answers() -> String {
    let topology = Topology::new((-5, 5), (-5, 5), true, true).unwrap();
    let mut m = Model::new(
        common::language(),
        &[CODE],
        &Interface::default(),
        topology,
        0,
    )
    .unwrap();
    m.run("set s1 \"\"").unwrap();
    let mut out = String::new();
    for (what, _) in CASES {
        let error = if what.contains(' ') {
            m.report(what).err()
        } else {
            m.run(what).err()
        };
        out.push_str(&error.map_or("no error".to_owned(), |e| e.to_string()));
        out.push('\n');
    }
    out
}

/// Written by the child.
#[test]
fn child_writes_the_answers() {
    let Some(path) = std::env::var_os("LOGOS_EMPTY_STRING_OUT") else {
        return;
    };
    std::fs::write(path, common::with_big_stack(answers)).unwrap();
}

fn child(name: &str, env: &[(&str, &str)]) -> String {
    let out = std::env::temp_dir().join(format!(
        "logos-empty-string-{}-{name}.txt",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&out);
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "child_writes_the_answers", "--test-threads", "1"])
        .env("LOGOS_EMPTY_STRING_OUT", &out);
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
fn every_mode_names_the_instruction_as_netlogo_does() {
    let want: String = CASES.iter().map(|(_, e)| format!("{e}\n")).collect();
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
