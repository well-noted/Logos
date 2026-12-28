//! Questions about the turtles on a patch (`turtles-here`, `turtles-on`, `turtles-at` and a
//! breed's, with and without `other`, as sets and under `count`, `any?` and `one-of`), and
//! `count`, `any?`, `one-of` and `other` of other sets and values, asked by turtles, patches,
//! links and the observer: compiled code gives what the tree gives, with the same errors and the
//! same draws.

#![cfg(feature = "jit")]

mod common;

use common::blank;
use logos_engine_native::Model;

const CODE: &str = r#"globals [ some-turtles some-patches seven answers ]
breed [ dogs dog ]
breed [ cats cat ]
undirected-link-breed [ ropes rope ]
turtles-own [ mark ]
to setup
  clear-all
  ask n-of 30 patches with [ abs pxcor < 5 and abs pycor < 5 ] [ sprout-dogs 1 + random 3 sprout-cats random 2 ]
  ask patch 1 1 [ sprout 4 [ fd 0.6 ] ]
  ask one-of dogs [ create-ropes-with n-of 5 cats ]
  set some-turtles n-of 9 turtles
  set some-patches patches with [ pxcor = 1 ]
  set seven 7
  set answers []
end
to note [ x ]
  set answers lput (word x) answers
end
"#;

const SETS: [&str; 22] = [
    "turtles-here",
    "dogs-here",
    "other turtles-here",
    "other cats-here",
    "turtles-on patch-ahead 1",
    "other turtles-on patch-here",
    "dogs-on neighbors",
    "other turtles-on neighbors4",
    "turtles-on some-turtles",
    "other cats-on some-patches",
    "turtles-at 1 0",
    "other dogs-at 0 0",
    "turtles-on nobody",
    "turtles-on seven",
    "other some-turtles",
    "other turtles",
    "some-patches",
    // With a patch's turtles once for each of the set's turtles on it.
    "cats-on dogs",
    "other dogs-on turtles",
    "dogs-on turtles-here",
    "dogs-on other turtles-here",
    "cats-on (turtles with [ mark = 0 ])",
];

fn code() -> String {
    let mut code = CODE.to_owned();
    for (i, set) in SETS.iter().enumerate() {
        code += &format!(
            "to ask-{i}\n\
             carefully [ note count {set} ] [ note error-message ]\n\
             carefully [ note any? {set} ] [ note error-message ]\n\
             carefully [ if not any? {set} [ note \"none\" ] ] [ note error-message ]\n\
             carefully [ if count {set} > 1 [ note \"many\" ] ] [ note error-message ]\n\
             carefully [ note one-of {set} ] [ note error-message ]\n\
             carefully [ note map [ a -> (word a) ] [ self ] of {set} ] [ note error-message ]\n\
             carefully [ note count (other {set}) ] [ note error-message ]\n\
             end\n"
        );
    }
    code += "to ask-values\n";
    let values = [
        "5",
        "nobody",
        "[ 1 2 3 ]",
        "[]",
        "\"dogs\"",
        "no-turtles",
        "links",
    ];
    for (i, value) in values.iter().enumerate() {
        code += &format!("let v{i} {value}\n");
        for asks in ["count", "any?", "one-of", "other"] {
            code += &format!("carefully [ note (word ({asks} v{i})) ] [ note error-message ]\n");
        }
    }
    code + "end\n"
}

fn answers(m: &mut Model) -> Vec<String> {
    let mut found = Vec::new();
    for i in 0..SETS.len() {
        for who in ["ask turtles", "ask some-patches", "ask links", "repeat 40"] {
            m.run("random-seed 3 setup").unwrap();
            // Not every kind of agent can ask everything.
            let ran = m.run(&format!("{who} [ ask-{i} ]"));
            let ran = ran.map_err(|e| e.to_string());
            let answers = m.report("(word answers random 1000)");
            found.push(format!("{who} {i} {ran:?} {answers:?}"));
        }
    }
    m.run("random-seed 3 setup ask turtles [ ask-values ]")
        .unwrap();
    found.push(format!("{:?}", m.report("(word answers random 1000)")));
    found
}

#[test]
fn compiled_code_finds_the_turtles_the_tree_finds() {
    use logos_engine_native::closure::{jit_available, jit_wait_idle};
    if jit_available().is_err() {
        return;
    }
    let mut tree = blank(&code());
    tree.set_jit(false).unwrap();
    let expected = answers(&mut tree);
    let mut m = blank(&code());
    m.set_jit(true).unwrap();
    for pass in 0..3 {
        for (got, want) in answers(&mut m).iter().zip(&expected) {
            assert_eq!(got, want, "pass {pass}");
        }
        jit_wait_idle();
    }
}

