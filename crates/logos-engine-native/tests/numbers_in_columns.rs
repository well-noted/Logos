//! Conditions and statistics that read a whole column of numbers (`columns.rs`, `closure/`): every
//! answer, or the error's text, and the random number drawn after it are the ones the tree gives,
//! whether the column holds only numbers or something else too.

mod common;

use common::blank;

const EXPRESSIONS: &[&str] = &[
    // One comparison with a number, written in the code or worked out.
    "sort patches with [ heat != 3 ]",
    "sort patches with [ heat = limit ]",
    "count patches with [ heat >= limit ]",
    "any? patches with [ heat > 1000 ]",
    "sort patches with [ mixed != 3 ]",
    "count patches with [ mixed = limit ]",
    "count patches with [ mixed > limit ]",
    "[ count other patches with [ heat = [ heat ] of myself ] ] of patch 1 1",
    "[ count other patches with [ heat < 4 ] ] of patch 1 1",
    "sort turtles with [ size > 1 ]",
    "sort turtles with [ size = limit ]",
    "sort turtles with [ color = limit ]",
    "[ count other turtles with [ size = [ size ] of myself ] ] of max-one-of turtles [ who ]",
    "[ any? other turtles with [ xcor = [ xcor ] of myself ] ] of max-one-of turtles [ who ]",
    "count (turtle-set turtles with [ size < 2 ]) with [ size = limit ]",
    // A breed's own variable, of the breed and of all turtles.
    "count dogs with [ energy = limit ]",
    "sort dogs with [ energy != limit ]",
    "any? dogs with [ energy > 7 ]",
    "[ sort other dogs with [ energy <= limit ] ] of max-one-of dogs [ who ]",
    "count rare with [ energy = limit ]",
    "sort rare with [ energy < limit ]",
    "count cats with [ lives = limit ]",
    "sort cats with [ lives != limit ]",
    "count cats with [ lives > limit ]",
    "count turtles with [ energy = limit ]",
    "count dogs with [ energy = \"full\" ]",
    "sort dogs with [ energy != \"full\" ]",
    // Statistics of a variable.
    "variance [ heat ] of patches",
    "standard-deviation [ heat / 3 ] of patches",
    "standard-deviation [ warmth ] of patches",
    "median [ warmth ] of patches",
    "variance [ mixed ] of patches",
    "median [ mixed ] of patches",
    "variance [ energy ] of dogs",
    "median [ energy ] of dogs",
    "standard-deviation [ lives ] of cats",
    "median [ lives ] of cats",
    "variance [ label ] of dogs",
    "median [ word-of ] of dogs",
    "variance [ word-of ] of dogs",
    "standard-deviation [ energy ] of dogs with [ who < 0 ]",
    "variance [ energy ] of turtle-set one-of dogs",
    "variance [ mixed ] of patch-set patch 1 1",
    "variance [ mixed ] of (patch-set patch 1 1 patch 0 0)",
    "median [ heat ] of patch 0 0",
    // The members with the best number.
    "[ sort dogs with-min [ precision (distance myself) 1 ] ] of patch 2 3",
    "[ sort turtles with-max [ round distance myself ] ] of patch 2 3",
    "sort patches with-max [ heat ]",
    "sort patches with-min [ mixed ]",
    "sort patches with-min [ mixed + 1 ]",
    "sort patches with-min [ 1 / heat ]",
    "sort patches with-max [ precision warmth 2 ]",
    "sort dogs with-min [ energy * 2 ]",
    "sort turtles with-min [ energy ]",
    "sort dogs with-min [ word-of ]",
    // Every turtle near by.
    "[ all? turtles-here [ size > 1 ] ] of patches",
    "[ all? dogs-here [ energy > 1 ] ] of patches",
    "[ all? turtles-here [ energy > 1 ] ] of patches",
    "[ all? (dogs-on neighbors) [ energy < 9 ] ] of patches",
    "[ all? other dogs-here [ energy > [ energy ] of myself ] ] of dogs",
    "[ all? dogs-here [ energy ] ] of dogs",
    // Every patch.
    "all? patches [ heat < 11 ]",
    "all? patches [ heat < 10 ]",
    "all? patches [ heat != [ who ] of one-of cats ]",
    "all? patches [ heat >= 0 and warmth < 9 ]",
    "all? patches [ mixed != 50 ]",
    "all? patches [ mixed < 50 ]",
    "all? patches [ pycor > min-pycor ]",
    "all? patches [ warmth ]",
    // A set inside a condition, whose `myself` is another member each time.
    "sort patches with [ all? turtles-here [ who > [ heat ] of myself * 9 ] ]",
    "sort patches with [ all? neighbors [ heat >= [ heat ] of myself - 6 ] ]",
    "sort patches with [ all? neighbors4 [ heat > [ heat ] of myself - 4 ] ]",
    "sort patches with [ all? patches [ heat <= [ heat ] of myself ] ]",
    "sort patches with [ all? dogs [ energy != [ heat ] of myself ] ]",
    "sort patches with [ any? turtles-here with [ who > [ heat ] of myself * 9 ] ]",
    "sort patches with [ any? neighbors with [ heat < [ heat ] of myself - 6 ] ]",
    "sort patches with [ count neighbors with [ heat < [ heat ] of myself ] > 4 ]",
    "sort patches with [ sum [ heat - [ heat ] of myself ] of neighbors > 3 ]",
    "sort patches with [ max [ heat - [ heat ] of myself ] of neighbors > 3 ]",
    "sort patches with [ mean [ abs (heat - [ heat ] of myself) ] of neighbors4 > 3 ]",
    "sort patches with [ [ heat - [ heat ] of myself ] of patch 0 0 > 3 ]",
    "sort patches with [ [ heat < [ heat ] of myself ] of patch 0 0 ]",
    "sort patches with [ [ heat ] of min-one-of neighbors [ abs (heat - [ heat ] of myself) ] > 6 ]",
    "sort patches with [ count neighbors with-max [ abs (heat - [ heat ] of myself) ] > 1 ]",
    "sort patches with [ length sort-on [ heat - [ heat ] of myself ] neighbors = 8 ]",
    "sort dogs with [ all? other dogs-here [ energy > [ energy ] of myself ] ]",
    "sort dogs with [ all? (dogs-on neighbors) [ energy > [ energy ] of myself - 5 ] ]",
    // Lists of numbers.
    "sort [ warmth ] of patches",
    "sort (list 3 0 -1 1e300 0.5 3 -1e300)",
    "map [ x -> 1 / (x + 2) ] sort (list 0 (- 0) 0 -1)",
    "sort (list 3 \"a\" 1 true 2)",
    "remove-duplicates [ size ] of turtles",
    "remove-duplicates [ warmth ] of patches",
    "remove-duplicates [ mixed ] of patches",
    "remove-duplicates (list 0 (- 0) 1 0 1 2)",
];

