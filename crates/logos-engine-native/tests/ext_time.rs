//! The `time` extension against NetLogo 7.0.4's answers (recorded 2026-12-03 through its bridge;
//! tables in `ext_recorded/`): patterns with optional sections, the pad letter, a blank pattern
//! (the default one), a year past 9999 with its sign, and how `time:create` and
//! `time:create-with-format` read what they are given (every space a `T` first, names with the
//! case Java wants, a day of the year, numbers run together, an offset, the year of a `u`).
//!
//! Not matched: what NetLogo does with an uncaught Java exception (a pattern that Java refuses
//! stops the run in NetLogo; here it is an error `carefully` catches), times the clock gives,
//! and the hash NetLogo prints in "Invalid Time String".

mod common;

mod forms {
    include!("ext_recorded/time_forms.rs");
}
mod stateless {
    include!("ext_recorded/time_stateless.rs");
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

// The clock; NetLogo's hash in "Invalid Time String"; `X`, `x` and the pad letter read; a year
// of five digits and a negative one; a pattern with an optional time that is missing; years past
// what the calendar here holds.
suite!(
    time_forms,
    forms,
    &[
        "c4",
        "s4",
        "c24",
        "s24",
        "c26",
        "s26",
        "c27",
        "s27",
        "c33",
        "s33",
        "c35",
        "s35",
        "c36",
        "s36",
        "c48",
        "s48",
        "c62",
        "s62",
        "c85",
        "s85",
        "c86",
        "s86",
        "c87",
        "s87",
        "c88",
        "s88",
        "w17",
        "w18",
        "w45",
        "w66",
        "w67",
        "w77",
        "w78",
        "w79",
        "tm898-919",
        "tm916-955",
        "tm916-956"
    ]
);
suite!(
    time_stateless,
    stateless,
    &[
        "tm1086-1152",
        "tm1093-1159",
        "tm1100-1166",
        "tm1107-1173",
        "tm1114-1180",
        "tm1121-1187",
        "tm1128-1194",
        "tm1135-1201",
        "tm1205-1271",
        "tm1212-1278",
        "tm1261-1327",
        "tm1270-1346",
        "tm898-919",
        "tm916-955",
        "tm916-956"
    ]
);
