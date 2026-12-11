//! The 3D view's legend and labels as capabilities: read them, add one, replace one, remove one.
//!
//! A model's `; @view3d*` comment lines say what the colors mean, where the water is, what to call places, and the words and counts
//! shown with the picture. The Legend and labels panel writes them for the user; these capabilities are
//! the same operations for the assistant and for MCP clients, so an assistant can "label the canals" or "add a place label for the
//! platform mound". Like every edit they are a proposal the user approves in the app (the preview is the before and after of the lines),
//! and one undo step.
//!
//! The same guards as the panel: only these comment lines change (every other line of the code is kept byte for byte, line endings
//! included), a reporter (the river's, a count's) may only read the model, and the recorded run is not made here (only its reference
//! line is edited; making the recording is the app's button).

use std::collections::BTreeMap;

use logos_nlogox::Nlogox;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::edit::{Edit, EditSpec};
use crate::{CallError, Capability, Category, Context, ErrorKind};

/// One legend or label hint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ViewHint {
    /// Whether the 3D view opens in the natural look.
    Look { natural: bool },
    /// This model has no meaningful 3D picture of its patches (`; @view3d off`): the 3D tab says so and offers the patches anyway.
    Off {},
    /// What one value of a patch variable is called in the key, and how it is drawn.
    Class {
        /// The patch variable.
        variable: String,
        /// The value (a whole number).
        value: f64,
        /// The name shown in the key.
        label: String,
        /// `ground` (the terrain's own tan), `water`, or a color as `#rrggbb`.
        style: String,
    },
    /// Which patch variables hold the river and the canals.
    Water {
        /// A patch variable high where the river is.
        river: Option<String>,
        /// The share (0 to 1) of its largest value from which a patch counts as river; 0 when any value above 0 does.
        above: f64,
        /// The canal's number on a patch (0 elsewhere).
        canal: Option<String>,
        /// A patch's place along its canal from the head gate.
        order: Option<String>,
        /// The water passing a patch.
        flow: Option<String>,
        /// A global that is the list of the canals' names.
        names: Option<String>,
    },
    /// The model's own river as a read-only NetLogo reporter run for each patch (above 0 on river patches), and which way it runs.
    River {
        reporter: String,
        /// A compass word (north ... northwest) or degrees clockwise from north.
        direction: Option<String>,
    },
    /// What to call the river on the map.
    RiverName { name: String },
    /// A named place at world coordinates.
    Place {
        x: f64,
        y: f64,
        label: String,
        /// A line shown when the label is hovered or tapped.
        note: Option<String>,
    },
    /// "PART of WHOLE label": two read-only reporters.
    Count {
        label: String,
        part: String,
        whole: String,
    },
    /// A sentence or two shown under the title.
    About { text: String },
    /// Plain words for the line under the picture about what is real and what is not (the ground's age, what is drawn to fit).
    Caption { text: String },
    /// A name for the turtles' symbol in the key (`A farm family`).
    Agents { label: String },
    /// Ground that changes by degrees: a read-only reporter run for each patch that gives 0 to 1, how far the patch is pulled toward a color.
    Tint {
        reporter: String,
        /// `#rrggbb`.
        color: String,
        /// The name shown in the key.
        label: String,
    },
    /// Lines drawn where a patch variable changes from one patch to the next (survey sections, say).
    Lines {
        variable: String,
        /// `#rrggbb`.
        color: String,
        label: String,
    },
    /// Something in the air over the whole picture: a read-only reporter that gives one number from 0 to 1 (the dust of a storm month), the color it turns the picture toward, and a name for it.
    Haze {
        reporter: String,
        /// `#rrggbb`.
        color: String,
        label: String,
    },
    /// A setting whose current value is shown with the title.
    Show {
        setting: String,
        label: String,
        note: Option<String>,
    },
    /// A name for the picture when a setting has a value (the first rule that fits is used).
    Scenario {
        setting: String,
        /// `<`, `<=`, `>`, `>=` or `=`.
        op: String,
        value: f64,
        label: String,
    },
    /// A recorded run the view can compare with (the recording itself is made by the app's button, not here).
    Reference {
        label: String,
        /// Its folder, inside the model's folder.
        folder: String,
        /// The setting that names the case.
        setting: String,
        /// Other settings that must match it.
        others: Vec<String>,
    },
    /// A network drawn in 3D: one translucent floor per layer, every node in the same place on every floor (`; @view3d-network`).
    Network {
        /// The nodes: a turtle breed, or `turtles` when left out.
        of: Option<String>,
        /// `breed` for one floor per link breed, or a link variable for one floor per distinct value; the links lie on one floor when left out.
        floors: Option<String>,
        /// A turtle variable or a reporter without inputs: the height of a node in the lifted view.
        height: Option<String>,
        /// A link variable: arc thickness and the ranking of the top links.
        weight: Option<String>,
        /// A turtle variable or a reporter without inputs: the size of a node.
        size: Option<String>,
        /// The floors' order, bottom first: `listed`, `value`, `weight`, `links` or `group`.
        order: Option<String>,
        /// How many links per floor are shown at the start (1 to 5000).
        top: Option<u32>,
    },
    /// The label, color and group of one floor (`; @view3d-floor`).
    Floor {
        /// A link breed name, a number or a text value, as the `floors` key of the network line gives it.
        value: String,
        /// The name shown on the floor and in the list.
        label: String,
        /// `#rrggbb`.
        color: Option<String>,
        /// A word that puts floors together when the order is `group`.
        group: Option<String>,
    },
    /// A conversation drawn in 3D, a bubble for each turn (`; @view3d-points`). Each key names a reporter without inputs that reports a list
    /// with one entry for each turn so far, in turn order, all of one length.
    Points {
        /// The first meaning axis of each turn.
        x: String,
        /// The second meaning axis of each turn.
        y: String,
        /// A third meaning axis of each turn, when the model has one (it opens the "Meaning space" view).
        z: Option<String>,
        /// The speaker of each turn (a number or a word); each distinct value gets a color.
        group: Option<String>,
        /// The text shown when a turn is hovered.
        label: Option<String>,
        /// How many recent turns are shown at the start: 0 for all (the view's own number when left out).
        keep: Option<u32>,
        /// `time` (Meaning over time, the default) or `space` (needs `z`): the view the tab opens on.
        open: Option<String>,
    },
    /// A named place drawn as a cone with a dashed trail, such as the topic (`; @view3d-marker`): reporters that report one number each.
    Marker {
        label: String,
        x: String,
        y: String,
        z: Option<String>,
    },
    /// The number the model measured for each turn, such as the gap to the turn before (`; @view3d-measure`): a reporter that reports a list
    /// with one number for each turn. It is shown as the model gives it; the view never computes a distance of its own.
    Measure { reporter: String, label: String },
}

impl ViewHint {
    /// The kind's name, as in the JSON.
    pub fn kind(&self) -> &'static str {
        match self {
            ViewHint::Look { .. } => "look",
            ViewHint::Off { .. } => "off",
            ViewHint::Class { .. } => "class",
            ViewHint::Water { .. } => "water",
            ViewHint::River { .. } => "river",
            ViewHint::RiverName { .. } => "river_name",
            ViewHint::Place { .. } => "place",
            ViewHint::Count { .. } => "count",
            ViewHint::About { .. } => "about",
            ViewHint::Caption { .. } => "caption",
            ViewHint::Agents { .. } => "agents",
            ViewHint::Tint { .. } => "tint",
            ViewHint::Lines { .. } => "lines",
            ViewHint::Haze { .. } => "haze",
            ViewHint::Show { .. } => "show",
            ViewHint::Scenario { .. } => "scenario",
            ViewHint::Reference { .. } => "reference",
            ViewHint::Network { .. } => "network",
            ViewHint::Floor { .. } => "floor",
            ViewHint::Points { .. } => "points",
            ViewHint::Marker { .. } => "marker",
            ViewHint::Measure { .. } => "measure",
        }
    }

    /// One of these kinds has at most one hint in a model.
    fn single(kind: &str) -> bool {
        matches!(
            kind,
            "look"
                | "off"
                | "water"
                | "river"
                | "river_name"
                | "about"
                | "caption"
                | "agents"
                | "haze"
                | "reference"
                | "network"
                | "points"
                | "measure"
        )
    }
}

