use super::*;

fn block(f: &mut FlowFile, kind: ConceptKind, name: &str) -> String {
    let id = next_id(f);
    let (k, role) = kind.block_kind();
    f.edit_concepts(&[ConceptEdit::Add {
        block: PlannedBlock {
            id: id.clone(),
            kind: k,
            name: name.into(),
            owner: None,
            detail: None,
            x: 0.0,
            y: 0.0,
            note: None,
            role,
            description: None,
            code: None,
            slider: false,
            conventions: Vec::new(),
            style: None,
        },
    }])
    .unwrap();
    id
}

fn connect(f: &mut FlowFile, from: &str, to: &str) -> EdgeKind {
    f.edit_concepts(&[ConceptEdit::Connect {
        from: from.into(),
        to: to.into(),
        kind: None,
        sign: None,
        label: None,
    }])
    .unwrap();
    f.planned_edges
        .iter()
        .find(|e| e.from == from && e.to == to)
        .unwrap()
        .kind
}

/// A fishery: weather and the fish stock, a catch decision, and a market.
fn fishery() -> (FlowFile, BTreeMap<&'static str, String>) {
    let mut f = FlowFile::default();
    let mut ids = BTreeMap::new();
    for (key, kind, name) in [
        ("fishers", ConceptKind::Agent, "Fishers"),
        ("weather", ConceptKind::Natural, "Weather"),
        ("growth", ConceptKind::Natural, "Fish grow and spawn"),
        ("go?", ConceptKind::Decision, "Go out fishing?"),
        ("fish", ConceptKind::Social, "Fish"),
        ("rest", ConceptKind::Social, "Mend nets"),
        ("sell", ConceptKind::Social, "Sell the catch"),
        ("stock", ConceptKind::State, "Fish stock"),
        ("price", ConceptKind::State, "Fish price"),
        ("note", ConceptKind::Note, "Quotas start in year 10"),
    ] {
        ids.insert(key, block(&mut f, kind, name));
    }
    (f, ids)
}

#[test]
fn patches_and_globals_own_what_is_joined_to_them() {
    let (mut f, i) = fishery();
    let join = |f: &mut FlowFile, from: &str, to: &str| {
        f.edit_concepts(&[ConceptEdit::Connect {
            from: from.into(),
            to: to.into(),
            kind: None,
            sign: None,
            label: None,
        }])
    };
    let owner =
        |f: &FlowFile, id: &str| f.planned.iter().find(|p| p.id == id).unwrap().owner.clone();
    // From patches to a state, and from a process to globals: both set the owner and draw
    // no edge.
    join(&mut f, "agent:PATCHES", &i["stock"]).unwrap();
    assert_eq!(owner(&f, &i["stock"]).as_deref(), Some("agent:PATCHES"));
    join(&mut f, &i["weather"], "agent:OBSERVER").unwrap();
    assert_eq!(owner(&f, &i["weather"]).as_deref(), Some("agent:OBSERVER"));
    assert!(f.planned_edges.is_empty());
    // A later drag moves the state to globals.
    join(&mut f, "agent:OBSERVER", &i["stock"]).unwrap();
    assert_eq!(owner(&f, &i["stock"]).as_deref(), Some("agent:OBSERVER"));
    // A breed of the code, or one planned with Add, owns what is joined to it too.
    join(&mut f, &i["price"], "agent:HOMESTEADS").unwrap();
    assert_eq!(owner(&f, &i["price"]).as_deref(), Some("agent:HOMESTEADS"));
    // Patches and globals don't own each other or an agent type, and own no note.
    let before = f.clone();
    assert!(join(&mut f, "agent:PATCHES", "agent:OBSERVER").is_err());
    assert!(join(&mut f, "agent:PATCHES", &i["fishers"]).is_err());
    assert!(join(&mut f, "agent:PATCHES", &i["note"]).is_err());
    assert_eq!(f, before);
}

