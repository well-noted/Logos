//! Each reader on a real sample, then on truncated and corrupted copies of it: a damaged file
//! must give an error (or what could be read), never a panic, a hang or a crash.

use std::io::{Cursor, Write};
use std::sync::Arc;
use std::time::Duration;

use arrow_array::{Float64Array, Int64Array, RecordBatch, StringArray};
use arrow_schema::{DataType, Field, Schema};

use super::*;

fn limits() -> Limits {
    Limits {
        time: Duration::from_secs(30),
        ..Limits::default()
    }
}

fn read(name: &str, bytes: &[u8]) -> Result<Content, ReadError> {
    read_bytes(name, bytes.to_vec(), &Range::default(), &limits())
}

/// Damaged copies of a sample: cut at several places, and with bytes overwritten.
fn damaged(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for cut in [
        0,
        1,
        10,
        bytes.len() / 3,
        bytes.len() / 2,
        bytes.len().saturating_sub(7),
    ] {
        out.push(bytes[..cut.min(bytes.len())].to_vec());
    }
    for (step, val) in [(97usize, 0xFFu8), (13, 0x00), (251, b'{')] {
        let mut b = bytes.to_vec();
        let mut i = step % b.len().max(1);
        while i < b.len() {
            b[i] = val;
            i += step;
        }
        out.push(b);
    }
    out
}

/// Every damaged copy of `bytes` reads to an error or a result, without panicking.
fn survives_damage(name: &str, bytes: &[u8]) {
    for (i, d) in damaged(bytes).into_iter().enumerate() {
        let r = read(name, &d);
        if let Err(e) = &r {
            assert_ne!(e.kind, ErrorKind::TimedOut, "{name} copy {i} timed out");
            assert!(
                !e.message.contains("stopped on malformed content"),
                "{name} copy {i} panicked in its reader: {}",
                e.message
            );
        }
    }
}

/// Like `survives_damage`, but a panic caught by the guard is allowed: the reader is a
/// third-party crate, and the guard is what keeps the app up.
fn survives_damage_guarded(name: &str, bytes: &[u8]) {
    for (i, d) in damaged(bytes).into_iter().enumerate() {
        let r = read(name, &d);
        if let Err(e) = &r {
            assert_ne!(e.kind, ErrorKind::TimedOut, "{name} copy {i} timed out");
        }
    }
}

fn zip_of(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in parts {
        w.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(text.as_bytes()).unwrap();
    }
    w.finish().unwrap().into_inner()
}

// ------------------------------------------------------------------------------- kinds

#[test]
fn kinds_by_name_and_refusals_with_suggestions() {
    assert_eq!(kind_of("a.TXT").unwrap(), Kind::Text);
    assert_eq!(kind_of("model.nlogox").unwrap(), Kind::Text);
    assert_eq!(kind_of("refs.bib").unwrap(), Kind::Text);
    assert_eq!(kind_of("README").unwrap(), Kind::Text);
    assert_eq!(kind_of("x.csv").unwrap(), Kind::Table);
    assert_eq!(kind_of("x.parquet").unwrap(), Kind::Table);
    assert_eq!(kind_of("x.dta").unwrap(), Kind::Table);
    assert_eq!(kind_of("x.xlsx").unwrap(), Kind::Spreadsheet);
    assert_eq!(kind_of("x.ods").unwrap(), Kind::Spreadsheet);
    assert_eq!(kind_of("x.docx").unwrap(), Kind::Document);
    assert_eq!(kind_of("x.rtf").unwrap(), Kind::Document);
    assert_eq!(kind_of("x.webp").unwrap(), Kind::Image);
    assert_eq!(kind_of("x.svg").unwrap(), Kind::Text);
    assert_eq!(kind_of("x.shp").unwrap(), Kind::Geo);
    let e = kind_of("deck.pptx").unwrap_err();
    assert_eq!(e.kind, ErrorKind::Unsupported);
    assert!(e.message.contains("export it as PDF"), "{}", e.message);
    let e = kind_of("setup.exe").unwrap_err();
    assert!(
        e.message.contains("doesn't read .exe files"),
        "{}",
        e.message
    );
    assert!(e.message.contains("export it as CSV"), "{}", e.message);
    assert!(kind_of("old.doc").unwrap_err().message.contains(".docx"));
}

