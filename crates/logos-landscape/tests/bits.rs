//! The exact bits of every primitive's result on every test grid, as one number per primitive.
//!
//! Other implementations (the Java extension, a GPU's exact mode) are to give these same bits.
//! The test holds the Rust implementation to itself: on every platform (the arithmetic uses no platform
//! math library), and across changes that are not meant to change results. A change that is
//! meant to (a new rule in the specification) updates the numbers here, on purpose: run with
//! `LOGOS_LANDSCAPE_PRINT_BITS=1` and `--nocapture` to print the table.

mod common;

use common::{all_cases, bits, blank};
use logos_landscape::erosion::{self, Erosion, Exponent, LandDyn, Law, Options};
use logos_landscape::hydro::{self, Method};
use logos_landscape::terrain::{self, Curvature};
use logos_landscape::walkers::{Settings, SplitMix, Walkers};
use logos_landscape::water::{self, Water};
use logos_landscape::{Error, Field, Grid, cost, view};

type Run = fn(&Grid, &[f64], &mut [f64]) -> Result<(), Error>;

const RUNS: &[(&str, Run)] = &[
    ("slope", terrain::slope),
    ("aspect", terrain::aspect),
    ("curvature profile", |g, z, o| {
        terrain::curvature(g, z, Curvature::Profile, o)
    }),
    ("curvature plan", |g, z, o| {
        terrain::curvature(g, z, Curvature::Plan, o)
    }),
    ("curvature tangential", |g, z, o| {
        terrain::curvature(g, z, Curvature::Tangential, o)
    }),
    ("hillshade", |g, z, o| {
        terrain::hillshade(g, z, 315.0, 45.0, o)
    }),
    ("fill-depressions", hydro::fill_depressions),
    ("flow-direction", hydro::flow_direction),
    ("flow-accumulation d8", |g, z, o| {
        hydro::flow_accumulation(g, z, Method::D8, o)
    }),
    ("flow-accumulation mfd 5", |g, z, o| {
        hydro::flow_accumulation(g, z, Method::Mfd(5.0), o)
    }),
    ("flow-accumulation mfd 1.1", |g, z, o| {
        hydro::flow_accumulation(g, z, Method::Mfd(1.1), o)
    }),
    ("basins", hydro::basins),
    ("wetness-index", |g, z, o| {
        let mut accumulation = vec![0.0; g.len()];
        let mut slope = vec![0.0; g.len()];
        hydro::flow_accumulation(g, z, Method::Mfd(5.0), &mut accumulation)?;
        terrain::slope(g, z, &mut slope)?;
        terrain::wetness_index(g, &accumulation, &slope, o)
    }),
    ("flow-accumulation-weighted", |g, z, o| {
        // The elevation itself as the weight.
        hydro::flow_accumulation_weighted(g, z, Method::Mfd(2.0), z, o)
    }),
    // The elevation itself as the cost (every test grid's is positive).
    ("cost-distance", |g, z, o| {
        cost::cost_distance(g, z, &[30, 200], o)
    }),
    ("walking-time", |g, z, o| {
        cost::walking_time(g, z, &[30, 200], o)
    }),
    ("cost-path", |g, z, o| {
        // The place of each cell on the path from the last cell: 1, 2, 3, ..., 0 off the path.
        let mut surface = vec![0.0; g.len()];
        cost::walking_time(g, z, &[30, 200], &mut surface)?;
        o.fill(0.0);
        for (n, cell) in cost::cost_path(g, &surface, g.len() - 1)?
            .into_iter()
            .enumerate()
        {
            o[cell] = (n + 1) as f64;
        }
        Ok(())
    }),
    ("water-step", |g, z, o| {
        // The depth after 40 steps of rain with some infiltration.
        o.fill(0.0);
        let mut water = Water::new();
        for _ in 0..40 {
            let dt = water::stable_dt(g, o, 4.0)?;
            water.step(g, z, o, 75.0, 10.0, 0.06, dt)?;
        }
        Ok(())
    }),
    ("discharge", |g, z, o| {
        let mut depth = vec![0.0; g.len()];
        let mut water = Water::new();
        for _ in 0..40 {
            water.step(g, z, &mut depth, 75.0, 0.0, 0.06, 3.0)?;
        }
        water.discharge(g, o)
    }),
    ("infiltrate", |g, z, o| {
        // A tenth of the elevation as the water, a hundredth as the room in the soil.
        let mut room: Vec<f64> = z
            .iter()
            .map(|&v| if g.is_missing(v) { v } else { v / 100.0 })
            .collect();
        for (slot, &v) in o.iter_mut().zip(z) {
            *slot = if g.is_missing(v) { g.nodata } else { v / 10.0 };
        }
        water::infiltrate(g, o, &mut room, 7200.0, 1000.0)?;
        Ok(())
    }),
    ("runoff-curve-number", |g, z, o| {
        // The elevation as the storm's rain in mm, on a curve number of 77.
        water::runoff_curve_number(g, z, 77.0, o)
    }),
    ("flow-accumulation least-cost 5", |g, z, o| {
        hydro::flow_accumulation(g, z, Method::LeastCost(5.0), o)
    }),
    ("stream-power", |g, z, o| {
        let mut accumulation = vec![0.0; g.len()];
        hydro::flow_accumulation(g, z, Method::LeastCost(5.0), &mut accumulation)?;
        yearly(Law::StreamPower {
            rain: 100.0,
            storm_seconds: 86_400.0,
            manning: Field::Even(0.03),
            m: Exponent::M,
            n: Exponent::N,
        })
        .net_change(g, z, &accumulation, o)
    }),
    ("usped", |g, z, o| {
        let mut accumulation = vec![0.0; g.len()];
        hydro::flow_accumulation(g, z, Method::LeastCost(5.0), &mut accumulation)?;
        yearly(Law::Usped {
            r: Field::Even(720.0),
            m: Exponent::M,
            n: Exponent::N,
        })
        .net_change(g, z, &accumulation, o)
    }),
    ("hillslope-diffusion", |g, z, o| {
        erosion::hillslope_diffusion(g, z, 0.02, 50.0, o)
    }),
    ("erosion-step", |g, z, o| {
        // The elevation after three years on half a meter of soil.
        o.copy_from_slice(z);
        let rock: Vec<f64> = z
            .iter()
            .map(|&v| if g.is_missing(v) { v } else { v - 0.5 })
            .collect();
        let shear = yearly(Law::ShearStress {
            rain: 100.0,
            storm_seconds: 86_400.0,
            n: Exponent::N,
        });
        for _ in 0..3 {
            erosion::erosion_step(g, o, &rock, &shear, &Options::default(), None)?;
        }
        Ok(())
    }),
    ("water-step walkers", |g, z, o| {
        // The depth after 12 steps of rain by the walker method, seed 2026.
        o.fill(0.0);
        let mut walkers = Walkers::new();
        let mut random = SplitMix(2026);
        let settings = Settings {
            crowd: 6,
            ..Settings::default()
        };
        for _ in 0..12 {
            walkers.step(g, z, o, 75.0, 10.0, 0.06, 4.0, &settings, &mut random)?;
        }
        Ok(())
    }),
    ("erosion-step landdyn", |g, z, o| {
        // The elevation after three LandDyn years on half a meter of soil, with the cover
        // factor and the flow share changing from cell to cell.
        o.copy_from_slice(z);
        let rock: Vec<f64> = z
            .iter()
            .map(|&v| if g.is_missing(v) { v } else { v - 0.5 })
            .collect();
        let cover: Vec<f64> = (0..g.len())
            .map(|i| if i % 3 == 0 { 0.1 } else { 0.005 })
            .collect();
        let shares: Vec<f64> = (0..g.len())
            .map(|i| if i % 3 == 0 { 97.0 } else { 9.0 })
            .collect();
        let settings = LandDyn {
            c: Field::Varied(&cover),
            cutoffs: [0.65, 2.25, 7.0],
            ..LandDyn::default()
        };
        let options = Options {
            flow_share: Field::Varied(&shares),
            ..Options::default()
        };
        for _ in 0..3 {
            erosion::landdyn_step(g, o, &rock, &settings, &options, None)?;
        }
        Ok(())
    }),
    ("viewshed", |g, z, o| {
        // 1 where seen from a cell near the middle, 0 elsewhere.
        o.fill(0.0);
        for cell in view::viewshed(g, z, g.len() / 2 + 5, 1.75, 0.5, 400.0)? {
            o[cell] = 1.0;
        }
        Ok(())
    }),
];

