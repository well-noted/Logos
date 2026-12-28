//! `remove` from short and long lists, new and changed; `min-n-of` and `max-n-of`; `face`,
//! `facexy` and `move-to`; `distancexy` and headings that turtles keep; two lists compared where
//! they are written; the least and most of a set's numbers; `ask-concurrent` with locals:
//! compiled code gives what the tree gives, with the same errors and the same draws.

#![cfg(feature = "jit")]

mod common;

use common::blank;
use logos_engine_native::Model;

const CODE: &str = r#"globals [ kept four none text answers crew ]
turtles-own [ mark leader up? ]
patches-own [ odd? ]
to setup
  clear-all
  crowd
  ask patches [ set odd? pxcor mod 2 = 1 ]
  set four 4
  set text "banana"
  set none nobody
  set answers []
end
to crowd
  create-turtles 60 [ setxy random-xcor random-ycor set mark random 5 set up? mark > 2 ]
  ask turtles [ set leader one-of turtles ]
  ask n-of 20 turtles [ create-links-with n-of 3 other turtles ]
end
to note [ x ]
  set answers lput (word x) answers
end
to use-lists [ size-of-list ]
  set kept n-values size-of-list [ i -> i mod 7 ]
  repeat 3 [
    note remove 3 kept
    note remove 9 kept
    set kept fput 9 lput 9 kept
    note remove 9 kept
    set kept remove 9 fput 9 kept
    note kept
  ]
  let agents [ self ] of turtles
  repeat 5 [
    let one one-of agents
    set agents remove one agents
    note length agents
    set agents fput one agents
    ask one-of turtles [ die ]
    note length remove nobody agents
    note length remove one agents
  ]
  note remove "a" "banana"
  carefully [ note remove four text ] [ note error-message ]
  carefully [ note remove 3 four ] [ note error-message ]
end
to change-in-place [ size-of-list ]
  set crew sentence n-values size-of-list [ i -> i ] [ self ] of turtles
  repeat 6 [
    let before crew
    set crew remove one-of crew crew
    set crew remove last crew crew
    set crew fput one-of turtles crew
    set crew remove one-of turtles crew
    set crew remove -1 crew
    set crew lput one-of turtles crew
    ask one-of turtles [ die ]
    note before
    note crew
  ]
  set crew remove nobody crew
  note crew
  set crew text
  set crew remove "a" crew
  note crew
  carefully [ set crew remove 3 crew ] [ note error-message ]
  note crew
  set crew four
  carefully [ set crew remove 3 crew ] [ note error-message ]
  note crew
end
to use-n-of
  foreach [ 0 1 5 2.9 ] [ n ->
    note sort min-n-of n turtles [ mark ]
    note sort max-n-of n turtles [ mark ]
    note sort min-n-of n patches [ distancexy 0.2 0.3 ]
    ask turtles [ note sort max-n-of n other turtles [ distance myself ] ]
  ]
  note sort min-n-of 2 turtles [ ifelse-value mark = 1 [ "a" ] [ mark ] ]
  carefully [ note min-n-of -1 turtles [ mark ] ] [ note error-message ]
  carefully [ note max-n-of 5000 turtles [ mark ] ] [ note error-message ]
  carefully [ note max-n-of 2 four [ mark ] ] [ note error-message ]
end
to use-moves
  repeat 40 [
    ask turtles [
      carefully [ face leader ] [ note error-message ]
      fd 0.37
      note (list heading xcor ycor distancexy 0 0 (distancexy mark 1 < 5))
      facexy mark 2
      jump 0.2
      bk 0.1
      note towardsxy 9 9
      face self
      face patch-here
      carefully [ move-to leader ] [ note error-message ]
      carefully [ move-to none ] [ note error-message ]
      carefully [ face none ] [ note error-message ]
      if any? my-links [ carefully [ move-to one-of my-links ] [ note error-message ] ]
      if any? my-links [ carefully [ face one-of my-links ] [ note error-message ] ]
    ]
    ask one-of turtles [ die ]
  ]
  ask patches [ carefully [ note distancexy 1e200 1e200 ] [ note error-message ] ]
end
to-report corner
  report list (ifelse-value pxcor < 0 [ -1 ] [ 1 ]) (ifelse-value pycor < 0 [ -1 ] [ 1 ])
end
to use-pairs [ x y ]
  note count patches with [ corner = list x y ]
  note count patches with [ corner != (list x y) ]
  note count patches with [ (list pxcor pycor 1) = list pxcor pycor ]
  note count patches with [ (list) = (list) ]
