//! `[data.access]`: the data the assistant and other clients may read. The user makes every
//! grant; each is a folder or a file, relative to the project folder or absolute, read only,
//! and with or without its subfolders.
//!
//! ```toml
//! [data.access]
//! local-only = true          # data goes only to providers on this computer
//! exclude = ["*.bak", "raw"] # patterns never read, besides the default ones; a folder's
//!                            # pattern covers everything under it, `**` is any depth
//! allow-hard-links = true    # read files that have other names on disk (off by default)
//!
//! [[data.access.grants]]
//! path = "data"
//! subfolders = true
//! ```
//!
//! A `[[files]]` entry with `secret = true` is never read through a grant either.

use toml_edit::{Array, ArrayOfTables, Item, Table, value};

use crate::{Project, ProjectError, invalid, string};

/// One granted location.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DataGrant {
    /// Relative to the project folder with `/`, or absolute.
    pub path: String,
    /// Whether files in its subfolders count too.
    pub subfolders: bool,
}

/// The project's data access.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DataAccess {
    pub grants: Vec<DataGrant>,
    /// File name or relative-path patterns (`*`, `?` and `**`) never read, besides the
    /// defaults; a pattern that matches a folder covers everything in it.
    pub exclude: Vec<String>,
    /// Data may go only to providers on this computer.
    pub local_only: bool,
    /// Files with more than one name (hard links) may be read, for folders that use them on
    /// purpose. Off, such a file is refused: the other name may be outside the grant, or an
    /// excluded file.
    pub hard_links: bool,
}

impl Project {
    /// The `[data.access]` table, if there is one.
    fn access_table(&self) -> Result<Option<&Table>, ProjectError> {
        let Some(data) = self.doc.get("data") else {
            return Ok(None);
        };
        let data = data
            .as_table()
            .ok_or_else(|| invalid("data", "must be a table"))?;
        data.get("access")
            .map(|a| {
                a.as_table()
                    .ok_or_else(|| invalid("data.access", "must be a table"))
            })
            .transpose()
    }

