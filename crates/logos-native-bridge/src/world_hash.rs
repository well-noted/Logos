//! A world as the sweeps compare it: an `export-world` file made comparable ([`comparable`])
//! and hashed ([`Hashes`]). The equality sweep (`crate::equality`), the `worlds` tool and a
//! model exported as a web page (`logos-web`, whose test checks its worlds against the
//! `worlds` tool's) hash worlds with this one module, so they hash them alike.

use std::fmt::Write as _;

/// What [`comparable`] changes in a world file, and why none of it is the world's state. The
/// report repeats this list, so a reader sees exactly what was not compared.
pub const NORMALIZATIONS: [(&str, &str); 5] = [
    (
        "line ends",
        "every line ends in LF: the platform's line separator is how the file is written, not what it holds",
    ),
    (
        "line 2, the model's file",
        "replaced by \"MODEL\": the name or path of the file the model was opened from, which differs with where it was opened",
    ),
    (
        "line 3, the date",
        "dropped: the date and time the file was written",
    ),
    (
        "the drawing's PNG",
        "replaced by its width, height and a hash of its decoded RGBA pixels: no two PNG encoders write the same bytes for the same picture, so the pixels are compared, every one exactly",
    ),
    (
        "the EXTENSIONS section's array block",
        "its rows sorted: NetLogo 7.0.4 lists the array extension's arrays in an order that follows the JVM's identity hashes (the same commands gave different orders within one JVM), nothing in the world; every row, an array's number and contents, is still compared",
    ),
];

/// The start of a world file's drawing: a PNG in base 64 follows.
pub(crate) const PNG: &str = "\"data:image/png;base64,";

/// A world's two hashes: of its whole [`comparable`] form, and of that form without the
/// drawing's pixels (its `PIXELS` line), so the rest of the world is still compared where only
/// the drawing differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hashes {
    pub whole: u64,
    pub state: u64,
    /// Of the state with every cell that is a number read as the number it writes (its 64
    /// bits): the same where two worlds hold the same numbers written differently, so a number
    /// written differently is reported on its own and doesn't hide a value that differs.
    pub values: u64,
}

impl Hashes {
    /// The three hashes of a world file as written.
    pub fn of(text: &str) -> Hashes {
        let c = comparable(text);
        let state: Vec<&str> = c
            .split('\n')
            .map(|l| {
                if l.starts_with("\"PIXELS ") {
                    "\"PIXELS\""
                } else {
                    l
                }
            })
            .collect();
        let values: Vec<String> = state.iter().map(|l| numbers_as_bits(l)).collect();
        Hashes {
            whole: hash(&c),
            state: hash(&state.join("\n")),
            values: hash(&values.join("\n")),
        }
    }

    /// As a record writes them: `WHOLE STATE VALUES`, in hexadecimal.
    pub fn line(&self) -> String {
        format!(
            "{:016x} {:016x} {:016x}",
            self.whole, self.state, self.values
        )
    }

    /// Read back from [`Hashes::line`].
    pub fn parse(text: &str) -> Option<Hashes> {
        let mut words = text.split_whitespace();
        let mut next = || u64::from_str_radix(words.next()?, 16).ok();
        Some(Hashes {
            whole: next()?,
            state: next()?,
            values: next()?,
        })
    }
}

/// A row with each cell that is a number written as `#` and its 64 bits, the rest as it is.
fn numbers_as_bits(line: &str) -> String {
    if !line.starts_with('"') {
        return line.to_owned();
    }
    let row: Vec<String> = cells(line)
        .into_iter()
        .map(|c| match number(&c) {
            Some(x) => format!("#{:016x}", x.to_bits()),
            None => c,
        })
        .collect();
    row.join(",")
}

/// A cell's number, when the cell is one as NetLogo writes numbers: digits, a sign, a point and
/// an exponent, nothing else (so `inf` and `NaN`, which Rust would read, are text).
fn number(cell: &str) -> Option<f64> {
    let numeric = !cell.is_empty()
        && cell.bytes().any(|b| b.is_ascii_digit())
        && cell
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'-' | b'.' | b'E' | b'e' | b'+'));
    numeric.then(|| cell.parse().ok()).flatten()
}

