use super::*;

fn model(code: &str, widgets: &str, experiments: &str) -> Nlogox {
    let text = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n{widgets}\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n  <experiments>\n{experiments}\n  </experiments>\n</model>\n"
    );
    Nlogox::parse(text).expect("test model parses")
}

const WOLF_SHEEP: &str = "breed [ sheep a-sheep ]
breed [ wolves wolf ]
turtles-own [ energy ]
patches-own [ countdown ]
globals [ max-sheep ]

to setup
  clear-all
  set max-sheep 30000
  ask patches [ set countdown random grass-regrowth-time ]
  create-sheep initial-number-sheep [ set energy random (2 * sheep-gain-from-food) ]
  create-wolves initial-number-wolves [ set energy random (2 * wolf-gain-from-food) ]
  reset-ticks
end

to go
  if not any? turtles [ stop ]
  ask sheep [
    move
    set energy energy - 1
    eat-grass
    death
    reproduce-sheep
  ]
  ask wolves [
    move
    set energy energy - 1
    eat-sheep
    death
  ]
  ask patches [ grow-grass ]
  tick
end

to move  ; turtle procedure
  rt random 50
  fd 1
end

to eat-grass
  if pcolor = green [
    set pcolor brown
    set energy energy + sheep-gain-from-food
  ]
end

to reproduce-sheep
  if random-float 100 < sheep-reproduce [
    set energy (energy / 2)
    hatch 1 [ rt random-float 360 fd 1 ]
  ]
end

to eat-sheep  ; wolf procedure
  let prey one-of sheep-here
  if prey != nobody [
    ask prey [ die ]
    set energy energy + wolf-gain-from-food
  ]
end

to death
  if energy < 0 [ die ]
end

to grow-grass  ; patch procedure
  if pcolor = brown [
    ifelse countdown <= 0
      [ set pcolor green
        set countdown grass-regrowth-time ]
      [ set countdown countdown - 1 ]
  ]
end

to-report grass
  report patches with [ pcolor = green ]
end
";

const WIDGETS: &str = r#"    <button x="10" y="10" height="40" disableUntilTicks="false" forever="false" kind="Observer" width="80">setup</button>
    <button x="100" y="10" height="40" disableUntilTicks="true" forever="true" kind="Observer" width="80">go</button>
    <slider x="10" step="1" y="60" max="250" width="180" display="initial-number-sheep" height="50" min="0" direction="Horizontal" default="100.0" variable="initial-number-sheep"></slider>
    <slider x="10" step="1" y="60" max="250" width="180" display="initial-number-wolves" height="50" min="0" direction="Horizontal" default="50.0" variable="initial-number-wolves"></slider>
    <slider x="10" step="1" y="60" max="100" width="180" display="grass-regrowth-time" height="50" min="0" direction="Horizontal" default="30.0" variable="grass-regrowth-time"></slider>
    <slider x="10" step="1" y="60" max="50" width="180" display="sheep-gain-from-food" height="50" min="0" direction="Horizontal" default="4.0" variable="sheep-gain-from-food"></slider>
    <slider x="10" step="1" y="60" max="100" width="180" display="wolf-gain-from-food" height="50" min="0" direction="Horizontal" default="20.0" variable="wolf-gain-from-food"></slider>
    <slider x="10" step="1" y="60" max="20" width="180" display="sheep-reproduce" height="50" min="0" direction="Horizontal" default="4.0" variable="sheep-reproduce"></slider>
    <monitor x="10" precision="17" y="200" height="60" fontSize="11" width="100" display="grass">count grass</monitor>
    <plot x="215" autoPlotX="true" yMax="300.0" autoPlotY="true" y="265" xMin="0.0" height="175" legend="true" xMax="10.0" yMin="0.0" width="230" display="populations">
      <setup></setup>
      <update></update>
      <pen interval="1.0" mode="0" display="sheep" color="-16777216" legend="true">
        <setup></setup>
        <update>plot count sheep</update>
      </pen>
    </plot>"#;

const EXPERIMENTS: &str = r#"    <experiment name="baseline" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="true">
      <setup>setup</setup>
      <go>go</go>
      <metrics>
        <metric>count sheep</metric>
        <metric>max-sheep</metric>
      </metrics>
    </experiment>"#;

fn wolf_sheep() -> Diagram {
    diagram(&model(WOLF_SHEEP, WIDGETS, EXPERIMENTS), &[], None)
}

fn block<'a>(d: &'a Diagram, id: &str) -> &'a Block {
    d.blocks
        .iter()
        .find(|b| b.id == id)
        .unwrap_or_else(|| panic!("no block {id}"))
}

fn edge<'a>(d: &'a Diagram, from: &str, to: &str, kind: EdgeKind) -> Option<&'a Edge> {
    d.edges
        .iter()
        .find(|e| e.from == from && e.to == to && e.kind == kind)
}

#[test]
fn agents_variables_and_parameters() {
    let d = wolf_sheep();
    let agents: Vec<&str> = d
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Agent)
        .map(|b| b.id.as_str())
        .collect();
    assert_eq!(
        agents,
        [
            "agent:OBSERVER",
            "agent:TURTLES",
            "agent:PATCHES",
            "agent:SHEEP",
            "agent:WOLVES"
        ]
    );
    assert_eq!(
        block(&d, "var:TURTLES:ENERGY").owner.as_deref(),
        Some("agent:TURTLES")
    );
    assert_eq!(block(&d, "var:OBSERVER:MAX-SHEEP").name, "max-sheep");
    assert_eq!(
        block(&d, "param:INITIAL-NUMBER-SHEEP").detail.as_deref(),
        Some("slider 0 to 250")
    );
    assert_eq!(block(&d, "agent:TURTLES").height, AGENT_HEADER + ROW_HEIGHT);
    let loc = block(&d, "agent:WOLVES").location.clone().unwrap();
    assert_eq!(&WOLF_SHEEP[loc.start..loc.end], "wolves");
}

