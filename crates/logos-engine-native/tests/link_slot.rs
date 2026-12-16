//! Link code that reads and sets a link's own variables at its slot, and reads `[ v ] of end1`
//! and `[ v ] of end2` at the end's slot: every world it leaves (each number's bits, every
//! value, the error texts and the random state after) is the one a model with no machine code
//! leaves. Each case is a procedure run 40 times in one process from the same seed, waiting
//! for the compiling thread after each, so the first runs are closures and the rest machine
//! code once it is made. The cases take in directed and undirected breeds, a breed's own
//! variable and every link's, values that aren't numbers, links that die, whose ends die,
//! that are made in the middle of an `ask` (and the links' columns packed), whose breed
//! changes in the middle of their turn, `of`, `with`, `sum` and a link procedure.

#![cfg(feature = "jit")]

mod common;

use common::blank;

const CODE: &str = r#"globals [ notes gone-link ]
breed [ nodes node ]
directed-link-breed [ arrows arrow ]
undirected-link-breed [ bonds bond ]
turtles-own [ act err ]
links-own [ weight tag ]
arrows-own [ flow ]
bonds-own [ flow ]
to setup
  clear-all
  set notes []
  create-nodes 8 [ setxy random-xcor random-ycor set act random-float 1 set err random-float 1 - 0.5 ]
  ask nodes [ create-arrows-to n-of 2 other nodes [ set weight random-float 1 - 0.5 set flow random-float 1 ] ]
  ask nodes [ create-bonds-with n-of 1 other nodes [ set weight random-float 1 - 0.5 set flow 2 ] ]
  ask one-of links [ set tag "x" ]
  set gone-link one-of links
  ask gone-link [ die ]
end
to-report state
  report (list
    map [ l -> [ (list end1 end2 breed weight tag flow) ] of l ] sort links
    map [ t -> [ (list act err) ] of t ] sort turtles
    notes
    random 1000000)
