//! The LLM bridge editor's side in the app: adding the
//! bridge to a model as a reviewed edit, its settings, the address override, and
//! "Test one call" against the current model state.

use std::path::{Path, PathBuf};

use logos_llm::bridge::{self, BridgeSettings, ProviderSettings};
use serde::Serialize;
use serde_json::{Value as Json, json};

use crate::session::{AppError, AppResult, Sessions};

fn err(e: impl std::fmt::Display) -> AppError {
    AppError::new(e.to_string())
}

fn folder(model: &Path) -> PathBuf {
    model.parent().map(Path::to_path_buf).unwrap_or_default()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyState {
    pub name: String,
    pub set: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub present: bool,
    /// The code includes `logos-llm.nls` and the `py` extension.
    pub included: bool,
    pub settings: BridgeSettings,
    pub keys: Vec<KeyState>,
    /// The interface input box named for the address override, if the model has it, and its
    /// value.
    pub address_input: Option<AddressInput>,
    /// Where the code starts and calls the bridge.
    pub wiring: Wiring,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddressInput {
    pub name: String,
    pub present: bool,
    pub value: String,
}

fn code_of(sessions: &Sessions, id: u64) -> AppResult<String> {
    Ok(sessions.get(id)?.code())
}

pub fn state(sessions: &Sessions, id: u64, key_set: &dyn Fn(&str) -> bool) -> AppResult<State> {
    let s = sessions.get(id)?;
    let settings = BridgeSettings::load(&folder(&s.path)).map_err(err)?;
    let present = settings.is_some();
    let settings = settings.unwrap_or_default();
    let code = code_of(sessions, id)?;
    let keys = settings
        .key_names()
        .into_iter()
        .map(|name| KeyState {
            set: key_set(&name),
            name,
        })
        .collect();
    let address_input = (!settings.provider.address_input.is_empty()).then(|| {
        let name = settings.provider.address_input.clone();
        let value = s.widgets().into_iter().find_map(|w| match w.data {
            logos_nlogox::WidgetData::Input {
                variable, value, ..
            } if variable.eq_ignore_ascii_case(&name) => Some(value),
            _ => None,
        });
        AddressInput {
            name,
            present: value.is_some(),
            value: value.unwrap_or_default(),
        }
    });
    Ok(State {
        present,
        included: bridge::include_in_code(&code) == code,
        wiring: wiring(&code),
        settings,
        keys,
        address_input,
    })
}

/// The code before and after including the bridge, for the user to review.
pub fn preview_add(sessions: &Sessions, id: u64) -> AppResult<Json> {
    let code = code_of(sessions, id)?;
    let after = bridge::include_in_code(&code);
    let s = sessions.get(id)?;
    let dir = folder(&s.path);
    let files: Vec<Json> = [bridge::NLS_FILE, bridge::MODULE_FILE, bridge::SETTINGS_FILE]
        .iter()
        .map(|f| json!({ "name": f, "exists": dir.join(f).exists() }))
        .collect();
    Ok(json!({
        "change": logos_capabilities::Change::between(&s.path, "Include the LLM bridge".into(), &code, &after),
        "files": files,
        "project": dir.join(logos_project::PROJECT_FILE).is_file(),
    }))
}

/// Adds the bridge: the files next to the model, and the code edit as one undo step.
pub fn add(
    sessions: &Sessions,
    id: u64,
    provider: ProviderSettings,
    agent_type: &str,
) -> AppResult<Json> {
    let s = sessions.get(id)?;
    let files =
        bridge::add_files(&folder(&s.path), &bridge::starter(provider, agent_type)).map_err(err)?;
    sessions.edit_as(id, "user", &mut |m| {
        let code = m.code().map_err(|e| e.to_string())?;
        m.set_code(&bridge::include_in_code(&code))
            .map_err(|e| e.to_string())?;
        Ok("Included the LLM bridge".into())
    })?;
    serde_json::to_value(files).map_err(err)
}

pub fn save(sessions: &Sessions, id: u64, settings: &BridgeSettings) -> AppResult<()> {
    let s = sessions.get(id)?;
    let path = folder(&s.path).join(bridge::SETTINGS_FILE);
    let tmp = path.with_extension("logos-tmp");
    std::fs::write(&tmp, settings.to_toml())
        .and_then(|_| std::fs::rename(&tmp, &path))
        .map_err(err)
}

/// Writes an address into the settings file after the user confirmed it: Logos and
/// plain NetLogo then both use it while the input box is empty.
pub fn use_address(sessions: &Sessions, id: u64, address: &str) -> AppResult<()> {
    let s = sessions.get(id)?;
    let mut settings = BridgeSettings::load(&folder(&s.path))
        .map_err(err)?
        .ok_or_else(|| AppError::new("The model has no LLM bridge settings."))?;
    settings.provider.address = address.trim().to_owned();
    save(sessions, id, &settings)
}

/// Adds the interface input box whose value overrides the address.
pub fn add_address_input(sessions: &Sessions, id: u64, name: &str) -> AppResult<()> {
    let name = name.trim().to_owned();
    if name.is_empty() {
        return Err(AppError::new("Name the input box."));
    }
    sessions.edit_as(id, "user", &mut |m| {
        // Below the widgets already there, on the left.
        let y = m
            .typed_widgets()
            .iter()
            .map(|w| w.y + w.height)
            .max()
            .unwrap_or(10)
            + 10;
        let xml = logos_nlogox::widgets::new_widget_xml("input", 10, y, &name)
            .ok_or("can't make an input box")?;
        m.add_widget(&xml).map_err(|e| e.to_string())?;
        Ok(format!("Added the input box {name}"))
    })?;
    Ok(())
}

/// The bridge's procedures that start it, and those that call a model.
const STARTS: &[&str] = &["llm-setup", "llm-start"];
const CALLS: &[&str] = &[
    "llm-turn",
    "llm-ask",
    "llm-choose",
    "llm-number",
    "llm-fill",
    "llm-decide",
    "llm-probabilities",
];

/// Where the model's code uses the bridge, so the editor can offer to add what's missing.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wiring {
    /// The procedures that start the bridge (`llm-setup` or `llm-start`).
    pub started_in: Vec<String>,
    /// The procedures that call a language model or decision.
    pub called_in: Vec<String>,
    pub has_setup: bool,
    pub has_go: bool,
}

/// The words of a procedure's text, lower case; NetLogo names may hold `-`, `?` and the like.
fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| c.is_whitespace() || "[]()\";".contains(c))
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
}

