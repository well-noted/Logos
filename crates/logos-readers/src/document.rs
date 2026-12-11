//! Documents as text: Word (`.docx`), OpenDocument text (`.odt`) and RTF. Headings become
//! Markdown headings and tables Markdown tables. Nothing embedded is run or loaded: macros,
//! linked files, OLE objects and pictures are left out.

use std::io::{Cursor, Read};

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::{Content, ErrorKind, Kind, Limits, Range, ReadError, cut};

/// Most entries a zip-based file may have.
const MAX_ENTRIES: usize = 10_000;

/// Refuses a zip whose entries would expand past the limit (a zip bomb) or that has too many
/// entries, before any reader opens it.
pub(crate) fn check_zip(name: &str, bytes: &[u8], limits: &Limits) -> Result<(), ReadError> {
    let mut z =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| ReadError::malformed(name, e))?;
    if z.len() > MAX_ENTRIES {
        return Err(ReadError::new(
            ErrorKind::TooLarge,
            format!("{name} has {} parts, more than Logos reads", z.len()),
        ));
    }
    let mut total = 0u64;
    for i in 0..z.len() {
        let f = z
            .by_index_raw(i)
            .map_err(|e| ReadError::malformed(name, e))?;
        total = total.saturating_add(f.size());
    }
    if total > limits.expanded_bytes {
        return Err(ReadError::new(
            ErrorKind::TooLarge,
            format!(
                "{name} would expand to {}, over the {} limit",
                crate::size_text(total),
                crate::size_text(limits.expanded_bytes)
            ),
        ));
    }
    Ok(())
}

/// One part of a zip, read with a cap (the declared sizes are checked, and the read itself is
/// capped in case they lie).
fn zip_part(name: &str, bytes: &[u8], part: &str, limits: &Limits) -> Result<String, ReadError> {
    check_zip(name, bytes, limits)?;
    let mut z =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| ReadError::malformed(name, e))?;
    let f = z
        .by_name(part)
        .map_err(|_| ReadError::malformed(name, format!("it has no {part}")))?;
    let mut out = Vec::new();
    f.take(limits.expanded_bytes + 1)
        .read_to_end(&mut out)
        .map_err(|e| ReadError::malformed(name, e))?;
    if out.len() as u64 > limits.expanded_bytes {
        return Err(ReadError::new(
            ErrorKind::TooLarge,
            format!(
                "{name} expands past the {} limit",
                crate::size_text(limits.expanded_bytes)
            ),
        ));
    }
    String::from_utf8(out).map_err(|e| ReadError::malformed(name, e))
}

/// A document being built: paragraphs, headings and tables in order.
#[derive(Default)]
struct Builder {
    out: String,
    para: String,
    heading: Option<usize>,
    /// Open tables, innermost last: rows of cells.
    tables: Vec<Vec<Vec<String>>>,
}

impl Builder {
    fn text(&mut self, s: &str) {
        self.para.push_str(s);
    }

    fn end_paragraph(&mut self) {
        let p = std::mem::take(&mut self.para);
        let level = self.heading.take();
        if let Some(t) = self.tables.last_mut() {
            // Inside a table: the paragraph goes into the current cell.
            if let Some(cell) = t.last_mut().and_then(|r| r.last_mut()) {
                if !cell.is_empty() && !p.is_empty() {
                    cell.push(' ');
                }
                cell.push_str(p.trim());
            }
            return;
        }
        let p = p.trim_end();
        if p.is_empty() {
            return;
        }
        if let Some(l) = level {
            self.out.push_str(&"#".repeat(l.clamp(1, 6)));
            self.out.push(' ');
        }
        self.out.push_str(p);
        self.out.push_str("\n\n");
    }

    fn start_table(&mut self) {
        self.end_paragraph();
        self.tables.push(Vec::new());
    }

    fn start_row(&mut self) {
        if let Some(t) = self.tables.last_mut() {
            t.push(Vec::new());
        }
    }

    fn start_cell(&mut self) {
        if let Some(r) = self.tables.last_mut().and_then(|t| t.last_mut()) {
            r.push(String::new());
        }
    }

    fn end_table(&mut self) {
        self.end_paragraph();
        let Some(rows) = self.tables.pop() else {
            return;
        };
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        if width == 0 {
            return;
        }
        let line = |r: &[String]| {
            let mut cells: Vec<String> = r.iter().map(|c| c.replace('|', "\\|")).collect();
            cells.resize(width, String::new());
            format!("| {} |", cells.join(" | "))
        };
        let mut md = String::new();
        for (i, r) in rows.iter().enumerate() {
            md.push_str(&line(r));
            md.push('\n');
            if i == 0 {
                md.push_str(&format!("|{}\n", " --- |".repeat(width)));
            }
        }
        if let Some(outer) = self.tables.last_mut() {
            // A nested table goes into its cell as text.
            if let Some(cell) = outer.last_mut().and_then(|r| r.last_mut()) {
                cell.push_str(&md.replace('\n', " "));
            }
        } else {
            self.out.push_str(&md);
            self.out.push('\n');
        }
    }