const KINDS: [&str; 22] = [
    "look",
    "off",
    "class",
    "tint",
    "lines",
    "haze",
    "water",
    "river",
    "river_name",
    "place",
    "count",
    "about",
    "caption",
    "agents",
    "show",
    "scenario",
    "reference",
    "network",
    "floor",
    "points",
    "marker",
    "measure",
];

/// The hints of a model's code, and the lines of it the view's reader does not understand.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HintDoc {
    /// The plain `view3d height=... color=...` lines, kept as they are.
    pub base: Vec<String>,
    pub hints: Vec<ViewHint>,
    /// Lines of the family that are not understood (an unknown tag, a bad argument): kept as they are.
    pub leftover: Vec<String>,
    /// Hints read from the `.nls` files the model includes (`__includes`), for reading only: an edit changes the model's own code, never
    /// an included file, and a kind the model's own code has once is not read again from a file.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub included: Vec<IncludedHint>,
}

/// A hint that an included file carries.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct IncludedHint {
    /// The file, as the model's `__includes` names it.
    pub file: String,
    pub hint: ViewHint,
}

/// The most included files read for hints, and the most bytes of each.
const MAX_INCLUDES: usize = 32;
const MAX_INCLUDE_BYTES: usize = 2 << 20;

/// The included files hints may be read from: `.nls` files inside the model's folder (no `..`, no absolute path), as `__includes` names them.
pub fn include_files(code: &str, dir: &std::path::Path) -> Vec<(String, std::path::PathBuf)> {
    logos_syntax::structure_of([code])
        .includes
        .into_iter()
        .filter(|e| {
            let rel = std::path::Path::new(e);
            rel.is_relative()
                && rel
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)))
                && e.to_ascii_lowercase().ends_with(".nls")
        })
        .take(MAX_INCLUDES)
        .map(|e| {
            let path = dir.join(&e);
            (e, path)
        })
        .collect()
}

/// The hint lines (`; @view3d...`) of an included file's text, as they are.
pub fn included_lines(text: &str) -> Vec<String> {
    if text.len() > MAX_INCLUDE_BYTES {
        return Vec::new();
    }
    text.split('\n')
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| is_managed(l))
        .map(str::to_owned)
        .collect()
}

/// The model's own hints, and beside them (in `included`) those of the files it includes, given as (name, text) in the order `__includes` names them.
pub fn parse_model(main: &str, includes: &[(String, String)]) -> HintDoc {
    let mut d = parse(main);
    for (file, text) in includes {
        let from = parse(&included_lines(text).join("\n"));
        for h in from.hints {
            let taken = ViewHint::single(h.kind())
                && (d.hints.iter().any(|x| x.kind() == h.kind())
                    || d.included.iter().any(|x| x.hint.kind() == h.kind()));
            if !taken {
                d.included.push(IncludedHint {
                    file: file.clone(),
                    hint: h,
                });
            }
        }
    }
    d
}

/// The length of the view-hint tag `rest` starts with (`@view3d`, or the alternative `@logos:view3d` spelling, which is also read), if it does.
fn view_tag_len(rest: &str) -> Option<usize> {
    ["@view3d", "@logos:view3d"]
        .into_iter()
        .find(|t| rest.starts_with(t))
        .map(str::len)
}

fn is_managed(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with(';') && view_tag_len(t.trim_start_matches(';').trim_start()).is_some()
}

/// Splits a hint line's arguments into words, keeping a quoted phrase whole.
pub(crate) fn words(rest: &str) -> Vec<String> {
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

/// Whether a hint's NetLogo text only reads: no command word, and no way to end it and start another statement.
pub fn is_reader(text: &str) -> bool {
    const COMMANDS: [&str; 34] = [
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
        "end",
    ];
    if text.trim().is_empty() || text.contains(';') || text.contains('\n') {
        return false;
    }
    !text
        .to_ascii_lowercase()
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .any(|w| COMMANDS.contains(&w))
}

/// The orders a network's floors can be stacked in.
const FLOOR_ORDERS: [&str; 5] = ["listed", "value", "weight", "links", "group"];

fn name_ok(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_?!*<>=-".contains(c))
}

/// A name that is a name and cannot be a command word either (a hint's reporter is run by the app, so it may only read).
fn reader_name(s: &str) -> bool {
    name_ok(s) && is_reader(s)
}

/// A word of a reference line that says how long the recorded run goes or from what seed: `steps:120`, `seed:1935`.
fn run_length_ok(w: &str) -> bool {
    if let Some(n) = w.strip_prefix("steps:") {
        return n.parse::<u32>().is_ok_and(|n| (1..=100_000).contains(&n));
    }
    w.strip_prefix("seed:")
        .is_some_and(|n| n.parse::<i64>().is_ok())
}

fn compass_ok(w: &str) -> bool {
    const NAMES: [&str; 8] = [
        "north",
        "northeast",
        "east",
        "southeast",
        "south",
        "southwest",
        "west",
        "northwest",
    ];
    NAMES.contains(&w.to_ascii_lowercase().as_str()) || w.parse::<f64>().is_ok_and(f64::is_finite)
}

fn color_ok(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// A phrase as one word of a line: quoted, with a quote mark inside turned into an apostrophe (a line has no way to hold one).
pub(crate) fn q(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "'"))
}

