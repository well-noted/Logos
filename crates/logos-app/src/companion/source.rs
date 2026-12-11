//! The app's side of the mobile companion: what a paired phone sees of the open models and what
//! it may do to them. [`CompanionSource`] implements [`Source`](super::Source) over
//! [`Core`](crate::state::Core), so the companion's server (the parent module) never touches the
//! app's state directly. A phone gets the same views the desktop shows, with the paths of files
//! on this computer left out.

use std::sync::{Arc, Mutex};

use serde_json::{Value as Json, json};

use crate::api;
use crate::assistant;
use crate::commands::app::language_names_of;
use crate::commands::flow::{decide_chart_edits, flow_watch_for};
use crate::companion;
use crate::editors;
use crate::state::{Core, file_name};

/// The reporters a diagram's blocks show while the flow is watched, as `reportersOf` in
/// `flowlive.ts` makes them: agent counts, globals, the mean of an agent or patch variable a
/// concept chart's state was built into, and the outputs that are reporters, each with the
/// block it is for. Made here for a phone, which can then start watching without sending code
/// to run.
fn flow_reporters_of(d: &logos_project::flow::Diagram) -> Vec<(String, String)> {
    use logos_project::flow::{BlockKind, BlockState};
    let built: std::collections::HashSet<&str> = d
        .blocks
        .iter()
        .filter(|b| b.id.starts_with("concept:"))
        .filter_map(|b| b.code.as_deref())
        .collect();
    let mut out = Vec::new();
    for b in &d.blocks {
        if b.state != BlockState::Bound {
            continue;
        }
        let owner = b.owner.as_deref();
        match b.kind {
            BlockKind::Agent if b.id != "agent:OBSERVER" => {
                out.push((format!("count {}", b.name), b.id.clone()))
            }
            BlockKind::Variable if owner == Some("agent:OBSERVER") => {
                out.push((b.name.clone(), b.id.clone()))
            }
            BlockKind::Variable if owner.is_some() && built.contains(b.id.as_str()) => {
                let owner = owner.unwrap_or_default();
                let of = d
                    .blocks
                    .iter()
                    .find(|o| o.id == owner)
                    .map(|o| o.name.clone())
                    .unwrap_or_else(|| owner.trim_start_matches("agent:").to_lowercase());
                let reporter = if b.name.ends_with('?') {
                    format!("count {of} with [ {} ]", b.name)
                } else {
                    format!(
                        "ifelse-value any? {of} [ mean [ {} ] of {of} ] [ 0 ]",
                        b.name
                    )
                };
                out.push((reporter, b.id.clone()));
            }
            BlockKind::Metric => {
                let rest = b.id.strip_prefix("metric:");
                if let Some(r) = rest.and_then(|r| {
                    r.strip_prefix("monitor:")
                        .or_else(|| r.strip_prefix("experiment:"))
                }) {
                    out.push((r.to_owned(), b.id.clone()));
                }
            }
            _ => {}
        }
    }
    out.truncate(80);
    out
}

/// What the companion page reads and does, from the app. It holds the core weakly, since the
/// core holds the companion.
pub(crate) struct CompanionSource(pub(crate) std::sync::Weak<Core>, pub(crate) PhoneTurns);

/// The chats with a turn a phone started, so a second message waits for the first.
pub(crate) type PhoneTurns = Arc<Mutex<std::collections::HashSet<String>>>;

/// A chat item as a phone shows it: attachments by name, tool results and changes cut short.
fn phone_item(item: &assistant::ChatItem) -> Json {
    let tools: Vec<Json> = item
        .tools
        .iter()
        .map(|t| {
            json!({
                "capability": t.capability, "summary": t.summary, "ok": t.ok,
                "resultText": clip(&t.result_text, 2000),
                "change": t.change.as_ref().map(|ch| json!({
                    "summary": ch.summary, "line": ch.line,
                    "removed": clip(&ch.removed, 2000), "inserted": clip(&ch.inserted, 2000),
                })),
            })
        })
        .collect();
    let attachments: Vec<Json> = item
        .attachments
        .iter()
        .map(|a| json!({ "name": a.name, "kind": a.kind, "detail": a.detail }))
        .collect();
    json!({ "role": item.role, "text": item.text, "tools": tools, "attachments": attachments })
}

