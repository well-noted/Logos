//! Derived data (docs/derived-data.md): recipes in `logos.toml`'s `[[derived]]`, the small
//! files Logos makes from a source file with them, the sidecar that cites the source and
//! records how and from what each file was made, and whether each file is up to date.
//!
//! ```toml
//! [[derived]]
//! output = "data/weather.station-months.csv"
//! source = "data/weather.csv"
//! date = "DATE"
//! period = "month"            # month, year or all
//! by = ["STATION_ID"]
//!
//! [[derived.column]]
//! name = "PRCP_TOTAL"
//! of = "PRCP_MM"
//! stat = "total"              # sum, mean, min, max, count or total
//! min_count = 25
//! ```

use std::path::Path;

use logos_readers::derive::{Measure, Period, Spec, Stat};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, value};

use crate::{Project, ProjectError, check_relative_path, invalid, string};

/// The computation's version. A sidecar made by another one is out of date.
pub const METHOD: i64 = 1;

/// One `[[derived]]` recipe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub struct Recipe {
    /// The derived file, a `.csv` relative to the project folder.
    pub output: String,
    /// The file it is made from, relative to the project folder.
    pub source: String,
    /// What the file is for, in a few words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The column of dates, `YYYY-MM-DD`; needed for a period other than `all`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default)]
    pub period: Period,
    /// Columns rows are also grouped by.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by: Vec<String>,
    /// The derived columns, in order.
    pub columns: Vec<Measure>,
}

impl Recipe {
    pub fn spec(&self) -> Spec {
        Spec {
            date: self.date.clone(),
            period: self.period,
            by: self.by.clone(),
            columns: self.columns.clone(),
        }
    }

    /// The sidecar's path: the output's with `.dictionary.toml` for `.csv`.
    pub fn sidecar(&self) -> String {
        sidecar_of(&self.output)
    }

    /// What is wrong with the recipe on its own.
    pub fn problem(&self) -> Option<String> {
        if let Err(e) = check_relative_path("output", &self.output) {
            return Some(e.to_string());
        }
        if let Err(e) = check_relative_path("source", &self.source) {
            return Some(e.to_string());
        }
        if !self.output.to_ascii_lowercase().ends_with(".csv") {
            return Some(format!("output {} must be a .csv file", self.output));
        }
        if self.output == self.source {
            return Some("output and source are the same file".into());
        }
        self.spec().problem()
    }

    /// The recipe as canonical JSON, which its fingerprint is taken of.
    pub fn canonical(&self) -> String {
        serde_json::to_string(self).expect("a recipe serializes")
    }
}

/// `x.csv` -> `x.dictionary.toml`.
pub fn sidecar_of(output: &str) -> String {
    let stem = if output.to_ascii_lowercase().ends_with(".csv") {
        &output[..output.len() - 4]
    } else {
        output
    };
    format!("{stem}.dictionary.toml")
}

impl Project {
    /// The `[[derived]]` recipes, each checked.
    pub fn derived(&self) -> Result<Vec<Recipe>, ProjectError> {
        let Some(item) = self.doc.get("derived") else {
            return Ok(Vec::new());
        };
        let tables = item
            .as_array_of_tables()
            .ok_or_else(|| invalid("derived", "must be an array of tables ([[derived]])"))?;
        let mut out: Vec<Recipe> = Vec::new();
        for (i, t) in tables.iter().enumerate() {
            let r = recipe_of(t, i)?;
            if out.iter().any(|o| o.output == r.output) {
                return Err(invalid(
                    &format!("derived[{i}].output"),
                    &format!("two recipes make {}", r.output),
                ));
            }
            out.push(r);
        }
        Ok(out)
    }

    /// Adds a recipe, or replaces the one with the same output.
    pub fn set_derived(&mut self, recipe: &Recipe) -> Result<(), ProjectError> {
        if let Some(p) = recipe.problem() {
            return Err(invalid("derived", &p));
        }
        let all = self
            .doc
            .entry("derived")
            .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
            .as_array_of_tables_mut()
            .ok_or_else(|| invalid("derived", "must be an array of tables ([[derived]])"))?;
        let t = table_of(recipe);
        let existing = all
            .iter()
            .position(|t| t.get("output").and_then(Item::as_str) == Some(recipe.output.as_str()));
        match existing {
            Some(i) => *all.get_mut(i).unwrap() = t,
            None => all.push(t),
        }
        Ok(())
    }

