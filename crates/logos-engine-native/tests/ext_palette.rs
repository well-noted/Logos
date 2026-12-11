//! `palette:scheme-colors` against NetLogo 7.0.4 (recorded 2026-12-03): the count of colors is
//! checked before the scheme's kind and name. (A count past the scheme's tables makes NetLogo
//! raise a Java NullPointerException; those cases are left out, they are uncaught there.)

mod common;

mod rec {
    include!("ext_recorded/palette_schemes.rs");
}

#[test]
fn scheme_colors() {
    common::ext_cases::run(
        rec::EXT,
        rec::EXTRA,
        rec::SETUP,
        rec::INPUT_FILES,
        rec::CASES,
        rec::FILES,
        &["sc5", "sc35", "sc65"],
        rec::PERCASE,
    );
}
