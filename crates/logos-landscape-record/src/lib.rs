//! What a landscape model's view needs from a run: its view hints, its patch grids, and recordings
//! of a run.
//!
//! The crate holds three things:
//!
//! - **Hints** ([`Hints`]): what the `; @view3d...` comment lines in a model's code say (the same
//!   lines the 3D view reads): which variable is the height, the color, the river, the canals,
//!   the named classes, the counts to show, and the recorded run to compare with.
//! - **Recordings** (this file and `runs`): the patch grids a run produces, read from a run on
//!   the native engine in a bridge process of its own, and a *recording* of a run (the grids the
//!   view needs and `recording.json`, stamped with the model's hash, the settings and the
//!   counts). `runs` keeps the runs a user made in the app: each is made again from its seed and
//!   settings on the saved model, checked to end exactly as the live run did, and kept with every
//!   step.
//! - **The stamp** (`stamp`): what a recording or kept run says it was made from, so the app can
//!   tell when the model has changed in a way that can change results.
//!
//! The one rule: `logos landscape export --recording` and the app's "make the recording" button
//! both make a recording with this code, so the files are the same whichever makes them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_geo::place::open::{Descriptor, Place};
use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};

/// Protected inputs (the datasets' provenance in `recording.json`), from `logos-protected-data`.
pub use logos_protected_data as protected;
pub mod runs;
pub mod stamp;

pub use stamp::{STAMP_VERSION, StampState, model_stamp, stamp_state};

/// What a model's `; @view3d...` comment lines say (the same lines the 3D view reads).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Hints {
    pub height: Option<String>,
    pub color: Option<String>,
    pub river: Option<String>,
    /// A reporter that is above 0 on the patches the model counts as river (`; @logos:view3d-river "..."`), read as the grid `river-band`.
    pub river_where: Option<String>,
    pub above: f64,
    pub canal: Option<String>,
    pub order: Option<String>,
    pub flow: Option<String>,
    pub names: Option<String>,
    /// `(variable, value, label)` for each named class.
    pub classes: Vec<(String, f64, String)>,
    /// `(label, part reporter, whole reporter)` for each count the view shows ("12 of 40 fields watered").
    pub counts: Vec<(String, String, String)>,
    /// The recorded run the view can compare with (`; @logos:view3d-reference "A usual year" reference/usual-year river-flow seepage ...`).
    pub reference: Option<Reference>,
    /// The reporters of the `; @view3d-tint` lines, in order: a recording keeps each as the grid `tint-0`, `tint-1`... so the
    /// recorded picture shows what the live one does.
    pub tints: Vec<String>,
    /// The globals the `; @view3d-show` lines name (the values shown under the title), in order.
    pub shows: Vec<String>,
    /// The reporter of the `; @view3d-haze` line: how thick the haze over the picture is.
    pub haze: Option<String>,
}

/// A recording the model ships: what it is called, the folder (from the model's own), the setting that names the scenario, and the other settings that must match it.
#[derive(Debug, Clone, PartialEq)]
pub struct Reference {
    pub label: String,
    pub folder: String,
    pub scenario: String,
    pub others: Vec<String>,
}

/// What a model's setting can be given: a number (a slider), true or false (a switch), or text (a chooser's or an input box's string).
#[derive(Debug, Clone, PartialEq)]
pub enum SetValue {
    Number(f64),
    Flag(bool),
    Text(String),
}

/// `text` as a NetLogo string literal, in quotes, with NetLogo's escapes.
pub fn netlogo_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl SetValue {
    /// `true`, `false` or a finite number.
    pub fn parse(text: &str) -> Option<SetValue> {
        match text {
            "true" => Some(SetValue::Flag(true)),
            "false" => Some(SetValue::Flag(false)),
            _ => text
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .map(SetValue::Number),
        }
    }

    /// The text after `set NAME ` in a NetLogo command.
    pub fn command_text(&self) -> String {
        match self {
            SetValue::Number(v) => format!("{v}"),
            SetValue::Flag(b) => b.to_string(),
            SetValue::Text(t) => netlogo_string(t),
        }
    }

    /// As a number in a recording's JSON, a switch as a JSON boolean and text as a JSON string, so each is replayed exactly.
    pub fn json(&self) -> Json {
        match self {
            SetValue::Number(v) => json!(v),
            SetValue::Flag(b) => json!(b),
            SetValue::Text(t) => json!(t),
        }
    }

    /// The value a recording's JSON or a kept run's settings hold: a number, true or false, or a string.
    pub fn from_json(v: &Json) -> Option<SetValue> {
        match v {
            Json::Bool(b) => Some(SetValue::Flag(*b)),
            Json::Number(n) => n.as_f64().map(SetValue::Number),
            Json::String(s) => Some(SetValue::Text(s.clone())),
            _ => None,
        }
    }
}

impl From<f64> for SetValue {
    fn from(v: f64) -> SetValue {
        SetValue::Number(v)
    }
}

/// One word of a reference line after the folder: a setting (`river-flow`), a setting with the value the recording sets it to
/// (`soil-conservation?=true`), or how long the recorded run goes (`steps:120`) and from what seed (`seed:1935`).
#[derive(Debug, Clone, PartialEq)]
pub enum RefWord {
    Setting {
        name: String,
        fixed: Option<SetValue>,
    },
    Steps(u32),
    Seed(i64),
}

fn is_setting_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_?!*<>=-".contains(c))
}

/// The meaning of one word of a reference line, or `None` when it is none of the forms.
pub fn ref_word(w: &str) -> Option<RefWord> {
    if let Some(n) = w.strip_prefix("steps:") {
        return n
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=100_000).contains(n))
            .map(RefWord::Steps);
    }
    if let Some(n) = w.strip_prefix("seed:") {
        return n.parse::<i64>().ok().map(RefWord::Seed);
    }
    if let Some((name, value)) = w.rsplit_once('=')
        && is_setting_name(name)
        && let Some(v) = SetValue::parse(value)
    {
        return Some(RefWord::Setting {
            name: name.to_owned(),
            fixed: Some(v),
        });
    }
    is_setting_name(w).then(|| RefWord::Setting {
        name: w.to_owned(),
        fixed: None,
    })
}

pub fn words(rest: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = rest.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' {
            chars.next();
            let mut w = String::new();
            for d in chars.by_ref() {
                if d == '"' {
                    break;
                }
                w.push(d);
            }
            out.push(w);
        } else {
            let mut w = String::new();
            while let Some(&d) = chars.peek() {
                if d.is_whitespace() {
                    break;
                }
                w.push(d);
                chars.next();
            }
            out.push(w);
        }
    }
    out
}