#[test]
fn lanes_beside_the_sequence_both_ways() {
    // Three steps in sequence; "Ports" holds a state the first step changes, "Boats" one
    // the last step changes. Each state block sits past the steps, level with its step.
    for direction in [Direction::Down, Direction::Right] {
        let mut f = FlowFile {
            chart: Some(ChartSettings {
                direction,
                ..ChartSettings::default()
            }),
            ..FlowFile::default()
        };
        let mut add = |id: &str, kind: ConceptKind, name: &str, owner: Option<&str>| {
            let (k, role) = kind.block_kind();
            f.planned.push(PlannedBlock {
                id: id.into(),
                kind: k,
                name: name.into(),
                owner: owner.map(String::from),
                detail: None,
                x: 999.0,
                y: 999.0,
                note: None,
                role,
                description: None,
                code: None,
                slider: false,
                conventions: Vec::new(),
                style: None,
            });
        };
        add("concept:1", ConceptKind::Social, "Sail", None);
        add("concept:2", ConceptKind::Social, "Fish", None);
        add("concept:3", ConceptKind::Social, "Sell", None);
        add("concept:4", ConceptKind::Agent, "Ports", None);
        add("concept:5", ConceptKind::Agent, "Boats", None);
        add(
            "concept:6",
            ConceptKind::State,
            "Moorings",
            Some("concept:4"),
        );
        add("concept:7", ConceptKind::State, "Catch", Some("concept:5"));
        for (a, b, k) in [
            ("concept:1", "concept:2", EdgeKind::LeadsTo),
            ("concept:2", "concept:3", EdgeKind::LeadsTo),
            ("concept:1", "concept:6", EdgeKind::Influences),
            ("concept:3", "concept:7", EdgeKind::Influences),
        ] {
            f.planned_edges.push(PlannedEdge {
                from: a.into(),
                to: b.into(),
                kind: k,
                after: None,
                sign: None,
                slider: None,
                label: None,
                from_side: None,
                to_side: None,
            });
        }
        f.lay_out_again();
        let d = diagram(&model("", "", ""), &[], Some(&f));
        let across = direction == Direction::Right;
        let along = |id: &str| {
            let b = block(&d, id);
            if across {
                b.x + b.width / 2.0
            } else {
                b.y + b.height / 2.0
            }
        };
        let beyond = |id: &str| {
            let b = block(&d, id);
            if across { b.y } else { b.x }
        };
        let steps_end = ["concept:1", "concept:2", "concept:3"]
            .iter()
            .map(|id| {
                let b = block(&d, id);
                if across {
                    b.y + b.height
                } else {
                    b.x + b.width
                }
            })
            .fold(f64::MIN, f64::max);
        for c in ["concept:4", "concept:5"] {
            assert!(beyond(c) >= steps_end + CHANNEL, "{direction:?} {c}");
        }
        // Ports with the first step, Boats with the last, so Ports comes first along the
        // sequence; neither overlaps the other.
        assert!(along("concept:4") < along("concept:5"), "{direction:?}");
        let (p, b) = (block(&d, "concept:4"), block(&d, "concept:5"));
        let apart = if across {
            p.x + p.width <= b.x
        } else {
            p.y + p.height <= b.y
        };
        assert!(apart, "{direction:?}");
        // The rows go with their block.
        assert_eq!(
            block(&d, "concept:7").container.as_deref(),
            Some("concept:5")
        );
        assert_eq!(
            (block(&d, "concept:7").x, block(&d, "concept:7").y),
            (b.x, b.y + AGENT_HEADER)
        );
    }
}

#[test]
fn rows_follow_the_steps_that_use_them() {
    // Globals read by steps lower in the diagram come lower in globals' block; one no step
    // uses comes last.
    let code = "globals [ unused late early ]\n\nto setup\n  set early 1\nend\n\nto go\n  first\n  second\nend\n\nto first\n  set early early + 1\nend\n\nto second\n  set late early\nend\n";
    let d = diagram(&model(code, "", ""), &[], None);
    let at = |id: &str| block(&d, id).y;
    let rows: Vec<&str> = {
        let mut r: Vec<&Block> = d
            .blocks
            .iter()
            .filter(|b| b.container.as_deref() == Some("agent:OBSERVER"))
            .collect();
        r.sort_by(|a, b| a.y.total_cmp(&b.y));
        r.iter().map(|b| b.name.as_str()).collect()
    };
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[2], "unused");
    let mean = |procs: &[&str]| {
        procs
            .iter()
            .map(|p| at(p) + block(&d, p).height / 2.0)
            .sum::<f64>()
            / procs.len() as f64
    };
    let early = mean(&["proc:SETUP", "proc:FIRST", "proc:SECOND"]);
    let late = mean(&["proc:SECOND"]);
    assert_eq!(
        rows[..2],
        if early <= late {
            ["early", "late"]
        } else {
            ["late", "early"]
        }
    );
    // The rows sit one under another in the block, which is as tall as its rows.
    let g = block(&d, "agent:OBSERVER");
    assert_eq!(g.height, AGENT_HEADER + 3.0 * ROW_HEIGHT);
    assert_eq!(
        block(&d, "var:OBSERVER:UNUSED").y,
        g.y + AGENT_HEADER + 2.0 * ROW_HEIGHT
    );
}

#[test]
fn a_built_state_is_the_row_of_its_variable() {
    let code = "globals [ stock ]\n";
    let mut f = FlowFile::default();
    let (k, role) = ConceptKind::State.block_kind();
    f.planned.push(PlannedBlock {
        id: "concept:1".into(),
        kind: k,
        name: "Fish stock".into(),
        owner: None,
        detail: None,
        x: 0.0,
        y: 0.0,
        note: None,
        role,
        description: None,
        code: Some("var:OBSERVER:STOCK".into()),
        slider: false,
        conventions: Vec::new(),
        style: None,
    });
    let d = diagram(&model(code, "", ""), &[], Some(&f));
    let state = block(&d, "concept:1");
    assert_eq!(state.container.as_deref(), Some("agent:OBSERVER"));
    // The variable it stands for isn't a second row.
    assert_eq!(block(&d, "var:OBSERVER:STOCK").container, None);
    assert_eq!(
        block(&d, "agent:OBSERVER").height,
        AGENT_HEADER + ROW_HEIGHT
    );
}

#[test]
fn patches_and_globals_are_always_drawn() {
    // A model with no code has both, named "patches" and "globals".
    let d = diagram(&model("", "", ""), &[], None);
    let agents: Vec<(&str, &str)> = d
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Agent)
        .map(|b| (b.id.as_str(), b.name.as_str()))
        .collect();
    assert_eq!(
        agents,
        [("agent:OBSERVER", "globals"), ("agent:PATCHES", "patches")]
    );
    assert!(d.blocks.iter().all(|b| b.location.is_none()));
    // In Wolf Sheep the observer's block, which holds the declared globals, has the same
    // name.
    assert_eq!(block(&wolf_sheep(), "agent:OBSERVER").name, "globals");
}

#[test]
fn a_breed_standing_in_for_the_patches_or_the_observer_is_marked() {
    // Dust-Bowl's built code had both.
    let code = "breed [ homesteads homestead ]\nbreed [ patches-2 patch ]\n\
                    breed [ observer observer-2 ]\npatches-own [ topsoil ]\n";
    let d = diagram(&model(code, "", ""), &[], None);
    let warning = |id: &str| block(&d, id).warning.clone().unwrap_or_default();
    assert!(warning("agent:PATCHES-2").contains("NetLogo's own patches"));
    // A breed named `observer` shares the globals' block, which is then marked.
    assert!(warning("agent:OBSERVER").contains("NetLogo's observer"));
    for id in ["agent:HOMESTEADS", "agent:PATCHES"] {
        assert_eq!(block(&d, id).warning, None, "{id}");
    }
}

