//! Kept runs and the numbers of a run. A run's numbers must not change because the 3D tab reads it (its
//! grids, its turtles, the shown values, the ticks) or because a recording reads every step: the same seed gives the same patches, the
//! same turtles and the same next random numbers, bit for bit, with or without them, through a forever button or step by step, on a
//! small model that draws random numbers and on the Dust Bowl model itself. A kept run is checked the same way: made again from the
//! saved model, it must end exactly as the live run did, or it is not kept.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use logos_landscape_record::runs as lib;
use logos_landscape_record::{RunPlan, SetValue, code_of, parse_hints, write_recording};
use logos_nlogox::widgets::WidgetData;
use logos_project::EngineKind;
use serde_json::Value as Json;

use crate::session::{ChooseEngine, Emit, ModelView, Sessions, StartNetLogo};

type Events = Arc<Mutex<Vec<(String, Json)>>>;

fn native_sessions() -> (Arc<Sessions>, Events) {
    let native = Arc::new(logos_native_bridge::start().expect("the native bridge"));
    let events: Events = Arc::default();
    let seen = events.clone();
    let emit: Emit = Arc::new(move |name: &str, payload: Json| {
        seen.lock().unwrap().push((name.to_owned(), payload));
    });
    let choose: ChooseEngine = Arc::new(|_: &Path| EngineKind::Native);
    let start_netlogo: StartNetLogo = Arc::new(|| Err("NetLogo isn't installed".into()));
    (
        Sessions::new(native, None, choose, start_netlogo, emit),
        events,
    )
}

fn wait_for(events: &Events, want: impl Fn(&str, &Json) -> bool) -> Json {
    let deadline = Instant::now() + Duration::from_secs(600);
    loop {
        if let Some((_, p)) = events.lock().unwrap().iter().find(|(n, p)| want(n, p)) {
            return p.clone();
        }
        assert!(Instant::now() < deadline, "the event never came");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn button(view: &ModelView, forever: bool) -> usize {
    view.widgets
        .iter()
        .position(|w| {
            matches!(&w.data, WidgetData::Button { forever: f, source, .. }
                if *f == forever && source.trim() == if forever { "go" } else { "setup" })
        })
        .expect("the button")
}

/// A small model that draws random numbers in setup and in go, for patches and turtles, with a slider, a switch, a chooser and an
/// input box, and the 3D view's hints (color, a tint, a count, a shown global, a haze, a reference recording).
const MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ gauge ]
patches-own [ h kind wet ]
turtles-own [ energy ]
; @logos:view3d height=h color=kind
; @logos:view3d-tint "wet" #ffffff "Wet ground"
; @logos:view3d-count "walkers still going" "count turtles with [ energy > 0 ]" "count turtles"
; @logos:view3d-show gauge "Gauge"
; @logos:view3d-show mode "Mode"
; @logos:view3d-haze "gauge / 100" #888888 "Haze"
; @logos:view3d-reference "A test run" reference/test speed steps:30 seed:7
to setup
  clear-all
  ask patches [ set h random-float 10 set kind random 3 set wet random-float 1 ]
  create-turtles 12 [ setxy random-xcor random-ycor set energy random 100 set color one-of [ red blue ] ]
  set gauge 0
  reset-ticks
end

to go
  ask turtles [ rt random 90 - 45 fd speed set energy energy + random 5 - 2 ]
  ask n-of 5 patches [ set wet random-float speed set kind ifelse-value windy? [ random 3 ] [ kind ] ]
  if mode = "heavy" [ ask one-of patches [ set h h + random-float 1 ] ]
  set gauge random 100
  tick
end]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="0" height="100" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="true" width="100" tickCounterLabel="ticks" maxPycor="9" updateMode="1" maxPxcor="9" minPxcor="0"></view>
    <button x="10" y="10" height="40" disableUntilTicks="false" forever="false" kind="Observer" width="90">setup</button>
    <button x="105" y="10" height="40" disableUntilTicks="true" forever="true" kind="Observer" width="90">go</button>
    <slider x="10" step="0.5" y="60" max="5" width="190" display="speed" height="50" min="0" direction="Horizontal" default="1.5" variable="speed"></slider>
    <switch x="10" y="115" height="40" on="true" variable="windy?" width="190" display="windy?"></switch>
    <chooser x="10" y="160" height="45" variable="mode" width="190" display="mode" current="1">
      <choice type="string" value="light"></choice>
      <choice type="string" value="heavy"></choice>
    </chooser>
    <input x="10" y="210" height="60" variable="note" multiline="false" width="180" type="string">a "quoted" note</input>
  </widgets>
  <info></info>
</model>"#;

/// A small multiplex: two link breeds (one directed), a link variable that is sometimes not a number, and the network view's hints.
const MUX: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[directed-link-breed [ gives give ]
undirected-link-breed [ helps help ]
turtles-own [ given ]
links-own [ pounds ]
; @view3d-network floors=breed weight=pounds size=given top=40
; @view3d-floor gives "Gives" #1b6fb0
to setup
  clear-all
  create-turtles 20 [ setxy random-xcor random-ycor set given random 100 ]
  reset-ticks
end

to go
  ask n-of 4 turtles [ create-give-to one-other-of-safe self [ set pounds random 500 ] ]
  ask n-of 3 turtles [ create-help-with one-other-of-safe self [ set pounds ifelse-value (random 5 = 0) [ "n/a" ] [ random-float 9 ] ] ]
  ask turtles [ set given given + random 3 ]
  tick
end

to-report one-other-of-safe [ t ]
  report one-of other turtles
end]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="0" height="100" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="true" width="100" tickCounterLabel="ticks" maxPycor="9" updateMode="1" maxPxcor="9" minPxcor="0"></view>
    <button x="10" y="10" height="40" disableUntilTicks="false" forever="false" kind="Observer" width="90">setup</button>
    <button x="105" y="10" height="40" disableUntilTicks="true" forever="true" kind="Observer" width="90">go</button>
  </widgets>
  <info></info>
</model>"#;

