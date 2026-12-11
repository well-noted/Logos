//! Data dictionaries: a description of the columns of a data file.
//!
//! ```toml
//! description = "Water sources by period"
//! source = "Dean et al. 1985"
//! format = "whitespace-separated, no header"
//!
//! [[column]]
//! name = "x"
//! type = "number"          # number | integer | string | boolean | date | other
//! unit = "patch"
//! description = "Patch x coordinate"
//! ```

use crate::ProjectError;
use crate::sensitivity::{
    Class, Cluster, Permission, STRICTNESS_ORDER, Sensitivity, Transform, defaults,
};

// Sensitivity: a `[sensitivity]` table for the file and, per
// column, `sensitivity`, `transform`, `grid_km` and `min_cell`:
//
//     [sensitivity]
//     class = "site-location"   # public | site-location | personal | community-controlled
//                               # | restricted | unreviewed
//     indigenous = true
//     permission = "recorded"   # none | pending | recorded
//
//     [[column]]
//     name = "x"
//     sensitivity = "site-location"
//     transform = "coarsen"     # drop | coarsen | pseudonymize | aggregate | none
//     grid_km = 10.0

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Column {
    pub name: String,
    pub r#type: Option<String>,
    pub unit: Option<String>,
    pub description: Option<String>,
    /// The column's own class; none means the file's class.
    pub sensitivity: Option<Class>,
    pub transform: Option<Transform>,
    pub grid_km: Option<f64>,
    pub min_cell: Option<u32>,
}