// ------------------------------------------------------------------------------- text

#[test]
fn text_encodings_are_detected_and_named() {
    let c = read("a.txt", "caf\u{e9} au lait".as_bytes()).unwrap();
    assert_eq!(c.text, "caf\u{e9} au lait");
    assert!(c.notes.iter().any(|n| n == "decoded as UTF-8"));

    let mut bom = vec![0xEF, 0xBB, 0xBF];
    bom.extend_from_slice("x,y".as_bytes());
    let c = read("a.md", &bom).unwrap();
    assert_eq!(c.text, "x,y");
    assert!(c.detail.contains("byte-order mark"));

    let mut le = vec![0xFF, 0xFE];
    for u in "h\u{e9}llo".encode_utf16() {
        le.extend_from_slice(&u.to_le_bytes());
    }
    let c = read("a.txt", &le).unwrap();
    assert_eq!(c.text, "h\u{e9}llo");
    assert!(c.detail.contains("UTF-16 (little-endian)"));

    let mut be = Vec::new();
    for u in "no mark here".encode_utf16() {
        be.extend_from_slice(&u.to_be_bytes());
    }
    let c = read("a.log", &be).unwrap();
    assert_eq!(c.text, "no mark here");
    assert!(c.detail.contains("big-endian"));

    // 0x93 and 0x94 are curly quotes in Windows-1252, and not valid UTF-8.
    let c = read("a.txt", &[0x93, b'h', b'i', 0x94, b' ', 0xE9]).unwrap();
    assert_eq!(c.text, "\u{201C}hi\u{201D} \u{e9}");
    assert!(c.detail.contains("Windows-1252"));
}

#[test]
fn text_ranges_and_the_byte_cap_say_what_was_left_out() {
    let text = "0123456789".repeat(100);
    let l = Limits {
        text_bytes: 250,
        ..limits()
    };
    let c = read_bytes("a.txt", text.clone().into_bytes(), &Range::default(), &l).unwrap();
    assert_eq!(c.text.len(), 250);
    assert!(
        c.notes
            .iter()
            .any(|n| n.starts_with("750 more bytes not sent")),
        "{:?}",
        c.notes
    );

    let r = Range {
        offset: Some(990),
        length: Some(100),
        ..Range::default()
    };
    let c = read_bytes("a.txt", text.into_bytes(), &r, &l).unwrap();
    assert_eq!(c.text, "0123456789");
    assert!(c.notes.iter().any(|n| n.contains("starts at byte 990")));

    // A range that ends inside a character ends before it.
    let r = Range {
        offset: Some(0),
        length: Some(2),
        ..Range::default()
    };
    let c = read_bytes("a.txt", "\u{e9}\u{e9}".as_bytes().to_vec(), &r, &l).unwrap();
    assert_eq!(c.text, "\u{e9}");
}

#[test]
fn binary_data_named_as_text_is_refused() {
    let mut b = b"PK".to_vec();
    b.extend(std::iter::repeat_n(0u8, 300));
    b.extend(b"abc\x01\x02\x03".iter().copied().cycle().take(301));
    let e = read("notes.txt", &b).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Malformed);
}

// ------------------------------------------------------------------------------- CSV