#[test]
fn what_setup_starts_the_model_with() {
    // Dust-Bowl's setup, shortened.
    let code = "breed [ homesteads homestead ]\nhomesteads-own [ debt ]\npatches-own [ topsoil owner ]\n\
                    globals [ rain base-yield month seasons ]\n\
                    to setup\n  clear-all\n  read-data\n  set base-yield 15  ; bushels an acre\n\
                    \x20 setup-calendar\n  ask patches [\n    set topsoil initial-topsoil\n    set owner nobody\n  ]\n\
                    \x20 repeat initial-number [\n    ask one-of patches [ sprout-homesteads 1 [ set debt 800 * base-yield ] ]\n  ]\n\
                    \x20 set month 1\n  reset-ticks\nend\n\
                    to read-data\n  ; The rain of each month, from the file.\n  set rain csv:from-file \"rain.csv\"\nend\n\
                    to setup-calendar\n  ; The seasons.\n  set seasons [ \"winter\" \"spring\" ]\nend\n\
                    to go\n  set month month + 1\n  tick\nend\n";
    let widgets = r#"    <slider x="0" y="0" width="100" height="40" variable="initial-topsoil" min="0" max="1" step="0.1" default="1" direction="Horizontal"></slider>
    <slider x="0" y="50" width="100" height="40" variable="initial-number" min="0" max="20" step="1" default="10" direction="Horizontal"></slider>"#;
    let d = diagram(&model(code, widgets, ""), &[], None);
    let s = d.setup.expect("setup's values");
    let row = |v: &str| {
        s.starts
            .iter()
            .find(|x| x.variable == v)
            .unwrap_or_else(|| panic!("{v}: {s:#?}"))
    };
    assert_eq!(row("rain").source, setup::Source::Data);
    assert_eq!(row("rain").via.as_deref(), Some("read-data"));
    assert_eq!(
        row("rain").note.as_deref(),
        Some("The rain of each month, from the file.")
    );
    assert_eq!(row("base-yield").source, setup::Source::Value);
    assert_eq!(row("base-yield").note.as_deref(), Some("bushels an acre"));
    assert_eq!(row("seasons").via.as_deref(), Some("setup-calendar"));
    assert_eq!(row("topsoil").owner, "agent:PATCHES");
    assert_eq!(row("topsoil").source, setup::Source::Widget);
    assert_eq!(row("topsoil").widget.as_deref(), Some("slider"));
    assert_eq!(row("owner").source, setup::Source::Value);
    assert_eq!(row("debt").owner, "agent:HOMESTEADS");
    assert_eq!(row("debt").source, setup::Source::Formula);
    assert_eq!(row("month").value, "1");
    assert_eq!(
        s.counts,
        [setup::Count {
            owner: "agent:HOMESTEADS".into(),
            count: "initial-number".into()
        }]
    );
}

#[test]
fn a_chain_of_ifs_on_one_value_drafts_as_one_decision_with_outcomes() {
    let outcomes_of = |f: &FlowFile, name: &str| -> Vec<(String, String)> {
        let id = &f.planned.iter().find(|p| p.name == name).unwrap().id;
        let to = |id: &str| f.planned.iter().find(|p| p.id == id).unwrap().name.clone();
        concept::outcomes(f, id)
            .into_iter()
            .map(|(l, t)| (l.to_owned(), to(t)))
            .collect()
    };
    // On a variable: an outcome running no step (bookkeeping) is left out.
    let code = "breed [ homesteads homestead ]\nhomesteads-own [ choice ]\n\
                    to go\n  ask homesteads [\n    if choice = \"expand\" [ expand-fields ]\n    if choice = \"hold\" [ hold ]\n\
                    \x20   if choice = \"retire\" [ set choice \"gone\" ]\n    if \"conserve\" = choice [ conserve-soil ]\n  ]\n\
                    \x20 sell-wheat\n  tick\nend\n\
                    to expand-fields\nend\nto hold\nend\nto conserve-soil\nend\nto sell-wheat\nend\n";
    let d = diagram(&model(code, "", ""), &[], None);
    let mut f = FlowFile::default();
    f.edit_concepts(&draft::draft(&f, &d, code, false)).unwrap();
    let names: Vec<String> = f.planned.iter().map(|p| p.name.clone()).collect();
    assert_eq!(
        names,
        [
            "Choice",
            "Expand fields",
            "Hold",
            "Conserve soil",
            "Sell wheat"
        ]
    );
    let choice = f.planned.iter().find(|p| p.name == "Choice").unwrap();
    assert_eq!(choice.kind, BlockKind::Decision);
    assert_eq!(choice.code.as_deref(), Some("var:HOMESTEADS:CHOICE"));
    assert_eq!(choice.owner.as_deref(), Some("agent:HOMESTEADS"));
    assert_eq!(
        outcomes_of(&f, "Choice"),
        [
            ("expand".into(), "Expand fields".into()),
            ("hold".into(), "Hold".into()),
            ("conserve".into(), "Conserve soil".into())
        ]
    );
    // Every outcome's step leads on to the next step.
    let sell = &f
        .planned
        .iter()
        .find(|p| p.name == "Sell wheat")
        .unwrap()
        .id;
    assert_eq!(
        f.planned_edges
            .iter()
            .filter(|e| e.to == *sell && e.kind == EdgeKind::LeadsTo)
            .count(),
        3
    );
    // What Build code writes for a reporter's answer drafts back as the reporter.
    let code = "to go\n  let the-august-choice august-choice\n  if the-august-choice = \"expand\" [\n    expand-fields\n  ]\n\
                    \x20 if the-august-choice = \"hold\" [\n    hold\n  ]\n  tick\nend\n\
                    to-report august-choice\n  report \"hold\"\nend\nto expand-fields\nend\nto hold\nend\n";
    let d = diagram(&model(code, "", ""), &[], None);
    let mut f = FlowFile::default();
    f.edit_concepts(&draft::draft(&f, &d, code, false)).unwrap();
    let choice = f
        .planned
        .iter()
        .find(|p| p.name == "August choice")
        .unwrap();
    assert_eq!(choice.code.as_deref(), Some("proc:AUGUST-CHOICE"));
    assert_eq!(
        outcomes_of(&f, "August choice"),
        [
            ("expand".into(), "Expand fields".into()),
            ("hold".into(), "Hold".into())
        ]
    );
    // One test of a value is a yes/no decision still.
    let code =
        "globals [ mode ]\nto go\n  if mode = \"dry\" [ dry-out ]\n  tick\nend\nto dry-out\nend\n";
    let d = diagram(&model(code, "", ""), &[], None);
    let mut f = FlowFile::default();
    f.edit_concepts(&draft::draft(&f, &d, code, false)).unwrap();
    assert!(f.planned_edges.iter().any(|e| e.kind == EdgeKind::Yes));
}

