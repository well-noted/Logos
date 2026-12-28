//! What an export to NetLogo carries in the model's code, and how Logos reads it back.
//!
//! Two kinds of marked comment blocks, both of which NetLogo keeps as the comments they are:
//!
//! - The Logos block, at the end of the code: the files that hold what NetLogo has no place for
//!   (the diagram, `logos.toml`, the libraries' settings, experiment designs) and the list of
//!   Logos features the model uses, as JSON compressed with zlib, in base64 lines, with the
//!   SHA-256 of the JSON. The hash tells an untouched block from one edited in NetLogo, which
//!   is set aside rather than half read.
//!
//!   ```text
//!   ; --- @logos:block 1 ---
//!   ; (two lines saying what this is)
//!   ; sha256 <64 hex digits>
//!   ; eJy9VMtu2zAQ...
//!   ; --- @logos:end ---
//!   ```
//!
//! - Disabled code: lines NetLogo can't run, held as comments, followed by NetLogo code that
//!   stands in for them, so the model still compiles. The hash covers the held lines and the
//!   stand-in, so a block edited after the export is left as it is.
//!
//!   ```text
//!   ; --- @logos:disabled fetch ---
//!   ; sha256 <64 hex digits>
//!   ; to-report page [u]
//!   ;   report fetch:url u
//!   ; end
//!   to-report page [u]
//!     error "..."
//!   end
//!   ; --- @logos:end ---
//!   ```
//!
//! [`plan_import`] reads both from a model's code: the code with the disabled lines back and
//! the block taken out, and the files to restore beside the model.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::PROJECT_FILE;

/// The tag of the Logos block's first line.
pub const BLOCK_TAG: &str = "@logos:block";
/// The tag of a disabled block's first line.
pub const DISABLED_TAG: &str = "@logos:disabled";
/// The tag of the line that ends either kind of block.
pub const END_TAG: &str = "@logos:end";
/// The Logos block's format version, written after its tag.
pub const BLOCK_VERSION: u32 = 1;

const FORMAT: &str = "logos-block";
const HASH_PREFIX: &str = "; sha256 ";
/// Base64 characters per line, as MIME writes them.
const LINE: usize = 76;

fn end_line() -> String {
    format!("; --- {END_TAG} ---")
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The tag and argument of a `; --- @logos:<tag> <arg> ---` line.
fn marker(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim().strip_prefix(';')?.trim_start();
    let rest = rest.strip_prefix("---")?.trim();
    let rest = rest.strip_suffix("---")?.trim();
    let (tag, arg) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    tag.starts_with("@logos:").then_some((tag, arg.trim()))
}

/// A file the Logos block carries, by its name beside the model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarriedFile {
    pub name: String,
    pub text: String,
}

/// A field of the interface or of an experiment (a monitor, a button, a plot's or a pen's code, a
/// BehaviorSpace metric) that the export replaced with a stand-in because it names a primitive of
/// an extension NetLogo doesn't have; the original comes back on import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisabledWidget {
    /// The feature's id in the export's table.
    pub feature: String,
    /// Where the field is in the model file: child-element indices from the root.
    pub path: Vec<usize>,
    /// What it is, for the person: `monitor "sheep"`, `plot "x" pen "y" update code`.
    pub what: String,
    /// Who it is: the element's name and the `display` or `name` of each widget, plot, pen or
    /// experiment around it ([`field_identity`]). The original comes back only into the field
    /// with the same identity, so a widget deleted or moved in NetLogo can't send it elsewhere.
    #[serde(default)]
    pub identity: String,
    /// The text the model had.
    pub original: String,
    /// The text the export put there. The original comes back only where this is still the text.
    pub stand_in: String,
}

