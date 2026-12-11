use super::*;
use crate::classroom::{Answer, FormItem, Pick, summarize};

fn report() -> Report {
    let runs: Vec<RunFinal> = [("1", 3.0, 1000), ("1", 5.0, 1000), ("20", 9.0, 640)]
        .iter()
        .enumerate()
        .map(|(i, (v, m, steps))| RunFinal {
            run: i as u64 + 1,
            settings: vec![("foragers".into(), (*v).into())],
            steps: *steps,
            values: vec![Some(*m)],
        })
        .collect();
    Report {
        experiment: "Part B | foragers".into(),
        model: "Patch Choice.nlogox".into(),
        made: "2026-11-01 14:00".into(),
        runs_started: "2026-11-01 13:50".into(),
        parameter: "foragers".into(),
        values: vec!["1".into(), "20".into()],
        repetitions: 2,
        stop: "when the model stops itself".into(),
        metrics: vec!["mean-energy".into()],
        held: vec![("patch-yield".into(), "10".into(), true)],
        preset: Some("Part B".into()),
        instructions: "Vary the number of foragers.".into(),
        notes: Notes {
            hypothesis: "More foragers, <less> energy".into(),
            reasoning: String::new(),
            answers: vec![Answer {
                question: "What happened?".into(),
                answer: "Energy rose".into(),
            }],
        },
        summary: Some(summarize(&runs, &["mean-energy".into()], "foragers")),
        seeds: vec![(1, Some("-12345".into())), (2, None), (3, Some("7".into()))],
        runs,
        model_hash: Some("abc".into()),
        model_hash_now: Some("abc".into()),
        logos_version: "0.0.0".into(),
        engine: "NetLogo 7.0.4".into(),
        assignment: None,
        labels: vec![("mean-energy\n".into(), "Mean energy".into())],
        instructions_html: None,
    }
}

#[test]
fn the_whole_assignment_puts_each_answer_under_its_question() {
    let a = WorkedAssignment {
        title: "Patch Choice".into(),
        student: "Ada".into(),
        made: "2026-11-02 21:00".into(),
        made_how: "Exported".into(),
        instructions_html: "<p>Read <strong>both</strong> parts.</p>".into(),
        author: "Instructor, ABC 101".into(),
        credit: "Model: A. Modeler.".into(),
        parts: vec![
            WorkedPart {
                name: "Part B".into(),
                instructions_html: "<p>Vary the foragers.</p>".into(),
                questions: vec!["Why?".into(), "What happened?".into()],
                work: Work::Experiment {
                    report: Box::new(report()),
                    chosen: Some("foragers".into()),
                },
                ..Default::default()
            },
            WorkedPart {
                name: "Part C".into(),
                questions: vec!["What did you see?".into()],
                ..Default::default()
            },
        ],
    };
    let page = a.html();
    let at = |s: &str| page.find(s).unwrap_or_else(|| panic!("{s} not in {page}"));
    // The title, the instructions as rendered, then the parts in order.
    assert!(at("<h1>Patch Choice</h1>") < at("<strong>both</strong>"));
    assert!(at("Ada · Exported 2026-11-02 21:00") < at("1. Part B"));
    // Printed, every page names the student and the assignment, and is numbered.
    assert!(page.contains("@top-left{content:\"Ada · Patch Choice\""));
    assert!(page.contains("counter(page) \" of \" counter(pages)"));
    assert!(
        at("1. Part B") < at("Vary the foragers.") && at("Vary the foragers.") < at("2. Part C")
    );
    // The choice, the notes, the results, then each question with its answer under it.
    assert!(
        at("You chose to vary <code>foragers</code>: 1, 20; 2 runs per value") < at(">Hypothesis<")
    );
    assert!(page.contains("More foragers, &lt;less&gt; energy"));
    assert!(at(">Reasoning<") < at("Not written."));
    assert!(at("<h3>Results</h3>") < at("<svg") && at("<svg") < at(">Why?<"));
    assert!(at(">Why?<") < at("Not answered.") && at("Not answered.") < at(">What happened?<"));
    assert!(at(">What happened?<") < at("Energy rose"));
    // A part not started says so, its question unanswered, and the credit ends the page.
    assert!(!page[..at("2. Part C")].contains("Not done"));
    assert!(at("2. Part C <span class=\"status\">Not done</span>") < at("Not started."));
    assert!(at(">What did you see?<") < page.rfind("Not answered.").unwrap());
    assert!(at("Model: A. Modeler.") > at(">What did you see?<"));
    // Who made the assignment and the model's credit, a line each.
    assert!(page.contains(
        "<footer class=\"credit\"><p>Assignment by Instructor, ABC 101</p><p>Model: A. Modeler.</p></footer>"
    ));
    // Seeds and hashes stay in the part's own report.
    assert!(!page.contains("-12345") && !page.contains("SHA-256"));
}