pub(crate) fn num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// Checks a hint the way the panel does: names are names, a reporter only reads, a style is a known one.
pub fn check(h: &ViewHint) -> Result<(), String> {
    let finite = |v: f64, what: &str| {
        if v.is_finite() {
            Ok(())
        } else {
            Err(format!("{what} must be a number"))
        }
    };
    let phrase = |s: &str, what: &str| {
        if s.trim().is_empty() {
            Err(format!("{what} cannot be empty"))
        } else {
            Ok(())
        }
    };
    match h {
        ViewHint::Look { .. } | ViewHint::Off { .. } => {}
        ViewHint::Class {
            variable,
            value,
            label,
            style,
        } => {
            if !name_ok(variable) {
                return Err(format!("{variable:?} is not a variable name"));
            }
            finite(*value, "the value")?;
            phrase(label, "the label")?;
            if !(style == "ground" || style == "water" || color_ok(style)) {
                return Err(format!(
                    "the style is `ground`, `water` or a color like #a36717, not {style:?}"
                ));
            }
        }
        ViewHint::Water {
            river,
            above,
            canal,
            order,
            flow,
            names,
        } => {
            for (v, what) in [
                (river, "river"),
                (canal, "canal"),
                (order, "order"),
                (flow, "flow"),
                (names, "names"),
            ] {
                if let Some(v) = v
                    && !name_ok(v)
                {
                    return Err(format!("{what} must be a variable name, not {v:?}"));
                }
            }
            if !(0.0..1.0).contains(above) {
                return Err("above is a share from 0 up to (not including) 1".into());
            }
            if [river, canal, order, flow, names]
                .iter()
                .all(|v| v.is_none())
            {
                return Err("name at least one variable".into());
            }
        }
        ViewHint::River {
            reporter,
            direction,
        } => {
            if !is_reader(reporter) {
                return Err("a river reporter can only read the model: no command words, and one statement on one line".into());
            }
            if let Some(d) = direction
                && !compass_ok(d)
            {
                return Err(format!(
                    "{d:?} is not a compass word or a number of degrees"
                ));
            }
        }
        ViewHint::RiverName { name } => phrase(name, "the name")?,
        ViewHint::Place { x, y, label, .. } => {
            finite(*x, "x")?;
            finite(*y, "y")?;
            phrase(label, "the label")?;
        }
        ViewHint::Count { label, part, whole } => {
            phrase(label, "the label")?;
            if !is_reader(part) || !is_reader(whole) {
                return Err("a count can only read the model: no command words, and one statement on one line".into());
            }
        }
        ViewHint::About { text } => phrase(text, "the text")?,
        ViewHint::Caption { text } => phrase(text, "the text")?,
        ViewHint::Agents { label } => phrase(label, "the label")?,
        ViewHint::Tint {
            reporter,
            color,
            label,
        }
        | ViewHint::Haze {
            reporter,
            color,
            label,
        } => {
            if !is_reader(reporter) {
                return Err("a tint or haze reporter can only read the model: no command words, and one statement on one line".into());
            }
            if !color_ok(color) {
                return Err(format!("the color is like #a36717, not {color:?}"));
            }
            phrase(label, "the label")?;
        }
        ViewHint::Lines {
            variable,
            color,
            label,
        } => {
            if !name_ok(variable) {
                return Err(format!("{variable:?} is not a variable name"));
            }
            if !color_ok(color) {
                return Err(format!("the color is like #a36717, not {color:?}"));
            }
            phrase(label, "the label")?;
        }
        ViewHint::Show { setting, label, .. } => {
            if !name_ok(setting) {
                return Err(format!("{setting:?} is not a setting name"));
            }
            phrase(label, "the label")?;
        }
        ViewHint::Scenario {
            setting,
            op,
            value,
            label,
        } => {
            if !name_ok(setting) {
                return Err(format!("{setting:?} is not a setting name"));
            }
            if !["<", "<=", ">", ">=", "="].contains(&op.as_str()) {
                return Err("op is one of <, <=, >, >=, =".into());
            }
            finite(*value, "the value")?;
            phrase(label, "the label")?;
        }
        ViewHint::Reference {
            label,
            folder,
            setting,
            others,
        } => {
            phrase(label, "the label")?;
            let p = std::path::Path::new(folder);
            if folder.is_empty()
                || p.is_absolute()
                || !p
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)))
            {
                return Err("the folder is a folder inside the model's folder, such as reference/usual-year".into());
            }
            if folder.contains(char::is_whitespace) {
                return Err("the folder cannot contain spaces".into());
            }
            if !name_ok(setting) || !others.iter().all(|o| name_ok(o) || run_length_ok(o)) {
                return Err("the settings must be setting names (a name may carry the value the recording sets, `name=true` or `name=40`), and the line may end with `steps:N` and `seed:N`".into());
            }
        }
        ViewHint::Network {
            of,
            floors,
            height,
            weight,
            size,
            order,
            top,
        } => {
            for (v, what) in [
                (of, "of"),
                (height, "height"),
                (weight, "weight"),
                (size, "size"),
            ] {
                if let Some(v) = v
                    && !reader_name(v)
                {
                    return Err(format!(
                        "{what} must be a name that only reads the model, not {v:?}"
                    ));
                }
            }
            if let Some(v) = floors
                && v != "breed"
                && !reader_name(v)
            {
                return Err(format!(
                    "floors is `breed` or a link variable name, not {v:?}"
                ));
            }
            if let Some(o) = order
                && !FLOOR_ORDERS.contains(&o.as_str())
            {
                return Err(format!("order is one of {}", FLOOR_ORDERS.join(", ")));
            }
            if let Some(t) = top
                && !(1..=5000).contains(t)
            {
                return Err("top is a number of links from 1 to 5000".into());
            }
        }
        ViewHint::Points {
            x,
            y,
            z,
            group,
            label,
            keep,
            open,
        } => {
            for (v, what) in [
                (Some(x), "x"),
                (Some(y), "y"),
                (z.as_ref(), "z"),
                (group.as_ref(), "group"),
                (label.as_ref(), "label"),
            ] {
                if let Some(v) = v
                    && !reader_name(v)
                {
                    return Err(format!(
                        "{what} must be a name that only reads the model, not {v:?}"
                    ));
                }
            }
            if let Some(k) = keep
                && *k > 100_000
            {
                return Err("keep is a number of turns, 0 for all".into());
            }
            match open.as_deref() {
                None | Some("time") => {}
                Some("space") if z.is_some() => {}
                Some("space") => return Err("open=space needs a z reporter".into()),
                Some(o) => return Err(format!("open is time or space, not {o:?}")),
            }
        }
        ViewHint::Marker { label, x, y, z } => {
            phrase(label, "the label")?;
            for (v, what) in [(Some(x), "x"), (Some(y), "y"), (z.as_ref(), "z")] {
                if let Some(v) = v
                    && !reader_name(v)
                {
                    return Err(format!(
                        "{what} must be a name that only reads the model, not {v:?}"
                    ));
                }
            }
        }
        ViewHint::Measure { reporter, label } => {
            if !reader_name(reporter) {
                return Err(format!(
                    "the reporter must be a name that only reads the model, not {reporter:?}"
                ));
            }
            phrase(label, "the label")?;
        }
        ViewHint::Floor {
            value,
            label,
            color,
            group,
        } => {
            if value.trim().is_empty() {
                return Err("the value is a breed name, a number or a text".into());
            }
            phrase(label, "the label")?;
            if let Some(c) = color
                && !color_ok(c)
            {
                return Err(format!("the color is like #1b6fb0, not {c:?}"));
            }
            if let Some(g) = group
                && !name_ok(g)
            {
                return Err(format!("the group is one word, not {g:?}"));
            }
        }
    }
    Ok(())
}

/// The hint a line says, or `None` when the line is not understood.
fn parse_line(tag: &str, w: &[String]) -> Option<ViewHint> {
    let get = |i: usize| w.get(i).cloned();
    let hint = match tag {
        "-class" => ViewHint::Class {
            variable: get(0)?,
            value: w.get(1)?.parse().ok()?,
            label: get(2)?,
            style: get(3)
                .unwrap_or_else(|| "ground".into())
                .to_ascii_lowercase(),
        },
        "-water" => {
            let mut kv = BTreeMap::new();
            for x in w {
                let (k, v) = x.split_once('=')?;
                kv.insert(k.to_owned(), v.to_owned());
            }
            let name = |k: &str| kv.get(k).cloned();
            ViewHint::Water {
                river: name("river"),
                above: name("above").and_then(|a| a.parse().ok()).unwrap_or(0.0),
                canal: name("canal"),
                order: name("order"),
                flow: name("flow"),
                names: name("names"),
            }
        }
        "-river" => ViewHint::River {
            reporter: get(0)?,
            direction: get(1),
        },
        "-label" if w.first().is_some_and(|x| x.eq_ignore_ascii_case("river")) => {
            ViewHint::RiverName { name: get(1)? }
        }
        "-place" => ViewHint::Place {
            x: w.first()?.parse().ok()?,
            y: w.get(1)?.parse().ok()?,
            label: get(2)?,
            note: get(3),
        },
        "-count" => ViewHint::Count {
            label: get(0)?,
            part: get(1)?,
            whole: get(2)?,
        },
        "-about" => ViewHint::About { text: get(0)? },
        "-caption" => ViewHint::Caption { text: get(0)? },
        "-agents" => ViewHint::Agents { label: get(0)? },
        "-tint" => ViewHint::Tint {
            reporter: get(0)?,
            color: get(1)?.to_ascii_lowercase(),
            label: get(2)?,
        },
        "-lines" => ViewHint::Lines {
            variable: get(0)?,
            color: get(1)?.to_ascii_lowercase(),
            label: get(2)?,
        },
        "-haze" => ViewHint::Haze {
            reporter: get(0)?,
            color: get(1)?.to_ascii_lowercase(),
            label: get(2)?,
        },
        "-show" => ViewHint::Show {
            setting: get(0)?,
            label: get(1)?,
            note: get(2),
        },
        "-scenario" => ViewHint::Scenario {
            setting: get(0)?,
            op: get(1)?,
            value: w.get(2)?.parse().ok()?,
            label: get(3)?,
        },
        "-reference" => ViewHint::Reference {
            label: get(0)?,
            folder: get(1)?,
            setting: get(2)?,
            others: w.iter().skip(3).cloned().collect(),
        },
        "-network" => {
            let mut kv = BTreeMap::new();
            for x in w {
                let (k, v) = x.split_once('=')?;
                if !["of", "floors", "height", "weight", "size", "order", "top"].contains(&k)
                    || kv.insert(k, v.to_owned()).is_some()
                {
                    return None;
                }
            }
            let name = |k: &str| kv.get(k).cloned();
            ViewHint::Network {
                of: name("of"),
                floors: name("floors"),
                height: name("height"),
                weight: name("weight"),
                size: name("size"),
                order: name("order"),
                top: match kv.get("top") {
                    Some(t) if t.bytes().all(|b| b.is_ascii_digit()) => Some(t.parse().ok()?),
                    Some(_) => return None,
                    None => None,
                },
            }
        }
        "-points" => {
            let mut kv = BTreeMap::new();
            for x in w {
                let (k, v) = x.split_once('=')?;
                if !["x", "y", "z", "group", "label", "keep", "open"].contains(&k)
                    || kv.insert(k, v.to_owned()).is_some()
                {
                    return None;
                }
            }
            ViewHint::Points {
                x: kv.get("x")?.clone(),
                y: kv.get("y")?.clone(),
                z: kv.get("z").cloned(),
                group: kv.get("group").cloned(),
                label: kv.get("label").cloned(),
                keep: match kv.get("keep") {
                    Some(t) if !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()) => {
                        Some(t.parse().ok()?)
                    }
                    Some(_) => return None,
                    None => None,
                },
                open: kv.get("open").cloned(),
            }
        }
        "-marker" if w.len() == 3 || w.len() == 4 => ViewHint::Marker {
            label: get(0)?,
            x: get(1)?,
            y: get(2)?,
            z: get(3),
        },
        "-measure" if w.len() == 2 => ViewHint::Measure {
            reporter: get(0)?,
            label: get(1)?,
        },
        "-floor" => {
            let (color, group) = match (get(2), get(3)) {
                (Some(c), g) if color_ok(&c) => (Some(c.to_ascii_lowercase()), g),
                (g, None) => (None, g),
                _ => return None,
            };
            ViewHint::Floor {
                value: get(0)?,
                label: get(1)?,
                color,
                group,
            }
        }
        _ => return None,
    };
    check(&hint).ok()?;
    Some(hint)
}