impl Column {
    /// The transform, with the default.
    pub fn transform_or_default(&self) -> Transform {
        self.transform.unwrap_or(defaults::TRANSFORM)
    }
    /// The coarsening grid, with the default.
    pub fn grid_km_or_default(&self) -> f64 {
        self.grid_km.unwrap_or(defaults::GRID_KM)
    }
    /// The smallest group `aggregate` keeps, with the default.
    pub fn min_cell_or_default(&self) -> u32 {
        self.min_cell.unwrap_or(defaults::MIN_CELL)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DataDictionary {
    pub description: Option<String>,
    pub source: Option<String>,
    pub format: Option<String>,
    pub columns: Vec<Column>,
    /// The `[sensitivity]` table; none when the file has none (which reads as `unreviewed`).
    pub sensitivity: Option<Sensitivity>,
    /// For a derived file: where it came from, as written (a name, or `name (sha256 ...)`).
    /// Read only; the tools that make derived files write it.
    pub derived_from: Option<String>,
}

/// A string key that, when present, must be one of a closed vocabulary.
fn word<T>(
    t: &toml_edit::Table,
    key: &str,
    path: &str,
    parse: fn(&str) -> Option<T>,
    words: fn() -> String,
) -> Result<Option<T>, ProjectError> {
    let Some(item) = t.get(key) else {
        return Ok(None);
    };
    let name = format!("{path}{key}");
    let text = item
        .as_str()
        .ok_or_else(|| ProjectError::Invalid(name.clone(), "must be a string".into()))?;
    parse(text)
        .map(Some)
        .ok_or_else(|| ProjectError::Invalid(name, format!("must be one of {}", words())))
}

fn text_key(t: &toml_edit::Table, key: &str, path: &str) -> Result<Option<String>, ProjectError> {
    match t.get(key) {
        None => Ok(None),
        Some(i) => i.as_str().map(|v| Some(v.to_owned())).ok_or_else(|| {
            ProjectError::Invalid(format!("{path}{key}"), "must be a string".to_owned())
        }),
    }
}

fn bool_key(t: &toml_edit::Table, key: &str, path: &str) -> Result<Option<bool>, ProjectError> {
    match t.get(key) {
        None => Ok(None),
        Some(i) => i.as_bool().map(Some).ok_or_else(|| {
            ProjectError::Invalid(format!("{path}{key}"), "must be true or false".to_owned())
        }),
    }
}

fn sensitivity_table(t: &toml_edit::Table) -> Result<Sensitivity, ProjectError> {
    let p = "sensitivity.";
    Ok(Sensitivity {
        class: word(t, "class", p, Class::parse, Class::words)?,
        indigenous: bool_key(t, "indigenous", p)?,
        authority: text_key(t, "authority", p)?,
        contact: text_key(t, "contact", p)?,
        permission: word(t, "permission", p, Permission::parse, Permission::words)?,
        permission_note: text_key(t, "permission_note", p)?,
        care_statement: text_key(t, "care_statement", p)?,
        cluster: word(t, "cluster", p, Cluster::parse, Cluster::words)?,
        withdrawn: bool_key(t, "withdrawn", p)?.unwrap_or(false),
        withdrawn_on: text_key(t, "withdrawn_on", p)?,
        answer: text_key(t, "answer", p)?,
        note: text_key(t, "note", p)?,
    })
}

/// `derived_from` as one line: a string, or a table with `file` and `sha256`.
fn derived_from_text(item: &toml_edit::Item) -> Option<String> {
    if let Some(s) = item.as_str() {
        return Some(s.to_owned());
    }
    let t = item.as_table_like()?;
    let file = t
        .get("file")
        .or_else(|| t.get("name"))
        .and_then(|i| i.as_str())?;
    Some(match t.get("sha256").and_then(|i| i.as_str()) {
        Some(sha) => format!("{file} (sha256 {})", sha.get(..12).unwrap_or(sha)),
        None => file.to_owned(),
    })
}

const TYPES: [&str; 6] = ["number", "integer", "string", "boolean", "date", "other"];

impl DataDictionary {
    pub fn parse(text: &str) -> Result<DataDictionary, ProjectError> {
        let doc: toml_edit::DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| {
            ProjectError::Toml("data dictionary".into(), e.to_string())
        })?;
        let s = |t: &toml_edit::Table, k: &str| -> Result<Option<String>, ProjectError> {
            match t.get(k) {
                None => Ok(None),
                Some(i) => i.as_str().map(|v| Some(v.to_owned())).ok_or_else(|| {
                    ProjectError::Invalid(k.to_owned(), "must be a string".to_owned())
                }),
            }
        };
        let root = doc.as_table();
        let mut columns = Vec::new();
        if let Some(item) = root.get("column") {
            let tables = item.as_array_of_tables().ok_or_else(|| {
                ProjectError::Invalid("column".into(), "must be [[column]] tables".into())
            })?;
            for (i, t) in tables.iter().enumerate() {
                let name = s(t, "name")?.ok_or_else(|| {
                    ProjectError::Invalid(format!("column[{i}].name"), "missing".into())
                })?;
                let r#type = s(t, "type")?;
                if let Some(ty) = &r#type
                    && !TYPES.contains(&ty.as_str())
                {
                    return Err(ProjectError::Invalid(
                        format!("column[{i}].type"),
                        format!("must be one of {}", TYPES.join(", ")),
                    ));
                }
                let p = format!("column[{i}].");
                let grid_km = match t.get("grid_km") {
                    None => None,
                    Some(v) => {
                        let g = v.as_float().or_else(|| v.as_integer().map(|n| n as f64));
                        match g {
                            Some(g) if g.is_finite() && g >= defaults::MIN_GRID_KM => Some(g),
                            _ => {
                                return Err(ProjectError::Invalid(
                                    format!("{p}grid_km"),
                                    format!(
                                        "must be a number of at least {min} km, not {shown}: a finer grid leaves a site almost where it was. Set grid_km = {} (the default) or a coarser grid, or remove the key",
                                        defaults::GRID_KM,
                                        min = defaults::MIN_GRID_KM,
                                        shown = v
                                            .as_value()
                                            .map(|x| x.to_string().trim().to_owned())
                                            .unwrap_or_default(),
                                    ),
                                ));
                            }
                        }
                    }
                };
                let min_cell = match t.get("min_cell") {
                    None => None,
                    Some(v) => match v.as_integer().and_then(|n| u32::try_from(n).ok()) {
                        Some(n) if n >= defaults::MIN_MIN_CELL => Some(n),
                        _ => {
                            return Err(ProjectError::Invalid(
                                format!("{p}min_cell"),
                                format!(
                                    "must be a whole number of at least {min}, not {shown}: a smaller group would not hide anyone. Set min_cell = {} (the default) or a larger number, or remove the key",
                                    defaults::MIN_CELL,
                                    min = defaults::MIN_MIN_CELL,
                                    shown = v
                                        .as_value()
                                        .map(|x| x.to_string().trim().to_owned())
                                        .unwrap_or_default(),
                                ),
                            ));
                        }
                    },
                };
                columns.push(Column {
                    name,
                    r#type,
                    unit: s(t, "unit")?,
                    description: s(t, "description")?,
                    sensitivity: word(t, "sensitivity", &p, Class::parse, Class::words)?,
                    transform: word(t, "transform", &p, Transform::parse, Transform::words)?,
                    grid_km,
                    min_cell,
                });
            }
        }
        let sensitivity = match root.get("sensitivity") {
            None => None,
            Some(item) => Some(sensitivity_table(item.as_table().ok_or_else(|| {
                ProjectError::Invalid("sensitivity".into(), "must be a [sensitivity] table".into())
            })?)?),
        };
        Ok(DataDictionary {
            description: s(root, "description")?,
            source: s(root, "source")?,
            format: s(root, "format")?,
            columns,
            sensitivity,
            derived_from: root.get("derived_from").and_then(derived_from_text),
        })
    }

    /// True when the upload question was answered "yes" or "unsure" and nobody has set a class
    /// since: there is no `class`, or it is still `unreviewed` (which is what the upload
    /// writes). The gates read such a file as `restricted`.
    pub fn has_unclassified_site_answer(&self) -> bool {
        self.sensitivity.as_ref().is_some_and(|s| {
            matches!(s.class, None | Some(Class::Unreviewed))
                && s.answer.as_deref().is_some_and(|a| {
                    matches!(a.trim().to_ascii_lowercase().as_str(), "yes" | "unsure")
                })
        })
    }

    /// The class of the file as the gates read it: its `[sensitivity]` class; `restricted` for
    /// an upload answer of "yes" or "unsure" with no class, or `unreviewed` (fail closed
    /// until a human sets one); otherwise `unreviewed`.
    pub fn file_class(&self) -> Class {
        if self.has_unclassified_site_answer() {
            return Class::Restricted;
        }
        self.sensitivity
            .as_ref()
            .and_then(|s| s.class)
            .unwrap_or(defaults::CLASS)
    }

    /// The class of one column: its own, or the file's.
    pub fn column_class(&self, column: &Column) -> Class {
        column.sensitivity.unwrap_or_else(|| self.file_class())
    }

    /// Every class present: the file's and each column's own, once each, least to most strict
    /// ([`crate::sensitivity::STRICTNESS_ORDER`]). A gate evaluates each of its rules against
    /// every class in this list; it never keys on one "effective" class.
    pub fn classes_present(&self) -> Vec<Class> {
        let mut found = vec![self.file_class()];
        found.extend(self.columns.iter().filter_map(|c| c.sensitivity));
        STRICTNESS_ORDER
            .iter()
            .copied()
            .filter(|c| found.contains(c))
            .collect()
    }

    /// The strictest class present, for display only; gates use [`Self::classes_present`].
    pub fn effective_class(&self) -> Class {
        self.classes_present()
            .last()
            .copied()
            .unwrap_or(defaults::CLASS)
    }

    /// True when the file has no class on record (no `[sensitivity]` table, or no `class`),
    /// and the upload answer does not make it `restricted`.
    pub fn is_unreviewed(&self) -> bool {
        self.file_class() == Class::Unreviewed
    }

    /// The dictionary as TOML. With `existing`, the text of the file being replaced, keys
    /// Logos doesn't know are kept: at the top, and in each column, matched by name.
    pub fn to_toml(&self, existing: Option<&str>) -> String {
        use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};
        let mut doc: DocumentMut = existing.and_then(|t| t.parse().ok()).unwrap_or_default();
        let set = |t: &mut Table, k: &str, v: Option<&str>| match v.filter(|v| !v.is_empty()) {
            Some(v) => t[k] = value(v),
            None => {
                t.remove(k);
            }
        };
        let old: Vec<Table> = doc
            .get("column")
            .and_then(Item::as_array_of_tables)
            .map(|a| a.iter().cloned().collect())
            .unwrap_or_default();
        let root = doc.as_table_mut();
        set(root, "description", self.description.as_deref());
        set(root, "source", self.source.as_deref());
        set(root, "format", self.format.as_deref());
        let mut columns = ArrayOfTables::new();
        for c in &self.columns {
            let mut t = old
                .iter()
                .find(|t| t.get("name").and_then(Item::as_str) == Some(c.name.as_str()))
                .cloned()
                .unwrap_or_default();
            t["name"] = value(&c.name);
            set(&mut t, "type", c.r#type.as_deref());
            set(&mut t, "unit", c.unit.as_deref());
            set(&mut t, "description", c.description.as_deref());
            // Sensitivity keys are written when set; a column an editor knows nothing about
            // keeps what the file already had.
            if let Some(v) = c.sensitivity {
                t["sensitivity"] = value(v.as_str());
            }
            if let Some(v) = c.transform {
                t["transform"] = value(v.as_str());
            }
            if let Some(v) = c.grid_km {
                t["grid_km"] = value(v);
            }
            if let Some(v) = c.min_cell {
                t["min_cell"] = value(i64::from(v));
            }
            columns.push(t);
        }
        if let Some(s) = &self.sensitivity {
            let mut table = match root.get("sensitivity") {
                Some(Item::Table(t)) => t.clone(),
                _ => Table::new(),
            };
            let word = |t: &mut Table, k: &str, v: Option<&str>| match v {
                Some(v) => t[k] = value(v),
                None => {
                    t.remove(k);
                }
            };
            word(&mut table, "class", s.class.map(Class::as_str));
            match s.indigenous {
                Some(b) => table["indigenous"] = value(b),
                None => {
                    table.remove("indigenous");
                }
            }
            set(&mut table, "authority", s.authority.as_deref());
            set(&mut table, "contact", s.contact.as_deref());
            word(
                &mut table,
                "permission",
                s.permission.map(Permission::as_str),
            );
            set(&mut table, "permission_note", s.permission_note.as_deref());
            set(&mut table, "care_statement", s.care_statement.as_deref());
            word(&mut table, "cluster", s.cluster.map(Cluster::as_str));
            if s.withdrawn {
                table["withdrawn"] = value(true);
            } else {
                table.remove("withdrawn");
            }
            set(&mut table, "withdrawn_on", s.withdrawn_on.as_deref());
            set(&mut table, "answer", s.answer.as_deref());
            set(&mut table, "note", s.note.as_deref());
            root.insert("sensitivity", Item::Table(table));
        }
        root.remove("column");
        if !columns.is_empty() {
            root.insert("column", Item::ArrayOfTables(columns));
        }
        doc.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_dictionary() {
        let d = DataDictionary::parse(
            "description = \"Water\"\nformat = \"whitespace-separated\"\n\
             [[column]]\nname = \"x\"\ntype = \"integer\"\nunit = \"patch\"\n\
             [[column]]\nname = \"start-date\"\n",
        )
        .unwrap();
        assert_eq!(d.description.as_deref(), Some("Water"));
        assert_eq!(d.columns.len(), 2);
        assert_eq!(d.columns[0].unit.as_deref(), Some("patch"));
        assert_eq!(d.columns[1].r#type, None);
        assert!(DataDictionary::parse("[[column]]\ntype = \"number\"").is_err());
        assert!(DataDictionary::parse("[[column]]\nname = \"a\"\ntype = \"float\"").is_err());
    }

    #[test]
    fn writes_a_dictionary_and_keeps_unknown_keys() {
        let text = "description = \"Water\"\nreviewed = true\n\n\
                    [[column]]\nname = \"x\"\ntype = \"integer\"\nmissing = \"-1\"\n\n\
                    [[column]]\nname = \"y\"\n";
        let mut d = DataDictionary::parse(text).unwrap();
        d.source = Some("Dean 1985".into());
        d.columns[0].unit = Some("patch".into());
        d.columns.remove(1);
        d.columns.push(Column {
            name: "kind".into(),
            r#type: Some("string".into()),
            unit: None,
            description: Some("Spring or well".into()),
            ..Column::default()
        });
        let out = d.to_toml(Some(text));
        assert!(out.contains("reviewed = true"));
        assert!(out.contains("missing = \"-1\""));
        let back = DataDictionary::parse(&out).unwrap();
        assert_eq!(back, d);
        // From nothing.
        let fresh = DataDictionary::parse(&d.to_toml(None)).unwrap();
        assert_eq!(fresh, d);
    }

    const FULL: &str = r#"description = "Sites"
derived_from = "sites.csv"

[sensitivity]
class = "site-location"
indigenous = true
authority = "A Council"
contact = "office"
permission = "pending"
permission_note = "asked in May"
care_statement = "shared benefit"
cluster = "transformed-only"
withdrawn = false
answer = "yes"

[[column]]
name = "x"
sensitivity = "site-location"
transform = "coarsen"
grid_km = 5

[[column]]
name = "n"
transform = "aggregate"
min_cell = 3
"#;

    #[test]
    fn sensitivity_round_trips() {
        let d = DataDictionary::parse(FULL).unwrap();
        let s = d.sensitivity.as_ref().unwrap();
        assert_eq!(s.class, Some(Class::SiteLocation));
        assert_eq!(s.indigenous, Some(true));
        assert_eq!(s.permission, Some(Permission::Pending));
        assert_eq!(s.cluster, Some(Cluster::TransformedOnly));
        assert_eq!(d.columns[0].grid_km, Some(5.0));
        assert_eq!(d.columns[0].transform, Some(Transform::Coarsen));
        assert_eq!(d.columns[1].min_cell, Some(3));
        assert_eq!(d.derived_from.as_deref(), Some("sites.csv"));
        let out = d.to_toml(Some(FULL));
        assert_eq!(DataDictionary::parse(&out).unwrap(), d);
        let fresh = DataDictionary::parse(&d.to_toml(None)).unwrap();
        assert_eq!(fresh.sensitivity, d.sensitivity);
        assert_eq!(fresh.columns, d.columns);
    }

    #[test]
    fn closed_vocabularies_reject_unknown_words() {
        for bad in [
            "[sensitivity]\nclass = \"secret\"",
            // An empty word is as unknown as any other.
            "[sensitivity]\nclass = \"\"",
            "[sensitivity]\nclass = \" \"",
            "[sensitivity]\npermission = \"\"",
            "[sensitivity]\ncluster = \"\"",
            "[[column]]\nname = \"x\"\nsensitivity = \"\"",
            "[[column]]\nname = \"x\"\ntransform = \"\"",
            "[sensitivity]\npermission = \"granted\"",
            "[sensitivity]\ncluster = \"maybe\"",
            "[sensitivity]\nindigenous = \"yes\"",
            "[[column]]\nname = \"x\"\nsensitivity = \"private\"",
            "[[column]]\nname = \"x\"\ntransform = \"blur\"",
            "[[column]]\nname = \"x\"\ngrid_km = 0",
            "[[column]]\nname = \"x\"\ngrid_km = 0.5",
            "[[column]]\nname = \"x\"\nmin_cell = 0",
            "[[column]]\nname = \"x\"\nmin_cell = 1",
            "[sensitivity]\nclass = 1",
            "[sensitivity]\nwithdrawn = \"true\"",
        ] {
            assert!(
                matches!(DataDictionary::parse(bad), Err(ProjectError::Invalid(..))),
                "{bad}"
            );
        }
        let e = DataDictionary::parse("[sensitivity]\nclass = \"secret\"").unwrap_err();
        assert!(e.to_string().contains("sensitivity.class"));
        assert!(e.to_string().contains("site-location"));
    }

    #[test]
    fn strictest_class_wins() {
        let d = DataDictionary::parse(
            "[sensitivity]\nclass = \"public\"\n[[column]]\nname = \"a\"\n\
             [[column]]\nname = \"b\"\nsensitivity = \"personal\"\n\
             [[column]]\nname = \"c\"\nsensitivity = \"restricted\"\n",
        )
        .unwrap();
        assert_eq!(d.file_class(), Class::Public);
        assert_eq!(d.column_class(&d.columns[0]), Class::Public);
        assert_eq!(d.column_class(&d.columns[1]), Class::Personal);
        assert_eq!(d.effective_class(), Class::Restricted);
        assert_eq!(
            Class::Public.strictest(Class::Unreviewed),
            Class::Unreviewed
        );
    }

    #[test]
    fn a_missing_table_is_unreviewed_and_defaults_apply() {
        let d = DataDictionary::parse("[[column]]\nname = \"x\"\n").unwrap();
        assert!(d.sensitivity.is_none());
        assert_eq!(d.file_class(), Class::Unreviewed);
        assert!(d.is_unreviewed());
        assert_eq!(d.columns[0].grid_km_or_default(), 10.0);
        assert_eq!(d.columns[0].min_cell_or_default(), 5);
        assert_eq!(d.columns[0].transform_or_default(), Transform::None);
        // A table without a class is unreviewed as well.
        let d = DataDictionary::parse("[sensitivity]\nanswer = \"no\"\n").unwrap();
        assert!(d.is_unreviewed());
    }

    #[test]
    fn editing_without_sensitivity_keeps_what_the_file_had() {
        let mut d = DataDictionary::parse(FULL).unwrap();
        d.sensitivity = None;
        d.columns[0].sensitivity = None;
        d.columns[0].transform = None;
        d.description = Some("Edited".into());
        let out = d.to_toml(Some(FULL));
        assert!(out.contains("class = \"site-location\""));
        assert!(out.contains("transform = \"coarsen\""));
        assert!(out.contains("Edited"));
    }

    #[test]
    fn a_value_below_a_minimum_says_what_to_set() {
        let e = DataDictionary::parse("[[column]]\nname = \"x\"\ngrid_km = 0.5\n")
            .unwrap_err()
            .to_string();
        assert!(e.contains("column[0].grid_km"), "{e}");
        assert!(e.contains("at least 1 km, not 0.5"), "{e}");
        assert!(e.contains("Set grid_km = 10"), "{e}");
        let e = DataDictionary::parse("[[column]]\nname = \"x\"\nmin_cell = 1\n")
            .unwrap_err()
            .to_string();
        assert!(e.contains("column[0].min_cell"), "{e}");
        assert!(e.contains("at least 2, not 1"), "{e}");
        assert!(e.contains("Set min_cell = 5"), "{e}");
        // No runs of spaces from a broken line continuation.
        assert!(!e.contains("  "), "{e}");
        let e = DataDictionary::parse("[[column]]\nname = \"x\"\ngrid_km = 0.5\n")
            .unwrap_err()
            .to_string();
        assert!(!e.contains("  "), "{e}");
    }

    #[test]
    fn the_minimums_are_the_shared_constants() {
        let ok = DataDictionary::parse(&format!(
            "[[column]]\nname = \"x\"\ngrid_km = {}\nmin_cell = {}\n",
            defaults::MIN_GRID_KM,
            defaults::MIN_MIN_CELL
        ))
        .unwrap();
        assert_eq!(ok.columns[0].grid_km, Some(defaults::MIN_GRID_KM));
        assert_eq!(ok.columns[0].min_cell, Some(defaults::MIN_MIN_CELL));
        assert_eq!((defaults::MIN_GRID_KM, defaults::MIN_MIN_CELL), (1.0, 2));
    }

    #[test]
    fn every_class_present_is_listed_in_strictness_order() {
        let d = DataDictionary::parse(
            "[sensitivity]\nclass = \"site-location\"\n\
             [[column]]\nname = \"a\"\nsensitivity = \"community-controlled\"\n\
             [[column]]\nname = \"b\"\nsensitivity = \"public\"\n\
             [[column]]\nname = \"c\"\n",
        )
        .unwrap();
        assert_eq!(
            d.classes_present(),
            [
                Class::Public,
                Class::SiteLocation,
                Class::CommunityControlled
            ]
        );
        assert_eq!(d.effective_class(), Class::CommunityControlled);
    }

    #[test]
    fn a_legacy_yes_or_unsure_answer_without_a_class_is_restricted() {
        for answer in ["yes", "unsure", "YES"] {
            let d =
                DataDictionary::parse(&format!("[sensitivity]\nanswer = \"{answer}\"\n")).unwrap();
            assert!(d.has_unclassified_site_answer(), "{answer}");
            assert_eq!(d.file_class(), Class::Restricted, "{answer}");
            assert_eq!(d.classes_present(), [Class::Restricted]);
        }
        let no = DataDictionary::parse("[sensitivity]\nanswer = \"no\"\n").unwrap();
        assert_eq!(no.file_class(), Class::Unreviewed);
        // Once a human sets a class, the class decides.
        let set = DataDictionary::parse("[sensitivity]\nanswer = \"yes\"\nclass = \"personal\"\n")
            .unwrap();
        assert_eq!(set.file_class(), Class::Personal);
        // What the upload itself writes (`unreviewed` plus the answer) is gated as restricted.
        let up = DataDictionary::parse("[sensitivity]\nanswer = \"yes\"\nclass = \"unreviewed\"\n")
            .unwrap();
        assert_eq!(up.file_class(), Class::Restricted);
        // A "no" answer left unreviewed stays unreviewed.
        let no = DataDictionary::parse("[sensitivity]\nanswer = \"no\"\nclass = \"unreviewed\"\n")
            .unwrap();
        assert_eq!(no.file_class(), Class::Unreviewed);
    }
}
