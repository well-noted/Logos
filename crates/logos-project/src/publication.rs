//! The `[publication]` table: the one description of the model that every metadata file of a
//! publishing package is written from, so `codemeta.json`, `CITATION.cff`,
//! `.zenodo.json` and the RO-Crate always agree. The authors are the project's `[[authors]]`
//! ([`crate::Project::authors`]); this table holds the rest.
//!
//! ```toml
//! [publication]
//! title = "Commons with language model agents"
//! description = "Herders share a pasture and ask a language model how many animals to graze."
//! version = "1.0.0"
//! license = "MIT"                 # the model's, an SPDX id
//! results-license = "CC-BY-4.0"   # the results' and recorded replies'; absent: unlicensed
//! keywords = ["commons", "GABM"]
//! repository = "https://github.com/ada/commons"
//!
//! [[publication.related]]
//! citation = "Lovelace, A. (2027). Herding with language models. JASSS 30(1)."
//! doi = "10.18564/jasss.0000"
//!
//! [publication.derived-from]   # a model this one is based on, kept with its attribution
//! title = "Wolf Sheep Predation"
//! citation = "Wilensky, U. (1997). NetLogo Wolf Sheep Predation model. ..."
//! url = "http://ccl.northwestern.edu/netlogo/models/WolfSheepPredation"
//! license = "CC-BY-NC-SA-3.0"
//! ```
//!
//! Like `[[authors]]`, the table is left out of `logos.toml`'s hash in the results' provenance,
//! so describing a model for publishing after recording doesn't change its results' inputs.

use toml_edit::{Array, ArrayOfTables, Item, Table, value};

use crate::{Project, ProjectError, invalid, set_optional, string};

/// The table's name in `logos.toml`.
pub const TABLE: &str = "publication";

/// A publication the model goes with: the paper it supports, or one it replicates.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Related {
    /// The reference as it would be cited.
    pub citation: String,
    pub doi: Option<String>,
    pub url: Option<String>,
}

/// A model this one is based on: its attribution travels with every package (the NetLogo
/// Models Library's models are CC BY-NC-SA, which asks for it).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DerivedFrom {
    pub title: String,
    pub citation: Option<String>,
    pub url: Option<String>,
    /// Its license, an SPDX id such as `CC-BY-NC-SA-3.0`.
    pub license: Option<String>,
}

/// What `[publication]` says. Every field is optional until a package is made; the package
/// says which ones it needs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Publication {
    pub title: Option<String>,
    /// A paragraph saying what the model is for.
    pub description: Option<String>,
    /// The release's version, `X.Y.Z` (CoMSES numbers releases so).
    pub version: Option<String>,
    /// The model's license, an SPDX id. The user's choice; never set from another.
    pub license: Option<String>,
    /// The license of the results and recorded replies the package carries, separate from the
    /// model's (exported replies are unlicensed by default); `None` leaves them unlicensed.
    pub results_license: Option<String>,
    pub keywords: Vec<String>,
    /// Where the model's code is kept (a public repository), if anywhere.
    pub repository: Option<String>,
    pub related: Vec<Related>,
    pub derived_from: Option<DerivedFrom>,
}

/// Whether `v` is a version CoMSES takes: three numbers, `X.Y.Z`.
pub fn is_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// A license as `logos.toml` gives it: an SPDX id (`MIT`, `CC-BY-4.0`) or a URL, one word.
fn check_license(key: &str, l: &str) -> Result<(), ProjectError> {
    if l.split_whitespace().count() != 1 {
        return Err(invalid(
            key,
            &format!("`{l}` isn't a license id: give an SPDX id such as MIT or CC-BY-4.0"),
        ));
    }
    Ok(())
}

