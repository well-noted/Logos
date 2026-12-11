#[test]
fn numbers_are_read_from_an_answer_as_a_student_writes_them() {
    use super::numbers_in;
    assert_eq!(numbers_in("about 227 sheep"), vec![227.0]);
    assert_eq!(numbers_in("-3.5"), vec![-3.5]);
    assert_eq!(numbers_in("(−2) or (-2)"), vec![2.0, -2.0]);
    assert_eq!(numbers_in("1e3 runs, 0.5"), vec![1000.0, 0.5]);
    assert_eq!(numbers_in("between 200 and 250"), vec![200.0, 250.0]);
    assert_eq!(numbers_in("3-4"), vec![3.0, 4.0]);
    assert_eq!(numbers_in("1,234"), vec![1.0, 234.0]);
    assert_eq!(numbers_in(".5 and 5."), vec![0.5, 5.0]);
    assert!(numbers_in("no numbers - here.").is_empty());
}

#[test]
fn an_answer_is_marked_against_its_key_with_an_absolute_or_relative_tolerance() {
    use super::{AnswerKey, Mark};
    let abs = AnswerKey {
        question: "Q".into(),
        expected: "227".into(),
        tolerance: Some(5.0),
        percent: false,
    };
    // The bounds are inclusive.
    assert_eq!(abs.mark("232").0, Mark::Within);
    assert_eq!(abs.mark("222").0, Mark::Within);
    assert_eq!(abs.mark("about 227 sheep").1, "exact");
    assert_eq!(abs.mark("232.0001").0, Mark::Outside);
    assert_eq!(
        abs.mark("240"),
        (Mark::Outside, "off by 13, more than 5".into())
    );
    // Floating point at the bound still counts as on it.
    let tenth = AnswerKey {
        expected: "0.3".into(),
        tolerance: Some(0.1),
        ..abs.clone()
    };
    assert_eq!(tenth.mark("0.4").0, Mark::Within);
    assert_eq!(tenth.mark("0.2").0, Mark::Within);
    // A relative tolerance is a percent of the expected value, negative values too.
    let pct = AnswerKey {
        expected: "-200".into(),
        tolerance: Some(10.0),
        percent: true,
        ..abs.clone()
    };
    assert_eq!(pct.tolerance_text(), "\u{b1} 10 %");
    assert_eq!(pct.mark("-220").0, Mark::Within);
    assert_eq!(pct.mark("-180").0, Mark::Within);
    assert_eq!(pct.mark("-221").0, Mark::Outside);
    // A tolerance of 0 asks for the number itself.
    let exact = AnswerKey {
        expected: "4".into(),
        tolerance: Some(0.0),
        ..abs.clone()
    };
    assert_eq!(exact.mark("4.0").0, Mark::Within);
    assert_eq!(exact.mark("4.01").0, Mark::Outside);
    // No number, or several, is for the instructor to read; no answer is missing.
    assert_eq!(
        abs.mark("a lot"),
        (Mark::Review, "no number in the answer".into())
    );
    assert_eq!(
        abs.mark("between 200 and 250"),
        (Mark::Review, "2 numbers in the answer".into())
    );
    assert_eq!(abs.mark("  ").0, Mark::Missing);
    // An expected answer with no number can't take a tolerance.
    let odd = AnswerKey {
        expected: "many".into(),
        ..abs.clone()
    };
    assert_eq!(odd.mark("5").0, Mark::Review);
    // Without a tolerance, the text must match, ignoring case and spaces.
    let text = AnswerKey {
        question: "Q".into(),
        expected: "The sheep  die out".into(),
        tolerance: None,
        percent: false,
    };
    assert_eq!(text.tolerance_text(), "");
    assert_eq!(text.mark(" the SHEEP die out ").0, Mark::Within);
    assert_eq!(text.mark("The sheep die out.").0, Mark::Within);
    let no = AnswerKey {
        expected: "no".into(),
        ..text.clone()
    };
    assert_eq!(no.mark("No.").0, Mark::Within);
    assert_eq!(no.mark("\"no!\"").0, Mark::Within);
    assert_eq!(no.mark("Yes.").0, Mark::Outside);
    assert_eq!(no.mark("not really").0, Mark::Outside);
    assert_eq!(text.mark("the wolves die out").0, Mark::Outside);
}

