//! Calls of one-line reporter procedures are written out where they are called
//! (`closure/calls.rs`): every answer (the value, or the error's text) and the random numbers
//! drawn after it are the ones the tree gives, which makes every call. The reporters take in
//! tests and formulas of each kind of agent, inputs, calls of calls, random draws, blocks that
//! read `myself`, errors, ones with locals of their own, ones that hand their inputs on to a
//! longer reporter, ones that call themselves, and one that is a variable alone; the
//! places they are called from `with`, `count`, `of`, `ask`, `if`, arithmetic, `carefully`, an
//! anonymous procedure and a plot's code.

mod common;

use common::blank;
use logos_engine_native::{Model, Value};

const CODE: &str = r#"globals [ limit seen ]
breed [ dogs dog ]
breed [ cats cat ]
turtles-own [ energy ]
patches-own [ heat word-or-number ]
links-own [ weight ]
to setup
  clear-all
  set limit 5
  ask patches [ set heat (pxcor * 7 + pycor * 3) mod 11 set word-or-number heat ]
  ask patch 1 1 [ set word-or-number "hot" ]
  create-dogs 12 [ setxy random-xcor random-ycor set energy random 10 ]
  create-cats 8 [ setxy random-xcor random-ycor set energy random 10 ]
  ask dogs [ create-links-with n-of 2 cats [ set weight random-float 2 - 1 ] ]
  reset-ticks
end
to-report hot? report heat >= limit end
to-report hotter? [ x ] report heat > x end
to-report warm? report hot? or hotter? 3 end
to-report tired? report energy < limit end
to-report lively? report not tired? and energy > 7 end
to-report heavy? report weight > 0 end
to-report lucky? report random-float 1 < 0.4 end
to-report strength report energy * 2 + sqrt energy end
to-report scaled [ a b ] report a * 10 + b end
to-report near-me report count other turtles with [ distance myself < 4 ] end
to-report same-here report count turtles-here end
to-report broken report energy / (limit - limit) end
to-report mixed? report word-or-number > 4 end
to-report not-a-test report energy + 1 end
to-report my-energy report energy end
to-report now report ticks + 1 end
to-report half report 0.5 end
to-report endless report 1 + endless end
to-report ping report 1 + pong end
to-report pong report 1 + ping end
to-report down [ n ] report ifelse-value n <= 0 [ 0 ] [ 1 + down (n - 1) ] end
to-report as-number [ b ] ifelse b [ report 1 ] [ report 0 ] end
to-report level [ x ]
  if x > 8 [ report "high" ]
  if x > 4 [ report x - 4 ]
  report x > 2
end
to-report share [ x ]
  (ifelse x > 8 [ report 1 ] x > 5 [ if x > 6.5 [ report 0.75 ] report 0.5 ] [ report x / 20 ])
end
to-report falls-through [ x ] if x > 5 [ report 1 ] end
to-report fits? [ x ] ifelse x > limit [ report hot? ] [ report heat > 1 ] end
to-report odd-test [ x ] if x [ report 2 ] report 3 end
to-report q30 report sum [ as-number (heat > limit) ] of patches end
to-report q31 report [ level heat ] of patches end
to-report q32 report sum [ share energy * 2 ] of turtles end
to-report q33 report [ falls-through energy ] of turtles end
to-report q34 report count patches with [ fits? heat ] end
to-report q35 report [ odd-test energy ] of turtles end
to-report q36 report [ as-number (energy > 3) + share energy ] of turtles end
to-report q37 report [ as-number word-or-number ] of turtles end
to-report q38
  ask turtles [
    set energy share energy + ifelse-value energy > 3 [ energy ] [ word-or-number ]
    set word-or-number ifelse-value energy > 4 [ "a" ] [ energy > 2 ]
  ]
  report [ (list energy word-or-number) ] of turtles
end
to-report q39
  report [ (ifelse-value energy > 8 [ 1 ] energy > 1 [ 2 ]) ] of turtles
