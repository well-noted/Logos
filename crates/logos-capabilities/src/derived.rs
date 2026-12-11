//! Derived data (docs/derived-data.md): `data.derived` lists a project's recipes and whether
//! each file is up to date, and `data.derive` adds a recipe and makes the files that are out of
//! date. The files are made in Rust from the source by `logos_project::derived`; a model reads
//! the small file in place of adding up the source at setup.

use logos_project::derived::{self, Recipe, Status};
use logos_project::{FileEntry, PROJECT_FILE, Project, Role};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::data::{refused, setup};
use crate::{Actor, CallError, Capability, Category, Context, ErrorKind, Preview};

/// The project of a data call, which must have a `logos.toml`.
fn project(cx: &Context, capability: &str) -> Result<(crate::data::Setup, Project), CallError> {
    let mut s = setup(cx, capability)?;
    let p = s.project.take().ok_or_else(|| {
        CallError::not_found(format!(
            "the model's folder is not a Logos project (no {PROJECT_FILE}); derived data is declared there"
        ))
    })?;
    Ok((s, p))
}

fn recipes(p: &Project) -> Result<Vec<Recipe>, CallError> {
    p.derived().map_err(|e| CallError::failed(e.to_string()))
}

/// Whether a session's recipes may read only what the data grants allow: everyone but the
/// user, whatever channel a client says it is on.
fn granted_only(cx: &Context) -> bool {
    cx.session.actor != Actor::User
}

/// A recipe's reader of its sources, kept for one call.
type SourceReader<'a> = Box<dyn Fn(&str) -> Result<Vec<u8>, String> + 'a>;

/// How this session's recipes read their sources: through the grants (at derived data's own
/// size limit) for anyone but the user, else [`derived::read_source`].
fn source_reader<'a>(
    cx: &Context,
    s: &crate::data::Setup,
    dir: &'a std::path::Path,
) -> SourceReader<'a> {
    if granted_only(cx) {
        let guard = s.guard.clone().reading_at_most(derived::SOURCE_BYTES);
        Box::new(move |p| {
            guard
                .check(p)
                .and_then(|a| guard.read(&a))
                .map_err(|r| r.message)
        })
    } else {
        Box::new(move |p| derived::read_source(dir, p))
    }
}

// ---- data.derived

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DataDerivedParams {}

/// One recipe and its file.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DerivedEntry {
    pub recipe: Recipe,
    /// The sidecar: the derived file's data dictionary, with its provenance.
    pub sidecar: String,
    /// `fresh`, `missing`, `unrecorded`, `recipe-changed`, `source-changed`, `output-changed`
    /// or `error`.
    pub status: String,
    /// Why it is out of date, or what is wrong, in words.
    pub reason: String,
    /// The recipe in words.
    pub described: String,
    /// When the file was made (UTC), from the sidecar.
    pub made: Option<String>,
    /// Rows in the derived file, from the sidecar.
    pub rows: Option<i64>,
    /// The sidecar's citation: the source and that file's own source.
    pub citation: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DataDerivedResult {
    pub recipes: Vec<DerivedEntry>,
}

pub struct DataDerived;

impl Capability for DataDerived {
    const NAME: &'static str = "data.derived";
    const DESCRIPTION: &'static str = "Lists the project's derived data recipes (logos.toml [[derived]]): each small file Logos makes from a source file, the recipe, whether the file is up to date with its recipe and source, and the citation its sidecar gives. Returns no data values.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = DataDerivedParams;
    type Output = DataDerivedResult;

