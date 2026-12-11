//! Publishing a model with its evidence.
//!
//! A package holds what a reader needs to rerun and check a model: the model and its files,
//! its inputs, its ODD and Info tab, the chosen experiments' results with their recorded
//! replies, an RO-Crate of the runs (Process Run Crate) and a manifest of every file's
//! SHA-256, and metadata files that all come from one description in `logos.toml`
//! ([`describe`]). It comes in CoMSES's layout (form A), as an RO-Crate (form B), or both
//! ([`package`]). The routes are a guided upload to CoMSES ([`checklist`]), CoMSES's
//! GitHub route ([`github`]) and a Zenodo draft ([`zenodo`]); publishing stays the person's
//! own step in every one. CoMSES's own API is not used.
//!
//! Nothing here is reachable in a default build: the capability, the `logos publish`
//! subcommand and the app's dialog that call it are behind the `llm-and-publishing` feature.

pub mod checklist;
pub mod describe;
pub mod github;
pub mod meta;
pub mod package;
pub use logos_protected_data as protected;
pub mod push;
pub mod rocrate;
pub mod zenodo;

use std::path::{Path, PathBuf};

use logos_project::Project;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub use describe::{Description, Missing};
pub use package::{Layout, Package};

pub(crate) fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Which packages to write (the user picks A, B or both).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Form {
    /// A: CoMSES's layout.
    #[default]
    Comses,
    /// B: an RO-Crate.
    RoCrate,
    /// Both, as two packages.
    Both,
}

impl Form {
    pub fn parse(s: &str) -> Option<Form> {
        Some(match s.to_ascii_lowercase().as_str() {
            "a" | "comses" => Form::Comses,
            "b" | "ro-crate" | "rocrate" | "crate" => Form::RoCrate,
            "both" | "ab" | "a+b" => Form::Both,
            _ => return None,
        })
    }

    pub fn layouts(self) -> Vec<Layout> {
        match self {
            Form::Comses => vec![Layout::Comses],
            Form::RoCrate => vec![Layout::RoCrate],
            Form::Both => vec![Layout::Comses, Layout::RoCrate],
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub form: Form,
    /// The results folders to carry.
    pub results: Vec<PathBuf>,
    /// The folder the packages are written into, each in a folder of its own.
    pub out: PathBuf,
    /// The release date, `YYYY-MM-DD`; today when `None`.
    pub date: Option<String>,
    /// Values to remove from recorded replies wherever they appear (the project's secrets).
    pub secrets: Vec<(String, String)>,
    /// Kept runs to carry (`runs/<name>` beside the model); the model's reference recordings always go.
    pub runs: Vec<String>,
}

/// The licenses a package carries, shown side by side: the model's and the results' are
/// separate choices, and neither is set from the other.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Licenses {
    pub model: Option<String>,
    pub results: Option<String>,
    /// The license of the model this one is based on, which travels with its attribution.
    pub source: Option<String>,
    pub sentence: String,
}

/// What [`build`] wrote.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Built {
    pub description: Description,
    pub missing: Missing,
    pub packages: Vec<Package>,
    /// The guided upload's checklist, beside the package in CoMSES's layout.
    pub checklist: Option<PathBuf>,
    pub licenses: Licenses,
    pub warnings: Vec<String>,
}

/// What a person should know about the licenses before publishing.
fn license_warnings(project: &Project, d: &Description) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(s) = &d.derived_from {
        if let Some(sl) = &s.license
            && sl.contains("-SA")
            && d.license.as_deref() != Some(sl.as_str())
        {
            out.push(format!(
                "The model is based on {}, licensed {sl}, which asks that what is made from it \
                 be shared under the same license; the model's license is {}",
                s.title,
                d.license.as_deref().unwrap_or("not chosen yet")
            ));
        }
    } else if let Ok(text) = std::fs::read_to_string(project.dir().join(&d.model))
        && let Some(info) = logos_nlogox::Nlogox::parse(text)
            .ok()
            .and_then(|m| m.info().ok())
        && let Some(o) = logos_project::publication::models_library_origin(&info)
    {
        out.push(format!(
            "The Info tab cites the Models Library's {} model{}; if this model is based on it, \
             name it in [publication.derived-from] so its attribution travels with the package",
            o.title,
            o.license.map(|l| format!(" ({l})")).unwrap_or_default()
        ));
    }
    out
}