end
to-report q40
  let total 0
  ask patches [
    let mine ifelse-value heat > limit [ heat * 2 ] [ heat / 2 ]
    if ifelse-value mine > 5 [ hot? ] [ mine < 2 ] [ set total total + mine ]
  ]
  report total
end
to-report turned [ side ]
  if side = "right" [ report 90 ]
  if side = "back" [ report 180 ]
  if side = "left" [ report 270 ]
end
to-report way ifelse energy > 6 [ report "right" ] [ if energy > 2 [ report "back" ] report "left" ] end
to-report rule
  ifelse energy > 4
    [ if heat > 5 [ report fput 1 list (turned "left") true ] if heat <= 5 [ report fput 0 list (turned "back") false ] ]
    [ if heat > 2 [ report fput 2 list (turned "right") true ] report [] ]
end
to-report within [ x ] if x > 2 [ if x > 4 [ report "far" ] ] report "near" end
to-report q41 let r 0 ask turtles [ let w way set r r + turned w * 2 rt turned w ] report (list r [ heading ] of turtles) end
to-report q42 ask turtles [ let w "up" if energy > 1 [ set w "left" ] set energy turned w ] report 1 end
to-report q43 report [ rule ] of turtles end
to-report q44 report [ within energy ] of turtles end
to-report q45 report count turtles with [ falls-through energy = 1 ] end
to-report q46 report count turtles with [ falls-through 9 = 1 ] end
to-report q47 let r [] ask turtles [ carefully [ set r lput falls-through energy r ] [ set r lput error-message r ] ] report r end
to-report q48 report sum [ falls-through energy + 1 ] of turtles end
to-report pull [ r ]
  let third (2 / r) ^ 3
  let sixth third ^ 2
  report (-3 / r) * (sixth ^ 2 - 0.5 * sixth) + 0.0001
end
to-report moved [ pos v a ] report pos + v * 0.1 + 0.5 * a * 0.01 end
to-report drawn [ x ] let a random-float x let b a + random 5 if b > 4 [ report a - b ] report a * b end
to-report nested [ x ] let a drawn x + 1 let b pull a + moved x a energy report a + b end
to-report crowd let n count turtles-here let free n < 2 report free or n > 3 end
to-report built [ x ] let l (list x x) report lput 1 l end
to-report kept [ x ] let y x report y end
to-report ratio [ a b ] let d a - b report a / d end
to-report both [ a b ] let d (random 3) report (word a b d) end
to-report q49
  ask turtles [
    let f 0
    ask other turtles in-radius 6 [
      let r distance myself + 0.01
      let p pull r
      set f f + p
      set energy energy + p / 100
    ]
    set energy moved energy xcor f
    set heading moved heading energy f + drawn 3
  ]
  report [ (list energy heading) ] of turtles
end
to-report q50
  let total 0
  ask turtles [ if crowd [ set total total + 1 ] ifelse not crowd [ set total total + nested energy ] [ rt nested 2 ] ]
  report (list total [ heading ] of turtles)
end
to-report q51
  let all []
  ask turtles [ let l built energy set l lput 2 l set all lput l all let k kept all set k lput 3 k ]
  report all
end
to-report q52 let r 0 ask turtles [ set r r + ratio energy energy ] report r end
to-report q53 let r [] ask turtles [ carefully [ let x ratio energy 3 set r lput x r ] [ set r lput error-message r ] ] report r end
to-report q54 let r [] ask patches [ let x 0 carefully [ set x moved heat word-or-number 2 ] [ set x error-message ] set r lput x r ] report r end
to-report q55 let r "" ask turtles [ let x both energy (random 4) set r (word r x) set x drawn 2 + drawn 3 set r (word r x) ] report r end
to-report q56
  let i 0 let r 0
  while [ i < 9 ] [ let x nested-less i set r x + r * 0.5 if nested-less r > 3 [ set r drawn r ] set i i + 1 ]
  report r