#[test]
fn markdown_lays_out_every_part() {
    let md = report().markdown(&[Some("Part B chart 1.svg".into()), None]);
    for part in [
        "# Part B | foragers",
        "## Instructions",
        "| Held constant | patch-yield = 10 (locked) |",
        "## Hypothesis\n\nMore foragers, <less> energy",
        "## Reasoning\n\n_(not written)_",
        "### Mean energy (mean-energy)",
        "| 1 | 2 | 4 | 1.41 | 3 | 5 |",
        "| 20 | 1 | 9 |  | 9 | 9 |",
        "![mean-energy against foragers](Part%20B%20chart%201.svg)",
        "### final tick",
        "| 3 | 20 | 9 | 640 |",
        "**What happened?**\n\nEnergy rose",
        "SHA-256 when the runs started was abc; the file has the same hash now",
        "| 2 | 1 | not recorded |",
    ] {
        assert!(md.contains(part), "missing {part:?} in\n{md}");
    }
}

#[test]
fn html_is_one_page_with_its_charts() {
    let mut r = report();
    r.model_hash_now = Some("def".into());
    let page = r.html();
    assert!(page.starts_with("<!doctype html>"));
    assert_eq!(
        page.matches("<svg").count(),
        2,
        "a chart per metric and the final tick"
    );
    assert!(page.contains("More foragers, &lt;less&gt; energy"));
    assert!(page.contains("the file has changed since (now def)"));
    assert!(page.contains("<td>-12345</td>"));
    assert!(!page.contains("deviated"));
    r.assignment = Some(AssignmentRecord {
        preset: "Part B".into(),
        deviations: vec![crate::classroom::Deviation {
            name: "patch-yield".into(),
            default: "10".into(),
            used: "12".into(),
            unlocked: Some("2026-11-01 18:00".into()),
        }],
        ..Default::default()
    });
    let page = r.html();
    let top = page.find("deviated from the assignment").unwrap();
    assert!(top < page.find("<h2>Instructions</h2>").unwrap());
    assert!(page.contains("<li>patch-yield: the assignment has 10, these runs used 12 (unlocked 2026-11-01 18:00)</li>"));
    let md = r.markdown(&[]);
    assert!(
        md.starts_with(
            "# Part B | foragers\n\n**These settings deviated from the assignment (preset \
                 Part B):**\n\n- patch-yield"
        ),
        "{md}"
    );
    r.assignment = Some(AssignmentRecord {
        preset: "Part B".into(),
        deviations: vec![],
        ..Default::default()
    });
    assert!(
        r.markdown(&[])
            .contains("**No settings deviated from the assignment (preset Part B).**")
    );
}

/// The document's form for a part: its fields, the table of runs and a grid of measures,
/// then a question, as the import keeps them.
fn form() -> (Vec<FormItem>, Vec<Pick>) {
    let field = |label: &str, fills: &str, question: &str| FormItem::Field {
        label: label.into(),
        fills: fills.into(),
        question: question.into(),
    };
    (
        vec![
            field("Name, Date", "name", ""),
            field("Parameter Chosen (in Step 2)", "parameter", ""),
            field(
                "Variable Chosen (in Step 3)",
                "answer",
                "Variable Chosen (in Step 3)",
            ),
            field("Hypothesis", "hypothesis", ""),
            field("Reasoning", "reasoning", ""),
            FormItem::Runs {
                columns: vec!["Parameter Value 1:".into(), "Parameter Value 2:".into()],
                rows: vec![
                    "Variable value for Result 1".into(),
                    "Average of Results 1-4".into(),
                ],
            },
            FormItem::Grid {
                corner: "Values to record".into(),
                columns: vec!["1 forager".into(), "20 foragers".into()],
                rows: vec!["“Mean energy”".into(), "Number of ticks".into()],
                reporters: vec!["mean-energy".into(), "final tick".into()],
            },
            FormItem::Question {
                question: "What happened?".into(),
            },
        ],
        vec![Pick {
            question: "Variable Chosen (in Step 3)".into(),
            options: vec!["“mean energy”".into(), "“time in patch”".into()],
            reporters: vec!["mean-energy".into(), "time-in-patch".into()],
        }],
    )
}

