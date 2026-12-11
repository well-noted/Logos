//! Kept runs (`runs/<slug>/` beside a model): a run the user made in the app, made again from its seed and settings on the native
//! engine from the saved model, checked to end exactly as the live run did, and kept as a recording with every step (the same writer as
//! a model's reference recording) and `run.toml` (what it is, when it was kept, the settings, the seed, the steps and the model's stamp).
//! The run library lists these and the model's reference recording; a kept run can be renamed, given a picture, made again for a changed
//! model, or deleted, and nothing outside its own folder is touched.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use logos_geo::place::open::Descriptor;
use serde::Serialize;
use serde_json::{Value as Json, json};
use toml_edit::{DocumentMut, Item, Table, value};

use crate::{
    Hints, RunPlan, STAMP_VERSION, SetValue, StampState, code_of, model_stamp, parse_hints,
    recorded_grids, stamp_state, write_recording,
};

/// The folder kept runs go in, beside the model.
pub const RUNS_DIR: &str = "runs";
/// What a kept run is, in its folder.
pub const RUN_FILE: &str = "run.toml";
/// The picture of a kept run the user saved with it.
pub const PICTURE_FILE: &str = "picture.png";
/// The largest picture kept with a run.
pub const PICTURE_MAX: usize = 2 * 1024 * 1024;
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const RESERVED: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];
const SLUG_MAX: usize = 48;

/// A run's name as a folder name: lowercase a to z, 0 to 9 and `-` (anything else is a `-`), no `-` twice or at either end, at most 48
/// characters, never a name Windows keeps for itself (`con`, `com1`...), and `run` when nothing is left.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        let c = if c.is_ascii_lowercase() || c.is_ascii_digit() {
            c
        } else {
            '-'
        };
        if c == '-' && (out.is_empty() || out.ends_with('-')) {
            continue;
        }
        out.push(c);
    }
    let mut out: String = out.chars().take(SLUG_MAX).collect();
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        return "run".to_owned();
    }
    if RESERVED.contains(&out.as_str()) {
        out.push_str("-run");
    }
    out
}

/// [`slug`], with `-2`, `-3`... when `taken` says the name is in use (still at most 48 characters).
pub fn free_slug(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let base = slug(name);
    if !taken(&base) {
        return base;
    }
    for i in 2.. {
        let tail = format!("-{i}");
        let mut head: String = base.chars().take(SLUG_MAX - tail.len()).collect();
        while head.ends_with('-') {
            head.pop();
        }
        let s = format!("{head}{tail}");
        if !taken(&s) {
            return s;
        }
    }
    unreachable!()
}

/// What `run.toml` says.
#[derive(Debug, Clone, PartialEq)]
pub struct RunToml {
    pub name: String,
    /// When it was kept, UTC, RFC 3339.
    pub created: String,
    /// Who kept it: empty (Logos keeps no personal data in it).
    pub kept_by: String,
    /// The engine the live run ran on: `native` or `netlogo`.
    pub engine: String,
    pub logos_version: String,
    /// The model's file name.
    pub model: String,
    /// The model's stamp ([`model_stamp`]) when the run was made.
    pub model_sha256: String,
    /// The stamp's version (1 when the file has none).
    pub stamp: u64,
    pub seed: i64,
    pub steps: u32,
    /// Made again from the seed and settings, the run ended exactly as the live run did.
    pub verified: bool,
    /// When it was made again for a changed model (it was not checked against a live run then).
    pub remade: Option<String>,
    pub settings: Vec<(String, SetValue)>,
}

fn toml_value(v: &SetValue) -> toml_edit::Value {
    match v {
        SetValue::Number(x) => (*x).into(),
        SetValue::Flag(b) => (*b).into(),
        SetValue::Text(t) => t.as_str().into(),
    }
}