#[test]
fn a_preset_keeps_its_answer_key_and_old_presets_read_without_one() {
    use super::{Answer, AnswerKey, Mark, Notes, Preset};
    use toml_edit::DocumentMut;
    let old: DocumentMut = "[presets.Old]\nquestions = [\"How many?\"]\n"
        .parse()
        .unwrap();
    let p = Preset::get(&old, "Old").unwrap();
    assert!(p.keys.is_empty());
    assert_eq!(p.questions, ["How many?"]);
    let mut doc = DocumentMut::new();
    let keyed = Preset {
        name: "Keyed".into(),
        questions: vec![
            "How many sheep?".into(),
            "What happens?".into(),
            "Unkeyed".into(),
        ],
        keys: vec![
            AnswerKey {
                question: "How many sheep?".into(),
                expected: "227".into(),
                tolerance: Some(5.0),
                percent: false,
            },
            AnswerKey {
                question: "What happens?".into(),
                expected: "They die out".into(),
                tolerance: None,
                percent: false,
            },
            AnswerKey {
                question: "Unkeyed".into(),
                expected: "  ".into(),
                tolerance: Some(1.0),
                percent: true,
            },
        ],
        ..Preset::default()
    };
    keyed.to_doc(&mut doc);
    let text = doc.to_string();
    assert!(
        text.contains("keys = [") && !text.contains("Unkeyed\", expected"),
        "{text}"
    );
    let back = Preset::get(&text.parse().unwrap(), "Keyed").unwrap();
    // A key with no expected answer isn't kept.
    assert_eq!(back.keys, keyed.keys[..2].to_vec());
    let notes = Notes {
        answers: vec![
            Answer {
                question: "How many sheep?".into(),
                answer: "240".into(),
            },
            Answer {
                question: "What happens?".into(),
                answer: "they die out".into(),
            },
        ],
        ..Notes::default()
    };
    let marks = back.marked_answers(&notes);
    assert_eq!(
        marks.iter().map(|m| m.mark).collect::<Vec<_>>(),
        [Mark::Outside, Mark::Within]
    );
    assert_eq!(marks[0].tolerance, "\u{b1} 5");
    assert_eq!(marks[0].answer, "240");
    assert!(Preset::default().marked_answers(&notes).is_empty());
}

use super::*;

#[test]
fn a_part_says_what_run_and_the_next_part_still_need() {
    let mut part = Preset {
        name: "Part A".into(),
        repetitions: 1,
        questions: vec![
            "Variable Chosen (in Step 3)".into(),
            "What happened?".into(),
        ],
        picks: vec![Pick {
            question: "Variable Chosen (in Step 3)".into(),
            options: vec!["mean energy".into()],
            reporters: vec!["mean-energy".into()],
        }],
        ..Preset::default()
    };
    let mut notes = Notes::default();
    assert_eq!(
        part.run_missing(&notes),
        [
            "your hypothesis",
            "your reasoning",
            "your choice of Variable Chosen (in Step 3)"
        ]
    );
    notes.hypothesis = "More food, more energy.".into();
    notes.answers.push(Answer {
        question: "Variable Chosen (in Step 3)".into(),
        answer: "mean energy".into(),
    });
    assert_eq!(part.run_missing(&notes), ["your reasoning"]);
    assert_eq!(part.unanswered(&notes), ["What happened?"]);
    // The instructor asks only for the hypothesis; a form without a reasoning field asks none.
    part.before_run = Some(vec!["hypothesis".into()]);
    assert!(part.run_missing(&notes).is_empty());
    part.before_run = None;
    part.form = vec![FormItem::Field {
        label: "Hypothesis".into(),
        fills: "hypothesis".into(),
        question: String::new(),
    }];
    assert!(part.run_missing(&notes).is_empty());

    // Kept in the settings only where they differ from the defaults.
    part.before_next = Some(vec!["runs".into(), "answers".into()]);
    part.keep_hypothesis = true;
    let mut doc = DocumentMut::new();
    part.to_doc(&mut doc);
    let text = doc.to_string();
    assert!(
        text.contains("before_next = [\"runs\", \"answers\"]")
            && text.contains("keep_hypothesis = true"),
        "{text}"
    );
    assert!(!text.contains("before_run"));
    assert_eq!(Preset::get(&doc, "Part A"), Some(part.clone()));
    assert_eq!(part.next_needs(), ["runs", "answers"]);
    assert_eq!(Preset::default().next_needs(), NEXT_NEEDS);

    // The run's record says whether the hypothesis changed after Run.
    let record = AssignmentRecord {
        hypothesis: Some("More food, more energy.".into()),
        reasoning: Some(String::new()),
        ..AssignmentRecord::default()
    };
    assert!(!record.notes_changed(&notes));
    notes.hypothesis = "Less energy.".into();
    assert!(record.notes_changed(&notes));
    assert!(!AssignmentRecord::default().notes_changed(&notes));
}