fn code() -> String {
    let mut code = String::from(
        r#"globals [ answers limit ]
breed [ dogs dog ]
breed [ cats cat ]
breed [ rare rarity ]
patches-own [ heat warmth mixed ]
dogs-own [ energy word-of ]
rare-own [ energy ]
cats-own [ lives ]
to setup
  clear-all
  set limit 3
  ask patches [ set heat (pxcor * 7 + pycor * 3) mod 11 set warmth random-float 9 set mixed heat ]
  ask patch 1 1 [ set mixed "hot" ]
  create-dogs 60 [ setxy random-xcor random-ycor set energy random 10 set size 1 + random 3 set word-of "w" ]
  create-cats 40 [ setxy random-xcor random-ycor set lives random 10 ]
  create-rare 2 [ set energy who ]
  ask cat 60 [ set lives [ 1 2 ] ]
  ask dogs with [ who mod 9 = 4 ] [ die ]
  ask n-of 5 dogs [ set label who ]
end
to go
  set answers []
"#,
    );
    for e in EXPRESSIONS {
        code += &format!(
            "  carefully [ set answers lput (word ({e}) \" \" random 100000) answers ] \
             [ set answers lput (word error-message \" \" random 100000) answers ]\n"
        );
    }
    code + "end\n"
}

fn answers(jit: bool) -> Vec<String> {
    let mut m = blank(&code());
    m.set_jit(jit).unwrap();
    m.run("random-seed 11 setup").unwrap();
    let mut all = Vec::new();
    // Past the runs after which a procedure is made machine code.
    for _ in 0..40 {
        m.run("go").unwrap();
        for i in 0..EXPRESSIONS.len() {
            let answer = m.report(&format!("item {i} answers")).unwrap();
            all.push(format!("{answer:?}"));
        }
        m.run("ask one-of dogs [ set energy random 10 ] ask one-of patches [ set heat random 11 ]")
            .unwrap();
    }
    all
}

#[test]
fn as_the_tree_answers() {
    if !cfg!(feature = "jit") {
        return;
    }
    let (tree, compiled) = (answers(false), answers(true));
    for (i, (a, b)) in tree.iter().zip(&compiled).enumerate() {
        let n = EXPRESSIONS.len();
        assert_eq!(a, b, "{} in round {}", EXPRESSIONS[i % n], i / n);
    }
}
