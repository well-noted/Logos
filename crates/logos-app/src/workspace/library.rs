//! The Models Library browser: NetLogo's own library, read at run time
//! from the user's NetLogo install, as NetLogo's Models Library dialog shows it. Each model's
//! picture is the `.png` beside it, and its description the first section of its Info tab
//! ("WHAT IS IT?"). Nothing of the library is copied into Logos.
//!
//! The index (every model's place in the tree and the first paragraph of its description, for
//! search) is made once for each install's version and kept in the app's data folder. It comes
//! from the library's own `index.conf` where it has the model, else from the model's Info tab.
//!
//! Logos's own models (the showcase models it ships) are the library's other source, listed by
//! `library.toml` in their folder and opened as the user's own copy (`logos_index`, `logos_copy`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde::{Deserialize, Serialize};

use crate::session::{AppError, AppResult};

/// Bumped when the index's shape changes, so an index kept in the old shape is made again.
const INDEX_FORMAT: u32 = 1;

/// The library's top folders in the order NetLogo's dialog lists them; any others follow.
const SECTIONS: &[&str] = &[
    "Sample Models",
    "Curricular Models",
    "Code Examples",
    "HubNet Activities",
    "IABM Textbook",
    "Alternative Visualizations",
];

/// One model in the library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryModel {
    /// The model's name: its file name without `.nlogox`.
    pub name: String,
    /// Its path inside the library's folder, with `/` between folders.
    pub path: String,
    /// The first paragraph of its description, as plain text.
    pub summary: String,
    /// Whether the library has its picture.
    pub picture: bool,
}

/// The library of one NetLogo install.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryIndex {
    pub format: u32,
    /// The install's NetLogo version, which the kept index is for.
    pub version: String,
    /// The library's folder.
    pub dir: PathBuf,
    /// The top folders, in NetLogo's order.
    pub sections: Vec<String>,
    /// Every model, in tree order: folders before models, by name.
    pub models: Vec<LibraryModel>,
}

/// One model's picture and description, read when it is chosen.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryEntry {
    /// The picture as a `data:` address, when the library has it.
    pub picture: Option<String>,
    /// The Info tab's first section, as Markdown, without its heading.
    pub description: String,
    /// The model's file.
    pub file: PathBuf,
}

/// The library in `dir` (NetLogo's `models` folder) of NetLogo `version`: the index kept in
/// `cache_dir` for that version and folder, else one made now and kept there.
pub fn index(dir: &Path, version: &str, cache_dir: &Path) -> AppResult<LibraryIndex> {
    if !dir.is_dir() {
        return Err(AppError::new(format!(
            "NetLogo's Models Library isn't at {}.",
            dir.display()
        )));
    }
    let kept = cache_dir.join(format!("models-library-{}.json", file_safe(version)));
    if let Ok(text) = std::fs::read_to_string(&kept)
        && let Ok(index) = serde_json::from_str::<LibraryIndex>(&text)
        && index.format == INDEX_FORMAT
        && index.version == version
        && index.dir == dir
    {
        return Ok(index);
    }
    let index = make_index(dir, version);
    if std::fs::create_dir_all(cache_dir).is_ok()
        && let Ok(text) = serde_json::to_string(&index)
    {
        let _ = std::fs::write(&kept, text);
    }
    Ok(index)
}

/// Reads the library's folder: every `.nlogox` under it, except NetLogo 3D's models.
pub fn make_index(dir: &Path, version: &str) -> LibraryIndex {
    let summaries = index_conf(dir);
    let mut models = Vec::new();
    walk(dir, dir, &summaries, &mut models);
    let mut sections: Vec<String> = Vec::new();
    for m in &models {
        let top = m.path.split('/').next().unwrap_or_default().to_owned();
        if !sections.contains(&top) {
            sections.push(top);
        }
    }
    let rank = |s: &str| {
        SECTIONS
            .iter()
            .position(|x| *x == s)
            .unwrap_or(SECTIONS.len())
    };
    sections.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| by_name(a, b)));
    models.sort_by(|a, b| {
        let (ta, tb) = (
            a.path.split('/').next().unwrap_or_default(),
            b.path.split('/').next().unwrap_or_default(),
        );
        rank(ta)
            .cmp(&rank(tb))
            .then_with(|| tree_order(&a.path, &b.path))
    });
    LibraryIndex {
        format: INDEX_FORMAT,
        version: version.to_owned(),
        dir: dir.to_path_buf(),
        sections,
        models,
    }
}

/// One model's picture and description. `path` is its path in the library, which must stay
/// inside the library's folder.
pub fn entry(dir: &Path, path: &str) -> AppResult<LibraryEntry> {
    if path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path.contains(':')
        || path.split('/').any(|p| p == ".." || p.is_empty())
        || !path.to_ascii_lowercase().ends_with(".nlogox")
    {
        return Err(AppError::new(format!(
            "{path} isn't a model in the Models Library."
        )));
    }
    let file = dir.join(path);
    let text = std::fs::read_to_string(&file)
        .map_err(|e| AppError::new(format!("{path} couldn't be read: {e}")))?;
    let description = logos_nlogox::Nlogox::parse(text)
        .ok()
        .and_then(|m| m.info().ok())
        .map(|info| first_section(&info))
        .unwrap_or_default();
    let png = file.with_extension("png");
    let picture = std::fs::read(&png).ok().map(|bytes| {
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
    });
    Ok(LibraryEntry {
        picture,
        description,
        file,
    })
}

