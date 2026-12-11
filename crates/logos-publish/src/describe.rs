//! The one description of the model: the project's
//! `[publication]` table and `[[authors]]`, with what the model itself says (its tool, the
//! extensions it uses). Every metadata file is written from a [`Description`], so they agree.

use std::path::Path;

use logos_project::Project;
use logos_project::publication::{DerivedFrom, Related};
use schemars::JsonSchema;
use serde::Serialize;

/// The tool a NetLogo model is written for, and the version Logos runs it as.
pub const NETLOGO: &str = "NetLogo";
pub const NETLOGO_VERSION: &str = logos_experiment::provenance::TOOL_VERSION;

/// The version a package has when the project names none.
pub const DEFAULT_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
// Named `Author` in the schema: the recorded replies have a `Person` of their own, and the generated
// Python client needs every type name to be one type.
#[schemars(rename = "Author")]
pub struct Person {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orcid: Option<String>,
}

impl Person {
    /// The name as given and family names: `Lovelace, Ada` and `Ada Lovelace` are both read
    /// as given names `Ada`, family names `Lovelace`. A name of one word is a family name.
    pub fn split(&self) -> (Option<String>, String) {
        let name = self.name.trim();
        if let Some((family, given)) = name.split_once(',') {
            let given = given.trim();
            return (
                (!given.is_empty()).then(|| given.to_owned()),
                family.trim().to_owned(),
            );
        }
        match name.rsplit_once(' ') {
            Some((given, family)) => (Some(given.trim().to_owned()), family.to_owned()),
            None => (None, name.to_owned()),
        }
    }

    /// `Family, Given`, as Zenodo asks for creators.
    pub fn family_first(&self) -> String {
        match self.split() {
            (Some(g), f) => format!("{f}, {g}"),
            (None, f) => f,
        }
    }

    pub fn orcid_url(&self) -> Option<String> {
        self.orcid
            .as_ref()
            .map(|o| format!("https://orcid.org/{o}"))
    }
}

/// Everything the metadata files say, from one place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Description {
    pub title: String,
    pub description: Option<String>,
    pub version: String,
    /// The release date, `YYYY-MM-DD`.
    pub date: String,
    pub authors: Vec<Person>,
    /// The model's license (an SPDX id), as the user chose it.
    pub license: Option<String>,
    /// The results' and recorded replies' license; `None`: unlicensed.
    pub results_license: Option<String>,
    pub keywords: Vec<String>,
    pub repository: Option<String>,
    #[schemars(with = "Vec<serde_json::Value>")]
    #[serde(serialize_with = "related_json")]
    pub related: Vec<Related>,
    #[schemars(with = "Option<serde_json::Value>")]
    #[serde(serialize_with = "derived_json")]
    pub derived_from: Option<DerivedFrom>,
    /// The model file's name in the project.
    pub model: String,
    pub tool: String,
    pub tool_version: String,
    /// The NetLogo extensions the model uses (`py`, `csv`), in its order.
    pub extensions: Vec<String>,
}

fn related_json<S: serde::Serializer>(r: &[Related], s: S) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeSeq;
    let mut seq = s.serialize_seq(Some(r.len()))?;
    for x in r {
        seq.serialize_element(&serde_json::json!({
            "citation": x.citation, "doi": x.doi, "url": x.url,
        }))?;
    }
    seq.end()
}

fn derived_json<S: serde::Serializer>(d: &Option<DerivedFrom>, s: S) -> Result<S::Ok, S::Error> {
    match d {
        None => s.serialize_none(),
        Some(d) => serde_json::json!({
            "title": d.title, "citation": d.citation, "url": d.url, "license": d.license,
        })
        .serialize(s),
    }
}

/// What a package or a route still needs from the user, by field.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    /// Fields a package can do without, with what was used instead.
    pub defaulted: Vec<String>,
    /// Fields CoMSES and Zenodo require before publishing: `license`, `authors`,
    /// `description`.
    pub required: Vec<String>,
}

