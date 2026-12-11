//! The shortcuts for `precision`, number text, `item` of a string and `with [ distance myself
//! <= r ... ]` (`prims/math.rs`, `dump.rs`, `closure.rs`) against NetLogo 7.0.4's own values.
//! `CODE` below is exactly the program that ran as a model's setup in NetLogo through the bridge
//! (the equality tool, `--dump-step 0`, model `Speed Probe.nlogox`, 2026-11-23), and `tests/data/speed_paths_netlogo.txt` is its `out` from the exported
//! world. Here it runs four times, so code compiled after warming up is checked too.
//!
//! Where the native engine parts from NetLogo:
//! - 12, `word 4.9E-324`: "4.9E-324" (a subnormal, `dump.rs` lists it);
//! - 22, `item 1e10 "abc"`: NetLogo names element 2,147,483,647, the index as an int;
//! - 24, `item 1 "a😀b"`: NetLogo indexes UTF-16, and the item is a lone surrogate ("?").
//!
//! What the items cover (NetLogo's numbering): 0-11 and 45-50 `precision` (halves, signs,
//! subnormals, places beyond 22 both ways); 13-20 and 41-44 number text (41-44 are not whole
//! numbers, so they reach `java_digits`; 15 and 16 are whole numbers, printed without it);
//! 21-26 and 51-53 `item` of strings; 27-41 and 57-64 `with [ distance myself <= r ... ]` on a
//! 20 x 20 torus and a 6 x 9 one (the narrowest the shortcut takes with r = 1: 6 x 6 is too
//! small), with a later operand that runs commands (27, 28), a pure nested `and` (58), the set
//! reaching `one-of` through a reporter (60), no `myself` (61), a condition drawing random numbers
//! (62: the shortcut keeps the draws) and a dead turtle (63); 54-55 `reduce sentence`; 56 `[ v ]
//! of nobody`; 65 a reporter of `list` calls 1000 deep; 66-86 the order `replace-item` and
//! `insert-item` work out their inputs (`bump` records each one in `seen`): index, list, value,
//! with the index checked at once but the value worked out before a second input that is not a
//! list or string fails (72-73, 80-81), the same with random draws (70-71), and in-place
//! `set xs replace-item i xs v`, `lput` and `fput` on a local (86).
//! Lines 32-38 count `with` sets through
//! `kept` (a reporter) so `with` compiles on its own, except 38 (`one-of turtles with`, the
//! `OneOfWith` arm, which takes no shortcut).
//!
//! `precision 1.5 -3e9` and `precision 4.9e-324 -2147483647` stop NetLogo with an internal
//! `java.lang.ArithmeticException: Underflow` that `carefully` does not catch, so they have no
//! recorded value (`prims/math.rs` tests them for not overflowing).

mod common;

use logos_engine_native::{Interface, Model, Topology, Value};

const CODE: &str = r#"globals [ out seen ]
breed [ cats cat ]

to note [ x ] set out lput x out end
to-report kept [ s ] report count s end

to-report step fd 5 report true end
to-report mover ask turtle 3 [ setxy 0 0 ] report true end
to-report killer ask myself [ die ] report true end
to-report kept-one [ s ] report [ who ] of one-of s end
to-report draws random-seed 5 let a kept turtles with [ distance myself <= 1 and random 2 = 0 ] report (list a random 1000000) end
to-report deep [ n ] report ifelse-value n = 0 [ (list n) ] [ deep (n - 1) ] end
to-report bump [ x ] set seen lput x seen report x end
to-report bump-list [ x ] set seen lput x seen report [ 10 20 30 40 ] end
to-report in-place
  let xs [ 10 20 30 40 ]
  set seen []
  set xs replace-item (bump 2) xs (bump 5)
  set xs lput (bump 7) xs
  set xs fput (bump 8) xs
  report (list xs seen)
end

