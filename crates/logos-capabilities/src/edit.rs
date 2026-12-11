//! Capabilities that change a model. Each is a change to a parsed `.nlogox` made with span
//! edits, so every byte it doesn't touch stays as it was. The same change
//! made on a copy is the preview an approval card shows.

use std::marker::PhantomData;
use std::path::Path;

use logos_nlogox::Nlogox;
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::diff::{self, ElementChange};
use crate::{CallError, Capability, Category, Context, ErrorKind, Preview};

/// What an edit changed in the model file: the smallest span that differs, and the `.nlogox`
/// elements it changed when the file is a model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub model: String,
    /// What was done, in a few words.
    pub summary: String,
    /// Whether the file is the same as before.
    pub unchanged: bool,
    /// Where the change starts in the file: byte offset, and line from 1.
    pub offset: usize,
    pub line: usize,
    /// The text the change removed and inserted there, as written in the file.
    pub removed: String,
    pub inserted: String,
    /// For `.nlogox` files: the procedures, declarations, widgets, experiments or sections
    /// that changed.
    pub elements: Option<Vec<ElementChange>>,
}

impl Change {
    /// The change from `before` to `after` in a model or settings file.
    pub fn between(model: &Path, summary: String, before: &str, after: &str) -> Change {
        let prefix = common_prefix(before, after);
        let suffix = common_suffix(&before[prefix..], &after[prefix..]);
        let is_nlogox = model
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("nlogox"));
        let elements = if is_nlogox {
            diff::model_diff(before, after)
        } else {
            None
        };
        Change {
            model: model.to_string_lossy().replace('\\', "/"),
            summary,
            unchanged: before == after,
            offset: prefix,
            line: before[..prefix].matches('\n').count() + 1,
            removed: before[prefix..before.len() - suffix].into(),
            inserted: after[prefix..after.len() - suffix].into(),
            elements,
        }
    }
}

/// The length of the longest common prefix, on a character boundary.
fn common_prefix(a: &str, b: &str) -> usize {
    let mut n = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    while !a.is_char_boundary(n) || !b.is_char_boundary(n) {
        n -= 1;
    }
    n
}

/// The length of the longest common suffix, on a character boundary.
fn common_suffix(a: &str, b: &str) -> usize {
    let mut n = a
        .bytes()
        .rev()
        .zip(b.bytes().rev())
        .take_while(|(x, y)| x == y)
        .count();
    while !a.is_char_boundary(a.len() - n) || !b.is_char_boundary(b.len() - n) {
        n -= 1;
    }
    n
}

/// One kind of edit.
pub trait EditSpec {
    const NAME: &'static str;
    const DESCRIPTION: &'static str;
    type Params: DeserializeOwned + JsonSchema;

    /// The model the parameters name, if any.
    fn model(p: &Self::Params) -> Option<&str>;

    /// Makes the change and says what it did in a few words.
    fn edit(m: &mut Nlogox, p: &Self::Params) -> Result<String, CallError>;
}

/// The capability for an [`EditSpec`].
pub struct Edit<T>(PhantomData<T>);

impl<T: EditSpec> Capability for Edit<T> {
    const NAME: &'static str = T::NAME;
    const DESCRIPTION: &'static str = T::DESCRIPTION;
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = T::Params;
    type Output = Change;

    fn call(cx: &Context, p: T::Params) -> Result<Change, CallError> {
        let model = cx.model(T::model(&p))?;
        let mut summary = String::new();
        let (before, after) = cx
            .host
            .edit_model(&model, &cx.session.actor.label(), &mut |m| {
                summary = T::edit(m, &p)?;
                Ok(summary.clone())
            })?;
        Ok(Change::between(&model, summary, &before, &after))
    }

    fn preview(cx: &Context, p: &T::Params) -> Result<Preview, CallError> {
        let model = cx.model(T::model(p))?;
        let before = cx
            .host
            .text(&model)
            .ok_or_else(|| CallError::not_found(format!("cannot read {}", model.display())))?;
        let mut m = Nlogox::parse(before.clone()).map_err(|e| CallError::failed(e.to_string()))?;
        let summary = T::edit(&mut m, p)?;
        let change = Change::between(&model, summary.clone(), &before, m.text());
        Ok(Preview {
            summary,
            change: Some(change),
        })
    }
}