#[test]
fn an_experiment_part_asks_for_pictures_of_chosen_runs() {
    let part = Preset {
        name: "Part A".into(),
        repetitions: 2,
        pictures: vec![
            PictureSpec {
                tick: Some(500),
                runs: FIRST_OF_EACH_VALUE.into(),
            },
            PictureSpec {
                tick: None,
                runs: "4".into(),
            },
        ],
        form: vec![FormItem::Pictures {
            label: "Take a screenshot at tick 500".into(),
        }],
        ..Preset::default()
    };
    let mut doc = DocumentMut::new();
    part.to_doc(&mut doc);
    let text = doc.to_string();
    assert!(
        text.contains(
            "pictures = [{ tick = 500, runs = \"first of each value\" }, { runs = \"4\" }]"
        ),
        "{text}"
    );
    assert_eq!(Preset::get(&doc, "Part A"), Some(part.clone()));
    // Two runs per value, sequential: runs 1 and 2 at 5, 3 and 4 at 16.
    let runs: Vec<(u64, String)> = [(1, "5"), (2, "5"), (3, "16"), (4, "16")]
        .into_iter()
        .map(|(n, v)| (n, v.to_owned()))
        .collect();
    assert_eq!(part.pictures[0].runs_of(&runs), [1, 3]);
    assert_eq!(part.pictures[1].runs_of(&runs), [4]);
    let first = PictureSpec {
        tick: Some(0),
        runs: "first".into(),
    };
    assert_eq!(first.runs_of(&runs), [1]);
    let every = PictureSpec {
        tick: Some(10),
        runs: "every".into(),
    };
    assert_eq!(every.runs_of(&runs), [1, 2, 3, 4]);
    assert_eq!(
        part.pictures[0].text(),
        "At tick 500 of the first run of each value"
    );
    assert_eq!(part.pictures[1].text(), "At the end of run 4");
    assert_eq!(part.pictures[0].name(3), "Run 3 at tick 500");
    assert_eq!(part.pictures[1].name(4), "Run 4 at the end");
}

#[test]
fn a_picture_is_of_the_run_whose_settings_and_seed_it_has() {
    let s = Snapshot {
        name: "Run 3 at tick 500".into(),
        tick: 500.0,
        settings: vec![
            LockedValue {
                name: "food-value".into(),
                value: "16".into(),
            },
            LockedValue {
                name: "regrow-rate".into(),
                value: "1.5".into(),
            },
        ],
        seed: Some(3),
        run: Some(3),
        ..Snapshot::default()
    };
    let run = |food: &str, seed: &str| {
        vec![
            ("food-value".to_owned(), food.to_owned()),
            ("regrow-rate".to_owned(), "1.50".to_owned()),
            (SEED.to_owned(), seed.to_owned()),
        ]
    };
    assert!(picture_of_run(&s, &run("16", "3")));
    assert!(!picture_of_run(&s, &run("16", "4")), "another seed");
    assert!(!picture_of_run(&s, &run("5", "3")), "another value");
    let json = serde_json::to_string(&s).unwrap();
    assert!(json.contains("\"run\":3"), "{json}");
    let back: Snapshot = serde_json::from_str(&json).unwrap();
    assert_eq!(back, s);
}