impl RunToml {
    /// The file's text: the keys in one order, the settings by name.
    pub fn to_text(&self) -> String {
        let mut doc = DocumentMut::new();
        doc["name"] = value(self.name.as_str());
        doc["created"] = value(self.created.as_str());
        doc["kept_by"] = value(self.kept_by.as_str());
        doc["engine"] = value(self.engine.as_str());
        doc["logos_version"] = value(self.logos_version.as_str());
        doc["model"] = value(self.model.as_str());
        doc["model_sha256"] = value(self.model_sha256.as_str());
        doc["stamp"] = value(self.stamp as i64);
        doc["seed"] = value(self.seed);
        doc["steps"] = value(i64::from(self.steps));
        doc["verified"] = value(self.verified);
        if let Some(r) = &self.remade {
            doc["remade"] = value(r.as_str());
        }
        let mut settings: Vec<&(String, SetValue)> = self.settings.iter().collect();
        settings.sort_by(|a, b| a.0.cmp(&b.0));
        let mut t = Table::new();
        for (k, v) in settings {
            t.insert(k, Item::Value(toml_value(v)));
        }
        doc["settings"] = Item::Table(t);
        doc.to_string()
    }

    pub fn parse(text: &str) -> Result<RunToml, String> {
        let doc: DocumentMut = text.parse().map_err(|e| format!("{RUN_FILE}: {e}"))?;
        let s = |k: &str| doc.get(k).and_then(Item::as_str).map(str::to_owned);
        let need = |k: &str| s(k).ok_or_else(|| format!("{RUN_FILE} has no {k}"));
        let mut settings = Vec::new();
        if let Some(t) = doc.get("settings").and_then(Item::as_table) {
            for (k, item) in t.iter() {
                let v = match item.as_value() {
                    Some(toml_edit::Value::Float(f)) => SetValue::Number(*f.value()),
                    Some(toml_edit::Value::Integer(i)) => SetValue::Number(*i.value() as f64),
                    Some(toml_edit::Value::Boolean(b)) => SetValue::Flag(*b.value()),
                    Some(toml_edit::Value::String(t)) => SetValue::Text(t.value().clone()),
                    _ => return Err(format!("{RUN_FILE}: the setting {k} is not a value")),
                };
                settings.push((k.to_owned(), v));
            }
        }
        Ok(RunToml {
            name: need("name")?,
            created: need("created")?,
            kept_by: s("kept_by").unwrap_or_default(),
            engine: s("engine").unwrap_or_default(),
            logos_version: s("logos_version").unwrap_or_default(),
            model: need("model")?,
            model_sha256: need("model_sha256")?,
            stamp: doc
                .get("stamp")
                .and_then(Item::as_integer)
                .and_then(|n| u64::try_from(n).ok())
                .unwrap_or(1),
            seed: doc
                .get("seed")
                .and_then(Item::as_integer)
                .ok_or_else(|| format!("{RUN_FILE} has no seed"))?,
            steps: doc
                .get("steps")
                .and_then(Item::as_integer)
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| format!("{RUN_FILE} has no steps"))?,
            verified: doc.get("verified").and_then(Item::as_bool).unwrap_or(false),
            remade: s("remade"),
            settings,
        })
    }

    /// As JSON, with the file's own keys.
    pub fn to_json(&self) -> Json {
        let mut j = json!({
            "name": self.name,
            "created": self.created,
            "kept_by": self.kept_by,
            "engine": self.engine,
            "logos_version": self.logos_version,
            "model": self.model,
            "model_sha256": self.model_sha256,
            "stamp": self.stamp,
            "seed": self.seed,
            "steps": self.steps,
            "verified": self.verified,
            "settings": settings_json(&self.settings),
        });
        if let (Some(r), Some(o)) = (&self.remade, j.as_object_mut()) {
            o.insert("remade".into(), json!(r));
        }
        j
    }
}

fn settings_json(settings: &[(String, SetValue)]) -> Json {
    Json::Object(
        settings
            .iter()
            .map(|(k, v)| (k.clone(), v.json()))
            .collect(),
    )
}

/// The time now, UTC, as RFC 3339 to the second.
pub fn now_utc() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// A path inside the folder it is joined to: relative, `/` between names, no `..`, no drive.
fn stays_inside(p: &str) -> bool {
    !p.is_empty()
        && !p.contains('\\')
        && !p.contains(':')
        && Path::new(p)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

fn model_dir(model: &Path) -> Result<&Path, String> {
    model
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| "the model has no folder".to_owned())
}

