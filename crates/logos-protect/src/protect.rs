//! The pipeline: a table and its dictionary in, a derived table and its provenance out; and
//! the file form, which writes `<name>.derived.csv` and `<name>.derived.dictionary.toml` and
//! never touches the raw file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table as TomlTable, value};

use crate::coarsen::{Units, cell_size, coarsen};
use crate::constants::Class;
use crate::constants::*;
use crate::error::ProtectError;
use crate::pseudonym::PseudonymKey;
use crate::spec::{DictionarySpec, Transform};
use crate::table::{self, Table};

/// One output column: its name, where it came from, and its class in the derived file.
#[derive(Debug, Clone, PartialEq)]
pub struct DerivedColumn {
    pub name: String,
    /// The source column's name (`None` for the added `count`).
    pub source: Option<String>,
    pub transform: Transform,
    pub class: Class,
}

/// A derived table and what was done to make it.
#[derive(Debug, Clone, PartialEq)]
pub struct Derived {
    pub table: Table,
    pub columns: Vec<DerivedColumn>,
    /// The derived file's class: the strictest class left among its columns, and never below
    /// the source's class when that is `unreviewed` (nobody has said the source is public)
    /// or `community-controlled` (the authority holds the data in any form).
    pub class: Class,
    /// Every transform applied, in column order (columns with `none` left out).
    pub transforms: Vec<(String, Transform)>,
    /// `aggregate`: groups removed for having fewer than `min_cell` rows, and their rows.
    pub suppressed_cells: u64,
    pub suppressed_rows: u64,
}

fn cell_error(row: usize, column: &str, problem: &'static str) -> ProtectError {
    ProtectError::Cell {
        row,
        column: column.to_string(),
        problem,
    }
}

fn parse_number(raw: &str) -> Option<f64> {
    raw.trim().parse::<f64>().ok()
}