#[test]
fn drags_pick_the_edge_kind() {
    let (mut f, i) = fishery();
    assert_eq!(
        connect(&mut f, &i["weather"], &i["growth"]),
        EdgeKind::LeadsTo
    );
    assert_eq!(connect(&mut f, &i["growth"], &i["go?"]), EdgeKind::LeadsTo);
    // A decision's first two edges are its yes and no branches.
    assert_eq!(connect(&mut f, &i["go?"], &i["fish"]), EdgeKind::Yes);
    assert_eq!(connect(&mut f, &i["go?"], &i["rest"]), EdgeKind::No);
    // Joining the same two blocks again keeps the branch.
    assert_eq!(connect(&mut f, &i["go?"], &i["fish"]), EdgeKind::Yes);
    assert_eq!(connect(&mut f, &i["fish"], &i["sell"]), EdgeKind::LeadsTo);
    assert_eq!(
        connect(&mut f, &i["fish"], &i["stock"]),
        EdgeKind::Influences
    );
    assert_eq!(
        connect(&mut f, &i["stock"], &i["go?"]),
        EdgeKind::Influences
    );
    assert_eq!(
        connect(&mut f, &i["price"], &i["go?"]),
        EdgeKind::Influences
    );
    // From an agent type: it owns the other block.
    f.edit_concepts(&[ConceptEdit::Connect {
        from: i["fishers"].clone(),
        to: i["go?"].clone(),
        kind: None,
        sign: None,
        label: None,
    }])
    .unwrap();
    let decide = f.planned.iter().find(|p| p.id == i["go?"]).unwrap();
    assert_eq!(decide.owner.as_deref(), Some(i["fishers"].as_str()));
    assert!(!f.planned_edges.iter().any(|e| e.from == i["fishers"]));
    // Notes and loops are refused, and a refused batch changes nothing.
    let before = f.clone();
    let err = f.edit_concepts(&[
        ConceptEdit::Connect {
            from: i["weather"].clone(),
            to: i["sell"].clone(),
            kind: None,
            sign: None,
            label: None,
        },
        ConceptEdit::Connect {
            from: i["note"].clone(),
            to: i["sell"].clone(),
            kind: None,
            sign: None,
            label: None,
        },
    ]);
    assert!(err.unwrap_err().contains("notes"));
    assert_eq!(f, before);
    assert!(
        f.edit_concepts(&[ConceptEdit::Connect {
            from: i["fish"].clone(),
            to: i["fish"].clone(),
            kind: None,
            sign: None,
            label: None,
        }])
        .is_err()
    );
}

#[test]
fn branches_signs_and_kinds_change() {
    let (mut f, i) = fishery();
    connect(&mut f, &i["go?"], &i["fish"]);
    connect(&mut f, &i["go?"], &i["rest"]);
    connect(&mut f, &i["fish"], &i["stock"]);
    // Yes and no switch.
    f.edit_concepts(&[
        ConceptEdit::ChangeEdge {
            from: i["go?"].clone(),
            to: i["fish"].clone(),
            kind: Some(EdgeKind::No),
            sign: None,
            clear_sign: false,
            slider: None,
            clear_slider: false,
            label: None,
        },
        ConceptEdit::ChangeEdge {
            from: i["go?"].clone(),
            to: i["rest"].clone(),
            kind: Some(EdgeKind::Yes),
            sign: None,
            clear_sign: false,
            slider: None,
            clear_slider: false,
            label: None,
        },
        ConceptEdit::ChangeEdge {
            from: i["fish"].clone(),
            to: i["stock"].clone(),
            kind: None,
            sign: Some(Sign::Minus),
            clear_sign: false,
            slider: None,
            clear_slider: false,
            label: None,
        },
    ])
    .unwrap();
    let kind = |f: &FlowFile, a: &str, b: &str| {
        let e = f
            .planned_edges
            .iter()
            .find(|e| e.from == a && e.to == b)
            .unwrap();
        (e.kind, e.sign)
    };
    assert_eq!(kind(&f, &i["go?"], &i["fish"]), (EdgeKind::No, None));
    assert_eq!(kind(&f, &i["go?"], &i["rest"]), (EdgeKind::Yes, None));
    assert_eq!(
        kind(&f, &i["fish"], &i["stock"]),
        (EdgeKind::Influences, Some(Sign::Minus))
    );
    // A decision that becomes a process has steps instead of branches, and back.
    f.edit_concepts(&[ConceptEdit::Change {
        id: i["go?"].clone(),
        name: Some("  Decide  ".into()),
        kind: Some(ConceptKind::Social),
        owner: None,
        description: Some("Each fisher looks at the stock and the price.".into()),
        detail: None,
        slider: None,
        conventions: None,
        code: None,
        style: None,
    }])
    .unwrap();
    assert_eq!(kind(&f, &i["go?"], &i["fish"]).0, EdgeKind::LeadsTo);
    let p = f.planned.iter().find(|p| p.id == i["go?"]).unwrap();
    assert_eq!((p.name.as_str(), p.role), ("Decide", Some(Role::Social)));
    assert!(p.description.is_some());
    f.edit_concepts(&[ConceptEdit::Change {
        id: i["go?"].clone(),
        name: None,
        kind: Some(ConceptKind::Decision),
        owner: None,
        description: Some(String::new()),
        detail: None,
        slider: None,
        conventions: None,
        code: None,
        style: None,
    }])
    .unwrap();
    let p = f.planned.iter().find(|p| p.id == i["go?"]).unwrap();
    assert_eq!(p.description, None);
    let branches: Vec<EdgeKind> = f
        .planned_edges
        .iter()
        .filter(|e| e.from == i["go?"])
        .map(|e| e.kind)
        .collect();
    assert_eq!(branches, vec![EdgeKind::Yes, EdgeKind::No]);
    // Removing a block takes its edges and its saved place.
    f.blocks.insert(
        i["stock"].clone(),
        super::super::SavedBlock {
            x: Some(1.0),
            y: Some(2.0),
            ..Default::default()
        },
    );
    f.edit_concepts(&[ConceptEdit::Remove {
        ids: vec![i["stock"].clone()],
    }])
    .unwrap();
    assert!(!f.planned_edges.iter().any(|e| e.to == i["stock"]));
    assert!(!f.blocks.contains_key(&i["stock"]));
    f.edit_concepts(&[ConceptEdit::Disconnect {
        from: i["go?"].clone(),
        to: i["rest"].clone(),
    }])
    .unwrap();
    assert_eq!(f.planned_edges.len(), 1);
}

