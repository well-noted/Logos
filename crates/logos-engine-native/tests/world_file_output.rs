//! The OUTPUT section of `export-world` as NetLogo 7.0.4 writes it (`src/prims/world_file.rs`):
//! an area with no text, never written to or cleared, is the heading alone; text is one quoted
//! field after it. Recorded from NetLogo 7.0.4 headless (a model with an output widget,
//! `export-world` after each case), 2026-11-16, as a black box.
//! A long text is written in rows of 20,000 characters with a comma after each 10,000.

mod common;

use common::{blank, with_big_stack};

/// The rows from `"OUTPUT"` up to `"PLOTS"`.
fn output_rows(file: &str) -> Vec<String> {
    let lines: Vec<&str> = file.lines().collect();
    let at = lines
        .iter()
        .position(|l| *l == "\"OUTPUT\"")
        .expect("an OUTPUT section");
    lines[at..]
        .iter()
        .take_while(|l| **l != "\"PLOTS\"")
        .map(|l| (*l).to_owned())
        .collect()
}

#[test]
fn the_output_section_is_netlogos() {
    with_big_stack(|| {
        // (commands, NetLogo's rows)
        let cases: &[(&str, &[&str])] = &[
            ("", &["\"OUTPUT\""]),
            ("output-print \"x\" clear-output", &["\"OUTPUT\""]),
            (
                "output-print \"hello\"",
                &["\"OUTPUT\"", r#""""hello\n""""#],
            ),
            ("output-type \"a\"", &["\"OUTPUT\"", r#""""a""""#]),
            ("output-print \"\"", &["\"OUTPUT\"", r#""""\n""""#]),
            (
                "output-print \"say \\\"hi\\\"\"",
                &["\"OUTPUT\"", r#""""say \""hi\""\n""""#],
            ),
            (
                "output-print \"a\" output-print \"b\"",
                &["\"OUTPUT\"", r#""""a\nb\n""""#],
            ),
        ];
        for (commands, want) in cases {
            let mut m = blank("");
            m.set_output_area(true);
            m.run("clear-all").unwrap();
            if !commands.is_empty() {
                m.run(commands).unwrap();
            }
            assert_eq!(output_rows(&m.world_file()), *want, "{commands}");
        }
    });
}

#[test]
fn a_long_output_is_written_in_rows_of_20000_characters() {
    with_big_stack(|| {
        // NetLogo 7.0.4 headless, five `output-print` of "abcdefghi " 1000 times: 50,005
        // characters as rows of text [0, 20000), [20000, 40000) and [40000, 50005), each with a
        // comma after its first 10,000 characters.
        let mut m = blank("");
        m.set_output_area(true);
        m.run("clear-all let s \"\" repeat 1000 [ set s word s \"abcdefghi \" ] repeat 5 [ output-print s ]")
            .unwrap();
        let line = "abcdefghi ".repeat(1000);
        let text = format!("{line}\n").repeat(5);
        let piece = |a: usize, b: usize| text[a..b.min(text.len())].replace('\n', "\\n");
        let row = |a: usize| {
            format!(
                "\"\"\"{},{}\"\"\"",
                piece(a, a + 10_000),
                piece(a + 10_000, a + 20_000)
            )
        };
        let want = ["\"OUTPUT\"".to_owned(), row(0), row(20_000), row(40_000)];
        assert_eq!(output_rows(&m.world_file()), want);
    });
}
