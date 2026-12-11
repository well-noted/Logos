#[test]
fn the_default_notebook_tables_and_plots_every_recorded_output_and_reads_them() {
    let metrics = vec![
        "mean [ rain ] of patches".to_owned(),
        "count turtles with [ action = \"farm\" ]".to_owned(),
    ];
    let variables = vec!["logit-beta".to_owned()];
    let cells = generate_results_cells(
        "sweep",
        "results/sweep-1",
        "python",
        &AnalysisConfig::default(),
        None,
        &metrics,
        &variables,
    );
    let table = cells
        .iter()
        .find(|(_, src)| src.contains("final_values_table"))
        .expect("a table of final values");
    assert!(
        table.1.contains("mean [ rain ] of patches") && table.1.contains("action = "),
        "{}",
        table.1
    );
    let plots: Vec<_> = cells
        .iter()
        .filter(|(_, src)| src.contains("(summary_by_parameter)"))
        .collect();
    assert_eq!(plots.len(), 2, "one plot for each recorded output");
    assert!(plots[1].1.contains("action = "));
    assert!(
        cells
            .iter()
            .any(|(_, src)| src.contains("(line_over_ticks)"))
    );
    let reading = cells.last().unwrap();
    assert_eq!(reading.0, "markdown");
    assert!(reading.1.contains("How to read this") && reading.1.contains("`logit-beta`"));
}
use super::*;