#[test]
fn csv_gives_schema_rows_and_count() {
    let csv = "id,name,score\n1,\"Smith, Ann\",3.5\n2,\"say \"\"hi\"\"\",4\n3,Bo,NA\n";
    let c = read("people.csv", csv.as_bytes()).unwrap();
    assert!(c.text.contains("3 rows, 3 columns"), "{}", c.text);
    assert!(c.text.contains("- id (integer)"), "{}", c.text);
    assert!(c.text.contains("- name (text)"), "{}", c.text);
    assert!(c.text.contains("- score (number)"), "{}", c.text);
    assert!(c.text.contains("\"Smith, Ann\""), "{}", c.text);
    assert!(c.text.contains("\"say \"\"hi\"\"\""), "{}", c.text);

    let r = Range {
        first_row: Some(1),
        rows: Some(1),
        ..Range::default()
    };
    let c = read_bytes("people.csv", csv.as_bytes().to_vec(), &r, &limits()).unwrap();
    assert!(c.text.contains("Rows 2 to 2"), "{}", c.text);
    assert!(
        c.notes.iter().any(|n| n == "showing 1 of 3 rows"),
        "{:?}",
        c.notes
    );
}

#[test]
fn csv_with_semicolons_tabs_and_ragged_rows() {
    let c = read("eu.csv", "a;b\n1,5;2\n".as_bytes()).unwrap();
    assert!(c.text.contains("semicolon"), "{}", c.text);
    assert!(c.text.contains("1,5"), "{}", c.text);
    let c = read("t.tsv", "a\tb\n1\t2\n3\n".as_bytes()).unwrap();
    assert!(
        c.notes
            .iter()
            .any(|n| n.contains("different number of fields"))
    );
}

#[test]
fn csv_survives_damage() {
    let csv = "id,name\n1,\"open quote\n2,x\n".repeat(20);
    survives_damage("d.csv", csv.as_bytes());
}

