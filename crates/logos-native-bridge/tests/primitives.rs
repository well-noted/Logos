//! Primitives of the native engine, against NetLogo 7.0.4: each case
//! is a small model's code, commands that run, and reporters observed afterwards; NetLogo's
//! answers are recorded in `tests/data/primitives.json` and the native engine's must be the
//! same, value for value, error message for error message. A reporter that ends with a draw
//! from the generator (`random 2147483647`) shows that a primitive drew as many random numbers
//! as NetLogo's does.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test primitives -- --ignored record_netlogo_primitives`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// A case: its name, the model's code, the commands, and the reporters.
type Case = (
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
);

/// A draw after the case's commands, to see that the generator is where NetLogo's is.
const DRAW: &str = "random 2147483647";

const SPREAD: &str = "to spread
  clear-all
  random-seed 42
  ask patches [ set pcolor random 140 ]
  create-turtles 40 [ setxy random-xcor random-ycor set color random 140 set size 1 + random 3 ]
end";

/// `n` turtles made from one seed, then the generator at another.
const SMALL: &str = "globals [ a b c ]
to make-only [ n ]
  clear-all
  random-seed 5
  crt n
  random-seed 3
end";

/// `n` turtles, three dogs and links from turtle 0 to all of them, made from one seed, then the
/// generator at another, for the cases that choose all of an agentset.
const ALL: &str = "globals [ a b c ]
breed [ dogs dog ]
to make [ n ]
  clear-all
  random-seed 5
  crt n
  create-dogs 3
  ask turtle 0 [ create-links-with other turtles ]
  random-seed 2
end";

/// A tree of nine turtles for `layout-radial`: 0 joined to 3, 1 and 2 (in an order the
/// generator chooses), 1 to 4 and 5, 5 to 6, 6 to 7, 2 to 8.
const TREE: &str = "to make-tree
  clear-all
  random-seed 3
  crt 9 [ set heading 0 ]
  ask turtle 0 [ create-links-with (turtle-set turtle 3 turtle 1 turtle 2) ]
  ask turtle 1 [ create-link-with turtle 4 create-link-with turtle 5 ]
  ask turtle 5 [ create-link-with turtle 6 ]
  ask turtle 6 [ create-link-with turtle 7 ]
  ask turtle 2 [ create-link-with turtle 8 ]
end";

/// Eight turtles at random places for `layout-tutte`: 0 to 3 are laid out, joined to 4 to 7,
/// which are the anchors.
const NET: &str = "to make-net
  clear-all
  random-seed 7
  crt 8 [ setxy random-xcor random-ycor ]
  ask turtle 0 [ create-links-with (turtle-set turtle 1 turtle 2 turtle 3) ]
  ask turtle 1 [ create-links-with (turtle-set turtle 4 turtle 5) ]
  ask turtle 2 [ create-links-with (turtle-set turtle 6 turtle 7) ]
  ask turtle 3 [ create-link-with turtle 6 ]
end";

/// Four turtles, 0 tied to 1 by a directed link (an arrow) and 1 to 2 by an undirected one (a
/// rope); 3 is free. NetLogo's `links` can't be both directed and undirected.
const TIED: &str = "directed-link-breed [ arrows arrow ]
undirected-link-breed [ ropes rope ]
to make
  clear-all
  random-seed 7
  create-turtles 4 [ setxy random-xcor random-ycor ]
  ask turtle 0 [ create-arrow-to turtle 1 [ tie ] ]
  ask turtle 1 [ create-rope-with turtle 2 [ tie ] ]
end";

/// In a world that doesn't wrap, turtle 0 tied to turtle 1 one patch above it, near the top.
const TIED_AT_EDGE: &str = ";; box
to make
  clear-all
  create-turtles 2 [ set heading 0 ]
  ask turtle 0 [ setxy 0 15 create-link-to turtle 1 [ tie ] ]
  ask turtle 1 [ setxy 0 16 ]
end";

/// Two directed link breeds and an undirected one.
const LINK_BREEDS: &str = "directed-link-breed [ arrows arrow ]
directed-link-breed [ darts dart ]
undirected-link-breed [ ropes rope ]";

/// Where each turtle is and which way it faces.
const PLACES: &str = "map [ t -> [(list xcor ycor heading)] of t ] sort turtles";

/// A model's code that starts with this line gets a world that doesn't wrap.
pub const BOX: &str = ";; box\n";

