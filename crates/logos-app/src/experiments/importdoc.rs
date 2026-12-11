//! An assignment's instructions imported from Word (`.docx`) or PDF as Markdown, a
//! starting point the instructor then edits. Word keeps headings, bulleted and numbered lists,
//! bold, italic, links, tables and pictures; a PDF gives its text, as paragraphs, and its
//! pictures, without its layout. Nothing in either file is run or followed: macros, linked files
//! and embedded objects are left out. Pictures come back as bytes, which the caller saves
//! beside the model, and the Markdown names each by a placeholder (`{{picture:N}}`).

use std::collections::HashMap;
use std::io::{Cursor, Read};

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

/// The largest file imported, and the most a zip may expand to.
const LIMIT: u64 = 100 << 20;

/// Markdown with `{{picture:N}}` where picture `N` goes, and the pictures as (name, bytes).
#[derive(Debug, Default, PartialEq)]
pub struct Imported {
    pub markdown: String,
    pub pictures: Vec<(String, Vec<u8>)>,
}

/// The placeholder for picture `n`.
pub fn placeholder(n: usize) -> String {
    format!("{{{{picture:{n}}}}}")
}

fn zip_text(z: &mut zip::ZipArchive<Cursor<&[u8]>>, part: &str) -> Option<String> {
    let f = z.by_name(part).ok()?;
    let mut out = Vec::new();
    f.take(LIMIT + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= LIMIT).then(|| String::from_utf8_lossy(&out).into_owned())
}

fn zip_bytes(z: &mut zip::ZipArchive<Cursor<&[u8]>>, part: &str) -> Option<Vec<u8>> {
    let f = z.by_name(part).ok()?;
    let mut out = Vec::new();
    f.take(LIMIT + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= LIMIT).then_some(out)
}

fn attr(e: &BytesStart, key: &[u8]) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key)
        .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
}

/// A Word run property that is on: `<w:b/>`, or `<w:b w:val="true"/>`, not `w:val="0"`.
fn on(e: &BytesStart) -> bool {
    !matches!(
        attr(e, b"w:val").as_deref(),
        Some("0" | "false" | "off" | "none")
    )
}

