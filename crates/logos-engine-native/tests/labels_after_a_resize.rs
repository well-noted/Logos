//! A world made larger or smaller has a label and a label color for each of its patches, none
//! of them set (NetLogo Dictionary, `resize-world`), however the patches were cleared before.

mod common;

use common::blank;
use logos_engine_native::{Model, Value};

fn number(m: &mut Model, reporter: &str) -> f64 {
    match m.report(reporter).unwrap() {
        Value::Number(x) => x,
        other => panic!("{reporter}: {other:?}"),
    }
}

#[test]
fn a_resized_world_has_labels_for_its_patches() {
    let before = [
        "",
        "clear-all",
        "ask patches [ set plabel 3 set plabel-color red ] clear-patches",
    ];
    let machine_code = cfg!(feature = "jit");
    for (jit, before) in before.iter().flat_map(|b| [(false, b), (machine_code, b)]) {
        let mut m = blank("");
        m.set_jit(jit).unwrap();
        for (corner, count) in [(6, 169.0), (2, 25.0), (9, 361.0)] {
            m.run(&format!(
                "{before} resize-world (- {corner}) {corner} (- {corner}) {corner}"
            ))
            .unwrap();
            assert_eq!(
                number(&mut m, "count patches with [ plabel = \"\" ]"),
                count
            );
            assert_eq!(number(&mut m, "min [ plabel-color ] of patches"), 9.9);
            assert_eq!(number(&mut m, "max [ plabel-color ] of patches"), 9.9);
            m.run(&format!("ask patch {corner} (- {corner}) [ set plabel 7 ]"))
                .unwrap();
            assert_eq!(number(&mut m, "count patches with [ plabel = 7 ]"), 1.0);
        }
    }
}
