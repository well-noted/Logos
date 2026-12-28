//! The `landscape:` primitives on the native engine: each primitive
//! run from NetLogo code on the crate's own test grids, and its result held to the function of
//! `logos-landscape` it stands for, bit for bit. The engine's part is reading and writing patch
//! variables and the settings lists, so the same bits are what "matches" means here.
//!
//! Also here: the names the engine has against `landscape/primitives.toml` and the syntax
//! table, the errors of the settings lists, and the world a model's folder holds, with its era
//! sets (`logos-geo::place::open`).

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use logos_engine_native::prims::LandscapeOp;
use logos_engine_native::world::PatchVar;
use logos_engine_native::{Interface, Model, PatchId, Topology, Value};
use logos_landscape::erosion::{self, Erosion, Exponent, LandDyn};
use logos_landscape::hydro::{self, Method};
use logos_landscape::synthetic::{self, Case, HEIGHT, WIDTH};
use logos_landscape::walkers::{self, Uniform, Walkers};
use logos_landscape::water::{self, Field, Water};
use logos_landscape::wind::{self, BarrierLaw, Barriers, Edge, Outputs, Rose, Surface, Weather};
use logos_landscape::{Boundary, Grid, cost, terrain, view, wind_field};
use logos_syntax::Language;

const VARIABLES: &str = "elev out out2 a b c d depth store weight";

fn language() -> Arc<Language> {
    Arc::new(
        Language::from_table(&logos_syntax::builtin::with_extensions(common::table())).unwrap(),
    )
}

/// A model whose world is the grid: its size, wrapping, cell size and settings.
fn model_of(grid: &Grid) -> Model {
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let topology = Topology::new(
        (0, grid.width() as i32 - 1),
        (0, grid.height() as i32 - 1),
        grid.wrap_x,
        grid.wrap_y,
    )
    .unwrap();
    let code = format!("extensions [ landscape ]\npatches-own [ {VARIABLES} ]");
    let mut model = Model::new(language(), &[&code], &interface, topology, 0)
        .unwrap_or_else(|e| panic!("the code doesn't compile: {e}"));
    run(
        &mut model,
        &format!("landscape:set-cell-size {}", grid.cell_size()),
    );
    run(
        &mut model,
        &format!(
            "landscape:set-boundary \"{}\"",
            match grid.boundary {
                Boundary::Open => "open",
                Boundary::Closed => "closed",
            }
        ),
    );
    if !grid.outlets.is_empty() {
        let patches: Vec<String> = grid.outlets.iter().map(|&c| patch(grid, c)).collect();
        run(
            &mut model,
            &format!("landscape:set-outlets (patch-set {})", patches.join(" ")),
        );
    }
    model
}

/// A cell as NetLogo names its patch.
fn patch(grid: &Grid, cell: usize) -> String {
    format!(
        "patch {} {}",
        grid.col(cell),
        grid.height() - 1 - grid.row(cell)
    )
}

fn run(model: &mut Model, commands: &str) {
    model
        .run(commands)
        .unwrap_or_else(|e| panic!("{commands}: {e}"));
}

fn report(model: &mut Model, reporter: &str) -> Value {
    model
        .report(reporter)
        .unwrap_or_else(|e| panic!("{reporter}: {e}"))
}

/// Runs a step, which is a command, and reports what it kept for the matching `last-*`
/// reporter.
fn report_step(model: &mut Model, command: &str) -> Value {
    run(model, command);
    let reporter = if command.contains("landscape:water-step") {
        "landscape:last-water-lost"
    } else if command.contains("landscape:erosion-step") {
        "landscape:last-erosion"
    } else {
        "landscape:last-wind"
    };
    report(model, reporter)
}

fn error(model: &mut Model, commands: &str) -> String {
    match model.run(commands) {
        Ok(_) => panic!("{commands} ran"),
        Err(e) => e.to_string(),
    }
}

fn variable(model: &Model, name: &str) -> PatchVar {
    model
        .world()
        .patch_var(&name.to_ascii_uppercase())
        .or_else(|| model.world().patch_var(name))
        .unwrap_or_else(|| panic!("no patch variable {name}"))
}

fn put(model: &mut Model, name: &str, values: &[f64]) {
    let var = variable(model, name);
    for (i, &x) in values.iter().enumerate() {
        assert!(
            model
                .world_mut()
                .set_patch_number(PatchId(i as u32), var, x)
        );
    }
}

fn get(model: &Model, name: &str) -> Vec<f64> {
    let var = variable(model, name);
    (0..model.world().patch_count())
        .map(|i| {
            model
                .world()
                .patch_number(PatchId(i as u32), var)
                .unwrap_or_else(|| panic!("{name} of patch {i} is not a number"))
        })
        .collect()
}

/// The same bits in every cell.
fn same(what: &str, engine: &[f64], crate_: &[f64]) {
    assert_eq!(engine.len(), crate_.len(), "{what}");
    for (i, (a, b)) in engine.iter().zip(crate_).enumerate() {
        assert!(
            a.to_bits() == b.to_bits(),
            "{what}: cell {i} is {a:?} on the engine and {b:?} from the crate"
        );
    }
}

fn numbers(value: &Value) -> Vec<f64> {
    match value {
        Value::List(items) => items
            .to_vec()
            .iter()
            .map(|v| v.as_number().expect("a number"))
            .collect(),
        other => panic!("{other:?} is not a list"),
    }
}

fn cells(value: &Value) -> Vec<usize> {
    let mut cells: Vec<usize> = match value {
        Value::AgentSet(logos_engine_native::AgentSet::PatchList(ids)) => {
            ids.iter().map(|id| id.0 as usize).collect()
        }
        Value::List(items) => items
            .to_vec()
            .iter()
            .map(|v| match v {
                Value::Patch(id) => id.0 as usize,
                other => panic!("{other:?} is not a patch"),
            })
            .collect(),
        other => panic!("{other:?} is not a patch set or a list of patches"),
    };
    if matches!(value, Value::AgentSet(_)) {
        cells.sort_unstable();
    }
    cells
}

/// Runs a command that fills `out` and gives its values, or the engine's error.
fn filled(model: &mut Model, command: &str) -> Result<Vec<f64>, String> {
    model
        .run(command)
        .map(|_| get(model, "out"))
        .map_err(|e| e.to_string())
}

/// The engine's result of a command against the crate's, errors included.
fn check(
    case: &str,
    model: &mut Model,
    command: &str,
    expected: Result<Vec<f64>, logos_landscape::Error>,
) {
    match (filled(model, command), expected) {
        (Ok(engine), Ok(crate_)) => same(&format!("{case}: {command}"), &engine, &crate_),
        (Err(engine), Err(crate_)) => assert!(
            engine.contains(&crate_.to_string()),
            "{case}: {command}: the engine says {engine:?}, the crate {crate_}"
        ),
        (engine, crate_) => panic!(
            "{case}: {command}: the engine gave {:?} and the crate {:?}",
            engine.map(|v| v.len()),
            crate_.map(|v| v.len())
        ),
    }
}

fn with<F>(grid: &Grid, f: F) -> Result<Vec<f64>, logos_landscape::Error>
where
    F: FnOnce(&mut [f64]) -> Result<(), logos_landscape::Error>,
{
    let mut out = vec![0.0; grid.len()];
    f(&mut out).map(|()| out)
}

#[test]
fn terrain_and_flow_match_the_crate_on_every_test_grid() {
    for Case {
        name,
        grid,
        elevation,
    } in synthetic::cases()
    {
        let mut model = model_of(&grid);
        put(&mut model, "elev", &elevation);
        let g = &grid;
        let e = &elevation[..];
        check(
            name,
            &mut model,
            "landscape:slope elev out",
            with(g, |o| terrain::slope(g, e, o)),
        );
        check(
            name,
            &mut model,
            "landscape:aspect elev out",
            with(g, |o| terrain::aspect(g, e, o)),
        );
        for kind in ["profile", "plan", "tangential"] {
            check(
                name,
                &mut model,
                &format!("landscape:curvature elev \"{kind}\" out"),
                with(g, |o| {
                    terrain::curvature(g, e, terrain::Curvature::from_name(kind)?, o)
                }),
            );
        }
        check(
            name,
            &mut model,
            "landscape:hillshade elev 315 45 out",
            with(g, |o| terrain::hillshade(g, e, 315.0, 45.0, o)),
        );
        check(
            name,
            &mut model,
            "landscape:fill-depressions elev out",
            with(g, |o| hydro::fill_depressions(g, e, o)),
        );
        check(
            name,
            &mut model,
            "landscape:flow-direction elev out",
            with(g, |o| hydro::flow_direction(g, e, o)),
        );
        check(
            name,
            &mut model,
            "landscape:basins elev out",
            with(g, |o| hydro::basins(g, e, o)),
        );
        for (text, method) in [
            ("\"d8\"", Method::D8),
            ("[\"mfd\" 1.1]", Method::Mfd(1.1)),
            ("[\"mfd\" 5]", Method::Mfd(5.0)),
            ("[\"least-cost\" 5]", Method::LeastCost(5.0)),
        ] {
            check(
                name,
                &mut model,
                &format!("landscape:flow-accumulation elev {text} out"),
                with(g, |o| hydro::flow_accumulation(g, e, method, o)),
            );
        }
        // A weight per cell, and the wetness index from the accumulation and the slope.
        let weight: Vec<f64> = (0..grid.len()).map(|i| 0.25 + (i % 7) as f64).collect();
        put(&mut model, "weight", &weight);
        check(
            name,
            &mut model,
            "landscape:flow-accumulation-weighted elev [\"mfd\" 5] weight out",
            with(g, |o| {
                hydro::flow_accumulation_weighted(g, e, Method::Mfd(5.0), &weight, o)
            }),
        );
        if let (Ok(accumulation), Ok(slope)) = (
            with(g, |o| hydro::flow_accumulation(g, e, Method::D8, o)),
            with(g, |o| terrain::slope(g, e, o)),
        ) {
            run(&mut model, "landscape:flow-accumulation elev \"d8\" a");
            run(&mut model, "landscape:slope elev b");
            check(
                name,
                &mut model,
                "landscape:wetness-index a b out",
                with(g, |o| terrain::wetness_index(g, &accumulation, &slope, o)),
            );
        }
        // The catchment of a cell low on the grid.
        let cell = grid.index(HEIGHT - 3, WIDTH / 2);
        let reporter = format!("landscape:catchment elev {}", patch(&grid, cell));
        match (model.report(&reporter), hydro::catchment(g, e, cell)) {
            (Ok(engine), Ok(mut crate_)) => {
                crate_.sort_unstable();
                assert_eq!(cells(&engine), crate_, "{name}: {reporter}");
            }
            (Err(engine), Err(crate_)) => {
                assert!(engine.to_string().contains(&crate_.to_string()), "{name}")
            }
            (engine, crate_) => panic!("{name}: {reporter}: {engine:?} and {crate_:?}"),
        }
    }
}