#[test]
fn a_concept_chart_drafted_from_go() {
    // Dust-Bowl's go, shortened.
    let code = "breed [ homesteads homestead ]\nhomesteads-own [ debt ]\nglobals [ month storms ]\n\
                    to go\n  set month (ticks mod 12) + 1\n  if month = 1 [ set storms 0 ]\n  set-price\n  weather\n\
                    \x20 ask patches [\n    update-moisture\n    update-cover\n    erode-topsoil\n    restore-topsoil\n  ]\n\
                    \x20 if month = 7 [\n    ask homesteads [ harvest ]\n    ask homesteads with [ debt-too-high? ] [ abandon-land ]\n  ]\n\
                    \x20 if month = 8 [ ask homesteads [ plow-land ] ]\n  ask patches [ recolor ]\n  tick\nend\n\
                    to set-price\nend\nto weather\nend\nto update-moisture\nend\nto update-cover\nend\n\
                    to erode-topsoil\nend\nto restore-topsoil\nend\nto harvest\n  set debt debt - 1\nend\n\
                    to abandon-land\n  die\nend\nto plow-land\nend\nto recolor\n  set pcolor brown\nend\n\
                    to-report debt-too-high?\n  report debt > 2\nend\n";
    let d = diagram(&model(code, "", ""), &[], None);
    let edits = draft::draft(&FlowFile::default(), &d, code, false);
    let mut f = FlowFile::default();
    f.edit_concepts(&edits).unwrap();
    let name = |id: &str| f.planned.iter().find(|p| p.id == id).unwrap().name.clone();
    let names: Vec<String> = f.planned.iter().map(|p| p.name.clone()).collect();
    assert_eq!(
        names,
        [
            "Set price",
            "Weather",
            "Update moisture and cover; erode and restore topsoil",
            "July?",
            "Harvest",
            "Debt too high?",
            "Abandon land",
            "August?",
            "Plow land",
            "Each time step go also runs, for the view: recolor.",
        ],
        "{edits:#?}"
    );
    // The four soil steps are one concept, standing for all four procedures.
    let soil = f
        .planned
        .iter()
        .find(|p| p.name.starts_with("Update"))
        .unwrap();
    assert_eq!(f.parts[&soil.id].len(), 4);
    assert_eq!(soil.owner.as_deref(), Some("agent:PATCHES"));
    // A step stands for its procedure; a decision for its reporter.
    assert!(
        f.planned
            .iter()
            .any(|p| p.name == "Weather" && p.code.as_deref() == Some("proc:WEATHER"))
    );
    assert!(f.planned.iter().any(
        |p| p.name == "Debt too high?" && p.code.as_deref() == Some("proc:DEBT-TOO-HIGH?")
    ));
    // The homesteads' steps are social; the world's natural, except the market.
    let role = |n: &str| f.planned.iter().find(|p| p.name == n).unwrap().role;
    assert_eq!(role("Harvest"), Some(concept::Role::Social));
    assert_eq!(role("Weather"), Some(concept::Role::Natural));
    assert_eq!(role("Set price"), Some(concept::Role::Social));
    // The flow: July? yes → Harvest → Debt too high? yes → Abandon land; both July?'s "no"
    // and the debt's "no" lead on to August?.
    let edge = |a: &str, b: &str| {
        f.planned_edges
            .iter()
            .find(|e| name(&e.from) == a && name(&e.to) == b)
            .map(|e| e.kind)
    };
    assert_eq!(
        edge(
            "Weather",
            "Update moisture and cover; erode and restore topsoil"
        ),
        Some(EdgeKind::LeadsTo)
    );
    assert_eq!(edge("July?", "Harvest"), Some(EdgeKind::Yes));
    assert_eq!(edge("July?", "August?"), Some(EdgeKind::No));
    assert_eq!(edge("Debt too high?", "Abandon land"), Some(EdgeKind::Yes));
    assert_eq!(edge("Debt too high?", "August?"), Some(EdgeKind::No));
    assert_eq!(edge("Abandon land", "August?"), Some(EdgeKind::LeadsTo));
    // The bookkeeping of month 1 isn't drawn. Drafted again over the chart, the steps are
    // replaced and the rest stays.
    assert!(!names.iter().any(|n| n == "January?"));
    let again = draft::draft(
        &f,
        &diagram(&model(code, "", ""), &[], Some(&f)),
        code,
        true,
    );
    assert!(matches!(&again[0], concept::ConceptEdit::Remove { ids } if ids.len() == 9));
    f.edit_concepts(&again).unwrap();
    assert_eq!(f.planned.len(), 11, "the old note and the new draft");
}

#[test]
fn go_sits_right_before_the_charts_steps_and_other_code_before_it() {
    // Dust-Bowl's chart was a column far from go, past the code's helpers.
    let code = "to go\n  grow\n  tidy\n  tick\nend\nto grow\nend\nto tidy\nend\n";
    let widgets = r#"    <button x="100" y="10" height="40" disableUntilTicks="true" forever="true" kind="Observer" width="80">go</button>"#;
    let mut f = FlowFile::default();
    let (k, role) = ConceptKind::Natural.block_kind();
    f.planned.push(PlannedBlock {
        id: "concept:1".into(),
        kind: k,
        name: "Grass grows".into(),
        owner: None,
        detail: None,
        x: 0.0,
        y: 0.0,
        note: None,
        role,
        description: None,
        code: Some("proc:GROW".into()),
        slider: false,
        conventions: Vec::new(),
        style: None,
    });
    let d = diagram(&model(code, widgets, ""), &[], Some(&f));
    let (go, grass, tidy) = (
        block(&d, "proc:GO"),
        block(&d, "concept:1"),
        block(&d, "proc:TIDY"),
    );
    assert_eq!(go.x + go.width + COLUMN_GAP, grass.x, "{go:?} {grass:?}");
    assert!(tidy.x + tidy.width <= go.x, "{tidy:?} {go:?}");
}