/// A small conversation: two speakers who wander in a plane, the places of each turn kept in lists, and the conversation view's hints.
const TALK: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ turn-log gaps who-spoke ]
; @view3d off
; @view3d-points x=view3d-x y=view3d-y z=view3d-z group=view3d-group label=view3d-label
; @view3d-marker "topic" topic-x topic-y
; @view3d-measure view3d-gap "gap to the turn before (measured)"
to setup
  clear-all
  create-turtles 2 [ setxy 0 0 ]
  set turn-log []
  set gaps []
  set who-spoke []
  reset-ticks
end

to go
  let s turtle (ticks mod 2)
  ask s [
    let before (list xcor ycor)
    setxy random-xcor random-ycor
    set turn-log lput (list xcor ycor) turn-log
    set gaps lput (distancexy item 0 before item 1 before) gaps
    set who-spoke lput (word "S" who) who-spoke
  ]
  tick
end

to-report topic-x
  report ifelse-value empty? turn-log [ 0 ] [ mean map [ p -> item 0 p ] turn-log ]
end

to-report topic-y
  report ifelse-value empty? turn-log [ 0 ] [ mean map [ p -> item 1 p ] turn-log ]
end

to-report view3d-x
  report map [ p -> item 0 p ] turn-log
end

to-report view3d-y
  report map [ p -> item 1 p ] turn-log
end

to-report view3d-z
  report map [ p -> 0 ] turn-log
end

to-report view3d-group
  report who-spoke
end

to-report view3d-gap
  report gaps
end

to-report view3d-label
  report n-values length turn-log [ i -> (word (item i who-spoke) ", turn " (i + 1)) ]
end]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="0" height="100" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="true" width="100" tickCounterLabel="ticks" maxPycor="9" updateMode="1" maxPxcor="9" minPxcor="0"></view>
    <button x="10" y="10" height="40" disableUntilTicks="false" forever="false" kind="Observer" width="90">setup</button>
    <button x="105" y="10" height="40" disableUntilTicks="true" forever="true" kind="Observer" width="90">go</button>
  </widgets>
  <info></info>
</model>"#;

const PLACE: &str = "[landscape.place]\ncrs = \"A test grid\"\npatch_size_m = 1.0\nwidth = 10\nheight = 10\nmin_pxcor = 0\nmin_pycor = 0\nenvelope = [0.0, 10.0, 0.0, 10.0]\n";

fn small_model(dir: &Path) -> PathBuf {
    std::fs::write(dir.join("logos.toml"), PLACE).unwrap();
    let file = dir.join("Walkers.nlogox");
    std::fs::write(&file, MODEL).unwrap();
    file
}

fn mux_model(dir: &Path) -> PathBuf {
    std::fs::write(dir.join("logos.toml"), PLACE).unwrap();
    let file = dir.join("Mux.nlogox");
    std::fs::write(&file, MUX).unwrap();
    file
}

/// What a hover card reads: the breed of an agent, then the rows of its card, for a turtle and for
/// a link between two
/// turtles, as `app/src/viewhover.ts` asks them (`cardExpr`). Some rows draw random numbers; the
/// reads must change nothing.
fn hover_reads(
    sessions: &Sessions,
    id: u64,
    rows: &[logos_capabilities::view_hover::HoverRow],
    k: u32,
) {
    let who = (k * 7) % 20;
    let other = (who + 3) % 20;
    for (kind, agent) in [
        ("turtles", format!("turtle {who}")),
        ("links", format!("link {who} {other}")),
    ] {
        sessions
            .observe(id, &[format!("[ breed ] of {agent}")])
            .unwrap();
        let asks: Vec<String> = rows
            .iter()
            .filter(|r| r.agents == kind)
            .map(|r| match r.decimals {
                Some(d) => format!("[ precision ({}) {d} ] of {agent}", r.reporter),
                None => format!("[ {} ] of {agent}", r.reporter),
            })
            .collect();
        if !asks.is_empty() {
            sessions.observe(id, &asks).unwrap();
        }
    }
}

/// What the network view reads each time: the nodes' places and size, and the links' ends, breed, weight and (as words) the breed.
fn network_reads(sessions: &Sessions, id: u64) {
    use crate::view3d::agentcols::{ColumnAsk, ColumnKind};
    let ask = |t: &str, kind| ColumnAsk {
        text: t.into(),
        kind,
    };
    sessions
        .agent_columns(
            id,
            "turtles",
            &[],
            &[
                ask("xcor", ColumnKind::Num),
                ask("ycor", ColumnKind::Num),
                ask("given", ColumnKind::Num),
            ],
        )
        .unwrap();
    sessions
        .agent_columns(
            id,
            "links",
            &["gives".into(), "helps".into()],
            &[
                ask("pounds", ColumnKind::Num),
                ask("pounds", ColumnKind::Cat),
            ],
        )
        .unwrap();
    // The view's own read, nodes and links in one observe.
    let node_asks = [
        ask("xcor", ColumnKind::Num),
        ask("ycor", ColumnKind::Num),
        ask("given", ColumnKind::Num),
    ];
    let link_asks = [ask("pounds", ColumnKind::Num)];
    sessions
        .network_columns(
            id,
            "turtles",
            &node_asks,
            &["gives".into(), "helps".into()],
            &link_asks,
        )
        .unwrap();
}

/// The parts of `network_columns`' reply: the link breeds' names, the nodes' bytes, the links' bytes.
fn split_network_read(b: &[u8]) -> (Vec<String>, &[u8], &[u8]) {
    let nodes_len = u64::from_le_bytes(b[..8].try_into().unwrap()) as usize;
    let names_len = u64::from_le_bytes(b[8..16].try_into().unwrap()) as usize;
    let names: Vec<String> = serde_json::from_slice(&b[16..16 + names_len]).unwrap();
    let at = 16 + names_len;
    (names, &b[at..at + nodes_len], &b[at + nodes_len..])
}