/// Applies the dictionary's transforms to `table`. `key` is needed only when a column is
/// pseudonymized. Refuses withdrawn data, restricted data (the file's class or ANY column's
/// class `restricted`, whatever its transform: restricted data are never copied by a tool,
/// not even with that column dropped), a transformed column the file doesn't have, and two
/// columns of one name.
pub fn protect(
    table: &Table,
    spec: &DictionarySpec,
    key: Option<&PseudonymKey>,
) -> Result<Derived, ProtectError> {
    if spec.withdrawn {
        return Err(ProtectError::Refused(
            "the dataset is withdrawn by its authority".into(),
        ));
    }
    if spec.class == Class::Restricted {
        return Err(ProtectError::Refused(
            "the dataset is restricted (or has an upload answer of yes or unsure and no class): \
             no derived file is made from it; a person must set `[sensitivity] class` first"
                .into(),
        ));
    }
    if let Some(c) = spec
        .columns
        .iter()
        .find(|c| c.sensitivity == Some(Class::Restricted))
    {
        return Err(ProtectError::Refused(format!(
            "column `{}` is restricted: no derived file is made from a dataset with a \
             restricted column",
            c.name
        )));
    }
    for (i, name) in table.header.iter().enumerate() {
        if table.header[..i].contains(name) {
            return Err(ProtectError::Table {
                line: 1,
                problem: "two columns of the header have the same name",
            });
        }
    }
    for c in &spec.columns {
        if c.transform != Transform::None && !table.header.contains(&c.name) {
            return Err(ProtectError::Dictionary(format!(
                "column `{}` has transform `{}` but the data file has no such column",
                c.name,
                c.transform.name()
            )));
        }
    }
    if spec.needs_key() && key.is_none() {
        return Err(ProtectError::Key(
            "a column is pseudonymized but no key was given".into(),
        ));
    }

    // The plan: for each source column, its transform and its class in the derived file.
    struct Planned {
        index: usize,
        name: String,
        transform: Transform,
        class: Class,
        cell: f64,
    }
    let mut plan: Vec<Planned> = Vec::new();
    for (index, name) in table.header.iter().enumerate() {
        let column = spec.column(name);
        let transform = column.map(|c| c.transform).unwrap_or(Transform::None);
        // A column's own `sensitivity` when the dictionary gives one (the author's judgement
        // of that column), else the file's class; a column the dictionary doesn't name takes
        // the file's class.
        let own = column.and_then(|c| c.sensitivity).unwrap_or(spec.class);
        if transform == Transform::Drop {
            continue;
        }
        let class = match transform {
            Transform::None => own,
            _ => Class::Public,
        };
        let cell = match transform {
            Transform::Coarsen { grid_km, units } => cell_size(grid_km, units),
            _ => 0.0,
        };
        plan.push(Planned {
            index,
            name: name.clone(),
            transform,
            class,
            cell,
        });
    }
    let min_cell = plan
        .iter()
        .filter_map(|p| match p.transform {
            Transform::Aggregate { min_cell } => Some(min_cell),
            _ => None,
        })
        .max();

    // Row by row: coarsen and pseudonymize; aggregate columns are checked to be numbers.
    let mut rows: Vec<Vec<String>> = Vec::with_capacity(table.rows.len());
    for (r, source) in table.rows.iter().enumerate() {
        let row_no = r + 1;
        let mut out = Vec::with_capacity(plan.len());
        for p in &plan {
            let raw = &source[p.index];
            out.push(match p.transform {
                Transform::None | Transform::Aggregate { .. } => raw.clone(),
                Transform::Drop => unreachable!("dropped columns are not planned"),
                Transform::Pseudonymize => key.expect("checked above").pseudonym(raw),
                Transform::Coarsen { .. } => {
                    if raw.trim().is_empty() {
                        String::new()
                    } else {
                        let v = parse_number(raw)
                            .ok_or_else(|| cell_error(row_no, &p.name, "not a number"))?;
                        let c = coarsen(v, p.cell)
                            .map_err(|e| cell_error(row_no, &p.name, e.problem()))?;
                        format!("{c}")
                    }
                }
            });
        }
        rows.push(out);
    }

    let mut columns: Vec<DerivedColumn> = plan
        .iter()
        .map(|p| DerivedColumn {
            name: p.name.clone(),
            source: Some(p.name.clone()),
            transform: p.transform,
            class: p.class,
        })
        .collect();
    let mut header: Vec<String> = plan.iter().map(|p| p.name.clone()).collect();
    let (mut suppressed_cells, mut suppressed_rows) = (0u64, 0u64);

    if let Some(min_cell) = min_cell {
        if header.iter().any(|h| h == COUNT_COLUMN) {
            return Err(ProtectError::Dictionary(format!(
                "aggregate adds a column `{COUNT_COLUMN}` but the file already has one"
            )));
        }
        let keys: Vec<usize> = (0..plan.len())
            .filter(|&i| !matches!(plan[i].transform, Transform::Aggregate { .. }))
            .collect();
        let sums: Vec<usize> = (0..plan.len())
            .filter(|&i| matches!(plan[i].transform, Transform::Aggregate { .. }))
            .collect();
        // Groups in key order (byte order of the key cells): the same on every platform.
        let mut groups: BTreeMap<Vec<String>, (u64, Vec<f64>)> = BTreeMap::new();
        for (r, row) in rows.iter().enumerate() {
            let row_no = r + 1;
            let key: Vec<String> = keys.iter().map(|&i| row[i].clone()).collect();
            let entry = groups
                .entry(key)
                .or_insert_with(|| (0, vec![0.0; sums.len()]));
            entry.0 += 1;
            for (s, &i) in sums.iter().enumerate() {
                let raw = &row[i];
                if raw.trim().is_empty() {
                    continue;
                }
                let v = parse_number(raw)
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| cell_error(row_no, &plan[i].name, "not a finite number"))?;
                entry.1[s] += v;
                if !entry.1[s].is_finite() {
                    return Err(cell_error(row_no, &plan[i].name, "the sum is too large"));
                }
            }
        }
        let mut out_rows = Vec::new();
        for (key, (n, totals)) in groups {
            if n < min_cell {
                suppressed_cells += 1;
                suppressed_rows += n;
                continue;
            }
            let mut row = key;
            row.extend(totals.iter().map(|t| format!("{}", t + 0.0)));
            row.push(n.to_string());
            out_rows.push(row);
        }
        rows = out_rows;
        let ordered: Vec<usize> = keys.iter().chain(sums.iter()).copied().collect();
        columns = ordered.iter().map(|&i| columns[i].clone()).collect();
        header = ordered.iter().map(|&i| header[i].clone()).collect();
        header.push(COUNT_COLUMN.to_string());
        columns.push(DerivedColumn {
            name: COUNT_COLUMN.to_string(),
            source: None,
            transform: Transform::None,
            class: Class::Public,
        });
    }

    let floor = match spec.class {
        Class::Unreviewed | Class::CommunityControlled => spec.class,
        _ => Class::Public,
    };
    let class = columns
        .iter()
        .map(|c| c.class)
        .fold(floor, Class::strictest);
    let transforms = spec
        .columns
        .iter()
        .filter(|c| c.transform != Transform::None && table.header.contains(&c.name))
        .map(|c| (c.name.clone(), c.transform))
        .collect();
    Ok(Derived {
        table: Table { header, rows },
        columns,
        class,
        transforms,
        suppressed_cells,
        suppressed_rows,
    })
}

