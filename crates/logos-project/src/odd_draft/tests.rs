//! "ODD from the model" on small models written here: what the drafter says, and what it
//! doesn't say, for each kind of code. The library and research models are drafted in
//! `tests/odd_draft.rs`.

use std::path::Path;

use logos_nlogox::Nlogox;

use super::*;

fn of<'a>(d: &'a [Draft], id: &str) -> &'a str {
    &d.iter().find(|e| e.id == id).unwrap().text
}

#[test]
fn purpose_quotes_the_info_tab() {
    assert_eq!(
        purpose("## WHAT IS IT?\n\nA model of fire.\nIt spreads.\n\n## HOW IT WORKS\n"),
        Some("A model of fire. It spreads.".into())
    );
    assert_eq!(purpose("## WHAT IS REAL\n\nSoil.\n"), None);
}

#[test]
fn an_include_that_cannot_be_read_is_said() {
    let code = "__includes [ \"gone.nls\" ]\nto setup\n  grow\nend\n";
    let text = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\"><code><![CDATA[{code}]]></code><widgets></widgets><info><![CDATA[]]></info><turtleShapes></turtleShapes><linkShapes></linkShapes></model>"
    );
    let model = Nlogox::parse(text).unwrap();
    let g = Gathered {
        includes: vec![("gone.nls".into(), None)],
        ..Default::default()
    };
    for e in draft(&model, &g, &[]).iter().skip(1) {
        assert!(
            e.text
                .contains("Logos couldn't open the included file `gone.nls`"),
            "{}: {}",
            e.id,
            e.text
        );
    }
}

/// `go` that calls `tick` under a condition, or twice, is not "one tick a run".
#[test]
fn one_tick_a_run_is_only_said_when_true() {
    let model = |go: &str| {
        Nlogox::parse(format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\"><code><![CDATA[globals [ g ]\nto go\n{go}\nend\n]]></code><widgets></widgets><info><![CDATA[]]></info><turtleShapes></turtleShapes><linkShapes></linkShapes></model>"
        ))
        .unwrap()
    };
    let entities = |go: &str| {
        draft(&model(go), &Gathered::default(), &[])
            .into_iter()
            .find(|e| e.id == "entities")
            .unwrap()
            .text
    };
    assert!(entities("  tick").contains("so one tick is one run of `go`"));
    for go in [
        "  if g > 1 [ tick ]",
        "  tick\n  tick",
        "  repeat 2 [ tick ]",
    ] {
        let e = entities(go);
        assert!(!e.contains("one tick is one run"), "{go}: {e}");
        assert!(e.contains("The tick counter advances in `go`"), "{go}: {e}");
    }
}

#[test]
fn nested_conditions_and_loops_are_quoted() {
    let code = "breed [ hs h ]\nglobals [ g ]\nto go\n  ifelse g = 7 [ a ] [ ask hs [ b ] ]\n  (ifelse g = 1 [ a ] g = 2 [ b ] [ c ])\n  repeat 3 [ while [ g < 3 ] [ c ] ]\n  ask h 0 [ a ]\nend\nto a b end\nto b end\nto c end\n";
    let model = Nlogox::parse(format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\"><code><![CDATA[{code}]]></code><widgets><button x=\"0\" y=\"0\" height=\"40\" width=\"80\" forever=\"true\" kind=\"Observer\" display=\"go\">go</button></widgets><info><![CDATA[]]></info><turtleShapes></turtleShapes><linkShapes></linkShapes></model>"
    ))
    .unwrap();
    let d = draft(&model, &Gathered::default(), &[]);
    let p = of(&d, "process");
    for line in [
        "  - `a`, if `g = 7`",
        "    - `b`",
        "  - `b`, if not `g = 7`, by each of `hs`, in a random order (`ask`)",
        "  - `a`, if `g = 1` (its steps are listed above)",
        "  - `b`, else, if `g = 2`",
        "  - `c`, otherwise (none of the conditions above holds)",
        "  - `c`, repeated `3` times, repeated while `g < 3`",
        "  - `a`, by `h 0` (`ask`) (its steps are listed above)",
    ] {
        assert!(
            p.lines().any(|l| l == line || l.starts_with(line)),
            "{line}\n{p}"
        );
    }
}