#[test]
fn an_observation_part_and_its_snapshots() {
    let part = Preset {
        name: "Part C".into(),
        kind: PartKind::Observe,
        repetitions: 1,
        snapshots: vec![SnapshotSpec {
            name: "At tick 200".into(),
            questions: vec!["How many wolves?".into()],
        }],
        ..Preset::default()
    };
    let mut doc = DocumentMut::new();
    part.to_doc(&mut doc);
    assert!(doc.to_string().contains("kind = \"observe\""), "{doc}");
    assert_eq!(Preset::get(&doc, "Part C"), Some(part));
    // An experiment part writes no kind.
    let mut plain = DocumentMut::new();
    Preset {
        name: "A".into(),
        ..Preset::default()
    }
    .to_doc(&mut plain);
    assert!(!plain.to_string().contains("kind"));

    let mut snap = Snapshot {
        name: "At tick 200".into(),
        tick: 200.0,
        seed: Some(42),
        setup: "setup".into(),
        go: "go".into(),
        log: vec![LogEvent {
            tick: 120.0,
            kind: "set".into(),
            name: "wolf-gain-from-food".into(),
            value: "30".into(),
        }],
        ..Snapshot::default()
    };
    assert_eq!(snap.not_replayable(), None);
    assert_eq!(
        snap.replay_go(),
        "if ticks = 120 [ set wolf-gain-from-food 30 ]\ngo"
    );
    snap.log.push(LogEvent {
        tick: 150.0,
        kind: "press".into(),
        name: "save movie".into(),
        value: String::new(),
    });
    assert!(snap.not_replayable().unwrap().contains("save movie"));
    snap.seed = None;
    assert!(snap.not_replayable().unwrap().contains("set up"));

    assert!(same_shown("12.3", "12.3456", Some(1)));
    assert!(!same_shown("12.3", "12.4", Some(1)));
    assert!(same_shown("12", "12.0000000001", None));
    assert!(same_shown("\"done\"", "done", None));
}

#[test]
fn a_part_keeps_its_form_and_picks() {
    let part = Preset {
        name: "Part A".into(),
        questions: vec!["Variable Chosen".into(), "What happened?".into()],
        repetitions: 1,
        picks: vec![Pick {
            question: "Variable Chosen".into(),
            options: vec![
                "“mean energy per forager”".into(),
                "“average time in patch”".into(),
            ],
            reporters: vec!["forager-energy".into(), "time-in-patch".into()],
        }],
        form: vec![
            FormItem::Field {
                label: "Variable Chosen".into(),
                fills: "answer".into(),
                question: "Variable Chosen".into(),
            },
            FormItem::Field {
                label: "Hypothesis".into(),
                fills: "hypothesis".into(),
                question: String::new(),
            },
            FormItem::Runs {
                columns: vec!["Parameter Value 1:".into()],
                rows: vec!["Variable value for Result 1".into(), "Average".into()],
            },
            FormItem::Grid {
                corner: "Values to record".into(),
                columns: vec!["1 forager".into()],
                rows: vec!["Number of ticks".into()],
                reporters: vec!["ticks".into()],
            },
            FormItem::Question {
                question: "What happened?".into(),
            },
        ],
        ..Preset::default()
    };
    let mut doc = DocumentMut::new();
    part.to_doc(&mut doc);
    assert_eq!(Preset::get(&doc, "Part A"), Some(part.clone()));
    // The form reads a line an element.
    assert!(
        doc.to_string()
            .contains("form = [\n  { kind = \"field\", label = \"Variable Chosen\""),
        "{doc}"
    );
    // The chosen variable is the reporter of the option answered; the document's words name
    // a measure.
    let answer = |a: &str| Answer {
        question: "Variable Chosen".into(),
        answer: a.into(),
    };
    assert_eq!(part.measure_chosen(&[]), None);
    assert_eq!(
        part.measure_chosen(&[answer("“average time in patch”")]),
        Some("time-in-patch".into())
    );
    assert_eq!(
        part.wording("forager-energy").as_deref(),
        Some("mean energy per forager")
    );
    assert_eq!(part.wording("ticks").as_deref(), Some("Number of ticks"));
    assert_eq!(part.wording("count foragers"), None);
}

