//! The `view2.5d` extension's primitives, from its documentation, research
//! into its source (facts only, no code taken) and NetLogo 7.0.4's answers
//! (`crates/logos-native-bridge/tests/view25d.rs`). The extension opens windows of NetLogo's
//! own that show a reporter's value for each patch as a height, or turtles on stems; the
//! engine keeps those windows by their titles, with their reporters, but draws none, as
//! NetLogo run headless keeps them: its observers report 0 and its z scales 1, and
//! setting them changes nothing. A patch view's reporter is tried on patch 0 0 when the window
//! opens, as in NetLogo's window (NetLogo run headless fails there).

use crate::code::Node;
use crate::eval::{Env, Exec, Flow, Machine, Result};
use crate::value::{AgentSet, Closure, Value};

use std::sync::Arc;

use super::Prim;
use super::exchange::failed;
use super::lists::agent_value;

/// A `view2.5d:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View25dOp {
    PatchView,
    DecoratePatchView,
    UndecoratePatchView,
    TurtleView,
    UpdatePatchView,
    UpdateAllPatchViews,
    UpdateTurtleView,
    RemovePatchView,
    RemoveTurtleView,
    RemoveAllPatchViews,
    RemoveAllTurtleViews,
    CountWindows,
    SetZScale,
    GetZScale,
    SetTurtleStemThickness,
    SetTurtleStemColor,
    GetObserverAngles,
    SetObserverAngles,
    GetObserverDistance,
    SetObserverDistance,
    GetObserverXyFocus,
    SetObserverXyFocus,
    ShowLinksXyPlane,
    ShowLinksXyz,
}

const NAMES: &[(&str, View25dOp)] = &[
    ("view2.5d:patch-view", View25dOp::PatchView),
    ("view2.5d:decorate-patch-view", View25dOp::DecoratePatchView),
    (
        "view2.5d:undecorate-patch-view",
        View25dOp::UndecoratePatchView,
    ),
    ("view2.5d:turtle-view", View25dOp::TurtleView),
    ("view2.5d:update-patch-view", View25dOp::UpdatePatchView),
    (
        "view2.5d:update-all-patch-views",
        View25dOp::UpdateAllPatchViews,
    ),
    ("view2.5d:update-turtle-view", View25dOp::UpdateTurtleView),
    ("view2.5d:remove-patch-view", View25dOp::RemovePatchView),
    ("view2.5d:remove-turtle-view", View25dOp::RemoveTurtleView),
    (
        "view2.5d:remove-all-patch-views",
        View25dOp::RemoveAllPatchViews,
    ),
    (
        "view2.5d:remove-all-turtle-views",
        View25dOp::RemoveAllTurtleViews,
    ),
    ("view2.5d:count-windows", View25dOp::CountWindows),
    ("view2.5d:set-z-scale", View25dOp::SetZScale),
    ("view2.5d:get-z-scale", View25dOp::GetZScale),
    (
        "view2.5d:set-turtle-stem-thickness",
        View25dOp::SetTurtleStemThickness,
    ),
    (
        "view2.5d:set-turtle-stem-color",
        View25dOp::SetTurtleStemColor,
    ),
    ("view2.5d:get-observer-angles", View25dOp::GetObserverAngles),
    ("view2.5d:set-observer-angles", View25dOp::SetObserverAngles),
    (
        "view2.5d:get-observer-distance",
        View25dOp::GetObserverDistance,
    ),
    (
        "view2.5d:set-observer-distance",
        View25dOp::SetObserverDistance,
    ),
    (
        "view2.5d:get-observer-xy-focus",
        View25dOp::GetObserverXyFocus,
    ),
    (
        "view2.5d:set-observer-xy-focus",
        View25dOp::SetObserverXyFocus,
    ),
    ("view2.5d:show-links-xy-plane", View25dOp::ShowLinksXyPlane),
    ("view2.5d:show-links-xyz", View25dOp::ShowLinksXyz),
];

impl View25dOp {
    /// The `view2.5d:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<View25dOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| *n)
            .expect("every op has a name")
    }
}