#[test]
fn a_part_with_a_form_reads_as_the_form_filled_in() {
    let (form, picks) = form();
    let mut r = report();
    r.notes.answers.push(Answer {
        question: "Variable Chosen (in Step 3)".into(),
        answer: "“mean energy”".into(),
    });
    let a = WorkedAssignment {
        title: "Patch Choice".into(),
        student: "Ada".into(),
        made: "2026-11-02 21:00".into(),
        made_how: "Exported".into(),
        parts: vec![WorkedPart {
            name: "Part A".into(),
            questions: vec![
                "Variable Chosen (in Step 3)".into(),
                "What happened?".into(),
            ],
            work: Work::Experiment {
                report: Box::new(r),
                chosen: Some("foragers".into()),
            },
            form,
            picks,
            ..Default::default()
        }],
        ..Default::default()
    };
    let page = a.html();
    let at = |s: &str| page.find(s).unwrap_or_else(|| panic!("{s} not in {page}"));
    // The fields in the document's order, filled in.
    assert!(at("<strong>Name, Date:</strong> Ada, 2026-11-02") < at("Parameter Chosen"));
    assert!(
        page.contains("<strong>Parameter Chosen (in Step 2):</strong> foragers (values 1, 20)")
    );
    assert!(page.contains("<strong>Variable Chosen (in Step 3):</strong> “mean energy”"));
    assert!(at("Variable Chosen") < at(">Hypothesis<") && at(">Hypothesis<") < at(">Reasoning<"));
    // The table of runs: the chosen variable, a column per value with the document's labels,
    // a row per run, and the averages.
    assert!(page.contains("<caption>mean energy (mean-energy)</caption>"));
    assert!(page.contains("<th>Parameter Value 1: 1</th><th>Parameter Value 2: 20</th>"));
    assert!(page.contains("<tr><th>Variable value for Result 1</th><td>3</td><td>9</td></tr>"));
    assert!(page.contains("<tr><th>Variable value for Result 2</th><td>5</td><td></td></tr>"));
    assert!(page.contains("<th>Average of Results 1-4</th><td>4</td><td>9</td></tr>"));
    // The grid stays a grid: a row per measure, a column per value.
    assert!(page.contains("<th>Values to record</th><th>1 forager</th><th>20 foragers</th>"));
    assert!(page.contains("<tr><th>“Mean energy”</th><td>4</td><td>9</td></tr>"));
    assert!(page.contains("<tr><th>Number of ticks</th><td>1000</td><td>640</td></tr>"));
    // The question, answered, then the appendix with the charts, after the part.
    assert!(at(">What happened?<") < at("Energy rose"));
    assert!(at("Energy rose") < at("Appendix: the results in Logos"));
    let appendix = at("Appendix: the results in Logos");
    assert!(
        !page[..appendix].contains("<svg"),
        "no chart before the appendix"
    );
    assert!(page[appendix..].contains("<svg"));
    assert!(page[appendix..].contains("<figcaption>mean energy (mean-energy)</figcaption>"));
}

#[test]
fn numbers_are_rounded_by_their_size_and_flat_measures_are_not_charted() {
    use crate::classroom::{decimals_for, fmt_fixed};
    assert_eq!(decimals_for(&[10.4904, 88.9417, 3.7047]), 2);
    assert_eq!(decimals_for(&[149.25, 120.5]), 1);
    assert_eq!(decimals_for(&[1500.25]), 0);
    assert_eq!(decimals_for(&[500.0, 20.0]), 0);
    assert_eq!(decimals_for(&[0.0123, 0.05]), 3);
    assert_eq!(fmt_fixed(3.7399999999999998, 2), "3.74");
    assert_eq!(fmt_fixed(500.0, 2), "500.00");
    assert_eq!(fmt_fixed(500.0, 0), "500");
    assert_eq!(fmt_fixed(-0.001, 2), "0.00");
    // A measure the same in every run is named with its value, not charted.
    let mut r = report();
    for run in &mut r.runs {
        run.steps = 500;
    }
    r.summary = Some(summarize(&r.runs, &["mean-energy".into()], "foragers"));
    let page = r.worked_html(None, &[], "");
    assert_eq!(page.matches("<svg").count(), 1);
    assert!(page.contains("The same in every run, so not charted: final tick (500)."));
}

