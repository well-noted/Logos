//! What `corpus/landscape/` holds: the test grids as files, and the list of GRASS runs that make
//! the references (`jobs.json`). `examples/make_grids.rs` writes them from here, and
//! `tests/corpus.rs` checks the repository's files against the same functions.

use std::fmt::Write as _;

use crate::ascii;
use crate::grid::Grid;
use crate::hydro::{self, FlowDirections, Method};
use crate::synthetic::{self, Case, CostCase};
use crate::terrain;

/// One run of `tools/landscape/grass_refs.py`: a group of GRASS modules (`suite`) on one input
/// file of `corpus/landscape/grids/`, with the settings the suite takes, each as JSON text.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub case: String,
    pub suite: &'static str,
    pub input: String,
    pub settings: Vec<(&'static str, String)>,
}

/// The sun positions `r.relief` is run with, as (altitude, azimuth) in degrees.
pub const SUNS: [(f64, f64); 3] = [(30.0, 270.0), (45.0, 315.0), (60.0, 90.0)];

/// The main terrain (100 × 100 cells of 10 m) from the text of `grids/terrain100.asc`.
pub fn terrain(text: &str) -> Case {
    let file = ascii::read(text).expect("terrain100.asc is an ASCII grid");
    Case {
        name: "terrain100",
        grid: Grid::new(file.cols, file.rows, file.cell_size).expect("a valid grid"),
        elevation: file.values,
    }
}

/// Every test grid: the synthetic ones and the main terrain.
pub fn all_cases(terrain100: &str) -> Vec<Case> {
    let mut cases = synthetic::cases();
    cases.push(terrain(terrain100));
    cases
}

/// Every cost surface: the synthetic ones, and one from the main terrain, where crossing a
/// cell costs 1 per meter plus a tenth of its slope in degrees (the slope with edge estimates,
/// so every cell has a cost), counted from two cells.
pub fn all_cost_cases(terrain100: &str) -> Vec<CostCase> {
    let mut cases = synthetic::cost_cases();
    let terrain = terrain(terrain100);
    let mut grid = terrain.grid.clone();
    grid.edge_estimates = true;
    let mut cost = vec![0.0; grid.len()];
    terrain::slope(&grid, &terrain.elevation, &mut cost).expect("the slope runs");
    for value in &mut cost {
        *value = 1.0 + *value / 10.0;
    }
    cases.push(CostCase {
        name: "cost-terrain100",
        sources: vec![terrain.grid.index(50, 50), terrain.grid.index(10, 80)],
        grid: terrain.grid,
        cost,
    });
    cases
}

/// A viewshed to compare: the observer's row and column, the eye height, the target height and
/// the radius in meters (-1 for no limit).
pub type View = (usize, usize, f64, f64, f64);

/// The viewsheds `r.viewshed` is run for, by case.
pub fn views(case: &str) -> Vec<View> {
    match case {
        "valley" => vec![(3, 12, 1.75, 0.0, -1.0)],
        "hill" => vec![(9, 3, 1.75, 0.0, -1.0), (9, 11, 1.75, 0.0, 60.0)],
        "rough" => vec![(8, 12, 1.75, 0.0, -1.0), (2, 2, 10.0, 2.0, -1.0)],
        "holes" => vec![(9, 5, 1.75, 0.0, -1.0)],
        "terrain100" => vec![(50, 50, 1.75, 0.0, -1.0), (20, 70, 1.75, 1.0, 300.0)],
        _ => Vec::new(),
    }
}

/// The erosion case: the 30 × 30 terrain of the MedLand-GRASS example's recording
/// (its `tests/fixture/terrain.txt`, here `grids/evol30.asc`), with what the
/// recording's first year was run on.
#[derive(Clone, Debug)]
pub struct ErosionCase {
    pub grid: Grid,
    pub elevation: Vec<f64>,
    /// The cover factor of year `n` of the recording: every third cell, shifted each year, is
    /// farmed (0.1); the rest is woodland (0.005).
    pub cover: fn(usize) -> Vec<f64>,
    /// 1.5 m of soil everywhere.
    pub bedrock: Vec<f64>,
    /// No soil on a quarter of the cells, a centimeter on another quarter, 1.5 m on the rest.
    pub thin_bedrock: Vec<f64>,
}