fn walk(root: &Path, dir: &Path, summaries: &HashMap<String, String>, out: &mut Vec<LibraryModel>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.filter_map(Result::ok) {
        let path = e.path();
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel: Vec<String> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        if path.is_dir() {
            // NetLogo 3D's models open only in NetLogo 3D.
            if rel.len() == 1 && rel[0] == "3D" {
                continue;
            }
            walk(root, &path, summaries, out);
            continue;
        }
        let Some(name) = rel
            .last()
            .and_then(|n| n.strip_suffix(".nlogox"))
            .map(str::to_owned)
        else {
            continue;
        };
        // A model directly in the library's folder has no section to go in.
        if rel.len() < 2 {
            continue;
        }
        let rel = rel.join("/");
        let summary = summaries
            .get(&rel)
            .cloned()
            .or_else(|| {
                let text = std::fs::read_to_string(&path).ok()?;
                let info = logos_nlogox::Nlogox::parse(text).ok()?.info().ok()?;
                Some(plain_text(first_paragraph(&first_section(&info))))
            })
            .unwrap_or_default();
        out.push(LibraryModel {
            name,
            picture: path.with_extension("png").is_file(),
            path: rel,
            summary,
        });
    }
}

/// The first paragraph of each model's description from the library's `index.conf`, by the
/// model's path in the library. Empty when the file isn't there or can't be read.
fn index_conf(dir: &Path) -> HashMap<String, String> {
    let Ok(text) = std::fs::read_to_string(dir.join("index.conf")) else {
        return HashMap::new();
    };
    parse_index_conf(&text)
}

/// `{ path: """models/…""", info: """<p>…</p>""" }` entries, as NetLogo writes them.
fn parse_index_conf(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut rest = text;
    while let Some(at) = rest.find("path: \"\"\"") {
        rest = &rest[at + 9..];
        let Some(end) = rest.find("\"\"\"") else {
            break;
        };
        let path = rest[..end].to_owned();
        rest = &rest[end + 3..];
        let Some(info_at) = rest.find("info: \"\"\"") else {
            break;
        };
        // The info belongs to this path only if no other path comes first.
        if rest[..info_at].contains("path: \"\"\"") {
            continue;
        }
        rest = &rest[info_at + 9..];
        let Some(end) = rest.find("\"\"\"") else {
            break;
        };
        let info = plain_text(&rest[..end]);
        rest = &rest[end + 3..];
        let path = path.strip_prefix("models/").unwrap_or(&path).to_owned();
        out.insert(path, info);
    }
    out
}

/// The Info tab's first section without its heading: the text under "WHAT IS IT?" in NetLogo's
/// own models, else under the first heading, else the text before any.
pub fn first_section(info: &str) -> String {
    let lines: Vec<&str> = info.lines().collect();
    let heading = |l: &str| l.trim_start().starts_with('#');
    let start = lines
        .iter()
        .position(|l| heading(l) && l.to_ascii_uppercase().contains("WHAT IS IT"))
        .or_else(|| lines.iter().position(|l| heading(l)))
        .map(|i| i + 1)
        .unwrap_or(0);
    let end = lines[start..]
        .iter()
        .position(|l| heading(l))
        .map_or(lines.len(), |i| start + i);
    lines[start..end].join("\n").trim().to_owned()
}

fn first_paragraph(md: &str) -> &str {
    md.split("\n\n").next().unwrap_or_default()
}