/// The folder of a run of the model: `runs/<name>` (a kept run), or with `reference` true also a folder under `reference/` or the one the
/// model's reference line names. Refuses anything else, and a folder that is a link or leads outside the model's folder.
pub fn run_dir(model: &Path, folder: &str, reference: bool) -> Result<PathBuf, String> {
    let folder = folder.trim_end_matches('/');
    let bad = || format!("{folder:?} is not a run of this model");
    if !stays_inside(folder) {
        return Err(bad());
    }
    let parts: Vec<&str> = folder.split('/').collect();
    let kept = parts.len() == 2 && parts[0] == RUNS_DIR && !parts[1].starts_with('.');
    let named = || {
        code_of(model)
            .ok()
            .and_then(|c| parse_hints(&c).reference)
            .is_some_and(|r| r.folder.trim_end_matches('/') == folder)
    };
    let ok = kept || (reference && (parts[0] == "reference" || named()));
    if !ok {
        return Err(bad());
    }
    let base = model_dir(model)?;
    let mut at = base.to_path_buf();
    for p in &parts {
        at.push(p);
        if std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(format!(
                "{folder:?} goes through a link, so Logos leaves it alone"
            ));
        }
    }
    if let (Ok(real), Ok(real_base)) = (at.canonicalize(), base.canonicalize())
        && !real.starts_with(&real_base)
    {
        return Err(bad());
    }
    Ok(at)
}

fn kept_dir(model: &Path, folder: &str) -> Result<PathBuf, String> {
    let dir = run_dir(model, folder, false)?;
    if !dir.join(RUN_FILE).is_file() {
        return Err(format!("{folder:?} is not a kept run"));
    }
    Ok(dir)
}

fn saved_stamp(model: &Path) -> Result<String, String> {
    model_stamp(model)
}

fn file_name(model: &Path) -> String {
    model
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A value as a recording writes it, for comparing two runs' grids: a value that is not a number (no data) is -9999, as in the files.
fn as_written(v: f64) -> u64 {
    (if v.is_finite() { v } else { -9999.0 }).to_bits()
}

/// What keeping a run takes: its name, the seed and steps it ran, the settings it had, the engine it ran on and Logos's version.
#[derive(Debug, Clone)]
pub struct KeepRequest {
    pub name: String,
    pub seed: i64,
    pub steps: u32,
    pub settings: Vec<(String, SetValue)>,
    pub engine: String,
    pub logos_version: String,
}

/// A kept run.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    pub name: String,
    /// `runs/<slug>`, with `/`.
    pub folder: String,
    /// What happened, in plain words.
    pub said: String,
}

/// The grids a kept run of the saved model compares, as `(name, reporter)`: the ones its recording writes.
pub fn kept_grids(model: &Path) -> Result<Vec<(String, String)>, String> {
    Ok(recorded_grids(&parse_hints(&code_of(model)?)))
}

fn hints_and_place(model: &Path) -> Result<(Hints, logos_geo::place::open::Place), String> {
    let descriptor = Descriptor::read(model_dir(model)?).map_err(|e| e.to_string())?;
    Ok((parse_hints(&code_of(model)?), descriptor.place))
}

fn plan_of(name: &str, seed: i64, steps: u32, settings: &[(String, SetValue)]) -> RunPlan {
    RunPlan {
        label: name.to_owned(),
        steps,
        seed: Some(seed),
        sets: settings.to_vec(),
        settings: settings.iter().map(|(k, _)| k.clone()).collect(),
        frames: true,
    }
}

/// A folder under `runs/` for making a run in, which the library does not list (its name starts with a dot).
fn scratch(model: &Path, what: &str) -> Result<PathBuf, String> {
    let runs = model_dir(model)?.join(RUNS_DIR);
    std::fs::create_dir_all(&runs).map_err(|e| format!("{}: {e}", runs.display()))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Ok(runs.join(format!(".{what}-{}-{stamp}", std::process::id())))
}

