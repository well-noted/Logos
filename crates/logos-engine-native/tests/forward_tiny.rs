//! `forward` and `back` leave a turtle where it is for a distance of at most 3.2e-15, where
//! `jump` moves it (`forward` in `src/prims/turtles.rs`, `World::forward_turtle`). Recorded from
//! NetLogo 7.0.4 headless as a black box, 2026-11-17: a turtle at (0.5, 0.5) heading 0, the
//! y after `fd d`, `fd -d`, `bk d` and `jump d`. Chaos in a Box's binary search for a collision
//! halves its step down to 2^-64 of a step, and parted from NetLogo at step 61 where a step of
//! 2.8e-15 moved native's ball across the top edge.

mod common;

use common::{blank, with_big_stack};
use logos_engine_native::Value;

fn y_after(m: &mut logos_engine_native::Model, commands: &str) -> String {
    m.run(&format!(
        "ask turtle 0 [ setxy 0.5 0.5 set heading 0 {commands} ]"
    ))
    .unwrap();
    match m.report("(word [ ycor ] of turtle 0)") {
        Ok(Value::String(s)) => s.to_string(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn tiny_steps_are_no_steps() {
    with_big_stack(|| {
        let mut m = blank("");
        m.run("clear-all crt 1").unwrap();
        // (distance, NetLogo's y after fd d, after fd -d, after jump d)
        for (d, fd, fd_back, jump) in [
            ("1.0E-16", "0.5", "0.5", "0.5000000000000001"),
            ("1.0E-15", "0.5", "0.5", "0.500000000000001"),
            ("3.0E-15", "0.5", "0.5", "0.500000000000003"),
            ("3.2E-15", "0.5", "0.5", "0.5000000000000032"),
            (
                "3.21E-15",
                "0.5000000000000032",
                "0.4999999999999968",
                "0.5000000000000032",
            ),
            (
                "4.0E-15",
                "0.500000000000004",
                "0.499999999999996",
                "0.500000000000004",
            ),
            (
                "1.0E-14",
                "0.50000000000001",
                "0.49999999999999",
                "0.50000000000001",
            ),
        ] {
            assert_eq!(y_after(&mut m, &format!("fd {d}")), fd, "fd {d}");
            assert_eq!(y_after(&mut m, &format!("fd (- {d})")), fd_back, "fd -{d}");
            assert_eq!(y_after(&mut m, &format!("bk {d}")), fd_back, "bk {d}");
            assert_eq!(y_after(&mut m, &format!("jump {d}")), jump, "jump {d}");
        }
    });
}