to setup
  clear-all
  set out []
  ;; precision
  note precision 2.5 0
  note precision -2.5 0
  note precision 0.285 2
  note precision 1.005 2
  note precision -1e-300 2
  note precision 2251799813685247.5 0
  note precision 1234567.891 -3
  note precision 0.1 23
  note precision 5e-324 3
  note precision 1234567.123456789 9
  note precision 3.14159 3
  note precision -2.675 2
  ;; number text
  note (word 4.9E-324)
  note (word 1.0E-5)
  note (word 0.001)
  note (word 1.0E7)
  note (word 9.007199254740991E15)
  note (word 141.205718994140625)
  note (word (0.1 + 0.2))
  note (word (1 / 3))
  note (word 123456.789)
  ;; item of strings
  note item 1 "abc"
  let big 1e10
  let three 3
  carefully [ note item big "abc" ] [ note error-message ]
  carefully [ note item three "abc" ] [ note error-message ]
  note item 1 "a😀b"
  let long ""
  repeat 10000 [ set long word long "x" ]
  set long word long "y"
  note item 9999 long
  note item 10000 long
  ;; with [ distance myself <= r ... ]
  resize-world -10 10 -10 10
  crt 2 [ set heading 90 ]
  ask turtle 0 [ setxy 0 0 ]
  ask turtle 1 [ setxy 5 0 ]
  ask turtle 0 [ let a turtles with [ distance myself <= 1 and step ] note count a ]
  clear-turtles
  crt 4
  ask turtles [ setxy 0 who * 3 ]
  ask turtle 3 [ setxy 8 8 ]
  ask turtle 0 [ let a turtles with [ distance myself <= 1 and mover ] note count a ]
  clear-turtles
  crt 3 [ setxy 0 0 ]
  carefully [ ask turtle 0 [ note count turtles with [ distance myself <= 1 and killer ] ] ] [ note error-message ]
  clear-turtles
  carefully [ note count turtles with [ distance myself <= 1 ] ] [ note error-message ]
  random-seed 11
  crt 60 [ setxy (floor (random-xcor * 2)) / 2 (floor (random-ycor * 2)) / 2 ]
  create-cats 60 [ setxy random-xcor random-ycor ]
  carefully [ note count turtles with [ distance myself <= 1 ] ] [ note error-message ]
  note map [ t -> [ kept turtles with [ distance myself <= 1 ] ] of t ] sort turtles
  note map [ t -> [ kept cats with [ distance myself <= 1.5 and color > 0 ] ] of t ] sort turtles
  note map [ t -> [ kept (turtle-set turtle 1 turtle 2 cats) with [ distance myself < 2 ] ] of t ] sort turtles
  note map [ t -> [ kept (turtles-on patches with [ pxcor < 3 ]) with [ distance myself <= 2 ] ] of t ] sort turtles
  note map [ t -> [ kept turtles with [ color > -1 and distance myself <= 1 ] ] of t ] sort turtles
  note map [ t -> [ any? other turtles with [ distance myself <= 0.7 ] ] of t ] sort turtles
  note map [ t -> [ [ who ] of one-of turtles with [ distance myself <= 2 ] ] of t ] sort turtles
  note map [ p -> [ kept turtles with [ distance myself <= 1 ] ] of p ] sort patches
  ;; a torus of width 6, the narrowest the shortcut takes with r = 1
  resize-world 0 5 0 5
  random-seed 12
  crt 40 [ setxy (floor (random-xcor * 2)) / 2 (floor (random-ycor * 2)) / 2 ]
  note map [ t -> [ kept turtles with [ distance myself <= 1 ] ] of t ] sort turtles
  note map [ t -> [ kept turtles with [ distance myself < 1.5 and who mod 2 = 0 ] ] of t ] sort turtles
  ;; review of the round-2 bundle (2026-11-23): number text that reaches java_digits
  note (word 12345678.9)
  note (word 10000000.1)
  note (word 9999999.999999998)
  note (word 0.0010000000000000002)
  ;; precision: signs, subnormals, extreme places
  note precision -0.3 0
  note precision -0.7 0
  note precision -5e-324 3
  note precision -4.9e-324 0
  note precision 1e-300 22
  note precision 123.456 -22
  ;; precision 1.5 -3e9 and precision 4.9e-324 -2147483647 stop NetLogo 7.0.4 with an internal
  ;; java.lang.ArithmeticException: Underflow that carefully does not catch, so they are not here.
  ;; item of strings at the edges
  let minus-one -1
  carefully [ note item minus-one "abc" ] [ note error-message ]
  let empty ""
  carefully [ note item 0 empty ] [ note error-message ]
  note item -0.5 "abc"
  ;; reduce sentence
  note reduce sentence n-values 40 [ i -> (list i) ]
  note reduce sentence (list [] "a" [[1]] true)
  ;; [ v ] of nobody
  carefully [ note [ heading ] of nobody ] [ note error-message ]
  ;; a 6 x 9 torus: the narrowest the shortcut takes with r = 1
  resize-world 0 5 0 8
  random-seed 13
  crt 40 [ setxy (floor (random-xcor * 2)) / 2 (floor (random-ycor * 2)) / 2 ]
  note map [ t -> [ kept turtles with [ distance myself <= 1 ] ] of t ] sort turtles
  note map [ t -> [ kept turtles with [ (distance myself <= 1.5 and xcor > 0) and who >= 10 ] ] of t ] sort turtles
  note map [ t -> [ kept turtles with [ distance myself <= 1.5 and xcor > 0 and who >= 10 ] ] of t ] sort turtles
  note map [ t -> [ kept-one turtles with [ distance myself <= 2 ] ] of t ] sort turtles
  carefully [ note kept turtles with [ distance myself <= 1 ] ] [ note error-message ]
  note map [ t -> [ draws ] of t ] sort turtles
  ;; [ v ] of a turtle that died
  let ghost turtle 0
  ask ghost [ die ]
  carefully [ note [ heading ] of ghost ] [ note error-message ]
  ;; a reporter made of list calls itself 1000 deep
  note length deep 1000
  ;; replace-item and insert-item: the order NetLogo works out the three inputs
  set seen [] note replace-item (bump 1) (bump-list 2) (bump 3) note seen
  set seen [] note insert-item (bump 1) (bump-list 2) (bump 3) note seen
  random-seed 7 note replace-item (random 4) [ 10 20 30 40 ] (random 1000)
  random-seed 7 note insert-item (random 4) [ 10 20 30 40 ] (random 1000)
  set seen [] carefully [ note replace-item (bump 1) (bump 2) (bump 3) ] [ note error-message ] note seen
  set seen [] carefully [ note replace-item (bump "x") (bump-list 2) (bump 3) ] [ note error-message ] note seen
  set seen [] carefully [ note replace-item (bump 9) (bump-list 2) (bump 3) ] [ note error-message ] note seen
  set seen [] carefully [ note replace-item (bump 1) (bump "abc") (bump 3) ] [ note error-message ] note seen
  set seen [] carefully [ note insert-item (bump 1) (bump 2) (bump 3) ] [ note error-message ] note seen
  set seen [] carefully [ note insert-item (bump 9) (bump-list 2) (bump 3) ] [ note error-message ] note seen
  set seen [] carefully [ note insert-item (bump "x") (bump-list 2) (bump 3) ] [ note error-message ] note seen
  note in-place
  reset-ticks
