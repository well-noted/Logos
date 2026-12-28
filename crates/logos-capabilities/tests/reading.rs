//! What a session that may only read may ask (`logos_capabilities::reading`), against the
//! engines: reporters made at random from the names a model has, with a reporter of the
//! model's kept in variables. None that the rule allows may run the model's code.

use logos_bridge_client::protocol::{NlValue, WorkspaceId};
use logos_bridge_client::{Bridge, BridgeConfig, find_bridge_jar, find_netlogo_home};
use logos_capabilities::reading::{ModelNames, check};

/// `leave` counts its calls. `rule` holds an anonymous reporter that calls it, as a global and
/// as a turtle's variable.
const MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ ran total rule rules ]
breed [ wolves wolf ]
undirected-link-breed [ friends friend ]
turtles-own [ own-rule energy ]
to setup
  clear-all
  set total 3
  set rule [ -> leave ]
  set rules (list rule rule)
  create-wolves 3 [ set own-rule [ -> leave ] set energy who ]
  ask turtle 0 [ create-friend-with turtle 1 ]
  reset-ticks
end
to-report leave
  set ran ran + 1
  report 1
end]]></code>
  <widgets>
    <view x="10" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-2" height="200" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="true" width="200" tickCounterLabel="ticks" maxPycor="2" updateMode="1" maxPxcor="2" minPxcor="-2"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>"#;

/// A small generator, so that a failure can be made again.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }

    /// A reporter: `E` and `F` in a form are made in turn, `F` where one that is run goes.
    fn reporter(&mut self, depth: usize) -> String {
        const LEAVES: &[&str] = &[
            "1",
            "2",
            "total",
            "rule",
            "rules",
            "[ 1 2 ]",
            "turtles",
            "turtle 0",
            "energy",
            "own-rule",
            "leave",
            "first rules",
            "x",
            "self",
            "wolves",
            "friends",
        ];
        const FORMS: &[&str] = &[
            "map F E",
            "(map F E E)",
            "filter F E",
            "reduce F E",
            "sort-by F E",
            "n-values E F",
            "n-values 2 F",
            "n-values total F",
            "n-values (E) F",
            "[ E ] of turtle 0",
            "[ E ] of turtles",
            "[ x -> E ]",
            "[ -> E ]",
            "( E )",
            "list E E",
            "(list E E)",
            "first E",
            "item 0 E",
            "sort-on [ E ] turtles",
            "turtles with [ E = E ]",
            "max-one-of turtles [ E ]",
            "ifelse-value (E = E) [ E ] [ E ]",
            "E = E",
            "E + E",
            "word E E",
            "sentence E E",
            "runresult E",
            "(runresult E E)",
            "is-anonymous-reporter? E",
            "[ friend-neighbors ] of turtle 0",
        ];
        const RUN: &[&str] = &[
            "rule",
            "(rule)",
            "[ rule ]",
            "[ x -> x ]",
            "[ [x y] -> x ]",
            "[ x -> E ]",
            "[ E ]",
            "[ own-rule ] of turtle 0",
            "[ x -> rule ] of turtle 0",
            "first rules",
            "first",
            "+",
            "- rule",
            "- 1 rule",
            "= rule",
            "leave",
            "E",
        ];
        if depth == 0 {
            return self.pick(LEAVES).to_owned();
        }
        let form = self.pick(FORMS);
        let mut out = String::new();
        for c in form.chars() {
            match c {
                'E' => out.push_str(&self.reporter(depth - 1)),
                'F' => {
                    let f = self.pick(RUN);
                    for c in f.chars() {
                        match c {
                            'E' => out.push_str(&self.reporter(depth - 1)),
                            c => out.push(c),
                        }
                    }
                }
                c => out.push(c),
            }
        }
        out
    }
}

fn count(bridge: &Bridge, w: WorkspaceId) -> f64 {
    match &bridge.observe(w, &["ran"]).unwrap().values[0] {
        Ok(NlValue::Number(n)) => *n,
        other => panic!("ran is {other:?}"),
    }
}

fn no_allowed_reporter_runs_the_models_code(bridge: &Bridge, tries: usize) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("m.nlogox");
    std::fs::write(&path, MODEL).unwrap();
    let opened = bridge.open(&path).unwrap();
    let w = opened.workspace;
    bridge.command(w, "setup").unwrap();
    let names = ModelNames::of_program(&bridge.program(w).unwrap());
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    // How many were allowed and had a value, and how many that were refused ran the code.
    let (mut allowed, mut caught) = (0, 0);
    let mut before = count(bridge, w);
    for _ in 0..tries {
        let depth = 1 + random.below(3);
        let reporter = random.reporter(depth);
        let verdict = check(&reporter, &names);
        let had_value = bridge.observe(w, &[&reporter]).unwrap().values[0].is_ok();
        let after = count(bridge, w);
        match verdict {
            Ok(()) => {
                assert_eq!(
                    after, before,
                    "allowed, and ran the model's code: {reporter}"
                );
                allowed += usize::from(had_value);
            }
            Err(_) => caught += usize::from(after > before),
        }
        before = after;
    }
    println!("{tries} reporters: {allowed} allowed with a value, {caught} refused that ran code");
    assert!(
        allowed > tries / 100 && caught > tries / 100,
        "{allowed} {caught}"
    );
}

#[test]
fn no_allowed_reporter_runs_the_models_code_on_the_native_engine() {
    no_allowed_reporter_runs_the_models_code(&logos_native_bridge::start().unwrap(), 20_000);
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar (LOGOS_BRIDGE_JAR)"]
fn no_allowed_reporter_runs_the_models_code_on_netlogo() {
    let home = find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = find_bridge_jar().expect("the bridge jar");
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("NetLogo starts");
    no_allowed_reporter_runs_the_models_code(&bridge, 20_000);
}
