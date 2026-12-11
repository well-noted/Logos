//! `member?` of a patch in a list of patches gives the same answer whether the list is scanned
//! (16 patches or fewer) or indexed (more, `prims/lists.rs`): for every patch, for lists made
//! once and asked many times, for a list made fresh at each question, and for agents of the
//! wrong kind.

mod common;

use common::blank;

const CODE: &str = "globals [ east few corner ]
to setup
  set east patches with [ pxcor > 0 ]
  set few patches with [ pxcor = 0 and pycor >= 0 and pycor < 5 ]
  set corner patches with [ pxcor < -10 and pycor < -10 ]
  crt 3
end
to-report east-ok report all? patches [ (member? self east) = (pxcor > 0) ] end
to-report few-ok report all? patches [ (member? self few) = (pxcor = 0 and pycor >= 0 and pycor < 5) ] end
to-report alternating-ok
  report all? patches [ ((member? self east) = (pxcor > 0)) and ((member? self corner) = (pxcor < -10 and pycor < -10)) ]
end
to-report fresh-ok report all? patches [ (member? self (patches with [ pycor > 3 ])) = (pycor > 3) ] end
to-report turtle-not-member report not member? turtle 0 east end";

fn yes(m: &mut logos_engine_native::Model, test: &str) -> bool {
    matches!(
        m.report(test),
        Ok(logos_engine_native::Value::Boolean(true))
    )
}

#[test]
fn member_of_a_list_of_patches_indexed_or_scanned() {
    let mut m = blank(CODE);
    m.run("setup").unwrap();
    // More rounds than the JIT's default number of runs before it compiles a body (32).
    for round in 0..40 {
        for test in [
            "east-ok",
            "few-ok",
            "alternating-ok",
            "fresh-ok",
            "turtle-not-member",
        ] {
            assert!(yes(&mut m, test), "round {round}: {test}");
        }
    }
}

/// Sets of patches made before a `resize-world` (to a world with as many patches and with
/// fewer) or a `clear-all`, asked about three times each: the first question scans the list and
/// the later ones read its index, so the three counts must agree (the scan the engine made
/// before the index, `World::is_member`, compares the list's patch numbers). Counts for sets
/// made in the world they are asked in are NetLogo 7.0.4's (the equality tool). For
/// a set made before a `resize-world` NetLogo counts no members (its patches are gone) where the
/// engine, before the index as after, counts the patches whose numbers the set holds; that
/// difference is the same with the index as without it.
const RESIZED: &str = "globals [ east east2 east3 ]
to-report counts [ s ] report n-values 3 [ count patches with [ member? self s ] ] end";

fn counts(m: &mut logos_engine_native::Model, set: &str) -> Vec<String> {
    match m.report(&format!("counts {set}")).unwrap() {
        logos_engine_native::Value::List(xs) => xs.iter().map(|x| format!("{x:?}")).collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn member_of_patches_made_before_resize_world_or_clear_all() {
    let mut m = blank(RESIZED);
    for round in 0..40 {
        m.run("clear-all resize-world 0 19 0 19 set east patches with [ pxcor > 0 ]")
            .unwrap();
        let n380 = format!("{:?}", logos_engine_native::Value::Number(380.0));
        let n55 = format!("{:?}", logos_engine_native::Value::Number(55.0));
        assert_eq!(
            counts(&mut m, "east"),
            vec![n380.clone(); 3],
            "round {round}"
        );
        // Fewer patches (11 x 11) than the first world, then as many again (0 to 10 each way).
        m.run("resize-world -5 5 -5 5 set east2 patches with [ pxcor > 0 ]")
            .unwrap();
        for set in ["east", "east2"] {
            let c = counts(&mut m, set);
            assert!(c.iter().all(|x| *x == c[0]), "round {round}, {set}: {c:?}");
        }
        assert_eq!(
            counts(&mut m, "east2"),
            vec![n55.clone(); 3],
            "round {round}"
        );
        m.run("resize-world 0 10 0 10 set east3 patches with [ pxcor > 5 ]")
            .unwrap();
        assert_eq!(
            counts(&mut m, "east3"),
            vec![n55.clone(); 3],
            "round {round}"
        );
        for set in ["east", "east2"] {
            let c = counts(&mut m, set);
            assert!(c.iter().all(|x| *x == c[0]), "round {round}, {set}: {c:?}");
        }
        // `clear-all` keeps the patches (and clears the globals, so the sets are kept aside).
        m.run("let a east let b east2 let c east3 clear-all set east a set east2 b set east3 c")
            .unwrap();
        assert_eq!(
            counts(&mut m, "east3"),
            vec![n55.clone(); 3],
            "round {round}"
        );
        for set in ["east", "east2", "east3"] {
            let c = counts(&mut m, set);
            assert!(c.iter().all(|x| *x == c[0]), "round {round}, {set}: {c:?}");
        }
    }
}