fn invalid(message: impl Into<String>) -> CallError {
    CallError::new(ErrorKind::InvalidParams, message)
}

fn edit_error(e: impl std::fmt::Display) -> CallError {
    invalid(e.to_string())
}

fn code(m: &Nlogox) -> Result<String, CallError> {
    m.code().map_err(|e| CallError::failed(e.to_string()))
}

fn experiment_index(m: &Nlogox, name: &str) -> Result<usize, CallError> {
    m.experiment_index(name)
        .ok_or_else(|| CallError::not_found(format!("the model has no experiment named {name}")))
}

/// The capabilities in this module, in table order.
pub(crate) fn entries() -> Vec<crate::Entry> {
    vec![
        crate::entry::<Edit<SetCode>>(),
        crate::entry::<Edit<ReplaceInCode>>(),
        crate::entry::<Edit<SetProcedure>>(),
        crate::entry::<Edit<SetInfo>>(),
        crate::entry::<Edit<AddWidget>>(),
        crate::entry::<Edit<SetWidgetAttribute>>(),
        crate::entry::<Edit<DeleteWidget>>(),
        crate::entry::<Edit<ExperimentSetAttribute>>(),
        crate::entry::<Edit<ExperimentSetText>>(),
        crate::entry::<Edit<ExperimentSetMetrics>>(),
        crate::entry::<Edit<ExperimentSetValues>>(),
        crate::entry::<Edit<ExperimentSetStepped>>(),
        crate::entry::<Edit<ExperimentRemoveVariable>>(),
        crate::entry::<Edit<ExperimentDuplicate>>(),
        crate::entry::<Edit<ExperimentDelete>>(),
    ]
}

// ------------------------------------------------------------------------------- code

#[derive(Debug, serde::Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetCodeParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The whole Code tab.
    pub code: String,
}

pub struct SetCode;

impl EditSpec for SetCode {
    const NAME: &'static str = "model.set_code";
    const DESCRIPTION: &'static str = "Replaces the model's whole code (the Code tab). The running model gets it on Apply. Mind NetLogo's contexts: only the observer may ask all patches or all turtles (a turtle asks patch-here or neighbors); the observer reads an agent's variable with of (mean [ x ] of homesteads) and an agent's reporter with with or of (count homesteads with [ broke? ]); the patches and the observer (globals) are NetLogo's own, never breeds. Then check the change with model.diagnostics and try it with model.try_run before saying it works.";
    type Params = SetCodeParams;

    fn model(p: &SetCodeParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &SetCodeParams) -> Result<String, CallError> {
        m.set_code(&p.code).map_err(edit_error)?;
        Ok("Replaced the code".into())
    }
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplaceParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// Text that occurs exactly once in the code.
    pub find: String,
    pub replace: String,
}

pub struct ReplaceInCode;

impl EditSpec for ReplaceInCode {
    const NAME: &'static str = "model.replace_in_code";
    const DESCRIPTION: &'static str = "Replaces a piece of the code that occurs exactly once with new text. Then check the change with model.diagnostics and try it with model.try_run before saying it works.";
    type Params = ReplaceParams;

    fn model(p: &ReplaceParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &ReplaceParams) -> Result<String, CallError> {
        if p.find.is_empty() {
            return Err(invalid("find is empty"));
        }
        let code = code(m)?;
        match code.matches(&p.find).count() {
            1 => {}
            0 => return Err(CallError::not_found("the code doesn't contain that text")),
            n => {
                return Err(invalid(format!(
                    "the text occurs {n} times in the code; include more of it so it occurs once"
                )));
            }
        }
        m.set_code(&code.replacen(&p.find, &p.replace, 1))
            .map_err(edit_error)?;
        Ok("Replaced text in the code".into())
    }
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProcedureParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The procedure's name.
    pub name: String,
    /// The whole procedure, from `to` or `to-report` to `end`, with that name.
    pub text: String,
}

pub struct SetProcedure;

