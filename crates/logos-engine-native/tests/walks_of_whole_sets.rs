//! `with`, `count ... with`, `any? ... with` and `one-of ... with` when the condition is
//! comparisons of the member's own variables joined by `and` and `or`: numbers, agents, strings,
//! shades of colors and `nobody`, against constants, locals, `self` and the asker's variables, in columns that hold
//! numbers alone and in mixed ones. What they give, which errors they raise and what they leave
//! of the random numbers is the same as the tree's.

#![cfg(feature = "jit")]

mod common;

use common::blank;
use logos_engine_native::Model;

const CODE: &str = r#"globals [ k w ]
breed [ dogs dog ]
breed [ cats cat ]
turtles-own [ partner energy kind ]
dogs-own [ bark voice ]
cats-own [ voice ]
patches-own [ depth name owner ]
to setup
  clear-all
  set w "west"
  create-dogs 14 [ setxy random-xcor random-ycor set bark who ]
  create-cats 9 [ setxy random-xcor random-ycor ]
  ask turtles [
    set energy who mod 5
    set partner ifelse-value who mod 3 = 0 [ nobody ] [ ifelse-value who mod 3 = 1 [ self ] [ turtle (who - 1) ] ]
    set kind ifelse-value who mod 2 = 0 [ "even" ] [ who ]
  ]
  ask dogs [ set voice item (who mod 4) (list "low" w (word "we" "st") who) ]
  ask cats [ set voice "low" ]
  ask patches [
    set depth pxcor * pycor
    set name ifelse-value pxcor < 0 [ "west" ] [ pxcor ]
    set owner ifelse-value pxcor = 3 [ one-of dogs ] [ nobody ]
  ]
  ask turtles with [ who = 4 or who = 9 ] [ die ]
  set k 3
end
"#;

const CONDITIONS: [&str; 55] = [
    "distance myself < 3",
    "distance turtle 7 >= k",
    "6 > distancexy 1 k",
    "distancexy k 0 <= 4 and energy > 1",
    "energy > 1 and distance myself != 0",
    "distance one-of [ partner ] of dogs < 2",
    "distance ([ partner ] of myself) < k",
    "distancexy 1e200 0 > 2",
    "distance myself > 100",
    "distancexy mouse-xcor mouse-ycor < 0.3",
    "distance patch 4 4 < energy",
    "distance nobody < 3",
    "partner = nobody",
    "partner != nobody",
    "partner = self",
    "self != partner",
    "partner = [ partner ] of myself",
    "partner != [ partner ] of myself and energy > 1",
    "energy = 2 and partner = nobody",
    "energy > 0 and energy < k",
    "kind = \"even\"",
    "kind = \"even\" and energy >= [ energy ] of myself",
    "kind = 5",
    "kind != 5 and color != red",
    "kind > 5",
    "energy > 2 and kind > 5",
    "bark = 3",
    "color = [ color ] of myself and xcor < 2",
    "partner = turtle 4",
    "energy = [ energy ] of nobody",
    "energy > 90 and energy = [ pxcor ] of myself",
    "breed = dogs and energy > 1",
    "pcolor = black and energy > 1",
    "energy = k and k = energy",
    "energy = [ 1 2 ]",
    "partner = one-of dogs",
    "energy > 1 or partner = nobody",
    "true",
    "shade-of? color red",
    "shade-of? [ color ] of myself color and energy > 0",
    "shade-of? color blue or shade-of? color red or shade-of? k color",
    "shade-of? kind red",
    "shade-of? energy k or kind = \"even\"",
    "energy > 0 and (energy = k or energy = [ energy ] of myself or partner = self)",
    "energy = 1 or energy = k + 1",
    "energy < 1 or kind > 5",
    "energy >= 0 or kind > 5",
    "distance myself < 3 or energy = 2",
    "shade-of? color w or energy = 2",
    "kind != \"even\"",
    "kind = \"\"",
    "\"west\" = voice",
    "voice != \"west\"",
    "voice = w",
    "voice = \"low\" and energy > 1",
];

