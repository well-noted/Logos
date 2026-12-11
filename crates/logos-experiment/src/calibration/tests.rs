use super::*;

/// A stochastic model with known truth a = 3, b = 0.4: two metrics that pin both down.
fn simulate(p: &[f64], noise: &mut Rng) -> Vec<f64> {
    vec![
        2.0 * p[0] + 10.0 * p[1] + 0.1 * noise.normal(),
        p[0] - 5.0 * p[1] + 0.1 * noise.normal(),
    ]
}

fn spec(method: Method) -> Spec {
    Spec {
        method,
        parameters: vec![
            Parameter {
                name: "a".into(),
                min: 0.0,
                max: 10.0,
            },
            Parameter {
                name: "b".into(),
                min: 0.0,
                max: 1.0,
            },
        ],
        targets: vec![
            Target {
                metric: "m1".into(),
                observed: 10.0,
                scale: None,
                ..Default::default()
            },
            Target {
                metric: "m2".into(),
                observed: 1.0,
                scale: Some(1.0),
                ..Default::default()
            },
        ],
        seed: 11,
        ..Default::default()
    }
}

fn run_to_end(c: &mut Calibration) {
    let mut noise = Rng::new(99);
    while let Some(batch) = c.next_batch() {
        let out: Vec<Vec<f64>> = batch.iter().map(|p| simulate(p, &mut noise)).collect();
        c.observe(&batch, &out);
    }
}

/// ABC-SMC moves from the prior to a posterior around the truth, which its 95% interval
/// contains, and the tolerance and spread shrink from wave to wave.
#[test]
fn abc_smc_finds_the_true_parameters() {
    let mut c = Calibration::new(spec(Method::AbcSmc {
        particles: 200,
        waves: 6,
        quantile: 0.5,
    }))
    .unwrap();
    run_to_end(&mut c);
    let r = c.result();
    assert!(r.done);
    assert_eq!(r.runs, 1200);
    let (a, b) = (&r.estimates[0], &r.estimates[1]);
    assert!((a.mean - 3.0).abs() < 0.3, "{r:?}");
    assert!((b.mean - 0.4).abs() < 0.05, "{r:?}");
    assert!(
        a.low <= 3.0 && 3.0 <= a.high && b.low <= 0.4 && 0.4 <= b.high,
        "{r:?}"
    );
    let eps: Vec<f64> = c.waves.iter().map(|w| w.epsilon.unwrap()).collect();
    assert!(eps.windows(2).all(|w| w[1] <= w[0]), "{eps:?}");
    assert!(eps.last().unwrap() < &(eps[0] / 5.0), "{eps:?}");
    assert!(
        a.sd < 1.0,
        "the posterior is much narrower than the prior (sd 2.9): {a:?}"
    );
    assert!(r.effective_sample_size.unwrap() > 10.0, "{r:?}");
}

/// NSGA-II: the Pareto front reaches the truth, where both errors are small.
#[test]
fn nsga2_front_reaches_the_truth() {
    let mut c = Calibration::new(spec(Method::Nsga2 {
        population: 40,
        generations: 15,
    }))
    .unwrap();
    run_to_end(&mut c);
    let r = c.result();
    assert!(r.best_distance < 0.15, "{r:?}");
    assert!(
        (r.best[0] - 3.0).abs() < 0.4 && (r.best[1] - 0.4).abs() < 0.06,
        "{r:?}"
    );
    assert!(!r.pareto.is_empty());
}

fn de_spec(parameters: Vec<Parameter>, generations: usize, seed: u64) -> Spec {
    Spec {
        method: Method::DifferentialEvolution {
            population: 30,
            f: 0.8,
            cr: 0.9,
            generations,
        },
        parameters,
        targets: vec![Target {
            metric: "objective".into(),
            observed: 0.0,
            scale: Some(1.0),
            ..Default::default()
        }],
        seed,
        ..Default::default()
    }
}

fn run_objective(c: &mut Calibration, objective: impl Fn(&[f64]) -> f64) {
    while let Some(batch) = c.next_batch() {
        let outputs: Vec<Vec<f64>> = batch
            .iter()
            .map(|point| vec![objective(point)])
            .collect::<Vec<_>>();
        c.observe(&batch, &outputs);
    }
}

/// Reference minima: the sphere function on [-5.12, 5.12]^3 has its minimum 0 at the origin
/// (De Jong 1975) and Rosenbrock's function f(x, y) = (1 - x)^2 + 100 (y - x^2)^2 has its
/// minimum 0 at (1, 1) (Rosenbrock 1960): f(1, 1) = 0 + 100 (1 - 1)^2 = 0. The targets are
/// observed 0 with scale 1, so the best distance approaches 0 as the search converges; the
/// thresholds below were set from these seeded runs.
#[test]
fn differential_evolution_converges_on_sphere_and_rosenbrock() {
    let parameters = (0..3)
        .map(|i| Parameter {
            name: format!("x{i}"),
            min: -5.12,
            max: 5.12,
        })
        .collect();
    let mut sphere = Calibration::new(de_spec(parameters, 60, 17)).unwrap();
    run_objective(&mut sphere, |p| p.iter().map(|x| x * x).sum());
    assert!(sphere.result().best_distance < 1e-5);

    let parameters = (0..2)
        .map(|i| Parameter {
            name: format!("x{i}"),
            min: -2.0,
            max: 2.0,
        })
        .collect();
    let mut rosenbrock = Calibration::new(de_spec(parameters, 100, 19)).unwrap();
    run_objective(&mut rosenbrock, |p| {
        (1.0 - p[0]).powi(2) + 100.0 * (p[1] - p[0] * p[0]).powi(2)
    });
    assert!(rosenbrock.result().best_distance < 1e-3);
}

#[test]
fn differential_evolution_is_seeded_and_respects_bounds() {
    let parameters = vec![
        Parameter {
            name: "x".into(),
            min: -1.0,
            max: 1.0,
        },
        Parameter {
            name: "y".into(),
            min: 2.0,
            max: 3.0,
        },
    ];
    let mut first = Calibration::new(de_spec(parameters.clone(), 12, 23)).unwrap();
    let mut second = Calibration::new(de_spec(parameters, 12, 23)).unwrap();
    while let Some(batch) = first.next_batch() {
        assert!(
            batch
                .iter()
                .flatten()
                .zip([(-1.0, 1.0), (2.0, 3.0)].iter().cycle())
                .all(|(value, (min, max))| *value >= *min && *value <= *max)
        );
        let outputs: Vec<Vec<f64>> = batch
            .iter()
            .map(|p| vec![p.iter().map(|x| x * x).sum()])
            .collect();
        first.observe(&batch, &outputs);
    }
    run_objective(&mut second, |p| p.iter().map(|x| x * x).sum());
    assert_eq!(first.result().best, second.result().best);
    // Another seed takes another path.
    let other_parameters = vec![
        Parameter {
            name: "x".into(),
            min: -1.0,
            max: 1.0,
        },
        Parameter {
            name: "y".into(),
            min: 2.0,
            max: 3.0,
        },
    ];
    let mut third = Calibration::new(de_spec(other_parameters, 12, 24)).unwrap();
    run_objective(&mut third, |p| p.iter().map(|x| x * x).sum());
    assert_ne!(first.result().best, third.result().best);
}

