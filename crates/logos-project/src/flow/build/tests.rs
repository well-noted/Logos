use std::collections::BTreeMap;

use logos_syntax::{Context, Language, parse_with};

use super::*;
use crate::flow::concept::ConceptEdit;
use crate::flow::fill::{Fill, fill, todos};

/// A blank model as NetLogo saves one: a view and nothing else.
fn blank(code: &str, widgets: &str) -> Nlogox {
    Nlogox::parse(format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n    <view x=\"210\" wrappingAllowedX=\"true\" y=\"10\" frameRate=\"30.0\" minPycor=\"-16\" height=\"439\" showTickCounter=\"true\" patchSize=\"13.0\" fontSize=\"10\" wrappingAllowedY=\"true\" width=\"439\" tickCounterLabel=\"ticks\" maxPycor=\"16\" updateMode=\"1\" maxPxcor=\"16\" minPxcor=\"-16\"></view>\n{widgets}  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n"
    ))
    .unwrap()
}

fn add(f: &mut FlowFile, kind: ConceptKind, name: &str, owner: Option<&str>, desc: &str) -> String {
    let id = concept::next_id(f);
    let (k, role) = kind.block_kind();
    f.edit_concepts(&[ConceptEdit::Add {
        block: PlannedBlock {
            id: id.clone(),
            kind: k,
            name: name.into(),
            owner: owner.map(String::from),
            detail: None,
            x: 0.0,
            y: 0.0,
            note: None,
            role,
            description: (!desc.is_empty()).then(|| desc.to_owned()),
            code: None,
            slider: false,
            conventions: Vec::new(),
            style: None,
        },
    }])
    .unwrap();
    id
}

fn join(f: &mut FlowFile, from: &str, to: &str, kind: EdgeKind, sign: Option<Sign>) {
    f.edit_concepts(&[ConceptEdit::Connect {
        from: from.into(),
        to: to.into(),
        kind: Some(kind),
        sign,
        label: None,
    }])
    .unwrap();
}

#[test]
fn link_to_the_code_finds_each_block_by_its_name() {
    // A chart drawn beside code that has its names, and one idea the code doesn't have.
    let code = "breed [ homesteads homestead ]\nhomesteads-own [ debt ]\nglobals [ rainfall ]\n\nto plow-land  ; homestead procedure\nend\n\nto-report debt-too-high?  ; homestead reporter\n  report debt > 10\nend\n";
    let m = blank(code, "");
    let mut f = FlowFile::default();
    let homes = add(&mut f, ConceptKind::Agent, "Homesteads", None, "");
    let debt = add(&mut f, ConceptKind::State, "Debt", Some(&homes), "");
    let rain = add(&mut f, ConceptKind::State, "Rainfall", None, "");
    let plow = add(&mut f, ConceptKind::Social, "Plow land", Some(&homes), "");
    let high = add(
        &mut f,
        ConceptKind::Decision,
        "Debt too high",
        Some(&homes),
        "",
    );
    let hope = add(&mut f, ConceptKind::State, "Hope", Some(&homes), "");
    let d = super::super::diagram(&m, &[], Some(&f));
    let found: Vec<(String, String)> = links(&f, &d).into_iter().map(|l| (l.id, l.code)).collect();
    for (id, code) in [
        (&homes, "agent:HOMESTEADS"),
        (&debt, "var:HOMESTEADS:DEBT"),
        (&rain, "var:OBSERVER:RAINFALL"),
        (&plow, "proc:PLOW-LAND"),
        (&high, "proc:DEBT-TOO-HIGH?"),
    ] {
        assert!(
            found.contains(&(id.clone(), code.to_owned())),
            "{id} {code} in {found:?}"
        );
    }
    assert!(
        !found.iter().any(|(id, _)| *id == hope),
        "an idea stays unlinked"
    );
    // Made as chart edits, the blocks stand for their code, and nothing is left to link.
    let edits: Vec<ConceptEdit> = found
        .iter()
        .map(|(id, code)| ConceptEdit::Change {
            id: id.clone(),
            name: None,
            kind: None,
            owner: None,
            description: None,
            detail: None,
            slider: None,
            conventions: None,
            code: Some(code.clone()),
            style: None,
        })
        .collect();
    f.edit_concepts(&edits).unwrap();
    let d = super::super::diagram(&m, &[], Some(&f));
    assert!(links(&f, &d).is_empty());
    let b = d.blocks.iter().find(|b| b.id == plow).unwrap();
    assert_eq!(b.state, BlockState::Bound);
    assert_eq!(m.code().unwrap(), code, "no code changed");
}