end
to-report nested-less [ x ] let a moved x 2 x let b moved a x a report b - drawn 1 end
to-report q57 let r [] foreach sort turtles [ t -> ask t [ let x nested energy set r lput x r ] ] report r end
to-report crossing [ t1 t2 ]
  let up1? ([ heading ] of t1 = 0 or [ heading ] of t1 = 180)
  let up2? ([ heading ] of t2 = 0 or [ heading ] of t2 = 180)
  if up1? [ ifelse up2? [ report [] ] [ report crossing t2 t1 ] ]
  let m1 [ tan (90 - heading) ] of t1
  if up2? [
    let c1 [ ycor - xcor * m1 ] of t1
    let x [ xcor ] of t2
    let y m1 * x + c1
    if not [ around? x ] of t1 [ report [] ]
    report list x y
  ]
  let m2 [ tan (90 - heading) ] of t2
  if m1 = m2 [ report [] ]
  let c1 [ ycor - xcor * m1 ] of t1
  let c2 [ ycor - xcor * m2 ] of t2
  let x (c2 - c1) / (m1 - m2)
  if not [ around? x ] of t1 [ report [] ]
  report list x (m1 * x + c1)
end
to-report around? [ x ] report abs (xcor - x) <= abs (size * 4 * dx) end
to-report graded [ a b ]
  let k a * 2
  (ifelse a > 8 [ let z k + 1 report z ] a > 6 [ set k k - 1 ] a > 5 [ set k 0 ] [ report b ])
  if k > 11 [ report "big" ]
  let z k + b
  ifelse z > 10 [ report z / 2 ] [ if z > 5 [ set z z + 100 ] ]
  report z
end
to-report unsure [ a b ]
  let k a + 1
  if b [ let z k * 2 report z ]
  let z k * 3
  report z
end
to-report stumbles [ a ]
  let k a + 1
  if k > 5 [ let z k * 2 report z ]
  let z k * 3
  if z > 9 [ report z ]
end
to-report q60
  let all []
  ask turtles [ set heading (who mod 5) * 45 ]
  ask turtles [ ask turtles with [ self > myself ] [ let c crossing self myself if not empty? c [ set all lput first c all ] ] ]
  report all
end
to-report q61
  let r []
  ask turtles [ let g graded energy 2 set r lput g r set label graded energy (random 4) set limit graded 3 limit if graded energy 1 = "big" [ set r lput "yes" r ] ]
  report (list r limit [ label ] of turtles)
end
to-report q62 let r [] ask patches [ let x 0 carefully [ set x unsure heat (heat > 4) set x x + unsure heat word-or-number ] [ set x error-message ] set r lput x r ] report r end
to-report q63 let r [] ask turtles [ carefully [ let x stumbles energy set r lput x r ] [ set r lput error-message r ] ] report r end
to-report q64 let kk 3 ask turtles [ set kk graded kk kk set energy graded energy energy set energy 1 + stumbles 7 ] report (list kk [ energy ] of turtles) end
to-report far-from [ t k ] if k > 90 [ report 0 ] report distance t end
to-report pick [ k xs ] if k > 90 [ report xs ] report item k xs end
to-report nearest [ t k ] report ifelse-value k > 2 [ distance t ] [ item k [ 5 "b" [ 1 ] ] ] end
to-report q65
  let all []
  let xs (list 4 "x" [ 1 2 ] turtle 0 true)
  repeat 9 [ ask turtles [ set all lput (list far-from turtle 0 who pick (who mod 5) xs nearest turtle 1 (who mod 6)) all ] ]
  report all
end
to-report q66 let xs [ 1 2 ] let r [] repeat 60 [ ask turtles [ carefully [ set r lput pick who xs r ] [ set r lput error-message r ] ] ] report length r end
to-report closest report min-one-of turtles [ energy + distance myself ] end
to-report far-patch report max-one-of patches [ distance myself - pycor ] end
to-report any-turtle report one-of turtles end
to-report q67
  report (list [ count patches with [ closest = myself ] ] of turtles
    [ count turtles with [ any-turtle = myself ] ] of patches with [ pxcor = 0 ]
    [ count turtles with [ any-turtle != myself ] ] of turtles
    [ count turtles with [ far-patch != myself ] ] of patches with [ pxcor = max-pxcor ])