    /// The data the assistant and clients may read; none when `logos.toml` doesn't say.
    pub fn data_access(&self) -> Result<DataAccess, ProjectError> {
        let Some(t) = self.access_table()? else {
            return Ok(DataAccess::default());
        };
        let local_only = match t.get("local-only") {
            None => false,
            Some(i) => i
                .as_bool()
                .ok_or_else(|| invalid("data.access.local-only", "must be true or false"))?,
        };
        let hard_links = match t.get("allow-hard-links") {
            None => false,
            Some(i) => i
                .as_bool()
                .ok_or_else(|| invalid("data.access.allow-hard-links", "must be true or false"))?,
        };
        let exclude = match t.get("exclude") {
            None => Vec::new(),
            Some(i) => i
                .as_array()
                .ok_or_else(|| invalid("data.access.exclude", "must be a list of patterns"))?
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .ok_or_else(|| invalid("data.access.exclude", "must be a list of patterns"))
                })
                .collect::<Result<_, _>>()?,
        };
        let grants = match t.get("grants") {
            None => Vec::new(),
            Some(i) => i
                .as_array_of_tables()
                .ok_or_else(|| {
                    invalid(
                        "data.access.grants",
                        "must be an array of tables ([[data.access.grants]])",
                    )
                })?
                .iter()
                .enumerate()
                .map(|(n, g)| {
                    let at = |k: &str| format!("data.access.grants[{n}].{k}");
                    let path = string(g, "path", &at("path"))?
                        .filter(|p| !p.trim().is_empty())
                        .ok_or_else(|| invalid(&at("path"), "missing"))?;
                    let subfolders = match g.get("subfolders") {
                        None => false,
                        Some(i) => i
                            .as_bool()
                            .ok_or_else(|| invalid(&at("subfolders"), "must be true or false"))?,
                    };
                    Ok(DataGrant { path, subfolders })
                })
                .collect::<Result<_, ProjectError>>()?,
        };
        Ok(DataAccess {
            grants,
            exclude,
            local_only,
            hard_links,
        })
    }

    /// Writes `[data.access]`, keeping keys Logos doesn't know; removes the table (and `[data]`
    /// when it is left empty) when there is nothing to say.
    pub fn set_data_access(&mut self, access: &DataAccess) {
        let empty = access == &DataAccess::default();
        if empty {
            if let Some(data) = self.doc.get_mut("data").and_then(Item::as_table_mut) {
                if let Some(t) = data.get_mut("access").and_then(Item::as_table_mut) {
                    for k in ["grants", "exclude", "local-only", "allow-hard-links"] {
                        t.remove(k);
                    }
                    if t.is_empty() {
                        data.remove("access");
                    }
                }
                if data.is_empty() {
                    self.doc.remove("data");
                }
            }
            return;
        }
        let data = self.doc.entry("data").or_insert_with(|| {
            let mut t = Table::new();
            t.set_implicit(true);
            Item::Table(t)
        });
        let Some(data) = data.as_table_mut() else {
            return;
        };
        let t = data
            .entry("access")
            .or_insert(Item::Table(Table::new()))
            .as_table_mut()
            .expect("data.access is a table (checked when read)");
        if access.local_only {
            t["local-only"] = value(true);
        } else {
            t.remove("local-only");
        }
        if access.hard_links {
            t["allow-hard-links"] = value(true);
        } else {
            t.remove("allow-hard-links");
        }
        if access.exclude.is_empty() {
            t.remove("exclude");
        } else {
            let mut a = Array::new();
            for p in &access.exclude {
                a.push(p.as_str());
            }
            t["exclude"] = value(a);
        }
        if access.grants.is_empty() {
            t.remove("grants");
        } else {
            let mut grants = ArrayOfTables::new();
            for g in &access.grants {
                let mut row = Table::new();
                row["path"] = value(g.path.as_str());
                if g.subfolders {
                    row["subfolders"] = value(true);
                }
                grants.push(row);
            }
            t["grants"] = Item::ArrayOfTables(grants);
        }
    }

    /// The `[[files]]` entries marked `secret = true`: never read through a data grant.
    pub fn secret_files(&self) -> Vec<String> {
        self.doc
            .get("files")
            .and_then(Item::as_array_of_tables)
            .map(|files| {
                files
                    .iter()
                    .filter(|f| f.get("secret").and_then(Item::as_bool) == Some(true))
                    .filter_map(|f| f.get("path").and_then(Item::as_str).map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOML: &str = r#"# A project
[project]
model = "m.nlogox"

[[files]]
path = "data/people.csv"
role = "input"
secret = true

[data]
note = "kept"

[data.access]
local-only = true
exclude = ["*.bak"]
future = "kept too"

[[data.access.grants]]
path = "data"
subfolders = true

[[data.access.grants]]
path = "C:/shared/survey.xlsx"
"#;

    #[test]
    fn reads_grants_exclusions_and_the_privacy_setting() {
        let p = Project::parse("/p", TOML).unwrap();
        let a = p.data_access().unwrap();
        assert!(a.local_only);
        assert_eq!(a.exclude, vec!["*.bak"]);
        assert_eq!(
            a.grants,
            vec![
                DataGrant {
                    path: "data".into(),
                    subfolders: true
                },
                DataGrant {
                    path: "C:/shared/survey.xlsx".into(),
                    subfolders: false
                },
            ]
        );
        assert_eq!(p.secret_files(), vec!["data/people.csv"]);
        let none = Project::parse("/p", "[project]\nmodel = \"m.nlogox\"\n").unwrap();
        assert_eq!(none.data_access().unwrap(), DataAccess::default());
    }

    #[test]
    fn writing_keeps_comments_and_unknown_keys() {
        let mut p = Project::parse("/p", TOML).unwrap();
        let mut a = p.data_access().unwrap();
        a.grants.remove(1);
        a.local_only = false;
        p.set_data_access(&a);
        let text = p.to_toml();
        assert!(text.contains("# A project"));
        assert!(text.contains("note = \"kept\""));
        assert!(text.contains("future = \"kept too\""));
        assert!(!text.contains("survey.xlsx"));
        assert!(!text.contains("local-only"));
        let q = Project::parse("/p", &text).unwrap();
        assert_eq!(q.data_access().unwrap(), a);

        // Nothing to say: the table goes, and `[data]` stays for its own key.
        p.set_data_access(&DataAccess::default());
        let text = p.to_toml();
        assert!(!text.contains("grants"));
        assert!(text.contains("note = \"kept\""));

        // A new project gets the table.
        let mut fresh = Project::parse("/p", "[project]\nmodel = \"m.nlogox\"\n").unwrap();
        fresh.set_data_access(&DataAccess {
            grants: vec![DataGrant {
                path: ".".into(),
                subfolders: false,
            }],
            ..DataAccess::default()
        });
        let text = fresh.to_toml();
        assert!(
            text.contains("[[data.access.grants]]\npath = \".\""),
            "{text}"
        );
        assert!(!text.contains("[data]\n"), "{text}");
        fresh.set_data_access(&DataAccess::default());
        assert!(!fresh.to_toml().contains("data"), "{}", fresh.to_toml());
    }

    #[test]
    fn bad_values_are_reported_with_their_key() {
        let bad = |t: &str| {
            Project::parse("/p", &format!("[project]\nmodel = \"m.nlogox\"\n{t}"))
                .unwrap()
                .data_access()
                .unwrap_err()
                .to_string()
        };
        assert!(bad("[data.access]\nlocal-only = \"yes\"").contains("data.access.local-only"));
        assert!(bad("[data.access]\nexclude = \"*.bak\"").contains("data.access.exclude"));
        assert!(bad("[[data.access.grants]]\nsubfolders = true").contains("grants[0].path"));
    }
}