/// A model whose link breeds are declared in an included file, not in its own code (as Alaska's 66 are): the read still names them,
/// in declaration order, and counts each link's breed by that order.
#[test]
fn link_breeds_declared_in_an_included_file_are_found() {
    use crate::view3d::agentcols::{ColumnAsk, ColumnKind};
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("layers.nls"),
        "directed-link-breed [ gifts gift ]\nundirected-link-breed [ bonds bond ]\nbonds-own [ weight ]\n",
    )
    .unwrap();
    let nlogox = include_str!("../../../../app/tests/fixtures/link-breeds-example-network.nlogox")
        .replace(
            "directed-link-breed [red-links red-link]\nundirected-link-breed [blue-links blue-link]\n",
            "",
        )
        .replace("blue-links-own [ weight ]", "")
        .replace("red-link", "gift")
        .replace("blue-link", "bond")
        .replace("; @view3d-network floors=breed", "__includes [ \"layers.nls\" ]\n; @view3d-network floors=breed");
    let file = dir.path().join("Included.nlogox");
    std::fs::write(&file, nlogox).unwrap();
    let (sessions, _) = native_sessions();
    let view = sessions.open(&file).expect("open");
    assert!(
        !view.code.contains("directed-link-breed"),
        "the breeds are not in the code section"
    );
    assert!(view.errors.is_empty(), "{:?}", view.errors);
    let id = view.id;
    sessions.command(id, "random-seed 42").unwrap();
    sessions.press_button(id, button(&view, false)).unwrap();
    let ask = |t: &str| ColumnAsk {
        text: t.into(),
        kind: ColumnKind::Num,
    };
    let bytes = sessions
        .network_columns(id, "turtles", &[ask("xcor")], &[], &[])
        .unwrap();
    let (names, _, links) = split_network_read(&bytes);
    assert_eq!(names, vec!["gifts".to_owned(), "bonds".to_owned()]);
    // Read every link, whatever the random picks gave: an undirected link to a turtle already linked makes no new link, so the
    // count varies. Five turtles each make one directed gift; one to five bonds.
    let n = u32::from_le_bytes(links[4..8].try_into().unwrap()) as usize;
    let desc_len = u32::from_le_bytes(links[..4].try_into().unwrap()) as usize;
    let at = 8 + desc_len + 2 * n * 8;
    let breed: Vec<u16> = (0..n)
        .map(|i| u16::from_le_bytes(links[at + 2 * i..at + 2 * i + 2].try_into().unwrap()))
        .collect();
    let (gifts, bonds) = (
        breed.iter().filter(|b| **b == 1).count(),
        breed.iter().filter(|b| **b == 2).count(),
    );
    assert_eq!(gifts, 5, "gifts");
    assert!((1..=5).contains(&bonds), "bonds: {bonds}");
    assert_eq!(gifts + bonds, n, "every link is a gift or a bond");
    sessions.close(id).unwrap();
    sessions.shutdown();
}

/// The one read the network view makes is the two single reads of the same moment, put one after the other.
#[test]
fn the_network_read_is_the_two_single_reads_of_one_moment() {
    use crate::view3d::agentcols::{ColumnAsk, ColumnKind};
    let dir = tempfile::tempdir().unwrap();
    let model = mux_model(dir.path());
    let (sessions, id, _) = live_run(&model, 42, 5);
    let ask = |t: &str| ColumnAsk {
        text: t.into(),
        kind: ColumnKind::Num,
    };
    let (n, l) = ([ask("xcor"), ask("given")], [ask("pounds")]);
    let breeds = ["gives".to_owned(), "helps".to_owned()];
    let both = sessions
        .network_columns(id, "turtles", &n, &breeds, &l)
        .unwrap();
    let nodes = sessions.agent_columns(id, "turtles", &[], &n).unwrap();
    let links = sessions.agent_columns(id, "links", &breeds, &l).unwrap();
    let (names, got_nodes, got_links) = split_network_read(&both);
    assert_eq!(names, vec!["gives".to_owned(), "helps".to_owned()]);
    assert_eq!(got_nodes, nodes.as_slice());
    assert_eq!(got_links, links.as_slice());
    assert!(
        sessions
            .network_columns(id, "links", &n, &breeds, &l)
            .is_err()
    );
}

/// NetLogo's Link Breeds Example with the network view's hint lines: after setup its read has 10 nodes, 5 undirected blue links and 5
/// directed red links, each link's breed told apart. `V3D_DUMP=<file>` also writes the reply's bytes, for looking at the real model in the
/// front end's harness page (app/dev/network-harness, `?real=`).
#[test]
fn link_breeds_example_gives_its_network_in_one_read() {
    use crate::view3d::agentcols::{ColumnAsk, ColumnKind};
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Link Breeds Example.nlogox");
    std::fs::write(
        &file,
        include_str!("../../../../app/tests/fixtures/link-breeds-example-network.nlogox"),
    )
    .unwrap();
    let (sessions, _) = native_sessions();
    let view = sessions.open(&file).expect("open");
    let id = view.id;
    assert!(view.code.starts_with("; @view3d-network floors=breed"));
    sessions.command(id, "random-seed 42").unwrap();
    sessions.press_button(id, button(&view, false)).unwrap();
    let ask = |t: &str| ColumnAsk {
        text: t.into(),
        kind: ColumnKind::Num,
    };
    let breeds = ["red-links".to_owned(), "blue-links".to_owned()];
    let bytes = sessions
        .network_columns(id, "turtles", &[ask("xcor"), ask("ycor")], &breeds, &[])
        .unwrap();
    let (names, nodes, links) = split_network_read(&bytes);
    assert_eq!(names, vec!["red-links".to_owned(), "blue-links".to_owned()]);
    let count = |b: &[u8]| u32::from_le_bytes(b[4..8].try_into().unwrap());
    assert_eq!((count(nodes), count(links)), (10, 10));
    let desc_len = u32::from_le_bytes(links[..4].try_into().unwrap()) as usize;
    let mut at = 8 + desc_len + 2 * 10 * 8;
    let breed: Vec<u16> = (0..10)
        .map(|i| u16::from_le_bytes(links[at + 2 * i..at + 2 * i + 2].try_into().unwrap()))
        .collect();
    at += 24; // ten u16, padded to a multiple of 8
    let directed = &links[at..at + 10];
    assert_eq!(breed.iter().filter(|b| **b == 1).count(), 5, "red");
    assert_eq!(breed.iter().filter(|b| **b == 2).count(), 5, "blue");
    for (b, d) in breed.iter().zip(directed) {
        assert_eq!(
            *d,
            u8::from(*b == 1),
            "red links are directed, blue are not"
        );
    }
    if let Ok(out) = std::env::var("V3D_DUMP") {
        std::fs::write(out, &bytes).unwrap();
    }
    sessions.close(id).unwrap();
    sessions.shutdown();
}

