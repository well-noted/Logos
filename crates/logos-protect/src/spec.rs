//! What `logos-protect` needs from a data dictionary (`<name>.dictionary.toml`): the
//! `[sensitivity]` table and each `[[column]]`'s `sensitivity`, `transform`, `grid_km`,
//! `min_cell` and `unit`. The whole reading is `parse_dictionary`, one function, so it can be
//! swapped for the project's own dictionary reader.

use toml_edit::{DocumentMut, Item, TableLike};

use crate::coarsen::Units;
use crate::constants::*;
use crate::error::ProtectError;
use logos_project::sensitivity::Transform as Word;

/// A column's transform, with its parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Transform {
    None,
    Drop,
    Coarsen { grid_km: f64, units: Units },
    Pseudonymize,
    Aggregate { min_cell: u64 },
}

impl Transform {
    pub fn name(&self) -> &'static str {
        match self {
            Transform::None => Word::None.as_str(),
            Transform::Drop => Word::Drop.as_str(),
            Transform::Coarsen { .. } => Word::Coarsen.as_str(),
            Transform::Pseudonymize => Word::Pseudonymize.as_str(),
            Transform::Aggregate { .. } => Word::Aggregate.as_str(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColumnSpec {
    pub name: String,
    /// The column's own class; `None` = the file's.
    pub sensitivity: Option<Class>,
    pub transform: Transform,
}

/// The dictionary as `protect` reads it, plus the parsed document so the derived dictionary
/// can carry its descriptive keys over.
#[derive(Debug, Clone)]
pub struct DictionarySpec {
    /// The file's class; a missing `[sensitivity]` table or `class` is `unreviewed`.
    pub class: Class,
    pub withdrawn: bool,
    pub columns: Vec<ColumnSpec>,
    pub document: DocumentMut,
}

impl DictionarySpec {
    pub fn column(&self, name: &str) -> Option<&ColumnSpec> {
        self.columns.iter().find(|c| c.name == name)
    }

    /// Whether any column needs the pseudonym key.
    pub fn needs_key(&self) -> bool {
        self.columns
            .iter()
            .any(|c| c.transform == Transform::Pseudonymize)
    }
}

fn err(m: impl Into<String>) -> ProtectError {
    ProtectError::Dictionary(m.into())
}

fn get_str<'a>(t: &'a dyn TableLike, key: &str, at: &str) -> Result<Option<&'a str>, ProtectError> {
    match t.get(key) {
        None => Ok(None),
        Some(i) => i
            .as_str()
            .map(Some)
            .ok_or_else(|| err(format!("{at}: `{key}` must be a string"))),
    }
}

fn get_bool(t: &dyn TableLike, key: &str, at: &str) -> Result<Option<bool>, ProtectError> {
    match t.get(key) {
        None => Ok(None),
        Some(i) => i
            .as_bool()
            .map(Some)
            .ok_or_else(|| err(format!("{at}: `{key}` must be true or false"))),
    }
}

fn get_class(t: &dyn TableLike, key: &str, at: &str) -> Result<Option<Class>, ProtectError> {
    match get_str(t, key, at)? {
        None => Ok(None),
        Some(s) => Class::parse(s).map(Some).ok_or_else(|| {
            err(format!(
                "{at}: unknown {key} `{s}` (one of {})",
                Class::words()
            ))
        }),
    }
}

/// Reads the keys `protect` uses. Unknown classes, transforms and units are errors, as are
/// a transform's parameters out of range and two columns of one name.
pub fn parse_dictionary(text: &str) -> Result<DictionarySpec, ProtectError> {
    let document: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| err(format!("not valid TOML: {}", e.message())))?;
    let (class, withdrawn) = match document.get("sensitivity") {
        None => (logos_project::sensitivity::defaults::CLASS, false),
        Some(item) => {
            let at = "[sensitivity]";
            let t = item
                .as_table_like()
                .ok_or_else(|| err("`sensitivity` must be a table"))?;
            // A key this crate relies on must have its type, or the dictionary is refused
            // (never read as a default).
            get_bool(t, "indigenous", at)?;
            get_str(t, "answer", at)?;
            let class = match get_class(t, "class", at)? {
                Some(c) => c,
                // A legacy upload answer of yes or unsure with no class is treated as
                // restricted until a person sets a class.
                None => match get_str(t, "answer", at)?.map(|a| a.trim().to_ascii_lowercase()) {
                    Some(a) if a == "yes" || a == "unsure" => Class::Restricted,
                    _ => logos_project::sensitivity::defaults::CLASS,
                },
            };
            (class, get_bool(t, "withdrawn", at)?.unwrap_or(false))
        }
    };
    let mut columns: Vec<ColumnSpec> = Vec::new();
    match document.get("column") {
        None => {}
        Some(Item::ArrayOfTables(a)) => {
            for (i, t) in a.iter().enumerate() {
                let at = format!("[[column]] {}", i + 1);
                let name = get_str(t, "name", &at)?
                    .ok_or_else(|| err(format!("{at}: no `name`")))?
                    .to_string();
                let at = format!("column `{name}`");
                if columns.iter().any(|c| c.name == name) {
                    return Err(err(format!("{at} is described twice")));
                }
                let sensitivity = get_class(t, "sensitivity", &at)?;
                let word = match get_str(t, "transform", &at)? {
                    None => logos_project::sensitivity::defaults::TRANSFORM,
                    Some(w) => Word::parse(w).ok_or_else(|| {
                        err(format!(
                            "{at}: unknown transform `{w}` (one of {})",
                            Word::words()
                        ))
                    })?,
                };
                let transform = match word {
                    Word::None => Transform::None,
                    Word::Drop => Transform::Drop,
                    Word::Pseudonymize => Transform::Pseudonymize,
                    Word::Coarsen => {
                        let grid_km = match t.get("grid_km") {
                            None => DEFAULT_GRID_KM,
                            Some(i) => i
                                .as_float()
                                .or_else(|| i.as_integer().map(|n| n as f64))
                                .ok_or_else(|| err(format!("{at}: `grid_km` must be a number")))?,
                        };
                        if !(grid_km.is_finite() && grid_km >= MIN_GRID_KM) {
                            return Err(err(format!(
                                "{at}: `grid_km` must be at least {MIN_GRID_KM} km"
                            )));
                        }
                        let unit = get_str(t, "unit", &at)?.ok_or_else(|| {
                            err(format!(
                                "{at}: coarsen needs `unit` (metres, \"m\", or degrees, \"degrees\")"
                            ))
                        })?;
                        let u = unit.trim().to_lowercase();
                        let units = if UNITS_METRES.contains(&u.as_str()) {
                            Units::Metres
                        } else if UNITS_DEGREES.contains(&u.as_str()) {
                            Units::Degrees
                        } else {
                            return Err(err(format!(
                                "{at}: coarsen can't use the unit `{unit}` (metres, \"m\", or \
                                 degrees, \"degrees\")"
                            )));
                        };
                        Transform::Coarsen { grid_km, units }
                    }
                    Word::Aggregate => {
                        let min_cell = match t.get("min_cell") {
                            None => DEFAULT_MIN_CELL,
                            Some(i) => i
                                .as_integer()
                                .and_then(|n| u64::try_from(n).ok())
                                .ok_or_else(|| {
                                    err(format!("{at}: `min_cell` must be a whole number"))
                                })?,
                        };
                        if min_cell < u64::from(MIN_MIN_CELL) {
                            return Err(err(format!(
                                "{at}: `min_cell` must be at least {MIN_MIN_CELL}"
                            )));
                        }
                        Transform::Aggregate { min_cell }
                    }
                };
                columns.push(ColumnSpec {
                    name,
                    sensitivity,
                    transform,
                });
            }
        }
        Some(_) => return Err(err("`column` must be an array of tables ([[column]])")),
    }
    Ok(DictionarySpec {
        class,
        withdrawn,
        columns,
        document,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_new_keys_and_defaults() {
        let d = parse_dictionary(
            "[sensitivity]\nclass = \"site-location\"\n\
             [[column]]\nname = \"x\"\nunit = \"m\"\ntransform = \"coarsen\"\n\
             [[column]]\nname = \"lat\"\nunit = \"degrees\"\ntransform = \"coarsen\"\ngrid_km = 5\n\
             [[column]]\nname = \"n\"\ntransform = \"aggregate\"\n\
             [[column]]\nname = \"who\"\ntransform = \"pseudonymize\"\n\
             [[column]]\nname = \"kind\"\nsensitivity = \"public\"\n",
        )
        .unwrap();
        assert_eq!(d.class, Class::SiteLocation);
        assert_eq!(
            d.column("x").unwrap().transform,
            Transform::Coarsen {
                grid_km: 10.0,
                units: Units::Metres
            }
        );
        assert_eq!(
            d.column("lat").unwrap().transform,
            Transform::Coarsen {
                grid_km: 5.0,
                units: Units::Degrees
            }
        );
        assert_eq!(
            d.column("n").unwrap().transform,
            Transform::Aggregate { min_cell: 5 }
        );
        assert!(d.needs_key());
        assert_eq!(d.column("kind").unwrap().sensitivity, Some(Class::Public));
        assert_eq!(parse_dictionary("").unwrap().class, Class::Unreviewed);
        // A legacy yes or unsure with no class is restricted; a class wins over it.
        for a in ["yes", "unsure", " Yes "] {
            let d = parse_dictionary(&format!("[sensitivity]\nanswer = \"{a}\"\n")).unwrap();
            assert_eq!(d.class, Class::Restricted, "{a}");
        }
        let d = parse_dictionary("[sensitivity]\nanswer = \"yes\"\nclass = \"personal\"\n");
        assert_eq!(d.unwrap().class, Class::Personal);
        let d = parse_dictionary("[sensitivity]\nanswer = \"no\"\n").unwrap();
        assert_eq!(d.class, Class::Unreviewed);
    }

    #[test]
    fn rejects_what_it_does_not_know() {
        for bad in [
            "[sensitivity]\nclass = \"secret\"\n",
            "[[column]]\nname = \"x\"\ntransform = \"blur\"\n",
            "[[column]]\nname = \"x\"\ntransform = \"coarsen\"\n",
            "[[column]]\nname = \"x\"\ntransform = \"coarsen\"\nunit = \"feet\"\n",
            "[[column]]\nname = \"x\"\ntransform = \"coarsen\"\nunit = \"m\"\ngrid_km = 0.1\n",
            "[[column]]\nname = \"x\"\ntransform = \"coarsen\"\nunit = \"m\"\ngrid_km = nan\n",
            "[[column]]\nname = \"x\"\ntransform = \"aggregate\"\nmin_cell = 1\n",
            "[[column]]\nname = \"x\"\n[[column]]\nname = \"x\"\n",
            "[[column]]\nname = \"x\"\nsensitivity = \"open\"\n",
            // Mistyped keys and unreadable TOML fail closed.
            "[sensitivity]\nclass = 1\n",
            "[sensitivity]\nwithdrawn = \"true\"\n",
            "[sensitivity]\nindigenous = \"yes\"\n",
            "[sensitivity]\nanswer = true\n",
            "[[column]]\nname = \"x\"\ntransform = 3\n",
            "[[column]]\nname = \"x\"\nsensitivity = true\n",
            "[[column]]\nname = 7\n",
            "sensitivity = \"public\"\n",
            "column = 3\n",
            "[sensitivity\n",
        ] {
            assert!(parse_dictionary(bad).is_err(), "{bad}");
        }
    }
}
