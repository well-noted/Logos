//! `stop` written in the commands of `carefully`, `with-local-randomness` or `without-interruption` ends those commands only, and the procedure goes on after them; inside an anonymous procedure it ends the procedure around.
//! Every answer is NetLogo 7.0.4's, recorded by running the same program through its bridge
//! (2026-12-03; an error is the message, or None), so no NetLogo is needed here. Each case is a
//! body for `main` and the procedures it calls, run as `random-seed 42 setup N` (N turtles, as each
//! case says) then `main` in a world of radius 4; then the globals `g1` to `g5` as the run left them
//! (`|` between), and the error.

mod common;

use common::blank;
use logos_engine_native::Value;

const CODE: &str = r#"globals [ g1 g2 g3 g4 g5 ]
directed-link-breed [ arrows arrow ]
turtles-own [ a b m tgt ]
patches-own [ p q ]
links-own [ w ]
to init-turtle
  set a random 10
  set b random 5
  set m (list)
  set tgt nobody
end
to setup [ n ]
  clear-all
  resize-world -4 4 -4 4
  reset-ticks
  set g1 9
  set g2 9
  set g3 (list 1 2 3)
  set g4 nobody
  set g5 turtles
  ask patches [ set p random 10 set q 0 ]
  crt n [ init-turtle setxy random-xcor random-ycor ]
end
"#;

/// (main's body, other procedures, the error, g1 to g5 as printed, turtles made by setup).
const CASES: &[(&str, &str, Option<&str>, &str, u32)] = &[
    // s1
    (
        r####"s1"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"5|9|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s2
    (
        r####"s2"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"1|6|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s3
    (
        r####"s3"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"7|9|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s4
    (
        r####"s4"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s5
    (
        r####"s5"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s6
    (
        r####"s6"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"12|9|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s7
    (
        r####"s7"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s8
    (
        r####"s8"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        Some(r####"this code can't be run by a turtle, only by the observer"####),
        r####"9|9|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s9
    (
        r####"s9"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"3|4|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s10
    (
        r####"s10"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"3|4|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s11
    (
        r####"s11"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"2|9|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s12
    (
        r####"s12"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s13
    (
        r####"s13"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"5|9|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s14
    (
        r####"s14"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"5|9|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s15
    (
        r####"s15"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s16
    (
        r####"s16"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"4|9|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s17
    (
        r####"s17"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"513|9|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s18
    (
        r####"s18"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"513|513|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s19
    (
        r####"s19"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"9|9|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s20
    (
        r####"s20"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"3|9|[1 2 3]|nobody|turtles"####,
        3,
    ),
    // s2b
    (
        r####"carefully [ s1 ] [ ] set g2 11"####,
        r####"to s1 carefully [ stop ] [ ] set g1 5 end
to s2 carefully [ set g1 1 ] [ stop ] set g2 6 end
to s3 with-local-randomness [ stop ] set g1 7 end
to s4 ask turtles [ carefully [ stop ] [ ] set a 5 ] end
to s5 foreach [1 2] [ x -> carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s6 repeat 3 [ carefully [ stop ] [ ] set g1 g1 + 1 ] end
to s7 carefully [ error "x" ] [ stop ] set g2 8 end
to s8 ask-concurrent turtles [ stop set a 7 ] set g1 9 end
to s9 carefully [ ask turtles [ stop ] set g2 4 ] [ ] set g1 3 end
to s10 carefully [ carefully [ stop ] [ ] set g2 4 ] [ ] set g1 3 end
to s11 carefully [ if true [ stop ] ] [ ] set g1 2 end
to s12 run [ -> carefully [ stop ] [ ] set g1 8 ] set g2 1 end
to s13 carefully [ foreach [1] [ x -> stop ] set g2 2 ] [ ] set g1 5 end
to s14 with-local-randomness [ foreach [1] [ x -> stop ] set g2 2 ] set g1 5 end
to s15 every 0 [ stop ] set g1 4 end
to s16 without-interruption [ stop ] set g1 4 end
to s17 carefully [ stop ] [ ] set g1 random 1000 end
to s18 with-local-randomness [ set g1 random 1000 stop ] set g2 random 1000 end
to s19 ask turtles [ with-local-randomness [ stop ] set a 5 ] end
to s20 carefully [ loop [ stop ] ] [ ] set g1 3 end"####,
        None,
        r####"5|11|[1 2 3]|nobody|turtles"####,
        3,
    ),
];

#[test]
fn recorded_answers() {
    let mut failures = Vec::new();
    for (body, extra, err, globals, n) in CASES {
        let code = format!("{CODE}{extra}\nto main\n  {body}\nend\n");
        let mut m = blank(&code);
        let ran = m.run(&format!("random-seed 42 setup {n}"));
        assert!(ran.is_ok(), "{body}: setup {ran:?}");
        let ran = m.run("main");
        let got_err = ran.err().map(|e| e.to_string());
        let want_err = err.map(str::to_string);
        let got = match m.report(r#"(word g1 "|" g2 "|" g3 "|" g4 "|" g5)"#) {
            Ok(Value::String(s)) => s.to_string(),
            other => panic!("the globals are {other:?}"),
        };
        if got_err != want_err || got != *globals {
            failures.push(format!(
                "{body}\n   NetLogo: {want_err:?} {globals}\n   native:  {got_err:?} {got}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        CASES.len(),
        failures.join("\n")
    );
}