#[test]
fn edge_estimates_nodata_and_the_closed_boundary_reach_the_crate() {
    let Case {
        mut grid,
        elevation,
        ..
    } = synthetic::case("holes");
    let mut model = model_of(&grid);
    // Another NODATA value: the grid's own holes are now ordinary numbers, and 80 is a hole.
    let elevation: Vec<f64> = elevation
        .iter()
        .map(|&v| if v == -9999.0 { -5.0 } else { v })
        .collect();
    put(&mut model, "elev", &elevation);
    run(&mut model, "landscape:set-nodata -5");
    run(&mut model, "landscape:set-edge-estimates true");
    run(&mut model, "landscape:set-boundary \"closed\"");
    run(&mut model, "landscape:set-earth-curvature true");
    let outlet = grid.index(HEIGHT - 1, 5);
    run(
        &mut model,
        &format!("landscape:set-outlets (patch-set {})", patch(&grid, outlet)),
    );
    grid.nodata = -5.0;
    grid.edge_estimates = true;
    grid.boundary = Boundary::Closed;
    grid.earth_curvature = true;
    grid.outlets = vec![outlet];
    let (g, e) = (&grid, &elevation[..]);
    check(
        "settings",
        &mut model,
        "landscape:slope elev out",
        with(g, |o| terrain::slope(g, e, o)),
    );
    check(
        "settings",
        &mut model,
        "landscape:fill-depressions elev out",
        with(g, |o| hydro::fill_depressions(g, e, o)),
    );
    check(
        "settings",
        &mut model,
        "landscape:flow-accumulation elev [\"least-cost\" 5] out",
        with(g, |o| {
            hydro::flow_accumulation(g, e, Method::LeastCost(5.0), o)
        }),
    );
    let from = grid.index(3, 3);
    let seen = report(
        &mut model,
        &format!("landscape:viewshed elev {} 1.7 0 400", patch(&grid, from)),
    );
    let mut expected = view::viewshed(g, e, from, 1.7, 0.0, 400.0).unwrap();
    expected.sort_unstable();
    assert_eq!(cells(&seen), expected);
    // What the model set is what `landscape:info` reports.
    let info = report(&mut model, "landscape:info");
    let text = format!("{info:?}");
    for part in ["native-cpu", "closed"] {
        assert!(text.contains(part), "{text}");
    }
    assert_eq!(
        report(&mut model, "landscape:cell-size"),
        Value::Number(10.0)
    );
    assert_eq!(
        report(&mut model, "item 1 item 2 landscape:info"),
        Value::Number(-5.0)
    );
    assert_eq!(
        report(&mut model, "item 1 item 6 landscape:info"),
        Value::Number(1.0)
    );
}

#[test]
fn cost_and_visibility_match_the_crate() {
    for case in synthetic::cost_cases() {
        let mut model = model_of(&case.grid);
        put(&mut model, "a", &case.cost);
        let sources: Vec<String> = case.sources.iter().map(|&c| patch(&case.grid, c)).collect();
        let sources = format!("(patch-set {})", sources.join(" "));
        let g = &case.grid;
        check(
            case.name,
            &mut model,
            &format!("landscape:cost-distance a {sources} out"),
            with(g, |o| cost::cost_distance(g, &case.cost, &case.sources, o)),
        );
        // A path back from a far corner, down the surface just made.
        let distance = with(g, |o| cost::cost_distance(g, &case.cost, &case.sources, o)).unwrap();
        let from = g.index(HEIGHT - 1, WIDTH - 1);
        let path = report(
            &mut model,
            &format!("landscape:cost-path out {}", patch(g, from)),
        );
        assert_eq!(
            cells(&path),
            cost::cost_path(g, &distance, from).unwrap(),
            "{}",
            case.name
        );
    }
    let Case {
        grid, elevation, ..
    } = synthetic::case("rough");
    let mut model = model_of(&grid);
    put(&mut model, "elev", &elevation);
    let (g, e) = (&grid, &elevation[..]);
    let sources = [grid.index(2, 2), grid.index(15, 20)];
    check(
        "rough",
        &mut model,
        &format!(
            "landscape:walking-time elev (patch-set {} {}) out",
            patch(g, sources[0]),
            patch(g, sources[1])
        ),
        with(g, |o| cost::walking_time(g, e, &sources, o)),
    );
    let from = grid.index(9, 12);
    let seen = report(
        &mut model,
        &format!("landscape:viewshed elev {} 1.7 0.5 120", patch(g, from)),
    );
    let mut expected = view::viewshed(g, e, from, 1.7, 0.5, 120.0).unwrap();
    expected.sort_unstable();
    assert!(expected.len() > 10 && expected.len() < grid.len());
    assert_eq!(cells(&seen), expected);
    for to in [grid.index(9, 13), grid.index(0, 0), grid.index(17, 23)] {
        assert_eq!(
            report(
                &mut model,
                &format!(
                    "landscape:visible? elev {} {} 1.7 0.5",
                    patch(g, from),
                    patch(g, to)
                )
            ),
            Value::Boolean(view::visible(g, e, from, to, 1.7, 0.5).unwrap()),
        );
    }
    // Any agent may ask what it can see.
    run(&mut model, "crt 1 [ setxy 12 8 ]");
    let asked = report(
        &mut model,
        "[ landscape:visible? elev patch-here patch 13 8 1.7 0.5 ] of turtle 0",
    );
    assert_eq!(
        asked,
        Value::Boolean(
            view::visible(g, e, grid.index(9, 12), grid.index(9, 13), 1.7, 0.5).unwrap()
        )
    );
}

#[test]
fn the_water_step_matches_the_crate_step_by_step() {
    for name in ["valley", "pit", "holes", "waves-wrap-x"] {
        let Case {
            grid, elevation, ..
        } = synthetic::case(name);
        let mut model = model_of(&grid);
        put(&mut model, "elev", &elevation);
        // Rain that differs by cell, as a patch variable; the other two as numbers.
        let rain: Vec<f64> = (0..grid.len())
            .map(|i| 30.0 + (i % 5) as f64 * 10.0)
            .collect();
        put(&mut model, "a", &rain);
        let mut water = Water::new();
        let mut depth = vec![0.0; grid.len()];
        for step in 0..40 {
            let dt = water::stable_dt(&grid, &depth, 5.0).unwrap();
            assert_eq!(
                report(&mut model, "landscape:stable-dt depth 5"),
                Value::Number(dt),
                "{name}, step {step}"
            );
            let balance = water
                .step(&grid, &elevation, &mut depth, &rain, 2.0, 0.08, dt)
                .unwrap();
            let left = report_step(
                &mut model,
                &format!("landscape:water-step elev depth a 2 0.08 {dt:?}"),
            );
            assert_eq!(left, Value::Number(balance.left), "{name}, step {step}");
            same(
                &format!("{name}, step {step}"),
                &get(&model, "depth"),
                &depth,
            );
        }
        check(
            name,
            &mut model,
            "landscape:discharge out",
            with(&grid, |o| water.discharge(&grid, o)),
        );
        // Infiltration into a store with a cap, at a rate that differs by cell.
        let mut capacity: Vec<f64> = (0..grid.len()).map(|i| 0.001 * (i % 4) as f64).collect();
        put(&mut model, "store", &capacity);
        let rate: Vec<f64> = (0..grid.len()).map(|i| 5.0 + (i % 3) as f64).collect();
        put(&mut model, "b", &rate);
        water::infiltrate(&grid, &mut depth, &mut capacity, &rate, 600.0).unwrap();
        run(&mut model, "landscape:infiltrate depth store b 600");
        same(name, &get(&model, "depth"), &depth);
        same(name, &get(&model, "store"), &capacity);
        // Event runoff by curve number.
        let cn: Vec<f64> = (0..grid.len()).map(|i| 60.0 + (i % 30) as f64).collect();
        put(&mut model, "c", &cn);
        check(
            name,
            &mut model,
            "landscape:runoff-curve-number 45 c out",
            with(&grid, |o| water::runoff_curve_number(&grid, 45.0, &cn, o)),
        );
    }
}

/// NetLogo's random numbers after `random-seed`, read from a second model: `random-float 1`
/// is the generator's next number as it is.
struct Draws(Model);