#[test]
fn table_summaries_count_missing_and_summarize_numbers() {
    let dir = std::env::temp_dir().join(format!("logos-readers-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("s.csv");
    std::fs::write(&p, "x,g\n1,a\n2,a\n,b\n5,a\n").unwrap();
    let s = describe_path(&p, None, &limits(), &Env::default()).unwrap();
    assert_eq!(s.rows_read, 4);
    let x = &s.columns[0];
    assert_eq!(x.kind, "integer");
    assert_eq!(x.missing, 1);
    assert_eq!(x.min, Some(1.0));
    assert_eq!(x.max, Some(5.0));
    assert!((x.mean.unwrap() - 8.0 / 3.0).abs() < 1e-9);
    let g = &s.columns[1];
    assert_eq!(g.top[0], ("a".to_owned(), 3));
    let l = Limits {
        describe_rows: 2,
        ..limits()
    };
    let s = describe_path(&p, None, &l, &Env::default()).unwrap();
    assert!(
        s.notes.iter().any(|n| n == "from the first 2 of 4 rows"),
        "{:?}",
        s.notes
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------- Parquet, Arrow

fn batch() -> RecordBatch {
    let schema = Arc::new(Schema::new(vec![
        Field::new("tick", DataType::Int64, false),
        Field::new("mean", DataType::Float64, true),
        Field::new("label", DataType::Utf8, true),
    ]));
    RecordBatch::try_new(
        schema,
        vec![
            Arc::new(Int64Array::from((0..500).collect::<Vec<i64>>())),
            Arc::new(Float64Array::from(
                (0..500)
                    .map(|i| {
                        if i % 7 == 0 {
                            None
                        } else {
                            Some(i as f64 / 2.0)
                        }
                    })
                    .collect::<Vec<_>>(),
            )),
            Arc::new(StringArray::from(
                (0..500).map(|i| Some(format!("r{i}"))).collect::<Vec<_>>(),
            )),
        ],
    )
    .unwrap()
}

fn parquet_bytes() -> Vec<u8> {
    let b = batch();
    let mut out = Vec::new();
    let mut w = parquet::arrow::ArrowWriter::try_new(&mut out, b.schema(), None).unwrap();
    w.write(&b).unwrap();
    w.close().unwrap();
    out
}

fn arrow_bytes() -> Vec<u8> {
    let b = batch();
    let mut out = Vec::new();
    let mut w = arrow_ipc::writer::FileWriter::try_new(&mut out, &b.schema()).unwrap();
    w.write(&b).unwrap();
    w.finish().unwrap();
    drop(w);
    out
}

#[test]
fn parquet_gives_schema_row_range_and_count() {
    let p = parquet_bytes();
    let r = Range {
        first_row: Some(10),
        rows: Some(3),
        ..Range::default()
    };
    let c = read_bytes("runs.parquet", p, &r, &limits()).unwrap();
    assert!(c.text.contains("500 rows, 3 columns"), "{}", c.text);
    assert!(c.text.contains("- tick (integer)"), "{}", c.text);
    assert!(c.text.contains("- mean (number)"), "{}", c.text);
    assert!(c.text.contains("Rows 11 to 13"), "{}", c.text);
    assert!(c.text.contains("10,5,r10"), "{}", c.text);
    assert!(
        c.notes.iter().any(|n| n == "showing 3 of 500 rows"),
        "{:?}",
        c.notes
    );
}

#[test]
fn arrow_file_is_read() {
    let c = read("runs.feather", &arrow_bytes()).unwrap();
    assert!(c.text.contains("Arrow (Feather 2)"), "{}", c.text);
    assert!(c.text.contains("500 rows"), "{}", c.text);
    let e = read("old.feather", b"FEA1....").unwrap_err();
    assert!(e.message.contains("version 1 Feather"));
}

#[test]
fn parquet_and_arrow_survive_damage() {
    survives_damage_guarded("d.parquet", &parquet_bytes());
    survives_damage_guarded("d.arrow", &arrow_bytes());
}

// ------------------------------------------------------------------------------- spreadsheets

pub(crate) fn xlsx_bytes() -> Vec<u8> {
    zip_of(&[
        (
            "[Content_Types].xml",
            r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#,
        ),
        (
            "_rels/.rels",
            r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
        ),
        (
            "xl/workbook.xml",
            r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Field counts" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
        ),
        (
            "xl/worksheets/sheet1.xml",
            r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>site</t></is></c><c r="B1" t="inlineStr"><is><t>count</t></is></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>north</t></is></c><c r="B2"><v>12</v></c></row><row r="3"><c r="A3" t="inlineStr"><is><t>south</t></is></c><c r="B3"><v>7.5</v></c></row></sheetData></worksheet>"#,
        ),
    ])
}

#[test]
fn xlsx_is_read_per_sheet() {
    let c = read("counts.xlsx", &xlsx_bytes()).unwrap();
    assert!(c.text.contains("1 sheet (Field counts)"), "{}", c.text);
    assert!(c.text.contains("Sheet \"Field counts\""), "{}", c.text);
    assert!(c.text.contains("- count (number)"), "{}", c.text);
    assert!(c.text.contains("north,12"), "{}", c.text);
    let r = Range {
        sheet: Some("Nope".into()),
        ..Range::default()
    };
    let e = read_bytes("counts.xlsx", xlsx_bytes(), &r, &limits()).unwrap_err();
    assert!(
        e.message.contains("its sheets are Field counts"),
        "{}",
        e.message
    );
}

#[test]
fn spreadsheets_survive_damage() {
    survives_damage_guarded("d.xlsx", &xlsx_bytes());
    survives_damage_guarded(
        "d.xls",
        b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1 not really a workbook",
    );
    survives_damage_guarded(
        "d.ods",
        &zip_of(&[("content.xml", "<office:document-content>")]),
    );
}

// ------------------------------------------------------------------------------- documents

fn docx_bytes() -> Vec<u8> {
    zip_of(&[(
        "word/document.xml",
        r#"<?xml version="1.0"?><w:document xmlns:w="w"><w:body>
<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Methods</w:t></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">We counted </w:t></w:r><w:r><w:t>birds &amp; nests.</w:t></w:r></w:p>
<w:tbl><w:tr><w:tc><w:p><w:r><w:t>site</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>n</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>4</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
</w:body></w:document>"#,
    )])
}

fn odt_bytes() -> Vec<u8> {
    zip_of(&[(
        "content.xml",
        r#"<?xml version="1.0"?><office:document-content xmlns:office="o" xmlns:text="t" xmlns:table="b"><office:body><office:text>
<text:h text:outline-level="2">Results</text:h><text:p>Two<text:s text:c="2"/>spaces.</text:p>
<table:table><table:table-row><table:table-cell><text:p>a</text:p></table:table-cell><table:table-cell><text:p>b</text:p></table:table-cell></table:table-row></table:table>
</office:text></office:body></office:document-content>"#,
    )])
}

#[test]
fn documents_keep_headings_and_tables() {
    let c = read("paper.docx", &docx_bytes()).unwrap();
    assert!(c.text.contains("# Methods\n"), "{}", c.text);
    assert!(c.text.contains("We counted birds & nests."), "{}", c.text);
    assert!(
        c.text.contains("| site | n |\n| --- | --- |\n| A | 4 |"),
        "{}",
        c.text
    );

    let c = read("notes.odt", &odt_bytes()).unwrap();
    assert!(c.text.contains("## Results"), "{}", c.text);
    assert!(c.text.contains("Two  spaces."), "{}", c.text);
    assert!(c.text.contains("| a | b |"), "{}", c.text);

    let rtf = br"{\rtf1\ansi{\fonttbl{\f0 Times;}}{\*\generator x;}\f0 Hello \'93world\'94\par Caf\u233?\par}";
    let c = read("memo.rtf", rtf).unwrap();
    assert_eq!(
        c.text, "Hello \u{201C}world\u{201D}\n\nCaf\u{e9}\n",
        "{:?}",
        c.text
    );
}

#[test]
fn documents_survive_damage_and_zip_bombs() {
    survives_damage("d.docx", &docx_bytes());
    survives_damage("d.odt", &odt_bytes());
    survives_damage(
        "d.rtf",
        br"{\rtf1 {\b bold}\par {{{{deep}}}} \u-3913? \'zz}",
    );
    let deep = format!("{{\\rtf1 {}x{}", "{".repeat(5000), "}".repeat(5000));
    assert!(read("deep.rtf", deep.as_bytes()).is_err());

    let big = "a".repeat(100_000);
    let bomb = zip_of(&[("word/document.xml", &big)]);
    let l = Limits {
        expanded_bytes: 10_000,
        ..limits()
    };
    let e = read_bytes("bomb.docx", bomb, &Range::default(), &l).unwrap_err();
    assert_eq!(e.kind, ErrorKind::TooLarge, "{}", e.message);
}

// ------------------------------------------------------------------------------- PDF

/// A PDF with text on page 1 and nothing on page 2.
pub(crate) fn pdf_bytes() -> Vec<u8> {
    use lopdf::content::{Content as PdfContent, Operation};
    use lopdf::{Document, Object, Stream, dictionary};
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });
    let text = PdfContent {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 24.into()]),
            Operation::new("Td", vec![100.into(), 600.into()]),
            Operation::new("Tj", vec![Object::string_literal("Birds per hectare")]),
            Operation::new("ET", vec![]),
        ],
    };
    let mut kids = Vec::new();
    for ops in [text.encode().unwrap(), Vec::new()] {
        let c = doc.add_object(Stream::new(dictionary! {}, ops));
        kids.push(Object::from(doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id, "Contents" => c,
        })));
    }
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Kids" => kids, "Count" => 2,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

