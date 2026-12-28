//! Agentsets in compiled code give what the tree gives: `member?` of agentsets and strings,
//! whichever kind of set it is asked of and whatever it is asked about (every kind of agent,
//! dead ones, `nobody` and values that aren't agents); the names of breeds as values and in
//! `count`; and `breed` compared with a breed, by turtles and links with and without one, in
//! worlds where a breed has every turtle, some or none.

mod common;

use common::blank;
#[cfg(feature = "jit")]
use logos_engine_native::Model;

const CODE: &str = r#"globals [ warm some-dogs some-links words gone bond ]
breed [ dogs dog ]
breed [ cats cat ]
undirected-link-breed [ leashes leash ]
undirected-link-breed [ ropes rope ]
to setup
  clear-all
  create-dogs 9 [ setxy who (0 - who) ]
  crt 5
  ask dogs with [ who < 5 ] [ create-links-with other dogs with [ who < 3 ] ]
  set warm patches with [ pxcor > 3 ]
  set some-dogs dogs with [ who mod 2 = 0 ]
  set some-links links with [ [ who ] of end1 = 0 ]
  set words "cold"
  set gone dog 4
  ask gone [ die ]
  set bond one-of links
end
to-report asks [ x ]
  let r []
  carefully [ set r lput member? x warm r ] [ set r lput error-message r ]
  carefully [ set r lput member? x patches r ] [ set r lput error-message r ]
  carefully [ set r lput member? x some-dogs r ] [ set r lput error-message r ]
  carefully [ set r lput member? x dogs r ] [ set r lput error-message r ]
  carefully [ set r lput member? x turtles r ] [ set r lput error-message r ]
  carefully [ set r lput member? x links r ] [ set r lput error-message r ]
  carefully [ set r lput member? x some-links r ] [ set r lput error-message r ]
  carefully [ set r lput member? x (patch-set patch 0 0 patch 1 1) r ] [ set r lput error-message r ]
  carefully [ set r lput member? x words r ] [ set r lput error-message r ]
  carefully [ set r lput member? x (word words "er") r ] [ set r lput error-message r ]
  carefully [ set r lput member? x bond r ] [ set r lput error-message r ]
  report r
end
to-report patches-asked report [ member? self warm ] of patches end
to-report here-asked report [ (list who member? patch-here warm member? self some-dogs) ] of turtles end
"#;

/// Asked in the world `setup` makes, then with the turtles that have no breed gone, then with
/// every link replaced by leashes and one rope, then with no turtle left.
const OF_BREEDS: [&str; 31] = [
    "[ breed = dogs ] of turtles",
    "[ dogs != breed ] of turtles",
    "[ breed = cats ] of turtles",
    "[ breed = turtles ] of turtles",
    "[ breed != turtles ] of turtles",
    "[ breed = leashes ] of turtles",
    "[ breed = leashes ] of links",
    "[ breed != ropes ] of links",
    "[ breed = links ] of links",
    "[ breed = dogs ] of links",
    "[ [ breed ] of end1 = dogs ] of links",
    "(list turtles patches links dogs cats leashes ropes)",
    "(list count turtles count patches count links count dogs count cats count leashes)",
    "[ count dogs - count turtles + who ] of turtles",
    "count turtles with [ breed = dogs and count dogs > who ]",
    "(list (count dogs = count turtles) (count cats < 1) (dogs = turtles) (ropes = links))",
    "(word dogs count dogs) = (word dogs (count turtles with [ breed = dogs ]))",
    // Ties are drawn from, so the numbers drawn after show the same draws were made.
    "(list [ min-one-of other turtles [ distance myself ] ] of turtles random 1000)",
    "(list [ min-one-of turtles [ distance myself ] ] of turtles random 1000)",
    "(list [ max-one-of other dogs [ distance myself ] ] of turtles random 1000)",
    "(list [ min-one-of cats [ distance myself ] ] of patches random 1000)",
    "(list [ min-one-of other patches [ distance myself ] ] of patches random 1000)",
    "(list [ max-one-of patches [ distance myself ] ] of turtles random 1000)",
    "(list [ min-one-of some-dogs [ distance myself ] ] of turtles random 1000)",
    "(list [ min-one-of other some-dogs [ distance myself ] ] of turtles random 1000)",
    "(list [ min-one-of other warm [ distance myself ] ] of patches random 1000)",
    "min-one-of turtles [ distance gone ]",
    "min-one-of patches [ distance bond ]",
    "(list min-one-of patches [ distance (patch 5 5) ] random 1000)",
    "[ min-one-of turtles [ distance myself ] ] of links",
    "min-one-of turtles [ distance myself ]",
];