#[test]
fn settings_round_trip_and_old_files_read() {
    // A file: version 1, no chart, no roles.
    let old = r#"{
  "format": "logos-flow",
  "version": 1,
  "blocks": { "proc:GO": { "x": 10.0, "y": 20.0 } },
  "planned": [ { "id": "proc:AGE", "kind": "process", "name": "age", "x": 5.0, "y": 6.0 } ],
  "plannedEdges": [ { "from": "proc:GO", "to": "proc:AGE", "kind": "calls" } ]
}"#;
    let f = FlowFile::parse(old).unwrap();
    assert_eq!(f.chart, None);
    assert_eq!(f.planned[0].role, None);
    // Saved again, it is still version 1, so earlier versions of Logos read it.
    assert!(f.to_json().contains("\"version\": 1"));
    assert_eq!(FlowFile::parse(&f.to_json()).unwrap(), f);

    let (mut f, i) = fishery();
    let mut s = ChartSettings {
        time_unit: "season".into(),
        direction: Direction::Right,
        ..ChartSettings::default()
    };
    s.shapes.insert(ConceptKind::State, Shape::Hexagon);
    s.colors.insert(ConceptKind::Natural, "#2e7d32".into());
    f.edit_concepts(&[ConceptEdit::Chart {
        settings: s.clone(),
    }])
    .unwrap();
    connect(&mut f, &i["fish"], &i["stock"]);
    f.edit_concepts(&[ConceptEdit::ChangeEdge {
        from: i["fish"].clone(),
        to: i["stock"].clone(),
        kind: None,
        sign: Some(Sign::Minus),
        clear_sign: false,
        slider: None,
        clear_slider: false,
        label: None,
    }])
    .unwrap();
    let text = f.to_json();
    assert!(text.contains("\"version\": 2"));
    assert!(text.contains("\"sign\": \"-\""));
    assert!(text.contains("\"role\": \"natural\""));
    let back = FlowFile::parse(&text).unwrap();
    assert_eq!(back.version, 2);
    assert_eq!(
        FlowFile {
            version: f.version,
            ..back.clone()
        },
        f
    );
    assert_eq!(
        back.chart.as_ref().unwrap().shape(ConceptKind::State),
        Shape::Hexagon
    );
    // A kind the file leaves out has its default shape.
    let partial: ChartSettings = serde_json::from_str(r#"{ "shapes": {} }"#).unwrap();
    assert_eq!(partial.time_unit, "year");
    assert_eq!(partial.shape(ConceptKind::Decision), Shape::Diamond);
    // A newer version is refused, not misread.
    assert!(FlowFile::parse(&text.replace("\"version\": 2", "\"version\": 3")).is_err());
}