/// The document's relationships: id to target, for links and pictures.
fn relationships(xml: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut r = Reader::from_str(xml);
    loop {
        match r.read_event() {
            Ok(Event::Empty(e) | Event::Start(e)) if e.local_name().as_ref() == b"Relationship" => {
                if let (Some(id), Some(target)) = (attr(&e, b"Id"), attr(&e, b"Target")) {
                    out.insert(id, target);
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

/// The picture a drawing's `a:blip` names (or, in older documents, a VML `v:imagedata`), read
/// from the package through the part's relationships, with its file name.
fn blip_picture(
    z: &mut zip::ZipArchive<Cursor<&[u8]>>,
    rels: &HashMap<String, String>,
    e: &BytesStart,
) -> Option<(String, Vec<u8>)> {
    let id = attr(e, b"r:embed").or_else(|| attr(e, b"r:id"))?;
    let target = rels.get(&id)?;
    let part = format!(
        "word/{}",
        target.trim_start_matches("./").trim_start_matches('/')
    );
    let bytes = zip_bytes(z, &part)?;
    let name = target.rsplit('/').next().unwrap_or("picture").to_owned();
    Some((name, bytes))
}

/// Whether `e` names a picture: a drawing's `a:blip`, or VML's `v:imagedata`.
fn is_picture(e: &BytesStart) -> bool {
    matches!(e.name().as_ref(), b"a:blip" | b"v:imagedata")
}

/// The pictures in the document's headers (`which` is "header") or footers ("footer"), such as a
/// course logo Word shows on every page, each once.
fn part_pictures(z: &mut zip::ZipArchive<Cursor<&[u8]>>, which: &str) -> Vec<(String, Vec<u8>)> {
    let mut parts: Vec<String> = z
        .file_names()
        .filter_map(|n| n.ok().map(|n| n.into_owned()))
        .filter(|n| {
            n.strip_prefix("word/")
                .and_then(|r| r.strip_prefix(which))
                .is_some_and(|r| r.ends_with(".xml") && !r.contains('/'))
        })
        .collect();
    parts.sort();
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    for part in parts {
        let Some(xml) = zip_text(z, &part) else {
            continue;
        };
        let file = part.trim_start_matches("word/");
        let rels = zip_text(z, &format!("word/_rels/{file}.rels"))
            .map(|x| relationships(&x))
            .unwrap_or_default();
        let mut r = Reader::from_str(&xml);
        // Word's fallback for older readers repeats the picture.
        let mut fallback = 0usize;
        loop {
            match r.read_event() {
                Ok(Event::Start(e)) if e.name().as_ref() == b"mc:Fallback" => fallback += 1,
                Ok(Event::End(e)) if e.name().as_ref() == b"mc:Fallback" => {
                    fallback = fallback.saturating_sub(1)
                }
                Ok(Event::Start(e) | Event::Empty(e)) if fallback == 0 && is_picture(&e) => {
                    if let Some(p) = blip_picture(z, &rels, &e)
                        && !out.iter().any(|(n, _)| *n == p.0)
                    {
                        out.push(p);
                    }
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
        }
    }
    out
}

/// Which numbered lists count (`decimal`, `lowerLetter`, ...) rather than show bullets: by
/// list id and level.
fn numbering(xml: &str) -> HashMap<(String, String), bool> {
    let mut abstract_levels: HashMap<(String, String), bool> = HashMap::new();
    let mut num_to_abstract: HashMap<String, String> = HashMap::new();
    let mut r = Reader::from_str(xml);
    let (mut abs, mut lvl, mut num) = (None::<String>, None::<String>, None::<String>);
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                b"w:abstractNum" => abs = attr(&e, b"w:abstractNumId"),
                b"w:lvl" => lvl = attr(&e, b"w:ilvl"),
                b"w:num" => num = attr(&e, b"w:numId"),
                _ => {}
            },
            Ok(Event::Empty(e)) => match e.name().as_ref() {
                b"w:numFmt" => {
                    if let (Some(a), Some(l), Some(f)) = (&abs, &lvl, attr(&e, b"w:val")) {
                        abstract_levels
                            .insert((a.clone(), l.clone()), f != "bullet" && f != "none");
                    }
                }
                b"w:abstractNumId" => {
                    if let (Some(n), Some(a)) = (&num, attr(&e, b"w:val")) {
                        num_to_abstract.insert(n.clone(), a);
                    }
                }
                _ => {}
            },
            Ok(Event::End(e)) => match e.name().as_ref() {
                b"w:abstractNum" => abs = None,
                b"w:lvl" => lvl = None,
                b"w:num" => num = None,
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    let mut out = HashMap::new();
    for (n, a) in num_to_abstract {
        for ((aa, l), ordered) in &abstract_levels {
            if *aa == a {
                out.insert((n.clone(), l.clone()), *ordered);
            }
        }
    }
    out
}

/// Escapes what Markdown would read as formatting in plain text from a document.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if "\\`*_[]<>".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A paragraph being built: its heading level and list place.
#[derive(Default)]
struct Para {
    heading: Option<usize>,
    list: Option<(String, String)>,
    /// Its left indent (`w:ind w:left`), in twentieths of a point.
    indent: u32,
}

/// A paragraph lettered by hand, "(a) Set the sliders", as its text without the letter.
fn lettered(text: &str) -> Option<&str> {
    let t = text.trim_start();
    let rest = t.strip_prefix('(').unwrap_or(t);
    let mut chars = rest.chars();
    let letter = chars.next()?;
    let after = chars.as_str();
    if !letter.is_ascii_lowercase() {
        return None;
    }
    let after = after.strip_prefix(')').or_else(|| {
        (!t.starts_with('('))
            .then(|| after.strip_prefix('.'))
            .flatten()
    })?;
    after.starts_with([' ', '\t']).then(|| after.trim_start())
}

/// Runs with the same formatting are written together, so `**a****b**` reads `**ab**`.
#[derive(Default)]
struct Runs {
    out: String,
    pending: String,
    style: (bool, bool),
}

impl Runs {
    fn push(&mut self, text: &str, bold: bool, italic: bool) {
        if text.is_empty() {
            return;
        }
        if (bold, italic) != self.style {
            self.flush();
            self.style = (bold, italic);
        }
        self.pending.push_str(&escape(text));
    }

    fn raw(&mut self, md: &str) {
        self.flush();
        self.out.push_str(md);
    }

    fn flush(&mut self) {
        let t = std::mem::take(&mut self.pending);
        if t.is_empty() {
            return;
        }
        // Spaces stay outside the marks, which Markdown needs.
        let core = t.trim();
        let (lead, trail) = (
            &t[..t.len() - t.trim_start().len()],
            &t[t.trim_end().len()..],
        );
        let mark = match self.style {
            (true, true) => "***",
            (true, false) => "**",
            (false, true) => "_",
            (false, false) => "",
        };
        // A mark around punctuation alone ("times**.**", Word's bold full stop) isn't emphasis in
        // Markdown and shows its asterisks, so it stays plain.
        if core.is_empty() || mark.is_empty() || !core.chars().any(char::is_alphanumeric) {
            self.out.push_str(&t);
        } else {
            self.out
                .push_str(&format!("{lead}{mark}{core}{mark}{trail}"));
        }
    }

    fn take(&mut self) -> String {
        self.flush();
        std::mem::take(&mut self.out)
    }
}

/// A heading level from a Word paragraph style: `Heading1` to `Heading6`, `Title`.
fn heading_of(style: &str) -> Option<usize> {
    let s = style.to_ascii_lowercase().replace(' ', "");
    if s == "title" {
        return Some(1);
    }
    s.strip_prefix("heading")
        .and_then(|n| n.parse::<usize>().ok())
        .map(|n| n.clamp(1, 6))
}

/// A Word document as Markdown.
pub fn from_docx(bytes: &[u8]) -> Result<Imported, String> {
    if bytes.len() as u64 > LIMIT {
        return Err("the document is larger than 100 MB".into());
    }
    let mut z = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| format!("it isn't a Word document (.docx): {e}"))?;
    let doc = zip_text(&mut z, "word/document.xml")
        .ok_or("it isn't a Word document (.docx): it has no word/document.xml")?;
    let rels = zip_text(&mut z, "word/_rels/document.xml.rels")
        .map(|x| relationships(&x))
        .unwrap_or_default();
    let lists = zip_text(&mut z, "word/numbering.xml")
        .map(|x| numbering(&x))
        .unwrap_or_default();

    let mut out = String::new();
    let mut pictures: Vec<(String, Vec<u8>)> = Vec::new();
    let mut para = Para::default();
    let mut runs = Runs::default();
    let (mut bold, mut italic, mut in_text, mut in_rpr) = (false, false, false, false);
    let mut link: Option<(String, Runs)> = None;
    // A list paragraph's id and level, which Word writes in either order.
    let (mut num_id, mut ilvl): (Option<String>, Option<String>) = (None, None);
    // Tables: rows of cells of text, innermost last.
    let mut tables: Vec<Vec<Vec<String>>> = Vec::new();
    let mut counters: HashMap<(String, String), usize> = HashMap::new();
    let mut last_was_list = false;
    // The list item paragraphs indented under it belong to: the indent of its text, and how
    // many lettered lines ("(a) ...") it has had.
    let mut item: Option<(String, usize)> = None;
    // A list starts at the left, whatever Word's level, and a deeper item needs its parent just
    // before it, or the Markdown would read it as code: the levels the list is moved left by,
    // and the last item's depth.
    let (mut shift, mut last_depth) = (0usize, 0usize);
    // Inside Word's fallback for older readers, which repeats a picture.
    let mut fallback = 0usize;

    let mut r = Reader::from_str(&doc);
    loop {
        let ev = r
            .read_event()
            .map_err(|e| format!("the document can't be read: {e}"))?;
        match ev {
            Event::Start(e) | Event::Empty(e) if fallback == 0 && is_picture(&e) => {
                if let Some(p) = blip_picture(&mut z, &rels, &e) {
                    pictures.push(p);
                    runs.raw(&placeholder(pictures.len() - 1));
                }
            }
            Event::Start(e) => match e.name().as_ref() {
                b"mc:Fallback" => fallback += 1,
                b"w:p" => {
                    para = Para::default();
                    runs = Runs::default();
                }
                b"w:r" => {
                    bold = false;
                    italic = false;
                }
                b"w:rPr" => in_rpr = true,
                b"w:t" => in_text = true,
                b"w:hyperlink" => {
                    let url = attr(&e, b"r:id").and_then(|id| rels.get(&id).cloned());
                    link = url.map(|u| (u, Runs::default()));
                }
                b"w:numPr" => {
                    num_id = None;
                    ilvl = None;
                }
                b"w:tbl" => tables.push(Vec::new()),
                b"w:tr" => {
                    if let Some(t) = tables.last_mut() {
                        t.push(Vec::new());
                    }
                }
                b"w:tc" => {
                    if let Some(row) = tables.last_mut().and_then(|t| t.last_mut()) {
                        row.push(String::new());
                    }
                }
                _ => {}
            },
            Event::Empty(e) => match e.name().as_ref() {
                b"w:pStyle" => para.heading = attr(&e, b"w:val").and_then(|v| heading_of(&v)),
                b"w:ind" => {
                    para.indent = attr(&e, b"w:left")
                        .or_else(|| attr(&e, b"w:start"))
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0)
                }
                b"w:b" if in_rpr => bold = on(&e),
                b"w:i" if in_rpr => italic = on(&e),
                b"w:numId" => num_id = attr(&e, b"w:val"),
                b"w:ilvl" => ilvl = attr(&e, b"w:val"),
                b"w:tab" => runs.push("\t", false, false),
                b"w:br" | b"w:cr" => runs.raw("  \n"),
                _ => {}
            },
            Event::Text(t) if in_text => {
                let s = t.decode().map_err(|e| e.to_string())?;
                let s = quick_xml::escape::unescape(&s).map_err(|e| e.to_string())?;
                match &mut link {
                    Some((_, lr)) => lr.push(&s, bold, italic),
                    None => runs.push(&s, bold, italic),
                }
            }
            Event::GeneralRef(e) if in_text => {
                let s = String::from_utf8_lossy(e.as_ref()).into_owned();
                let s = quick_xml::escape::unescape(&format!("&{s};"))
                    .unwrap_or_default()
                    .into_owned();
                match &mut link {
                    Some((_, lr)) => lr.push(&s, bold, italic),
                    None => runs.push(&s, bold, italic),
                }
            }
            Event::End(e) => match e.name().as_ref() {
                b"mc:Fallback" => fallback = fallback.saturating_sub(1),
                b"w:t" => in_text = false,
                b"w:rPr" => in_rpr = false,
                b"w:numPr" => {
                    para.list = Some((
                        num_id.take().unwrap_or_default(),
                        ilvl.take().unwrap_or_else(|| "0".into()),
                    ));
                }
                b"w:hyperlink" => {
                    if let Some((url, mut lr)) = link.take() {
                        let text = lr.take();
                        let safe = url.starts_with("http://")
                            || url.starts_with("https://")
                            || url.starts_with("mailto:");
                        if safe {
                            runs.raw(&format!(
                                "[{}]({})",
                                if text.trim().is_empty() { &url } else { &text },
                                url.replace(' ', "%20").replace(')', "%29")
                            ));
                        } else {
                            runs.raw(&text);
                        }
                    }
                }
                b"w:p" => {
                    let text = runs.take().trim_end().to_owned();
                    if let Some(row) = tables.last_mut().and_then(|t| t.last_mut()) {
                        if let Some(cell) = row.last_mut() {
                            if !cell.is_empty() && !text.is_empty() {
                                cell.push(' ');
                            }
                            cell.push_str(text.trim());
                        }
                        continue;
                    }
                    if text.is_empty() {
                        continue;
                    }
                    let list = para.list.take().filter(|(n, _)| !n.is_empty() && n != "0");
                    // Under a list item, an indented paragraph (or a picture alone) is the
                    // item's: a lettered one is a nested list, the rest its paragraphs.
                    let picture_only = text
                        .split_whitespace()
                        .all(|w| w.starts_with("{{picture:") && w.ends_with("}}"));
                    if para.heading.is_none()
                        && list.is_none()
                        && let Some((pad, letters)) = &mut item
                        && (para.indent > 0 || picture_only)
                    {
                        if let Some(rest) = lettered(&text) {
                            if *letters == 0 && !last_was_list {
                                out.push('\n');
                            }
                            *letters += 1;
                            out.push_str(&format!("{pad}{letters}. {rest}\n"));
                            last_was_list = true;
                        } else {
                            if last_was_list {
                                out.push('\n');
                            }
                            out.push_str(&format!("{pad}{}\n\n", text.trim_start()));
                            last_was_list = false;
                        }
                        continue;
                    }
                    item = None;
                    match (para.heading, list) {
                        (Some(level), _) => {
                            if last_was_list {
                                out.push('\n');
                            }
                            out.push_str(&format!("{} {}\n\n", "#".repeat(level), text));
                            last_was_list = false;
                        }
                        (None, Some((n, l))) => {
                            let level = l.parse::<usize>().unwrap_or(0);
                            if !last_was_list || level < shift {
                                shift = level;
                            }
                            let depth =
                                (level - shift).min(if last_was_list { last_depth + 1 } else { 0 });
                            last_depth = depth;
                            let text = text.trim_start();
                            let ordered = *lists.get(&(n.clone(), l.clone())).unwrap_or(&false);
                            let marker = if ordered {
                                let c = counters.entry((n, l)).or_insert(0);
                                *c += 1;
                                format!("{c}.")
                            } else {
                                "-".into()
                            };
                            let lead = format!("{}{marker} ", "   ".repeat(depth));
                            out.push_str(&format!("{lead}{text}\n"));
                            item = Some((" ".repeat(lead.chars().count()), 0));
                            last_was_list = true;
                        }
                        (None, None) => {
                            if last_was_list {
                                out.push('\n');
                            }
                            // Word's indent (tabs) would make the Markdown read it as code.
                            out.push_str(text.trim_start());
                            out.push_str("\n\n");
                            last_was_list = false;
                        }
                    }
                }
                b"w:tbl" => {
                    let Some(rows) = tables.pop() else { continue };
                    if tables.is_empty() {
                        item = None;
                    }
                    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
                    if width == 0 {
                        continue;
                    }
                    let line = |r: &[String]| {
                        let mut cells: Vec<String> =
                            r.iter().map(|c| c.replace('|', "\\|")).collect();
                        cells.resize(width, String::new());
                        format!("| {} |", cells.join(" | "))
                    };
                    let mut md = String::new();
                    for (i, row) in rows.iter().enumerate() {
                        md.push_str(&line(row));
                        md.push('\n');
                        if i == 0 {
                            md.push_str(&format!("|{}\n", " --- |".repeat(width)));
                        }
                    }
                    if let Some(cell) = tables
                        .last_mut()
                        .and_then(|t| t.last_mut())
                        .and_then(|r| r.last_mut())
                    {
                        cell.push_str(&md.replace('\n', " "));
                    } else {
                        if last_was_list {
                            out.push('\n');
                        }
                        out.push_str(&md);
                        out.push('\n');
                        last_was_list = false;
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    // A header's pictures go first, a footer's last.
    let mut markdown = String::new();
    for p in part_pictures(&mut z, "header") {
        pictures.push(p);
        markdown.push_str(&format!("{}\n\n", placeholder(pictures.len() - 1)));
    }
    markdown.push_str(out.trim_end());
    for p in part_pictures(&mut z, "footer") {
        pictures.push(p);
        markdown.push_str(&format!("\n\n{}", placeholder(pictures.len() - 1)));
    }
    Ok(Imported {
        markdown: markdown.trim_start().to_owned() + "\n",
        pictures,
    })
}

/// A PDF's text as paragraphs, page by page, with each page's pictures after its text. Its
/// layout (columns, tables, spacing, fonts) is lost.
pub fn from_pdf(bytes: &[u8]) -> Result<Imported, String> {
    if bytes.len() as u64 > LIMIT {
        return Err("the PDF is larger than 100 MB".into());
    }
    if !bytes.windows(4).take(1024).any(|w| w == b"%PDF") {
        return Err("it isn't a PDF file".into());
    }
    let doc = pdf_extract::Document::load_mem(bytes)
        .map_err(|e| format!("the PDF can't be read: {e}"))?;
    if doc.is_encrypted() {
        return Err("the PDF is encrypted with a password".into());
    }
    let texts = pdf_extract::extract_text_from_mem_by_pages(bytes)
        .map_err(|e| format!("the PDF's text can't be read: {e}"))?;
    let mut out = String::new();
    let mut pictures: Vec<(String, Vec<u8>)> = Vec::new();
    for (i, (_, page)) in doc.get_pages().into_iter().enumerate() {
        if let Some(text) = texts.get(i) {
            out.push_str(&paragraphs(text));
        }
        for (k, img) in doc
            .get_page_images(page)
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            if let Some((ext, data)) = picture(&doc, img) {
                pictures.push((format!("page {} picture {}.{ext}", i + 1, k + 1), data));
                out.push_str(&placeholder(pictures.len() - 1));
                out.push_str("\n\n");
            }
        }
    }
    Ok(Imported {
        markdown: out.trim_end().to_owned() + "\n",
        pictures,
    })
}

/// A page's text as Markdown paragraphs: lines kept together, blank lines between paragraphs,
/// the page number lines and the characters Markdown would read as formatting escaped.
fn paragraphs(text: &str) -> String {
    let mut out = String::new();
    let mut para: Vec<String> = Vec::new();
    let flush = |para: &mut Vec<String>, out: &mut String| {
        if !para.is_empty() {
            out.push_str(&para.join("\n"));
            out.push_str("\n\n");
            para.clear();
        }
    };
    for line in text.lines() {
        let l = line.trim();
        // A line with only a number is the page number.
        if l.is_empty() || l.chars().all(|c| c.is_ascii_digit()) {
            flush(&mut para, &mut out);
            continue;
        }
        para.push(escape(l));
    }
    flush(&mut para, &mut out);
    out
}

/// A PDF picture as a file: a JPEG as it is stored, an 8-bit RGB or grey one as a JPEG; others
/// (masks, indexed colors, JPEG 2000) are left out.
fn picture(
    doc: &pdf_extract::Document,
    img: &pdf_extract::xobject::PdfImage,
) -> Option<(&'static str, Vec<u8>)> {
    let filters = img.filters.clone().unwrap_or_default();
    if filters.iter().any(|f| f == "DCTDecode") {
        return Some(("jpg", img.content.to_vec()));
    }
    if img.bits_per_component != Some(8) || img.width <= 0 || img.height <= 0 {
        return None;
    }
    let stream = doc.get_object(img.id).ok()?.as_stream().ok()?;
    let raw = stream.decompressed_content().ok()?;
    let (w, h) = (img.width as u32, img.height as u32);
    let rgb = match img.color_space.as_deref() {
        Some("DeviceRGB") if raw.len() >= (w * h * 3) as usize => {
            image::RgbImage::from_raw(w, h, raw[..(w * h * 3) as usize].to_vec())?
        }
        Some("DeviceGray") if raw.len() >= (w * h) as usize => image::DynamicImage::ImageLuma8(
            image::GrayImage::from_raw(w, h, raw[..(w * h) as usize].to_vec())?,
        )
        .to_rgb8(),
        _ => return None,
    };
    let mut jpg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 90)
        .encode_image(&rgb)
        .ok()?;
    Some(("jpg", jpg))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn docx(document: &str, rels: &str, numbering: &str, media: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default();
            w.start_file("word/document.xml", o).unwrap();
            w.write_all(document.as_bytes()).unwrap();
            w.start_file("word/_rels/document.xml.rels", o).unwrap();
            w.write_all(rels.as_bytes()).unwrap();
            w.start_file("word/numbering.xml", o).unwrap();
            w.write_all(numbering.as_bytes()).unwrap();
            for (name, bytes) in media {
                w.start_file(format!("word/media/{name}"), o).unwrap();
                w.write_all(bytes).unwrap();
            }
            w.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn a_bold_full_stop_stays_plain() {
        let document = r#"<w:document xmlns:w="w"><w:body>
<w:p><w:r><w:t xml:space="preserve">run it 4 times</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>.</w:t></w:r><w:r><w:t xml:space="preserve"> Each run</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>),</w:t></w:r></w:p>
</w:body></w:document>"#;
        let md = from_docx(&docx(
            document,
            "<Relationships/>",
            "<w:numbering xmlns:w=\"w\"/>",
            &[],
        ))
        .unwrap()
        .markdown;
        assert!(md.contains("run it 4 times. Each run),"), "{md}");
    }

    /// The Markdown of the Word document `LOGOS_DOCX` names, printed: for checking the
    /// assignment rules against a real document (`--ignored --nocapture`).
    #[test]
    #[ignore]
    fn print_a_word_document() {
        let Ok(path) = std::env::var("LOGOS_DOCX") else {
            return;
        };
        println!(
            "{}",
            from_docx(&std::fs::read(path).unwrap()).unwrap().markdown
        );
    }

    #[test]
    fn word_keeps_headings_lists_emphasis_links_tables_and_pictures() {
        let document = r#"<w:document xmlns:w="w" xmlns:r="r" xmlns:a="a"><w:body>
<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Patch Choice</w:t></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">Set the </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>sliders</w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t xml:space="preserve"> first</w:t></w:r><w:r><w:t>, then *run* it.</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Press setup</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Press run</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>a bullet</w:t></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">See </w:t></w:r><w:hyperlink r:id="rId9"><w:r><w:t>NetLogo</w:t></w:r></w:hyperlink><w:hyperlink r:id="rId8"><w:r><w:t> here</w:t></w:r></w:hyperlink></w:p>
<w:p><w:r><w:t xml:space="preserve">	Indented:</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="2"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t xml:space="preserve">		Perform it again</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="2"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>and again</w:t></w:r></w:p>
<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Name</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Value</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p><w:r><w:t>search-cost</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>3</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:p><w:r><w:drawing><a:blip r:embed="rId7"/></w:drawing></w:r></w:p>
</w:body></w:document>"#;
        let rels = r#"<Relationships><Relationship Id="rId7" Type="image" Target="media/image1.png"/><Relationship Id="rId8" Type="hyperlink" Target="javascript:alert(1)" TargetMode="External"/><Relationship Id="rId9" Type="hyperlink" Target="https://ccl.northwestern.edu/netlogo/" TargetMode="External"/></Relationships>"#;
        let numbering = r#"<w:numbering xmlns:w="w"><w:abstractNum w:abstractNumId="10"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum><w:abstractNum w:abstractNumId="11"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="10"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="11"/></w:num></w:numbering>"#;
        let got = from_docx(&docx(
            document,
            rels,
            numbering,
            &[("image1.png", b"PNGDATA")],
        ))
        .unwrap();
        let md = &got.markdown;
        assert!(md.starts_with("# Patch Choice\n\n"), "{md}");
        assert!(
            md.contains("Set the **sliders** _first_, then \\*run\\* it.\n\n"),
            "{md}"
        );
        assert!(
            md.contains("1. Press setup\n2. Press run\n- a bullet\n"),
            "{md}"
        );
        assert!(
            md.contains("See [NetLogo](https://ccl.northwestern.edu/netlogo/) here"),
            "{md}"
        );
        assert!(!md.contains("javascript"), "{md}");
        // Neither Word's indent nor a deeper item without its parent just before it turns into
        // code.
        assert!(
            md.contains("here\n\nIndented:\n\n- Perform it again\n- and again\n"),
            "{md}"
        );
        assert!(
            md.contains("| Name | Value |\n| --- | --- |\n| search-cost | 3 |"),
            "{md}"
        );
        assert!(md.contains(&placeholder(0)), "{md}");
        assert_eq!(
            got.pictures,
            [("image1.png".to_owned(), b"PNGDATA".to_vec())]
        );
        assert!(from_docx(b"not a zip").is_err());
    }

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default();
            for (name, bytes) in files {
                w.start_file(*name, o).unwrap();
                w.write_all(bytes).unwrap();
            }
            w.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn paragraphs_indented_under_a_list_item_are_its_own() {
        // As a typical assignment template has it: item 1 a real list item; "(a)" to "(d)" plain paragraphs
        // indented under it, then a picture and indented paragraphs; item 2 continues.
        let item = |text: &str| {
            format!(
                r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="4"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
            )
        };
        let indented = |left: u32, text: &str| {
            format!(
                r#"<w:p><w:pPr><w:ind w:left="{left}"/></w:pPr><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#
            )
        };
        let document = format!(
            r#"<w:document xmlns:w="w" xmlns:r="r" xmlns:a="a"><w:body>{}{}{}{}{}<w:p><w:r><w:drawing><a:blip r:embed="rId7"/></w:drawing></w:r></w:p>{}{}{}<w:p><w:r><w:t>After</w:t></w:r></w:p></w:body></w:document>"#,
            item("Run the model:"),
            indented(740, "(a) Set the sliders."),
            indented(740, ""),
            indented(740, "(b) Press setup."),
            indented(740, "c) Press run."),
            indented(720, "Optionally, set max-ticks."),
            indented(720, "NOTE: every time."),
            item("Run both parts."),
        );
        let rels = r#"<Relationships><Relationship Id="rId7" Type="image" Target="media/image1.png"/></Relationships>"#;
        let numbering = r#"<w:numbering xmlns:w="w"><w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum><w:num w:numId="4"><w:abstractNumId w:val="1"/></w:num></w:numbering>"#;
        let got = from_docx(&docx(&document, rels, numbering, &[("image1.png", b"PNG")])).unwrap();
        assert_eq!(
            got.markdown,
            format!(
                "1. Run the model:\n   1. Set the sliders.\n   2. Press setup.\n   3. Press run.\n\n   {}\n\n   Optionally, set max-ticks.\n\n   NOTE: every time.\n\n2. Run both parts.\n\nAfter\n",
                placeholder(0)
            )
        );
        assert_eq!(lettered("(a) Set"), Some("Set"));
        assert_eq!(lettered("b. Press"), Some("Press"));
        assert_eq!(lettered("(B) No"), None);
        assert_eq!(lettered("a word"), None);
    }

    #[test]
    fn anchored_pictures_and_those_in_headers_and_footers_come_in() {
        // A floating (anchored) picture whose a:blip has children, and a copy of it in Word's
        // fallback for older readers, which must not come in twice.
        let document = r#"<w:document xmlns:w="w" xmlns:r="r" xmlns:a="a" xmlns:wp="wp" xmlns:mc="mc" xmlns:v="v"><w:body>
<w:p><w:r><w:t>Before</w:t></w:r></w:p>
<w:p><w:r><mc:AlternateContent><mc:Choice><w:drawing><wp:anchor><a:graphic><a:blip r:embed="rId7"><a:extLst><a:ext uri="x"/></a:extLst></a:blip></a:graphic></wp:anchor></w:drawing></mc:Choice><mc:Fallback><w:pict><v:imagedata r:id="rId7"/></w:pict></mc:Fallback></mc:AlternateContent></w:r></w:p>
<w:p><w:r><w:t>After</w:t></w:r></w:p>
</w:body></w:document>"#;
        let rels = r#"<Relationships><Relationship Id="rId7" Type="image" Target="media/image1.png"/></Relationships>"#;
        // The header's picture is inline (an empty a:blip), through the header's own rels; the
        // footer holds one too, and a second header repeats the first header's.
        let header = r#"<w:hdr xmlns:w="w" xmlns:r="r" xmlns:a="a"><w:p><w:r><w:drawing><a:blip r:embed="rId1"/></w:drawing></w:r></w:p></w:hdr>"#;
        let header_rels = r#"<Relationships><Relationship Id="rId1" Type="image" Target="media/image2.jpeg"/></Relationships>"#;
        let footer = r#"<w:ftr xmlns:w="w" xmlns:r="r" xmlns:a="a"><w:p><w:r><w:drawing><a:blip r:embed="rId1"></a:blip></w:drawing></w:r></w:p></w:ftr>"#;
        let footer_rels = r#"<Relationships><Relationship Id="rId1" Type="image" Target="media/image3.png"/></Relationships>"#;
        let got = from_docx(&zip_of(&[
            ("word/document.xml", document.as_bytes()),
            ("word/_rels/document.xml.rels", rels.as_bytes()),
            ("word/header1.xml", header.as_bytes()),
            ("word/_rels/header1.xml.rels", header_rels.as_bytes()),
            ("word/header2.xml", header.as_bytes()),
            ("word/_rels/header2.xml.rels", header_rels.as_bytes()),
            ("word/footer1.xml", footer.as_bytes()),
            ("word/_rels/footer1.xml.rels", footer_rels.as_bytes()),
            ("word/media/image1.png", b"BODY"),
            ("word/media/image2.jpeg", b"HEADER"),
            ("word/media/image3.png", b"FOOTER"),
        ]))
        .unwrap();
        assert_eq!(
            got.markdown,
            format!(
                "{}\n\nBefore\n\n{}\n\nAfter\n\n{}\n",
                placeholder(1),
                placeholder(0),
                placeholder(2)
            )
        );
        let names: Vec<(&str, &[u8])> = got
            .pictures
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_slice()))
            .collect();
        assert_eq!(
            names,
            [
                ("image1.png", &b"BODY"[..]),
                ("image2.jpeg", &b"HEADER"[..]),
                ("image3.png", &b"FOOTER"[..])
            ]
        );
    }

    #[test]
    fn a_pdfs_text_becomes_paragraphs() {
        assert_eq!(
            paragraphs("Overview\nComplete the template.\n\n3\n\nNote: *bold*\n"),
            "Overview\nComplete the template.\n\nNote: \\*bold\\*\n\n"
        );
        assert!(from_pdf(b"hello").is_err());
    }
}