/// The hints in a model's code.
pub fn parse(code: &str) -> HintDoc {
    let mut d = HintDoc::default();
    for raw in code.split('\n') {
        let line = raw.trim_end_matches('\r');
        if !is_managed(line) {
            continue;
        }
        let rest = line.trim_start().trim_start_matches(';').trim_start();
        let after = &rest[view_tag_len(rest).unwrap_or(0)..];
        let tag_end = after.find(char::is_whitespace).unwrap_or(after.len());
        let (tag, args) = (&after[..tag_end], after[tag_end..].trim());
        let w = words(args);
        let hint = if tag.is_empty() {
            if w.len() == 1 && w[0].eq_ignore_ascii_case("look=natural") {
                Some(ViewHint::Look { natural: true })
            } else if w.len() == 1 && w[0].eq_ignore_ascii_case("off") {
                Some(ViewHint::Off {})
            } else if !w.is_empty()
                && w.iter().all(|x| {
                    ["height=", "color=", "look=", "edges=", "relief="]
                        .iter()
                        .any(|k| x.starts_with(k))
                })
            {
                d.base.push(line.to_owned());
                continue;
            } else {
                None
            }
        } else {
            parse_line(tag, &w)
        };
        match hint {
            // A second hint of a kind that has one is not understood: kept as it is, not merged.
            Some(h)
                if ViewHint::single(h.kind()) && d.hints.iter().any(|x| x.kind() == h.kind()) =>
            {
                d.leftover.push(line.to_owned())
            }
            Some(h) => d.hints.push(h),
            None => d.leftover.push(line.to_owned()),
        }
    }
    d
}

/// The lines of a hint.
fn line_of(h: &ViewHint) -> Option<String> {
    Some(match h {
        ViewHint::Off {} => "; @view3d off".to_owned(),
        ViewHint::Look { natural } => {
            if *natural {
                "; @view3d look=natural".to_owned()
            } else {
                return None;
            }
        }
        ViewHint::Class {
            variable,
            value,
            label,
            style,
        } => format!(
            "; @view3d-class {variable} {} {} {style}",
            num(*value),
            q(label)
        ),
        ViewHint::Water {
            river,
            above,
            canal,
            order,
            flow,
            names,
        } => {
            let mut parts = Vec::new();
            if let Some(v) = river {
                parts.push(format!("river={v}"));
            }
            if *above > 0.0 {
                parts.push(format!("above={}", num(*above)));
            }
            for (k, v) in [
                ("canal", canal),
                ("order", order),
                ("flow", flow),
                ("names", names),
            ] {
                if let Some(v) = v {
                    parts.push(format!("{k}={v}"));
                }
            }
            format!("; @view3d-water {}", parts.join(" "))
        }
        ViewHint::River {
            reporter,
            direction,
        } => match direction {
            Some(d) => format!("; @view3d-river {} {d}", q(reporter)),
            None => format!("; @view3d-river {}", q(reporter)),
        },
        ViewHint::RiverName { name } => format!("; @view3d-label river {}", q(name)),
        ViewHint::Place { x, y, label, note } => match note {
            Some(n) => format!(
                "; @view3d-place {} {} {} {}",
                num(*x),
                num(*y),
                q(label),
                q(n)
            ),
            None => format!("; @view3d-place {} {} {}", num(*x), num(*y), q(label)),
        },
        ViewHint::Count { label, part, whole } => {
            format!("; @view3d-count {} {} {}", q(label), q(part), q(whole))
        }
        ViewHint::About { text } => format!("; @view3d-about {}", q(text)),
        ViewHint::Caption { text } => format!("; @view3d-caption {}", q(text)),
        ViewHint::Agents { label } => format!("; @view3d-agents {}", q(label)),
        ViewHint::Tint {
            reporter,
            color,
            label,
        } => format!("; @view3d-tint {} {color} {}", q(reporter), q(label)),
        ViewHint::Lines {
            variable,
            color,
            label,
        } => format!("; @view3d-lines {variable} {color} {}", q(label)),
        ViewHint::Haze {
            reporter,
            color,
            label,
        } => format!("; @view3d-haze {} {color} {}", q(reporter), q(label)),
        ViewHint::Show {
            setting,
            label,
            note,
        } => match note {
            Some(n) => format!("; @view3d-show {setting} {} {}", q(label), q(n)),
            None => format!("; @view3d-show {setting} {}", q(label)),
        },
        ViewHint::Scenario {
            setting,
            op,
            value,
            label,
        } => format!(
            "; @view3d-scenario {setting} {op} {} {}",
            num(*value),
            q(label)
        ),
        ViewHint::Reference {
            label,
            folder,
            setting,
            others,
        } => {
            let rest: Vec<&str> = std::iter::once(setting.as_str())
                .chain(others.iter().map(String::as_str))
                .collect();
            format!(
                "; @view3d-reference {} {folder} {}",
                q(label),
                rest.join(" ")
            )
        }
        ViewHint::Network {
            of,
            floors,
            height,
            weight,
            size,
            order,
            top,
        } => {
            let mut parts = Vec::new();
            for (k, v) in [
                ("of", of),
                ("floors", floors),
                ("height", height),
                ("weight", weight),
                ("size", size),
                ("order", order),
            ] {
                if let Some(v) = v {
                    parts.push(format!("{k}={v}"));
                }
            }
            if let Some(t) = top {
                parts.push(format!("top={t}"));
            }
            if parts.is_empty() {
                "; @view3d-network".to_owned()
            } else {
                format!("; @view3d-network {}", parts.join(" "))
            }
        }
        ViewHint::Points {
            x,
            y,
            z,
            group,
            label,
            keep,
            open,
        } => {
            let mut l = format!("; @view3d-points x={x} y={y}");
            for (k, v) in [("z", z), ("group", group), ("label", label)] {
                if let Some(v) = v {
                    l.push_str(&format!(" {k}={v}"));
                }
            }
            if let Some(k) = keep {
                l.push_str(&format!(" keep={k}"));
            }
            if let Some(o) = open {
                l.push_str(&format!(" open={o}"));
            }
            l
        }
        ViewHint::Marker { label, x, y, z } => {
            let mut l = format!("; @view3d-marker {} {x} {y}", q(label));
            if let Some(z) = z {
                l.push(' ');
                l.push_str(z);
            }
            l
        }
        ViewHint::Measure { reporter, label } => {
            format!("; @view3d-measure {reporter} {}", q(label))
        }
        ViewHint::Floor {
            value,
            label,
            color,
            group,
        } => {
            let v = if value.contains(char::is_whitespace) || value.contains('"') {
                q(value)
            } else {
                value.clone()
            };
            let mut l = format!("; @view3d-floor {v} {}", q(label));
            if let Some(c) = color {
                l.push(' ');
                l.push_str(c);
            }
            if let Some(g) = group {
                l.push(' ');
                l.push_str(g);
            }
            l
        }
    })
}

