//! Models exported as a web page: one HTML file that opens in a browser, offline, from a file,
//! with nothing installed, and runs the model with its interface and its Info tab, giving the
//! same numbers as the app for the same seed. A page holds one model, or a series of them with
//! a picker (a course's models, say).
//!
//! The page is a [`Template`] (built with the app's front end: `app/build.mjs`, `dist/web`) with
//! the models put in: each model's file as written, unchanged (the `.nlogox` itself, which the
//! page offers to download, so any tool that reads model files reads it), the files its code
//! includes, and the pictures and videos its Info text names. Nothing in a model is rewritten
//! for the page.
//!
//! What the HTML holds (`app/src/web/page.tsx` reads it): `#logos-page`, JSON with the models;
//! `#logos-wasm`, the engine (`logos-web`, WebAssembly, gzip) in base 64; `#logos-font`, the
//! view's label font in base 64; `#logos-worker`, the engine's worker script; then the page's
//! styles and script.

use std::path::{Path, PathBuf};

use base64::Engine as _;

/// Protected inputs and the egress scan (`docs/protected-data-spec.md`), from
/// `logos-protected-data`. A page is refused when the model's folder holds a withdrawn,
/// restricted, unreviewed or unpermitted community-controlled dataset, when any text it would
/// carry (the model, its includes, its walkthrough, its data files, an SVG) holds a raw value
/// of a protected dataset, when beside protected inputs it would carry a file the scan cannot
/// read, or when the model uses protected or Indigenous data and its Info lacks the required
/// text (the land acknowledgement and the CARE citation; pictures cannot be scanned).
pub use logos_protected_data as protected;

/// What a page would carry, scanned: the findings, or none.
fn scan_media(
    inputs: &protected::ProtectedInputs,
    found: &mut Vec<protected::Rule>,
    src: &str,
    m: &Media,
) {
    if inputs.contains_protected_inputs()
        && let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(&m.data)
    {
        found.extend(inputs.scan(src, &bytes));
    }
}
use logos_nlogox::Nlogox;
use serde::Serialize;

/// The page's parts, as the front end's build writes them to `dist/web`.
#[derive(Debug, Clone)]
pub struct Template {
    pub page_js: String,
    pub page_css: String,
    pub worker_js: String,
    /// The engine, gzip-compressed.
    pub wasm_gz: Vec<u8>,
    /// The view's label font (TrueType).
    pub font: Vec<u8>,
}

/// The files of a template in a folder (`app/dist/web`), by name.
pub const TEMPLATE_FILES: [&str; 5] = [
    "page.js",
    "page.css",
    "worker.js",
    "logos_web.wasm.gz",
    "label-font.ttf",
];

/// The folder a release package keeps the template in, among the program's other resources.
pub const TEMPLATE_FOLDER: &str = "web";

/// Whether `bytes` can be the template's file `name`. A program's embedded files may answer a name
/// they don't have with their start page (Tauri's do, for single-page apps), which must read
/// as a missing file and not as a script.
fn is_template_file(name: &str, bytes: &[u8]) -> bool {
    match Path::new(name).extension().and_then(|e| e.to_str()) {
        Some("gz") => bytes.starts_with(&[0x1f, 0x8b]),
        Some("ttf") => bytes.starts_with(&[0, 1, 0, 0]) || bytes.starts_with(b"true"),
        _ => {
            let start = bytes.trim_ascii_start();
            let start = start[..start.len().min(9)].to_ascii_lowercase();
            !start.starts_with(b"<!doctype") && !start.starts_with(b"<html")
        }
    }
}

impl Template {
    /// A template from the files `get` gives by name ([`TEMPLATE_FILES`]): from a folder, or
    /// from the app's own files. A file that is something else counts as missing.
    pub fn from_files(get: impl Fn(&str) -> Option<Vec<u8>>) -> Result<Template, String> {
        let file = |name: &str| {
            get(name)
                .filter(|bytes| is_template_file(name, bytes))
                .ok_or_else(|| {
                    format!("this build of Logos has no web page template ({name} is missing)")
                })
        };
        let text = |name: &str| {
            String::from_utf8(file(name)?).map_err(|_| format!("{name} isn't UTF-8 text"))
        };
        Ok(Template {
            page_js: text("page.js")?,
            page_css: text("page.css")?,
            worker_js: text("worker.js")?,
            wasm_gz: file("logos_web.wasm.gz")?,
            font: file("label-font.ttf")?,
        })
    }

    /// A template from a folder that holds [`TEMPLATE_FILES`].
    pub fn from_dir(dir: &Path) -> Result<Template, String> {
        Template::from_files(|name| std::fs::read(dir.join(name)).ok())
    }

    /// The template of a program that wasn't told where it is: the folder LOGOS_WEB_TEMPLATE
    /// names, else [`TEMPLATE_FOLDER`] in one of the program's resource folders (`resources`),
    /// else the source tree's `app/dist/web` (a build from source).
    pub fn installed(resources: &[PathBuf]) -> Result<Template, String> {
        if let Some(dir) = std::env::var_os("LOGOS_WEB_TEMPLATE").map(PathBuf::from) {
            return Template::from_dir(&dir).map_err(|e| {
                format!("{e} (looked in {}, from LOGOS_WEB_TEMPLATE)", dir.display())
            });
        }
        // The source tree this was built from; none in a release package, which carries no path of
        // the computer that built it (`cargo xtask release-build`).
        const CHECKOUT: Option<&str> = match option_env!("LOGOS_PACKAGED") {
            None => Some(env!("CARGO_MANIFEST_DIR")),
            Some(_) => None,
        };
        let source = CHECKOUT.map(|c| Path::new(c).join("../../app/dist/web"));
        let found = resources
            .iter()
            .map(|d| d.join(TEMPLATE_FOLDER))
            .chain(source)
            .find(|d| d.join(TEMPLATE_FILES[0]).is_file());
        match found {
            Some(dir) => {
                Template::from_dir(&dir).map_err(|e| format!("{e} (looked in {})", dir.display()))
            }
            None => Err(
                "this copy of Logos came without the web page template, so it can't export web \
                 pages; LOGOS_WEB_TEMPLATE can name a folder that holds one (app/dist/web of a \
                 source tree whose front end and web engine are built)"
                    .into(),
            ),
        }
    }