/// The cover factor of year `year` (from 1) of the MedLand-GRASS example's recording.
pub fn cover_of_year(year: usize) -> Vec<f64> {
    (0..900)
        .map(|k| {
            if (k + year).is_multiple_of(3) {
                0.1
            } else {
                0.005
            }
        })
        .collect()
}

/// The erosion case, from the text of `grids/evol30.asc`.
pub fn erosion_case(evol30: &str) -> ErosionCase {
    let file = ascii::read(evol30).expect("evol30.asc is an ASCII grid");
    let grid = Grid::new(file.cols, file.rows, file.cell_size).expect("a valid grid");
    let bedrock = file.values.iter().map(|z| z - 1.5).collect();
    let thin_bedrock = file
        .values
        .iter()
        .enumerate()
        .map(|(i, z)| match (grid.row(i) + grid.col(i)) % 4 {
            0 => *z,
            1 => z - 0.01,
            _ => z - 1.5,
        })
        .collect();
    ErosionCase {
        grid,
        elevation: file.values,
        cover: cover_of_year,
        bedrock,
        thin_bedrock,
    }
}

/// The runs of `r.landscape.evol` that are recorded, as (name, its `transp_eq`, the bedrock
/// file).
pub const EROSION_RUNS: [(&str, &str, &str); 4] = [
    ("stream", "StreamPower", "evol30.bedrock.asc"),
    ("shear", "ShearStress", "evol30.bedrock.asc"),
    ("usped", "USPED", "evol30.bedrock.asc"),
    ("thin", "StreamPower", "evol30.thin.asc"),
];

/// The runs of the LandDyn script that are recorded, as (name, its three cutoffs, the bedrock
/// file): the MedLand reconstruction's main case, a case whose cutoffs put cells in all four
/// zones on this terrain, and that case on thin soil. The cover is the erosion case's, which
/// the script turns into flow shares of 9% (woodland) and 97% (farmed).
pub const LANDDYN_RUNS: [(&str, [f64; 3], &str); 3] = [
    ("main", [0.09, 0.65, 2.2], "evol30.bedrock.asc"),
    ("wide", [0.65, 2.25, 7.0], "evol30.bedrock.asc"),
    ("thin", [0.65, 2.25, 7.0], "evol30.thin.asc"),
];

/// The flow share the LandDyn script gives a cover factor, in percent: 9 for woodland (0.005)
/// and 97 for farmed land (0.1), as its rainfall excess map showed.
pub fn landdyn_flow_share(cover: &[f64]) -> Vec<f64> {
    cover
        .iter()
        .map(|&c| if c > 0.05 { 97.0 } else { 9.0 })
        .collect()
}

/// The overland flow run `r.sim.water` is compared on, by case: the rain in mm per hour,
/// Manning's coefficient and the minutes of rain.
pub fn water_run(case: &str) -> Option<(f64, f64, f64)> {
    match case {
        "valley" => Some((50.0, 0.1, 20.0)),
        "terrain100" => Some((50.0, 0.1, 30.0)),
        _ => None,
    }
}

/// Where walking times are counted from, by case, as (row, column).
pub fn walk_sources(case: &str) -> Vec<(usize, usize)> {
    match case {
        "hill" => vec![(9, 3)],
        "terrain100" => vec![(50, 50)],
        _ => Vec::new(),
    }
}

/// This crate's filled surface of a case.
pub fn filled(case: &Case) -> Vec<f64> {
    let mut out = vec![0.0; case.grid.len()];
    hydro::fill_depressions(&case.grid, &case.elevation, &mut out).expect("the case has outlets");
    out
}

/// This crate's filled surface of a case with every elevation rounded to a millimeter: what
/// `r.watershed` is run on. It works in whole millimeters itself (its accumulation on a surface
/// whose elevations are multiples of 0.5 m matched this crate's to rounding, and on others only
/// after this rounding), so the comparison is made on a surface both see the same way. Rounding
/// keeps a filled surface filled: it never turns "not higher" into "higher".
pub fn millimeters(case: &Case) -> Vec<f64> {
    filled(case)
        .into_iter()
        .map(|z| {
            if case.grid.is_missing(z) {
                z
            } else {
                (z * 1000.0).round() / 1000.0
            }
        })
        .collect()
}