impl Uniform for Draws {
    fn uniform(&mut self) -> f64 {
        match self.0.report("random-float 1").unwrap() {
            Value::Number(x) => x,
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn the_walkers_draw_from_the_models_random_numbers() {
    let Case {
        grid, elevation, ..
    } = synthetic::case("valley");
    let mut model = model_of(&grid);
    put(&mut model, "elev", &elevation);
    run(&mut model, "random-seed 47");
    let mut draws = Draws(model_of(&grid));
    run(&mut draws.0, "random-seed 47");
    let settings = walkers::Settings {
        crowd: 16,
        ..walkers::Settings::default()
    };
    let mut flock = Walkers::new();
    let mut depth = vec![0.0; grid.len()];
    for step in 0..25 {
        let balance = flock
            .step(
                &grid, &elevation, &mut depth, 50.0, 0.0, 0.1, 4.0, &settings, &mut draws,
            )
            .unwrap();
        let left = report_step(
            &mut model,
            "(landscape:water-step elev depth 50 0 0.1 4 [\"walkers\" [\"crowd\" 16]])",
        );
        assert_eq!(left, Value::Number(balance.left), "step {step}");
        same(&format!("step {step}"), &get(&model, "depth"), &depth);
    }
    assert!(flock.count() > 100);
    check(
        "walkers",
        &mut model,
        "landscape:discharge out",
        with(&grid, |o| flock.discharge(&grid, o)),
    );
    // The model's random stream moved as far as the crate drew: the next numbers agree.
    assert_eq!(
        report(&mut model, "random-float 1"),
        Value::Number(draws.uniform())
    );
    // The default method draws nothing: the next number after five steps is the seed's first.
    let mut again = model_of(&grid);
    put(&mut again, "elev", &elevation);
    run(&mut again, "random-seed 5");
    let first = report(&mut again, "random-float 1");
    run(&mut again, "random-seed 5");
    run(
        &mut again,
        "repeat 5 [ landscape:water-step elev depth 50 0 0.1 2 ]",
    );
    assert_eq!(report(&mut again, "random-float 1"), first);
}

/// A year of erosion by the crate: it changes the elevation, fills the change and gives the
/// account.
type Year<'a> = Box<dyn Fn(&mut [f64], &mut [f64]) -> erosion::Moved + 'a>;

#[test]
fn erosion_matches_the_crate() {
    for name in ["rough", "pit", "hill"] {
        let Case {
            grid, elevation, ..
        } = synthetic::case(name);
        let mut model = model_of(&grid);
        put(&mut model, "elev", &elevation);
        let (g, e) = (&grid, &elevation[..]);
        let accumulation =
            with(g, |o| hydro::flow_accumulation(g, e, Method::Mfd(5.0), o)).unwrap();
        put(&mut model, "a", &accumulation);
        let cover: Vec<f64> = (0..grid.len())
            .map(|i| 0.005 + 0.01 * (i % 6) as f64)
            .collect();
        put(&mut model, "c", &cover);
        let usped = Erosion {
            law: erosion::Law::Usped {
                r: Field::Even(4.54),
                m: Exponent::Fixed(1.0),
                n: Exponent::N,
            },
            k: Field::Even(0.42),
            c: Field::Varied(&cover),
            p: Field::Even(1.0),
            density: Field::Even(1250.0),
            storms: 0.0,
            peak: 0.0,
        };
        check(
            name,
            &mut model,
            "landscape:usped elev a 4.54 0.42 c 1 1 [10 2 45 0.5] 1250 out",
            with(g, |o| usped.net_change(g, e, &accumulation, o)),
        );
        let stream = Erosion {
            law: erosion::Law::StreamPower {
                rain: 20.61,
                storm_seconds: 86_400.0,
                manning: Field::Even(0.05),
                m: Exponent::M,
                n: Exponent::Fixed(1.3),
            },
            k: Field::Even(0.3),
            c: Field::Varied(&cover),
            p: Field::Even(1.0),
            density: Field::Even(1218.4),
            storms: 20.0,
            peak: 0.05,
        };
        check(
            name,
            &mut model,
            "landscape:stream-power elev a 0.3 c 1 20.61 20 86400 0.05 0.05 [10 2 100 1] 1.3 \
             1218.4 out",
            with(g, |o| stream.net_change(g, e, &accumulation, o)),
        );
        check(
            name,
            &mut model,
            "landscape:hillslope-diffusion elev 0.5 3 out",
            with(g, |o| erosion::hillslope_diffusion(g, e, 0.5, 3.0, o)),
        );

        // A year in place, by each equation of the add-on's method and by the LandDyn script.
        let bedrock: Vec<f64> = elevation
            .iter()
            .enumerate()
            .map(|(i, z)| z - 0.02 * (i % 4) as f64)
            .collect();
        let share: Vec<f64> = (0..grid.len())
            .map(|i| 9.0 + (i % 5) as f64 * 22.0)
            .collect();
        put(&mut model, "b", &bedrock);
        put(&mut model, "d", &share);
        let years: [(&str, Year); 4] = [
            (
                "[[\"equation\" \"stream-power\"] [\"k\" 0.3] [\"c\" \"c\"] [\"density\" 1218.4] \
                 [\"manning\" 0.05] [\"rain-mm\" 20.61] [\"storms\" 20] [\"storm-seconds\" 86400] \
                 [\"peak\" 0.05] [\"change\" \"out\"]]",
                Box::new(|z: &mut [f64], change: &mut [f64]| {
                    erosion::erosion_step(
                        g,
                        z,
                        &bedrock,
                        &Erosion {
                            law: erosion::Law::StreamPower {
                                rain: 20.61,
                                storm_seconds: 86_400.0,
                                manning: Field::Even(0.05),
                                m: Exponent::M,
                                n: Exponent::N,
                            },
                            k: Field::Even(0.3),
                            c: Field::Varied(&cover),
                            p: Field::Even(1.0),
                            density: Field::Even(1218.4),
                            storms: 20.0,
                            peak: 0.05,
                        },
                        &erosion::Options::default(),
                        Some(change),
                    )
                    .unwrap()
                }),
            ),
            (
                "[[\"method\" \"evol\"] [\"equation\" \"shear-stress\"] [\"k\" 0.3] [\"c\" 0.01] \
                 [\"p\" 0.8] [\"density\" 1218.4] [\"rain-mm\" 20.61] [\"storms\" 20] \
                 [\"storm-seconds\" 86400] [\"peak\" 0.05] [\"n\" 1.5] [\"flow\" [\"mfd\" 5]] \
                 [\"flow-share\" \"d\"] [\"millimeters\" true] [\"deposit-on-bare-rock\" true] \
                 [\"change\" \"out\"]]",
                Box::new(|z: &mut [f64], change: &mut [f64]| {
                    erosion::erosion_step(
                        g,
                        z,
                        &bedrock,
                        &Erosion {
                            law: erosion::Law::ShearStress {
                                rain: 20.61,
                                storm_seconds: 86_400.0,
                                n: Exponent::Fixed(1.5),
                            },
                            k: Field::Even(0.3),
                            c: Field::Even(0.01),
                            p: Field::Even(0.8),
                            density: Field::Even(1218.4),
                            storms: 20.0,
                            peak: 0.05,
                        },
                        &erosion::Options {
                            method: Method::Mfd(5.0),
                            flow_share: Field::Varied(&share),
                            millimeters: true,
                            deposit_on_bare_rock: true,
                        },
                        Some(change),
                    )
                    .unwrap()
                }),
            ),
            (
                "[[\"equation\" \"usped\"] [\"r\" 4.54] [\"k\" 0.42] [\"c\" \"c\"] \
                 [\"density\" 1250] [\"m\" 1] [\"change\" \"out\"]]",
                Box::new(|z: &mut [f64], change: &mut [f64]| {
                    erosion::erosion_step(
                        g,
                        z,
                        &bedrock,
                        &Erosion {
                            law: erosion::Law::Usped {
                                r: Field::Even(4.54),
                                m: Exponent::Fixed(1.0),
                                n: Exponent::N,
                            },
                            k: Field::Even(0.42),
                            c: Field::Varied(&cover),
                            p: Field::Even(1.0),
                            density: Field::Even(1250.0),
                            storms: 0.0,
                            peak: 0.0,
                        },
                        &erosion::Options::default(),
                        Some(change),
                    )
                    .unwrap()
                }),
            ),
            (
                "[[\"method\" \"landdyn\"] [\"c\" \"c\"] [\"flow-share\" \"d\"] \
                 [\"cutoffs\" [0.65 2.25 7]] [\"rills\" [1.6 1.3]] [\"kappa\" 1] \
                 [\"change\" \"out\"]]",
                Box::new(|z: &mut [f64], change: &mut [f64]| {
                    erosion::landdyn_step(
                        g,
                        z,
                        &bedrock,
                        &LandDyn {
                            c: Field::Varied(&cover),
                            cutoffs: [0.65, 2.25, 7.0],
                            ..LandDyn::default()
                        },
                        &erosion::Options {
                            flow_share: Field::Varied(&share),
                            ..erosion::Options::default()
                        },
                        Some(change),
                    )
                    .unwrap()
                }),
            ),
        ];
        for (settings, year) in &years {
            put(&mut model, "elev", &elevation);
            let mut z = elevation.clone();
            let mut change = vec![0.0; grid.len()];
            let moved = year(&mut z, &mut change);
            let reported = report_step(
                &mut model,
                &format!("landscape:erosion-step elev b {settings}"),
            );
            same(
                &format!("{name}: {settings}: the account"),
                &numbers(&reported),
                &[
                    moved.eroded,
                    moved.deposited,
                    moved.exported,
                    moved.capped,
                    moved.dropped,
                    moved.limited,
                    moved.mismatch,
                ],
            );
            same(&format!("{name}: {settings}"), &get(&model, "elev"), &z);
            same(&format!("{name}: {settings}"), &get(&model, "out"), &change);
            assert!(moved.eroded > 0.0, "{name}: {settings} moved nothing");
        }
    }
}

/// The wind test worlds' ground and weather, as the crate takes them and as a settings list.
fn wind_inputs<'a>(case: &'a synthetic::WindCase) -> (Surface<'a>, Weather<'a>, wind::Options) {
    let mut surface = Surface::bare(55.0, 30.0, 15.0);
    surface.organic_matter = Field::Even(1.2);
    surface.caco3 = Field::Even(2.0);
    surface.cover = Field::Varied(&case.cover);
    surface.fine_share = Field::Even(0.3);
    surface.ridge_height = Field::Even(8.0);
    surface.ridge_spacing = Field::Even(100.0);
    surface.ridge_heading = Some(Field::Even(90.0));
    surface.available = Some(Field::Even(40.0));
    surface.density = Some(Field::Even(1350.0));
    surface.barriers = Some(Barriers {
        height: Field::Varied(&case.barrier),
        law: BarrierLaw::OpticalDensity { percent: 60.0 },
    });
    let rose = Rose::from_directions(&[270.0, 280.0, 200.0, 10.0]).unwrap();
    let mut weather = Weather::new(7.5, rose.0, 30.0);
    weather.bins = 6;
    weather.weibull_k = 2.1;
    weather.rain = 12.0;
    weather.rain_days = 3.0;
    weather.temperature = 14.0;
    weather.solar = 18.0;
    weather.evaporation_coefficient = 0.0162;
    let options = wind::Options {
        edge: match case.fetch {
            Some(fetch) => Edge::Supply { fetch },
            None => Edge::Open,
        },
        ..wind::Options::default()
    };
    (surface, weather, options)
}

fn wind_settings(case: &synthetic::WindCase, outputs: bool) -> String {
    let mut s = String::from(
        "(list [\"sand\" 55] [\"silt\" 30] [\"clay\" 15] [\"organic-matter\" 1.2] [\"caco3\" 2] \
         [\"cover\" \"a\"] [\"fine-share\" 0.3] [\"ridge-height\" 8] [\"ridge-spacing\" 100] \
         [\"ridge-heading\" 90] [\"available\" 40] [\"density\" 1350] [\"barrier-height\" \"b\"] \
         [\"barrier-law\" [\"optical-density\" 60]] [\"speed\" 7.5] \
         (list \"rose\" landscape:wind-rose-from [270 280 200 10]) [\"days\" 30] [\"bins\" 6] \
         [\"weibull-k\" 2.1] [\"rain\" 12] [\"rain-days\" 3] [\"temperature\" 14] [\"solar\" 18] \
         [\"evaporation-coefficient\" 0.0162]",
    );
    if let Some(fetch) = case.fetch {
        s.push_str(&format!(" (list \"edge\" (list \"supply\" {fetch}))"));
    }
    if outputs {
        s.push_str(
            " [\"loss\" \"out\"] [\"deposit\" \"out2\"] [\"dust\" \"c\"] [\"transport\" \"d\"] \
             [\"change\" \"weight\"]",
        );
    }
    s.push(')');
    s
}

#[test]
fn the_wind_matches_the_crate() {
    for case in synthetic::wind_cases() {
        let grid = &case.grid;
        let mut model = model_of(grid);
        put(&mut model, "a", &case.cover);
        put(&mut model, "b", &case.barrier);
        let (surface, weather, options) = wind_inputs(&case);
        let len = grid.len();
        let (mut loss, mut deposit, mut dust, mut transport, mut change) = (
            vec![0.0; len],
            vec![0.0; len],
            vec![0.0; len],
            vec![0.0; len],
            vec![0.0; len],
        );
        let balance = wind::step(
            grid,
            &surface,
            &weather,
            &options,
            Outputs {
                loss: Some(&mut loss),
                deposit: Some(&mut deposit),
                dust: Some(&mut dust),
                transport: Some(&mut transport),
                change: Some(&mut change),
            },
        )
        .unwrap();
        // (With a supplied edge the wind arrives full and only lays soil down.)
        assert!(balance.eroded + balance.entered > 0.0, "{}", case.name);
        let reported = report_step(
            &mut model,
            &format!("landscape:wind-step {}", wind_settings(&case, true)),
        );
        same(case.name, &numbers(&reported), &balance.report());
        same(case.name, &get(&model, "out"), &loss);
        same(case.name, &get(&model, "out2"), &deposit);
        same(case.name, &get(&model, "c"), &dust);
        same(case.name, &get(&model, "d"), &transport);
        same(case.name, &get(&model, "weight"), &change);
        // The factors of one period, for a wind from the west and from the north-east.
        for degrees in [270.0, 45.0] {
            let (mut qmax, mut s) = (vec![0.0; len], vec![0.0; len]);
            wind::factors(
                grid,
                &surface,
                &weather,
                &options,
                (degrees / 45.0) as usize,
                &mut qmax,
                &mut s,
            )
            .unwrap();
            run(
                &mut model,
                &format!(
                    "landscape:wind-factors {} {degrees} out out2",
                    wind_settings(&case, false)
                ),
            );
            same(case.name, &get(&model, "out"), &qmax);
            same(case.name, &get(&model, "out2"), &s);
        }
    }
    // The second law, with the erodible fraction in place of the texture.
    let case = synthetic::wind_case("plowed-strip");
    let grid = &case.grid;
    let mut model = model_of(grid);
    put(&mut model, "a", &case.cover);
    let mut surface = Surface::bare(0.0, 0.0, 0.0);
    surface.erodible = Some(Field::Even(0.6));
    surface.cover = Field::Varied(&case.cover);
    surface.erodibility_index = Some(Field::Even(86.0));
    surface.ridge_factor = Some(Field::Even(0.7));
    surface.shelter = Field::Even(0.1);
    let mut weather = Weather::new(6.0, Rose::from_direction(180.0).0, 365.25);
    weather.pe_index = Some(20.0);
    let options = wind::Options {
        law: wind::Law::ChepilWeq,
        ..wind::Options::default()
    };
    let mut loss = vec![0.0; grid.len()];
    let balance = wind::step(
        grid,
        &surface,
        &weather,
        &options,
        Outputs {
            loss: Some(&mut loss),
            ..Outputs::default()
        },
    )
    .unwrap();
    let reported = report_step(
        &mut model,
        "landscape:wind-step (list [\"law\" \"chepil-weq\"] [\"erodible\" 0.6] [\"cover\" \"a\"] \
         [\"erodibility-index\" 86] [\"ridge-factor\" 0.7] [\"shelter\" 0.1] [\"speed\" 6] \
         (list \"rose\" landscape:wind-rose-from [180]) [\"days\" 365.25] [\"pe-index\" 20] \
         [\"loss\" \"out\"])",
    );
    same("chepil", &numbers(&reported), &balance.report());
    same("chepil", &get(&model, "out"), &loss);
    assert!(balance.eroded > 0.0);

    // The rose and the terrain's wind field.
    let directions = [350.0, 10.0, 95.0, 181.0, 181.0, 300.5];
    assert_eq!(
        numbers(&report(
            &mut model,
            "landscape:wind-rose-from [350 10 95 181 181 300.5]"
        )),
        Rose::from_directions(&directions).unwrap().0
    );
    let Case {
        grid, elevation, ..
    } = synthetic::case("hill");
    let mut model = model_of(&grid);
    put(&mut model, "elev", &elevation);
    for degrees in [0.0, 135.0, 270.0] {
        check(
            "hill",
            &mut model,
            &format!("landscape:wind-terrain-factor elev {degrees} out"),
            with(&grid, |o| {
                wind_field::terrain_factor(&grid, &elevation, (degrees / 45.0) as usize, o)
            }),
        );
    }
}

#[test]
fn wrong_inputs_are_refused_in_words() {
    let Case {
        grid, elevation, ..
    } = synthetic::case("rough");
    let mut model = model_of(&grid);
    put(&mut model, "elev", &elevation);
    let cases = [
        // A setting the primitive doesn't know: a misspelling must not pass in silence.
        (
            "landscape:erosion-step elev b [[\"k\" 0.3] [\"c\" 0.01] [\"density\" 1200] \
             [\"manning\" 0.05] [\"rain-mm\" 20] [\"storms\" 20] [\"storm-seconds\" 3600] \
             [\"peak\" 0.05] [\"kapa\" 2]]",
            "have no \"kapa\"",
        ),
        (
            "landscape:erosion-step elev b [[\"k\" 0.3] [\"c\" 0.01]]",
            "need \"density\"",
        ),
        (
            "landscape:erosion-step elev b [[\"equation\" \"rusle\"]]",
            "\"stream-power\", \"shear-stress\" or \"usped\"",
        ),
        (
            "landscape:erosion-step elev b [[\"k\" \"no-such-variable\"]]",
            "no patch variable named no-such-variable",
        ),
        (
            "landscape:erosion-step elev b [\"k\" 0.3]",
            "a list of [name value] pairs",
        ),
        (
            "landscape:wind-step [[\"sand\" 50] [\"silt\" 30] [\"clay\" 20] [\"days\" 15] \
             [\"rose\" [1 0 0 0 0 0 0 0]]]",
            "need \"speed\"",
        ),
        (
            "landscape:wind-step [[\"speed\" 6] [\"days\" 15] [\"rose\" [1 0 0 0 0 0 0 0]]]",
            "\"sand\", \"silt\" and \"clay\", or \"erodible\"",
        ),
        (
            "landscape:wind-step [[\"sand\" 50] [\"silt\" 30] [\"clay\" 20] [\"speed\" 6] \
             [\"days\" 15] [\"rose\" [0.5 0 0 0 0 0 0 0]]]",
            "rose",
        ),
        (
            "landscape:wind-terrain-factor elev 30 out",
            "0, 45, 90, ..., 315",
        ),
        ("landscape:flow-accumulation elev \"d4\" out", "\"d8\""),
        ("landscape:curvature elev \"mean\" out", "profile"),
        ("landscape:set-boundary \"leaky\"", "\"open\" or \"closed\""),
        ("landscape:set-cell-size 0", "positive"),
        (
            "landscape:hillslope-diffusion elev 100 1 out",
            "at most 0.25",
        ),
        (
            "(landscape:water-step elev depth 50 0 0.1 2 \"waders\")",
            "\"inertial\" or [\"walkers\"",
        ),
        ("landscape:set-outlets turtles", "patch agentset"),
    ];
    for (commands, part) in cases {
        let message = error(&mut model, commands);
        assert!(
            message.contains(part),
            "{commands}\n  says: {message}\n  not: {part}"
        );
        assert!(message.starts_with("Extension exception: "), "{message}");
    }
    // The elevation was not touched by a step that was refused.
    same("after the errors", &get(&model, "elev"), &elevation);
    // A patch variable that holds something other than a number is a patch without data.
    run(&mut model, "ask patch 5 5 [ set elev \"rock\" ]");
    run(&mut model, "landscape:slope elev out");
    let cell = grid.index(HEIGHT - 1 - 5, 5);
    let mut holed = elevation.clone();
    holed[cell] = f64::NAN;
    same(
        "a text in the elevation",
        &get(&model, "out"),
        &with(&grid, |o| terrain::slope(&grid, &holed, o)).unwrap(),
    );
    assert_eq!(get(&model, "out")[cell], -9999.0);
}

// ---- The specification -----------------------------------------------------------------------

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn the_engine_the_specification_and_the_syntax_table_name_the_same_primitives() {
    let text = std::fs::read_to_string(repository().join("landscape/primitives.toml")).unwrap();
    let file: toml::Table = text.parse().unwrap();
    let specified = file["primitive"].as_array().unwrap();
    let rows = logos_syntax::builtin::extension_primitives();
    let rows: Vec<_> = rows
        .iter()
        .filter(|p| p.extension.as_deref() == Some("landscape"))
        .collect();
    let engine: Vec<&str> = LandscapeOp::names().collect();
    let mut names: Vec<&str> = specified
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    names.sort_unstable();
    let mut sorted = engine.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, names, "the engine's names and primitives.toml's");
    let mut in_table: Vec<&str> = rows.iter().map(|p| p.name.as_str()).collect();
    in_table.sort_unstable();
    assert_eq!(
        in_table, names,
        "extensions.txt's rows and primitives.toml's"
    );
    for primitive in specified {
        let name = primitive["name"].as_str().unwrap();
        // Every primitive runs on the engine: the crate's function, or the engine's own code.
        let native = primitive["native-cpu"].as_str().unwrap();
        assert!(["done", "engine"].contains(&native), "{name} is {native}");
        let row = rows.iter().find(|p| p.name == name).unwrap();
        let op = LandscapeOp::from_name(name).unwrap();
        let kind = primitive["kind"].as_str().unwrap();
        assert_eq!(kind == "command", op.is_command(), "{name}");
        // Every reporter declares what it does besides read, and the engine agrees;
        // a command declares none.
        match primitive.get("effects").and_then(|e| e.as_str()) {
            Some(effects) => {
                assert_eq!(kind, "reporter", "{name} is a command with effects");
                assert!(
                    ["none", "reads-files"].contains(&effects),
                    "{name}: {effects}"
                );
                assert_eq!(op.effects(), Some(effects), "{name}");
            }
            None => {
                assert_eq!(kind, "command", "{name} is a reporter with no effects key");
                assert_eq!(op.effects(), None, "{name}");
            }
        }
        assert_eq!(
            kind == "command",
            row.kind == logos_protocol::PrimitiveKind::Command,
            "{name} in extensions.txt"
        );
        let inputs = primitive["inputs"].as_array().unwrap();
        assert_eq!(
            inputs.len(),
            row.args.len(),
            "{name}: inputs in primitives.toml and in extensions.txt"
        );
        // A patch variable in the specification is a `variable` in the table, alone or beside
        // a number.
        for (input, arg) in inputs.iter().zip(&row.args) {
            // "name: type, unit": the type is what follows the name.
            let input = input.as_str().unwrap();
            let kind = input.split_once(": ").map_or(input, |(_, kind)| kind);
            let by_name =
                kind.starts_with("patch variable") || kind.starts_with("number or patch variable");
            assert_eq!(
                by_name,
                arg.name.contains("variable") || arg.name.contains("reference"),
                "{name}: \"{input}\" is {} in extensions.txt",
                arg.name
            );
        }
    }
}

// ---- The world in the model's folder ---------------------------------------------------------

/// A small world's folder: 6 by 4 patches of 100 m, with a grid, a patch table, canal lines
/// and a wind series that has a variant for another era.
fn world_folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("data/relief")).unwrap();
    std::fs::create_dir_all(folder.join("data/series/1925")).unwrap();
    let mut grid = String::from(
        "ncols 6\nnrows 4\nxllcorner 1000\nyllcorner 2000\ncellsize 100\nNODATA_value -9999\n",
    );
    for row in 0..4 {
        let line: Vec<String> = (0..6)
            .map(|col| {
                if row == 3 && col == 5 {
                    "-9999".to_string()
                } else {
                    format!("{}", 300 + 10 * row + col)
                }
            })
            .collect();
        grid.push_str(&line.join(" "));
        grid.push('\n');
    }
    std::fs::write(folder.join("data/relief/elevation.asc"), grid).unwrap();
    let mut table = String::from("pxcor,pycor,sand,soil\n");
    for y in 0..4 {
        for x in 0..6 {
            table.push_str(&format!(
                "{x},{y},{},\"loam, {}\"\n",
                20 + x + 10 * y,
                x + y
            ));
        }
    }
    std::fs::write(folder.join("data/soils.csv"), table).unwrap();
    std::fs::write(
        folder.join("data/canals.geojson"),
        r#"{"type":"FeatureCollection","features":[
{"type":"Feature","properties":{"canal_id":"north","confidence":0.3},"geometry":{"type":"LineString","coordinates":[[1050,2350],[1550,2350]]}},
{"type":"Feature","properties":{"canal_id":"cross","confidence":0.25},"geometry":{"type":"LineString","coordinates":[[1250,2390],[1250,2010]]}}]}"#,
    )
    .unwrap();
    std::fs::write(
        folder.join("data/series/wind.csv"),
        "month,mean_speed_ms\n1,5.2\n2,5.1\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("data/series/1925/wind.csv"),
        "month,mean_speed_ms\n1,4.0\n2,4.4\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("logos.toml"),
        r#"[project]
name = "kept as it is"

[landscape.place]
crs = "a test grid"
patch_size_m = 100
width = 6
height = 4
envelope = [1000.0, 1600.0, 2000.0, 2400.0]

[landscape.world]
name = "A test world"
era = 1935
era_set = "as-it-was"
uses = ["relief", "sand", "wind"]

[landscape.groups]
land = ["relief", "sand", "soil"]
water = ["canals"]
weather = ["wind"]

[landscape.era_sets.as-it-was]
land = 1935

[landscape.era_sets.weather-1925]
land = 1935
weather = 1925

[landscape.era_sets.weather-1900]
weather = 1900

[landscape.layers.relief]
kind = "relief"
file = "data/relief/elevation.asc"
basis = "observed"
confidence = 0.8

[landscape.layers.sand]
file = "data/soils.csv"
column = "sand"
basis = "observed"
confidence = 0.7

[landscape.layers.soil]
file = "data/soils.csv"
column = "soil"

[landscape.layers.canals]
kind = "hydrology"
era = 1100
file = "data/canals.geojson"
property = "confidence"
basis = "traced"
confidence = 0.3

[landscape.layers.wind]
kind = "series"
file = "data/series/wind.csv"
basis = "analog"
confidence = 0.4

[landscape.layers.wind.variants.1925]
file = "data/series/1925/wind.csv"
basis = "observed"
confidence = 0.6
"#,
    )
    .unwrap();
    folder
}