/// FNV-1a, 64 bits: the same in every process.
pub fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn hash_bytes(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// A world file with the date line dropped and nothing else changed: what is written out
/// for a person to read where two worlds differ.
pub fn without_date(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    for (i, line) in text.split_inclusive('\n').enumerate() {
        if i != 2 {
            kept.push_str(line);
        }
    }
    kept
}

/// A world file as it is compared: [`NORMALIZATIONS`] applied, nothing else.
pub fn comparable(text: &str) -> String {
    array_rows_sorted(lines_comparable(text))
}

/// The EXTENSIONS section's array block with its rows sorted, the rest as it is (the last of
/// [`NORMALIZATIONS`]). The block is the `"array"` heading's rows up to the blank line after.
fn array_rows_sorted(text: String) -> String {
    const HEADING: &str = "\n\"array\"\n";
    let Some(extensions) = text.find("\n\"EXTENSIONS\"\n") else {
        return text;
    };
    let Some(at) = text[extensions..].find(HEADING) else {
        return text;
    };
    let start = extensions + at + HEADING.len();
    let end = text[start..].find("\n\n").map_or(text.len(), |e| start + e);
    let mut rows: Vec<&str> = text[start..end].split('\n').collect();
    rows.sort_unstable();
    format!("{}{}{}", &text[..start], rows.join("\n"), &text[end..])
}

/// [`comparable`]'s changes to single lines: line ends, the model's file, the date and the
/// drawing.
fn lines_comparable(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, line) in text.split('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        // The date: dropped where it is, so a file already without it ([`without_date`])
        // compares the same.
        if i == 2 && is_date(line) {
            continue;
        }
        if i > 0 {
            out.push('\n');
        }
        if i == 1 {
            out.push_str("\"MODEL\"");
        } else if line.starts_with(PNG) {
            match drawing(line) {
                Some((w, h, rgba)) => {
                    let _ = write!(out, "\"PIXELS {w}x{h} {:016x}\"", hash_bytes(&rgba));
                }
                // A drawing that doesn't decode is compared as written.
                None => out.push_str(line),
            }
        } else {
            out.push_str(line);
        }
    }
    out
}

/// Whether a line is the date and time a world file was written, as NetLogo writes it:
/// `"10/27/2026 06:08:57:795 -0700"`.
fn is_date(line: &str) -> bool {
    let b = line.as_bytes();
    b.len() > 11 && b[0] == b'"' && b[3] == b'/' && b[6] == b'/' && b[1].is_ascii_digit()
}

/// The drawing on a world file's line: its width, height and RGBA pixels.
pub(crate) fn drawing(line: &str) -> Option<(u32, u32, Vec<u8>)> {
    use base64::Engine;
    let data = line.strip_prefix(PNG)?.trim_end_matches('"');
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    // Gray pictures come out as gray and alpha; everything is compared as RGBA.
    let pixels = &buffer[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => pixels.to_vec(),
        png::ColorType::GrayscaleAlpha => pixels
            .chunks(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        _ => return None,
    };
    Some((info.width, info.height, rgba))
}

/// One CSV row of a world file, its cells unquoted (`""` is a quote inside a cell).
pub(crate) fn cells(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    out.push(cell);
    out
}

#[cfg(test)]
mod array_block_tests {
    use super::comparable;

    #[test]
    fn the_array_block_is_compared_in_any_order() {
        let a = "x\n\"model\"\n\"EXTENSIONS\"\n\n\"array\"\n\"{{array: 1: }}\"\n\"{{array: 0: 1 2}}\"\n\n\"table\"\n\"t\"\n";
        let b = "x\n\"model\"\n\"EXTENSIONS\"\n\n\"array\"\n\"{{array: 0: 1 2}}\"\n\"{{array: 1: }}\"\n\n\"table\"\n\"t\"\n";
        let c = "x\n\"model\"\n\"EXTENSIONS\"\n\n\"array\"\n\"{{array: 0: 1 3}}\"\n\"{{array: 1: }}\"\n\n\"table\"\n\"t\"\n";
        assert_eq!(comparable(a), comparable(b));
        assert_ne!(comparable(a), comparable(c));
        // Rows of other blocks keep their order.
        let d = "x\n\"model\"\n\"EXTENSIONS\"\n\n\"table\"\n\"t2\"\n\"t1\"\n";
        let e = "x\n\"model\"\n\"EXTENSIONS\"\n\n\"table\"\n\"t1\"\n\"t2\"\n";
        assert_ne!(comparable(d), comparable(e));
    }
}