#[test]
fn the_chart_uses_what_the_code_and_the_plan_have() {
    // An agent type and states named like a breed and variables in the code are those, not
    // second copies with -2.
    let code = "breed [ homesteads homestead ]\nhomesteads-own [ debt ]\npatches-own [ topsoil ]\n\nto setup\n  clear-all\n  reset-ticks\nend\n\nto go\n  tick\nend\n";
    let mut f = FlowFile::default();
    let homes = add(&mut f, ConceptKind::Agent, "Homesteads", None, "");
    let debt = add(&mut f, ConceptKind::State, "Debt", Some(&homes), "");
    let soil = add(
        &mut f,
        ConceptKind::State,
        "Topsoil",
        Some("agent:PATCHES"),
        "",
    );
    // An agent type planned with Add, not yet in the code, owns a state of the chart.
    f.planned.push(PlannedBlock {
        id: "agent:FARMERS".into(),
        kind: BlockKind::Agent,
        name: "farmers".into(),
        owner: None,
        detail: Some("farmer".into()),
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
    let work = add(
        &mut f,
        ConceptKind::State,
        "Effort",
        Some("agent:FARMERS"),
        "",
    );
    let b = run(&blank(code, ""), &f);
    for copy in ["homesteads-2", "debt-2", "topsoil-2"] {
        assert!(!b.code.contains(copy), "{copy} in {}", b.code);
    }
    assert!(b.code.contains("breed [ farmers farmer ]"), "{}", b.code);
    assert!(b.code.contains("farmers-own [ effort ]"), "{}", b.code);
    let bound = |id: &str| {
        b.bindings
            .iter()
            .find(|x| x.concept == id)
            .map(|x| x.code.clone())
    };
    assert_eq!(bound(&homes).as_deref(), Some("agent:HOMESTEADS"));
    assert_eq!(bound(&debt).as_deref(), Some("var:HOMESTEADS:DEBT"));
    assert_eq!(bound(&soil).as_deref(), Some("var:PATCHES:TOPSOIL"));
    assert_eq!(bound(&work).as_deref(), Some("var:FARMERS:EFFORT"));
}

#[test]
fn agent_types_named_for_the_patches_or_the_world_are_netlogos_own() {
    // A chart with agent types named for the patches or the world, which the chart doesn't
    // let anyone add, still builds them as NetLogo's own.
    let mut f = FlowFile::default();
    let topsoil = add(&mut f, ConceptKind::State, "Topsoil", None, "Starts at 1.");
    let rain = add(&mut f, ConceptKind::State, "Rainfall", None, "Starts at 2.");
    let erode = add(&mut f, ConceptKind::Natural, "Erode", None, "");
    for (id, name) in [("concept:90", "Patches"), ("concept:91", "The world")] {
        let (k, role) = ConceptKind::Agent.block_kind();
        f.planned.push(PlannedBlock {
            id: id.into(),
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
        });
    }
    join(&mut f, "concept:90", &topsoil, EdgeKind::Influences, None);
    join(&mut f, "concept:90", &erode, EdgeKind::Influences, None);
    join(&mut f, "concept:91", &rain, EdgeKind::Influences, None);
    join(
        &mut f,
        &erode,
        &topsoil,
        EdgeKind::Influences,
        Some(Sign::Minus),
    );
    let b = run(&blank("", ""), &f);
    assert!(!b.code.contains("breed"), "{}", b.code);
    assert!(b.code.contains("patches-own [ topsoil ]"), "{}", b.code);
    assert!(b.code.contains("rainfall"), "{}", b.code);
    assert!(b.code.contains("ask patches [ erode ]"), "{}", b.code);
    // And the chart refuses a new one.
    let (k, role) = ConceptKind::Agent.block_kind();
    let mut g = FlowFile::default();
    let err = g
        .edit_concepts(&[ConceptEdit::Add {
            block: PlannedBlock {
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
                code: None,
                slider: false,
                conventions: Vec::new(),
                style: None,
            },
        }])
        .unwrap_err();
    assert!(err.contains("agent:PATCHES"), "{err}");
}

/// A neutral example: a fishery with weather, a fish stock, fishers who decide each year
/// whether to go out, and a market.
fn fishery() -> (FlowFile, BTreeMap<&'static str, String>) {
    let mut f = FlowFile::default();
    let mut i = BTreeMap::new();
    let fishers = add(
        &mut f,
        ConceptKind::Agent,
        "Fishers",
        None,
        "Families who fish the bay. 20 at the start.",
    );
    i.insert("fishers", fishers.clone());
    let fs = Some(fishers.as_str());
    let world = Some("agent:OBSERVER");
    for (key, kind, name, owner, desc) in [
        (
            "weather",
            ConceptKind::Natural,
            "Weather",
            world,
            "Calm and stormy years.",
        ),
        (
            "storm",
            ConceptKind::State,
            "Storminess",
            world,
            "How rough the sea is, from 0 to 1. Starts at 0.3.",
        ),
        (
            "growth",
            ConceptKind::Natural,
            "Fish grow and spawn",
            world,
            "",
        ),
        (
            "stock",
            ConceptKind::State,
            "Fish stock",
            world,
            "Tonnes of fish in the bay. Starts at 1,000 tonnes.",
        ),
        (
            "go?",
            ConceptKind::Decision,
            "Go out fishing?",
            fs,
            "Each family looks at the stock and the sea.",
        ),
        ("fish", ConceptKind::Social, "Fish", fs, ""),
        ("rest", ConceptKind::Social, "Mend nets", fs, ""),
        ("sell", ConceptKind::Social, "Sell the catch", fs, ""),
        (
            "savings",
            ConceptKind::State,
            "Savings",
            fs,
            "Money each family has; starts at 100.",
        ),
        (
            "price",
            ConceptKind::State,
            "Fish price",
            world,
            "Per tonne.",
        ),
        (
            "note",
            ConceptKind::Note,
            "Quotas start in year 10",
            None,
            "",
        ),
    ] {
        i.insert(key, add(&mut f, kind, name, owner, desc));
    }
    use EdgeKind::*;
    for (a, b, k, s) in [
        ("weather", "growth", LeadsTo, None),
        ("growth", "go?", LeadsTo, None),
        ("go?", "fish", Yes, None),
        ("go?", "rest", No, None),
        ("fish", "sell", LeadsTo, None),
        ("rest", "sell", LeadsTo, None),
        ("weather", "storm", Influences, Some(Sign::Plus)),
        ("stock", "growth", Influences, Some(Sign::Plus)),
        ("growth", "stock", Influences, Some(Sign::Plus)),
        ("stock", "go?", Influences, Some(Sign::Plus)),
        ("storm", "go?", Influences, Some(Sign::Minus)),
        ("fish", "stock", Influences, Some(Sign::Minus)),
        ("sell", "savings", Influences, Some(Sign::Plus)),
        ("price", "sell", Influences, Some(Sign::Plus)),
        ("stock", "price", Influences, Some(Sign::Minus)),
    ] {
        join(&mut f, &i[a], &i[b], k, s);
    }
    (f, i)
}

fn reserved(n: &str) -> bool {
    ["die", "count", "mean", "tick", "set", "ask"].contains(&n)
}

/// The primitives the built code uses, with NetLogo's inputs and outputs, as the bridge
/// (and the mock bridge) reports them.
fn language() -> Language {
    let (n, b, l, as_, a, w) = (1, 2, 8, 16, 32, 127);
    let (rf, cb, rb, opt) = (512, 1024, 2048, 8192);
    let t = |m: i64| serde_json::json!({"name": "type", "mask": m});
    let prim = |name: &str,
                kind: &str,
                left: Option<i64>,
                args: &[i64],
                ret: Option<i64>,
                prec: i64,
                min: Option<usize>| {
        serde_json::json!({
            "name": name, "kind": kind, "left": left.map(t), "args": args.iter().map(|m| t(*m)).collect::<Vec<_>>(),
            "returns": ret.map(t), "defaultArgCount": args.len(), "minimumArgCount": min.unwrap_or(args.len()),
            "variadic": false, "precedence": prec, "isRightAssociative": false, "agentClass": "OTPL",
            "blockAgentClass": null, "introducesContext": false, "canBeConcise": false, "extension": null
        })
    };
    let c = |name: &str, args: &[i64]| prim(name, "command", None, args, None, 0, None);
    let r = |name: &str, args: &[i64], ret: i64| {
        prim(name, "reporter", None, args, Some(ret), 10, None)
    };
    let i = |name: &str, left: i64, right: i64, ret: i64, prec: i64| {
        prim(
            name,
            "reporter",
            Some(left),
            &[right],
            Some(ret),
            prec,
            None,
        )
    };
    let mut create = prim(
        "create-<breeds>",
        "command",
        None,
        &[n, cb | opt],
        None,
        0,
        Some(1),
    );
    create["breedKind"] = serde_json::json!("turtle");
    let mut breeds = r("<breeds>", &[], as_);
    breeds["breedKind"] = serde_json::json!("turtle");
    let table: logos_protocol::PrimitivesResult = serde_json::from_value(serde_json::json!({
        "netlogoVersion": "test",
        "primitives": [
            c("clear-all", &[]), c("reset-ticks", &[]), c("tick", &[]), c("set", &[rf, w]),
            c("ask", &[as_ | a, cb]), c("if", &[b, cb]), c("ifelse", &[b, cb, cb]), c("setxy", &[n, n]),
            c("report", &[w]), c("let", &[32768, w]),
            r("random-float", &[n], n), r("one-of", &[l | as_], w), i("=", w, w, b, 5), r("random-xcor", &[], n), r("random-ycor", &[], n),
            r("list", &[w, w], l), r("max", &[l], n), r("min", &[l], n),
            r("mean", &[l], n), r("any?", &[as_], b), r("count", &[as_], n), r("not", &[b], b),
            r("ifelse-value", &[b, rb, rb], w), r("patches", &[], as_), r("turtles", &[], as_),
            i("of", rb, as_ | a, w, 11), i("with", as_, rb, as_, 12), i("and", b, b, b, 4),
            i("+", n, n, n, 7), i("-", n, n, n, 7), i("*", n, n, n, 8), i("<", w, w, b, 6), i(">", w, w, b, 6),
        ],
        "constants": [{"name": "true", "value": true}, {"name": "false", "value": false}],
        "keywords": ["to", "to-report", "end", "globals", "breed", "turtles-own", "patches-own"],
        "breedPrimitives": [create, breeds],
        "typeMasks": {"number": 1, "boolean": 2, "string": 4, "list": 8, "agentset": 16,
                      "agent": 32, "nobody": 64, "command": 128, "reporter": 256,
                      "reference": 512, "commandBlock": 1024, "reporterBlock": 2048,
                      "repeatable": 4096, "optional": 8192, "codeBlock": 16384,
                      "symbol": 32768, "wildcard": 127, "commandPrecedence": 0,
                      "normalPrecedence": 10}
    }))
    .unwrap();
    Language::from_table(&table).unwrap()
}

/// Builds, and checks that the code only gained text and compiles against the table, with
/// the sliders and switches waiting in the drawer placed as interface globals.
fn run(m: &Nlogox, f: &FlowFile) -> Built {
    let code = m.code().unwrap();
    let b = build(m, f, &reserved).unwrap();
    let mut back = b.code.clone();
    let mut shift = 0;
    let mut spans = Vec::new();
    for i in &b.insertions {
        spans.push((i.at + shift, i.text.len()));
        shift += i.text.len();
    }
    for (at, len) in spans.into_iter().rev() {
        back.replace_range(at..at + len, "");
    }
    assert_eq!(back, code, "only insertions");
    compiles(m, &b);
    b
}

fn compiles(m: &Nlogox, b: &Built) {
    let mut built = m.clone();
    apply(&mut built, b).unwrap();
    assert_eq!(
        built.typed_widgets().len(),
        m.typed_widgets().len(),
        "Build code places no widgets"
    );
    let globals: Vec<String> = built
        .typed_widgets()
        .iter()
        .filter_map(|w| w.data.variable().map(|v| v.to_ascii_uppercase()))
        .chain(b.to_place().iter().map(|n| n.to_ascii_uppercase()))
        .collect();
    let structure = structure_of([b.code.as_str()]);
    let lang = language();
    let full = parse_with(
        &b.code,
        &Context {
            language: &lang,
            structure: &structure,
            interface_globals: &globals,
        },
    );
    assert_eq!(
        full.parse.errors,
        Vec::new(),
        "the built code compiles:\n{}",
        b.code
    );
    // Each monitor and each plot's pen in the drawer reports a number the code can compute.
    for w in &b.widgets {
        let expr = match w.kind {
            WidgetKind::Monitor => w.source.clone().unwrap(),
            WidgetKind::Plot => w
                .source
                .as_deref()
                .unwrap()
                .strip_prefix("plot ")
                .expect("a pen plots")
                .to_owned(),
            _ => continue,
        };
        let with = format!("{}\nto-report pen-check\n  report {expr}\nend\n", b.code);
        let structure = structure_of([with.as_str()]);
        let full = parse_with(
            &with,
            &Context {
                language: &lang,
                structure: &structure,
                interface_globals: &globals,
            },
        );
        assert_eq!(
            full.parse.errors,
            Vec::new(),
            "the {:?} compiles: {expr}",
            w.kind
        );
    }
}

fn widget<'a>(b: &'a Built, kind: WidgetKind, name: &str) -> &'a ChartWidget {
    b.widgets
        .iter()
        .find(|w| w.kind == kind && w.name == name)
        .unwrap_or_else(|| panic!("a {kind:?} {name} in {:#?}", b.widgets))
}

