//! A model's flowcharts. The first is `<model>.flow.json` ([`super::file_for`]); more charts
//! sit beside it as `<model>.<name>.flow.json`, each with its own settings, notes, layout and
//! plans. A chart other than the first is named by its file, so two charts of a model can't
//! have the same name; the first keeps its file name whatever it is called, so code that reads
//! `<model>.flow.json` still finds it.
//!
//! One chart is the model's main chart, the one Build code and Fill in build from: the first,
//! unless another chart's file says it is ([`FlowFile::main`]). Every chart can be linked to
//! the code.

use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Serialize;

use super::{FlowFile, file_for};

/// What the first chart is called until the researcher names it.
pub const FIRST_NAME: &str = "Chart 1";
/// The longest chart name.
pub const MAX_NAME: usize = 60;
/// Model file extensions: a file `<model>.<name>.flow.json` is the first chart of a model
/// `<model>.<name>` with one of these when that model is there, not a chart of `<model>`.
const MODEL_EXTENSIONS: [&str; 3] = ["nlogox", "nlogo", "nlogo3d"];

/// One chart of a model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Chart {
    /// What the chart is called; flowchart capabilities and commands take it as `chart`.
    pub name: String,
    /// The chart's file, beside the model, whether or not it exists yet.
    pub file: String,
    /// The first chart, `<model>.flow.json`.
    pub first: bool,
    /// The model's main chart, which Build code and Fill in build from.
    pub main: bool,
}

impl Chart {
    /// The chart's file.
    pub fn path(&self, model: &Path) -> PathBuf {
        model.with_file_name(&self.file)
    }
}

fn stem(model: &Path) -> String {
    model
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A chart file as written, or `None` when there is none or it can't be read.
fn read(path: &Path) -> Option<FlowFile> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| FlowFile::parse(&t).ok())
}

/// The name a file beside `model` gives a chart of it: `annual` for `Fishery.annual.flow.json`
/// beside `Fishery.nlogox`; `None` for the first chart's file and files that aren't its charts.
fn name_of_file(model: &Path, file: &str) -> Option<String> {
    let rest = file
        .strip_suffix(".flow.json")?
        .strip_prefix(&stem(model))?
        .strip_prefix('.')?;
    if rest.is_empty() || rest.contains('.') || rest != rest.trim() {
        return None;
    }
    // The first chart of another model, `Fishery.annual.nlogox`.
    let other = MODEL_EXTENSIONS.iter().any(|ext| {
        model
            .with_file_name(format!("{}.{rest}.{ext}", stem(model)))
            .is_file()
    });
    (!other).then(|| rest.to_owned())
}

/// The charts of a model: the first, whether or not its file exists yet, then the others by
/// name. Exactly one is the main chart.
pub fn list(model: &Path) -> Vec<Chart> {
    let first = file_for(model);
    let first_file = read(&first);
    let mut charts = vec![Chart {
        name: first_file
            .as_ref()
            .and_then(|f| f.title.clone())
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| FIRST_NAME.to_owned()),
        file: first
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        first: true,
        main: first_file.is_some_and(|f| f.main),
    }];
    let dir = model.parent().unwrap_or(Path::new("."));
    let mut others: Vec<Chart> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let name = name_of_file(model, &file)?;
            e.file_type().ok()?.is_file().then_some(())?;
            let main = read(&e.path()).is_some_and(|f| f.main);
            Some(Chart {
                name,
                file,
                first: false,
                main,
            })
        })
        .collect();
    others.sort_by_key(|c| (c.name.to_lowercase(), c.name.clone()));
    charts.extend(others);
    // The first that says it is main, else the first chart.
    let main = charts.iter().position(|c| c.main).unwrap_or(0);
    for (i, c) in charts.iter_mut().enumerate() {
        c.main = i == main;
    }
    charts
}

/// The model's main chart.
pub fn main(model: &Path) -> Chart {
    list(model)
        .into_iter()
        .find(|c| c.main)
        .expect("a model has a main chart")
}

