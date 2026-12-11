//! Variable names in `export-world` are lower case as NetLogo 7.0.4's Java writes them
//! (`dump::java_lowercase`): a capital sigma is a final ς at the end of its word, after a
//! cased letter in it, where Rust's lower case follows Unicode's rule. Recorded from NetLogo
//! 7.0.4 headless as a black box, 2026-11-17: the GLOBALS names of a model whose globals are
//! the 17 below; the last is written with a small σ, as Anisogamy's slider is, which NetLogo
//! writes `mutation-ς` too.

mod common;

use common::{blank, with_big_stack};

#[test]
fn names_are_lower_case_as_java_writes_them() {
    with_big_stack(|| {
        let mut m = blank(
            "globals [ aΣ a-Σ Σ Σa a-Σ-b a1Σ a_Σ aΣb a.Σ a'Σ aΣΣ a?Σ x-yΣ a--Σ aΣ? aΣ1 mutation-σ ]",
        );
        m.run("clear-all").unwrap();
        let file = m.world_file();
        let header = file
            .lines()
            .skip_while(|l| *l != "\"GLOBALS\"")
            .nth(1)
            .expect("the globals' names");
        let names: Vec<&str> = header
            .split(',')
            .map(|n| n.trim_matches('"'))
            .skip(9)
            .collect();
        assert_eq!(
            names,
            [
                "a'ς",
                "a--σ",
                "a-ς",
                "a-σ-b",
                "a.ς",
                "a1ς",
                "a?σ",
                "a_ς",
                "aς",
                "aς1",
                "aς?",
                "aσb",
                "aσς",
                "mutation-ς",
                "x-yς",
                "σ",
                "σa"
            ]
        );
    });
}