#[test]
fn layout_runs_down_with_branches_side_by_side() {
    let (mut f, i) = fishery();
    for (a, b) in [
        ("weather", "growth"),
        ("growth", "go?"),
        ("go?", "fish"),
        ("go?", "rest"),
        ("fish", "sell"),
        ("rest", "sell"),
        // The next year starts again.
        ("sell", "weather"),
        ("fish", "stock"),
        ("price", "go?"),
    ] {
        connect(&mut f, &i[a], &i[b]);
    }
    f.planned.iter_mut().find(|p| p.id == i["note"]).unwrap().x = 999.0;
    f.blocks.insert(
        i["fish"].clone(),
        super::super::SavedBlock {
            x: Some(5000.0),
            y: Some(5000.0),
            ..Default::default()
        },
    );
    f.edit_concepts(&[ConceptEdit::Layout]).unwrap();
    let at = |k: &str| {
        let p = f.planned.iter().find(|p| p.id == i[k]).unwrap();
        (p.x, p.y)
    };
    // One step after another, top to bottom, in one lane.
    assert!(at("weather").1 < at("growth").1);
    assert!(at("growth").1 < at("go?").1);
    assert_eq!(at("weather").0, at("go?").0);
    // Yes below the decision, no beside it on the same line.
    assert_eq!(at("fish").0, at("go?").0);
    assert!(at("rest").0 > at("fish").0);
    assert_eq!(at("fish").1, at("rest").1);
    // Where both branches meet is below both.
    assert!(at("sell").1 > at("fish").1);
    // States to the left of the steps, level with the step that acts on them; agents
    // above the first.
    assert!(at("stock").0 < at("fish").0);
    assert_eq!(at("stock").1, at("fish").1);
    assert!(at("fishers").1 < at("weather").1);
    // The note stays; the saved move of a placed block is forgotten.
    assert_eq!(at("note").0, 999.0);
    assert!(!f.blocks.contains_key(&i["fish"]));

    // Left to right: the same with the axes swapped.
    let s = ChartSettings {
        direction: Direction::Right,
        ..ChartSettings::default()
    };
    f.edit_concepts(&[ConceptEdit::Chart { settings: s }, ConceptEdit::Layout])
        .unwrap();
    let at = |k: &str| {
        let p = f.planned.iter().find(|p| p.id == i[k]).unwrap();
        (p.x, p.y)
    };
    assert!(at("weather").0 < at("growth").0);
    assert!(at("rest").1 > at("fish").1);
}

#[test]
fn edits_read_as_the_app_sends_them() {
    let edits: Vec<ConceptEdit> = serde_json::from_str(
        r#"[
  { "op": "add", "block": { "id": "concept:1", "kind": "process", "role": "natural", "name": "Weather", "x": 0, "y": 0 } },
  { "op": "add", "block": { "id": "concept:2", "kind": "state", "name": "Fish stock", "owner": "agent:PATCHES",
    "description": "Tonnes of fish", "x": 0, "y": 120 } },
  { "op": "connect", "from": "concept:1", "to": "concept:2" },
  { "op": "changeEdge", "from": "concept:1", "to": "concept:2", "sign": "+" },
  { "op": "change", "id": "concept:1", "kind": "social", "name": "Weather report" },
  { "op": "chart", "settings": { "timeUnit": "day", "direction": "right", "shapes": { "state": "hexagon" } } },
  { "op": "layout" }
]"#,
    )
    .unwrap();
    let mut f = FlowFile::default();
    f.edit_concepts(&edits).unwrap();
    assert_eq!(f.planned[0].role, Some(Role::Social));
    assert_eq!(f.planned[0].name, "Weather report");
    assert_eq!(f.planned_edges[0].kind, EdgeKind::Influences);
    assert_eq!(f.planned_edges[0].sign, Some(Sign::Plus));
    let c = f.chart.as_ref().unwrap();
    assert_eq!(
        (c.time_unit.as_str(), c.direction),
        ("day", Direction::Right)
    );
    assert_eq!(c.shape(ConceptKind::State), Shape::Hexagon);
    let clear: Vec<ConceptEdit> = serde_json::from_str(
        r#"[{ "op": "changeEdge", "from": "concept:1", "to": "concept:2", "clearSign": true },
                { "op": "remove", "ids": ["concept:1"] }]"#,
    )
    .unwrap();
    f.edit_concepts(&clear[..1]).unwrap();
    assert_eq!(f.planned_edges[0].sign, None);
    f.edit_concepts(&clear[1..]).unwrap();
    assert!(f.planned_edges.is_empty());
    // An id that isn't a concept id, or one already used, is refused.
    let mut bad = edits[0].clone();
    if let ConceptEdit::Add { block } = &mut bad {
        block.id = "proc:WEATHER".into();
    }
    assert!(f.edit_concepts(&[bad]).is_err());
    assert!(f.edit_concepts(&[edits[1].clone()]).is_err());
}