#[test]
fn pictures_go_where_the_form_asks_else_under_the_results() {
    use crate::classroom::{LockedValue, MonitorValue};
    let picture = |run: u64, value: &str| {
        (
            Snapshot {
                name: format!("Run {run} at tick 500"),
                tick: 500.0,
                settings: vec![LockedValue {
                    name: "foragers".into(),
                    value: value.into(),
                }],
                seed: Some(run as i64),
                monitors: vec![MonitorValue {
                    label: "Mean energy".into(),
                    reporter: "mean-energy".into(),
                    text: "12.5".into(),
                    precision: Some(1),
                }],
                run: Some(run),
                ..Snapshot::default()
            },
            "data:image/png;base64,AAAA".to_owned(),
        )
    };
    let asks = vec![PictureSpec {
        tick: Some(500),
        runs: crate::classroom::FIRST_OF_EACH_VALUE.into(),
    }];
    // A form with a place for them: there, under the document's words.
    let (mut with_place, picks) = form();
    with_place.insert(
        6,
        FormItem::Pictures {
            label: "Screenshot at tick 500".into(),
        },
    );
    let part = WorkedPart {
        name: "Part A".into(),
        work: Work::Experiment {
            report: Box::new(report()),
            chosen: None,
        },
        form: with_place,
        picks,
        pictures: asks.clone(),
        taken: vec![picture(1, "1"), picture(3, "20")],
        ..Default::default()
    };
    let page = part.html(1, "Ada", "2026-11-03");
    let at = |s: &str| page.find(s).unwrap_or_else(|| panic!("{s} not in {page}"));
    assert!(at("<h3>Screenshot at tick 500</h3>") > at("Average of Results"));
    assert!(at("Screenshot at tick 500") < at("Values to record"));
    assert!(at("Run 3 at tick 500") > at("Run 1 at tick 500"));
    assert!(page.contains("foragers 20, random-seed 3"), "{page}");
    assert!(page.contains("src=\"data:image/png;base64,AAAA\""));
    assert!(page.contains("<th>Mean energy</th><td>12.5</td>"));
    assert_eq!(page.matches("<section class=\"pictures\">").count(), 1);

    // A form without one: after its tables of results.
    let (form, picks) = form();
    let page = WorkedPart {
        form,
        picks,
        ..part.clone()
    }
    .html(1, "Ada", "2026-11-03");
    let at = |s: &str| page.find(s).unwrap_or_else(|| panic!("{s} not in {page}"));
    assert!(at("<h3>Pictures of the view</h3>") > at("Values to record"));
    assert!(at("<h3>Pictures of the view</h3>") < at("What happened?"));

    // No form: under the results, before the questions; not taken yet says so.
    let page = WorkedPart {
        questions: vec!["Why?".into()],
        form: vec![],
        taken: vec![],
        ..part
    }
    .html(1, "Ada", "2026-11-03");
    let at = |s: &str| page.find(s).unwrap_or_else(|| panic!("{s} not in {page}"));
    assert!(at("<h3>Pictures of the view</h3>") > at("<h3>Results</h3>"));
    assert!(at("<h3>Pictures of the view</h3>") < at("Why?"));
    assert!(page.contains("Not taken yet: At tick 500 of the first run of each value."));

    // A run that ended before the tick has none, and the page says so.
    let page = WorkedPart {
        taken: vec![picture(3, "20")],
        missed: vec!["run 1 ended at tick 45, before tick 500".into()],
        ..WorkedPart::default()
    };
    let page = WorkedPart {
        pictures: asks,
        ..page
    }
    .html(1, "Ada", "2026-11-03");
    assert!(
        page.contains("No picture where run 1 ended at tick 45, before tick 500."),
        "{page}"
    );
    assert!(!page.contains("Not taken yet"));
}

#[test]
fn a_kept_hypothesis_changed_after_run_shows_with_the_one_from_run() {
    let mut r = report();
    r.notes.hypothesis = "Fewer foragers stay longer.".into();
    r.assignment = Some(AssignmentRecord {
        preset: "Part B".into(),
        hypothesis: Some("More foragers stay longer.".into()),
        reasoning: Some(r.notes.reasoning.clone()),
        ..AssignmentRecord::default()
    });
    let part = WorkedPart {
        name: "Part B".into(),
        work: Work::Experiment {
            report: Box::new(r.clone()),
            chosen: None,
        },
        keep_hypothesis: true,
        ..Default::default()
    };
    let page = part.html(1, "Ada", "2026-11-04");
    assert!(page.contains("changed after the runs started"), "{page}");
    assert!(page.contains("the hypothesis was “More foragers stay longer.”"));
    // Not kept, or not changed: nothing.
    let open = WorkedPart {
        keep_hypothesis: false,
        ..part.clone()
    };
    assert!(
        !open
            .html(1, "Ada", "2026-11-04")
            .contains("changed after the runs")
    );
    r.notes.hypothesis = "More foragers stay longer.".into();
    let same = WorkedPart {
        work: Work::Experiment {
            report: Box::new(r),
            chosen: None,
        },
        ..part
    };
    assert!(
        !same
            .html(1, "Ada", "2026-11-04")
            .contains("changed after the runs")
    );
}