fn world_model(folder: &Path) -> Model {
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let topology = Topology::new((0, 5), (0, 3), false, false).unwrap();
    let code = "extensions [ landscape ]\npatches-own [ elev sand soil canal ]";
    let mut model = Model::new(language(), &[code], &interface, topology, 0).unwrap();
    model.set_directory(folder);
    model
}

#[test]
fn a_world_loads_from_its_folder() {
    let folder = world_folder("landscape-world");
    let mut model = world_model(&folder);
    run(&mut model, "landscape:load-world");
    assert_eq!(
        report(&mut model, "landscape:cell-size"),
        Value::Number(100.0)
    );
    assert_eq!(
        format!("{:?}", report(&mut model, "landscape:layers")),
        format!(
            "{:?}",
            Value::list(
                ["relief", "sand", "soil", "canals", "wind"]
                    .into_iter()
                    .map(|n| Value::String(Arc::from(n)))
                    .collect()
            )
        )
    );
    // A grid: row by row from the top-left patch; its NODATA cell gets the extension's.
    run(&mut model, "landscape:apply-layer \"relief\" elev");
    assert_eq!(
        report(&mut model, "[ elev ] of patch 0 3"),
        Value::Number(300.0)
    );
    assert_eq!(
        report(&mut model, "[ elev ] of patch 2 0"),
        Value::Number(332.0)
    );
    assert_eq!(
        report(&mut model, "[ elev ] of patch 5 0"),
        Value::Number(-9999.0)
    );
    // A patch table's columns, a number and a text with a comma in it.
    run(&mut model, "landscape:apply-layer \"sand\" sand");
    run(&mut model, "landscape:apply-layer \"soil\" soil");
    assert_eq!(
        report(&mut model, "[ sand ] of patch 4 2"),
        Value::Number(44.0)
    );
    assert_eq!(
        report(&mut model, "[ soil ] of patch 4 2"),
        Value::String(Arc::from("loam, 6"))
    );
    // Lines on the patches they cross, in order; a patch takes the layer's property, and the
    // first line's where two cross.
    let lines = report(&mut model, "landscape:layer-lines \"canals\"");
    assert_eq!(
        format!("{lines:?}"),
        format!(
            "{:?}",
            report(
                &mut model,
                "(list (list patch 0 3 patch 1 3 patch 2 3 patch 3 3 patch 4 3 patch 5 3) (list \
                 patch 2 3 patch 2 2 patch 2 1 patch 2 0))"
            )
        )
    );
    run(&mut model, "landscape:apply-layer \"canals\" canal");
    assert_eq!(
        report(&mut model, "[ canal ] of patch 2 3"),
        Value::Number(0.3)
    );
    assert_eq!(
        report(&mut model, "[ canal ] of patch 2 1"),
        Value::Number(0.25)
    );
    assert_eq!(
        report(&mut model, "[ canal ] of patch 0 0"),
        Value::Number(0.0)
    );
    assert_eq!(
        format!(
            "{:?}",
            report(
                &mut model,
                "landscape:layer-property \"canals\" \"canal_id\""
            )
        ),
        format!("{:?}", report(&mut model, "[\"north\" \"cross\"]"))
    );
    // The terrain primitives run on what was loaded, with the world's cell size.
    run(&mut model, "landscape:slope elev sand");
    let grid = Grid::new(6, 4, 100.0).unwrap();
    let elevation: Vec<f64> = (0..24)
        .map(|i| {
            if i == 23 {
                -9999.0
            } else {
                (300 + 10 * (i / 6) + i % 6) as f64
            }
        })
        .collect();
    same(
        "the slope of the loaded world",
        &get(&model, "sand"),
        &with(&grid, |o| terrain::slope(&grid, &elevation, o)).unwrap(),
    );
}