/// The code with its hint lines replaced by those of `d`: where the first hint line was (or at the top when there was none), in a fixed
/// order, every other line untouched and the file's line endings kept.
pub fn write(code: &str, d: &HintDoc) -> String {
    let crlf = code.contains("\r\n");
    let lines: Vec<&str> = code.split('\n').collect();
    let first = lines.iter().position(|l| is_managed(l));
    let kept: Vec<&str> = lines.iter().copied().filter(|l| !is_managed(l)).collect();
    let mut block: Vec<String> = d.base.clone();
    for kind in KINDS {
        block.extend(
            d.hints
                .iter()
                .filter(|h| h.kind() == kind)
                .filter_map(line_of),
        );
    }
    block.extend(d.leftover.iter().cloned());
    if crlf {
        block = block.into_iter().map(|l| format!("{l}\r")).collect();
    }
    if block.is_empty() && first.is_none() {
        return code.to_owned();
    }
    if first.is_none() && kept.len() == 1 && kept[0].is_empty() {
        return format!("{}\n", block.join("\n"));
    }
    let at = first.unwrap_or(0);
    let mut out: Vec<String> = kept[..at].iter().map(|s| (*s).to_owned()).collect();
    out.extend(block);
    out.extend(kept[at..].iter().map(|s| (*s).to_owned()));
    out.join("\n")
}

/// The code without any hint line: what must be the same before and after a hint edit.
pub fn strip(code: &str) -> String {
    code.split('\n')
        .filter(|l| !is_managed(l))
        .collect::<Vec<_>>()
        .join("\n")
}

fn invalid(message: impl Into<String>) -> CallError {
    CallError::new(ErrorKind::InvalidParams, message)
}

/// Adds a hint. A kind with at most one hint (the look, the water, the river, its name, the about sentence, the recorded run) is set; a class
/// for a variable and value already named is replaced; any other is added to the end of its kind.
pub fn add(d: &mut HintDoc, h: ViewHint) -> Result<String, String> {
    check(&h)?;
    let kind = h.kind();
    let summary = format!("Added a {kind} hint");
    if ViewHint::single(kind) {
        match d.hints.iter().position(|x| x.kind() == kind) {
            Some(i) => d.hints[i] = h,
            None => d.hints.push(h),
        }
        return Ok(format!("Set the {kind} hint"));
    }
    if let ViewHint::Class { variable, value, .. } = &h
        && let Some(i) = d.hints.iter().position(|x| matches!(x, ViewHint::Class { variable: v, value: n, .. } if v.eq_ignore_ascii_case(variable) && n == value))
    {
        d.hints[i] = h;
        return Ok("Replaced the class hint for that value".into());
    }
    if let ViewHint::Floor { value, .. } = &h
        && let Some(i) = d
            .hints
            .iter()
            .position(|x| matches!(x, ViewHint::Floor { value: v, .. } if v == value))
    {
        d.hints[i] = h;
        return Ok("Replaced the floor hint for that value".into());
    }
    d.hints.push(h);
    Ok(summary)
}

fn position(d: &HintDoc, kind: &str, index: usize) -> Result<usize, String> {
    if !KINDS.contains(&kind) {
        return Err(format!("the kinds are {}", KINDS.join(", ")));
    }
    d.hints
        .iter()
        .enumerate()
        .filter(|(_, h)| h.kind() == kind)
        .nth(index)
        .map(|(i, _)| i)
        .ok_or_else(|| {
            format!("the model has no {kind} hint number {index} (counting from 0 within its kind)")
        })
}

/// Replaces the `index`th hint of a kind (counting from 0 within the kind) with another of the same kind.
pub fn replace(d: &mut HintDoc, kind: &str, index: usize, h: ViewHint) -> Result<String, String> {
    check(&h)?;
    if h.kind() != kind {
        return Err(format!(
            "the new hint is a {} hint, not a {kind} hint",
            h.kind()
        ));
    }
    let i = position(d, kind, index)?;
    d.hints[i] = h;
    Ok(format!("Replaced {kind} hint {index}"))
}

/// Removes the `index`th hint of a kind.
pub fn remove(d: &mut HintDoc, kind: &str, index: usize) -> Result<String, String> {
    let i = position(d, kind, index)?;
    d.hints.remove(i);
    Ok(format!("Removed {kind} hint {index}"))
}

// ------------------------------------------------------------------------------- the capabilities

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ViewHintsParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left out.
    pub model: Option<String>,
}

pub struct ModelViewHints;

impl Capability for ModelViewHints {
    const NAME: &'static str = "model.view_hints";
    const DESCRIPTION: &'static str = "Lists the 3D view's legend and label hints in the model's code (the `; @view3d*` comment lines): what each class of a patch variable is called and how it is drawn, which variables hold the river and canals, named places, counts, the sentence under the title, shown settings, names for cases, and the recorded run. `hints` are numbered from 0 within each kind; `leftover` are lines the view does not understand; `included` are hints read from the `.nls` files the model includes (with their file; edits never change those files). Also the `off` hint (no 3D picture of the patches), the `network` hint (the network drawn as floors or lifted) and its `floor` labels, and the conversation hints: `points` (a bubble for each turn, from reporters that report one list entry per turn), `marker` (a named place) and `measure` (the number the model measured for each turn).";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = ViewHintsParams;
    type Output = HintDoc;

    fn call(cx: &Context, p: ViewHintsParams) -> Result<HintDoc, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let text = cx
            .host
            .text(&model)
            .ok_or_else(|| CallError::not_found(format!("cannot read {}", model.display())))?;
        let m = Nlogox::parse(text).map_err(|e| CallError::failed(e.to_string()))?;
        let code = m.code().map_err(|e| CallError::failed(e.to_string()))?;
        let dir = model.parent().unwrap_or(std::path::Path::new("."));
        let includes: Vec<(String, String)> = include_files(&code, dir)
            .into_iter()
            .filter_map(|(name, path)| cx.host.text(&path).map(|t| (name, t)))
            .collect();
        Ok(parse_model(&code, &includes))
    }
}

fn edit_code(
    m: &mut Nlogox,
    f: impl FnOnce(&mut HintDoc) -> Result<String, String>,
) -> Result<String, CallError> {
    let code = m.code().map_err(|e| CallError::failed(e.to_string()))?;
    let mut doc = parse(&code);
    let summary = f(&mut doc).map_err(invalid)?;
    let new = write(&code, &doc);
    // Only the hint lines may change.
    if strip(&new) != strip(&code) {
        return Err(CallError::failed(
            "the edit would have changed more than the view's hint lines; nothing was changed",
        ));
    }
    if new != code {
        m.set_code(&new).map_err(|e| invalid(e.to_string()))?;
    }
    Ok(summary)
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddViewHintParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left out.
    pub model: Option<String>,
    /// The hint to add.
    pub hint: ViewHint,
}

pub struct AddViewHint;

