//! Tables: CSV and TSV, Parquet, Feather and Arrow, and spreadsheets sheet by sheet. The model
//! receives the schema, a row preview and the row count; summaries give column types,
//! missing counts and simple statistics.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;

use arrow_array::{Array, RecordBatch, cast::AsArray, types::*};
use arrow_schema::{DataType, Schema, TimeUnit};
use calamine::{Data, Reader};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Content, ErrorKind, Kind, Limits, Range, ReadError, cut};

/// A table, or the rows of it that were read.
#[derive(Debug, Clone, Default)]
pub(crate) struct Table {
    pub format: String,
    pub columns: Vec<String>,
    /// Types the file declares (Parquet, Arrow, statistical packages); inferred otherwise.
    pub types: Vec<Option<String>>,
    /// Variable labels, where the file has them.
    pub labels: Vec<Option<String>>,
    /// Value labels per column, where the file has them.
    pub value_labels: Vec<Vec<(String, String)>>,
    /// Rows from `first_row`; `None` is a missing value.
    pub rows: Vec<Vec<Option<String>>>,
    pub first_row: usize,
    /// Rows in the whole table, when known.
    pub total_rows: Option<usize>,
    pub notes: Vec<String>,
}

// ------------------------------------------------------------------------------- CSV

/// Splits delimited text into records (RFC 4180 quoting; a quote doubles inside a quoted
/// field). Never fails: an unclosed quote runs to the end.
pub(crate) fn records(text: &str, delim: char) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let mut rec = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        any = true;
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' && field.is_empty() {
            quoted = true;
        } else if c == delim {
            rec.push(std::mem::take(&mut field));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            rec.push(std::mem::take(&mut field));
            out.push(std::mem::take(&mut rec));
            any = false;
        } else {
            field.push(c);
        }
    }
    if any {
        rec.push(field);
        out.push(rec);
    }
    out.retain(|r| !(r.len() == 1 && r[0].is_empty()));
    out
}

fn delimiter(name: &str, text: &str) -> char {
    match crate::extension(name).as_str() {
        "tsv" | "tab" => '\t',
        _ => {
            let first = text.lines().next().unwrap_or("");
            let count = |c: char| first.matches(c).count();
            if count(';') > count(',') && count(';') > count('\t') {
                ';'
            } else if count('\t') > count(',') {
                '\t'
            } else {
                ','
            }
        }
    }
}

fn load_delimited(
    name: &str,
    bytes: &[u8],
    first_row: usize,
    n: usize,
) -> Result<Table, ReadError> {
    let (text, enc) = crate::text::decode(bytes);
    let delim = delimiter(name, &text);
    let mut recs = records(&text, delim).into_iter();
    let header = recs.next().unwrap_or_default();
    let width = header.len();
    let mut rows = Vec::new();
    let mut total = 0usize;
    let mut ragged = 0usize;
    for r in recs {
        if r.len() != width {
            ragged += 1;
        }
        if total >= first_row && rows.len() < n {
            let mut row: Vec<Option<String>> = r.into_iter().map(Some).collect();
            row.resize(width.max(row.len()), None);
            rows.push(row);
        }
        total += 1;
    }
    let mut notes = vec![format!("decoded as {}", enc.label())];
    if ragged > 0 {
        notes.push(format!(
            "{ragged} row{} have a different number of fields than the header",
            if ragged == 1 { "" } else { "s" }
        ));
    }
    let fmt = match delim {
        '\t' => "TSV",
        ';' => "CSV (semicolon-separated)",
        _ => "CSV",
    };
    Ok(Table {
        format: fmt.into(),
        types: vec![None; width],
        labels: vec![None; width],
        value_labels: vec![Vec::new(); width],
        columns: header,
        rows,
        first_row,
        total_rows: Some(total),
        notes,
    })
}

// ------------------------------------------------------------------------------- Arrow

/// Days since 1970-01-01 as a calendar date (proleptic Gregorian).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn date_text(days: i64) -> String {
    let (y, m, d) = civil(days);
    format!("{y:04}-{m:02}-{d:02}")
}