/// Marks a block of the chart as a slider, or a process as varying at random.
fn mark(f: &mut FlowFile, id: &str, slider: Option<bool>, random: bool) {
    f.edit_concepts(&[ConceptEdit::Change {
        id: id.into(),
        name: None,
        kind: None,
        owner: None,
        description: None,
        detail: None,
        slider,
        conventions: random.then(|| vec![Convention::Random]),
        code: None,
        style: None,
    }])
    .unwrap();
}

fn mark_edge(f: &mut FlowFile, from: &str, to: &str, slider: bool) {
    f.edit_concepts(&[ConceptEdit::ChangeEdge {
        from: from.into(),
        to: to.into(),
        kind: None,
        sign: None,
        clear_sign: false,
        slider: Some(slider),
        clear_slider: false,
        label: None,
    }])
    .unwrap();
}

fn proc_text<'a>(code: &'a str, name: &str) -> &'a str {
    let start = [
        format!("\nto {name}\n"),
        format!("\nto {name} "),
        format!("\nto-report {name}\n"),
        format!("\nto-report {name} "),
    ]
    .iter()
    .find_map(|p| code.find(p.as_str()))
    .map(|i| i + 1)
    .unwrap_or_else(|| panic!("{name} in\n{code}"));
    let end = code[start..].find("\nend").unwrap() + start + 4;
    &code[start..end]
}

#[test]
fn names_from_the_chart() {
    assert_eq!(name_from("Fish grow and spawn"), "fish-grow-and-spawn");
    assert_eq!(name_from("  Go out fishing? "), "go-out-fishing?");
    assert_eq!(name_from("Farmer's plot (ha)"), "farmers-plot-ha");
    assert_eq!(name_from("3 rivers"), "n-3-rivers");
    assert_eq!(singular_of("fishers"), "fisher");
    assert_eq!(singular_of("wolves"), "wolf");
    assert_eq!(singular_of("families"), "family");
    assert_eq!(singular_of("sheep"), "a-sheep");
    assert_eq!(singular_of("fishing-boats"), "fishing-boat");
    assert_eq!(singular_of("people"), "person");
    assert_eq!(plural_of("year"), "years");
    assert_eq!(plural_of("day"), "days");
    assert_eq!(
        start_value("Tonnes of fish. Starts at 1,000 tonnes."),
        Some(1000.0)
    );
    assert_eq!(
        start_value("How rough the sea is; initially 0.3"),
        Some(0.3)
    );
    assert_eq!(start_value("20 families at the start"), Some(20.0));
    assert_eq!(start_value("at the start it is 5"), Some(5.0));
    assert_eq!(start_value("Money each family has"), None);
    assert_eq!(range_of("from 0 to 1, starts at 0.3"), Some((0.0, 1.0)));
    assert_eq!(nice_max(1000.0), 2000.0);
    assert_eq!(nice_max(0.3), 1.0);
    assert_eq!(nice_max(20.0), 50.0);
    let mut n = Namer {
        taken: BTreeSet::new(),
        reserved: &reserved,
    };
    assert_eq!(n.take("die"), "die-2");
    assert_eq!(n.take("ready?"), "ready?");
    assert_eq!(n.take("ready?"), "ready-2?");
}

#[test]
fn an_ownerless_state_and_an_agent_type_are_saved_and_built() {
    // A state with no owner and an agent type: the file keeps
    // both, reads back the same, and Build code gives the state to globals and the agent
    // type a breed with its own state.
    let mut f = FlowFile::default();
    let _step = add(&mut f, ConceptKind::Social, "Evidence base", None, "");
    let households = add(&mut f, ConceptKind::Agent, "Household agents", None, "");
    let _debt = add(&mut f, ConceptKind::State, "Debt", Some(&households), "");
    let _quality = add(&mut f, ConceptKind::State, "Evidence quality", None, "");
    let again = FlowFile::parse(&f.to_json()).unwrap();
    assert_eq!(again.planned, f.planned);
    assert_eq!(
        again.version, 2,
        "the version is written from what the file holds"
    );
    let b = run(&blank("", ""), &again);
    assert!(
        b.code
            .contains("breed [ household-agents household-agent ]"),
        "{}",
        b.code
    );
    assert!(
        b.code.contains("household-agents-own [ debt ]"),
        "{}",
        b.code
    );
    assert!(
        b.code.contains("globals [") && b.code.contains("evidence-quality"),
        "{}",
        b.code
    );
}