#[test]
fn a_behavior_paradigm_is_one_row_of_its_agent_type() {
    // Dust-Bowl-wind's paradigm was 59 of its chart's 238 blocks.
    let code = "breed [ homesteads homestead ]\nhomesteads-own [ debt logos-action ]\n\
                    to setup\n  clear-all\n  create-homesteads 2\n  logos-init-homesteads-behavior\n  reset-ticks\nend\n\
                    to go\n  ask homesteads [ plow ]\n  tick\nend\n\
                    to plow\n  logos-decide-homesteads\nend\n\
                    to logos-init-homesteads-behavior\n  ask homesteads [ set logos-action \"hold\" ]\nend\n\
                    to logos-decide-homesteads\n  set logos-action logos-pick (list expand-utility 0)\nend\n\
                    to-report logos-pick [ u ]\n  report ifelse-value (first u > 0) [ \"expand\" ] [ \"hold\" ]\nend\n\
                    to-report expand-utility\n  report 1 - debt\nend\n";
    let mut d = diagram(&model(code, "", ""), &[], None);
    assert!(
        d.blocks.iter().all(|b| !b.name.starts_with("logos-")),
        "{:?}",
        d.blocks.iter().map(|b| &b.name).collect::<Vec<_>>()
    );
    let row = block(&d, "behavior:HOMESTEADS");
    assert_eq!(row.kind, BlockKind::Variable);
    assert_eq!(row.container.as_deref(), Some("agent:HOMESTEADS"));
    let b = row.behavior.clone().unwrap();
    assert_eq!(b.variables, ["logos-action"]);
    assert_eq!(b.procedures.len(), 3, "{b:?}");
    // The model's steps run the row, and the row asks the model's reporter.
    let has = |from: &str, to: &str| d.edges.iter().any(|e| e.from == from && e.to == to);
    assert!(has("proc:SETUP", "behavior:HOMESTEADS"));
    assert!(has("proc:PLOW", "behavior:HOMESTEADS"));
    assert!(has("behavior:HOMESTEADS", "proc:EXPAND-UTILITY"));
    assert!(d.edges.iter().all(|e| e.from != e.to));
    // The settings beside the model name the paradigm and its options.
    behavior::name(
        &mut d,
        "[breeds.homesteads]\nparadigm = \"random-utility\"\n\
             [[breeds.homesteads.options]]\nname = \"expand\"\n\
             [[breeds.homesteads.options]]\nname = \"hold\"\n",
    );
    let row = block(&d, "behavior:HOMESTEADS");
    assert_eq!(row.name, "behavior: random-utility");
    assert_eq!(
        row.detail.as_deref(),
        Some("chooses expand or hold (logos-behavior.nls)")
    );
    // A model without a paradigm has no row.
    assert!(wolf_sheep().blocks.iter().all(|b| b.behavior.is_none()));
}

#[test]
fn a_behavior_paradigm_with_the_new_names_is_one_row_too() {
    // The library's names say what they are; the chart takes them from the
    // generated file the model includes, and leaves the model's own alone.
    let library = "; Expected global parameters (define as Interface sliders or in globals [...]):\n\
                       ;   logit-beta (default 1, range 0 .. 10)\n\
                       globals [ replicate ]\n\
                       to-report random-argmax [ values ]\n  let best max values\n  report position best values\nend\n\
                       to init-homesteads-behavior\n  ask homesteads [ set action \"hold\" ]\nend\n\
                       to decide-homesteads\n  let options (list \"expand\" \"hold\")\n  set action item (random-argmax (list expand-utility logit-beta)) options\nend\n";
    let code = "__includes [ \"behavior.nls\" ]\nbreed [ homesteads homestead ]\nhomesteads-own [ debt action ]\n\
                    to setup\n  clear-all\n  create-homesteads 2\n  init-homesteads-behavior\n  reset-ticks\nend\n\
                    to go\n  ask homesteads [ plow ]\n  tick\nend\n\
                    to plow\n  decide-homesteads\n  set debt debt + 1\nend\n\
                    to-report expand-utility\n  report 1 - debt\nend\n";
    let widgets = "<slider x=\"0\" y=\"0\" width=\"170\" height=\"50\" min=\"0\" max=\"10\" default=\"1\" step=\"0.1\" direction=\"Horizontal\" display=\"logit-beta\" variable=\"logit-beta\"></slider>";
    let d = diagram(
        &model(code, widgets, ""),
        &[("behavior.nls".into(), library.into())],
        None,
    );
    let row = block(&d, "behavior:HOMESTEADS");
    let b = row.behavior.clone().unwrap();
    assert_eq!(b.variables, ["replicate", "action"], "{b:?}");
    assert_eq!(b.settings, ["logit-beta"], "{b:?}");
    assert_eq!(b.procedures.len(), 3, "{b:?}");
    assert!(
        row.detail.as_deref().unwrap().contains("(behavior.nls)"),
        "{row:?}"
    );
    // The model's own blocks stay; the generated ones (and its locals) are folded or never drawn.
    let names: Vec<&str> = d.blocks.iter().map(|b| b.name.as_str()).collect();
    for own in ["debt", "plow", "expand-utility"] {
        assert!(
            names.iter().any(|n| n.eq_ignore_ascii_case(own)),
            "{own}: {names:?}"
        );
    }
    for folded in [
        "action",
        "decide-homesteads",
        "random-argmax",
        "logit-beta",
        "best",
    ] {
        assert!(
            !names.iter().any(|n| n.eq_ignore_ascii_case(folded)),
            "{folded}: {names:?}"
        );
    }
}

#[test]
fn a_concept_block_built_into_a_stand_in_breed_is_marked() {
    // A chart's "patches" agent type that was built into the stand-in breed `patches-2`.
    let mut f = FlowFile::default();
    let (k, role) = ConceptKind::Agent.block_kind();
    f.planned.push(PlannedBlock {
        id: "concept:1".into(),
        kind: k,
        name: "patches".into(),
        owner: None,
        detail: None,
        x: 0.0,
        y: 0.0,
        note: None,
        role,
        description: None,
        code: Some("agent:PATCHES-2".into()),
        slider: false,
        conventions: Vec::new(),
        style: None,
    });
    let code = "breed [ patches-2 patch ]\n";
    let d = diagram(&model(code, "", ""), &[], Some(&f));
    let w = block(&d, "concept:1").warning.clone().unwrap_or_default();
    assert!(w.contains("`patches-2`"), "{w}");
}

#[test]
fn procedures_with_entries_and_contexts() {
    let d = wolf_sheep();
    assert_eq!(
        block(&d, "proc:SETUP").entry.as_deref(),
        Some("button, experiment")
    );
    assert_eq!(
        block(&d, "proc:GO").entry.as_deref(),
        Some("forever button, experiment")
    );
    assert_eq!(block(&d, "proc:GRASS").kind, BlockKind::Reporter);
    // From the comments.
    assert_eq!(
        block(&d, "proc:MOVE").owner.as_deref(),
        Some("agent:TURTLES")
    );
    assert_eq!(
        block(&d, "proc:EAT-SHEEP").owner.as_deref(),
        Some("agent:WOLVES")
    );
    assert_eq!(
        block(&d, "proc:GROW-GRASS").owner.as_deref(),
        Some("agent:PATCHES")
    );
    // From the callers: only `ask sheep` runs eat-grass; both breeds run death.
    assert_eq!(
        block(&d, "proc:EAT-GRASS").owner.as_deref(),
        Some("agent:SHEEP")
    );
    assert_eq!(block(&d, "proc:DEATH").owner, None);
    assert_eq!(
        block(&d, "proc:GO").owner.as_deref(),
        Some("agent:OBSERVER")
    );
    let loc = block(&d, "proc:EAT-GRASS").location.clone().unwrap();
    assert_eq!(&WOLF_SHEEP[loc.start..loc.end], "eat-grass");
}