fn trimmed(s: Option<String>) -> Option<String> {
    s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

impl Project {
    /// The `[publication]` table; the default when there is none.
    pub fn publication(&self) -> Result<Publication, ProjectError> {
        let Some(item) = self.doc.get(TABLE) else {
            return Ok(Publication::default());
        };
        let t = item
            .as_table()
            .ok_or_else(|| invalid(TABLE, "must be a table"))?;
        let key = |k: &str| format!("{TABLE}.{k}");
        let get = |k: &str| string(t, k, &key(k)).map(trimmed);
        let version = get("version")?;
        if let Some(v) = &version
            && !is_version(v)
        {
            return Err(invalid(
                &key("version"),
                &format!("`{v}` must be three numbers, such as 1.0.0"),
            ));
        }
        let license = get("license")?;
        if let Some(l) = &license {
            check_license(&key("license"), l)?;
        }
        let results_license = get("results-license")?;
        if let Some(l) = &results_license {
            check_license(&key("results-license"), l)?;
        }
        let keywords = match t.get("keywords") {
            None => Vec::new(),
            Some(i) => i
                .as_array()
                .ok_or_else(|| invalid(&key("keywords"), "must be a list of words"))?
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(|s| s.trim().to_owned())
                        .ok_or_else(|| invalid(&key("keywords"), "must be a list of words"))
                })
                .filter(|k| !matches!(k, Ok(k) if k.is_empty()))
                .collect::<Result<_, _>>()?,
        };
        let related = match t.get("related") {
            None => Vec::new(),
            Some(i) => i
                .as_array_of_tables()
                .ok_or_else(|| invalid(&key("related"), "must be [[publication.related]] tables"))?
                .iter()
                .map(|r| {
                    let k = |f: &str| format!("{TABLE}.related.{f}");
                    let citation = trimmed(string(r, "citation", &k("citation"))?)
                        .ok_or_else(|| invalid(&k("citation"), "missing"))?;
                    Ok(Related {
                        citation,
                        doi: trimmed(string(r, "doi", &k("doi"))?),
                        url: trimmed(string(r, "url", &k("url"))?),
                    })
                })
                .collect::<Result<_, ProjectError>>()?,
        };
        let derived_from = match t.get("derived-from") {
            None => None,
            Some(i) => {
                let d = i
                    .as_table()
                    .ok_or_else(|| invalid(&key("derived-from"), "must be a table"))?;
                let k = |f: &str| format!("{TABLE}.derived-from.{f}");
                let title = trimmed(string(d, "title", &k("title"))?)
                    .ok_or_else(|| invalid(&k("title"), "missing"))?;
                let license = trimmed(string(d, "license", &k("license"))?);
                if let Some(l) = &license {
                    check_license(&k("license"), l)?;
                }
                Some(DerivedFrom {
                    title,
                    citation: trimmed(string(d, "citation", &k("citation"))?),
                    url: trimmed(string(d, "url", &k("url"))?),
                    license,
                })
            }
        };
        Ok(Publication {
            title: get("title")?,
            description: get("description")?,
            version,
            license,
            results_license,
            keywords,
            repository: get("repository")?,
            related,
            derived_from,
        })
    }

    /// Replaces the `[publication]` table, keeping keys of it that Logos doesn't know.
    pub fn set_publication(&mut self, p: &Publication) -> Result<(), ProjectError> {
        if let Some(v) = &p.version
            && !is_version(v.trim())
        {
            return Err(invalid(
                "publication.version",
                &format!("`{v}` must be three numbers, such as 1.0.0"),
            ));
        }
        for (k, l) in [
            ("publication.license", &p.license),
            ("publication.results-license", &p.results_license),
        ] {
            if let Some(l) = l {
                check_license(k, l.trim())?;
            }
        }
        let t = self
            .doc
            .entry(TABLE)
            .or_insert(Item::Table(Table::new()))
            .as_table_mut()
            .ok_or_else(|| invalid(TABLE, "must be a table"))?;
        let opt = |s: &Option<String>| trimmed(s.clone());
        set_optional(t, "title", opt(&p.title).as_deref());
        set_optional(t, "description", opt(&p.description).as_deref());
        set_optional(t, "version", opt(&p.version).as_deref());
        set_optional(t, "license", opt(&p.license).as_deref());
        set_optional(t, "results-license", opt(&p.results_license).as_deref());
        let keywords: Vec<&str> = p
            .keywords
            .iter()
            .map(|k| k.trim())
            .filter(|k| !k.is_empty())
            .collect();
        if keywords.is_empty() {
            t.remove("keywords");
        } else {
            t["keywords"] = value(Array::from_iter(keywords));
        }
        set_optional(t, "repository", opt(&p.repository).as_deref());
        let mut related = ArrayOfTables::new();
        for r in &p.related {
            if r.citation.trim().is_empty() {
                return Err(invalid("publication.related.citation", "missing"));
            }
            let mut rt = Table::new();
            rt.insert("citation", value(r.citation.trim()));
            set_optional(&mut rt, "doi", opt(&r.doi).as_deref());
            set_optional(&mut rt, "url", opt(&r.url).as_deref());
            related.push(rt);
        }
        if related.is_empty() {
            t.remove("related");
        } else {
            t.insert("related", Item::ArrayOfTables(related));
        }
        match &p.derived_from {
            None => {
                t.remove("derived-from");
            }
            Some(d) => {
                if d.title.trim().is_empty() {
                    return Err(invalid("publication.derived-from.title", "missing"));
                }
                if let Some(l) = &d.license {
                    check_license("publication.derived-from.license", l.trim())?;
                }
                let mut dt = Table::new();
                dt.insert("title", value(d.title.trim()));
                set_optional(&mut dt, "citation", opt(&d.citation).as_deref());
                set_optional(&mut dt, "url", opt(&d.url).as_deref());
                set_optional(&mut dt, "license", opt(&d.license).as_deref());
                t.insert("derived-from", Item::Table(dt));
            }
        }
        if t.is_empty() {
            self.doc.remove(TABLE);
        }
        Ok(())
    }
}