/// What the Logos block holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    /// The model's file name when it was exported, so files named after it (`<model>.flow.json`)
    /// follow a model saved under another name.
    pub model: String,
    /// The Logos features the model uses, by their ids in the export's feature table.
    pub features: Vec<String>,
    pub files: Vec<CarriedFile>,
    /// The interface and experiment fields the export replaced with stand-ins. Not written when
    /// there are none, so a block without them is as it was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub widgets: Vec<DisabledWidget>,
    /// What the export added to the end of the code before the block, taken off again on
    /// import so the code comes back as it was.
    #[serde(default)]
    pub separator: String,
}

#[derive(Serialize, Deserialize)]
struct Payload {
    format: String,
    version: u32,
    #[serde(flatten)]
    block: Block,
}

/// The code with the Logos block at its end (any block it had is replaced).
pub fn with_block(code: &str, block: &Block) -> String {
    let code = without_block(code).0;
    let separator = if code.is_empty() || code.ends_with("\n\n") {
        ""
    } else if code.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    // The writer guard (`logos_nlogox::outbound`): every file the block carries is cleaned of an
    // instructor's answer keys; one that cannot be cleared is not carried (fail closed).
    let files = block
        .files
        .iter()
        .filter_map(|f| {
            logos_nlogox::outbound::scrub_text(&f.name, &f.text)
                .ok()
                .map(|text| CarriedFile {
                    name: f.name.clone(),
                    text,
                })
        })
        .collect();
    let payload = Payload {
        format: FORMAT.into(),
        version: BLOCK_VERSION,
        block: Block {
            separator: separator.into(),
            files,
            ..block.clone()
        },
    };
    let json = serde_json::to_vec(&payload).expect("the block serializes");
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(&json).expect("compressing to memory");
    let encoded = STANDARD.encode(z.finish().expect("compressing to memory"));
    let mut out = format!("{code}{separator}; --- {BLOCK_TAG} {BLOCK_VERSION} ---\n");
    out.push_str(
        "; Logos keeps this model's diagram, settings and Logos features here, compressed, and\n\
         ; restores them when the model is opened in Logos. NetLogo ignores it.\n",
    );
    out.push_str(&format!("{HASH_PREFIX}{}\n", sha256_hex(&json)));
    for chunk in encoded.as_bytes().chunks(LINE) {
        out.push_str("; ");
        out.push_str(std::str::from_utf8(chunk).expect("base64 is ASCII"));
        out.push('\n');
    }
    out.push_str(&end_line());
    out.push('\n');
    out
}

/// What reading the Logos block found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockRead {
    /// The code has no Logos block.
    None,
    /// The block, as the export wrote it.
    Intact(Block),
    /// A block whose contents don't match its hash, or can't be read: edited after the export,
    /// or written by a newer Logos. The reason says which.
    SetAside(String),
}

/// The first `tag` block in `code` at or after `from`: its byte range (whole lines), its
/// argument, and whether it has its end line (one without runs to the end of the code).
fn find_block<'c>(code: &'c str, tag: &str, from: usize) -> Option<(usize, usize, &'c str, bool)> {
    let mut at = from;
    let mut start = None;
    for line in code[from..].split_inclusive('\n') {
        let next = at + line.len();
        match (start, marker(line)) {
            (None, Some((t, arg))) if t == tag => start = Some((at, arg)),
            (Some((s, arg)), Some((t, _))) if t == END_TAG => return Some((s, next, arg, true)),
            _ => {}
        }
        at = next;
    }
    start.map(|(s, arg)| (s, code.len(), arg, false))
}

/// The lines between a block's first line and its end line.
fn inner_lines(block: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = block.lines().skip(1).collect();
    if lines
        .last()
        .is_some_and(|l| marker(l).is_some_and(|(t, _)| t == END_TAG))
    {
        lines.pop();
    }
    lines
}