impl EditSpec for SetProcedure {
    const NAME: &'static str = "model.set_procedure";
    const DESCRIPTION: &'static str = "Replaces a procedure in the code with new text, or adds it at the end of the code if there is none with that name. Mind NetLogo's contexts: only the observer may ask all patches or all turtles (a turtle asks patch-here or neighbors); the observer reads an agent's variable with of (mean [ x ] of homesteads) and an agent's reporter with with or of (count homesteads with [ broke? ]); the patches and the observer (globals) are NetLogo's own, never breeds. Then check the change with model.diagnostics and try it with model.try_run before saying it works.";
    type Params = ProcedureParams;

    fn model(p: &ProcedureParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &ProcedureParams) -> Result<String, CallError> {
        // The text must be one procedure with the given name, so a call can't remove more
        // than it says.
        let parsed = logos_syntax::parse(&p.text);
        let file = parsed.source_file();
        let procs: Vec<_> = file.procedures().collect();
        let named = procs
            .first()
            .and_then(|q| q.name())
            .map(|t| t.text().to_owned());
        if procs.len() != 1
            || file.declarations().next().is_some()
            || !named.is_some_and(|n| n.eq_ignore_ascii_case(&p.name))
            || !procs[0].has_end()
        {
            return Err(invalid(format!(
                "text must be one whole procedure named {}, from to or to-report to end",
                p.name
            )));
        }
        let code = code(m)?;
        let parsed = logos_syntax::parse(&code);
        let existing = parsed.source_file().procedures().find(|q| {
            q.name()
                .is_some_and(|t| t.text().eq_ignore_ascii_case(&p.name))
        });
        let text = p.text.trim_end();
        let (new, summary) = match existing {
            Some(q) => {
                let r = q.span();
                (
                    format!("{}{}{}", &code[..r.start], text, &code[r.end..]),
                    format!("Replaced procedure {}", p.name),
                )
            }
            None => {
                let body = code.trim_end();
                let sep = if body.is_empty() { "" } else { "\n\n" };
                (
                    format!("{body}{sep}{text}\n"),
                    format!("Added procedure {}", p.name),
                )
            }
        };
        m.set_code(&new).map_err(edit_error)?;
        Ok(summary)
    }
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InfoParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The whole Info tab, in Markdown.
    pub info: String,
}

pub struct SetInfo;

impl EditSpec for SetInfo {
    const NAME: &'static str = "model.set_info";
    const DESCRIPTION: &'static str = "Replaces the model's Info tab (Markdown).";
    type Params = InfoParams;

    fn model(p: &InfoParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &InfoParams) -> Result<String, CallError> {
        m.set_info(&p.info).map_err(edit_error)?;
        Ok("Replaced the Info tab".into())
    }
}

// ------------------------------------------------------------------------------- widgets

#[derive(Debug, serde::Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddWidgetParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// `button`, `slider`, `switch`, `chooser`, `inputBox`, `monitor`, `plot`, `output` or
    /// `note`.
    pub kind: String,
    /// Position on the Interface tab, in pixels.
    pub x: i32,
    pub y: i32,
    /// The widget's variable, commands, reporter or text, by kind.
    pub name: String,
}

pub struct AddWidget;

impl EditSpec for AddWidget {
    const NAME: &'static str = "model.add_widget";
    const DESCRIPTION: &'static str =
        "Adds a widget to the Interface tab with NetLogo's default settings for its kind.";
    type Params = AddWidgetParams;

    fn model(p: &AddWidgetParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &AddWidgetParams) -> Result<String, CallError> {
        let kind = if p.kind == "inputBox" {
            "input"
        } else {
            p.kind.as_str()
        };
        let xml = logos_nlogox::widgets::new_widget_xml(kind, p.x, p.y, &p.name)
            .ok_or_else(|| invalid(format!("Logos can't add a widget of kind {}", p.kind)))?;
        let index = m.add_widget(&xml).map_err(edit_error)?;
        Ok(format!("Added {} {} as widget {index}", p.kind, p.name))
    }
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WidgetAttributeParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The widget's index, as `model.widgets` lists it.
    pub index: usize,
    /// The attribute as NetLogo writes it (`min`, `max`, `display`, ...), or `logosColor` for a
    /// slider's, switch's, chooser's or input box's color (a NetLogo color name such as `violet`, a
    /// NetLogo color number such as `105`, or `#rrggbb`; empty removes it), which is written as a
    /// `; @widget-color` comment
    /// line in the code, never in the widget.
    pub attribute: String,
    pub value: String,
}