/// A chart drawn from nothing in the app: processes, an ownerless state and an agent type
/// with a state of its own, on a model with no code.
fn world_and_households() -> (FlowFile, BTreeMap<&'static str, String>) {
    let mut f = FlowFile::default();
    let mut i = BTreeMap::new();
    for (key, kind, name) in [
        ("evidence", ConceptKind::Social, "Evidence base"),
        ("rebate", ConceptKind::Social, "Rebate design"),
        ("evidence-state", ConceptKind::State, "Evidence quality"),
        ("households", ConceptKind::Agent, "Household agents"),
        ("debt", ConceptKind::State, "Debt"),
    ] {
        i.insert(key, block(&mut f, kind, name));
    }
    connect(&mut f, &i["evidence"], &i["rebate"]);
    connect(&mut f, &i["evidence-state"], &i["rebate"]);
    f.edit_concepts(&[ConceptEdit::Change {
        id: i["debt"].clone(),
        name: None,
        kind: None,
        owner: Some(i["households"].clone()),
        description: None,
        detail: None,
        slider: None,
        conventions: None,
        code: None,
        style: None,
    }])
    .unwrap();
    (f, i)
}

fn blank_model() -> logos_nlogox::Nlogox {
    logos_nlogox::Nlogox::parse(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">
  <code><![CDATA[]]></code>
  <widgets>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
",
    )
    .unwrap()
}

#[test]
fn an_ownerless_state_and_an_agent_type_are_in_the_diagram_and_apart() {
    let (mut f, i) = world_and_households();
    f.edit_concepts(&[ConceptEdit::Layout]).unwrap();
    let d = super::super::diagram(&blank_model(), &[], Some(&f));
    let get = |id: &str| {
        d.blocks
            .iter()
            .find(|b| b.id == id)
            .unwrap_or_else(|| panic!("{id} is not in the diagram"))
    };
    // The ownerless state is a row of globals, which is in the diagram and not hidden.
    let globals = get("agent:OBSERVER");
    let es = get(&i["evidence-state"]);
    assert_eq!(es.container.as_deref(), Some("agent:OBSERVER"));
    assert!(!globals.hidden && !es.hidden);
    // The agent type is a block with its state as a row.
    let hh = get(&i["households"]);
    let debt = get(&i["debt"]);
    assert_eq!(hh.kind, BlockKind::Agent);
    assert_eq!(debt.container.as_deref(), Some(i["households"].as_str()));
    assert_eq!(
        hh.height,
        super::super::AGENT_HEADER + super::super::ROW_HEIGHT
    );
    // No two blocks that are drawn (not rows) overlap.
    let top: Vec<_> = d
        .blocks
        .iter()
        .filter(|b| b.kind != BlockKind::Variable && b.container.is_none() && !b.hidden)
        .collect();
    for (n, a) in top.iter().enumerate() {
        for b in &top[n + 1..] {
            let apart = a.x + a.width <= b.x
                || b.x + b.width <= a.x
                || a.y + a.height <= b.y
                || b.y + b.height <= a.y;
            assert!(apart, "{} overlaps {}", a.id, b.id);
        }
    }
}