/// Reads the Logos block of `code`.
pub fn read_block(code: &str) -> BlockRead {
    let Some((start, end, version, _)) = find_block(code, BLOCK_TAG, 0) else {
        return BlockRead::None;
    };
    let set_aside = |why: &str| BlockRead::SetAside(why.to_owned());
    if version.parse::<u32>().ok() != Some(BLOCK_VERSION) {
        return set_aside(&format!(
            "the Logos block is version {version}, which this Logos doesn't read"
        ));
    }
    let mut hash = None;
    let mut data = String::new();
    for line in inner_lines(&code[start..end]) {
        let line = line.trim_end();
        if let Some(h) = line.strip_prefix(HASH_PREFIX) {
            hash = Some(h.trim().to_owned());
        } else if let Some(rest) = line.strip_prefix(';') {
            let rest = rest.trim_start();
            if !rest.is_empty()
                && rest
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
            {
                data.push_str(rest);
            }
        }
    }
    let edited = "the Logos block was edited after the export (its hash differs), so nothing was \
                  restored from it";
    let Some(hash) = hash else {
        return set_aside(edited);
    };
    let Ok(compressed) = STANDARD.decode(data.as_bytes()) else {
        return set_aside(edited);
    };
    let mut json = Vec::new();
    if flate2::read::ZlibDecoder::new(compressed.as_slice())
        .read_to_end(&mut json)
        .is_err()
        || sha256_hex(&json) != hash
    {
        return set_aside(edited);
    }
    match serde_json::from_slice::<Payload>(&json) {
        Ok(p) if p.format == FORMAT => BlockRead::Intact(p.block),
        _ => set_aside("the Logos block can't be read by this version of Logos"),
    }
}

/// The code without its Logos block, and the separator the export put before it (when the
/// block is intact, so it can be taken off too).
pub fn without_block(code: &str) -> (String, bool) {
    let Some((start, end, _, _)) = find_block(code, BLOCK_TAG, 0) else {
        return (code.to_owned(), false);
    };
    let mut before = code[..start].to_owned();
    if let BlockRead::Intact(b) = read_block(code)
        && before.ends_with(&b.separator)
    {
        before.truncate(before.len() - b.separator.len());
    }
    (before + &code[end..], true)
}

/// The lines from the start of the line holding `span.start` to the end of the line holding
/// `span.end - 1`, newline included.
pub fn whole_lines(code: &str, span: std::ops::Range<usize>) -> std::ops::Range<usize> {
    let bytes = code.as_bytes();
    let start = bytes[..span.start]
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |i| i + 1);
    let last = span.end.max(span.start + 1).min(code.len());
    if last == 0 {
        return 0..0;
    }
    let end = bytes[last - 1..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(code.len(), |i| last + i);
    start..end
}

fn disabled_hash(inner: &[&str]) -> String {
    let text: Vec<&str> = inner.iter().map(|l| l.trim_end()).collect();
    sha256_hex(text.join("\n").as_bytes())
}

/// `original` (whole lines of code) held as comments, followed by `stand_in`, in a block marked
/// with `feature`.
pub fn disabled_block(feature: &str, original: &str, stand_in: &str) -> String {
    let mut inner: Vec<String> = original
        .lines()
        .map(|l| {
            if l.is_empty() {
                ";".to_owned()
            } else {
                format!("; {l}")
            }
        })
        .collect();
    inner.extend(stand_in.lines().map(str::to_owned));
    let refs: Vec<&str> = inner.iter().map(String::as_str).collect();
    let mut out = format!(
        "; --- {DISABLED_TAG} {feature} ---\n{HASH_PREFIX}{}\n",
        disabled_hash(&refs)
    );
    for l in &inner {
        out.push_str(l);
        out.push('\n');
    }
    out.push_str(&end_line());
    out.push('\n');
    out
}

/// A disabled block found in code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disabled {
    pub feature: String,
    /// False when the block was edited after the export: it is left as it is.
    pub restored: bool,
}

