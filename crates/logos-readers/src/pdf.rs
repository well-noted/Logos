//! PDFs: the text of each page with page markers, and the pages that have no text layer.
//! The bytes themselves are kept by the caller for providers that take PDFs natively.

use crate::{Content, Kind, Limits, PdfInfo, Range, ReadError, cut};

/// "1 to 3, 7, 9 to 12" for a sorted list of page numbers.
pub(crate) fn page_ranges(pages: &[u32]) -> String {
    let mut parts = Vec::new();
    let mut i = 0;
    while i < pages.len() {
        let start = pages[i];
        let mut end = start;
        while i + 1 < pages.len() && pages[i + 1] == end + 1 {
            i += 1;
            end = pages[i];
        }
        parts.push(if start == end {
            start.to_string()
        } else {
            format!("{start} to {end}")
        });
        i += 1;
    }
    parts.join(", ")
}

pub(crate) fn read(
    name: &str,
    bytes: &[u8],
    range: &Range,
    limits: &Limits,
) -> Result<Content, ReadError> {
    if !bytes.starts_with(b"%PDF")
        && !bytes[..bytes.len().min(1024)]
            .windows(4)
            .any(|w| w == b"%PDF")
    {
        return Err(ReadError::malformed(name, "it is not a PDF file"));
    }
    let doc = pdf_extract::Document::load_mem(bytes).map_err(|e| ReadError::malformed(name, e))?;
    let pages = doc.get_pages().len() as u32;
    let encrypted = doc.is_encrypted();
    drop(doc);
    let texts = pdf_extract::extract_text_from_mem_by_pages(bytes).map_err(|e| {
        if encrypted {
            ReadError::malformed(name, "it is encrypted with a password")
        } else {
            ReadError::malformed(name, e)
        }
    })?;
    let first = range.first_page.unwrap_or(1).max(1);
    let last = range.last_page.unwrap_or(pages).min(pages);
    let mut notes = Vec::new();
    let mut out = String::new();
    let mut empty = Vec::new();
    for (i, t) in texts.iter().enumerate() {
        let n = i as u32 + 1;
        if t.trim().is_empty() {
            empty.push(n);
        }
        if n < first || n > last || t.trim().is_empty() {
            continue;
        }
        out.push_str(&format!("[Page {n}]\n{}\n", t.trim_end()));
    }
    // The text extractor stops at the first page it can't read.
    if (texts.len() as u32) < pages {
        notes.push(format!(
            "text of pages {} could not be read",
            page_ranges(&((texts.len() as u32 + 1)..=pages).collect::<Vec<_>>())
        ));
    }
    if first > 1 || last < pages {
        notes.push(format!("pages {first} to {last} of {pages}"));
    }
    let shown_empty: Vec<u32> = empty
        .iter()
        .copied()
        .filter(|n| *n >= first && *n <= last)
        .collect();
    if !shown_empty.is_empty() {
        notes.push(format!(
            "no text found on pages {} (scanned pages are not read; Logos does no OCR)",
            page_ranges(&shown_empty)
        ));
    }
    cut(&mut out, limits.text_bytes, &mut notes);
    Ok(Content {
        kind: Kind::Pdf,
        name: name.to_owned(),
        bytes: bytes.len() as u64,
        detail: format!("PDF, {pages} page{}", if pages == 1 { "" } else { "s" }),
        text: out,
        image: None,
        pdf: Some(PdfInfo {
            pages,
            pages_without_text: empty,
        }),
        notes,
    })
}