/// Each procedure's name (lower case) and span.
fn procedures(code: &str) -> Vec<(String, std::ops::Range<usize>)> {
    logos_syntax::parse(code)
        .source_file()
        .procedures()
        .filter_map(|p| Some((p.name()?.text().to_ascii_lowercase(), p.span())))
        .collect()
}

fn code_lines(text: &str) -> impl Iterator<Item = String> + '_ {
    text.lines()
        .map(|l| l.split(';').next().unwrap_or("").to_owned())
}

pub fn wiring(code: &str) -> Wiring {
    let mut w = Wiring {
        started_in: Vec::new(),
        called_in: Vec::new(),
        has_setup: false,
        has_go: false,
    };
    for (name, span) in procedures(code) {
        w.has_setup |= name == "setup";
        w.has_go |= name == "go";
        let body: String = code_lines(&code[span]).collect::<Vec<_>>().join("\n");
        let ws: Vec<String> = words(&body).skip(2).collect();
        if ws.iter().any(|x| STARTS.contains(&x.as_str())) {
            w.started_in.push(name.clone());
        }
        if ws.iter().any(|x| CALLS.contains(&x.as_str())) {
            w.called_in.push(name);
        }
    }
    w
}

/// The line that runs an agent type's turn; `let` keeps it compiling whatever variables the
/// agents have, and the comment says what to do with the value.
pub fn turn_line(agent_type: &str, response: &str) -> String {
    let (var, note) = if response == "json" {
        (
            "fields",
            "the reply's fields are set as the agents' variables",
        )
    } else {
        (
            "answer",
            "use answer here, or set one of the agents' variables to it",
        )
    };
    if agent_type == "observer" {
        format!("let {var} llm-turn  ; {note}")
    } else {
        format!("ask {agent_type} [ let {var} llm-turn ]  ; {note}")
    }
}