impl EditSpec for AddViewHint {
    const NAME: &'static str = "model.add_view_hint";
    const DESCRIPTION: &'static str = "Adds a legend or label hint to the 3D view (a `; @view3d*` comment line in the model's code), such as the name of a class of a patch variable, a place label, a count, a name for a case, or a shown setting. Only these comment lines change: the model's own code and results never do. A reporter (the river's, a count's) may only read the model. A hint of a kind a model has once (the look, the water, the river, its name, the about sentence, the recorded run) sets it; a class for a variable and value already named replaces that one. See model.view_hints for what is there.";
    type Params = AddViewHintParams;

    fn model(p: &AddViewHintParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &AddViewHintParams) -> Result<String, CallError> {
        edit_code(m, |d| add(d, p.hint.clone()))
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplaceViewHintParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left out.
    pub model: Option<String>,
    /// The kind of the hint to replace (`class`, `place`, `count`, ...), as model.view_hints shows it.
    pub kind: String,
    /// Which one of that kind, counting from 0 in the order model.view_hints lists them.
    pub index: usize,
    /// The hint to put in its place, of the same kind.
    pub hint: ViewHint,
}

pub struct ReplaceViewHint;

impl EditSpec for ReplaceViewHint {
    const NAME: &'static str = "model.replace_view_hint";
    const DESCRIPTION: &'static str = "Replaces one legend or label hint of the 3D view with another of the same kind (see model.view_hints for the kinds and numbers). Only the view's comment lines change.";
    type Params = ReplaceViewHintParams;

    fn model(p: &ReplaceViewHintParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &ReplaceViewHintParams) -> Result<String, CallError> {
        edit_code(m, |d| replace(d, &p.kind, p.index, p.hint.clone()))
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveViewHintParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left out.
    pub model: Option<String>,
    /// The kind of the hint to remove (`class`, `place`, `count`, ...).
    pub kind: String,
    /// Which one of that kind, counting from 0 in the order model.view_hints lists them.
    pub index: usize,
}

pub struct RemoveViewHint;

impl EditSpec for RemoveViewHint {
    const NAME: &'static str = "model.remove_view_hint";
    const DESCRIPTION: &'static str = "Removes one legend or label hint of the 3D view (see model.view_hints for the kinds and numbers). Only the view's comment lines change.";
    type Params = RemoveViewHintParams;

