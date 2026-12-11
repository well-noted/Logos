//! A turtle's links are in the order NetLogo 7.0.4 keeps them (`src/prims/links.rs`): the
//! order they were made at the turtle, a link that dies leaving it and one whose breed changes
//! going to its end; the neighbor agentsets with one entry per link, except the forms with no
//! breed over links that have breeds, which give each turtle once.
//!
//! `tests/data/link_order/u.nls` (links with no breed) and `b.nls` (two undirected and two
//! directed breeds) are the probe models' code. Each scenario's `p-` reporter lists what it
//! reads: the internal order of `my-links`, `link-neighbors` and the rest through `one-of`
//! under chosen seeds, the orders `ask` and `of` visit them in, which link `link-with` picks
//! and whether it draws, and the order of `links` and breed agentsets.
//! `tests/data/link_order/netlogo.json` is what NetLogo 7.0.4 reported for each.
//!
//! The CAP theorem teaching model parted from NetLogo after its network healed because
//! `one-of netlink-neighbors` picked from the old order (sorted by `end1`, `end2`):
//! [`cap_repro_one_of_netlink_neighbors`] is its minimal repro.

mod common;

use common::{blank, with_big_stack};
use logos_engine_native::Value;

fn data(name: &str) -> String {
    std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/link_order")
            .join(name),
    )
    .unwrap()
}

fn report_string(m: &mut logos_engine_native::Model, reporter: &str) -> String {
    match m.report(&format!("(word {reporter})")) {
        Ok(Value::String(s)) => s.to_string(),
        other => panic!("{reporter}: {other:?}"),
    }
}

/// Runs every scenario of one probe model and compares its report with NetLogo's.
fn scenarios_match(model: &'static str, count: usize) {
    with_big_stack(move || {
        let file: serde_json::Value = serde_json::from_str(&data("netlogo.json")).unwrap();
        assert!(
            file["provenance"]
                .as_str()
                .unwrap()
                .contains("Recorded from NetLogo 7.0.4")
        );
        let cases = file["models"][model].as_object().unwrap();
        assert_eq!(cases.len(), count);
        let code = data(&format!("{model}.nls"));
        let mut differ = Vec::new();
        for (scenario, want) in cases {
            let mut m = blank(&code);
            m.run(&format!("{model}-{scenario}"))
                .unwrap_or_else(|e| panic!("{scenario}: {e}"));
            let got = report_string(&mut m, &format!("p-{scenario}"));
            if got != want.as_str().unwrap() {
                differ.push(format!(
                    "{scenario}:\n  NetLogo {}\n  native  {got}",
                    want.as_str().unwrap()
                ));
            }
        }
        assert!(differ.is_empty(), "{}", differ.join("\n"));
    });
}

#[test]
fn links_with_no_breed_are_in_netlogos_order() {
    scenarios_match("u", 11);
}

#[test]
fn links_of_breeds_are_in_netlogos_order() {
    scenarios_match("b", 7);
}

/// Neighbors have one entry per link followed: a directed link each way gives the turtle twice,
/// for links with no breed and for a breed's own form, and `ask` visits it twice (NetLogo
/// 7.0.4, the probes' `both-ways` scenarios).
#[test]
fn neighbors_along_links_both_ways_come_twice() {
    with_big_stack(|| {
        let mut m = blank(
            "to setup
  clear-all
  create-turtles 4
  ask turtle 0 [ create-link-to turtle 1 ]
  ask turtle 2 [ create-link-to turtle 0 ]
  ask turtle 1 [ create-link-to turtle 0 ]
  ask turtle 0 [ create-link-to turtle 3 ]
  ask turtle 0 [ create-link-to turtle 2 ]
end",
        );
        m.run("setup").unwrap();
        let mut r = |s: &str| report_string(&mut m, s);
        assert_eq!(r("[ count link-neighbors ] of turtle 0"), "5");
        assert_eq!(
            r("map [ t -> [ who ] of t ] sort [ link-neighbors ] of turtle 0"),
            "[1 1 2 2 3]"
        );
        assert_eq!(r("[ count link-neighbors ] of turtle 1"), "2");
        assert_eq!(r("[ length [ who ] of link-neighbors ] of turtle 0"), "5");

        let mut m = blank(
            "directed-link-breed [ flows flow ]
directed-link-breed [ calls call ]
to setup
  clear-all
  create-turtles 5
  ask turtle 0 [ create-flow-to turtle 1 ]
  ask turtle 1 [ create-flow-to turtle 0 ]
  ask turtle 0 [ create-call-to turtle 2 ]
  ask turtle 2 [ create-flow-to turtle 0 ]
  ask turtle 3 [ create-call-to turtle 0 ]
  ask turtle 0 [ create-call-to turtle 3 ]
end",
        );
        m.run("setup").unwrap();
        let mut r = |s: &str| report_string(&mut m, s);
        assert_eq!(r("[ count flow-neighbors ] of turtle 0"), "3");
        assert_eq!(r("[ count call-neighbors ] of turtle 0"), "3");
        assert_eq!(
            r("map [ t -> [ who ] of t ] sort [ call-neighbors ] of turtle 0"),
            "[2 3 3]"
        );
    });
}