/// Keeps a run: makes it again on the native engine from the saved model (the settings, `random-seed`, setup, then go `steps` times,
/// with every step as frames) in a folder of its own under `runs/`, and compares its final grids, bit for bit, with `live` (the live
/// run's, by the names [`kept_grids`] gives). The same: the folder becomes `runs/<slug>/` with `run.toml`. Different: nothing is kept.
pub fn keep(
    model: &Path,
    request: &KeepRequest,
    live: &BTreeMap<String, Vec<f64>>,
) -> Result<Kept, String> {
    let name = request.name.trim();
    if name.is_empty() {
        return Err("Give the run a name.".into());
    }
    let (hints, place) = hints_and_place(model)?;
    let tmp = scratch(model, "keeping")?;
    let plan = plan_of(name, request.seed, request.steps, &request.settings);
    let made = match write_recording(model, &place, &hints, &tmp, &plan) {
        Ok(m) => m,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(format!("The run could not be made again: {e}"));
        }
    };
    let same = made.grids.iter().all(|(g, values)| {
        live.get(g).is_some_and(|l| {
            l.len() == values.len()
                && l.iter()
                    .zip(values)
                    .all(|(a, b)| as_written(*a) == as_written(*b))
        })
    });
    if !same {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err("Made again from the same seed and settings, the run ends differently, so it can't be kept exactly. This happens when a setting was changed or another button was pressed during the run.".into());
    }
    let runs = model_dir(model)?.join(RUNS_DIR);
    let s = free_slug(name, |s| runs.join(s).exists());
    let dir = runs.join(&s);
    std::fs::rename(&tmp, &dir).map_err(|e| {
        let _ = std::fs::remove_dir_all(&tmp);
        format!("{}: {e}", dir.display())
    })?;
    let toml = RunToml {
        name: name.to_owned(),
        created: now_utc(),
        kept_by: String::new(),
        engine: request.engine.clone(),
        logos_version: request.logos_version.clone(),
        model: file_name(model),
        model_sha256: saved_stamp(model)?,
        stamp: STAMP_VERSION,
        seed: request.seed,
        steps: request.steps,
        verified: true,
        remade: None,
        settings: request.settings.clone(),
    };
    std::fs::write(dir.join(RUN_FILE), toml.to_text())
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    let folder = format!("{RUNS_DIR}/{s}");
    Ok(Kept {
        name: name.to_owned(),
        said: format!(
            "Kept \"{name}\" in {folder}: made again from the same seed and settings, it ends exactly as this run did."
        ),
        folder,
    })
}

/// One run in the library.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunEntry {
    /// `kept` or `reference`.
    pub kind: String,
    /// Relative to the model's folder, with `/`.
    pub folder: String,
    pub name: String,
    /// When it was kept (none for the reference recording).
    pub created: Option<String>,
    /// Each setting's value: a number, true or false, or a string.
    pub settings: BTreeMap<String, Json>,
    pub seed: Option<i64>,
    pub steps: u32,
    /// The saved model has changed since the run was made (in a way that can change results).
    pub stale: bool,
    /// The run was made with an older stamp, which can't be compared with the saved model's: neither stale nor current.
    pub older_stamp: bool,
    pub has_frames: bool,
    pub has_picture: bool,
}