fn talk_model(dir: &Path) -> PathBuf {
    std::fs::write(dir.join("logos.toml"), PLACE).unwrap();
    let file = dir.join("Talk.nlogox");
    std::fs::write(&file, TALK).unwrap();
    file
}

/// What the conversation view reads each time: the lists of the places, the speakers, the labels and the gaps, and the topic's two numbers.
fn points_reads(sessions: &Sessions, id: u64) {
    use crate::view3d::listcols::{ListAsk, ListKind};
    let ask = |t: &str, kind| ListAsk {
        text: t.into(),
        kind,
    };
    sessions
        .list_columns(
            id,
            &[
                ask("view3d-x", ListKind::Nums),
                ask("view3d-y", ListKind::Nums),
                ask("view3d-z", ListKind::Nums),
                ask("view3d-group", ListKind::Words),
                ask("view3d-label", ListKind::Words),
                ask("view3d-gap", ListKind::Nums),
                ask("topic-x", ListKind::One),
                ask("topic-y", ListKind::One),
            ],
        )
        .unwrap();
}

fn dust_bowl() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/dustbowl-real-place/Dust-Bowl-real-place-native.nlogox")
}

/// What the 3D tab reads of a model as it runs: the grids of its hints (and its height), the turtles, and the shown values, the haze
/// and the counts.
fn view_reads(model: &Path) -> (Vec<(String, String)>, Vec<String>) {
    let hints = parse_hints(&code_of(model).unwrap());
    let mut grids = logos_landscape_record::recorded_grids(&hints);
    if let Some(h) = &hints.height {
        grids.push(("height".into(), h.clone()));
    }
    let mut reporters: Vec<String> = hints.shows.clone();
    reporters.extend(hints.haze.clone());
    for (_, part, whole) in &hints.counts {
        reporters.push(part.clone());
        reporters.push(whole.clone());
    }
    (grids, reporters)
}

/// Every patch variable of a model (its own and `pcolor`), from its code and the files it includes.
fn patch_vars(model: &Path) -> Vec<String> {
    let code = code_of(model).unwrap();
    let mut sources = vec![code.clone()];
    let structure = logos_syntax::structure_of([code.as_str()]);
    for inc in &structure.includes {
        if let Ok(t) = std::fs::read_to_string(model.parent().unwrap().join(inc)) {
            sources.push(t);
        }
    }
    let all = logos_syntax::structure_of(sources.iter().map(String::as_str));
    let mut vars = all.patches_own.clone();
    vars.push("PCOLOR".into());
    vars
}

/// The state at the end of a run: every patch variable's numbers (exact), the turtles and the next random numbers as NetLogo prints
/// them (every digit of a number).
#[derive(Debug, PartialEq)]
struct End {
    ticks: Option<f64>,
    patches: Vec<(String, Vec<u64>)>,
    printed: String,
}

#[derive(Clone, Copy, Debug)]
enum Path3d {
    /// The go button, a forever run stopped after the steps (Pause when ticks >= N).
    Forever,
    /// The run strip's Step, the steps one by one.
    Steps,
}