#[test]
fn agent_types_become_breeds_that_setup_creates() {
    let (f, i) = fishery();
    let b = run(&blank("", ""), &f);
    assert!(
        b.code
            .starts_with("breed [ fishers fisher ]\nfishers-own [ savings ]\n"),
        "{}",
        b.code
    );
    let setup = proc_text(&b.code, "setup");
    assert!(setup.contains("  create-fishers 20 [  ; from the flowchart: how many \"Fishers\" there are at the start\n    setxy random-xcor random-ycor\n    set savings 100  ; from the flowchart: \"Savings\" starts at 100"), "{setup}");
    // Marked as a slider, the count waits in the drawer with the chart's value.
    let mut marked = f.clone();
    mark(&mut marked, &i["fishers"], Some(true), false);
    let b = run(&blank("", ""), &marked);
    assert!(proc_text(&b.code, "setup").contains("  create-fishers initial-number-fishers [  ; from the flowchart: how many \"Fishers\" there are at the start (a slider)"));
    let s = widget(&b, WidgetKind::Slider, "initial-number-fishers");
    assert_eq!(
        (s.value, s.min, s.max, s.step),
        (Some(20.0), Some(0.0), Some(50.0), Some(1.0))
    );
    assert!(!b.code.contains("globals [ initial-number"));
    // The singular the user gives is used.
    let (mut f, i) = fishery();
    f.edit_concepts(&[ConceptEdit::Change {
        id: i["fishers"].clone(),
        name: None,
        kind: None,
        owner: None,
        description: None,
        detail: Some("fisher family".into()),
        slider: None,
        conventions: None,
        code: None,
        style: None,
    }])
    .unwrap();
    assert!(
        run(&blank("", ""), &f)
            .code
            .starts_with("breed [ fishers fisher-family ]")
    );
}

#[test]
fn states_become_variables_by_owner_with_starting_values_and_plots() {
    let (f, i) = fishery();
    let b = run(&blank("", ""), &f);
    let globals = b.code.lines().find(|l| l.starts_with("globals")).unwrap();
    for g in ["storminess", "fish-stock", "fish-price"] {
        assert!(globals.contains(g), "{globals}");
    }
    let setup = proc_text(&b.code, "setup");
    assert!(
        setup
            .contains("  set fish-stock 1000  ; from the flowchart: \"Fish stock\" starts at 1000"),
        "{setup}"
    );
    assert!(
        setup.contains("  set fish-price 0  ; TODO (fill in): what \"Fish price\" starts at"),
        "{setup}"
    );
    // A plot over time for each state, read as the observer.
    let plots: Vec<&ChartWidget> = b
        .widgets
        .iter()
        .filter(|w| w.kind == WidgetKind::Plot)
        .collect();
    assert_eq!(plots.len(), 5, "four states and a decision");
    assert_eq!(
        widget(&b, WidgetKind::Plot, "Savings").source.as_deref(),
        Some("plot ifelse-value any? fishers [ mean [ savings ] of fishers ] [ 0 ]")
    );
    assert!(plots.iter().all(|p| p.x_axis.as_deref() == Some("years")));
    // Starting values marked as sliders wait in the drawer, with the chart's range.
    let mut marked = f.clone();
    mark(&mut marked, &i["storm"], Some(true), false);
    mark(&mut marked, &i["stock"], Some(true), false);
    let stormy = add(
        &mut marked,
        ConceptKind::State,
        "Stormy?",
        Some("agent:OBSERVER"),
        "Starts as false.",
    );
    mark(&mut marked, &stormy, Some(true), false);
    let b = run(&blank("", ""), &marked);
    let setup = proc_text(&b.code, "setup");
    assert!(setup.contains("  set storminess initial-storminess  ; from the flowchart: what \"Storminess\" starts at (a slider)"), "{setup}");
    assert!(setup.contains(
        "  set stormy? initial-stormy?  ; from the flowchart: what \"Stormy?\" starts as (a switch)"
    ));
    let globals = b.code.lines().find(|l| l.starts_with("globals")).unwrap();
    assert!(!globals.contains("initial-"), "{globals}");
    let storm = widget(&b, WidgetKind::Slider, "initial-storminess");
    assert_eq!(
        (storm.min, storm.max, storm.step, storm.value),
        (Some(0.0), Some(1.0), Some(0.01), Some(0.3))
    );
    let stock = widget(&b, WidgetKind::Slider, "initial-fish-stock");
    assert_eq!((stock.max, stock.step), (Some(2000.0), Some(1.0)));
    assert_eq!(
        widget(&b, WidgetKind::Switch, "initial-stormy?").on,
        Some(false)
    );
    // Patches own a state of the patches.
    let (mut f, i) = fishery();
    f.edit_concepts(&[ConceptEdit::Change {
        id: i["stock"].clone(),
        name: None,
        kind: None,
        owner: Some("agent:PATCHES".into()),
        description: None,
        detail: None,
        slider: None,
        conventions: None,
        code: None,
        style: None,
    }])
    .unwrap();
    let b = run(&blank("", ""), &f);
    assert!(b.code.contains("patches-own [ fish-stock ]"), "{}", b.code);
    assert!(proc_text(&b.code, "setup").contains("  ask patches [\n    set fish-stock 1000"));
    // The world's growth reads and changes every patch's stock.
    assert!(
        proc_text(&b.code, "fish-grow-and-spawn").contains(
            "  ask patches [ set fish-stock fish-stock + fish-grow-and-spawn-rate * fish-stock ]"
        ),
        "{}",
        b.code
    );
    // A fisher reads the stock of its patch.
    assert!(
        proc_text(&b.code, "go-out-fishing?").contains("report fish-stock > fish-stock-threshold")
    );
}

#[test]
fn processes_become_procedures_with_influences_as_set_lines() {
    let (f, _) = fishery();
    let b = run(&blank("", ""), &f);
    assert_eq!(
        proc_text(&b.code, "fish-grow-and-spawn"),
        "to fish-grow-and-spawn\n  ; \"Fish grow and spawn\" in the flowchart: a natural process\n  set fish-stock fish-stock + fish-grow-and-spawn-rate * fish-stock\nend"
    );
    // Storminess is from 0 to 1, so its line keeps it there.
    assert_eq!(
        proc_text(&b.code, "weather"),
        "to weather\n  ; \"Weather\" in the flowchart: a natural process\n  ; Calm and stormy years.\n  set storminess max (list 0 min (list 1 (storminess + weather-rate)))\nend"
    );
    // Run as the fishers, with their comment.
    assert_eq!(
        proc_text(&b.code, "fish"),
        "to fish  ; fisher procedure\n  ; \"Fish\" in the flowchart: a social process\n  set fish-stock fish-stock - fish-rate\nend"
    );
    assert!(
        proc_text(&b.code, "sell-the-catch")
            .contains("  set savings savings + sell-the-catch-rate * fish-price")
    );
    // What the chart doesn't say.
    assert!(
        proc_text(&b.code, "mend-nets").contains("  ; TODO (fill in): what \"Mend nets\" does")
    );
    // Each rate is a global set in setup, with where it came from.
    assert!(proc_text(&b.code, "setup").contains(
        "  set fish-rate 0.1  ; from the flowchart: how much \"Fish\" lowers \"Fish stock\""
    ));
    // A process run by the world that changes the fishers' savings asks them.
    let (mut f, i) = fishery();
    join(
        &mut f,
        &i["weather"],
        &i["savings"],
        EdgeKind::Influences,
        Some(Sign::Minus),
    );
    let b = run(&blank("", ""), &f);
    assert!(
        proc_text(&b.code, "weather")
            .contains("  ask fishers [ set savings savings - weather-savings-rate ]"),
        "{}",
        b.code
    );
    // No sign: a placeholder line marked for filling in.
    let (mut f, i) = fishery();
    f.edit_concepts(&[ConceptEdit::ChangeEdge {
        from: i["sell"].clone(),
        to: i["savings"].clone(),
        kind: None,
        sign: None,
        clear_sign: true,
        slider: None,
        clear_slider: false,
        label: None,
    }])
    .unwrap();
    let b = run(&blank("", ""), &f);
    assert!(proc_text(&b.code, "sell-the-catch").contains("set savings savings + sell-the-catch-rate * fish-price  ; TODO (fill in): the flowchart doesn't say whether \"Sell the catch\" raises or lowers \"Savings\""));
}