pub fn parse_hints(code: &str) -> Hints {
    let mut h = Hints::default();
    for line in code.lines() {
        let t = line.trim_start();
        if !t.starts_with(';') {
            continue;
        }
        let rest = t.trim_start_matches(';').trim_start();
        let Some(after) = view_tag_len(rest).map(|n| &rest[n..]) else {
            continue;
        };
        let (tag, args) = match after.find(char::is_whitespace) {
            Some(i) => (&after[..i], after[i..].trim()),
            None => (after, ""),
        };
        let w = words(args);
        match tag {
            "" => {
                if h.height.is_none() && h.color.is_none() {
                    for p in &w {
                        if let Some(v) = p.strip_prefix("height=") {
                            h.height = Some(v.to_owned());
                        } else if let Some(v) = p.strip_prefix("color=") {
                            h.color = Some(v.to_owned());
                        }
                    }
                }
            }
            "-water" => {
                for p in &w {
                    let Some((k, v)) = p.split_once('=') else {
                        continue;
                    };
                    let v = v.to_owned();
                    match k {
                        "river" => h.river = Some(v),
                        "above" => h.above = v.parse().unwrap_or(0.0),
                        "canal" => h.canal = Some(v),
                        "order" => h.order = Some(v),
                        "flow" => h.flow = Some(v),
                        "names" => h.names = Some(v),
                        _ => {}
                    }
                }
            }
            "-river" => {
                if let Some(expr) = w.first().filter(|e| is_reader(e)) {
                    h.river_where = Some(expr.clone());
                }
            }
            "-tint" => {
                if let Some(expr) = w.first().filter(|e| is_reader(e)) {
                    h.tints.push(expr.clone());
                }
            }
            "-show" => {
                if let (Some(name), Some(_)) = (w.first(), w.get(1))
                    && is_setting_name(name)
                    && !h.shows.iter().any(|s| s.eq_ignore_ascii_case(name))
                {
                    h.shows.push(name.clone());
                }
            }
            "-haze" => {
                if let (Some(expr), Some(_), Some(_)) = (w.first(), w.get(1), w.get(2))
                    && is_reader(expr)
                {
                    h.haze = Some(expr.clone());
                }
            }
            "-count" => {
                if let (Some(label), Some(part), Some(whole)) = (w.first(), w.get(1), w.get(2))
                    && is_reader(part)
                    && is_reader(whole)
                {
                    h.counts.push((label.clone(), part.clone(), whole.clone()));
                }
            }
            "-reference" => {
                if let (Some(label), Some(folder), Some(scenario)) = (w.first(), w.get(1), w.get(2))
                {
                    h.reference = Some(Reference {
                        label: label.clone(),
                        folder: folder.clone(),
                        scenario: scenario.clone(),
                        others: w.iter().skip(3).cloned().collect(),
                    });
                }
            }
            "-class" => {
                if let (Some(var), Some(val), Some(label)) = (
                    w.first(),
                    w.get(1).and_then(|v| v.parse::<f64>().ok()),
                    w.get(2),
                ) {
                    h.classes
                        .push((var.to_ascii_lowercase(), val, label.clone()));
                }
            }
            _ => {}
        }
    }
    if h.river_where.is_some() {
        // The model's own river (a set of patches) stands in for the flow-accumulation grid, and any value above 0 is river.
        h.river = Some("river-band".to_owned());
        h.above = 0.0;
    }
    h
}

