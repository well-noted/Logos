//! `sort-by` gives the same results and draws the same random numbers whether the model runs as
//! the tree, as closures, or as machine code (`--features jit`). The predicates here draw
//! random numbers, so a mode that called them in another order, or another number of times,
//! would show in the sorted lists and in the next number drawn after them.
//!
//! Which way a model runs is fixed for a process by its environment, so the test runs itself
//! again as a child process for each way and compares what they write (as `tests/jit.rs` does).
//! `src/prims/sortby.rs` is the one `sort-by` all of them call; against NetLogo 7.0.4 it is held
//! by `tests/sort_by.rs`.

mod common;

use common::{blank, with_big_stack};
use logos_engine_native::Value;

const CODE: &str = "globals [ out ]
to-report draws [ a b ] set out lput (random 1000000) out report (a mod 7) < (b mod 7) end
to-report spread [ a b ] set out lput (random 1000000) out report [ pxcor ] of (patches with [ pycor = 0 and pxcor < 5 ]) = [ pxcor ] of (patches with [ pycor = 0 and pxcor < 5 ]) and a <= b end
to run-it
  random-seed 11
  set out []
  let l1 n-values 40 [ i -> (i * 37) mod 101 ]
  let s1 sort-by [ [ a b ] -> draws a b ] l1
  let s2 sort-by [ [ a b ] -> (a mod 7) <= (b mod 7) ] l1
  let s3 sort-by [ [ a b ] -> a > b ] n-values 12 [ i -> (i * 5) mod 9 ]
  let s4 sort-by [ [ a b ] -> spread a b ] n-values 9 [ i -> (i * 4) mod 7 ]
  let s5 sort-by [ [ a b ] -> [ pxcor ] of a < [ pxcor ] of b ] (patches with [ pycor = 0 and pxcor < 6 ])
  set out lput (list s1 s2 s3 s4 (map [ p -> [ pxcor ] of p ] s5) (random 1000000)) out
end";

fn text(value: &Value, out: &mut String) {
    match value {
        Value::Number(n) => out.push_str(&format!("{n} ")),
        Value::List(items) => {
            out.push('[');
            items.iter().for_each(|v| text(v, out));
            out.push(']');
        }
        other => out.push_str(&format!("{other:?} ")),
    }
}

/// Written by the child: the numbers the predicates drew, the sorted lists and the next number.
#[test]
fn child_writes_the_sorts() {
    let Some(path) = std::env::var_os("LOGOS_SORT_OUT") else {
        return;
    };
    with_big_stack(move || {
        let mut m = blank(CODE);
        #[cfg(feature = "jit")]
        if std::env::var_os("LOGOS_SORT_SET").is_some() {
            m.set_jit(true).unwrap();
        }
        m.run("run-it").unwrap();
        let mut s = String::new();
        text(&m.report("out").unwrap(), &mut s);
        std::fs::write(path, s).unwrap();
    });
}

fn child(name: &str, env: &[(&str, &str)]) -> String {
    let out = std::env::temp_dir().join(format!("logos-sort-{}-{name}.txt", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "child_writes_the_sorts", "--test-threads", "1"])
        .env("LOGOS_SORT_OUT", &out);
    for name in [
        "LOGOS_JIT",
        "LOGOS_NATIVE_CLOSURES",
        "LOGOS_JIT_WARM",
        "LOGOS_JIT_SYNC",
        "LOGOS_JIT_LEAST",
    ] {
        command.env_remove(name);
    }
    command.envs(env.iter().copied());
    let ran = command.output().unwrap();
    assert!(
        ran.status.success(),
        "the child {name} failed:\n{}\n{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    let wrote = std::fs::read_to_string(&out).unwrap_or_else(|e| panic!("the child {name}: {e}"));
    let _ = std::fs::remove_file(&out);
    wrote
}

#[test]
fn sort_by_gives_the_same_in_every_mode() {
    let tree = child("tree", &[("LOGOS_NATIVE_CLOSURES", "0")]);
    assert!(tree.len() > 200, "the tree wrote {tree}");
    let closures = child("closures", &[("LOGOS_NATIVE_CLOSURES", "1")]);
    assert_eq!(closures, tree, "closures against the tree");
    #[cfg(feature = "jit")]
    {
        let at_once = child(
            "jit-at-once",
            &[
                ("LOGOS_NATIVE_CLOSURES", "1"),
                ("LOGOS_JIT", "1"),
                ("LOGOS_JIT_WARM", "0"),
                ("LOGOS_JIT_SYNC", "1"),
                ("LOGOS_JIT_LEAST", "1"),
            ],
        );
        assert_eq!(at_once, tree, "machine code against the tree");
        let by_setting = child(
            "jit-set",
            &[
                ("LOGOS_SORT_SET", "1"),
                ("LOGOS_JIT_WARM", "0"),
                ("LOGOS_JIT_SYNC", "1"),
            ],
        );
        assert_eq!(
            by_setting, tree,
            "machine code turned on by the host against the tree"
        );
    }
}