fn de_first_generation(seed: u64, cr: f64) -> Calibration {
    let parameters = (0..3)
        .map(|i| Parameter {
            name: format!("x{i}"),
            min: -5.0,
            max: 5.0,
        })
        .collect();
    let mut spec = de_spec(parameters, 5, seed);
    spec.method = Method::DifferentialEvolution {
        population: 12,
        f: 0.8,
        cr,
        generations: 5,
    };
    let mut c = Calibration::new(spec).unwrap();
    let batch = c.next_batch().unwrap();
    let outputs: Vec<Vec<f64>> = batch
        .iter()
        .map(|p| vec![p.iter().map(|x| x * x).sum()])
        .collect();
    c.observe(&batch, &outputs);
    c
}

/// With crossover rate 0 only the forced coordinate comes from the mutant (Storn and Price
/// 1997, eq. 4: `j = jrand`), so each trial differs from its target in exactly one place.
#[test]
fn differential_evolution_with_no_crossover_changes_one_coordinate() {
    let mut c = de_first_generation(29, 0.0);
    let targets: Vec<Vec<f64>> = c.population.iter().map(|m| m.point.clone()).collect();
    let trials = c.next_batch().unwrap();
    assert_eq!(trials.len(), targets.len());
    for (trial, target) in trials.iter().zip(&targets) {
        let changed = trial.iter().zip(target).filter(|(a, b)| a != b).count();
        assert_eq!(changed, 1, "{trial:?} from {target:?}");
    }
}

/// Results are paired with their parents by the trial, so a batch returned in reverse order
/// selects exactly as one in order, and a batch cut short leaves the others unchanged.
#[test]
fn differential_evolution_selection_does_not_depend_on_result_order() {
    let objective = |p: &[f64]| p.iter().map(|x| x * x).sum::<f64>();
    let mut in_order = de_first_generation(31, 0.9);
    let mut reversed = de_first_generation(31, 0.9);
    let mut short = de_first_generation(31, 0.9);
    let batch = in_order.next_batch().unwrap();
    assert_eq!(batch, reversed.next_batch().unwrap());
    assert_eq!(batch, short.next_batch().unwrap());
    let outputs: Vec<Vec<f64>> = batch.iter().map(|p| vec![objective(p)]).collect();
    in_order.observe(&batch, &outputs);
    let rev_batch: Vec<Vec<f64>> = batch.iter().rev().cloned().collect();
    let rev_outputs: Vec<Vec<f64>> = outputs.iter().rev().cloned().collect();
    reversed.observe(&rev_batch, &rev_outputs);
    assert_eq!(in_order.population.len(), 12);
    let points = |c: &Calibration| -> Vec<Vec<f64>> {
        c.population.iter().map(|m| m.point.clone()).collect()
    };
    assert_eq!(points(&in_order), points(&reversed));
    // Only the first three results arrive: the population keeps its twelve members.
    let before = points(&short);
    short.observe(&batch[..3], &outputs[..3]);
    assert_eq!(short.population.len(), 12);
    assert_eq!(points(&short)[3..], before[3..]);
}

/// A first batch of fewer than four points cannot start the search, and a NaN parent is
/// replaced by a finite trial but never the other way round.
#[test]
fn differential_evolution_edge_cases() {
    let mut c = de_first_generation(37, 0.9);
    let batch = c.next_batch().unwrap();
    c.population[0].distance = f64::NAN;
    let outputs: Vec<Vec<f64>> = batch.iter().map(|_| vec![1.0]).collect();
    let before = c.population[1].distance;
    c.observe(&batch, &outputs);
    assert!(!c.population[0].distance.is_nan());
    assert!(c.population[1].distance <= before);

    let parameters = vec![Parameter {
        name: "x".into(),
        min: 0.0,
        max: 1.0,
    }];
    let mut tiny = Calibration::new(de_spec(parameters, 3, 41)).unwrap();
    let first = tiny.next_batch().unwrap();
    tiny.observe(&first[..3], &[vec![1.0], vec![2.0], vec![3.0]]);
    assert!(tiny.population.is_empty());
    assert_eq!(tiny.next_batch().unwrap().len(), 30);
}

#[test]
fn differential_evolution_method_reads_from_json_and_rejects_bad_settings() {
    let method: Method = serde_json::from_str(
        r#"{"kind": "differential-evolution", "population": 40, "f": 0.8, "cr": 0.9,
                "generations": 60}"#,
    )
    .unwrap();
    assert_eq!(
        method,
        Method::DifferentialEvolution {
            population: 40,
            f: 0.8,
            cr: 0.9,
            generations: 60
        }
    );
    for (population, f, cr, generations) in [
        (3, 0.8, 0.9, 10),
        (10, -0.1, 0.9, 10),
        (10, 2.5, 0.9, 10),
        (10, 0.8, 1.5, 10),
        (10, f64::NAN, 0.9, 10),
        (10, 0.8, 0.9, 0),
    ] {
        let mut s = de_spec(
            vec![Parameter {
                name: "x".into(),
                min: 0.0,
                max: 1.0,
            }],
            1,
            1,
        );
        s.method = Method::DifferentialEvolution {
            population,
            f,
            cr,
            generations,
        };
        assert!(
            matches!(Calibration::new(s), Err(CalibrationError::BadMethod(_))),
            "{population} {f} {cr} {generations}"
        );
    }
}

/// Expected improvement: few runs (15 + 8 × 5) get close to the truth.
#[test]
fn expected_improvement_finds_the_truth_in_few_runs() {
    let mut c = Calibration::new(spec(Method::GpEi {
        initial: 15,
        batch: 5,
        waves: 8,
    }))
    .unwrap();
    run_to_end(&mut c);
    let r = c.result();
    assert_eq!(r.runs, 55);
    assert!(r.best_distance < 0.15, "{r:?}");
    assert!(
        (r.best[0] - 3.0).abs() < 0.5 && (r.best[1] - 0.4).abs() < 0.08,
        "{r:?}"
    );
}

/// Simulated annealing should minimize the sphere and Rosenbrock functions while never
/// proposing outside either parameter range. Hand-computed values: sphere f(0, 0) = 0 and
/// f(1, 2) = 1 + 4 = 5; Rosenbrock (a = 1, b = 100) f(1, 1) = 0, f(0, 0) = 1 and
/// f(-1, 1) = 4. Rosenbrock, H. H. (1960), "An automatic method for finding the greatest
/// or least value of a function", The Computer Journal 3(3): 175-184.
#[test]
fn simulated_annealing_minimizes_sphere_and_rosenbrock_with_seeded_bounds() {
    let run = |target: Vec<f64>, output: fn(&[f64]) -> f64| {
        let mut s = spec(Method::SimulatedAnnealing {
            iterations: 500,
            initial_temperature: 1.0,
            cooling_rate: 0.98,
            step_size: 0.2,
        });
        s.parameters = vec![
            Parameter {
                name: "x".into(),
                min: -5.0,
                max: 5.0,
            },
            Parameter {
                name: "y".into(),
                min: -5.0,
                max: 5.0,
            },
        ];
        s.targets = vec![Target {
            metric: "f".into(),
            observed: 0.0,
            scale: Some(1.0),
            ..Default::default()
        }];
        let mut c = Calibration::new(s).unwrap();
        while let Some(batch) = c.next_batch() {
            assert!(batch[0].iter().all(|x| (-5.0..=5.0).contains(x)));
            c.observe(&batch, &[vec![output(&batch[0])]]);
        }
        assert_eq!(c.result().best.len(), 2);
        let best = c.result().best;
        let value = output(&best);
        (best, target, value)
    };
    let (sphere, at, value) = run(vec![0.0, 0.0], |p| p.iter().map(|x| x * x).sum());
    assert!(
        sphere.iter().zip(&at).all(|(x, t)| (x - t).abs() < 0.5),
        "{sphere:?}"
    );
    assert!(value < 0.25, "{value}");
    let (rosenbrock, at, value) = run(vec![1.0, 1.0], |p| {
        (1.0 - p[0]).powi(2) + 100.0 * (p[1] - p[0] * p[0]).powi(2)
    });
    assert!(
        rosenbrock.iter().zip(&at).all(|(x, t)| (x - t).abs() < 0.5),
        "{rosenbrock:?}"
    );
    // The curved valley holds points far from (1, 1) with small f, so the value is
    // checked too.
    assert!(value < 0.5, "{value}");
}