/// Whether a hint's NetLogo text only reads: no command words, and no way to end it and start another (the same rule as the 3D view's).
pub fn is_reader(text: &str) -> bool {
    const COMMANDS: [&str; 33] = [
        "ask",
        "set",
        "create",
        "crt",
        "die",
        "clear",
        "setup",
        "go",
        "move",
        "hatch",
        "sprout",
        "fd",
        "forward",
        "bk",
        "rt",
        "lt",
        "tick",
        "reset",
        "import",
        "export",
        "file",
        "user",
        "run",
        "runresult",
        "let",
        "carefully",
        "every",
        "loop",
        "while",
        "repeat",
        "stop",
        "report",
        "to",
    ];
    if text.trim().is_empty() || text.contains(';') || text.contains('\n') {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    !lower
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .any(|w| w == "end" || COMMANDS.contains(&w))
}

pub fn number(v: f64) -> String {
    if v.is_finite() {
        let s = format!("{v}");
        s
    } else {
        "-9999".to_owned()
    }
}

/// An ESRI ASCII grid of one value for each patch (row by row from the top-left patch), in the world's rectangle.
pub fn ascii_grid(values: &[f64], place: &Place) -> Result<String, String> {
    let [min_x, _, min_y, _] = place
        .envelope
        .ok_or("the world has no envelope in its coordinate system")?;
    if values.len() != place.patch_count() {
        return Err(format!(
            "{} values for {} patches",
            values.len(),
            place.patch_count()
        ));
    }
    let mut out = format!(
        "ncols {}\nnrows {}\nxllcorner {}\nyllcorner {}\ncellsize {}\nNODATA_value -9999\n",
        place.width, place.height, min_x, min_y, place.patch_size_m
    );
    for row in values.chunks(place.width) {
        out.push_str(&row.iter().map(|&v| number(v)).collect::<Vec<_>>().join(" "));
        out.push('\n');
    }
    Ok(out)
}

/// The corners of patch (`col`, `row`) as a closed ring in the world's coordinates, counter-clockwise.
pub fn model_path(arg: &str) -> Result<(PathBuf, PathBuf), String> {
    let p = PathBuf::from(arg);
    if p.is_dir() {
        let mut found: Vec<PathBuf> = std::fs::read_dir(&p)
            .map_err(|e| format!("{}: {e}", p.display()))?
            .flatten()
            .map(|e| e.path())
            .filter(|f| f.extension().is_some_and(|x| x == "nlogox"))
            .collect();
        found.sort();
        return match found.len() {
            1 => Ok((p, found.remove(0))),
            0 => Err(format!("{} holds no .nlogox file", p.display())),
            _ => Err(format!(
                "{} holds more than one .nlogox: name one",
                p.display()
            )),
        };
    }
    let folder = p
        .parent()
        .map(Path::to_path_buf)
        .filter(|f| !f.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("."));
    Ok((folder, p))
}

pub fn code_of(model: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(model).map_err(|e| format!("{}: {e}", model.display()))?;
    let nl = logos_nlogox::Nlogox::parse(text).map_err(|e| e.to_string())?;
    Ok(nl.code().unwrap_or_default())
}

/// The numbers of one observed reporter (`{"ok": [..]}`); a value that is not a number is NaN, and a failure says why.
pub fn numbers_of(item: &Json) -> Result<Vec<f64>, String> {
    match item["ok"].as_array() {
        Some(a) => Ok(a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()),
        None => Err(item
            .get("error")
            .or_else(|| item.get("err"))
            .and_then(|e| e.as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| item.to_string())),
    }
}

/// What a run of the model gives back: each patch variable's numbers by name, the canals' names, and the numbers of the scalar reporters asked for.
pub struct ModelRead {
    pub grids: BTreeMap<String, Vec<f64>>,
    pub names: Vec<String>,
    pub scalars: Vec<Option<f64>>,
    /// For each scalar, whether the model gave true or false (a switch) rather than a number.
    pub flags: Vec<Option<bool>>,
    /// For each scalar, the string the model gave (a chooser's or an input box's), if it gave one.
    pub texts: Vec<Option<String>>,
}

/// Each variable to read as `(name, reporter)`: a variable is read as itself; the river's grid is read from the model's own reporter when it gave one.
pub fn named_vars(vars: &[String], hints: &Hints) -> Vec<(String, String)> {
    vars.iter()
        .map(
            |v| match (&hints.river_where, v.eq_ignore_ascii_case("river-band")) {
                (Some(expr), true) => (v.clone(), expr.clone()),
                _ => (v.clone(), v.clone()),
            },
        )
        .collect()
}

/// Runs the model on the native engine (the settings in `sets` given first) and reads each patch variable as numbers, row by row from
/// the top-left patch, then each of `scalars` (reporters that give one number).
pub fn run_and_read(
    model: &Path,
    steps: u32,
    sets: &[(String, SetValue)],
    vars: &[(String, String)],
    scalars: &[String],
    names_global: Option<&str>,
    seed: Option<i64>,
) -> Result<ModelRead, String> {
    run_and_read_frames(model, steps, sets, vars, scalars, names_global, seed, None)
        .map(|(read, _)| read)
}

/// What a recording's frames read after setup and after each go, besides the grids: the counts' reporters (part, whole), the globals the
/// view shows under its title, and the haze reporter.
#[derive(Debug, Clone, Default)]
pub struct FrameReads {
    pub counts: Vec<(String, String)>,
    pub shows: Vec<String>,
    pub haze: Option<String>,
}

/// One step of a run as the frames keep it (step 0 is after setup, then one after each go).
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub ticks: Option<f64>,
    /// Each grid's values, in the order of the grids asked for.
    pub grids: Vec<Vec<f64>>,
    /// Each count's (part, whole); a reporter that gave no number is `None`.
    pub counts: Vec<(Option<f64>, Option<f64>)>,
    /// Each shown global's value as text, as a monitor shows it.
    pub shows: Vec<String>,
    pub haze: Option<f64>,
    /// `[who, xcor, ycor, shape, color, size, heading]` for each turtle, by who.
    pub turtles: Vec<Json>,
}

/// The turtles as rows, read only: `sort turtles` is in who order and draws no random numbers (`[...] of turtles` would shuffle them
/// with the model's own random numbers, and so change the run).
pub const TURTLE_ROWS: &str =
    "map [ t -> [ (list who xcor ycor shape color size heading) ] of t ] sort turtles";

/// The reporter that lists `expr` for every patch from the top-left one, row by row: `sort patches` draws no random numbers.
pub fn patch_list(expr: &str) -> String {
    format!("map [ p -> [ {expr} ] of p ] sort patches")
}

/// A value as JSON numbers, strings and lists only (NaN and agents become null), for a frame's file.
fn plain(v: &Json) -> Json {
    match v {
        Json::Array(a) => Json::Array(a.iter().map(plain).collect()),
        Json::Number(_) | Json::String(_) | Json::Bool(_) => v.clone(),
        _ => Json::Null,
    }
}

/// One observed value as text, as a monitor shows it, or "N/A" when the reporter failed.
fn shown(item: &Json) -> String {
    item.get("ok")
        .and_then(|v| logos_protocol::NlValue::from_json(v).ok())
        .map(|v| logos_protocol::display::display(&v, None))
        .unwrap_or_else(|| "N/A".to_owned())
}

