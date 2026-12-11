//! Writes the test grids and the list of GRASS runs to make references from them.
//!
//! ```text
//! cargo run -p logos-landscape --example make_grids -- corpus/landscape
//! ```
//!
//! Into `<folder>/grids/`: each synthetic grid of `logos_landscape::synthetic` as an ESRI ASCII
//! grid (`<name>.asc`), its filled surface rounded to millimeters (`<name>.mm.asc`, this crate's
//! own `fill_depressions`, which GRASS's `r.watershed` is then run on), and for a world that wraps
//! the grid with a ring of wrapped cells around it (`<name>.padded.asc`). The 100 x 100 terrain,
//! `grids/terrain100.asc`, is a file of its own (a copy of
//! `examples/medland-grass/data/dem_100.asc`); only its filled surface is written here. So is
//! `grids/evol30.asc`, the 30 × 30 terrain of the landscape-change recording, which the erosion runs
//! start from; its bedrock and cover grids are written here.
//!
//! Into `<folder>/jobs.json`: what `tools/landscape/grass_refs.py` runs on which file.
//!
//! `tests/corpus.rs` checks the files in the repository are what this writes.

use std::fs;
use std::path::Path;

use logos_landscape::corpus;

fn main() {
    let folder = std::env::args()
        .nth(1)
        .expect("give the folder to write, for example corpus/landscape");
    let folder = Path::new(&folder);
    let grids = folder.join("grids");
    fs::create_dir_all(&grids).expect("the grids folder can be made");
    let terrain = fs::read_to_string(grids.join("terrain100.asc")).expect(
        "grids/terrain100.asc is there (a copy of examples/medland-grass/data/dem_100.asc)",
    );
    let evol = fs::read_to_string(grids.join("evol30.asc")).expect(
        "grids/evol30.asc is there (examples/medland-grass/tests/fixture/terrain.txt as a grid)",
    );
    let files = corpus::files(&terrain, &evol);
    for (name, text) in &files {
        fs::write(grids.join(name), text).expect("a grid file can be written");
    }
    let jobs = corpus::jobs(&terrain);
    fs::write(folder.join("jobs.json"), corpus::jobs_json(&jobs))
        .expect("jobs.json can be written");
    println!(
        "wrote {} grids and {} GRASS jobs to {}",
        files.len(),
        jobs.len(),
        folder.display()
    );
}
