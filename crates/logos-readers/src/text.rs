//! Plain text and text-like files, with their encoding detected.

use crate::{Content, Kind, Limits, Range, ReadError, cut};

/// Extensions read as text.
pub(crate) const TEXT_EXTENSIONS: &[&str] = &[
    "txt",
    "text",
    "md",
    "markdown",
    "rst",
    "json",
    "jsonl",
    "ndjson",
    "geojsonl",
    "xml",
    "yaml",
    "yml",
    "toml",
    "ini",
    "cfg",
    "conf",
    "html",
    "htm",
    "tex",
    "latex",
    "bib",
    "ris",
    "log",
    "out",
    "nlogox",
    "nlogo",
    "nls",
    "py",
    "r",
    "rmd",
    "qmd",
    "jl",
    "ipynb",
    "js",
    "ts",
    "java",
    "scala",
    "c",
    "h",
    "cpp",
    "hpp",
    "rs",
    "go",
    "m",
    "sh",
    "ps1",
    "bat",
    "sql",
    "css",
    "svg",
    "dot",
    "gv",
    "properties",
    "do",
    "sps",
    "sas",
    "ado",
    "stan",
    "csl",
    "srt",
    "vtt",
];

/// File names without an extension read as text.
pub(crate) const TEXT_NAMES: &[&str] = &[
    "readme",
    "license",
    "makefile",
    "dockerfile",
    "requirements.txt",
];

/// The encodings Logos detects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Windows1252,
}

impl Encoding {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf8Bom => "UTF-8 with a byte-order mark",
            Encoding::Utf16Le => "UTF-16 (little-endian)",
            Encoding::Utf16Be => "UTF-16 (big-endian)",
            Encoding::Windows1252 => "Windows-1252",
        }
    }
}

/// Windows-1252's characters for 0x80 to 0x9F (the rest of the range is Latin-1). The five
/// undefined bytes become U+FFFD.
const CP1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{FFFD}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{FFFD}', '\u{017D}', '\u{FFFD}',
    '\u{FFFD}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{FFFD}', '\u{017E}', '\u{0178}',
];

pub(crate) fn cp1252_char(b: u8) -> char {
    match b {
        0x80..=0x9F => CP1252_HIGH[(b - 0x80) as usize],
        _ => b as char,
    }
}

/// Whether the bytes look like UTF-16 without a byte-order mark: many zero bytes, nearly all
/// at even or nearly all at odd positions. Returns the byte order.
fn utf16_without_bom(b: &[u8]) -> Option<Encoding> {
    let n = b.len().min(4096) & !1;
    if n < 4 {
        return None;
    }
    let (mut even, mut odd) = (0usize, 0usize);
    for (i, x) in b[..n].iter().enumerate() {
        if *x == 0 {
            if i % 2 == 0 {
                even += 1;
            } else {
                odd += 1;
            }
        }
    }
    let half = n / 2;
    if odd * 10 > half * 3 && even * 20 < half {
        Some(Encoding::Utf16Le)
    } else if even * 10 > half * 3 && odd * 20 < half {
        Some(Encoding::Utf16Be)
    } else {
        None
    }
}

fn utf16(b: &[u8], little: bool) -> String {
    let (pairs, _) = b.as_chunks::<2>();
    let units: Vec<u16> = pairs
        .iter()
        .map(|c| {
            if little {
                u16::from_le_bytes(*c)
            } else {
                u16::from_be_bytes(*c)
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

/// Decodes text, detecting UTF-8 (with or without a byte-order mark), UTF-16 and
/// Windows-1252.
pub(crate) fn decode(b: &[u8]) -> (String, Encoding) {
    if let Some(rest) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return (
            String::from_utf8_lossy(rest).into_owned(),
            Encoding::Utf8Bom,
        );
    }
    if let Some(rest) = b.strip_prefix(&[0xFF, 0xFE]) {
        return (utf16(rest, true), Encoding::Utf16Le);
    }
    if let Some(rest) = b.strip_prefix(&[0xFE, 0xFF]) {
        return (utf16(rest, false), Encoding::Utf16Be);
    }
    if let Some(e) = utf16_without_bom(b) {
        return (utf16(b, e == Encoding::Utf16Le), e);
    }
    match std::str::from_utf8(b) {
        Ok(s) => (s.to_owned(), Encoding::Utf8),
        Err(e) if e.error_len().is_none() && e.valid_up_to() + 4 > b.len() => {
            // Valid UTF-8 cut off in the middle of a character.
            (
                String::from_utf8_lossy(&b[..e.valid_up_to()]).into_owned(),
                Encoding::Utf8,
            )
        }
        Err(_) => (
            b.iter().map(|x| cp1252_char(*x)).collect(),
            Encoding::Windows1252,
        ),
    }
}

/// The part of `text` a range asks for, at character boundaries, with notes on what was left
/// out. Offsets are bytes of the decoded (UTF-8) text.
pub(crate) fn slice(text: &str, range: &Range, limits: &Limits, notes: &mut Vec<String>) -> String {
    let total = text.len();
    let mut start = (range.offset.unwrap_or(0) as usize).min(total);
    while !text.is_char_boundary(start) {
        start -= 1;
    }
    let want = range
        .length
        .map_or(limits.text_bytes, |l| (l as usize).min(limits.text_bytes));
    let mut end = start.saturating_add(want).min(total);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    if start > 0 {
        notes.push(format!("starts at byte {start} of {total}"));
    }
    if end < total {
        notes.push(format!(
            "{} more bytes not sent (bytes {start} to {end} of {total})",
            total - end
        ));
    }
    text[start..end].to_owned()
}

/// Text that is not plain text: NUL bytes in valid UTF-8 mean a binary file.
fn looks_binary(s: &str) -> bool {
    let sample: String = s.chars().take(8192).collect();
    let nul = sample.chars().filter(|c| *c == '\0').count();
    nul > 0 && nul * 100 > sample.len().max(1)
}

pub(crate) fn read(
    name: &str,
    bytes: &[u8],
    range: &Range,
    limits: &Limits,
) -> Result<Content, ReadError> {
    let (text, enc) = decode(bytes);
    if looks_binary(&text) {
        return Err(ReadError::malformed(name, "it holds binary data, not text"));
    }
    let mut notes = vec![format!("decoded as {}", enc.label())];
    let mut out = slice(&text, range, limits, &mut notes);
    cut(&mut out, limits.text_bytes, &mut notes);
    let ext = crate::extension(name);
    let detail = if ext == "svg" {
        notes.push("SVG sent as its text".into());
        format!("SVG image as text, {}", enc.label())
    } else {
        format!("{} text", enc.label())
    };
    Ok(Content {
        kind: Kind::Text,
        name: name.to_owned(),
        bytes: bytes.len() as u64,
        detail,
        text: out,
        image: None,
        pdf: None,
        notes,
    })
}