/// [`run_and_read`], and with `frames` also every step of the run: after setup and after each go, the grids, the counts, the shown
/// globals, the haze and the turtles, read with reporters that only read (the same run, whether or not frames are read).
#[allow(clippy::too_many_arguments)]
pub fn run_and_read_frames(
    model: &Path,
    steps: u32,
    sets: &[(String, SetValue)],
    vars: &[(String, String)],
    scalars: &[String],
    names_global: Option<&str>,
    seed: Option<i64>,
    frames: Option<&FrameReads>,
) -> Result<(ModelRead, Option<Vec<Frame>>), String> {
    let bridge = logos_native_bridge::start().map_err(|e| e.to_string())?;
    let opened = bridge.open_in_interface(model).map_err(|e| e.to_string())?;
    if !opened.compiled {
        return Err(format!(
            "{} doesn't compile on the native engine: {:?}",
            model.display(),
            opened.errors
        ));
    }
    let ws = opened.workspace;
    let long = Duration::from_secs(1800);
    for (name, value) in sets {
        bridge
            .command_with_timeout(ws, &format!("set {name} {}", value.command_text()), long)
            .map_err(|e| format!("set {name}: {e}"))?;
    }
    // A model that draws random numbers gives the same run for the same seed (a model that does not never notices).
    if let Some(seed) = seed {
        bridge
            .command_with_timeout(ws, &format!("random-seed {seed}"), long)
            .map_err(|e| format!("random-seed {seed}: {e}"))?;
    }
    bridge
        .command_with_timeout(ws, "setup", long)
        .map_err(|e| format!("setup: {e}"))?;
    // The frames' reporters: the grids, then the counts (part, whole), the shown globals, the haze and the turtles.
    let frame_reporters: Option<Vec<String>> = frames.map(|f| {
        let mut r: Vec<String> = vars.iter().map(|(_, expr)| patch_list(expr)).collect();
        for (part, whole) in &f.counts {
            r.push(part.clone());
            r.push(whole.clone());
        }
        r.extend(f.shows.iter().cloned());
        r.push(f.haze.clone().unwrap_or_else(|| "0".to_owned()));
        r.push(TURTLE_ROWS.to_owned());
        r
    });
    let mut kept: Vec<Frame> = Vec::new();
    let read_frame = |kept: &mut Vec<Frame>| -> Result<(), String> {
        let (Some(f), Some(reporters)) = (frames, &frame_reporters) else {
            return Ok(());
        };
        let observed = bridge
            .call(
                "workspace.observe",
                json!({ "workspace": ws, "reporters": reporters }),
                Duration::from_secs(600),
            )
            .map_err(|e| e.to_string())?;
        let values = observed["values"].as_array().ok_or("no values")?;
        let mut at = values.iter();
        let mut grids = Vec::new();
        for (v, _) in vars {
            let item = at.next().ok_or("too few values")?;
            grids.push(numbers_of(item).map_err(|why| format!("{v}: {why}"))?);
        }
        let mut counts = Vec::new();
        for _ in &f.counts {
            let part = at.next().and_then(|i| i["ok"].as_f64());
            let whole = at.next().and_then(|i| i["ok"].as_f64());
            counts.push((part, whole));
        }
        let shows = f
            .shows
            .iter()
            .map(|_| at.next().map(shown).unwrap_or_else(|| "N/A".into()))
            .collect();
        let haze = at
            .next()
            .and_then(|i| i["ok"].as_f64())
            .filter(|_| f.haze.is_some());
        let turtles = at
            .next()
            .and_then(|i| i["ok"].as_array())
            .map(|rows| rows.iter().map(plain).collect())
            .unwrap_or_default();
        kept.push(Frame {
            ticks: observed["ticks"].as_f64(),
            grids,
            counts,
            shows,
            haze,
            turtles,
        });
        Ok(())
    };
    read_frame(&mut kept)?;
    for _ in 0..steps {
        bridge
            .command_with_timeout(ws, "go", long)
            .map_err(|e| format!("go: {e}"))?;
        read_frame(&mut kept)?;
    }
    let mut reporters: Vec<String> = vars.iter().map(|(_, expr)| patch_list(expr)).collect();
    reporters.extend(scalars.iter().cloned());
    if let Some(n) = names_global {
        reporters.push(n.to_owned());
    }
    let observed = bridge
        .call(
            "workspace.observe",
            json!({ "workspace": ws, "reporters": reporters }),
            Duration::from_secs(600),
        )
        .map_err(|e| e.to_string())?;
    let values = observed["values"].as_array().ok_or("no values")?;
    let mut grids = BTreeMap::new();
    for ((v, _), item) in vars.iter().zip(values) {
        grids.insert(
            v.clone(),
            numbers_of(item).map_err(|why| format!("{v}: {why}"))?,
        );
    }
    let scalar_items: Vec<&Json> = values.iter().skip(vars.len()).take(scalars.len()).collect();
    let scalar_values: Vec<Option<f64>> = scalar_items.iter().map(|i| i["ok"].as_f64()).collect();
    let flags: Vec<Option<bool>> = scalar_items
        .iter()
        .map(|i| {
            i["ok"].as_bool().or_else(|| match i["ok"].as_str() {
                Some("true") => Some(true),
                Some("false") => Some(false),
                _ => None,
            })
        })
        .collect();
    let texts: Vec<Option<String>> = scalar_items
        .iter()
        .map(|i| i["ok"].as_str().map(str::to_owned))
        .collect();
    let names = names_global
        .and_then(|_| values.last())
        .and_then(|i| i["ok"].as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let _ = bridge.dispose(ws);
    let _ = bridge.shutdown();
    Ok((
        ModelRead {
            grids,
            names,
            scalars: scalar_values,
            flags,
            texts,
        },
        frames.map(|_| kept),
    ))
}

/// The text of a recording's `recording.json`: what it is, the model file it was made from (its hash), the settings it was made with
/// (`set` are the ones the run was given; `settings` the values of the scenario setting and the others the model lists, as they stood),
/// the counts and the grids written. The same input gives the same text, so a test can compare it with the shipped file.
#[allow(clippy::too_many_arguments)]
pub fn recording_json(
    label: &str,
    model_file: &str,
    model_sha256: &str,
    steps: u32,
    seed: Option<i64>,
    set: &[(String, SetValue)],
    settings: &[(String, SetValue)],
    counts: &[(String, f64, f64)],
    grids: &[String],
) -> String {
    recording_json_with_frames(
        label,
        model_file,
        model_sha256,
        steps,
        seed,
        set,
        settings,
        counts,
        grids,
        &[],
    )
}

/// [`recording_json`] for a recording that also has frames: `frames` are their files (`frames/steps.json`, ...), listed as `"frames"`.
/// With none, the text is exactly [`recording_json`]'s, so a recording without frames has no `"frames"` entry.
#[allow(clippy::too_many_arguments)]
pub fn recording_json_with_frames(
    label: &str,
    model_file: &str,
    model_sha256: &str,
    steps: u32,
    seed: Option<i64>,
    set: &[(String, SetValue)],
    settings: &[(String, SetValue)],
    counts: &[(String, f64, f64)],
    grids: &[String],
    frames: &[String],
) -> String {
    recording_json_with_datasets(
        label,
        model_file,
        model_sha256,
        steps,
        seed,
        set,
        settings,
        counts,
        grids,
        frames,
        &[],
    )
}

/// [`recording_json_with_frames`] with the provenance of the datasets the model reads (see the protected-data rules): when any of
/// them is protected ([`protected::DatasetEntry::is_protected`]), the text adds `"contains_protected_inputs": true` and
/// `"datasets"`, each with its file, the SHA-256 of its dictionary, class, `indigenous`, transforms, permission and `withdrawn`.
/// With none protected the text is exactly [`recording_json_with_frames`]'s, so the recording of a model of public data has
/// no provenance entries.
#[allow(clippy::too_many_arguments)]
pub fn recording_json_with_datasets(
    label: &str,
    model_file: &str,
    model_sha256: &str,
    steps: u32,
    seed: Option<i64>,
    set: &[(String, SetValue)],
    settings: &[(String, SetValue)],
    counts: &[(String, f64, f64)],
    grids: &[String],
    frames: &[String],
    datasets: &[protected::DatasetEntry],
) -> String {
    let map = |v: &[(String, SetValue)]| -> Json {
        Json::Object(v.iter().map(|(k, x)| (k.clone(), x.json())).collect())
    };
    let mut j = json!({
        "format": 1,
        "label": label,
        "model": model_file,
        "model_sha256": model_sha256,
        "steps": steps,
        "set": map(set),
        "settings": map(settings),
        "counts": counts.iter().map(|(l, part, whole)| json!({ "label": l, "part": part, "whole": whole })).collect::<Vec<_>>(),
        "grids": grids.iter().map(|g| format!("grids/{g}.asc")).collect::<Vec<_>>(),
        "note": "Made by `logos landscape export ... --recording`; a test regenerates it and fails if the model or this file changed.",
    });
    // Only a recording made from a seed says so: a recording of a model that draws no random numbers has no seed entry.
    if let (Some(seed), Some(o)) = (seed, j.as_object_mut()) {
        o.insert("seed".into(), json!(seed));
    }
    if let Some(o) = j.as_object_mut() {
        o.insert("stamp".into(), json!(STAMP_VERSION));
    }
    if let (false, Some(o)) = (frames.is_empty(), j.as_object_mut()) {
        o.insert("frames".into(), json!(frames));
    }
    if let (true, Some(o)) = (
        datasets.iter().any(protected::DatasetEntry::is_protected),
        j.as_object_mut(),
    ) {
        o.insert("contains_protected_inputs".into(), json!(true));
        o.insert("datasets".into(), json!(datasets));
    }
    let mut text = serde_json::to_string_pretty(&j).unwrap_or_default();
    text.push('\n');
    text
}

/// The grids a recording of the model keeps, as `(name, reporter)`: the view's color, river, canal, order and flow variables (the
/// river as the model's own reporter when it gives one), then each tint as `tint-0`, `tint-1`...
pub fn recorded_grids(hints: &Hints) -> Vec<(String, String)> {
    let mut vars: Vec<String> = Vec::new();
    for v in [
        &hints.color,
        &hints.river,
        &hints.canal,
        &hints.order,
        &hints.flow,
    ]
    .into_iter()
    .flatten()
    {
        if !vars.iter().any(|x| x.eq_ignore_ascii_case(v)) {
            vars.push(v.clone());
        }
    }
    let mut named = named_vars(&vars, hints);
    named.extend(
        hints
            .tints
            .iter()
            .enumerate()
            .map(|(i, expr)| (format!("tint-{i}"), expr.clone())),
    );
    named
}

/// How a recording is made: what it is called, how many steps of go from what seed, what the run is given before setup (`sets`), which
/// settings it reads back as they stood (`settings`), and whether it keeps every step as frames.
#[derive(Debug, Clone, Default)]
pub struct RunPlan {
    pub label: String,
    pub steps: u32,
    pub seed: Option<i64>,
    pub sets: Vec<(String, SetValue)>,
    pub settings: Vec<String>,
    pub frames: bool,
}

/// What [`write_recording`] made: the final grids by name (as the run gave them), and the files written, relative to the folder.
#[derive(Debug, Clone)]
pub struct Recorded {
    pub grids: BTreeMap<String, Vec<f64>>,
    pub files: Vec<String>,
}

fn write_file(out: &Path, rel: &str, bytes: &[u8]) -> Result<(), String> {
    let path = out.join(rel);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// A frame file's line: the values in the order and number formatting of [`ascii_grid`]'s cells, on one line.
pub fn frame_line(values: &[f64]) -> String {
    let mut line = values
        .iter()
        .map(|&v| number(v))
        .collect::<Vec<_>>()
        .join(" ");
    line.push('\n');
    line
}

/// Runs the model at `model` on the native engine as `plan` says and writes the recording into `out`: `grids/*.asc`, `frames/` when
/// the plan asks for them, and `recording.json`. The same model, plan and place give the same bytes. The CLI's export, the app's "make
/// the recording" and a kept run all write with this.
pub fn write_recording(
    model: &Path,
    place: &Place,
    hints: &Hints,
    out: &Path,
    plan: &RunPlan,
) -> Result<Recorded, String> {
    // Protected data: no recording of a model whose folder holds a withdrawn, restricted or unpermitted community-controlled
    // dataset, or a protected one that cannot be fingerprinted; the others are listed in `recording.json` when any is protected.
    // Every file the recording writes (grids, frames, `recording.json`) is scanned first: a raw value refuses
    // the recording and removes what it wrote. The run itself is untouched.
    let inputs = protected::ProtectedInputs::of_model_folder(
        model.parent().unwrap_or_else(|| Path::new(".")),
    );
    let refused = inputs.recording_refusals();
    if !refused.is_empty() {
        return Err(protected::refusal_text("The recording", &refused));
    }
    let datasets = inputs.datasets().to_vec();
    let mut sink = ScannedOut {
        inputs: &inputs,
        out,
        written: Vec::new(),
    };
    let result = write_recording_scanned(model, place, hints, out, plan, &datasets, &mut sink);
    if result.is_err() {
        sink.remove_written();
    }
    result
}

/// The files a recording writes, each scanned for the raw values of its model's protected inputs before it is written.
struct ScannedOut<'a> {
    inputs: &'a protected::ProtectedInputs,
    out: &'a Path,
    written: Vec<String>,
}

impl ScannedOut<'_> {
    /// Writes `bytes` at `rel` in the recording's folder, unless the scan finds a raw value (or, beside protected inputs, cannot
    /// read the file): then nothing is written and the findings are the error, without a value.
    fn put(&mut self, rel: &str, bytes: &[u8]) -> Result<(), String> {
        let found = self.inputs.scan(rel, bytes);
        if !found.is_empty() {
            return Err(protected::refusal_text("The recording", &found));
        }
        write_file(self.out, rel, bytes)?;
        self.written.push(rel.to_owned());
        Ok(())
    }

    /// Removes what this recording wrote (when it is refused part way).
    fn remove_written(&self) {
        for rel in &self.written {
            let _ = std::fs::remove_file(self.out.join(rel));
        }
    }
}

