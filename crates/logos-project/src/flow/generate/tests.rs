use super::*;
use logos_nlogox::Nlogox;

const CODE: &str = "breed [ sheep a-sheep ]
breed [ wolves wolf ]
globals [ max-sheep ]
turtles-own [ energy ]
patches-own [
  countdown
]

to setup
  clear-all
  create-sheep 10
  reset-ticks
end

to go
  ask sheep [
    move
    eat-grass
    reproduce-sheep
  ]
  ask wolves [
    move
    eat-sheep
  ]
  tick
end

to move  ; turtle procedure
  fd 1
end

to eat-grass  ; a-sheep procedure
  set energy energy + 1
end

to reproduce-sheep  ; a-sheep procedure
  hatch 1
end

to eat-sheep  ; wolf procedure
  set energy energy + 1
end

to-report grass
  report patches with [ pcolor = green ]
end
";

fn model(code: &str) -> Nlogox {
    let text = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n    <button x=\"1\" y=\"1\" height=\"9\" forever=\"false\" kind=\"Observer\" width=\"9\">setup</button>\n    <button x=\"1\" y=\"1\" height=\"9\" forever=\"true\" kind=\"Observer\" width=\"9\">go</button>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n"
    );
    Nlogox::parse(text).unwrap()
}

/// Generates, and checks that the result is the code with insertions only.
fn run(code: &str, additions: &[Addition]) -> Result<Generated, String> {
    let d = super::super::diagram(&model(code), &[], None);
    let g = generate(code, &d, additions)?;
    // Taking every insertion out again gives the original, byte for byte.
    let mut back = g.code.clone();
    let mut shift = 0;
    let mut spans = Vec::new();
    for i in &g.insertions {
        spans.push((i.at + shift, i.text.len()));
        shift += i.text.len();
    }
    for (at, len) in spans.into_iter().rev() {
        back.replace_range(at..at + len, "");
    }
    assert_eq!(back, code, "only insertions");
    assert_eq!(
        logos_syntax::parse(&g.code).errors,
        Vec::new(),
        "the result parses:\n{}",
        g.code
    );
    Ok(g)
}

fn proc_(name: &str, owner: Option<&str>) -> Addition {
    Addition::Procedure {
        name: name.into(),
        reporter: false,
        owner: owner.map(String::from),
    }
}

fn call(from: &str, to: &str, after: Option<usize>) -> Addition {
    Addition::Call {
        from: from.into(),
        to: to.into(),
        after,
        when: None,
    }
}

#[test]
fn a_last_step_comes_before_tick_and_a_decision_guards_its_step() {
    // Steps of a `go` that ends with `tick`, one of them only where a reporter holds.
    let code = "breed [ homesteads homestead ]\nhomesteads-own [ debt ]\n\nto go\n  tick\nend\n\nto weather\nend\n\nto abandon-land  ; homestead procedure\n  die\nend\n\nto-report debt-too-high?  ; homestead reporter\n  report debt > 10\nend\n";
    let g = run(
        code,
        &[
            call("proc:GO", "proc:WEATHER", None),
            Addition::Call {
                from: "proc:GO".into(),
                to: "proc:ABANDON-LAND".into(),
                after: None,
                when: Some("debt-too-high?".into()),
            },
        ],
    )
    .unwrap();
    assert!(
        g.code.contains(
            "to go\n  weather\n  ask homesteads [ if debt-too-high? [ abandon-land ] ]\n  tick\nend"
        ),
        "{}",
        g.code
    );
    // A reporter isn't a step, and the message says how to use it.
    let err = run(code, &[call("proc:GO", "proc:DEBT-TOO-HIGH?", None)]).unwrap_err();
    assert!(err.contains("\"when\""), "{err}");
    // A condition that would break the line is refused.
    let bad = Addition::Call {
        from: "proc:GO".into(),
        to: "proc:WEATHER".into(),
        after: None,
        when: Some("debt > [".into()),
    };
    assert!(run(code, &[bad]).unwrap_err().contains("condition"));
}