/// A DOI as a URL.
pub fn doi_url(doi: &str) -> String {
    let d = doi.trim();
    if d.starts_with("http") {
        d.to_owned()
    } else {
        format!("https://doi.org/{}", d.trim_start_matches("doi:"))
    }
}

/// A license as a URL: an SPDX id's page, or the URL given.
pub fn license_url(license: &str) -> String {
    if license.starts_with("http") {
        license.to_owned()
    } else {
        format!("https://spdx.org/licenses/{license}")
    }
}

impl Description {
    /// Reads the description of `project`'s model. `date` is the release date (today when
    /// `None`).
    pub fn read(project: &Project, date: Option<&str>) -> Result<(Description, Missing), String> {
        let model = project.model().map_err(|e| e.to_string())?;
        let path = project.dir().join(&model);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let code = logos_nlogox::Nlogox::parse(text)
            .ok()
            .and_then(|m| m.code().ok())
            .unwrap_or_default();
        let structure = logos_syntax::structure_of([code.as_str()]);
        let p = project.publication().map_err(|e| e.to_string())?;
        let authors = project
            .authors()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|a| Person {
                name: a.name,
                orcid: a.orcid,
            })
            .collect::<Vec<_>>();
        let mut missing = Missing::default();
        let stem = Path::new(&model)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| model.clone());
        let title = p.title.clone().unwrap_or_else(|| {
            missing
                .defaulted
                .push(format!("title: the model's file name, {stem}"));
            stem.clone()
        });
        let version = p.version.clone().unwrap_or_else(|| {
            missing
                .defaulted
                .push(format!("version: {DEFAULT_VERSION}"));
            DEFAULT_VERSION.to_owned()
        });
        if p.license.is_none() {
            missing.required.push("license".into());
        }
        if authors.is_empty() {
            missing.required.push("authors".into());
        }
        if p.description.is_none() {
            missing.required.push("description".into());
        }
        Ok((
            Description {
                title,
                description: p.description,
                version,
                date: date
                    .map(str::to_owned)
                    .unwrap_or_else(|| chrono::Local::now().format("%Y-%m-%d").to_string()),
                authors,
                license: p.license,
                results_license: p.results_license,
                keywords: p.keywords,
                repository: p.repository,
                related: p.related,
                derived_from: p.derived_from,
                model,
                tool: NETLOGO.into(),
                tool_version: NETLOGO_VERSION.into(),
                // The parser gives them in capitals; NetLogo's own names are lowercase.
                extensions: structure
                    .extensions
                    .iter()
                    .map(|e| e.to_lowercase())
                    .collect(),
            },
            missing,
        ))
    }

    /// The name packages are written under: the title as lowercase words joined by `-`, and
    /// the version.
    pub fn slug(&self) -> String {
        let words: Vec<String> = self
            .title
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect();
        let base = if words.is_empty() {
            "model".to_owned()
        } else {
            words.join("-")
        };
        format!("{base}-{}", self.version)
    }

    /// What the software needs to run, in words: NetLogo and its version, and the extensions.
    pub fn requirements(&self) -> Vec<String> {
        let mut out = vec![format!("{} {}", self.tool, self.tool_version)];
        out.extend(
            self.extensions
                .iter()
                .map(|e| format!("NetLogo extension: {e}")),
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_split_both_ways() {
        let p = |n: &str| Person {
            name: n.into(),
            orcid: None,
        };
        assert_eq!(
            p("Ada Lovelace").split(),
            (Some("Ada".into()), "Lovelace".into())
        );
        assert_eq!(
            p("Lovelace, Ada").split(),
            (Some("Ada".into()), "Lovelace".into())
        );
        assert_eq!(p("Plato").split(), (None, "Plato".into()));
        assert_eq!(p("Mary Ann Evans").family_first(), "Evans, Mary Ann");
    }
}
