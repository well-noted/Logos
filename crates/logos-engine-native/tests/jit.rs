//! Machine code (`src/closure/jit.rs`) gives what the tree gives, results and errors, for each
//! shape it compiles and each way it hands a read, a comparison or a statement back to the
//! engine.
//!
//! Whether the tree, the closures or machine code run a model is fixed for a process by its
//! environment, so the test runs itself again as child processes, one for each way, and
//! compares what they write: the tree alone is the reference. Each case is a procedure,
//! run from the same state and seed, in a world that wraps and one that doesn't; its outcome
//! is whether it failed and how, then every agent's variables and the globals.
#![cfg(feature = "jit")]

mod common;

use common::{language, with_big_stack};
use logos_engine_native::{Interface, Model, Parallel, ParallelMode, Topology};

const STATE: &str = "
    globals [ g text flag? ]
    breed [ wolves wolf ]
    breed [ sheep a-sheep ]
    patches-own [ zone mz apdsi yield hydro v seen? ]
    turtles-own [ t tag ok? ]
    wolves-own [ hunger ]
    sheep-own [ wool hunger ]
    links-own [ weight ]
    to setup-state
      clear-all
      ask patches [
        set zone one-of [ \"General\" \"North\" \"Mid\" \"Kinbiko\" \"\" ]
        set mz one-of [ \"Yield_1\" \"Yield_2\" \"Empty\" \"No_Yield\" \"Yield_12345678\" \"Yield_12345679\" ]
        set apdsi (random-float 8) - 4
        set v random 5
        set pcolor one-of [ 0 15 55 ]
        set seen? one-of [ true false ]
      ]
      set g 2
      set text \"words\"
      set flag? false
      crt 14 [
        setxy random-xcor random-ycor
        set color 15 + 10 * random 10
        set t random 4
        set tag one-of [ \"a\" \"bb\" \"a23456789\" ]
        set ok? one-of [ true false ]
      ]
      create-wolves 4 [ setxy random-xcor random-ycor set hunger random 5 set t 1 set ok? true ]
      create-sheep 5 [ setxy random-xcor random-ycor set hunger random 3 set wool 7 set t 2 set ok? false ]
    end
    to thin
      ask n-of 4 turtles [ die ]
      crt 3 [ setxy random-xcor random-ycor set t 1 + random 3 set tag \"a\" set ok? true ]
      ask one-of turtles [ set tag 5 ]
      ask one-of turtles [ set t \"text\" ]
    end
    to mix
      ask n-of 5 patches [ set zone 7 set mz [ 1 2 ] ]
      ask n-of 3 patches [ set zone \"Mid\" ]
    end
    to mix-numbers
      ask n-of 2 patches [ set apdsi \"text\" set v \"more\" ]
    end
    to mix-truths
      ask n-of 3 patches [ set seen? 5 ]
      ask n-of 2 turtles [ set ok? \"yes\" ]
    end
    to tie-up
      ask turtles with [ who < 8 ] [ create-links-with n-of 2 other turtles [ set weight random 5 ] ]
    end

    to-report double [ x ] report x * 2 end
    to-report half-of [ x ] report x / 2 end
    to-report bigger? [ a b ] report a > b end
    to-report pick [ x ] ifelse x > 2 [ report \"big\" ] [ report x ] end
    to-report sum-to [ n ]
      let total 0
      let i 1
      while [ i <= n ] [ set total total + i set i i + 1 ]
      report total
    end
    to-report fact [ n ] if n <= 1 [ report 1 ] report n * fact (n - 1) end
    to-report fib [ n ] ifelse n < 2 [ report n ] [ report fib (n - 1) + fib (n - 2) ] end
    to-report sum-rec [ n ] if n = 0 [ report 0 ] report n + sum-rec (n - 1) end
    to-report no-report [ x ] if x > 100 [ report 1 ] end
    to-report first-over [ n ]
      let i 0
      while [ true ] [ if i * i > n [ report i ] set i i + 1 ]
    end
    to-report my-v report v end
    to-report my-zone report zone end
    to-report truth [ x ] report x end
    to-report all-of [ a b c ] report (word a b c) end
    to bump [ amount ] set g g + amount end
    to bump-if [ amount limit ] if g > limit [ stop ] set g g + amount end
    to greet [ whoever n ] set text (word whoever n) end
    to wander
      let step t + 1
      set heading heading + step * 10
      if xcor > 0 [ set t t + 1 ]
      set size size + step / 10
      if t > 3 [ stop ]
      set color color + 1
    end
    to grow [ amount ]
      set yield yield + amount
      if apdsi > 0 [ set hydro hydro + double amount ]
      let k 0
      repeat 3 [ set k k + v ]
      set v k
    end
    to spin-up
      let i 0
      while [ i < 10 and g < 100 ] [ set g g + i set i i + 1 ]
    end
    to flags
      set flag? g > 3
      let big? g > 100
      if flag? and not big? [ set g g + 1 ]
      ifelse big? [ set text \"big\" ] [ set text \"small\" ]
    end
    to mixed
      let a \"x\"
      let b 2
      set a b + 1
      set b (word \"y\" a)
      set text b
      set g a
    end
    to glob
      set g \"str\"
      set g 5
      set text 7
      set text text + 1
      set g g + text
    end
    to copy-var
      let z zone
      let q v
      set yield q + 1
      set mz z
      let w mz
      set zone w
    end
    to stretch
      set weight weight * 2 + 1
      if weight > 5 [ set thickness 0.5 ]
    end
    to starve
      set hunger hunger + 1
      if hunger > 3 [ set color red ]
    end
    to trig
      set heading heading + sin xcor * 10 + cos ycor
      set size sqrt (abs xcor + 1)
      set t t + random-float 2
    end
    to maybe-die
      if t = 2 [ die ]
      set t t + 1
    end
    to touch set v v + 1 end
    to loopy
      let i 0
      while [ i < 5 ] [ set i i + 1 ask patch 0 0 [ set v v + i ] ]
    end
    to with-lambda
      let total 0
      foreach [ 1 2 3 ] [ x -> set total total + x ]
      set g total * 2
    end
    to careful
      carefully [ set g g / 0 ] [ set text error-message ]
      set g g + 1
    end
    to bad-while while [ g ] [ set g g + 1 ] end
    to bad-repeat repeat text [ set g g + 1 ] end
    to count-down [ n ]
      repeat n [ set g g - 1 if g < 0 [ stop ] ]
      set text \"done\"
    end
    to truths
      if seen? [ set hydro 1 ]
      if not seen? and v > 1 [ set hydro 2 ]
      set seen? v > 2
    end
    to spin while [ true ] [ set g g + 1 ] end
    to spin-alone let i 0 while [ i >= 0 ] [ set i i + 1 ] end
    to-report odd-compare [ n ] let k n * 2 report k > zone end
    to-report same-as-zone? [ n ] let k n * 2 report k = zone or k < v end
    to keep-across
      let k v * 2
      let j k + 1
      set pcolor 15
      set hydro k + j
      if k > 2 [ set k k - 1 set yield k ]
    end
    to read-in-ask
      let k v * 2
      ask patch-at 1 0 [ set hydro k ]
      set k k + 1
      set yield k
    end
    to turns-text
      let k 1
      set k k + 1
      set k (word \"a\" k)
      set text k
      let j 5
      set j j * 2
      set g j
    end
    to count-up [ n ] set n n + 1 set g n set n n * 2 set text n end
    to-report triangle [ n ]
      let total 0
      let i 0
      repeat n [ set i i + 1 set total total + i if total > 40 [ report 0 - total ] ]
      report total
    end
    to crowd
      crt 80 [ setxy random-xcor random-ycor set t random 4 set tag \"a\" set ok? true ]
    end
    to-report v-plus [ k ] report v + k end
    to-report t-twice report t * 2 end
    to-report biggish? report v > 2 end
    to-report zone-or-v ifelse v > 2 [ report zone ] [ report v ] end
    to-report bump-and-v set g g + 1 report v * 2 end
    to-report killer
      if t = 2 [ ask other turtles with [ t = 3 ] [ die ] ]
      report t * 2
    end
    to step-v set v v + 1 end
    to step-by [ k ] set v v + k end
    to step-let let k v * 2 set hydro k + 1 end
    to step-list let k (list v) set mz k set hydro hydro + 1 end
    to step-stop if v > 2 [ stop ] set v v + 1 end
    to step-deep [ n ] if n > 0 [ set hydro hydro + n step-deep n - 1 ] end
    to even-step [ n ] if n > 0 [ set yield yield + 1 odd-step n - 1 ] end
    to odd-step [ n ] if n > 0 [ set hydro hydro + 1 even-step n - 1 ] end
    to boom set hydro 1 / (v - 2) end
    to chain-1 chain-2 set yield yield + 1 end
    to chain-2 chain-3 5 set hydro hydro + 1 end
    to chain-3 [ k ] set v v + k if v > 7 [ stop ] set v v + 1 end
    to shout [ x ] set text x end
    to-report scaled [ k ] let r v * k if r > 6 [ report r - 6 ] report r end
    to cull
      if t = 1 [ ask other turtles with [ t = 2 ] [ die ] ]
      set size size + 1
    end
    to peek [ ox oy ]
      let c [ v ] of patch-at ox oy
      let f [ hydro ] of patch-at ox oy
      if c > 2 [ set yield yield + f + 1 ]
    end
    to-report spell [ a b ] report (word a \"-\" b) end
    to-report collatz [ n ]
      let steps 0
      while [ n != 1 ] [
        ifelse n / 2 = half-of n and n - 2 * first-over (n / 2 * (n / 2) - 1) = 0 [ set n n / 2 ] [ set n 3 * n + 1 ]
        set steps steps + 1
        if steps > 30 [ report steps ]
      ]
      report steps
    end";

/// What the state is after a case: every patch's variables, the globals, the turtles and the
/// links.
const DUMP: &str = "(list g text flag?
    map [ p -> [ (list zone mz apdsi yield hydro v seen? pcolor) ] of p ] sort patches
    map [ a -> [ (list who t tag ok? color xcor ycor heading size pen-size) ] of a ] sort turtles
    map [ a -> [ hunger ] of a ] sort wolves
    map [ a -> [ (list hunger wool) ] of a ] sort sheep
    map [ l -> [ (list weight thickness) ] of l ] sort links)";

/// The cases: what to run before (after `setup-state`), and the commands.
const CASES: &[(&str, &str)] = &[
    // Artificial Anasazi's shapes: a variable against a string, a local read, numbers
    // compared, `and` and `or`, nested `if`.
    (
        "",
        "let ga 1.5 let na -2.5
         ask patches [
           if zone = \"General\" [ set apdsi ga ]
           if zone = \"North\" [ set apdsi na ]
           if \"Mid\" = zone [ set apdsi apdsi / 2 ]
           if zone != \"\" [ set hydro hydro + 1 ]
           if mz = \"No_Yield\" or mz = \"Empty\" [ set yield 0 ]
           if mz = \"Yield_1\" [
             if apdsi >= 3.0 [ set yield 1153 ]
             if apdsi >= 1.0 and apdsi < 3.0 [ set yield 988 ]
             if apdsi > -1.0 and apdsi < 1.0 [ set yield 821 ]
             if apdsi > -3.0 and apdsi <= -1.0 [ set yield 719 ]
             if apdsi <= -3.0 [ set yield 617 ]
           ]
           if mz = \"Yield_12345678\" [ set yield 8 ]
           if mz = \"Yield_12345679\" [ set yield 9 ]
         ]",
    ),
    // The same with other values in the columns: a number and a list where strings are.
    (
        "mix",
        "ask patches [
           if zone = \"Mid\" [ set v v + 10 ]
           if zone != \"North\" [ set hydro 3 ]
           if mz = \"Yield_1\" or not (mz = \"Empty\") [ set yield yield - 1 ]
         ]",
    ),
    // `ifelse` with several conditions, arithmetic, coordinates, globals, `not`.
    (
        "",
        "ask patches [
           ifelse mz != \"Yield_2\" [ set hydro pxcor * 2 + pycor ] [ set hydro g - 1 ]
           (ifelse apdsi > 2 [ set v 1 ] apdsi > 0 [ set v 2 ] [ set v v + 1 - abs pycor ])
           if not (v = 0) [ set pcolor v * 10 + 5 ]
           if pxcor = max-pxcor or pycor < 0 [ set yield (- apdsi) * g ]
           set apdsi apdsi + (yield - hydro) / 7
         ]",
    ),
    // Life Simple's shapes: `pcolor` set, a neighbors count left to its closure.
    (
        "",
        "ask patches [ set v count neighbors with [ pcolor = 55 ] ]
         ask patches [
           if v = 3 [ set pcolor 55 ]
           if v = 0 or v = 1 [ set pcolor 105 - 3 ]
           if v >= 4 [ set pcolor 105 - 3 ]
         ]",
    ),
    // 4 Block Stalagmites' shapes: a `with` condition with parts kept for the walk, and
    // `[ v ] of myself`.
    (
        "",
        "ask turtles [
           ask patches with [ pcolor != 0 and (pxcor = [ pxcor ] of myself or pxcor = [ pxcor ] of myself - 1) ] [
             set pcolor [ color ] of myself
             set v [ t ] of myself + v
           ]
         ]",
    ),
    (
        "",
        "ask patches with [ pxcor = 0 ] [
           ask patches with [ v > [ v ] of myself and zone = [ zone ] of myself ] [ set hydro hydro + 1 ]
           ask neighbors with [ apdsi < [ apdsi ] of myself * 2 - 1 ] [ set yield [ pycor ] of myself ]
         ]
         set g count patches with [ v + 1 > g and not (zone = \"North\") ]",
    ),
    // A turtle runs a patch's code.
    (
        "",
        "ask turtles [ if zone = \"North\" or apdsi > 0 [ set v v + 1 ] set hydro pxcor ]
         set g count turtles with [ v > 1 and zone != \"Mid\" ]",
    ),
    // Statements left to their closures inside compiled ones, `stop` among them.
    (
        "",
        "ask patches [
           if apdsi > 0 [ set g g + 1 if v > 2 [ stop ] set text word text v ]
           set hydro hydro + 1
           if v = 1 [ sprout 1 [ set t 9 ] ]
         ]",
    ),
    // Locals in an anonymous procedure's frame, and in a procedure's.
    (
        "",
        "foreach [ 1 2 ] [ x -> ask patches [ if v > x [ set hydro hydro + x ] ] ]
         let k 3 ask patches [ set yield k * v ] run [ -> set g k ]",
    ),
    // Errors: a division by zero, a number too large, and inputs of another type, where
    // the closures say which primitive wanted them.
    ("", "ask patches [ set v 1 / (pxcor - pxcor) ]"),
    ("", "ask patches [ set v v + 1 set hydro 1e300 * (1e300 * (apdsi + 1)) ]"),
    ("", "ask patches [ if zone > 3 [ set v 1 ] ]"),
    ("", "ask patches [ set v v + 1 if zone [ set v 1 ] ]"),
    ("", "ask patches [ if apdsi > -10 and zone [ set v 1 ] ]"),
    ("", "ask patches [ if zone or apdsi > 0 [ set v 1 ] ]"),
    ("", "ask patches [ if not zone or apdsi > 0 [ set v 1 ] ]"),
    ("", "ask patches [ set v v + zone ]"),
    ("", "ask patches [ set hydro text - 1 ]"),
    ("", "ask patches [ if v > text [ set hydro 1 ] ]"),
    ("", "ask patches [ set v [ v ] of myself ]"),
    ("", "ask patches [ set pcolor [ 1 2 ] set hydro 2 ]"),
    ("", "ask patches [ set plabel v set hydro pcolor + plabel ]"),
    ("mix-numbers", "ask patches [ if apdsi >= 3.0 [ set yield 1 ] ]"),
    ("mix-numbers", "ask patches [ if apdsi = 3.0 or v != 2 [ set yield 1 ] set hydro v ]"),
    ("mix-numbers", "ask patches [ set v v * 2 ]"),
    ("mix-numbers", "ask patches [ set apdsi 4 set v pxcor ]"),
    ("mix", "set g count patches with [ zone > 3 and v > 1 ]"),
    ("", "set g count patches with [ v > 1 and zone ]"),
    ("", "ask turtles [ set g g + count patches with [ zone = [ color ] of myself or v > [ label ] of myself ] ]"),
    ("", "ask turtles [ ask patches with [ v / ([ t ] of myself - 1) > 1 ] [ set hydro 1 ] ]"),
    ("", "ask turtle 0 [ die ] ask turtles [ ask patches with [ v > [ t ] of turtle 0 ] [ set hydro 1 ] ]"),
    // Turtles: their own variables and the built-in numbers, a string, the patch they are on.
    (
        "",
        "ask turtles [
           if t > 1 [ set t t - 1 ]
           if tag = \"a\" [ set t t + 10 ]
           if tag != \"a23456789\" [ set size size + 0.5 ]
           set v v + t
           if pcolor = 55 and xcor > 0 [ set hydro heading / 2 + pxcor - pycor ]
           if zone = \"North\" or mz = \"Empty\" [ set yield who ]
         ]",
    ),
    (
        "",
        "ask turtles [
           ifelse who < 3 or color = 15 [ set size size + 1 ] [ set heading heading + xcor * ycor ]
           set pen-size abs (t - 2)
           (ifelse t = 0 [ set color 5 ] t = 1 [ set xcor xcor + 1 ] [ set ycor (- ycor) / 2 ])
           set pcolor color
         ]",
    ),
    // Slots that no longer match who numbers, and other values where numbers and strings
    // were.
    (
        "thin",
        "ask turtles [
           if tag = \"a\" [ set size 3 ]
           if xcor < 0 and tag != \"bb\" [ set tag 6 ]
           set heading who
         ]",
    ),
    ("thin", "ask turtles [ set pen-size 2 set t t * 2 ]"),
    ("thin", "ask turtles [ if t > 1 [ set size 2 ] ]"),
    // Turtles that die while a body runs: another's turn, and their own.
    (
        "",
        "ask turtles [
           if t > 1 [ ask one-of other turtles [ die ] ]
           set t t + 1
           if t > 3 [ set color 5 ]
         ]",
    ),
    ("", "ask turtles [ if t = 2 [ die ] set t t + 1 ]"),
    (
        "",
        "ask turtles [ ask turtles with [ t > [ t ] of myself ] [ die ] set t t + 1 set size t ]",
    ),
    ("", "ask turtles [ if t = 1 [ ask turtles [ die ] ] set t t + 1 ]"),
    // One body run by turtles and by patches.
    (
        "",
        "foreach (list turtles patches turtles) [ s ->
           ask s [ set v v + 1 if pcolor = 55 [ set hydro hydro + 2 ] ]
         ]",
    ),
    // `with` conditions on turtles, and parts kept for a walk.
    (
        "thin",
        "set g count turtles with [ size >= 1 and tag = \"a\" ]
         ask patches with [ pxcor = 0 ] [
           set v count turtles with [ xcor > [ pxcor ] of myself and color != [ pcolor ] of myself ]
         ]
         ask turtle 3 [ ask other turtles with [ who > [ who ] of myself + 2 ] [ set t t + [ t ] of myself ] ]",
    ),
    // Turtles' errors.
    ("", "ask turtles [ set t t + tag ]"),
    ("", "ask turtles [ if tag > 1 [ set t 0 ] ]"),
    ("", "ask turtles [ set t t + 1 set heading 1 / (t - t) ]"),
    ("", "ask turtles [ set xcor xcor + 5 set t t + 1 ]"),
    ("", "ask turtles [ set color [ 1 2 ] ]"),
    ("thin", "set g count turtles with [ t > 1 and tag = \"a\" ]"),
    ("thin", "ask turtles [ if t >= 2 or tag = \"a\" [ set size 2 ] ]"),
    // --- Whole procedures -----------------------------------------------------------------
    // Calls of commands and reporters, with numbers, calls and other values as inputs.
    ("", "bump 3 bump double 4 bump-if 5 2 bump-if 5 1000 bump double double g"),
    ("", "set g double (fact 3) + half-of 5 set text all-of g \"-\" (double 2)"),
    ("", "greet \"a\" 2 greet g g / 4 greet turtles one-of [ 1 ]"),
    // Loops and locals: `while`, `repeat`, `let`, `set`, recursion, `report` from a loop.
    ("", "set g sum-to 10 + sum-to 0"),
    ("", "set g fact 6"),
    ("", "set g fib 12"),
    ("", "set g sum-rec 300"),
    ("", "set g first-over 90"),
    ("", "spin-up spin-up"),
    ("set g 50", "count-down 3 count-down 100"),
    ("", "set g 3 count-down g * 2"),
    // Procedures run by turtles, by patches, by a turtle on its patch, and by the observer.
    ("", "ask turtles [ wander ]"),
    ("", "ask turtles [ wander wander ] ask turtles [ wander ]"),
    ("", "ask patches [ grow 2 ]"),
    ("", "ask patches [ grow pxcor ] ask turtles [ grow t ]"),
    ("", "ask turtles [ touch ] ask patches [ touch ]"),
    ("", "ask patches [ copy-var ]"),
    ("mix", "ask patches [ copy-var ]"),
    ("", "ask patches [ if bigger? v 2 [ set hydro double v ] set yield my-v set mz my-zone ]"),
    ("", "ask patches [ set hydro truth seen? set yield truth v set zone truth mz ]"),
    ("", "wander"),
    ("", "grow 1"),
    ("", "touch"),
    // True or false: variables, locals, globals, as conditions and as values.
    ("", "flags"),
    ("set g 500", "flags"),
    ("", "ask patches [ truths ]"),
    ("mix-truths", "ask patches [ truths ]"),
    ("", "ask turtles [ if ok? [ set size 2 ] set ok? t > 1 if not ok? [ set t 0 ] ]"),
    ("mix-truths", "ask turtles [ if ok? [ set size 2 ] ]"),
    ("", "set flag? 3 flags"),
    ("", "ask patches [ if flag? or v > 3 [ set hydro 1 ] ] set flag? 7 ask patches [ if v > 3 and flag? [ set hydro 2 ] ]"),
    // Locals and globals that hold other values than numbers.
    ("", "mixed"),
    ("", "glob"),
    ("", "set text 1 set g text + 1 set text \"a\" set g g + text"),
    // Links' and breeds' own variables.
    ("tie-up", "ask links [ stretch ]"),
    ("tie-up", "ask links [ stretch set weight weight + thickness ]"),
    ("", "ask wolves [ starve ] ask sheep [ starve set wool wool - hunger ]"),
    ("", "ask turtles [ starve ]"),
    ("", "ask wolves [ set wool 3 ]"),
    ("", "ask sheep [ set hunger hunger + wool * 2 if wool > hunger [ set wool 0 ] ]"),
    // Numbers from the engine's functions: `sin`, `cos`, `sqrt`, `random-float`.
    ("", "ask turtles [ trig ]"),
    ("", "ask turtles [ set size sqrt (xcor - 100) ]"),
    ("", "ask turtles [ set t t + random-float 3 - random-float size ]"),
    // Agents that die in a procedure, and `stop` in one.
    ("", "ask turtles [ maybe-die set size 2 ]"),
    ("", "ask turtles [ bump-if 1 3 set t 9 ]"),
    ("", "ask turtles [ ask other turtles [ if t = 0 [ die ] ] wander ]"),
    // A local read in an `ask` inside a loop, and locals an anonymous procedure sets.
    ("", "loopy"),
    ("", "with-lambda"),
    // Locals kept in registers: across statements left to closures, in loops, as inputs and
    // results; written to their slots for a comparison's closure; and those that stay in
    // slots because a closure reads them or they come to hold another value.
    ("", "ask patches [ keep-across ]"),
    ("", "ask patches [ read-in-ask ]"),
    ("", "turns-text"),
    ("", "count-up 4 count-up g"),
    ("", "count-up text"),
    ("", "set g triangle 5 + triangle 20 + triangle 0"),
    ("", "set g collatz 6"),
    ("", "ask patches [ set hydro triangle v ]"),
    ("", "ask patches [ if same-as-zone? v [ set hydro 1 ] ]"),
    ("mix", "ask patches [ if same-as-zone? v [ set hydro 1 ] ]"),
    ("", "ask patches [ set yield yield + 1 if odd-compare v [ set hydro 1 ] ]"),
    ("", "set g triangle text"),
    ("", "set g triangle (list 1)"),
    // Errors in procedures: where they come from must not change what ran before.
    ("", "set g no-report 500 set g no-report 5"),
    ("", "set text pick 1 set g pick 5"),
    ("", "set g 1 + pick 5"),
    ("", "set g double text"),
    ("", "bump text"),
    ("", "greet text 1 / (g - g)"),
    ("", "greet (list g) double text"),
    ("", "careful careful"),
    ("", "bad-while"),
    ("", "bad-repeat"),
    ("", "ask patches [ repeat v [ set hydro hydro + 1 / (v - 2) ] ]"),
    ("", "ask turtles [ repeat 5 [ set t t + 1 if t > 4 [ stop ] ] set size 3 ]"),
    ("", "set g fact text"),
    ("", "ask patches [ set hydro double zone ]"),
    ("", "ask patches [ set hydro half-of v / (pxcor - pxcor) ]"),
    ("", "ask turtles [ set t fact t + pick t ]"),
    // `ask`'s loop with the block as machine code: patches, turtles, breeds and links; members
    // that stop, die, kill those after them or hatch; an error part of the way; asks inside
    // asks, of one agent and of many; and turtles' columns packed while they are walked.
    ("", "ask patches [ set v v + 1 ] ask turtles [ set t t + 1 ] ask wolves [ set hunger hunger + t ]"),
    ("tie-up", "ask links [ set weight weight + 1 ] ask links [ if weight > 3 [ stop ] set weight 0 ]"),
    ("thin", "ask turtles [ set size size + 1 set t t + 1 ]"),
    ("", "ask turtles [ if t > 1 [ stop ] set t t + 5 ]"),
    ("", "ask turtles [ if t = 2 [ die ] set t t + 1 ]"),
    ("", "ask turtles [ cull ] ask turtles [ set t t + 1 ]"),
    ("", "ask turtles [ if t = 1 [ ask other turtles with [ t = 2 ] [ die ] ] set size size + 1 ]"),
    ("", "ask patches [ set yield 1 set hydro 1 / (v - 2) set yield 2 ]"),
    ("", "ask patches [ ask turtles-here [ set t t + v ] set hydro count turtles-here ]"),
    ("", "ask turtles [ ask patch-here [ set v v + 1 ] set t t + 1 ]"),
    ("", "ask turtles with [ t > 1 ] [ set t t - 1 ] ask n-of 5 patches [ set v 9 ]"),
    ("crowd", "ask turtles [ if t < 3 [ die ] ] ask turtles [ hatch 2 [ set t 1 ] set t t + 1 ] ask turtles [ set t t + who ]"),
    ("crowd", "ask turtles [ ifelse t < 2 [ die ] [ hatch 1 [ set t 0 ] ] set size size + 0.5 ]"),
    ("", "ask turtles [ ask turtles [ set t t + 1 ] set size size + t ]"),
    // `of` with a reporter as machine code: numbers, true or false, other values, calls;
    // each kind of agent, one agent and many; and what ends it part of the way.
    ("", "set text [ v * 2 + pxcor ] of patches"),
    ("", "set text [ t + size ] of turtles set g sum [ t * 2 ] of turtles"),
    ("", "set text [ v > 2 ] of patches set g [ v > 2 and seen? ] of patches"),
    ("mix-truths", "set text [ v > 2 and seen? ] of patches"),
    ("mix-numbers", "set g 1 set text [ v * 2 ] of patches set g 2"),
    ("", "set text [ double t ] of turtles set g [ pick t ] of turtles"),
    ("thin", "set g 1 set text [ t * 2 ] of turtles set g 2"),
    ("", "set text [ hunger + 1 ] of wolves set g [ wool * hunger ] of sheep"),
    ("tie-up", "set text [ weight * 2 ] of links"),
    ("", "set text [ v * 2 ] of patch 0 0 set g [ t + 1 ] of turtle 3"),
    ("", "ask turtles [ set size [ v + 1 ] of patch-here ]"),
    ("", "ask patches [ set hydro sum [ t + 1 ] of turtles-here ]"),
    ("", "ask patches [ set hydro count wolves-on turtles-here ]"),
    ("", "ask turtles [ set t count wolves-on other turtles in-radius 5 + random 3 ]"),
    ("", "ask sheep-on turtles with [ t > 1 ] [ set t t + random 5 ]"),
    ("", "set text [ v / (pxcor - 2) ] of patches"),
    ("", "set text [ no-report v ] of patches"),
    ("", "set text [ my-v + g ] of patches set g \"x\" set text [ my-v + g ] of patches"),
    ("", "set text [ t * 3 ] of turtles with [ t > 0 ] set g [ v + 1 ] of (patch-set patch 0 0 patch 1 1)"),
    ("", "let w turtle 3 ask w [ die ] set text [ t * 2 ] of w"),
    ("", "set text [ bump-and-v ] of patches"),
    ("", "set text [ killer ] of turtles"),
    ("", "ask turtles [ set size sum [ v + [ t ] of myself ] of neighbors ]"),
    ("", "ask patch 0 0 [ set hydro count patches with [ [ v + [ v ] of myself ] of patch-at 1 0 > 3 ] ]"),
    ("", "set text [ zone-or-v ] of patches set g [ biggish? ] of patches"),
    ("", "ask patches [ set hydro sum [ v-plus 1 ] of neighbors4 ]"),
    // Procedures called from machine code: with no inputs and with numbers; with and without
    // a frame; ones that stop, fail, call themselves and each other; reporters of numbers,
    // of true or false and of other values; and inputs that aren't numbers.
    ("", "ask patches [ step-v step-v ]"),
    ("", "ask patches [ step-by 2 step-by v step-by pxcor ]"),
    ("", "ask patches [ step-let step-list ]"),
    ("", "ask patches [ step-stop step-stop set hydro 5 ]"),
    ("", "ask patches [ step-deep v ]"),
    ("", "ask patches [ even-step v + 1 ]"),
    ("", "ask patches [ set hydro v-plus 3 + v-plus v ]"),
    ("", "ask turtles [ set size t-twice + double t ]"),
    ("", "ask patches [ if biggish? [ set hydro 1 ] set seen? biggish? ]"),
    ("mix-numbers", "ask patches [ set yield 1 step-by v set yield 2 ]"),
    ("", "ask patches [ step-by zone ]"),
    ("", "ask patches [ set hydro v-plus mz ]"),
    ("", "ask patches [ set zone zone-or-v ]"),
    ("", "ask patches [ set yield 1 set hydro no-report v set yield 2 ]"),
    ("", "ask patches [ set hydro fact v + fib v + sum-rec v ]"),
    ("", "ask patches [ set yield 1 boom set yield 2 ]"),
    ("", "ask patches [ step-by 1 / (v - 2) ]"),
    ("", "ask patches [ chain-1 ]"),
    ("", "chain-1 step-v step-by 3 set g v-plus 1 + scaled 2"),
    ("", "ask patches [ shout v shout zone ] shout 5 shout (list 1)"),
    ("", "ask patches [ set hydro scaled v + scaled 2 ]"),
    ("", "ask patches [ step-by bump-and-v step-by bump-and-v + mz ]"),
    ("", "ask turtles [ maybe-die step-v wander ]"),
    ("", "ask patches [ set hydro sum-to v + triangle v ]"),
    ("", "ask turtles [ bump t bump-if t 30 set t first-over t ]"),
    // A comparison as a value, worked out with no branch: set, reported, and in an `of`;
    // with a side that isn't a number, which its closure compares or refuses.
    ("", "ask patches [ set seen? v > 2 ] set text [ v != 2 ] of patches set flag? g >= 2"),
    ("mix", "set text [ v = zone ] of patches set g [ zone != mz ] of patches"),
    ("", "ask patches [ set yield 1 set seen? v > mz set yield 2 ]"),
    ("mix-numbers", "set g 1 set text [ v <= 3 ] of patches set g 2"),
    ("", "ask patches [ set seen? odd-compare v set hydro v-plus 1 ]"),
    ("", "ask turtles [ set ok? t-twice > size + 1 ] set text [ biggish? ] of patches"),
    // Procedures that keep their inputs in slots, where closures read them, called from
    // machine code with numbers and with other values.
    ("", "ask patches [ peek 1 0 peek -1 0 peek 0 1 peek 0 -1 ]"),
    ("mix-numbers", "ask patches [ set hydro 1 peek 1 0 set hydro 2 ]"),
    ("", "ask patches [ greet v pxcor set mz spell v 2 set zone spell zone 1 ]"),
    ("", "ask patches [ peek v 0 peek zone 0 ]"),
    ("", "ask turtles [ peek 1 1 set tag spell t who ]"),
    // Procedures that run without a frame, called from machine code, whose comparisons go
    // to their closures, which read the locals from a frame made for the call.
    ("", "ask patches [ set seen? same-as-zone? v set hydro v-plus 2 + scaled 3 ]"),
    ("mix", "ask patches [ set seen? same-as-zone? v set yield triangle v ]"),
    ("", "ask patches [ set hydro 1 set seen? odd-compare v set hydro 2 ]"),
    ("", "set text [ same-as-zone? pxcor ] of patches set g [ scaled v + collatz 3 ] of patches"),
];

/// A model's code and the cases run in it: what to run before each (after `setup-state`),
/// the command, and the code the command runs, for a failure's report.
struct Suite {
    code: String,
    cases: Vec<(String, String, String)>,
}

/// The cases written above, each a procedure.
fn written() -> Suite {
    let procedures: String = CASES
        .iter()
        .enumerate()
        .map(|(i, (_, body))| format!("to case{i} {body} end\n"))
        .collect();
    Suite {
        code: format!("{STATE}\n{procedures}"),
        cases: CASES
            .iter()
            .enumerate()
            .map(|(i, (prepare, body))| (prepare.to_string(), format!("case{i}"), body.to_string()))
            .collect(),
    }
}

/// The suite this process runs: the written cases, or with `LOGOS_JIT_SUITE=random:SEED`
/// procedures generated from that seed ([`random`]).
fn suite() -> &'static Suite {
    static SUITE: std::sync::OnceLock<Suite> = std::sync::OnceLock::new();
    SUITE.get_or_init(|| match std::env::var("LOGOS_JIT_SUITE") {
        Ok(name) if name.starts_with("random:") => random(name[7..].parse().unwrap()),
        _ => written(),
    })
}

fn model_of(code: &str, wraps: bool) -> Result<Model, String> {
    let topology = Topology::new((-3, 3), (-2, 2), wraps, wraps).unwrap();
    Model::new(language(), &[code], &Interface::default(), topology, 0).map_err(|e| e.to_string())
}

fn model(wraps: bool) -> Model {
    let code = &suite().code;
    model_of(code, wraps).unwrap_or_else(|e| panic!("the code doesn't compile: {e}\n{code}"))
}

// --- Generated programs -------------------------------------------------------------------

/// Numbers that are the same in every process (xorshift64).
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

/// Who runs a generated procedure.
#[derive(Clone, Copy, PartialEq)]
enum Runner {
    Observer,
    Turtle,
    Patch,
    Link,
}

/// Writes procedures out of the shapes machine code compiles, the values it reads in place
/// and the ones it hands back to the engine, with enough of other types among them that
/// reads miss and errors happen. Loops are bounded and nothing recurses, so every procedure
/// ends.
struct Maker {
    dice: Dice,
    runner: Runner,
    /// The locals in scope that code may read and set, and the loop counters it may only read.
    locals: Vec<String>,
    counters: Vec<String>,
    names: usize,
    /// The reporters and commands generated so far that call no generated procedure, which
    /// later ones may call: so no call is more than two deep, and every run is short.
    reporters: Vec<usize>,
    commands: Vec<(usize, Runner)>,
    reporter: bool,
    /// Whether the procedure being written calls a generated one.
    calls: bool,
}

impl Maker {
    fn name(&mut self) -> String {
        self.names += 1;
        format!("x{}", self.names)
    }

    /// One of the runner's variables that holds a number (now and then one that doesn't).
    fn variable(&mut self) -> String {
        let odd = self.dice.chance(2);
        match self.runner {
            Runner::Observer => self.dice.pick(&["g", "g", "max-pxcor"]).into(),
            Runner::Turtle if odd => self.dice.pick(&["tag", "zone", "ok?", "label"]).into(),
            Runner::Turtle => self
                .dice
                .pick(&[
                    "t", "t", "size", "xcor", "ycor", "heading", "color", "who", "v", "pxcor",
                    "apdsi", "pen-size", "pcolor", "hydro",
                ])
                .into(),
            Runner::Patch if odd => self.dice.pick(&["zone", "mz", "seen?", "plabel"]).into(),
            Runner::Patch => self
                .dice
                .pick(&[
                    "v", "v", "apdsi", "hydro", "yield", "pxcor", "pycor", "pcolor",
                ])
                .into(),
            Runner::Link => self
                .dice
                .pick(&["weight", "weight", "thickness", "g"])
                .into(),
        }
    }

    /// The reporter of an `of` and the agents it is of: what each of them works out from
    /// its own variables, the caller's locals and the globals, a number or (when `truths`)
    /// now and then true or false. Whether there is one agent or a set of them.
    fn of_reporter(&mut self, truths: bool) -> (String, &'static str, bool) {
        let (runner, sets): (Runner, &[(&'static str, bool)]) = if self.dice.chance(50) {
            (
                Runner::Patch,
                &[
                    ("patches", false),
                    ("patches with [ v > 1 ]", false),
                    ("(patch-set patch 0 0 patch 1 1)", false),
                    ("patch 0 0", true),
                ],
            )
        } else {
            (
                Runner::Turtle,
                &[
                    ("turtles", false),
                    ("wolves", false),
                    ("turtles with [ t > 1 ]", false),
                    ("turtle 2", true),
                ],
            )
        };
        let (set, one) = sets[self.dice.below(sets.len())];
        let outer = std::mem::replace(&mut self.runner, runner);
        let inner = if truths && self.dice.chance(20) {
            self.truth(1)
        } else {
            self.number(1)
        };
        self.runner = outer;
        (inner, set, one)
    }

    fn number(&mut self, depth: usize) -> String {
        if depth == 0 || self.dice.chance(35) {
            return match self.dice.below(10) {
                0..=2 => self
                    .dice
                    .pick(&["0", "1", "2", "3", "-1", "0.5", "-2.5", "7", "100"])
                    .into(),
                3 if self.dice.chance(8) => self.dice.pick(&["1e200", "text", "\"a\""]).into(),
                3..=5 if !self.locals.is_empty() || !self.counters.is_empty() => {
                    let all: Vec<&String> = self.locals.iter().chain(&self.counters).collect();
                    all[self.dice.below(all.len())].clone()
                }
                6 => "g".into(),
                _ => self.variable(),
            };
        }
        let a = self.number(depth - 1);
        match self.dice.below(22) {
            0..=3 => format!("({a} + {})", self.number(depth - 1)),
            4..=6 => format!("({a} - {})", self.number(depth - 1)),
            7..=9 => format!("({a} * {})", self.number(depth - 1)),
            // Mostly by a number that isn't 0, so most runs go on.
            10..=11 if self.dice.chance(75) => {
                format!("({a} / (abs {} + 1))", self.number(depth - 1))
            }
            10..=11 => format!("({a} / {})", self.number(depth - 1)),
            12 => format!("(- {a})"),
            13 => format!("abs {a}"),
            14 if self.dice.chance(75) => format!("sqrt abs {a}"),
            14 => format!("sqrt {a}"),
            15 => format!("{} {a}", self.dice.pick(&["sin", "cos"])),
            16 => format!("random-float {a}"),
            17 => format!(
                "{} {a}",
                self.dice
                    .pick(&["double", "half-of", "double", "truth", "half-of", "pick"])
            ),
            18 if !self.reporters.is_empty() && !(self.reporter && self.calls) => {
                let r = self.reporters[self.dice.below(self.reporters.len())];
                self.calls = true;
                format!("(rgen{r} {a} {})", self.number(depth - 1))
            }
            19 => self
                .dice
                .pick(&[
                    "count turtles",
                    "random 3",
                    "count patches with [ v > 1 ]",
                    "length (word text 1)",
                ])
                .into(),
            20 => format!("(([ v ] of patch 0 0) + {a})"),
            21 if self.dice.chance(60) => match self.of_reporter(false) {
                (inner, set, true) => format!("(([ {inner} ] of {set}) + {a})"),
                (inner, set, false) => format!("(sum [ {inner} ] of {set} + {a})"),
            },
            _ => format!("({a} + 1)"),
        }
    }

    fn truth(&mut self, depth: usize) -> String {
        if depth == 0 || self.dice.chance(60) {
            let (a, b) = (self.number(depth.min(1)), self.number(depth.min(1)));
            return match self.dice.below(16) {
                0..=7 => format!(
                    "{a} {} {b}",
                    self.dice.pick(&["=", "!=", "<", ">", "<=", ">="])
                ),
                8 => self.dice.pick(&["true", "false", "flag?"]).into(),
                9 if self.runner == Runner::Turtle => self
                    .dice
                    .pick(&[
                        "ok?",
                        "tag = \"a\"",
                        "tag != \"bb\"",
                        "zone = \"North\"",
                        "seen?",
                    ])
                    .into(),
                9 | 10 if self.runner == Runner::Patch => self
                    .dice
                    .pick(&[
                        "seen?",
                        "zone = \"North\"",
                        "mz != \"Empty\"",
                        "\"Mid\" = zone",
                    ])
                    .into(),
                11 => format!("bigger? {a} {b}"),
                12 if self.dice.chance(20) => a,
                13 => "any? turtles with [ t > 2 ]".into(),
                _ => format!("{a} < {b}"),
            };
        }
        let a = self.truth(depth - 1);
        match self.dice.below(3) {
            0 => format!("(({a}) and ({}))", self.truth(depth - 1)),
            1 => format!("(({a}) or ({}))", self.truth(depth - 1)),
            _ => format!("(not ({a}))"),
        }
    }

    fn block(&mut self, depth: usize, most: usize) -> String {
        let (locals, counters) = (self.locals.len(), self.counters.len());
        let n = 1 + self.dice.below(most);
        let text: Vec<String> = (0..n).map(|_| self.statement(depth)).collect();
        self.locals.truncate(locals);
        self.counters.truncate(counters);
        text.join(" ")
    }

    /// A variable of the runner's that code may set.
    fn settable(&mut self) -> (&'static str, bool) {
        let truth = self.dice.chance(12);
        let name = match (self.runner, truth) {
            (Runner::Observer, true) | (Runner::Link, true) => "flag?",
            (Runner::Observer, false) => self.dice.pick(&["g", "g", "text"]),
            (Runner::Turtle, true) => "ok?",
            (Runner::Turtle, false) => self.dice.pick(&[
                "t", "t", "size", "heading", "color", "v", "hydro", "pen-size", "g",
            ]),
            (Runner::Patch, true) => "seen?",
            (Runner::Patch, false) => self
                .dice
                .pick(&["v", "v", "apdsi", "hydro", "yield", "pcolor", "g"]),
            (Runner::Link, false) => self.dice.pick(&["weight", "weight", "thickness", "g"]),
        };
        (name, truth)
    }

    fn statement(&mut self, depth: usize) -> String {
        match self.dice.below(if depth == 0 { 12 } else { 20 }) {
            0..=1 => {
                let value = if self.dice.chance(8) {
                    self.truth(1)
                } else {
                    self.number(2)
                };
                let name = self.name();
                self.locals.push(name.clone());
                format!("let {name} {value}")
            }
            2..=3 if !self.locals.is_empty() => {
                let name = self.locals[self.dice.below(self.locals.len())].clone();
                let value = if self.dice.chance(6) {
                    self.dice
                        .pick(&["text", "(g > 1)", "one-of [ 1 2 ]"])
                        .into()
                } else {
                    self.number(2)
                };
                format!("set {name} {value}")
            }
            2..=7 => {
                let (name, truth) = self.settable();
                let value = if truth { self.truth(1) } else { self.number(2) };
                format!("set {name} {value}")
            }
            8 => format!("bump {}", self.number(1)),
            9 => match self.runner {
                Runner::Observer => "ask one-of patches [ set v v + 1 ]".into(),
                Runner::Turtle => self
                    .dice
                    .pick(&[
                        "rt 15",
                        "fd 0.3",
                        "set label t",
                        "ask patch-here [ set hydro 1 ]",
                    ])
                    .into(),
                Runner::Patch => self
                    .dice
                    .pick(&["set plabel v", "set text (word text 1)"])
                    .into(),
                Runner::Link => "set label weight".into(),
            },
            10 if !self.commands.is_empty() => {
                let (i, runner) = self.commands[self.dice.below(self.commands.len())];
                if runner == self.runner || runner == Runner::Observer {
                    self.calls = true;
                    format!("gen{i}")
                } else {
                    format!("bump {}", self.number(1))
                }
            }
            // The values in the order `of` visits the agents.
            11 if self.dice.chance(50) => {
                let (inner, set, _) = self.of_reporter(true);
                format!("set text [ {inner} ] of {set}")
            }
            10..=11 => {
                let (name, _) = self.settable();
                format!("set {name} {}", self.number(1))
            }
            12..=14 => format!("if {} [ {} ]", self.truth(2), self.block(depth - 1, 3)),
            15..=16 => format!(
                "ifelse {} [ {} ] [ {} ]",
                self.truth(2),
                self.block(depth - 1, 2),
                self.block(depth - 1, 2)
            ),
            17 => {
                let count = if self.dice.chance(70) {
                    self.dice.pick(&["0", "1", "2", "3", "2.7"]).to_string()
                } else {
                    format!("(1 + random-float 2 + abs {} * 0)", self.number(0))
                };
                format!("repeat {count} [ {} ]", self.block(depth - 1, 3))
            }
            18 => {
                let counter = self.name();
                let most = 1 + self.dice.below(5);
                let condition = self.truth(1);
                let before = self.counters.len();
                self.counters.push(counter.clone());
                let body = self.block(depth - 1, 3);
                self.counters.truncate(before);
                // The counter stays in scope after the loop, read only.
                self.counters.push(counter.clone());
                format!(
                    "let {counter} 0 while [ {counter} < {most} and {condition} ] \
                     [ set {counter} {counter} + 1 {body} ]"
                )
            }
            _ if self.reporter => format!("if {} [ report {} ]", self.truth(1), self.number(2)),
            _ => format!("if {} [ stop ]", self.truth(1)),
        }
    }
}

/// A suite of generated procedures: reporters any agent may call, then commands for the
/// observer, turtles, patches and links, each run as a case. A procedure the compiler
/// refuses is left out, the same in every process.
fn random(seed: u64) -> Suite {
    let mut maker = Maker {
        dice: Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1),
        runner: Runner::Observer,
        locals: Vec::new(),
        counters: Vec::new(),
        names: 0,
        reporters: Vec::new(),
        commands: Vec::new(),
        reporter: false,
        calls: false,
    };
    let count: usize = std::env::var("LOGOS_JIT_RANDOM")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(160);
    let mut code = format!("{STATE}\n");
    let mut cases = Vec::new();
    let compiles =
        |code: &str, procedure: &str| model_of(&format!("{code}\n{procedure}"), true).is_ok();
    // Reporters, which read only their inputs, their locals and the globals.
    maker.reporter = true;
    for i in 0..count / 8 {
        maker.locals = vec!["a".into(), "b".into()];
        maker.counters.clear();
        maker.calls = false;
        let body = maker.block(2, 4);
        let result = maker.number(2);
        let procedure = format!("to-report rgen{i} [ a b ] {body} report {result} end\n");
        if compiles(&code, &procedure) {
            code.push_str(&procedure);
            if !maker.calls {
                maker.reporters.push(i);
            }
        }
    }
    maker.reporter = false;
    let mut made = 0;
    while made < count {
        made += 1;
        maker.runner = match maker.dice.below(10) {
            0..=1 => Runner::Observer,
            2..=5 => Runner::Turtle,
            6..=8 => Runner::Patch,
            _ => Runner::Link,
        };
        maker.locals.clear();
        maker.counters.clear();
        maker.calls = false;
        let body = maker.block(3, 5);
        let i = made;
        let procedure = format!("to gen{i} {body} end\n");
        if !compiles(&code, &procedure) {
            continue;
        }
        code.push_str(&procedure);
        if !maker.calls {
            maker.commands.push((i, maker.runner));
        }
        let (prepare, command) = match maker.runner {
            Runner::Observer => ("", format!("gen{i}")),
            Runner::Turtle => (
                maker.dice.pick(&["", "", "thin", "mix-truths", "mix"]),
                format!("ask turtles [ gen{i} ]"),
            ),
            Runner::Patch => (
                maker
                    .dice
                    .pick(&["", "", "mix", "mix-numbers", "mix-truths"]),
                format!("ask patches [ gen{i} ]"),
            ),
            Runner::Link => ("tie-up", format!("ask links [ gen{i} ]")),
        };
        cases.push((prepare.to_string(), command, procedure));
    }
    Suite { code, cases }
}

/// What running the commands gives: whether they failed and how, then the state.
fn outcome(m: &mut Model, prepare: &str, commands: &str) -> String {
    m.run(&format!("random-seed 11 setup-state {prepare}"))
        .unwrap_or_else(|e| panic!("{prepare}: {e}"));
    let ran = match m.run(commands) {
        Ok(_) => "ran".to_string(),
        Err(e) => format!("error: {e}"),
    };
    let state = match m.report(DUMP) {
        Ok(v) => logos_engine_native::dump::dump(m.world(), &v, true),
        Err(e) => panic!("the state: {e}"),
    };
    format!("{ran}\n{state}")
}

/// Every case's outcome in this process, as its environment says to run them:
/// `LOGOS_JIT_RUNS` times each (the last is kept), waiting for the compiling thread in
/// between, in parallel mode when `LOGOS_JIT_PARALLEL` names a mode and a number of threads.
fn outcomes() -> Vec<String> {
    let runs: usize = std::env::var("LOGOS_JIT_RUNS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let parallel = std::env::var("LOGOS_JIT_PARALLEL").ok().map(|v| {
        let (mode, threads) = v.split_once(':').expect("a mode and a number of threads");
        Parallel {
            threads: threads.parse().unwrap(),
            min_agents: 1,
            mode: if mode == "exact" {
                ParallelMode::Exact
            } else {
                ParallelMode::Fast
            },
        }
    });
    let mut all = Vec::new();
    for wraps in [true, false] {
        let mut m = model(wraps);
        // The host's switch, in place of `LOGOS_JIT`.
        if std::env::var_os("LOGOS_JIT_SET").is_some() {
            m.set_jit(true).unwrap();
            assert!(m.jit_report().is_some());
        }
        if let Some(p) = parallel {
            m.set_parallel(Some(p)).unwrap();
        }
        for (prepare, command, _) in &suite().cases {
            let mut last = String::new();
            for _ in 0..runs {
                last = outcome(&mut m, prepare, command);
                logos_engine_native::closure::jit_wait_idle();
            }
            all.push(last);
        }
    }
    all
}

/// What separates one case's outcome from the next in a child's file.
const BREAK: &str = "\n\u{1}\n";

/// As a child process: writes every case's outcome to the file `LOGOS_JIT_OUT` names, and how
/// much machine code was made.
#[test]
fn child_writes_its_outcomes() {
    let Some(path) = std::env::var_os("LOGOS_JIT_OUT") else {
        return;
    };
    with_big_stack(move || {
        let all = outcomes();
        let made = logos_engine_native::closure::jit_stats();
        let made = format!("{} {} {}", made.functions, made.direct, made.reporters);
        std::fs::write(path, format!("{made}{BREAK}{}", all.join(BREAK))).unwrap();
    });
}

/// Runs this test program again as a child with this environment, for `test`: what it wrote.
fn child(test: &str, name: &str, env: &[(&str, &str)]) -> String {
    let out = std::env::temp_dir().join(format!("logos-jit-{}-{name}.txt", std::process::id()));
    let _ = std::fs::remove_file(&out);
    // Where the tests are built for another processor and run by an emulator, the system
    // can't start this program again by itself: `LOGOS_TEST_RUNNER` names what runs it, with
    // that program's own inputs first (`qemu-aarch64 -L /usr/aarch64-linux-gnu`).
    let exe = std::env::current_exe().unwrap();
    let runner = std::env::var("LOGOS_TEST_RUNNER").unwrap_or_default();
    let mut words = runner.split_whitespace();
    let mut command = match words.next() {
        Some(program) => {
            let mut command = std::process::Command::new(program);
            command.args(words).arg(&exe);
            command
        }
        None => std::process::Command::new(&exe),
    };
    command
        .args(["--exact", test, "--test-threads", "1"])
        .env("LOGOS_JIT_OUT", &out);
    for name in [
        "LOGOS_JIT",
        "LOGOS_NATIVE_CLOSURES",
        "LOGOS_JIT_WARM",
        "LOGOS_JIT_SYNC",
        "LOGOS_JIT_RUNS",
        "LOGOS_JIT_PARALLEL",
        "LOGOS_JIT_SUITE",
        "LOGOS_JIT_SET",
    ] {
        command.env_remove(name);
    }
    // Every body with anything to compile is compiled, however little, so each shape is run
    // as machine code; as shipped, a body with one such part stays closures.
    command.env("LOGOS_JIT_LEAST", "1");
    command.envs(env.iter().copied());
    let ran = command.output().unwrap();
    assert!(
        ran.status.success(),
        "the child {name} failed:\n{}\n{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    let wrote = std::fs::read_to_string(&out)
        .unwrap_or_else(|e| panic!("the child {name} wrote nothing: {e}"));
    let _ = std::fs::remove_file(&out);
    wrote
}

/// A child's outcomes, and how many functions it compiled to machine code: all of them,
/// the procedures among them that machine code can call directly, and the reporters of `of`.
fn outcomes_and_counts(name: &str, env: &[(&str, &str)]) -> (Vec<String>, [u64; 3]) {
    let wrote = child("child_writes_its_outcomes", name, env);
    let mut parts = wrote.split(BREAK);
    let mut made = parts.next().unwrap().split(' ').map(|n| n.parse().unwrap());
    let made = std::array::from_fn(|_| made.next().unwrap());
    (parts.map(str::to_string).collect(), made)
}

/// A child's outcomes, and how many functions it compiled to machine code.
fn outcomes_of(name: &str, env: &[(&str, &str)]) -> (Vec<String>, u64) {
    let (outcomes, [made, _, _]) = outcomes_and_counts(name, env);
    (outcomes, made)
}

const TREE: &[(&str, &str)] = &[("LOGOS_NATIVE_CLOSURES", "0")];
/// Where machine code is on for a model that isn't told (`closure/jit/layout.rs`).
const ON_BY_DEFAULT: bool = cfg!(all(
    any(target_arch = "x86_64", target_arch = "aarch64"),
    any(target_os = "windows", target_os = "linux")
));
/// The closures alone: machine code, which is on by default on some machines, turned off.
const CLOSURES: &[(&str, &str)] = &[("LOGOS_NATIVE_CLOSURES", "1"), ("LOGOS_JIT", "0")];
/// Machine code made on the thread running the model, the first time each body runs.
const AT_ONCE: &[(&str, &str)] = &[
    ("LOGOS_NATIVE_CLOSURES", "1"),
    ("LOGOS_JIT", "1"),
    ("LOGOS_JIT_WARM", "0"),
    ("LOGOS_JIT_SYNC", "1"),
];

fn compare_in(suite: &Suite, what: &str, got: &[String], want: &[String]) {
    assert_eq!(got.len(), want.len(), "{what}: how many cases ran");
    let cases = suite.cases.len();
    let mut wrong = Vec::new();
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        if g != w {
            let (prepare, command, body) = &suite.cases[i % cases];
            let first = |s: &str| s.lines().next().unwrap_or_default().to_string();
            wrong.push(format!(
                "case {} ({}), after `{prepare}`: {command}: {body}\n  got:  {}\n  want: {}{}",
                i % cases,
                if i < cases { "wrapping" } else { "no wrapping" },
                first(g),
                first(w),
                if first(g) == first(w) {
                    "\n  (the states differ)"
                } else {
                    ""
                },
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{what}: {} cases differ\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

fn compare(what: &str, got: &[String], want: &[String]) {
    compare_in(&written(), what, got, want);
}

#[test]
fn machine_code_gives_what_the_tree_gives() {
    let (tree, none) = outcomes_of("tree", TREE);
    assert_eq!(none, 0, "the tree's run made machine code");
    let (closures, none) = outcomes_of("closures", CLOSURES);
    assert_eq!(none, 0, "the closures' run made machine code");
    compare("the closures against the tree", &closures, &tree);
    let (jit, [made, direct, reporters]) = outcomes_and_counts("at-once", AT_ONCE);
    compare("machine code against the tree", &jit, &tree);
    if cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
        assert!(
            made >= 150,
            "only {made} functions were compiled to machine code"
        );
        // The cases for calls between procedures and for `of` ran what they are for.
        assert!(
            direct >= 40,
            "only {direct} procedures can be called directly from machine code"
        );
        assert!(
            reporters >= 40,
            "only {reporters} reporters of `of` were compiled"
        );
    }
    // As Logos ships, with neither `LOGOS_JIT` nor `LOGOS_NATIVE_CLOSURES` set and no host
    // that says: machine code where it is on by default, the tree elsewhere.
    let as_shipped = [("LOGOS_JIT_WARM", "0"), ("LOGOS_JIT_SYNC", "1")];
    let (jit, made) = outcomes_of("as-shipped", &as_shipped);
    compare("a model that isn't told against the tree", &jit, &tree);
    if ON_BY_DEFAULT {
        assert!(
            made >= 150,
            "only {made} functions were compiled for a model that wasn't told"
        );
    } else {
        assert_eq!(made, 0, "machine code is off here unless a host asks");
    }
    // Turned on by the host for each model (`Model::set_jit`), from the tree: where machine
    // code is off until asked for, which `LOGOS_JIT=0` makes every machine.
    let by_setting = [
        ("LOGOS_JIT", "0"),
        ("LOGOS_JIT_SET", "1"),
        ("LOGOS_JIT_WARM", "0"),
        ("LOGOS_JIT_SYNC", "1"),
    ];
    let (jit, made) = outcomes_of("by-setting", &by_setting);
    compare(
        "machine code turned on by the host against the tree",
        &jit,
        &tree,
    );
    if cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
        assert!(
            made >= 150,
            "only {made} functions were compiled when the host asked"
        );
    }
    if std::env::var_os("LOGOS_JIT_SHOW").is_some() {
        for (i, o) in tree.iter().take(CASES.len()).enumerate() {
            eprintln!("case {i}: {}", o.lines().next().unwrap_or_default());
        }
        eprintln!("{made} functions compiled");
    }
}

/// The compiling thread: each case runs as closures while its code is made, then as machine
/// code.
#[test]
fn machine_code_made_on_another_thread_gives_the_same() {
    let (tree, _) = outcomes_of("tree-2", TREE);
    let env = [
        ("LOGOS_NATIVE_CLOSURES", "1"),
        ("LOGOS_JIT", "1"),
        ("LOGOS_JIT_WARM", "0"),
        ("LOGOS_JIT_RUNS", "2"),
    ];
    let (jit, made) = outcomes_of("thread", &env);
    compare(
        "machine code made on its thread against the tree",
        &jit,
        &tree,
    );
    if cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
        assert!(
            made >= 150,
            "only {made} functions were compiled to machine code"
        );
    }
}

/// The usual setting: code is compiled once it has run 32 times, so a body changes from
/// closures to machine code part of the way through an `ask`, or between two calls.
#[test]
fn changing_to_machine_code_part_way_gives_the_same() {
    let (tree, _) = outcomes_of("tree-3", TREE);
    let env = [
        ("LOGOS_NATIVE_CLOSURES", "1"),
        ("LOGOS_JIT", "1"),
        ("LOGOS_JIT_SYNC", "1"),
        ("LOGOS_JIT_RUNS", "3"),
    ];
    let (jit, made) = outcomes_of("warm", &env);
    compare("machine code after 32 runs against the tree", &jit, &tree);
    if cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
        assert!(
            made >= 20,
            "only {made} functions were compiled to machine code"
        );
    }
}

/// Parallel mode, on 1 and 8 threads: the worker machines share the machine code. In the
/// exact mode the results are the plain run's; in the fast mode they are the closures'.
#[test]
fn machine_code_gives_the_same_on_any_number_of_threads() {
    let with = |extra: &[(&'static str, &'static str)], parallel: &'static str| {
        let mut env = extra.to_vec();
        env.push(("LOGOS_JIT_PARALLEL", parallel));
        env
    };
    let (tree, _) = outcomes_of("tree-4", TREE);
    for threads in ["exact:1", "exact:8"] {
        let (jit, _) = outcomes_of(threads.replace(':', "-").as_str(), &with(AT_ONCE, threads));
        compare(
            &format!("machine code, {threads}, against the tree"),
            &jit,
            &tree,
        );
    }
    let (closures, _) = outcomes_of("closures-fast-8", &with(CLOSURES, "fast:8"));
    for threads in ["fast:1", "fast:8"] {
        let (jit, _) = outcomes_of(threads.replace(':', "-").as_str(), &with(AT_ONCE, threads));
        compare(
            &format!("machine code, {threads}, against the closures on 8 threads"),
            &jit,
            &closures,
        );
    }
}

/// Generated programs ([`random`]), run by the tree, by the closures and as machine code made
/// at once, on its thread, and after 32 runs. `LOGOS_JIT_SEEDS` names other seeds to try, with
/// commas between them.
#[test]
fn generated_programs_give_what_the_tree_gives() {
    let seeds = std::env::var("LOGOS_JIT_SEEDS").unwrap_or_else(|_| "1,2".into());
    for seed in seeds.split(',') {
        let name = format!("random:{seed}");
        let suite = random(seed.trim().parse().unwrap());
        let with = |extra: &[(&'static str, &'static str)]| {
            let mut env: Vec<(&str, &str)> = extra.to_vec();
            env.push(("LOGOS_JIT_SUITE", &name));
            env
        };
        let label = |way: &str| format!("seed-{seed}-{way}");
        let (tree, _) = outcomes_of(&label("tree"), &with(TREE));
        assert_eq!(tree.len(), 2 * suite.cases.len());
        let (closures, _) = outcomes_of(&label("closures"), &with(CLOSURES));
        compare_in(
            &suite,
            &format!("seed {seed}: the closures"),
            &closures,
            &tree,
        );
        let (jit, made) = outcomes_of(&label("at-once"), &with(AT_ONCE));
        compare_in(&suite, &format!("seed {seed}: machine code"), &jit, &tree);
        if cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
            assert!(
                made >= 100,
                "only {made} functions were compiled to machine code"
            );
        }
        let thread = [
            ("LOGOS_NATIVE_CLOSURES", "1"),
            ("LOGOS_JIT", "1"),
            ("LOGOS_JIT_WARM", "0"),
            ("LOGOS_JIT_RUNS", "2"),
        ];
        let (jit, _) = outcomes_of(&label("thread"), &with(&thread));
        compare_in(
            &suite,
            &format!("seed {seed}: machine code made on its thread"),
            &jit,
            &tree,
        );
        let warm = [
            ("LOGOS_NATIVE_CLOSURES", "1"),
            ("LOGOS_JIT", "1"),
            ("LOGOS_JIT_SYNC", "1"),
            ("LOGOS_JIT_RUNS", "3"),
        ];
        let (jit, _) = outcomes_of(&label("warm"), &with(&warm));
        compare_in(
            &suite,
            &format!("seed {seed}: machine code after 32 runs"),
            &jit,
            &tree,
        );
        // Parallel mode on 8 threads, against the closures in the same mode.
        for mode in ["exact:8", "fast:8"] {
            let way = mode.replace(':', "-");
            let mut env = with(CLOSURES);
            env.push(("LOGOS_JIT_PARALLEL", mode));
            let (closures, _) = outcomes_of(&label(&format!("closures-{way}")), &env);
            let mut env = with(AT_ONCE);
            env.push(("LOGOS_JIT_PARALLEL", mode));
            let (jit, _) = outcomes_of(&label(&way), &env);
            compare_in(
                &suite,
                &format!("seed {seed}: machine code in parallel mode, {mode}"),
                &jit,
                &closures,
            );
        }
        if std::env::var_os("LOGOS_JIT_SHOW").is_some() {
            let errors = tree.iter().filter(|o| o.starts_with("error")).count();
            eprintln!(
                "seed {seed}: {} cases, {errors} of {} runs end in an error, {made} functions",
                suite.cases.len(),
                tree.len()
            );
        }
    }
}

/// The host's switch says why machine code can't be made, and what was made when it can.
#[test]
fn the_switch_says_why_it_cannot_be_turned_on() {
    // As a child process with the closures on: machine code is made for the model only once
    // the host asks, and the report says how much.
    if let Some(path) = std::env::var_os("LOGOS_JIT_OUT") {
        let report = with_big_stack(move || {
            let mut m = model(true);
            let before = m.jit_report();
            m.run("random-seed 11 setup-state case0").unwrap();
            let unasked = logos_engine_native::closure::jit_stats().functions;
            m.set_jit(true).unwrap();
            m.run("random-seed 11 setup-state case0 set g fact 6")
                .unwrap();
            let on = m.jit_report().expect("a report once it is on");
            m.set_jit(false).unwrap();
            let after = m.report("g").unwrap();
            format!(
                "{before:?} {unasked} {} {} {} {:?} {after:?}",
                on.functions > 0,
                on.native_parts > 0,
                on.bytes > 0,
                m.jit_report()
            )
        });
        std::fs::write(path, report).unwrap();
        return;
    }
    if std::env::var_os("LOGOS_NATIVE_CLOSURES").is_some_and(|v| v == "0") {
        // Here the closures are turned off, and machine code is made from them.
        let mut m = model(true);
        let why = m.set_jit(true).unwrap_err();
        assert!(why.contains("LOGOS_NATIVE_CLOSURES"), "{why}");
        assert_eq!(m.jit_report(), None);
        m.set_jit(false).unwrap();
    }
    // Off until the host asks (`LOGOS_JIT=0`), with the closures on and with nothing said
    // about them: the switch then turns the closures on for the model too, and off again
    // with it.
    for (name, closures) in [("switch", Some("1")), ("switch-from-the-tree", None)] {
        let mut env = vec![
            ("LOGOS_JIT", "0"),
            ("LOGOS_JIT_WARM", "0"),
            ("LOGOS_JIT_SYNC", "1"),
        ];
        if let Some(on) = closures {
            env.push(("LOGOS_NATIVE_CLOSURES", on));
        }
        let wrote = child("the_switch_says_why_it_cannot_be_turned_on", name, &env);
        if cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
            assert_eq!(
                wrote, "None 0 true true true None Number(720.0)",
                "{name}: {wrote}"
            );
        }
    }
    // As Logos ships, where nothing says: the model has machine code before anyone asks
    // where it is on by default, the switch turns it off, and the results are the same.
    let env = [("LOGOS_JIT_WARM", "0"), ("LOGOS_JIT_SYNC", "1")];
    let wrote = child(
        "the_switch_says_why_it_cannot_be_turned_on",
        "switch-as-shipped",
        &env,
    );
    if ON_BY_DEFAULT {
        assert!(wrote.starts_with("Some(JitReport"), "{wrote}");
        assert!(
            wrote.ends_with(" true true true None Number(720.0)"),
            "{wrote}"
        );
        let unasked: u64 = wrote
            .split(") ")
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("{wrote}"));
        assert!(unasked > 0, "{wrote}");
    } else if cfg!(target_arch = "aarch64") {
        assert_eq!(wrote, "None 0 true true true None Number(720.0)");
    }
    // What a host shows for a model that isn't told, in this process (the suite is also run
    // with `LOGOS_JIT` set, and with `LOGOS_JIT=0`).
    let asked = match std::env::var_os("LOGOS_JIT") {
        Some(v) => v != "0",
        None => ON_BY_DEFAULT,
    };
    assert_eq!(
        Model::jit_default(),
        asked && Model::jit_available().is_ok()
    );
}

/// A model LevelSpace opens: its patches count up in a procedure.
const LS_CHILD: &str = "
    patches-own [ v ]
    to step set v v + 1 end
    to go ask patches [ step ] end
    to-report total report sum [ v ] of patches end";

/// As a child process: a parent whose host turned machine code on or off (`LOGOS_JIT_SET`,
/// `1` or `0`) opens a model with LevelSpace and runs it, has its switch turned the other
/// way, opens a second and runs both. It writes how many functions were made after each
/// of the two, and what the children's patches hold.
#[test]
fn child_opens_a_model_with_levelspace() {
    let Some(path) = std::env::var_os("LOGOS_JIT_OUT") else {
        return;
    };
    let on = std::env::var_os("LOGOS_JIT_SET").is_some_and(|v| v == "1");
    let report = with_big_stack(move || {
        let table = logos_syntax::builtin::with_extensions(common::table());
        let language = std::sync::Arc::new(logos_syntax::Language::from_table(&table).unwrap());
        let topology = Topology::new((-3, 3), (-2, 2), true, true).unwrap();
        let mut m = Model::new(
            language.clone(),
            &["extensions [ ls ]"],
            &Interface::default(),
            topology,
            0,
        )
        .unwrap_or_else(|e| panic!("the code doesn't compile: {e}"));
        // The opener takes no setting: each child starts as a model that isn't told.
        m.set_model_opener(Some(std::sync::Arc::new(move |_: &std::path::Path| {
            Model::new(
                language.clone(),
                &[LS_CHILD],
                &Interface::default(),
                topology,
                0,
            )
            .map_err(|e| logos_engine_native::ChildError::Model(e.to_string()))
        })));
        let made = || logos_engine_native::closure::jit_stats().functions;
        if m.set_jit(on).is_err() {
            return "unavailable".to_owned();
        }
        m.run("ls:create-models 1 \"child.nlogox\" ls:ask 0 [ go go go ]")
            .unwrap();
        let first = made();
        // The other way: the child already open follows, and so does one opened after.
        if m.set_jit(!on).is_err() {
            return "unavailable".to_owned();
        }
        m.run("ls:create-models 1 \"child.nlogox\" ls:ask ls:models [ go go go ]")
            .unwrap();
        let second = made();
        let totals = m.report("[ total ] ls:of ls:models").unwrap();
        format!(
            "{} {} {}",
            first > 0,
            second > first,
            logos_engine_native::dump::dump(m.world(), &totals, true)
        )
    });
    std::fs::write(path, report).unwrap();
}

/// A model opened by LevelSpace has machine code when its parent does, whatever a model that
/// isn't told would get; and it follows its parent's switch afterwards.
#[test]
fn a_levelspace_child_takes_its_parents_setting() {
    if Model::jit_available().is_err() {
        return;
    }
    let test = "child_opens_a_model_with_levelspace";
    let at_once = [("LOGOS_JIT_WARM", "0"), ("LOGOS_JIT_SYNC", "1")];
    for (by_default, name) in [("0", "default-off"), ("1", "default-on")] {
        let with = |set: &'static str| {
            let mut env = at_once.to_vec();
            env.push(("LOGOS_JIT", by_default));
            env.push(("LOGOS_JIT_SET", set));
            env
        };
        // The parent on: the child makes machine code. Turned off: neither child makes more.
        let wrote = child(test, &format!("ls-on-{name}"), &with("1"));
        assert_eq!(wrote, "true false [210 105]", "parent on, {name}");
        // The parent off: the child makes none. Turned on: both children do.
        let wrote = child(test, &format!("ls-off-{name}"), &with("0"));
        assert_eq!(wrote, "false true [210 105]", "parent off, {name}");
    }
}