/// The files of `corpus/landscape/grids/` that are written from code, as (name, text).
pub fn files(terrain100: &str, evol30: &str) -> Vec<(String, String)> {
    let mut files = Vec::new();
    let erosion = erosion_case(evol30);
    for (name, values) in [
        ("evol30.bedrock.asc", &erosion.bedrock),
        ("evol30.thin.asc", &erosion.thin_bedrock),
        ("evol30.cover.asc", &(erosion.cover)(1)),
    ] {
        files.push((name.to_string(), ascii::write(&erosion.grid, values)));
    }
    for case in all_cases(terrain100) {
        let wraps = case.grid.wrap_x || case.grid.wrap_y;
        if case.name != "terrain100" {
            files.push((
                format!("{}.asc", case.name),
                ascii::write(&case.grid, &case.elevation),
            ));
        }
        if wraps {
            let (values, cols, rows) = synthetic::padded(&case.grid, &case.elevation);
            files.push((
                format!("{}.padded.asc", case.name),
                ascii::write_rows(cols, rows, case.grid.cell_size(), case.grid.nodata, &values),
            ));
        } else {
            files.push((
                format!("{}.mm.asc", case.name),
                ascii::write(&case.grid, &millimeters(&case)),
            ));
        }
    }
    for case in all_cost_cases(terrain100) {
        files.push((
            format!("{}.asc", case.name),
            ascii::write(&case.grid, &case.cost),
        ));
    }
    files
}

/// Two cells to compare catchments at, on the surface of [`millimeters`]: the cell with the
/// largest D8 accumulation that is not an outlet, and the outlet with the largest. As (row,
/// column).
pub fn catchment_probes(case: &Case) -> Vec<(usize, usize)> {
    let surface = millimeters(case);
    let mut accumulation = vec![0.0; case.grid.len()];
    hydro::flow_accumulation(&case.grid, &surface, Method::D8, &mut accumulation)
        .expect("accumulation runs");
    let flow = FlowDirections::new(&case.grid, &surface).expect("directions run");
    let largest = |outlet: bool| {
        (0..case.grid.len())
            .filter(|&i| !case.grid.is_missing(surface[i]))
            .filter(|&i| flow.direction(i).is_none() == outlet)
            .max_by(|&a, &b| accumulation[a].total_cmp(&accumulation[b]).then(b.cmp(&a)))
    };
    [largest(false), largest(true)]
        .into_iter()
        .flatten()
        .map(|i| (case.grid.row(i), case.grid.col(i)))
        .collect()
}