fn run(model: &Path, seed: i64, steps: u32, how: Path3d, watched: bool) -> End {
    let (sessions, events) = native_sessions();
    let view = sessions.open(model).expect("open");
    assert!(view.compiled, "{:?}", view.errors);
    let id = view.id;
    let (grids, reporters) = view_reads(model);
    let network = code_of(model).unwrap().contains("@view3d-network");
    let points = code_of(model).unwrap().contains("@view3d-points");
    let hover = logos_capabilities::view_hover::parse(&code_of(model).unwrap()).rows;
    let hover_reads_made = std::cell::Cell::new(0_u32);
    let look = |sessions: &Sessions| {
        sessions
            .patch_grid(
                id,
                &grids.iter().map(|(_, e)| e.clone()).collect::<Vec<_>>(),
            )
            .unwrap();
        sessions.patch_grid_f64(id, &grids).unwrap();
        sessions.agent_state(id).unwrap();
        sessions.observe(id, &reporters).unwrap();
        if network {
            network_reads(sessions, id);
        }
        if points {
            points_reads(sessions, id);
        }
        if !hover.is_empty() {
            hover_reads(sessions, id, &hover, hover_reads_made.get());
            hover_reads_made.set(hover_reads_made.get() + 1);
        }
    };
    if watched {
        sessions.watch_ticks(id, true).unwrap();
    }
    sessions
        .command(id, &format!("random-seed {seed}"))
        .unwrap();
    sessions.press_button(id, button(&view, false)).unwrap();
    if watched {
        look(&sessions);
    }
    match how {
        Path3d::Forever => {
            sessions
                .set_pause_when(id, &format!("ticks >= {steps}"))
                .unwrap();
            sessions.press_button(id, button(&view, true)).unwrap();
            loop {
                let done = events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|(n, p)| n == "model-run" && p["running"] == false);
                if done {
                    break;
                }
                if watched {
                    // As the 3D tab does while a run goes: the grids, the turtles and the shown values, as often as they come.
                    let _ = sessions.patch_grid_f64(id, &grids);
                    let _ = sessions.agent_state(id);
                    let _ = sessions.observe(id, &reporters);
                    if network {
                        network_reads(&sessions, id);
                    }
                    if points {
                        points_reads(&sessions, id);
                    }
                    if !hover.is_empty() {
                        hover_reads(&sessions, id, &hover, hover_reads_made.get());
                        hover_reads_made.set(hover_reads_made.get() + 1);
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
        Path3d::Steps => {
            for _ in 0..steps {
                sessions.step(id).unwrap();
                if watched {
                    look(&sessions);
                }
            }
        }
    }
    let vars = patch_vars(model);
    let exprs: Vec<(String, String)> = vars.iter().map(|v| (v.clone(), v.clone())).collect();
    let mut patches: Vec<(String, Vec<u64>)> = sessions
        .patch_grid_f64(id, &exprs)
        .unwrap()
        .into_iter()
        .map(|(k, v)| (k, v.iter().map(|x| x.to_bits()).collect()))
        .collect();
    patches.sort();
    let (printed, ticks) = sessions
        .command_capture(
            id,
            "print map [ t -> [ (list who xcor ycor heading color size) ] of t ] sort turtles \
             print n-values 10 [ random 1000000000 ] print random-float 1",
        )
        .unwrap();
    sessions.close(id).unwrap();
    sessions.shutdown();
    End {
        ticks,
        patches,
        printed,
    }
}

/// The four ways of running a model `steps` steps from `seed` end the same, bit for bit: the 3D tab's reads change nothing, and a forever
/// run and steps one by one are the same `go`s.
fn same_four_ways(model: &Path, seed: i64, steps: u32) {
    let plain = run(model, seed, steps, Path3d::Steps, false);
    assert_eq!(plain.ticks, Some(f64::from(steps)));
    assert!(plain.printed.lines().count() >= 3, "{}", plain.printed);
    let watched = run(model, seed, steps, Path3d::Steps, true);
    assert_eq!(plain, watched, "step by step, with the 3D tab's reads");
    let forever = run(model, seed, steps, Path3d::Forever, false);
    assert_eq!(plain, forever, "as a forever run stopped at {steps}");
    let forever_watched = run(model, seed, steps, Path3d::Forever, true);
    assert_eq!(
        plain, forever_watched,
        "as a forever run, with the 3D tab's reads"
    );
    let other = run(model, seed + 1, steps, Path3d::Steps, false);
    assert_ne!(plain.printed, other.printed, "another seed is another run");
}

#[test]
fn the_3d_tabs_reads_do_not_change_a_runs_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let model = small_model(dir.path());
    same_four_ways(&model, 1234, 100);
}

/// The network view's reads (turtles and links, with a link variable that is sometimes the word "n/a") change nothing either.
#[test]
fn the_network_views_reads_do_not_change_a_runs_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let model = mux_model(dir.path());
    same_four_ways(&model, 42, 60);
}

/// The conversation view's reads (lists of places, words and gaps, and the topic's two numbers) change nothing either.
#[test]
fn the_conversation_views_reads_do_not_change_a_runs_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let model = talk_model(dir.path());
    same_four_ways(&model, 42, 60);
}

/// The hover cards' reads (the breed probe, then the rows, including one that draws random numbers and one that counts links) change nothing
/// either: same seed, same numbers, with or without cards (docs/view-hover.md).
#[test]
fn the_hover_cards_reads_do_not_change_a_runs_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let model = mux_model(dir.path());
    let text = std::fs::read_to_string(&model).unwrap().replace(
        "; @view3d-floor",
        "; @view-hover turtles given \"Given\" \"people\" decimals=1
; @view-hover turtles \"random 1000\" \"Dice\"
; @view-hover turtles \"count my-links\" \"Links\"
; @view-hover links \"random-float 1\" \"Luck\"
; @view-hover links pounds \"Pounds\"
; @view3d-floor",
    );
    std::fs::write(&model, text).unwrap();
    let doc = logos_capabilities::view_hover::parse(&code_of(&model).unwrap());
    assert_eq!(doc.rows.len(), 5, "{:?}", doc.leftover);
    same_four_ways(&model, 42, 60);
}

/// A card asks `precision (<reporter>) <n>` so the digits are the engine's; and a turtle that died between pointing and reading gives an
/// error for the breed probe (the card then says the agent is gone) rather than stale values.
#[test]
fn a_hover_card_reads_precision_the_engines_way_and_a_dead_turtle_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let model = mux_model(dir.path());
    let (sessions, _) = native_sessions();
    let view = sessions.open(&model).expect("open");
    let id = view.id;
    sessions.press_button(id, button(&view, false)).unwrap();
    let text = |reporter: &str| -> String {
        let r = sessions.observe(id, &[reporter.to_owned()]).unwrap();
        assert_eq!(r["values"][0]["ok"], true, "{reporter}: {r}");
        r["values"][0]["text"].as_str().unwrap().to_owned()
    };
    assert_eq!(text("precision 1.23456 2"), "1.23");
    assert_eq!(text("precision 12345 -2"), "12300");
    assert_eq!(text("[ precision (who) 0 ] of turtle 5"), "5");
    // NetLogo prints a breed as its agentset; the card takes the name out of that.
    assert_eq!(text("[ breed ] of turtle 5"), "(agentset, 20 turtles)");
    sessions.command(id, "ask turtle 5 [ die ]").unwrap();
    let r = sessions
        .observe(id, &["[ breed ] of turtle 5".to_owned()])
        .unwrap();
    assert_eq!(r["values"][0]["ok"], false, "{r}");
    sessions.close(id).unwrap();
    sessions.shutdown();
}

#[test]
fn the_3d_tabs_reads_do_not_change_the_dust_bowl_models_numbers() {
    if !dust_bowl().is_file() {
        eprintln!("skipped: the Dust Bowl example is not in this tree");
        return;
    }
    same_four_ways(&dust_bowl(), 1936, 24);
}

