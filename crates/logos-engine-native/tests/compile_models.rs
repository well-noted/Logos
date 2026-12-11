//! Opens every `.nlogox` model under the folders named in `LOGOS_COMPILE_DIRS` (separated by `;`),
//! with the model's included files, and says which do not compile. With nothing set it opens the
//! models of this repository's `corpus` and `examples`. A model NetLogo opens must compile here:
//! `LOGOS_COMPILE_LIST=file` writes one line per model, `ok` or the error, for comparing two builds.

mod common;

use std::path::{Path, PathBuf};

use common::{corpus, language};
use logos_engine_native::{Interface, Model, Plot, Topology, Value};
use logos_nlogox::Nlogox;
use logos_nlogox::widgets::WidgetData;

fn interface(model: &Nlogox) -> Interface {
    let mut out = Interface::default();
    for w in model.typed_widgets() {
        if let WidgetData::Plot {
            x_min,
            x_max,
            y_min,
            y_max,
            auto_plot_x,
            auto_plot_y,
            legend,
            setup,
            update,
            pens,
            ..
        } = &w.data
        {
            out.plots.push(Plot {
                name: w.display.clone().unwrap_or_default(),
                x_range: (*x_min, *x_max),
                y_range: (*y_min, *y_max),
                setup: setup.clone(),
                update: update.clone(),
                pens: pens
                    .iter()
                    .map(|p| (p.setup.clone(), p.update.clone()))
                    .collect(),
                auto_plot: (*auto_plot_x, *auto_plot_y),
                legend: *legend,
                pen_specs: pens
                    .iter()
                    .map(|p| logos_engine_native::plots::PenSpec {
                        name: p.display.clone(),
                        color: p.color as u32,
                        mode: p.mode,
                        interval: p.interval,
                        in_legend: p.legend,
                    })
                    .collect(),
            });
            continue;
        }
        let value = match &w.data {
            WidgetData::Slider {
                variable, value, ..
            } => (variable, Value::Number(*value)),
            WidgetData::Switch { variable, on } => (variable, Value::Boolean(*on)),
            WidgetData::Chooser {
                variable,
                choices,
                current,
            } => {
                let c = &choices[*current];
                let v = match c.kind.as_str() {
                    "double" => Value::Number(c.label.parse().unwrap()),
                    "boolean" => Value::Boolean(c.label == "true"),
                    "string" => Value::string(&c.label),
                    other => panic!("chooser value of kind {other} in {variable}"),
                };
                (variable, v)
            }
            WidgetData::Input {
                variable,
                input_type,
                value,
                ..
            } => {
                let t = input_type.to_ascii_lowercase();
                let v = if t.starts_with("num") || t.starts_with("color") {
                    Value::Number(value.trim().parse().unwrap())
                } else {
                    Value::string(value)
                };
                (variable, v)
            }
            _ => continue,
        };
        if !value.0.is_empty() {
            out.globals.push((value.0.clone(), value.1));
        }
    }
    out
}

fn find(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            find(&p, out);
        } else if p.extension().is_some_and(|x| x == "nlogox") {
            out.push(p);
        }
    }
}

fn compile(file: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    let nlogox = Nlogox::parse(text).map_err(|e| format!("{e:?}"))?;
    let code = nlogox.code().map_err(|e| format!("{e:?}"))?;
    let mut sources = vec![code.clone()];
    for include in logos_syntax::structure_of([code.as_str()]).includes {
        match std::fs::read_to_string(file.parent().unwrap().join(&include)) {
            Ok(t) => sources.push(t),
            Err(e) => return Err(format!("include {include}: {e}")),
        }
    }
    let sources: Vec<&str> = sources.iter().map(String::as_str).collect();
    let Some(topology) = topology_of(&nlogox) else {
        return Ok(());
    };
    Model::new(language(), &sources, &interface(&nlogox), topology, 0)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn topology_of(model: &Nlogox) -> Option<Topology> {
    model.typed_widgets().iter().find_map(|w| match w.data {
        WidgetData::View {
            min_pxcor,
            max_pxcor,
            min_pycor,
            max_pycor,
            wrap_x,
            wrap_y,
            ..
        } => Topology::new(
            (min_pxcor, max_pxcor),
            (min_pycor, max_pycor),
            wrap_x,
            wrap_y,
        )
        .ok(),
        _ => None,
    })
}

#[test]
#[ignore = "run on its own: models that use extensions need the app's language table, which this test does not have"]
fn every_model_compiles() {
    let mut dirs: Vec<PathBuf> = match std::env::var("LOGOS_COMPILE_DIRS") {
        Ok(v) => v
            .split(';')
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect(),
        Err(_) => vec![corpus(), corpus().join("../examples")],
    };
    dirs.sort();
    let mut files = Vec::new();
    for d in &dirs {
        find(d, &mut files);
    }
    files.sort();
    let handle = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || {
            let mut lines = Vec::new();
            let mut failed = 0;
            for f in &files {
                let r = compile(f);
                if r.is_err() {
                    failed += 1;
                }
                lines.push(format!(
                    "{}	{}",
                    f.display(),
                    r.err().unwrap_or_else(|| "ok".into())
                ));
            }
            if let Ok(list) = std::env::var("LOGOS_COMPILE_LIST") {
                std::fs::write(
                    list,
                    lines.join(
                        "
",
                    ),
                )
                .unwrap();
            }
            (files.len(), failed, lines)
        })
        .unwrap();
    let (n, failed, lines) = handle.join().unwrap();
    eprintln!("{n} models, {failed} did not compile");
    for l in lines.iter().filter(|l| !l.ends_with("	ok")) {
        eprintln!("{l}");
    }
    assert_eq!(failed, 0, "{failed} of {n} models did not compile");
}
