//! The `matrix` and `array` extensions against NetLogo 7.0.4's answers (recorded 2026-12-03;
//! tables in `ext_recorded/`): `matrix:cond` (JAMA's singular values), `times-scalar` with the
//! number first, `from-row-list`'s texts, an array index as a Java int, "not an array".
//!
//! Not matched (named in each `known`): compile-time type errors for literal arguments, Java
//! exceptions NetLogo does not catch, and `remove-duplicates` and the comparison operators'
//! words, which are the list primitives' (`eval.rs`, `lists.rs`).

mod common;

mod matrix {
    include!("ext_recorded/matrix_all.rs");
}
mod cond {
    include!("ext_recorded/matrix_cond.rs");
}
mod array {
    include!("ext_recorded/array_misc.rs");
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

suite!(
    matrix_cases,
    matrix,
    &[
        "mx003", "mx004", "mx009", "mx016", "mx019", "mx043", "mx065", "mx071", "mx076", "mx088",
        "mx089", "mx090", "mx102", "mx104", "mx105", "mx110", "mx112", "mx113", "mx123", "mx124",
        "mx126"
    ]
);
suite!(
    array_cases,
    array,
    &["rd", "mat-rd", "arr-lt", "arr-lt2", "item-neg-frac"]
);

suite!(cond_and_rank, cond, &[]);