fn read_json(path: &Path) -> Result<Json, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The model's reference recording (when its line names one and it is there) and every kept run, the reference first, then the kept
/// runs newest first.
pub fn list(model: &Path) -> Result<Vec<RunEntry>, String> {
    let dir = model_dir(model)?;
    let stamp = saved_stamp(model)?;
    let mut out = Vec::new();
    if let Some(r) = code_of(model).ok().and_then(|c| parse_hints(&c).reference)
        && let Ok(rd) = run_dir(model, &r.folder, true)
        && let Ok(rec) = read_json(&rd.join("recording.json"))
    {
        out.push(RunEntry {
            kind: "reference".into(),
            folder: r.folder.trim_end_matches('/').to_owned(),
            name: rec["label"].as_str().unwrap_or(&r.label).to_owned(),
            created: None,
            settings: rec["settings"]
                .as_object()
                .map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                .unwrap_or_default(),
            seed: rec["seed"].as_i64(),
            steps: rec["steps"].as_u64().unwrap_or(0) as u32,
            stale: state_of(&rec, None, &stamp) == StampState::Changed,
            older_stamp: state_of(&rec, None, &stamp) == StampState::Older,
            has_frames: rec.get("frames").is_some(),
            has_picture: rd.join(PICTURE_FILE).is_file(),
        });
    }
    let mut kept = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir.join(RUNS_DIR)) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let is_dir = e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink());
            if !is_dir || name.starts_with('.') {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(e.path().join(RUN_FILE)) else {
                continue;
            };
            let Ok(t) = RunToml::parse(&text) else {
                continue;
            };
            let has_frames = read_json(&e.path().join("recording.json"))
                .is_ok_and(|r| r.get("frames").is_some());
            kept.push(RunEntry {
                kind: "kept".into(),
                folder: format!("{RUNS_DIR}/{name}"),
                name: t.name.clone(),
                created: Some(t.created.clone()),
                settings: t
                    .settings
                    .iter()
                    .map(|(k, v)| (k.clone(), v.json()))
                    .collect(),
                seed: Some(t.seed),
                steps: t.steps,
                stale: state_of(&Json::Null, Some(&t), &stamp) == StampState::Changed,
                older_stamp: state_of(&Json::Null, Some(&t), &stamp) == StampState::Older,
                has_frames,
                has_picture: e.path().join(PICTURE_FILE).is_file(),
            });
        }
    }
    kept.sort_by(|a, b| b.created.cmp(&a.created).then(a.folder.cmp(&b.folder)));
    out.extend(kept);
    Ok(out)
}

/// Every step of a run, read back.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FramesData {
    /// Each step's ticks (step 0 is after setup).
    pub ticks: Vec<Option<f64>>,
    /// Each grid's values at each step (no data as 0, as in `grids`).
    pub grids: BTreeMap<String, Vec<Vec<f64>>>,
    /// `frames/steps.json` as it is.
    pub steps: Json,
    /// `frames/turtles.json` as it is.
    pub turtles: Json,
}

/// A run read back: its `recording.json`, its `run.toml` as JSON (none for the reference), its final grids, its frames when it has them,
/// and whether the saved model has changed since it was made.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunData {
    pub recording: Json,
    pub run: Option<Json>,
    pub grids: BTreeMap<String, Vec<f64>>,
    pub frames: Option<FramesData>,
    /// The saved model has changed since the run was made.
    pub stale: bool,
    /// Made with an older stamp, which can't be compared.
    pub older_stamp: bool,
}

/// How a run's stamp (its run.toml's, else its recording.json's) stands against the saved model's.
fn state_of(rec: &Json, run: Option<&RunToml>, now: &str) -> StampState {
    match run {
        Some(t) => stamp_state(Some(&t.model_sha256), Some(t.stamp), now),
        None => stamp_state(rec["model_sha256"].as_str(), rec["stamp"].as_u64(), now),
    }
}