/// A recording with frames and one without, of the same plan: the same grids, the same counts and settings, and the frames' last step is
/// the end of the run.
#[test]
fn frames_do_not_change_a_recording() {
    let dir = tempfile::tempdir().unwrap();
    let model = small_model(dir.path());
    let with = dir.path().join("with");
    let without = dir.path().join("without");
    logos_landscape_record::record_frames(model.to_str().unwrap(), &with, 1, &[], false, true)
        .unwrap();
    logos_landscape_record::record(model.to_str().unwrap(), &without, 1, &[], false).unwrap();
    for g in ["grids/kind.asc", "grids/tint-0.asc"] {
        assert_eq!(
            std::fs::read(with.join(g)).unwrap(),
            std::fs::read(without.join(g)).unwrap(),
            "{g}"
        );
    }
    let read = |p: &Path| -> Json {
        serde_json::from_str(&std::fs::read_to_string(p.join("recording.json")).unwrap()).unwrap()
    };
    let (mut a, b) = (read(&with), read(&without));
    assert_eq!(
        a["frames"],
        serde_json::json!([
            "frames/steps.json",
            "frames/turtles.json",
            "frames/kind.txt",
            "frames/tint-0.txt"
        ])
    );
    assert!(b.get("frames").is_none());
    a.as_object_mut().unwrap().remove("frames");
    assert_eq!(a, b);
    let steps: Json =
        serde_json::from_str(&std::fs::read_to_string(with.join("frames/steps.json")).unwrap())
            .unwrap();
    let steps = steps.as_array().unwrap();
    assert_eq!(steps.len(), 31, "after setup and after each of 30 steps");
    assert_eq!(steps[0]["tick"], 0.0);
    assert_eq!(steps[30]["tick"], 30.0);
    assert_eq!(steps[30]["shows"]["mode"], "heavy");
    assert!(steps[30]["haze"].is_number());
    assert_eq!(steps[30]["counts"][0]["whole"], 12.0);
    let turtles: Json =
        serde_json::from_str(&std::fs::read_to_string(with.join("frames/turtles.json")).unwrap())
            .unwrap();
    let last = &turtles[30];
    assert_eq!(last.as_array().unwrap().len(), 12);
    assert_eq!(last[0][0], 0.0, "by who");
    assert_eq!(last[0][3], "default");
    let lines = std::fs::read_to_string(with.join("frames/kind.txt")).unwrap();
    assert_eq!(lines.lines().count(), 31);
    let asc = std::fs::read_to_string(with.join("grids/kind.asc")).unwrap();
    let cells: Vec<&str> = asc.lines().skip(6).flat_map(|l| l.split(' ')).collect();
    assert_eq!(
        lines.lines().last().unwrap().split(' ').collect::<Vec<_>>(),
        cells
    );
}

/// Opens the small model, runs it `steps` steps from `seed`, and returns the sessions and the model's id.
fn live_run(model: &Path, seed: i64, steps: u32) -> (Arc<Sessions>, u64, ModelView) {
    let (sessions, _) = native_sessions();
    let view = sessions.open(model).expect("open");
    let id = view.id;
    sessions
        .command(id, &format!("random-seed {seed}"))
        .unwrap();
    sessions.press_button(id, button(&view, false)).unwrap();
    for _ in 0..steps {
        sessions.step(id).unwrap();
    }
    (sessions, id, view)
}