#[test]
fn a_part_where_the_student_chooses() {
    let choice = |name: &str, value: &str| PresetChoice {
        name: name.into(),
        values: vec!["1".into(), value.into(), "10".into()],
        min: Some(1.0),
        max: Some(10.0),
        value: value.into(),
    };
    let part = Preset {
        name: "Part A".into(),
        locked: vec![LockedValue {
            name: "init-foragers".into(),
            value: "10".into(),
        }],
        choices: vec![choice("move-dist", "1"), choice("search-cost", "3")],
        repetitions: 4,
        ..Preset::default()
    };
    // It reads back as written, and without choices the table has none.
    let mut doc = DocumentMut::new();
    part.to_doc(&mut doc);
    assert_eq!(Preset::get(&doc, "Part A"), Some(part.clone()));
    assert!(
        doc.to_string()
            .contains("choices = [{ name = \"move-dist\""),
        "{doc}"
    );
    let mut plain = DocumentMut::new();
    Preset {
        name: "B".into(),
        ..Preset::default()
    }
    .to_doc(&mut plain);
    assert!(!plain.to_string().contains("choices"));

    // Before the choice nothing more is locked, and no sweep can start.
    assert_eq!(part.with_choice(None), part);
    assert!(part.refuse("search-cost", &["7".into()]).is_none());
    assert!(part.sweep("x").is_err());
    // After it, the chosen one is varied and the other held at its value.
    let chose = part.with_choice(Some("SEARCH-COST"));
    assert_eq!(chose.parameters[0].name, "search-cost");
    assert_eq!(chose.parameters[0].values, ["1", "3", "10"]);
    assert!(chose.choices.is_empty());
    assert_eq!(
        chose
            .locked
            .iter()
            .map(|l| format!("{}={}", l.name, l.value))
            .collect::<Vec<_>>(),
        ["init-foragers=10", "move-dist=1"]
    );
    assert!(chose.refuse("move-dist", &["5".into()]).is_some());
    assert!(chose.refuse("search-cost", &["7".into()]).is_none());
    assert!(chose.refuse("search-cost", &["70".into()]).is_some());
    assert_eq!(chose.sweep("x").unwrap().parameter, "search-cost");
    // A name it doesn't offer chooses nothing.
    assert_eq!(part.with_choice(Some("food-value")), part);
}

fn run(n: u64, value: &str, steps: u64, metric: Option<f64>) -> RunFinal {
    RunFinal {
        run: n,
        settings: vec![
            ("patch-yield".into(), value.into()),
            ("foragers".into(), "5".into()),
            (SEED.into(), n.to_string()),
        ],
        steps,
        values: vec![metric],
    }
}

#[test]
fn summary_groups_by_value_in_numeric_order() {
    let runs = vec![
        run(1, "10", 1000, Some(4.0)),
        run(2, "10", 1000, Some(6.0)),
        run(3, "2", 800, Some(1.0)),
        run(4, "2", 1000, Some(3.0)),
        run(5, "5", 1000, None),
    ];
    let s = summarize(&runs, &["mean-energy".into()], "patch-yield");
    assert_eq!(s.metrics, ["mean-energy", FINAL_TICK]);
    let values: Vec<&str> = s.groups.iter().map(|g| g.value.as_str()).collect();
    assert_eq!(values, ["2", "5", "10"]);
    let two = s.groups[0].stats[0].unwrap();
    assert_eq!((two.n, two.mean, two.min, two.max), (2, 2.0, 1.0, 3.0));
    assert!((two.sd.unwrap() - 2f64.sqrt()).abs() < 1e-12);
    // A run whose metric isn't a number counts in no statistic but keeps its tick.
    assert_eq!(s.groups[1].stats[0], None);
    assert_eq!(s.groups[1].stats[1].unwrap().mean, 1000.0);
    assert_eq!(s.groups[0].stats[1].unwrap().min, 800.0);
    assert_eq!(s.groups[2].runs, [1, 2]);
    assert!(s.also_varied.is_empty());
    // One run gives no standard deviation.
    assert_eq!(Stats::of(&[3.0]).unwrap().sd, None);
}

#[test]
fn chart_draws_points_and_means() {
    let runs = vec![
        run(1, "1", 10, Some(4.0)),
        run(2, "1", 10, Some(6.0)),
        run(3, "20", 10, Some(9.0)),
    ];
    let s = summarize(&runs, &["energy <here>".into()], "patch-yield");
    let svg = chart_svg(&s, 0, ChartStyle::PRINT).unwrap();
    assert_eq!(svg.matches("<circle").count(), 3);
    assert!(svg.contains("<polyline"), "{svg}");
    assert!(svg.contains("mean 5"), "{svg}");
    assert!(svg.contains("energy &lt;here&gt;"), "{svg}");
    let none = summarize(&[run(1, "1", 10, None)], &["x".into()], "patch-yield");
    assert!(chart_svg(&none, 0, ChartStyle::PRINT).is_none());
}

