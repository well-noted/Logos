//! A behavior paradigm on the flowchart as one row of the agent type that behaves by it. Logos
//! generates a paradigm into `behavior.nls` from `behavior.toml`: its procedures and reporters,
//! the agents' variables it keeps, the sliders that set it, and the reporters BehaviorSpace and
//! the Interface measure it with. Drawn as blocks those are a quarter of a model's chart
//! (Dust-Bowl-wind: 59 of 238), all standing for one idea, so the chart folds them into a
//! `behavior` row of the agent type's box; the lines to and from them go to the row, and the
//! row's details list what it holds, so nothing is lost. The library's names are the ones its
//! file defines, sets and lists as its parameters (they say what they are, not `logos-`); a
//! model that includes the older `logos-behavior.nls` has names that all start `logos-`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{Block, BlockKind, BlockState, Diagram, Edge};

/// What a `behavior` row holds, for its details.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Behavior {
    /// The paradigm `behavior.toml` sets for the agent type ("random-utility").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paradigm: Option<String>,
    /// The paradigms its agents can be given, when the settings allow more than one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paradigms: Vec<String>,
    /// The options the agents choose between ("expand", "hold", "retire").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// The names folded into the row, by kind.
    pub settings: Vec<String>,
    pub variables: Vec<String>,
    pub procedures: Vec<String>,
    pub outputs: Vec<String>,
}

/// The file beside the model that says which paradigm each agent type behaves by.
pub const SETTINGS_FILE: &str = "behavior.toml";
/// [`SETTINGS_FILE`] for a model that includes the older `logos-behavior.nls`.
pub const LEGACY_SETTINGS_FILE: &str = "logos-behavior.toml";

/// The generated file a model includes: the current name, and the older one.
pub const LIBRARY_FILES: [&str; 2] = ["behavior.nls", "logos-behavior.nls"];

/// The settings file of a model with these `__includes`.
pub fn settings_file(includes: &[String]) -> &'static str {
    let has = |f: &str| includes.iter().any(|i| i.eq_ignore_ascii_case(f));
    if has(LIBRARY_FILES[1]) && !has(LIBRARY_FILES[0]) {
        LEGACY_SETTINGS_FILE
    } else {
        SETTINGS_FILE
    }
}

/// The prefix the older generated behavior code gave every name, by which a model whose
/// library file can't be read is folded.
const PREFIX: &str = "logos-";

/// The names the library's file adds: the procedures it defines, the variables it sets (but
/// not its locals), its globals and the parameters its head lists (`;   name (default ...)`),
/// in upper case.
pub fn library_names(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut locals = BTreeSet::new();
    let words = |l: &str| -> Vec<String> {
        l.split(|c: char| c.is_whitespace() || "[]()".contains(c))
            .filter(|w| !w.is_empty())
            .map(str::to_ascii_uppercase)
            .collect()
    };
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(";   ") {
            if let Some((name, _)) = rest.split_once(" (") {
                out.insert(name.trim().to_ascii_uppercase());
            }
            continue;
        }
        let code = line.split(';').next().unwrap_or("");
        let w = words(code);
        match w.first().map(String::as_str) {
            Some("TO" | "TO-REPORT") => out.extend(w.get(1).cloned()),
            Some("GLOBALS") => out.extend(w[1..].iter().cloned()),
            _ => {}
        }
        for (i, x) in w.iter().enumerate() {
            if let Some(v) = w.get(i + 1) {
                match x.as_str() {
                    "SET" => {
                        out.insert(v.clone());
                    }
                    "LET" => {
                        locals.insert(v.clone());
                    }
                    _ => {}
                }
            }
        }
    }
    &out - &locals
}

/// The id of an agent type's behavior row.
pub fn row_id(agent: &str) -> String {
    format!("behavior:{}", agent.trim_start_matches("agent:"))
}

fn generated(b: &Block, names: &BTreeSet<String>) -> bool {
    let name = b.name.to_ascii_lowercase();
    let ours = |n: &str| {
        if names.is_empty() {
            n.starts_with(PREFIX)
        } else {
            names.contains(&n.to_ascii_uppercase())
        }
    };
    match b.kind {
        BlockKind::Agent | BlockKind::Note | BlockKind::Data => false,
        // A monitor, plot or metric that reports the paradigm's measures.
        BlockKind::Metric => {
            if names.is_empty() {
                name.contains(PREFIX)
            } else {
                name.split(|c: char| c.is_whitespace() || "[]()\"".contains(c))
                    .any(|w| !w.is_empty() && ours(w))
            }
        }
        _ => ours(&name) && !super::concept::is_concept(&b.id),
    }
}