/// What the Info tab of a NetLogo Models Library model says about where it came from, when it
/// says so: NetLogo 7.0.4's library models end their Info tab with a "HOW TO CITE" section
/// naming the model, its author and its address under `ccl.northwestern.edu/netlogo/models`,
/// and a "COPYRIGHT AND LICENSE" section with the Creative Commons license.
pub fn models_library_origin(info: &str) -> Option<DerivedFrom> {
    let url_start = info.find("ccl.northwestern.edu/netlogo/models/")?;
    let line_start = info[..url_start].rfind('\n').map_or(0, |i| i + 1);
    let line_end = info[url_start..]
        .find('\n')
        .map_or(info.len(), |i| url_start + i);
    let line = info[line_start..line_end]
        .trim()
        .trim_start_matches(['*', '-'])
        .trim();
    let url = {
        let from = info[..url_start]
            .rfind("http")
            .filter(|i| *i >= line_start)
            .unwrap_or(url_start);
        let tail = &info[from..line_end];
        let end = tail
            .find(|c: char| c.is_whitespace() || c == ')' || c == '>')
            .unwrap_or(tail.len());
        tail[..end].trim_end_matches('.').to_owned()
    };
    // "Wilensky, U. (1997).  NetLogo Wolf Sheep Predation model.  http://..."
    let title = line
        .split_once("NetLogo ")
        .and_then(|(_, rest)| rest.split_once(" model"))
        .map(|(t, _)| t.trim().to_owned())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "a NetLogo Models Library model".to_owned());
    let lower = info.to_ascii_lowercase();
    let license = if lower.contains("attribution-noncommercial-sharealike 3.0")
        || lower.contains("by-nc-sa/3.0")
    {
        Some("CC-BY-NC-SA-3.0".to_owned())
    } else if lower.contains("by-nc-sa/4.0") || lower.contains("noncommercial-sharealike 4.0") {
        Some("CC-BY-NC-SA-4.0".to_owned())
    } else if lower.contains("creative commons") {
        Some("CC-BY-NC-SA-3.0".to_owned())
    } else {
        None
    };
    Some(DerivedFrom {
        title,
        citation: Some(line.split_whitespace().collect::<Vec<_>>().join(" ")),
        url: Some(url),
        license,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_checks() {
        let mut p = Project::new("/p", "m.nlogox").unwrap();
        assert_eq!(p.publication().unwrap(), Publication::default());
        let pubn = Publication {
            title: Some("Commons".into()),
            description: Some("Herders share a pasture.".into()),
            version: Some("1.2.0".into()),
            license: Some("MIT".into()),
            results_license: Some("CC-BY-4.0".into()),
            keywords: vec!["commons".into(), "GABM".into()],
            repository: None,
            related: vec![Related {
                citation: "Lovelace, A. (2027). Herding.".into(),
                doi: Some("10.1/x".into()),
                url: None,
            }],
            derived_from: Some(DerivedFrom {
                title: "Wolf Sheep Predation".into(),
                citation: None,
                url: Some("http://ccl.northwestern.edu/netlogo/models/WolfSheepPredation".into()),
                license: Some("CC-BY-NC-SA-3.0".into()),
            }),
        };
        p.set_publication(&pubn).unwrap();
        let text = p.to_toml();
        assert!(text.contains("[publication]"), "{text}");
        assert!(text.contains("[[publication.related]]"), "{text}");
        assert!(text.contains("[publication.derived-from]"), "{text}");
        let again = Project::parse("/p", &text).unwrap();
        assert_eq!(again.publication().unwrap(), pubn);
        let bad = |from: &str, to: &str| {
            Project::parse("/p", &text.replace(from, to))
                .unwrap()
                .publication()
                .unwrap_err()
                .to_string()
        };
        assert!(bad("\"1.2.0\"", "\"1.2\"").contains("three numbers"));
        assert!(bad("\"MIT\"", "\"MIT or so\"").contains("SPDX"));
        // Emptying it removes the table.
        p.set_publication(&Publication::default()).unwrap();
        assert!(!p.to_toml().contains("publication"), "{}", p.to_toml());
    }

    #[test]
    fn unknown_keys_are_kept() {
        let mut p = Project::parse(
            "/p",
            "[project]\nmodel = \"m.nlogox\"\n\n[publication]\ntitle = \"A\"\nfuture = 1\n",
        )
        .unwrap();
        let mut d = p.publication().unwrap();
        d.title = Some("B".into());
        p.set_publication(&d).unwrap();
        let text = p.to_toml();
        assert!(
            text.contains("future = 1") && text.contains("title = \"B\""),
            "{text}"
        );
    }

    #[test]
    fn finds_a_models_library_origin() {
        let info = "## HOW TO CITE\n\nIf you mention this model, please cite:\n\n\
            * Wilensky, U. (1997).  NetLogo Wolf Sheep Predation model.  \
            http://ccl.northwestern.edu/netlogo/models/WolfSheepPredation.  Center for \
            Connected Learning and Computer-Based Modeling, Northwestern University, Evanston, IL.\n\n\
            ## COPYRIGHT AND LICENSE\n\nThis work is licensed under the Creative Commons \
            Attribution-NonCommercial-ShareAlike 3.0 License.\n";
        let d = models_library_origin(info).unwrap();
        assert_eq!(d.title, "Wolf Sheep Predation");
        assert_eq!(
            d.url.as_deref(),
            Some("http://ccl.northwestern.edu/netlogo/models/WolfSheepPredation")
        );
        assert_eq!(d.license.as_deref(), Some("CC-BY-NC-SA-3.0"));
        assert!(
            d.citation
                .unwrap()
                .starts_with("Wilensky, U. (1997). NetLogo")
        );
        assert!(models_library_origin("## WHAT IS IT?\nMy own model.").is_none());
    }
}