/// The code with every intact disabled block back to the lines it held. Edited blocks are kept
/// as they are; the list says which was which.
pub fn restore_disabled(code: &str) -> (String, Vec<Disabled>) {
    let mut out = String::new();
    let mut found = Vec::new();
    let mut at = 0;
    while let Some((start, end, feature, closed)) = find_block(code, DISABLED_TAG, at) {
        out.push_str(&code[at..start]);
        let block = &code[start..end];
        let mut inner = inner_lines(block);
        let hash = inner
            .first()
            .and_then(|l| l.trim_end().strip_prefix(HASH_PREFIX))
            .map(str::to_owned);
        if hash.is_some() {
            inner.remove(0);
        }
        let restored = closed && hash.as_deref() == Some(disabled_hash(&inner).as_str());
        if restored {
            let newline = if block.contains("\r\n") { "\r\n" } else { "\n" };
            for l in inner.iter().filter(|l| l.starts_with(';')) {
                let l = l.trim_end_matches('\r');
                let l = &l[1..];
                out.push_str(l.strip_prefix(' ').unwrap_or(l));
                out.push_str(newline);
            }
        } else {
            out.push_str(block);
        }
        found.push(Disabled {
            feature: feature.to_owned(),
            restored,
        });
        at = end;
    }
    out.push_str(&code[at..]);
    (out, found)
}

/// A file import would write beside the model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Restore {
    /// The file's name beside the model.
    pub name: String,
    #[serde(skip)]
    pub text: String,
    /// What is there now.
    pub state: RestoreState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum RestoreState {
    /// No file there: import writes it.
    Absent,
    /// The same text is there already.
    Same,
    /// Another text is there: import keeps it.
    Kept,
    /// An included file with code the export disabled: import writes it with the code back.
    Updated,
}

/// What opening an exported model in Logos restores.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportPlan {
    /// The model's code with the disabled lines back and the Logos block taken out.
    #[serde(skip)]
    pub code: String,
    /// Whether the code changes.
    pub code_changed: bool,
    /// The Logos features the block lists.
    pub features: Vec<String>,
    /// Files restored beside the model, from the block and from disabled blocks in included
    /// files.
    pub files: Vec<Restore>,
    /// One line per thing done or not done, for the person.
    pub notes: Vec<String>,
    /// The interface and experiment fields the export replaced, to put back in the model file
    /// with [`restore_widgets`].
    #[serde(skip)]
    pub widgets: Vec<DisabledWidget>,
}

/// Who the field at `path` is: its element's name, then the `display` or `name` attribute of each
/// element on the way to it (a widget, a plot, a pen, an experiment), joined with `/`. `None` when
/// there is no element there.
pub fn field_identity(model: &logos_nlogox::Nlogox, path: &[usize]) -> Option<String> {
    let mut parts = Vec::new();
    for end in 2..path.len() {
        let e = model.root().at(&path[..end])?;
        let attr = model
            .attribute_value(e, "display")
            .or_else(|| model.attribute_value(e, "name"))
            .unwrap_or_default();
        parts.push(format!("{}:{attr}", e.name));
    }
    let own = model.root().at(path)?;
    parts.push(own.name.clone());
    Some(parts.join("/"))
}

/// Puts back the fields of the interface and of the experiments that an export replaced, each
/// where the model still has the stand-in; one that was edited since is left as it is. One line
/// for each, for the person.
pub fn restore_widgets(
    model: &mut logos_nlogox::Nlogox,
    widgets: &[DisabledWidget],
) -> Vec<String> {
    let mut notes = Vec::new();
    for w in widgets {
        let now = model
            .root()
            .at(&w.path)
            .and_then(|e| model.element_text(e).ok());
        let here = field_identity(model, &w.path);
        if now.as_deref() != Some(w.stand_in.as_str())
            || (!w.identity.is_empty() && here.as_deref() != Some(w.identity.as_str()))
        {
            // The block is taken off the code on import, so this is where the original goes
            // on being findable: in the note.
            let original: String = w.original.chars().take(300).collect();
            notes.push(format!(
                "{}: {} was edited, moved or deleted after the export, so it is left as it is; \
                 the original was: {}",
                w.feature,
                w.what,
                original.replace('\n', " ")
            ));
            continue;
        }
        match model.set_text(&w.path, &w.original) {
            Ok(()) => notes.push(format!("{}: {} is back", w.feature, w.what)),
            Err(e) => notes.push(format!(
                "{}: {} could not be put back: {e}",
                w.feature, w.what
            )),
        }
    }
    notes
}

