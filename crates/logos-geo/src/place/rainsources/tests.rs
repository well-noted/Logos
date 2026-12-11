//! Tests for the rain-source registry: licenses and citations, coverage, years, ordering, the
//! default source, download estimates and what a source's grid makes of a small place.

use super::*;

const NOW: i32 = 2026;

fn around(lat: f64, lon: f64) -> Envelope {
    Envelope::new(lon - 0.1, lon + 0.1, lat - 0.1, lat + 0.1)
}

fn find<'a>(r: &'a Report, id: &str) -> &'a Assessment {
    r.sources.iter().find(|a| a.info.id == id).unwrap()
}

#[test]
fn every_source_has_a_unique_id_and_says_what_it_does_not_know() {
    let mut ids: Vec<&str> = ALL.iter().map(|s| s.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), ALL.len());
    for s in ALL {
        assert!(!s.license.is_empty() && !s.name.is_empty(), "{}", s.id);
        assert!(
            !s.citation.is_empty(),
            "{}: say 'no citation recorded'",
            s.id
        );
        assert!(s.first_year <= s.last_year.unwrap_or(NOW), "{}", s.id);
        // A license marked to verify says so in words.
        if s.license_to_verify {
            assert!(
                s.license.to_lowercase().contains("verify") || s.license.contains("disagree"),
                "{}",
                s.id
            );
        }
        // Nothing is built that needs an account, except what Settings, Open data serves with
        // the user's own key (ERA5: `logos-app` `opendata.rs`).
        assert!(
            !(s.built && s.access != Access::Open) || s.id == "era5",
            "{}",
            s.id
        );
    }
    // Nothing is cited that was not recorded.
    assert_eq!(EOBS.citation, NO_CITATION);
    assert_eq!(PRISM.citation, NO_CITATION);
}

#[test]
fn paris_has_europe_and_the_global_sources() {
    let r = for_place(around(48.9, 2.35), (1991, 2020), NOW);
    for id in ["chirps3", "chirps2", "gpcc"] {
        let a = find(&r, id);
        assert_eq!(
            (a.fit.clone(), a.access_state),
            (Fit::Whole, AccessState::Ready),
            "{id}"
        );
        assert!(a.usable_now);
    }
    let e = find(&r, "eobs");
    assert_eq!(e.fit, Fit::Whole);
    assert_eq!(e.access_state, AccessState::NotBuilt);
    assert!(!e.usable_now);
    assert_eq!(find(&r, "prism").fit, Fit::OutsidePlace);
    assert_eq!(find(&r, "daymet").fit, Fit::OutsidePlace);
    assert_eq!(r.default_source, Some("chirps3"));
    assert!(r.message.is_none());
    // The usable ones come first, those outside last.
    assert!(r.sources[0].usable_now);
    assert_eq!(r.sources.last().unwrap().fit, Fit::OutsidePlace);
}

#[test]
fn phoenix_has_the_us_sources_not_europe() {
    let r = for_place(around(33.45, -112.07), (1991, 2020), NOW);
    assert_eq!(find(&r, "chirps3").fit, Fit::Whole);
    assert_eq!(find(&r, "prism").fit, Fit::Whole);
    assert_eq!(find(&r, "prism").access_state, AccessState::NotBuilt);
    assert_eq!(find(&r, "daymet").fit, Fit::Whole);
    assert_eq!(find(&r, "gridmet").fit, Fit::Whole);
    assert_eq!(find(&r, "eobs").fit, Fit::OutsidePlace);
}

#[test]
fn morton_county_kansas_is_covered_by_the_us_grids_and_chirps() {
    let r = for_place(
        Envelope::new(-102.05, -101.54, 37.0, 37.45),
        (1930, 1940),
        NOW,
    );
    // The Dust Bowl years: CHIRPS starts in 1981; GPCC and the US grids' own starts decide.
    assert_eq!(find(&r, "chirps3").fit, Fit::OutsideEra);
    assert_eq!(find(&r, "gpcc").fit, Fit::Whole);
    assert_eq!(find(&r, "prism").fit, Fit::Whole);
    assert_eq!(find(&r, "daymet").fit, Fit::OutsideEra);
    assert_eq!(r.default_source, Some("gpcc"));
}

#[test]
fn a_place_at_60_north_is_outside_chirps_but_not_gpcc() {
    // The area reaches 60.1 N: past CHIRPS v3's 60 N, and past v2's 50 N.
    let r = for_place(around(60.0, 10.7), (1991, 2020), NOW);
    assert_eq!(find(&r, "chirps3").fit, Fit::OutsidePlace);
    assert_eq!(find(&r, "chirps2").fit, Fit::OutsidePlace);
    assert!(find(&r, "chirps3").message.contains("60 N to 60 S"));
    assert_eq!(find(&r, "gpcc").fit, Fit::Whole);
    assert_eq!(r.default_source, Some("gpcc"));
    // A place that stays inside v3's edge is covered by v3.
    let inside = for_place(Envelope::new(10.0, 10.2, 59.5, 59.9), (1991, 2020), NOW);
    assert_eq!(find(&inside, "chirps3").fit, Fit::Whole);
}