#[test]
fn era_sets_choose_each_layers_file_and_what_the_model_reads_of_it() {
    let folder = world_folder("landscape-eras");
    let mut model = world_model(&folder);
    let rows = |model: &mut Model| format!("{:?}", report(model, "landscape:series \"wind\""));
    // The TOML's current set: every layer its own era.
    assert_eq!(
        report(&mut model, "landscape:world-era"),
        Value::Number(1935.0)
    );
    assert_eq!(
        report(&mut model, "landscape:era-set"),
        Value::String(Arc::from("as-it-was"))
    );
    assert_eq!(
        report(&mut model, "landscape:eras-mixed?"),
        Value::Boolean(false)
    );
    assert_eq!(
        report(&mut model, "landscape:layer-era \"wind\""),
        Value::Number(1935.0)
    );
    assert_eq!(
        report(&mut model, "landscape:layer-era \"canals\""),
        Value::Number(1100.0)
    );
    assert_eq!(
        report(&mut model, "landscape:layer-basis \"wind\""),
        Value::String(Arc::from("analog"))
    );
    assert_eq!(
        report(&mut model, "landscape:layer-confidence \"wind\""),
        Value::Number(0.4)
    );
    let own = rows(&mut model);
    assert!(own.contains("5.2"), "{own}");
    // Another set before setup: the weather of 1925 on the land of 1935.
    run(&mut model, "landscape:use-era-set \"weather-1925\"");
    run(&mut model, "landscape:load-world");
    assert_eq!(
        report(&mut model, "landscape:era-set"),
        Value::String(Arc::from("weather-1925"))
    );
    assert_eq!(
        report(&mut model, "landscape:eras-mixed?"),
        Value::Boolean(true)
    );
    assert_eq!(
        report(&mut model, "landscape:layer-era \"weather\""),
        Value::Number(1925.0)
    );
    assert_eq!(
        report(&mut model, "landscape:layer-era \"land\""),
        Value::Number(1935.0)
    );
    assert_eq!(
        report(&mut model, "landscape:layer-basis \"wind\""),
        Value::String(Arc::from("observed"))
    );
    assert_eq!(
        report(&mut model, "landscape:layer-confidence \"wind\""),
        Value::Number(0.6)
    );
    let borrowed = rows(&mut model);
    assert!(
        borrowed.contains("4.4") && !borrowed.contains("5.2"),
        "{borrowed}"
    );
    // The land is the same file under both sets.
    run(&mut model, "landscape:apply-layer \"relief\" elev");
    assert_eq!(
        report(&mut model, "[ elev ] of patch 0 3"),
        Value::Number(300.0)
    );
    // A set whose variant is not in the folder is an error that names the file.
    run(&mut model, "landscape:use-era-set \"weather-1900\"");
    let message = error(&mut model, "show landscape:series \"wind\"");
    assert!(
        message.contains("data/series/1900/wind.csv") && message.contains("1900"),
        "{message}"
    );
    // A set the world doesn't have.
    let message = error(&mut model, "landscape:use-era-set \"as-it-wasnt\"");
    assert!(
        message.contains("as-it-was, weather-1900, weather-1925"),
        "{message}"
    );
    // Back to the TOML's set.
    run(&mut model, "landscape:use-era-set \"\"");
    assert_eq!(rows(&mut model), own);
}

#[test]
fn a_world_that_does_not_fit_or_was_changed_is_refused() {
    let folder = world_folder("landscape-refused");
    // The model's world is another size.
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let topology = Topology::new((0, 7), (0, 3), false, false).unwrap();
    let code = "extensions [ landscape ]\npatches-own [ elev ]";
    let mut model = Model::new(language(), &[code], &interface, topology, 0).unwrap();
    model.set_directory(&folder);
    let message = error(&mut model, "landscape:load-world");
    assert!(message.contains("resize-world 0 5 0 3"), "{message}");
    // A file that is not the one the TOML records.
    let toml = std::fs::read_to_string(folder.join("logos.toml")).unwrap();
    std::fs::write(
        folder.join("logos.toml"),
        toml.replace(
            "file = \"data/relief/elevation.asc\"\n",
            "file = \"data/relief/elevation.asc\"\nsha256 = \"00ff\"\n",
        ),
    )
    .unwrap();
    let mut model = world_model(&folder);
    let message = error(&mut model, "landscape:apply-layer \"relief\" elev");
    assert!(
        message.contains("not the file this world was made with") && message.contains("00ff"),
        "{message}"
    );
    // A layer the world doesn't have, and a series asked for as a value per patch.
    let message = error(&mut model, "landscape:apply-layer \"bedrock\" elev");
    assert!(message.contains("no layer \"bedrock\""), "{message}");
    let message = error(&mut model, "landscape:apply-layer \"wind\" elev");
    assert!(message.contains("landscape:series"), "{message}");
    // A folder with no world.
    let empty = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("landscape-no-world");
    let _ = std::fs::remove_dir_all(&empty);
    std::fs::create_dir_all(&empty).unwrap();
    let mut model = world_model(&empty);
    let message = error(&mut model, "landscape:load-world");
    assert!(message.contains("logos.toml"), "{message}");
}