/// Where [`insert_line`] puts a line in a procedure.
#[derive(Clone, Copy)]
pub enum Spot {
    /// After `clear-all`, else at the start.
    AfterClear,
    /// Before the first line that starts with one of these words, else at the end.
    Before(&'static [&'static str]),
}

/// `code` with `line` added to procedure `proc` at `spot`; `None` when the procedure is missing
/// or written on one line.
pub fn insert_line(code: &str, proc: &str, line: &str, spot: Spot) -> Option<String> {
    let (_, span) = procedures(code).into_iter().find(|(n, _)| n == proc)?;
    let text = &code[span.clone()];
    // Offsets of each line's start within the procedure.
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    if starts.last() == Some(&text.len()) {
        starts.pop();
    }
    let line_of = |i: usize| {
        let end = text[starts[i]..]
            .find('\n')
            .map_or(text.len(), |e| starts[i] + e);
        &text[starts[i]..end]
    };
    if starts.len() < 2 {
        return None; // the whole procedure on one line
    }
    let indent = (1..starts.len())
        .map(line_of)
        .find(|l| !l.trim().is_empty() && !l.trim().eq_ignore_ascii_case("end"))
        .map(|l| l[..l.len() - l.trim_start().len()].to_owned())
        .unwrap_or_else(|| "  ".into());
    let first_word = |l: &str| {
        words(l.split(';').next().unwrap_or(""))
            .next()
            .unwrap_or_default()
    };
    let at = match spot {
        Spot::AfterClear => match (1..starts.len())
            .find(|&i| matches!(first_word(line_of(i)).as_str(), "clear-all" | "ca"))
        {
            Some(i) => starts.get(i + 1).copied().unwrap_or(text.len()),
            None => starts[1],
        },
        Spot::Before(words) => {
            let last = starts.len() - 1;
            match (1..starts.len()).find(|&i| words.contains(&first_word(line_of(i)).as_str())) {
                Some(i) => starts[i],
                None => starts[last],
            }
        }
    };
    let mut out = String::with_capacity(code.len() + line.len() + 8);
    out.push_str(&code[..span.start + at]);
    out.push_str(&indent);
    out.push_str(line);
    out.push('\n');
    out.push_str(&code[span.start + at..]);
    Some(out)
}

/// Adds the bridge's start to `setup`, or an agent type's turn to `go`, as one undo step.
pub fn wire(sessions: &Sessions, id: u64, place: &str, agent_type: &str) -> AppResult<()> {
    let settings = BridgeSettings::load(&folder(&sessions.get(id)?.path))
        .map_err(err)?
        .unwrap_or_default();
    let (proc, line, spot, summary) = match place {
        "setup" => (
            "setup",
            "llm-setup".to_owned(),
            Spot::AfterClear,
            "Started the LLM bridge in setup".to_owned(),
        ),
        "go" => {
            let a = settings.agents.get(agent_type).ok_or_else(|| {
                AppError::new(format!("{agent_type} doesn't use the bridge yet."))
            })?;
            (
                "go",
                turn_line(agent_type, &a.response),
                Spot::Before(&["tick"]),
                format!("Added {agent_type}'s LLM turn to go"),
            )
        }
        _ => return Err(AppError::new("unknown place")),
    };
    let deliver = place == "go" && settings.messages.contains_key(agent_type);
    sessions.edit_as(id, "user", &mut |m| {
        let code = m.code().map_err(|e| e.to_string())?;
        let mut new = insert_line(&code, proc, &line, spot).ok_or_else(|| {
            format!("The model has no {proc} procedure written over several lines; copy the line into the procedure that should run it.")
        })?;
        if deliver && !words(&new).any(|w| w == "llm-deliver") {
            new = insert_line(&new, proc, "llm-deliver", Spot::Before(&["tick"])).unwrap_or(new);
        }
        m.set_code(&new).map_err(|e| e.to_string())?;
        Ok(summary.clone())
    })?;
    Ok(())
}