/// At most `n` characters of `s`, marked when cut.
pub(crate) fn clip(s: &str, n: usize) -> String {
    match s.char_indices().nth(n) {
        Some((i, _)) => format!(
            "{}\n… ({} more characters)",
            &s[..i],
            s[i..].chars().count()
        ),
        None => s.to_owned(),
    }
}

impl companion::Source for CompanionSource {
    fn state(&self) -> Json {
        let Some(core) = self.0.upgrade() else {
            return json!({ "experiments": [], "approvals": [] });
        };
        let experiments: Vec<Json> = core
            .studies
            .all()
            .into_iter()
            .take(10)
            .map(|s| {
                let running: Vec<Json> = s
                    .runs
                    .iter()
                    .filter(|r| r.status == "running")
                    .map(|r| {
                        let settings: Vec<String> = r
                            .settings
                            .iter()
                            .map(|(k, v)| format!("{k} = {v}"))
                            .collect();
                        json!({ "run": r.run, "steps": r.steps, "settings": settings.join(", ") })
                    })
                    .collect();
                json!({
                    "id": s.id, "name": s.name, "state": s.state, "total": s.total, "done": s.done,
                    "failed": s.failed, "elapsed": s.elapsed, "error": s.error, "running": running,
                    "model": s.out_dir.parent().and_then(|p| p.parent()).and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().into_owned()),
                })
            })
            .collect();
        let approvals: Vec<Json> = core
            .approvals
            .pending()
            .into_iter()
            .map(|c| {
                json!({
                    "id": c.id, "kind": c.kind, "actor": c.actor, "capability": c.capability,
                    "summary": c.summary,
                    "project": c.project.as_ref().and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().into_owned()),
                    "change": c.change.as_ref().map(|ch| json!({
                        "summary": ch.summary, "line": ch.line,
                        "removed": clip(&ch.removed, 2000), "inserted": clip(&ch.inserted, 2000),
                    })),
                })
            })
            .collect();
        json!({ "experiments": experiments, "approvals": approvals })
    }

    fn answer(&self, card: u64, approve: bool, device: &str) -> Result<(), String> {
        let core = self.0.upgrade().ok_or("Logos is closing.")?;
        let summary = core
            .approvals
            .pending()
            .into_iter()
            .find(|c| c.id == card)
            .map(|c| c.summary)
            .unwrap_or_default();
        let a = if approve {
            api::Answer::Approve
        } else {
            api::Answer::Reject
        };
        core.approvals
            .answer(card, a, false)
            .map_err(|e| e.message)?;
        (core.emit)(
            "companion-activity",
            json!({ "text": format!("{} on {device}: {summary}", if approve { "Approved" } else { "Rejected" }) }),
        );
        Ok(())
    }

    fn devices_changed(&self, devices: &[companion::Device]) {
        let Some(core) = self.0.upgrade() else { return };
        core.settings.lock().unwrap().companion_devices = devices.to_vec();
        core.save_settings();
        (core.emit)("companion", json!({}));
    }

    fn card(&self, card: u64) -> Option<(String, Vec<logos_capabilities::Category>)> {
        let core = self.0.upgrade()?;
        core.approvals
            .pending()
            .into_iter()
            .find(|c| c.id == card)
            .map(|c| (c.kind, c.categories))
    }

    fn models(&self) -> Json {
        let Some(sessions) = self.0.upgrade().and_then(|c| c.sessions().ok()) else {
            return json!([]);
        };
        let models: Vec<Json> = sessions
            .ids()
            .into_iter()
            .filter_map(|id| {
                let s = sessions.get(id).ok()?;
                let (running, _, ticks) = sessions.run_state(id).ok()?;
                Some(json!({
                    "id": id, "name": file_name(&s.path), "running": running, "ticks": ticks,
                    "dirty": s.is_dirty(),
                }))
            })
            .collect();
        json!(models)
    }

    fn shared(&self, id: u64) -> bool {
        let Some(core) = self.0.upgrade() else {
            return false;
        };
        let Some(path) = core
            .sessions()
            .ok()
            .and_then(|s| s.get(id).ok())
            .map(|s| s.path.clone())
        else {
            return false;
        };
        core.settings
            .lock()
            .unwrap()
            .companion_models
            .contains(&path)
    }

    fn model(&self, id: u64) -> Result<Json, String> {
        let core = self.0.upgrade().ok_or("Logos is closing.")?;
        let sessions = core.sessions().map_err(|e| e.message)?;
        let s = sessions.get(id).map_err(|e| e.message)?;
        let (running, button, ticks) = sessions.run_state(id).map_err(|e| e.message)?;
        // A model that doesn't compile has no values to read; the phone shows its widgets.
        let (ticks, monitors) = match sessions.monitors_now(id) {
            Ok((t, m)) => (t.or(ticks), m),
            Err(_) => (ticks, Vec::new()),
        };
        let plots = sessions.plots_now(id).unwrap_or_else(|_| json!([]));
        let speed = sessions.speed_now(id).map_err(|e| e.message)?;
        // The Interface's background as the desktop draws it: the model's own choice, else the
        // Settings default, else none (the phone's own colors).
        let background = logos_project::background::parse(&s.nlogox().code().unwrap_or_default())
            .or_else(|| core.settings.lock().unwrap().interface_background());
        Ok(json!({
            "id": id, "name": file_name(&s.path), "widgets": s.widgets(), "background": background,
            "info": s.nlogox().info().unwrap_or_default(), "running": running, "button": button,
            "ticks": ticks, "monitors": monitors, "plots": plots, "dirty": s.is_dirty(),
            "speed": speed,
        }))
    }

    fn act(&self, id: u64, action: &companion::Action, device: &str) -> Result<(), String> {
        let core = self.0.upgrade().ok_or("Logos is closing.")?;
        let sessions = core.sessions().map_err(|e| e.message)?;
        let s = sessions.get(id).map_err(|e| e.message)?;
        let label = |index: usize| {
            s.widgets()
                .get(index)
                .map(widget_label)
                .unwrap_or_else(|| format!("widget {index}"))
        };
        let model = file_name(&s.path);
        let text = match action {
            companion::Action::Press { index } => {
                sessions.press_button(id, *index).map_err(|e| e.message)?;
                format!("Pressed {} in {model} on {device}", label(*index))
            }
            companion::Action::Step => {
                sessions.step(id).map_err(|e| e.message)?;
                format!("Stepped {model} on {device}")
            }
            companion::Action::Stop => {
                sessions.stop(id).map_err(|e| e.message)?;
                format!("Stopped {model} on {device}")
            }
            companion::Action::Set { index, value } => {
                sessions
                    .set_value(id, *index, value)
                    .map_err(|e| e.message)?;
                // The Interface tab reads the widgets again, so its slider moves too.
                (core.emit)("model-widgets", json!({ "model": id }));
                format!("Set {} in {model} on {device}", label(*index))
            }
            companion::Action::Speed { value } => {
                let value = (*value).min(100);
                sessions.set_speed(id, value).map_err(|e| e.message)?;
                // The desktop's speed slider follows.
                (core.emit)("model-speed", json!({ "model": id, "speed": value }));
                format!("Changed the speed of {model} on {device}")
            }
        };
        (core.emit)("companion-activity", json!({ "text": text }));
        Ok(())
    }

    fn redraw(&self, id: u64) {
        if let Some(core) = self.0.upgrade()
            && let Ok(sessions) = core.sessions()
        {
            let _ = sessions.redraw(id);
        }
    }

    fn chats(&self, id: u64) -> Result<Json, String> {
        let core = self.0.upgrade().ok_or("Logos is closing.")?;
        let list = assistant::model_sessions(&core, id).map_err(|e| e.message)?;
        Ok(json!(list))
    }

    fn chat(&self, id: u64, session: Option<&str>) -> Result<Json, String> {
        let core = self.0.upgrade().ok_or("Logos is closing.")?;
        let c = assistant::state(&core, id, session.map(str::to_owned)).map_err(|e| e.message)?;
        let running = self.1.lock().unwrap().contains(&c.id);
        Ok(json!({
            "id": c.id, "title": c.title, "mode": c.mode, "runFreely": c.run_freely,
            "provider": c.provider, "model": c.model, "chart": c.chart,
            "items": c.items.iter().map(phone_item).collect::<Vec<_>>(), "running": running,
        }))
    }

    fn new_chat(&self, id: u64) -> Result<String, String> {
        let core = self.0.upgrade().ok_or("Logos is closing.")?;
        Ok(assistant::new_session(&core, id, false)
            .map_err(|e| e.message)?
            .id)
    }

    fn chat_mode(
        &self,
        id: u64,
        session: &str,
    ) -> Result<(logos_capabilities::Mode, bool), String> {
        let core = self.0.upgrade().ok_or("Logos is closing.")?;
        let c = assistant::state(&core, id, Some(session.to_owned())).map_err(|e| e.message)?;
        Ok((c.mode, c.run_freely))
    }

    fn chat_send(&self, id: u64, session: &str, text: &str, device: &str) -> Result<(), String> {
        let core = self.0.upgrade().ok_or("Logos is closing.")?;
        if !self.1.lock().unwrap().insert(session.to_owned()) {
            return Err(
                "The assistant is still answering in this chat. Wait for it, or stop it.".into(),
            );
        }
        let model = core
            .sessions()
            .and_then(|s| s.get(id))
            .map(|s| file_name(&s.path))
            .unwrap_or_default();
        (core.emit)(
            "companion-activity",
            json!({ "text": format!("Sent a message to the assistant in {model} from {device}") }),
        );
        let (turns, session, text) = (self.1.clone(), session.to_owned(), text.to_owned());
        // A turn takes as long as the assistant works; the phone follows it by its events.
        std::thread::spawn(move || {
            let result = assistant::send(
                &core,
                assistant::SendRequest {
                    id,
                    session: Some(session.clone()),
                    text,
                    ..Default::default()
                },
            );
            turns.lock().unwrap().remove(&session);
            let error = result.err().map(|e| e.message);
            (core.emit)(
                "companion-chat",
                json!({ "model": id, "session": session, "error": error }),
            );
        });
        Ok(())
    }

    fn chat_stop(&self, session: &str) -> bool {
        self.0
            .upgrade()
            .is_some_and(|core| core.assistant.stop(session))
    }

    fn code(&self, id: u64) -> Result<Json, String> {
        let core = self.0.upgrade().ok_or("Logos is closing.")?;
        let sessions = core.sessions().map_err(|e| e.message)?;
        let s = sessions.get(id).map_err(|e| e.message)?;
        let code = s.nlogox().code().unwrap_or_default();
        let outline = sessions
            .outline(id, &|extensions| core.language_table(extensions))
            .map_err(|e| e.message)?;
        let diagnostics = core
            .lsp
            .lock()
            .unwrap()
            .clone()
            .and_then(|p| p.diagnostics(&s.path, &code));
        Ok(json!({ "code": code, "outline": outline, "diagnostics": diagnostics }))
    }

    fn language(&self) -> Result<Json, String> {
        let core = self.0.upgrade().ok_or("Logos is closing.")?;
        let names = language_names_of(&core).map_err(|e| e.message)?;
        serde_json::to_value(names).map_err(|e| e.to_string())
    }

    fn flow(&self, id: u64, chart: Option<&str>) -> Result<Json, String> {
        let core = self.0.upgrade().ok_or("Logos is closing.")?;
        let sessions = core.sessions().map_err(|e| e.message)?;
        let view = editors::flow::read_with(&sessions, id, chart, Some(&core.proposals))
            .map_err(|e| e.message)?;
        let view_diagram = view.diagram.clone();
        let mut v = flow_for_phone(view)?;
        v["watching"] = json!(sessions.flow_watched(id).unwrap_or(false));
        // What each block shows while the flow is watched, as `flow-values` names it.
        let reporters: Vec<Json> = flow_reporters_of(&view_diagram)
            .into_iter()
            .map(|(reporter, block)| json!({ "reporter": reporter, "block": block }))
            .collect();
        v["reporters"] = json!(reporters);
        Ok(v)
    }

    fn flow_decide(
        &self,
        id: u64,
        chart: Option<&str>,
        approve: &[u64],
        dismiss: &[u64],
        device: &str,
    ) -> Result<Json, String> {
        let core = self.0.upgrade().ok_or("Logos is closing.")?;
        let v = decide_chart_edits(&core, id, chart, approve, dismiss).map_err(|e| e.message)?;
        let model = core
            .sessions()
            .and_then(|s| s.get(id))
            .map(|s| file_name(&s.path))
            .unwrap_or_default();
        let what = match (v.approved.len(), v.dismissed.len()) {
            (0, n) => format!("Dismissed {n} chart edits"),
            (n, 0) => format!("Approved {n} chart edits"),
            (a, d) => format!("Approved {a} and dismissed {d} chart edits"),
        };
        (core.emit)(
            "companion-activity",
            json!({ "text": format!("{what} in {model} from {device}") }),
        );
        Ok(json!({ "approved": v.approved, "dismissed": v.dismissed }))
    }

    fn flow_watch(
        &self,
        id: u64,
        chart: Option<&str>,
        on: bool,
        device: &str,
    ) -> Result<(), String> {
        let core = self.0.upgrade().ok_or("Logos is closing.")?;
        let sessions = core.sessions().map_err(|e| e.message)?;
        let watch = if on {
            let diagram = editors::flow::read_with(&sessions, id, chart, None)
                .map_err(|e| e.message)?
                .diagram;
            let reporters = flow_reporters_of(&diagram)
                .into_iter()
                .map(|(r, _)| r)
                .collect();
            Some(flow_watch_for(&core, &sessions, id, &diagram, reporters).map_err(|e| e.message)?)
        } else {
            None
        };
        sessions.watch_flow(id, watch).map_err(|e| e.message)?;
        // The desktop's Flowchart stops following a watch the phone ended, and says why.
        let reason = (!on).then(|| format!("{device} stopped it"));
        (core.emit)(
            "flow-watch",
            json!({ "model": id, "on": on, "reason": reason }),
        );
        Ok(())
    }

    fn flow_move(
        &self,
        id: u64,
        chart: Option<&str>,
        moves: &[companion::BlockMove],
        device: &str,
    ) -> Result<(), String> {
        let core = self.0.upgrade().ok_or("Logos is closing.")?;
        let sessions = core.sessions().map_err(|e| e.message)?;
        let view = editors::flow::read_with(&sessions, id, chart, None).map_err(|e| e.message)?;
        // Only blocks drawn on their own: a row moves with its block.
        let mut names = Vec::new();
        for m in moves {
            match view.diagram.blocks.iter().find(|b| b.id == m.id) {
                Some(b) if b.container.is_none() => names.push(b.name.clone()),
                Some(_) => return Err("Only a block, not a row of one, can be moved.".into()),
                None => return Err("That block isn't in the chart any more.".into()),
            }
        }
        let (model, c) = editors::flow::chart_of(&sessions, id, chart).map_err(|e| e.message)?;
        let path = c.path(&model);
        let before = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("The chart can't be read: {e}")),
        };
        let changes: Vec<editors::flow::BlockChange> = moves
            .iter()
            .map(|m| editors::flow::BlockChange {
                id: m.id.clone(),
                x: Some(m.x),
                y: Some(m.y),
                hidden: None,
                note: None,
            })
            .collect();
        editors::flow::change(&sessions, id, chart, &changes).map_err(|e| e.message)?;
        // As a chart edit made outside the Flowchart: a step in its Undo history, outlined for a
        // moment, and drawn again, on the desktop and the phones.
        (core.emit)(
            "flow-chart-edited",
            json!({
                "id": id, "chart": view.chart.name, "actor": format!("phone {device}"), "before": before,
                "summary": names.iter().map(|n| format!("moved {n}")).collect::<Vec<_>>(),
                "blocks": moves.iter().map(|m| &m.id).collect::<Vec<_>>(), "edges": [],
            }),
        );
        Ok(())
    }
}