#[cfg(feature = "jit")]
const VALUES: [&str; 12] = [
    "patch 0 0",
    "patch 5 5",
    "turtle 0",
    "turtle 1",
    "turtle 12",
    "gone",
    "bond",
    "nobody",
    "\"col\"",
    "\"colder\"",
    "7",
    "[ 1 2 ]",
];

/// The model, with each question of [`OF_BREEDS`] in a procedure of its own, which compiles.
fn code() -> String {
    let asks = OF_BREEDS.iter().enumerate();
    let asks = asks.map(|(i, ask)| format!("to-report of-breeds-{i} report {ask} end\n"));
    CODE.to_owned() + &asks.collect::<String>()
}

#[cfg(feature = "jit")]
fn answers(m: &mut Model) -> Vec<String> {
    m.run("random-seed 5 setup").unwrap();
    let asks = VALUES.iter().map(|v| format!("asks {v}"));
    let mut found = Vec::new();
    for change in [
        "",
        "ask turtles with [ breed = turtles ] [ die ]",
        "ask links [ die ] ask dogs with [ who > 6 ] [ create-leashes-with dogs with [ who < 2 ] ] ask dog 0 [ create-rope-with dog 1 ]",
        "ask turtles [ set breed cats ]",
        "ask turtles [ die ]",
    ] {
        m.run(change).unwrap();
        for (i, ask) in OF_BREEDS.iter().enumerate() {
            found.push(match m.report(&format!("of-breeds-{i}")) {
                Ok(v) => format!("{change} {ask}: {v:?}"),
                Err(e) => format!("{change} {ask}: error {e}"),
            });
        }
    }
    m.run("random-seed 5 setup").unwrap();
    let members = asks
        .chain(["here-asked".to_owned(), "patches-asked".to_owned()])
        .map(|ask| match m.report(&ask) {
            Ok(v) => format!("{ask}: {v:?}"),
            Err(e) => format!("{ask}: error {e}"),
        });
    found.extend(members);
    found
}

#[cfg(feature = "jit")]
#[test]
fn compiled_code_reads_sets_as_the_tree_does() {
    use logos_engine_native::closure::{jit_available, jit_wait_idle};
    if jit_available().is_err() {
        return;
    }
    let mut tree = blank(&code());
    tree.set_jit(false).unwrap();
    let mut m = blank(&code());
    m.set_jit(true).unwrap();
    let expected = answers(&mut tree);
    for round in 0..40 {
        assert_eq!(answers(&mut m), expected, "round {round}");
        jit_wait_idle();
    }
}

#[test]
fn sets_and_strings_hold_what_they_hold() {
    let mut m = blank(&code());
    m.run("random-seed 5 setup").unwrap();
    for (ask, answer) in [
        ("member? patch 5 5 warm", "true"),
        ("member? patch 0 0 warm", "false"),
        ("member? turtle 0 warm", "false"),
        ("member? turtle 2 some-dogs", "true"),
        ("member? turtle 1 some-dogs", "false"),
        ("member? turtle 12 dogs", "false"),
        ("member? bond links", "true"),
        ("member? \"old\" words", "true"),
        ("member? \"hot\" words", "false"),
    ] {
        let got = m.report(&format!("(word ({ask}))")).unwrap();
        assert!(format!("{got:?}").contains(answer), "{ask}: {got:?}");
    }
    // A turtle that has died can't be looked for in an agentset (NetLogo 7.0.4, measured).
    let e = m.report("member? gone turtles").unwrap_err();
    assert!(e.to_string().contains("That dog is dead."), "{e}");
}