const OF_PATCHES: [&str; 37] = [
    "distance myself < 3",
    "distancexy 4 k > 6 and pxcor < 0",
    "pycor = 1 and distance myself <= 4",
    "distance turtle 7 < k and depth > 2",
    "pxcor = 2",
    "pxcor = 2 and pycor > 0",
    "pycor <= k and pycor > k - 2 and pxcor != 0",
    "pxcor = 0.5",
    "pxcor > 40",
    "depth > 6 and pxcor < 5 and pycor < 9",
    "pycor = 1 and name = \"west\"",
    "pycor = 1 and name != 4",
    "name = 4",
    "pycor = 1 and name > 4",
    "name > 4 and pycor = 1",
    "owner = nobody and pxcor >= 2",
    "owner != nobody and pcolor = black",
    "owner = myself and pxcor = 3",
    "pxcor = [ pxcor ] of myself + 1 and pycor = [ pycor ] of myself",
    "pcolor = black",
    "pxcor = \"west\"",
    "pcolor = black and (pxcor = [ pxcor ] of myself or pxcor = [ pxcor ] of myself - 1)",
    "pxcor = [ pxcor ] of myself or pxcor = 3 or k > pxcor",
    "pycor = k or pycor = 0",
    "pycor = 1 or pxcor = 2",
    "(pycor = 1 or pxcor = 2) and (depth = 2 or owner != nobody or pxcor = k)",
    "pcolor = black or pxcor = 2",
    "shade-of? pcolor red or shade-of? pcolor blue or shade-of? pcolor green",
    "shade-of? depth red or shade-of? blue depth",
    "shade-of? depth k and pxcor > 0",
    "shade-of? depth k or depth = 12",
    "shade-of? name red",
    "pxcor > 3 and (shade-of? name red or pycor = 1)",
    "(name > 4 or pycor = 1) and pxcor > 5",
    "(pycor = 1 or name = 4) and pxcor < 5",
    "shade-of? pxcor k",
    "depth = 2 or depth = k or depth = 6",
];

fn code() -> String {
    let mut code = CODE.to_owned();
    let kinds = [("turtles", &CONDITIONS[..]), ("patches", &OF_PATCHES[..])];
    for (set, conditions) in kinds {
        for (i, c) in conditions.iter().enumerate() {
            let sets = if set == "turtles" {
                vec!["turtles", "dogs", "some"]
            } else {
                vec!["patches", "some"]
            };
            for (j, s) in sets.iter().enumerate() {
                let some = if *s == "some" {
                    format!("let some {set} with [ who-or-x mod 2 = 0 ]\n")
                } else {
                    String::new()
                };
                code += &format!(
                    "to-report asked-{set}-{i}-{j}\n{some}\
                     report (list count {s} with [ {c} ] any? {s} with [ {c} ] any? other {s} with [ {c} ] \
                     [ (word self) ] of ({s} with [ {c} ]) (word one-of ({s} with [ {c} ])) \
                     (word one-of {s} with [ {c} ]) sort other {s} with [ {c} ] random 1000)\nend\n"
                );
            }
        }
    }
    code + "to-report who-or-x report ifelse-value is-turtle? self [ who ] [ pxcor ] end\n"
}

fn answers(m: &mut Model) -> Vec<String> {
    m.run("random-seed 5 setup").unwrap();
    let mut found = Vec::new();
    for (set, count, sets) in [
        ("turtles", CONDITIONS.len(), 3),
        ("patches", OF_PATCHES.len(), 2),
    ] {
        for i in 0..count {
            for j in 0..sets {
                let ask = format!("(word [ asked-{set}-{i}-{j} ] of turtle 7)");
                found.push(match m.report(&ask) {
                    Ok(v) => format!("{ask}: {v:?}"),
                    Err(e) => format!("{ask}: error {e}"),
                });
            }
        }
    }
    found
}

#[test]
fn compiled_walks_give_what_the_tree_gives() {
    use logos_engine_native::closure::jit_available;
    if jit_available().is_err() {
        return;
    }
    let mut tree = blank(&code());
    tree.set_jit(false).unwrap();
    let expected = answers(&mut tree);
    assert!(expected.iter().filter(|a| a.contains("error")).count() > 5);
    let mut m = blank(&code());
    m.set_jit(true).unwrap();
    for round in 0..3 {
        for (got, want) in answers(&mut m).iter().zip(&expected) {
            assert_eq!(got, want, "round {round}");
        }
    }
}