impl ImportPlan {
    /// Whether there is anything to restore.
    pub fn is_empty(&self) -> bool {
        !self.code_changed
            && self.widgets.is_empty()
            && self
                .files
                .iter()
                .all(|f| !matches!(f.state, RestoreState::Absent | RestoreState::Updated))
    }
}

fn stem_of(name: &str) -> &str {
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
}

/// The name a carried file gets beside a model saved under another name: `Fire.flow.json`
/// exported with `Fire.nlogox` is `Fire 2.flow.json` beside `Fire 2.nlogox`.
fn renamed(name: &str, old_model: &str, new_model: &str) -> String {
    let (old, new) = (stem_of(old_model), stem_of(new_model));
    match name.strip_prefix(old).and_then(|r| r.strip_prefix('.')) {
        Some(rest) if old != new => format!("{new}.{rest}"),
        _ => name.to_owned(),
    }
}

/// `logos.toml` for the model under its new name: `[project] model` and the `[[files]]` paths
/// named after the model follow it. Text Logos can't read is kept as it is.
fn retarget_project(text: &str, old_model: &str, new_model: &str) -> String {
    if old_model == new_model {
        return text.to_owned();
    }
    let Ok(mut doc) = text.parse::<toml_edit::DocumentMut>() else {
        return text.to_owned();
    };
    if let Some(m) = doc.get_mut("project").and_then(|p| p.get_mut("model"))
        && m.as_str() == Some(old_model)
    {
        *m = toml_edit::value(new_model);
    }
    if let Some(files) = doc
        .get_mut("files")
        .and_then(|f| f.as_array_of_tables_mut())
    {
        for f in files.iter_mut() {
            for key in ["path", "dictionary"] {
                if let Some(p) = f.get_mut(key)
                    && let Some(s) = p.as_str()
                {
                    let r = renamed(s, old_model, new_model);
                    if r != s {
                        *p = toml_edit::value(r);
                    }
                }
            }
        }
    }
    doc.to_string()
}