fn timestamp_text(v: i64, unit: &TimeUnit) -> String {
    let per = match unit {
        TimeUnit::Second => 1,
        TimeUnit::Millisecond => 1_000,
        TimeUnit::Microsecond => 1_000_000,
        TimeUnit::Nanosecond => 1_000_000_000,
    };
    let secs = v.div_euclid(per);
    let (days, s) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    format!(
        "{} {:02}:{:02}:{:02}",
        date_text(days),
        s / 3600,
        (s / 60) % 60,
        s % 60
    )
}

/// One value of an Arrow array as text; `None` for null.
fn arrow_cell(a: &dyn Array, i: usize) -> Option<String> {
    if a.is_null(i) {
        return None;
    }
    Some(match a.data_type() {
        DataType::Boolean => a.as_boolean().value(i).to_string(),
        DataType::Int8 => a.as_primitive::<Int8Type>().value(i).to_string(),
        DataType::Int16 => a.as_primitive::<Int16Type>().value(i).to_string(),
        DataType::Int32 => a.as_primitive::<Int32Type>().value(i).to_string(),
        DataType::Int64 => a.as_primitive::<Int64Type>().value(i).to_string(),
        DataType::UInt8 => a.as_primitive::<UInt8Type>().value(i).to_string(),
        DataType::UInt16 => a.as_primitive::<UInt16Type>().value(i).to_string(),
        DataType::UInt32 => a.as_primitive::<UInt32Type>().value(i).to_string(),
        DataType::UInt64 => a.as_primitive::<UInt64Type>().value(i).to_string(),
        DataType::Float16 => a.as_primitive::<Float16Type>().value(i).to_string(),
        DataType::Float32 => a.as_primitive::<Float32Type>().value(i).to_string(),
        DataType::Float64 => a.as_primitive::<Float64Type>().value(i).to_string(),
        DataType::Utf8 => a.as_string::<i32>().value(i).to_owned(),
        DataType::LargeUtf8 => a.as_string::<i64>().value(i).to_owned(),
        DataType::Utf8View => a.as_string_view().value(i).to_owned(),
        DataType::Date32 => date_text(i64::from(a.as_primitive::<Date32Type>().value(i))),
        DataType::Date64 => date_text(
            a.as_primitive::<Date64Type>()
                .value(i)
                .div_euclid(86_400_000),
        ),
        DataType::Timestamp(unit, _) => {
            let v = match unit {
                TimeUnit::Second => a.as_primitive::<TimestampSecondType>().value(i),
                TimeUnit::Millisecond => a.as_primitive::<TimestampMillisecondType>().value(i),
                TimeUnit::Microsecond => a.as_primitive::<TimestampMicrosecondType>().value(i),
                TimeUnit::Nanosecond => a.as_primitive::<TimestampNanosecondType>().value(i),
            };
            timestamp_text(v, unit)
        }
        DataType::Decimal128(_, scale) => {
            let v = a.as_primitive::<Decimal128Type>().value(i);
            if *scale > 0 {
                let p = 10i128.pow(u32::from(*scale as u8));
                let sign = if v < 0 { "-" } else { "" };
                format!(
                    "{sign}{}.{:0w$}",
                    (v / p).abs(),
                    (v % p).abs(),
                    w = *scale as usize
                )
            } else {
                v.to_string()
            }
        }
        DataType::Dictionary(_, _) => {
            let d = a.as_any_dictionary();
            let k = d.normalized_keys()[i];
            return arrow_cell(d.values().as_ref(), k);
        }
        other => format!("({other})"),
    })
}

fn arrow_type(t: &DataType) -> String {
    match t {
        DataType::Boolean => "boolean".into(),
        DataType::Int8
        | DataType::Int16
        | DataType::Int32
        | DataType::Int64
        | DataType::UInt8
        | DataType::UInt16
        | DataType::UInt32
        | DataType::UInt64 => "integer".into(),
        DataType::Float16 | DataType::Float32 | DataType::Float64 | DataType::Decimal128(..) => {
            "number".into()
        }
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View => "text".into(),
        DataType::Date32 | DataType::Date64 => "date".into(),
        DataType::Timestamp(..) => "date-time".into(),
        DataType::Dictionary(_, v) => format!("categorical {}", arrow_type(v)),
        other => other.to_string(),
    }
}