    fn model(p: &RemoveViewHintParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &RemoveViewHintParams) -> Result<String, CallError> {
        edit_code(m, |d| remove(d, &p.kind, p.index))
    }
}

/// The capabilities in this module, in table order.
pub(crate) fn entries() -> Vec<crate::Entry> {
    vec![
        crate::entry::<ModelViewHints>(),
        crate::entry::<Edit<AddViewHint>>(),
        crate::entry::<Edit<ReplaceViewHint>>(),
        crate::entry::<Edit<RemoveViewHint>>(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "extensions [ landscape ]\n; ordinary comment\n; @view3d height=elevation color=land-cover\n; @view3d look=natural\n; @view3d-class land-cover 0 \"Open desert\" ground\n; @view3d-class land-cover 3 \"Field, watered\" #0f7857\n; @view3d-place 1 2 \"A mound\"\nto setup\n  clear-all\nend\n";

    #[test]
    fn the_lines_read_back_as_the_same_hints() {
        let d = parse(CODE);
        assert_eq!(d.leftover.len(), 0);
        assert_eq!(d.base.len(), 1);
        assert_eq!(d.hints.len(), 4);
        assert_eq!(parse(&write(CODE, &d)), d);
        assert_eq!(strip(&write(CODE, &d)), strip(CODE));
    }

    #[test]
    fn the_tint_lines_haze_caption_and_agents_lines_are_understood_and_guarded() {
        let code = "; @view3d look=natural edges=sharp relief=14 height=elevation color=land-kind\n; @view3d-class land-kind 0 \"Prairie\" #5f8f3e\n; @view3d-tint \"min (list 1 (6 * (1 - min (list 1 topsoil))))\" #fffaf0 \"Topsoil blown away\"\n; @view3d-lines section-id #3b4b5a \"Section lines\"\n; @view3d-haze \"min (list 1 (dust-days-this-month / 8))\" #b8956a \"Dust in the air\"\n; @view3d-caption \"The land is today's ground.\"\n; @view3d-agents \"A house: one farm family\"\nto setup\nend\n";
        let d = parse(code);
        assert_eq!(
            d.leftover.len(),
            0,
            "every line is understood: {:?}",
            d.leftover
        );
        assert_eq!(d.base.len(), 1, "the first line is kept as it is");
        assert_eq!(d.hints.len(), 6);
        assert_eq!(parse(&write(code, &d)), d);
        assert_eq!(strip(&write(code, &d)), strip(code));
        // A tint or haze that would change the model, a color that is not one, or a doubled haze is kept rather than merged.
        let bad = parse(
            "; @view3d-tint \"ask patches [ die ]\" #ffffff \"No\"\n; @view3d-haze \"1\" red \"No\"\n; @view3d-lines section-id\n",
        );
        assert_eq!(bad.leftover.len(), 3);
        assert!(
            add(
                &mut parse(code),
                ViewHint::Tint {
                    reporter: "ask patches [ die ]".into(),
                    color: "#ffffff".into(),
                    label: "x".into()
                }
            )
            .is_err()
        );
    }

    #[test]
    fn adding_replacing_and_removing_change_only_the_hint_lines() {
        let mut d = parse(CODE);
        add(
            &mut d,
            ViewHint::Class {
                variable: "land-cover".into(),
                value: 3.0,
                label: "Watered field".into(),
                style: "water".into(),
            },
        )
        .unwrap();
        add(
            &mut d,
            ViewHint::Place {
                x: 5.0,
                y: 6.0,
                label: "Canal \"Ten\"".into(),
                note: Some("A canal.".into()),
            },
        )
        .unwrap();
        add(
            &mut d,
            ViewHint::About {
                text: "A map.".into(),
            },
        )
        .unwrap();
        add(
            &mut d,
            ViewHint::About {
                text: "A better map.".into(),
            },
        )
        .unwrap();
        let out = write(CODE, &d);
        assert_eq!(strip(&out), strip(CODE), "every other line is as it was");
        assert!(out.contains("view3d-class land-cover 3 \"Watered field\" water"));
        assert!(
            !out.contains("Field, watered"),
            "the class for that value was replaced, not doubled"
        );
        assert!(
            out.contains("view3d-place 5 6 \"Canal 'Ten'\" \"A canal.\""),
            "a quote mark becomes an apostrophe"
        );
        assert_eq!(
            out.matches("view3d-about").count(),
            1,
            "a singleton is set, not added"
        );
        remove(&mut d, "place", 0).unwrap();
        assert!(!write(CODE, &d).contains("A mound"));
        replace(
            &mut d,
            "place",
            0,
            ViewHint::Place {
                x: 9.0,
                y: 9.0,
                label: "Elsewhere".into(),
                note: None,
            },
        )
        .unwrap();
        assert!(write(CODE, &d).contains("view3d-place 9 9 \"Elsewhere\""));
        assert!(remove(&mut d, "place", 7).is_err());
        assert!(
            replace(&mut d, "place", 0, ViewHint::About { text: "x".into() }).is_err(),
            "the same kind only"
        );
        assert!(remove(&mut d, "nonsense", 0).is_err());
    }

    #[test]
    fn the_guards_refuse_what_the_panel_refuses() {
        let mut d = HintDoc::default();
        let bad = ViewHint::Count {
            label: "x".into(),
            part: "ask patches [ die ]".into(),
            whole: "count patches".into(),
        };
        assert!(add(&mut d, bad).unwrap_err().contains("only read"));
        assert!(
            add(
                &mut d,
                ViewHint::Count {
                    label: "x".into(),
                    part: "count patches; die".into(),
                    whole: "count patches".into()
                }
            )
            .is_err()
        );
        assert!(
            add(
                &mut d,
                ViewHint::River {
                    reporter: "setup".into(),
                    direction: None
                }
            )
            .is_err()
        );
        assert!(
            add(
                &mut d,
                ViewHint::River {
                    reporter: "ifelse-value (member? self river) [ 1 ] [ 0 ]".into(),
                    direction: Some("sideways".into())
                }
            )
            .is_err()
        );
        assert!(
            add(
                &mut d,
                ViewHint::Class {
                    variable: "bad name".into(),
                    value: 1.0,
                    label: "x".into(),
                    style: "ground".into()
                }
            )
            .is_err()
        );
        assert!(
            add(
                &mut d,
                ViewHint::Class {
                    variable: "v".into(),
                    value: 1.0,
                    label: "x".into(),
                    style: "purple".into()
                }
            )
            .is_err()
        );
        assert!(
            add(
                &mut d,
                ViewHint::Reference {
                    label: "x".into(),
                    folder: "../outside".into(),
                    setting: "s".into(),
                    others: vec![]
                }
            )
            .is_err()
        );
        assert!(
            add(
                &mut d,
                ViewHint::Scenario {
                    setting: "s".into(),
                    op: "~".into(),
                    value: 1.0,
                    label: "x".into()
                }
            )
            .is_err()
        );
        assert!(d.hints.is_empty(), "nothing was added");
    }

    #[test]
    fn a_model_with_no_hints_gets_them_at_the_top_and_crlf_is_kept() {
        let plain = "globals [ x ]\nto setup\n  clear-all\nend\n";
        let mut d = HintDoc::default();
        add(&mut d, ViewHint::Look { natural: true }).unwrap();
        let out = write(plain, &d);
        assert!(out.starts_with("; @view3d look=natural\nglobals"));
        assert_eq!(strip(&out), plain);
        let crlf = plain.replace('\n', "\r\n");
        let out = write(&crlf, &d);
        assert!(
            out.split('\n')
                .take(3)
                .all(|l| l.is_empty() || l.ends_with('\r')),
            "{out:?}"
        );
        assert_eq!(strip(&out), crlf);
    }

    #[test]
    fn a_line_that_is_not_understood_is_kept() {
        let code =
            "; @view3d-futuretag x\n; @view3d-class v z \"Not a number\" ground\nto go end\n";
        let d = parse(code);
        assert_eq!(d.leftover.len(), 2);
        let out = write(code, &d);
        assert!(out.contains("futuretag") && out.contains("Not a number"));
        assert_eq!(strip(&out), strip(code));
    }
}

#[cfg(test)]
mod neutral_spelling {
    use super::*;

    #[test]
    fn the_neutral_tag_is_written_and_both_spellings_are_read() {
        let new = "; @view3d look=natural\n; @view3d-about \"A map.\"\n";
        let old = new.replace("@view3d", "@logos:view3d");
        assert_eq!(parse(new), parse(&old));
        let line = line_of(&ViewHint::Look { natural: true }).unwrap();
        assert_eq!(line, "; @view3d look=natural");
    }
}

#[cfg(test)]
mod included_hints {
    use super::*;

    #[test]
    fn an_included_file_gives_hints_beside_the_models_own() {
        let files = vec![(
            "src/code.nls".to_owned(),
            "to x end\n; @view3d off\n; @view3d-place 1 2 \"A\"\r\n".to_owned(),
        )];
        let d = parse_model("; @view3d-place 3 4 \"B\"\n", &files);
        assert_eq!(d.hints.len(), 1, "an edit sees only the model's own lines");
        assert_eq!(d.included.len(), 2);
        assert_eq!(d.included[0].file, "src/code.nls");
        assert_eq!(d.included[0].hint, ViewHint::Off {});
    }

    #[test]
    fn a_kind_the_model_has_once_is_not_read_again_from_a_file() {
        let files = vec![
            ("a.nls".to_owned(), "; @view3d-about \"A\"\n".to_owned()),
            (
                "b.nls".to_owned(),
                "; @view3d-about \"B\"\n; @view3d off\n".to_owned(),
            ),
        ];
        let d = parse_model("; @view3d off\n", &files);
        assert_eq!(d.included.len(), 1);
        assert_eq!(d.included[0].file, "a.nls");
        let d = parse_model("", &files);
        assert_eq!(d.included.len(), 2);
    }

    #[test]
    fn only_nls_files_inside_the_models_folder_are_read() {
        let dir = std::path::Path::new("m");
        let code =
            "__includes [ \"a.nls\" \"lib/b.nls\" \"../c.nls\" \"/d.nls\" \"e.txt\" ]\nto x end";
        let names: Vec<String> = include_files(code, dir)
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        assert_eq!(names, vec!["a.nls", "lib/b.nls"]);
    }
}

#[cfg(test)]
mod off_line {
    use super::*;

    #[test]
    fn off_alone_is_read_either_spelling_and_written_back() {
        for code in ["; @view3d off\n", "; @logos:view3d OFF\n"] {
            let d = parse(code);
            assert_eq!(d.hints, vec![ViewHint::Off {}]);
            assert!(d.leftover.is_empty() && d.base.is_empty());
        }
        assert_eq!(
            write("x\n", &parse("; @view3d off\nx\n")),
            "; @view3d off\nx\n"
        );
    }

    #[test]
    fn off_with_other_words_is_not_understood_and_a_second_off_is_kept() {
        let d = parse("; @view3d off height=x\n; @view3d off extra\n");
        assert!(d.hints.is_empty());
        assert_eq!(d.leftover.len(), 2);
        let d = parse("; @view3d off\n; @view3d off\n");
        assert_eq!((d.hints.len(), d.leftover.len()), (1, 1));
    }

    #[test]
    fn off_beside_a_network_line_does_not_turn_the_network_off() {
        let d = parse("; @view3d off\n; @view3d-network floors=breed\n");
        assert_eq!(d.hints.len(), 2);
        assert!(d.hints.iter().any(|h| h.kind() == "network"));
    }
}

#[cfg(test)]
mod network_floors {
    use super::*;

    fn net(line: &str) -> HintDoc {
        parse(line)
    }

    #[test]
    fn a_network_line_is_read_with_its_keys() {
        let d = net("; @view3d-network floors=breed weight=pounds size=pounds-given\n");
        assert!(d.leftover.is_empty());
        assert_eq!(
            d.hints,
            vec![ViewHint::Network {
                of: None,
                floors: Some("breed".into()),
                height: None,
                weight: Some("pounds".into()),
                size: Some("pounds-given".into()),
                order: None,
                top: None,
            }]
        );
        let all = net("; @logos:view3d-network of=households floors=year order=value top=80\n");
        assert!(all.leftover.is_empty());
        assert_eq!(all.hints.len(), 1);
    }

    #[test]
    fn a_network_line_with_a_command_word_an_unknown_key_or_a_bad_number_is_kept_not_used() {
        for bad in [
            "; @view3d-network height=die",
            "; @view3d-network colour=x",
            "; @view3d-network top=0",
            "; @view3d-network top=5001",
            "; @view3d-network top=many",
            "; @view3d-network order=random",
            "; @view3d-network floors=breed floors=year",
            "; @view3d-network floors",
        ] {
            let d = net(bad);
            assert!(d.hints.is_empty(), "{bad}");
            assert_eq!(d.leftover.len(), 1, "{bad}");
        }
    }

    #[test]
    fn a_second_network_line_is_not_used() {
        let d = net("; @view3d-network floors=breed\n; @view3d-network floors=year\n");
        assert_eq!(d.hints.len(), 1);
        assert_eq!(d.leftover, vec!["; @view3d-network floors=year".to_owned()]);
    }

    #[test]
    fn a_floor_line_has_a_label_and_may_have_a_color_and_a_group() {
        let d = net(
            "; @view3d-floor beluga-links \"Beluga\" #1B6FB0 marine\n; @view3d-floor help-links \"Cash & equipment\" help\n; @view3d-floor 1998 \"1998\"\n",
        );
        assert!(d.leftover.is_empty(), "{:?}", d.leftover);
        assert_eq!(
            d.hints[0],
            ViewHint::Floor {
                value: "beluga-links".into(),
                label: "Beluga".into(),
                color: Some("#1b6fb0".into()),
                group: Some("marine".into()),
            }
        );
        assert_eq!(
            d.hints[1],
            ViewHint::Floor {
                value: "help-links".into(),
                label: "Cash & equipment".into(),
                color: None,
                group: Some("help".into()),
            }
        );
        let bad = net(
            "; @view3d-floor x\n; @view3d-floor x \"X\" #12\n; @view3d-floor x \"X\" red grp\n",
        );
        assert_eq!(bad.leftover.len(), 3);
    }

    #[test]
    fn the_lines_round_trip_and_the_kinds_follow_the_reference_line() {
        let code = "; @view3d-floor help-links \"Cash\" #6b7280 help\n; @view3d-network of=households floors=breed weight=pounds order=group top=60\n; @view3d-reference \"Usual\" reference/usual-year year\nto setup end\n";
        let d = parse(code);
        assert!(d.leftover.is_empty());
        let out = write(code, &d);
        assert_eq!(parse(&out).hints.len(), d.hints.len());
        assert_eq!(
            parse(&write(&out, &parse(&out))),
            parse(&out),
            "writing twice changes nothing"
        );
        assert_eq!(strip(&out), strip(code));
        let (r, n, f) = (
            out.find("-reference").unwrap(),
            out.find("-network").unwrap(),
            out.find("-floor").unwrap(),
        );
        assert!(r < n && n < f, "{out}");
        assert!(out.contains("; @view3d-floor help-links \"Cash\" #6b7280 help"));
    }

    #[test]
    fn a_second_floor_for_the_same_value_replaces_the_first() {
        let mut d = HintDoc::default();
        let floor = |label: &str| ViewHint::Floor {
            value: "1998".into(),
            label: label.into(),
            color: Some("#1b6fb0".into()),
            group: None,
        };
        add(&mut d, floor("first")).unwrap();
        add(&mut d, floor("second")).unwrap();
        assert_eq!(d.hints, vec![floor("second")]);
        let other = ViewHint::Floor {
            value: "1999".into(),
            label: "x".into(),
            color: None,
            group: None,
        };
        add(&mut d, other).unwrap();
        assert_eq!(d.hints.len(), 2);
        let mut net = HintDoc::default();
        let n = |t| ViewHint::Network {
            of: None,
            floors: None,
            height: None,
            weight: None,
            size: None,
            order: None,
            top: t,
        };
        add(&mut net, n(Some(10))).unwrap();
        add(&mut net, n(Some(20))).unwrap();
        assert_eq!(net.hints, vec![n(Some(20))]);
        assert!(add(&mut net, n(Some(0))).is_err());
    }

    #[test]
    fn crlf_files_keep_their_line_endings() {
        let code = "; @view3d-network floors=breed\r\n; @view3d-floor a \"A\"\r\nto go end\r\n";
        let out = write(code, &parse(code));
        assert_eq!(out, code);
    }
}

#[cfg(test)]
mod shared_fixture {
    use super::*;

    /// The same lines and answers the TypeScript reader is tested with (app/tests/hintdoc.test.ts).
    const FIXTURE: &str = include_str!("../../../app/tests/fixtures/view3d-network-lines.json");

    #[test]
    fn every_fixture_line_reads_as_the_fixture_says() {
        let f: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        let cases = f["cases"].as_array().unwrap();
        assert!(cases.len() > 10);
        for c in cases {
            let line = c["line"].as_str().unwrap();
            let d = parse(line);
            if c["expect"].is_null() {
                assert!(d.hints.is_empty(), "{line}");
                assert_eq!(d.leftover.len(), 1, "{line}");
            } else {
                assert!(d.leftover.is_empty(), "{line}: {:?}", d.leftover);
                assert_eq!(d.hints.len(), 1, "{line}");
                assert_eq!(
                    serde_json::to_value(&d.hints[0]).unwrap(),
                    c["expect"],
                    "{line}"
                );
            }
        }
    }
}

#[cfg(test)]
mod points_lines {
    use super::*;

    #[test]
    fn a_points_line_is_read_with_its_keys_and_written_back() {
        let d = parse(
            "; @view3d-points x=view3d-x y=view3d-y group=view3d-group label=view3d-label keep=40\n",
        );
        assert!(d.leftover.is_empty(), "{:?}", d.leftover);
        assert_eq!(
            d.hints,
            vec![ViewHint::Points {
                x: "view3d-x".into(),
                y: "view3d-y".into(),
                z: None,
                group: Some("view3d-group".into()),
                label: Some("view3d-label".into()),
                keep: Some(40),
                open: None,
            }]
        );
        let code = "; @logos:view3d-points x=a y=b z=c open=space keep=0\nto go end\n";
        let d = parse(code);
        assert!(d.leftover.is_empty());
        assert_eq!(strip(&write(code, &d)), strip(code));
        assert_eq!(parse(&write(code, &d)), d);
    }

    #[test]
    fn a_points_line_that_is_not_understood_is_kept_not_used() {
        for bad in [
            "; @view3d-points x=a",
            "; @view3d-points turns x=a y=b",
            "; @view3d-points x=a y=b open=space",
            "; @view3d-points x=a y=b open=sideways",
            "; @view3d-points x=die y=b",
            "; @view3d-points x=a y=b keep=-1",
            "; @view3d-points x=a y=b keep=many",
            "; @view3d-points x=a y=b color=c",
            "; @view3d-points x=a y=b x=c",
        ] {
            let d = parse(bad);
            assert!(d.hints.is_empty(), "{bad}");
            assert_eq!(d.leftover, vec![bad.to_owned()], "{bad}");
        }
        let d = parse("; @view3d-points x=a y=b\n; @view3d-points x=c y=d\n");
        assert_eq!((d.hints.len(), d.leftover.len()), (1, 1));
    }

    #[test]
    fn markers_and_the_measure_are_read() {
        let d = parse(
            "; @view3d-marker \"topic\" topic-x topic-y\n; @view3d-marker \"pin\" a b c\n; @view3d-measure view3d-gap \"gap to the turn before (measured)\"\n; @view3d-measure other \"second\"\n",
        );
        assert_eq!(d.hints.len(), 3, "{:?}", d.leftover);
        assert_eq!(d.leftover.len(), 1);
        assert_eq!(
            d.hints[2],
            ViewHint::Measure {
                reporter: "view3d-gap".into(),
                label: "gap to the turn before (measured)".into()
            }
        );
        for bad in [
            "; @view3d-marker \"t\" a",
            "; @view3d-marker \"t\" die b",
            "; @view3d-measure gap",
            "; @view3d-measure die \"x\"",
        ] {
            let d = parse(bad);
            assert!(d.hints.is_empty() && d.leftover.len() == 1, "{bad}");
        }
    }

    #[test]
    fn the_new_kinds_follow_the_floor_lines_and_crlf_is_kept() {
        let code = "; @view3d-measure gap \"g\"\r\n; @view3d-points x=a y=b\r\n; @view3d-marker \"t\" p q\r\n; @view3d-floor a \"A\"\r\nto go end\r\n";
        let d = parse(code);
        assert!(d.leftover.is_empty());
        let out = write(code, &d);
        let at = |k: &str| out.find(k).unwrap();
        assert!(
            at("-floor") < at("-points")
                && at("-points") < at("-marker")
                && at("-marker") < at("-measure"),
            "{out}"
        );
        assert!(out.lines().all(|_| true) && out.matches("\r\n").count() >= 4);
        let again = parse(&out);
        assert_eq!(again.hints.len(), d.hints.len());
        assert!(d.hints.iter().all(|h| again.hints.contains(h)));
        assert_eq!(write(&out, &again), out, "writing twice changes nothing");
    }
}

#[cfg(test)]
mod points_fixture {
    use super::*;

    /// The same lines and answers the TypeScript reader is tested with (app/tests/hintdoc.test.ts).
    const FIXTURE: &str = include_str!("../../../app/tests/fixtures/view3d-points-lines.json");

    #[test]
    fn every_fixture_line_reads_as_the_fixture_says() {
        let f: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        let cases = f["cases"].as_array().unwrap();
        assert!(cases.len() > 15);
        for c in cases {
            let line = c["line"].as_str().unwrap();
            let d = parse(line);
            if c["expect"].is_null() {
                assert!(d.hints.is_empty(), "{line}");
                assert_eq!(d.leftover.len(), 1, "{line}");
            } else {
                assert!(d.leftover.is_empty(), "{line}: {:?}", d.leftover);
                assert_eq!(d.hints.len(), 1, "{line}");
                assert_eq!(
                    serde_json::to_value(&d.hints[0]).unwrap(),
                    c["expect"],
                    "{line}"
                );
            }
        }
    }
}
