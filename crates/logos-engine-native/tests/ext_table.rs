//! The `table` extension against NetLogo 7.0.4's answers (recorded 2026-12-03 through its
//! bridge; tables in `ext_recorded/`): `table:from-list` ignoring items past the second, any value
//! as a key for `from-list` and `counts` (by identity for agentsets, anonymous procedures,
//! tables and arrays) but only numbers, strings, true or false and lists of them for `put` and
//! the grouping reporters, `null` in JSON as `<null>`, JSON text that does not end where the
//! value does, a list as a key written to JSON as Java prints it, an array written as a list.
//!
//! Not matched: Gson's own words and positions for most malformed JSON (a `known` case lists
//! each), and a string in a type error is shown with its quotes by the engine's common text
//! (`eval.rs`).

mod common;

mod basic {
    include!("ext_recorded/table_basic.rs");
}
mod json {
    include!("ext_recorded/table_json.rs");
}
mod keys {
    include!("ext_recorded/table_keys.rs");
}

mod cycles {
    include!("ext_recorded/table_cycles.rs");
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

// `runresult` of text that is no reporter: the compiler's words.
suite!(table_basic, basic, &["self-contain"]);
suite!(
    table_json,
    json,
    &[
        // Gson's positions in its messages, and what it does with a number or a Unicode escape
        // it cannot read.
        "fj12",
        "fj15",
        "fj17",
        "fj18",
        "fj19",
        "fj20",
        "fj21",
        "fj23",
        "fj25",
        "fj27",
        "fj31",
        "fj42",
        "fj44",
        "fj46",
        "fj58",
        // `self` of the observer.
        "group-items-err",
    ]
);
suite!(table_keys, keys, &[]);

// A table or array that holds itself: shown, NetLogo overflows its stack (and `=` too, which
// here answers false).
suite!(table_cycles, cycles, &["self-eq", "self-write"]);