fn from_arrow(
    format: &str,
    schema: &Schema,
    batches: impl Iterator<Item = Result<RecordBatch, String>>,
    first_row: usize,
    n: usize,
    total: Option<usize>,
) -> Result<Table, String> {
    let columns: Vec<String> = schema.fields().iter().map(|f| f.name().clone()).collect();
    let types = schema
        .fields()
        .iter()
        .map(|f| Some(arrow_type(f.data_type())))
        .collect();
    let mut rows = Vec::new();
    let mut seen = 0usize;
    for b in batches {
        let b = b?;
        for i in 0..b.num_rows() {
            if seen >= first_row && rows.len() < n {
                rows.push(
                    b.columns()
                        .iter()
                        .map(|c| arrow_cell(c.as_ref(), i))
                        .collect(),
                );
            }
            seen += 1;
        }
        // The total is known from the metadata; no need to read further.
        if total.is_some() && rows.len() >= n {
            break;
        }
    }
    let width = columns.len();
    Ok(Table {
        format: format.into(),
        columns,
        types,
        labels: vec![None; width],
        value_labels: vec![Vec::new(); width],
        rows,
        first_row,
        total_rows: total.or(Some(seen)),
        notes: Vec::new(),
    })
}

fn load_parquet(name: &str, bytes: &[u8], first_row: usize, n: usize) -> Result<Table, ReadError> {
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
    let bad = |e: &dyn std::fmt::Display| ReadError::malformed(name, e);
    let b = ParquetRecordBatchReaderBuilder::try_new(bytes::Bytes::copy_from_slice(bytes))
        .map_err(|e| bad(&e))?;
    let total = b.metadata().file_metadata().num_rows().max(0) as usize;
    let schema: Arc<Schema> = b.schema().clone();
    let reader = b
        .with_offset(first_row)
        .with_limit(n)
        .with_batch_size(n.clamp(1, 1024))
        .build()
        .map_err(|e| bad(&e))?;
    // Rows come from `with_offset`, so the table starts at row 0 of what the reader gives.
    let mut t = from_arrow(
        "Parquet",
        &schema,
        reader.map(|r| r.map_err(|e| e.to_string())),
        0,
        n,
        Some(total),
    )
    .map_err(|e| bad(&e))?;
    t.first_row = first_row;
    Ok(t)
}

fn load_arrow(name: &str, bytes: &[u8], first_row: usize, n: usize) -> Result<Table, ReadError> {
    let bad = |e: &dyn std::fmt::Display| ReadError::malformed(name, e);
    if bytes.starts_with(b"FEA1") {
        return Err(ReadError::new(
            ErrorKind::Unsupported,
            format!("{name} is a version 1 Feather file; save it as Feather version 2 or Parquet"),
        ));
    }
    let compressed = |e: &dyn std::fmt::Display| {
        let s = e.to_string();
        if s.contains("compression") || s.contains("lz4") || s.contains("zstd") {
            ReadError::new(
                ErrorKind::Unsupported,
                format!(
                    "{name} is compressed (LZ4 or Zstandard), which Logos doesn't read; save it uncompressed or as Parquet"
                ),
            )
        } else {
            bad(e)
        }
    };
    if bytes.starts_with(b"ARROW1") {
        let r = arrow_ipc::reader::FileReader::try_new(Cursor::new(bytes.to_vec()), None)
            .map_err(|e| bad(&e))?;
        let schema = r.schema();
        from_arrow(
            "Arrow (Feather 2)",
            &schema,
            r.map(|b| b.map_err(|e| e.to_string())),
            first_row,
            n,
            None,
        )
        .map_err(|e| compressed(&e))
    } else {
        let r = arrow_ipc::reader::StreamReader::try_new(Cursor::new(bytes.to_vec()), None)
            .map_err(|e| bad(&e))?;
        let schema = r.schema();
        from_arrow(
            "Arrow stream",
            &schema,
            r.map(|b| b.map_err(|e| e.to_string())),
            first_row,
            n,
            None,
        )
        .map_err(|e| compressed(&e))
    }
}

/// Reads rows `first_row..first_row + n` of a table file and its row count.
pub(crate) fn load(
    name: &str,
    bytes: &[u8],
    first_row: usize,
    n: usize,
    _limits: &Limits,
) -> Result<Table, ReadError> {
    match crate::extension(name).as_str() {
        "parquet" => load_parquet(name, bytes, first_row, n),
        "feather" | "arrow" | "arrows" | "ipc" => load_arrow(name, bytes, first_row, n),
        _ => load_delimited(name, bytes, first_row, n),
    }
}