    /// Refuses a template whose scripts or styles would break a page they are put in.
    pub fn check(&self) -> Result<(), String> {
        inert("script", &self.page_js, "script")?;
        inert("worker", &self.worker_js, "script")?;
        inert("styles", &self.page_css, "style")
    }
}

/// A picture or video the Info text names, carried in the page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Media {
    #[serde(rename = "type")]
    pub media_type: String,
    /// Base 64.
    pub data: String,
}

/// One model in a page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageModel {
    /// The file's name, which "Download model" saves it as.
    pub name: String,
    pub title: String,
    /// The model file as written.
    pub text: String,
    /// The files the code includes (`__includes`), each as the code names it, with its text.
    pub includes: Vec<(String, String)>,
    /// The Info text's pictures and videos, by the address the Info text gives them.
    pub media: std::collections::BTreeMap<String, Media>,
    /// Its walkthrough (`*.lgw`), which the page's player runs as the app's does.
    pub walkthrough: Option<PageWalkthrough>,
    /// The model's data files, by path from its folder (`data/a.csv`): each gzip, in base 64.
    /// The page's engine finds them where the model's code reads files.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub assets: std::collections::BTreeMap<String, String>,
    /// Notes for the About box on data that is under terms of its own.
    #[serde(rename = "licenseNotes", skip_serializing_if = "Vec::is_empty")]
    pub license_notes: Vec<String>,
    /// Data the model has beside it that this page could not carry; the page says so in a banner.
    #[serde(rename = "dataLeftOut", skip_serializing_if = "Vec::is_empty")]
    pub data_left_out: Vec<String>,
}

/// A walkthrough in a page: its file as written, and the pictures its `image:` lines show.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageWalkthrough {
    pub name: String,
    pub text: String,
    /// By the path its `image:` line gives (with `/` for `\`, as the player reads it).
    pub media: std::collections::BTreeMap<String, Media>,
}

/// The paths a walkthrough's `image:` lines name, as the player reads them (`app/src/tours.ts`:
/// the part before the `|`, with `/` for `\`).
pub fn walkthrough_images(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim_start().strip_prefix("image:") else {
            continue;
        };
        let src = rest
            .split('|')
            .next()
            .unwrap_or("")
            .trim()
            .replace('\\', "/");
        if !src.is_empty() && !out.contains(&src) {
            out.push(src);
        }
    }
    out
}

/// Reads a walkthrough for a page, with its pictures from beside it. What can't be read is in
/// the second part, and left out (the card shows the picture's description instead).
pub fn read_walkthrough(path: &Path) -> Result<(PageWalkthrough, Missing), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let dir = path
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let inputs = protected::ProtectedInputs::of_model_folder(&dir);
    if !inputs.refusals().is_empty() {
        return Err(protected::refusal_text("The export", inputs.refusals()));
    }
    let mut found = inputs.scan(&path.to_string_lossy(), text.as_bytes());
    let mut media = std::collections::BTreeMap::new();
    let mut missing = Missing::new();
    for src in walkthrough_images(&text) {
        let file = dir.join(&src);
        let extension = file.extension().and_then(|e| e.to_str()).unwrap_or("");
        let read = media_type(extension)
            .ok_or_else(|| "not a picture or a video".to_owned())
            .and_then(|t| {
                std::fs::read(&file)
                    .map(|b| (t, b))
                    .map_err(|e| e.to_string())
            });
        match read {
            Ok((t, bytes)) => {
                media.insert(
                    src,
                    Media {
                        media_type: t.to_owned(),
                        data: base64::engine::general_purpose::STANDARD.encode(bytes),
                    },
                );
            }
            Err(e) => missing.push(format!("the walkthrough picture {src}: {e}")),
        }
    }
    for (src, m) in &media {
        scan_media(&inputs, &mut found, src, m);
    }
    if !found.is_empty() {
        return Err(protected::refusal_text("The export", &found));
    }
    let name = path.file_name().map_or_else(
        || "walkthrough.lgw".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    Ok((PageWalkthrough { name, text, media }, missing))
}

/// The walkthrough for the model at `model`, found beside it: of the `*.lgw` files in its
/// folder, the one whose text names the model's file (as a walkthrough's `needs:` and steps do),
/// or the only one there; none when there are several and none names it.
pub fn find_walkthrough(model: &Path) -> Option<PathBuf> {
    let dir = model
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = model.file_name()?.to_string_lossy().into_owned();
    let mut found: Vec<(PathBuf, bool)> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lgw")))
        .map(|p| {
            let names = std::fs::read_to_string(&p).is_ok_and(|t| t.contains(&name));
            (p, names)
        })
        .collect();
    found.sort();
    let naming: Vec<&PathBuf> = found.iter().filter(|(_, n)| *n).map(|(p, _)| p).collect();
    match (naming.as_slice(), found.as_slice()) {
        ([one], _) => Some((*one).clone()),
        ([], [(only, _)]) => Some(only.clone()),
        _ => None,
    }
}

/// What reading a model for a page found missing, said plainly; the page is made without it.
pub type Missing = Vec<String>;

/// The media type of a file's extension, if a page shows it in the Info tab (as the app does,
/// `logos-app`'s `infomedia.rs`).
pub fn media_type(extension: &str) -> Option<&'static str> {
    Some(match extension.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "ogv" => "video/ogg",
        _ => return None,
    })
}