#[test]
fn calls_reads_writes_creates_and_removes() {
    let d = wolf_sheep();
    // One edge per context `go` runs move in.
    let moves: Vec<Option<&str>> = d
        .edges
        .iter()
        .filter(|e| e.from == "proc:GO" && e.to == "proc:MOVE" && e.kind == EdgeKind::Calls)
        .map(|e| e.context.as_deref())
        .collect();
    assert_eq!(moves, [Some("agent:SHEEP"), Some("agent:WOLVES")]);
    let eat = edge(&d, "proc:GO", "proc:EAT-GRASS", EdgeKind::Calls).unwrap();
    assert_eq!(eat.context.as_deref(), Some("agent:SHEEP"));
    assert!(!eat.conditional);
    assert!(edge(&d, "proc:GO", "var:TURTLES:ENERGY", EdgeKind::Writes).is_some());
    assert!(edge(&d, "proc:GO", "var:TURTLES:ENERGY", EdgeKind::Reads).is_some());
    assert!(edge(&d, "proc:SETUP", "var:OBSERVER:MAX-SHEEP", EdgeKind::Writes).is_some());
    assert!(
        edge(
            &d,
            "proc:SETUP",
            "param:INITIAL-NUMBER-SHEEP",
            EdgeKind::Reads
        )
        .is_some()
    );
    assert!(edge(&d, "proc:SETUP", "agent:SHEEP", EdgeKind::Creates).is_some());
    assert!(edge(&d, "proc:SETUP", "agent:WOLVES", EdgeKind::Creates).is_some());
    // `hatch` in a procedure only sheep run makes sheep.
    assert!(edge(&d, "proc:REPRODUCE-SHEEP", "agent:SHEEP", EdgeKind::Creates).is_some());
    assert!(
        edge(
            &d,
            "proc:GROW-GRASS",
            "var:PATCHES:COUNTDOWN",
            EdgeKind::Writes
        )
        .unwrap()
        .conditional
    );
    let w = edge(&d, "proc:EAT-SHEEP", "var:TURTLES:ENERGY", EdgeKind::Writes).unwrap();
    assert!(w.conditional);
    // `ask prey [ die ]` doesn't say what prey is, so it isn't the wolf dying.
    assert!(
        !d.edges
            .iter()
            .any(|e| e.from == "proc:EAT-SHEEP" && e.kind == EdgeKind::Removes)
    );
    // `die` in death removes whoever runs it: sheep and wolves.
    assert!(edge(&d, "proc:DEATH", "agent:SHEEP", EdgeKind::Removes).is_some());
    assert!(edge(&d, "proc:DEATH", "agent:WOLVES", EdgeKind::Removes).is_some());
}

#[test]
fn schedule_of_go_in_code_order() {
    let d = wolf_sheep();
    assert_eq!(d.schedules[0].entry, "proc:SETUP");
    let go = &d.schedules[1];
    // Procedures that aren't entries have their steps too, after the entries.
    assert!(
        d.schedules
            .iter()
            .skip(2)
            .all(|s| block(&d, &s.entry).entry.is_none())
    );
    assert_eq!(go.entry, "proc:GO");
    let steps: Vec<(&str, Option<&str>)> = go
        .steps
        .iter()
        .map(|s| (s.block.as_str(), s.context.as_deref()))
        .collect();
    assert_eq!(
        steps,
        [
            ("proc:MOVE", Some("agent:SHEEP")),
            ("proc:EAT-GRASS", Some("agent:SHEEP")),
            ("proc:DEATH", Some("agent:SHEEP")),
            ("proc:REPRODUCE-SHEEP", Some("agent:SHEEP")),
            ("proc:MOVE", Some("agent:WOLVES")),
            ("proc:EAT-SHEEP", Some("agent:WOLVES")),
            ("proc:DEATH", Some("agent:WOLVES")),
            ("proc:GROW-GRASS", Some("agent:PATCHES")),
        ]
    );
    assert!(edge(&d, "proc:MOVE", "proc:EAT-GRASS", EdgeKind::RunsAfter).is_some());
    assert!(edge(&d, "proc:DEATH", "proc:GROW-GRASS", EdgeKind::RunsAfter).is_some());
}

#[test]
fn metrics_from_monitors_plots_and_experiments() {
    let d = wolf_sheep();
    let m = block(&d, "metric:monitor:count grass");
    assert_eq!(m.name, "grass");
    assert!(
        edge(
            &d,
            "metric:monitor:count grass",
            "proc:GRASS",
            EdgeKind::Calls
        )
        .is_some()
    );
    assert!(
        edge(
            &d,
            "metric:plot:populations",
            "agent:SHEEP",
            EdgeKind::Reads
        )
        .is_some()
    );
    assert_eq!(
        block(&d, "metric:plot:populations").detail.as_deref(),
        Some("plot, 1 pens")
    );
    let e = block(&d, "metric:experiment:max-sheep");
    assert_eq!(e.detail.as_deref(), Some("BehaviorSpace metric: baseline"));
    assert!(
        edge(
            &d,
            "metric:experiment:max-sheep",
            "var:OBSERVER:MAX-SHEEP",
            EdgeKind::Reads
        )
        .is_some()
    );
}

#[test]
fn data_files_read_and_written() {
    let code = "globals [ rows ]
to setup
  load
  save
end
to load
  file-open \"data/map.txt\"
  set rows file-read
  file-close
end
to save
  file-open \"out.txt\"
  file-print rows
  file-close
  export-plot \"populations\" \"plot.csv\"
end
";
    let d = diagram(
        &model(
            code,
            r#"<button x="1" y="1" height="9" forever="false" kind="Observer" width="9">setup</button>"#,
            "",
        ),
        &[],
        None,
    );
    assert_eq!(
        block(&d, "data:data/map.txt").detail.as_deref(),
        Some("read")
    );
    assert_eq!(block(&d, "data:out.txt").detail.as_deref(), Some("written"));
    assert_eq!(
        block(&d, "data:plot.csv").detail.as_deref(),
        Some("written")
    );
    assert!(edge(&d, "proc:LOAD", "data:data/map.txt", EdgeKind::Reads).is_some());
    assert!(edge(&d, "proc:SAVE", "data:out.txt", EdgeKind::Writes).is_some());
    // Inputs on the left, outputs on the right.
    assert_eq!(block(&d, "data:data/map.txt").x, 0.0);
    assert!(block(&d, "data:out.txt").x > block(&d, "agent:OBSERVER").x);
}

#[test]
fn locals_are_not_model_names() {
    // A procedure argument or `let` can't be named like a global, but an anonymous
    // procedure argument is checked here too.
    let code = "globals [ total ]
to add [ amount ]
  let step amount
  set total total + step
  foreach [1 2] [ x -> set total total + x ]
end
";
    let d = diagram(&model(code, "", ""), &[], None);
    let uses: Vec<&str> = d
        .edges
        .iter()
        .filter(|e| e.from == "proc:ADD")
        .map(|e| e.to.as_str())
        .collect();
    assert_eq!(uses, ["var:OBSERVER:TOTAL", "var:OBSERVER:TOTAL"]);
}