    fn call(cx: &Context, _p: DataDerivedParams) -> Result<DataDerivedResult, CallError> {
        let (s, p) = project(cx, Self::NAME)?;
        let dir = p.dir().to_path_buf();
        let read = source_reader(cx, &s, &dir);
        let recipes = recipes(&p)?
            .into_iter()
            .map(|r| {
                let status = derived::status_with(&dir, &r, &*read);
                let rec = derived::recorded(&dir, &r);
                let citation = derived::read_source(&dir, &r.sidecar())
                    .ok()
                    .and_then(|b| String::from_utf8(b).ok())
                    .and_then(|t| logos_project::DataDictionary::parse(&t).ok())
                    .and_then(|d| d.source);
                DerivedEntry {
                    sidecar: r.sidecar(),
                    status: status.as_str().into(),
                    reason: status.reason(),
                    described: r.spec().describe(),
                    made: rec.as_ref().map(|r| r.made.clone()),
                    rows: rec.as_ref().map(|r| r.rows),
                    citation,
                    recipe: r,
                }
            })
            .collect();
        Ok(DataDerivedResult { recipes })
    }
}

// ---- data.derive

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DataDeriveParams {
    /// A recipe to add to logos.toml first (replacing the one with the same output). Its
    /// output is listed in [[files]] as an input, with the sidecar as its dictionary.
    pub recipe: Option<Recipe>,
    /// Make only the recipe with this output; all recipes when left out.
    pub output: Option<String>,
    /// Make the file even when it is up to date.
    #[serde(default)]
    pub force: bool,
}

/// What happened to one recipe.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeriveOutcome {
    pub output: String,
    pub source: String,
    /// The status before: `fresh`, `missing`, `unrecorded`, `recipe-changed`,
    /// `source-changed`, `output-changed` or `error`.
    pub before: String,
    /// Why it was made again, or why it wasn't.
    pub reason: String,
    pub made: bool,
    /// The derived file's columns, when it was made.
    pub columns: Vec<String>,
    pub rows: Option<usize>,
    pub source_rows: Option<usize>,
    /// Source rows left out because their date didn't parse.
    pub skipped_rows: Option<usize>,
    /// Source fields that weren't empty and weren't numbers, left out.
    pub not_numbers: Option<usize>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DataDeriveResult {
    pub summary: String,
    pub outcomes: Vec<DeriveOutcome>,
}

pub struct DataDerive;

impl Capability for DataDerive {
    const NAME: &'static str = "data.derive";
    const DESCRIPTION: &'static str = "Makes the project's derived data files that are out of date (or one, or all with force): each a small CSV computed in Rust from a source file by a recipe in logos.toml (group rows by month, year and columns; take sums, means, counts, minimums, maximums or period totals), with a sidecar citing the source and recording the recipe and the source's fingerprint. With a recipe, adds it to logos.toml first. For the assistant and every client, sources must be under the data grants. Returns columns and row counts, not values.";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = DataDeriveParams;
    type Output = DataDeriveResult;

    fn summary(p: &DataDeriveParams) -> String {
        match (&p.recipe, &p.output) {
            (Some(r), _) => format!("Add the derived data recipe for {} and make it", r.output),
            (None, Some(o)) => format!("Make the derived data file {o}"),
            (None, None) => "Make the derived data files that are out of date".into(),
        }
    }

    fn preview(_cx: &Context, p: &DataDeriveParams) -> Result<Preview, CallError> {
        let mut summary = Self::summary(p);
        if let Some(r) = &p.recipe {
            summary.push_str(&format!(" from {}: {}", r.source, r.spec().describe()));
        }
        Ok(Preview {
            summary,
            change: None,
        })
    }