end
to-report q68
  let r []
  let x 2
  let gone one-of turtles
  ask gone [ ask one-of other turtles [ set gone myself ask gone [ die ] ] ]
  foreach (list turtle 0 turtle 1 patch 1 1 one-of links nobody gone "a" 5 turtles) [ who-to ->
    repeat 40 [
      ask n-of 3 patches [
        carefully [ if [ color > x ] of who-to [ set r lput 1 r ] ] [ set r lput error-message r ]
        carefully [ ifelse not [ energy > 3 or energy = distance myself ] of who-to [ set r lput 2 r ] [ set r lput 3 r ] ] [ set r lput error-message r ]
        carefully [ if [ any? other turtles in-radius x ] of who-to [ set r lput 4 r ] ] [ set r lput error-message r ]
        carefully [ if [ label and x > 1 ] of who-to [ set r lput 5 r ] ] [ set r lput error-message r ]
      ]
    ]
  ]
  report r
end
to-report q69
  let r []
  let of-kinds "three"
  repeat 30 [ foreach [ "turtles" "dogs" "patches" ] [ kind ->
    set r lput runresult (word "count " kind) r
    set r lput runresult (word "runresult (word \"count \" \"" kind "\") + " length r) r
    carefully [ set r lput runresult (word "count " kind " +") r ] [ set r lput error-message r ]
    ask n-of 2 turtles [ set r lput runresult (word who " + length of-kinds") r ]
  ] ]
  report r
end
to-report q71
  let r []
  let centre patch 0 0
  let edge patch max-pxcor min-pycor
  let some turtles with [ who mod 3 = 0 ]
  ask n-of 9 patches [ set pcolor one-of [ 15 55 9.9 0 ] ]
  repeat 6 [ ask turtles [
    let den one-of patches
    let mate one-of turtles
    set r lput (list
      member? patch-here [ neighbors4 ] of den member? patch-here [ neighbors ] of centre
      member? den [ neighbors ] of edge member? self [ neighbors ] of den
      member? patch-here [ neighbors ] of mate member? mate [ neighbors4 ] of centre
      count neighbors with [ pcolor = 15 or pcolor = 55 or 9.9 = pcolor ]
      any? neighbors4 with [ pcolor = 15 or pcolor = 0 ]
      count some with [ who = 3 or who = 7 or who = 12 ]
      count other turtles with [ pcolor = 15 or pcolor = 55 ]
      (sum [ pxcor ] of patches with [ pcolor = 55 or pcolor = 9.9 ])
      (sum [ pycor ] of neighbors with [ pcolor = 0 or pcolor = 55 ])
      count patches with [ plabel = 1 or plabel = 2 ]
    ) r
    carefully [ set r lput member? nobody [ neighbors4 ] of den r ] [ set r lput error-message r ]
    ask patch-here [ set pcolor one-of [ 15 55 9.9 0 ] set plabel one-of [ 1 2 "a" ] ]
  ] ]
  report r
end
to-report q72
  let r []
  repeat 5 [
    ask one-of dogs [ hatch-cats 2 [ rt random 360 fd random-float 4 set energy random 5 ] hatch 1 [ fd 2 ] ]
    ask one-of cats [ die ]
    set r lput (list count dogs with [ xcor < 0 ] count cats with [ xcor >= 0 ]
      count dogs with [ energy = 3 ] count cats with [ energy != 3 ] count cats with [ 90 < heading ]
      count dogs with [ size <= 1 ] count cats with [ color > 50 ] count dogs with [ breed = dogs ]) r
    if length r = 4 [ ask one-of cats [ set energy "none" ] ]
  ]
  report r
