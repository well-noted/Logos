//! `corpus/landscape/` holds what the crate writes: the grid files GRASS was run on and the
//! list of runs. If a test grid changes, the files and the recorded GRASS outputs have to be
//! made again (`examples/make_grids.rs`, then `tools/landscape/grass_refs.py`).

mod common;

use common::{corpus, terrain_text};
use logos_landscape::{ascii, corpus as written, synthetic};

#[test]
fn the_grid_files_are_the_crates_test_grids() {
    let terrain = terrain_text();
    let files = written::files(&terrain, &common::evol_text());
    assert_eq!(files.len(), 30);
    for (name, text) in &files {
        let path = corpus().join("grids").join(name);
        let on_disk = std::fs::read_to_string(&path)
            .unwrap_or_else(|_| panic!("{} is missing: run the make_grids example", path.display()))
            .replace("\r\n", "\n");
        assert!(
            &on_disk == text,
            "corpus/landscape/grids/{name} is not what the crate writes: run the make_grids example and record GRASS again"
        );
    }
    // Nothing else is in the folder but the terrain itself.
    let mut on_disk: Vec<String> = std::fs::read_dir(corpus().join("grids"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    on_disk.sort();
    let mut expected: Vec<String> = files.into_iter().map(|(name, _)| name).collect();
    expected.push("terrain100.asc".into());
    expected.push("evol30.asc".into());
    expected.sort();
    assert_eq!(on_disk, expected);
}

#[test]
fn the_list_of_grass_runs_is_the_crates() {
    let terrain = terrain_text();
    let on_disk = std::fs::read_to_string(corpus().join("jobs.json"))
        .expect("corpus/landscape/jobs.json is in the repository")
        .replace("\r\n", "\n");
    assert!(
        on_disk == written::jobs_json(&written::jobs(&terrain)),
        "corpus/landscape/jobs.json is not what the crate writes: run the make_grids example"
    );
}

#[test]
fn a_written_grid_reads_back_to_the_same_bits() {
    for case in synthetic::cases() {
        let back = ascii::read(&ascii::write(&case.grid, &case.elevation)).unwrap();
        assert_eq!(
            (back.cols, back.rows),
            (case.grid.width(), case.grid.height())
        );
        assert_eq!(back.cell_size, case.grid.cell_size());
        for (a, b) in back.values.iter().zip(&case.elevation) {
            if case.grid.is_missing(*b) {
                assert_eq!(*a, -9999.0);
            } else {
                assert_eq!(a.to_bits(), b.to_bits());
            }
        }
    }
    // The terrain is 100 by 100 cells of 10 m, and has no gaps.
    let terrain = written::terrain(&terrain_text());
    assert_eq!(
        (
            terrain.grid.width(),
            terrain.grid.height(),
            terrain.grid.cell_size()
        ),
        (100, 100, 10.0)
    );
    assert!(terrain.elevation.iter().all(|&z| z > 90.0 && z < 180.0));
}

#[test]
fn padding_a_wrapped_world_copies_the_far_side() {
    let case = synthetic::case("waves-torus");
    let (values, cols, rows) = synthetic::padded(&case.grid, &case.elevation);
    assert_eq!((cols, rows), (26, 20));
    let at = |row: usize, col: usize| values[row * cols + col];
    let z = |row: usize, col: usize| case.elevation[case.grid.index(row, col)];
    assert_eq!(at(1, 1), z(0, 0));
    assert_eq!(at(0, 0), z(17, 23));
    assert_eq!(at(19, 25), z(0, 0));
    assert_eq!(at(5, 0), z(4, 23));
    let tube = synthetic::case("waves-wrap-x");
    let (values, cols, rows) = synthetic::padded(&tube.grid, &tube.elevation);
    assert_eq!((cols, rows), (26, 18));
    assert_eq!(values[0], tube.elevation[23]);
    assert_eq!(values[25], tube.elevation[0]);
}