end
to use-numbers [ k ]
  ask turtles [
    note min-one-of turtles [ mark + distance myself ]
    note max-one-of other turtles [ (distance myself) / (mark + 1) ]
    note min-one-of patches [ (distance myself) ^ 2 - k * pxcor + [ mark ] of myself ]
    note max-one-of (turtles with [ mark > 1 ]) [ round (- distancexy k 1) ]
    note sum [ exp (- (distance myself) / k) ] of turtles
    note sum [ 1 / (1 + distance myself) ^ k ] of other turtles
    note random 1000
  ]
  ask patch 1 1 [
    note sum [ mark * 2 ] of turtles
    carefully [ note sum [ 1 / mark ] of turtles ] [ note error-message ]
    note random 1000
    carefully [ note min-one-of turtles [ sqrt (mark - 1) ] ] [ note error-message ]
    carefully [ note min-one-of turtles [ mark + distance nobody ] ] [ note error-message ]
    carefully [ note min-one-of turtles [ mark + distance k ] ] [ note error-message ]
  ]
  ask one-of turtles [ set mark "a" ]
  carefully [ note sum [ mark * 2 ] of turtles ] [ note error-message ]
  carefully [ note min-one-of turtles [ mark * 2 ] ] [ note error-message ]
  note random 1000
  ask turtles [ set mark random 5 ]
end
to use-extremes [ k ]
  ask turtles [
    note min [ distance myself ] of turtles
    note min [ distance myself + 0.01 ] of other turtles
    note max [ mark ] of turtles with [ mark < k ]
    note max [ distancexy k 1 ] of patches
    note min [ xcor * mark ] of turtles
    note random 1000
  ]
  carefully [ note min [ mark + 1 ] of turtles with [ mark > 50 ] ] [ note error-message ]
  carefully [ note max [ mark ] of no-turtles ] [ note error-message ]
  ask turtles [ set mark mark - 4 ]
  note max [ mark * 0 ] of turtles
  note min [ mark * -1 ] of turtles
  ask one-of turtles [ set mark "a" ]
  note max [ mark ] of turtles
  carefully [ note max [ mark + 1 ] of turtles ] [ note error-message ]
  note random 1000
  ask turtles [ set mark random 5 ]
end
to use-distances [ k ]
  ask turtles [ set leader one-of turtles ]
  repeat 40 [
    ask turtles [
      set size distancexy k 1
      if distancexy (xcor + k) (ycor - 1) > 2 [ set size size + distancexy 0 mark ]
      set leader ifelse-value distance leader > 6 [ self ] [ leader ]
      set size size + sqrt distance leader
    ]
    ask patches [ if distancexy k 1 < mark-of-first [ set odd? distancexy 0 0 > 3 ] ]
  ]
  note [ size ] of turtles
  note count patches with [ odd? ]
  ask n-of 5 turtles [ set leader nobody ]
  ask n-of 5 turtles [ set leader one-of patches ]
  ask n-of 5 turtles [ set leader one-of links ]
  ask turtles [ carefully [ note distance leader ] [ note error-message ] ]
  ask turtles [ set leader one-of turtles ]
  ask n-of 5 turtles [ die ]
  ask turtles [
    carefully [ note distance leader ] [ note error-message ]
    if leader = nobody [ set leader self ]
  ]
  ask turtles [ set size 1 set mark random 5 ]
end
to-report mark-of-first
  report 4
end
to use-truths
  note count turtles with [ up? ]
  note count turtles with [ not up? and mark > 0 ]
  ask turtles [ note count link-neighbors with [ up? ] note any? link-neighbors with [ not up? ] ]
  note count patches with [ odd? and pycor = 2 ]
  note count patches with [ pycor = 2 and odd? ]
  note count patches with [ not odd? ]
  ask patch 0 3 [ set odd? 7 ]
  note count patches with [ pycor = 2 and odd? ]
  carefully [ note count patches with [ odd? and pycor = 2 ] ] [ note error-message ]
  carefully [ note count patches with [ odd? ] ] [ note error-message ]
  ask one-of turtles [ set up? "yes" ]
  carefully [ note count turtles with [ up? ] ] [ note error-message ]
  carefully [ note any? turtles with [ not up? ] ] [ note error-message ]
end
to use-turns
  ask-concurrent turtles [
    let steps 0
    while [ steps < mark ] [
      set steps steps + 1
      fd 1.5
      note (list who steps)
    ]
    ask-concurrent n-of 2 turtles [ let own-steps steps set mark own-steps rt 5 ]
  ]
end
to check
  use-lists 5
  use-lists 100
  change-in-place 3
  change-in-place 100
  change-in-place 2050
  crowd
  use-n-of
  use-moves
  use-pairs 1 -1
  use-numbers 3
  use-extremes 3
  use-distances 3
  use-truths
  use-turns
  note random 1000
end
"#;

fn answers(m: &mut Model) -> String {
    m.run("random-seed 11 setup check").unwrap();
    format!("{:?}", m.report("answers").unwrap())
}

#[test]
fn compiled_code_gives_what_the_tree_gives() {
    use logos_engine_native::closure::{jit_available, jit_wait_idle};
    if jit_available().is_err() {
        return;
    }
    let mut tree = blank(CODE);
    tree.set_jit(false).unwrap();
    let expected = answers(&mut tree);
    let mut m = blank(CODE);
    m.set_jit(true).unwrap();
    for pass in 0..3 {
        let got = answers(&mut m);
        if got != expected {
            let at = got.bytes().zip(expected.bytes()).position(|(a, b)| a != b);
            let at = at.unwrap_or(0).saturating_sub(100);
            let part = |s: &str| s.chars().skip(at).take(300).collect::<String>();
            panic!("pass {pass} at {at}:\n{}\n{}", part(&got), part(&expected));
        }
        jit_wait_idle();
    }
}