#[test]
fn a_breed_with_its_variables_after_the_other_breeds() {
    let g = run(
        CODE,
        &[
            Addition::Agent {
                plural: "shepherds".into(),
                singular: "shepherd".into(),
            },
            Addition::Variable {
                owner: "agent:SHEPHERDS".into(),
                name: "flock".into(),
            },
        ],
    )
    .unwrap();
    assert!(g.code.starts_with(
        "breed [ sheep a-sheep ]\nbreed [ wolves wolf ]\nbreed [ shepherds shepherd ]\nshepherds-own [ flock ]\nglobals"
    ));
    assert_eq!(
        g.summary,
        ["Added the breed shepherds", "Added flock to shepherds-own"]
    );
}

#[test]
fn variables_join_their_lists() {
    let g = run(
        CODE,
        &[
            Addition::Variable {
                owner: "agent:OBSERVER".into(),
                name: "total".into(),
            },
            Addition::Variable {
                owner: "agent:PATCHES".into(),
                name: "fertility".into(),
            },
            Addition::Variable {
                owner: "agent:SHEEP".into(),
                name: "wool".into(),
            },
        ],
    )
    .unwrap();
    assert!(g.code.contains("globals [ max-sheep total ]\n"));
    // One name per line stays one name per line.
    assert!(
        g.code
            .contains("patches-own [\n  countdown\n  fertility\n]\n")
    );
    // No sheep-own yet: a line after the breed.
    assert!(
        g.code
            .starts_with("breed [ sheep a-sheep ]\nsheep-own [ wool ]\nbreed [ wolves wolf ]\n")
    );
}

#[test]
fn a_step_inside_the_ask_of_its_agents_and_its_procedure_near_theirs() {
    // go's steps: move, eat-grass, reproduce-sheep, move, eat-sheep.
    let g = run(
        CODE,
        &[
            proc_("graze", Some("agent:SHEEP")),
            call("proc:GO", "proc:GRAZE", Some(1)),
        ],
    )
    .unwrap();
    assert!(
        g.code
            .contains("  ask sheep [\n    move\n    eat-grass\n    graze\n    reproduce-sheep\n"),
        "{}",
        g.code
    );
    // After the last procedure for sheep that go runs.
    assert!(g.code.contains(
        "to reproduce-sheep  ; a-sheep procedure\n  hatch 1\nend\n\nto graze  ; a-sheep procedure\nend\n\nto eat-sheep"
    ));
}

#[test]
fn a_step_for_other_agents_is_asked_after_the_whole_statement() {
    let g = run(
        CODE,
        &[
            proc_("grow-grass", Some("agent:PATCHES")),
            call("proc:GO", "proc:GROW-GRASS", Some(1)),
        ],
    )
    .unwrap();
    assert!(
        g.code
            .contains("    reproduce-sheep\n  ]\n  ask patches [ grow-grass ]\n  ask wolves ["),
        "{}",
        g.code
    );
    // No procedure for patches yet, and go is the caller: after go.
    assert!(
        g.code
            .contains("  tick\nend\n\nto grow-grass  ; patch procedure\nend\n\nto move")
    );
}

fn set(owner: &str, name: &str, value: &str) -> Addition {
    Addition::Set {
        procedure: "proc:SETUP".into(),
        owner: owner.into(),
        name: name.into(),
        value: value.into(),
    }
}

