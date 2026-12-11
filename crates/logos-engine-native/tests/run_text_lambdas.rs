//! `run` and `runresult` text holding an anonymous procedure written as the input of `foreach`,
//! `map`, `filter`, `reduce`, `sort-by` or `n-values`, against NetLogo 7.0.4's own values. Text
//! runs as compiled code in fresh slots (`Machine::run_text_procedure`), and such an anonymous
//! procedure runs in the slots after its procedure's own (`closure/inline.rs`), so the text's
//! slots must reach that far. The code below ran as a model's setup in NetLogo through the bridge
//! (the equality tool, `--dump-step 0`, 2026-11-26), and
//! `tests/data/run_text_lambdas_netlogo.txt` is its `out` from the exported world. After each
//! case `out` gets the next `random 1000000`, so a case that draws more or fewer numbers, or in
//! another order, shows. The cases: each of the six with text reading the caller's inputs and
//! locals, a `let` in the anonymous command, nested anonymous procedures, a caller with many
//! locals, a caller keeping its locals in a frame, `run` and `runresult` called from inside an
//! anonymous procedure (and text reading that procedure's input), random draws in the text's
//! anonymous procedures, and text calling a procedure that runs text itself. Setup runs 40 times,
//! more than the 32 runs after which machine code is made for a body.

mod common;

use logos_engine_native::{Interface, Model, Topology, Value};

const CODE: &str = r#"globals [ out ]

to note [ x ] set out lput x out end
to next note random 1000000 end

to foreach-text [ k ] run "foreach [1 2 3] [ x -> note x * k ]" end
to-report map-text [ k ] report runresult "map [ x -> x * 2 + k ] [1 2 3]" end
to-report map-captured [ k ] let j k + 1 report runresult "map [ x -> x * k + j ] [1 2 3]" end
to-report filter-text [ k ] report runresult "filter [ x -> x > k ] [1 2 3 4 5]" end
to-report reduce-text [ k ] report runresult "reduce [ [a b] -> a * 10 + b + k ] [1 2 3]" end
to-report sort-by-text [ k ] report runresult "sort-by [ [a b] -> a > b ] (list k 3 1 2)" end
to-report n-values-text [ k ] report runresult "n-values 4 [ i -> i * k ]" end
to let-in-text [ k ] run "foreach [1 2 3] [ x -> let y x * x + k note y ]" end
to-report nested-text [ k ] report runresult "map [ x -> map [ y -> x * y + k ] [1 2] ] [1 2 3]" end
to nested-foreach-text [ k ] run "foreach [1 2] [ x -> foreach [10 20] [ y -> note x + y + k ] ]" end
to-report many-locals [ k ]
  let a 1 let b 2 let c 3 let d 4
  report runresult "map [ x -> x + a + b + c + d + k ] [100 200]"
end
to-report map-captured-framed [ k ]
  let f [ -> 0 ]
  let j k + 1
  report sentence (runresult "map [ x -> x * k + j ] [1 2 3]") (runresult f)
end
to-report from-lambda [ k ] report map [ x -> runresult "map [ y -> y + k ] [10 20]" ] [1 2] end
to-report from-lambda-reads [ k ] report map [ x -> runresult "x * 100" ] [1 2] end
to from-foreach [ k ] foreach [1 2] [ x -> run "foreach [5 6] [ y -> note y * x + k ]" ] end
to-report random-text [ k ] report runresult "map [ x -> random 1000 ] [1 2 3]" end
to random-run [ k ] run "foreach [1 2 3] [ x -> note random 1000 + k ]" end
to-report n-values-random [ k ] report runresult "n-values 5 [ i -> random 100 + i ]" end
to-report text-calls [ k ] report runresult "map [ x -> map-text x ] [1 2]" end
to-report reduce-sort-text [ k ] report runresult "reduce [ [a b] -> a + b ] sort-by [ [a b] -> a < b ] n-values 5 [ i -> i * k ]" end

to setup
  clear-all
  set out []
  random-seed 7
  carefully [ foreach-text 5 ] [ note error-message ] next
  carefully [ note map-text 5 ] [ note error-message ] next
  carefully [ note map-captured 5 ] [ note error-message ] next
  carefully [ note filter-text 2 ] [ note error-message ] next
  carefully [ note reduce-text 5 ] [ note error-message ] next
  carefully [ note sort-by-text 5 ] [ note error-message ] next
  carefully [ note n-values-text 5 ] [ note error-message ] next
  carefully [ let-in-text 5 ] [ note error-message ] next
  carefully [ note nested-text 5 ] [ note error-message ] next
  carefully [ nested-foreach-text 5 ] [ note error-message ] next
  carefully [ note many-locals 5 ] [ note error-message ] next
  carefully [ note map-captured-framed 5 ] [ note error-message ] next
  carefully [ note from-lambda 5 ] [ note error-message ] next
  carefully [ note from-lambda-reads 5 ] [ note error-message ] next
  carefully [ from-foreach 5 ] [ note error-message ] next
  carefully [ note random-text 5 ] [ note error-message ] next
  carefully [ random-run 5 ] [ note error-message ] next
  carefully [ note n-values-random 5 ] [ note error-message ] next
  carefully [ note text-calls 5 ] [ note error-message ] next
  carefully [ note reduce-sort-text 3 ] [ note error-message ] next
  reset-ticks
end

to go
  tick
end
"#;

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

/// `out`'s items as the exported world writes them: strings quoted, a quote in one as `\"`.
fn shown(m: &mut Model) -> Vec<String> {
    let Value::List(pairs) = m
        .report("map [ x -> list (is-string? x) (word x) ] out")
        .unwrap()
    else {
        panic!("out is a list");
    };
    pairs
        .iter()
        .map(|pair| match pair {
            Value::List(p) => match (p.iter().next(), p.iter().nth(1)) {
                (Some(Value::Boolean(true)), Some(Value::String(s))) => {
                    format!("\"{}\"", s.replace('"', "\\\""))
                }
                (Some(Value::Boolean(false)), Some(Value::String(s))) => s.to_string(),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn text_with_anonymous_procedures_gives_netlogos_values() {
    let want = items(include_str!("data/run_text_lambdas_netlogo.txt").trim());
    let topology = Topology::new((0, 19), (0, 19), true, true).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let mut m = Model::new(common::language(), &[CODE], &interface, topology, 0).unwrap();
    for round in 0..40 {
        m.run("setup").unwrap();
        let got = shown(&mut m);
        let wrong: Vec<String> = (0..want.len().max(got.len()))
            .filter(|i| got.get(*i) != want.get(*i))
            .map(|i| {
                format!(
                    "item {i}: native {:?}, wanted {:?}",
                    got.get(i),
                    want.get(i)
                )
            })
            .collect();
        assert!(wrong.is_empty(), "round {round}:\n{}", wrong.join("\n"));
    }
}