/// `%20` and the other `%XX` escapes in a local path, decoded.
fn percent_decoded(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The addresses of the pictures and videos the Info text shows: Markdown images
/// (`![alt](address)`) and `<img src="address">`, as written, each once.
pub fn media_addresses(info: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |s: &str| {
        let s = s
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_matches(['<', '>']);
        if !s.is_empty() && !out.iter().any(|o| o == s) {
            out.push(s.to_owned());
        }
    };
    for (at, _) in info.match_indices("](") {
        // Only images: the bracket's text starts after a `![`.
        let before = &info[..at];
        let Some(open) = before.rfind('[') else {
            continue;
        };
        if open == 0 || &info[open - 1..open] != "!" {
            continue;
        }
        let rest = &info[at + 2..];
        if let Some(end) = rest.find(')') {
            add(&rest[..end]);
        }
    }
    let lower = info.to_ascii_lowercase();
    for (at, _) in lower.match_indices("<img") {
        let tag_end = lower[at..].find('>').map_or(lower.len(), |e| at + e);
        let tag = &info[at..tag_end];
        let tag_lower = &lower[at..tag_end];
        if let Some(s) = tag_lower.find("src=") {
            let value = &tag[s + 4..];
            let quote = value.chars().next().unwrap_or(' ');
            let value = if quote == '"' || quote == '\'' {
                value[1..].split(quote).next().unwrap_or("")
            } else {
                value
                    .split(|c: char| c.is_whitespace())
                    .next()
                    .unwrap_or("")
            };
            add(value);
        }
    }
    // A picture titled `video:<path>` is played as that video, so the page carries the video too.
    for (at, _) in info.match_indices("video:") {
        let Some(open) = info[..at]
            .chars()
            .next_back()
            .filter(|c| "\"'(".contains(*c))
        else {
            continue;
        };
        let close = if open == '(' { ')' } else { open };
        let rest = &info[at + "video:".len()..];
        let Some(end) = rest.find([close, '\n']) else {
            continue;
        };
        let path = rest[..end].trim();
        if !path.is_empty()
            && !path.contains("://")
            && !path.starts_with("//")
            && !out.iter().any(|o| o == path)
        {
            out.push(path.to_owned());
        }
    }
    out
}

fn is_web(src: &str) -> bool {
    let s = src.trim().to_ascii_lowercase();
    s.starts_with("http://") || s.starts_with("https://") || s.starts_with("//")
}

/// The most a picture or video may be; a page is meant to be passed around.
const MEDIA_LIMIT: u64 = 50 << 20;

/// Reads the picture or video `src` names: a file beside the model (`file:`, or a plain path to
/// a file that is there) or a resource bundled in the model (NetLogo's Resource Manager).
fn read_media(nlogox: &Nlogox, dir: &Path, src: &str) -> Result<Media, String> {
    let b64 = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let path = src.strip_prefix("file:").map(percent_decoded);
    let beside = path
        .clone()
        .map(|p| dir.join(p))
        .or_else(|| Some(dir.join(percent_decoded(src))).filter(|p| p.is_file()));
    if let Some(path) = beside {
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let media_type = media_type(extension)
            .ok_or_else(|| format!("{} isn't a picture or a video", path.display()))?;
        let size = std::fs::metadata(&path)
            .map_err(|_| format!("there is no file {}", path.display()))?
            .len();
        if size > MEDIA_LIMIT {
            return Err(format!("{} is larger than 50 MB", path.display()));
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        return Ok(Media {
            media_type: media_type.to_owned(),
            data: b64(&bytes),
        });
    }
    let found = nlogox
        .section("resources")
        .into_iter()
        .flat_map(|s| s.elements())
        .find(|e| {
            e.name == "resource" && nlogox.attribute_value(e, "name").as_deref() == Some(src)
        });
    let Some(e) = found else {
        return Err(format!(
            "{src} is neither a file beside the model nor a resource in it"
        ));
    };
    let extension = nlogox.attribute_value(e, "extension").unwrap_or_default();
    let media_type = media_type(&extension)
        .ok_or_else(|| format!("the resource {src} isn't a picture or a video"))?;
    let data: String = nlogox
        .element_text(e)
        .map_err(|e| e.to_string())?
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    Ok(Media {
        media_type: media_type.to_owned(),
        data,
    })
}

/// A title for a model from its file's name: words for the dashes and underscores.
pub fn title_of(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map_or_else(|| "Model".to_owned(), |s| s.to_string_lossy().into_owned());
    stem.replace(['-', '_'], " ")
}

/// Reads a model for a page: its file, the files its code includes and the media its Info
/// names, from its folder. What can't be read is in the second part, and left out.
pub fn read_model(path: &Path, title: Option<&str>) -> Result<(PageModel, Missing), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    model_from_text(path, text, title)
}

/// A model for a page from its text as an editor has it (unsaved edits included), with the
/// files beside `path` it includes and its Info names, as [`read_model`].
pub fn model_from_text(
    path: &Path,
    text: String,
    title: Option<&str>,
) -> Result<(PageModel, Missing), String> {
    let nlogox = Nlogox::parse(text.clone())
        .map_err(|e| format!("{} is not a readable model: {e}", path.display()))?;
    let dir = path
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let mut missing = Missing::new();
    let name = path.file_name().map_or_else(
        || "model.nlogox".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    let inputs = protected::ProtectedInputs::of_model_folder(&dir);
    if !inputs.refusals().is_empty() {
        return Err(protected::refusal_text("The export", inputs.refusals()));
    }
    let mut found = inputs.scan(&name, text.as_bytes());
    let code = nlogox.code().unwrap_or_default();
    let mut includes = Vec::new();
    for name in logos_syntax::structure_of([code.as_str()]).includes {
        match std::fs::read_to_string(dir.join(&name)) {
            Ok(t) => includes.push((name, t)),
            Err(e) => missing.push(format!("the included file {name}: {e}")),
        }
    }
    let mut media = std::collections::BTreeMap::new();
    let info = nlogox.info().unwrap_or_default();
    for src in media_addresses(&info) {
        if is_web(&src) {
            continue;
        }
        match read_media(&nlogox, &dir, &src) {
            Ok(m) => {
                media.insert(src, m);
            }
            Err(e) => missing.push(format!("the Info picture {src}: {e}")),
        }
    }
    // The model's data files travel in the page: `data/`, `logos.toml` and the notices
    // (`logos_nlogox::companions`), `behavior.toml`, the folders and files its code names.
    let mut sources = vec![code.as_str()];
    sources.extend(includes.iter().map(|(_, t)| t.as_str()));
    let carried = read_assets(&dir, &sources, &mut missing, &inputs, &mut found);
    for (include, t) in &includes {
        found.extend(inputs.scan(include, t.as_bytes()));
    }
    for (src, m) in &media {
        scan_media(&inputs, &mut found, src, m);
    }
    if inputs.needs_g4() {
        found.extend(protected::g4_findings(&dir, &info));
    }
    if !found.is_empty() {
        return Err(protected::refusal_text("The export", &found));
    }
    let title = title.map_or_else(|| title_of(path), str::to_owned);
    Ok((
        PageModel {
            name,
            title,
            text,
            includes,
            media,
            walkthrough: None,
            assets: carried.assets,
            license_notes: carried.license_notes,
            data_left_out: carried.left_out,
        },
        missing,
    ))
}

/// What a model's data files come to in a page.
#[derive(Debug, Default)]
struct Carried {
    assets: std::collections::BTreeMap<String, String>,
    license_notes: Vec<String>,
    left_out: Vec<String>,
}

/// The most a model's data may come to uncompressed before the export says so: a page of
/// more than this is slow to open and mail.
const BIG_DATA: u64 = 64 * 1024 * 1024;

/// The string literals in `code`, naively: what is between double quotes on one line.
fn string_literals(code: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for line in code.lines() {
        let mut parts = line.split('"');
        parts.next();
        while let (Some(inside), Some(_)) = (parts.next(), parts.next()) {
            out.push(inside);
        }
    }
    out
}

/// The files under `rel` (a folder beside the model), by path from the model's folder; links
/// are named in `skipped` and not followed.
fn walk_files(dir: &Path, rel: &str, files: &mut Vec<String>, skipped: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir.join(rel)) else {
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        let path = format!("{rel}/{name}");
        let Ok(t) = e.file_type() else { continue };
        if t.is_symlink() {
            skipped.push(path);
        } else if t.is_dir() {
            if !name.starts_with('.') {
                walk_files(dir, &path, files, skipped);
            }
        } else {
            files.push(path);
        }
    }
}

/// The folders and files beside the model that its code names (in a string, as `"my-data/"`
/// or `"my-data/a.csv"`), other than `data/`: folders as the whole folder, files as themselves.
/// Only what exists, inside the model's folder.
fn named_in_code(sources: &[&str], dir: &Path) -> (Vec<String>, Vec<String>) {
    let mut folders: Vec<String> = Vec::new();
    let mut files: Vec<String> = Vec::new();
    let mut top: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                let name = e.file_name().to_string_lossy().into_owned();
                if !name.starts_with('.') && !matches!(name.as_str(), "data" | "info" | "target") {
                    top.push(name);
                }
            }
        }
    }
    top.sort();
    for src in sources {
        for lit in string_literals(src) {
            let lit = lit.replace('\\', "/");
            if lit.is_empty()
                || lit.starts_with('/')
                || lit.split('/').any(|p| p == "..")
                || lit.contains(':')
            {
                continue;
            }
            for name in &top {
                if lit.starts_with(&format!("{name}/")) && !folders.contains(name) {
                    folders.push(name.clone());
                }
            }
            let lit = lit.trim_start_matches("./").to_owned();
            // The model, its walkthrough and the files it includes travel as themselves.
            if lit.ends_with(".nlogox") || lit.ends_with(".lgw") || lit.ends_with(".nls") {
                continue;
            }
            if std::fs::symlink_metadata(dir.join(&lit)).is_ok_and(|m| m.is_file())
                && !files.contains(&lit)
                && !lit.starts_with("data/")
            {
                files.push(lit);
            }
        }
    }
    (folders, files)
}