/// Text without HTML tags, Markdown's marks for code, emphasis and links, or runs of spaces.
fn plain_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if in_tag => {}
            '`' | '*' | '_' => {}
            _ => out.push(c),
        }
    }
    let out = out
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&");
    // [text](address) reads as text.
    let mut text = String::with_capacity(out.len());
    let mut chars = out.chars().peekable();
    while let Some(c) = chars.next() {
        if c == ']' && chars.peek() == Some(&'(') {
            for d in chars.by_ref() {
                if d == ')' {
                    break;
                }
            }
            continue;
        }
        if c != '[' {
            text.push(c);
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn by_name(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase())
}

/// Paths in tree order: in each folder, its folders before its models, each by name.
fn tree_order(a: &str, b: &str) -> std::cmp::Ordering {
    let (pa, pb): (Vec<&str>, Vec<&str>) = (a.split('/').collect(), b.split('/').collect());
    for i in 0.. {
        let (x, y) = (pa[i], pb[i]);
        if x == y {
            continue;
        }
        let (x_dir, y_dir) = (i + 1 < pa.len(), i + 1 < pb.len());
        return y_dir.cmp(&x_dir).then_with(|| by_name(x, y));
    }
    unreachable!("two paths that differ")
}

fn file_safe(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

// ---- Logos's own models ---------------------------------------------------------------------
//
// The models Logos ships (`examples/` in the repository, `models/` beside the installed app),
// listed by `library.toml` in that folder: each model's categories and title. They need no
// NetLogo to be listed or to run. Opening one copies its folder into the user's Documents, so
// the shipped model is never edited in place.

/// The list of Logos's own models in their folder.
pub const LOGOS_MANIFEST: &str = "library.toml";

/// Folders and files of a model's folder that its copy leaves out: its tests, the tools that
/// build it, past runs, and comparisons with other programs. A model never reads them.
const NOT_COPIED: &[&str] = &["tests", "tools", "runs", "compare", "__pycache__"];

/// The folder of Logos's own models: `LOGOS_MODELS_DIR`; else `models` in the app's resource
/// folders or a known install folder (the installer puts the examples there); else, in a
/// build from the repository, its `examples` folder. Only a folder with `library.toml`
/// counts.
pub fn logos_models_dir() -> Option<PathBuf> {
    let listed = |d: &Path| d.join(LOGOS_MANIFEST).is_file();
    if let Some(d) = std::env::var_os("LOGOS_MODELS_DIR").map(PathBuf::from) {
        return listed(&d).then_some(d);
    }
    let exe = std::env::current_exe().ok();
    let exe_dir = exe.as_deref().and_then(Path::parent);
    // An installed app: `models` in its resource folders (the installer puts the examples
    // there), then in the known install folders.
    let installed = exe
        .as_deref()
        .map(logos_bridge_client::resource_dirs_near)
        .unwrap_or_default();
    if let Some(d) = installed
        .iter()
        .chain(&logos_bridge_client::known_install_dirs())
        .map(|d| d.join("models"))
        .find(|d| listed(d))
    {
        return Some(d);
    }
    // A build from the repository: the app is somewhere under it (target/debug), or the
    // repository is where it was built.
    let from_exe = exe_dir
        .into_iter()
        .flat_map(Path::ancestors)
        .map(|a| a.join("examples"));
    // The source tree this was built from; none in a release package, which carries no path of
    // the computer that built it (`cargo xtask release-build`).
    const CHECKOUT: Option<&str> = match option_env!("LOGOS_PACKAGED") {
        None => Some(env!("CARGO_MANIFEST_DIR")),
        Some(_) => None,
    };
    let built = CHECKOUT.map(|c| Path::new(c).join("../../examples"));
    from_exe
        .chain(built)
        .find(|d| listed(d))
        .map(|d| std::fs::canonicalize(&d).map(strip_verbatim).unwrap_or(d))
}

/// `\\?\C:\x` as `C:\x`, as canonicalize writes paths on Windows.
fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p,
    }
}

/// One of Logos's own models, as the library lists it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogosModel {
    /// Its title, from `library.toml`.
    pub name: String,
    /// Its place in the library: its category and title, with `/` between them. A model in
    /// two categories is listed twice, with two places.
    pub path: String,
    /// Its file, inside the models' folder, with `/` between folders.
    pub file: String,
    /// The first paragraph of its description, as plain text.
    pub summary: String,
    /// Whether it has a picture.
    pub picture: bool,
    /// Its license, from the license file in its folder ([`model_license`]); `None` when the
    /// folder doesn't state one.
    pub license: Option<String>,
}

/// Logos's own models.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogosLibrary {
    /// The models' folder.
    pub dir: PathBuf,
    /// The categories that have a model, in `library.toml`'s order.
    pub categories: Vec<String>,
    /// Every model in each of its categories, by category, in `library.toml`'s order.
    pub models: Vec<LogosModel>,
}

/// One of Logos's models, read when it is chosen: as [`LibraryEntry`], and the user's copy of
/// it, if there is one.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogosEntry {
    pub picture: Option<String>,
    pub description: String,
    pub file: PathBuf,
    /// The model in the user's copy of its folder, when they have one.
    pub copy: Option<PathBuf>,
    /// Its license, as in [`LogosModel`].
    pub license: Option<String>,
}

/// The license files a model's folder may have, in the order they are looked for.
const LICENSE_FILES: &[&str] = &["LICENSE.md", "LICENSE", "LICENSE.txt", "COPYING"];

/// A model's license, from the license file in its own folder: its `SPDX-License-Identifier:`
/// line, else its first line that isn't empty, without a heading's `#`s or a leading
/// "License:". Logos's own license doesn't cover a model by itself: some carry others' code or
/// data, so a model whose folder states none is shown as such.
pub fn model_license(model: &Path) -> Option<String> {
    let dir = model.parent()?;
    let text = LICENSE_FILES
        .iter()
        .find_map(|name| std::fs::read_to_string(dir.join(name)).ok())?;
    let line = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("SPDX-License-Identifier:"))
        .or_else(|| text.lines().map(str::trim).find(|l| !l.is_empty()))?;
    let line = line.trim_start_matches('#').trim();
    let line = ["License:", "Licence:", "license:"]
        .iter()
        .find_map(|p| line.strip_prefix(p))
        .unwrap_or(line)
        .trim();
    (!line.is_empty()).then(|| line.chars().take(200).collect())
}

struct Listed {
    file: String,
    title: String,
    categories: Vec<String>,
    /// A picture inside the model's folder, for a model with none beside it or in its Info.
    picture: Option<String>,
}