#[test]
fn layout_columns() {
    let d = wolf_sheep();
    let x = |id: &str| block(&d, id).x;
    assert_eq!(x("param:INITIAL-NUMBER-SHEEP"), 0.0);
    assert!(x("proc:GO") > x("param:INITIAL-NUMBER-SHEEP"));
    assert!(x("proc:MOVE") > x("proc:GO"));
    assert!(x("agent:SHEEP") > x("proc:MOVE"));
    assert!(x("metric:plot:populations") > x("agent:SHEEP"));
    // Variables sit inside their agent.
    let t = block(&d, "agent:TURTLES");
    let v = block(&d, "var:TURTLES:ENERGY");
    assert_eq!((v.x, v.y), (t.x, t.y + AGENT_HEADER));
    // No two top-level blocks overlap.
    let top: Vec<&Block> = d
        .blocks
        .iter()
        .filter(|b| b.kind != BlockKind::Variable)
        .collect();
    for (i, a) in top.iter().enumerate() {
        for b in &top[i + 1..] {
            let apart = a.x + a.width <= b.x
                || b.x + b.width <= a.x
                || a.y + a.height <= b.y
                || b.y + b.height <= a.y;
            assert!(apart, "{} overlaps {}", a.id, b.id);
        }
    }
}

#[test]
fn diagram_file_positions_notes_planned_and_missing() {
    let mut f = FlowFile::default();
    f.blocks.insert(
        "agent:TURTLES".into(),
        SavedBlock {
            x: Some(1000.0),
            y: Some(2000.0),
            hidden: false,
            note: Some("all animals".into()),
        },
    );
    f.blocks.insert("proc:GONE".into(), SavedBlock::default());
    f.blocks.insert(
        "proc:GRASS".into(),
        SavedBlock {
            hidden: true,
            ..SavedBlock::default()
        },
    );
    f.planned.push(PlannedBlock {
        id: "user:1".into(),
        kind: BlockKind::Process,
        name: "age".into(),
        owner: Some("agent:TURTLES".into()),
        detail: None,
        x: 5.0,
        y: 6.0,
        note: None,
        role: None,
        description: None,
        code: None,
        slider: false,
        conventions: Vec::new(),
        style: None,
    });
    f.planned_edges.push(PlannedEdge {
        from: "proc:GO".into(),
        to: "user:1".into(),
        kind: EdgeKind::Calls,
        after: None,
        sign: None,
        slider: None,
        label: None,
        from_side: None,
        to_side: None,
    });
    // A planned block whose code exists is the bound block: it isn't drawn twice, and
    // when the code goes (an undo), it is planned again.
    f.planned.push(PlannedBlock {
        id: "proc:GO".into(),
        kind: BlockKind::Process,
        name: "go".into(),
        owner: None,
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
    // Where a planned block was is where its code's block goes.
    f.planned.push(PlannedBlock {
        id: "proc:EAT-GRASS".into(),
        kind: BlockKind::Process,
        name: "eat-grass".into(),
        owner: None,
        detail: None,
        x: 4000.0,
        y: 40.0,
        note: None,
        role: None,
        description: None,
        code: None,
        slider: false,
        conventions: Vec::new(),
        style: None,
    });
    // A planned variable is a row of its agent.
    f.planned.push(PlannedBlock {
        id: "var:SHEEP:WOOL".into(),
        kind: BlockKind::Variable,
        name: "wool".into(),
        owner: Some("agent:SHEEP".into()),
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
    let text = f.to_json();
    let back = FlowFile::parse(&text).unwrap();
    assert_eq!(back, f);

    let d = diagram(&model(WOLF_SHEEP, WIDGETS, EXPERIMENTS), &[], Some(&back));
    let t = block(&d, "agent:TURTLES");
    assert_eq!((t.x, t.y), (1000.0, 2000.0));
    assert_eq!(t.note.as_deref(), Some("all animals"));
    let v = block(&d, "var:TURTLES:ENERGY");
    assert_eq!((v.x, v.y), (1000.0, 2000.0 + AGENT_HEADER));
    assert!(block(&d, "proc:GRASS").hidden);
    assert_eq!(block(&d, "user:1").state, BlockState::Planned);
    assert!(
        edge(&d, "proc:GO", "user:1", EdgeKind::Calls)
            .unwrap()
            .planned
    );
    assert_eq!(d.missing, ["proc:GONE"]);
    assert_eq!(d.blocks.iter().filter(|b| b.id == "proc:GO").count(), 1);
    assert_eq!(block(&d, "proc:GO").state, BlockState::Bound);
    let e = block(&d, "proc:EAT-GRASS");
    assert_eq!((e.x, e.y), (4000.0, 40.0));
    let sheep = block(&d, "agent:SHEEP");
    assert_eq!(sheep.height, AGENT_HEADER + ROW_HEIGHT);
    assert_eq!(block(&d, "var:SHEEP:WOOL").y, sheep.y + AGENT_HEADER);
}

#[test]
fn decisions_and_analyses_from_outside_the_model() {
    let extras = [
        Extra {
            id: "decision:SHEEP".into(),
            kind: BlockKind::Decision,
            name: "Satisficing".into(),
            detail: Some("decision rule, moore-radius".into()),
            owner: Some("agent:SHEEP".into()),
            edges: vec![
                ("proc:EAT-GRASS".into(), EdgeKind::Calls),
                ("proc:NOT-THERE".into(), EdgeKind::Calls),
            ],
        },
        Extra {
            id: "analysis:baseline:0".into(),
            kind: BlockKind::Analysis,
            name: "Line over ticks".into(),
            detail: None,
            owner: None,
            edges: vec![("metric:experiment:max-sheep".into(), EdgeKind::Reads)],
        },
    ];
    let d = diagram_with(&model(WOLF_SHEEP, WIDGETS, EXPERIMENTS), &[], None, &extras);
    assert!(edge(&d, "decision:SHEEP", "proc:EAT-GRASS", EdgeKind::Calls).is_some());
    assert!(!d.edges.iter().any(|e| e.to == "proc:NOT-THERE"));
    assert!(
        edge(
            &d,
            "analysis:baseline:0",
            "metric:experiment:max-sheep",
            EdgeKind::Reads
        )
        .is_some()
    );
    let x = |id: &str| block(&d, id).x;
    assert!(x("decision:SHEEP") > x("proc:GO") && x("decision:SHEEP") < x("agent:SHEEP"));
    assert!(x("analysis:baseline:0") > x("metric:experiment:max-sheep"));
}

#[test]
fn odd_process_overview_from_the_schedules() {
    let d = wolf_sheep();
    let text = odd_schedule(&d).unwrap();
    assert!(
        text.starts_with("`setup` runs, in order:\n(no procedures"),
        "{text}"
    );
    assert!(
        text.contains("Each run of `go` (a forever button repeats it), in order:\n1. `move`, by each of the sheep\n2. `eat-grass`, by each of the sheep\n"),
        "{text}"
    );
    assert!(
        text.contains("8. `grow-grass`, by each of the patches\n"),
        "{text}"
    );
}

#[test]
fn adding_to_a_model_adds_widgets_under_the_others() {
    let mut m = model(WOLF_SHEEP, WIDGETS, EXPERIMENTS);
    let before = m.typed_widgets().len();
    let lines = add_to_model(
        &mut m,
        &[Addition::Parameter {
            name: "wolf-speed".into(),
            widget: "slider".into(),
        }],
    )
    .unwrap();
    assert_eq!(lines, ["Added a slider for wolf-speed"]);
    let w = m.typed_widgets();
    assert_eq!(w.len(), before + 1);
    assert_eq!(w.last().unwrap().data.variable(), Some("wolf-speed"));
}

#[test]
fn diagram_file_checks() {
    assert!(FlowFile::parse("{\"format\":\"other\",\"version\":1}").is_err());
    assert!(FlowFile::parse("{\"format\":\"logos-flow\",\"version\":99}").is_err());
    let f = FlowFile::parse("{\"format\":\"logos-flow\",\"version\":1}").unwrap();
    assert_eq!(f, FlowFile::default());
    assert_eq!(
        file_for(Path::new("/m/Wolf Sheep.nlogox")),
        PathBuf::from("/m/Wolf Sheep.flow.json")
    );
}

#[test]
fn groups_from_code_sections_and_includes() {
    let code = "; --- @logos:section declarations ---
breed [ cows cow ]
; --- @logos:section setup ---
to setup
  create-cows 3
  graze
end
";
    let includes = [(
        "cows.nls".to_owned(),
        "to graze ; cow procedure\n  fd 1\nend\n".to_owned(),
    )];
    let d = diagram(&model(code, "", ""), &includes, None);
    assert_eq!(
        block(&d, "agent:COWS").group.as_deref(),
        Some("declarations")
    );
    assert_eq!(block(&d, "proc:SETUP").group.as_deref(), Some("setup"));
    let g = block(&d, "proc:GRAZE");
    assert_eq!(
        g.location.as_ref().unwrap().file.as_deref(),
        Some("cows.nls")
    );
    assert_eq!(g.owner.as_deref(), Some("agent:COWS"));
    assert!(edge(&d, "proc:SETUP", "proc:GRAZE", EdgeKind::Calls).is_some());
}

#[test]
fn aa4_reads_whole() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/own/aa4-combined/AA4-Combined.nlogox");
    let model = Nlogox::parse(std::fs::read_to_string(path).unwrap()).unwrap();
    let d = diagram(&model, &[], None);
    let count = |k: BlockKind| d.blocks.iter().filter(|b| b.kind == k).count();
    eprintln!(
        "AA4: {} processes, {} reporters, {} agents, {} metrics, {} data, {} edges",
        count(BlockKind::Process),
        count(BlockKind::Reporter),
        count(BlockKind::Agent),
        count(BlockKind::Metric),
        count(BlockKind::Data),
        d.edges.len()
    );
    assert_eq!(count(BlockKind::Parameter), 18);
    assert_eq!(count(BlockKind::Process) + count(BlockKind::Reporter), 46);
    assert_eq!(
        block(&d, "proc:RELEASE-PLOT").owner.as_deref(),
        Some("agent:HOUSEHOLDS")
    );
    let go = d.schedules.iter().find(|s| s.entry == "proc:GO").unwrap();
    let steps: Vec<&str> = go.steps.iter().map(|s| s.block.as_str()).collect();
    assert_eq!(
        steps,
        [
            "proc:CALCULATE-YIELD",
            "proc:SHOW-HISTORICAL-POPULATION",
            "proc:CALCULATE-HARVEST-CONSUMPTION",
            "proc:UPDATE-SOIL",
            "proc:DETERMINE-POTENTIAL-FARMS",
            "proc:CHECK-DEATH",
            "proc:ESTIMATE-HARVEST",
            "proc:DETERMINE-POTENTIAL-FARMS",
            "proc:RELEASE-PLOT",
            "proc:FIND-FARM-AND-SETTLEMENT",
            "proc:DETERMINE-POTENTIAL-FARMS",
            "proc:DETERMINE-POTENTIAL-FARMS",
            "proc:FISSIONING",
            "proc:WATER",
            "proc:SHOW-SETTLEMENTS-ON-MAP",
        ]
    );
    assert!(go.steps[1].conditional && !go.steps[0].conditional);
    assert_eq!(go.steps[8].context.as_deref(), Some("agent:HOUSEHOLDS"));
    assert!(d.blocks.iter().any(|b| b.kind == BlockKind::Data));
    // Lanes beside the steps: inputs before every
    // step, the agent types after every step past the channel, one under another without
    // overlapping, and the outputs after them.
    let of = |k: BlockKind| {
        d.blocks
            .iter()
            .filter(move |b| b.kind == k && b.container.is_none())
    };
    // Steps are the procedures and the reporters procedures call; a reporter only outputs
    // use sits with the outputs.
    let called: BTreeSet<&str> = d
        .edges
        .iter()
        .filter(|e| e.kind == EdgeKind::Calls && e.from.starts_with("proc:"))
        .map(|e| e.to.as_str())
        .collect();
    let steps = || {
        of(BlockKind::Process)
            .chain(of(BlockKind::Reporter).filter(|b| called.contains(b.id.as_str())))
    };
    let steps_right = steps().map(|b| b.x + b.width).fold(f64::MIN, f64::max);
    let steps_left = steps().map(|b| b.x).fold(f64::MAX, f64::min);
    let state_x = of(BlockKind::Agent).map(|b| b.x).fold(f64::MAX, f64::min);
    for r in of(BlockKind::Reporter).filter(|b| !called.contains(b.id.as_str())) {
        assert!(r.x > state_x, "{} with the outputs", r.id);
    }
    assert!(of(BlockKind::Parameter).all(|b| b.x + b.width < steps_left));
    let mut agents: Vec<&Block> = of(BlockKind::Agent).collect();
    assert!(agents.iter().all(|b| b.x >= steps_right + CHANNEL));
    agents.sort_by(|a, b| a.y.total_cmp(&b.y));
    for w in agents.windows(2) {
        assert!(
            w[0].y + w[0].height <= w[1].y,
            "{} overlaps {}",
            w[0].id,
            w[1].id
        );
    }
    let state_right = agents
        .iter()
        .map(|b| b.x + b.width)
        .fold(f64::MIN, f64::max);
    assert!(of(BlockKind::Metric).all(|b| b.x > state_right));
    assert!(block(&d, "proc:GO").x < block(&d, "agent:OBSERVER").x);
    // Every edge joins two blocks of the diagram.
    let ids: BTreeSet<&str> = d.blocks.iter().map(|b| b.id.as_str()).collect();
    for e in &d.edges {
        assert!(
            ids.contains(e.from.as_str()) && ids.contains(e.to.as_str()),
            "{e:?}"
        );
    }
}