/// Writes the packages of the project in `project_dir`.
pub fn build(project_dir: &Path, options: &Options) -> Result<Built, String> {
    let project = Project::open_for_publishing(project_dir).map_err(|e| e.to_string())?;
    let (d, missing) = Description::read(&project, options.date.as_deref())?;
    let slug = d.slug();
    let staging = options.out.join(format!(".logos-staging-{slug}"));
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
    }
    let result = (|| {
        let plan = package::plan(
            &project,
            &d,
            &options.results,
            &staging,
            &options.secrets,
            &options.runs,
        )?;
        let mut warnings = plan.warnings.clone();
        warnings.extend(license_warnings(&project, &d));
        let mut packages = Vec::new();
        let mut checklist = None;
        for layout in options.form.layouts() {
            let dir = options.out.join(format!("{slug}-{}", layout.suffix()));
            let p = package::write(layout, &plan, &d, &dir)?;
            if layout == Layout::Comses {
                let path = options.out.join(format!("{slug}-comses-checklist.md"));
                std::fs::write(&path, checklist::checklist(&d, &p, &missing))
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                checklist = Some(path);
            }
            packages.push(p);
        }
        if options.form == Form::Both {
            warnings.push(
                "Both forms were written as two packages: whether CoMSES accepts an RO-Crate's \
                 extra file at the top of a package isn't known yet"
                    .into(),
            );
        }
        Ok::<_, String>((packages, checklist, warnings))
    })();
    let _ = std::fs::remove_dir_all(&staging);
    let (packages, checklist, warnings) = result?;
    Ok(Built {
        licenses: Licenses {
            model: d.license.clone(),
            results: d.results_license.clone(),
            source: d.derived_from.as_ref().and_then(|s| s.license.clone()),
            sentence: meta::licenses_sentence(&d),
        },
        description: d,
        missing,
        packages,
        checklist,
        warnings,
    })
}

/// Turns a package in the RO-Crate form into one in CoMSES's layout, in `out`, with its
/// checklist beside it: what uploading the RO-Crate to CoMSES takes. Checked against the
/// RO-Crate's own `model/`; one made from protected inputs needs [`convert_to_comses_from`].
pub fn convert_to_comses(package: &Path, out: &Path) -> Result<Built, String> {
    convert_to_comses_from(package, out, None)
}

/// [`convert_to_comses`], scanned and checked against `project`, the folder the RO-Crate was
/// made from (the raw files of its protected datasets are there, not in the RO-Crate).
pub fn convert_to_comses_from(
    package: &Path,
    out: &Path,
    project: Option<&Path>,
) -> Result<Built, String> {
    let (d, plan) = package::comses_from_crate(package, project)?;
    let project = Project::open(package.join("model")).map_err(|e| e.to_string())?;
    let (_, missing) = Description::read(&project, Some(&d.date))?;
    let dir = out.join(format!("{}-comses", d.slug()));
    let p = package::write(Layout::Comses, &plan, &d, &dir)?;
    let path = out.join(format!("{}-comses-checklist.md", d.slug()));
    std::fs::write(&path, checklist::checklist(&d, &p, &missing))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Built {
        licenses: Licenses {
            model: d.license.clone(),
            results: d.results_license.clone(),
            source: d.derived_from.as_ref().and_then(|s| s.license.clone()),
            sentence: meta::licenses_sentence(&d),
        },
        description: d,
        missing,
        packages: vec![p],
        checklist: Some(path),
        warnings: plan.warnings,
    })
}