fn files_under(dir: &Path) -> Vec<String> {
    fn go(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                go(base, &p, out);
            } else {
                out.push(
                    p.strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    let mut out = Vec::new();
    go(dir, dir, &mut out);
    out
}

fn without_created(text: &str) -> String {
    text.lines()
        .filter(|l| !l.starts_with("created = "))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_kept_run_is_the_live_run_made_again() {
    let dir = tempfile::tempdir().unwrap();
    let model = small_model(dir.path());
    let (sessions, id, _) = live_run(&model, 99, 12);
    // No seed, no keeping.
    let err = super::keep_run(&sessions, id, "Dry", None).unwrap_err();
    assert_eq!(
        err.message,
        "This run's seed is not known: press setup again, then run it."
    );
    let kept = super::keep_run(&sessions, id, "Dry year, take 2", Some(99)).unwrap();
    assert_eq!(kept.folder, "runs/dry-year-take-2");
    assert_eq!(kept.name, "Dry year, take 2");
    let folder = dir.path().join("runs/dry-year-take-2");
    let toml =
        lib::RunToml::parse(&std::fs::read_to_string(folder.join("run.toml")).unwrap()).unwrap();
    assert_eq!(toml.seed, 99);
    assert_eq!(toml.steps, 12);
    assert!(toml.verified);
    assert_eq!(toml.engine, "native");
    assert_eq!(toml.kept_by, "");
    assert_eq!(toml.model, "Walkers.nlogox");
    let settings: std::collections::BTreeMap<_, _> = toml.settings.iter().cloned().collect();
    assert_eq!(settings["speed"], SetValue::Number(1.5));
    assert_eq!(settings["windy?"], SetValue::Flag(true));
    assert_eq!(settings["mode"], SetValue::Text("heavy".into()));
    assert_eq!(settings["note"], SetValue::Text("a \"quoted\" note".into()));
    // Byte for byte what a fresh recording of the same settings and seed writes.
    let fresh = dir.path().join("fresh");
    let code = code_of(&model).unwrap();
    let place = logos_geo::place::open::Descriptor::read(dir.path())
        .unwrap()
        .place;
    write_recording(
        &model,
        &place,
        &parse_hints(&code),
        &fresh,
        &RunPlan {
            label: "Dry year, take 2".into(),
            steps: 12,
            seed: Some(99),
            sets: toml.settings.clone(),
            settings: toml.settings.iter().map(|(k, _)| k.clone()).collect(),
            frames: true,
        },
    )
    .unwrap();
    let mut kept_files = files_under(&folder);
    kept_files.retain(|f| f != "run.toml");
    assert_eq!(kept_files, files_under(&fresh));
    for f in &kept_files {
        assert_eq!(
            std::fs::read(folder.join(f)).unwrap(),
            std::fs::read(fresh.join(f)).unwrap(),
            "{f}"
        );
    }
    // Kept again: the next free name, and the same run.toml but for when it was kept.
    let again = super::keep_run(&sessions, id, "Dry year, take 2", Some(99)).unwrap();
    assert_eq!(again.folder, "runs/dry-year-take-2-2");
    let a = std::fs::read_to_string(folder.join("run.toml")).unwrap();
    let b = std::fs::read_to_string(dir.path().join("runs/dry-year-take-2-2/run.toml")).unwrap();
    assert_eq!(without_created(&a), without_created(&b));
    // Reopened, it reads back with its frames, and is not stale.
    let data = super::read(&sessions, id, "runs/dry-year-take-2").unwrap();
    assert!(!data.stale);
    let frames = data.frames.unwrap();
    assert_eq!(frames.ticks.len(), 13);
    assert_eq!(frames.ticks[12], Some(12.0));
    assert_eq!(frames.grids["kind"].len(), 13);
    assert_eq!(frames.grids["kind"][12], data.grids["kind"]);
    assert_eq!(data.run.unwrap()["seed"], 99);
    sessions.shutdown();
}

#[test]
fn a_run_that_does_not_end_the_same_is_not_kept() {
    let dir = tempfile::tempdir().unwrap();
    let model = small_model(dir.path());
    // A setting changed during the run (the slider's variable, as the model's code or the Command Center can): made again with its new
    // value, the run ends differently.
    let (sessions, id, _) = live_run(&model, 5, 10);
    sessions.command(id, "set speed 4").unwrap();
    let err = super::keep_run(&sessions, id, "Moved", Some(5)).unwrap_err();
    assert!(err.message.contains("ends differently"), "{}", err.message);
    // Another button pressed during the run.
    sessions.command(id, "set speed 1.5").unwrap();
    sessions.command(id, "ask patches [ set kind 2 ]").unwrap();
    let err = super::keep_run(&sessions, id, "Pressed", Some(5)).unwrap_err();
    assert!(err.message.contains("ends differently"), "{}", err.message);
    // Nothing is left behind, not even the folder it was made in.
    let left: Vec<String> = std::fs::read_dir(dir.path().join("runs"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(left.is_empty(), "{left:?}");
    // An unsaved change: refused before anything is made.
    let code = sessions.get(id).unwrap().code();
    sessions.set_code(id, &format!("{code}\n; a note")).unwrap();
    let err = super::keep_run(&sessions, id, "Unsaved", Some(5)).unwrap_err();
    assert!(
        err.message.starts_with("Save the model first"),
        "{}",
        err.message
    );
    sessions.shutdown();
}

#[test]
fn a_moved_slider_does_not_stop_a_run_from_being_kept() {
    // Moving a slider (or flipping a switch) marks the model unsaved, but the code is the saved file's: the run is made again with the
    // settings it has, so it is kept. Only unsaved code stops it (a_run_that_does_not_end_the_same_is_not_kept).
    let dir = tempfile::tempdir().unwrap();
    let model = small_model(dir.path());
    let (sessions, _) = native_sessions();
    let view = sessions.open(&model).expect("open");
    let id = view.id;
    let slider = view
        .widgets
        .iter()
        .position(|w| matches!(&w.data, WidgetData::Slider { variable, .. } if variable == "speed"))
        .expect("the speed slider");
    sessions
        .set_value(id, slider, &logos_nlogox::widgets::WidgetValue::Number(3.0))
        .unwrap();
    assert!(
        sessions.get(id).unwrap().is_dirty(),
        "a moved slider marks the model unsaved"
    );
    sessions.command(id, "random-seed 21").unwrap();
    sessions.press_button(id, button(&view, false)).unwrap();
    for _ in 0..8 {
        sessions.step(id).unwrap();
    }
    let kept = super::keep_run(&sessions, id, "Faster walkers", Some(21)).unwrap();
    let toml = lib::RunToml::parse(
        &std::fs::read_to_string(dir.path().join(&kept.folder).join("run.toml")).unwrap(),
    )
    .unwrap();
    assert!(toml.verified);
    let settings: std::collections::BTreeMap<_, _> = toml.settings.iter().cloned().collect();
    assert_eq!(settings["speed"], SetValue::Number(3.0));
    sessions.shutdown();
}

#[test]
fn the_library_lists_renames_deletes_and_remakes_runs() {
    let dir = tempfile::tempdir().unwrap();
    let model = small_model(dir.path());
    logos_landscape_record::record_frames(
        model.to_str().unwrap(),
        &dir.path().join("reference/test"),
        1,
        &[],
        false,
        true,
    )
    .unwrap();
    let (sessions, id, _) = live_run(&model, 3, 6);
    let first = super::keep_run(&sessions, id, "First", Some(3)).unwrap();
    let second = super::keep_run(&sessions, id, "Second", Some(3)).unwrap();
    // The first was kept a day earlier.
    let toml_path = dir.path().join(&first.folder).join("run.toml");
    let text = std::fs::read_to_string(&toml_path).unwrap();
    let mut t = lib::RunToml::parse(&text).unwrap();
    t.created = "2026-11-12T09:00:00Z".into();
    std::fs::write(&toml_path, t.to_text()).unwrap();
    let list = super::list(&sessions, id).unwrap();
    let folders: Vec<&str> = list.iter().map(|e| e.folder.as_str()).collect();
    assert_eq!(folders, ["reference/test", "runs/second", "runs/first"]);
    assert_eq!(list[0].kind, "reference");
    assert_eq!(list[0].name, "A test run");
    assert_eq!(list[0].created, None);
    assert_eq!(list[0].seed, Some(7));
    assert_eq!(list[0].steps, 30);
    assert!(list[0].has_frames && !list[0].has_picture && !list[0].stale);
    assert_eq!(list[1].kind, "kept");
    assert_eq!(list[1].settings["mode"], "heavy");
    assert_eq!(list[1].settings["windy?"], true);
    assert_eq!(list[1].steps, 6);
    assert!(list.iter().all(|e| !e.older_stamp && !e.stale), "{list:?}");
    // A run kept with an older stamp (no `stamp` in its run.toml) is neither stale nor current.
    let second_toml = dir.path().join(&second.folder).join("run.toml");
    let text = std::fs::read_to_string(&second_toml).unwrap();
    assert!(text.contains("\nstamp = 2\n"), "{text}");
    std::fs::write(&second_toml, text.replace("\nstamp = 2\n", "\n")).unwrap();
    let list = super::list(&sessions, id).unwrap();
    assert!(list[1].older_stamp && !list[1].stale, "{:?}", list[1]);
    let data = super::read(&sessions, id, &second.folder).unwrap();
    assert!(data.older_stamp && !data.stale);
    assert_eq!(data.recording["stamp"], 2);
    // A picture: a PNG of at most 2 MB.
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    png.extend_from_slice(b"rest of the picture");
    assert!(super::set_picture(&sessions, id, &second.folder, b"GIF89a").is_err());
    assert!(
        super::set_picture(&sessions, id, &second.folder, &vec![0x89; 3 * 1024 * 1024]).is_err()
    );
    super::set_picture(&sessions, id, &second.folder, &png).unwrap();
    let url = super::picture(&sessions, id, &second.folder)
        .unwrap()
        .unwrap();
    assert!(url.starts_with("data:image/png;base64,iVBORw0KGg"), "{url}");
    assert_eq!(super::picture(&sessions, id, &first.folder).unwrap(), None);
    // Renamed: the folder, run.toml's name and recording.json's label.
    let renamed = super::rename(&sessions, id, &second.folder, "Wet year").unwrap();
    assert_eq!(renamed, "runs/wet-year");
    assert!(!dir.path().join("runs/second").exists());
    let data = super::read(&sessions, id, &renamed).unwrap();
    assert_eq!(data.recording["label"], "Wet year");
    assert_eq!(data.run.as_ref().unwrap()["name"], "Wet year");
    assert!(dir.path().join("runs/wet-year/picture.png").is_file());
    // The same name keeps the folder.
    assert_eq!(
        super::rename(&sessions, id, &renamed, "Wet Year").unwrap(),
        "runs/wet-year"
    );
    // Delete: only that folder, nothing else, and only a kept run.
    std::fs::write(dir.path().join("runs/notes.txt"), "mine").unwrap();
    for bad in [
        "reference/test",
        "runs",
        "runs/",
        "runs/../reference/test",
        "runs/missing",
        "../runs/first",
        "/tmp",
        "runs\\first",
        "C:/runs/first",
        "runs/first/grids",
    ] {
        assert!(super::delete(&sessions, id, bad).is_err(), "{bad}");
    }
    super::delete(&sessions, id, "runs/wet-year").unwrap();
    assert!(!dir.path().join("runs/wet-year").exists());
    assert!(dir.path().join("runs/first/run.toml").is_file());
    assert!(dir.path().join("runs/notes.txt").is_file());
    assert!(dir.path().join("reference/test/recording.json").is_file());
    assert!(model.is_file());
    // Reading only reference/... and runs/...
    assert!(super::read(&sessions, id, "../x").is_err());
    assert!(super::read(&sessions, id, "grids").is_err());
    // A change to what the model computes makes every run stale; a kept one can be made again.
    let text = std::fs::read_to_string(&model).unwrap();
    std::fs::write(
        &model,
        text.replace("set gauge random 100", "set gauge random 99"),
    )
    .unwrap();
    let list = super::list(&sessions, id).unwrap();
    assert!(list.iter().all(|e| e.stale), "{list:?}");
    sessions.close(id).unwrap();
    let view = sessions.open(&model).unwrap();
    let said = super::remake(&sessions, view.id, &first.folder).unwrap();
    assert!(said.contains("First"), "{said}");
    let list = super::list(&sessions, view.id).unwrap();
    let remade = list.iter().find(|e| e.folder == first.folder).unwrap();
    assert!(!remade.stale);
    let t = lib::RunToml::parse(&std::fs::read_to_string(&toml_path).unwrap()).unwrap();
    assert!(!t.verified && t.remade.is_some());
    assert!(list[0].stale, "the reference is made with its own button");
    sessions.shutdown();
}

/// A folder under runs/ that is a link to somewhere else is not a run to delete.
#[cfg(unix)]
#[test]
fn a_link_in_runs_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let model = small_model(dir.path());
    std::fs::write(outside.path().join("run.toml"), "name = \"x\"").unwrap();
    std::fs::create_dir_all(dir.path().join("runs")).unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("runs/evil")).unwrap();
    assert!(lib::delete(&model, "runs/evil").is_err());
    assert!(outside.path().join("run.toml").is_file());
    assert!(lib::list(&model).unwrap().is_empty());
}

/// While the 3D tab's player follows a run, a model with no monitors hears its ticks as the run goes (`model-ticks`), not only at its end.
#[test]
fn a_model_with_no_monitors_streams_its_ticks_when_watched() {
    let dir = tempfile::tempdir().unwrap();
    let model = small_model(dir.path());
    let during = |watched: bool| -> usize {
        let (sessions, events) = native_sessions();
        let view = sessions.open(&model).unwrap();
        let id = view.id;
        sessions.watch_ticks(id, watched).unwrap();
        sessions.press_button(id, button(&view, false)).unwrap();
        // Slow enough that a run of 30 ticks takes longer than the monitors' interval many times over.
        sessions.set_speed(id, 25).unwrap();
        sessions.set_pause_when(id, "ticks >= 30").unwrap();
        sessions.press_button(id, button(&view, true)).unwrap();
        wait_for(&events, |n, p| n == "model-run" && p["running"] == false);
        let n = events
            .lock()
            .unwrap()
            .iter()
            .filter(|(n, p)| {
                n == "model-ticks" && p["ticks"].as_f64().is_some_and(|t| t > 0.0 && t < 30.0)
            })
            .count();
        sessions.shutdown();
        n
    };
    assert!(during(true) > 0, "ticks while the run goes");
    assert_eq!(during(false), 0, "unwatched, only the end's");
}