/// `library.toml`: the categories in order, and each model.
fn manifest(dir: &Path) -> AppResult<(Vec<String>, Vec<Listed>)> {
    let path = dir.join(LOGOS_MANIFEST);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| AppError::new(format!("{} couldn't be read: {e}", path.display())))?;
    let doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| AppError::new(format!("{} isn't TOML: {e}", path.display())))?;
    let strings = |item: Option<&toml_edit::Item>| -> Vec<String> {
        item.and_then(toml_edit::Item::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };
    let categories = strings(doc.get("categories"));
    let mut models = Vec::new();
    if let Some(tables) = doc
        .get("model")
        .and_then(toml_edit::Item::as_array_of_tables)
    {
        for t in tables {
            let (Some(file), Some(title)) = (
                t.get("file").and_then(toml_edit::Item::as_str),
                t.get("title").and_then(toml_edit::Item::as_str),
            ) else {
                continue;
            };
            models.push(Listed {
                file: file.to_owned(),
                title: title.to_owned(),
                categories: strings(t.get("categories")),
                picture: t
                    .get("picture")
                    .and_then(toml_edit::Item::as_str)
                    .map(str::to_owned),
            });
        }
    }
    Ok((categories, models))
}

/// Whether `file` is a safe path inside a folder: relative, `/` between parts, no `..`.
fn inside(file: &str) -> bool {
    !(file.is_empty()
        || file.starts_with('/')
        || file.contains('\\')
        || file.contains(':')
        || file
            .split('/')
            .any(|p| p == ".." || p == "." || p.is_empty()))
}

/// Logos's own models in `dir`: those `library.toml` lists whose file is there, under each of
/// their categories.
pub fn logos_index(dir: &Path) -> AppResult<LogosLibrary> {
    let (order, listed) = manifest(dir)?;
    let mut by_category: Vec<(String, Vec<LogosModel>)> =
        order.iter().map(|c| (c.clone(), Vec::new())).collect();
    for m in listed {
        if !inside(&m.file) || !m.file.to_ascii_lowercase().ends_with(".nlogox") {
            continue;
        }
        let path = dir.join(&m.file);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let info = logos_nlogox::Nlogox::parse(text)
            .ok()
            .and_then(|x| x.info().ok())
            .unwrap_or_default();
        let summary = plain_text(first_paragraph(&first_section(&info)));
        let picture = model_picture(&path, &info, m.picture.as_deref()).is_some();
        let license = model_license(&path);
        for c in &m.categories {
            let Some((_, models)) = by_category.iter_mut().find(|(name, _)| name == c) else {
                continue;
            };
            models.push(LogosModel {
                name: m.title.clone(),
                path: format!("{c}/{}", m.title.replace('/', "-")),
                file: m.file.clone(),
                summary: summary.clone(),
                picture,
                license: license.clone(),
            });
        }
    }
    by_category.retain(|(_, models)| !models.is_empty());
    Ok(LogosLibrary {
        dir: dir.to_path_buf(),
        categories: by_category.iter().map(|(c, _)| c.clone()).collect(),
        models: by_category.into_iter().flat_map(|(_, m)| m).collect(),
    })
}

/// Checks that `file` is a model `library.toml` lists, and gives its path and the picture
/// the list names.
fn listed_model(dir: &Path, file: &str) -> AppResult<(PathBuf, Option<String>)> {
    let (_, listed) = manifest(dir)?;
    match listed.into_iter().find(|m| m.file == file) {
        Some(m) if inside(file) => Ok((dir.join(file), m.picture)),
        _ => Err(AppError::new(format!(
            "{file} isn't one of Logos's models."
        ))),
    }
}

/// A model's picture: the `.png` beside it, else the first picture in its Info tab, else the
/// one `library.toml` names (`listed`, inside the model's folder).
fn model_picture(model: &Path, info: &str, listed: Option<&str>) -> Option<PathBuf> {
    let beside = model.with_extension("png");
    if beside.is_file() {
        return Some(beside);
    }
    info_picture(model, info).or_else(|| {
        let listed = listed.filter(|p| inside(p))?;
        Some(model.parent()?.join(listed)).filter(|p| p.is_file())
    })
}

/// One of Logos's models: its picture, description, and the user's copy of it in `copies`.
pub fn logos_entry(dir: &Path, file: &str, copies: Option<&Path>) -> AppResult<LogosEntry> {
    let (path, listed) = listed_model(dir, file)?;
    let text = std::fs::read_to_string(&path)
        .map_err(|e| AppError::new(format!("{file} couldn't be read: {e}")))?;
    let info = logos_nlogox::Nlogox::parse(text)
        .ok()
        .and_then(|m| m.info().ok())
        .unwrap_or_default();
    let picture = model_picture(&path, &info, listed.as_deref()).and_then(|pic| {
        let ext = pic.extension()?.to_string_lossy().to_ascii_lowercase();
        Some(data_url(&ext, &std::fs::read(&pic).ok()?))
    });
    let copy = copies.map(|c| copy_of(c, file)).filter(|p| p.is_file());
    Ok(LogosEntry {
        picture,
        description: first_section(&info),
        license: model_license(&path),
        file: path,
        copy,
    })
}

