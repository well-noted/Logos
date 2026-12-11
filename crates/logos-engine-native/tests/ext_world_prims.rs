//! `set-topology` against NetLogo 7.0.4's answers (recorded
//! 2026-12-03): the edges wrap or not from then on, agents and ticks stay; (`set-plot-background-color` is not in the saved primitive table)
//! needs a current plot and says so in NetLogo's words.

mod common;

mod rec {
    include!("ext_recorded/topology_plot_bg.rs");
}

#[test]
fn topology_and_plot_background() {
    common::ext_cases::run(
        rec::EXT,
        rec::EXTRA,
        rec::SETUP,
        rec::INPUT_FILES,
        rec::CASES,
        rec::FILES,
        &[],
        rec::PERCASE,
    );
}