#[test]
fn a_blank_model_shows_the_chart() {
    let (mut f, i) = fishery();
    connect(&mut f, &i["go?"], &i["fish"]);
    connect(&mut f, &i["fish"], &i["stock"]);
    f.edit_concepts(&[
        ConceptEdit::ChangeEdge {
            from: i["fish"].clone(),
            to: i["stock"].clone(),
            kind: None,
            sign: Some(Sign::Minus),
            clear_sign: false,
            slider: None,
            clear_slider: false,
            label: None,
        },
        ConceptEdit::Change {
            id: i["stock"].clone(),
            name: None,
            kind: None,
            owner: Some("agent:PATCHES".into()),
            description: Some("Tonnes of fish in the bay.".into()),
            detail: None,
            slider: None,
            conventions: None,
            code: None,
            style: None,
        },
    ])
    .unwrap();
    let blank = logos_nlogox::Nlogox::parse(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[]]></code>\n  <widgets>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n",
    )
    .unwrap();
    let d = super::super::diagram(&blank, &[], Some(&f));
    assert_eq!(d.chart, None);
    assert!(d.missing.is_empty());
    let b = |k: &str| d.blocks.iter().find(|b| b.id == i[k]).unwrap();
    assert_eq!(b("go?").height, DIAMOND_HEIGHT);
    assert_eq!(b("weather").height, CONCEPT_HEIGHT);
    assert_eq!(b("weather").role, Some(Role::Natural));
    assert_eq!(b("stock").owner.as_deref(), Some("agent:PATCHES"));
    assert_eq!(
        b("stock").description.as_deref(),
        Some("Tonnes of fish in the bay.")
    );
    let e = d.edges.iter().find(|e| e.to == i["stock"]).unwrap();
    assert_eq!((e.kind, e.sign), (EdgeKind::Influences, Some(Sign::Minus)));
    assert!(d.edges.iter().any(|e| e.kind == EdgeKind::Yes));
    // A state is a row of its owner's block, whatever shape the chart gives states.
    let mut s = ChartSettings::default();
    s.shapes.insert(ConceptKind::State, Shape::Diamond);
    f.edit_concepts(&[ConceptEdit::Chart { settings: s }])
        .unwrap();
    let d = super::super::diagram(&blank, &[], Some(&f));
    assert!(d.chart.is_some());
    let stock = d.blocks.iter().find(|b| b.id == i["stock"]).unwrap();
    let patches = d.blocks.iter().find(|b| b.id == "agent:PATCHES").unwrap();
    assert_eq!(stock.container.as_deref(), Some("agent:PATCHES"));
    assert_eq!(stock.height, super::super::ROW_HEIGHT);
    assert_eq!(
        (stock.x, stock.y),
        (patches.x, patches.y + super::super::AGENT_HEADER)
    );
}

#[test]
fn marks_say_what_is_a_slider_and_what_varies_at_random() {
    let (mut f, i) = fishery();
    connect(&mut f, &i["weather"], &i["growth"]);
    connect(&mut f, &i["fish"], &i["stock"]);
    connect(&mut f, &i["stock"], &i["go?"]);
    let change = |id: &str, slider: Option<bool>, conventions: Option<Vec<Convention>>| {
        ConceptEdit::Change {
            id: id.into(),
            name: None,
            kind: None,
            owner: None,
            description: None,
            detail: None,
            slider,
            conventions,
            code: None,
            style: None,
        }
    };
    let edge = |from: &str, to: &str, slider: Option<bool>, clear: bool| ConceptEdit::ChangeEdge {
        from: from.into(),
        to: to.into(),
        kind: None,
        sign: None,
        clear_sign: false,
        slider,
        clear_slider: clear,
        label: None,
    };
    f.edit_concepts(&[
        change(&i["stock"], Some(true), None),
        change(&i["fishers"], Some(true), None),
        change(
            &i["weather"],
            None,
            Some(vec![Convention::Random, Convention::Random]),
        ),
        edge(&i["fish"], &i["stock"], Some(true), false),
        edge(&i["stock"], &i["go?"], Some(false), false),
    ])
    .unwrap();
    let p = |f: &FlowFile, k: &str| f.planned.iter().find(|p| p.id == i[k]).unwrap().clone();
    assert!(p(&f, "stock").slider && p(&f, "fishers").slider);
    assert_eq!(p(&f, "weather").conventions, vec![Convention::Random]);
    let slider = |f: &FlowFile, a: &str, b: &str| {
        f.planned_edges
            .iter()
            .find(|e| e.from == i[a] && e.to == i[b])
            .unwrap()
            .slider
    };
    assert_eq!(slider(&f, "fish", "stock"), Some(true));
    assert_eq!(slider(&f, "stock", "go?"), Some(false));
    // Back to the chart's default.
    f.edit_concepts(&[edge(&i["stock"], &i["go?"], None, true)])
        .unwrap();
    assert_eq!(slider(&f, "stock", "go?"), None);
    // Marks a block or edge can't have are refused, and the batch changes nothing.
    let before = f.clone();
    for bad in [
        change(&i["fish"], Some(true), None),
        change(&i["stock"], None, Some(vec![Convention::Random])),
        edge(&i["weather"], &i["growth"], Some(true), false),
    ] {
        assert!(
            f.edit_concepts(&[change(&i["price"], Some(true), None), bad])
                .is_err()
        );
        assert_eq!(f, before);
    }
    // A new kind drops the marks it can't have.
    f.edit_concepts(&[ConceptEdit::Change {
        id: i["weather"].clone(),
        name: None,
        kind: Some(ConceptKind::State),
        owner: None,
        description: None,
        detail: None,
        slider: None,
        conventions: None,
        code: None,
        style: None,
    }])
    .unwrap();
    assert!(p(&f, "weather").conventions.is_empty());
    // The file keeps them as version 2, and the diagram shows them.
    let s = ChartSettings {
        rate_sliders: true,
        ..ChartSettings::default()
    };
    f.edit_concepts(&[ConceptEdit::Chart { settings: s }])
        .unwrap();
    let text = f.to_json();
    assert!(text.contains("\"version\": 2") && text.contains("\"rateSliders\": true"));
    let back = FlowFile::parse(&text).unwrap();
    assert_eq!(
        FlowFile {
            version: f.version,
            ..back
        },
        f
    );
    let blank = logos_nlogox::Nlogox::parse(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[]]></code>\n  <widgets>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n",
    )
    .unwrap();
    let d = super::super::diagram(&blank, &[], Some(&f));
    assert!(d.blocks.iter().find(|b| b.id == i["stock"]).unwrap().slider);
    assert_eq!(
        d.edges
            .iter()
            .find(|e| e.from == i["fish"] && e.to == i["stock"])
            .unwrap()
            .slider,
        Some(true)
    );
    // As the app sends them.
    let edits: Vec<ConceptEdit> = serde_json::from_str(&format!(
        r#"[{{ "op": "change", "id": "{}", "conventions": [] }},
                {{ "op": "changeEdge", "from": "{}", "to": "{}", "clearSlider": true }}]"#,
        i["growth"], i["fish"], i["stock"]
    ))
    .unwrap();
    f.edit_concepts(&edits).unwrap();
    assert_eq!(slider(&f, "fish", "stock"), None);
}