/// Folds the generated behavior blocks into a `behavior` row of the agent type they belong to,
/// and moves their lines and steps to it. `library` is the generated file the model includes
/// (its name and text) when it could be read.
pub fn fold(d: &mut Diagram, library: Option<(&str, &str)>) {
    let names = library.map(|(_, t)| library_names(t)).unwrap_or_default();
    let file = library.map_or(LIBRARY_FILES[1], |(n, _)| n).to_owned();
    let generated = |b: &Block| generated(b, &names);
    let agents: Vec<(String, String)> = d
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Agent && !super::concept::is_concept(&b.id))
        .map(|b| (b.id.clone(), b.name.to_ascii_lowercase()))
        .collect();
    // The agent types that keep the paradigm's variables are the ones that behave by it.
    let behaving: BTreeSet<String> = d
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Variable && generated(b))
        .filter_map(|b| b.owner.clone())
        .filter(|o| o != "agent:OBSERVER" && o != "agent:PATCHES")
        .collect();
    if behaving.is_empty() {
        return;
    }
    let only = (behaving.len() == 1)
        .then(|| behaving.iter().next().cloned())
        .flatten();
    let agent_of = |b: &Block| -> String {
        let name = b.name.to_ascii_lowercase();
        // A name made for one agent type says so: `decide-homesteads`.
        let named = agents.iter().find(|(id, plural)| {
            behaving.contains(id)
                && name.match_indices(&format!("-{plural}")).any(|(i, m)| {
                    matches!(
                        name[i + m.len()..].chars().next(),
                        None | Some('-' | ' ' | ']')
                    )
                })
        });
        if let Some((id, _)) = named {
            return id.clone();
        }
        if let Some(o) = b.owner.as_ref().filter(|o| behaving.contains(*o)) {
            return o.clone();
        }
        only.clone().unwrap_or_else(|| "agent:OBSERVER".into())
    };

    let mut into: BTreeMap<String, String> = BTreeMap::new();
    let mut held: BTreeMap<String, Behavior> = BTreeMap::new();
    for b in d.blocks.iter().filter(|b| generated(b)) {
        let agent = agent_of(b);
        let h = held.entry(agent.clone()).or_default();
        let list = match b.kind {
            BlockKind::Parameter => &mut h.settings,
            BlockKind::Variable => &mut h.variables,
            BlockKind::Metric => &mut h.outputs,
            _ => &mut h.procedures,
        };
        list.push(b.name.clone());
        into.insert(b.id.clone(), row_id(&agent));
    }
    d.blocks.retain(|b| !into.contains_key(&b.id));
    for (agent, behavior) in held {
        let id = row_id(&agent);
        let row = super::Block {
            id: id.clone(),
            kind: BlockKind::Variable,
            name: "behavior".into(),
            owner: Some(agent.clone()),
            detail: Some(format!(
                "how they decide ({file}): {} settings, {} variables, {} procedures, {} outputs",
                behavior.settings.len(),
                behavior.variables.len(),
                behavior.procedures.len(),
                behavior.outputs.len()
            )),
            group: None,
            location: None,
            entry: None,
            state: BlockState::Bound,
            x: 0.0,
            y: 0.0,
            width: super::BLOCK_WIDTH,
            height: super::BLOCK_HEIGHT,
            hidden: false,
            note: None,
            role: None,
            description: None,
            code: None,
            slider: false,
            conventions: Vec::new(),
            container: None,
            warning: None,
            behavior: Some(behavior),
            style: None,
            parts: Vec::new(),
        };
        d.blocks.push(row);
    }

    // Lines: to and from the row; those inside the paradigm go, and the rest merge.
    let moved = |id: &str| into.get(id).cloned().unwrap_or_else(|| id.to_owned());
    let mut edges: Vec<Edge> = Vec::new();
    for mut e in std::mem::take(&mut d.edges) {
        e.from = moved(&e.from);
        e.to = moved(&e.to);
        if let Some(c) = &e.context {
            e.context = Some(moved(c));
        }
        if e.from == e.to {
            continue;
        }
        match edges.iter_mut().find(|x| {
            x.from == e.from && x.to == e.to && x.kind == e.kind && x.context == e.context
        }) {
            Some(x) => {
                x.count += e.count;
                x.conditional &= e.conditional;
            }
            None => edges.push(e),
        }
    }
    d.edges = edges;
    // Steps that run the paradigm run the row; the paradigm's own procedures' steps go.
    d.schedules.retain(|s| !into.contains_key(&s.entry));
    for s in &mut d.schedules {
        for st in &mut s.steps {
            st.block = moved(&st.block);
            if let Some(c) = &st.context {
                st.context = Some(moved(c));
            }
        }
    }
    for b in &mut d.blocks {
        if let Some(c) = &b.code {
            b.code = Some(moved(c));
        }
    }
}

/// Names each row's paradigm and options from `behavior.toml`'s text.
pub fn name(d: &mut Diagram, settings: &str) {
    let Ok(doc) = settings.parse::<toml_edit::DocumentMut>() else {
        return;
    };
    let Some(breeds) = doc.get("breeds").and_then(|b| b.as_table_like()) else {
        return;
    };
    for (breed, t) in breeds.iter() {
        let id = row_id(&format!("agent:{}", breed.to_ascii_uppercase()));
        let Some(row) = d.blocks.iter_mut().find(|b| b.id == id) else {
            continue;
        };
        let Some(b) = row.behavior.as_mut() else {
            continue;
        };
        let text = |v: &toml_edit::Item| v.as_str().map(str::to_owned);
        b.paradigm = t.get("paradigm").and_then(text);
        b.paradigms = t
            .get("enabled_paradigms")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        b.options = t
            .get("options")
            .and_then(|v| v.as_array_of_tables())
            .map(|a| {
                a.iter()
                    .filter_map(|o| o.get("name").and_then(text))
                    .collect()
            })
            .unwrap_or_default();
        if let Some(p) = &b.paradigm {
            row.name = format!("behavior: {p}");
        }
        if !b.options.is_empty() {
            let options = match b.options.as_slice() {
                [one] => one.clone(),
                [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
                [] => String::new(),
            };
            let file = row
                .detail
                .as_deref()
                .and_then(|d| d.split_once('(')?.1.split_once(')').map(|x| x.0.to_owned()))
                .filter(|f| LIBRARY_FILES.contains(&f.as_str()))
                .unwrap_or_else(|| LIBRARY_FILES[0].to_owned());
            row.detail = Some(format!("chooses {options} ({file})"));
        }
    }
}