/// The main chart's file.
pub fn main_file(model: &Path) -> PathBuf {
    main(model).path(model)
}

/// The chart named `chart` (its name or file name, in any case), or the main chart for `None`
/// or an empty name.
pub fn find(model: &Path, chart: Option<&str>) -> Result<Chart, String> {
    let charts = list(model);
    let Some(want) = chart.map(str::trim).filter(|c| !c.is_empty()) else {
        return Ok(charts.into_iter().find(|c| c.main).expect("a main chart"));
    };
    let names: Vec<String> = charts.iter().map(|c| format!("\"{}\"", c.name)).collect();
    charts
        .into_iter()
        .find(|c| c.name.eq_ignore_ascii_case(want) || c.file.eq_ignore_ascii_case(want))
        .ok_or_else(|| {
            format!(
                "The model has no chart named \"{want}\"; its charts are {}.",
                names.join(", ")
            )
        })
}

/// `name` as a chart of `model` can have it, trimmed: one line, at most [`MAX_NAME`]
/// characters, nothing a file name can't hold or a dot, and no other chart's name. `except` is
/// the chart being renamed.
pub fn check_name(model: &Path, name: &str, except: Option<&Chart>) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("A chart needs a name.".into());
    }
    if name.chars().count() > MAX_NAME {
        return Err(format!("A chart's name is at most {MAX_NAME} characters."));
    }
    if let Some(c) = name
        .chars()
        .find(|c| c.is_control() || "./\\:*?\"<>|".contains(*c))
    {
        let c = if c.is_control() {
            "a line break or tab".to_owned()
        } else {
            format!("\"{c}\"")
        };
        return Err(format!(
            "A chart's name can't have {c}: it is part of the chart's file name."
        ));
    }
    if let Some(c) = list(model)
        .into_iter()
        .filter(|c| except.is_none_or(|e| e.file != c.file))
        .find(|c| c.name.eq_ignore_ascii_case(name))
    {
        return Err(format!(
            "The model already has a chart named \"{}\".",
            c.name
        ));
    }
    // A file this chart's would be read as another model's chart.
    let first = except.is_some_and(|e| e.first);
    if !first
        && let Some(ext) = MODEL_EXTENSIONS.iter().find(|ext| {
            model
                .with_file_name(format!("{}.{name}.{ext}", stem(model)))
                .is_file()
        })
    {
        return Err(format!(
            "The folder has a model {}.{name}.{ext}, whose chart that file would be; choose another name.",
            stem(model)
        ));
    }
    Ok(name.to_owned())
}

/// A name for a new chart: "Chart 2", or the next number no chart has.
pub fn next_name(model: &Path) -> String {
    let charts = list(model);
    (2..)
        .map(|n| format!("Chart {n}"))
        .find(|n| !charts.iter().any(|c| c.name.eq_ignore_ascii_case(n)))
        .expect("a free name")
}

/// Writes a chart file.
fn write(path: &Path, f: &FlowFile) -> Result<(), String> {
    std::fs::write(path, f.to_json()).map_err(|e| format!("can't write {}: {e}", path.display()))
}