/// The forms with no breed over links that have breeds give each turtle once, where it first
/// comes in `my-links` (NetLogo 7.0.4, the probes' `both-ways` and `mixed` scenarios).
#[test]
fn neighbors_across_breeds_come_once() {
    with_big_stack(|| {
        let mut m = blank(
            "undirected-link-breed [ roads road ]
directed-link-breed [ flows flow ]
directed-link-breed [ calls call ]
to setup
  clear-all
  create-turtles 5
  ask turtle 0 [ create-flow-to turtle 1 ]
  ask turtle 1 [ create-flow-to turtle 0 ]
  ask turtle 0 [ create-call-to turtle 2 ]
  ask turtle 2 [ create-flow-to turtle 0 ]
  ask turtle 3 [ create-call-to turtle 0 ]
  ask turtle 0 [ create-call-to turtle 3 ]
  ask turtle 4 [ create-road-with turtle 0 ]
  ask turtle 0 [ create-flow-to turtle 4 ]
end",
        );
        m.run("setup").unwrap();
        let mut r = |s: &str| report_string(&mut m, s);
        assert_eq!(r("[ count link-neighbors ] of turtle 0"), "4");
        assert_eq!(r("[ count out-link-neighbors ] of turtle 0"), "4");
        assert_eq!(r("[ count in-link-neighbors ] of turtle 0"), "4");
        assert_eq!(
            r("map [ t -> [ who ] of t ] sort [ link-neighbors ] of turtle 0"),
            "[1 2 3 4]"
        );
        // The flows alone keep both entries for turtle 1.
        assert_eq!(r("[ count flow-neighbors ] of turtle 0"), "4");
    });
}

/// The CAP model's repro (`one-of` from a turtle's two netlink-neighbors, seeds 1 to 8):
/// turtle 2 linked to turtle 0 first, so it is index 0.
#[test]
fn cap_repro_one_of_netlink_neighbors() {
    with_big_stack(|| {
        let mut m = blank(
            "undirected-link-breed [ netlinks netlink ]
to setup
  clear-all
  create-turtles 3
  ask turtle 2 [ create-netlink-with turtle 0 ]
  ask turtle 1 [ create-netlink-with turtle 0 ]
end
to-report draw [ s ] random-seed s report one-of [ 0 1 ] end
to-report netlink-pick [ s ] random-seed s report [ [ who ] of one-of netlink-neighbors ] of turtle 0 end
to-report link-pick [ s ] random-seed s report [ [ who ] of one-of link-neighbors ] of turtle 0 end",
        );
        m.run("setup").unwrap();
        let seeds = "[ 1 2 3 4 5 6 7 8 ]";
        // NetLogo 7.0.4 (recorded from NetLogo).
        assert_eq!(
            report_string(&mut m, &format!("map [ s -> draw s ] {seeds}")),
            "[0 0 1 1 0 1 0 1]"
        );
        assert_eq!(
            report_string(&mut m, &format!("map [ s -> netlink-pick s ] {seeds}")),
            "[2 2 1 1 2 1 2 1]"
        );
        assert_eq!(
            report_string(&mut m, &format!("map [ s -> link-pick s ] {seeds}")),
            "[2 2 1 1 2 1 2 1]"
        );
    });
}