fn annealing_spec() -> Spec {
    spec(Method::SimulatedAnnealing {
        iterations: 30,
        initial_temperature: 1.0,
        cooling_rate: 0.9,
        step_size: 0.1,
    })
}

fn annealing_output(p: &[f64]) -> f64 {
    (p[0] - 3.0).powi(2) + (p[1] - 0.5).powi(2)
}

/// The same seed gives the same chain, and a chain saved halfway continues exactly as if
/// it had not been saved (so the `annealing_*` fields survive serde).
#[test]
fn simulated_annealing_is_seeded_and_resumes_from_saved_state() {
    let mut a = Calibration::new(annealing_spec()).unwrap();
    let mut b = Calibration::new(annealing_spec()).unwrap();
    let mut resumed: Option<Calibration> = None;
    let mut step = 0;
    while let Some(batch) = a.next_batch() {
        assert_eq!(Some(batch.clone()), b.next_batch());
        if let Some(r) = resumed.as_mut() {
            assert_eq!(Some(batch.clone()), r.next_batch());
        }
        let out = vec![vec![annealing_output(&batch[0])]];
        a.observe(&batch, &out);
        b.observe(&batch, &out);
        if let Some(r) = resumed.as_mut() {
            r.observe(&batch, &out);
        }
        step += 1;
        if step == 10 {
            let saved = serde_json::to_string(&a).unwrap();
            resumed = Some(serde_json::from_str(&saved).unwrap());
        }
    }
    assert!(resumed.is_some());
    assert_eq!(a.result().best, b.result().best);
    assert_eq!(a.result().best, resumed.unwrap().result().best);
}

/// A first distance of NaN is treated as infinitely bad, so the chain moves on and finds
/// the minimum afterwards instead of freezing at its start.
#[test]
fn simulated_annealing_survives_a_nan_first_distance() {
    let mut c = Calibration::new(annealing_spec()).unwrap();
    let first = c.next_batch().unwrap();
    c.observe(&first, &[vec![f64::NAN]]);
    let second = c.next_batch().unwrap();
    c.observe(&second, &[vec![annealing_output(&second[0])]]);
    let third = c.next_batch().unwrap();
    assert_ne!(third[0], second[0]);
    assert_ne!(third[0], first[0]);
}

#[test]
fn simulated_annealing_method_reads_from_json_and_rejects_bad_settings() {
    let method: Method = serde_json::from_str(
        r#"{"kind": "simulated-annealing", "iterations": 200, "initial_temperature": 1.0,
                "cooling_rate": 0.98, "step_size": 0.2}"#,
    )
    .unwrap();
    assert_eq!(
        method,
        Method::SimulatedAnnealing {
            iterations: 200,
            initial_temperature: 1.0,
            cooling_rate: 0.98,
            step_size: 0.2
        }
    );
    for (iterations, temperature, cooling, step) in [
        (0, 1.0, 0.9, 0.1),
        (10, 0.0, 0.9, 0.1),
        (10, 1.0, 1.0, 0.1),
        (10, 1.0, -0.1, 0.1),
        (10, 1.0, 0.9, 0.0),
    ] {
        let result = Calibration::new(spec(Method::SimulatedAnnealing {
            iterations,
            initial_temperature: temperature,
            cooling_rate: cooling,
            step_size: step,
        }));
        assert!(
            matches!(result, Err(CalibrationError::BadMethod(_))),
            "{iterations} {temperature} {cooling} {step}"
        );
    }
}

/// The state saved after a wave continues exactly as if it hadn't been saved.
#[test]
fn resumes_from_saved_state() {
    let mut a = Calibration::new(spec(Method::AbcSmc {
        particles: 40,
        waves: 3,
        quantile: 0.5,
    }))
    .unwrap();
    let mut noise = Rng::new(5);
    let batch = a.next_batch().unwrap();
    let out: Vec<Vec<f64>> = batch.iter().map(|p| simulate(p, &mut noise)).collect();
    a.observe(&batch, &out);
    let saved = serde_json::to_string(&a).unwrap();
    let mut b: Calibration = serde_json::from_str(&saved).unwrap();
    assert_eq!(a.next_batch(), b.next_batch());
}

fn target(metric: &str, observed: f64, step: Option<u64>) -> Target {
    Target {
        metric: metric.into(),
        observed,
        step,
        ..Default::default()
    }
}

fn run(condition: &str, targets: Vec<f64>) -> RunObservation {
    RunObservation {
        condition: condition.into(),
        targets,
        patterns: Vec::new(),
        ..Default::default()
    }
}

fn box_parameters(n: usize, lo: f64, hi: f64) -> Vec<Parameter> {
    (0..n)
        .map(|i| Parameter {
            name: format!("x{i}"),
            min: lo,
            max: hi,
        })
        .collect()
}

fn hybrid_spec(parameters: Vec<Parameter>, local_search: LocalSearch, seed: u64) -> Spec {
    Spec {
        method: Method::HybridEvolutionary {
            generations: 80,
            restarts: 2,
            population: Some(12),
            sigma: 0.3,
            local_search,
            polish_waves: 80,
        },
        parameters,
        targets: vec![Target {
            metric: "objective".into(),
            observed: 0.0,
            scale: Some(1.0),
            ..Default::default()
        }],
        seed,
        ..Default::default()
    }
}

fn rosenbrock_box(p: &[f64]) -> f64 {
    p.windows(2)
        .map(|w| 100.0 * (w[1] - w[0] * w[0]).powi(2) + (1.0 - w[0]).powi(2))
        .sum()
}

fn rastrigin_box(p: &[f64]) -> f64 {
    p.iter()
        .map(|y| 10.0 + y * y - 10.0 * (2.0 * std::f64::consts::PI * y).cos())
        .sum()
}

#[test]
fn the_hybrid_minimizes_rosenbrock_and_polishes_beyond_the_evolution_strategy() {
    // Rosenbrock's valley on [-2, 2]^3, minimum 0 at (1, 1, 1).
    let mut plain = Calibration::new(hybrid_spec(
        box_parameters(3, -2.0, 2.0),
        LocalSearch::None,
        7,
    ))
    .unwrap();
    run_objective(&mut plain, rosenbrock_box);
    let mut polished = Calibration::new(hybrid_spec(
        box_parameters(3, -2.0, 2.0),
        LocalSearch::NelderMead,
        7,
    ))
    .unwrap();
    run_objective(&mut polished, rosenbrock_box);
    let (a, b) = (
        plain.result().best_distance,
        polished.result().best_distance,
    );
    assert!(b <= a, "{b} against {a}");
    assert!(b < 1e-6, "{b}");
    assert_eq!(polished.result().method, "hybrid-evolutionary");
    assert!(polished.result().hybrid.is_some());
    for v in &polished.result().best {
        assert!((v - 1.0).abs() < 1e-2, "{v}");
    }
    // The first waves are generations of 12, the last a few settings of the polish.
    assert_eq!(polished.waves[0].points.len(), 12);
    assert!(polished.waves.last().unwrap().points.len() <= 3);
    assert!(polished.done());
}