pub struct SetWidgetAttribute;

impl EditSpec for SetWidgetAttribute {
    const NAME: &'static str = "model.set_widget_attribute";
    const DESCRIPTION: &'static str =
        "Sets one attribute of a widget, as NetLogo writes it in the model file.";
    type Params = WidgetAttributeParams;

    fn model(p: &WidgetAttributeParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &WidgetAttributeParams) -> Result<String, CallError> {
        m.set_widget_attribute(p.index, &p.attribute, &p.value)
            .map_err(edit_error)?;
        Ok(format!("Set {} of widget {}", p.attribute, p.index))
    }
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WidgetParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The widget's index, as `model.widgets` lists it.
    pub index: usize,
}

pub struct DeleteWidget;

impl EditSpec for DeleteWidget {
    const NAME: &'static str = "model.delete_widget";
    const DESCRIPTION: &'static str = "Deletes a widget from the Interface tab.";
    type Params = WidgetParams;

    fn model(p: &WidgetParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &WidgetParams) -> Result<String, CallError> {
        m.delete_widget(p.index).map_err(edit_error)?;
        Ok(format!("Deleted widget {}", p.index))
    }
}

// ------------------------------------------------------------------------------- experiments

#[derive(Debug, serde::Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExperimentAttributeParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The experiment's name.
    pub experiment: String,
    /// The attribute as NetLogo writes it (`repetitions`, `sequentialRunOrder`, ...); `name`
    /// renames the experiment.
    pub attribute: String,
    pub value: String,
}

pub struct ExperimentSetAttribute;

impl EditSpec for ExperimentSetAttribute {
    const NAME: &'static str = "experiment.set_attribute";
    const DESCRIPTION: &'static str = "Sets one attribute of a BehaviorSpace experiment, as NetLogo writes it (repetitions, run order, name, ...).";
    type Params = ExperimentAttributeParams;

    fn model(p: &ExperimentAttributeParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &ExperimentAttributeParams) -> Result<String, CallError> {
        let i = experiment_index(m, &p.experiment)?;
        m.set_experiment_attribute(i, &p.attribute, &p.value)
            .map_err(edit_error)?;
        Ok(format!(
            "Set {} of experiment {}",
            p.attribute, p.experiment
        ))
    }
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExperimentTextParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The experiment's name.
    pub experiment: String,
    /// The element that holds the text, as `model.experiments` lists it (`setup`, `go`, ...).
    pub part: String,
    pub text: String,
}

pub struct ExperimentSetText;

impl EditSpec for ExperimentSetText {
    const NAME: &'static str = "experiment.set_text";
    const DESCRIPTION: &'static str = "Sets the text of one part of a BehaviorSpace experiment: its setup or go commands, a condition, or another part that holds text.";
    type Params = ExperimentTextParams;

    fn model(p: &ExperimentTextParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &ExperimentTextParams) -> Result<String, CallError> {
        let i = experiment_index(m, &p.experiment)?;
        m.set_experiment_text(i, &p.part, &p.text)
            .map_err(edit_error)?;
        Ok(format!("Set {} of experiment {}", p.part, p.experiment))
    }
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MetricsParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The experiment's name.
    pub experiment: String,
    /// Every metric reporter, in order.
    pub metrics: Vec<String>,
}

pub struct ExperimentSetMetrics;

impl EditSpec for ExperimentSetMetrics {
    const NAME: &'static str = "experiment.set_metrics";
    const DESCRIPTION: &'static str =
        "Replaces a BehaviorSpace experiment's metrics with a list of reporters.";
    type Params = MetricsParams;