/// Adds a chart named `name`: blank, or a copy of `copy` (its blocks, edges, notes, settings,
/// layout and links to the code). A copy isn't the main chart and has none of the widgets Build
/// code made, which belong to the main chart. The chart is listed in `logos.toml` when the
/// first chart is.
pub fn create(model: &Path, name: &str, copy: Option<&Chart>) -> Result<Chart, String> {
    let name = check_name(model, name, None)?;
    let file = format!("{}.{name}.flow.json", stem(model));
    let path = model.with_file_name(&file);
    if path.exists() {
        return Err(format!("{} is already there.", path.display()));
    }
    let mut f = match copy {
        Some(c) => match std::fs::read_to_string(c.path(model)) {
            Ok(t) => FlowFile::parse(&t)
                .map_err(|e| format!("{} can't be read: {e}", c.path(model).display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => FlowFile::default(),
            Err(e) => return Err(format!("{} can't be read: {e}", c.path(model).display())),
        },
        None => FlowFile::default(),
    };
    f.main = false;
    f.title = None;
    f.widgets.clear();
    write(&path, &f)?;
    let first = file_for(model);
    let first_name = first.file_name().map(|n| n.to_string_lossy().into_owned());
    manifest(model, |p| {
        let Some(entry) = p
            .files()
            .ok()?
            .into_iter()
            .find(|e| Some(&e.path) == first_name.as_ref())
        else {
            return Some(false);
        };
        let mut e = crate::FileEntry::new(file.clone(), entry.role);
        e.description = Some(format!("Flowchart \"{name}\""));
        p.set_file(&e).ok()?;
        Some(true)
    });
    Ok(Chart {
        name,
        file,
        first: false,
        main: false,
    })
}

/// Renames a chart. Another chart's file is renamed (and its entry in `logos.toml`, if it has
/// one); the first chart's name is kept in its file, whose name doesn't change.
pub fn rename(model: &Path, chart: &Chart, name: &str) -> Result<Chart, String> {
    let name = check_name(model, name, Some(chart))?;
    if chart.first {
        let path = chart.path(model);
        let mut f = match std::fs::read_to_string(&path) {
            Ok(t) => {
                FlowFile::parse(&t).map_err(|e| format!("{} can't be read: {e}", path.display()))?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => FlowFile::default(),
            Err(e) => return Err(format!("{} can't be read: {e}", path.display())),
        };
        f.title = (name != FIRST_NAME).then(|| name.clone());
        write(&path, &f)?;
        return Ok(Chart {
            name,
            ..chart.clone()
        });
    }
    let file = format!("{}.{name}.flow.json", stem(model));
    let to = model.with_file_name(&file);
    std::fs::rename(chart.path(model), &to)
        .map_err(|e| format!("can't rename {} to {}: {e}", chart.file, to.display()))?;
    manifest(model, |p| {
        let mut e = p.files().ok()?.into_iter().find(|e| e.path == chart.file)?;
        p.remove_file(&chart.file);
        e.path = file.clone();
        if e.description.as_deref() == Some(&format!("Flowchart \"{}\"", chart.name)) {
            e.description = Some(format!("Flowchart \"{name}\""));
        }
        p.set_file(&e).ok()?;
        Some(true)
    });
    Ok(Chart {
        name,
        file,
        ..chart.clone()
    })
}

/// Deletes a chart other than the first, with its entry in `logos.toml`. When it was the main
/// chart, the first is the main chart again.
pub fn delete(model: &Path, chart: &Chart) -> Result<(), String> {
    if chart.first {
        return Err(format!(
            "\"{}\" is the model's first chart ({}), which stays; clear it or rename it instead.",
            chart.name, chart.file
        ));
    }
    let path = chart.path(model);
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("can't delete {}: {e}", path.display())),
    }
    manifest(model, |p| Some(p.remove_file(&chart.file)));
    Ok(())
}

/// Makes `chart` the model's main chart: its file says so and no other chart's does. The
/// first chart is main when no other says it is, so making it main writes it only when its
/// file said so before.
pub fn make_main(model: &Path, chart: &Chart) -> Result<(), String> {
    for c in list(model) {
        let want = c.file == chart.file && !c.first;
        let path = c.path(model);
        let Some(mut f) = read(&path) else {
            if want {
                write(
                    &path,
                    &FlowFile {
                        main: true,
                        ..FlowFile::default()
                    },
                )?;
            }
            continue;
        };
        if f.main != want {
            f.main = want;
            write(&path, &f)?;
        }
    }
    Ok(())
}

/// Changes the `logos.toml` beside the model, if there is one, with `change`, and saves it
/// when `change` says it changed it. A file that can't be read or written is left alone: the
/// charts work without it.
fn manifest(model: &Path, change: impl FnOnce(&mut crate::Project) -> Option<bool>) {
    let dir = model.parent().unwrap_or(Path::new("."));
    if !dir.join(crate::PROJECT_FILE).is_file() {
        return;
    }
    let Ok(mut p) = crate::Project::open(dir) else {
        return;
    };
    if change(&mut p) == Some(true) {
        let _ = p.save();
    }
}

/// After Save As from `old` to `new`: each chart other than the first goes along with the
/// model, as `<new>.<name>.flow.json`, replacing the one `new` had. Returns the files copied.
pub fn copy_others(old: &Path, new: &Path) -> Result<Vec<PathBuf>, String> {
    let mut copied = Vec::new();
    for c in list(old).into_iter().filter(|c| !c.first) {
        let to = new.with_file_name(format!("{}.{}.flow.json", stem(new), c.name));
        let from = c.path(old);
        if from == to {
            continue;
        }
        std::fs::copy(&from, &to).map_err(|e| {
            format!(
                "its chart \"{}\" wasn't copied to {}: {e}",
                c.name,
                to.display()
            )
        })?;
        copied.push(to);
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let m = dir.path().join("Dust Bowl.nlogox");
        std::fs::write(&m, "").unwrap();
        (dir, m)
    }

    #[test]
    fn the_first_chart_is_always_there_and_main() {
        let (_d, m) = model();
        let charts = list(&m);
        assert_eq!(charts.len(), 1);
        assert_eq!(charts[0].name, FIRST_NAME);
        assert_eq!(charts[0].file, "Dust Bowl.flow.json");
        assert!(charts[0].first && charts[0].main);
        assert_eq!(find(&m, None).unwrap(), charts[0]);
        assert_eq!(main_file(&m), file_for(&m));
    }

    #[test]
    fn charts_are_made_renamed_copied_and_deleted() {
        let (_d, m) = model();
        let first = find(&m, None).unwrap();
        // The first chart has settings and a block; a copy takes them.
        let mut f = FlowFile::default();
        f.edit_concepts(&[super::super::ConceptEdit::Chart {
            settings: super::super::ChartSettings {
                time_unit: "month".into(),
                ..Default::default()
            },
        }])
        .unwrap();
        f.widgets.push(
            serde_json::from_str(
                r#"{"kind": "slider", "name": "rain", "concept": "concept:1", "reason": "r"}"#,
            )
            .unwrap(),
        );
        std::fs::write(file_for(&m), f.to_json()).unwrap();
        assert_eq!(next_name(&m), "Chart 2");
        let annual = create(&m, " annual ", None).unwrap();
        assert_eq!(annual.file, "Dust Bowl.annual.flow.json");
        assert!(read(&annual.path(&m)).unwrap().chart.is_none());
        let copy = create(&m, "monthly copy", Some(&first)).unwrap();
        let g = read(&copy.path(&m)).unwrap();
        assert_eq!(g.chart.unwrap().time_unit, "month");
        assert!(g.widgets.is_empty() && !g.main);
        let names: Vec<String> = list(&m).into_iter().map(|c| c.name).collect();
        assert_eq!(names, ["Chart 1", "annual", "monthly copy"]);
        // Names are unique, any case, and fit in a file name.
        assert!(create(&m, "Annual", None).is_err());
        assert!(create(&m, "chart 1", None).is_err());
        assert!(create(&m, "a.b", None).is_err());
        assert!(create(&m, "a/b", None).is_err());
        assert!(create(&m, "  ", None).is_err());
        // Found by name or file, in any case.
        assert_eq!(find(&m, Some("ANNUAL")).unwrap(), annual);
        assert_eq!(
            find(&m, Some("Dust Bowl.annual.flow.json")).unwrap(),
            annual
        );
        assert!(find(&m, Some("weekly")).unwrap_err().contains("\"annual\""));
        // Renaming another chart renames its file; the first keeps its file.
        let yearly = rename(&m, &annual, "yearly").unwrap();
        assert!(!annual.path(&m).exists() && yearly.path(&m).is_file());
        let monthly = rename(&m, &first, "monthly").unwrap();
        assert_eq!(monthly.file, "Dust Bowl.flow.json");
        assert_eq!(list(&m)[0].name, "monthly");
        assert_eq!(
            read(&file_for(&m)).unwrap().chart.unwrap().time_unit,
            "month"
        );
        // Renaming to its own name in another case is allowed.
        assert_eq!(rename(&m, &yearly, "Yearly").unwrap().name, "Yearly");
        let yearly = find(&m, Some("yearly")).unwrap();
        // Main moves to another chart, and back.
        make_main(&m, &yearly).unwrap();
        assert_eq!(main(&m).name, "Yearly");
        assert_eq!(main_file(&m), yearly.path(&m));
        make_main(&m, &find(&m, Some("monthly")).unwrap()).unwrap();
        assert!(main(&m).first);
        make_main(&m, &yearly).unwrap();
        // Deleting the main chart makes the first main again; the first can't be deleted.
        delete(&m, &yearly).unwrap();
        assert!(main(&m).first);
        assert!(delete(&m, &list(&m)[0]).is_err());
        assert_eq!(list(&m).len(), 2);
    }

    #[test]
    fn another_models_chart_is_not_one_of_these() {
        let (d, m) = model();
        std::fs::write(d.path().join("Dust Bowl.wind.nlogox"), "").unwrap();
        std::fs::write(d.path().join("Dust Bowl.wind.flow.json"), "{}").unwrap();
        std::fs::write(d.path().join("Dust Bowl.a.b.flow.json"), "{}").unwrap();
        std::fs::write(d.path().join("Dust Bowl.experiments.toml"), "").unwrap();
        assert_eq!(list(&m).len(), 1);
        assert!(create(&m, "wind", None).is_err());
    }

    #[test]
    fn charts_are_listed_in_logos_toml_when_the_first_is() {
        let (d, m) = model();
        let toml = d.path().join(crate::PROJECT_FILE);
        std::fs::write(
            &toml,
            "[project]\nmodel = \"Dust Bowl.nlogox\"\n\n[[files]]\npath = \"Dust Bowl.flow.json\"\nrole = \"config\"\n",
        )
        .unwrap();
        let c = create(&m, "annual", None).unwrap();
        let text = std::fs::read_to_string(&toml).unwrap();
        assert!(
            text.contains("path = \"Dust Bowl.annual.flow.json\"\nrole = \"config\""),
            "{text}"
        );
        let c = rename(&m, &c, "yearly").unwrap();
        let text = std::fs::read_to_string(&toml).unwrap();
        assert!(
            !text.contains("annual") && text.contains("Dust Bowl.yearly.flow.json"),
            "{text}"
        );
        assert!(text.contains("Flowchart \"yearly\""), "{text}");
        delete(&m, &c).unwrap();
        let text = std::fs::read_to_string(&toml).unwrap();
        assert!(!text.contains("yearly"), "{text}");
        // Not listed when the first chart isn't.
        std::fs::write(&toml, "[project]\nmodel = \"Dust Bowl.nlogox\"\n").unwrap();
        create(&m, "annual", None).unwrap();
        assert!(!std::fs::read_to_string(&toml).unwrap().contains("annual"));
    }

    #[test]
    fn save_as_takes_the_other_charts_along() {
        let (d, m) = model();
        create(&m, "annual", None).unwrap();
        let new = d.path().join("Dust Bowl 2.nlogox");
        std::fs::write(&new, "").unwrap();
        let copied = copy_others(&m, &new).unwrap();
        assert_eq!(copied, [d.path().join("Dust Bowl 2.annual.flow.json")]);
        assert_eq!(list(&new).len(), 2);
    }
}