// ------------------------------------------------------------------------------- sheets

fn excel_cell(d: &Data) -> Option<String> {
    Some(match d {
        Data::Empty => return None,
        Data::Int(i) => i.to_string(),
        Data::Float(f) => f.to_string(),
        Data::String(s) => s.clone(),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => dt.to_string(),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Error(e) => format!("#{e:?}"),
    })
}

fn workbook(
    name: &str,
    bytes: &[u8],
    limits: &Limits,
) -> Result<calamine::Sheets<Cursor<Vec<u8>>>, ReadError> {
    if bytes.starts_with(b"PK") {
        crate::document::check_zip(name, bytes, limits)?;
    }
    calamine::open_workbook_auto_from_rs(Cursor::new(bytes.to_vec()))
        .map_err(|e| ReadError::malformed(name, e))
}

fn sheet_table(range: &calamine::Range<Data>, first_row: usize, n: usize) -> Table {
    let mut it = range.rows();
    let header: Vec<String> = it
        .next()
        .map(|r| {
            r.iter()
                .enumerate()
                .map(|(i, c)| excel_cell(c).unwrap_or_else(|| format!("column {}", i + 1)))
                .collect()
        })
        .unwrap_or_default();
    let width = header.len();
    let rows: Vec<Vec<Option<String>>> = it
        .skip(first_row)
        .take(n)
        .map(|r| r.iter().map(excel_cell).collect())
        .collect();
    Table {
        format: "Spreadsheet".into(),
        types: vec![None; width],
        labels: vec![None; width],
        value_labels: vec![Vec::new(); width],
        columns: header,
        rows,
        first_row,
        total_rows: Some(range.height().saturating_sub(1)),
        notes: Vec::new(),
    }
}

/// One sheet (the named one, or the first) as a table.
pub(crate) fn load_sheet(
    name: &str,
    bytes: &[u8],
    sheet: Option<&str>,
    first_row: usize,
    n: usize,
    limits: &Limits,
) -> Result<Table, ReadError> {
    let mut wb = workbook(name, bytes, limits)?;
    let names = wb.sheet_names();
    let s = match sheet {
        Some(s) => s.to_owned(),
        None => names
            .first()
            .cloned()
            .ok_or_else(|| ReadError::malformed(name, "it has no sheets"))?,
    };
    if !names.contains(&s) {
        return Err(ReadError::new(
            ErrorKind::Io,
            format!(
                "{name} has no sheet \"{s}\"; its sheets are {}",
                names.join(", ")
            ),
        ));
    }
    let r = wb
        .worksheet_range(&s)
        .map_err(|e| ReadError::malformed(name, e))?;
    Ok(sheet_table(&r, first_row, n))
}

/// Most sheets shown from one workbook.
const MAX_SHEETS: usize = 20;

pub(crate) fn read_spreadsheet(
    name: &str,
    bytes: &[u8],
    range: &Range,
    limits: &Limits,
) -> Result<Content, ReadError> {
    let mut wb = workbook(name, bytes, limits)?;
    let names = wb.sheet_names();
    let wanted: Vec<String> = match &range.sheet {
        Some(s) if names.contains(s) => vec![s.clone()],
        Some(s) => {
            return Err(ReadError::new(
                ErrorKind::Io,
                format!(
                    "{name} has no sheet \"{s}\"; its sheets are {}",
                    names.join(", ")
                ),
            ));
        }
        None => names.iter().take(MAX_SHEETS).cloned().collect(),
    };
    let first = range.first_row.unwrap_or(0);
    let n = range.rows.unwrap_or(limits.rows).min(limits.rows);
    let mut out = format!(
        "Workbook {name}: {} sheet{} ({})\n",
        names.len(),
        if names.len() == 1 { "" } else { "s" },
        names.join(", ")
    );
    let mut notes = Vec::new();
    if names.len() > wanted.len() && range.sheet.is_none() {
        notes.push(format!(
            "only the first {MAX_SHEETS} of {} sheets shown",
            names.len()
        ));
    }
    for s in &wanted {
        let r = wb
            .worksheet_range(s)
            .map_err(|e| ReadError::malformed(name, e))?;
        let t = sheet_table(&r, first, n);
        out.push_str(&format!("\nSheet \"{s}\"\n"));
        out.push_str(&render(&t, &mut notes));
    }
    cut(&mut out, limits.text_bytes, &mut notes);
    Ok(Content {
        kind: Kind::Spreadsheet,
        name: name.to_owned(),
        bytes: bytes.len() as u64,
        detail: format!(
            "spreadsheet, {} sheet{}",
            names.len(),
            if names.len() == 1 { "" } else { "s" }
        ),
        text: out,
        image: None,
        pdf: None,
        notes,
    })
}