/// Starts the bridge in the running model now (`llm-setup`): Python, the module and the
/// settings. The model's code must be applied with the bridge included.
pub fn start(sessions: &Sessions, id: u64) -> AppResult<String> {
    let code = code_of(sessions, id)?;
    if bridge::include_in_code(&code) != code {
        return Err(AppError::new("Add the LLM bridge to the code first."));
    }
    let (output, _) = sessions
        .command_capture(id, "llm-setup")
        .map_err(|e| AppError::new(format!("The bridge didn't start: {}", e.message)))?;
    Ok(output)
}

/// The agent set `kind` names, as NetLogo code: a breed, `turtles`, `patches` or `links`.
fn agents_of(kind: &str) -> String {
    kind.trim().to_owned()
}

/// One turn of `agent_type` against the current model state, nothing set: the reply and the
/// value. The model must be applied with the bridge included; the call goes
/// through the app's proxy, which adds the key and records it.
pub fn test_call(sessions: &Sessions, id: u64, agent_type: &str) -> AppResult<Json> {
    let code = code_of(sessions, id)?;
    if bridge::include_in_code(&code) != code {
        return Err(AppError::new("Add the LLM bridge to the code first."));
    }
    let set = if agent_type == "observer" {
        "set llm-value llm-test".to_owned()
    } else {
        let agents = agents_of(agent_type);
        format!(
            "ifelse any? {agents} [ set llm-value [llm-test] of one-of {agents} ] [ set llm-value (list \"\" \"no {agents} to test with; run setup first\") ]"
        )
    };
    let source = format!("carefully [ llm-reload ] [ llm-setup ]\n{set}");
    let (output, _) = sessions
        .command_capture(id, &source)
        .map_err(|e| AppError::new(format!("The test call failed: {}", e.message)))?;
    let v = sessions.observe(id, &["first llm-value".into(), "last llm-value".into()])?;
    Ok(
        json!({ "reply": v["values"][0]["text"], "value": v["values"][1]["text"], "output": output }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "breed [ households household ]\n\nto setup\n  clear-all\n  create-households 5\n  reset-ticks\nend\n\nto go\n  ask households [ fd 1 ]\n  tick\nend\n";

    #[test]
    fn setup_gets_the_start_after_clear_all() {
        let out = insert_line(CODE, "setup", "llm-setup", Spot::AfterClear).unwrap();
        assert!(out.contains("to setup\n  clear-all\n  llm-setup\n  create-households 5"));
        let w = wiring(&out);
        assert_eq!(w.started_in, ["setup"]);
        assert!(w.called_in.is_empty());
    }

    #[test]
    fn go_gets_the_turn_before_tick() {
        let line = turn_line("households", "choice");
        let out = insert_line(CODE, "go", &line, Spot::Before(&["tick"])).unwrap();
        assert!(out.contains(
            "  ask households [ fd 1 ]\n  ask households [ let answer llm-turn ]  ; use answer"
        ));
        assert!(out.contains(
            "llm-turn ]  ; use answer here, or set one of the agents' variables to it\n  tick\nend"
        ));
        assert_eq!(wiring(&out).called_in, ["go"]);
    }

    #[test]
    fn without_clear_all_or_tick() {
        let code = "to setup\n  crt 3\nend\nto go\n  fd 1\nend";
        let out = insert_line(code, "setup", "llm-setup", Spot::AfterClear).unwrap();
        assert!(out.starts_with("to setup\n  llm-setup\n  crt 3\nend"));
        let out = insert_line(&out, "go", "llm-deliver", Spot::Before(&["tick"])).unwrap();
        assert!(out.ends_with("to go\n  fd 1\n  llm-deliver\nend"));
        assert!(
            insert_line("to setup crt 3 end", "setup", "llm-setup", Spot::AfterClear).is_none()
        );
        assert!(insert_line(code, "missing", "x", Spot::AfterClear).is_none());
    }

    #[test]
    fn comments_are_not_calls() {
        let code = "to setup\n  ; llm-setup later\n  crt 3\nend";
        assert!(wiring(code).started_in.is_empty());
        assert!(wiring(code).has_setup);
    }
}