/// An edit to a native block's native lines changes the fingerprints of what was drafted from
/// the code.
#[test]
fn a_native_edit_makes_the_code_sources_change() {
    let wrap = |code: &str| {
        Nlogox::parse(format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\"><code><![CDATA[{code}]]></code><widgets><button x=\"0\" y=\"0\" height=\"40\" width=\"80\" forever=\"true\" kind=\"Observer\" display=\"go\">go</button></widgets><info><![CDATA[]]></info><turtleShapes></turtleShapes><linkShapes></linkShapes></model>"
        ))
        .unwrap()
    };
    let block = |native: &str| {
        logos_syntax::native::block("landscape", native, "patches-own [ sand ]\nto erode end")
    };
    let a = wrap(&format!(
        "{}to go\n  erode\nend\n",
        block("patches-own [ w-sand ]\nto erode end")
    ));
    let b = wrap(&format!(
        "{}to go\n  erode\nend\n",
        block("patches-own [ w-silt ]\nto erode end")
    ));
    let da = draft(&a, &Gathered::default(), &[]);
    let db = draft(&b, &Gathered::default(), &[]);
    let src = |d: &[Draft], id: &str, kind: &str| {
        d.iter()
            .find(|e| e.id == id)
            .unwrap()
            .sources
            .iter()
            .find(|s| s.kind == kind)
            .unwrap()
            .clone()
    };
    assert_ne!(
        src(&da, "entities", "declarations"),
        src(&db, "entities", "declarations")
    );
    assert_ne!(src(&da, "submodels", "code"), src(&db, "submodels", "code"));
    // And an edit to an included file does too.
    let g1 = Gathered {
        includes: vec![("x.nls".into(), Some("to erode-more end".into()))],
        ..Default::default()
    };
    let g2 = Gathered {
        includes: vec![(
            "x.nls".into(),
            Some("to erode-more set-default-shape turtles \"x\" end".into()),
        )],
        ..Default::default()
    };
    let m = wrap("__includes [ \"x.nls\" ]\nto go\n  erode-more\nend\n");
    assert_ne!(
        src(&draft(&m, &g1, &[]), "submodels", "code"),
        src(&draft(&m, &g2, &[]), "submodels", "code")
    );
}

#[test]
fn data_files_fall_back_to_detection_and_sidecars() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("logos.toml"),
        "[landscape.place]\npatch_size_m = 30\n",
    )
    .unwrap();
    std::fs::create_dir(dir.path().join("data")).unwrap();
    std::fs::write(dir.path().join("data/a.csv"), "x\n1\n").unwrap();
    std::fs::write(
        dir.path().join("data/a.dictionary.toml"),
        "description = \"Some numbers\"\nlicense = \"CC-BY-4.0\"\n\n[[column]]\nname = \"x\"\ntype = \"number\"\nunit = \"m\"\n",
    )
    .unwrap();
    let files = data_files(
        Path::new(dir.path()),
        "m.nlogox",
        "extensions [ csv ]\nto setup let rows csv:from-file \"data/a.csv\" end",
    );
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].description.as_deref(), Some("Some numbers"));
    assert_eq!(files[0].license.as_deref(), Some("CC-BY-4.0"));
    assert_eq!(files[0].columns, ["`x` (m)"]);
    assert_eq!(
        project_facts(dir.path(), &dir.path().join("m.nlogox")).patch_size_m,
        Some(30.0)
    );
}

/// One `ask` or loop with several steps is one line with the steps under it: each agent (or
/// each time) runs them all in order. A `stop` in a called procedure is listed with what it
/// ends.
#[test]
fn a_block_of_several_steps_is_one_step_with_them_under_it() {
    let code = "globals [ g ]\nto go\n  ask patches [ a b ]\n  repeat 2 [ a ]\n  c\nend\nto a end\nto b end\nto c\n  if g = 0 [ stop ]\n  a\nend\n";
    let model = Nlogox::parse(format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\"><code><![CDATA[{code}]]></code><widgets><button x=\"0\" y=\"0\" height=\"40\" width=\"80\" forever=\"true\" kind=\"Observer\" display=\"go\">go</button></widgets><info><![CDATA[]]></info><turtleShapes></turtleShapes><linkShapes></linkShapes></model>"
    ))
    .unwrap();
    let d = draft(&model, &Gathered::default(), &[]);
    let p = of(&d, "process");
    let want = [
        "- `go`",
        "  - by each of `patches`, in a random order (`ask`), the steps below, in order:",
        "    - `a`",
        "    - `b`",
        "  - `a`, repeated `2` times",
        "  - `c`",
        "    - `stop`, if `g = 0`: `c` ends here",
        "    - `a`",
    ];
    let got: Vec<&str> = p.lines().skip(1).take(want.len()).collect();
    assert_eq!(got, want, "{p}");
}

/// The Time sentence names only the primitives the code uses.
#[test]
fn only_the_run_primitives_used_are_named() {
    let model = Nlogox::parse(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\"><code><![CDATA[to-report f\n  report runresult \"1\"\nend\n]]></code><widgets></widgets><info><![CDATA[]]></info><turtleShapes></turtleShapes><linkShapes></linkShapes></model>".to_owned(),
    )
    .unwrap();
    let d = draft(&model, &Gathered::default(), &[]);
    let e = of(&d, "entities");
    assert!(e.contains("(`runresult`), which Logos can't read"), "{e}");
    assert!(!e.contains("`run`,"), "{e}");
}