/// Clones a value without the source's comments and whitespace.
fn bare(v: &toml_edit::Value) -> Item {
    let mut v = v.clone();
    v.decor_mut().clear();
    Item::Value(v)
}

/// Copies the key/value pairs of a table (not its subtables, nor its comments).
fn bare_table(t: &dyn toml_edit::TableLike) -> TomlTable {
    let mut out = TomlTable::new();
    for (k, item) in t.iter() {
        if let Some(v) = item.as_value() {
            out.insert(k, bare(v));
        }
    }
    out
}

/// Where the derived file came from, for its dictionary.
#[derive(Debug, Clone)]
pub struct Origin<'a> {
    /// The source file's name (no folder: a path can name the person who made it).
    pub file_name: &'a str,
    pub sha256: &'a str,
    /// The date the derived file was made (`YYYY-MM-DD`), given by the caller: the library
    /// reads no clock.
    pub date: &'a str,
    /// `csv` or `tsv`.
    pub format: &'a str,
}

/// The derived dictionary: descriptive keys carried over from the source (without
/// comments), the derived class, `derived_from`, the transforms, the suppression counts and
/// the date, and one `[[column]]` per output column. No cell value is ever written here.
pub fn derived_dictionary(spec: &DictionarySpec, derived: &Derived, origin: &Origin) -> String {
    let src = &spec.document;
    let mut doc = DocumentMut::new();
    for key in [
        "description",
        "source",
        "url",
        "retrieved",
        "license",
        "license_url",
    ] {
        if let Some(v) = src.get(key).and_then(Item::as_value) {
            doc.insert(key, bare(v));
        }
    }
    doc.insert("format", value(origin.format));
    doc.insert("derived_on", value(origin.date));
    doc.insert("suppressed_cells", value(derived.suppressed_cells as i64));
    doc.insert("suppressed_rows", value(derived.suppressed_rows as i64));
    let mut from = TomlTable::new();
    from.insert("file", value(origin.file_name));
    from.insert("sha256", value(origin.sha256));
    doc.insert("derived_from", Item::Table(from));
    for key in ["license", "rights"] {
        if let Some(t) = src.get(key).and_then(Item::as_table_like) {
            doc.insert(key, Item::Table(bare_table(t)));
        }
    }
    let mut sens = TomlTable::new();
    sens.insert("class", value(derived.class.as_str()));
    if let Some(t) = src.get("sensitivity").and_then(Item::as_table_like) {
        for key in [
            "indigenous",
            "authority",
            "contact",
            "permission",
            "permission_note",
            "care_statement",
            "cluster",
        ] {
            if let Some(v) = t.get(key).and_then(Item::as_value) {
                sens.insert(key, bare(v));
            }
        }
    }
    sens.insert("withdrawn", value(false));
    doc.insert("sensitivity", Item::Table(sens));

    let mut transforms = ArrayOfTables::new();
    for (column, t) in &derived.transforms {
        let mut e = TomlTable::new();
        e.insert("column", value(column.as_str()));
        e.insert("transform", value(t.name()));
        match *t {
            Transform::Coarsen { grid_km, units } => {
                e.insert("grid_km", value(grid_km));
                e.insert(
                    "unit",
                    value(match units {
                        Units::Metres => "m",
                        Units::Degrees => "degrees",
                    }),
                );
                e.insert("cell", value(cell_size(grid_km, units)));
                if units == Units::Degrees {
                    e.insert("sphere_radius_m", value(EARTH_RADIUS_M));
                }
                e.insert("origin", value(Array::from_iter([0.0, 0.0])));
            }
            Transform::Pseudonymize => {
                e.insert("method", value("HMAC-SHA256"));
                e.insert("prefix", value(PSEUDONYM_PREFIX));
                e.insert("hex_digits", value(PSEUDONYM_HEX_DIGITS as i64));
            }
            Transform::Aggregate { min_cell } => {
                e.insert("min_cell", value(min_cell as i64));
                e.insert("method", value("sum"));
            }
            Transform::Drop | Transform::None => {}
        }
        transforms.push(e);
    }
    doc.insert("transforms", Item::ArrayOfTables(transforms));

    let source_columns = src.get("column").and_then(Item::as_array_of_tables);
    let mut cols = ArrayOfTables::new();
    for c in &derived.columns {
        let mut e = TomlTable::new();
        e.insert("name", value(c.name.as_str()));
        let from = c.source.as_ref().and_then(|s| {
            source_columns.and_then(|a| {
                a.iter()
                    .find(|t| t.get("name").and_then(Item::as_str) == Some(s.as_str()))
            })
        });
        match c.transform {
            Transform::Pseudonymize => {
                e.insert("type", value("string"));
            }
            Transform::Coarsen { .. } => {
                e.insert("type", value("number"));
            }
            _ => {
                if let Some(v) = from.and_then(|t| t.get("type")).and_then(Item::as_value) {
                    e.insert("type", bare(v));
                }
            }
        }
        if c.source.is_none() {
            e.insert("type", value("integer"));
            e.insert("description", value("source rows in this group"));
        }
        for key in ["unit", "description"] {
            if let Some(v) = from.and_then(|t| t.get(key)).and_then(Item::as_value) {
                e.insert(key, bare(v));
            }
        }
        e.insert("sensitivity", value(c.class.as_str()));
        cols.push(e);
    }
    doc.insert("column", Item::ArrayOfTables(cols));
    doc.to_string()
}