pub const CASES: &[Case] = &[
    (
        "lambda-text",
        "to-report commented
  report [ x -> x ; the same
    + 1 ]
end
to-report spaced report [x -> (x + 1)] end",
        "crt 1",
        &[
            "(word [ x -> (x + 1) * 2 ])",
            "(word [ -> print (word \"a\" 1 \"b\") ])",
            "(word [ -> print (word \"a\" \"b\") ])",
            "(word [ [a b] -> a + b ])",
            "(word [ x -> [ y -> x + y ] ])",
            "(word [ -> ask turtles [ fd 1 rt 90 ] ])",
            "(word [ x -> ifelse-value (x > 1) [ \"a\" ] [ \"b\" ] ])",
            "(word spaced)",
            "(word commented)",
            "(word [ -> 1.50 ] [ -> 1e3 ] [ -> 0.1 ] [ -> -0.5 ])",
            "(word [ -> \"a\\\"b\\\\c\" ])",
            "(word [ -> [ 1 2 [ 3 \"x\" ] ] ])",
            "(word [ -> let y 5 set y y + 1 ])",
            "(word [ x -> x ])",
            "(word [ -> ])",
            "(word [ -> (list 1 2 3) ] [ -> (list 1) ] [ -> list 1 2 ])",
            "(word [ x -> - x ] [ x -> -1 * x ])",
            "(word [ -> sort-by [ [a b] -> a < b ] [ 3 1 2 ] ])",
            "(word [ -> map [ y -> y * 2 ] [ 1 2 ] ])",
            "(word [ -> (map + [ 1 ] [ 2 ]) ])",
            "(word [ -> sort-by < [ 3 1 2 ] ])",
            "(word [ -> crt 1 [ set color red ] ])",
            "(word [ x -> not (x = 1) ])",
            "(word [ -> turtle 0 ] [ -> patch 1 2 ] [ -> nobody ])",
            "(word [ -> 2 ^ 3 ] [ -> 1 + 2 * 3 ] [ -> (1 + 2) * 3 ] [ -> 1 - (2 - 3) ])",
            "(word [ -> [color] of turtle 0 ] [ -> turtles with [ color = red ] ])",
            "(word [ -> true and false or true ])",
            "(word [ -> ifelse true [ fd 1 ] [ bk 1 ] ])",
            "(word [ -> if true [ stop ] ])",
            "(word [ -> repeat 2 [ fd 1 ] ] [ -> while [ false ] [ ] ])",
            "(word [ -> ((1)) ])",
            "(word [ x -> (word x) ] [ -> (word) ] [ -> (sentence 1 2) ])",
        ],
    ),
    (
        "layout-radial",
        TREE,
        "make-tree layout-radial turtles links turtle 0",
        &[
            "map [ t -> [(list who xcor ycor heading)] of t ] sort turtles",
            DRAW,
        ],
    ),
    (
        "layout-radial-cycle",
        TREE,
        "make-tree ask turtle 3 [ create-link-with turtle 4 ] layout-radial turtles links turtle 5",
        &[
            "map [ t -> [(list who xcor ycor heading)] of t ] sort turtles",
            DRAW,
        ],
    ),
    (
        "layout-radial-order",
        "",
        "crt 3 ask turtle 1 [ create-link-with turtle 2 ] ask turtle 0 [ create-link-with turtle 1 ] \
         layout-radial turtles links turtle 1",
        &["map [ t -> [(list who xcor ycor heading)] of t ] sort turtles"],
    ),
    (
        "layout-radial-subset",
        TREE,
        "make-tree layout-radial turtles with [ who != 8 ] links with [ [who] of end2 != 6 ] turtle 0",
        &["map [ t -> [(list who xcor ycor heading)] of t ] sort turtles"],
    ),
    (
        "layout-tutte",
        NET,
        "make-net layout-tutte (turtle-set turtle 0 turtle 1 turtle 2 turtle 3) links 10",
        &[
            "map [ t -> [(list who xcor ycor)] of t ] sort turtles",
            DRAW,
        ],
    ),
    (
        "layout-tutte-repeated",
        NET,
        "make-net repeat 20 [ layout-tutte (turtle-set turtle 0 turtle 1 turtle 2 turtle 3) links 7.5 ]",
        &[
            "map [ t -> [(list who xcor ycor)] of t ] sort turtles",
            DRAW,
        ],
    ),
    ("base-colors", "", "", &["base-colors"]),
    (
        "modes",
        "",
        "",
        &[
            "modes [ 1 2 2 3 3 4 ]",
            "modes [ \"b\" \"a\" \"b\" \"a\" 1 ]",
            "modes [ ]",
            "modes [ [1 2] [1 2] 3 ]",
            "modes [ 5 ]",
        ],
    ),
    (
        "rgb",
        "",
        "",
        &[
            "rgb 255 0 0",
            "rgb 10.5 20 300",
            "extract-rgb red",
            "extract-rgb 15.37",
            "extract-rgb [ 1 2 3 ]",
            "extract-rgb 0",
            "hsb 0 100 100",
            "hsb 120 50 50",
            "hsb 240 100 50",
            "hsb 360 0 100",
            "extract-hsb red",
            "extract-hsb [ 0 0 255 ]",
            "extract-hsb 55.5",
            "approximate-rgb 255 0 0",
            "approximate-rgb 0 0 0",
            "approximate-rgb 128 128 128",
            "approximate-rgb 30 200 100",
            "approximate-hsb 0 100 100",
            "approximate-hsb 200 30 70",
        ],
    ),
    (
        "rgb-errors",
        "",
        "",
        &["rgb -1 0 0", "extract-rgb \"x\"", "hsb 0 0 101"],
    ),
    (
        "min-n-of",
        SPREAD,
        "spread",
        &[
            "sort [who] of min-n-of 5 turtles [ xcor ]",
            "sort [who] of max-n-of 5 turtles [ size ]",
            "sort [who] of min-n-of 3 turtles [ size ]",
            DRAW,
        ],
    ),
    (
        "min-n-of-draws",
        SPREAD,
        "spread let a min-n-of 3 turtles [ size ] let b max-n-of 4 patches [ pcolor ]",
        &[DRAW],
    ),
    // Choosing all of an agentset or a list, and the other cases where there is nothing to
    // choose: whether each draws as NetLogo does.
    (
        "n-of-every-turtle",
        ALL,
        "make 7 set a n-of count turtles turtles",
        &["sort [who] of a", "[who] of a", DRAW],
    ),
    (
        "n-of-every-turtle-draws",
        ALL,
        "make 7 set a n-of count turtles turtles",
        &[DRAW],
    ),
    (
        "n-of-all-but-one-turtle",
        ALL,
        "make 7 set a n-of (count turtles - 1) turtles",
        &["sort [who] of a", "[who] of a", DRAW],
    ),
    (
        "n-of-every-one-of-few",
        ALL,
        "make 0 set a n-of 1 turtle-set turtle 1 set b n-of 2 turtle-set list turtle 0 turtle 2",
        &["[who] of a", "sort [who] of b", "[who] of b", DRAW],
    ),
    (
        "n-of-every-dog",
        ALL,
        "make 4 set a n-of count dogs dogs",
        &["[who] of a", DRAW],
    ),
    (
        "n-of-every-patch",
        ALL,
        "make 2 set a n-of count patches patches",
        &[DRAW, "sublist [pxcor * 100 + pycor] of a 0 12", DRAW],
    ),
    (
        "n-of-every-link",
        ALL,
        "make 5 set a n-of count links links",
        &["[[who] of end2] of a", DRAW],
    ),
    (
        "up-to-n-of-every-turtle",
        ALL,
        "make 6 set a up-to-n-of count turtles turtles set b up-to-n-of (count turtles + 4) turtles",
        &["[who] of a", "[who] of b", DRAW],
    ),
    (
        "up-to-n-of-every-turtle-draws",
        ALL,
        "make 6 set a up-to-n-of count turtles turtles",
        &[DRAW],
    ),
    (
        "n-of-every-item",
        ALL,
        "make 0 set a n-of 5 [ 10 20 30 40 50 ] set b up-to-n-of 9 [ 10 20 30 40 50 ] \
         set c n-of 1 [ 7 ]",
        &["a", "b", "c", DRAW],
    ),
    (
        "n-of-none",
        ALL,
        "make 3 set a n-of 0 turtles set b n-of 0 [ 1 2 ] set c up-to-n-of 0 patches",
        &["count a", "b", "count c", DRAW],
    ),
    (
        "one-of-one",
        ALL,
        "make 3 set a one-of turtle-set turtle 1 set b one-of [ 7 ] set c one-of no-turtles",
        &["[who] of a", "b", "c", DRAW],
    ),
    (
        "min-n-of-every-turtle",
        ALL,
        "make 7 set a min-n-of count turtles turtles [ who mod 3 ] \
         set b max-n-of count turtles turtles [ 1 ]",
        &["sort [who] of a", "[who] of a", "[who] of b", DRAW],
    ),
    // n-of one, two and three of agentsets of 1, 2, 3 and 14 members (one and two are drawn
    // directly), of links and patches, and one-of of a `with` (NetLogo draws twice there).
    (
        "n-of-small-1",
        SMALL,
        "make-only 1 set a n-of 1 turtles",
        &["[who] of a", DRAW],
    ),
    (
        "n-of-small-2",
        SMALL,
        "make-only 2 set a n-of 1 turtles set b n-of 2 turtles",
        &["[who] of a", "sort [who] of b", "[who] of b", DRAW],
    ),
    (
        "n-of-small-3",
        SMALL,
        "make-only 3 set a n-of 1 turtles set b n-of 2 turtles set c n-of 3 turtles",
        &[
            "[who] of a",
            "sort [who] of b",
            "[who] of b",
            "sort [who] of c",
            DRAW,
        ],
    ),
    (
        "n-of-small-14",
        SMALL,
        "make-only 14 set a n-of 1 turtles set b n-of 2 turtles set c n-of 3 turtles",
        &[
            "[who] of a",
            "sort [who] of b",
            "[who] of b",
            "sort [who] of c",
            DRAW,
        ],
    ),
    (
        "n-of-small-14-draws",
        SMALL,
        "make-only 14 set a n-of 2 turtles",
        &[DRAW],
    ),
    (
        "n-of-small-links-patches",
        ALL,
        "make 5 set a n-of 2 links set b n-of 1 patches set c n-of 2 patches",
        &[
            "sort [[who] of end2] of a",
            "[pxcor * 100 + pycor] of b",
            "sort [pxcor * 100 + pycor] of c",
            DRAW,
        ],
    ),
    (
        "one-of-with",
        SMALL,
        "make-only 14 set a one-of turtles with [ who > 2 ]",
        &["[who] of a", DRAW],
    ),
    (
        "shuffle-few",
        ALL,
        "make 0 set a shuffle [ 7 ] set b shuffle [] set c shuffle [ 1 2 ]",
        &["a", "b", "c", DRAW],
    ),
    (
        "min-n-of-errors",
        SPREAD,
        "spread",
        &[
            "min-n-of 100 turtles [ xcor ]",
            "min-n-of -1 turtles [ xcor ]",
        ],
    ),
    (
        "in-cone",
        SPREAD,
        "spread",
        &[
            "[sort [who] of other turtles in-cone 5 60] of turtle 0",
            "[sort [who] of turtles in-cone 8 360] of turtle 1",
            "[sort [who] of turtles in-cone 3 0] of turtle 2",
            "[count patches in-cone 3 90] of turtle 3",
            "[sort [list pxcor pycor] of patches in-cone 2 45] of turtle 4",
            "[sort [who] of turtles in-cone 20 30] of turtle 5",
            DRAW,
        ],
    ),
    (
        "uphill",
        SPREAD,
        "spread ask turtles [ uphill pcolor ] ask turtles [ downhill4 pcolor ]",
        &[
            "[(list xcor ycor heading)] of turtle 0",
            "map [ t -> [(list xcor ycor heading)] of t ] sort turtles",
            DRAW,
        ],
    ),
    (
        "uphill4",
        SPREAD,
        "spread ask turtles [ uphill4 pcolor ] ask turtles [ downhill pcolor ]",
        &[
            "map [ t -> [(list xcor ycor heading)] of t ] sort turtles",
            DRAW,
        ],
    ),
    (
        "every",
        "globals [ n m ]",
        "repeat 3 [ every 1000 [ set n n + 1 ] ] crt 3 repeat 2 [ ask turtles [ every 1000 [ set m m + 1 ] ] ]",
        &["n", "m"],
    ),
    (
        "approximate",
        "",
        "",
        &[
            "approximate-rgb 255 255 255",
            "approximate-rgb 0 0 255",
            "approximate-rgb 100 100 100",
            "approximate-rgb 255 128 0",
            "approximate-rgb 10 10 10",
            "approximate-rgb 141 141 141",
            "approximate-rgb 60 90 200",
            "map [ c -> approximate-rgb item 0 c item 1 c item 2 c ] [ [12 34 56] [200 10 90] [250 250 0] [0 128 128] [5 5 5] [33 66 99] ]",
            "approximate-hsb 359 50 50",
            "approximate-hsb 90 0 30",
            "map [ c -> extract-hsb c ] [ 0 9.9 15 25 55 85 105 135 33.3 ]",
            "map [ c -> hsb item 0 c item 1 c item 2 c ] [ [30 40 50] [300 90 10] [180 100 100] [60 25 75] [359.9 100 100] [0.5 1 1] ]",
        ],
    ),
    (
        "modes-numbers",
        "",
        "",
        &[
            "modes [ 1 1.0 2 2 1 ]",
            "modes [ true false true ]",
            "modes [ 3 2 1 ]",
        ],
    ),
    ("timer", "", "reset-timer", &["timer >= 0 and timer < 5"]),
    (
        "behaviorspace",
        "",
        "",
        &["behaviorspace-run-number", "behaviorspace-experiment-name"],
    ),
    (
        "who-are-not",
        SPREAD,
        "spread",
        &[
            "sort [who] of turtles who-are-not turtles with [ who < 30 ]",
            DRAW,
        ],
    ),
    (
        "tie-moves",
        TIED,
        "make ask turtle 0 [ fd 3 jump 4.5 setxy 10 15 set xcor -12 set ycor 7.5 move-to patch 3 3 home ]",
        &[PLACES, DRAW],
    ),
    (
        "tie-turns",
        TIED,
        "make ask turtle 0 [ rt 45 lt 100 set heading 200 face turtle 3 facexy 5 5 rt 370 ]",
        &[PLACES, DRAW],
    ),
    (
        "tie-forward-far",
        TIED,
        "make ask turtle 0 [ rt 33 fd 40.7 ]",
        &[PLACES],
    ),
    (
        "tie-leaf",
        TIED,
        "make ask turtle 1 [ fd 2 rt 30 ] ask turtle 2 [ fd 1 lt 60 ]",
        &[PLACES],
    ),
    (
        "tie-free",
        TIED,
        "make ask links [ set tie-mode \"free\" ] ask turtle 0 [ rt 90 fd 1 ]",
        &[PLACES, "sort [tie-mode] of links"],
    ),
    (
        "untie",
        TIED,
        "make ask arrow 0 1 [ untie ] ask turtle 0 [ rt 90 fd 2 ] ask turtle 1 [ fd 1 ]",
        &[PLACES, "[tie-mode] of arrow 0 1", "[tie-mode] of rope 1 2"],
    ),
    (
        "tie-diamond",
        "to make
  clear-all
  random-seed 5
  create-turtles 4 [ fd 2 ]
  ask turtle 0 [ create-links-with other turtles [ tie ] ]
  ask turtle 3 [ create-link-with turtle 1 [ tie ] create-link-with turtle 2 [ tie ] ]
end",
        "make ask turtle 0 [ fd 1 rt 10 ] ask turtle 3 [ fd 1 rt 20 ]",
        &[PLACES],
    ),
    (
        "tie-here",
        "to make
  clear-all
  random-seed 3
  create-turtles 6 [ setxy 0.2 0.2 ]
  ask turtle 0 [ create-links-to other turtles with [ who mod 2 = 1 ] [ tie ] ]
  ask turtle 2 [ create-link-to turtle 0 [ tie ] ]
end",
        "make ask turtle 2 [ fd 3 ] ask turtle 2 [ fd -3 ]",
        &[
            "[[who] of turtles-here] of turtle 0",
            "[[who] of turtles-here] of turtle 4",
            PLACES,
        ],
    ),
    (
        "tie-die",
        TIED,
        "make ask turtle 1 [ die ] ask turtle 0 [ fd 2 rt 45 ]",
        &[PLACES, "count links"],
    ),
    (
        "tie-edge",
        TIED_AT_EDGE,
        "make ask turtle 0 [ fd 0.4 ] ask turtle 0 [ fd 0.2 ] ask turtle 0 [ rt 90 ]",
        &[PLACES],
    ),
    (
        "tie-edge-forward",
        TIED_AT_EDGE,
        "make ask turtle 0 [ fd 5 ] ask turtle 0 [ rt 90 fd 3 ]",
        &[PLACES],
    ),
    (
        "tie-mode-any",
        TIED,
        "make ask arrow 0 1 [ set tie-mode \"loose\" ] ask rope 1 2 [ set tie-mode \"FIXED\" ] ask turtle 0 [ rt 90 fd 1 ]",
        &[PLACES, "sort [tie-mode] of links"],
    ),
    (
        "tie-mode-errors",
        TIED,
        "make ask arrow 0 1 [ set tie-mode 5 ]",
        &[],
    ),
    (
        "resize-world",
        "globals [ g ]",
        "random-seed 11 set g 5 create-turtles 10 [ create-links-with other turtles ] ask patches [ set pcolor red ] reset-ticks tick resize-world -5 5 -3 3",
        &[
            "count turtles",
            "count links",
            "count patches",
            "(list min-pxcor max-pxcor min-pycor max-pycor world-width world-height)",
            "g",
            "[pcolor] of patch 0 0",
            "ticks",
            DRAW,
        ],
    ),
    (
        "resize-world-who",
        "",
        "create-turtles 3 resize-world -4 4 -4 4 create-turtles 2",
        &["sort [who] of turtles"],
    ),
    (
        "resize-world-same",
        "",
        "create-turtles 10 ask patches [ set pcolor red ] reset-ticks tick resize-world -16 16 -16 16",
        &["count turtles", "[pcolor] of patch 0 0", "ticks"],
    ),
    (
        "resize-world-fraction",
        "",
        "resize-world -4.5 10.9 -2.9 3",
        &["(list min-pxcor max-pxcor min-pycor max-pycor)"],
    ),
    ("resize-world-origin", "", "resize-world 1 5 -3 3", &[]),
    ("resize-world-reversed", "", "resize-world 5 -5 -3 3", &[]),
    ("patch-size", "", "set-patch-size 5.5", &["patch-size"]),
    ("patch-size-zero", "", "set-patch-size 0", &[]),
    ("patch-size-negative", "", "set-patch-size -2", &[]),
    (
        "set-heading",
        "",
        "crt 1 ask turtle 0 [ set heading \"x\" ]",
        &[],
    ),
    (
        "set-hidden",
        "",
        "crt 1 ask turtle 0 [ set hidden? 5 ]",
        &[],
    ),
    (
        "set-color",
        "",
        "crt 1 ask turtle 0 [ set color \"red\" ]",
        &[],
    ),
    (
        "set-color-list",
        "",
        "crt 1 ask turtle 0 [ set color [300 0 0] ]",
        &[],
    ),
    (
        "set-label-color",
        "",
        "crt 1 ask turtle 0 [ set label-color [ 1 2 ] ]",
        &[],
    ),
    ("set-pcolor", "", "ask patch 0 0 [ set pcolor true ]", &[]),
    ("set-shape", "", "crt 1 ask turtle 0 [ set shape 5 ]", &[]),
    (
        "set-pen-mode",
        "",
        "crt 1 ask turtle 0 [ set pen-mode \"sideways\" ]",
        &["[pen-mode] of turtle 0"],
    ),
    (
        "set-breed-size",
        "breed [ wolves wolf ]",
        "create-wolves 1 [ set size \"big\" ]",
        &[],
    ),
    (
        "set-thickness",
        "",
        "crt 2 ask turtle 0 [ create-link-with turtle 1 [ set thickness \"thick\" ] ]",
        &[],
    ),
    ("set-xcor", "", "crt 1 ask turtle 0 [ set xcor [ 1 ] ]", &[]),
    (
        "links-then-breed",
        "directed-link-breed [ arrows arrow ]",
        "crt 2 ask turtle 0 [ create-link-with turtle 1 ] ask turtle 1 [ create-arrow-to turtle 0 ]",
        &[],
    ),
    (
        "breed-then-links",
        "directed-link-breed [ arrows arrow ]",
        "crt 2 ask turtle 1 [ create-arrow-to turtle 0 ] ask turtle 0 [ create-link-with turtle 1 ]",
        &[],
    ),
    (
        "patch-at-heading-and-distance-patch",
        "",
        "",
        &[
            "[patch-at-heading-and-distance 45 3] of patch 1 2",
            "[patch-at-heading-and-distance 90 20] of patch 0 0",
            "[patch-at-heading-and-distance 0 0.4] of patch 3 3",
        ],
    ),
    (
        "set-link-breed",
        LINK_BREEDS,
        "random-seed 2 crt 3 ask turtle 0 [ create-arrows-to other turtles [ set color red ] ] ask arrow 0 1 [ set breed darts ]",
        &[
            "[breed] of dart 0 1",
            "[color] of dart 0 1",
            "count arrows",
            "count darts",
            "[[who] of end1] of dart 0 1",
            "[(list end1 end2)] of one-of darts",
            DRAW,
        ],
    ),
    (
        "set-link-breed-undirected",
        LINK_BREEDS,
        "crt 3 ask turtle 0 [ create-arrows-to other turtles ] ask arrow 0 1 [ set breed ropes ]",
        &[],
    ),
    (
        "set-link-breed-turtles",
        LINK_BREEDS,
        "crt 3 ask turtle 0 [ create-arrows-to other turtles ] ask arrow 0 1 [ set breed turtles ]",
        &[],
    ),
    (
        "set-link-breed-links",
        LINK_BREEDS,
        "crt 3 ask turtle 0 [ create-arrows-to other turtles ] ask arrow 0 1 [ set breed links ]",
        &["count arrows", "count links"],
    ),
    (
        "date-and-time",
        "",
        "",
        &[
            "length date-and-time",
            "map [ i -> item i date-and-time ] [ 2 5 8 12 15 18 22 ]",
        ],
    ),
    (
        "new-seed",
        "",
        "random-seed 3 let a new-seed let b new-seed",
        &["is-number? new-seed", "new-seed != new-seed", DRAW],
    ),
    ("home-directory", "", "", &["is-string? home-directory"]),
    ("shapes", "", "", &["shapes"]),
    (
        // One value in parentheses is an item of a literal list (Oil Cartel HubNet's
        // `["Red" (red)]`); more than one, or none, is an error.
        "literal-list-parentheses",
        "to-report pairs report (list [\"White\" white] [\"Red\" (red)]) end
to-report nested report [(1) [2 (3)] ((4)) ([5 (6)])] end",
        "",
        &[
            "pairs",
            "nested",
            "read-from-string \"[\\\"Red\\\" (15)]\"",
            "read-from-string \"[(1) [2 (3)] ((4))]\"",
            "read-from-string \"[(true) (nobody) (\\\"a\\\")]\"",
            "read-from-string \"[(1 2)]\"",
            "read-from-string \"[(1 + 2)]\"",
            "read-from-string \"[()]\"",
            "read-from-string \"[(]\"",
            "read-from-string \"[1)]\"",
            "read-from-string \"(1)\"",
            "runresult \"[(1 2)]\"",
            "runresult \"[()]\"",
            "runresult \"[1)]\"",
            "runresult \"[(red) (blue)]\"",
        ],
    ),
    (
        "inspect",
        "",
        "crt 1 inspect turtle 0 stop-inspecting turtle 0 stop-inspecting-dead-agents",
        &["count turtles"],
    ),
    (
        "asker-dies",
        "globals [ g ] turtles-own [ n ]",
        "crt 3 [ setxy 0 0 ] ask turtle 0 [ ask turtles-here [ die ] set n 1 set g 5 ] crt 1 [ ask self [ die ] set g g + 1 ]",
        &["count turtles", "g"],
    ),
    (
        "breed-change-keeps-variables",
        "breed [ males male ] breed [ females female ] males-own [ adult? age ] females-own [ adult? carrying? ]",
        "create-females 2 [ set adult? true set carrying? 5 ] ask female 0 [ hatch-males 1 ] ask female 1 [ set breed males ]",
        &[
            "map [ t -> [(list who adult? age)] of t ] sort males",
            "[carrying?] of female 0",
            "[breed] of turtle 1",
        ],
    ),
    (
        "run-text-locals",
        "globals [ gl ] to-report f let a 5 report runresult \"a + 1\" end to-report g [ x ] report runresult (word \"x * \" 2) end to h let a 7 run \"set gl a\" end to-report k let a 1 run \"set a a + 10\" report a end to-report m report map [ x -> runresult \"x * 10\" ] [1 2] end to-report q if true [ let b 1 ] report runresult \"b\" end to-report m2 let out [] foreach [1 2] [ x -> let y x * 10 set out lput runresult \"y\" out ] report out end",
        "h",
        &["f", "g 4", "gl", "k", "m", "q", "m2"],
    ),
    (
        "run-text-unset-locals",
        "to-report q2 if false [ let b 1 ] report runresult \"b\" end to-report r let out runresult \"c\" let c 5 report out end",
        "",
        &["q2", "r"],
    ),
    (
        "turtle-numbers",
        "",
        "crt 3",
        &[
            "turtle -2",
            "turtle 1.5",
            "turtle 1000",
            "turtle -0.5",
            "[who] of turtle 2.9",
        ],
    ),
    // With variables, so NetLogo's compiler doesn't work the reporters out (and report their
    // errors as "Runtime error: ...") before they run.
    (
        "sublist-bounds",
        "globals [ n m k es ]",
        "set n -1 set m 5 set k -98 set es []",
        &[
            "sublist [1 2 3] n 2",
            "sublist [1 2 3] 2 (n + 2)",
            "sublist [1 2 3] 0 m",
            "substring \"abc\" n 2",
            "substring \"abc\" 0 m",
            "item n [1 2]",
            "item m [1 2]",
            "item m \"ab\"",
            "sublist [1 2 3] k 2",
            "but-first es",
            "first es",
        ],
    ),
    (
        "list-index-errors",
        "globals [ n m h es ss p q ]",
        "set n -1 set m 5 set h 1.5 set es [] set ss \"\" set p -1.5 set q 2.5",
        &[
            "last es",
            "but-last es",
            "first ss",
            "last ss",
            "but-first ss",
            "but-last ss",
            "remove-item m [1 2]",
            "remove-item n [1 2]",
            "replace-item m [1 2] 0",
            "replace-item n [1 2] 0",
            "insert-item m [1 2] 0",
            "insert-item n [1 2] 0",
            "remove-item m \"ab\"",
            "replace-item m \"ab\" \"c\"",
            "insert-item m \"ab\" \"c\"",
            "item h [1 2 3]",
            "sublist [1 2 3] h 3",
            "substring \"abc\" h 3",
            "sublist [1 2 3] m (m + 1)",
            "substring \"abc\" m (m + 1)",
            "substring \"abc\" 2 (n + 2)",
            "item m es",
            "item p [1 2]",
            "item q [1 2]",
            "item m [\"a\" \"b\"]",
            "remove-item m [\"a\" [\"b\"]]",
            "sublist [\"a\"] 0 m",
        ],
    ),
    (
        "who-numbers",
        "breed [ males male ] breed [ females female ]",
        "create-males 2 create-females 1 ask turtle 0 [ create-link-with turtle 1 ]",
        &[
            "male 2",
            "male 1.5",
            "male -1",
            "female 2",
            "male 7",
            "link 0 1",
            "link 0 1.5",
            "link -1 0",
            "link 0 7",
        ],
    ),
    (
        "gis-drawing-color",
        "extensions [ gis ] globals [ before ]",
        "set before gis:drawing-color gis:set-drawing-color [ 10 20 30 ]",
        &["before", "gis:drawing-color"],
    ),
    (
        "set-line-thickness",
        "",
        "crt 1 ask turtle 0 [ __set-line-thickness 0.5 ]",
        &["count turtles"],
    ),
    (
        "export-interface",
        "",
        "export-interface \"interface.png\"",
        &[],
    ),
    (
        "check-syntax",
        CHECKED,
        "crt 1",
        &[
            "__check-syntax \"\"",
            "__check-syntax \"foo\"",
            "__check-syntax \"ask turtles [\"",
            "__check-syntax \"ask turtles [ fd 1 ]\"",
            "__check-syntax \"set g 5\"",
            "__check-syntax \"show double 3\"",
            "__check-syntax \"let x 1 show x\"",
            "__check-syntax \"show y\"",
            "__check-syntax \"crt 1 [ set energy 1 ]\"",
            "__check-syntax \"1 + 2\"",
            "__check-syntax \"create-wolves 1\"",
            "__check-syntax \"create-sheep 1\"",
            "__check-syntax \"print \\\"unclosed\"",
            "__check-syntax \"ifelse true [ ] [\"",
            "__check-syntax \"show [energy] of turtle 0\"",
            "__check-syntax \"print 1 2\"",
            "__check-syntax \"show ticks\"",
            "__check-syntax \"tick\"",
            "__check-syntax \"show __check-syntax \\\"fd 1\\\"\"",
            "[__check-syntax \"fd 1\"] of turtle 0",
            "[__check-syntax \"set energy 1\"] of turtle 0",
        ],
    ),
    (
        "check-syntax-messages",
        CHECKED,
        "crt 1",
        &[
            "__check-syntax \"fd 1\"",
            "__check-syntax \"set energy 5\"",
            "__check-syntax \"die\"",
            "__check-syntax \"fd\"",
            "__check-syntax \"show double\"",
            "__check-syntax \"print 1 +\"",
            "__check-syntax \"fd 1 fd 2 rt\"",
            "__check-syntax \"if true\"",
            "__check-syntax \"set\"",
            "__check-syntax \"show turtle\"",
            "__check-syntax \"show (word 1 2\"",
            "__check-syntax \"to foo end\"",
            "__check-syntax \"[ fd 1 ]\"",
            "__check-syntax \"]\"",
        ],
    ),
];