end
to-report near? [ x k ] report abs (xcor - x) <= abs (k / 2 * dx) end
to-report piece [ k ] report item k seen end
to-report piece-of [ k xs ] report item k xs end
to-report how-many [ xs ] report length xs end
to-report joined [ ks ] let all [] foreach ks [ k -> set all sentence all (piece k) ] report all end
to-report scaled-in-place [ v w ] let k v * 2 if k > w [ report k - w ] let j k + 1 report j * w end
to-report over? [ v w ] report scaled-in-place v w > w end
to-report down-in-place [ k ] let all [] foreach range k [ i -> set all sentence all scaled-in-place i k if i > 1 and random 3 = 0 [ set all sentence all down-in-place (i - 1) ] ] report all end
to-report added-up [ n ] let all 0 foreach range 3 [ i -> set all all + n * i + random 3 ] report all end
to-report hands-on [ n ] report added-up (n / 4) end
to-report hands-on-one-of [ a b ] if a > b [ report added-up (a - b) ] let c b * 2 report added-up (c + a) end
to-report hands-on-twice [ n ] report hands-on (n + 1) end
to-report grown [ xs k ] foreach range 2 [ i -> set xs lput (i + k) xs ] report xs end
to-report hands-on-list [ xs k ] report grown xs (k + 1) end
to-report q79
  let kept-list (list 0 0 0)
  let k 7
  let r []
  repeat 8 [ ask turtles [
    let a hands-on (energy * 4)
    let b hands-on-one-of energy (k - 2)
    let c hands-on-twice (energy + k)
    set r lput (list a b c) r
    set k hands-on (energy + 1) mod 11
    set r lput hands-on-list kept-list (energy + k) r
    set word-or-number (list who)
    let d hands-on-list word-or-number (energy - 1)
    set word-or-number lput k word-or-number
    set r lput (list d word-or-number kept-list) r
    if hands-on (energy + 2) > 3 [ set r lput k r ]
  ] ]
  report r
end
to-report q78
  let r []
  repeat 8 [ ask turtles [
    let z random 5
    let stored [ k -> scaled-in-place k z ]
    foreach (list z 7) [ k -> set r lput (list (runresult stored k) map stored (list 1 k) scaled-in-place k z) r ]
  ] ]
  report r
end
to-report q77
  let r []
  let y 3
  set seen (list 4 [ 5 6 ] "x" 2)
  repeat 8 [ ask turtles [
    let z random 5
    foreach (list z y 7) [ k ->
      let v scaled-in-place k z
      set y scaled-in-place y 1 mod 9
      foreach (list 1 k) [ j -> set r lput (list v scaled-in-place j k y) r if over? j k [ set r lput scaled-in-place j v r ] ]
      set r lput scaled-in-place v k r
    ]
    set r lput map [ k -> scaled-in-place k z ] (list 1 2 z) r
    set r lput filter [ k -> over? k y ] (list 1 2 z 9) r
    set r lput reduce [ [ a b ] -> scaled-in-place a b mod 11 ] (list z 2 5) r
    set r lput sort-by [ [ a b ] -> scaled-in-place a z < scaled-in-place b y ] (list 5 z 1 8) r
    set r lput n-values 4 [ k -> piece k ] r
    set r lput down-in-place 5 r
    foreach (list 1 "a" 9) [ k -> carefully [ set r lput piece scaled-in-place k 1 r ] [ set r lput error-message r ] ]
  ] ]
  report r
end
to-report q76
  let r []
  set seen (list [ 0 0 1 ] [ 1 0 ] [] 7 "ab" [ [ 2 ] 3 ])
  repeat 12 [ ask turtles [
    set r lput joined (list (who mod 6) (who mod 5) random 6) r
    set r lput (list piece-of (who mod 3) [ 5 "b" [ 1 ] ] how-many piece (who mod 3) how-many "four" piece-of 1 "xyz") r
    foreach (list 6 -1 1.9 "a" nobody) [ k -> carefully [ set r lput piece k r ] [ set r lput error-message r ] ]
    foreach (list 5 nobody "" [] seen) [ xs ->
      carefully [ set r lput how-many xs r ] [ set r lput error-message r ]
      carefully [ set r sentence r (piece-of 0 xs) ] [ set r lput error-message r ]
    ]
  ] ]
  report r