/// A window of patches: the reporter of each patch's height, and whether it shows turtles
/// too.
struct PatchWindow {
    _reporter: Arc<Closure>,
    _turtles: bool,
}

/// A window of turtles: which turtles, the reporter of each one's height, the reporter of its
/// stem's color, and its stem's thickness.
struct TurtleWindow {
    _agents: AgentSet,
    _reporter: Arc<Closure>,
    _stem_color: Option<Arc<Closure>>,
    _stem_thickness: f64,
}

/// The extension's windows in a model, by title, in the order they opened.
#[derive(Default)]
pub(crate) struct Views {
    patches: Vec<(String, PatchWindow)>,
    turtles: Vec<(String, TurtleWindow)>,
}

impl std::fmt::Debug for Views {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Views")
            .field("patches", &self.patches.len())
            .field("turtles", &self.turtles.len())
            .finish()
    }
}

impl Views {
    fn has(&self, title: &str) -> bool {
        self.patches.iter().any(|(t, _)| t == title) || self.turtles.iter().any(|(t, _)| t == title)
    }
}

/// The error of a reporter that failed in a window that opens, as the extension words it.
fn reporter_failed(error: &crate::eval::Error) -> crate::eval::Error {
    failed(format!(
        "Error in processing your reporter. org.nlogo.nvm.RuntimePrimitiveException: {error}"
    ))
}