    fn finish(mut self) -> String {
        self.end_paragraph();
        while !self.tables.is_empty() {
            self.end_table();
        }
        self.out
    }
}

fn attr(e: &quick_xml::events::BytesStart, key: &[u8]) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key)
        .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
}

/// A heading level from a Word paragraph style: `Heading1` to `Heading9`, `Title`.
fn word_heading(style: &str) -> Option<usize> {
    let s = style.to_ascii_lowercase().replace(' ', "");
    if s == "title" {
        return Some(1);
    }
    s.strip_prefix("heading")
        .and_then(|n| n.parse::<usize>().ok())
}

fn docx(name: &str, bytes: &[u8], limits: &Limits) -> Result<String, ReadError> {
    let xml = zip_part(name, bytes, "word/document.xml", limits)?;
    let mut r = Reader::from_str(&xml);
    let mut b = Builder::default();
    let mut in_text = false;
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                b"w:t" => in_text = true,
                b"w:tbl" => b.start_table(),
                b"w:tr" => b.start_row(),
                b"w:tc" => b.start_cell(),
                _ => {}
            },
            Ok(Event::Empty(e)) => match e.name().as_ref() {
                b"w:pStyle" => {
                    if let Some(v) = attr(&e, b"w:val") {
                        b.heading = word_heading(&v);
                    }
                }
                b"w:tab" => b.text("\t"),
                b"w:br" | b"w:cr" => b.text("\n"),
                _ => {}
            },
            Ok(Event::Text(t)) if in_text => {
                let s = t.decode().map_err(|e| ReadError::malformed(name, e))?;
                b.text(
                    &quick_xml::escape::unescape(&s).map_err(|e| ReadError::malformed(name, e))?,
                );
            }
            Ok(Event::GeneralRef(e)) if in_text => {
                let s = String::from_utf8_lossy(e.as_ref()).into_owned();
                b.text(&quick_xml::escape::unescape(&format!("&{s};")).unwrap_or_default());
            }
            Ok(Event::End(e)) => match e.name().as_ref() {
                b"w:t" => in_text = false,
                b"w:p" => b.end_paragraph(),
                b"w:tbl" => b.end_table(),
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(ReadError::malformed(name, e)),
            _ => {}
        }
    }
    Ok(b.finish())
}

fn odt(name: &str, bytes: &[u8], limits: &Limits) -> Result<String, ReadError> {
    let xml = zip_part(name, bytes, "content.xml", limits)?;
    let mut r = Reader::from_str(&xml);
    let mut b = Builder::default();
    // Text counts only inside a paragraph or heading.
    let mut depth = 0usize;
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                b"text:p" => depth += 1,
                b"text:h" => {
                    depth += 1;
                    b.heading = Some(
                        attr(&e, b"text:outline-level")
                            .and_then(|l| l.parse().ok())
                            .unwrap_or(1),
                    );
                }
                b"table:table" => b.start_table(),
                b"table:table-row" => b.start_row(),
                b"table:table-cell" => b.start_cell(),
                _ => {}
            },
            Ok(Event::Empty(e)) => match e.name().as_ref() {
                b"text:s" => {
                    let n = attr(&e, b"text:c")
                        .and_then(|c| c.parse().ok())
                        .unwrap_or(1usize);
                    b.text(&" ".repeat(n.min(100)));
                }
                b"text:tab" => b.text("\t"),
                b"text:line-break" => b.text("\n"),
                b"table:table-cell" => {
                    b.start_cell();
                }
                _ => {}
            },
            Ok(Event::Text(t)) if depth > 0 => {
                let s = t.decode().map_err(|e| ReadError::malformed(name, e))?;
                b.text(
                    &quick_xml::escape::unescape(&s).map_err(|e| ReadError::malformed(name, e))?,
                );
            }
            Ok(Event::GeneralRef(e)) if depth > 0 => {
                let s = String::from_utf8_lossy(e.as_ref()).into_owned();
                b.text(&quick_xml::escape::unescape(&format!("&{s};")).unwrap_or_default());
            }
            Ok(Event::End(e)) => match e.name().as_ref() {
                b"text:p" | b"text:h" => {
                    depth = depth.saturating_sub(1);
                    b.end_paragraph();
                }
                b"table:table" => b.end_table(),
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(ReadError::malformed(name, e)),
            _ => {}
        }
    }
    Ok(b.finish())
}

/// RTF destinations whose text is not the document's.
const RTF_SKIP: &[&str] = &[
    "fonttbl",
    "colortbl",
    "stylesheet",
    "info",
    "pict",
    "object",
    "header",
    "footer",
    "headerl",
    "headerr",
    "footerl",
    "footerr",
    "listtable",
    "listoverridetable",
    "rsidtbl",
    "generator",
    "xmlnstbl",
    "themedata",
    "colorschememapping",
    "latentstyles",
    "datastore",
    "fldinst",
    "filetbl",
    "revtbl",
    "pgdsctbl",
    "mmathPr",
];