    fn call(cx: &Context, p: DataDeriveParams) -> Result<DataDeriveResult, CallError> {
        let (s, mut project) = project(cx, Self::NAME)?;
        let mut only = p.output.clone();
        if let Some(r) = &p.recipe {
            if let Some(problem) = r.problem() {
                return Err(CallError::new(ErrorKind::InvalidParams, problem));
            }
            if granted_only(cx) {
                s.guard
                    .check(&r.source)
                    .map_err(|e| refused(cx, Self::NAME, e))?;
            }
            project
                .set_derived(r)
                .map_err(|e| CallError::new(ErrorKind::InvalidParams, e.to_string()))?;
            let mut f = FileEntry::new(&r.output, Role::Input);
            f.dictionary = Some(r.sidecar());
            f.description = Some(format!(
                "Derived by Logos from {}: {}",
                r.source,
                r.description.clone().unwrap_or_else(|| r.spec().describe())
            ));
            project
                .set_file(&f)
                .map_err(|e| CallError::failed(e.to_string()))?;
            project
                .save()
                .map_err(|e| CallError::failed(e.to_string()))?;
            only.get_or_insert_with(|| r.output.clone());
        }
        let all = recipes(&project)?;
        let chosen: Vec<Recipe> = match &only {
            Some(o) => vec![all.into_iter().find(|r| &r.output == o).ok_or_else(|| {
                CallError::not_found(format!("no derived data recipe makes {o}"))
            })?],
            None => all,
        };
        let dir = project.dir().to_path_buf();
        let read = source_reader(cx, &s, &dir);
        let mut outcomes = Vec::new();
        for r in chosen {
            let before = derived::status_with(&dir, &r, &*read);
            let wanted = before.is_stale() || (p.force && !matches!(before, Status::Error(_)));
            if wanted && granted_only(cx) {
                s.guard
                    .check(&r.source)
                    .map_err(|e| refused(cx, Self::NAME, e))?;
            }
            let mut o = DeriveOutcome {
                output: r.output.clone(),
                source: r.source.clone(),
                before: before.as_str().into(),
                reason: before.reason(),
                made: false,
                columns: Vec::new(),
                rows: None,
                source_rows: None,
                skipped_rows: None,
                not_numbers: None,
                error: matches!(before, Status::Error(_)).then(|| before.reason()),
            };
            if wanted {
                match derived::make_with(&project, &r, &*read) {
                    Ok(m) => {
                        o.made = true;
                        o.columns = m.columns;
                        o.rows = Some(m.rows);
                        o.source_rows = Some(m.source_rows);
                        o.skipped_rows = Some(m.skipped_rows);
                        o.not_numbers = Some(m.not_numbers);
                    }
                    Err(e) => o.error = Some(e),
                }
            }
            outcomes.push(o);
        }
        let made = outcomes.iter().filter(|o| o.made).count();
        let failed = outcomes.iter().filter(|o| o.error.is_some()).count();
        let summary = format!(
            "Made {made} of {} derived data file{}{}",
            outcomes.len(),
            if outcomes.len() == 1 { "" } else { "s" },
            if failed > 0 {
                format!("; {failed} could not be made")
            } else {
                String::new()
            }
        );
        Ok(DataDeriveResult { summary, outcomes })
    }
}