/// A model whose turtles each count the others on their patch of their own color, on eight
/// threads at once: the count's `[color] of myself` is the same all through one turtle's
/// walk, so it is kept for the walk, in a place the threads share.
const SHARED: &str = "
globals [ tolerance ]
turtles-own [ happy? ]
to setup
  clear-all
  set tolerance 25
  crt 300 [ setxy random 10 random 4 set color one-of [ 15 105 ] ]
end
to update-happiness
  let total count turtles-here
  let same count turtles-here with [color = [color] of myself]
  let opposite (total - same)
  set happy? (opposite / total) <= (tolerance / 100)
end
to step
  ask turtles [ update-happiness ]
end
to-report expected
  report map [ t -> [ ((count turtles-here - count turtles-here with [color = [color] of myself]) / count turtles-here) <= (tolerance / 100) ] of t ] sort turtles
end
to-report got
  report map [ t -> [ happy? ] of t ] sort turtles
end";

/// As a child process: how many steps of [`SHARED`] in the fast parallel mode on eight threads
/// left a turtle with another answer than a reporter gives for it afterwards, one at a time.
/// Each round is a new model, so with machine code its first steps run while the code is made.
#[test]
fn child_keeps_each_walks_own_number() {
    let Some(path) = std::env::var_os("LOGOS_JIT_OUT") else {
        return;
    };
    let rounds: u64 = std::env::var("LOGOS_JIT_ROUNDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(200);
    let wrong = with_big_stack(move || {
        let mut wrong = 0;
        for round in 0..rounds {
            let topology = Topology::new((-5, 5), (-5, 5), true, true).unwrap();
            let mut m =
                Model::new(language(), &[SHARED], &Interface::default(), topology, 0).unwrap();
            m.set_parallel(Some(Parallel {
                threads: 8,
                min_agents: 1,
                mode: ParallelMode::Fast,
            }))
            .unwrap();
            m.run(&format!("random-seed {round} setup")).unwrap();
            for _ in 0..3 {
                m.run("step").unwrap();
                if m.report("expected").unwrap() != m.report("got").unwrap() {
                    wrong += 1;
                }
            }
        }
        wrong
    });
    std::fs::write(path, format!("{wrong}")).unwrap();
}

/// The machines of parallel mode share compiled code, and with it the place where a part of a
/// `with` condition is kept for a walk. Two that wrote there at once left one's walk with the
/// other's number, so a turtle now and then counted with another turtle's color: about one
/// step in ten of this model, as closures and as machine code alike.
#[test]
fn a_number_kept_for_a_walk_is_that_walks_own_on_many_threads() {
    for (name, env) in [("kept-closures", CLOSURES), ("kept-machine-code", AT_ONCE)] {
        let wrong = child("child_keeps_each_walks_own_number", name, env);
        assert_eq!(wrong, "0", "{name}: steps that left a wrong answer");
    }
}

/// As a child process, with machine code on: a loop in machine code halts when the host asks,
/// and a model's machine code is freed with the model.
#[test]
fn child_halts_and_frees() {
    let Some(path) = std::env::var_os("LOGOS_JIT_OUT") else {
        return;
    };
    use logos_engine_native::closure::{jit_stats, jit_wait_idle};
    let report = with_big_stack(move || {
        let mut m = model(true);
        m.run("random-seed 11 setup-state").unwrap();
        // Made on the first run, so the loop below runs as machine code from its start.
        m.run("spin-up ask turtles [ wander ]").unwrap();
        // Procedures that call themselves and each other from machine code, which must not
        // keep their store from being freed.
        m.run("set g fact 5 + fib 6 ask patches [ even-step 3 step-deep 2 ]")
            .unwrap();
        m.run("set g fact 5 + fib 6 ask patches [ even-step 3 step-deep 2 ]")
            .unwrap();
        // A halt asked for during an `ask` whose block is machine code with no loop in it:
        // the member that prints is the last to run.
        let halt = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        m.set_halt(Some(halt.clone()));
        m.run("ask patches [ set v v + 1 if v > 90 [ print v ] ]")
            .unwrap();
        let asked = halt.clone();
        m.set_output_sink(Some(Box::new(move |_, _| {
            asked.store(true, std::sync::atomic::Ordering::Relaxed);
        })));
        let in_ask = match m.run("set g 0 ask patches [ set g g + 1 if g = 3 [ print g ] ]") {
            Ok(_) => "ran to its end".to_string(),
            Err(e) => e.to_string(),
        };
        m.set_output_sink(None);
        halt.store(false, std::sync::atomic::Ordering::Relaxed);
        let ran = m.report("g").unwrap();
        let ran = logos_engine_native::dump::dump(m.world(), &ran, true);
        let in_ask = format!("{in_ask} after {ran} members");
        let halt = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        m.set_halt(Some(halt.clone()));
        let setter = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            halt.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        let halted = match m.run("spin") {
            Ok(_) => "ran to its end".to_string(),
            Err(e) => e.to_string(),
        };
        setter.join().unwrap();
        // The same for a loop that is nothing but machine code, its counter in a register.
        let halt = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        m.set_halt(Some(halt.clone()));
        m.run("spin-up").unwrap();
        let setter = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            halt.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        let halted = match m.run("spin-alone") {
            Ok(_) => format!("{halted}, then ran to its end"),
            Err(e) if e.to_string() == halted => halted,
            Err(e) => format!("{halted}, then {e}"),
        };
        setter.join().unwrap();
        let before = jit_stats();
        drop(m);
        jit_wait_idle();
        let after = jit_stats();
        format!(
            "{halted}\nfunctions {}\nstores {}\nfreed {} to {}\n{in_ask}",
            before.functions, before.stores, before.freed, after.freed
        )
    });
    std::fs::write(path, report).unwrap();
}

/// As a child process: an anonymous command kept in a global, whose `ask` calls procedures
/// from machine code, run before and after the model's code is compiled again. Its code
/// then belongs to a store whose program is gone, and must not call that program's
/// procedures directly: it writes what the patches hold afterwards.
#[test]
fn child_runs_code_that_outlived_its_program() {
    let Some(path) = std::env::var_os("LOGOS_JIT_OUT") else {
        return;
    };
    let report = with_big_stack(move || {
        let mut m = model(true);
        // The host's switch, in place of `LOGOS_JIT`.
        if std::env::var_os("LOGOS_JIT_SET").is_some() {
            m.set_jit(true).unwrap();
        }
        m.run("random-seed 11 setup-state").unwrap();
        m.run("set g [ -> ask patches [ step-v step-by 2 set hydro v-plus 1 + scaled 2 ] ]")
            .unwrap();
        m.run("run g run g").unwrap();
        logos_engine_native::closure::jit_wait_idle();
        let mut sums = Vec::new();
        for _ in 0..2 {
            // Compiled again, without machine code and then with it (where there is any).
            let _ = m.set_jit(false);
            let _ = m.set_jit(true);
            m.run("run g ask patches [ step-v ] run g").unwrap();
            let state = m
                .report("(list sum [ v ] of patches sum [ hydro ] of patches)")
                .unwrap();
            sums.push(logos_engine_native::dump::dump(m.world(), &state, true));
        }
        sums.join(" ")
    });
    std::fs::write(path, report).unwrap();
}

#[test]
fn code_that_outlived_its_program_calls_through_the_engine() {
    let test = "child_runs_code_that_outlived_its_program";
    let tree = child(test, "outlived-tree", TREE);
    let jit = child(test, "outlived", AT_ONCE);
    assert_eq!(jit, tree);
    // Turned on by the host from the tree, and made on its thread.
    let env = [("LOGOS_JIT", "0"), ("LOGOS_JIT_SET", "1")];
    let jit = child(test, "outlived-set", &env);
    assert_eq!(jit, tree);
    // As Logos ships: on or not as a model that isn't told is, and switched off and on.
    let jit = child(test, "outlived-as-shipped", &[]);
    assert_eq!(jit, tree);
}

/// A model that uses the profiler, whose tracer is told of every call.
const PROFILED: &str = "
    extensions [ profiler ]
    globals [ g ]
    patches-own [ v ]
    to step-v set v v + 1 end
    to-report twice [ x ] report x * 2 end
    to go ask patches [ step-v set v twice v ] end";

/// As a child process: the profiler's counts of calls made from machine code.
#[test]
fn child_profiles_calls() {
    let Some(path) = std::env::var_os("LOGOS_JIT_OUT") else {
        return;
    };
    let report = with_big_stack(move || {
        // The extensions' primitives are not in the tests' own table.
        let table = logos_syntax::builtin::with_extensions(common::table());
        let language = std::sync::Arc::new(logos_syntax::Language::from_table(&table).unwrap());
        let topology = Topology::new((-3, 3), (-2, 2), true, true).unwrap();
        let mut m = Model::new(language, &[PROFILED], &Interface::default(), topology, 0)
            .unwrap_or_else(|e| panic!("the code doesn't compile: {e}"));
        m.run("go go").unwrap();
        logos_engine_native::closure::jit_wait_idle();
        m.run("profiler:start go go profiler:stop").unwrap();
        let counts = m
            .report(
                "(list profiler:calls \"step-v\" profiler:calls \"twice\" \
                 profiler:calls \"go\" sum [ v ] of patches)",
            )
            .unwrap();
        logos_engine_native::dump::dump(m.world(), &counts, true)
    });
    std::fs::write(path, report).unwrap();
}

#[test]
fn the_profiler_counts_calls_made_from_machine_code() {
    let tree = child("child_profiles_calls", "profiled-tree", TREE);
    // 35 patches, two runs of `go`.
    assert!(tree.starts_with("[70 70 2 "), "{tree}");
    let jit = child("child_profiles_calls", "profiled", AT_ONCE);
    assert_eq!(jit, tree);
}

#[test]
fn a_loop_in_machine_code_halts_and_a_dropped_model_frees_its_code() {
    let wrote = child("child_halts_and_frees", "halt", AT_ONCE);
    let lines: Vec<&str> = wrote.lines().collect();
    assert_eq!(lines[0], "The model was halted.", "{wrote}");
    if cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
        let functions: u64 = lines[1].rsplit(' ').next().unwrap().parse().unwrap();
        assert!(functions >= 3, "{wrote}");
        assert_eq!(lines[2], "stores 1", "{wrote}");
        assert_eq!(lines[3], "freed 0 to 1", "{wrote}");
    }
    assert_eq!(lines[4], "The model was halted. after 3 members", "{wrote}");
}