/// Lowercase hex SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What `protect_file` wrote.
#[derive(Debug)]
pub struct Written {
    pub data: PathBuf,
    pub dictionary: PathBuf,
    pub derived: Derived,
}

/// The derived file's paths in `out_dir` for a source called `<name>.<ext>`.
pub fn derived_paths(source: &Path, out_dir: &Path) -> Result<(PathBuf, PathBuf), ProtectError> {
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| ProtectError::Io("the data file has no name".into()))?;
    let ext = source
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("csv")
        .to_ascii_lowercase();
    let ext = if ext == "tsv" { "tsv" } else { "csv" };
    Ok((
        out_dir.join(format!("{stem}{DERIVED_SUFFIX}.{ext}")),
        out_dir.join(format!("{stem}{DERIVED_SUFFIX}{DICTIONARY_SUFFIX}")),
    ))
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn write_atomic(path: &Path, text: &str) -> Result<(), ProtectError> {
    let tmp = path.with_extension("protect-tmp");
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            ProtectError::Io(format!("can't write {}: {e}", path.display()))
        })
}

/// Reads `source` and `dictionary`, applies the transforms and writes the derived file and
/// its dictionary into `out_dir`. The pseudonym key is read (or made) at `key_path` only
/// when a column needs it. The raw file and its dictionary are only read.
pub fn protect_file(
    source: &Path,
    dictionary: &Path,
    out_dir: &Path,
    key_path: Option<&Path>,
    date: &str,
) -> Result<Written, ProtectError> {
    let bytes = std::fs::read(source)
        .map_err(|e| ProtectError::Io(format!("can't read {}: {e}", source.display())))?;
    let text = std::str::from_utf8(&bytes).map_err(|_| ProtectError::Table {
        line: 1,
        problem: "the data file is not UTF-8 text",
    })?;
    let dict_text = std::fs::read_to_string(dictionary)
        .map_err(|e| ProtectError::Io(format!("can't read {}: {e}", dictionary.display())))?;
    let spec = crate::spec::parse_dictionary(&dict_text)?;
    let (data_out, dict_out) = derived_paths(source, out_dir)?;
    for out in [&data_out, &dict_out] {
        if same_file(out, source) || same_file(out, dictionary) {
            return Err(ProtectError::Refused(format!(
                "{} is the source itself; the raw file is never overwritten",
                out.display()
            )));
        }
    }
    let format = if data_out.extension().and_then(|e| e.to_str()) == Some("tsv") {
        "tsv"
    } else {
        "csv"
    };
    let delimiter = if format == "tsv" { '\t' } else { ',' };
    let table = table::parse(text, delimiter)?;
    let key = if spec.needs_key() {
        let path = key_path.ok_or_else(|| {
            ProtectError::Key(
                "a column is pseudonymized but there is no project for the key".into(),
            )
        })?;
        Some(PseudonymKey::load_or_create(path)?)
    } else {
        None
    };
    let derived = protect(&table, &spec, key.as_ref())?;
    let file_name = source
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let origin = Origin {
        file_name,
        sha256: &sha256_hex(&bytes),
        date,
        format,
    };
    let dict_text = derived_dictionary(&spec, &derived, &origin);
    std::fs::create_dir_all(out_dir)
        .map_err(|e| ProtectError::Io(format!("can't make {}: {e}", out_dir.display())))?;
    write_atomic(&data_out, &table::write(&derived.table, delimiter))?;
    write_atomic(&dict_out, &dict_text)?;
    Ok(Written {
        data: data_out,
        dictionary: dict_out,
        derived,
    })
}