#[test]
fn setup_sets_patch_variables_and_globals_before_reset_ticks() {
    // A new patch variable, set by asking the patches; a global in the code, set directly.
    let g = run(
        CODE,
        &[
            Addition::Variable {
                owner: "agent:PATCHES".into(),
                name: "moisture".into(),
            },
            set("agent:PATCHES", "moisture", "random-float 1"),
            set("agent:OBSERVER", "max-sheep", " 300 "),
        ],
    )
    .unwrap();
    assert!(
        g.code.contains(
            "  create-sheep 10\n  ask patches [ set moisture random-float 1 ]\n  set max-sheep 300\n  reset-ticks\nend"
        ),
        "{}",
        g.code
    );
    assert!(g.code.contains("  countdown\n  moisture\n]"), "{}", g.code);
    assert_eq!(
        g.summary[1..],
        [
            "setup sets moisture to random-float 1",
            "setup sets max-sheep to 300"
        ]
    );
    // A breed's variable is set in `ask` of the breed; without `reset-ticks` the line goes
    // last.
    let code = "breed [ sheep a-sheep ]\nsheep-own [ wool ]\n\nto setup\n  clear-all\nend\n";
    let g = run(code, &[set("agent:SHEEP", "wool", "[ 1 2 ]")]).unwrap();
    assert!(
        g.code
            .ends_with("  clear-all\n  ask sheep [ set wool [ 1 2 ] ]\nend\n"),
        "{}",
        g.code
    );
}

#[test]
fn a_patch_variable_starts_from_a_slider() {
    // What the Flowchart sends for a new patch variable whose starting value is a slider.
    let g = run(
        CODE,
        &[
            Addition::Variable {
                owner: "agent:PATCHES".into(),
                name: "potential-wheat".into(),
            },
            Addition::Parameter {
                name: "initial-potential-wheat".into(),
                widget: "slider".into(),
            },
            set(
                "agent:PATCHES",
                "potential-wheat",
                "initial-potential-wheat",
            ),
        ],
    )
    .unwrap();
    assert!(
        g.code.contains(
            "  ask patches [ set potential-wheat initial-potential-wheat ]\n  reset-ticks"
        ),
        "{}",
        g.code
    );
    assert_eq!(
        g.widgets,
        [NewWidget {
            kind: "slider".into(),
            name: "initial-potential-wheat".into()
        }]
    );
}

#[test]
fn what_setup_cant_set() {
    let err = |a: &[Addition]| run(CODE, a).unwrap_err();
    // Not declared, and not added with it.
    assert_eq!(
        err(&[set("agent:PATCHES", "grass", "0")]),
        "grass isn't a variable of patches."
    );
    // Values that would break the line.
    for bad in ["", "(1 + 2", "1 ]", "0 ; zero", "1\n2"] {
        assert_eq!(
            err(&[set("agent:OBSERVER", "max-sheep", bad)]),
            format!("\"{}\" can't be the value of max-sheep.", bad.trim()),
        );
    }
    // A procedure that isn't in the code.
    let missing = Addition::Set {
        procedure: "proc:INIT".into(),
        owner: "agent:OBSERVER".into(),
        name: "max-sheep".into(),
        value: "1".into(),
    };
    assert!(err(&[missing]).contains("isn't in the model's code"));
}

#[test]
fn a_last_step_goes_before_tick() {
    let g = run(
        CODE,
        &[
            proc_("report-state", None),
            call("proc:GO", "proc:REPORT-STATE", None),
        ],
    )
    .unwrap();
    assert!(
        g.code.contains("  report-state\n  tick\nend\n"),
        "{}",
        g.code
    );
    // Runs as no agent in particular: next to its caller.
    assert!(
        g.code
            .contains("  tick\nend\n\nto report-state\nend\n\nto move")
    );
}

#[test]
fn a_new_caller_holds_its_steps() {
    let g = run(
        CODE,
        &[
            proc_("seasons", Some("agent:OBSERVER")),
            call("proc:SEASONS", "proc:EAT-GRASS", None),
            call("proc:GO", "proc:SEASONS", Some(4)),
        ],
    )
    .unwrap();
    assert!(
        g.code
            .contains("to seasons  ; observer procedure\n  ask sheep [ eat-grass ]\nend"),
        "{}",
        g.code
    );
    assert!(
        g.code.contains("    eat-sheep\n  ]\n  seasons\n  tick"),
        "{}",
        g.code
    );
}