#[test]
fn a_1500_bce_era_has_no_source_logos_can_fetch() {
    let r = for_place(around(33.45, -112.07), (-1500, -1400), NOW);
    assert_eq!(r.default_source, None);
    assert!(r.sources.iter().all(|a| !a.usable_now));
    for id in ["chirps3", "chirps2", "gpcc", "eobs", "prism"] {
        assert_ne!(find(&r, id).fit, Fit::Whole, "{id}");
    }
    let c = find(&r, "chelsa-trace21k");
    assert_eq!(c.fit, Fit::Whole);
    assert_eq!(c.access_state, AccessState::NotBuilt);
    assert!(c.message.contains("1500 BCE to 1400 BCE"));
    assert!(c.message.contains("one value per hundred years"));
    let m = r.message.unwrap();
    assert!(m.contains("1500 BCE to 1400 BCE"), "{m}");
    assert!(m.contains("made-up numbers"), "{m}");
    assert!(m.contains("CHELSA-TraCE21k (coming soon)"), "{m}");
}

#[test]
fn an_1850_to_1900_era_is_covered_in_part_by_gpcc() {
    let r = for_place(around(48.9, 2.35), (1850, 1900), NOW);
    let g = find(&r, "gpcc");
    assert_eq!(
        g.fit,
        Fit::Part {
            from: 1891,
            to: 1900
        }
    );
    assert!(g.usable_now);
    assert!(
        g.message.contains("1891 to 1900 of the 1850 to 1900"),
        "{}",
        g.message
    );
    assert!(g.message.contains("not 1850 to 1890"), "{}", g.message);
    assert_eq!(find(&r, "chirps3").fit, Fit::OutsideEra);
    assert_eq!(find(&r, "20cr").fit, Fit::Whole);
    assert_eq!(find(&r, "ghcn-daily").fit, Fit::Whole);
    assert_eq!(find(&r, "eobs").fit, Fit::OutsideEra);
    // The part-covering source is the default, and the message says what is left out.
    assert_eq!(r.default_source, Some("gpcc"));
    let m = r.message.unwrap();
    assert!(m.contains("covers part of it"), "{m}");
    assert!(m.contains("20th Century Reanalysis"), "{m}");
}

#[test]
fn the_default_span_follows_the_era() {
    assert_eq!(default_span(&[]), (2016, 2020));
    assert_eq!(default_span(&[(1150, 1450)]), (1150, 1450));
    assert_eq!(default_span(&[(-1500, -1400)]), (-1500, -1400));
    // An era set: from its earliest start to its latest end.
    assert_eq!(default_span(&[(1930, 1940), (1850, 1900)]), (1850, 1940));
}

#[test]
fn sizes_are_estimates_by_the_years_it_covers() {
    let r = for_place(around(48.9, 2.35), (1991, 2020), NOW);
    let c3 = find(&r, "chirps3").bytes.unwrap();
    // CHIRPS v3 is worked out per file from the box's rows, the way the download does it.
    let e = crate::place::chirps::estimate(
        crate::place::chirps::Version::V3,
        around(48.9, 2.35),
        (1991, 2020),
        &crate::place::chirps::Pace::default(),
    );
    assert_eq!(c3, (e.bytes_low, e.bytes_high));
    // GPCC is whole 5-year files: 30 years is 6 files, or 7 across an edge.
    let g = find(&r, "gpcc").bytes.unwrap();
    assert_eq!(g, (6 * 15_243_490, 7 * 15_243_490));
    // Unknown stays unknown rather than guessed.
    assert_eq!(find(&r, "era5").bytes, None);
}

#[test]
fn the_wire_form_has_the_fields_the_page_reads() {
    let r = for_place(around(48.9, 2.35), (1991, 2020), NOW);
    let v = serde_json::to_value(&r).unwrap();
    assert_eq!(v["defaultSource"], "chirps3");
    let first = &v["sources"][0];
    assert_eq!(first["fit"]["kind"], "whole");
    assert_eq!(first["accessState"], "ready");
    assert_eq!(first["accessWords"], "ready");
    assert_eq!(first["info"]["id"], "chirps3");
    assert_eq!(first["info"]["coverage"]["kind"], "lat");
    let part = for_place(around(48.9, 2.35), (1850, 1900), NOW);
    let g = serde_json::to_value(find(&part, "gpcc")).unwrap();
    assert_eq!(
        g["fit"],
        serde_json::json!({"kind": "part", "from": 1891, "to": 1900})
    );
}

fn paris() -> Envelope {
    around(48.9, 2.35)
}

