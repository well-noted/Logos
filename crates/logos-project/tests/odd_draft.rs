//! "ODD from the model" on library models and the irrigation game: facts checked by hand
//! against their code, and every draft checked against its code mechanically.

mod odd_support;

use odd_support::{drafted, matches_its_code, of, says_nothing_the_old_drafter_got_wrong};

const IRRIGATION: &str = "examples/irrigation-game/irrigation-game.nlogox";
const FIRE: &str = "corpus/conformance-models/Sample Models/Earth Science/Fire.nlogox";
const WOLF_SHEEP: &str =
    "corpus/conformance-models/Sample Models/Biology/Wolf Sheep Predation.nlogox";
const NETWORK: &str =
    "corpus/conformance-models/Sample Models/Networks/Preferential Attachment.nlogox";

#[test]
fn every_draft_matches_its_model_code() {
    for rel in [IRRIGATION, FIRE, WOLF_SHEEP, NETWORK] {
        matches_its_code(rel);
        says_nothing_the_old_drafter_got_wrong(rel);
    }
}

#[test]
fn slider_units_and_ranges_are_kept() {
    let (_, _, w) = drafted(WOLF_SHEEP);
    assert!(of(&w, "entities").contains("- `sheep-reproduce`: a slider from 1.0 to 20.0 in steps of 1.0, saved at 4 (its units, as the slider shows them: \"%\")"));
}

#[test]
fn comments_are_quoted_as_the_authors() {
    let (_, _, d) = drafted(WOLF_SHEEP);
    let s = of(&d, "submodels");
    assert!(
        s.contains("- `move`: the comment on its `to` line says \"turtle procedure\""),
        "{s}"
    );
    assert!(
        s.contains("- `go`: the comment at the start of its body says \"stop the model if there are no wolves and no sheep\""),
        "{s}"
    );
}

#[test]
fn a_library_network_model_is_drafted_truly() {
    let (_, _, d) = drafted(NETWORK);
    let e = of(&d, "entities");
    assert!(
        e.contains("- **Turtles** (made with `create-turtles`), with no variables of their own"),
        "{e}"
    );
    assert!(
        e.contains("- **Links** (made with `create-link-with`), with no variables of their own"),
        "{e}"
    );
    assert!(e.contains("so one tick is one run of `go`"), "{e}");
    let p = of(&d, "process");
    assert!(p.contains("  - `layout`, if `layout?`"), "{p}");
}

#[test]
fn irrigation_schedule_goes_into_play_round() {
    let (_, _, d) = drafted(IRRIGATION);
    let p = of(&d, "process");
    for line in [
        "  - `play-round`",
        "    - `decide-investment`, by each of `farmers`, in a random order (`ask`)",
        "      - `decide-farmers`, if `ptype = \"paradigm\"`",
        "    - `water-step`",
        // One loop of `secs` seconds runs the gates and the drawing, in turn.
        "      - repeated `secs` times, the steps below, in order:",
        "        - `update-gate`, for each item of `sort-on [ pos ] farmers`, in the list's order (`foreach`), by `f` (`ask`)",
        "        - `draw-second`, if `show-view?`",
        "    - `after-water`",
        "    - `record-round`",
    ] {
        assert!(p.lines().any(|l| l.starts_with(line)), "{line}\n{p}");
    }
    // The bridge to a language model is a step, under its condition.
    assert!(p.contains("`llm-decide`"), "{p}");
}

#[test]
fn a_slider_the_code_overwrites_or_never_reads_is_flagged() {
    let (_, _, d) = drafted(IRRIGATION);
    let e = of(&d, "entities");
    let tau = e.lines().find(|l| l.starts_with("- `tau`:")).unwrap();
    assert!(
        tau.contains("The code also sets it (in `apply-calibration`)"),
        "{tau}"
    );
}

#[test]
fn fire_and_wolf_sheep_facts() {
    let (_, _, f) = drafted(FIRE);
    let e = of(&f, "entities");
    assert!(
        e.contains("- **fires** (a breed of turtles, declared in the model's code)"),
        "{e}"
    );
    assert!(e.contains("- `density`: a slider from 0.0 to 99.0"), "{e}");
    assert!(e.contains("251 × 251 patches"), "{e}");
    assert!(e.contains("not wrapping at any edge"), "{e}");
    assert!(of(&f, "input").contains("Logos found no primitive that reads a file"));
    let (_, _, w) = drafted(WOLF_SHEEP);
    let p = of(&w, "process");
    assert!(p.contains("  - `grow-grass`, if `model-version = \"sheep-wolves-grass\"`, by each of `patches`, in a random order (`ask`)"), "{p}");
    assert!(
        p.contains(
            "  - `stop`, if `not any? turtles`: `go` ends here, and the forever button stops"
        ),
        "{p}"
    );
    let o = of(&w, "design");
    assert!(
        o.contains("Experiment `Wolf Sheep Crossing` records"),
        "{o}"
    );
}