#[test]
fn reporters_parameters_and_the_end_of_the_code() {
    let g = run(
        CODE,
        &[
            Addition::Procedure {
                name: "mean-energy".into(),
                reporter: true,
                owner: None,
            },
            Addition::Parameter {
                name: "initial-sheep".into(),
                widget: "slider".into(),
            },
        ],
    )
    .unwrap();
    assert!(
        g.code
            .ends_with("end\n\nto-report mean-energy\n  report 0\nend\n"),
        "{}",
        g.code
    );
    assert_eq!(
        g.widgets,
        [NewWidget {
            kind: "slider".into(),
            name: "initial-sheep".into()
        }]
    );
}

#[test]
fn the_section_of_its_agents_when_nothing_is_nearer() {
    let code = "; --- @logos:section declarations ---
breed [ cows cow ]

; --- @logos:section setup ---
to setup
  create-cows 3
end

; --- @logos:section cows ---
; Cows graze here.

; --- @logos:section main ---
to go
end
";
    let g = run(code, &[proc_("graze", Some("agent:COWS"))]).unwrap();
    assert!(
        g.code.contains(
            "; Cows graze here.\n\nto graze  ; cow procedure\nend\n\n; --- @logos:section main"
        ),
        "{}",
        g.code
    );
}

#[test]
fn planned_blocks_get_their_code() {
    let mut f = crate::flow::FlowFile::default();
    f.planned.push(crate::flow::PlannedBlock {
        id: "agent:SHEPHERDS".into(),
        kind: BlockKind::Agent,
        name: "shepherds".into(),
        owner: None,
        detail: Some("shepherd".into()),
        x: 0.0,
        y: 0.0,
        note: None,
        role: None,
        description: None,
        code: None,
        slider: false,
        conventions: Vec::new(),
        style: None,
    });
    f.planned.push(crate::flow::PlannedBlock {
        id: "proc:HERD".into(),
        kind: BlockKind::Process,
        name: "herd".into(),
        owner: Some("agent:SHEPHERDS".into()),
        detail: None,
        x: 0.0,
        y: 0.0,
        note: None,
        role: None,
        description: None,
        code: None,
        slider: false,
        conventions: Vec::new(),
        style: None,
    });
    let d = super::super::diagram(&model(CODE), &[], Some(&f));
    let g = generate(
        CODE,
        &d,
        &[
            Addition::Agent {
                plural: "shepherds".into(),
                singular: "shepherd".into(),
            },
            proc_("herd", Some("agent:SHEPHERDS")),
            call("proc:GO", "proc:HERD", None),
        ],
    )
    .unwrap();
    assert!(g.code.contains("breed [ shepherds shepherd ]\n"));
    assert!(
        g.code.contains("  ask shepherds [ herd ]\n  tick\nend\n"),
        "{}",
        g.code
    );
    assert!(g.code.contains("to herd  ; shepherd procedure\nend"));
    // A call to a planned procedure whose code isn't being written is refused.
    let err = generate(CODE, &d, &[call("proc:GO", "proc:HERD", None)]).unwrap_err();
    assert!(err.contains("isn't a procedure"), "{err}");
}

#[test]
fn what_cant_be_added() {
    let err = |a: &[Addition]| run(CODE, a).unwrap_err();
    assert_eq!(err(&[proc_("move", None)]), "move is already defined.");
    assert_eq!(
        err(&[proc_("two words", None)]),
        "\"two words\" can't be a NetLogo name."
    );
    assert_eq!(
        err(&[call("proc:GO", "proc:GRASS", None)]),
        "grass is a reporter: it gives a value, so it can't be a step of go; to run a step only where it holds, give it as the step's \"when\"."
    );
    assert_eq!(
        err(&[call("proc:GO", "proc:MOVE", Some(99))]),
        "go has no such step."
    );
    assert!(err(&[call("proc:GO", "proc:NOPE", None)]).contains("isn't a procedure"));
}