end

to go
  tick
end
"#;

const KNOWN: [usize; 3] = [12, 22, 24];
/// NetLogo's item for the `killer` case, which the native engine doesn't note.
const KILLER: usize = 29;
const KILLER_TEXT: &str = "\"the KILLER procedure failed to report a result\"";

/// The items of a list as NetLogo writes it, at its top level.
fn items(text: &str) -> Vec<String> {
    let inner = &text[1..text.len() - 1];
    let (mut out, mut cur, mut depth, mut quoted, mut escaped) =
        (Vec::new(), String::new(), 0, false, false);
    for ch in inner.chars() {
        if quoted {
            cur.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                quoted = false;
            }
            continue;
        }
        match ch {
            '"' => quoted = true,
            '[' => depth += 1,
            ']' => depth -= 1,
            ' ' if depth == 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn netlogo() -> Vec<String> {
    items(include_str!("data/speed_paths_netlogo.txt").trim())
}

/// The native engine's `out` after `setup`, written as `show` writes it (strings quoted at
/// every depth), as NetLogo's exported world writes it.
fn native(m: &mut Model) -> Vec<String> {
    m.run("setup").unwrap();
    let out = m.report("out").unwrap();
    items(&logos_engine_native::dump::dump(m.world(), &out, true))
}

fn model() -> Model {
    let topology = Topology::new((0, 19), (0, 19), true, true).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    Model::new(common::language(), &[CODE], &interface, topology, 0).unwrap()
}

#[test]
fn shortcuts_give_netlogos_values() {
    // `deep 1000` recurses; the engine runs models on a large stack, as here.
    common::with_big_stack(shortcuts_give_netlogos_values_on_a_big_stack);
}

fn shortcuts_give_netlogos_values_on_a_big_stack() {
    let want = netlogo();
    assert_eq!(want[KILLER], KILLER_TEXT);
    let mut m = model();
    for round in 0..4 {
        let got = native(&mut m);
        assert_eq!(got.len(), want.len(), "round {round}");
        let numbered = |i: usize| i;
        let wrong: Vec<String> = (0..want.len())
            .filter(|i| !KNOWN.contains(&numbered(*i)) && got[*i] != want[*i])
            .map(|i| {
                format!(
                    "item {}: native {}, NetLogo {}",
                    numbered(i),
                    got[i],
                    want[i]
                )
            })
            .collect();
        assert!(wrong.is_empty(), "round {round}:\n{}", wrong.join("\n"));
    }
    // NetLogo can't print a negative zero apart from zero; the exact way gives +0.0.
    for text in [
        "precision -1e-300 2",
        "precision -0.3 0",
        "precision -5e-324 3",
    ] {
        match m.report(text).unwrap() {
            Value::Number(n) => assert_eq!(n.to_bits(), 0.0f64.to_bits(), "{text}"),
            other => panic!("{other:?}"),
        }
    }
}

/// NetLogo stops the `killer` reporter with an error once the turtle asking has died (item 29),
/// and so does the native engine.
#[test]
fn the_killer_case_gives_netlogos_error() {
    let want = netlogo();
    let got = common::with_big_stack(|| native(&mut model()));
    assert_eq!(got.len(), want.len());
    assert_eq!(got[KILLER], KILLER_TEXT);
}
