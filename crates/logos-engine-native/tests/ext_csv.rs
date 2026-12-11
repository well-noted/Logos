//! The `csv` extension against NetLogo 7.0.4's answers (recorded 2026-12-03 through its bridge;
//! tables in `ext_recorded/`): quoting of written fields (Apache Commons CSV's minimal quoting),
//! reading (its lexer: empty lines skipped, quotes only at a field's start, its error texts with
//! their line numbers), which text is a number, the delimiter's exceptions, the files written
//! (a line separator after every row, as the platform's Java has it), and how a file is read.
//!
//! Not matched (each needs the compiler, not the extension): a zero-input call
//! (`runresult "csv:to-row"`) and an extra input (`(csv:to-row [1] "," 3)`) are compile errors
//! in NetLogo with their own words, and a string in a type error is shown with its quotes by the
//! engine's common text (`eval.rs`).

mod common;

mod rows {
    include!("ext_recorded/csv_rows.rs");
}
mod numbers {
    include!("ext_recorded/csv_numbers.rs");
}
mod numbers2 {
    include!("ext_recorded/csv_numbers2.rs");
}
mod quoting {
    include!("ext_recorded/csv_quoting.rs");
}
mod files {
    include!("ext_recorded/csv_files.rs");
}

macro_rules! suite {
    ($name:ident, $m:ident, $known:expr) => {
        #[test]
        fn $name() {
            common::ext_cases::run(
                $m::EXT,
                $m::EXTRA,
                $m::SETUP,
                $m::INPUT_FILES,
                $m::CASES,
                $m::FILES,
                $known,
                $m::PERCASE,
            );
        }
    };
}

suite!(csv_rows, rows, &["zero-torow"]);
suite!(csv_numbers, numbers, &[]);
suite!(csv_quoting, quoting, &[]);
suite!(csv_numbers_whole, numbers2, &[]);
suite!(
    csv_files,
    files,
    &[
        "t-torow-str",
        "t-tofile-str",
        "toarg-0",
        "toarg-0b",
        "toarg-0c",
        "toarg-0d",
        "toarg-0e",
        "toarg-3",
        "toarg-3b",
        "toarg-3c"
    ]
);
