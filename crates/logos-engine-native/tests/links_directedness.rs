//! Whether `links` are directed goes back to neither when the last link with no breed dies, by
//! `die` or with a turtle at its end, as after `clear-links`; a link of the other kind can then
//! be made (`src/world.rs`). Recorded from NetLogo 7.0.4 headless as a black box, 2026-11-16:
//! the `directed-links` field of `export-world` after each step.

mod common;

use common::{blank, with_big_stack};

/// The `directed-links` field of the world file.
fn directedness(m: &mut logos_engine_native::Model) -> &'static str {
    let file = m.world_file();
    for word in ["UNDIRECTED", "NEITHER", "DIRECTED"] {
        if file.contains(&format!("\"\"{word}\"\"")) {
            return word;
        }
    }
    panic!("no directed-links field")
}

#[test]
fn links_take_either_direction_once_the_last_is_gone() {
    with_big_stack(|| {
        let mut m = blank("");
        m.run("clear-all crt 4 ask turtle 0 [ create-link-with turtle 1 ]")
            .unwrap();
        assert_eq!(directedness(&mut m), "UNDIRECTED");
        m.run("ask links [ die ]").unwrap();
        assert_eq!(directedness(&mut m), "NEITHER");
        m.run("ask turtle 0 [ create-link-to turtle 1 ]").unwrap();
        assert_eq!(directedness(&mut m), "DIRECTED");
        m.run("ask turtle 1 [ die ]").unwrap();
        assert_eq!(directedness(&mut m), "NEITHER");
        m.run("ask turtle 0 [ create-link-with turtle 2 ]").unwrap();
        assert_eq!(directedness(&mut m), "UNDIRECTED");
    });
}

/// `set breed` never takes a link between having no breed and having one, not even the world's
/// only link; between two breeds it does (NetLogo 7.0.4, measured as a black box).
#[test]
fn a_link_keeps_whether_it_has_a_breed() {
    with_big_stack(|| {
        let mut m = blank(
            "directed-link-breed [ arrows arrow ]
undirected-link-breed [ roads road ]
to-report try [ cmds ]
  let r \"ok\"
  carefully [ run cmds ] [ set r error-message ]
  report r
end",
        );
        let both = "You cannot have both breeded and unbreeded links in the same world.";
        let shown = |m: &mut logos_engine_native::Model, r: &str| match m.report(r) {
            Ok(logos_engine_native::Value::String(s)) => s.to_string(),
            other => panic!("{r}: {other:?}"),
        };
        for (setup, change, want, counts) in [
            (
                "ask turtle 0 [ create-link-with turtle 1 ]",
                "ask links [ set breed arrows ]",
                both,
                "[1 0]",
            ),
            (
                "ask turtle 0 [ create-arrow-to turtle 1 ]",
                "ask arrows [ set breed links ]",
                both,
                "[1 1]",
            ),
            (
                "ask turtle 0 [ create-road-with turtle 1 ]",
                "ask roads [ set breed arrows ]",
                "ok",
                "[1 1]",
            ),
        ] {
            m.run(&format!("clear-all crt 3 {setup}")).unwrap();
            assert_eq!(
                shown(&mut m, &format!("try [ -> {change} ]")),
                want,
                "{change}"
            );
            assert_eq!(
                shown(&mut m, "(word (list count links count arrows))"),
                counts,
                "{change}"
            );
        }
    });
}