#[test]
fn pdf_text_has_page_markers_and_reports_pages_without_text() {
    let c = read("paper.pdf", &pdf_bytes()).unwrap();
    assert_eq!(c.pdf.as_ref().unwrap().pages, 2);
    assert!(c.text.contains("[Page 1]"), "{}", c.text);
    assert!(c.text.contains("Birds per hectare"), "{}", c.text);
    assert!(!c.text.contains("[Page 2]"), "{}", c.text);
    assert_eq!(c.pdf.as_ref().unwrap().pages_without_text, vec![2]);
    assert!(
        c.notes
            .iter()
            .any(|n| n.starts_with("no text found on pages 2")),
        "{:?}",
        c.notes
    );
    let r = Range {
        first_page: Some(2),
        last_page: Some(2),
        ..Range::default()
    };
    let c = read_bytes("paper.pdf", pdf_bytes(), &r, &limits()).unwrap();
    assert!(!c.text.contains("Birds"), "{}", c.text);
}

#[test]
fn page_ranges_read_as_people_write_them() {
    assert_eq!(pdf::page_ranges(&[1, 2, 3, 7, 9, 10]), "1 to 3, 7, 9 to 10");
    assert_eq!(pdf::page_ranges(&[4]), "4");
}

#[test]
fn pdf_survives_damage() {
    survives_damage_guarded("d.pdf", &pdf_bytes());
    let e = read("x.pdf", b"hello").unwrap_err();
    assert!(e.message.contains("not a PDF"));
}