    /// Removes the recipe for `output`. Returns whether there was one.
    pub fn remove_derived(&mut self, output: &str) -> bool {
        let Some(all) = self
            .doc
            .get_mut("derived")
            .and_then(Item::as_array_of_tables_mut)
        else {
            return false;
        };
        let before = all.len();
        all.retain(|t| t.get("output").and_then(Item::as_str) != Some(output));
        before != all.len()
    }
}

fn recipe_of(t: &Table, i: usize) -> Result<Recipe, ProjectError> {
    let at = |key: &str| format!("derived[{i}].{key}");
    let need = |key: &str| -> Result<String, ProjectError> {
        string(t, key, &at(key))?.ok_or_else(|| invalid(&at(key), "missing"))
    };
    let period = match string(t, "period", &at("period"))? {
        None => Period::All,
        Some(p) => {
            Period::parse(&p).ok_or_else(|| invalid(&at("period"), "must be month, year or all"))?
        }
    };
    let by = match t.get("by") {
        None => Vec::new(),
        Some(b) => b
            .as_array()
            .and_then(|a| {
                a.iter()
                    .map(|v| v.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()
            })
            .ok_or_else(|| invalid(&at("by"), "must be a list of column names"))?,
    };
    let columns = match t.get("column") {
        None => Vec::new(),
        Some(c) => {
            let tables = c
                .as_array_of_tables()
                .ok_or_else(|| invalid(&at("column"), "must be [[derived.column]] tables"))?;
            tables
                .iter()
                .enumerate()
                .map(|(j, c)| {
                    let at = |key: &str| format!("derived[{i}].column[{j}].{key}");
                    let need = |key: &str| -> Result<String, ProjectError> {
                        string(c, key, &at(key))?.ok_or_else(|| invalid(&at(key), "missing"))
                    };
                    let stat = need("stat")?;
                    let stat = Stat::parse(&stat).ok_or_else(|| {
                        invalid(&at("stat"), "must be sum, mean, min, max, count or total")
                    })?;
                    let min_count = match c.get("min_count") {
                        None => None,
                        Some(n) => Some(
                            n.as_integer()
                                .and_then(|n| u32::try_from(n).ok())
                                .ok_or_else(|| {
                                    invalid(&at("min_count"), "must be a whole number from 0")
                                })?,
                        ),
                    };
                    Ok(Measure {
                        name: need("name")?,
                        of: need("of")?,
                        stat,
                        min_count,
                    })
                })
                .collect::<Result<Vec<_>, ProjectError>>()?
        }
    };
    let r = Recipe {
        output: need("output")?,
        source: need("source")?,
        description: string(t, "description", &at("description"))?,
        date: string(t, "date", &at("date"))?,
        period,
        by,
        columns,
    };
    if let Some(p) = r.problem() {
        return Err(invalid(&format!("derived[{i}]"), &p));
    }
    Ok(r)
}

fn table_of(r: &Recipe) -> Table {
    let mut t = Table::new();
    t["output"] = value(&r.output);
    t["source"] = value(&r.source);
    if let Some(d) = &r.description {
        t["description"] = value(d);
    }
    if let Some(d) = &r.date {
        t["date"] = value(d);
    }
    if r.period != Period::All {
        t["period"] = value(r.period.as_str());
    }
    if !r.by.is_empty() {
        t["by"] = value(Array::from_iter(r.by.iter().map(String::as_str)));
    }
    let mut cols = ArrayOfTables::new();
    for m in &r.columns {
        let mut c = Table::new();
        c["name"] = value(&m.name);
        c["of"] = value(&m.of);
        c["stat"] = value(m.stat.as_str());
        if let Some(n) = m.min_count {
            c["min_count"] = value(i64::from(n));
        }
        cols.push(c);
    }
    t.insert("column", Item::ArrayOfTables(cols));
    t
}

// ---------------------------------------------------------------------------- up to date

/// Whether a derived file is up to date with its recipe and source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Fresh,
    /// The derived file hasn't been made.
    Missing,
    /// The file is there but its sidecar doesn't say how it was made.
    Unrecorded,
    RecipeChanged,
    /// The source (its path) changed since the file was made.
    SourceChanged(String),
    /// The derived file was changed outside Logos.
    OutputChanged,
    /// The recipe can't be made: a missing source, a recipe that is wrong.
    Error(String),
}