/// `sum [ v ] of neighbors` and `neighbors4` as a number anywhere: in a condition, in sums, set
/// and reported, for patches and turtles, while the variable holds only numbers and once a patch
/// has something else, in a world with edges and without.
#[test]
fn sums_of_the_patches_around() {
    let code = "patches-own [ v w ]
to setup
  clear-all
  ask patches [ set v random 9 - 0.5 ]
  create-turtles 60 [ setxy random-xcor random-ycor ]
end
to go
  ask patches [ set w sum [ v ] of neighbors ]
  ask patches [ if sum [ w ] of neighbors4 > 40 + v [ set v v - 1 ] ]
  ask turtles [
    set size 1 + (sum [ v ] of neighbors4) / 2
    ifelse around > size [ rt 30 ] [ fd sum [ pxcor ] of neighbors ]
  ]
end
to-report around
  report sum [ v ] of neighbors - sum [ pycor ] of neighbors4
end
to spoil ask patch 1 1 [ set v \"none\" ] end
to huge ask patches [ set v 1.7e308 ] end
to-report state
  report (word map [ p -> [ (list v w) ] of p ] sort patches map [ t -> [ (list xcor ycor size) ] of t ] sort turtles random 1000)
end";
    let mut answers = Vec::new();
    for jit in [false, true] {
        for wraps in [false, true] {
            for after in ["spoil", "huge"] {
                let interface = logos_engine_native::Interface {
                    globals: Vec::new(),
                    plots: Vec::new(),
                };
                let world =
                    logos_engine_native::Topology::new((-6, 8), (-5, 5), wraps, wraps).unwrap();
                let mut m = Model::new(common::language(), &[code], &interface, world, 0).unwrap();
                m.set_jit(jit).unwrap();
                m.run("random-seed 3 setup repeat 5 [ go ]").unwrap();
                let mut answer = format!("{:?}", m.report("state").unwrap());
                m.run(after).unwrap();
                answer += &m.run("go").unwrap_err().to_string();
                answer += &format!("{:?}", m.report("state").unwrap());
                answers.push(answer);
            }
        }
    }
    let (tree, compiled) = answers.split_at(4);
    assert_eq!(tree, compiled);
}

/// The turtles at the other ends of a turtle's links, looked at where they are: with and without
/// breeds of links, both ways, some linked twice, asked by turtles that have links, that have
/// none, that die in between, and by a patch, which has none to give.
#[test]
fn turtles_linked() {
    let model = |breeds: &str, make: &str, sets: &[&str]| {
        let mut code = format!(
            "globals [ answers ]
{breeds}
turtles-own [ mark ]
to setup
  clear-all
  set answers []
  create-turtles 45 [ setxy random-xcor random-ycor set mark random 3 ]
  {make}
end
to note [ x ] set answers lput (word x) answers end
to go
"
        );
        for set in sets {
            code += &format!(
                "ask turtles [
  carefully [ note count {set} ] [ note error-message ]
  carefully [ note any? {set} ] [ note error-message ]
  carefully [ note one-of {set} ] [ note error-message ]
  carefully [ note one-of other {set} ] [ note error-message ]
  carefully [ note [ who ] of (other {set}) ] [ note error-message ]
  carefully [ note any? {set} with [ mark > 1 ] ] [ note error-message ]
  carefully [ note count {set} with [ mark = [ mark ] of myself ] ] [ note error-message ]
  carefully [ note [ who ] of ({set} with [ distance myself < 9 ]) ] [ note error-message ]
  carefully [ note any? (other {set}) with [ mark = \"a\" or not mark ] ] [ note error-message ]
  if any? {set} and random 40 = 0 [ die note count {set} ]
]
"
            );
        }
        code += "end\n";
        code
    };
    let plain = model(
        "",
        "ask turtles [ create-links-with n-of random 5 other turtles ] ask turtle 7 [ create-links-with other turtles ] ask turtle 9 [ ask my-links [ die ] ]",
        &["link-neighbors", "in-link-neighbors", "out-link-neighbors"],
    );
    let bred = model(
        "directed-link-breed [ arrows arrow ] undirected-link-breed [ ropes rope ]",
        "ask turtles [ create-ropes-with n-of random 5 other turtles create-arrows-to n-of random 5 other turtles ]",
        &[
            "link-neighbors",
            "rope-neighbors",
            "in-arrow-neighbors",
            "out-arrow-neighbors",
            "out-link-neighbors",
        ],
    );
    for code in [plain, bred] {
        let answers: Vec<String> = [false, true]
            .map(|jit| {
                let mut m = blank(&code);
                m.set_jit(jit).unwrap();
                m.run("random-seed 11 setup repeat 4 [ go ]").unwrap();
                format!("{:?}", m.report("(word answers random 1000)").unwrap())
            })
            .into();
        assert!(answers[0].len() > 10_000);
        assert_eq!(answers[0], answers[1]);
    }
}

/// The turtles within a distance: of every size, across edges that wrap and that don't, asked by
/// turtles and patches, with few and with many turtles about, by breed, without the asker, with
/// conditions that columns answer and ones they can't, and with errors.
#[test]
fn turtles_within_a_distance() {
    let mut code = "globals [ answers r ]
breed [ cats cat ]
turtles-own [ mark ]
to setup
  clear-all
  set answers []
  create-turtles 60 [ setxy random-xcor random-ycor set mark random 3 ]
  create-cats 60 [ setxy random-float 4 random-float 4 set mark random 3 ]
  ask turtles with [ who mod 7 = 3 ] [ die ]
  ask turtle 1 [ setxy max-pxcor max-pycor ]
  ask turtle 2 [ setxy max-pxcor min-pycor ]
end
to note [ x ] set answers lput (word x) answers end
to go
"
    .to_owned();
    for agents in [
        "n-of 25 turtles",
        "n-of 9 patches with [ pxcor > 0 or pycor > 14 ]",
    ] {
        for set in [
            "turtles in-radius r",
            "cats in-radius r",
            "turtles in-radius (r / 2)",
        ] {
            code += &format!(
                "foreach [ 0 0.5 1 1.5 2 3.2 9 ] [ s -> set r s ask {agents} [
  note count {set}
  note any? {set}
  note one-of {set}
  note one-of other {set}
  note [ who ] of (other {set})
  note any? {set} with [ mark > 1 ]
  note count {set} with [ mark = r ]
  note [ who ] of ({set} with [ distance myself < r / 2 and mark != 1 ])
  note [ who ] of other ({set} with [ mark = 1 or xcor > 2 ])
  note any? (other {set}) with [ mark = 2 ]
  note min-one-of (other {set}) [ distance myself ]
  ask other {set} [ set mark (mark + 1) mod 3 ]
  carefully [ note count {set} with [ mark < \"a\" ] ] [ note error-message ]
  carefully [ note count {set} with [ mark ] ] [ note error-message ]
  if random 60 = 0 [ ask one-of turtles with [ who > 2 ] [ die ] note count {set} ]
] ]
"
            );
        }
    }
    code += "carefully [ note [ count turtles in-radius -1 ] of turtle 1 ] [ note error-message ]
end
";
    for wraps in ["true true", "true false", "false false"] {
        let answers: Vec<String> = [false, true]
            .map(|jit| {
                let mut m = blank(&code);
                m.set_jit(jit).unwrap();
                m.run(&format!(
                    "set-topology {wraps} random-seed 5 setup repeat 2 [ go ]"
                ))
                .unwrap();
                format!("{:?}", m.report("(word answers random 1000)").unwrap())
            })
            .into();
        assert!(answers[0].len() > 10_000);
        assert_eq!(answers[0], answers[1]);
    }
}

/// Whether there is a patch at an offset, asked by turtles and patches, in worlds that wrap and
/// that don't, with offsets that aren't numbers.
#[test]
fn a_patch_at_an_offset() {
    let code = "globals [ answers ]
turtles-own [ off ]
to setup
  clear-all
  set answers []
  create-turtles 30 [ setxy random-xcor random-ycor set off random-float 40 - 20 ]
  ask turtle 3 [ set off \"far\" ]
end
to note [ x ] set answers lput (word x) answers end
to go
  ask turtles [
    carefully [ ifelse patch-at off (off / 2) != nobody [ note \"there\" ] [ note \"past\" ] ] [ note error-message ]
    carefully [ if patch-at (off * 2) who = nobody [ note off ] ] [ note error-message ]
    carefully [ note (patch-at 0 off != nobody and off > 0) ] [ note error-message ]
  ]
  ask patches with [ pxcor = pycor ] [ if patch-at 3 -9 != nobody [ note pxcor ] ]
end
";
    for (x, y) in [(true, true), (true, false), (false, false)] {
        let answers = [false, true].map(|jit| {
            let mut m = blank(code);
            m.set_jit(jit).unwrap();
            m.run(&format!(
                "set-topology {x} {y} random-seed 4 setup repeat 40 [ go ]"
            ))
            .unwrap();
            format!("{:?}", m.report("(word answers random 1000)").unwrap())
        });
        assert_eq!(answers[0], answers[1], "{x} {y}");
    }
}

/// Headings towards agents, and means and sums over the turtles nearby, as flocks work them out:
/// from turtles and patches, to `myself`, to an agent in a variable, to the agent itself, to one
/// at the same place, to one that has died and to what isn't an agent; means of no turtles, of
/// numbers drawn, of links, of one agent and of what may not be a number.
#[test]
fn headings_and_means() {
    let code = "globals [ answers ]
turtles-own [ mates friend ]
links-own [ weight ]
to setup
  clear-all
  set answers []
  create-turtles 40 [ setxy random-xcor random-ycor set friend one-of turtles ]
  ask turtle 5 [ set friend turtle 6 ]
  ask turtle 6 [ setxy 3 3 ask turtle 5 [ setxy 3 3 ] ]
  ask turtle 7 [ set friend patch 2 2 ]
  ask turtle 8 [ set friend \"nobody\" ]
  ask turtle 9 [ die ]
  ask n-of 20 turtles [ create-links-with n-of 2 other turtles [ set weight random-float 3 ] ]
end
to note [ x ] set answers lput (word x) answers end
to go
  ask turtles [
    set mates other turtles in-radius (random 9)
    carefully [ note towards friend ] [ note error-message ]
    carefully [ note mean [ sin (towards myself + 180) ] of mates ] [ note error-message ]
    carefully [ note atan mean [ dx ] of mates mean [ cos (towards myself) + 0.1 ] of mates ] [ note error-message ]
    carefully [ note mean [ random-float 5 + xcor ] of mates ] [ note error-message ]
    carefully [ note mean [ weight * 2 ] of my-links ] [ note error-message ]
    carefully [ note mean [ weight * 2 ] of link-neighbors ] [ note error-message ]
    carefully [ note mean [ xcor * 2 ] of friend ] [ note error-message ]
    carefully [ note mean [ towards friend ] of mates ] [ note error-message ]
    carefully [ note sum [ towards patch 0 0 ] of patches in-radius 2 ] [ note error-message ]
    carefully [ note towards self ] [ note error-message ]
    carefully [ note towards turtle 9 ] [ note error-message ]
    carefully [ ask mates [ if towards myself > 200 [ rt 5 ] set heading towards friend ] ] [ note error-message ]
    if any? mates [ rt mean [ subtract-headings heading [ heading ] of myself ] of mates fd 0.3 ]
  ]
  ask n-of 20 patches [
    carefully [ note mean [ towards myself / 3 ] of turtles in-radius 3 ] [ note error-message ]
    carefully [ note towards one-of turtles ] [ note error-message ]
  ]
  if ticks < 0 [ stop ]
end
";
    let answers: Vec<String> = [false, true]
        .map(|jit| {
            let mut m = blank(code);
            m.set_jit(jit).unwrap();
            m.run("random-seed 8 setup reset-ticks repeat 6 [ go ]")
                .unwrap();
            format!("{:?}", m.report("(word answers random 1000)").unwrap())
        })
        .into();
    assert!(answers[0].len() > 10_000);
    assert_eq!(answers[0], answers[1]);
}

/// Which neighbors have turtles, or a breed's, on them: `with`, `any?` and `all?` of the
/// neighbors, from patches and turtles, at the edges too, with conditions that draw and that fail.
#[test]
fn neighbors_with_turtles() {
    let conditions = [
        "any? turtles-here",
        "not any? turtles-here",
        "any? dogs-here",
        "not any? cats-here",
        "any? other turtles-here",
        "random 3 > 0 and not any? dogs-here",
        "pxcor > 1",
        "item pxcor [ 1 ] = 1",
    ];
    let mut code = CODE.to_owned() + "to look\n";
    for around in ["neighbors", "neighbors4"] {
        for c in conditions {
            for ask in [
                format!("[ self ] of {around} with [ {c} ]"),
                format!("any? {around} with [ {c} ]"),
                format!("count {around} with [ {c} ]"),
                format!("all? {around} [ {c} ]"),
                format!("not all? {around} [ {c} ]"),
            ] {
                code += &format!("carefully [ note {ask} ] [ note error-message ]\n");
            }
        }
    }
    code += "end\nto go ask n-of 20 patches [ look ] ask turtles [ look ] ask patch min-pxcor max-pycor [ look ] end\n";
    let answers = [false, true].map(|jit| {
        let mut m = blank(&code);
        m.set_jit(jit).unwrap();
        m.run("random-seed 12 setup repeat 3 [ go ]").unwrap();
        format!("{:?}", m.report("(word answers random 1000)").unwrap())
    });
    assert!(answers[0].contains("true") && answers[0].contains("false"));
    assert_eq!(answers[0], answers[1]);
}