#[test]
fn the_hybrid_finds_the_rastrigin_minimum_with_restarts_and_is_seeded() {
    // Rastrigin on [-5.12, 5.12]^2, many local minima, minimum 0 at the origin.
    let go = |seed| {
        let mut s = hybrid_spec(box_parameters(2, -5.12, 5.12), LocalSearch::Both, seed);
        s.method = Method::HybridEvolutionary {
            generations: 150,
            restarts: 3,
            population: Some(8),
            sigma: 0.3,
            local_search: LocalSearch::Both,
            polish_waves: 60,
        };
        let mut c = Calibration::new(s).unwrap();
        run_objective(&mut c, rastrigin_box);
        c
    };
    let c = go(4);
    // Every other local minimum of Rastrigin is above 0.99: below 0.05 is the global basin.
    assert!(
        c.result().best_distance < 0.05,
        "{}",
        c.result().best_distance
    );
    assert_eq!(c.result().best, go(4).result().best);
    assert_ne!(c.waves[0].points, go(5).waves[0].points);
}

#[test]
fn a_hybrid_calibration_saved_between_every_wave_gives_the_same_settings() {
    let spec = hybrid_spec(box_parameters(2, -2.0, 2.0), LocalSearch::Both, 9);
    let mut straight = Calibration::new(spec.clone()).unwrap();
    run_objective(&mut straight, rosenbrock_box);
    let mut resumed = Calibration::new(spec).unwrap();
    while let Some(batch) = resumed.next_batch() {
        let outputs: Vec<Vec<f64>> = batch.iter().map(|p| vec![rosenbrock_box(p)]).collect();
        resumed.observe(&batch, &outputs);
        resumed = serde_json::from_str(&serde_json::to_string(&resumed).unwrap()).unwrap();
    }
    assert_eq!(resumed.waves.len(), straight.waves.len());
    assert_eq!(
        resumed.waves.iter().map(|w| &w.points).collect::<Vec<_>>(),
        straight.waves.iter().map(|w| &w.points).collect::<Vec<_>>()
    );
    assert_eq!(resumed.result().best, straight.result().best);
}

#[test]
fn hybrid_settings_that_cannot_work_are_refused() {
    let with = |generations, population, sigma, local_search, polish_waves| {
        Calibration::new(Spec {
            method: Method::HybridEvolutionary {
                generations,
                restarts: 1,
                population,
                sigma,
                local_search,
                polish_waves,
            },
            ..hybrid_spec(box_parameters(2, 0.0, 1.0), LocalSearch::None, 1)
        })
    };
    assert!(with(10, None, 0.3, LocalSearch::None, 0).is_ok());
    assert!(with(0, None, 0.3, LocalSearch::None, 0).is_err());
    assert!(with(10, Some(3), 0.3, LocalSearch::None, 0).is_err());
    assert!(with(10, None, 0.0, LocalSearch::None, 0).is_err());
    assert!(with(10, None, 2.0, LocalSearch::None, 0).is_err());
    assert!(with(10, None, 0.3, LocalSearch::NelderMead, 0).is_err());
    let j = serde_json::json!({"kind": "hybrid-evolutionary", "generations": 5});
    let m: Method = serde_json::from_value(j).unwrap();
    assert!(matches!(
        m,
        Method::HybridEvolutionary {
            restarts: 0,
            local_search: LocalSearch::NelderMead,
            polish_waves: 40,
            ..
        }
    ));
}

fn morris_spec(keep: f64, then: Method) -> Spec {
    Spec {
        method: Method::MorrisFit {
            trajectories: 8,
            levels: 4,
            keep,
            then: Box::new(then),
        },
        parameters: box_parameters(3, 0.0, 1.0),
        targets: vec![Target {
            metric: "objective".into(),
            observed: 0.0,
            scale: Some(1.0),
            ..Default::default()
        }],
        seed: 2,
        ..Default::default()
    }
}

fn small_de() -> Method {
    Method::DifferentialEvolution {
        population: 8,
        f: 0.7,
        cr: 0.9,
        generations: 10,
    }
}

/// A linear model, a first and a second parameter with effects 10 and 1 on the distance
/// (the target is 0 and the output is never negative) and a third that does nothing: the
/// elementary effects of a linear function are its coefficients, every one of them.
fn linear(p: &[f64]) -> f64 {
    10.0 * p[0] + p[1] + 0.0 * p[2]
}

#[test]
fn morris_screening_recovers_the_coefficients_of_a_linear_model() {
    let mut c = Calibration::new(morris_spec(0.2, small_de())).unwrap();
    assert_eq!(c.total_waves(), 11);
    let batch = c.next_batch().unwrap();
    // 8 trajectories of 3 + 1 settings; consecutive settings of a trajectory differ in one
    // parameter, by 2/3 of its range (levels 4).
    assert_eq!(batch.len(), 32);
    for t in batch.chunks(4) {
        for w in t.windows(2) {
            let moved: Vec<f64> = (0..3).map(|i| (w[1][i] - w[0][i]).abs()).collect();
            assert_eq!(moved.iter().filter(|m| **m > 0.0).count(), 1);
            assert!(
                moved
                    .iter()
                    .all(|m| *m == 0.0 || (m - 2.0 / 3.0).abs() < 1e-12)
            );
        }
    }
    let outputs: Vec<Vec<f64>> = batch.iter().map(|p| vec![linear(p)]).collect();
    c.observe(&batch, &outputs);
    let s = c.screening.clone().expect("screened after its wave");
    assert!((s.mu_star[0] - 10.0).abs() < 1e-9 && (s.mu_star[1] - 1.0).abs() < 1e-9);
    assert_eq!(s.mu_star[2], 0.0);
    assert!(s.sigma.iter().all(|v| v.abs() < 1e-9));
    // keep 0.2: only the parameter with at least 2 stays; the others are held at the
    // best screening run's values.
    assert_eq!(s.kept, vec![true, false, false]);
    let best = batch
        .iter()
        .min_by(|a, b| linear(a).total_cmp(&linear(b)))
        .unwrap();
    assert_eq!(s.fixed, vec![None, Some(best[1]), Some(best[2])]);
    assert_eq!(
        (c.spec.parameters[1].min, c.spec.parameters[1].max),
        (best[1], best[1])
    );
    assert_eq!(s.original[1].max, 1.0);
    // The fit runs as differential evolution, with the screening wave counted.
    assert_eq!(c.spec.method.as_str(), "differential-evolution");
    assert_eq!(c.total_waves(), 11);
    run_objective(&mut c, linear);
    assert_eq!(c.waves.len(), 11);
    assert!(c.done());
    // Every point after the screening holds the left-out parameters where they were put.
    for w in &c.waves[1..] {
        assert!(w.points.iter().all(|p| p[1] == best[1] && p[2] == best[2]));
    }
    // The fit finds the smallest first parameter, as the best screening run did or better.
    assert!(c.result().best_distance <= linear(best));
    assert_eq!(c.result().screening.unwrap().kept, vec![true, false, false]);
}

