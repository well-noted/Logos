//! The Alaska model's importer in NetLogo 7.0.4: the model
//! must open in NetLogo and run with the same numbers. `src/multiplex-import-plain.nls` is plain
//! NetLogo code, so NetLogo itself runs it:
//! for each of the three communities it reads the edge file, and everything the import leaves in
//! the model (the report, every layer's links and their weights, the turtles' colors and headings
//! and the generator's next numbers) must be the bits the native engine gives
//! (`crates/logos-engine-native/tests/alaska_model.rs` holds the native engine's plain importer
//! to `multiplex:import-edgelist`).
//!
//! The networks are GPL data outside the repository: the test reads the folder
//! `LOGOS_ALASKA_DATA` names and passes without it, saying it was skipped. It needs NetLogo 7.0.4
//! and the bridge jar (`LOGOS_BRIDGE_JAR`), and runs with the NetLogo tests (`--ignored`).

use std::path::{Path, PathBuf};

use logos_bridge_client::protocol::{NlValue, WorkspaceId};
use logos_bridge_client::{Bridge, BridgeConfig, find_bridge_jar, find_netlogo_home};

/// The edge files: the folder `LOGOS_ALASKA_DATA` names, else the one the example ships.
fn data() -> Option<PathBuf> {
    let folder = std::env::var_os("LOGOS_ALASKA_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| repository().join("examples/alaska-mixed-economies/data/alaska"));
    folder.is_dir().then_some(folder)
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const CODE: &str = "__includes [ \"src/alaska-layers.nls\" \"src/multiplex-import-plain.nls\" ]
links-own [ weight ]

to setup
  clear-all
end
";

/// A model needs a link shape named `default` for NetLogo's view to paint links (NetLogo
/// paints no link without one).
fn model_text(code: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n    <view x=\"210\" wrappingAllowedX=\"false\" y=\"10\" frameRate=\"30.0\" minPycor=\"-16\" height=\"330\" showTickCounter=\"true\" patchSize=\"10.0\" fontSize=\"10\" wrappingAllowedY=\"false\" width=\"330\" tickCounterLabel=\"ticks\" maxPycor=\"16\" updateMode=\"1\" maxPxcor=\"16\" minPxcor=\"-16\"></view>\n  </widgets>\n  <info></info>\n  <turtleShapes><shape name=\"default\" rotatable=\"true\" editableColorIndex=\"0\"><polygon color=\"-1920102913\" filled=\"true\" marked=\"true\"><point x=\"150\" y=\"5\"></point><point x=\"40\" y=\"250\"></point><point x=\"150\" y=\"205\"></point><point x=\"260\" y=\"250\"></point></polygon></shape></turtleShapes>\n  <linkShapes><shape name=\"default\" curviness=\"0.0\"><lines><line x=\"0.0\" visible=\"true\"><dash value=\"1.0\"></dash><dash value=\"0.0\"></dash></line></lines><indicator><shape name=\"link direction\" rotatable=\"true\" editableColorIndex=\"0\"><line endX=\"90\" startY=\"150\" marked=\"true\" color=\"-1920102913\" endY=\"180\" startX=\"150\"></line></shape></indicator></shape></linkShapes>\n</model>\n"
    )
}

/// A folder holding the model, `src/` and the edge files, as a person would copy them.
fn alaska_model(dir: &Path, data: &Path) -> PathBuf {
    let example = repository().join("examples/alaska-mixed-economies");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    for name in ["alaska-layers.nls", "multiplex-import-plain.nls"] {
        std::fs::copy(example.join("src").join(name), dir.join("src").join(name)).unwrap();
    }
    for name in ["Wainwright.edges", "Kaktovi.edges", "Venetie.edges"] {
        std::fs::copy(data.join(name), dir.join(name)).unwrap();
    }
    let model = dir.join("alaska.nlogox");
    std::fs::write(&model, model_text(CODE)).unwrap();
    model
}

/// A community's layer names, from the key.
fn layers_of(community: &str) -> Vec<String> {
    let key = repository().join(format!("corpus/multiplex/alaska/{community}.layers"));
    std::fs::read_to_string(key)
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| l.split_whitespace().nth(1).unwrap().to_string())
        .collect()
}