fn grid_name(rel: &str) -> String {
    Path::new(rel)
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn cell(token: &str) -> f64 {
    match token.parse::<f64>() {
        Ok(v) if v.is_finite() && v != -9999.0 => v,
        _ => 0.0,
    }
}

/// Reads a run of the model (`reference/...` or `runs/...`).
pub fn read(model: &Path, folder: &str) -> Result<RunData, String> {
    let dir = run_dir(model, folder, true)?;
    let recording = read_json(&dir.join("recording.json"))?;
    if recording["format"] != 1 {
        return Err("this recording is in a format this app does not read".into());
    }
    let listed = |key: &str| -> Result<Vec<String>, String> {
        let mut v = Vec::new();
        for g in recording[key].as_array().cloned().unwrap_or_default() {
            let rel = g.as_str().unwrap_or_default().to_owned();
            if !stays_inside(&rel) {
                return Err(format!("{rel:?} is not a file inside the recording"));
            }
            v.push(rel);
        }
        Ok(v)
    };
    let mut grids = BTreeMap::new();
    for rel in listed("grids")? {
        let text = std::fs::read_to_string(dir.join(&rel)).map_err(|e| format!("{rel}: {e}"))?;
        let raster = logos_geo::io::parse_ascii_grid(&text).map_err(|e| format!("{rel}: {e}"))?;
        grids.insert(
            grid_name(&rel),
            raster
                .values
                .iter()
                .map(|v| if v.is_finite() { *v } else { 0.0 })
                .collect(),
        );
    }
    let frames = if recording.get("frames").is_some() {
        let mut fg = BTreeMap::new();
        let (mut steps, mut turtles) = (Json::Null, Json::Null);
        for rel in listed("frames")? {
            let path = dir.join(&rel);
            match rel.rsplit('/').next().unwrap_or_default() {
                "steps.json" => steps = read_json(&path)?,
                "turtles.json" => turtles = read_json(&path)?,
                f if f.ends_with(".txt") => {
                    let text = std::fs::read_to_string(&path).map_err(|e| format!("{rel}: {e}"))?;
                    let rows: Vec<Vec<f64>> = text
                        .lines()
                        .map(|l| l.split_ascii_whitespace().map(cell).collect())
                        .collect();
                    fg.insert(grid_name(&rel), rows);
                }
                _ => {}
            }
        }
        let ticks = steps
            .as_array()
            .map(|a| a.iter().map(|s| s["tick"].as_f64()).collect())
            .unwrap_or_default();
        Some(FramesData {
            ticks,
            grids: fg,
            steps,
            turtles,
        })
    } else {
        None
    };
    let run = match std::fs::read_to_string(dir.join(RUN_FILE)) {
        Ok(text) => Some(RunToml::parse(&text)?),
        Err(_) => None,
    };
    let stamp = saved_stamp(model)?;
    let state = state_of(&recording, run.as_ref(), &stamp);
    Ok(RunData {
        stale: state == StampState::Changed,
        older_stamp: state == StampState::Older,
        run: run.map(|t| t.to_json()),
        recording,
        grids,
        frames,
    })
}

/// Renames a kept run: `run.toml`'s name and `recording.json`'s label (written as the writer writes it), and the folder to the new
/// name's slug. Returns the new folder.
pub fn rename(model: &Path, folder: &str, name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the run a name.".into());
    }
    let dir = kept_dir(model, folder)?;
    let mut t = RunToml::parse(
        &std::fs::read_to_string(dir.join(RUN_FILE)).map_err(|e| format!("{RUN_FILE}: {e}"))?,
    )?;
    let rec_path = dir.join("recording.json");
    let mut rec = read_json(&rec_path)?;
    t.name = name.to_owned();
    rec["label"] = json!(name);
    let mut text = serde_json::to_string_pretty(&rec).map_err(|e| e.to_string())?;
    text.push('\n');
    std::fs::write(&rec_path, text).map_err(|e| format!("{}: {e}", rec_path.display()))?;
    std::fs::write(dir.join(RUN_FILE), t.to_text()).map_err(|e| format!("{RUN_FILE}: {e}"))?;
    let current = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let runs = model_dir(model)?.join(RUNS_DIR);
    let wanted = slug(name);
    if wanted == current {
        return Ok(format!("{RUNS_DIR}/{current}"));
    }
    let s = free_slug(name, |s| s != current && runs.join(s).exists());
    if s == current {
        return Ok(format!("{RUNS_DIR}/{current}"));
    }
    std::fs::rename(&dir, runs.join(&s)).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(format!("{RUNS_DIR}/{s}"))
}

/// Deletes a kept run: exactly its folder under `runs/`, nothing else.
pub fn delete(model: &Path, folder: &str) -> Result<(), String> {
    let dir = kept_dir(model, folder)?;
    let meta = std::fs::symlink_metadata(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(format!("{folder:?} is not a folder of its own"));
    }
    std::fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))
}

/// Keeps a PNG picture with a run (at most 2 MB).
pub fn set_picture(model: &Path, folder: &str, png: &[u8]) -> Result<(), String> {
    let dir = kept_dir(model, folder)?;
    if png.len() > PICTURE_MAX {
        return Err("The picture is larger than 2 MB.".into());
    }
    if !png.starts_with(&PNG_SIGNATURE) {
        return Err("The picture is not a PNG image.".into());
    }
    std::fs::write(dir.join(PICTURE_FILE), png).map_err(|e| format!("{}: {e}", dir.display()))
}