#[test]
fn a_paris_sized_place_is_one_cell_of_gpcc_and_the_words_say_so() {
    let g = grid_info(1.0, paris());
    assert_eq!(g.cells, (1, 1));
    assert!(g.small);
    // 1 degree of longitude at 48.9 N is about 73 km; of latitude 111 km.
    assert_eq!(g.cell_km, (73.0, 111.0));
    assert!(
        g.words.starts_with("One value for the whole place"),
        "{}",
        g.words
    );
    assert!(
        g.words.contains("1 degree cell (about 73 by 111 km)"),
        "{}",
        g.words
    );
    // The suggestion keeps the center and is 3 by 2 degrees: about 6 cells.
    let b = g.suggested_box.unwrap();
    assert!((b.east - b.west - 3.0).abs() < 1e-9 && (b.north - b.south - 2.0).abs() < 1e-9);
    assert!(
        ((b.west + b.east) / 2.0 - 2.35).abs() < 1e-9
            && ((b.south + b.north) / 2.0 - 48.9).abs() < 1e-9
    );
    assert_eq!(g.min_useful_box_km, (218.9, 222.0));
    let again = grid_info(1.0, Envelope::new(b.west, b.east, b.south, b.north));
    assert_eq!(again.cells, (3, 2));
    assert!(!again.small && again.suggested_box.is_none());
    assert!(
        again.words.starts_with("About 3 x 2 cells"),
        "{}",
        again.words
    );
    assert!(again.words.contains("Nothing is interpolated"));
}

#[test]
fn at_half_a_degree_paris_is_still_one_cell_and_the_box_is_smaller() {
    let g = grid_info(0.5, paris());
    assert_eq!(g.cells, (1, 1));
    assert!(g.small);
    assert_eq!(g.cell_km, (36.5, 55.5));
    let b = g.suggested_box.unwrap();
    assert!((b.east - b.west - 1.5).abs() < 1e-9 && (b.north - b.south - 1.0).abs() < 1e-9);
    assert_eq!(g.min_useful_box_km, (109.5, 111.0));
}

#[test]
fn the_paris_basin_box_is_not_small_and_a_box_is_not_widened_below_its_own_size() {
    // About 3 x 2 degrees: the regional box.
    let basin = Envelope::new(0.85, 3.85, 47.9, 49.9);
    let g = grid_info(1.0, basin);
    assert_eq!(g.cells, (3, 2));
    assert!(!g.small);
    // A long thin box: wide enough in longitude, one cell tall. The suggestion keeps the width.
    let thin = Envelope::new(-2.0, 8.0, 48.8, 49.2);
    let t = grid_info(1.0, thin);
    assert!(t.small && t.cells == (10, 1));
    let b = t.suggested_box.unwrap();
    assert!((b.east - b.west - 10.0).abs() < 1e-9 && (b.north - b.south - 2.0).abs() < 1e-9);
}

#[test]
fn a_suggested_box_stays_on_the_map() {
    let edge = Envelope::new(179.9, 180.0, 89.9, 90.0);
    let b = grid_info(1.0, edge).suggested_box.unwrap();
    assert!(b.east <= 180.0 + 1e-9 && b.north <= 90.0 + 1e-9 && b.west >= -180.0);
}

#[test]
fn the_registry_carries_the_grid_for_each_gridded_source_in_reach() {
    let r = for_place(paris(), (1991, 2020), NOW);
    let gpcc = find(&r, "gpcc").grid.as_ref().unwrap();
    assert_eq!((gpcc.cells, gpcc.small), ((1, 1), true));
    // CHIRPS at 0.05 degrees: the same 0.2 degree place is 4 x 4 cells and not small.
    let chirps = find(&r, "chirps3").grid.as_ref().unwrap();
    assert_eq!((chirps.cells, chirps.small), ((4, 4), false));
    // Stations are points, and a source that does not cover the place says nothing about its grid.
    assert!(find(&r, "ghcn-daily").grid.is_none());
    assert!(find(&r, "prism").grid.is_none());
    let v = serde_json::to_value(find(&r, "gpcc")).unwrap();
    assert_eq!(v["grid"]["small"], true);
    assert_eq!(v["grid"]["cells"], serde_json::json!([1, 1]));
    assert!(v["grid"]["suggestedBox"]["west"].is_number());
}

#[test]
fn the_chirps3_size_is_the_one_the_download_works_out() {
    // A box the height of a small place: the estimate depends on its rows, so it is the download's own.
    let area = Envelope {
        min_x: -0.67,
        max_x: -0.41,
        min_y: 38.52,
        max_y: 38.78,
    };
    let r = for_place(area, (1991, 2020), NOW);
    let a = find(&r, "chirps3");
    let e = crate::place::chirps::estimate(
        crate::place::chirps::Version::V3,
        area,
        (1991, 2020),
        &crate::place::chirps::Pace::default(),
    );
    assert_eq!(a.bytes, Some((e.bytes_low, e.bytes_high)));
    // 360 files of 83 to 146 KB: about 30 to 53 MB, not the 10 to 13 MB of a flat per-year figure.
    let (low, high) = a.bytes.unwrap();
    assert!(low > 25_000_000 && high < 60_000_000, "{low} {high}");
}