fn observed(bridge: &Bridge, ws: WorkspaceId, what: &str) -> String {
    let r = bridge.observe(ws, &[what]).unwrap();
    match r.values.into_iter().next().unwrap() {
        Ok(NlValue::String(s)) => s,
        Ok(v) => format!("{v:?}"),
        Err(e) => panic!("{what}: {e:?}"),
    }
}

/// What an import leaves, as strings of the bridge's values.
fn reads(bridge: &Bridge, ws: WorkspaceId, community: &str) -> Vec<String> {
    bridge.command(ws, "clear-all random-seed 2016").unwrap();
    bridge
        .command(
            ws,
            &format!(
                "mux-import-edgelist (alaska-edge-file \"{community}\") (alaska-layer-map \"{community}\")"
            ),
        )
        .unwrap();
    let mut values = vec![
        observed(bridge, ws, "mux-import-report"),
        observed(bridge, ws, "count turtles"),
        observed(
            bridge,
            ws,
            "map [ t -> [ (list color heading) ] of t ] sort turtles",
        ),
    ];
    for layer in layers_of(community) {
        values.push(observed(
            bridge,
            ws,
            &format!(
                "map [ l -> (list ([ who ] of [ end1 ] of l) ([ who ] of [ end2 ] of l) ([ weight ] of l)) ] sort {layer}"
            ),
        ));
    }
    values.push(observed(
        bridge,
        ws,
        "(list random 1000000000 random-float 1)",
    ));
    values
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; runs with the NetLogo tests"]
fn the_plain_importer_runs_in_netlogo_as_it_does_here() {
    let Some(data) = data() else {
        eprintln!("LOGOS_ALASKA_DATA is not set: skipped");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let model = alaska_model(dir.path(), &data);
    let native = logos_native_bridge::start().unwrap();
    let here = native.open(&model).unwrap();
    assert!(here.compiled, "{:?}", here.errors);
    let home = find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = find_bridge_jar().expect("the bridge jar (LOGOS_BRIDGE_JAR)");
    let netlogo = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("NetLogo's bridge");
    let there = netlogo.open(&model).unwrap();
    assert!(there.compiled, "{:?}", there.errors);

    for community in ["Wainwright", "Kaktovik", "Venetie"] {
        let a = reads(&native, here.workspace, community);
        let b = reads(&netlogo, there.workspace, community);
        assert_eq!(a.len(), b.len());
        for (i, (x, y)) in a.iter().zip(&b).enumerate() {
            let what = match i {
                0 => "the report".to_string(),
                1 => "the turtles".to_string(),
                2 => "the turtles' colors and headings".to_string(),
                n if n + 1 == a.len() => "the generator".to_string(),
                n => format!("layer {}", layers_of(community)[n - 3]),
            };
            assert_eq!(y, x, "{community}: {what}");
        }
    }
    let _ = native.dispose(here.workspace);
    let _ = netlogo.dispose(there.workspace);
    let _ = netlogo.shutdown();
}

// ---- The model itself, in NetLogo and here ----------------------------------------------------

/// The model with its `src/` and the edge files in `data/alaska/`.
fn whole_model(dir: &Path, data: &Path) -> PathBuf {
    let example = repository().join("examples/alaska-mixed-economies");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    for entry in std::fs::read_dir(example.join("src")).unwrap().flatten() {
        std::fs::copy(entry.path(), dir.join("src").join(entry.file_name())).unwrap();
    }
    std::fs::create_dir_all(dir.join("data/alaska")).unwrap();
    for name in ["baggio-fig3.csv", "baggio-fig3-README.md"] {
        std::fs::copy(example.join("data").join(name), dir.join("data").join(name)).unwrap();
    }
    for name in ["Wainwright.edges", "Kaktovi.edges", "Venetie.edges"] {
        std::fs::copy(data.join(name), dir.join("data/alaska").join(name)).unwrap();
    }
    let model = dir.join("alaska-mixed-economies.nlogox");
    std::fs::copy(example.join("alaska-mixed-economies.nlogox"), &model).unwrap();
    model
}

const MODEL_READS: &[&str] = &[
    "households-left",
    "mux-interconnectedness",
    "relative-i",
    "map [ h -> [ productivity ] of h ] households",
    "map [ h -> [ who ] of h ] most-productive",
    "mux-rank-groups \"relation\" \"node-count\"",
    "mux-rank-groups \"resource\" \"out-strength\"",
    "path-points",
    "targeted-points",
    "random-points",
    "decision-log",
    "decision-counts",
    "baggio-points",
    "gap-points",
    "reference-note",
    "(list random 1000000000 random-float 1)",
];

fn model_reads(bridge: &Bridge, ws: WorkspaceId) -> Vec<String> {
    MODEL_READS
        .iter()
        .map(|r| {
            let v = bridge.observe(ws, &[r]).unwrap();
            format!("{:?}", v.values.into_iter().next().unwrap())
        })
        .collect()
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; runs with the NetLogo tests"]
fn the_model_runs_in_netlogo_as_it_does_here() {
    let Some(data) = data() else {
        eprintln!("LOGOS_ALASKA_DATA is not set: skipped");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let model = whole_model(dir.path(), &data);
    let native = logos_native_bridge::start().unwrap();
    let here = native.open(&model).unwrap();
    assert!(here.compiled, "{:?}", here.errors);
    let home = find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = find_bridge_jar().expect("the bridge jar (LOGOS_BRIDGE_JAR)");
    let netlogo = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("NetLogo's bridge");
    let there = netlogo.open(&model).unwrap();
    assert!(there.compiled, "{:?}", there.errors);
    let (wa, wb) = (here.workspace, there.workspace);
    let quick = std::env::var("LOGOS_ALASKA_QUICK").is_ok();
    let mut slowest = (std::time::Duration::ZERO, String::new());
    for community in ["Wainwright", "Kaktovik", "Venetie"] {
        let mut scripts = vec![format!(
            "set community \"{community}\" set curve-runs 100 set curve-steps 20 setup"
        )];
        // A curve with the published curve beside it and the gap from it.
        scripts.push(
            "set what-to-remove \"relations\" set which-first \"targeted\" run-curve".to_string(),
        );
        scripts.push("set which-first \"targeted\" set what-to-remove \"households\" prepare-removals remove-next remove-next remove-next".to_string());
        scripts.push(
            "random-seed 11 set decision-backend \"rule\" decide-all set decision-backend \"none\""
                .to_string(),
        );
        if !quick {
            for cascade in ["none", "flow"] {
                for unit in [
                    "households",
                    "relations",
                    "species",
                    "marine species",
                    "terrestrial species",
                    "riverine species",
                ] {
                    for targeting in ["targeted", "random"] {
                        scripts.push(format!(
                            "setup set cascade-rule \"{cascade}\" set what-to-remove \"{unit}\" set which-first \"{targeting}\" run-curve"
                        ));
                    }
                }
            }
        }
        for script in scripts {
            native.command(wa, &script).unwrap();
            let t = std::time::Instant::now();
            netlogo.command(wb, &script).unwrap();
            let took = t.elapsed();
            eprintln!("{took:>10.2?}  NetLogo  {script}");
            if took > slowest.0 {
                slowest = (took, script.clone());
            }
            let (x, y) = (model_reads(&native, wa), model_reads(&netlogo, wb));
            for (i, (p, q)) in x.iter().zip(&y).enumerate() {
                assert_eq!(q, p, "{community}: {}\nafter {script}", MODEL_READS[i]);
            }
        }
    }
    eprintln!("slowest in NetLogo: {:.2?} for {}", slowest.0, slowest.1);
    let _ = native.dispose(wa);
    let _ = netlogo.dispose(wb);
    let _ = netlogo.shutdown();
}