#[test]
fn a_smaller_keep_keeps_the_parameter_that_matters_a_tenth_as_much() {
    let mut c = Calibration::new(morris_spec(0.05, small_de())).unwrap();
    let batch = c.next_batch().unwrap();
    let outputs: Vec<Vec<f64>> = batch.iter().map(|p| vec![linear(p)]).collect();
    c.observe(&batch, &outputs);
    // 1 is a tenth of 10, above a twentieth: kept; the unused one never is.
    assert_eq!(c.screening.unwrap().kept, vec![true, true, false]);
}

#[test]
fn screening_with_no_effects_keeps_everything_and_bad_settings_are_refused() {
    let mut c = Calibration::new(morris_spec(0.5, small_de())).unwrap();
    let batch = c.next_batch().unwrap();
    let outputs: Vec<Vec<f64>> = batch.iter().map(|_| vec![3.0]).collect();
    c.observe(&batch, &outputs);
    let s = c.screening.unwrap();
    assert_eq!(s.kept, vec![true, true, true]);
    assert!(s.fixed.iter().all(Option::is_none));
    let refused = |m: Method| {
        Calibration::new(Spec {
            method: m,
            ..morris_spec(0.5, small_de())
        })
        .is_err()
    };
    let morris = |trajectories, levels, keep, then: Method| Method::MorrisFit {
        trajectories,
        levels,
        keep,
        then: Box::new(then),
    };
    assert!(!refused(morris(5, 4, 0.5, small_de())));
    assert!(refused(morris(0, 4, 0.5, small_de())));
    assert!(refused(morris(5, 3, 0.5, small_de())));
    assert!(refused(morris(5, 4, 0.0, small_de())));
    assert!(refused(morris(5, 4, 0.5, Method::Sample { settings: 20 })));
    assert!(refused(morris(
        5,
        4,
        0.5,
        Method::DifferentialEvolution {
            population: 2,
            f: 0.5,
            cr: 0.5,
            generations: 3
        }
    )));
}

#[test]
fn morris_fit_resumes_from_saved_state_across_the_switch() {
    let go = |save: bool| {
        let mut c = Calibration::new(morris_spec(0.2, small_de())).unwrap();
        while let Some(batch) = c.next_batch() {
            let outputs: Vec<Vec<f64>> = batch.iter().map(|p| vec![linear(p)]).collect();
            c.observe(&batch, &outputs);
            if save {
                c = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
            }
        }
        c
    };
    let (a, b) = (go(false), go(true));
    assert_eq!(a.result().best, b.result().best);
    assert_eq!(a.screening, b.screening);
}

fn replicated(common: bool, adaptive: Option<AdaptiveReplication>) -> Spec {
    let mut s = spec(Method::Sample { settings: 20 });
    s.replication = Some(Replication {
        replicates: 3,
        common_random_numbers: common,
        adaptive,
    });
    s
}

#[test]
fn replicate_seeds_follow_from_the_seed_alone_and_are_shared_with_common_random_numbers() {
    // SplitMix64's published first output for state 0.
    assert_eq!(mix64(0), 0xE220_A839_7B1D_CDAF);
    let crn = replicated(true, None);
    let own = replicated(false, None);
    for r in 1..=3 {
        // The same for every setting and wave.
        assert_eq!(crn.replicate_seed(1, 1, r), crn.replicate_seed(1, 4, r));
        assert_eq!(crn.replicate_seed(1, 1, r), crn.replicate_seed(5, 2, r));
        assert!((1..=2_147_483_646).contains(&crn.replicate_seed(1, 1, r)));
    }
    let seeds: Vec<u64> = (1..=3).map(|r| crn.replicate_seed(1, 1, r)).collect();
    assert!(seeds[0] != seeds[1] && seeds[1] != seeds[2] && seeds[0] != seeds[2]);
    // Without common random numbers each run has a seed of its own, but a repeat is the same.
    assert_ne!(own.replicate_seed(1, 1, 1), own.replicate_seed(1, 2, 1));
    assert_ne!(own.replicate_seed(1, 1, 1), own.replicate_seed(2, 1, 1));
    assert_eq!(own.replicate_seed(1, 2, 3), own.replicate_seed(1, 2, 3));
    // Another calibration seed, other seeds.
    let mut other = replicated(true, None);
    other.seed += 1;
    assert_ne!(crn.replicate_seed(1, 1, 1), other.replicate_seed(1, 1, 1));
}

#[test]
fn a_replicated_design_repeats_each_setting_with_its_seeds() {
    let s = replicated(true, None);
    let batch = vec![vec![1.0, 0.1], vec![2.0, 0.2]];
    let design = s.replicated_design(&batch, 1, &s.first_round(2));
    assert_eq!(design.ranges.last().unwrap().name, "random-seed");
    assert_eq!(design.table.len(), 6);
    assert_eq!(design.table[0][..2], [1.0, 0.1]);
    assert_eq!(design.table[2][..2], [1.0, 0.1]);
    assert_eq!(design.table[3][..2], [2.0, 0.2]);
    // Setting 2's replicate 1 is setting 1's replicate 1 under common random numbers.
    assert_eq!(design.table[0][2], design.table[3][2]);
    assert_eq!(design.table[0][2], s.replicate_seed(1, 1, 1) as f64);
    // A later round carries on the replicate numbers.
    let ask = Ask {
        setting: 1,
        first: 3,
        count: 2,
    };
    let more = s.replicated_design(&batch, 1, &[ask]);
    assert_eq!(more.table.len(), 2);
    assert_eq!(more.table[0][..2], [2.0, 0.2]);
    assert_eq!(more.table[0][2], s.replicate_seed(1, 2, 4) as f64);
    assert_eq!(more.table[1][2], s.replicate_seed(1, 2, 5) as f64);
    // Without replication there is no first round.
    assert!(
        spec(Method::Sample { settings: 20 })
            .first_round(2)
            .is_empty()
    );
}

#[test]
fn adaptive_replicates_go_to_the_settings_whose_fit_is_still_uncertain() {
    let adaptive = AdaptiveReplication {
        half_width: 0.5,
        max_replicates: 8,
    };
    let c = Calibration::new(replicated(true, Some(adaptive))).unwrap();
    // Distances here are the runs' own: target m1 = 10, m2 = 1 (scale 1).
    let exact = || run("", vec![10.0, 1.0]);
    let off = |d: f64| run("", vec![10.0 + 10.0 * d, 1.0 + d]);
    let nan = || run("", vec![f64::NAN, 1.0]);
    let runs = vec![
        vec![exact(), exact(), exact()],
        vec![off(0.0), off(2.0), off(4.0)],
        vec![off(1.0), off(1.0), off(1.0)],
        vec![exact(), nan(), nan()],
    ];
    let ask = |setting, first, count| Ask {
        setting,
        first,
        count,
    };
    // Only the wide one gets more; equal distances, no spread, and a setting with one
    // finite distance are left as they are.
    assert_eq!(c.next_round(&runs, &[3, 3, 3, 3]), vec![ask(1, 3, 3)]);
    // At the cap it stops, and the round before it is cut to what is left.
    assert_eq!(c.next_round(&runs, &[3, 6, 3, 3]), vec![ask(1, 6, 2)]);
    assert!(c.next_round(&runs, &[3, 8, 3, 3]).is_empty());
    // Without the adaptive rule nothing is added.
    let plain = Calibration::new(replicated(true, None)).unwrap();
    assert!(plain.next_round(&runs, &[3, 3, 3, 3]).is_empty());
}