/// The picture kept with a run, if it has one.
pub fn picture(model: &Path, folder: &str) -> Result<Option<Vec<u8>>, String> {
    let dir = run_dir(model, folder, true)?;
    match std::fs::read(dir.join(PICTURE_FILE)) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", dir.display())),
    }
}

/// Makes a kept run again on the saved model (a changed one) from its `run.toml`'s settings, seed and steps, with the same writer:
/// its recording and frames are replaced, and `run.toml` gets the model's new stamp (and says it was remade, not checked against a
/// live run).
pub fn remake(model: &Path, folder: &str) -> Result<String, String> {
    let dir = kept_dir(model, folder)?;
    let mut t = RunToml::parse(
        &std::fs::read_to_string(dir.join(RUN_FILE)).map_err(|e| format!("{RUN_FILE}: {e}"))?,
    )?;
    let (hints, place) = hints_and_place(model)?;
    let tmp = scratch(model, "remaking")?;
    let plan = plan_of(&t.name, t.seed, t.steps, &t.settings);
    if let Err(e) = write_recording(model, &place, &hints, &tmp, &plan) {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(format!("The run could not be made again: {e}"));
    }
    for old in ["recording.json", "grids", "frames"] {
        let p = dir.join(old);
        if p.is_dir() {
            std::fs::remove_dir_all(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        } else if p.is_file() {
            std::fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    for new in ["recording.json", "grids", "frames"] {
        let from = tmp.join(new);
        if from.exists() {
            std::fs::rename(&from, dir.join(new))
                .map_err(|e| format!("{}: {e}", from.display()))?;
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
    t.model_sha256 = saved_stamp(model)?;
    t.stamp = STAMP_VERSION;
    t.verified = false;
    t.remade = Some(now_utc());
    std::fs::write(dir.join(RUN_FILE), t.to_text()).map_err(|e| format!("{RUN_FILE}: {e}"))?;
    Ok(format!(
        "Made \"{}\" again from its seed and settings on the saved model.",
        t.name
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slug_is_a_safe_folder_name() {
        assert_eq!(slug("Dry Year, take 2!"), "dry-year-take-2");
        assert_eq!(slug("  --A--B--  "), "a-b");
        assert_eq!(slug("Été 1934"), "t-1934");
        assert_eq!(slug("日本"), "run");
        assert_eq!(slug(""), "run");
        assert_eq!(slug("CON"), "con-run");
        assert_eq!(slug("lpt9"), "lpt9-run");
        assert_eq!(slug("com10"), "com10");
        let long = "a".repeat(30) + " " + &"b".repeat(30);
        assert_eq!(slug(&long).len(), 48);
        assert!(!slug(&("x".repeat(47) + " y")).ends_with('-'));
        let taken = ["dry", "dry-2"];
        assert_eq!(free_slug("Dry", |s| taken.contains(&s)), "dry-3");
        assert_eq!(free_slug("Wet", |s| taken.contains(&s)), "wet");
        let l48 = "c".repeat(48);
        let got = free_slug(&l48, |s| s == l48);
        assert_eq!(got.len(), 48);
        assert!(got.ends_with("-2"));
    }

    #[test]
    fn run_toml_reads_back_what_it_wrote() {
        let t = RunToml {
            name: "A dry \"year\" — 1934".into(),
            created: "2026-11-13T10:00:00Z".into(),
            kept_by: String::new(),
            engine: "native".into(),
            logos_version: "0.0.0".into(),
            model: "M.nlogox".into(),
            model_sha256: "ab".repeat(32),
            stamp: 2,
            seed: -42,
            steps: 24,
            verified: true,
            remade: None,
            settings: vec![
                ("rain?".into(), SetValue::Flag(false)),
                ("a-number".into(), SetValue::Number(0.1)),
                ("period".into(), SetValue::Text("1930-39 \"Dust\"".into())),
                ("whole".into(), SetValue::Number(79.0)),
            ],
        };
        let text = t.to_text();
        assert!(text.starts_with("name = "), "{text}");
        let back = RunToml::parse(&text).unwrap();
        let mut sorted = t.clone();
        sorted.settings.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(back, sorted);
        assert_eq!(back.to_text(), text, "the same text again");
        assert_eq!(t.to_json()["settings"]["rain?"], false);
    }
}