/// The text of an RTF document. Paragraphs, tabs, line breaks, `\'hh` (Windows-1252) and
/// `\uN` characters are kept; formatting, pictures and objects are left out.
pub(crate) fn rtf_text(name: &str, bytes: &[u8]) -> Result<String, ReadError> {
    if !bytes.starts_with(b"{\\rtf") {
        return Err(ReadError::malformed(name, "it is not an RTF file"));
    }
    let b = bytes;
    let mut out = String::new();
    // Per group: whether its text is skipped, and how many characters follow a \u.
    let mut stack: Vec<(bool, usize)> = vec![(false, 1)];
    let mut skip_chars = 0usize;
    let mut i = 0;
    let push = |out: &mut String, skip: bool, c: char| {
        if !skip {
            out.push(c);
        }
    };
    while i < b.len() {
        let (skip, uc) = *stack.last().unwrap_or(&(false, 1));
        match b[i] {
            b'{' => {
                if stack.len() > 512 {
                    return Err(ReadError::malformed(
                        name,
                        "its groups are nested too deeply",
                    ));
                }
                stack.push((skip, uc));
                i += 1;
            }
            b'}' => {
                if stack.len() > 1 {
                    stack.pop();
                }
                i += 1;
            }
            b'\\' => {
                i += 1;
                let Some(&c) = b.get(i) else { break };
                if c.is_ascii_alphabetic() {
                    let start = i;
                    while i < b.len() && b[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let word = std::str::from_utf8(&b[start..i]).unwrap_or("");
                    let nstart = i;
                    if i < b.len() && (b[i] == b'-' || b[i].is_ascii_digit()) {
                        i += 1;
                        while i < b.len() && b[i].is_ascii_digit() {
                            i += 1;
                        }
                    }
                    let num: Option<i64> = std::str::from_utf8(&b[nstart..i])
                        .ok()
                        .and_then(|s| s.parse().ok());
                    if i < b.len() && b[i] == b' ' {
                        i += 1;
                    }
                    if skip_chars > 0 {
                        skip_chars -= 1;
                        continue;
                    }
                    match word {
                        "par" | "line" | "row" | "sect" | "page" => push(&mut out, skip, '\n'),
                        "tab" | "cell" => push(&mut out, skip, '\t'),
                        "uc" => {
                            if let Some(top) = stack.last_mut() {
                                top.1 = num.unwrap_or(1).clamp(0, 10) as usize;
                            }
                        }
                        "u" => {
                            let n = num.unwrap_or(0);
                            let code = if n < 0 { n + 65_536 } else { n };
                            push(
                                &mut out,
                                skip,
                                char::from_u32(code as u32).unwrap_or('\u{FFFD}'),
                            );
                            skip_chars = uc;
                        }
                        w if RTF_SKIP.contains(&w) => {
                            if let Some(top) = stack.last_mut() {
                                top.0 = true;
                            }
                        }
                        _ => {}
                    }
                } else {
                    i += 1;
                    match c {
                        b'*' => {
                            if let Some(top) = stack.last_mut() {
                                top.0 = true;
                            }
                        }
                        b'\'' => {
                            let hex = b.get(i..i + 2).and_then(|h| std::str::from_utf8(h).ok());
                            i += 2;
                            if skip_chars > 0 {
                                skip_chars -= 1;
                            } else if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok())
                            {
                                push(&mut out, skip, crate::text::cp1252_char(v));
                            }
                        }
                        b'\\' | b'{' | b'}' => push(&mut out, skip, c as char),
                        b'~' => push(&mut out, skip, '\u{00A0}'),
                        b'\n' | b'\r' => push(&mut out, skip, '\n'),
                        _ => {}
                    }
                }
            }
            b'\r' | b'\n' => i += 1,
            c => {
                if skip_chars > 0 {
                    skip_chars -= 1;
                } else {
                    push(&mut out, skip, crate::text::cp1252_char(c));
                }
                i += 1;
            }
        }
    }
    // Paragraphs separated by blank lines, as in the other documents.
    let paras: Vec<&str> = out
        .split('\n')
        .map(str::trim_end)
        .filter(|l| !l.is_empty())
        .collect();
    Ok(paras.join("\n\n") + "\n")
}

pub(crate) fn read(
    name: &str,
    bytes: &[u8],
    range: &Range,
    limits: &Limits,
) -> Result<Content, ReadError> {
    let ext = crate::extension(name);
    let (text, detail) = match ext.as_str() {
        "docx" => (docx(name, bytes, limits)?, "Word document"),
        "odt" => (odt(name, bytes, limits)?, "OpenDocument text"),
        _ => (rtf_text(name, bytes)?, "RTF document"),
    };
    let mut notes = Vec::new();
    if ext == "rtf" {
        notes.push("RTF headings are not marked as headings".into());
    }
    let mut out = crate::text::slice(&text, range, limits, &mut notes);
    cut(&mut out, limits.text_bytes, &mut notes);
    Ok(Content {
        kind: Kind::Document,
        name: name.to_owned(),
        bytes: bytes.len() as u64,
        detail: detail.into(),
        text: out,
        image: None,
        pdf: None,
        notes,
    })
}