/// A file's gzip, in base 64: the page's way to carry a data file.
fn gzip_base64(bytes: &[u8]) -> Result<String, String> {
    use std::io::Write;
    let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(6));
    z.write_all(bytes).map_err(|e| e.to_string())?;
    let z = z.finish().map_err(|e| e.to_string())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(z))
}

/// The license a data folder says it is under, from a `LICENSE`, `LICENSE.md` or `COPYING` in it.
fn license_of(text: &str) -> &'static str {
    let head: String = text
        .chars()
        .take(400)
        .collect::<String>()
        .to_ascii_uppercase();
    if head.contains("GNU AFFERO") {
        "the GNU Affero General Public License"
    } else if head.contains("GNU LESSER") {
        "the GNU Lesser General Public License"
    } else if head.contains("GNU GENERAL PUBLIC LICENSE") {
        "the GNU General Public License"
    } else {
        "a license of its own"
    }
}

/// Reads the files of the model in `dir` that its page carries (see [`model_from_text`]).
fn read_assets(
    dir: &Path,
    sources: &[&str],
    missing: &mut Missing,
    inputs: &protected::ProtectedInputs,
    found: &mut Vec<protected::Rule>,
) -> Carried {
    let companions = logos_nlogox::companions::of(dir);
    let mut paths: Vec<String> = companions.files.clone();
    let mut skipped = companions.skipped.clone();
    if std::fs::symlink_metadata(dir.join("behavior.toml")).is_ok_and(|m| m.is_file()) {
        paths.push("behavior.toml".to_owned());
    }
    let (folders, files) = named_in_code(sources, dir);
    for folder in &folders {
        walk_files(dir, folder, &mut paths, &mut skipped);
    }
    paths.extend(files);
    paths.sort();
    paths.dedup();
    let mut out = Carried::default();
    let mut total: u64 = 0;
    for rel in paths {
        // The writer guard: a file with an instructor's answer keys is cleaned, one that cannot be cleared is left out.
        let read = std::fs::read(dir.join(&rel)).and_then(|b| {
            logos_nlogox::outbound::scrub(&rel, &b)
                .map(std::borrow::Cow::into_owned)
                .map_err(std::io::Error::other)
        });
        match read {
            Ok(bytes) => {
                total += bytes.len() as u64;
                found.extend(inputs.scan(&rel, &bytes));
                match gzip_base64(&bytes) {
                    Ok(z) => {
                        out.assets.insert(rel, z);
                    }
                    Err(e) => {
                        missing.push(format!("the data file {rel}: {e}"));
                        out.left_out.push(format!("the file {rel}"));
                    }
                }
            }
            Err(e) => {
                missing.push(format!("the data file {rel}: {e}"));
                out.left_out.push(format!("the file {rel}"));
            }
        }
    }
    for link in skipped {
        missing.push(format!(
            "{link}: a link is not followed, so the page does not carry it"
        ));
        out.left_out.push(format!("{link} (a link)"));
    }
    if total > BIG_DATA {
        missing.push(format!(
            "the data files come to {} MB: the page will be large and slow to open",
            total / (1024 * 1024)
        ));
    }
    // Data under terms of its own: a folder with its LICENSE beside the files says so.
    for rel in out.assets.keys() {
        let Some((folder, file)) = rel.rsplit_once('/') else {
            continue;
        };
        if !matches!(file, "LICENSE" | "LICENSE.md" | "LICENSE.txt" | "COPYING") {
            continue;
        }
        let text = std::fs::read_to_string(dir.join(rel)).unwrap_or_default();
        let notice = if out.assets.contains_key(&format!("{folder}/NOTICE.md")) {
            " and NOTICE.md"
        } else {
            ""
        };
        out.license_notes.push(format!(
            "The files in {folder}/ are under {}, with their own {file}{notice}, which travel in this page unchanged.",
            license_of(&text)
        ));
    }
    out
}