#[test]
fn notes_and_presets_round_trip_through_the_settings_file() {
    let mut doc: DocumentMut = "format = 1\n[experiments.sweep]\nworkers = 2\n"
        .parse()
        .unwrap();
    let notes = Notes {
        hypothesis: "More yield, more energy".into(),
        reasoning: "Foragers eat more \"quickly\"\nwhen patches regrow".into(),
        answers: vec![Answer {
            question: "What happened at 20?".into(),
            answer: "It leveled off".into(),
        }],
    };
    notes.to_doc(&mut doc, "sweep");
    assert_eq!(Notes::from_doc(&doc, "sweep"), notes);
    Notes::default().to_doc(&mut doc, "sweep");
    assert!(!doc.to_string().contains("notes"), "{doc}");

    let preset = Preset {
        name: "Part A".into(),
        instructions: "Vary the yield.".into(),
        parameters: vec![PresetParameter {
            name: "patch-yield".into(),
            values: vec!["2".into(), "5".into(), "10".into()],
            min: Some(1.0),
            max: Some(20.0),
        }],
        locked: vec![LockedValue {
            name: "foragers".into(),
            value: "5".into(),
        }],
        metrics: vec!["mean-energy".into()],
        repetitions: 4,
        stop_tick: 1000,
        questions: vec!["Was your hypothesis right?".into()],
        choices: vec![],
        ..Preset::default()
    };
    preset.to_doc(&mut doc);
    let text = doc.to_string();
    let back: DocumentMut = text.parse().unwrap();
    assert_eq!(Preset::get(&back, "Part A"), Some(preset.clone()));
    assert_eq!(Preset::all(&back).len(), 1);
    assert!(text.contains("workers = 2"), "{text}");
}

#[test]
fn a_preset_refuses_changes_to_locked_sliders_and_values_out_of_range() {
    let preset = Preset {
        name: "Part A".into(),
        parameters: vec![PresetParameter {
            name: "patch-yield".into(),
            values: vec!["2".into()],
            min: Some(1.0),
            max: Some(20.0),
        }],
        locked: vec![LockedValue {
            name: "foragers".into(),
            value: "5".into(),
        }],
        ..Preset::default()
    };
    assert_eq!(preset.refuse("FORAGERS", &["5.0".into()]), None);
    let why = preset.refuse("foragers", &["6".into()]).unwrap();
    assert!(why.contains("locked at 5 by the preset Part A"), "{why}");
    assert!(preset.refuse("foragers", &[]).is_some());
    assert_eq!(
        preset.refuse("patch-yield", &["1".into(), "20".into()]),
        None
    );
    let why = preset
        .refuse("patch-yield", &["0".into(), "5".into(), "25".into()])
        .unwrap();
    assert!(why.contains("from 1 to 20; 0, 25 are outside it"), "{why}");
    assert!(preset.refuse("patch-yield", &[]).is_some());
    assert_eq!(preset.refuse("other", &["3".into()]), None);
}

#[test]
fn a_one_factor_sweep_is_added_to_the_model_and_kept_to_its_preset() {
    let model = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[globals [ x ]\nto setup end\nto go end]]></code>\n  <widgets>\n  </widgets>\n  <info></info>\n</model>\n";
    let mut n = Nlogox::parse(model.to_owned()).unwrap();
    let preset = Preset {
        name: "Part B".into(),
        parameters: vec![PresetParameter {
            name: "foragers".into(),
            values: vec!["1".into(), "5".into(), "20".into()],
            ..PresetParameter::default()
        }],
        locked: vec![LockedValue {
            name: "patch-yield".into(),
            value: "10".into(),
        }],
        metrics: vec!["mean-energy".into(), "count turtles".into()],
        repetitions: 4,
        stop_tick: 0,
        ..Preset::default()
    };
    let spec = preset.sweep("Foragers & yield").unwrap();
    add_one_factor(&mut n, &spec).unwrap();
    assert!(add_one_factor(&mut n, &spec).is_err());
    let e = crate::find_experiment(n.text(), "Foragers & yield").unwrap();
    // Four seeds per value, in place of four unseeded repetitions.
    assert_eq!(e.repetitions, 1);
    let seeds = e.variables.iter().find(|v| v.name == SEED).unwrap();
    assert_eq!(seeds.values, ["1", "2", "3", "4"]);
    assert_eq!(e.time_limit, 0);
    assert!(!e.run_metrics_every_step);
    assert_eq!(e.metrics, ["mean-energy", "count turtles"]);
    assert_eq!(e.runs().len(), 12);
    assert!(preset.check(&e).is_empty(), "{:?}", preset.check(&e));
    let mut changed = e.clone();
    changed.variables.retain(|v| v.name != "patch-yield");
    assert_eq!(preset.check(&changed).len(), 1);

    let mut timed = spec.clone();
    timed.name = "timed".into();
    timed.stop_tick = 1000;
    add_one_factor(&mut n, &timed).unwrap();
    assert_eq!(
        crate::find_experiment(n.text(), "timed")
            .unwrap()
            .time_limit,
        1000
    );
}