/// The MedLand-GRASS example's soil and climate, with a transport law.
fn yearly(law: Law) -> Erosion {
    Erosion {
        law,
        k: Field::Even(0.3),
        c: Field::Even(0.05),
        p: Field::Even(1.0),
        density: Field::Even(1218.4),
        storms: 20.0,
        peak: 0.05,
    }
}

const EXPECTED: &[(&str, u64)] = &[
    ("slope", 0xf6879717e6f4efcb),
    ("aspect", 0x9a2a2222db3096c0),
    ("curvature profile", 0x216524e378873d23),
    ("curvature plan", 0xbe460b323edfbb8d),
    ("curvature tangential", 0x732926d3db442846),
    ("hillshade", 0x103cce7eca54ec58),
    ("fill-depressions", 0x1a27ab375dda0659),
    ("flow-direction", 0x3ae81142081506bc),
    ("flow-accumulation d8", 0x9121ed93d4358743),
    ("flow-accumulation mfd 5", 0xe480bbf593e30bfa),
    ("flow-accumulation mfd 1.1", 0x574911585442a6fd),
    ("basins", 0xdb29e3d4fa496c2f),
    ("wetness-index", 0xede520425941f0e5),
    ("flow-accumulation-weighted", 0x9305a02d5ce0e1c0),
    ("cost-distance", 0x34f855c6170d083f),
    ("walking-time", 0xbab705e8ebbfad83),
    ("cost-path", 0xce966f5cc3f2ed52),
    ("water-step", 0x34700cea662a0852),
    ("discharge", 0xb27c778ba6748627),
    ("infiltrate", 0x12c4ff07deb5d77f),
    ("runoff-curve-number", 0x9928f9d504aa38c5),
    ("flow-accumulation least-cost 5", 0x69306547822c3fb3),
    ("stream-power", 0x0b217d9af0171682),
    ("usped", 0xd27a30e73fa20de5),
    ("hillslope-diffusion", 0x13715263b9dd03e9),
    ("erosion-step", 0xc92d88ea41f6c5ae),
    ("water-step walkers", 0x93ea79fff3f8c2fa),
    ("erosion-step landdyn", 0xf6eb510ec9013380),
    ("viewshed", 0x5fcfc56cd56f0d58),
];