#[test]
fn a_decision_can_have_more_than_two_outcomes() {
    let (mut f, i) = fishery();
    let wait = block(&mut f, ConceptKind::Social, "Wait in port");
    // A yes/no decision: a third drag makes it a choice, its yes and no outcomes too.
    assert_eq!(connect(&mut f, &i["go?"], &i["fish"]), EdgeKind::Yes);
    assert_eq!(connect(&mut f, &i["go?"], &i["rest"]), EdgeKind::No);
    assert_eq!(connect(&mut f, &i["go?"], &wait), EdgeKind::Outcome);
    assert_eq!(
        outcomes(&f, &i["go?"]),
        vec![
            ("yes", i["fish"].as_str()),
            ("no", i["rest"].as_str()),
            ("outcome 3", wait.as_str())
        ]
    );
    // The ops by label: rename, add, remove.
    let ops: Vec<ConceptEdit> = serde_json::from_value(serde_json::json!([
        { "op": "relabelOutcome", "from": i["go?"], "label": "yes", "newLabel": "fish" },
        { "op": "relabelOutcome", "from": i["go?"], "label": "no", "newLabel": "mend" },
        { "op": "relabelOutcome", "from": i["go?"], "label": "outcome 3", "newLabel": " wait " },
        { "op": "addOutcome", "from": i["go?"], "to": i["sell"], "label": "sell" },
    ]))
    .unwrap();
    f.edit_concepts(&ops).unwrap();
    let labels = |f: &FlowFile| -> Vec<String> {
        outcomes(f, &i["go?"])
            .iter()
            .map(|(l, _)| l.to_string())
            .collect()
    };
    assert_eq!(labels(&f), ["fish", "mend", "wait", "sell"]);
    // Another drag is another outcome, numbered past the others.
    let quota = block(&mut f, ConceptKind::Social, "Check the quota");
    assert_eq!(connect(&mut f, &i["go?"], &quota), EdgeKind::Outcome);
    assert_eq!(labels(&f).last().unwrap(), "outcome 5");
    let before = f.clone();
    // A label is the answer once, and a NetLogo string; yes and no don't join outcomes.
    let bad = [
        ConceptEdit::AddOutcome {
            from: i["go?"].clone(),
            to: i["growth"].clone(),
            label: "fish".into(),
        },
        ConceptEdit::AddOutcome {
            from: i["go?"].clone(),
            to: i["growth"].clone(),
            label: "say \"hi\"".into(),
        },
        ConceptEdit::AddOutcome {
            from: i["fish"].clone(),
            to: i["sell"].clone(),
            label: "more".into(),
        },
        ConceptEdit::RelabelOutcome {
            from: i["go?"].clone(),
            label: "wait".into(),
            new_label: "mend".into(),
        },
        ConceptEdit::RemoveOutcome {
            from: i["go?"].clone(),
            label: "nope".into(),
        },
        ConceptEdit::Connect {
            from: i["go?"].clone(),
            to: i["growth"].clone(),
            kind: Some(EdgeKind::Yes),
            sign: None,
            label: None,
        },
    ];
    for e in bad {
        assert!(f.edit_concepts(std::slice::from_ref(&e)).is_err(), "{e:?}");
    }
    assert_eq!(f, before);
    f.edit_concepts(&[ConceptEdit::RemoveOutcome {
        from: i["go?"].clone(),
        label: "outcome 5".into(),
    }])
    .unwrap();
    assert_eq!(labels(&f), ["fish", "mend", "wait", "sell"]);
    // Saved and read back, and a file from before outcomes reads as it did.
    let text = serde_json::to_string(&f).unwrap();
    assert!(text.contains(r#""kind":"outcome""#) && text.contains(r#""label":"wait""#));
    let back: FlowFile = serde_json::from_str(&text).unwrap();
    assert_eq!(back, f);
    let old: PlannedEdge =
        serde_json::from_str(r#"{"from": "concept:1", "to": "concept:2", "kind": "yes"}"#).unwrap();
    assert_eq!((old.kind, old.label), (EdgeKind::Yes, None));
    // No longer a decision: its outcomes become steps, without labels.
    f.edit_concepts(&[ConceptEdit::Change {
        id: i["go?"].clone(),
        name: None,
        kind: Some(ConceptKind::Social),
        owner: None,
        description: None,
        detail: None,
        slider: None,
        conventions: None,
        code: None,
        style: None,
    }])
    .unwrap();
    assert!(
        f.planned_edges
            .iter()
            .filter(|e| e.from == i["go?"])
            .all(|e| e.kind == EdgeKind::LeadsTo && e.label.is_none())
    );
}

#[test]
fn a_line_joins_its_blocks_at_the_sides_chosen() {
    let edits: Vec<ConceptEdit> = serde_json::from_str(
        r#"[
  { "op": "add", "block": { "id": "concept:1", "kind": "process", "role": "social", "name": "Plow", "x": 0, "y": 0 } },
  { "op": "add", "block": { "id": "concept:2", "kind": "process", "role": "natural", "name": "Erode", "x": 0, "y": 200 } },
  { "op": "connect", "from": "concept:1", "to": "concept:2", "kind": "influences", "sign": "+" },
  { "op": "attach", "from": "concept:1", "to": "concept:2", "fromSide": "left", "toSide": "top" }
]"#,
    )
    .unwrap();
    let mut f = FlowFile::default();
    f.edit_concepts(&edits).unwrap();
    let e = &f.planned_edges[0];
    assert_eq!(
        (e.from_side, e.to_side),
        (Some(Side::Left), Some(Side::Top))
    );
    let saved = serde_json::to_value(e).unwrap();
    assert_eq!(
        (saved["fromSide"].as_str(), saved["toSide"].as_str()),
        (Some("left"), Some("top"))
    );
    // A change of sign keeps the sides; a side left out goes back to the layout.
    let more: Vec<ConceptEdit> = serde_json::from_str(
        r#"[{ "op": "changeEdge", "from": "concept:1", "to": "concept:2", "sign": "-" },
                { "op": "attach", "from": "concept:1", "to": "concept:2", "toSide": "right" }]"#,
    )
    .unwrap();
    f.edit_concepts(&more[..1]).unwrap();
    assert_eq!(f.planned_edges[0].from_side, Some(Side::Left));
    f.edit_concepts(&more[1..]).unwrap();
    let e = &f.planned_edges[0];
    assert_eq!((e.from_side, e.to_side), (None, Some(Side::Right)));
    // No line, nothing to join.
    let none: Vec<ConceptEdit> =
        serde_json::from_str(r#"[{ "op": "attach", "from": "concept:2", "to": "concept:1" }]"#)
            .unwrap();
    assert!(f.edit_concepts(&none).is_err());
}