/// A model for `__check-syntax`: a global, a turtle variable, a breed and a reporter.
const CHECKED: &str = "globals [ g ]
turtles-own [ energy ]
breed [ wolves wolf ]
to setup clear-all end
to-report double [ x ] report 2 * x end";

/// A model with this code and a 33 by 33 world that wraps, or doesn't if the code starts with
/// [`BOX`].
pub fn model(code: &str) -> String {
    let wraps = !code.starts_with(BOX);
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="{wraps}" y="10" frameRate="30.0" minPycor="-16" height="439" showTickCounter="true" patchSize="13.0" fontSize="10" wrappingAllowedY="{wraps}" width="439" tickCounterLabel="ticks" maxPycor="16" updateMode="1" maxPxcor="16" minPxcor="-16"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/primitives.json")
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error.
fn answers(bridge: &Bridge) -> Json {
    let mut out = serde_json::Map::new();
    for (name, code, commands, reporters) in CASES {
        let ws = bridge.open_string(&model(code)).expect("open").workspace;
        let ran = if commands.is_empty() {
            Ok(())
        } else {
            bridge.command_with_timeout(ws, commands, Duration::from_secs(60))
        };
        let answer = match ran {
            Err(e) => json!({ "error": e.to_string() }),
            Ok(()) => {
                let observed = bridge
                    .call(
                        "workspace.observe",
                        json!({ "workspace": ws, "reporters": reporters }),
                        Duration::from_secs(60),
                    )
                    .expect("observe");
                // Errors are compared by their message.
                let values: Vec<Json> = observed["values"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| match v.get("error") {
                        Some(e) => json!({ "error": e["message"] }),
                        None => v.clone(),
                    })
                    .collect();
                Json::Array(values)
            }
        };
        out.insert((*name).into(), answer);
        let _ = bridge.dispose(ws);
    }
    Json::Object(out)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/primitives.json"]
fn record_netlogo_primitives() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    let recorded = answers(&bridge);
    std::fs::write(
        data_file(),
        serde_json::to_string_pretty(&recorded).unwrap() + "\n",
    )
    .unwrap();
    let _ = bridge.shutdown();
}

/// The cases whose answers differ from NetLogo's, with the reason; checked to still differ,
/// so a fix shows.
const KNOWN: &[(&str, &str)] = &[
    (
        "check-syntax-messages",
        "compile errors in the native compiler's words, not NetLogo's: it doesn't check at compile \
         time which agents may run a primitive or a variable (NetLogo: \"You can't use FD in an \
         observer context, because FD is turtle-only.\"), a missing input is \"Missing input.\" \
         (NetLogo: \"FD expected 1 input, a number.\"), and a few others differ (proposal P9 in \
         the engine progress notes)",
    ),
    (
        "run-text-unset-locals",
        "text given to `runresult` reads a `let` variable that hasn't been set yet (in a block \
     that didn't run, or further on): NetLogo's procedure fails to report a result, the native \
     engine's variable is 0",
    ),
];

#[test]
fn primitives_match_netlogo() {
    if !data_file().is_file() {
        eprintln!(
            "skipped: primitives_match_netlogo: NetLogo's answers (tests/data/primitives.json) \
             aren't in this tree; the file is never published"
        );
        return;
    }
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let mut differ = Vec::new();
    for (name, _, _, reporters) in CASES {
        let known = KNOWN.iter().any(|(n, _)| n == name);
        let same = got[name] == want[name];
        if same == !known {
            continue;
        }
        if known {
            differ.push(format!("{name}: now matches NetLogo; take it out of KNOWN"));
            continue;
        }
        let (w, g) = (&want[name], &got[name]);
        match (w.as_array(), g.as_array()) {
            (Some(w), Some(g)) => {
                for (i, r) in reporters.iter().enumerate() {
                    if w.get(i) != g.get(i) {
                        differ.push(format!(
                            "{name}: {r}\n  NetLogo: {}\n  native:  {}",
                            w.get(i).unwrap_or(&Json::Null),
                            g.get(i).unwrap_or(&Json::Null)
                        ));
                    }
                }
            }
            _ => differ.push(format!("{name}\n  NetLogo: {w}\n  native:  {g}")),
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