// ---- Behavior of the binding that is held down --------------------------------------

#[test]
fn clear_all_empties_the_water_between_steps() {
    let Case {
        grid, elevation, ..
    } = synthetic::case("valley");
    let mut model = model_of(&grid);
    put(&mut model, "elev", &elevation);
    run(
        &mut model,
        "repeat 8 [ landscape:water-step elev depth 50 0 0.1 2 ]",
    );
    // A second setup: the patches' values go, and so do the flows the step kept.
    run(&mut model, "clear-all");
    put(&mut model, "elev", &elevation);
    let mut water = Water::new();
    let mut depth = vec![0.0; grid.len()];
    for step in 0..8 {
        water
            .step(&grid, &elevation, &mut depth, 50.0, 0.0, 0.1, 2.0)
            .unwrap();
        run(&mut model, "landscape:water-step elev depth 50 0 0.1 2");
        same(
            &format!("after clear-all, step {step}"),
            &get(&model, "depth"),
            &depth,
        );
    }
    // The settings stay: the cell size is still the grid's.
    assert_eq!(
        report(&mut model, "landscape:cell-size"),
        Value::Number(grid.cell_size())
    );
}

#[test]
fn a_patch_that_holds_no_number_keeps_what_it_holds() {
    let Case { grid, .. } = synthetic::case("valley");
    let mut model = model_of(&grid);
    run(
        &mut model,
        "ask patches [ set depth 0.01 set store 0.002 ] ask patch 3 3 [ set depth \"rock\" ]",
    );
    run(&mut model, "landscape:infiltrate depth store 5 600");
    assert_eq!(
        report(&mut model, "[ depth ] of patch 3 3"),
        Value::String(Arc::from("rock"))
    );
    assert_eq!(
        report(&mut model, "count patches with [ is-number? depth ]"),
        Value::Number((grid.len() - 1) as f64)
    );
}

#[test]
fn each_setting_reaches_its_own_field() {
    let Case {
        grid, elevation, ..
    } = synthetic::case("rough");
    let mut model = model_of(&grid);
    put(&mut model, "elev", &elevation);
    let (g, e) = (&grid, &elevation[..]);
    let accumulation = with(g, |o| hydro::flow_accumulation(g, e, Method::Mfd(5.0), o)).unwrap();
    put(&mut model, "a", &accumulation);
    // Stream power with every number different, so that two inputs in each other's place show.
    let stream = Erosion {
        law: erosion::Law::StreamPower {
            rain: 18.5,
            storm_seconds: 70_000.0,
            manning: Field::Even(0.04),
            m: Exponent::Fixed(1.4),
            n: Exponent::Fixed(1.1),
        },
        k: Field::Even(0.31),
        c: Field::Even(0.02),
        p: Field::Even(0.9),
        density: Field::Even(1300.0),
        storms: 17.0,
        peak: 0.07,
    };
    check(
        "stream power",
        &mut model,
        "landscape:stream-power elev a 0.31 0.02 0.9 18.5 17 70000 0.07 0.04 1.4 1.1 1300 out",
        with(g, |o| stream.net_change(g, e, &accumulation, o)),
    );
    // Every setting of the LandDyn step.
    let bedrock: Vec<f64> = elevation.iter().map(|z| z - 0.3).collect();
    put(&mut model, "b", &bedrock);
    let mut z = elevation.clone();
    let moved = erosion::landdyn_step(
        g,
        &mut z,
        &bedrock,
        &LandDyn {
            r: 4.0,
            k: Field::Even(0.4),
            c: Field::Even(0.01),
            density: Field::Even(1300.0),
            kappa: 0.8,
            kt: 0.0002,
            load_exponent: 1.4,
            rain: 18.0,
            storms: 22.0,
            storm_seconds: 80_000.0,
            speed: 1.2,
            cutoffs: [0.5, 2.0, 6.0],
            sheetwash: (1.1, 0.9),
            rills: (1.5, 1.2),
            limiter: false,
        },
        &erosion::Options {
            method: Method::Mfd(4.0),
            ..erosion::Options::default()
        },
        None,
    )
    .unwrap();
    let reported = report_step(
        &mut model,
        "landscape:erosion-step elev b [[\"method\" \"landdyn\"] [\"r\" 4] [\"k\" 0.4] [\"c\" 0.01] \
         [\"density\" 1300] [\"kappa\" 0.8] [\"kt\" 0.0002] [\"load-exponent\" 1.4] \
         [\"rain-mm\" 18] [\"storms\" 22] [\"storm-seconds\" 80000] [\"speed\" 1.2] \
         [\"cutoffs\" [0.5 2 6]] [\"sheetwash\" [1.1 0.9]] [\"rills\" [1.5 1.2]] \
         [\"limiter\" false] [\"flow\" [\"mfd\" 4]]]",
    );
    assert_eq!(numbers(&reported)[..2], [moved.eroded, moved.deposited]);
    same("landdyn, every setting", &get(&model, "elev"), &z);

    // Every setting of the walkers.
    let Case {
        grid, elevation, ..
    } = synthetic::case("pit");
    let mut model = model_of(&grid);
    put(&mut model, "elev", &elevation);
    run(&mut model, "random-seed 9");
    let mut draws = Draws(model_of(&grid));
    run(&mut draws.0, "random-seed 9");
    let settings = walkers::Settings {
        diffusion: 0.6,
        deep: 0.2,
        deep_factor: 3.0,
        per_cell: 2,
        release: 0.5,
        crowd: 12,
    };
    let mut flock = Walkers::new();
    let mut depth = vec![0.0; grid.len()];
    for step in 0..10 {
        flock
            .step(
                &grid, &elevation, &mut depth, 40.0, 1.0, 0.09, 3.0, &settings, &mut draws,
            )
            .unwrap();
        run(
            &mut model,
            "(landscape:water-step elev depth 40 1 0.09 3 [\"walkers\" [\"diffusion\" 0.6] \
             [\"deep\" 0.2] [\"deep-factor\" 3] [\"per-cell\" 2] [\"release\" 0.5] [\"crowd\" 12]])",
        );
        same(
            &format!("walkers, every setting, step {step}"),
            &get(&model, "depth"),
            &depth,
        );
    }

    // The wind's settings the first cases leave at their defaults.
    let case = synthetic::wind_case("barrier");
    let grid = &case.grid;
    let mut model = model_of(grid);
    put(&mut model, "b", &case.barrier);
    let factor: Vec<f64> = (0..grid.len())
        .map(|i| 0.8 + 0.01 * (i % 30) as f64)
        .collect();
    put(&mut model, "c", &factor);
    let length: Vec<f64> = (0..grid.len())
        .map(|i| 0.005 + 0.001 * (i % 7) as f64)
        .collect();
    put(&mut model, "d", &length);
    let mut surface = Surface::bare(60.0, 25.0, 15.0);
    surface.crust = Some(Field::Even(0.8));
    surface.silhouette = Field::Even(40.0);
    surface.residue_cover = Field::Even(12.0);
    surface.random_roughness = Field::Even(1.5);
    surface.snow = Field::Even(0.1);
    surface.ridge_height = Field::Even(6.0);
    surface.ridge_spacing = Field::Even(80.0);
    surface.ridge_angle = Field::Even(30.0);
    surface.wetness = Some(Field::Even(0.9));
    surface.shelter = Field::Even(0.05);
    surface.barriers = Some(Barriers {
        height: Field::Varied(&case.barrier),
        law: BarrierLaw::Linear {
            max_cut: 0.6,
            reach: 15.0,
        },
    });
    let mut weather = Weather::new(8.0, Rose::from_directions(&[250.0, 300.0]).unwrap().0, 20.0);
    weather.threshold = 4.5;
    weather.air_density = 1.1;
    weather.roughness_length = Field::Varied(&length);
    weather.heading_factor = Some(std::array::from_fn(|k| {
        if k == 6 {
            Field::Varied(&factor)
        } else {
            Field::Even(1.0 + 0.01 * k as f64)
        }
    }));
    let options = wind::Options {
        period_days: 7.0,
        ..wind::Options::default()
    };
    let mut loss = vec![0.0; grid.len()];
    let balance = wind::step(
        grid,
        &surface,
        &weather,
        &options,
        Outputs {
            loss: Some(&mut loss),
            ..Outputs::default()
        },
    )
    .unwrap();
    assert!(balance.eroded > 0.0);
    let reported = report_step(
        &mut model,
        "landscape:wind-step (list [\"law\" \"rweq\"] [\"sand\" 60] [\"silt\" 25] [\"clay\" 15] \
         [\"crust\" 0.8] [\"silhouette\" 40] [\"residue-cover\" 12] [\"random-roughness\" 1.5] \
         [\"snow\" 0.1] [\"ridge-height\" 6] [\"ridge-spacing\" 80] [\"ridge-angle\" 30] \
         [\"wetness\" 0.9] [\"shelter\" 0.05] [\"barrier-height\" \"b\"] \
         [\"barrier-law\" [\"linear\" 0.6 15]] [\"speed\" 8] \
         (list \"rose\" landscape:wind-rose-from [250 300]) [\"days\" 20] [\"threshold\" 4.5] \
         [\"air-density\" 1.1] [\"roughness-length\" \"d\"] \
         [\"heading-factors\" [1 1.01 1.02 1.03 1.04 1.05 \"c\" 1.07]] [\"period-days\" 7] \
         [\"edge\" \"open\"] [\"loss\" \"out\"])",
    );
    same(
        "wind, the other settings",
        &numbers(&reported),
        &balance.report(),
    );
    same("wind, the other settings", &get(&model, "out"), &loss);
}

#[test]
fn settings_that_fit_nothing_are_refused_before_anything_moves() {
    let Case {
        grid, elevation, ..
    } = synthetic::case("rough");
    let mut model = model_of(&grid);
    put(&mut model, "elev", &elevation);
    run(&mut model, "ask patches [ set out 7 ]");
    let wind = "[\"sand\" 50] [\"silt\" 30] [\"clay\" 20] [\"speed\" 9] [\"days\" 15] \
                [\"rose\" [1 0 0 0 0 0 0 0]] [\"loss\" \"out\"]";
    let cases = [
        // A misspelled name in the wind's settings.
        (
            format!("landscape:wind-step [{wind} [\"fine-shar\" 0.3]]"),
            "have no \"fine-shar\"",
        ),
        // The shear stress equation has no m.
        (
            "landscape:erosion-step elev b [[\"equation\" \"shear-stress\"] [\"k\" 0.3] \
             [\"c\" 0.01] [\"density\" 1200] [\"rain-mm\" 20] [\"storms\" 20] \
             [\"storm-seconds\" 3600] [\"peak\" 0.05] [\"m\" 1.5]]"
                .to_string(),
            "have no \"m\"",
        ),
        // A law of barriers with no barriers.
        (
            format!("landscape:wind-step [{wind} [\"barrier-law\" [\"linear\" 0.5 20]]]"),
            "needs \"barrier-height\"",
        ),
        // More than one method.
        (
            "(landscape:water-step elev depth 50 0 0.1 2 \"inertial\" \"walkers\")".to_string(),
            "one method",
        ),
    ];
    for (commands, part) in &cases {
        let message = error(&mut model, commands);
        assert!(message.contains(part), "{commands}\n  says: {message}");
    }
    // Nothing was written by a step that was refused.
    assert_eq!(get(&model, "out"), vec![7.0; grid.len()]);
    same("the elevation", &get(&model, "elev"), &elevation);
    // The Chepil law needs no texture.
    run(
        &mut model,
        "landscape:wind-step [[\"law\" \"chepil-weq\"] [\"erodibility-index\" 86] \
         [\"speed\" 6] [\"days\" 30] [\"rose\" [0 0 1 0 0 0 0 0]] [\"pe-index\" 20] \
         [\"loss\" \"out\"]]",
    );
    assert!(get(&model, "out").iter().all(|&loss| loss > 0.0));
}

