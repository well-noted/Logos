//! Split model code.
//!
//! A model's code can be divided into named sections, edited as if they were separate files.
//! The layout lives in the code itself, so the model still opens in NetLogo: either as
//! comment lines in the `.nlogox` `<code>` element,
//!
//! ```text
//! ; --- @logos:section setup ---
//! to setup
//!   ...
//! ```
//!
//! or as `.nls` files listed in `__includes`. [`sections`] and [`join`] are exact inverses:
//! joining the sections of any code gives back the same text, byte for byte. [`propose`] makes
//! a first division (declarations, setup, the rest, one section per breed); [`to_includes`]
//! and [`from_includes`] move sections out to `.nls` files and back.

use logos_syntax::{SyntaxKind, ast::SourceFile};

/// The tag that marks a section line.
pub const MARKER_TAG: &str = "@logos:section";

/// The name [`propose`] gives the section with the declarations.
pub const DECLARATIONS: &str = "declarations";

/// The comment line that starts section `name`, without a line ending.
pub fn marker_line(name: &str) -> String {
    format!("; --- {MARKER_TAG} {name} ---")
}

/// One section of a model's code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// Empty for the text before the first marker.
    pub name: String,
    /// The section's code, up to the next marker line.
    pub text: String,
    /// The marker line as written, with its line ending; `None` for the text before the first
    /// marker.
    pub marker: Option<String>,
}

impl Section {
    /// A new section with a marker line in the standard form.
    pub fn new(name: &str, text: impl Into<String>) -> Section {
        Section {
            name: name.to_owned(),
            text: text.into(),
            marker: Some(format!("{}\n", marker_line(name))),
        }
    }
}

/// The section name on a marker line, if `line` is one.
fn marker_name(line: &str) -> Option<String> {
    let t = line.trim();
    let rest = t.strip_prefix(';')?.trim_start_matches(';').trim();
    let rest = rest.strip_prefix("---").unwrap_or(rest).trim_start();
    let rest = rest.strip_prefix(MARKER_TAG)?;
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let name = rest.trim().trim_end_matches('-').trim();
    Some(name.to_owned())
}

/// True if the code has at least one section marker.
pub fn is_split(code: &str) -> bool {
    code.lines().any(|l| marker_name(l).is_some())
}

/// The code's sections, in order. Text before the first marker, if any, is a section with an
/// empty name and no marker; code with no markers is one such section.
pub fn sections(code: &str) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    let mut current = Section {
        name: String::new(),
        text: String::new(),
        marker: None,
    };
    for line in code.split_inclusive('\n') {
        if let Some(name) = marker_name(line) {
            if current.marker.is_some() || !current.text.is_empty() {
                out.push(current);
            }
            current = Section {
                name,
                text: String::new(),
                marker: Some(line.to_owned()),
            };
        } else {
            current.text.push_str(line);
        }
    }
    if current.marker.is_some() || !current.text.is_empty() || out.is_empty() {
        out.push(current);
    }
    out
}

/// The code the sections make: each marker line followed by its text.
pub fn join(sections: &[Section]) -> String {
    let mut out = String::new();
    for s in sections {
        if let Some(m) = &s.marker {
            out.push_str(m);
        }
        out.push_str(&s.text);
    }
    out
}

/// The code without its marker lines.
pub fn strip_markers(code: &str) -> String {
    sections(code).into_iter().map(|s| s.text).collect()
}

/// A problem with a division into sections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub section: String,
    pub message: String,
}