/// The generated `autocorrelation_partial` cell, run on series worked by hand. The ACF is
/// the biased estimator r_k = sum_{t=k}^{n-1} x_t x_{t-k} / sum x_t^2 of the centered
/// series (Box, Jenkins and Reinsel, Time Series Analysis, section 2.1.4) and the PACF is
/// the Durbin-Levinson recursion (Brockwell and Davis, Introduction to Time Series and
/// Forecasting, section 2.5.3).
/// [1, 0, 1, 0], centered [.5, -.5, .5, -.5] with sum of squares 1: ACF 1, -3/4, 1/2,
/// -1/4; phi11 = -3/4, v1 = 7/16, phi22 = (1/2 - 9/16) / (7/16) = -1/7, phi21 = -6/7,
/// v2 = 3/7, phi33 = (-1/4 + 3/7 - 3/28) / (3/7) = 1/6.
/// [1, 2, 3, 4], centered [-1.5, -.5, .5, 1.5] with sum of squares 5: ACF 1, .25, -.3,
/// -.45; phi11 = .25, v1 = 15/16, phi22 = (-.3 - .0625) / (15/16) = -29/75; phi33 =
/// -0.312709 (the last coefficient of the Yule-Walker system, solved independently).
/// A constant series, or a single value, has no variance, so every entry is NaN.
#[test]
fn autocorrelation_and_partial_autocorrelation_match_hand_values() {
    let Some(py) = analysis_python() else {
        eprintln!("skipped: no Python with numpy, pandas and matplotlib");
        return;
    };
    let item = |lag: &str| AnalysisItem {
        kind: "autocorrelation_partial".into(),
        metrics: vec!["m".into()],
        bindings: [("series_metric", "m"), ("max_lag", lag)]
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect(),
        ..AnalysisItem::default()
    };
    let code = analysis_cells(&item("3"), "python", &[], &[], None)
        .remove(0)
        .1;
    assert!(code.contains("error *= 1.0 - phi_lag * phi_lag"), "{code}");
    let script = format!(
        "import math\n\
             import numpy as np, pandas as pd, matplotlib\n\
             matplotlib.use('Agg')\n\
             import matplotlib.pyplot as plt\n\
             rows = None\n\
             def run(values):\n\
             \x20   g = dict(globals())\n\
             \x20   g['df'] = pd.DataFrame({{'[run number]': 1, '[step]': range(len(values)), 'm': values}})\n\
             \x20   exec({code:?}, g)\n\
             \x20   return list(g['acf']), list(g['pacf'])\n\
             def close(got, want):\n\
             \x20   assert len(got) == len(want), (got, want)\n\
             \x20   assert all(abs(a - b) < 1e-9 for a, b in zip(got, want)), (got, want)\n\
             acf, pacf = run([1.0, 0.0, 1.0, 0.0])\n\
             close(acf, [1, -0.75, 0.5, -0.25])\n\
             close(pacf, [1, -0.75, -1 / 7, 1 / 6])\n\
             acf, pacf = run([1.0, 2.0, 3.0, 4.0])\n\
             close(acf, [1, 0.25, -0.3, -0.45])\n\
             close(pacf, [1, 0.25, -29 / 75, -0.3127090301003344])\n\
             acf, pacf = run([2.0, 2.0, 2.0, 2.0])\n\
             assert all(math.isnan(v) for v in acf + pacf), (acf, pacf)\n\
             acf, pacf = run([5.0])\n\
             assert all(math.isnan(v) for v in acf + pacf), (acf, pacf)\n\
             print('ok')\n"
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("acf.py");
    std::fs::write(&path, script).unwrap();
    let out = Command::new(&py)
        .arg(&path)
        .env("MPLBACKEND", "Agg")
        .env("PYTHONIOENCODING", "utf-8")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && text.contains("ok"),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Results and plots are stored under MIME keys such as `text/plain`, which a JSON pointer
/// has to write as `text~1plain`.
#[test]
fn reads_results_and_images_by_mime_type() {
    let c = json!({
        "cell_type": "code", "execution_count": 2, "source": ["mean(values)"],
        "outputs": [
            { "output_type": "execute_result", "execution_count": 2, "metadata": {},
              "data": { "text/plain": ["0.175"] } },
            { "output_type": "display_data", "metadata": {},
              "data": { "image/png": "iVBORw0KGgo=\n", "text/plain": ["<Figure>"] } }
        ]
    });
    let cell = parse_cell(0, &c);
    assert_eq!(cell.outputs[0].text.as_deref(), Some("0.175"));
    assert_eq!(cell.outputs[1].png_base64.as_deref(), Some("iVBORw0KGgo="));
}
use crate::{Actor, Channel, DiskHost, Layer, NoEnvironment, Permissions};
use logos_experiment::design::{Design, DesignMethod, VariableRange};

/// "Open in notebook" on a Sobol result, into an existing notebook, appends the load
/// and analysis cells after its last cell and leaves its other cells and their outputs
/// byte for byte as they were.
#[test]
fn n3_append_into_existing_notebook_preserves_existing_cells_and_outputs() {
    let existing = json!({
        "cells": [
            {
                "cell_type": "markdown",
                "id": "existing-md-1",
                "metadata": {"custom": "keep-me"},
                "source": ["# Existing notes\n", "Keep this cell intact."]
            },
            {
                "cell_type": "code",
                "execution_count": 7,
                "id": "existing-code-2",
                "metadata": {"collapsed": false},
                "outputs": [
                    {
                        "output_type": "stream",
                        "name": "stdout",
                        "text": ["42\n"]
                    }
                ],
                "source": ["print(6 * 7)\n"]
            }
        ],
        "metadata": {
            "kernelspec": {"display_name": "Python 3", "language": "python", "name": "python3"},
            "language_info": {"name": "python"}
        },
        "nbformat": 4,
        "nbformat_minor": 5
    });
    let before_str = serde_json::to_string_pretty(&existing).unwrap();
    let before_val: Value = serde_json::from_str(&before_str).unwrap();

    let sobol_design = Design {
        method: DesignMethod::Sobol,
        samples: 4,
        seed: 42,
        second_order: false,
        levels: 4,
        maximin_tries: 1,
        ranges: vec![
            VariableRange {
                name: "x1".into(),
                min: -3.0,
                max: 3.0,
            },
            VariableRange {
                name: "x2".into(),
                min: -3.0,
                max: 3.0,
            },
        ],
        table: Vec::new(),
    };
    let generated = generate_results_cells(
        "N3-limit1",
        "results/N3-limit1-20261013-120000",
        "python",
        &AnalysisConfig::default(),
        Some(&sobol_design),
        &["count households".into()],
        &["x1".into(), "x2".into()],
    );
    assert!(generated.len() >= 3);

    let (_, after_str) = mutate_notebook_json(&before_str, |cells| {
        for (kind, src) in &generated {
            let c = new_cell_json(kind, src, cells.len() + 1);
            cells.push(c);
        }
        Ok("Appended".into())
    })
    .unwrap();

    let after_val: Value = serde_json::from_str(&after_str).unwrap();
    let after_cells = after_val["cells"].as_array().unwrap();
    assert_eq!(after_cells.len(), 2 + generated.len());

    // First two cells and their outputs are identical byte for byte once serialized.
    assert_eq!(
        serde_json::to_string(&after_cells[0]).unwrap(),
        serde_json::to_string(&before_val["cells"][0]).unwrap()
    );
    assert_eq!(
        serde_json::to_string(&after_cells[1]).unwrap(),
        serde_json::to_string(&before_val["cells"][1]).unwrap()
    );
    // And the last appended cell computes Sobol sensitivity indices via analyze_sobol.
    let last_src = join_lines(after_cells.last().unwrap().get("source"));
    assert!(last_src.contains("analyze_sobol"));
}

/// Chosen analyses (two plots and one table) generate cells that read the real
/// output file in the results folder, produce those exact three outputs, and when a value
/// in the CSV changes and the notebook runs again, the outputs change accordingly; saving
/// preserves outputs for round-tripping with JupyterLab.
#[test]
fn n1_n4_chosen_analyses_run_on_real_csv_and_update_when_csv_changes() {
    // On GitHub's Windows runner, `import numpy` in the kernel worker never returns while the
    // worker's other thread waits for the next cell on stdin (the same two lines hang in a
    // plain script there, about one start in two, and never on other machines). So the test
    // is skipped on that runner.
    if cfg!(windows) && std::env::var_os("GITHUB_ACTIONS").is_some() {
        eprintln!("skipped: numpy does not import in the kernel worker on GitHub's runner");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let res_dir = dir.path().join("results").join("N3-limit1-20261013-120000");
    std::fs::create_dir_all(&res_dir).unwrap();
    let csv_path = res_dir.join("table.csv");

    let write_csv = |final_val: i32| {
        let content = format!(
            "\"BehaviorSpace results (NetLogo 7.0.4)\"\n\
                 \"AA4-Combined.nlogox\"\n\
                 \"N3-limit1\"\n\
                 \"10/13/2026\"\n\
                 \"min-pxcor\",\"max-pxcor\",\"min-pycor\",\"max-pycor\"\n\
                 \"0\",\"10\",\"0\",\"10\"\n\
                 \"[run number]\",\"fertility\",\"[step]\",\"count households\"\n\
                 \"1\",\"0.1\",\"0\",\"10\"\n\
                 \"1\",\"0.1\",\"1\",\"{final_val}\"\n\
                 \"2\",\"0.2\",\"0\",\"10\"\n\
                 \"2\",\"0.2\",\"1\",\"40\"\n"
        );
        std::fs::write(&csv_path, content).unwrap();
    };
    write_csv(20);

    // Two plots and one table chosen in the editor.
    let analysis = AnalysisConfig {
        source_format: "csv".into(),
        items: vec![
            AnalysisItem {
                kind: "line_over_ticks".into(),
                metric: "count households".into(),
                parameter: None,
                ..AnalysisItem::default()
            },
            AnalysisItem {
                kind: "summary_by_parameter".into(),
                metric: "count households".into(),
                parameter: Some("fertility".into()),
                ..AnalysisItem::default()
            },
            AnalysisItem {
                kind: "final_values_table".into(),
                metric: "count households".into(),
                parameter: None,
                ..AnalysisItem::default()
            },
        ],
    };

    let generated_cells = generate_results_cells(
        "N3-limit1",
        "results/N3-limit1-20261013-120000",
        "python",
        &analysis,
        None,
        &["count households".into()],
        &["fertility".into()],
    );
    // 1 markdown header + 1 load cell + the design check + 3 chosen analysis cells = 6 cells.
    assert_eq!(generated_cells.len(), 6);

    let nb_path = dir.path().join("analysis.ipynb");
    let base_json = empty_notebook_json("python").to_string();
    let (_, nb_json) = mutate_notebook_json(&base_json, |cells| {
        for (kind, src) in &generated_cells {
            cells.push(new_cell_json(kind, src, cells.len() + 1));
        }
        Ok("Created".into())
    })
    .unwrap();

    let (ran_json_1, ran_cells_1) =
        execute_notebook(&nb_path, dir.path(), &nb_json, None, None).unwrap();
    // The plot cell's figure comes back as a PNG, with or without Jupyter installed, when
    // the notebook's Python has matplotlib.
    let has_matplotlib = Command::new(find_python())
        .args(["-c", "import matplotlib"])
        .output()
        .is_ok_and(|o| o.status.success());
    if has_matplotlib {
        assert!(
            ran_cells_1[2]
                .outputs
                .iter()
                .any(|o| o.png_base64.is_some()),
            "{:?}",
            ran_cells_1[2].outputs
        );
    }
    let out_table_1 = ran_cells_1[4].outputs[0].text.as_deref().unwrap();
    assert!(out_table_1.contains(" 20"), "got: {out_table_1}");

    // Change the value in table.csv from 20 to 99 and run again.
    write_csv(99);
    let (ran_json_2, ran_cells_2) =
        execute_notebook(&nb_path, dir.path(), &ran_json_1, None, None).unwrap();
    let out_table_2 = ran_cells_2[4].outputs[0].text.as_deref().unwrap();
    assert!(out_table_2.contains(" 99"), "got: {out_table_2}");

    restart_kernel(&nb_path);

    // Round-trip: re-parsing the saved `.ipynb` preserves all cell outputs.
    let parsed = parse_notebook_view("analysis.ipynb", &ran_json_2).unwrap();
    assert_eq!(
        parsed.cells[5].outputs[0].text.as_deref(),
        Some(out_table_2)
    );
}

/// An agent (`claude-code`) adds a cell, runs it, and reads its output through
/// `Layer::call`; Activity names `claude-code`, and a write from a `Notebook` session is
/// subject to the approval policy and labeled `notebook` in Activity.
#[test]
fn n2_n6_agent_and_notebook_sessions_obey_policy_and_record_actors() {
    let dir = tempfile::tempdir().unwrap();
    let model_path = dir.path().join("AA4-Combined.nlogox");
    std::fs::write(
        &model_path,
        include_str!("../../../../corpus/own/aa4-combined/AA4-Combined.nlogox"),
    )
    .unwrap();

    let layer = Layer::new(Box::new(DiskHost::new(Box::new(NoEnvironment))));

    let nb_session = layer.open_session(
        Actor::Notebook,
        Channel::App,
        Some(dir.path().to_path_buf()),
    );
    layer
        .call(
            nb_session,
            "project.open",
            json!({ "path": model_path.to_string_lossy() }),
        )
        .unwrap();
    layer.set_permissions(
        nb_session,
        Permissions {
            mode: crate::Mode::ReadOnly,
            ..Permissions::default()
        },
    );
    assert!(
        layer
            .call(nb_session, "model.set_info", json!({ "info": "from nb" }))
            .is_err()
    );
    layer.set_permissions(
        nb_session,
        Permissions {
            mode: crate::Mode::AskBeforeRunningOrSpending,
            ..Permissions::default()
        },
    );
    layer
        .call(nb_session, "model.set_info", json!({ "info": "from nb" }))
        .unwrap();

    let agent = layer.open_session(
        Actor::Client("claude-code".into()),
        Channel::Mcp,
        Some(dir.path().to_path_buf()),
    );
    layer.set_permissions(
        agent,
        Permissions {
            granted: Some(vec![Category::Read, Category::Edit, Category::Run]),
            ..Permissions::default()
        },
    );
    layer
        .call(
            agent,
            "project.open",
            json!({ "path": model_path.to_string_lossy() }),
        )
        .unwrap();
    layer
        .call(
            agent,
            "notebook.add_cell",
            json!({
                "notebook": "study.ipynb",
                "cell_type": "code",
                "source": "metrics_summary = [10, 20, 30]\nprint('plotted:', sum(metrics_summary))"
            }),
        )
        .unwrap();
    let ran = layer
        .call(
            agent,
            "notebook.run_cell",
            json!({ "notebook": "study.ipynb", "index": 0 }),
        )
        .unwrap();
    let out_text = ran["cells"][0]["outputs"][0]["text"].as_str().unwrap();
    assert!(out_text.contains("plotted: 60"), "got: {out_text}");

    let read_back = layer
        .call(agent, "notebook.read", json!({ "notebook": "study.ipynb" }))
        .unwrap();
    assert_eq!(
        read_back["cells"][0]["outputs"][0]["text"]
            .as_str()
            .unwrap(),
        out_text
    );

    let _ = layer.call(
        agent,
        "notebook.restart",
        json!({ "notebook": "study.ipynb" }),
    );

    let activity = layer.call(agent, "activity.read", json!({})).unwrap();
    let entries = activity.as_array().unwrap();
    assert!(
        entries
            .iter()
            .any(|e| e["actor"] == "notebook" && e["capability"] == "model.set_info")
    );
    assert!(
        entries
            .iter()
            .any(|e| e["actor"] == "claude-code" && e["capability"] == "notebook.add_cell")
    );
    assert!(
        entries
            .iter()
            .any(|e| e["actor"] == "claude-code" && e["capability"] == "notebook.run_cell")
    );
}

/// A Python notebook with one code cell.
fn one_cell_notebook(source: &str) -> String {
    let (_, json) = mutate_notebook_json(&empty_notebook_json("python").to_string(), |cells| {
        cells.push(new_cell_json("code", source, 1));
        Ok(String::new())
    })
    .unwrap();
    json
}

/// A running cell holds up only its own notebook: another notebook's cell runs meanwhile,
/// and a restart stops the running cell at once.
#[test]
fn a_running_cell_holds_up_only_its_own_notebook() {
    let dir = tempfile::tempdir().unwrap();
    let busy = dir.path().join("busy.ipynb");
    let started = dir.path().join("started");
    let busy_json = one_cell_notebook(&format!(
        "import pathlib, time\npathlib.Path({}).touch()\ntime.sleep(600)",
        Value::from(started.to_string_lossy())
    ));
    let busy_run = std::thread::spawn({
        let (busy, project) = (busy.clone(), dir.path().to_path_buf());
        move || execute_notebook(&busy, &project, &busy_json, Some(0), None)
    });
    let waited = Instant::now();
    while !started.exists() {
        assert!(
            waited.elapsed() < KERNEL_START_LIMIT,
            "the busy cell didn't start"
        );
        std::thread::sleep(Duration::from_millis(100));
    }

    let quick = dir.path().join("quick.ipynb");
    let (_, cells) = execute_notebook(
        &quick,
        dir.path(),
        &one_cell_notebook("print(6 * 7)"),
        Some(0),
        None,
    )
    .unwrap();
    assert_eq!(cells[0].outputs[0].text.as_deref(), Some("42\n"));
    assert!(!busy_run.is_finished());

    let restarted = Instant::now();
    restart_kernel(&busy);
    let error = busy_run.join().unwrap().unwrap_err();
    assert!(error.message.contains("restarted"), "{}", error.message);
    assert!(restarted.elapsed() < Duration::from_secs(30));
    restart_kernel(&quick);
}

/// A cell that writes no output for longer than the limit stops its kernel with an error
/// that says so, while a cell that writes now and then runs past the limit. The next cell
/// gets a new kernel.
#[test]
fn a_quiet_cell_stops_its_kernel_after_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let nb = logos_lsp::program::normalize(&dir.path().join("quiet.ipynb"));
    let limit = Duration::from_secs(10);
    let run = |source: &str| run_python_cell(&nb, dir.path(), None, source, limit);

    let (_, outputs) =
        run("import time\nfor i in range(15):\n    print(i, flush=True)\n    time.sleep(1)")
            .unwrap();
    assert!(
        outputs
            .iter()
            .any(|o| o.text.as_deref().is_some_and(|t| t.contains("14"))),
        "{outputs:?}"
    );
    let error = run("import time\ntime.sleep(600)").unwrap_err();
    assert!(
        error.message.contains("no output for 10 seconds"),
        "{}",
        error.message
    );
    let (_, outputs) = run("print(6 * 7)").unwrap();
    assert_eq!(outputs[0].text.as_deref(), Some("42\n"));
    restart_kernel(&nb);
}

/// Text beyond ASCII in a cell reaches the kernel as written (on Windows a pipe is read in
/// the locale's code page unless told otherwise, which would turn the two UTF-8 bytes of "±"
/// into two characters).
#[test]
fn a_cell_keeps_its_text_beyond_ascii() {
    let dir = tempfile::tempdir().unwrap();
    let nb = logos_lsp::program::normalize(&dir.path().join("text.ipynb"));
    let (_, outputs) = run_python_cell(
        &nb,
        dir.path(),
        None,
        "print('mean ± 1 sd, 20 °C', len('±'))",
        CELL_QUIET_LIMIT,
    )
    .unwrap();
    assert_eq!(outputs[0].text.as_deref(), Some("mean ± 1 sd, 20 °C 1\n"));
    restart_kernel(&nb);
}

/// A notebook made from results records what its cells are, as cells added in the notebook
/// do: the data cell its folder, each analysis's code its item; headings nothing.
#[test]
fn cells_made_from_results_say_what_they_are() {
    let item = AnalysisItem {
        kind: "summary_by_parameter".into(),
        bindings: [
            ("target_metric".to_owned(), "count turtles".to_owned()),
            ("control_param".to_owned(), "density".to_owned()),
        ]
        .into(),
        ..AnalysisItem::default()
    };
    let analysis = AnalysisConfig {
        source_format: "parquet".into(),
        items: vec![item],
    };
    let cells = generate_results_cells_with_meta(
        "E",
        "results/E-1",
        "python",
        &analysis,
        None,
        &["count turtles".into()],
        &["density".into()],
    );
    assert_eq!(cells[0].2, Value::Null);
    assert_eq!(cells[1].2, json!({ "data": "results/E-1" }));
    let code: Vec<&Value> = cells[2..]
        .iter()
        .filter(|c| c.0 == "code")
        .map(|c| &c.2)
        .collect();
    // Every analysis's code says which it is: the design check Logos adds first, then the
    // chosen one.
    assert!(code.iter().all(|m| m["analysis"]["kind"].is_string()));
    assert!(
        code.iter()
            .any(|m| m["analysis"]["kind"] == "summary_by_parameter")
    );
    assert!(
        cells
            .iter()
            .filter(|c| c.0 == "markdown")
            .all(|c| c.2.is_null())
    );
    // The cells without it are the same cells.
    let plain = generate_results_cells(
        "E",
        "results/E-1",
        "python",
        &analysis,
        None,
        &["count turtles".into()],
        &["density".into()],
    );
    assert_eq!(plain.len(), cells.len());
}

/// A notebook has no kernel running until a cell runs, and none after a restart, so the
/// notebook can say when its next cell has to start one.
#[test]
fn a_kernel_is_running_from_its_first_cell_until_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let nb = logos_lsp::program::normalize(&dir.path().join("running.ipynb"));
    assert!(!kernel_running(&nb));
    run_python_cell(&nb, dir.path(), None, "x = 1", CELL_QUIET_LIMIT).unwrap();
    assert!(kernel_running(&nb));
    restart_kernel(&nb);
    assert!(!kernel_running(&nb));
}

/// A cell that ends its kernel's process gets an error at once, and the next cell gets a
/// new kernel.
#[test]
fn a_cell_that_ends_its_kernel_gets_an_error_and_the_next_cell_a_new_kernel() {
    let dir = tempfile::tempdir().unwrap();
    let nb = logos_lsp::program::normalize(&dir.path().join("ends.ipynb"));
    let run = |source: &str| run_python_cell(&nb, dir.path(), None, source, CELL_QUIET_LIMIT);

    run("x = 1").unwrap();
    let ran = Instant::now();
    match run("import os\nos._exit(3)") {
        // With Jupyter, the worker sees its kernel end.
        Ok((_, outputs)) => assert!(
            outputs
                .iter()
                .any(|o| o.ename.as_deref() == Some("KernelStopped")),
            "{outputs:?}"
        ),
        // Without Jupyter, the cell ends the worker itself.
        Err(error) => assert!(error.message.contains("stopped"), "{}", error.message),
    }
    assert!(ran.elapsed() < Duration::from_secs(60));
    let (_, outputs) = run("print('x' in dir())").unwrap();
    assert_eq!(outputs[0].text.as_deref(), Some("False\n"));
    restart_kernel(&nb);
}

/// `analysis.catalog` returns the discipline templates (with ODD from the model,
/// whose cells the app drafts) and the general ones, and
/// `notebook.generate` emits runnable cells across Physics (`order_parameter_susceptibility`),
/// Ecology (`phase_portrait_2d`), Information Theory (`transfer_entropy_direction`),
/// ODD+D (`odd_protocol_markdown`), and Behavioral Tournament (`paradigm_tournament_comparison`).
#[test]
fn k1_discipline_catalog_and_notebook_generate_across_disciplines() {
    let cat = analysis_catalog();
    assert_eq!(
        cat.templates
            .iter()
            .filter(|t| t.discipline != "General")
            .count(),
        26
    );
    let expected_kinds = [
        "order_parameter_susceptibility",
        "msd_anomalous_diffusion",
        "power_spectrum_fft",
        "autocorrelation_partial",
        "phase_portrait_2d",
        "bifurcation_hysteresis",
        "critical_slowing_down",
        "lorenz_gini_trajectory",
        "palma_top_shares",
        "compartment_stack_rt",
        "ccdf_power_law",
        "transfer_entropy_direction",
        "shannon_entropy_divergence",
        "abc_posterior_distribution",
        "gp_response_surface",
        "odd_protocol_markdown",
        ODD_FROM_MODEL,
        "replicate_ergodicity",
        "paradigm_tournament_comparison",
    ];
    for k in expected_kinds {
        assert!(
            cat.templates.iter().any(|t| t.kind == k),
            "missing template {k} in catalog"
        );
    }

    let dir = tempfile::tempdir().unwrap();
    let model_path = dir.path().join("AA4-Combined.nlogox");
    std::fs::write(
        &model_path,
        include_str!("../../../../corpus/own/aa4-combined/AA4-Combined.nlogox"),
    )
    .unwrap();

    let layer = Layer::new(Box::new(DiskHost::new(Box::new(NoEnvironment))));
    let sess = layer.open_session(Actor::User, Channel::App, Some(dir.path().to_path_buf()));
    layer
        .call(
            sess,
            "project.open",
            json!({ "path": model_path.to_string_lossy() }),
        )
        .unwrap();

    let catalog_val = layer.call(sess, "analysis.catalog", json!({})).unwrap();
    assert_eq!(catalog_val["templates"].as_array().unwrap().len(), 33);

    let items = json!([
        {
            "discipline": "Physics & Stat Mech",
            "kind": "order_parameter_susceptibility",
            "bindings": { "order_metric": "magnetization", "control_param": "temperature" }
        },
        {
            "discipline": "Ecology & Socio-Ecological",
            "kind": "phase_portrait_2d",
            "bindings": { "metric_x": "prey", "metric_y": "predators", "group_param": "carrying-capacity" }
        },
        {
            "discipline": "Information Theory",
            "kind": "transfer_entropy_direction",
            "bindings": { "source_metric": "prey", "target_metric": "predators", "lag": "2" }
        },
        {
            "discipline": "ODD+D Documentation",
            "kind": "odd_protocol_markdown",
            "bindings": { "breed": "households" }
        },
        {
            "discipline": "Behavioral Tournament",
            "kind": "paradigm_tournament_comparison",
            "bindings": { "paradigm_param": "logos-households-paradigm", "target_metric": "logos-households-share-cooperate" }
        }
    ]);

    layer
        .call(
            sess,
            "notebook.generate",
            json!({
                "notebook": "k1_study.ipynb",
                "experiment": "K1-MultiDiscipline",
                "results_dir": "results/K1-MultiDiscipline",
                "kernel": "python",
                "source_format": "csv",
                "append": false,
                "items": items,
                "metrics": ["magnetization", "prey", "predators", "logos-households-share-cooperate"],
                "variables": ["temperature", "carrying-capacity", "logos-households-paradigm"]
            }),
        )
        .unwrap();

    let nb = layer
        .call(
            sess,
            "notebook.read",
            json!({ "notebook": "k1_study.ipynb" }),
        )
        .unwrap();
    let cells = nb["cells"].as_array().unwrap();
    // 1 header markdown + 1 load cell + the design check + 4 code cells + 2 ODD+D cells = 9 cells.
    assert_eq!(cells.len(), 9);
    let all_sources: String = cells
        .iter()
        .filter_map(|c| c["source"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        all_sources.contains("Susceptibility chi = Var("),
        "{all_sources}"
    );
    assert!(all_sources.contains("Phase Portrait:"), "{all_sources}");
    assert!(all_sources.contains("Transfer Entropy"), "{all_sources}");
    assert!(
        all_sources.contains("ODD+D Protocol Specification"),
        "{all_sources}"
    );
    assert!(
        all_sources.contains("Final value by decision model"),
        "{all_sources}"
    );
    // The tournament's summary is a table, not a dict printed on one line.
    assert!(all_sources.ends_with("summary.round(3)\n"), "{all_sources}");
}

/// The Palma cell on distributions worked by hand (Palma 2011; Cobham and Sumner 2013).
/// [1, 2, 3, 4, 10] has total 20 and Lorenz points at 0, .2, .4, .6, .8, 1 of 0, .05, .15,
/// .30, .50, 1: L(.4) = .15 so the bottom 40% hold 0.15; L(.9) = .5 + (.1/.2) .5 = .75 so
/// the top 10% hold 0.25; L(.99) = .5 + (.19/.2) .5 = .975 so the top 1% hold 0.025;
/// Palma = .25/.15 = 5/3. [1, 1, 2] has total 4 and Lorenz points at 0, 1/3, 2/3, 1 of 0,
/// .25, .5, 1: L(.4) = .25 + (.0667/.3333) .25 = .30, L(.9) = .5 + (.2333/.3333) .5 = .85,
/// L(.99) = .985, so bottom 40% 0.30, top 10% 0.15, top 1% 0.015, Palma 0.5.
#[test]
fn palma_top_shares_matches_hand_computed_interpolated_values() {
    let Some(py) = analysis_python() else {
        eprintln!("skipped: no Python with numpy, pandas and matplotlib");
        return;
    };
    let item = AnalysisItem {
        kind: "palma_top_shares".into(),
        bindings: BTreeMap::from([("distribution_metric".into(), "income".into())]),
        ..AnalysisItem::default()
    };
    let code = analysis_cells(&item, "python", &["income".into()], &[], None)
        .into_iter()
        .map(|(_, source)| source)
        .collect::<String>();
    let script = format!(
        "import numpy as np\nimport pandas as pd\nimport matplotlib\nmatplotlib.use('Agg')\n\
             def run(values, last_step_values=None):\n\
             \x20   rows = [{{'[run number]': i, '[step]': 1, 'income': v}} for i, v in enumerate(values)]\n\
             \x20   if last_step_values is not None:\n\
             \x20       rows += [{{'[run number]': i, '[step]': 2, 'income': v}} for i, v in enumerate(last_step_values)]\n\
             \x20   g = {{'np': np, 'pd': pd, 'df': pd.DataFrame(rows), 'rows': rows}}\n\
             \x20   exec({code:?}, g)\n\
             \x20   return g\n\
             g = run([1, 2, 3, 4, 10])\n\
             assert abs(g['bottom_40'] - 0.15) < 1e-12\n\
             assert abs(g['top_10'] - 0.25) < 1e-12\n\
             assert abs(g['top_1'] - 0.025) < 1e-12\n\
             assert abs(g['palma'] - 5 / 3) < 1e-12\n\
             g = run([2, 1, 1])\n\
             assert abs(g['bottom_40'] - 0.30) < 1e-12\n\
             assert abs(g['top_10'] - 0.15) < 1e-12\n\
             assert abs(g['top_1'] - 0.015) < 1e-12\n\
             assert abs(g['palma'] - 0.5) < 1e-12\n\
             # The value at the last step is used, not an earlier one: step 1 holds 9, 9, 9 and\n\
             # step 2 holds 1, 1, 2.\n\
             g = run([9, 9, 9], [1, 1, 2])\n\
             assert abs(g['palma'] - 0.5) < 1e-12\n\
             for bad in ([1], [5, -1, 3], [0, 0]):\n\
             \x20   try:\n\
             \x20       run(bad)\n\
             \x20   except ValueError:\n\
             \x20       pass\n\
             \x20   else:\n\
             \x20       raise AssertionError(bad)\n\
             print('ok')\n"
    );
    let path = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(path.path(), script).unwrap();
    let out = Command::new(py).arg(path.path()).output().unwrap();
    assert!(
        out.status.success() && String::from_utf8_lossy(&out.stdout).contains("ok"),
        "Palma hand-check failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The Python interpreter for tests that run templates: `LOGOS_TEST_PYTHON`, or the one on
/// `PATH`, if it has numpy, pandas and matplotlib. A Python that hasn't answered in a minute
/// counts as none, so a stalled one skips the tests instead of holding the run (the import
/// can stall for a long time under load).
fn analysis_python() -> Option<String> {
    let py = std::env::var("LOGOS_TEST_PYTHON").unwrap_or_else(|_| find_python().to_owned());
    let mut child = Command::new(&py)
        .args(["-c", "import numpy, pandas, matplotlib"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success().then_some(py),
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(100))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                eprintln!("{py} didn't import numpy, pandas and matplotlib within a minute");
                return None;
            }
        }
    }
}

/// Every template in the catalog runs without an error on BehaviorSpace-shaped results
/// (two swept parameters, a paradigm chooser, replicates and steps) and draws a figure
/// unless it writes text.
#[test]
fn k1_every_catalog_template_runs_on_synthetic_results() {
    let Some(py) = analysis_python() else {
        eprintln!("skipped: no Python with numpy, pandas and matplotlib");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("observed.csv"), "m1,m2\n0.5,0.4\n").unwrap();
    // A small finished calibration for `calibration_result`, from each method in turn; the
    // shared sample and the profile observe runs under two conditions, with a pattern and
    // the fit index, and save their result as the app does.
    let calibration_folders: Vec<String> = ["abc", "nsga", "ei", "sample", "profile", "mix"]
        .iter()
        .map(|m| {
            use logos_experiment::calibration::*;
            let method = match *m {
                "abc" => Method::AbcSmc {
                    particles: 30,
                    waves: 3,
                    quantile: 0.5,
                },
                "nsga" => Method::Nsga2 {
                    population: 12,
                    generations: 3,
                },
                "sample" | "mix" => Method::Sample { settings: 20 },
                "profile" => Method::Profile {
                    center: vec![3.0, 0.4],
                    steps: 5,
                },
                _ => Method::GpEi {
                    initial: 8,
                    batch: 3,
                    waves: 2,
                },
            };
            let mut c = Calibration::new(Spec {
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
                        scale: None,
                        ..Default::default()
                    },
                ],
                seed: 3,
                fit: if *m == "sample" {
                    Fit::Index
                } else {
                    Fit::Distance
                },
                summary: Summary::Median,
                patterns: vec![Pattern {
                    metric: "m1".into(),
                    op: PatternOp::Ge,
                    value: 8.0,
                    step: None,
                }],
                // A mix's weights as well, reported as weights.
                shares: if *m == "mix" {
                    vec![ShareGroup {
                        label: "agents mix".into(),
                        weights: vec!["w-x".into(), "w-y".into()],
                        off: vec!["w-z".into()],
                    }]
                } else {
                    Vec::new()
                },
                label: None,
                // A recorded series with an acceptance rule, and a held-out seed.
                series: vec![SeriesTarget {
                    metric: "m1".into(),
                    file: "observed.csv".into(),
                    step_column: "step".into(),
                    value_column: "m1".into(),
                    holdout_from: Some(2),
                    points: vec![
                        SeriesPoint {
                            condition: String::new(),
                            step: 1,
                            value: 9.0,
                        },
                        SeriesPoint {
                            condition: String::new(),
                            step: 2,
                            value: 10.0,
                        },
                    ],
                    ..Default::default()
                }],
                rules: vec![AcceptRule {
                    series: 0,
                    measure: Measure::PeakHeight,
                    op: RuleOp::Within,
                    value: 0.2,
                }],
                holdout_seeds: vec!["4".into()],
                replication: None,
            })
            .unwrap();
            let runs_of = ["sample", "profile", "mix"].contains(m);
            while let Some(b) = c.next_batch() {
                let out = |p: &[f64], k: usize| {
                    let noise = 0.05 * k as f64;
                    vec![2.0 * p[0] + 10.0 * p[1] + noise, p[0] - 5.0 * p[1] - noise]
                };
                if runs_of {
                    let runs = b
                        .iter()
                        .map(|p| {
                            (0..4)
                                .map(|k| {
                                    let t = out(p, k);
                                    RunObservation {
                                        condition: format!("paradigm = {}", ["x", "y"][k % 2]),
                                        patterns: vec![t[0]],
                                        // The recorded series' two steps, and a held-out
                                        // seed.
                                        series: vec![vec![t[0] - 1.0, t[0]]],
                                        extinct: vec![false],
                                        holdout: k == 3,
                                        targets: t,
                                    }
                                })
                                .collect()
                        })
                        .collect();
                    c.observe_runs(&b, runs);
                } else {
                    let outs: Vec<Vec<f64>> = b.iter().map(|p| out(p, 0)).collect();
                    c.observe(&b, &outs);
                }
            }
            let mut saved = serde_json::to_value(&c).unwrap();
            if runs_of {
                saved["result"] = serde_json::to_value(c.result()).unwrap();
            }
            let f = dir.path().join(format!("cal-{m}"));
            std::fs::create_dir_all(&f).unwrap();
            std::fs::write(f.join("calibration.json"), saved.to_string()).unwrap();
            format!("cal-{m}")
        })
        .collect();
    let metrics: Vec<String> = ["m1", "m2", "m3", "share-a", "share-b"]
        .map(String::from)
        .to_vec();
    let variables: Vec<String> = ["alpha", "beta", "paradigm"].map(String::from).to_vec();
    let mut script = String::from(
        "import numpy as np, pandas as pd, matplotlib, traceback\n\
             matplotlib.use('Agg')\n\
             import matplotlib.pyplot as plt\n\
             rng = np.random.default_rng(1)\n\
             recs, run = [], 0\n\
             for alpha in (0.1, 0.5, 0.9):\n\
             \x20   for beta in (1.0, 2.0, 3.0):\n\
             \x20       for paradigm in ('satisficing', 'q-learning'):\n\
             \x20           for rep in range(3):\n\
             \x20               run += 1\n\
             \x20               x = 0.0\n\
             \x20               for step in range(41):\n\
             \x20                   x += rng.normal(0, 0.1)\n\
             \x20                   a = min(1, max(0, 0.5 + 0.4 * np.sin(step / 4 + alpha) + rng.normal(0, 0.05)))\n\
             \x20                   recs.append({'[run number]': run, 'alpha': alpha, 'beta': beta, 'paradigm': paradigm,\n\
             \x20                       '[step]': step, 'm1': alpha * beta + x, 'm2': np.cos(step / 5) + rng.normal(0, 0.1),\n\
             \x20                       'm3': step * (1 + alpha) + rng.normal(0, 1) + 1, 'share-a': a, 'share-b': 1 - a,\n\
             \x20                       'count turtles': 100 + step})\n\
             df = pd.DataFrame(recs)\n\
             rows = recs\n\
             failures = []\n\
             def run_template(kind, src, check=None):\n\
             \x20   plt.close('all')\n\
             \x20   ns = dict(globals())\n\
             \x20   try:\n\
             \x20       exec(compile(src, kind, 'exec'), ns)\n\
             \x20   except Exception:\n\
             \x20       failures.append(kind + ': ' + traceback.format_exc(limit=2))\n\
             \x20       return\n\
             \x20   if check and not eval(check, ns):\n\
             \x20       failures.append(f'{kind}: not {check}')\n",
    );
    script
        .push_str("    if not plt.get_fignums() and kind not in ('odd_protocol_markdown', 'odd_from_model', 'final_values_table', 'sensitivity_indices', 'design_check', 'ineffective_values', 'series_metric', 'input_data_check', 'llm_agreement'):\n");
    script.push_str("        failures.append(kind + ': drew no figure')\n");
    for t in analysis_catalog().templates {
        let mut bindings = BTreeMap::new();
        let mut metric_slots = 0;
        for s in &t.slots {
            let v = match s.kind.as_str() {
                "metric" => {
                    metric_slots += 1;
                    if t.kind == "palma_top_shares" {
                        // Shares are for non-negative quantities; m1 is a random walk.
                        "share-a"
                    } else if metric_slots == 1 {
                        "m1"
                    } else {
                        "m2"
                    }
                }
                "parameter" if s.name == "paradigm_param" => "paradigm",
                // Bound in the second run of each template, below.
                "parameter" | "text" if !s.required => continue,
                "parameter" if s.name == "param_y" => "beta",
                "parameter" => "alpha",
                "path" => "observed.csv",
                _ => continue,
            };
            bindings.insert(s.name.clone(), v.to_owned());
        }
        let item = AnalysisItem {
            discipline: t.discipline.clone(),
            kind: t.kind.clone(),
            bindings,
            metrics: if t.accepts_metrics_list {
                vec!["share-a".into(), "share-b".into()]
            } else {
                Vec::new()
            },
            ..AnalysisItem::default()
        };
        let items: Vec<AnalysisItem> = if t.kind == "calibration_result" {
            calibration_folders
                .iter()
                .map(|f| AnalysisItem {
                    bindings: BTreeMap::from([("folder".to_owned(), f.clone())]),
                    ..item.clone()
                })
                .collect()
        } else {
            vec![item]
        };
        let mut runs: Vec<(AnalysisItem, Option<&str>)> =
            items.into_iter().map(|i| (i, None)).collect();
        // Each template again with only the satisficing runs and, where it can, one line
        // for each paradigm; and final values against a text parameter.
        if FRAMED_KINDS.contains(&t.kind.as_str()) {
            let mut kept = runs[0].0.clone();
            kept.bindings
                .insert("where_param".into(), "paradigm".into());
            kept.bindings
                .insert("where_value".into(), "satisficing".into());
            if SPLIT_KINDS.contains(&t.kind.as_str()) {
                kept.bindings
                    .insert("group_param".into(), "paradigm".into());
            }
            let code = analysis_cells(&kept, "python", &metrics, &variables, None)
                .into_iter()
                .map(|(_, s)| s)
                .collect::<String>();
            assert!(
                code.contains("where_col, where_value = \"paradigm\", \"satisficing\""),
                "{code}"
            );
            runs.push((kept, Some("set(data['paradigm']) == {'satisficing'}")));
        }
        if t.kind == "summary_by_parameter" {
            let mut text = runs[0].0.clone();
            text.bindings
                .insert("control_param".into(), "paradigm".into());
            runs.push((
                text,
                Some("list(stats['paradigm']) == ['q-learning', 'satisficing']"),
            ));
        }
        for (item, check) in runs {
            let cells = analysis_cells(&item, "python", &metrics, &variables, None);
            assert!(!cells.is_empty(), "{} generated no cells", t.kind);
            let code: String = cells
                .iter()
                .filter(|(k, _)| k == "code")
                .map(|(_, s)| s.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let check = check.map_or("None".to_owned(), |c| format!("{c:?}"));
            script.push_str(&format!(
                "run_template({:?}, {:?}, {check})\n",
                t.kind, code
            ));
        }
    }
    script.push_str("print('\\n\\n'.join(failures))\nraise SystemExit(len(failures))\n");
    let path = dir.path().join("k1.py");
    std::fs::write(&path, script).unwrap();
    let out = Command::new(&py)
        .arg(&path)
        .current_dir(dir.path())
        .env("MPLBACKEND", "Agg")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "templates failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The same with the library's current names (`homesteads-paradigm`, no `logos-`).
#[test]
fn saved_tournament_analyses_with_the_new_names_are_kept_to_their_paradigm() {
    let vars: Vec<String> = ["homesteads-paradigm", "replicate"]
        .map(String::from)
        .to_vec();
    let item = |metrics: &[&str]| AnalysisItem {
        kind: "line_over_ticks".into(),
        metrics: metrics.iter().map(|s| s.to_string()).collect(),
        ..AnalysisItem::default()
    };
    let scoped = |i: &AnalysisItem| crate::behavior::scope_saved_analysis(i, &vars).bindings;
    let b = scoped(&item(&[
        "homesteads-mean-aspiration",
        "homesteads-search-rate",
    ]));
    assert_eq!(b["where_param"], "homesteads-paradigm");
    assert_eq!(b["where_value"], "satisficing");
    let b = scoped(&item(&["homesteads-share-expand", "homesteads-share-hold"]));
    assert_eq!(b["group_param"], "homesteads-paradigm");
    // A model's own metrics are left alone.
    assert!(scoped(&item(&["count homesteads"])).is_empty());
}

/// An analysis saved for a tournament without a paradigm filter: metrics only one paradigm
/// reports use that paradigm's runs, the option shares get one line per paradigm, and an
/// analysis that already says which runs, or names other metrics, is left as it was.
#[test]
fn saved_tournament_analyses_are_kept_to_their_paradigm() {
    let vars: Vec<String> = ["logos-homesteads-paradigm", "logos-replicate"]
        .map(String::from)
        .to_vec();
    let item = |kind: &str, metrics: &[&str], bindings: &[(&str, &str)]| AnalysisItem {
        kind: kind.into(),
        metrics: metrics.iter().map(|s| s.to_string()).collect(),
        bindings: bindings
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        ..AnalysisItem::default()
    };
    let scoped = |i: &AnalysisItem| crate::behavior::scope_saved_analysis(i, &vars).bindings;

    let aspiration = item(
        "line_over_ticks",
        &[
            "logos-homesteads-mean-aspiration",
            "logos-homesteads-search-rate",
        ],
        &[],
    );
    let b = scoped(&aspiration);
    assert_eq!(b["where_param"], "logos-homesteads-paradigm");
    assert_eq!(b["where_value"], "satisficing");
    assert!(!b.contains_key("group_param"));
    let code = generate_results_cells(
        "t",
        "results/t",
        "python",
        &AnalysisConfig {
            source_format: "csv".into(),
            items: vec![aspiration],
        },
        None,
        &[],
        &vars,
    )
    .pop()
    .unwrap()
    .1;
    assert!(
        code.contains("where_col, where_value = \"logos-homesteads-paradigm\", \"satisficing\""),
        "{code}"
    );

    let q = item(
        "replicate_ergodicity",
        &[],
        &[("target_metric", "logos-homesteads-mean-max-q")],
    );
    assert_eq!(scoped(&q)["where_value"], "q-learning");
    let modes = item(
        "phase_portrait_2d",
        &[],
        &[
            ("metric_x", "logos-homesteads-mode-repetition"),
            ("metric_y", "logos-homesteads-mode-deliberation"),
        ],
    );
    assert_eq!(scoped(&modes)["where_value"], "consumat");

    let shares = item(
        "shannon_entropy_divergence",
        &[
            "logos-homesteads-share-expand",
            "logos-homesteads-share-hold",
        ],
        &[],
    );
    let b = scoped(&shares);
    assert_eq!(b["group_param"], "logos-homesteads-paradigm");
    assert!(!b.contains_key("where_param"));

    // Left alone: a chosen filter, a model metric, the tournament itself, no chooser swept.
    let chosen = item(
        "line_over_ticks",
        &["logos-homesteads-policy-entropy"],
        &[("where_param", "logos-replicate"), ("where_value", "3")],
    );
    assert_eq!(scoped(&chosen), chosen.bindings);
    let model = item("line_over_ticks", &["count homesteads"], &[]);
    assert!(scoped(&model).is_empty());
    let tournament = item(
        "paradigm_tournament_comparison",
        &["logos-homesteads-mean-max-q"],
        &[("paradigm_param", "logos-homesteads-paradigm")],
    );
    assert_eq!(scoped(&tournament), tournament.bindings);
    let unswept =
        crate::behavior::scope_saved_analysis(&q, &["logos-replicate".to_owned()]).bindings;
    assert_eq!(unswept, q.bindings);
}

/// Replicates needed: CV per combination with its settling point and
/// the runs for ±5%, worked out here again from the same runs; an output that is 0 in every
/// run and a combination with two runs are listed apart, not recommended on.
#[test]
fn replicates_needed_from_the_coefficient_of_variation() {
    let Some(py) = analysis_python() else {
        eprintln!("skipped: no Python with numpy, pandas and matplotlib");
        return;
    };
    let item = AnalysisItem {
        kind: "replicates_needed_cv".into(),
        metrics: vec!["m".into(), "zero".into()],
        bindings: [("stability_steps", "5")]
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect(),
        ..AnalysisItem::default()
    };
    let vars: Vec<String> = ["paradigm", "logos-replicate"].map(String::from).to_vec();
    let code = analysis_cells(&item, "python", &[], &vars, None)
        .remove(0)
        .1;
    assert!(code.contains("rep_col = \"logos-replicate\""), "{code}");
    assert!(code.contains("Lorscheid, Heine and Meyer (2012)"));
    assert!(code.contains("JASSS 18(4): 4"));
    let script = format!(
        "import numpy as np, pandas as pd, matplotlib\n\
             matplotlib.use('Agg')\n\
             import matplotlib.pyplot as plt\n\
             rng = np.random.default_rng(4)\n\
             recs, run = [], 0\n\
             values = {{'a': 20 + rng.normal(0, 3, 30), 'b': 5 + rng.normal(0, 2, 30), 'c': [7.0, 9.0]}}\n\
             for p, vs in values.items():\n\
             \x20   for rep, v in enumerate(vs, 1):\n\
             \x20       run += 1\n\
             \x20       for step in (0, 50):\n\
             \x20           recs.append({{'[run number]': run, 'paradigm': p, 'logos-replicate': rep, '[step]': step,\n\
             \x20                        'm': v if step else 0.0, 'zero': 0.0}})\n\
             df = pd.DataFrame(recs)\n\
             rows = recs\n\
             exec({code:?})\n\
             def expected(v, E=0.01):\n\
             \x20   cv = [np.nan] + [np.std(v[:n], ddof=1) / abs(np.mean(v[:n])) for n in range(2, len(v) + 1)]\n\
             \x20   cv = np.array(cv)\n\
             \x20   K = 5\n\
             \x20   settle = next((n for n in range(2, len(v) - K + 1) if all(abs(cv[m - 1] - cv[n - 1]) < E for m in range(n + 1, n + K + 1))), None)\n\
             \x20   return cv[-1], settle, int(np.ceil((1.96 * cv[-1] / 0.05) ** 2))\n\
             assert list(table['combination']) == ['a', 'b'], table\n\
             for row in table.itertuples(index=False):\n\
             \x20   cv, settle, n_e = expected(np.asarray(values[row.combination]))\n\
             \x20   got = dict(zip(table.columns, row))\n\
             \x20   assert abs(got['CV n=N'] - cv) < 1e-12, (got, cv)\n\
             \x20   assert got['settles from n (E=0.01, k=5)'] == (settle if settle else 'not yet'), (got, settle)\n\
             \x20   assert got['runs for ±5%'] == n_e, (got, n_e)\n\
             \x20   assert got['runs'] == 30 and 'CV n=10' in got and 'CV n=25' in got\n\
             assert any(a.startswith('a, zero: CV not readable, output is 0 in all runs') for a in apart), apart\n\
             assert any(a.startswith('c, m: only 2 run(s)') for a in apart), apart\n\
             print('ok')\n"
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cv.py");
    std::fs::write(&path, script).unwrap();
    let out = Command::new(&py)
        .arg(&path)
        .env("MPLBACKEND", "Agg")
        .env("PYTHONIOENCODING", "utf-8")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && text.contains("ok"),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("taken at step 50, the time limit"), "{text}");
}

/// The settling rule on a series worked out by hand: v = [10, 12, 11, 11, 11, 11] has mean
/// 11 at every n >= 2, and the sample CV(n) = sd / 11 is, from n = 2, sqrt(2)/11 = 0.12856,
/// 1/11 = 0.09091, sqrt(2/3)/11 = 0.07423, sqrt(1/2)/11 = 0.06428, sqrt(2/5)/11 = 0.05750.
/// With E = 0.02 and k = 2, n = 3 fails (|0.09091 - 0.06428| = 0.0266 >= 0.02) and n = 4
/// passes (0.00995 and 0.01673 are both below 0.02), so the CV settles from n = 4. With
/// E = 0.01 and k = 3 only n <= 3 can be tested, and n = 3 fails (0.0167 >= 0.01).
#[test]
fn replicates_needed_settling_point_by_hand() {
    let Some(py) = analysis_python() else {
        eprintln!("skipped: no Python with numpy, pandas and matplotlib");
        return;
    };
    let make = |threshold: &str, steps: &str| {
        let item = AnalysisItem {
            kind: "replicates_needed_cv".into(),
            metrics: vec!["m".into()],
            bindings: [
                ("stability_threshold", threshold),
                ("stability_steps", steps),
            ]
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect(),
            ..AnalysisItem::default()
        };
        let vars: Vec<String> = ["paradigm", "logos-replicate"].map(String::from).to_vec();
        analysis_cells(&item, "python", &[], &vars, None)
            .remove(0)
            .1
    };
    let (loose, strict) = (make("0.02", "2"), make("0.01", "3"));
    let script = format!(
        "import numpy as np, pandas as pd, matplotlib\n\
             matplotlib.use('Agg')\n\
             import matplotlib.pyplot as plt\n\
             recs = []\n\
             for rep, v in enumerate([10.0, 12.0, 11.0, 11.0, 11.0, 11.0], 1):\n\
             \x20   for step in (0, 50):\n\
             \x20       recs.append({{'[run number]': rep, 'paradigm': 'a', 'logos-replicate': rep,\n\
             \x20                    '[step]': step, 'm': v if step else 0.0}})\n\
             df = pd.DataFrame(recs)\n\
             rows = recs\n\
             def run(code):\n\
             \x20   g = dict(globals())\n\
             \x20   exec(code, g)\n\
             \x20   return g['table'].iloc[0]\n\
             a = run({loose:?})\n\
             assert a['settles from n (E=0.02, k=2)'] == 4, a\n\
             assert abs(a['CV n=N'] - 0.05750) < 1e-4, a\n\
             b = run({strict:?})\n\
             assert b['settles from n (E=0.01, k=3)'] == 'not yet', b\n\
             print('ok')\n"
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cv_hand.py");
    std::fs::write(&path, script).unwrap();
    let out = Command::new(&py)
        .arg(&path)
        .env("MPLBACKEND", "Agg")
        .env("PYTHONIOENCODING", "utf-8")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && text.contains("ok"),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Runs `script` (after the generated `cells`) in the analysis Python, in `dir`; returns
/// what it printed. `None` when there is no such Python.
fn run_python_check(dir: &Path, cells: &[String], script: &str) -> Option<String> {
    let py = analysis_python()?;
    let mut all = String::from(
        "import numpy as np, pandas as pd, matplotlib\nmatplotlib.use('Agg')\nimport matplotlib.pyplot as plt\n",
    );
    all.push_str(script);
    for c in cells {
        all.push_str(&format!("exec({c:?})\n"));
    }
    let path = dir.join("check.py");
    std::fs::write(&path, all.replace("__CHECKS__", "")).unwrap();
    let out = Command::new(&py)
        .arg(&path)
        .current_dir(dir)
        .env("MPLBACKEND", "Agg")
        .env("PYTHONIOENCODING", "utf-8")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Some(text)
}

/// Synthetic results for the tests below: `wolves` in (20, 50) by `gain` in (10, 40), two
/// repetitions; runs with 20 wolves stop at step 30 + run number (a stop condition), the
/// others reach the 100-step limit; `count turtles` is 120 at step 0 except in run 3.
const STOPPING_RUNS_PY: &str = "rows, run = [], 0\n\
        for wolves in (20, 50):\n\
        \x20   for gain in (10, 40):\n\
        \x20       for rep in range(2):\n\
        \x20           run += 1\n\
        \x20           last = 30 + run if wolves == 20 else 100\n\
        \x20           for step in range(last + 1):\n\
        \x20               rows.append({'[run number]': run, 'model-version': 'sheep-wolves', 'wolves': wolves, 'gain': gain, '[step]': step,\n\
        \x20                            'sheep': 200.0 - step, 'count turtles': (119 if run == 3 else 120) if step == 0 else 100})\n\
        df = pd.DataFrame(rows)\n";

/// Runs that stop early keep their last value to the last step by default, the
/// count of stopped runs is kept for the chart, and with carry_forward = no they don't.
#[test]
fn runs_that_stop_early_keep_their_last_value() {
    let dir = tempfile::tempdir().unwrap();
    let vars: Vec<String> = ["wolves", "gain"].map(String::from).to_vec();
    let cell = |carry: &str| {
        let item = AnalysisItem {
            kind: "line_over_ticks".into(),
            metrics: vec!["sheep".into()],
            bindings: BTreeMap::from([("carry_forward".to_owned(), carry.to_owned())]),
            ..AnalysisItem::default()
        };
        analysis_cells(&item, "python", &[], &vars, None)
            .remove(0)
            .1
    };
    let Some(text) = run_python_check(
        dir.path(),
        &[cell("auto")],
        &format!("{STOPPING_RUNS_PY}rows_ = None\n"),
    ) else {
        eprintln!("skipped: no Python with numpy, pandas and matplotlib");
        return;
    };
    assert!(
        text.contains("4 of 8 runs stopped before step 100; each keeps its last value"),
        "{text}"
    );
    let checks = "assert data.groupby('[step]').size().loc[100] == 8\n\
             assert data[(data['[run number]'] == 1) & (data['[step]'] == 100)]['sheep'].iloc[0] == 200 - 31\n\
             assert ended_by.loc[100] == 4 and ended_by.loc[31] == 0 and ended_by.loc[32] == 1\n\
             print('carried')\n";
    let mut cells = vec![cell("auto")];
    cells.push(checks.into());
    let text = run_python_check(dir.path(), &cells, STOPPING_RUNS_PY).unwrap();
    assert!(text.contains("carried"), "{text}");
    let mut cells = vec![cell("no")];
    cells.push("assert data.groupby('[step]').size().loc[100] == 4\nprint('kept')\n".into());
    let text = run_python_check(dir.path(), &cells, STOPPING_RUNS_PY).unwrap();
    assert!(
        text.contains("later steps are drawn from the runs still going"),
        "{text}"
    );
    assert!(text.contains("kept"), "{text}");
}

/// A results folder with its experiment.json, run records and the model that defines the
/// experiment: how runs ended per combination (with a map, as two
/// variables vary), and the design check's runs per combination, reporter and seeds.
#[test]
fn runs_finished_and_design_check_read_the_experiment() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("m.nlogox");
    std::fs::write(
        &model,
        "<model><experiments>\
             <experiment name=\"e\" repetitions=\"2\" timeLimit=\"100\">\
             <setup>setup</setup><go>go</go><exitCondition>not any? wolves</exitCondition>\
             <constants>\
             <enumeratedValueSet variable=\"model-version\"><value value=\"&quot;sheep-wolves&quot;\"/></enumeratedValueSet>\
             <enumeratedValueSet variable=\"wolves\"><value value=\"20\"/><value value=\"50\"/></enumeratedValueSet>\
             <steppedValueSet variable=\"gain\" first=\"10\" step=\"30\" last=\"70\"/>\
             </constants></experiment></experiments></model>",
    )
    .unwrap();
    let results = dir.path().join("results");
    std::fs::create_dir_all(results.join("runs")).unwrap();
    std::fs::write(
        results.join("experiment.json"),
        json!({ "experiment": "e", "model": model, "runCount": 12 }).to_string(),
    )
    .unwrap();
    for run in 1..=8 {
        let steps = if run <= 4 { 30 + run } else { 100 };
        let seed = if run == 2 { Value::Null } else { json!("7") };
        std::fs::write(
            results.join("runs").join(format!("{run:06}.json")),
            json!({ "record": { "runNumber": run, "randomSeed": seed },
                    "result": { "runNumber": run, "reason": "completed", "steps": steps } })
            .to_string(),
        )
        .unwrap();
    }
    let vars: Vec<String> = ["model-version", "wolves", "gain"]
        .map(String::from)
        .to_vec();
    let item = |kind: &str, bindings: &[(&str, &str)]| AnalysisItem {
        kind: kind.into(),
        bindings: bindings
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        ..AnalysisItem::default()
    };
    let cells: Vec<String> = [
        item("runs_finished", &[]),
        item(
            "design_check",
            &[("check_metric", "count turtles"), ("check_value", "120")],
        ),
    ]
    .iter()
    .map(|i| analysis_cells(i, "python", &[], &vars, None).remove(0).1)
    .collect();
    let setup = format!(
        "{STOPPING_RUNS_PY}from pathlib import Path\nresults_dir = Path({:?})\n",
        results.to_string_lossy()
    );
    let Some(text) = run_python_check(dir.path(), &cells, &setup) else {
        eprintln!("skipped: no Python with numpy, pandas and matplotlib");
        return;
    };
    // Runs finished: the limit and stop condition from the model, and the mix per cell.
    assert!(
        text.contains("Time limit: 100 steps. Stop condition: not any? wolves."),
        "{text}"
    );
    assert!(
        text.contains("No combination mixes runs that stopped with runs that reached the limit."),
        "{text}"
    );
    // Design check: 8 of the 12 runs asked for; gain 70 has none; run 3's count is off.
    assert!(
        text.contains("8 runs in these results; the experiment asked for 12."),
        "{text}"
    );
    assert!(
        text.contains("2 of 6 combinations don't have the runs asked for (2 runs each):"),
        "{text}"
    );
    assert!(
        text.contains("count turtles at step 0 isn't 120 in 1 of 8 runs:"),
        "{text}"
    );
    assert!(
        text.contains("Random seeds are recorded for 7 of 8 runs."),
        "{text}"
    );
}

/// A design (sub-experiments, NetLogo 7's `<subExperiments>`) that gives one point twice, as
/// a Morris trajectory can, crossed with random-seed 1 and 2: the point has twice the runs,
/// which the check expects rather than calling a fault ("8 of 32 combinations don't have the
/// 1 run asked for"). With no seed recorded, it says what that means rather than "0 of 12".
#[test]
fn design_check_expects_a_design_point_given_twice() {
    let dir = tempfile::tempdir().unwrap();
    let points = [
        (0.0, 0.0),
        (1.0, 0.0),
        (1.0, 1.0),
        (0.0, 1.0),
        (1.0, 1.0),
        (1.0, 0.5),
    ];
    let subs: String = points
        .iter()
        .map(|(a, b)| {
            format!(
                "<subExperiment><enumeratedValueSet variable=\"a\"><value value=\"{a}\"/></enumeratedValueSet>\
                     <enumeratedValueSet variable=\"b\"><value value=\"{b}\"/></enumeratedValueSet></subExperiment>"
            )
        })
        .collect();
    let setup_file = dir.path().join("design-setup.xml");
    std::fs::write(
        &setup_file,
        format!(
            "<experiments><experiment name=\"m\" repetitions=\"1\"><setup>setup</setup><go>go</go>\
                 <constants><enumeratedValueSet variable=\"random-seed\"><value value=\"1\"/><value value=\"2\"/></enumeratedValueSet></constants>\
                 <subExperiments>{subs}</subExperiments></experiment></experiments>"
        ),
    )
    .unwrap();
    let results = dir.path().join("results");
    std::fs::create_dir_all(results.join("runs")).unwrap();
    std::fs::write(
        results.join("experiment.json"),
        json!({ "experiment": "m", "setupFile": setup_file, "runCount": 12 }).to_string(),
    )
    .unwrap();
    let mut rows = String::from("rows = []\n");
    let mut run = 0;
    for (a, b) in points {
        for seed in [1, 2] {
            run += 1;
            rows.push_str(&format!(
                "rows.append({{'[run number]': {run}, '[step]': 10, 'a': {a:?}, 'b': {b:?}, 'random-seed': {seed}, 'y': 1.0}})\n"
            ));
            std::fs::write(
                results.join("runs").join(format!("{run:06}.json")),
                json!({ "record": { "runNumber": run } }).to_string(),
            )
            .unwrap();
        }
    }
    let vars: Vec<String> = ["a", "b", "random-seed"].map(String::from).to_vec();
    let check = AnalysisItem {
        kind: "design_check".into(),
        ..AnalysisItem::default()
    };
    let cells = vec![
        analysis_cells(&check, "python", &[], &vars, None)
            .remove(0)
            .1,
    ];
    let setup = format!(
        "{rows}df = pd.DataFrame(rows)\nfrom pathlib import Path\nresults_dir = Path({:?})\n",
        results.to_string_lossy()
    );
    let Some(text) = run_python_check(dir.path(), &cells, &setup) else {
        eprintln!("skipped: no Python with numpy, pandas and matplotlib");
        return;
    };
    assert!(
        text.contains(
            "All 5 combinations have the runs asked for (a, b): 2 runs, one for each \
                 random-seed, for each time the design gives them; the design gives 1 of them more \
                 than once."
        ),
        "{text}"
    );
    assert!(!text.contains("don't have"), "{text}");
    assert!(text.contains("No run's random seed is recorded"), "{text}");
}

/// MSER-5 finds where a start-up transient falls below the noise in each run, and
/// the window runs from there to the last step.
#[test]
fn warmup_window_finds_the_transient() {
    let dir = tempfile::tempdir().unwrap();
    let item = AnalysisItem {
        kind: "warmup_window".into(),
        metrics: vec!["speed".into()],
        ..AnalysisItem::default()
    };
    let vars: Vec<String> = ["p", "logos-replicate"].map(String::from).to_vec();
    let mut cells = vec![
        analysis_cells(&item, "python", &[], &vars, None)
            .remove(0)
            .1,
    ];
    cells.push("assert 60 <= a <= 130 and b == 300, (a, b)\nassert len(window_means) == 12\nprint('window', a, b)\n".into());
    let setup = "rng = np.random.default_rng(2)\nrows = []\n\
             for run in range(12):\n\
             \x20   for step in range(301):\n\
             \x20       level = 10 * np.exp(-step / 15) + 1.0\n\
             \x20       rows.append({'[run number]': run + 1, 'p': run % 2, 'logos-replicate': run // 2, '[step]': step, 'speed': level + rng.normal(0, 0.05)})\n\
             df = pd.DataFrame(rows)\n";
    let Some(text) = run_python_check(dir.path(), &cells, setup) else {
        eprintln!("skipped: no Python with numpy, pandas and matplotlib");
        return;
    };
    assert!(text.contains("Suggested window: steps"), "{text}");
    assert!(text.contains("window"), "{text}");
    assert!(!text.contains("no steady state"), "{text}");
}

/// A metric that reports a list, read from table.csv's text into lists, drawn by
/// Series metric per value of a split-by variable, and left out of Metrics over time.
#[test]
fn a_list_metric_is_read_and_drawn_as_a_series() {
    let dir = tempfile::tempdir().unwrap();
    let results = dir.path().join("results");
    std::fs::create_dir_all(&results).unwrap();
    let mut csv = String::from(
        "\"BehaviorSpace results\",\"Table version 2.0\"\n\"m.nlogox\"\n\"e\"\n\"date\"\n\
             \"min-pxcor\",\"max-pxcor\"\n\"0\",\"1\"\n\
             \"[run number]\",\"wolves\",\"[step]\",\"count sheep\",\"yearly\"\n",
    );
    for run in 1..=4 {
        let wolves = if run <= 2 { 20 } else { 100 };
        for step in 0..3 {
            let list: Vec<String> = (0..=step).map(|i| (run * 10 + i).to_string()).collect();
            csv.push_str(&format!(
                "\"{run}\",\"{wolves}\",\"{step}\",\"{}\",\"[{}]\"\n",
                100 - step,
                list.join(" ")
            ));
        }
    }
    std::fs::write(results.join("table.csv"), csv).unwrap();
    let folder = results.to_string_lossy().replace('\\', "/");
    let item = |kind: &str| AnalysisItem {
        kind: kind.into(),
        metrics: vec!["yearly".into(), "count sheep".into()],
        bindings: BTreeMap::from([("group_param".to_owned(), "wolves".to_owned())]),
        ..AnalysisItem::default()
    };
    let vars = ["wolves".to_owned()];
    let mut cells = vec![load_cell(&folder, true, "python")];
    cells.push("assert rows[0]['yearly'] == [10.0] and rows[2]['yearly'] == [10.0, 11.0, 12.0], rows[:3]\n".into());
    for kind in ["series_metric", "line_over_ticks"] {
        cells.push(
            analysis_cells(&item(kind), "python", &[], &vars, None)
                .remove(0)
                .1,
        );
    }
    cells.push(
        "assert series_cols == ['yearly'] or cols == ['count sheep']\nprint('done')\n".into(),
    );
    let Some(text) = run_python_check(dir.path(), &cells, "") else {
        eprintln!("skipped: no Python with numpy, pandas and matplotlib");
        return;
    };
    assert!(
        text.contains("yearly, wolves = 20: 2 runs, lists of 3 values"),
        "{text}"
    );
    assert!(
        text.contains("count sheep doesn't report a list; Metrics over time draws it."),
        "{text}"
    );
    assert!(
        text.contains("yearly isn't a number at each step (a list?); it's left out here."),
        "{text}"
    );
    assert!(text.contains("done"), "{text}");
}

/// The chart cells print plain observations from their numbers: the highest and
/// lowest group with the difference, groups within one standard deviation, the spread (CV),
/// and for a chart over time where the median starts and ends; the heat map names tiles.
#[test]
fn chart_cells_print_observations_from_their_numbers() {
    let dir = tempfile::tempdir().unwrap();
    // Paradigm a ends at 10 and 12, b at 20 and 26, c at 21 and 23; gain 1 or 2.
    let setup = "rows = []\n\
             finals = {1: ('a', 1, 10), 2: ('a', 2, 12), 3: ('b', 1, 20), 4: ('b', 2, 26), 5: ('c', 1, 21), 6: ('c', 2, 23)}\n\
             for run, (p, gain, last) in finals.items():\n\
             \x20   for step in (0, 1, 2):\n\
             \x20       rows.append({'[run number]': run, 'paradigm': p, 'gain': gain, '[step]': step, 'y': 5.0 if step < 2 else float(last)})\n\
             df = pd.DataFrame(rows)\n";
    let vars: Vec<String> = ["paradigm", "gain"].map(String::from).to_vec();
    let item = |kind: &str, bindings: &[(&str, &str)]| AnalysisItem {
        kind: kind.into(),
        metrics: vec!["y".into()],
        bindings: bindings
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        ..AnalysisItem::default()
    };
    let cells: Vec<String> = [
        item("line_over_ticks", &[("group_param", "paradigm")]),
        item(
            "heatmap_two_parameters",
            &[("param_x", "gain"), ("param_y", "paradigm")],
        ),
    ]
    .iter()
    .map(|i| analysis_cells(i, "python", &[], &vars, None).remove(0).1)
    .collect();
    let Some(text) = run_python_check(dir.path(), &cells, setup) else {
        eprintln!("skipped: no Python with numpy, pandas and matplotlib");
        return;
    };
    for expected in [
        "Observations:",
        "- The median of the runs' y goes from 5 at step 0 to 20.5 at step 2.",
        "- Final y is highest with paradigm = b (23 ± 4.2) and lowest with paradigm = a (11 ± 1.4): a difference of 12, 109% of the lowest.",
        "- Within one standard deviation of the next: c and b.",
        "- Run-to-run spread (CV) is largest with paradigm = b (0.18) and smallest with paradigm = c (0.064).",
        "- Mean final value of y is highest at gain = 2, paradigm = b (26) and lowest at gain = 1, paradigm = a (10)",
    ] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }
}

/// The input data check's report: the input files from the results' record, a held region in a stream
/// of values, and a held stretch in a table with a year column that falls in the runs'
/// years (the results record `year`).
#[test]
fn input_data_check_reports_the_files_the_runs_read() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(project.join("data")).unwrap();
    let varied = |i: usize| (i * 37 % 101) as f64 / 4.0;
    // A stream: 30 varied values, then 25 at 4 and 15 at 2 (values 31 to 70), then varied.
    let stream: Vec<String> = (0..120)
        .map(|i| match i {
            30..55 => "4".to_string(),
            55..70 => "2".to_string(),
            _ => varied(i).to_string(),
        })
        .collect();
    std::fs::write(project.join("data/pdsi.txt"), stream.join(" ")).unwrap();
    // A table: rain held at 0 from 1950 to 1969.
    let mut csv = String::from("year,rain\n");
    for y in 1900..2000 {
        let rain = if (1950..1970).contains(&y) {
            0.0
        } else {
            varied(y)
        };
        csv.push_str(&format!("{y},{rain}\n"));
    }
    std::fs::write(project.join("data/rain.csv"), csv).unwrap();
    let results = dir.path().join("results");
    std::fs::create_dir_all(&results).unwrap();
    std::fs::write(
        results.join("experiment.json"),
        json!({ "experiment": "e", "project": project, "provenance": { "files": [
            { "path": "data/pdsi.txt", "role": "input" },
            { "path": "data/rain.csv", "role": "input" },
            { "path": "m.nlogox", "role": "model" },
        ] } })
        .to_string(),
    )
    .unwrap();
    let setup = format!(
        "from pathlib import Path\nresults_dir = Path({:?})\n\
             df = pd.DataFrame([{{'[run number]': 1, '[step]': t, 'year': 1940 + t, 'y': t}} for t in range(21)])\nrows = None\n",
        results.to_string_lossy()
    );
    let item = AnalysisItem {
        kind: "input_data_check".into(),
        ..AnalysisItem::default()
    };
    let cell = analysis_cells(&item, "python", &[], &[], None).remove(0).1;
    let Some(text) = run_python_check(dir.path(), &[cell], &setup) else {
        eprintln!("skipped: no Python with numpy, pandas and matplotlib");
        return;
    };
    for expected in [
        "data/pdsi.txt: 120 rows, columns values",
        "held at 4, 2 for 40 rows in 2 stretches",
        "data/rain.csv: 100 rows, columns year, rain; time column year",
        "The runs' year goes from 1940 to 1960.",
    ] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }
    let held = text
        .lines()
        .find(|l| l.contains("held at 0 for 20 rows"))
        .unwrap_or_else(|| panic!("{text}"));
    assert!(
        held.contains("51-70") && held.contains("1950-1969") && held.contains("yes"),
        "{held}"
    );
    assert!(
        text.lines()
            .any(|l| l.contains("31-70") && l.contains("held at 4, 2")),
        "{text}"
    );
    assert!(!text.contains("m.nlogox"), "{text}");
}