impl Status {
    /// `fresh`, `missing`, `unrecorded`, `recipe-changed`, `source-changed`, `output-changed`
    /// or `error`.
    pub fn as_str(&self) -> &'static str {
        match self {
            Status::Fresh => "fresh",
            Status::Missing => "missing",
            Status::Unrecorded => "unrecorded",
            Status::RecipeChanged => "recipe-changed",
            Status::SourceChanged(_) => "source-changed",
            Status::OutputChanged => "output-changed",
            Status::Error(_) => "error",
        }
    }

    /// Why the file is out of date, in words.
    pub fn reason(&self) -> String {
        match self {
            Status::Fresh => "up to date".into(),
            Status::Missing => "not made yet".into(),
            Status::Unrecorded => "its sidecar doesn't record how it was made".into(),
            Status::RecipeChanged => "the recipe changed".into(),
            Status::SourceChanged(p) => format!("{p} changed"),
            Status::OutputChanged => "the derived file was changed outside Logos".into(),
            Status::Error(m) => m.clone(),
        }
    }

    pub fn is_stale(&self) -> bool {
        !matches!(self, Status::Fresh | Status::Error(_))
    }
}

/// What a sidecar records about how its file was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    pub method: i64,
    pub recipe_sha256: String,
    pub output_sha256: String,
    /// UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub made: String,
    pub rows: i64,
    /// Each source's path and SHA-256.
    pub sources: Vec<(String, String)>,
}

/// The largest file a recipe reads: its source, the derived file and the sidecar.
pub const SOURCE_BYTES: u64 = 256 << 20;

/// Reads one of a project's files for a recipe (`path` relative to `dir`), at most
/// [`SOURCE_BYTES`] of it.
pub fn read_source(dir: &Path, path: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let file =
        std::fs::File::open(dir.join(path)).map_err(|e| format!("cannot read {path}: {e}"))?;
    let over = |n: u64| {
        format!(
            "{path} is {}, over the {} limit for a derived data file",
            logos_readers::size_text(n),
            logos_readers::size_text(SOURCE_BYTES)
        )
    };
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    if size > SOURCE_BYTES {
        return Err(over(size));
    }
    let mut bytes = Vec::new();
    file.take(SOURCE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("cannot read {path}: {e}"))?;
    if bytes.len() as u64 > SOURCE_BYTES {
        return Err(over(bytes.len() as u64));
    }
    Ok(bytes)
}

/// How a recipe's source is read: [`read_source`] for the user, through the data grants for
/// anyone else.
pub type ReadSource<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>, String>;