#[test]
fn decisions_become_reporters_and_an_ifelse_in_the_deciders_procedure() {
    let (f, _) = fishery();
    let b = run(&blank("", ""), &f);
    assert_eq!(
        proc_text(&b.code, "go-out-fishing?"),
        "to-report go-out-fishing?  ; fisher reporter\n  ; \"Go out fishing?\" in the flowchart: a yes/no decision\n  ; Each family looks at the stock and the sea.\n  report fish-stock > fish-stock-threshold and storminess < storminess-threshold\nend"
    );
    assert_eq!(
        proc_text(&b.code, "fisher-year"),
        "to fisher-year  ; fisher procedure\n  ; what each fisher does in one year, in the order of the flowchart\n  ifelse go-out-fishing? [\n    fish\n  ] [\n    mend-nets\n  ]\n  sell-the-catch\nend"
    );
    let setup = proc_text(&b.code, "setup");
    assert!(setup.contains("  set fish-stock-threshold 1000  ; from the flowchart: \"Go out fishing?\" is yes when \"Fish stock\" is above this"));
    assert!(setup.contains("  set storminess-threshold 0.3  ; from the flowchart: \"Go out fishing?\" is yes when \"Storminess\" is below this"));
    // With no states to look at, and no branches.
    let mut f = FlowFile::default();
    let d = add(&mut f, ConceptKind::Decision, "Rain today", None, "");
    let b = run(&blank("", ""), &f);
    assert!(proc_text(&b.code, "rain-today?").contains(
        "  report random-float 1 < 0.5  ; TODO (fill in): when the answer to \"Rain today\" is yes"
    ));
    assert!(proc_text(&b.code, "go").contains("  if rain-today? [\n    ; TODO (fill in): what happens when the answer to \"Rain today\" is yes\n  ]"));
    // Only a no branch.
    let p = add(&mut f, ConceptKind::Natural, "Dry out", None, "");
    join(&mut f, &d, &p, EdgeKind::No, None);
    let b = run(&blank("", ""), &f);
    assert!(proc_text(&b.code, "go").contains("  if not rain-today? [\n    dry-out\n  ]"));
}

/// Homesteads choosing in August among four outcomes, each its own step, then selling.
fn august() -> (FlowFile, String) {
    let mut f = FlowFile::default();
    let homes = add(&mut f, ConceptKind::Agent, "Homesteads", None, "");
    let choice = add(
        &mut f,
        ConceptKind::Decision,
        "August choice",
        Some(&homes),
        "Picked by the homestead's behavior paradigm.",
    );
    let sell = add(&mut f, ConceptKind::Social, "Sell wheat", Some(&homes), "");
    for (label, step) in [
        ("expand", "Expand fields"),
        ("hold", "Hold"),
        ("retire", "Retire"),
        ("conserve", "Conserve soil"),
    ] {
        let s = add(&mut f, ConceptKind::Social, step, Some(&homes), "");
        f.edit_concepts(&[
            ConceptEdit::AddOutcome {
                from: choice.clone(),
                to: s.clone(),
                label: label.into(),
            },
            ConceptEdit::Connect {
                from: s,
                to: sell.clone(),
                kind: Some(EdgeKind::LeadsTo),
                sign: None,
                label: None,
            },
        ])
        .unwrap();
    }
    (f, choice)
}

#[test]
fn a_decision_with_outcomes_builds_as_a_chain_of_ifs_on_its_answer() {
    let (f, choice) = august();
    let b = run(&blank("", ""), &f);
    assert_eq!(
        proc_text(&b.code, "august-choice"),
        "to-report august-choice  ; homestead reporter\n  ; \"August choice\" in the flowchart: a decision with the outcomes \"expand\", \"hold\", \"retire\", \"conserve\"\n  ; Picked by the homestead's behavior paradigm.\n  report one-of [ \"expand\" \"hold\" \"retire\" \"conserve\" ]  ; TODO (fill in): which outcome of \"August choice\" it is\nend"
    );
    assert_eq!(
        proc_text(&b.code, "homestead-year"),
        "to homestead-year  ; homestead procedure\n  ; what each homestead does in one year, in the order of the flowchart\n  let the-august-choice august-choice\n  if the-august-choice = \"expand\" [\n    expand-fields\n  ]\n  if the-august-choice = \"hold\" [\n    hold\n  ]\n  if the-august-choice = \"retire\" [\n    retire\n  ]\n  if the-august-choice = \"conserve\" [\n    conserve-soil\n  ]\n  sell-wheat\nend"
    );
    assert_eq!(
        widget(&b, WidgetKind::Monitor, "August choice (expand)")
            .source
            .as_deref(),
        Some("count homesteads with [ august-choice = \"expand\" ]")
    );
    assert!(
        b.bindings
            .iter()
            .any(|x| x.concept == choice && x.code == "proc:AUGUST-CHOICE")
    );
    // Linked to a variable of the code that holds the answer, it tests the variable.
    let code = "breed [ homesteads homestead ]\nhomesteads-own [ august-choice ]\n";
    let m = blank(code, "");
    let mut f = f;
    let d = super::super::diagram(&m, &[], Some(&f));
    let found: Vec<(String, String)> = links(&f, &d).into_iter().map(|l| (l.id, l.code)).collect();
    assert!(
        found.contains(&(choice.clone(), "var:HOMESTEADS:AUGUST-CHOICE".into())),
        "{found:?}"
    );
    let edits: Vec<ConceptEdit> = found
        .iter()
        .map(|(id, code)| ConceptEdit::Change {
            id: id.clone(),
            name: None,
            kind: None,
            owner: None,
            description: None,
            detail: None,
            slider: None,
            conventions: None,
            code: Some(code.clone()),
            style: None,
        })
        .collect();
    f.edit_concepts(&edits).unwrap();
    let b = run(&m, &f);
    let year = proc_text(&b.code, "homestead-year");
    assert!(
        year.contains("  if august-choice = \"retire\" [\n    retire\n  ]"),
        "{year}"
    );
    assert!(!year.contains("let "), "{year}");
    assert!(!b.code.contains("to-report august-choice"));
}