    fn model(p: &MetricsParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &MetricsParams) -> Result<String, CallError> {
        let i = experiment_index(m, &p.experiment)?;
        m.set_experiment_metrics(i, &p.metrics)
            .map_err(edit_error)?;
        Ok(format!("Set the metrics of experiment {}", p.experiment))
    }
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValuesParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The experiment's name.
    pub experiment: String,
    pub variable: String,
    /// NetLogo literals, as BehaviorSpace writes them (`5`, `"a"`, `true`).
    pub values: Vec<String>,
}

pub struct ExperimentSetValues;

impl EditSpec for ExperimentSetValues {
    const NAME: &'static str = "experiment.set_values";
    const DESCRIPTION: &'static str = "Sets the values a BehaviorSpace experiment tries for a variable, as a list; adds the variable if the experiment doesn't vary it yet.";
    type Params = ValuesParams;

    fn model(p: &ValuesParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &ValuesParams) -> Result<String, CallError> {
        let i = experiment_index(m, &p.experiment)?;
        m.set_experiment_values(i, &p.variable, &p.values)
            .map_err(edit_error)?;
        Ok(format!(
            "Set the values of {} in experiment {}",
            p.variable, p.experiment
        ))
    }
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SteppedParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The experiment's name.
    pub experiment: String,
    pub variable: String,
    /// `[first step last]`, as BehaviorSpace writes them.
    pub first: String,
    pub step: String,
    pub last: String,
}

pub struct ExperimentSetStepped;

impl EditSpec for ExperimentSetStepped {
    const NAME: &'static str = "experiment.set_stepped";
    const DESCRIPTION: &'static str = "Sets a variable of a BehaviorSpace experiment to a stepped range, [first step last]; adds the variable if needed.";
    type Params = SteppedParams;

    fn model(p: &SteppedParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &SteppedParams) -> Result<String, CallError> {
        let i = experiment_index(m, &p.experiment)?;
        m.set_experiment_stepped(i, &p.variable, &p.first, &p.step, &p.last)
            .map_err(edit_error)?;
        Ok(format!(
            "Set {} to [{} {} {}] in experiment {}",
            p.variable, p.first, p.step, p.last, p.experiment
        ))
    }
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VariableParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The experiment's name.
    pub experiment: String,
    pub variable: String,
}

pub struct ExperimentRemoveVariable;

impl EditSpec for ExperimentRemoveVariable {
    const NAME: &'static str = "experiment.remove_variable";
    const DESCRIPTION: &'static str = "Stops a BehaviorSpace experiment from varying a variable.";
    type Params = VariableParams;

    fn model(p: &VariableParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &VariableParams) -> Result<String, CallError> {
        let i = experiment_index(m, &p.experiment)?;
        m.remove_experiment_variable(i, &p.variable)
            .map_err(edit_error)?;
        Ok(format!(
            "Removed {} from experiment {}",
            p.variable, p.experiment
        ))
    }
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DuplicateParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The experiment to copy.
    pub experiment: String,
    /// The copy's name, not used by another experiment.
    pub new_name: String,
}

pub struct ExperimentDuplicate;

impl EditSpec for ExperimentDuplicate {
    const NAME: &'static str = "experiment.duplicate";
    const DESCRIPTION: &'static str =
        "Copies a BehaviorSpace experiment under a new name, right after it.";
    type Params = DuplicateParams;

    fn model(p: &DuplicateParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &DuplicateParams) -> Result<String, CallError> {
        let i = experiment_index(m, &p.experiment)?;
        m.duplicate_experiment(i, &p.new_name).map_err(edit_error)?;
        Ok(format!(
            "Copied experiment {} as {}",
            p.experiment, p.new_name
        ))
    }
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExperimentParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The experiment's name.
    pub experiment: String,
}

pub struct ExperimentDelete;

impl EditSpec for ExperimentDelete {
    const NAME: &'static str = "experiment.delete";
    const DESCRIPTION: &'static str = "Deletes a BehaviorSpace experiment from the model.";
    type Params = ExperimentParams;

    fn model(p: &ExperimentParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &ExperimentParams) -> Result<String, CallError> {
        let i = experiment_index(m, &p.experiment)?;
        m.delete_experiment(i).map_err(edit_error)?;
        Ok(format!("Deleted experiment {}", p.experiment))
    }
}