/// What the sidecar of `recipe` records, if it can be read.
pub fn recorded(dir: &Path, recipe: &Recipe) -> Option<Recorded> {
    let text = String::from_utf8(read_source(dir, &recipe.sidecar()).ok()?).ok()?;
    let doc: DocumentMut = text.parse().ok()?;
    let d = doc.get("derived")?.as_table()?;
    let s = |k: &str| d.get(k).and_then(Item::as_str).map(str::to_owned);
    let sources = d
        .get("sources")
        .and_then(Item::as_array_of_tables)
        .map(|a| {
            a.iter()
                .filter_map(|t| {
                    Some((
                        t.get("path")?.as_str()?.to_owned(),
                        t.get("sha256")?.as_str()?.to_owned(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Recorded {
        method: d.get("method")?.as_integer()?,
        recipe_sha256: s("recipe_sha256")?,
        output_sha256: s("output_sha256")?,
        made: s("made").unwrap_or_default(),
        rows: d.get("rows").and_then(Item::as_integer).unwrap_or(0),
        sources,
    })
}

/// Whether the file `recipe` makes is up to date. Fingerprints are content hashes, so a copied
/// or touched file that didn't change is still up to date.
pub fn status(dir: &Path, recipe: &Recipe) -> Status {
    status_with(dir, recipe, &|p| read_source(dir, p))
}

/// [`status`], reading the sources with `read`.
pub fn status_with(dir: &Path, recipe: &Recipe, read: ReadSource) -> Status {
    if let Some(p) = recipe.problem() {
        return Status::Error(p);
    }
    if !dir.join(&recipe.source).is_file() {
        return Status::Error(format!("the source {} is missing", recipe.source));
    }
    let Ok(output) = read_source(dir, &recipe.output) else {
        return Status::Missing;
    };
    let Some(rec) = recorded(dir, recipe) else {
        return Status::Unrecorded;
    };
    if rec.method != METHOD || rec.recipe_sha256 != sha256_hex(recipe.canonical().as_bytes()) {
        return Status::RecipeChanged;
    }
    if rec.sources.is_empty() {
        return Status::Unrecorded;
    }
    for (path, sha) in &rec.sources {
        match read(path) {
            Ok(bytes) if sha256_hex(&bytes) == *sha => {}
            _ => return Status::SourceChanged(path.clone()),
        }
    }
    if sha256_hex(&output) != rec.output_sha256 {
        return Status::OutputChanged;
    }
    Status::Fresh
}

// ---------------------------------------------------------------------------------- making

/// A derived file just made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub output: String,
    pub sidecar: String,
    pub columns: Vec<String>,
    pub rows: usize,
    pub source_rows: usize,
    pub skipped_rows: usize,
    pub not_numbers: usize,
    pub made: String,
}

/// Makes the file of `recipe` and its sidecar, whether or not it is up to date.
pub fn make(project: &Project, recipe: &Recipe) -> Result<Made, String> {
    make_with(project, recipe, &|p| read_source(project.dir(), p))
}

/// [`make`], reading the source with `read`.
pub fn make_with(project: &Project, recipe: &Recipe, read: ReadSource) -> Result<Made, String> {
    if let Some(p) = recipe.problem() {
        return Err(p);
    }
    let dir = project.dir();
    let bytes = read(&recipe.source)?;
    let derived = logos_readers::derive::derive(&recipe.source, &bytes, &recipe.spec())
        .map_err(|e| e.message)?;
    let csv = derived.to_csv();
    let made = utc_now();
    write_through_tmp(&dir.join(&recipe.output), csv.as_bytes())?;
    let source_dict = source_dictionary(project, &recipe.source, read);
    let sidecar = sidecar_text(
        recipe,
        &derived,
        source_dict.as_ref(),
        &Fingerprints {
            source_bytes: bytes.len() as u64,
            source_sha256: sha256_hex(&bytes),
            output_sha256: sha256_hex(csv.as_bytes()),
            made: made.clone(),
        },
    );
    write_through_tmp(&dir.join(recipe.sidecar()), sidecar.as_bytes())?;
    Ok(Made {
        output: recipe.output.clone(),
        sidecar: recipe.sidecar(),
        columns: derived.columns,
        rows: derived.rows.len(),
        source_rows: derived.source_rows,
        skipped_rows: derived.skipped_rows,
        not_numbers: derived.not_numbers,
        made,
    })
}

/// One recipe after [`refresh`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refreshed {
    pub recipe: Recipe,
    /// The status before: why it was made again, or why it wasn't.
    pub before: Status,
    /// `None` when it was up to date or can't be made.
    pub made: Option<Result<Made, String>>,
}

/// Makes every derived file that is out of date.
pub fn refresh(project: &Project) -> Result<Vec<Refreshed>, ProjectError> {
    Ok(project
        .derived()?
        .into_iter()
        .map(|recipe| {
            let before = status(project.dir(), &recipe);
            let made = before.is_stale().then(|| make(project, &recipe));
            Refreshed {
                recipe,
                before,
                made,
            }
        })
        .collect())
}

/// Writes through a new file beside `path`. One already there is taken away first: written to,
/// a link by that name would change the file it leads to.
fn write_through_tmp(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".logos-tmp");
    let tmp = std::path::PathBuf::from(tmp);
    let _ = std::fs::remove_file(&tmp);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .and_then(|mut f| f.write_all(bytes))
        .and_then(|_| std::fs::rename(&tmp, path))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The time now, UTC, `YYYY-MM-DDTHH:MM:SSZ`.
fn utc_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days since 1970-01-01 as a civil date (proleptic Gregorian).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem / 60 % 60,
        rem % 60
    )
}

// ---------------------------------------------------------------------------- the sidecar

/// What the source's own dictionary says, for the citation.
#[derive(Debug, Clone, Default)]
struct SourceDictionary {
    source: Option<String>,
    url: Option<String>,
    retrieved: Option<String>,
    /// Column name, unit, description.
    columns: Vec<(String, Option<String>, Option<String>)>,
}

/// The source's dictionary: the one its `[[files]]` entry names, or `X.dictionary.toml` next
/// to `X.csv`.
fn source_dictionary(
    project: &Project,
    source: &str,
    read: ReadSource,
) -> Option<SourceDictionary> {
    let named = project
        .files()
        .ok()
        .and_then(|fs| fs.into_iter().find(|f| f.path == source))
        .and_then(|f| f.dictionary);
    let beside = {
        let stem = source.rsplit_once('.').map_or(source, |(s, _)| s);
        format!("{stem}.dictionary.toml")
    };
    // Read like the source: it is copied into the sidecar, under the output's grant.
    let text = String::from_utf8(read(&named.unwrap_or(beside)).ok()?).ok()?;
    let doc: DocumentMut = text.parse().ok()?;
    let s = |t: &Table, k: &str| t.get(k).and_then(Item::as_str).map(str::to_owned);
    let root = doc.as_table();
    let columns = root
        .get("column")
        .and_then(Item::as_array_of_tables)
        .map(|a| {
            a.iter()
                .filter_map(|c| Some((s(c, "name")?, s(c, "unit"), s(c, "description"))))
                .collect()
        })
        .unwrap_or_default();
    Some(SourceDictionary {
        source: s(root, "source"),
        url: s(root, "url"),
        retrieved: s(root, "retrieved"),
        columns,
    })
}

struct Fingerprints {
    source_bytes: u64,
    source_sha256: String,
    output_sha256: String,
    made: String,
}

fn stat_words(stat: Stat) -> &'static str {
    match stat {
        Stat::Sum => "sum",
        Stat::Mean => "mean",
        Stat::Min => "minimum",
        Stat::Max => "maximum",
        Stat::Count => "count of recorded values",
        Stat::Total => "total (sum scaled to the whole period)",
    }
}

fn sidecar_text(
    recipe: &Recipe,
    derived: &logos_readers::derive::Derived,
    dict: Option<&SourceDictionary>,
    fp: &Fingerprints,
) -> String {
    let file_name = recipe.source.rsplit('/').next().unwrap_or(&recipe.source);
    let spec = recipe.spec();
    let mut description = format!("Derived by Logos from {file_name}: {}.", spec.describe());
    if let Some(d) = &recipe.description {
        description.push(' ');
        description.push_str(d.trim_end_matches('.'));
        description.push('.');
    }
    description.push_str(
        " Made from the source by the recipe in logos.toml; edit the recipe, not this file.",
    );
    let mut source = format!("Derived by Logos from {}.", recipe.source);
    if let Some(s) = dict.and_then(|d| d.source.as_deref()) {
        source.push_str(" That file's source: ");
        source.push_str(s);
    }
    let mut doc = DocumentMut::new();
    let root = doc.as_table_mut();
    root["description"] = value(description);
    root["source"] = value(source);
    if let Some(u) = dict.and_then(|d| d.url.as_deref()) {
        root["url"] = value(u);
    }
    if let Some(r) = dict.and_then(|d| d.retrieved.as_deref()) {
        root["retrieved"] = value(r);
    }
    root["format"] = value("csv");

    let source_col = |name: &str| {
        dict.and_then(|d| d.columns.iter().find(|c| c.0 == name))
            .cloned()
    };
    let mut grouped: Vec<&str> = Vec::new();
    if spec.period != Period::All {
        grouped.push(spec.period.as_str());
    }
    grouped.extend(spec.by.iter().map(String::as_str));
    let by_text = if grouped.is_empty() {
        String::new()
    } else {
        format!(" by {}", grouped.join(" and "))
    };
    let mut columns = ArrayOfTables::new();
    let mut column = |name: &str, ty: &str, unit: Option<&str>, desc: String| {
        let mut c = Table::new();
        c["name"] = value(name);
        c["type"] = value(ty);
        if let Some(u) = unit {
            c["unit"] = value(u);
        }
        c["description"] = value(desc);
        columns.push(c);
    };
    if spec.period != Period::All {
        column("year", "integer", None, "Year.".into());
    }
    if spec.period == Period::Month {
        column("month", "integer", None, "Month, 1 to 12.".into());
    }
    for b in &spec.by {
        let desc = source_col(b)
            .and_then(|c| c.2)
            .unwrap_or_else(|| format!("{b} in the source."));
        column(b, "string", None, desc);
    }
    for m in &spec.columns {
        let unit = match m.stat {
            Stat::Count => Some("values".to_owned()),
            _ => source_col(&m.of).and_then(|c| c.1),
        };
        let mut desc = format!("{} of {}{by_text}", stat_words(m.stat), m.of);
        if let Some(n) = m.min_count {
            desc.push_str(&format!("; empty when fewer than {n} values were recorded"));
        }
        desc.push('.');
        let ty = if m.stat == Stat::Count {
            "integer"
        } else {
            "number"
        };
        column(&m.name, ty, unit.as_deref(), desc);
    }
    root.insert("column", Item::ArrayOfTables(columns));

    let mut d = Table::new();
    d["method"] = value(METHOD);
    d["recipe"] = value(recipe.canonical());
    d["recipe_sha256"] = value(sha256_hex(recipe.canonical().as_bytes()));
    d["made"] = value(fp.made.as_str());
    d["rows"] = value(derived.rows.len() as i64);
    d["output_sha256"] = value(fp.output_sha256.as_str());
    d["source_rows"] = value(derived.source_rows as i64);
    d["skipped_rows"] = value(derived.skipped_rows as i64);
    d["not_numbers"] = value(derived.not_numbers as i64);
    let mut sources = ArrayOfTables::new();
    let mut s = Table::new();
    s["path"] = value(&recipe.source);
    s["bytes"] = value(fp.source_bytes as i64);
    s["sha256"] = value(fp.source_sha256.as_str());
    sources.push(s);
    d.insert("sources", Item::ArrayOfTables(sources));
    root.insert("derived", Item::Table(d));
    format!(
        "# Made by Logos from the recipe for {} in logos.toml (docs/derived-data.md).\n{doc}",
        recipe.output
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DataDictionary;

    const SOURCE: &str = "\"DATE\",\"STATION\",\"PRCP\",\"TMAX\"\n";

    /// Daily rows for two stations over three months, some days missing, in a fixed but
    /// irregular pattern.
    fn daily() -> String {
        let mut s = SOURCE.to_owned();
        let mut k = 0u32;
        for (y, m, days) in [(1931, 1, 31), (1931, 2, 28), (1932, 2, 29)] {
            for day in 1..=days {
                for st in ["B", "A"] {
                    k += 1;
                    let p = if k.is_multiple_of(7) {
                        String::new()
                    } else {
                        format!("{}.{}", k % 13, k % 10)
                    };
                    let t = if st == "A" && day > 20 {
                        String::new()
                    } else {
                        format!("{}", (k % 30) as i32 - 5)
                    };
                    s.push_str(&format!(
                        "\"{y}-{m:02}-{day:02}\",\"{st}\",\"{p}\",\"{t}\"\n"
                    ));
                }
            }
        }
        s
    }

    fn recipe() -> Recipe {
        Recipe {
            output: "data/w.station-months.csv".into(),
            source: "data/w.csv".into(),
            description: Some("Each station's rain".into()),
            date: Some("DATE".into()),
            period: Period::Month,
            by: vec!["STATION".into()],
            columns: vec![
                Measure {
                    name: "rain".into(),
                    of: "PRCP".into(),
                    stat: Stat::Total,
                    min_count: Some(25),
                },
                Measure {
                    name: "heat".into(),
                    of: "TMAX".into(),
                    stat: Stat::Mean,
                    min_count: None,
                },
                Measure {
                    name: "days".into(),
                    of: "PRCP".into(),
                    stat: Stat::Count,
                    min_count: None,
                },
            ],
        }
    }

    fn project(name: &str) -> Project {
        let dir = std::env::temp_dir().join(format!("logos derived {name} {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        std::fs::write(dir.join("data/w.csv"), daily()).unwrap();
        std::fs::write(
            dir.join("data/w.dictionary.toml"),
            "source = \"Station records, 1931-32\"\nurl = \"https://example.org/w\"\n\
             retrieved = \"2026-10-28\"\n[[column]]\nname = \"PRCP\"\nunit = \"mm\"\n\
             [[column]]\nname = \"STATION\"\ndescription = \"Station identifier.\"\n",
        )
        .unwrap();
        let mut p = Project::new(&dir, "m.nlogox").unwrap();
        p.set_derived(&recipe()).unwrap();
        p
    }

    /// Year, month, station, rain, heat and days of rain recorded.
    type Row = (i64, u32, String, Option<f64>, Option<f64>, f64);
    /// Year, month, station, and the rain and heat values recorded.
    type Group = (i64, u32, String, Vec<f64>, Vec<f64>);

    /// The straightforward computation: each station's month, from the rows parsed again.
    fn expected(text: &str) -> Vec<Row> {
        let mut out: Vec<Group> = Vec::new();
        for line in text.lines().skip(1) {
            let f: Vec<String> = line
                .split(',')
                .map(|x| x.trim_matches('"').to_owned())
                .collect();
            let y: i64 = f[0][..4].parse().unwrap();
            let m: u32 = f[0][5..7].parse().unwrap();
            let i = match out.iter().position(|g| g.0 == y && g.1 == m && g.2 == f[1]) {
                Some(i) => i,
                None => {
                    out.push((y, m, f[1].clone(), vec![], vec![]));
                    out.len() - 1
                }
            };
            if !f[2].is_empty() {
                out[i].3.push(f[2].parse().unwrap());
            }
            if !f[3].is_empty() {
                out[i].4.push(f[3].parse().unwrap());
            }
        }
        out.into_iter()
            .map(|(y, m, st, p, t)| {
                let days = logos_readers::derive::days_in(y, m) as f64;
                let psum: f64 = p.iter().sum();
                let rain = (p.len() >= 25).then(|| psum * days / p.len() as f64);
                let heat = (!t.is_empty()).then(|| t.iter().sum::<f64>() / t.len() as f64);
                (y, m, st, rain, heat, p.len() as f64)
            })
            .collect()
    }

    fn derived_csv(source: &str) -> String {
        logos_readers::derive::derive("w.csv", source.as_bytes(), &recipe().spec())
            .unwrap()
            .to_csv()
    }

    #[test]
    fn recipes_round_trip_through_logos_toml() {
        let p = project("toml");
        let text = p.to_toml();
        assert!(text.contains("[[derived.column]]"), "{text}");
        let back = Project::parse(p.dir(), &text).unwrap();
        assert_eq!(back.derived().unwrap(), vec![recipe()]);
        let mut back = back;
        let mut r = recipe();
        r.columns.pop();
        back.set_derived(&r).unwrap();
        assert_eq!(back.derived().unwrap(), vec![r]);
        assert!(back.remove_derived("data/w.station-months.csv"));
        assert!(back.derived().unwrap().is_empty());
        let bad = format!("{text}\n[[derived]]\noutput = \"x.txt\"\nsource = \"data/w.csv\"\n");
        assert!(Project::parse(p.dir(), &bad).unwrap().derived().is_err());
        std::fs::remove_dir_all(p.dir()).unwrap();
    }

    #[test]
    fn derived_values_equal_a_straightforward_computation() {
        let p = project("values");
        let made = make(&p, &recipe()).unwrap();
        assert_eq!(
            made.columns,
            ["year", "month", "STATION", "rain", "heat", "days"]
        );
        let text = std::fs::read_to_string(p.dir().join(&made.output)).unwrap();
        let want = expected(&daily());
        let got: Vec<Vec<String>> = text
            .lines()
            .skip(1)
            .map(|l| {
                l.split(',')
                    .map(|x| x.trim_matches('"').to_owned())
                    .collect()
            })
            .collect();
        assert_eq!(got.len(), want.len());
        assert_eq!(made.rows, want.len());
        let num = |s: &str| (!s.is_empty()).then(|| s.parse::<f64>().unwrap());
        for (g, w) in got.iter().zip(&want) {
            assert_eq!(g[0].parse::<i64>().unwrap(), w.0);
            assert_eq!(g[1].parse::<u32>().unwrap(), w.1);
            assert_eq!(g[2], w.2);
            // Exactly: the same additions in the same order, and text that reads back as the
            // same double.
            assert_eq!(num(&g[3]), w.3, "rain {g:?}");
            assert_eq!(num(&g[4]), w.4, "heat {g:?}");
            assert_eq!(num(&g[5]), Some(w.5));
        }
        // Some station-months fall under 25 days and some don't.
        assert!(want.iter().any(|w| w.3.is_none()) && want.iter().any(|w| w.3.is_some()));
        std::fs::remove_dir_all(p.dir()).unwrap();
    }

    #[test]
    fn the_sidecar_cites_the_source_and_reads_as_a_dictionary() {
        let p = project("sidecar");
        let r = recipe();
        make(&p, &r).unwrap();
        let text = std::fs::read_to_string(p.dir().join(r.sidecar())).unwrap();
        assert_eq!(r.sidecar(), "data/w.station-months.dictionary.toml");
        let d = DataDictionary::parse(&text).unwrap();
        let source = d.source.unwrap();
        assert!(
            source.contains("from data/w.csv") && source.contains("Station records"),
            "{source}"
        );
        assert!(d.description.unwrap().contains("rain = total of PRCP"));
        let rain = d.columns.iter().find(|c| c.name == "rain").unwrap();
        assert_eq!(rain.unit.as_deref(), Some("mm"));
        let station = d.columns.iter().find(|c| c.name == "STATION").unwrap();
        assert_eq!(station.description.as_deref(), Some("Station identifier."));
        assert!(text.contains("url = \"https://example.org/w\""));
        assert!(text.contains("retrieved = \"2026-10-28\""));
        let rec = recorded(p.dir(), &r).unwrap();
        assert_eq!(rec.method, METHOD);
        assert_eq!(rec.sources[0].0, "data/w.csv");
        assert_eq!(rec.made.len(), 20, "{}", rec.made);
        std::fs::remove_dir_all(p.dir()).unwrap();
    }

    #[test]
    fn a_changed_source_recipe_or_output_is_noticed() {
        let p = project("stale");
        let r = recipe();
        let dir = p.dir().to_path_buf();
        assert_eq!(status(&dir, &r), Status::Missing);
        let first = refresh(&p).unwrap();
        assert_eq!(first[0].before, Status::Missing);
        assert!(matches!(first[0].made, Some(Ok(_))));
        assert_eq!(status(&dir, &r), Status::Fresh);
        // Up to date: nothing is made again.
        assert!(refresh(&p).unwrap()[0].made.is_none());

        // The same bytes written again: still up to date (content, not time).
        std::fs::write(dir.join("data/w.csv"), daily()).unwrap();
        assert_eq!(status(&dir, &r), Status::Fresh);

        // One value changed.
        let before = std::fs::read_to_string(dir.join(&r.output)).unwrap();
        let changed = daily().replacen(
            "\"1931-01-01\",\"B\",\"1.1\"",
            "\"1931-01-01\",\"B\",\"9.1\"",
            1,
        );
        assert_ne!(changed, daily());
        std::fs::write(dir.join("data/w.csv"), &changed).unwrap();
        assert_eq!(status(&dir, &r), Status::SourceChanged("data/w.csv".into()));
        let again = refresh(&p).unwrap();
        assert!(matches!(again[0].made, Some(Ok(_))));
        assert_eq!(status(&dir, &r), Status::Fresh);
        let after = std::fs::read_to_string(dir.join(&r.output)).unwrap();
        assert_ne!(before, after);
        assert_eq!(after, derived_csv(&changed));

        // The recipe changed.
        let mut r2 = r.clone();
        r2.columns[0].min_count = Some(20);
        assert_eq!(status(&dir, &r2), Status::RecipeChanged);

        // The output edited by hand.
        std::fs::write(dir.join(&r.output), "\"year\"\n1\n").unwrap();
        assert_eq!(status(&dir, &r), Status::OutputChanged);

        // No sidecar.
        std::fs::remove_file(dir.join(r.sidecar())).unwrap();
        assert_eq!(status(&dir, &r), Status::Unrecorded);

        // The source gone.
        std::fs::remove_file(dir.join("data/w.csv")).unwrap();
        assert!(matches!(status(&dir, &r), Status::Error(_)));
        assert!(refresh(&p).unwrap()[0].made.is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A project that comes with a link where the new file is written first doesn't get a file
    /// outside it changed.
    #[cfg(unix)]
    #[test]
    fn a_link_at_the_temporary_name_is_not_followed() {
        let p = project("link");
        let dir = p.dir().to_path_buf();
        let r = recipe();
        let outside = std::env::temp_dir().join(format!("logos outside {}", std::process::id()));
        std::fs::write(&outside, "mine").unwrap();
        let link = dir.join(format!("{}.logos-tmp", r.output));
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        make(&p, &r).unwrap();
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "mine");
        assert_eq!(status(&dir, &r), Status::Fresh);
        assert!(!dir.join(&r.output).is_symlink());
        std::fs::remove_file(&outside).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A source over the size limit is not read, by `make` or by `status`, and a caller's own
    /// reader is what `make_with` and `status_with` use.
    #[test]
    fn sources_are_read_within_a_limit_and_through_the_callers_reader() {
        let p = project("limit");
        let dir = p.dir().to_path_buf();
        let r = recipe();
        make(&p, &r).unwrap();
        assert_eq!(status(&dir, &r), Status::Fresh);
        // As long as the limit and one byte, without writing it: the size is enough.
        let big = std::fs::OpenOptions::new()
            .write(true)
            .open(dir.join("data/w.csv"))
            .unwrap();
        big.set_len(SOURCE_BYTES + 1).unwrap();
        drop(big);
        let e = make(&p, &r).unwrap_err();
        assert!(e.contains("over the") && e.contains("limit"), "{e}");
        assert_eq!(status(&dir, &r), Status::SourceChanged("data/w.csv".into()));
        assert!(read_source(&dir, "data/w.csv").is_err());
        // A caller's reader decides what is read.
        std::fs::write(dir.join("data/w.csv"), daily()).unwrap();
        let refuse = |p: &str| Err(format!("{p} is not granted"));
        assert_eq!(
            make_with(&p, &r, &refuse).unwrap_err(),
            "data/w.csv is not granted"
        );
        assert_eq!(
            status_with(&dir, &r, &refuse),
            Status::SourceChanged("data/w.csv".into())
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