#[test]
fn bad_replication_is_refused() {
    let rep = |replicates, half_width: f64, max_replicates| {
        Some(Replication {
            replicates,
            common_random_numbers: true,
            adaptive: Some(AdaptiveReplication {
                half_width,
                max_replicates,
            }),
        })
    };
    let with = |replication| Spec {
        replication,
        ..spec(Method::Sample { settings: 20 })
    };
    let refused = |s: Spec| matches!(Calibration::new(s), Err(CalibrationError::BadMethod(_)));
    assert!(refused(with(Some(Replication {
        replicates: 0,
        common_random_numbers: true,
        adaptive: None,
    }))));
    assert!(refused(with(rep(1, 0.1, 5))));
    assert!(refused(with(rep(3, 0.0, 5))));
    assert!(refused(with(rep(3, f64::NAN, 5))));
    assert!(refused(with(rep(3, 0.1, 2))));
    assert!(Calibration::new(with(rep(3, 0.1, 3))).is_ok());
}

#[test]
fn replication_reads_from_json() {
    let s: Spec = serde_json::from_value(serde_json::json!({
        "method": {"kind": "sample", "settings": 4},
        "parameters": [{"name": "a", "min": 0.0, "max": 1.0}],
        "targets": [{"metric": "m", "observed": 1.0}],
        "replication": {"replicates": 4, "adaptive": {"halfWidth": 0.2, "maxReplicates": 12}}
    }))
    .unwrap();
    let r = s.replication.unwrap();
    assert!(
        r.common_random_numbers,
        "common random numbers are the default"
    );
    assert_eq!(r.adaptive.unwrap().max_replicates, 12);
}

/// The fit index per series (a metric at several steps), averaged over series.
#[test]
fn the_fit_index_is_per_series_and_averaged() {
    let mut s = spec(Method::Sample { settings: 10 });
    s.fit = Fit::Index;
    s.targets = vec![
        target("tokens", 10.0, Some(1)),
        target("tokens", 30.0, Some(2)),
        target("resource", 50.0, None),
    ];
    let c = Calibration::new(s).unwrap();
    // tokens: 1 - (2 + 6) / 40 = 0.8; resource: 1 - 25 / 50 = 0.5; mean 0.65.
    let i = c.fit_index(&[12.0, 24.0, 25.0], false);
    assert!((i - 0.65).abs() < 1e-12, "{i}");
    assert!((c.distance(&[12.0, 24.0, 25.0]) - 0.35).abs() < 1e-12);
    assert_eq!(
        c.fit_index(&[f64::NAN, 24.0, 25.0], false),
        f64::NEG_INFINITY
    );
    // An error larger than the data is below 0.
    // tokens: 1 - 80 / 40 = -1; resource: 1 - 100 / 50 = -1.
    assert_eq!(c.fit_index(&[30.0, 90.0, 150.0], false), -1.0);
}

/// The median of the runs' fits isn't moved by a run that never matches, the mean
/// is, and the runs' own distances are kept.
#[test]
fn a_settings_runs_are_summarized_by_the_chosen_statistic() {
    let runs = || {
        let mut r: Vec<RunObservation> = (0..9).map(|_| run("", vec![10.0, 1.0])).collect();
        r.push(run("", vec![60.0, 1.0]));
        vec![r]
    };
    let point = vec![vec![3.0, 0.4]];
    let by = |summary| {
        let mut s = spec(Method::Sample { settings: 10 });
        s.summary = summary;
        let mut c = Calibration::new(s).unwrap();
        c.observe_runs(&point, runs());
        (c.waves[0].distances[0], c.waves[0].run_distances[0].clone())
    };
    let (median, own) = by(Summary::Median);
    assert_eq!(median, 0.0);
    assert_eq!(own.len(), 10);
    assert!(own[9] > 3.0, "{own:?}");
    let (mean, _) = by(Summary::Mean);
    assert!((mean - own[9] / 10.0).abs() < 1e-12, "{mean}");
    let (trimmed, _) = by(Summary::TrimmedMean);
    assert_eq!(trimmed, 0.0);
    // The fit of the mean values: m1's mean is 15, so (15 - 10) / 10 over √2.
    let (values, _) = by(Summary::MeanValues);
    assert!((values - 0.5 / 2f64.sqrt()).abs() < 1e-12, "{values}");
}

/// Patterns per condition at the best setting, and which conditions'
/// own best fits are about as good as the best one's.
#[test]
fn patterns_and_conditions_are_reported_per_condition() {
    let mut s = spec(Method::Sample { settings: 10 });
    s.patterns = vec![Pattern {
        metric: "m1".into(),
        op: PatternOp::Ge,
        value: 9.5,
        step: None,
    }];
    let mut c = Calibration::new(s).unwrap();
    let obs = |cond: &str, m1: f64| RunObservation {
        condition: cond.into(),
        targets: vec![m1, 1.0],
        patterns: vec![m1],
        ..Default::default()
    };
    let points = vec![vec![3.0, 0.4], vec![5.0, 0.5]];
    c.observe_runs(
        &points,
        vec![
            vec![
                obs("p=a", 10.0),
                obs("p=a", 10.2),
                obs("p=b", 9.0),
                obs("p=b", 10.1),
            ],
            vec![obs("p=a", 20.0), obs("p=b", 20.0)],
        ],
    );
    let r = c.result();
    assert_eq!(r.best, vec![3.0, 0.4]);
    assert_eq!(r.best_runs.len(), 4);
    assert_eq!(r.conditions.len(), 2);
    assert_eq!(
        r.patterns[0].conditions,
        vec![("p=a".to_string(), 2, 2), ("p=b".to_string(), 1, 2)]
    );
    assert_eq!(r.patterns[0].label, "m1 >= 9.5");
    // p=a fits best (mean 10.1); p=b's mean 9.55 is within the tolerance (twice the
    // standard error of p=a's runs is too small, but 0.02 isn't).
    assert_eq!(r.condition_best[0].condition, "p=a");
    assert!(r.condition_best.iter().all(|c| c.point == vec![3.0, 0.4]));
    assert!(r.condition_best[0].near_best);
}

/// On one shared sample, every method finds the truth.
#[test]
fn a_shared_sample_compares_the_methods() {
    let mut s = spec(Method::Sample { settings: 150 });
    s.patterns = vec![Pattern {
        metric: "m1".into(),
        op: PatternOp::Lt,
        value: 11.5,
        step: None,
    }];
    let mut c = Calibration::new(s).unwrap();
    let mut noise = Rng::new(7);
    let batch = c.next_batch().unwrap();
    let runs: Vec<Vec<RunObservation>> = batch
        .iter()
        .map(|p| {
            (0..3)
                .map(|_| {
                    let t = simulate(p, &mut noise);
                    RunObservation {
                        condition: String::new(),
                        patterns: vec![t[0]],
                        targets: t,
                        ..Default::default()
                    }
                })
                .collect()
        })
        .collect();
    c.observe_runs(&batch, runs);
    let r = c.result();
    assert!(r.done);
    let methods: Vec<&str> = r.comparison.iter().map(|m| m.method.as_str()).collect();
    assert_eq!(methods, ["tolerance", "rejection", "patterns", "surrogate"]);
    for m in &r.comparison {
        assert!(m.settings > 0, "{m:?}");
        let b = &m.estimates[1];
        assert!(b.low <= 0.5 && b.high >= 0.3, "{m:?}");
    }
    // The runs vary, so the bootstrap has something to say.
    assert_eq!(r.bootstrap.len(), 2);
}