/// The GRASS runs, in a fixed order.
pub fn jobs(terrain100: &str) -> Vec<Job> {
    let suites: &[(&str, &[&str])] = &[
        ("plane", &["slope", "edges", "relief"]),
        ("cone", &["slope"]),
        ("valley", &["slope", "flow"]),
        ("hill", &["slope", "partials", "relief", "flow"]),
        ("pit", &["fill", "flow"]),
        ("flat", &["flow"]),
        ("rough", &["slope", "partials", "relief", "fill", "flow"]),
        ("holes", &["slope", "edges", "fill", "flow"]),
        ("waves", &["slope"]),
        ("waves-wrap-x", &["slope"]),
        ("waves-torus", &["slope"]),
        ("terrain100", &["slope", "relief", "fill", "flow"]),
    ];
    let cases = all_cases(terrain100);
    let mut jobs = Vec::new();
    for (name, list) in suites {
        let case = cases
            .iter()
            .find(|case| case.name == *name)
            .expect("the case exists");
        let wraps = case.grid.wrap_x || case.grid.wrap_y;
        for &suite in *list {
            let mut settings = Vec::new();
            let input = match suite {
                "flow" => {
                    let probes: Vec<String> = catchment_probes(case)
                        .iter()
                        .map(|(row, col)| format!("[{row}, {col}]"))
                        .collect();
                    settings.push(("raw", format!("\"{name}.asc\"")));
                    settings.push(("outlets", format!("[{}]", probes.join(", "))));
                    format!("{name}.mm.asc")
                }
                "relief" => {
                    let suns: Vec<String> = SUNS
                        .iter()
                        .map(|(altitude, azimuth)| format!("[{altitude}, {azimuth}]"))
                        .collect();
                    settings.push(("suns", format!("[{}]", suns.join(", "))));
                    format!("{name}.asc")
                }
                _ if wraps => format!("{name}.padded.asc"),
                _ => format!("{name}.asc"),
            };
            jobs.push(Job {
                case: (*name).to_string(),
                suite,
                input,
                settings,
            });
        }
    }
    for (name, equation, bedrock) in EROSION_RUNS {
        jobs.push(Job {
            case: "evol30".to_string(),
            suite: "evol",
            input: "evol30.asc".to_string(),
            settings: vec![
                ("name", format!("\"{name}\"")),
                ("equation", format!("\"{equation}\"")),
                ("bedrock", format!("\"{bedrock}\"")),
                ("cover", "\"evol30.cover.asc\"".to_string()),
            ],
        });
    }
    for (name, cutoffs, bedrock) in LANDDYN_RUNS {
        jobs.push(Job {
            case: "evol30".to_string(),
            suite: "landdyn",
            input: "evol30.asc".to_string(),
            settings: vec![
                ("name", format!("\"{name}\"")),
                (
                    "cutoffs",
                    format!("[{}, {}, {}]", cutoffs[0], cutoffs[1], cutoffs[2]),
                ),
                ("bedrock", format!("\"{bedrock}\"")),
                ("cover", "\"evol30.cover.asc\"".to_string()),
            ],
        });
    }
    let cells = |grid: &crate::Grid, list: &[usize]| -> String {
        let pairs: Vec<String> = list
            .iter()
            .map(|&i| format!("[{}, {}]", grid.row(i), grid.col(i)))
            .collect();
        format!("[{}]", pairs.join(", "))
    };
    for case in all_cost_cases(terrain100) {
        jobs.push(Job {
            case: case.name.to_string(),
            suite: "cost",
            input: format!("{}.asc", case.name),
            settings: vec![("sources", cells(&case.grid, &case.sources))],
        });
    }
    for case in &cases {
        let sources: Vec<usize> = walk_sources(case.name)
            .iter()
            .map(|&(row, col)| case.grid.index(row, col))
            .collect();
        if !sources.is_empty() {
            jobs.push(Job {
                case: case.name.to_string(),
                suite: "walk",
                input: format!("{}.asc", case.name),
                settings: vec![("sources", cells(&case.grid, &sources))],
            });
        }
        if let Some((rain, manning, minutes)) = water_run(case.name) {
            jobs.push(Job {
                case: case.name.to_string(),
                suite: "water",
                input: format!("{}.asc", case.name),
                settings: vec![
                    ("rain", rain.to_string()),
                    ("manning", manning.to_string()),
                    ("minutes", minutes.to_string()),
                ],
            });
        }
        let views: Vec<String> = views(case.name)
            .iter()
            .map(|(row, col, eye, target, radius)| {
                format!("[{row}, {col}, {eye}, {target}, {radius}]")
            })
            .collect();
        if !views.is_empty() {
            jobs.push(Job {
                case: case.name.to_string(),
                suite: "view",
                input: format!("{}.asc", case.name),
                settings: vec![("views", format!("[{}]", views.join(", ")))],
            });
        }
    }
    jobs
}

/// The text of `jobs.json`.
pub fn jobs_json(jobs: &[Job]) -> String {
    let mut text = String::from("{\n  \"jobs\": [\n");
    for (n, job) in jobs.iter().enumerate() {
        let _ = write!(
            text,
            "    {{\"case\": \"{}\", \"suite\": \"{}\", \"input\": \"{}\"",
            job.case, job.suite, job.input
        );
        for (key, value) in &job.settings {
            let _ = write!(text, ", \"{key}\": {value}");
        }
        text.push_str(if n + 1 < jobs.len() { "},\n" } else { "}\n" });
    }
    text.push_str("  ]\n}\n");
    text
}