/// True if `name` can name a section, and so an `.nls` file: letters, digits, `-`, `_` and `.`,
/// not starting with `.`.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Section names that are empty, can't be file names, or are used twice.
pub fn check(sections: &[Section]) -> Vec<Problem> {
    let mut out = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for s in sections.iter().filter(|s| s.marker.is_some()) {
        if !valid_name(&s.name) {
            out.push(Problem {
                section: s.name.clone(),
                message: if s.name.is_empty() {
                    "A section needs a name.".into()
                } else {
                    "A section name can have only letters, digits, -, _ and . so it can be a file name.".into()
                },
            });
        }
        let lower = s.name.to_ascii_lowercase();
        if seen.contains(&lower) {
            out.push(Problem {
                section: s.name.clone(),
                message: "Two sections have this name.".into(),
            });
        }
        seen.push(lower);
    }
    out
}

/// A top-level item of the code with the text that goes with it: the comments and blank lines
/// before it, and the rest of its last line.
struct Chunk {
    text: String,
    kind: ChunkKind,
}

enum ChunkKind {
    Declaration,
    Procedure(String),
    Other,
}

fn chunks(code: &str) -> Vec<Chunk> {
    let parse = logos_syntax::parse(code);
    let file: SourceFile = parse.source_file();
    let names: Vec<(usize, String)> = file
        .procedures()
        .map(|p| {
            let name = p.name().map(|t| t.text().to_ascii_lowercase());
            (p.span().start, name.unwrap_or_default())
        })
        .collect();
    let mut items: Vec<(usize, usize, ChunkKind)> = Vec::new();
    for node in file.syntax().children() {
        let r = node.text_range();
        let (start, end) = (usize::from(r.start()), usize::from(r.end()));
        let kind = match node.kind() {
            SyntaxKind::DECLARATION => ChunkKind::Declaration,
            SyntaxKind::PROCEDURE => ChunkKind::Procedure(
                names
                    .iter()
                    .find(|(s, _)| *s == start)
                    .map(|(_, n)| n.clone())
                    .unwrap_or_default(),
            ),
            _ => ChunkKind::Other,
        };
        items.push((start, end, kind));
    }
    // Each chunk runs from the end of the previous item's last line to the end of its own.
    let line_end = |i: usize| code[i..].find('\n').map_or(code.len(), |n| i + n + 1);
    let mut out = Vec::new();
    let mut from = 0;
    let n = items.len();
    for (k, (_, end, kind)) in items.into_iter().enumerate() {
        let to = if k + 1 == n {
            code.len()
        } else {
            line_end(end).max(from)
        };
        out.push(Chunk {
            text: code[from..to].to_owned(),
            kind,
        });
        from = to;
    }
    if from < code.len() {
        out.push(Chunk {
            text: code[from..].to_owned(),
            kind: ChunkKind::Other,
        });
    }
    out
}

/// The section [`propose`] puts procedure `name` in: `setup` for setup and initialization
/// procedures, a breed's plural name for procedures named after the breed, otherwise `main`.
fn section_for(name: &str, breeds: &[(String, Option<String>)]) -> String {
    if name.starts_with("setup") || name.starts_with("init") {
        return "setup".into();
    }
    let words: Vec<&str> = name.split(['-', '_']).collect();
    for (plural, singular) in breeds {
        if words
            .iter()
            .any(|w| *w == plural || Some(*w) == singular.as_deref())
        {
            return plural.clone();
        }
    }
    "main".into()
}