/// A model that fits as well at a = 2 as at a = 8 has two groups of good
/// settings.
#[test]
fn settings_far_apart_that_fit_as_well_form_groups() {
    let mut s = spec(Method::Sample { settings: 100 });
    s.parameters.truncate(1);
    s.targets = vec![Target {
        scale: Some(30.0),
        ..target("m", 9.0, None)
    }];
    let mut c = Calibration::new(s).unwrap();
    let batch = c.next_batch().unwrap();
    let out: Vec<Vec<f64>> = batch.iter().map(|p| vec![(p[0] - 5.0).powi(2)]).collect();
    c.observe(&batch, &out);
    let r = c.result();
    assert_eq!(r.clusters.len(), 2, "{:?}", r.clusters);
    let centers: Vec<f64> = r.clusters.iter().map(|g| g.best[0]).collect();
    assert!(
        centers.iter().any(|a| (a - 2.0).abs() < 0.5)
            && centers.iter().any(|a| (a - 8.0).abs() < 0.5),
        "{centers:?}"
    );
}

/// A thin sample of a model with one best region is one group, not several lone settings.
#[test]
fn a_thin_sample_of_one_region_is_one_group() {
    let mut s = spec(Method::Sample { settings: 30 });
    s.fit = Fit::Index;
    let mut c = Calibration::new(s).unwrap();
    let batch = c.next_batch().unwrap();
    let out: Vec<Vec<f64>> = batch
        .iter()
        .map(|p| vec![2.0 * p[0] + 10.0 * p[1], p[0] - 5.0 * p[1]])
        .collect();
    c.observe(&batch, &out);
    let r = c.result();
    assert_eq!(r.clusters.len(), 1, "{:?}", r.clusters);
}

/// A profile around the truth pins down a parameter that matters and shows a flat
/// fit for one that doesn't.
#[test]
fn a_profile_tells_pinned_from_flat_parameters() {
    let mut s = spec(Method::Profile {
        center: vec![3.0, 0.4],
        steps: 11,
    });
    // Only a matters.
    s.targets = vec![target("m", 6.0, None)];
    let mut c = Calibration::new(s).unwrap();
    let batch = c.next_batch().unwrap();
    assert_eq!(batch.len(), 1 + 2 * 11);
    let out: Vec<Vec<f64>> = batch.iter().map(|p| vec![2.0 * p[0]]).collect();
    c.observe(&batch, &out);
    let r = c.result();
    assert_eq!(r.profiles[0].verdict, "pinned", "{:?}", r.profiles[0]);
    assert_eq!(r.profiles[1].verdict, "flat", "{:?}", r.profiles[1]);
    assert!(r.clusters.is_empty());
}

/// Holdout targets are left out of the fit and reported beside it, and AIC and
/// BIC come from the fitted values' errors.
#[test]
fn holdout_targets_and_information_criteria() {
    let mut s = spec(Method::Sample { settings: 10 });
    s.parameters.truncate(1);
    s.targets = vec![
        target("m", 1.0, Some(1)),
        target("m", 2.0, Some(2)),
        target("m", 3.0, Some(3)),
        Target {
            holdout: true,
            ..target("m", 4.0, Some(4))
        },
    ];
    let mut c = Calibration::new(s).unwrap();
    c.observe(&[vec![1.0]], &[vec![1.1, 2.0, 3.0, 8.0]]);
    let r = c.result();
    // Only the first three count: (0.1 / 1) / √3.
    assert!((r.best_distance - 0.1 / 3f64.sqrt()).abs() < 1e-12, "{r:?}");
    assert!((r.holdout_distance.unwrap() - 1.0).abs() < 1e-12);
    assert_eq!(r.observations, 3);
    let base = 3.0 * (0.01f64 / 3.0).ln();
    assert!((r.aic.unwrap() - (base + 2.0)).abs() < 1e-9);
    assert!((r.bic.unwrap() - (base + 3f64.ln())).abs() < 1e-9);
}

/// Missing values and infinite distances survive the saved state.
#[test]
fn missing_values_round_trip_through_json() {
    let mut c = Calibration::new(spec(Method::Sample { settings: 10 })).unwrap();
    c.observe_runs(
        &[vec![3.0, 0.4]],
        vec![vec![run("p=a", vec![f64::NAN, 1.0])]],
    );
    assert_eq!(c.waves[0].distances[0], f64::INFINITY);
    let text = serde_json::to_string(&c).unwrap();
    let back: Calibration = serde_json::from_str(&text).unwrap();
    assert_eq!(back.waves[0].distances[0], f64::INFINITY);
    assert!(back.waves[0].runs[0][0].targets[0].is_nan());
    assert!(back.waves[0].outputs[0][0].is_nan());
    assert!(serde_json::to_string(&c.result()).is_ok());
}

/// K weights from k − 1 fractions always sum to 1, and uniform fractions spread
/// evenly over the mixes (each weight's mean is 1 / k).
#[test]
fn stick_breaking_makes_weights_that_sum_to_one() {
    assert_eq!(stick_breaking(&[], 1), [1.0]);
    assert_eq!(stick_breaking(&[0.0, 0.0], 3), [0.0, 0.0, 1.0]);
    let mut rng = Rng::new(3);
    let mut sums = [0.0; 3];
    for _ in 0..20_000 {
        let w = stick_breaking(&[rng.next_f64(), rng.next_f64()], 3);
        assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-12, "{w:?}");
        for (s, x) in sums.iter_mut().zip(&w) {
            *s += x / 20_000.0;
        }
    }
    assert!(
        sums.iter().all(|m| (m - 1.0 / 3.0).abs() < 0.01),
        "{sums:?}"
    );
}

fn mix(weights: &[&str], off: &[&str]) -> ShareGroup {
    ShareGroup {
        label: "mix".into(),
        weights: weights.iter().map(|w| w.to_string()).collect(),
        off: off.iter().map(|w| w.to_string()).collect(),
    }
}

/// A mix's weights are calibrated as a share group and reported as weights; a
/// wave's design sets every weight, the ones left out at 0.
#[test]
fn a_share_group_calibrates_a_mix_and_reports_its_weights() {
    let mut s = spec(Method::Sample { settings: 300 });
    s.parameters.clear();
    s.shares = vec![mix(&["w-a", "w-b", "w-c"], &["w-d"])];
    s.targets = vec![target("m1", 21.0, None), target("m2", 0.5, None)];
    let mut c = Calibration::new(s).unwrap();
    let batch = c.next_batch().unwrap();
    assert_eq!(batch[0].len(), 2);
    let design = c.spec.wave_design(&batch);
    let names: Vec<&str> = design.ranges.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["w-a", "w-b", "w-c", "w-d"]);
    assert!(
        design
            .table
            .iter()
            .all(|r| (r[..3].iter().sum::<f64>() - 1.0).abs() < 1e-12 && r[3] == 0.0)
    );
    // The truth: 0.2, 0.5, 0.3 (m1 = 10a + 20b + 30c = 21, m2 = b = 0.5).
    let out: Vec<Vec<f64>> = design
        .table
        .iter()
        .map(|w| vec![10.0 * w[0] + 20.0 * w[1] + 30.0 * w[2], w[1]])
        .collect();
    c.observe(&batch, &out);
    let r = c.result();
    assert_eq!(r.variables, ["w-a", "w-b", "w-c"]);
    let b = &r.best_values;
    assert!(
        (b[0] - 0.2).abs() < 0.08 && (b[1] - 0.5).abs() < 0.08 && (b[2] - 0.3).abs() < 0.08,
        "{b:?}"
    );
    assert_eq!(r.estimates.len(), 3);
}