#[test]
fn a_variant_by_its_folder_and_a_world_without_eras() {
    let folder = world_folder("landscape-variants");
    // A second series whose other era's file is found by its folder alone.
    std::fs::write(
        folder.join("data/series/rain.csv"),
        "month,mm\n1,10\n2,12\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("data/series/1925/rain.csv"),
        "month,mm\n1,30\n2,31\n",
    )
    .unwrap();
    let toml = std::fs::read_to_string(folder.join("logos.toml")).unwrap();
    std::fs::write(
        folder.join("logos.toml"),
        format!(
            "{}\n[landscape.layers.rain]\nkind = \"series\"\ngroup = \"weather\"\nfile = \
             \"data/series/rain.csv\"\nbasis = \"observed\"\nconfidence = 0.9\n\n\
             [landscape.era_sets.rain-alone]\nrain = 1925\n",
            toml.replace("weather = [\"wind\"]", "weather = [\"wind\", \"rain\"]")
        ),
    )
    .unwrap();
    let mut model = world_model(&folder);
    let rain = |model: &mut Model| format!("{:?}", report(model, "landscape:series \"rain\""));
    assert!(rain(&mut model).contains("12"));
    assert_eq!(
        report(&mut model, "landscape:layer-confidence \"rain\""),
        Value::Number(0.9)
    );
    run(&mut model, "landscape:use-era-set \"weather-1925\"");
    assert!(rain(&mut model).contains("31"));
    // The other era's file has no basis or confidence on record: the layer's own are not its.
    assert_eq!(
        report(&mut model, "landscape:layer-basis \"rain\""),
        Value::String(Arc::from(""))
    );
    let message = error(&mut model, "show landscape:layer-confidence \"rain\"");
    assert!(message.contains("records no confidence"), "{message}");
    // A set that names one layer leaves the others of its group as they are.
    run(&mut model, "landscape:use-era-set \"rain-alone\"");
    assert!(rain(&mut model).contains("31"));
    assert_eq!(
        report(&mut model, "landscape:layer-era \"wind\""),
        Value::Number(1935.0)
    );
    assert!(format!("{:?}", report(&mut model, "landscape:series \"wind\"")).contains("5.2"));

    // A world with no era anywhere: an era set still never loads the undated file as that era.
    let undated = toml
        .replace("era = 1935\n", "")
        .replace("era = 1100\n", "")
        .replace("era_set = \"as-it-was\"\n", "era_set = \"weather-1900\"\n");
    assert!(!undated.contains("\nera = "));
    std::fs::write(folder.join("logos.toml"), undated).unwrap();
    let mut model = world_model(&folder);
    let message = error(&mut model, "show landscape:series \"wind\"");
    assert!(message.contains("data/series/1900/wind.csv"), "{message}");
    let message = error(&mut model, "show landscape:world-era");
    assert!(message.contains("no era"), "{message}");
}

#[test]
fn a_logos_toml_with_a_wrong_value_is_refused_by_its_key() {
    let folder = world_folder("landscape-wrong-values");
    let good = std::fs::read_to_string(folder.join("logos.toml")).unwrap();
    let cases = [
        (
            "era = 1935\n",
            "era = \"1935\"\n",
            "[landscape.world] era is a number",
        ),
        (
            "confidence = 0.8\n",
            "confidence = 80\n",
            "[landscape.layers.relief] confidence is a number from 0 to 1",
        ),
        (
            "file = \"data/relief/elevation.asc\"\n",
            "file = \"../elevation.asc\"\n",
            "names a file in the model's folder",
        ),
        (
            "uses = [\"relief\", \"sand\", \"wind\"]\n",
            "uses = [\"relief\", \"bedrock\"]\n",
            "uses names \"bedrock\"",
        ),
        ("width = 6\n", "width = 6.5\n", "whole number of patches"),
        (
            "land = 1935\n\n[landscape.era_sets.weather-1925]",
            "land = true\n\n[landscape.era_sets.weather-1925]",
            "[landscape.era_sets.as-it-was] land is a number",
        ),
    ];
    for (from, to, part) in cases {
        assert_eq!(good.matches(from).count(), 1, "{from}");
        std::fs::write(folder.join("logos.toml"), good.replace(from, to)).unwrap();
        let mut model = world_model(&folder);
        let message = error(&mut model, "landscape:load-world");
        assert!(message.contains(part), "{to}\n  says: {message}");
    }
    // Lines in longitude and latitude touch no patch of a world in meters: refused.
    std::fs::write(folder.join("logos.toml"), &good).unwrap();
    std::fs::write(
        folder.join("data/canals.geojson"),
        "{\"type\":\"FeatureCollection\",\"features\":[{\"type\":\"Feature\",\"properties\":\
         {\"confidence\":0.3},\"geometry\":{\"type\":\"LineString\",\"coordinates\":\
         [[-112.0,33.4],[-111.9,33.5]]}}]}",
    )
    .unwrap();
    let mut model = world_model(&folder);
    let message = error(&mut model, "landscape:apply-layer \"canals\" canal");
    assert!(
        message.contains("none of its lines crosses the world"),
        "{message}"
    );
}

#[test]
fn a_patch_table_is_placed_by_the_worlds_own_corner() {
    let folder = world_folder("landscape-corner");
    let toml = std::fs::read_to_string(folder.join("logos.toml")).unwrap();
    std::fs::write(
        folder.join("logos.toml"),
        toml.replace(
            "height = 4\n",
            "height = 4\nmin_pxcor = -2\nmin_pycor = -1\n",
        ),
    )
    .unwrap();
    let mut table = String::from("pxcor,pycor,sand,soil\n");
    for y in -1..3 {
        for x in -2..4 {
            table.push_str(&format!("{x},{y},{},loam\n", 100 * (y + 1) + (x + 2)));
        }
    }
    std::fs::write(folder.join("data/soils.csv"), table).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let topology = Topology::new((-2, 3), (-1, 2), false, false).unwrap();
    let code = "extensions [ landscape ]\npatches-own [ elev sand soil canal ]";
    let mut model = Model::new(language(), &[code], &interface, topology, 0).unwrap();
    model.set_directory(&folder);
    run(&mut model, "landscape:load-world");
    run(&mut model, "landscape:apply-layer \"sand\" sand");
    assert_eq!(
        report(&mut model, "[ sand ] of patch -2 -1"),
        Value::Number(0.0)
    );
    assert_eq!(
        report(&mut model, "[ sand ] of patch 3 2"),
        Value::Number(305.0)
    );
    assert_eq!(
        report(&mut model, "[ sand ] of patch 0 0"),
        Value::Number(102.0)
    );
    // The grid's first row is the world's top row.
    run(&mut model, "landscape:apply-layer \"relief\" elev");
    assert_eq!(
        report(&mut model, "[ elev ] of patch -2 2"),
        Value::Number(300.0)
    );
    assert_eq!(
        report(&mut model, "[ elev ] of patch 2 -1"),
        Value::Number(334.0)
    );
}

// ---- Reporters only read ------------------------------------------------------

/// Everything a model can see of its patches, and how many agents there are.
fn seen(model: &mut Model, variables: &str) -> String {
    format!(
        "{:?} {:?}",
        report(
            model,
            &format!("map [ p -> [ (list {variables}) ] of p ] sort patches")
        ),
        report(model, "(list count turtles count links)")
    )
}

/// The ways a model asks a reporter again and again: a monitor, a plot pen, `map`, `of`, `with`
/// and `sort-by` each run it as often as they like.
fn asked_again_and_again(reporter: &str) -> Vec<String> {
    vec![
        format!("map [ i -> {reporter} ] range 60"),
        format!("[ {reporter} ] of patches"),
        format!(
            "count patches with [ is-list? {reporter} or is-number? {reporter} or              is-agentset? {reporter} or is-boolean? {reporter} or is-string? {reporter} ]"
        ),
        format!("sort-by [ [x1 x2] -> true ] (map [ i -> {reporter} ] range 10)"),
    ]
}

/// The next random number after asking in all those ways: NetLogo's own `of` and `with` shuffle
/// agents and so draw numbers, so a reporter is held to drawing the same as the number 0 does.
fn next_random_after(model: &mut Model, reporter: &str) -> Value {
    run(model, "random-seed 7");
    for asked in asked_again_and_again(reporter) {
        report(model, &asked);
    }
    report(model, "random-float 1")
}

/// Asks the reporters again and again and says what the model could see change: the patches,
/// the agents, the random numbers.
fn ask_many_times(model: &mut Model, variables: &str, reporters: &[&str]) {
    let before = seen(model, variables);
    // The extension's own settings and what its steps kept.
    let extension = "(list landscape:info landscape:last-water-lost landscape:last-erosion landscape:last-wind)";
    let extension_before = report(model, extension);
    for reporter in reporters {
        let answer = report(model, reporter);
        for asked in asked_again_and_again(reporter) {
            report(model, &asked);
        }
        // The same answer every time.
        assert_eq!(report(model, reporter), answer, "{reporter}");
        assert_eq!(
            next_random_after(model, reporter),
            next_random_after(model, "0"),
            "{reporter} drew random numbers"
        );
    }
    assert_eq!(
        report(model, extension),
        extension_before,
        "{reporters:?} changed the extension's settings"
    );
    assert_eq!(
        seen(model, variables),
        before,
        "{reporters:?} changed what the model can see"
    );
}

const LAST_REPORTERS: &[&str] = &[
    "landscape:last-water-lost",
    "landscape:last-erosion",
    "landscape:last-wind",
];

const GRID_REPORTERS: &[&str] = &[
    "landscape:cell-size",
    "landscape:info",
    "landscape:catchment elev patch 12 4",
    "landscape:cost-path a patch 12 4",
    "landscape:viewshed elev patch 12 4 1.7 0 80",
    "landscape:visible? elev patch 12 4 patch 3 3 1.7 0",
    "landscape:stable-dt depth 5",
    "landscape:wind-rose-from [250 300 10]",
];

const WORLD_REPORTERS: &[&str] = &[
    "landscape:cell-size",
    "landscape:layers",
    "landscape:era-set",
    "landscape:world-era",
    "landscape:eras-mixed?",
    "landscape:layer-era \"wind\"",
    "landscape:layer-basis \"relief\"",
    "landscape:layer-confidence \"relief\"",
    "landscape:series \"wind\"",
    "landscape:series-years \"wind\"",
    "landscape:series-total \"wind\" 1",
    "landscape:layer-lines \"canals\"",
    "landscape:layer-property \"canals\" \"canal_id\"",
];