/// A first division of the code: `declarations`, `setup`, `main`, then one section per breed
/// with the procedures named after it. Items keep their order within a section; the sections
/// together hold exactly the code's items, comments and blank lines. Markers already in the
/// code are dropped first.
pub fn propose(code: &str) -> Vec<Section> {
    let code = strip_markers(code);
    let mut structure = logos_syntax::Structure::default();
    structure.add(&logos_syntax::parse(&code).source_file());
    let breeds: Vec<(String, Option<String>)> = structure
        .breeds
        .iter()
        .map(|b| {
            (
                b.name.to_ascii_lowercase(),
                b.singular.as_ref().map(|s| s.to_ascii_lowercase()),
            )
        })
        .collect();
    let mut order: Vec<String> = vec![DECLARATIONS.into(), "setup".into(), "main".into()];
    order.extend(breeds.iter().map(|(p, _)| p.clone()));
    let mut texts: Vec<String> = vec![String::new(); order.len()];
    let mut last = 0;
    for c in chunks(&code) {
        let name = match &c.kind {
            ChunkKind::Declaration => DECLARATIONS.to_owned(),
            ChunkKind::Procedure(p) => section_for(p, &breeds),
            // Text after the last item stays with the item before it.
            ChunkKind::Other => order[last].clone(),
        };
        let i = order.iter().position(|o| *o == name).unwrap_or(2);
        texts[i].push_str(&c.text);
        last = i;
    }
    order
        .into_iter()
        .zip(texts)
        .filter(|(_, t)| !t.trim().is_empty())
        .map(|(name, mut text)| {
            if !text.ends_with('\n') {
                text.push('\n');
            }
            Section::new(&name, text)
        })
        .collect()
}

/// Code with some sections moved out to `.nls` files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Includes {
    /// The model's code: the sections that stay, with the new files in `__includes`.
    pub main: String,
    /// (path relative to the model, text) of each new file.
    pub files: Vec<(String, String)>,
}

fn has_declaration(text: &str) -> bool {
    chunks(text)
        .iter()
        .any(|c| matches!(c.kind, ChunkKind::Declaration))
}

/// The path of section `name`'s file: `<folder>/<name>.nls`.
pub fn file_of(folder: &str, name: &str) -> String {
    let folder = folder.trim_matches('/');
    if folder.is_empty() {
        format!("{name}.nls")
    } else {
        format!("{folder}/{name}.nls")
    }
}

/// Moves every named section without declarations to `<folder>/<name>.nls` and lists the files
/// in `__includes` (added to the existing one, or as a new first line). Sections with
/// declarations stay in the model's code, where NetLogo reads them.
pub fn to_includes(sections: &[Section], folder: &str) -> Result<Includes, Vec<Problem>> {
    let problems = check(sections);
    if !problems.is_empty() {
        return Err(problems);
    }
    let mut main = String::new();
    let mut files = Vec::new();
    for s in sections {
        if s.marker.is_none() || has_declaration(&s.text) {
            main.push_str(&s.text);
        } else {
            let text = s.text.trim_start_matches(['\n', '\r']);
            files.push((file_of(folder, &s.name), text.to_owned()));
        }
    }
    let names: Vec<String> = files.iter().map(|(p, _)| p.clone()).collect();
    Ok(Includes {
        main: add_includes(&main, &names),
        files,
    })
}

/// The `__includes` declaration's bracket span (from `[` to `]` inclusive) and its file names.
fn includes_list(code: &str) -> Option<(usize, usize, Vec<String>)> {
    let parse = logos_syntax::parse(code);
    let d = parse
        .source_file()
        .declarations()
        .find(|d| d.keyword_lower() == "__includes")?;
    let node = d.syntax();
    let list = node
        .children()
        .find(|n| n.kind() == SyntaxKind::NAME_LIST)?;
    let r = list.text_range();
    let names = d
        .names()
        .iter()
        .map(|t| t.text().trim_matches('"').to_owned())
        .collect();
    Some((usize::from(r.start()), usize::from(r.end()), names))
}

fn quote_list(names: &[String]) -> String {
    let inner: Vec<String> = names.iter().map(|n| format!("\"{n}\"")).collect();
    format!("[ {} ]", inner.join(" "))
}

/// The code with `files` added to its `__includes` (or a new `__includes` line at the top).
pub fn add_includes(code: &str, files: &[String]) -> String {
    if files.is_empty() {
        return code.to_owned();
    }
    match includes_list(code) {
        Some((start, end, mut names)) => {
            for f in files {
                if !names.iter().any(|n| n == f) {
                    names.push(f.clone());
                }
            }
            format!("{}{}{}", &code[..start], quote_list(&names), &code[end..])
        }
        None => format!("__includes {}\n{code}", quote_list(files)),
    }
}