/// A mix of one paradigm and nothing else to fit is one setting, run once.
#[test]
fn a_mix_of_one_runs_one_setting() {
    let mut s = spec(Method::AbcSmc {
        particles: 50,
        waves: 4,
        quantile: 0.5,
    });
    s.parameters.clear();
    s.shares = vec![mix(&["w-a"], &["w-b", "w-c"])];
    let mut c = Calibration::new(s).unwrap();
    assert_eq!(c.total_waves(), 1);
    let batch = c.next_batch().unwrap();
    assert_eq!(batch, vec![Vec::<f64>::new()]);
    assert_eq!(c.spec.wave_design(&batch).table, vec![vec![1.0, 0.0, 0.0]]);
    c.observe(&batch, &[vec![10.0, 1.0]]);
    assert!(c.done());
    let r = c.result();
    assert_eq!(r.best_values, [1.0]);
    assert_eq!(r.best_distance, 0.0);
}

/// The measures of a model series against a recorded one.
#[test]
fn measures_compare_a_series_with_the_recorded_one() {
    let steps = [10, 20, 30, 40];
    let r = [1.0, 4.0, 2.0, 1.0];
    let m = [1.5, 3.0, 5.0, 2.0];
    assert_eq!(measure(Measure::PeakHeight, &steps, &m, &r, 0.0), 1.25);
    assert_eq!(measure(Measure::PeakTime, &steps, &m, &r, 0.0), 1.5);
    let rms = ((0.25 + 1.0 + 9.0 + 1.0) / 4.0f64).sqrt();
    assert!((measure(Measure::Rms, &steps, &m, &r, 0.0) - rms).abs() < 1e-12);
    assert!((measure(Measure::Correlation, &steps, &r, &r, 0.0) - 1.0).abs() < 1e-12);
    assert_eq!(measure(Measure::Extinction, &steps, &m, &r, 0.25), 0.25);
    assert!(measure(Measure::Rms, &[], &[], &[], 0.0).is_nan());
    let within = AcceptRule {
        series: 0,
        measure: Measure::PeakHeight,
        op: RuleOp::Within,
        value: 0.1,
    };
    assert!(within.passes(1.08) && !within.passes(1.25) && !within.passes(f64::NAN));
    assert!(condition_matches("kind = x, rate = 0.2", "x"));
    assert!(condition_matches("kind = x", ""));
    assert!(!condition_matches("kind = y", "x"));
}

/// Recorded series come from a CSV with a condition column, and a missing column
/// is named with the ones the file has.
#[test]
fn recorded_series_are_read_from_a_csv() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("obs.csv"),
        "year,kind,count\n10,\"x\",4\n20,x,6\n10,y,3\nnot,a,row\n",
    )
    .unwrap();
    let mut s = spec(Method::Sample { settings: 10 });
    s.series = vec![SeriesTarget {
        metric: "m1".into(),
        file: "obs.csv".into(),
        step_column: "year".into(),
        value_column: "count".into(),
        condition_column: Some("kind".into()),
        ..Default::default()
    }];
    resolve_series(dir.path(), &mut s).unwrap();
    let x: Vec<(u64, f64)> = s.series[0]
        .points_for("kind = x")
        .iter()
        .map(|p| (p.step, p.value))
        .collect();
    assert_eq!(x, [(10, 4.0), (20, 6.0)]);
    s.series[0].value_column = "counts".into();
    let e = resolve_series(dir.path(), &mut s).unwrap_err();
    assert!(
        e.contains("no column counts; its columns are year, kind, count"),
        "{e}"
    );
}

/// The acceptance rule per condition on the condition's mean series, with
/// held-out steps and held-out seeds reported apart, and held-out seeds left out of the fit.
#[test]
fn the_acceptance_rule_holds_per_condition_with_holdouts() {
    let mut s = spec(Method::Sample { settings: 10 });
    let point = |step, value| SeriesPoint {
        condition: String::new(),
        step,
        value,
    };
    s.series = vec![SeriesTarget {
        metric: "m1".into(),
        holdout_from: Some(30),
        points: vec![point(10, 2.0), point(20, 4.0), point(30, 8.0)],
        ..Default::default()
    }];
    s.rules = vec![
        AcceptRule {
            series: 0,
            measure: Measure::PeakHeight,
            op: RuleOp::Within,
            value: 0.1,
        },
        AcceptRule {
            series: 0,
            measure: Measure::Extinction,
            op: RuleOp::Le,
            value: 0.0,
        },
    ];
    let mut c = Calibration::new(s).unwrap();
    let obs = |cond: &str, series: Vec<f64>, holdout: bool, m1: f64| RunObservation {
        condition: cond.into(),
        targets: vec![m1, 1.0],
        series: vec![series],
        extinct: vec![false],
        holdout,
        ..Default::default()
    };
    c.observe_runs(
        &[vec![3.0, 0.4]],
        vec![vec![
            // x follows the record to step 20, then stays low (held out from 30).
            obs("kind = x", vec![2.0, 4.0, 4.0], false, 10.0),
            obs("kind = x", vec![2.0, 4.2, 4.0], false, 10.0),
            // A held-out seed, far off; it doesn't count in the fit.
            obs("kind = x", vec![9.0, 9.0, 9.0], true, 99.0),
            // y peaks too high.
            obs("kind = y", vec![2.0, 6.0, 8.0], false, 10.0),
        ]],
    );
    let r = c.result();
    assert_eq!(r.best_distance, 0.0, "the held-out run isn't in the fit");
    let x = &r.acceptance[0];
    assert_eq!(x.condition, "kind = x");
    assert!(x.passed, "{x:?}");
    assert!((x.rules[0].value - 4.1 / 4.0).abs() < 1e-12);
    assert_eq!(x.rules[0].holdout_steps, Some(0.5));
    assert_eq!(x.rules[0].holdout_steps_passed, Some(false));
    assert_eq!(x.rules[0].holdout_seeds_passed, Some(false));
    assert!(!r.acceptance[1].passed);
    assert_eq!(r.series_fits.len(), 2);
    assert_eq!(r.series_fits[0].steps, [10, 20, 30]);
    assert!(r.holdout_seed_distance.unwrap() > 1.0);
}

#[test]
fn refuses_bad_specs() {
    let mut s = spec(Method::AbcSmc {
        particles: 10,
        waves: 2,
        quantile: 0.5,
    });
    s.parameters[0].max = -1.0;
    assert_eq!(
        Calibration::new(s).unwrap_err(),
        CalibrationError::BadRange("a".into())
    );
    let mut s = spec(Method::GpEi {
        initial: 2,
        batch: 1,
        waves: 1,
    });
    assert!(matches!(
        Calibration::new(s.clone()),
        Err(CalibrationError::BadMethod(_))
    ));
    s.targets.clear();
    assert_eq!(
        Calibration::new(s).unwrap_err(),
        CalibrationError::NoTargets
    );
}