#[test]
fn decisions_and_agent_types_get_monitors_and_plots() {
    let (f, _) = fishery();
    let b = run(&blank("", ""), &f);
    let yes = widget(&b, WidgetKind::Monitor, "Go out fishing? (yes)");
    assert_eq!(
        yes.source.as_deref(),
        Some("count fishers with [ go-out-fishing? ]")
    );
    let plot = widget(&b, WidgetKind::Plot, "Go out fishing?");
    assert_eq!(
        (plot.source.as_deref(), plot.y_axis.as_deref()),
        (
            Some("plot count fishers with [ go-out-fishing? ]"),
            Some("fishers answering yes")
        )
    );
    assert_eq!(
        widget(&b, WidgetKind::Monitor, "Fishers").source.as_deref(),
        Some("count fishers")
    );
    // The world's decision is 1 or 0.
    let mut f = FlowFile::default();
    add(&mut f, ConceptKind::Decision, "Rain today", None, "");
    let b = run(&blank("", ""), &f);
    assert_eq!(
        widget(&b, WidgetKind::Monitor, "Rain today (yes)")
            .source
            .as_deref(),
        Some("ifelse-value rain-today? [ 1 ] [ 0 ]")
    );
    assert_eq!(
        widget(&b, WidgetKind::Plot, "Rain today").y_axis.as_deref(),
        Some("1 for yes, 0 for no")
    );
}

#[test]
fn a_state_acting_on_a_state_is_worked_out_each_time_step() {
    let (f, i) = fishery();
    let b = run(&blank("", ""), &f);
    // After the last step that changes the stock: the fishers' year, where they fish.
    assert!(proc_text(&b.code, "go").contains("  ask fishers [ fisher-year ]\n  ; from the flowchart: \"Fish price\" follows \"Fish stock\"\n  set fish-price fish-price-base - fish-price-fish-stock-effect * fish-stock\n  tick"), "{}", b.code);
    let setup = proc_text(&b.code, "setup");
    assert!(setup.contains("  set fish-price-base 1  ; from the flowchart: what \"Fish price\" is when the states acting on it are 0"), "{setup}");
    // A tenth of the base when the stock is at its starting value.
    assert!(setup.contains("  set fish-price-fish-stock-effect 0.0001  ; from the flowchart: how much \"Fish stock\" lowers \"Fish price\""), "{setup}");
    assert!(!b.code.contains("lowers \"Fish price\": how"));
    // When a process changes the price too, the chart doesn't say how the two combine.
    let (mut both, j) = fishery();
    join(
        &mut both,
        &j["sell"],
        &j["price"],
        EdgeKind::Influences,
        Some(Sign::Plus),
    );
    let b = run(&blank("", ""), &both);
    assert!(
        proc_text(&b.code, "go")
            .contains("  ; TODO (fill in): \"Fish stock\" lowers \"Fish price\": how")
    );
    assert!(!b.code.contains("fish-price-base"));
    let _ = i;
    // A state worked out from another one comes after it; a true/false state compares with
    // a threshold; a state the boats own is set by each boat; one whose sources no step
    // changes goes before tick.
    let mut f = FlowFile::default();
    let boats = add(&mut f, ConceptKind::Agent, "Boats", None, "3 at the start");
    let fear = add(&mut f, ConceptKind::State, "Fear", Some(&boats), "");
    let calm = add(&mut f, ConceptKind::State, "Calm?", None, "");
    let wind = add(&mut f, ConceptKind::State, "Wind", None, "Starts at 5.");
    let waves = add(
        &mut f,
        ConceptKind::State,
        "Waves",
        None,
        "Between 0 and 10.",
    );
    let tide = add(&mut f, ConceptKind::State, "Tide", None, "Starts at 2.");
    let flood = add(&mut f, ConceptKind::State, "Flood", None, "");
    let weather = add(&mut f, ConceptKind::Natural, "Weather", None, "");
    let fish = add(&mut f, ConceptKind::Social, "Fish", Some(&boats), "");
    use EdgeKind::*;
    for (a, b, k, s) in [
        (&weather, &fish, LeadsTo, None),
        (&weather, &wind, Influences, Some(Sign::Plus)),
        (&wind, &waves, Influences, Some(Sign::Plus)),
        (&waves, &fear, Influences, Some(Sign::Plus)),
        (&waves, &calm, Influences, Some(Sign::Minus)),
        (&tide, &flood, Influences, Some(Sign::Plus)),
    ] {
        join(&mut f, a, b, k, s);
    }
    let b = run(&blank("", ""), &f);
    assert_eq!(
        proc_text(&b.code, "go"),
        "to go\n  ; one tick is one year\n  weather\n  ; from the flowchart: \"Waves\" follows \"Wind\"\n  set waves max (list 0 min (list 10 (waves-base + waves-wind-effect * wind)))\n  ; from the flowchart: \"Fear\" follows \"Waves\"\n  ask boats [ set fear fear-base + fear-waves-effect * waves ]\n  ; from the flowchart: \"Calm?\" follows \"Waves\"\n  set calm? waves < waves-threshold\n  ask boats [ fish ]\n  ; from the flowchart: \"Flood\" follows \"Tide\"\n  set flood flood-base + flood-tide-effect * tide\n  tick\nend"
    );
    let setup = proc_text(&b.code, "setup");
    for line in [
        "  set waves-wind-effect 0.02  ;",
        "  set flood-tide-effect 0.05  ;",
        "  set waves-threshold 0  ; from the flowchart: \"Calm?\" is true when \"Waves\" is below this",
    ] {
        assert!(setup.contains(line), "{line} in {setup}");
    }
    assert!(
        b.summary
            .iter()
            .any(|s| s == "\"Waves\" is worked out each year from \"Wind\"")
    );
}

#[test]
fn ranges_keep_states_inside_them() {
    let (mut f, i) = fishery();
    f.edit_concepts(&[ConceptEdit::Change {
        id: i["savings"].clone(),
        name: None,
        kind: None,
        owner: None,
        description: Some("Money, between 0 and 500; starts at 100.".into()),
        detail: None,
        slider: None,
        conventions: None,
        code: None,
        style: None,
    }])
    .unwrap();
    join(
        &mut f,
        &i["weather"],
        &i["savings"],
        EdgeKind::Influences,
        Some(Sign::Minus),
    );
    let deep = add(
        &mut f,
        ConceptKind::State,
        "Depth",
        None,
        "Metres, between 5 and 10.",
    );
    let shallow = add(
        &mut f,
        ConceptKind::State,
        "Width",
        None,
        "From 0 to 1, starts at 3.",
    );
    let b = run(&blank("", ""), &f);
    assert!(
        proc_text(&b.code, "weather").contains("  set storminess max (list 0 min (list 1 (storminess + weather-storminess-rate)))\n  ask fishers [ set savings max (list 0 min (list 500 (savings - weather-savings-rate))) ]"),
        "{}",
        b.code
    );
    assert!(proc_text(&b.code, "sell-the-catch").contains(
        "  set savings max (list 0 min (list 500 (savings + sell-the-catch-rate * fish-price)))"
    ));
    let setup = proc_text(&b.code, "setup");
    // A placeholder inside the range, and a starting value outside it brought in.
    assert!(setup.contains("  set depth 5  ; TODO (fill in): what \"Depth\" starts at"));
    assert!(setup.contains("  set width 1  ; from the flowchart: \"Width\" starts at 1"));
    for s in ["Storminess", "Savings"] {
        assert!(
            b.summary
                .iter()
                .any(|l| l.starts_with(&format!("\"{s}\" stays from 0 to"))),
            "{s} in {:?}",
            b.summary
        );
    }
    let _ = (deep, shallow);
}