end
to-report q73 set seen [] foreach [ "set seen lput 1 seen" "set seen lput random 100 seen" "ask dogs [ set energy energy + 1 ]" ] run report (list seen [ energy ] of dogs) end
to-report q74 ask dogs [ foreach [ "fd 1" "rt random 50" "set energy energy + 1" "RT 90" ] run ] report [ (list xcor ycor heading energy) ] of dogs end
to again if length seen < 6 [ set seen lput length seen seen run "again set seen lput 0 seen" ] end
to stopping foreach [ "set seen lput 1 seen" "stop" "set seen lput 2 seen" ] run set seen lput 3 seen end
to-report q75
  set seen []
  again
  stopping
  carefully [ foreach (list "set seen lput 4 seen" "fd nowhere" "set seen lput 5 seen") run ] [ set seen lput error-message seen ]
  carefully [ foreach (list "set seen lput 6 seen" 7) run ] [ set seen lput error-message seen ]
  report (list seen (map runresult [ "1 + 2" "random 50" "length seen" ]))
end
to-report q70
  let r []
  repeat 40 [ ask turtles [
    let friend one-of turtles
    let k random 9
    set r lput count turtles with [ [ energy > [ energy ] of myself ] of friend ] r
    set r lput count turtles with [ [ distance myself ] of friend < k ] r
    set r lput count turtles with [ [ distance myself < k ] of friend ] r
    set r lput count patches with [ [ xcor < [ pxcor ] of myself + 1 and pycor > 0 ] of friend ] r
    set r lput count turtles with [ [ near? xcor k ] of friend ] r
    if not [ near? 1 k ] of friend [ set r lput dx r ]
    if [ not near? k 5 and dy > 0 ] of friend [ set r lput [ dy - dx * 2 ] of friend r ]
    let x xcor
    ifelse [ near? x 7 or near? x energy ] of friend [ set energy energy + 1 / 8 ] [ set r lput k r ]
    let zero turtle 0
    carefully [ if [ energy / (energy - k) > 1 ] of zero [ set r lput 0 r ] ] [ set r lput error-message r ]
  ] ]
  report r
end
to-report q59
  let i 0 let all 0
  ask turtles [ ask other turtles [ let d distance myself set all all + d ifelse d > 3 [ set d 1 ] [ set d distance myself * 2 ] set energy energy + d / 1000 ] ]
  repeat 40 [ ask turtles [ let d distance turtle 0 let who-to turtle 1 let far distance who-to set all all + d * far set who-to one-of patches set d distance who-to set all all - d ] ]
  report (list all [ energy ] of turtles)
end
to-report q58 ask turtles [ set energy moved energy 1 "a" ] report 0 end
to-report q1 report count patches with [ hot? ] end
to-report q2 report count patches with [ hotter? limit ] end
to-report q3 report [ (list pxcor pycor) ] of patches with [ warm? ] end
to-report q4 report count dogs with [ tired? ] + count cats with [ lively? ] end
to-report q5 report sum [ strength ] of turtles end
to-report q6 report count links with [ heavy? ] end
to-report q7 report count turtles with [ lucky? ] end
to-report q8 report [ near-me ] of turtles end
to-report q9 let k 3 report scaled k limit + scaled 1 k end
to-report q10 report any? patches with [ hot? and pcolor = red ] end
to-report q11 set seen 0 ask turtles [ if tired? [ set seen seen + strength ] ] report seen end
to-report q12 report [ broken ] of one-of turtles end
to-report q13 report count patches with [ mixed? ] end
to-report q14 report count turtles with [ not-a-test ] end
to-report q15 report [ my-energy ] of seen end
to-report q16 report [ my-energy ] of patches end
to-report q17 report now * half end
to-report q18 let r "" carefully [ set r [ broken ] of turtle 0 ] [ set r error-message ] report r end
to-report q19 report map [ t -> [ strength ] of t ] sort turtles end
to-report q20 report sort-by [ [ a b ] -> [ strength ] of a < [ strength ] of b ] turtles end
to-report q21 report down 5 end
to-report q22 report [ scaled energy 1 ] of turtles end
to-report q23 report max [ same-here ] of turtles end
to-report q24 report [ hot? ] of turtles end
to-report q25 report (word half hot?) end
to-report q26 let n 0 while [ lucky? ] [ set n n + 1 ] report n end
to-report q27 clear-ticks report now end
to-report q28 report min-one-of turtles [ strength ] end
to-report q29 ask turtle 3 [ if lively? or tired? [ die ] ] report count turtles with [ tired? ] end
"#;