/// What opening `model` (whose code is `code`) restores. `read` gives a file's text, or `None`
/// when there is none.
pub fn plan_import(model: &Path, code: &str, read: &dyn Fn(&Path) -> Option<String>) -> ImportPlan {
    let dir = model.parent().unwrap_or(Path::new(""));
    let model_name = model
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut notes = Vec::new();
    let mut files = Vec::new();
    let mut features = Vec::new();
    let mut widgets: Vec<DisabledWidget> = Vec::new();
    let restore = |name: String, text: String, files: &mut Vec<Restore>| {
        let state = match read(&dir.join(&name)) {
            None => RestoreState::Absent,
            Some(now) if now.replace("\r\n", "\n") == text.replace("\r\n", "\n") => {
                RestoreState::Same
            }
            Some(_) => RestoreState::Kept,
        };
        files.push(Restore { name, text, state });
    };

    let (restored, disabled) = restore_disabled(code);
    for d in &disabled {
        notes.push(if d.restored {
            format!("{}: the code the export disabled is back", d.feature)
        } else {
            format!(
                "{}: the disabled code was edited after the export (its hash differs), so it \
                 is left as it is",
                d.feature
            )
        });
    }
    match read_block(&restored) {
        BlockRead::None => {}
        BlockRead::SetAside(why) => notes.push(format!("{why}; it is left in the code")),
        BlockRead::Intact(block) => {
            features = block.features.clone();
            if !block.widgets.is_empty() {
                notes.push(format!(
                    "{} interface or experiment fields the export replaced with stand-ins are \
                     put back in the model file",
                    block.widgets.len()
                ));
            }
            widgets = block.widgets.clone();
            for f in &block.files {
                let name = renamed(&f.name, &block.model, &model_name);
                let text = if f.name == PROJECT_FILE {
                    retarget_project(&f.text, &block.model, &model_name)
                } else {
                    f.text.clone()
                };
                restore(name, text, &mut files);
            }
        }
    }
    let code_out = match read_block(&restored) {
        BlockRead::SetAside(_) => restored,
        _ => without_block(&restored).0,
    };
    // Included files the export disabled code in.
    for include in logos_syntax::structure_of([code_out.as_str()]).includes {
        let Some(text) = read(&dir.join(&include)) else {
            continue;
        };
        let (back, found) = restore_disabled(&text);
        if found.is_empty() {
            continue;
        }
        for d in &found {
            notes.push(if d.restored {
                format!(
                    "{}: the code the export disabled in {include} is back",
                    d.feature
                )
            } else {
                format!(
                    "{}: the disabled code in {include} was edited after the export, so it is \
                     left as it is",
                    d.feature
                )
            });
        }
        if back != text {
            files.push(Restore {
                name: include,
                text: back,
                state: RestoreState::Updated,
            });
        }
    }
    for f in &files {
        match f.state {
            RestoreState::Absent | RestoreState::Updated => {
                notes.push(format!("{}: restored", f.name))
            }
            RestoreState::Same => notes.push(format!("{}: already there", f.name)),
            RestoreState::Kept => notes.push(format!(
                "{}: a file with other content is there, so it is kept and the exported one is \
                 not restored",
                f.name
            )),
        }
    }
    ImportPlan {
        code_changed: code_out != code,
        code: code_out,
        features,
        files,
        notes,
        widgets,
    }
}