/// What a description of one of Logos's models names as a picture or video (`src` as the Info
/// tab reads it: `file:info/x.png`, bare `info/x.png`, or a bundled resource), read the way the
/// Info tab reads it, from the model's folder. The library's description pane has no open model
/// to ask, so it asks for the listed `file` instead.
pub fn logos_media(
    dir: &Path,
    file: &str,
    src: &str,
) -> AppResult<crate::editors::infomedia::Shown> {
    let (path, _) = listed_model(dir, file)?;
    let text = std::fs::read_to_string(&path)
        .map_err(|e| AppError::new(format!("{file} couldn't be read: {e}")))?;
    let nlogox = logos_nlogox::Nlogox::parse(text)
        .map_err(|e| AppError::new(format!("{file} isn't a model: {e}")))?;
    let folder = path.parent().unwrap_or(dir);
    let media = crate::editors::infomedia::read(&nlogox, folder, src).map_err(AppError::new)?;
    Ok(crate::editors::infomedia::shown(&media))
}

fn data_url(ext: &str, bytes: &[u8]) -> String {
    let mime = match ext {
        "gif" => "image/gif",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        _ => "image/png",
    };
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

/// Every image the Info text names, in order, as written: `![text](src)` and `<img src>`.
fn image_sources(info: &str) -> Vec<String> {
    let mut sources = Vec::new();
    let mut rest = info;
    while let Some(at) = rest.find("](") {
        rest = &rest[at + 2..];
        let Some(end) = rest.find(')') else { break };
        // Only an image's: the `[` before must follow a `!`.
        sources.push((info.len() - rest.len(), rest[..end].trim().to_owned()));
    }
    let images: Vec<(usize, String)> = sources
        .into_iter()
        .filter(|(at, _)| {
            let before = &info[..at - 2];
            before
                .rfind('[')
                .is_some_and(|open| open > 0 && info.as_bytes()[open - 1] == b'!')
        })
        .collect();
    let mut tags = Vec::new();
    let mut rest = info;
    while let Some(at) = rest.find("<img") {
        rest = &rest[at..];
        let offset = info.len() - rest.len();
        if let Some(s) = rest.find("src=\"") {
            let after = &rest[s + 5..];
            if let Some(end) = after.find('"') {
                tags.push((offset, after[..end].to_owned()));
            }
        }
        rest = &rest[4..];
    }
    let mut all: Vec<(usize, String)> = images.into_iter().chain(tags).collect();
    all.sort_by_key(|(at, _)| *at);
    all.into_iter().map(|(_, src)| src).collect()
}

/// The first picture in a model's Info tab that is a file in the model's folder:
/// `![text](info/x.png)`, also written `file:info/x.png`, or `<img src="...">`.
fn info_picture(model: &Path, info: &str) -> Option<PathBuf> {
    let dir = model.parent()?;
    image_sources(info).into_iter().find_map(|src| {
        let src = src.split_whitespace().next().unwrap_or_default();
        let src = src.strip_prefix("file:").unwrap_or(src);
        let ext = Path::new(src)
            .extension()?
            .to_string_lossy()
            .to_ascii_lowercase();
        let picture = ["png", "gif", "jpg", "jpeg", "svg", "webp"].contains(&ext.as_str());
        (picture && inside(src))
            .then(|| dir.join(src))
            .filter(|p| p.is_file())
    })
}

/// Where the user's copy of `file` is in `copies`: the model's folder keeps its name.
fn copy_of(copies: &Path, file: &str) -> PathBuf {
    copies.join(file)
}

/// The model `file` in the user's copy of its folder in `copies`, made now if there isn't one
/// or if `fresh`. A fresh copy beside an existing one is the folder's name and a number, so
/// the user's work is never written over.
pub fn logos_copy(dir: &Path, file: &str, copies: &Path, fresh: bool) -> AppResult<PathBuf> {
    let (model, _) = listed_model(dir, file)?;
    let folder = file.split('/').next().unwrap_or_default();
    // A model directly in the models' folder is copied alone.
    let in_folder = file.contains('/');
    let existing = copy_of(copies, file);
    if !fresh && existing.is_file() {
        return Ok(existing);
    }
    let target_name = |n: u32| {
        if n == 1 {
            folder.to_owned()
        } else if in_folder {
            format!("{folder} {n}")
        } else {
            let stem = folder.trim_end_matches(".nlogox");
            format!("{stem} {n}.nlogox")
        }
    };
    let n = (1..1000)
        .find(|n| !copies.join(target_name(*n)).exists())
        .ok_or_else(|| AppError::new("Too many copies of this model; remove some first."))?;
    let target = copies.join(target_name(n));
    std::fs::create_dir_all(copies)
        .map_err(|e| AppError::new(format!("Can't make {}: {e}", copies.display())))?;
    let result = if in_folder {
        copy_tree(&dir.join(folder), &target).map(|()| target.join(&file[folder.len() + 1..]))
    } else {
        std::fs::copy(&model, &target).map(|_| target.clone())
    };
    result.map_err(|e| AppError::new(format!("Can't copy the model to {}: {e}", target.display())))
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let name = e.file_name();
        let name_s = name.to_string_lossy();
        if name_s.starts_with('.') || NOT_COPIED.contains(&name_s.as_ref()) {
            continue;
        }
        let kind = e.file_type()?;
        if kind.is_dir() {
            copy_tree(&e.path(), &to.join(&name))?;
        } else if kind.is_file() {
            std::fs::copy(e.path(), to.join(&name))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &str = "## WHAT IS IT?\n\nThis program models the action of `fireworks`.\n\nRockets \
        rise.\n\n## HOW IT WORKS\n\nEach rocket ...\n";

    fn library() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        let model = |rel: &str, info: &str, png: bool| {
            let p = t.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(
                &p,
                format!(
                    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[to setup end]]></code>\n  <widgets></widgets>\n  <info><![CDATA[{info}]]></info>\n</model>\n"
                ),
            )
            .unwrap();
            if png {
                std::fs::write(p.with_extension("png"), [0x89, b'P', b'N', b'G']).unwrap();
            }
        };
        model("Sample Models/Art/Fireworks.nlogox", INFO, true);
        model(
            "Sample Models/Biology/Wolf Sheep Predation.nlogox",
            "## WHAT IS IT?\n\nWolves.\n",
            false,
        );
        model(
            "Sample Models/Biology/Evolution/Bug Hunt.nlogox",
            "Bugs.\n",
            false,
        );
        model(
            "Code Examples/Ask Example.nlogox",
            "## WHAT IS IT?\n\nAsking.",
            false,
        );
        model(
            "Curricular Models/GasLab/GasLab Gas.nlogox",
            "## WHAT IS IT?\n\nGas.",
            true,
        );
        model(
            "3D/Sample Models/Boiling 3D.nlogox",
            "## WHAT IS IT?\n\n3D.",
            false,
        );
        std::fs::write(
            t.path().join("index.conf"),
            "models.indexes = [\n  { path: \"\"\"models/Sample Models/Biology/Wolf Sheep Predation.nlogox\"\"\", info: \"\"\"<p>This model explores the <em>stability</em> of predator &amp; prey.</p>\n\"\"\" },\n]\n",
        )
        .unwrap();
        t
    }

    #[test]
    fn the_index_lists_every_model_in_netlogos_order() {
        let t = library();
        let index = make_index(t.path(), "7.0.4");
        assert_eq!(
            index.sections,
            ["Sample Models", "Curricular Models", "Code Examples"]
        );
        let paths: Vec<&str> = index.models.iter().map(|m| m.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "Sample Models/Art/Fireworks.nlogox",
                "Sample Models/Biology/Evolution/Bug Hunt.nlogox",
                "Sample Models/Biology/Wolf Sheep Predation.nlogox",
                "Curricular Models/GasLab/GasLab Gas.nlogox",
                "Code Examples/Ask Example.nlogox",
            ]
        );
        let fireworks = &index.models[0];
        assert_eq!(fireworks.name, "Fireworks");
        assert!(fireworks.picture);
        // From the Info tab: the first paragraph of WHAT IS IT?, as text.
        assert_eq!(
            fireworks.summary,
            "This program models the action of fireworks."
        );
        // From index.conf where it has the model.
        assert_eq!(
            index.models[2].summary,
            "This model explores the stability of predator & prey."
        );
        // A model without headings: its first paragraph.
        assert_eq!(index.models[1].summary, "Bugs.");
    }

    #[test]
    fn the_index_is_kept_for_the_installs_version() {
        let t = library();
        let cache = tempfile::tempdir().unwrap();
        let first = index(t.path(), "7.0.4", cache.path()).unwrap();
        assert!(cache.path().join("models-library-7.0.4.json").is_file());
        // A model added later isn't in the kept index for the same version...
        std::fs::write(t.path().join("Sample Models/Art/New.nlogox"), "x").unwrap();
        let again = index(t.path(), "7.0.4", cache.path()).unwrap();
        assert_eq!(again.models.len(), first.models.len());
        // ...and is in a new version's.
        let other = index(t.path(), "7.0.5", cache.path()).unwrap();
        assert_eq!(other.models.len(), first.models.len() + 1);
    }

    #[test]
    fn every_listed_models_pictures_resolve_as_the_app_reads_them() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let (_, listed) = manifest(&dir).unwrap();
        assert!(!listed.is_empty(), "library.toml lists no models");
        let mut bad = Vec::new();
        let mut seen = 0;
        for m in &listed {
            let (path, _) = listed_model(&dir, &m.file).unwrap();
            let info = logos_nlogox::Nlogox::parse(std::fs::read_to_string(&path).unwrap())
                .unwrap()
                .info()
                .unwrap_or_default();
            for src in image_sources(&info) {
                let src = src.split_whitespace().next().unwrap_or_default().to_owned();
                if src.starts_with("http") || src.starts_with("data:") {
                    continue;
                }
                seen += 1;
                match logos_media(&dir, &m.file, &src) {
                    Ok(s) if s.address.is_some() || s.media_type.starts_with("video/") => {}
                    other => bad.push(format!("{}: {src}: {other:?}", m.file)),
                }
            }
        }
        assert!(seen > 0, "no pictures were checked");
        assert!(
            bad.is_empty(),
            "pictures that don't resolve:\n{}",
            bad.join("\n")
        );
    }

    #[test]
    fn an_entry_has_its_picture_and_first_section() {
        let t = library();
        let e = entry(t.path(), "Sample Models/Art/Fireworks.nlogox").unwrap();
        assert_eq!(e.picture.as_deref(), Some("data:image/png;base64,iVBORw=="));
        assert_eq!(
            e.description,
            "This program models the action of `fireworks`.\n\nRockets rise."
        );
        assert!(
            entry(t.path(), "Code Examples/Ask Example.nlogox")
                .unwrap()
                .picture
                .is_none()
        );
        for bad in [
            "../secret.nlogox",
            "/etc/x.nlogox",
            "Sample Models/Art/Fireworks.png",
            "C:/x.nlogox",
            "a\\b.nlogox",
        ] {
            assert!(entry(t.path(), bad).is_err(), "{bad}");
        }
    }

    fn logos_models() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        let model = |rel: &str, info: &str| {
            let p = t.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(
                &p,
                format!(
                    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[to setup end]]></code>\n  <widgets></widgets>\n  <info><![CDATA[{info}]]></info>\n</model>\n"
                ),
            )
            .unwrap();
        };
        model(
            "game/game.nlogox",
            "## Before\n\nA passage.\n\n## WHAT IS IT?\n\nA canal [game](https://x.org).\n\nMore.\n\n## Pictures\n\n![Not a link](info/a.gif) and ![The canal](file:info/b.png)\n",
        );
        model(
            "world/world.nlogox",
            "# THE WORLD\n\nLand.\n\n![A map](https://x.org/m.png)\n",
        );
        model("world/other.nlogox", "## WHAT IS IT?\n\nOther.");
        std::fs::create_dir_all(t.path().join("game/info")).unwrap();
        std::fs::write(t.path().join("game/info/a.gif"), b"GIF89a").unwrap();
        std::fs::write(t.path().join("game/info/b.png"), b"png").unwrap();
        std::fs::write(t.path().join("game/code.nls"), "to go end").unwrap();
        std::fs::write(
            t.path().join("game/LICENSE.md"),
            "
# License: MIT OR Apache-2.0

The game's code.
",
        )
        .unwrap();
        std::fs::create_dir_all(t.path().join("game/tests")).unwrap();
        std::fs::write(t.path().join("game/tests/t.py"), "").unwrap();
        std::fs::create_dir_all(t.path().join("game/data")).unwrap();
        std::fs::write(t.path().join("game/data/x.csv"), "1").unwrap();
        std::fs::write(
            t.path().join(LOGOS_MANIFEST),
            "categories = [\"Showcase\", \"Memetics\", \"Archaeology\"]\n\n\
             [[model]]\nfile = \"game/game.nlogox\"\ntitle = \"Irrigation Game\"\ncategories = [\"Showcase\", \"Archaeology\"]\n\n\
             [[model]]\nfile = \"world/world.nlogox\"\ntitle = \"The world\"\ncategories = [\"Archaeology\"]\n\n\
             [[model]]\nfile = \"held-back/held.nlogox\"\ntitle = \"Held back\"\ncategories = [\"Memetics\"]\n\n\
             [[model]]\nfile = \"../outside.nlogox\"\ntitle = \"Outside\"\ncategories = [\"Showcase\"]\n",
        )
        .unwrap();
        t
    }

    #[test]
    fn logos_models_are_listed_by_category_without_empty_ones() {
        let t = logos_models();
        let lib = logos_index(t.path()).unwrap();
        // Memetics's only model isn't here, so the category isn't shown.
        assert_eq!(lib.categories, ["Showcase", "Archaeology"]);
        let paths: Vec<&str> = lib.models.iter().map(|m| m.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "Showcase/Irrigation Game",
                "Archaeology/Irrigation Game",
                "Archaeology/The world"
            ]
        );
        let game = &lib.models[0];
        assert_eq!(game.file, "game/game.nlogox");
        assert_eq!(game.summary, "A canal game.");
        assert!(game.picture);
        assert_eq!(game.license.as_deref(), Some("MIT OR Apache-2.0"));
        // A folder without a license file states none.
        assert_eq!(lib.models[2].license, None);
        // A picture on the web isn't the model's.
        assert_eq!(lib.models[2].summary, "Land.");
        assert!(!lib.models[2].picture);
    }

    #[test]
    fn a_logos_entry_has_the_first_info_picture_and_the_users_copy() {
        let t = logos_models();
        let copies = tempfile::tempdir().unwrap();
        let e = logos_entry(t.path(), "game/game.nlogox", Some(copies.path())).unwrap();
        assert_eq!(e.picture.as_deref(), Some("data:image/gif;base64,R0lGODlh"));
        assert_eq!(e.description, "A canal [game](https://x.org).\n\nMore.");
        assert!(e.copy.is_none());
        // A .png beside the model comes first.
        std::fs::write(t.path().join("game/game.png"), b"beside").unwrap();
        let e = logos_entry(t.path(), "game/game.nlogox", None).unwrap();
        assert_eq!(e.picture.as_deref(), Some("data:image/png;base64,YmVzaWRl"));
        // Only a listed model.
        for bad in ["world/other.nlogox", "../outside.nlogox", "game/code.nls"] {
            assert!(logos_entry(t.path(), bad, None).is_err(), "{bad}");
        }
    }

    #[test]
    fn opening_a_logos_model_copies_its_folder_once() {
        let t = logos_models();
        let copies = tempfile::tempdir().unwrap();
        let first = logos_copy(t.path(), "game/game.nlogox", copies.path(), false).unwrap();
        assert_eq!(first, copies.path().join("game/game.nlogox"));
        assert!(copies.path().join("game/code.nls").is_file());
        assert!(copies.path().join("game/data/x.csv").is_file());
        assert!(copies.path().join("game/info/b.png").is_file());
        assert!(
            !copies.path().join("game/tests").exists(),
            "tests aren't copied"
        );
        // The user's work is kept: opening again opens the same copy...
        std::fs::write(&first, "edited").unwrap();
        let again = logos_copy(t.path(), "game/game.nlogox", copies.path(), false).unwrap();
        assert_eq!(again, first);
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "edited");
        let e = logos_entry(t.path(), "game/game.nlogox", Some(copies.path())).unwrap();
        assert_eq!(e.copy.as_deref(), Some(first.as_path()));
        // ...and a fresh copy goes beside it.
        let fresh = logos_copy(t.path(), "game/game.nlogox", copies.path(), true).unwrap();
        assert_eq!(fresh, copies.path().join("game 2/game.nlogox"));
        assert_ne!(std::fs::read_to_string(&fresh).unwrap(), "edited");
        // The shipped model is never written.
        assert!(
            std::fs::read_to_string(t.path().join("game/game.nlogox"))
                .unwrap()
                .contains("A canal")
        );
        assert!(logos_copy(t.path(), "world/other.nlogox", copies.path(), false).is_err());
    }

    #[test]
    fn a_license_comes_from_the_spdx_line_or_the_first_line() {
        let t = tempfile::tempdir().unwrap();
        let model = t.path().join("m.nlogox");
        assert_eq!(model_license(&model), None);
        std::fs::write(
            t.path().join("LICENSE"),
            "Copyright 2026 A. Author
SPDX-License-Identifier: CC-BY-NC-4.0
",
        )
        .unwrap();
        assert_eq!(model_license(&model).as_deref(), Some("CC-BY-NC-4.0"));
        std::fs::write(
            t.path().join("LICENSE.md"),
            "## Licence: CC BY-NC-SA 3.0
",
        )
        .unwrap();
        assert_eq!(model_license(&model).as_deref(), Some("CC BY-NC-SA 3.0"));
    }

    #[test]
    fn the_repositorys_own_models_are_listed() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let lib = logos_index(&dir).unwrap();
        assert_eq!(lib.categories.first().map(String::as_str), Some("Showcase"));
        for m in &lib.models {
            assert!(!m.summary.is_empty(), "{} has a description", m.file);
            assert!(m.picture, "{} has a picture", m.file);
        }
        // Every model library.toml lists is in the repository, in a category it names.
        let (order, listed) = manifest(&dir).unwrap();
        // A model whose folder isn't in this tree is not there to check: say so and go on.
        let held_back = |file: &str| {
            let top = file.split('/').next().unwrap_or(file);
            let gone = !dir.join(file).is_file() && !dir.join(top).is_dir();
            if gone {
                eprintln!("skipped: examples/{file} is not in this tree");
            }
            gone
        };
        for m in &listed {
            if held_back(&m.file) {
                continue;
            }
            assert!(dir.join(&m.file).is_file(), "{} is there", m.file);
            assert!(
                !m.categories.is_empty() && m.categories.iter().all(|c| order.contains(c)),
                "{}",
                m.file
            );
        }
        // THIRD-PARTY-NOTICES.md lists each published model with the license its folder states,
        // or says it states none. The published tree has its own library.toml, which this tree
        // keeps among its publishing overlays; without that folder, this is the published tree.
        let published = match manifest(&dir.join("..").join("publish").join("overlays")) {
            Ok((_, models)) => models,
            Err(_) => manifest(&dir).unwrap().1,
        };
        let notices = std::fs::read_to_string(dir.join("../THIRD-PARTY-NOTICES.md")).unwrap();
        let section = notices
            .split(
                "
## Logos's own models
",
            )
            .nth(1)
            .and_then(|s| {
                s.split(
                    "
## ",
                )
                .next()
            })
            .expect("THIRD-PARTY-NOTICES.md has a section on Logos's own models");
        assert!(!published.is_empty());
        for m in &published {
            if held_back(&m.file) {
                continue;
            }
            let license = model_license(&dir.join(&m.file))
                .unwrap_or_else(|| "license not stated".to_owned());
            let line = format!("- **{}** (`examples/{}`): {license}", m.title, m.file);
            // A model whose folder isn't in this tree is listed by its file name alone,
            // so the notices carry no path that may not exist here.
            let name = Path::new(&m.file)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let short = format!("- **{}** (`{name}`): {license}", m.title);
            assert!(
                section.contains(&line) || section.contains(&short),
                "THIRD-PARTY-NOTICES.md needs the line: {line}"
            );
        }
    }
}