fn shown(r: Result<Value, impl std::fmt::Display>) -> String {
    match r {
        Ok(Value::Number(x)) => format!("number {:x}", x.to_bits()),
        Ok(v) => format!("value {v:?}"),
        Err(e) => format!("error {e}"),
    }
}

fn asked(m: &mut Model, ask: &str) -> String {
    m.run("random-seed 23 setup").unwrap();
    let answer = shown(m.report(ask));
    let after = shown(m.report("(list count turtles random 100000)"));
    format!("{answer} {after}")
}

#[cfg(feature = "jit")]
#[test]
fn a_call_written_out_answers_as_the_call() {
    use logos_engine_native::closure::{jit_available, jit_wait_idle};
    if jit_available().is_err() {
        return;
    }
    let mut tree = blank(CODE);
    tree.set_jit(false).unwrap();
    let mut m = blank(CODE);
    m.set_jit(true).unwrap();
    let mut differ = Vec::new();
    for q in 1..=79 {
        let ask = format!("q{q}");
        let expected = asked(&mut tree, &ask);
        for round in 0..50 {
            let got = asked(&mut m, &ask);
            if got != expected {
                differ.push(format!("{ask}, ask {round}: {got} for {expected}"));
                break;
            }
            jit_wait_idle();
        }
    }
    assert!(differ.is_empty(), "{differ:#?}");
}

/// The questions that end in an error end in one: a test that compares two models which both
/// fail to start would say nothing.
#[test]
fn the_questions_ask_what_they_say() {
    let mut m = blank(CODE);
    for (q, fails) in [
        ("q1", false),
        ("q5", false),
        ("q12", true),
        ("q13", true),
        ("q14", true),
        ("q15", true),
        ("q16", true),
        ("q18", false),
        ("q21", false),
        ("q27", true),
        ("q28", false),
        ("q30", false),
        ("q31", false),
        ("q32", false),
        ("q33", true),
        ("q34", false),
        ("q35", true),
        ("q36", false),
        ("q37", true),
        ("q40", false),
        ("q41", false),
        ("q42", true),
        ("q43", false),
        ("q44", false),
        ("q45", true),
        ("q46", false),
        ("q47", false),
        ("q48", true),
        ("q49", false),
        ("q50", false),
        ("q51", false),
        ("q52", true),
        ("q53", false),
        ("q54", false),
        ("q55", false),
        ("q56", false),
        ("q57", false),
        ("q58", true),
        ("q59", false),
        ("q60", false),
        ("q61", false),
        ("q62", false),
        ("q63", false),
        ("q64", false),
        ("q65", false),
        ("q66", false),
        ("q67", false),
        ("q68", false),
        ("q69", false),
        ("q70", false),
        ("q71", false),
        ("q72", false),
        ("q73", false),
        ("q74", false),
        ("q75", false),
        ("q76", false),
        ("q77", false),
        ("q78", false),
        ("q79", false),
    ] {
        assert_eq!(asked(&mut m, q).starts_with("error"), fails, "{q}");
    }
}