#[test]
fn deviations_name_each_unlocked_or_changed_setting_with_its_default() {
    let preset = Preset {
        name: "Part A".into(),
        parameters: vec![PresetParameter {
            name: "patch-yield".into(),
            values: vec!["2".into(), "10".into()],
            min: Some(1.0),
            max: Some(20.0),
        }],
        locked: vec![
            LockedValue {
                name: "foragers".into(),
                value: "5".into(),
            },
            LockedValue {
                name: "regrow?".into(),
                value: "true".into(),
            },
        ],
        metrics: vec!["count turtles".into()],
        ..Preset::default()
    };
    let var = |name: &str, values: &[&str]| crate::behaviorspace::Variable {
        name: name.into(),
        values: values.iter().map(|v| v.to_string()).collect(),
    };
    let model = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[to setup end\nto go end]]></code>\n  <widgets>\n  </widgets>\n  <info></info>\n</model>\n";
    let mut n = Nlogox::parse(model.to_owned()).unwrap();
    add_one_factor(&mut n, &preset.sweep("A").unwrap()).unwrap();
    let mut e = crate::find_experiment(n.text(), "A").unwrap();
    assert!(preset.deviations(&e, &[]).is_empty());

    // foragers changed and unlocked; regrow? unlocked but back at its default; a yield of
    // 30 changed without unlocking it.
    e.variables
        .retain(|v| v.name != "foragers" && v.name != "patch-yield");
    e.variables.push(var("foragers", &["8"]));
    e.variables.push(var("patch-yield", &["2", "30"]));
    let mut doc = DocumentMut::new();
    add_unlock(&mut doc, "A", "foragers", "2026-11-01T18:00:00-07:00");
    add_unlock(&mut doc, "A", "regrow?", "2026-11-01T18:01:00-07:00");
    add_unlock(&mut doc, "A", "FORAGERS", "later");
    let unlocks = unlocks_of(&doc, "A");
    assert_eq!(unlocks.len(), 2);
    assert_eq!(unlocks[0].at, "2026-11-01T18:00:00-07:00");
    let d = preset.deviations(&e, &unlocks);
    assert_eq!(
        d,
        [
            Deviation {
                name: "foragers".into(),
                default: "5".into(),
                used: "8".into(),
                unlocked: Some("2026-11-01T18:00:00-07:00".into()),
            },
            Deviation {
                name: "regrow?".into(),
                default: "true".into(),
                used: "true".into(),
                unlocked: Some("2026-11-01T18:01:00-07:00".into()),
            },
            Deviation {
                name: "patch-yield".into(),
                default: "values from 1 to 20".into(),
                used: "2, 30".into(),
                unlocked: None,
            },
        ]
    );
    let record = AssignmentRecord {
        preset: "Part A".into(),
        deviations: d,
        ..Default::default()
    };
    let lines = record.lines();
    assert_eq!(lines.len(), 4);
    assert!(lines[1].starts_with(
        "foragers: the assignment has 5, these runs used 8 (unlocked 2026-11-01 18:00)"
    ));
    assert!(
        lines[3].ends_with("(changed without unlocking it)"),
        "{}",
        lines[3]
    );
    let dir = tempfile::tempdir().unwrap();
    record.write(dir.path()).unwrap();
    assert_eq!(AssignmentRecord::read(dir.path()), Some(record));
    let none = AssignmentRecord {
        preset: "Part A".into(),
        deviations: vec![],
        ..Default::default()
    };
    assert_eq!(
        none.lines(),
        ["No settings deviated from the assignment (preset Part A)."]
    );
}