// ------------------------------------------------------------------------------- images

pub(crate) fn png(w: u32, h: u32, alpha: bool) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    if alpha {
        ::image::RgbaImage::from_fn(w, h, |x, y| {
            ::image::Rgba([(x % 256) as u8, (y % 256) as u8, 7, 128])
        })
        .write_to(&mut out, ::image::ImageFormat::Png)
        .unwrap();
    } else {
        ::image::RgbImage::from_fn(w, h, |x, y| {
            ::image::Rgb([(x % 256) as u8, (y % 256) as u8, 7])
        })
        .write_to(&mut out, ::image::ImageFormat::Png)
        .unwrap();
    }
    out.into_inner()
}

#[test]
fn small_images_go_as_they_are_and_large_ones_are_scaled() {
    let small = png(40, 30, false);
    let c = read("fig.png", &small).unwrap();
    let i = c.image.unwrap();
    assert_eq!((i.width, i.height, i.mime), (40, 30, "image/png"));
    assert_eq!(i.data, small);
    assert_eq!(c.detail, "PNG 40 x 30");

    let c = read("map.png", &png(3000, 1500, false)).unwrap();
    let i = c.image.unwrap();
    assert_eq!((i.width, i.height), (1568, 784));
    assert_eq!((i.original_width, i.original_height), (3000, 1500));
    assert_eq!(i.mime, "image/jpeg");
    assert!(i.data.len() <= limits().image_bytes);

    let c = read("overlay.png", &png(2000, 100, true)).unwrap();
    assert_eq!(c.image.unwrap().mime, "image/png");

    let l = Limits {
        image_bytes: 2_000,
        ..limits()
    };
    let c = read_bytes("big.png", png(400, 400, false), &Range::default(), &l).unwrap();
    let i = c.image.unwrap();
    assert!(i.data.len() <= 2_000);
    assert!(i.width < 400);
}

#[test]
fn images_survive_damage() {
    survives_damage("d.png", &png(64, 64, false));
    let e = read("x.jpg", b"not an image at all").unwrap_err();
    assert_eq!(e.kind, ErrorKind::Malformed);
}

// ------------------------------------------------------------------------------- geo