#[derive(Serialize)]
struct PageData<'a> {
    title: &'a str,
    series: bool,
    exported: &'a str,
    generator: &'a str,
    models: &'a [PageModel],
}

fn html_escaped(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Text that goes inside a `<script>` or `<style>` element as it is: refused if it holds what
/// would end the element early (`</script`), or change where it ends (in a script, `<!--` and
/// then `<script`, which HTML reads as a script inside a comment; `<!--` alone, as in marked's
/// patterns for HTML comments, changes nothing).
fn inert(what: &str, text: &str, element: &str) -> Result<(), String> {
    let lower = text.to_ascii_lowercase();
    let comment_then_script = element == "script"
        && lower
            .find("<!--")
            .is_some_and(|at| lower[at..].contains("<script"));
    if lower.contains(&format!("</{element}")) || comment_then_script {
        return Err(format!(
            "the page template's {what} holds </{element}, or <!-- and then <script, which would break the page"
        ));
    }
    Ok(())
}

/// The page: the template with `models` in it. A series (`series` true, or more than one
/// model) shows a picker and `title` over the models; one model shows its own title.
/// `exported` is the date the page says it was made, `generator` what made it ("Logos 1.0").
pub fn page(
    template: &Template,
    models: &[PageModel],
    title: &str,
    series: bool,
    exported: &str,
    generator: &str,
) -> Result<String, String> {
    if models.is_empty() {
        return Err("a page needs a model".into());
    }
    template.check()?;
    let series = series || models.len() > 1;
    let data = PageData {
        title,
        series,
        exported,
        generator,
        models,
    };
    // In a script element, `</` and `<!--` must not appear: in JSON strings they can be
    // written `<\/` and `<!--`, which read back the same.
    let json = serde_json::to_string(&data)
        .map_err(|e| e.to_string())?
        .replace("</", "<\\/")
        .replace("<!--", "<\\u0021--");
    let b64 = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let shown = if series {
        title
    } else {
        models[0].title.as_str()
    };
    Ok(format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"generator\" content=\"{generator}\">\n<title>{title}</title>\n\
         <style>\n{css}\n</style>\n</head>\n<body>\n\
         <div id=\"app\"><noscript>This page runs a model in your browser, which needs JavaScript.</noscript></div>\n\
         <script type=\"application/json\" id=\"logos-page\">{json}</script>\n\
         <script type=\"application/octet-stream\" id=\"logos-wasm\">{wasm}</script>\n\
         <script type=\"application/octet-stream\" id=\"logos-font\">{font}</script>\n\
         <script type=\"text/plain\" id=\"logos-worker\">{worker}</script>\n\
         <script>{page}</script>\n</body>\n</html>\n",
        generator = html_escaped(generator),
        title = html_escaped(shown),
        css = template.page_css,
        wasm = b64(&template.wasm_gz),
        font = b64(&template.font),
        worker = template.worker_js,
        page = template.page_js,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn template() -> Template {
        Template {
            page_js: "console.log('page')".into(),
            page_css: "body{}".into(),
            worker_js: "self.x=1".into(),
            wasm_gz: vec![1, 2, 3],
            font: vec![4, 5],
        }
    }

    const MODEL: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[__includes [\"extra.nls\"]\nto setup end]]></code>\n  <widgets>\n    <view x=\"0\" y=\"0\" width=\"100\" height=\"100\" minPxcor=\"-5\" maxPxcor=\"5\" minPycor=\"-5\" maxPycor=\"5\" patchSize=\"9\" fontSize=\"10\" wrappingAllowedX=\"true\" wrappingAllowedY=\"true\" frameRate=\"30\" showTickCounter=\"true\" tickCounterLabel=\"ticks\" />\n  </widgets>\n  <info><![CDATA[# A model\n\n![a picture](file:info/a%20b.png) and ![on the web](https://example.org/x.png) and <img src=\"file:info/c.gif\"> but [a link](file:info/d.png).]]></info>\n</model>\n";

    fn unpacked(m: &PageModel, path: &str) -> Vec<u8> {
        use std::io::Read;
        let z = base64::engine::general_purpose::STANDARD
            .decode(&m.assets[path])
            .unwrap();
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(&z[..])
            .read_to_end(&mut out)
            .unwrap();
        out
    }

    #[test]
    fn a_page_carries_the_data_folder_and_the_landscape_settings() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("data/relief")).unwrap();
        std::fs::create_dir_all(dir.path().join("data/private")).unwrap();
        std::fs::write(dir.path().join("data/relief/relief.asc"), "ncols 1").unwrap();
        std::fs::write(dir.path().join("data/private/secret.csv"), "no").unwrap();
        std::fs::write(dir.path().join("logos.toml"), "[landscape]\n").unwrap();
        std::fs::write(dir.path().join("behavior.toml"), "[b]\n").unwrap();
        std::fs::write(dir.path().join("extra.nls"), "to x end").unwrap();
        let (m, missing) =
            model_from_text(&dir.path().join("m.nlogox"), MODEL.to_owned(), None).unwrap();
        assert!(
            missing.iter().all(|m| m.contains("Info picture")),
            "{missing:?}"
        );
        assert!(m.data_left_out.is_empty());
        let names: Vec<_> = m.assets.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            ["behavior.toml", "data/relief/relief.asc", "logos.toml"]
        );
        assert_eq!(unpacked(&m, "data/relief/relief.asc"), b"ncols 1");
        let json = serde_json::to_string(&m).unwrap();
        assert!(json.contains("\"assets\""), "{json}");
    }

    #[test]
    fn a_page_carries_the_folders_and_files_the_code_names() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("my-data/sub")).unwrap();
        std::fs::create_dir_all(dir.path().join("unnamed")).unwrap();
        std::fs::write(dir.path().join("my-data/a.csv"), "x").unwrap();
        std::fs::write(dir.path().join("my-data/sub/b.csv"), "y").unwrap();
        std::fs::write(dir.path().join("unnamed/c.csv"), "z").unwrap();
        std::fs::write(dir.path().join("loose.csv"), "w").unwrap();
        std::fs::write(dir.path().join("other.csv"), "v").unwrap();
        std::fs::write(dir.path().join("extra.nls"), "to x end").unwrap();
        let model = MODEL.replace(
            "to setup end",
            "to setup print csv:from-file \"my-data/a.csv\" print csv:from-file \"loose.csv\" end",
        );
        let (m, missing) = model_from_text(&dir.path().join("m.nlogox"), model, None).unwrap();
        assert!(
            missing.iter().all(|m| m.contains("Info picture")),
            "{missing:?}"
        );
        let names: Vec<_> = m.assets.keys().map(String::as_str).collect();
        assert_eq!(names, ["loose.csv", "my-data/a.csv", "my-data/sub/b.csv"]);
        assert_eq!(unpacked(&m, "my-data/sub/b.csv"), b"y");
    }

    #[test]
    fn a_folder_with_its_own_license_is_noted_for_the_page() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("data/net")).unwrap();
        std::fs::write(dir.path().join("data/net/a.edges"), "1 2").unwrap();
        std::fs::write(
            dir.path().join("data/net/LICENSE"),
            "                    GNU GENERAL PUBLIC LICENSE\n  Version 3",
        )
        .unwrap();
        std::fs::write(dir.path().join("data/net/NOTICE.md"), "n").unwrap();
        std::fs::write(dir.path().join("extra.nls"), "to x end").unwrap();
        let (m, _) = model_from_text(&dir.path().join("m.nlogox"), MODEL.to_owned(), None).unwrap();
        assert_eq!(m.license_notes.len(), 1, "{:?}", m.license_notes);
        assert!(
            m.license_notes[0].contains("data/net/")
                && m.license_notes[0].contains("GNU General Public License")
                && m.license_notes[0].contains("NOTICE.md"),
            "{:?}",
            m.license_notes
        );
    }

    #[test]
    fn what_is_left_out_is_named_in_the_page_data() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("extra.nls"), "to x end").unwrap();
        let mut missing = Missing::new();
        // A folder where a file is listed: the read fails.
        std::fs::create_dir_all(dir.path().join("data")).unwrap();
        let inputs = protected::ProtectedInputs::of_model_folder(dir.path());
        let out = read_assets(
            dir.path(),
            &["\"data/\""],
            &mut missing,
            &inputs,
            &mut Vec::new(),
        );
        assert!(out.assets.is_empty() && out.left_out.is_empty());
        let json = serde_json::to_string(&PageModel {
            data_left_out: vec!["the file data/x.csv".to_owned()],
            ..model()
        })
        .unwrap();
        assert!(
            json.contains("\"dataLeftOut\":[\"the file data/x.csv\"]"),
            "{json}"
        );
    }

    #[test]
    fn media_addresses_are_images_only() {
        let info = "![a](file:x.png) [not](file:y.png) <IMG alt=\"z\" SRC='file:z.gif'> ![b](https://e.org/b.png \"t\")";
        assert_eq!(
            media_addresses(info),
            vec!["file:x.png", "https://e.org/b.png", "file:z.gif"]
        );
    }

    #[test]
    fn a_video_title_names_a_file_the_page_carries() {
        let info = "![Dust storm](file:info/still.png \"video:info/dust storm.mp4\") ![w](https://e.org/a.png \"video:https://e.org/v.mp4\") ![t](file:t.png \"video:file:info/dust storm.mp4\")";
        let found = media_addresses(info);
        assert!(
            found.contains(&"info/dust storm.mp4".to_owned()),
            "{found:?}"
        );
        assert!(
            found.contains(&"file:info/dust storm.mp4".to_owned()),
            "{found:?}"
        );
        assert!(!found.iter().any(|f| f.contains("v.mp4")), "{found:?}");
    }

    #[test]
    fn a_model_reads_with_its_includes_and_pictures() {
        let dir = tempfile::tempdir().unwrap();
        let model = dir.path().join("my-model.nlogox");
        std::fs::write(&model, MODEL).unwrap();
        std::fs::write(dir.path().join("extra.nls"), "to go end").unwrap();
        std::fs::create_dir(dir.path().join("info")).unwrap();
        std::fs::write(dir.path().join("info/a b.png"), [0x89, b'P', b'N', b'G']).unwrap();
        let (m, missing) = read_model(&model, None).unwrap();
        assert_eq!(m.name, "my-model.nlogox");
        assert_eq!(m.title, "my model");
        assert_eq!(m.text, MODEL, "the model's file goes in as written");
        assert_eq!(
            m.includes,
            vec![("extra.nls".to_owned(), "to go end".to_owned())]
        );
        assert_eq!(m.media.len(), 1);
        let png = &m.media["file:info/a%20b.png"];
        assert_eq!(png.media_type, "image/png");
        assert_eq!(png.data, "iVBORw==");
        // The GIF isn't there; the web picture and the link aren't carried.
        assert_eq!(missing.len(), 1, "{missing:?}");
        assert!(missing[0].contains("file:info/c.gif"));
    }

    #[test]
    fn a_walkthrough_is_found_beside_its_model_and_reads_with_its_pictures() {
        let dir = tempfile::tempdir().unwrap();
        let model = dir.path().join("cap.nlogox");
        std::fs::write(&model, MODEL).unwrap();
        // Alone in the folder, a walkthrough is the model's.
        let lgw = dir.path().join("part-1.lgw");
        let text = "---\ntitle: T\n---\n## A step\nimage: info/a.png | a picture\nimage: info\\b.gif | another\n\nText.\n";
        std::fs::write(&lgw, text).unwrap();
        assert_eq!(find_walkthrough(&model), Some(lgw.clone()));
        // With another beside it, the one that names the model's file.
        std::fs::write(dir.path().join("other.lgw"), "needs: other.nlogox").unwrap();
        assert_eq!(find_walkthrough(&model), None);
        std::fs::write(&lgw, format!("needs: cap.nlogox\n{text}")).unwrap();
        assert_eq!(find_walkthrough(&model), Some(lgw.clone()));
        std::fs::create_dir(dir.path().join("info")).unwrap();
        std::fs::write(dir.path().join("info/a.png"), [1u8, 2, 3]).unwrap();
        let (w, missing) = read_walkthrough(&lgw).unwrap();
        assert_eq!(w.name, "part-1.lgw");
        assert!(
            w.text.starts_with("needs: cap.nlogox"),
            "the file goes in as written"
        );
        assert_eq!(w.media.len(), 1);
        assert_eq!(w.media["info/a.png"].data, "AQID");
        assert_eq!(missing.len(), 1, "{missing:?}");
        assert!(
            missing[0].contains("info/b.gif"),
            "a backslash reads as a slash: {missing:?}"
        );
    }

    #[test]
    fn a_page_holds_the_model_safely() {
        let m = PageModel {
            name: "m.nlogox".into(),
            title: "M <1>".into(),
            text: "<code><![CDATA[show \"</script>\" ; <!-- ]]></code>".into(),
            includes: vec![],
            media: Default::default(),
            walkthrough: None,
            assets: Default::default(),
            license_notes: Vec::new(),
            data_left_out: Vec::new(),
        };
        let html = page(
            &template(),
            std::slice::from_ref(&m),
            "Series",
            false,
            "2026-11-16",
            "Logos",
        )
        .unwrap();
        assert!(html.contains("<title>M &lt;1&gt;</title>"));
        let start = html.find("id=\"logos-page\">").unwrap() + "id=\"logos-page\">".len();
        let end = start + html[start..].find("</script>").unwrap();
        let data: serde_json::Value = serde_json::from_str(&html[start..end]).unwrap();
        assert_eq!(
            data["models"][0]["text"], m.text,
            "the model reads back unchanged"
        );
        assert_eq!(data["series"], false);
        assert!(html.contains("id=\"logos-wasm\">AQID</script>"));
        // Two models make a series, under the series' title.
        let two = page(&template(), &[m.clone(), m], "Series", false, "d", "g").unwrap();
        assert!(two.contains("<title>Series</title>"));
    }

    /// A template's files as a build writes them, the binary ones only by their first bytes.
    fn template_file(name: &str) -> Vec<u8> {
        match name {
            "logos_web.wasm.gz" => vec![0x1f, 0x8b, 8, 0],
            "label-font.ttf" => vec![0, 1, 0, 0, 0, 1],
            "page.css" => b"body{}".to_vec(),
            _ => b"\"use strict\";(()=>{})();".to_vec(),
        }
    }

    #[test]
    fn a_start_page_in_place_of_a_file_is_a_missing_template() {
        assert!(Template::from_files(|name| Some(template_file(name))).is_ok());
        // An app built without the template answers every name with its own index.html.
        let index =
            b"\n<!DOCTYPE html>\n<html><body><script src=\"main.js\"></script></body></html>";
        let e = Template::from_files(|_| Some(index.to_vec())).unwrap_err();
        assert!(e.contains("no web page template"), "{e}");
        for missing in TEMPLATE_FILES {
            let e = Template::from_files(|name| {
                Some(if name == missing {
                    index.to_vec()
                } else {
                    template_file(name)
                })
            })
            .unwrap_err();
            assert!(e.contains(missing), "{e}");
        }
    }

    #[test]
    fn an_installed_template_is_found_among_the_programs_resources() {
        let (without, with) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let web = with.path().join(TEMPLATE_FOLDER);
        std::fs::create_dir(&web).unwrap();
        for name in TEMPLATE_FILES {
            std::fs::write(web.join(name), template_file(name)).unwrap();
        }
        std::fs::write(web.join("page.css"), "body{color:red}").unwrap();
        let dirs = [without.path().to_path_buf(), with.path().to_path_buf()];
        assert_eq!(
            Template::installed(&dirs).unwrap().page_css,
            "body{color:red}"
        );
    }

    /// The template the front end's build made, when there is one: CI builds it before the tests.
    #[test]
    fn the_built_template_makes_a_page() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/dist/web");
        if !dir.is_dir() {
            eprintln!("no {}: the built template isn't tested", dir.display());
            return;
        }
        let t = Template::from_dir(&dir).unwrap();
        let html = page(&t, &[model()], "t", false, "d", "g").unwrap();
        assert_eq!(html.matches("</script>").count(), 5);
    }

    #[test]
    fn a_template_that_would_break_the_page_is_refused() {
        let mut t = template();
        // marked's pattern for HTML comments is harmless on its own.
        t.page_js = "c = /<!--(?:-?>)/".into();
        assert!(page(&t, &[model()], "t", false, "d", "g").is_ok());
        t.page_js = "c = /<!--/; s = '<script>'".into();
        assert!(page(&t, &[model()], "t", false, "d", "g").is_err());
        t.page_js = "x = '</script>'".into();
        let m = PageModel {
            name: "m".into(),
            title: "m".into(),
            text: String::new(),
            includes: vec![],
            media: Default::default(),
            walkthrough: None,
            assets: Default::default(),
            license_notes: Vec::new(),
            data_left_out: Vec::new(),
        };
        assert!(page(&t, &[m], "t", false, "d", "g").is_err());
    }

    /// A model folder whose model reads the coarsened derivative of an invented site-location dataset kept under `data/private/`.
    fn protected_folder(info: &str, data: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::create_dir_all(p.join("data/private")).unwrap();
        std::fs::write(
            p.join("data/private/camps.csv"),
            "camp,x,y,keeper\nAlpha Hollow,523417.82,3712345.1,Quill Marrowby\n",
        )
        .unwrap();
        std::fs::write(
            p.join("data/private/camps.dictionary.toml"),
            "[sensitivity]\nclass = \"site-location\"\n",
        )
        .unwrap();
        std::fs::write(p.join("data/camps.derived.csv"), data).unwrap();
        std::fs::write(
            p.join("data/camps.derived.dictionary.toml"),
            "[sensitivity]\nclass = \"public\"\n",
        )
        .unwrap();
        std::fs::write(p.join("extra.nls"), "to x end").unwrap();
        // The land acknowledgement (invented) and the CARE citation in the Info.
        std::fs::create_dir_all(p.join("src")).unwrap();
        std::fs::write(
            p.join(protected::vocabulary::LAND_ACK_FILE),
            "An invented acknowledgement of an invented plain.\n",
        )
        .unwrap();
        let g4 = format!(
            "An invented acknowledgement of an invented plain.\n\nThe data follow the {} ({}).",
            protected::vocabulary::CARE_WORDS,
            protected::vocabulary::CARE_CITATION
        );
        std::fs::write(
            p.join("m.nlogox"),
            MODEL.replace("# A model", &format!("# A model\n\n{g4}\n\n{info}")),
        )
        .unwrap();
        dir
    }

    const DERIVED: &str = "camp,x,y\np-1a2b3c4d5e6f,525000,3715000\n";

    fn refused(dir: &Path) -> String {
        let e = read_model(&dir.join("m.nlogox"), None).unwrap_err();
        assert!(
            !e.contains("523417") && !e.contains("3712345") && !e.contains("Marrowby"),
            "{e}"
        );
        e
    }

    #[test]
    fn the_coarsened_derivative_exports() {
        let dir = protected_folder("", DERIVED);
        let (m, _) = read_model(&dir.path().join("m.nlogox"), None).unwrap();
        assert!(m.assets.contains_key("data/camps.derived.csv"));
        assert!(!m.assets.keys().any(|k| k.contains("private")));
    }

    #[test]
    fn a_raw_value_in_the_info_or_a_data_file_refuses_the_export() {
        let dir = protected_folder("The camp is at 523417.82.", DERIVED);
        assert!(refused(dir.path()).contains("protected-number"));
        let dir = protected_folder("", &format!("{DERIVED}x,3712345.1,0\n"));
        let e = refused(dir.path());
        assert!(
            e.contains("data/camps.derived.csv") && e.contains("column y"),
            "{e}"
        );
        // The raw file itself in data/, where a page would carry it.
        let dir = protected_folder("", DERIVED);
        std::fs::copy(
            dir.path().join("data/private/camps.csv"),
            dir.path().join("data/camps-raw.csv"),
        )
        .unwrap();
        assert!(refused(dir.path()).contains("data/camps-raw.csv"));
    }

    #[test]
    fn a_raw_value_in_a_walkthrough_refuses_the_export() {
        let dir = protected_folder("", DERIVED);
        let lgw = dir.path().join("tour.lgw");
        std::fs::write(&lgw, "title: A tour\n\nstep: Look at Alpha Hollow.\n").unwrap();
        let e = read_walkthrough(&lgw).unwrap_err();
        assert!(e.contains("protected-text") && !e.contains("Hollow"), "{e}");
    }

    #[test]
    fn a_withdrawn_dataset_refuses_the_export() {
        let dir = protected_folder("", DERIVED);
        std::fs::write(
            dir.path().join("data/private/camps.dictionary.toml"),
            "[sensitivity]\nclass = \"site-location\"\nwithdrawn = true\n",
        )
        .unwrap();
        assert!(refused(dir.path()).contains("dataset-withdrawn"));
    }

    /// A page of a model with protected inputs needs the land acknowledgement and the CARE
    /// citation in its Info.
    #[test]
    fn a_page_with_protected_inputs_needs_g4() {
        let dir = protected_folder("", DERIVED);
        std::fs::remove_file(dir.path().join(protected::vocabulary::LAND_ACK_FILE)).unwrap();
        assert!(refused(dir.path()).contains("info-g4-no-acknowledgement"));
        let dir = protected_folder("", DERIVED);
        let text = std::fs::read_to_string(dir.path().join("m.nlogox")).unwrap();
        std::fs::write(
            dir.path().join("m.nlogox"),
            text.replace(protected::vocabulary::CARE_CITATION, "a citation"),
        )
        .unwrap();
        assert!(refused(dir.path()).contains("info-g4-no-care-citation"));
        // A model of public data needs none.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("m.nlogox"), MODEL).unwrap();
        std::fs::write(dir.path().join("extra.nls"), "to x end").unwrap();
        read_model(&dir.path().join("m.nlogox"), None).unwrap();
    }

    /// An unreviewed dataset, and beside protected inputs a file the scan cannot read, refuse the
    /// page.
    #[test]
    fn unreviewed_data_and_unscannable_files_refuse_the_export() {
        let dir = protected_folder("", DERIVED);
        std::fs::write(
            dir.path().join("data/camps.xlsx"),
            b"PK\x03\x04\x14\x00not read",
        )
        .unwrap();
        let e = refused(dir.path());
        assert!(
            e.contains("file-unscannable") && e.contains("data/camps.xlsx"),
            "{e}"
        );
        let dir = protected_folder("", DERIVED);
        std::fs::write(
            dir.path().join("data/camps.derived.dictionary.toml"),
            "description = \"no class\"\n",
        )
        .unwrap();
        assert!(refused(dir.path()).contains("dataset-unreviewed"));
    }

    fn model() -> PageModel {
        PageModel {
            name: "m".into(),
            title: "m".into(),
            text: String::new(),
            includes: vec![],
            media: Default::default(),
            walkthrough: None,
            assets: Default::default(),
            license_notes: Vec::new(),
            data_left_out: Vec::new(),
        }
    }
}