#[test]
fn marked_sliders_wait_in_the_drawer_instead_of_globals() {
    let (mut f, i) = fishery();
    mark(&mut f, &i["fishers"], Some(true), false);
    mark(&mut f, &i["stock"], Some(true), false);
    mark_edge(&mut f, &i["fish"], &i["stock"], true);
    mark_edge(&mut f, &i["storm"], &i["go?"], true);
    let b = run(&blank("", ""), &f);
    assert_eq!(
        b.to_place(),
        [
            "initial-number-fishers",
            "initial-fish-stock",
            "fish-rate",
            "storminess-threshold"
        ]
    );
    let globals = b.code.lines().find(|l| l.starts_with("globals")).unwrap();
    let setup = proc_text(&b.code, "setup");
    for n in b.to_place() {
        assert!(!globals.contains(&format!(" {n} ")), "{n} in {globals}");
        assert!(!setup.contains(&format!("set {n} ")), "{n} set in {setup}");
    }
    // Not marked, the other rate stays a global set in setup.
    assert!(setup.contains("  set fish-grow-and-spawn-rate 0.1  ; from the flowchart:"));
    let rate = widget(&b, WidgetKind::Slider, "fish-rate");
    assert_eq!(
        (
            rate.value,
            rate.min,
            rate.max,
            rate.step,
            rate.reason.as_str()
        ),
        (
            Some(0.1),
            Some(0.0),
            Some(1.0),
            Some(0.01),
            "how much \"Fish\" lowers \"Fish stock\""
        )
    );
    let thr = widget(&b, WidgetKind::Slider, "storminess-threshold");
    assert_eq!((thr.value, thr.max), (Some(0.3), Some(1.0)));
    assert_eq!(thr.concept, i["go?"]);
    assert!(b.summary.iter().any(|s| s.contains("4 sliders")));
    // The chart's default makes every rate and threshold a slider, except where an edge
    // says otherwise.
    let mut s = f.chart.clone().unwrap_or_default();
    s.rate_sliders = true;
    f.edit_concepts(&[ConceptEdit::Chart { settings: s }])
        .unwrap();
    mark_edge(&mut f, &i["fish"], &i["stock"], false);
    let b = run(&blank("", ""), &f);
    let setup = proc_text(&b.code, "setup");
    assert!(
        setup.contains("  set fish-rate 0.1  ; from the flowchart:"),
        "{setup}"
    );
    for n in [
        "fish-grow-and-spawn-rate",
        "weather-rate",
        "fish-stock-threshold",
        "fish-price-base",
    ] {
        assert!(b.to_place().iter().any(|p| p == n), "{n}");
    }
}

#[test]
fn random_variation_only_where_the_chart_says() {
    let (mut f, i) = fishery();
    mark(&mut f, &i["weather"], None, true);
    mark(&mut f, &i["growth"], None, true);
    let warning = add(
        &mut f,
        ConceptKind::State,
        "Storm warning?",
        Some("agent:OBSERVER"),
        "",
    );
    join(
        &mut f,
        &i["weather"],
        &warning,
        EdgeKind::Influences,
        Some(Sign::Plus),
    );
    let b = run(&blank("", ""), &f);
    // A state with a range takes a random value in it; a true/false state is set by chance.
    assert_eq!(
        proc_text(&b.code, "weather"),
        "to weather\n  ; \"Weather\" in the flowchart: a natural process that varies at random\n  ; Calm and stormy years.\n  set storminess random-float 1  ; each year a random value from 0 to 1\n  if random-float 1 < weather-storm-warning-chance [ set storm-warning? true ]\nend"
    );
    assert!(!b.code.contains("weather-rate"));
    // A state without a range changes by a random amount up to the rate.
    assert!(proc_text(&b.code, "fish-grow-and-spawn").contains(
        "  set fish-stock fish-stock + random-float (fish-grow-and-spawn-rate * fish-stock)"
    ));
    let setup = proc_text(&b.code, "setup");
    assert!(setup.contains("  set fish-grow-and-spawn-rate 0.1  ; from the flowchart: the most \"Fish grow and spawn\" raises \"Fish stock\" in one year (the amount is random)"));
    assert!(setup.contains("  set weather-storm-warning-chance 0.5  ; from the flowchart: how often \"Weather\" makes \"Storm warning?\" true, from 0 to 1"));
    assert!(b.summary.iter().any(|s| s == "\"Weather\" varies at random: \"Storminess\" takes a random value from 0 to 1 each year"));
    // Not marked, nothing varies at random.
    let (f, _) = fishery();
    assert!(!run(&blank("", ""), &f).code.contains("random-float"));
    assert_eq!(random_in((2.0, 5.0)), "2 + random-float 3");
}

#[test]
fn the_sequence_becomes_go_with_the_time_unit() {
    let (mut f, _) = fishery();
    let b = run(&blank("", ""), &f);
    assert_eq!(
        proc_text(&b.code, "go"),
        "to go\n  ; one tick is one year\n  weather\n  fish-grow-and-spawn\n  ask fishers [ fisher-year ]\n  ; from the flowchart: \"Fish price\" follows \"Fish stock\"\n  set fish-price fish-price-base - fish-price-fish-stock-effect * fish-stock\n  tick\nend"
    );
    assert_eq!(b.tick_label.as_deref(), Some("years"));
    // The buttons for setup and go wait in the drawer, which lists procedures nothing runs.
    assert!(
        b.summary.iter().any(|s| s
            == "Widgets wait in the Interface's drawer for you to place: 2 monitors, 5 plots and buttons for setup and go"),
        "{:?}",
        b.summary
    );
    let mut m = blank("", "");
    apply(&mut m, &b).unwrap();
    assert!(m.text().contains("tickCounterLabel=\"years\""));
    // Another time unit; a step that loops back to the first is the next time step.
    let mut s = f.chart.clone().unwrap_or_default();
    s.time_unit = "day".into();
    f.edit_concepts(&[ConceptEdit::Chart { settings: s }])
        .unwrap();
    let ids: Vec<String> = f.planned.iter().map(|p| p.id.clone()).collect();
    let (sell, weather) = (ids[8].clone(), ids[1].clone());
    join(&mut f, &sell, &weather, EdgeKind::LeadsTo, None);
    let b = run(&blank("", ""), &f);
    assert!(proc_text(&b.code, "go").starts_with("to go\n  ; one tick is one day\n  weather\n  fish-grow-and-spawn\n  ask fishers [ fisher-day ]"), "{}", b.code);
    assert_eq!(b.tick_label.as_deref(), Some("days"));
}

#[test]
fn todo_lines_are_what_the_assistant_fills() {
    let (f, _) = fishery();
    let b = run(&blank("", ""), &f);
    let t = todos(&b.code);
    assert_eq!(t.len(), b.todos);
    assert_eq!(b.todos, 2);
    let (code, _) = fill(
        &b.code,
        &[
            Fill {
                todo: t[0].text.clone(),
                procedure: None,
                code: "set fish-price 2".into(),
            },
            Fill {
                todo: "what \"Mend nets\" does".into(),
                procedure: Some("mend-nets".into()),
                code: "set savings savings - 1".into(),
            },
        ],
    )
    .unwrap();
    let mut m = blank("", "");
    apply(&mut m, &b).unwrap();
    m.set_code(&code).unwrap();
    compiles(&blank("", ""), &Built { code, ..b.clone() });
    assert_eq!(todos(&m.code().unwrap()).len(), 0);
}