/// [`write_recording`]'s body: every file goes through `sink`.
fn write_recording_scanned(
    model: &Path,
    place: &Place,
    hints: &Hints,
    out: &Path,
    plan: &RunPlan,
    datasets: &[protected::DatasetEntry],
    sink: &mut ScannedOut<'_>,
) -> Result<Recorded, String> {
    let named = recorded_grids(hints);
    let mut scalars: Vec<String> = Vec::new();
    for (_, part, whole) in &hints.counts {
        scalars.push(part.clone());
        scalars.push(whole.clone());
    }
    scalars.extend(plan.settings.iter().cloned());
    let reads = FrameReads {
        counts: hints
            .counts
            .iter()
            .map(|(_, p, w)| (p.clone(), w.clone()))
            .collect(),
        shows: hints.shows.clone(),
        haze: hints.haze.clone(),
    };
    let (read, frames) = run_and_read_frames(
        model,
        plan.steps,
        &plan.sets,
        &named,
        &scalars,
        None,
        plan.seed,
        plan.frames.then_some(&reads),
    )?;
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut files: Vec<String> = Vec::new();
    let mut written: Vec<String> = Vec::new();
    for (name, g) in &read.grids {
        let asc = ascii_grid(g, place)?;
        let rel = format!("grids/{name}.asc");
        sink.put(&rel, asc.as_bytes())?;
        files.push(rel);
        written.push(name.clone());
    }
    let n = hints.counts.len();
    let mut counts = Vec::new();
    for (i, (label, _, _)) in hints.counts.iter().enumerate() {
        match (
            read.scalars.get(i * 2).copied().flatten(),
            read.scalars.get(i * 2 + 1).copied().flatten(),
        ) {
            (Some(part), Some(whole)) => counts.push((label.clone(), part, whole)),
            _ => return Err(format!("the count {label:?} did not give two numbers")),
        }
    }
    let mut settings: Vec<(String, SetValue)> = Vec::new();
    for (i, name) in plan.settings.iter().enumerate() {
        let flag = read.flags.get(n * 2 + i).copied().flatten();
        let text = read.texts.get(n * 2 + i).cloned().flatten();
        match (flag, read.scalars.get(n * 2 + i).copied().flatten(), text) {
            (Some(b), _, _) => settings.push((name.clone(), SetValue::Flag(b))),
            (None, Some(v), _) => settings.push((name.clone(), SetValue::Number(v))),
            (None, None, Some(t)) => settings.push((name.clone(), SetValue::Text(t))),
            (None, None, None) => {
                return Err(format!(
                    "the setting {name:?} did not give a number, true or false, or a string"
                ));
            }
        }
    }
    let mut frame_files: Vec<String> = Vec::new();
    if let Some(frames) = &frames {
        let steps: Vec<Json> = frames
            .iter()
            .map(|f| {
                let shows: serde_json::Map<String, Json> = reads
                    .shows
                    .iter()
                    .zip(&f.shows)
                    .map(|(name, text)| (name.clone(), json!(text)))
                    .collect();
                json!({
                    "tick": f.ticks,
                    "counts": f.counts.iter().map(|(p, w)| json!({ "part": p, "whole": w })).collect::<Vec<_>>(),
                    "shows": shows,
                    "haze": f.haze,
                })
            })
            .collect();
        let mut text = serde_json::to_string_pretty(&Json::Array(steps)).unwrap_or_default();
        text.push('\n');
        sink.put("frames/steps.json", text.as_bytes())?;
        frame_files.push("frames/steps.json".into());
        let turtles: Vec<Json> = frames
            .iter()
            .map(|f| Json::Array(f.turtles.clone()))
            .collect();
        let mut text = serde_json::to_string(&Json::Array(turtles)).unwrap_or_default();
        text.push('\n');
        sink.put("frames/turtles.json", text.as_bytes())?;
        frame_files.push("frames/turtles.json".into());
        // One file for each grid, in the order of the grids written (by name).
        for name in &written {
            let i = named
                .iter()
                .position(|(n, _)| n == name)
                .ok_or("a grid without a reporter")?;
            let mut text = String::new();
            for f in frames {
                text.push_str(&frame_line(&f.grids[i]));
            }
            let rel = format!("frames/{name}.txt");
            sink.put(&rel, text.as_bytes())?;
            frame_files.push(rel);
        }
    }
    let sha = model_stamp(model)?;
    let file = model
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    let json_text = recording_json_with_datasets(
        &plan.label,
        &file,
        &sha,
        plan.steps,
        plan.seed,
        &plan.sets,
        &settings,
        &counts,
        &written,
        &frame_files,
        datasets,
    );
    sink.put("recording.json", json_text.as_bytes())?;
    files.extend(frame_files);
    files.push("recording.json".into());
    Ok(Recorded {
        grids: read.grids,
        files,
    })
}