impl Machine<'_> {
    fn views(&mut self) -> &mut Views {
        self.io.views.get_or_insert_default()
    }

    /// A window's title, which may not be empty.
    fn window_title(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<String> {
        let title = self.string_arg(prim, args, 0, env)?.trim().to_string();
        if title.is_empty() {
            return Err(failed(
                "Window title cannot be empty.\nThis is the identifier for your window",
            ));
        }
        Ok(title)
    }

    pub(super) fn exec_view25d(&mut self, op: View25dOp, args: &[Node], env: Env) -> Exec {
        let prim = Prim::View25d(op);
        match op {
            View25dOp::PatchView => {
                let title = self.window_title(prim, args, env)?;
                let reporter = self.closure_arg(prim, args, 1, env)?;
                if let Some(patch) = self.world.patch(0, 0) {
                    self.report_closure(&reporter, &[Value::Patch(patch)], env)
                        .map_err(|e| reporter_failed(&e))?;
                }
                let views = self.views();
                views.patches.retain(|(t, _)| *t != title);
                views.patches.push((
                    title,
                    PatchWindow {
                        _reporter: reporter,
                        _turtles: false,
                    },
                ));
            }
            View25dOp::TurtleView => {
                let title = self.window_title(prim, args, env)?;
                let agents = self.agentset_arg(prim, args, 1, env)?;
                let reporter = self.closure_arg(prim, args, 2, env)?;
                for agent in self.world.members(&agents) {
                    self.report_closure(&reporter, &[agent_value(agent)], env)
                        .map_err(|e| reporter_failed(&e))?;
                }
                let views = self.views();
                views.turtles.retain(|(t, _)| *t != title);
                views.turtles.push((
                    title,
                    TurtleWindow {
                        _agents: agents,
                        _reporter: reporter,
                        _stem_color: None,
                        _stem_thickness: 0.0,
                    },
                ));
            }
            View25dOp::DecoratePatchView | View25dOp::UndecoratePatchView => {
                let title = self.string_arg(prim, args, 0, env)?;
                let on = op == View25dOp::DecoratePatchView;
                if let Some((_, window)) =
                    self.views().patches.iter_mut().find(|(t, _)| **t == *title)
                {
                    window._turtles = on;
                }
            }
            View25dOp::UpdatePatchView => {
                let title = self.string_arg(prim, args, 0, env)?;
                if !self.views().patches.iter().any(|(t, _)| **t == *title) {
                    return Err(failed(format!(
                        "No Variable Visualization window with title {title}"
                    )));
                }
            }
            View25dOp::UpdateTurtleView => {
                let title = self.string_arg(prim, args, 0, env)?;
                if !self.views().turtles.iter().any(|(t, _)| **t == *title) {
                    return Err(failed(format!(
                        "No Variable Visualization window with title {title}"
                    )));
                }
                let agents = self.agentset_arg(prim, args, 1, env)?;
                if let Some((_, window)) =
                    self.views().turtles.iter_mut().find(|(t, _)| **t == *title)
                {
                    window._agents = agents;
                }
            }
            View25dOp::UpdateAllPatchViews => {}
            View25dOp::RemovePatchView => {
                let title = self.string_arg(prim, args, 0, env)?;
                self.views().patches.retain(|(t, _)| **t != *title);
            }
            View25dOp::RemoveTurtleView => {
                let title = self.string_arg(prim, args, 0, env)?;
                self.views().turtles.retain(|(t, _)| **t != *title);
            }
            View25dOp::RemoveAllPatchViews => self.views().patches.clear(),
            View25dOp::RemoveAllTurtleViews => self.views().turtles.clear(),
            View25dOp::SetTurtleStemColor => {
                let title = self.string_arg(prim, args, 0, env)?;
                if self.views().turtles.iter().any(|(t, _)| **t == *title) {
                    let reporter = self.closure_arg(prim, args, 1, env)?;
                    if let Some((_, window)) =
                        self.views().turtles.iter_mut().find(|(t, _)| **t == *title)
                    {
                        window._stem_color = Some(reporter);
                    }
                }
            }
            View25dOp::SetTurtleStemThickness => {
                let title = self.string_arg(prim, args, 0, env)?;
                if self.views().turtles.iter().any(|(t, _)| **t == *title) {
                    let thickness = self.number_arg(prim, args, 1, env)?.clamp(0.0, 1.0);
                    if let Some((_, window)) =
                        self.views().turtles.iter_mut().find(|(t, _)| **t == *title)
                    {
                        window._stem_thickness = thickness;
                    }
                }
            }
            // The observer, the z scale and the links of a window that draws nothing: their
            // inputs are taken, and nothing changes, as in NetLogo run headless.
            View25dOp::SetZScale => {
                self.string_arg(prim, args, 0, env)?;
                self.number_arg(prim, args, 1, env)?;
            }
            View25dOp::SetObserverAngles | View25dOp::SetObserverXyFocus => {
                self.string_arg(prim, args, 0, env)?;
                self.number_arg(prim, args, 1, env)?;
                self.number_arg(prim, args, 2, env)?;
            }
            View25dOp::SetObserverDistance => {
                self.string_arg(prim, args, 0, env)?;
                if self.number_arg(prim, args, 1, env)? < 1.0 {
                    return Err(failed("Cannot set observer distance below 1.0"));
                }
            }
            View25dOp::ShowLinksXyPlane | View25dOp::ShowLinksXyz => {
                self.string_arg(prim, args, 0, env)?;
            }
            _ => unreachable!("{op:?} is a reporter"),
        }
        Ok(Flow::Next)
    }

    pub(super) fn eval_view25d(&mut self, op: View25dOp, args: &[Node], env: Env) -> Result<Value> {
        let prim = Prim::View25d(op);
        let zeros = || Value::list(vec![Value::Number(0.0), Value::Number(0.0)]);
        Ok(match op {
            View25dOp::CountWindows => {
                let views = self.views();
                Value::Number((views.patches.len() + views.turtles.len()) as f64)
            }
            // A window's z scale is 1, and it has no observer; a title of no window gives 0.
            View25dOp::GetZScale => {
                let title = self.string_arg(prim, args, 0, env)?;
                Value::Number(if self.views().has(&title) { 1.0 } else { 0.0 })
            }
            View25dOp::GetObserverDistance => {
                self.string_arg(prim, args, 0, env)?;
                Value::Number(0.0)
            }
            View25dOp::GetObserverAngles | View25dOp::GetObserverXyFocus => {
                self.string_arg(prim, args, 0, env)?;
                zeros()
            }
            _ => unreachable!("{op:?} is a command"),
        })
    }
}