#[test]
fn building_only_adds_and_binds_the_chart_to_its_code() {
    let code = "globals [ year-count ]\n\nto setup\n  clear-all\n  set year-count 0\n  reset-ticks\nend\n\nto go\n  set year-count year-count + 1\n  tick\nend\n";
    let widgets = "    <button x=\"10\" y=\"10\" height=\"40\" forever=\"false\" kind=\"Observer\" width=\"90\">setup</button>\n";
    let mut f = FlowFile::default();
    let stock = add(&mut f, ConceptKind::State, "Stock", None, "starts at 50");
    let grow = add(&mut f, ConceptKind::Natural, "Grow", None, "");
    join(
        &mut f,
        &grow,
        &stock,
        EdgeKind::Influences,
        Some(Sign::Plus),
    );
    let m = blank(code, widgets);
    let b = run(&m, &f);
    assert!(
        b.code.starts_with("globals [ year-count stock grow-rate ]"),
        "{}",
        b.code
    );
    // Into setup before reset-ticks; go is the user's, so the new step is marked for them.
    assert!(b.code.contains("  set year-count 0\n  ; values the flowchart doesn't give: change them to fit the system\n  set grow-rate 0.1"), "{}", b.code);
    assert!(b.code.contains("  set year-count year-count + 1\n  ; TODO (fill in): run grow where the flowchart puts it\n  tick"), "{}", b.code);
    // The setup button is there already; go's waits in the drawer.
    assert!(
        b.summary.iter().any(|s| s
            == "Widgets wait in the Interface's drawer for you to place: 1 plot and buttons for go"),
        "{:?}",
        b.summary
    );
    assert_eq!(
        b.bindings,
        vec![
            Binding {
                concept: stock.clone(),
                code: "var:OBSERVER:STOCK".into()
            },
            Binding {
                concept: grow.clone(),
                code: "proc:GROW".into()
            },
        ]
    );
    // Bound, the chart builds nothing again.
    let mut built = m.clone();
    apply(&mut built, &b).unwrap();
    f.keep_built(&b);
    assert_eq!(
        build(&built, &f, &reserved).unwrap_err(),
        "Everything in the concept chart already has code."
    );
    let d = super::super::diagram(&built, &[], Some(&f));
    let s = d.blocks.iter().find(|x| x.id == stock).unwrap();
    assert_eq!(
        (s.state, s.code.as_deref()),
        (BlockState::Bound, Some("var:OBSERVER:STOCK"))
    );
    assert!(s.location.is_some());
    // A new state the built process changes: its variable, and a line in the procedure.
    let fuel = add(&mut f, ConceptKind::State, "Fuel", None, "");
    join(
        &mut f,
        &grow,
        &fuel,
        EdgeKind::Influences,
        Some(Sign::Minus),
    );
    let again = run(&built, &f);
    assert!(
        again
            .code
            .contains("  ; TODO (fill in): \"Grow\" lowers \"Fuel\": how\nend"),
        "{}",
        again.code
    );
    assert!(
        again
            .code
            .contains("  set fuel 0  ; TODO (fill in): what \"Fuel\" starts at\n  reset-ticks")
    );
    assert!(
        again
            .summary
            .iter()
            .any(|s| s.contains("Added lines to grow"))
    );
    // Undone (the code is gone), the block is planned again and builds again.
    let d = super::super::diagram(&m, &[], Some(&f));
    assert_eq!(
        d.blocks.iter().find(|x| x.id == stock).unwrap().state,
        BlockState::Planned
    );
}

#[test]
fn widgets_wait_in_the_drawer_until_the_model_has_them() {
    let (mut f, i) = fishery();
    mark(&mut f, &i["stock"], Some(true), false);
    let m = blank("", "");
    let b = run(&m, &f);
    let mut built = m.clone();
    apply(&mut built, &b).unwrap();
    f.keep_built(&b);
    let names = |ws: Vec<ChartWidget>| -> Vec<String> {
        ws.iter()
            .map(|w| format!("{:?} {}", w.kind, w.name))
            .collect()
    };
    assert_eq!(
        names(waiting(&built, &f)),
        [
            "Slider initial-fish-stock",
            "Monitor Fishers",
            "Monitor Go out fishing? (yes)",
            "Plot Storminess",
            "Plot Fish stock",
            "Plot Savings",
            "Plot Fish price",
            "Plot Go out fishing?"
        ]
    );
    // Placed, a widget leaves the drawer.
    use logos_nlogox::widgets::new_widget_xml;
    for (k, n) in [
        ("slider", "initial-fish-stock"),
        ("monitor", "count  fishers"),
        ("plot", "Storminess"),
    ] {
        built
            .add_widget(&new_widget_xml(k, 700, 10, n).unwrap())
            .unwrap();
    }
    assert_eq!(
        names(waiting(&built, &f)),
        [
            "Monitor Go out fishing? (yes)",
            "Plot Fish stock",
            "Plot Savings",
            "Plot Fish price",
            "Plot Go out fishing?"
        ]
    );
    // Undone, the code is gone and nothing waits.
    assert!(waiting(&m, &f).is_empty());
    // Building again keeps one of each; the diagram file keeps them.
    f.keep_built(&b);
    assert_eq!(f.widgets.len(), b.widgets.len());
    let text = f.to_json();
    assert!(text.contains("\"version\": 2") && text.contains("\"widgets\""));
    let back = FlowFile::parse(&text).unwrap();
    assert_eq!(back.widgets, f.widgets);
}

#[test]
fn the_fishery_example_builds_with_only_the_real_gaps() {
    let f = FlowFile::parse(include_str!(
        "../../../../../app/dev/examples/fishery/Fishery.flow.json"
    ))
    .unwrap();
    let m = Nlogox::parse(include_str!(
        "../../../../../app/dev/examples/fishery/Fishery.nlogox"
    ))
    .unwrap();
    let b = run(&m, &f);
    let t: Vec<String> = todos(&b.code).into_iter().map(|t| t.text).collect();
    assert_eq!(
        t,
        ["what \"Fish price\" starts at", "what \"Mend nets\" does"],
        "{}",
        b.code
    );
    assert_eq!(
        b.to_place(),
        ["initial-number-fishers", "initial-fish-stock", "fish-rate"]
    );
    assert!(proc_text(&b.code, "weather").contains("set storminess random-float 1"));
}

#[test]
fn code_blocks_are_laid_out_beside_the_chart() {
    let (mut f, i) = fishery();
    f.edit_concepts(&[ConceptEdit::Layout]).unwrap();
    let b = build(&blank("", ""), &f, &reserved).unwrap();
    let mut m = blank("", "");
    apply(&mut m, &b).unwrap();
    let d = super::super::diagram(&m, &[], Some(&f));
    // The code's own steps (setup, go) come before the chart's, and the blocks holding the
    // state after them.
    let built: BTreeSet<&str> = d.blocks.iter().filter_map(|c| c.code.as_deref()).collect();
    let steps = |chart: bool| -> Vec<&super::super::Block> {
        d.blocks
            .iter()
            .filter(|x| {
                matches!(x.kind, BlockKind::Process | BlockKind::Decision)
                    && concept::is_concept(&x.id) == chart
                    && !built.contains(x.id.as_str())
            })
            .collect()
    };
    let (chart, code) = (steps(true), steps(false));
    let chart_left = chart.iter().map(|x| x.x).fold(f64::MAX, f64::min);
    let chart_right = chart.iter().map(|x| x.x + x.width).fold(f64::MIN, f64::max);
    let code_right = code.iter().map(|x| x.x + x.width).fold(f64::MIN, f64::max);
    assert!(code_right < chart_left, "{code_right} < {chart_left}");
    let state = d
        .blocks
        .iter()
        .filter(|x| x.kind == BlockKind::Agent && x.container.is_none());
    assert!(state.clone().count() >= 2);
    for s in state {
        assert!(s.x > chart_right, "{} at {} > {chart_right}", s.id, s.x);
    }
    let _ = i;
}

#[test]
fn nothing_to_build() {
    let f = FlowFile::default();
    assert!(build(&blank("", ""), &f, &reserved).is_err());
}