// ------------------------------------------------------------------------------- rendering

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

/// Whether a value counts as missing in a summary.
fn missing(v: &Option<String>) -> bool {
    match v {
        None => true,
        Some(s) => matches!(
            s.trim(),
            "" | "NA" | "N/A" | "NaN" | "nan" | "null" | "NULL" | "."
        ),
    }
}

/// The type of a column from its values: integer, number, boolean, text or empty.
fn infer(values: impl Iterator<Item = Option<String>>) -> &'static str {
    let mut kind = "empty";
    for v in values {
        if missing(&v) {
            continue;
        }
        let s = v.unwrap_or_default();
        let s = s.trim();
        let this = if s.parse::<i64>().is_ok() {
            "integer"
        } else if s.parse::<f64>().is_ok() {
            "number"
        } else if matches!(s.to_ascii_lowercase().as_str(), "true" | "false") {
            "boolean"
        } else {
            "text"
        };
        kind = match (kind, this) {
            ("empty", t) => t,
            (a, b) if a == b => a,
            ("integer", "number") | ("number", "integer") => "number",
            _ => "text",
        };
        if kind == "text" {
            break;
        }
    }
    kind
}

fn column_type(t: &Table, i: usize) -> String {
    t.types
        .get(i)
        .cloned()
        .flatten()
        .unwrap_or_else(|| infer(t.rows.iter().map(|r| r.get(i).cloned().flatten())).into())
}

/// The schema and rows of a table as the model receives them.
pub(crate) fn render(t: &Table, notes: &mut Vec<String>) -> String {
    let mut out = String::new();
    let total = t.total_rows;
    out.push_str(&format!(
        "{} rows, {} columns\nColumns:\n",
        total.map_or("an unknown number of".into(), |n| n.to_string()),
        t.columns.len()
    ));
    for (i, c) in t.columns.iter().enumerate() {
        out.push_str(&format!("- {c} ({})", column_type(t, i)));
        if let Some(Some(l)) = t.labels.get(i) {
            out.push_str(&format!(": {l}"));
        }
        if let Some(v) = t.value_labels.get(i).filter(|v| !v.is_empty()) {
            let shown: Vec<String> = v
                .iter()
                .take(20)
                .map(|(k, l)| format!("{k} = {l}"))
                .collect();
            out.push_str(&format!("; values {}", shown.join(", ")));
        }
        out.push('\n');
    }
    if t.rows.is_empty() {
        out.push_str("No rows in this range.\n");
    } else {
        out.push_str(&format!(
            "Rows {} to {}:\n",
            t.first_row + 1,
            t.first_row + t.rows.len()
        ));
        out.push_str(
            &t.columns
                .iter()
                .map(|c| csv_field(c))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
        for r in &t.rows {
            out.push_str(
                &r.iter()
                    .map(|v| v.as_deref().map(csv_field).unwrap_or_default())
                    .collect::<Vec<_>>()
                    .join(","),
            );
            out.push('\n');
        }
    }
    if let Some(total) = total
        && t.rows.len() < total
    {
        notes.push(format!(
            "showing {} of {} rows",
            t.rows.len(),
            fmt_count(total)
        ));
    }
    out
}

/// 120000 as "120,000".
pub(crate) fn fmt_count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub(crate) fn read(
    name: &str,
    bytes: &[u8],
    range: &Range,
    limits: &Limits,
) -> Result<Content, ReadError> {
    let first = range.first_row.unwrap_or(0);
    let n = range.rows.unwrap_or(limits.rows).min(limits.rows);
    let t = load(name, bytes, first, n, limits)?;
    Ok(table_content(name, bytes.len() as u64, t, limits))
}

pub(crate) fn table_content(name: &str, size: u64, t: Table, limits: &Limits) -> Content {
    let mut notes = t.notes.clone();
    let mut out = format!("Table {name} ({}): ", t.format);
    out.push_str(&render(&t, &mut notes));
    cut(&mut out, limits.text_bytes, &mut notes);
    Content {
        kind: Kind::Table,
        name: name.to_owned(),
        bytes: size,
        detail: format!(
            "{} table, {} rows",
            t.format,
            t.total_rows.map_or("?".into(), fmt_count)
        ),
        text: out,
        image: None,
        pdf: None,
        notes,
    }
}

// ------------------------------------------------------------------------------- summaries

/// One column's summary.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ColumnSummary {
    pub name: String,
    /// `integer`, `number`, `boolean`, `text`, `date`, ... (declared by the file, or inferred).
    #[serde(rename = "type")]
    pub kind: String,
    /// The variable label, where the file has one.
    pub label: Option<String>,
    /// Missing values among the rows read (empty, NA, NaN, null).
    pub missing: usize,
    /// Distinct values among the rows read, counted up to 10,000.
    pub distinct: usize,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub mean: Option<f64>,
    /// Standard deviation (sample).
    pub sd: Option<f64>,
    /// For text columns: the most common values with their counts, at most five.
    pub top: Vec<(String, usize)>,
}