/// The fingerprints of a recording's run: the same run as [`write_recording`], but nothing of it is written.
/// For a model that reads restricted data (S'edav Va'aki's feature labels and relief) the recording and its grids cannot ship, so
/// what ships is this text: the model's hash, the settings, the counts (derived totals) and, for each grid, its SHA-256 and size,
/// never a coordinate, label or relief value. The run reads the data locally, which "restricted" allows; the text holds no raw
/// value. A replay on a machine that has the data gives the same text; one without the data cannot, and says so.
pub fn fingerprint_recording(
    model_arg: &str,
    steps: u32,
    sets: &[(String, SetValue)],
) -> Result<String, String> {
    let (folder, model) = model_path(model_arg)?;
    let place = Descriptor::read(&folder)
        .map_err(|e| e.to_string())?
        .place
        .clone();
    let code = code_of(&model)?;
    let hints = parse_hints(&code);
    let reference = hints
        .reference
        .clone()
        .ok_or("the model has no `; @view3d-reference` line, so there is nothing to fingerprint")?;
    let plan = reference_plan(&reference, steps, sets, false)?;
    let named = recorded_grids(&hints);
    let mut scalars: Vec<String> = Vec::new();
    for (_, part, whole) in &hints.counts {
        scalars.push(part.clone());
        scalars.push(whole.clone());
    }
    scalars.extend(plan.settings.iter().cloned());
    let (read, _) = run_and_read_frames(
        &model, plan.steps, &plan.sets, &named, &scalars, None, plan.seed, None,
    )?;
    let mut grids = Vec::new();
    for (name, g) in &read.grids {
        let asc = ascii_grid(g, &place)?;
        let sha: String = Sha256::digest(asc.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        grids.push(json!({ "name": name, "sha256": sha, "bytes": asc.len() }));
    }
    let n = hints.counts.len();
    let mut counts = Vec::new();
    for (i, (label, _, _)) in hints.counts.iter().enumerate() {
        match (
            read.scalars.get(i * 2).copied().flatten(),
            read.scalars.get(i * 2 + 1).copied().flatten(),
        ) {
            (Some(part), Some(whole)) => {
                counts.push(json!({ "label": label, "part": part, "whole": whole }))
            }
            _ => return Err(format!("the count {label:?} did not give two numbers")),
        }
    }
    let mut settings = serde_json::Map::new();
    for (i, name) in plan.settings.iter().enumerate() {
        let flag = read.flags.get(n * 2 + i).copied().flatten();
        let text = read.texts.get(n * 2 + i).cloned().flatten();
        let v = match (flag, read.scalars.get(n * 2 + i).copied().flatten(), text) {
            (Some(b), _, _) => SetValue::Flag(b),
            (None, Some(v), _) => SetValue::Number(v),
            (None, None, Some(t)) => SetValue::Text(t),
            (None, None, None) => {
                return Err(format!(
                    "the setting {name:?} did not give a number, true or false, or a string"
                ));
            }
        };
        settings.insert(name.clone(), v.json());
    }
    let mut set = serde_json::Map::new();
    for (k, v) in &plan.sets {
        set.insert(k.clone(), v.json());
    }
    let mut doc = serde_json::Map::new();
    doc.insert("format".into(), json!(1));
    doc.insert("kind".into(), json!("fingerprints"));
    doc.insert("label".into(), json!(plan.label));
    doc.insert(
        "model".into(),
        json!(model.file_name().map(|f| f.to_string_lossy().into_owned())),
    );
    doc.insert("model_sha256".into(), json!(model_stamp(&model)?));
    doc.insert("steps".into(), json!(plan.steps));
    if let Some(seed) = plan.seed {
        doc.insert("seed".into(), json!(seed));
    }
    doc.insert("set".into(), Json::Object(set));
    doc.insert("settings".into(), Json::Object(settings));
    doc.insert("counts".into(), Json::Array(counts));
    doc.insert("grids".into(), Json::Array(grids));
    doc.insert(
        "note".into(),
        json!("Made by `logos landscape fingerprint`: hashes of the grids and the derived counts, no coordinates, labels or relief. The recording itself does not ship because the model reads restricted data (a project decision of 2026-12-04); a machine that has the data repeats this text exactly."),
    );
    let mut text = serde_json::to_string_pretty(&Json::Object(doc)).map_err(|e| e.to_string())?;
    text.push('\n');
    Ok(text)
}

/// The plan of the recording the model's reference line names: the line's own values, then `sets` (which win for the same setting),
/// its steps (else `steps`) and its seed.
pub fn reference_plan(
    reference: &Reference,
    steps: u32,
    sets: &[(String, SetValue)],
    frames: bool,
) -> Result<RunPlan, String> {
    let (mut settings_names, mut fixed, mut steps, mut seed) = (
        Vec::<String>::new(),
        Vec::<(String, SetValue)>::new(),
        steps,
        None,
    );
    for w in std::iter::once(&reference.scenario).chain(reference.others.iter()) {
        match ref_word(w) {
            Some(RefWord::Setting { name, fixed: f }) => {
                if let Some(v) = f {
                    fixed.push((name.clone(), v));
                }
                settings_names.push(name);
            }
            Some(RefWord::Steps(n)) => steps = n,
            Some(RefWord::Seed(n)) => seed = Some(n),
            None => {
                return Err(format!(
                    "{w:?} in the reference line is not a setting, setting=value, steps:N or seed:N"
                ));
            }
        }
    }
    let mut all_sets: Vec<(String, SetValue)> = fixed
        .into_iter()
        .filter(|(n, _)| !sets.iter().any(|(m, _)| m.eq_ignore_ascii_case(n)))
        .collect();
    all_sets.extend(sets.iter().cloned());
    Ok(RunPlan {
        label: reference.label.clone(),
        steps,
        seed,
        sets: all_sets,
        settings: settings_names,
        frames,
    })
}

/// `logos landscape export MODEL OUT --recording`: runs the model with the settings given and writes only what the view needs to show that run later.
pub fn record(
    model_arg: &str,
    out: &Path,
    steps: u32,
    sets: &[(String, SetValue)],
    force: bool,
) -> Result<String, String> {
    record_frames(model_arg, out, steps, sets, force, false)
}

/// [`record`], and with `frames` every step of the run too (`--recording --frames`): `frames/` beside `grids/`.
pub fn record_frames(
    model_arg: &str,
    out: &Path,
    steps: u32,
    sets: &[(String, SetValue)],
    force: bool,
    frames: bool,
) -> Result<String, String> {
    let (folder, model) = model_path(model_arg)?;
    let descriptor = Descriptor::read(&folder).map_err(|e| e.to_string())?;
    let place = descriptor.place.clone();
    if out.exists()
        && std::fs::read_dir(out)
            .map(|mut d| d.next().is_some())
            .unwrap_or(false)
        && !force
    {
        return Err(format!(
            "{} is not empty: use --force to write into it",
            out.display()
        ));
    }
    let code = code_of(&model)?;
    let hints = parse_hints(&code);
    let reference = hints
        .reference
        .clone()
        .ok_or("the model has no `; @view3d-reference` line, so there is nothing to record")?;
    let plan = reference_plan(&reference, steps, sets, frames)?;
    write_recording(&model, &place, &hints, out, &plan)?;
    Ok(format!(
        "wrote a recording of {} to {}",
        reference.label,
        out.display()
    ))
}

/// The length of the view-hint tag `rest` starts with (`@view3d`, or the `@logos:view3d` spelling), if it does.
pub fn view_tag_len(rest: &str) -> Option<usize> {
    ["@view3d", "@logos:view3d"]
        .into_iter()
        .find(|t| rest.starts_with(t))
        .map(str::len)
}

/// The code without the `; @view3d...` comment lines (also in the `; @logos:view3d...` spelling; the 3D view's legend and labels): the compiler ignores them.
pub fn strip_view_hints(code: &str) -> String {
    code.split_inclusive('\n')
        .filter(|line| {
            let t = line.trim_start();
            !(t.starts_with(';') && view_tag_len(t.trim_start_matches(';').trim_start()).is_some())
        })
        .collect()
}

/// The first stamp (version 1, recordings without a `"stamp"`): the SHA-256 of the model file's text with its line endings made plain
/// and its view hint lines left out. Recordings with a stamp use [`model_stamp`] (version 2); this function gives the version 1 value, so
/// a recording without a `"stamp"` can still be checked.
pub fn model_hash(text: &str) -> String {
    let plain = text.replace("\r\n", "\n");
    format!("{:x}", Sha256::digest(strip_view_hints(&plain).as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_ignores_line_endings_and_view_hints_and_nothing_else() {
        let a =
            "extensions [ landscape ]\n; @logos:view3d look=natural\nto setup\n  clear-all\nend\n";
        let b = "extensions [ landscape ]\r\n;@logos:view3d-about \"Other words.\"\r\nto setup\r\n  clear-all\r\nend\r\n";
        assert_eq!(model_hash(a), model_hash(b));
        let c = "extensions [ landscape ]\nto setup\n  clear-all\n  reset-ticks\nend\n";
        assert_ne!(model_hash(a), model_hash(c));
        assert_eq!(model_hash(a).len(), 64);
        assert_eq!(strip_view_hints("; ordinary\nx\n"), "; ordinary\nx\n");
    }

    /// `recording.json`'s text again from a shipped one's values, with `datasets` (as [`write_recording`] passes them).
    fn again(shipped: &str, datasets: &[protected::DatasetEntry]) -> String {
        let j: Json = serde_json::from_str(shipped).unwrap();
        let pairs = |k: &str| -> Vec<(String, SetValue)> {
            j[k].as_object()
                .map(|o| {
                    o.iter()
                        .map(|(k, v)| (k.clone(), SetValue::from_json(v).unwrap()))
                        .collect()
                })
                .unwrap_or_default()
        };
        let strings = |k: &str, strip: &str| -> Vec<String> {
            j[k].as_array()
                .map(|a| {
                    a.iter()
                        .map(|v| {
                            let s = v.as_str().unwrap();
                            s.strip_prefix(strip)
                                .and_then(|s| s.strip_suffix(".asc"))
                                .unwrap_or(s)
                                .to_owned()
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let counts: Vec<(String, f64, f64)> = j["counts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                (
                    c["label"].as_str().unwrap().to_owned(),
                    c["part"].as_f64().unwrap(),
                    c["whole"].as_f64().unwrap(),
                )
            })
            .collect();
        recording_json_with_datasets(
            j["label"].as_str().unwrap(),
            j["model"].as_str().unwrap(),
            j["model_sha256"].as_str().unwrap(),
            j["steps"].as_u64().unwrap() as u32,
            j["seed"].as_i64(),
            &pairs("set"),
            &pairs("settings"),
            &counts,
            &strings("grids", "grids/"),
            &strings("frames", "\u{0}"),
            datasets,
        )
    }

    /// The shipped reference recording of a model of public data stays the same bytes with its datasets' provenance passed: the
    /// Dust Bowl model's folder has dictionaries (none protected), and the text is the shipped file's.
    #[test]
    fn a_public_data_recording_is_the_bytes_it_was() {
        let model =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/dustbowl-real-place");

        if !model.is_dir() {
            eprintln!("skipped: the Dust Bowl example is not in this tree");
            return;
        }
        let shipped =
            std::fs::read_to_string(model.join("reference/conservation/recording.json")).unwrap();
        let inputs = protected::ProtectedInputs::of_model_folder(&model);
        assert!(
            !inputs.datasets().is_empty(),
            "the model's folder has dictionaries"
        );
        assert!(
            !inputs.contains_protected_inputs(),
            "{:?}",
            inputs.datasets()
        );
        assert_eq!(
            again(&shipped, inputs.datasets()),
            shipped.replace("\r\n", "\n")
        );

        // An invented public-only folder: the same text with and without the list.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("data")).unwrap();
        std::fs::write(
            dir.path().join("data/rain.csv"),
            "year,rain\n1935,123.45678\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("data/rain.dictionary.toml"),
            "[sensitivity]\nclass = \"public\"\n",
        )
        .unwrap();
        let public = protected::ProtectedInputs::of_model_folder(dir.path());
        assert_eq!(public.datasets().len(), 1);
        assert_eq!(again(&shipped, public.datasets()), again(&shipped, &[]));
    }

    /// What a recording writes is scanned; a raw value in a grid refuses it, and what it wrote is removed.
    #[test]
    fn a_recording_output_with_a_raw_value_is_refused() {
        let model = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(model.path().join("data/private")).unwrap();
        std::fs::write(
            model.path().join("data/private/camps.csv"),
            "camp,x,y\nAlpha Hollow,523417.82,3712345.1\n",
        )
        .unwrap();
        std::fs::write(
            model.path().join("data/private/camps.dictionary.toml"),
            "[sensitivity]\nclass = \"site-location\"\n",
        )
        .unwrap();
        let inputs = protected::ProtectedInputs::of_model_folder(model.path());
        assert!(inputs.recording_refusals().is_empty());
        let out = tempfile::tempdir().unwrap();
        let mut sink = ScannedOut {
            inputs: &inputs,
            out: out.path(),
            written: Vec::new(),
        };
        sink.put("grids/cover.asc", b"ncols 2\nnrows 1\n0.5 0.25\n")
            .unwrap();
        let e = sink
            .put("grids/home.asc", b"ncols 2\nnrows 1\n523417.82 1\n")
            .unwrap_err();
        assert!(
            e.contains("protected-number") && e.contains("grids/home.asc") && !e.contains("523417"),
            "{e}"
        );
        let e = sink
            .put(
                "frames/steps.json",
                b"[{\"shows\": {\"where\": \"Alpha Hollow\"}}]\n",
            )
            .unwrap_err();
        assert!(e.contains("protected-text"), "{e}");
        assert!(!out.path().join("grids/home.asc").exists());
        sink.remove_written();
        assert!(!out.path().join("grids/cover.asc").exists());
        // A protected dataset that cannot be fingerprinted stops the recording before it runs.
        std::fs::remove_file(model.path().join("data/private/camps.csv")).unwrap();
        let p = protected::ProtectedInputs::of_model_folder(model.path());
        assert_eq!(
            p.recording_refusals()[0].name,
            protected::rules::SOURCE_MISSING
        );
    }

    /// A recording of a model with a protected dataset says so, and lists its datasets; a recording without them still reads.
    #[test]
    fn a_protected_data_recording_lists_its_datasets() {
        let model =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/dustbowl-real-place");

        if !model.is_dir() {
            eprintln!("skipped: the Dust Bowl example is not in this tree");
            return;
        }
        let shipped =
            std::fs::read_to_string(model.join("reference/conservation/recording.json")).unwrap();
        let entry = protected::DatasetEntry {
            file: "data/private/camps.csv".into(),
            dictionary_sha256: "0".repeat(64),
            class: "site-location".into(),
            indigenous: true,
            transforms: vec!["x:coarsen".into()],
            permission: "recorded".into(),
            withdrawn: false,
        };
        let text = again(&shipped, std::slice::from_ref(&entry));
        let j: Json = serde_json::from_str(&text).unwrap();
        assert_eq!(j["contains_protected_inputs"], json!(true));
        let back: Vec<protected::DatasetEntry> =
            serde_json::from_value(j["datasets"].clone()).unwrap();
        assert_eq!(back, vec![entry]);
        let old: Json = serde_json::from_str(&shipped).unwrap();
        assert!(old.get("datasets").is_none() && old.get("contains_protected_inputs").is_none());
    }
}