/// The code with `files` taken out of its `__includes`; the declaration goes when it lists
/// nothing else.
pub fn remove_includes(code: &str, files: &[String]) -> String {
    let Some((start, end, names)) = includes_list(code) else {
        return code.to_owned();
    };
    let kept: Vec<String> = names.into_iter().filter(|n| !files.contains(n)).collect();
    if !kept.is_empty() {
        return format!("{}{}{}", &code[..start], quote_list(&kept), &code[end..]);
    }
    // Remove the whole declaration line.
    let line_start = code[..start].rfind('\n').map_or(0, |i| i + 1);
    let line_end = code[end..].find('\n').map_or(code.len(), |i| end + i + 1);
    let before = &code[line_start..start];
    let keyword_only = before.trim().eq_ignore_ascii_case("__includes");
    let rest_of_line = code[end..line_end].trim();
    if keyword_only && (rest_of_line.is_empty() || rest_of_line.starts_with(';')) {
        format!("{}{}", &code[..line_start], &code[line_end..])
    } else {
        let kw = code[..start]
            .to_ascii_lowercase()
            .rfind("__includes")
            .unwrap_or(start);
        format!("{}{}", &code[..kw], &code[end..])
    }
}

/// The inverse of [`to_includes`]: each file (path, text) comes back into the code as a section
/// named after the file, and leaves `__includes`.
pub fn from_includes(main: &str, files: &[(String, String)]) -> String {
    let paths: Vec<String> = files.iter().map(|(p, _)| p.clone()).collect();
    let mut out = remove_includes(main, &paths);
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    for (path, text) in files {
        let stem = path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .trim_end_matches(".nls");
        let mut text = text.clone();
        if !text.ends_with('\n') {
            text.push('\n');
        }
        out.push_str(&join(&[Section::new(stem, text)]));
    }
    out
}

/// The names of the procedures in `text`, lower case, in order.
pub fn procedures(text: &str) -> Vec<String> {
    chunks(text)
        .into_iter()
        .filter_map(|c| match c.kind {
            ChunkKind::Procedure(p) => Some(p),
            _ => None,
        })
        .collect()
}

/// The code with procedure `procedure` (and the comments before it) moved to the end of section
/// `to`, which is added at the end if there is none. `None` if no section has the procedure.
pub fn move_procedure(code: &str, procedure: &str, to: &str) -> Option<String> {
    let procedure = procedure.to_ascii_lowercase();
    let mut secs = sections(code);
    let (from, chunk) = secs.iter().enumerate().find_map(|(i, s)| {
        chunks(&s.text)
            .into_iter()
            .find(|c| matches!(&c.kind, ChunkKind::Procedure(p) if *p == procedure))
            .map(|c| (i, c.text))
    })?;
    if secs[from].name.eq_ignore_ascii_case(to) && secs[from].marker.is_some() {
        return Some(code.to_owned());
    }
    let at = secs[from].text.find(&chunk)?;
    secs[from].text.replace_range(at..at + chunk.len(), "");
    let mut moved = chunk.trim_start_matches(['\n', '\r']).to_owned();
    if !moved.ends_with('\n') {
        moved.push('\n');
    }
    match secs
        .iter_mut()
        .find(|s| s.marker.is_some() && s.name.eq_ignore_ascii_case(to))
    {
        Some(dest) => {
            if !dest.text.is_empty() && !dest.text.ends_with('\n') {
                dest.text.push('\n');
            }
            if !dest.text.trim().is_empty() {
                dest.text.push('\n');
            }
            dest.text.push_str(&moved);
        }
        None => {
            if let Some(last) = secs.last_mut()
                && !last.text.is_empty()
                && !last.text.ends_with('\n')
            {
                last.text.push('\n');
            }
            secs.push(Section::new(to, moved));
        }
    }
    Some(join(&secs))
}