/// A table's summary.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TableSummary {
    pub name: String,
    pub format: String,
    /// Rows the summary read.
    pub rows_read: usize,
    /// Rows in the table, when known.
    pub total_rows: Option<usize>,
    pub columns: Vec<ColumnSummary>,
    /// What the summary did not cover ("from the first 100,000 of 2,400,000 rows").
    pub notes: Vec<String>,
}

const DISTINCT_CAP: usize = 10_000;

pub(crate) fn summarize(name: &str, t: &Table) -> TableSummary {
    let columns = t
        .columns
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let values: Vec<Option<String>> =
                t.rows.iter().map(|r| r.get(i).cloned().flatten()).collect();
            let kind = column_type(t, i);
            let missing_n = values.iter().filter(|v| missing(v)).count();
            let mut counts: HashMap<&str, usize> = HashMap::new();
            for v in values.iter().flatten() {
                if counts.len() < DISTINCT_CAP || counts.contains_key(v.as_str()) {
                    *counts.entry(v.as_str()).or_default() += 1;
                }
            }
            let nums: Vec<f64> = values
                .iter()
                .filter(|v| !missing(v))
                .filter_map(|v| v.as_deref()?.trim().parse::<f64>().ok())
                .filter(|x| x.is_finite())
                .collect();
            let numeric = matches!(kind.as_str(), "integer" | "number") && !nums.is_empty();
            let (min, max, mean, sd) = if numeric {
                let n = nums.len() as f64;
                let mean = nums.iter().sum::<f64>() / n;
                let var = if nums.len() > 1 {
                    nums.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0)
                } else {
                    0.0
                };
                (
                    nums.iter().copied().reduce(f64::min),
                    nums.iter().copied().reduce(f64::max),
                    Some(mean),
                    Some(var.sqrt()),
                )
            } else {
                (None, None, None, None)
            };
            let mut top: Vec<(String, usize)> = if numeric {
                Vec::new()
            } else {
                counts.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
            };
            top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            top.truncate(5);
            ColumnSummary {
                name: c.clone(),
                kind,
                label: t.labels.get(i).cloned().flatten(),
                missing: missing_n,
                distinct: counts.len(),
                min,
                max,
                mean,
                sd,
                top,
            }
        })
        .collect();
    let mut notes = t.notes.clone();
    if let Some(total) = t.total_rows
        && t.rows.len() < total
    {
        notes.push(format!(
            "from the first {} of {} rows",
            fmt_count(t.rows.len()),
            fmt_count(total)
        ));
    }
    TableSummary {
        name: name.to_owned(),
        format: t.format.clone(),
        rows_read: t.rows.len(),
        total_rows: t.total_rows,
        columns,
        notes,
    }
}