#[test]
fn geojson_and_grids_are_described() {
    let gj = r#"{"type":"FeatureCollection","features":[
      {"type":"Feature","geometry":{"type":"Point","coordinates":[1,2]},"properties":{"name":"a","pop":10}},
      {"type":"Feature","geometry":{"type":"Point","coordinates":[3,5]},"properties":{"name":"b","pop":30}}]}"#;
    let c = read("sites.geojson", gj.as_bytes()).unwrap();
    assert!(c.text.contains("2 features"), "{}", c.text);
    assert!(
        c.text.contains("x from 1 to 3, y from 2 to 5"),
        "{}",
        c.text
    );
    assert!(c.text.contains("+datum=WGS84"), "{}", c.text);
    assert!(c.text.contains("- pop (number, 10 to 30)"), "{}", c.text);
    assert!(c.notes.iter().any(|n| n.contains("not sent whole")));

    let asc =
        "ncols 2\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 10\nNODATA_value -9999\n1 2\n3 4\n";
    let c = read("elev.asc", asc.as_bytes()).unwrap();
    assert!(c.text.contains("2 x 2 cells"), "{}", c.text);
    assert!(c.text.contains("Values: 1 to 4"), "{}", c.text);

    assert_eq!(
        read("roads.shp", b"x").unwrap_err().kind,
        ErrorKind::Unsupported
    );
    survives_damage("d.geojson", gj.as_bytes());
    survives_damage("d.asc", asc.as_bytes());
}

// ------------------------------------------------------------------------------- limits

#[test]
fn files_over_the_size_limit_are_refused_before_reading() {
    let l = Limits {
        file_bytes: 10,
        ..limits()
    };
    let e = read_bytes("a.txt", vec![b'a'; 11], &Range::default(), &l).unwrap_err();
    assert_eq!(e.kind, ErrorKind::TooLarge);
    assert!(
        e.message.contains("over the 10 bytes limit"),
        "{}",
        e.message
    );
}

#[test]
fn slow_and_panicking_reads_become_errors() {
    let e = guarded("slow.txt", Duration::from_millis(50), || {
        std::thread::sleep(Duration::from_secs(2));
        Ok(())
    })
    .unwrap_err();
    assert_eq!(e.kind, ErrorKind::TimedOut);
    let e = guarded::<()>("bad.txt", Duration::from_secs(5), || panic!("boom")).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Malformed);
    assert!(e.message.contains("stopped on malformed content"));
}

#[test]
fn statistical_files_without_python_are_refused_with_the_reason() {
    let dir = std::env::temp_dir().join(format!("logos-readers-st-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("survey.dta");
    std::fs::write(&p, b"not really stata").unwrap();
    let e = read_path(&p, &Range::default(), &limits(), &Env::default()).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Unsupported);
    assert!(
        e.message.contains("needs Python with pandas"),
        "{}",
        e.message
    );
    let e = read_bytes("survey.sav", b"x".to_vec(), &Range::default(), &limits()).unwrap_err();
    assert!(e.message.contains("file on disk"), "{}", e.message);
    let _ = std::fs::remove_dir_all(&dir);
}

/// With Python and pandas: a Stata file written by pandas reads back with its
/// variable labels. Skipped where Python or pandas is missing.
#[test]
fn stata_through_python_when_available() {
    let python = "python";
    let ok = std::process::Command::new(python)
        .args(["-c", "import pandas"])
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("skipped: no Python with pandas");
        return;
    }
    let dir = std::env::temp_dir().join(format!("logos-readers-py-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("survey.dta");
    let script = format!(
        "import pandas as pd; pd.DataFrame({{'age':[30,41,None],'town':['a','b','c']}}).to_stata(r'{}', write_index=False, variable_labels={{'age':'Age in years'}})",
        p.display()
    );
    let made = std::process::Command::new(python)
        .args(["-c", &script])
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let env = Env {
        python: Some(python.into()),
    };
    let c = read_path(&p, &Range::default(), &limits(), &env).unwrap();
    assert!(c.text.contains("3 rows, 2 columns"), "{}", c.text);
    assert!(
        c.text.contains("- age (number): Age in years"),
        "{}",
        c.text
    );
    let s = describe_path(&p, None, &limits(), &env).unwrap();
    assert_eq!(s.columns[0].missing, 1);
    let _ = std::fs::remove_dir_all(&dir);
}
