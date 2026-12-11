//! A small CSV/TSV reader and writer (RFC 4180 quoting). Errors name lines, never cells.

use crate::error::ProtectError;

/// A table: a header and rows of the same width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// Parses `text` with `delimiter` (`,` or `\t`). A UTF-8 byte-order mark is skipped, `\r\n`
/// and `\n` end records, quoted fields may hold delimiters, quotes (`""`) and newlines.
/// Blank lines are skipped; every row must have the header's width.
pub fn parse(text: &str, delimiter: char) -> Result<Table, ProtectError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut records: Vec<(usize, Vec<String>)> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut line = 1usize;
    let mut record_line = 1usize;
    let mut in_quotes = false;
    let mut field_started_quoted = false;
    let mut chars = text.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        if in_quotes {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => in_quotes = false,
                '\n' => {
                    line += 1;
                    field.push(c);
                }
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() && !field_started_quoted => {
                in_quotes = true;
                field_started_quoted = true;
                any = true;
            }
            '"' => {
                return Err(ProtectError::Table {
                    line,
                    problem: "a quote inside an unquoted field",
                });
            }
            c if c == delimiter => {
                record.push(std::mem::take(&mut field));
                field_started_quoted = false;
                any = true;
            }
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                if any || !field.is_empty() {
                    record.push(std::mem::take(&mut field));
                    records.push((record_line, std::mem::take(&mut record)));
                }
                field_started_quoted = false;
                any = false;
                line += 1;
                record_line = line;
            }
            _ => {
                if field_started_quoted {
                    return Err(ProtectError::Table {
                        line,
                        problem: "text after a closing quote",
                    });
                }
                field.push(c);
                any = true;
            }
        }
    }
    if in_quotes {
        return Err(ProtectError::Table {
            line: record_line,
            problem: "a quoted field is never closed",
        });
    }
    if any || !field.is_empty() {
        record.push(field);
        records.push((record_line, record));
    }
    let mut iter = records.into_iter();
    let Some((_, header)) = iter.next() else {
        return Err(ProtectError::Table {
            line: 1,
            problem: "the file has no header",
        });
    };
    let mut rows = Vec::new();
    for (l, r) in iter {
        if r.len() != header.len() {
            return Err(ProtectError::Table {
                line: l,
                problem: "the row has a different number of fields than the header",
            });
        }
        rows.push(r);
    }
    Ok(Table { header, rows })
}

/// Writes the table with `delimiter`, `\n` line ends, quoting a field only when it holds the
/// delimiter, a quote, a line end, or space at either end.
pub fn write(table: &Table, delimiter: char) -> String {
    let mut out = String::new();
    let mut put = |record: &[String]| {
        for (i, f) in record.iter().enumerate() {
            if i > 0 {
                out.push(delimiter);
            }
            let quote = f.contains(delimiter)
                || f.contains('"')
                || f.contains('\n')
                || f.contains('\r')
                || f.starts_with(' ')
                || f.ends_with(' ');
            if quote {
                out.push('"');
                out.push_str(&f.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(f);
            }
        }
        out.push('\n');
    };
    put(&table.header);
    for r in &table.rows {
        put(r);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_with_quotes() {
        let text = "\u{feff}a,b,c\r\n1,\"x, y\",\"say \"\"hi\"\"\"\n2,\"two\nlines\",\n\n";
        let t = parse(text, ',').unwrap();
        assert_eq!(t.header, ["a", "b", "c"]);
        assert_eq!(t.rows[0], ["1", "x, y", "say \"hi\""]);
        assert_eq!(t.rows[1], ["2", "two\nlines", ""]);
        assert_eq!(parse(&write(&t, ','), ',').unwrap(), t);
    }

    #[test]
    fn errors_name_lines_only() {
        let e = parse("a,b\n1,secretvalue,3\n", ',').unwrap_err();
        assert_eq!(
            e,
            ProtectError::Table {
                line: 2,
                problem: "the row has a different number of fields than the header"
            }
        );
        assert!(!e.to_string().contains("secretvalue"));
        assert!(parse("a\n\"open\n", ',').is_err());
        assert!(parse("a\nab\"c\n", ',').is_err());
    }
}