/// Every reporter of the specification is asked in the purity tests: the lists above are not
/// kept by hand against it.
#[test]
fn every_reporter_of_the_specification_is_in_the_purity_tests() {
    let text = std::fs::read_to_string(repository().join("landscape/primitives.toml")).unwrap();
    let file: toml::Table = text.parse().unwrap();
    let mut specified: Vec<String> = file["primitive"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["kind"].as_str() == Some("reporter"))
        .map(|p| p["name"].as_str().unwrap().to_string())
        .collect();
    specified.sort();
    let mut asked: Vec<String> = LAST_REPORTERS
        .iter()
        .chain(GRID_REPORTERS)
        .chain(WORLD_REPORTERS)
        .map(|r| r.split(' ').next().unwrap().to_string())
        .collect();
    asked.sort();
    asked.dedup();
    assert_eq!(asked, specified);
}

#[test]
fn the_steps_are_commands_and_what_they_kept_is_read_without_effects() {
    let Case {
        grid, elevation, ..
    } = synthetic::case("valley");
    let mut model = model_of(&grid);
    put(&mut model, "elev", &elevation);
    let zeros = |n: usize| Value::list(vec![Value::Number(0.0); n]);
    // Before a step: nothing was reported.
    assert_eq!(
        report(&mut model, "landscape:last-water-lost"),
        Value::Number(0.0)
    );
    assert_eq!(report(&mut model, "landscape:last-erosion"), zeros(7));
    assert_eq!(report(&mut model, "landscape:last-wind"), zeros(6));
    // A reporter that moves water is not a form of it: it does not compile as one.
    let message = error(
        &mut model,
        "show landscape:water-step elev depth 50 0 0.1 2",
    );
    // It is refused when the code is read, not run: the command takes no place where an input
    // is expected.
    assert!(
        message.contains("SHOW expected 1 input") && !message.starts_with("Extension exception"),
        "{message}"
    );
    // Run the three steps, then ask what they kept many times.
    run(
        &mut model,
        "repeat 40 [ landscape:water-step elev depth 100 0 0.1 5 ]",
    );
    run(&mut model, "ask patches [ set b elev - 0.2 set c 0.01 ]");
    run(
        &mut model,
        "landscape:erosion-step elev b [[\"equation\" \"usped\"] [\"r\" 4.54] [\"k\" 0.42] \
         [\"c\" \"c\"] [\"density\" 1250] [\"m\" 1]]",
    );
    run(
        &mut model,
        "landscape:wind-step [[\"law\" \"chepil-weq\"] [\"erodibility-index\" 86] [\"speed\" 6] \
         [\"days\" 30] [\"rose\" [0 0 1 0 0 0 0 0]] [\"pe-index\" 20] [\"loss\" \"out\"]]",
    );
    let lost = report(&mut model, "landscape:last-water-lost");
    let erosion = report(&mut model, "landscape:last-erosion");
    let wind = report(&mut model, "landscape:last-wind");
    assert!(matches!(lost, Value::Number(x) if x > 0.0), "{lost:?}");
    assert!(numbers(&erosion)[0] > 0.0, "{erosion:?}");
    assert!(numbers(&wind)[1] > 0.0, "{wind:?}");
    ask_many_times(&mut model, VARIABLES, LAST_REPORTERS);
    // What they kept is what they kept.
    assert_eq!(report(&mut model, "landscape:last-water-lost"), lost);
    assert_eq!(report(&mut model, "landscape:last-erosion"), erosion);
    assert_eq!(report(&mut model, "landscape:last-wind"), wind);
    // A step that does not complete leaves nothing to report: zeros, not the step before.
    for bad in [
        "landscape:erosion-step elev b [[\"equation\" \"rusle\"]]",
        "(landscape:water-step elev depth 50 0 0.1 2 \"waders\")",
        "landscape:wind-step [[\"speed\" 6]]",
    ] {
        error(&mut model, bad);
    }
    assert_eq!(
        report(&mut model, "landscape:last-water-lost"),
        Value::Number(0.0)
    );
    assert_eq!(report(&mut model, "landscape:last-erosion"), zeros(7));
    assert_eq!(report(&mut model, "landscape:last-wind"), zeros(6));
    // clear-all drops them with the rest of the extension's water.
    run(
        &mut model,
        "repeat 40 [ landscape:water-step elev depth 100 0 0.1 5 ]",
    );
    assert!(matches!(report(&mut model, "landscape:last-water-lost"), Value::Number(x) if x > 0.0));
    run(&mut model, "clear-all");
    assert_eq!(
        report(&mut model, "landscape:last-water-lost"),
        Value::Number(0.0)
    );
    assert_eq!(report(&mut model, "landscape:last-erosion"), zeros(7));
    assert_eq!(report(&mut model, "landscape:last-wind"), zeros(6));
}

#[test]
fn the_reporters_that_read_the_grid_change_nothing() {
    let Case {
        grid, elevation, ..
    } = synthetic::case("rough");
    let mut model = model_of(&grid);
    put(&mut model, "elev", &elevation);
    run(&mut model, "ask patches [ set depth 0.01 ]");
    run(
        &mut model,
        "landscape:cost-distance elev (patch-set patch 3 3) a",
    );
    run(
        &mut model,
        "landscape:set-outlets (patch-set patch 2 2 patch 5 5)",
    );
    ask_many_times(&mut model, VARIABLES, GRID_REPORTERS);
}

#[test]
fn outlets_marked_for_another_size_of_world_are_stale_for_reporters_too() {
    let Case { grid, .. } = synthetic::case("valley");
    let mut model = model_of(&grid);
    let outlets = |model: &mut Model| {
        report(model, "item 1 item 6 landscape:info")
            .as_number()
            .unwrap()
    };
    run(
        &mut model,
        "landscape:set-outlets (patch-set patch 2 2 patch 5 5)",
    );
    assert_eq!(outlets(&mut model), 2.0);
    // Cells are numbered for the world's size: in another one the two are somebody else's.
    run(&mut model, "resize-world 0 11 0 9");
    assert_eq!(outlets(&mut model), 0.0);
    run(&mut model, "landscape:set-outlets (patch-set patch 1 1)");
    assert_eq!(outlets(&mut model), 1.0);
}

#[test]
fn the_reporters_that_read_the_world_folder_change_nothing_and_keep_what_they_read() {
    let folder = world_folder("landscape-reporters-read");
    let mut model = world_model(&folder);
    run(&mut model, "landscape:load-world");
    ask_many_times(&mut model, "elev sand soil canal", WORLD_REPORTERS);
    // The folder was read once and kept: a change to logos.toml is not seen until the model
    // loads the world again (or clears all).
    let name = report(&mut model, "landscape:era-set");
    let toml = std::fs::read_to_string(folder.join("logos.toml")).unwrap();
    std::fs::write(
        folder.join("logos.toml"),
        toml.replace("era_set = \"as-it-was\"", "era_set = \"weather-1925\""),
    )
    .unwrap();
    assert_eq!(report(&mut model, "landscape:era-set"), name);
    run(&mut model, "landscape:load-world");
    assert_eq!(
        report(&mut model, "landscape:era-set"),
        Value::String(Arc::from("weather-1925"))
    );
}

#[test]
fn a_series_reports_the_value_of_a_year_and_a_missing_month_is_an_error_not_a_zero() {
    let folder = world_folder("landscape-year-values");
    let mut csv = String::from("date,value\n");
    for year in [1990, 1991] {
        for month in 1..=12 {
            let value = if year == 1991 && month == 5 {
                "-9999".to_string()
            } else {
                format!("{}.5", month)
            };
            csv.push_str(&format!("{year}-{month:02},{value}\n"));
        }
    }
    std::fs::write(folder.join("data/series/rain-monthly.csv"), csv).unwrap();
    let toml = std::fs::read_to_string(folder.join("logos.toml")).unwrap();
    std::fs::write(
        folder.join("logos.toml"),
        format!(
            "{toml}\n[landscape.layers.rain]\nkind = \"series\"\nfile = \
             \"data/series/rain-monthly.csv\"\n"
        ),
    )
    .unwrap();
    let mut model = world_model(&folder);
    assert_eq!(
        report(&mut model, "landscape:series-years \"rain\""),
        Value::list(vec![Value::Number(1990.0), Value::Number(1991.0)])
    );
    assert_eq!(
        report(&mut model, "landscape:series-total \"rain\" 1990"),
        Value::Number(84.0)
    );
    let message = error(&mut model, "show landscape:series-total \"rain\" 1991");
    assert!(
        message.contains("1991-05 has no value recorded"),
        "{message}"
    );
    let message = error(&mut model, "show landscape:series-total \"rain\" 1989");
    assert!(message.contains("covers 1990 to 1991"), "{message}");
}

/// The model-side half of the rain (`rain.nls`, which Logos generates): the rain of a year is
/// in the patch variable `rain`, year by year, for five years, and a year past the series is an
/// error that says what the series covers.
#[test]
fn a_model_runs_five_years_on_the_fetched_rain() {
    let folder = world_folder("landscape-rain-model");
    let mut csv = String::from("date,value\n");
    for year in 1990..=1994 {
        for month in 1..=12 {
            csv.push_str(&format!(
                "{year}-{month:02},{}\n",
                (year - 1980) * 10 + month
            ));
        }
    }
    std::fs::write(folder.join("data/series/rain-monthly.csv"), csv).unwrap();
    let toml = std::fs::read_to_string(folder.join("logos.toml")).unwrap();
    std::fs::write(
        folder.join("logos.toml"),
        format!(
            "{toml}\n[landscape.layers.rain]\nkind = \"series\"\nfile = \
             \"data/series/rain-monthly.csv\"\n"
        ),
    )
    .unwrap();
    let nls = include_str!("../../logos-capabilities/src/rain.nls.txt");
    let code = format!(
        "globals [ seen ]\npatches-own [ elev sand soil canal rain ]\n\
         to setup\n  set seen []\n  reset-ticks\nend\n\
         to go\n  logos-set-rain (logos-rain-first-year + ticks)\n  \
         set seen lput [rain] of patch 0 0 seen\n  tick\nend\n{nls}"
    );
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let topology = Topology::new((0, 5), (0, 3), false, false).unwrap();
    let mut model = Model::new(language(), &[&code], &interface, topology, 0).unwrap();
    model.set_directory(&folder);
    run(&mut model, "setup");
    for _ in 0..5 {
        run(&mut model, "go");
    }
    // A year's rain is the sum of its twelve months: 12 * 10 * (year - 1980) + 78.
    let expected: Vec<Value> = (1990..=1994)
        .map(|y| Value::Number(f64::from(120 * (y - 1980) + 78)))
        .collect();
    assert_eq!(report(&mut model, "seen"), Value::list(expected));
    assert_eq!(
        report(&mut model, "[rain] of patch 5 3"),
        Value::Number(f64::from(120 * 14 + 78))
    );
    let message = error(&mut model, "go");
    assert!(message.contains("covers 1990 to 1994"), "{message}");
}