pub(crate) fn entries() -> Vec<crate::Entry> {
    vec![crate::entry::<DataDerived>(), crate::entry::<DataDerive>()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Actor, Channel, DiskHost, Layer, Mode, NoEnvironment, Permissions};
    use serde_json::json;

    const MODEL: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\"><code><![CDATA[to setup end]]></code><widgets></widgets><info></info></model>\n";

    fn folder(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("logos derive cap {name} {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        std::fs::write(dir.join("m.nlogox"), MODEL).unwrap();
        std::fs::write(
            dir.join("data/w.csv"),
            "DATE,STATION,P\n1930-01-01,A,1\n1930-01-02,A,2\n1930-02-01,A,4\n",
        )
        .unwrap();
        Project::new(&dir, "m.nlogox").unwrap().save().unwrap();
        dir
    }

    fn recipe() -> serde_json::Value {
        json!({
            "output": "data/w.months.csv",
            "source": "data/w.csv",
            "date": "DATE",
            "period": "month",
            "columns": [{ "name": "p", "of": "P", "stat": "sum" }]
        })
    }

    /// A layer that reads the data access the user confirmed from `dir/.config`.
    fn layer(dir: &std::path::Path) -> Layer {
        Layer::new(Box::new(
            DiskHost::new(Box::new(NoEnvironment)).confirming_in(Some(dir.join(".config"))),
        ))
    }

    /// A session that may edit without asking.
    fn session(layer: &Layer, actor: Actor) -> u64 {
        let s = layer.open_session(actor, Channel::App, None);
        layer.set_permissions(
            s,
            Permissions {
                mode: Mode::AskBeforeRunningOrSpending,
                ..Permissions::default()
            },
        );
        s
    }

    #[test]
    fn adds_a_recipe_makes_it_and_lists_it() {
        let dir = folder("user");
        let layer = layer(&dir);
        let s = session(&layer, Actor::User);
        layer
            .call(s, "project.open", json!({ "path": dir.join("m.nlogox") }))
            .unwrap();
        let out = layer
            .call(s, "data.derive", json!({ "recipe": recipe() }))
            .unwrap();
        assert_eq!(out["outcomes"][0]["made"], true, "{out}");
        assert_eq!(out["outcomes"][0]["rows"], 2);
        assert_eq!(
            std::fs::read_to_string(dir.join("data/w.months.csv")).unwrap(),
            "\"year\",\"month\",\"p\"\n1930,1,3\n1930,2,4\n"
        );
        let p = Project::open(&dir).unwrap();
        assert_eq!(p.derived().unwrap().len(), 1);
        let f = p
            .files()
            .unwrap()
            .into_iter()
            .find(|f| f.path == "data/w.months.csv")
            .unwrap();
        assert_eq!(
            f.dictionary.as_deref(),
            Some("data/w.months.dictionary.toml")
        );

        let list = layer.call(s, "data.derived", json!({})).unwrap();
        assert_eq!(list["recipes"][0]["status"], "fresh", "{list}");
        assert!(
            list["recipes"][0]["citation"]
                .as_str()
                .unwrap()
                .contains("data/w.csv")
        );

        // Up to date: made again only with force.
        let out = layer.call(s, "data.derive", json!({})).unwrap();
        assert_eq!(out["outcomes"][0]["made"], false);
        let out = layer
            .call(s, "data.derive", json!({ "force": true }))
            .unwrap();
        assert_eq!(out["outcomes"][0]["made"], true);

        std::fs::write(dir.join("data/w.csv"), "DATE,STATION,P\n1930-01-01,A,5\n").unwrap();
        let list = layer.call(s, "data.derived", json!({})).unwrap();
        assert_eq!(list["recipes"][0]["status"], "source-changed");
        let out = layer.call(s, "data.derive", json!({})).unwrap();
        assert_eq!(out["outcomes"][0]["before"], "source-changed");
        assert_eq!(
            std::fs::read_to_string(dir.join("data/w.months.csv")).unwrap(),
            "\"year\",\"month\",\"p\"\n1930,1,5\n"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_assistant_needs_a_grant_for_the_source() {
        let dir = folder("ai");
        let layer = layer(&dir);
        let s = session(&layer, Actor::Assistant);
        layer
            .call(s, "project.open", json!({ "path": dir.join("m.nlogox") }))
            .unwrap();
        let e = layer
            .call(s, "data.derive", json!({ "recipe": recipe() }))
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Refused, "{e:?}");
        assert!(
            e.message.contains("outside the granted data"),
            "{}",
            e.message
        );
        assert!(!dir.join("data/w.months.csv").exists());
        assert!(Project::open(&dir).unwrap().derived().unwrap().is_empty());
        // With the data folder granted, the same call makes it.
        let mut p = Project::open(&dir).unwrap();
        p.set_data_access(&logos_project::access::DataAccess {
            grants: vec![logos_project::access::DataGrant {
                path: "data".into(),
                subfolders: false,
            }],
            ..Default::default()
        });
        p.save().unwrap();
        // As the app records it when the user grants it.
        logos_project::confirmed::confirm_project(
            &dir.join(".config"),
            &dir,
            logos_project::confirmed::Part::Access,
        )
        .unwrap();
        let out = layer
            .call(s, "data.derive", json!({ "recipe": recipe() }))
            .unwrap();
        assert_eq!(out["outcomes"][0]["made"], true, "{out}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