/// A chart as a phone gets it: where it is kept on the computer isn't the phone's business, so
/// the chart's path goes, from the view, the charts, and why the chart couldn't be read.
fn flow_for_phone(view: editors::flow::FlowView) -> Result<Json, String> {
    let problem = view
        .problem
        .as_ref()
        .map(|p| p.replace(&view.file, &view.chart.file));
    let mut v = serde_json::to_value(view).map_err(|e| e.to_string())?;
    if let Some(o) = v.as_object_mut() {
        o.remove("file");
        if let Some(p) = problem {
            o.insert("problem".into(), json!(p));
        }
    }
    let unfiled = |c: &mut Json| {
        if let Some(o) = c.as_object_mut() {
            o.remove("file");
        }
    };
    unfiled(&mut v["chart"]);
    for c in v["charts"].as_array_mut().into_iter().flatten() {
        unfiled(c);
    }
    Ok(v)
}

/// A widget's name in the activity log: its label, its variable, or a button's code.
fn widget_label(w: &logos_nlogox::Widget) -> String {
    if let Some(d) = w
        .label
        .as_deref()
        .or(w.display.as_deref())
        .filter(|d| !d.trim().is_empty())
    {
        return d.trim().to_owned();
    }
    if let Some(v) = w.data.variable() {
        return v.to_string();
    }
    if let logos_nlogox::WidgetData::Button { source, .. } = &w.data {
        return source.lines().next().unwrap_or("").trim().to_owned();
    }
    format!("widget {}", w.index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editors;
    use crate::editors::widgets::{WidgetOp, apply_widget_op};
    use serde_json::json;

    #[test]
    fn a_phone_sees_a_models_charts_but_not_where_they_are_kept() {
        let chart = |name: &str, file: &str, main: bool| logos_project::flow::charts::Chart {
            name: name.into(),
            file: file.into(),
            first: !main,
            main,
        };
        let file = "C:/Users/someone/models/Dust Bowl.flow.json";
        let view = editors::flow::FlowView {
            diagram: serde_json::from_value(
                json!({ "blocks": [], "edges": [], "schedules": [], "missing": [] }),
            )
            .unwrap(),
            chart: chart("Concept", "Dust Bowl.flow.json", false),
            charts: vec![
                chart("Concept", "Dust Bowl.flow.json", false),
                chart("Farms", "Dust Bowl.Farms.flow.json", true),
            ],
            tick_unit: Some("year".into()),
            file: file.into(),
            file_exists: true,
            problem: Some(format!("{file} can't be read: unknown field `runs`")),
            unread_includes: Vec::new(),
            proposals: None,
            proposed: None,
        };
        let v = flow_for_phone(view).unwrap();
        let text = v.to_string();
        assert!(
            !text.contains("someone") && !text.contains("models"),
            "{text}"
        );
        assert_eq!(
            v["problem"],
            "Dust Bowl.flow.json can't be read: unknown field `runs`"
        );
        assert_eq!(
            v["chart"],
            json!({ "name": "Concept", "first": true, "main": false })
        );
        assert_eq!(
            v["charts"][1],
            json!({ "name": "Farms", "first": false, "main": true })
        );
        assert_eq!(v["tickUnit"], "year");
    }

    #[test]
    fn the_plot_editors_ops_write_pens_the_way_netlogo_does() {
        let mut model = logos_nlogox::Nlogox::parse(
            r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="false">
  <code></code>
  <widgets>
    <plot x="0" autoPlotX="true" yMax="10.0" autoPlotY="true" y="0" xMin="0.0" height="160" legend="false" xMax="10.0" yMin="0.0" width="230" display="p">
      <setup></setup>
      <update></update>
      <pen interval="1.0" mode="0" display="default" color="-16777216" legend="true">
        <setup></setup>
        <update></update>
      </pen>
    </plot>
  </widgets>
  <info></info>
</model>
"#,
        )
        .unwrap();
        let ops: Vec<WidgetOp> = serde_json::from_value(json!([
            { "op": "penAdd", "index": 0, "name": "rate", "color": -2674135 },
            { "op": "penAttr", "index": 0, "pen": 1, "name": "mode", "value": "1" },
            { "op": "part", "index": 0, "part": "pen.1/update", "text": "plot count turtles" },
            { "op": "part", "index": 0, "part": "setup", "text": "clear-plot" },
        ]))
        .unwrap();
        for op in ops {
            apply_widget_op(&mut model, op).unwrap();
        }
        let text = model.text();
        assert!(
            text.contains(
                r#"<pen interval="1.0" mode="1" display="rate" color="-2674135" legend="true">"#
            ),
            "{text}"
        );
        assert!(
            text.contains("<update>plot count turtles</update>"),
            "{text}"
        );
        assert!(text.contains("<setup>clear-plot</setup>"), "{text}");
        let bad: WidgetOp = serde_json::from_value(json!(
            { "op": "penAdd", "index": 0, "name": "RATE", "color": 0 }
        ))
        .unwrap();
        assert!(apply_widget_op(&mut model, bad).is_err());
        apply_widget_op(
            &mut model,
            serde_json::from_value(json!({ "op": "penDelete", "index": 0, "pen": 1 })).unwrap(),
        )
        .unwrap();
        assert_eq!(model.typed_widgets()[0].element, "plot");
        assert_eq!(model.text().matches("<pen ").count(), 1);
    }

    #[test]
    fn a_phones_flow_watch_shows_what_the_desktops_does() {
        let block = |id: &str, kind: &str, name: &str, owner: Option<&str>, code: Option<&str>| {
            json!({ "id": id, "kind": kind, "name": name, "owner": owner, "code": code,
                    "state": "bound", "x": 0.0, "y": 0.0, "width": 1.0, "height": 1.0,
                    "hidden": false })
        };
        let d: logos_project::flow::Diagram = serde_json::from_value(json!({
            "blocks": [
                block("agent:OBSERVER", "agent", "globals", None, None),
                block("agent:SHEEP", "agent", "sheep", None, None),
                block("var:OBSERVER:GRASS", "variable", "grass", Some("agent:OBSERVER"), None),
                block("var:SHEEP:ENERGY", "variable", "energy", Some("agent:SHEEP"), None),
                block("var:SHEEP:HUNGRY?", "variable", "hungry?", Some("agent:SHEEP"), None),
                block("var:SHEEP:AGE", "variable", "age", Some("agent:SHEEP"), None),
                block("concept:1", "state", "Energy", None, Some("var:SHEEP:ENERGY")),
                block("concept:2", "state", "Hungry", None, Some("var:SHEEP:HUNGRY?")),
                block("metric:monitor:count sheep with [ age > 3 ]", "metric", "old", None, None),
                block("metric:plot:Sheep", "metric", "Sheep", None, None),
                block("proc:GO", "process", "go", None, None),
            ],
            "edges": [], "schedules": [], "missing": [],
        }))
        .unwrap();
        let pairs = flow_reporters_of(&d);
        let pairs: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(r, b)| (r.as_str(), b.as_str()))
            .collect();
        assert_eq!(
            pairs,
            [
                ("count sheep", "agent:SHEEP"),
                ("grass", "var:OBSERVER:GRASS"),
                (
                    "ifelse-value any? sheep [ mean [ energy ] of sheep ] [ 0 ]",
                    "var:SHEEP:ENERGY"
                ),
                ("count sheep with [ hungry? ]", "var:SHEEP:HUNGRY?"),
                (
                    "count sheep with [ age > 3 ]",
                    "metric:monitor:count sheep with [ age > 3 ]"
                ),
            ]
        );
    }
}