#[test]
fn every_primitive_gives_its_recorded_bits() {
    let cases = all_cases();
    let mut found = Vec::new();
    for (name, run) in RUNS {
        // One number for the primitive: each grid's result, then the result on its filled
        // surface, one after the other.
        let mut all = Vec::new();
        for case in &cases {
            let mut out = blank(&case.grid);
            run(&case.grid, &case.elevation, &mut out).unwrap();
            all.extend_from_slice(&out);
            let mut filled = blank(&case.grid);
            hydro::fill_depressions(&case.grid, &case.elevation, &mut filled).unwrap();
            run(&case.grid, &filled, &mut out).unwrap();
            all.extend_from_slice(&out);
        }
        found.push((*name, bits(&all)));
    }
    if std::env::var_os("LOGOS_LANDSCAPE_PRINT_BITS").is_some() {
        for (name, hash) in &found {
            println!("    (\"{name}\", 0x{hash:016x}),");
        }
    }
    assert_eq!(
        found.len(),
        EXPECTED.len(),
        "a primitive has no recorded bits"
    );
    for ((name, hash), (expected_name, expected)) in found.iter().zip(EXPECTED) {
        assert_eq!(name, expected_name);
        assert!(
            hash == expected,
            "{name}: the bits changed (0x{hash:016x}, recorded 0x{expected:016x})"
        );
    }
}