end
to note [ x ] set notes lput x notes end
to-report lw report weight * 2 + [ size ] of end1 end
to-report lv [ l ] report [ weight + [ act ] of end1 ] of l end
to ann ask links [ set weight weight + 0.1 * [ err ] of end2 * [ act ] of end1 ] end
to feed ask nodes [ set act sum [ [ act ] of end1 * weight ] of my-in-links + 0.01 ] end
to blame ask nodes [ set err act * (1 - act) * sum [ weight * [ err ] of end2 ] of my-out-links ] end
to halve ask links with [ weight > 0 and [ act ] of end1 > 0.2 ] [ set weight weight / 2 ] end
to tags ask links [ set weight tag - 1 ] end
to tagged ask links [ set tag weight * 3 ] ask links [ set weight tag - 1 + [ xcor ] of end2 ] end
to stringy ask links [ if tag = "x" [ set weight 9 ] if tag != "x" [ set weight weight - 1 ] ] end
to truthy ask links [ set tag weight > 0 ] ask links [ if tag [ set weight weight + 1 ] ] end
to listy ask node 0 [ set act [ 1 2 ] ] ann end
to listy-own ask one-of links [ set weight [ 1 ] ] ann end
to end-dies ask links [ if weight > 0.2 [ ask end1 [ die ] ] set weight [ act ] of end2 + weight ] end
to end-dies-read ask links [ if weight > 0 [ ask end2 [ die ] ] note [ act ] of end2 ] end
to end-dies-caught ask links [ if weight > 0 [ ask end1 [ die ] ] carefully [ note [ err ] of end1 ] [ note error-message ] ] end
to self-dies ask links [ if weight < 0 [ die ] set weight weight + 1 ] end
to makes ask links [ if weight > 0 [ ask end2 [ create-arrow-to one-of other nodes [ set weight 0.5 ] ] ] set weight weight - 0.1 ] end
to churn ask links [ ask end1 [ create-arrows-to other nodes [ set weight [ act ] of end2 ] ] if weight < 0.4 [ die ] set weight weight + [ act ] of end1 ] end
to churn-bonds ask bonds [ ask end2 [ create-bonds-with other nodes [ set weight 0.3 ] ] ask other bonds [ if weight > 0.25 [ die ] ] set weight weight + [ act ] of end1 ] end
to renames ask links [ carefully [ set breed ifelse-value is-arrow? self [ bonds ] [ arrows ] ] [ note error-message ] set weight weight + 1 set flow flow + weight set tag [ act ] of end1 ] end
to renames-twice ask links [ carefully [ set breed bonds set breed arrows ] [ note error-message ] set weight weight * 2 + [ err ] of end2 ] end
to calls ask links [ set tag lw + [ who ] of end1 + [ pxcor ] of end2 + [ pcolor ] of end1 ] end
to ofs note lv one-of links carefully [ note lv gone-link ] [ note error-message ] ask links [ note lv self ] end
to sums note sum [ weight * 2 ] of links note [ weight + [ act ] of end2 ] of arrows note max [ tag ] of bonds end
to heads ask links [ set weight link-length + link-heading + weight ] end
to flows ask arrows [ set flow flow + weight + [ act ] of end2 ] ask bonds [ set flow flow - weight ] end
to packs ask nodes [ create-arrows-to other nodes [ set weight random-float 1 ] ] ask links [ set weight weight + 1 ask other links [ if random 3 > 0 [ die ] ] ask end2 [ create-arrows-to other nodes [ set weight 5 ] ] set weight weight * 3 + [ act ] of end1 + [ err ] of end2 ] end
to packs-read ask nodes [ create-arrows-to other nodes [ set weight random-float 1 ] ] ask links [ ask other links [ if random 2 = 0 [ die ] ] ask end1 [ create-arrows-to other nodes [ set weight -1 ] ] note weight note [ act ] of end2 ] end
to-report lmid [ l ] report [ ([ xcor ] of end1 + [ xcor ] of end2) / 2 + weight * 2 ] of l end
to-report lx report ([ xcor ] of end1 + [ ycor ] of end2) / 2 end
to ofs-renamed let k one-of arrows ask k [ carefully [ set breed bonds ] [ note error-message ] ] note lmid k carefully [ note lv k ] [ note error-message ] ask links [ note lmid self note [ lx * weight ] of self ] end
to ofs-dies ask links [ let l one-of other links if l != nobody [ ask [ end1 ] of l [ die ] carefully [ note lmid l ] [ note error-message ] note [ lx + weight ] of self ] ] end
to dead-own carefully [ ask gone-link [ set weight 1 ] ] [ note error-message ] ask links [ set weight weight + 1 ] end
"#;

const CASES: [&str; 29] = [
    "ann",
    "feed",
    "blame",
    "halve",
    "tags",
    "tagged",
    "stringy",
    "truthy",
    "listy",
    "listy-own",
    "end-dies",
    "end-dies-read",
    "end-dies-caught",
    "self-dies",
    "makes",
    "churn",
    "churn-bonds",
    "renames",
    "renames-twice",
    "calls",
    "ofs",
    "sums",
    "heads",
    "flows",
    "dead-own",
    "packs",
    "packs-read",
    "ofs-renamed",
    "ofs-dies",
];

/// The case run three times from the seed, then the errors and the world it leaves.
fn ran(m: &mut logos_engine_native::Model, case: &str) -> String {
    m.run("random-seed 7 setup").unwrap();
    let mut seen = Vec::new();
    for _ in 0..3 {
        seen.push(match m.run(case) {
            Ok(_) => "ran".to_string(),
            Err(e) => format!("error {e}"),
        });
    }
    let state = m.report("state").map_err(|e| e.to_string());
    format!("{seen:?} {state:?}")
}

#[test]
fn link_code_at_the_slot_leaves_the_same_world() {
    use logos_engine_native::closure::{jit_available, jit_wait_idle};
    if jit_available().is_err() {
        return;
    }
    let mut m = blank(CODE);
    m.set_jit(true).unwrap();
    let mut plain = blank(CODE);
    plain.set_jit(false).unwrap();
    let mut differ = Vec::new();
    for case in CASES {
        let expected = ran(&mut plain, case);
        for round in 0..40 {
            let got = ran(&mut m, case);
            if got != expected {
                differ.push(format!("{case}, run {round}:\n  {got}\nfor\n  {expected}"));
                break;
            }
            jit_wait_idle();
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
    let made = m.jit_report().expect("machine code is on");
    assert!(made.functions >= 10, "{} functions made", made.functions);
}