/// Writes the files the plan restores (those it found absent, and included files it re-enables
/// code in) beside `model`. Returns the files written.
pub fn write_restored(model: &Path, plan: &ImportPlan) -> Result<Vec<PathBuf>, String> {
    let dir = model.parent().unwrap_or(Path::new(""));
    let mut written = Vec::new();
    for f in plan
        .files
        .iter()
        .filter(|f| matches!(f.state, RestoreState::Absent | RestoreState::Updated))
    {
        let name = Path::new(&f.name);
        if name.is_absolute()
            || name
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err(format!("{} is outside the model's folder", f.name));
        }
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&path, &f.text).map_err(|e| format!("{}: {e}", path.display()))?;
        written.push(path);
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block() -> Block {
        Block {
            widgets: Vec::new(),
            model: "Fire.nlogox".into(),
            features: vec!["diagram".into(), "project-settings".into()],
            files: vec![
                CarriedFile {
                    name: "Fire.flow.json".into(),
                    text: "{\"format\":\"logos-flow\"}".into(),
                },
                CarriedFile {
                    name: PROJECT_FILE.into(),
                    text: "[project]\nmodel = \"Fire.nlogox\"\n\n[[files]]\npath = \"Fire.flow.json\"\nrole = \"config\"\n".into(),
                },
            ],
            separator: String::new(),
        }
    }

    #[test]
    fn the_block_reads_back_and_comes_off() {
        for code in ["to go\nend\n", "to go\nend", "", "to go\nend\n\n"] {
            let with = with_block(code, &block());
            assert!(with.lines().all(|l| l.starts_with(';') || code.contains(l)));
            let BlockRead::Intact(b) = read_block(&with) else {
                panic!("{with}");
            };
            assert_eq!(b.files, block().files);
            assert_eq!(without_block(&with).0, code, "{with:?}");
            // Written twice, the block is there once.
            assert_eq!(with_block(&with, &block()), with);
        }
    }

    #[test]
    fn crlf_lines_read_back() {
        let with = with_block("to go\nend\n", &block()).replace('\n', "\r\n");
        assert!(matches!(read_block(&with), BlockRead::Intact(_)));
    }

    #[test]
    fn an_edited_block_is_set_aside() {
        let with = with_block("to go\nend\n", &block());
        let data = with
            .lines()
            .skip_while(|l| !l.starts_with(HASH_PREFIX))
            .nth(1)
            .expect("a data line");
        let mut changed = data.to_owned();
        let last = changed.pop().unwrap();
        changed.push(if last == 'A' { 'B' } else { 'A' });
        let edited = with.replace(data, &changed);
        assert!(matches!(read_block(&edited), BlockRead::SetAside(_)));
        let dropped: String = with
            .lines()
            .filter(|l| !l.starts_with(HASH_PREFIX))
            .map(|l| format!("{l}\n"))
            .collect();
        assert!(matches!(read_block(&dropped), BlockRead::SetAside(_)));
        // Import leaves it in the code and says so.
        let plan = plan_import(Path::new("m/Fire.nlogox"), &edited, &|_| None);
        assert_eq!(plan.code, edited);
        assert!(plan.files.is_empty());
        assert!(
            plan.notes[0].contains("edited after the export"),
            "{:?}",
            plan.notes
        );
    }

    #[test]
    fn disabled_code_comes_back() {
        let code = "to go\n  tick\nend\n\nto-report page [u]\n  report fetch:url u\nend\n";
        let span = code.find("to-report").unwrap()..code.len();
        let lines = whole_lines(code, span.clone());
        assert_eq!(lines, span);
        let stand_in = "to-report page [u]\n  error \"disabled\"\nend\n";
        let disabled = format!(
            "{}{}",
            &code[..lines.start],
            disabled_block("fetch", &code[lines.clone()], stand_in)
        );
        assert!(disabled.contains("; --- @logos:disabled fetch ---\n; sha256 "));
        assert!(disabled.contains(";   report fetch:url u\n"));
        let (back, found) = restore_disabled(&disabled);
        assert_eq!(back, code);
        assert_eq!(
            found,
            [Disabled {
                feature: "fetch".into(),
                restored: true
            }]
        );
        // An empty line held in the block comes back empty.
        let gap = "to a\n\n  tick\nend\n";
        let held = disabled_block("x", gap, "to a\nend\n");
        assert_eq!(restore_disabled(&held).0, gap);
        // Edited in NetLogo: kept as it is.
        let edited = disabled.replace("error \"disabled\"", "error \"mine\"");
        let (kept, found) = restore_disabled(&edited);
        assert_eq!(kept, edited);
        assert!(!found[0].restored);
        let held_edit = disabled.replace(";   report fetch:url u", ";   report fetch:url \"x\"");
        assert!(!restore_disabled(&held_edit).1[0].restored);
    }

    #[test]
    fn import_restores_files_under_the_new_name() {
        let code = with_block("to go\nend\n", &block());
        let model = Path::new("out/Fire netlogo.nlogox");
        let plan = plan_import(model, &code, &|p| {
            (p == Path::new("out/Fire netlogo.flow.json")).then(|| "{}".to_owned())
        });
        assert_eq!(plan.code, "to go\nend\n");
        assert!(plan.code_changed);
        assert_eq!(plan.features, ["diagram", "project-settings"]);
        let names: Vec<(&str, RestoreState)> = plan
            .files
            .iter()
            .map(|f| (f.name.as_str(), f.state))
            .collect();
        assert_eq!(
            names,
            [
                ("Fire netlogo.flow.json", RestoreState::Kept),
                ("logos.toml", RestoreState::Absent)
            ]
        );
        let toml = &plan.files[1].text;
        assert!(toml.contains("model = \"Fire netlogo.nlogox\""), "{toml}");
        assert!(toml.contains("path = \"Fire netlogo.flow.json\""), "{toml}");
        // Nothing to restore in a model without marks.
        assert!(plan_import(model, "to go\nend\n", &|_| None).is_empty());
    }
}
