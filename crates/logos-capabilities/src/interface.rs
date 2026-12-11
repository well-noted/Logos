//! The export's disable rule for the interface and the experiments: a monitor, a button, a plot's
//! or a pen's code and a BehaviorSpace experiment's code can call a primitive of an extension
//! NetLogo doesn't have (`multiplex:last-removed` in a monitor, `plot multiplex:...` in a pen),
//! and NetLogo, which no longer has the extension in `extensions` after the export, refuses to
//! open the whole model. So each such field is replaced by a stand-in NetLogo can run, and the
//! original is kept in the Logos block ([`logos_project::carry::DisabledWidget`]) so opening the
//! export in Logos puts it back.
//!
//! What stands in for what:
//!
//! | Field | Stand-in |
//! | :--- | :--- |
//! | A monitor's reporter | A string, "needs the multiplex extension" |
//! | A button's commands, an experiment's `setup` and `go` | `error "..."`, which stops with a message |
//! | A plot's or a pen's setup and update code, an experiment's `preExperiment`, `final`, `postRun` and `postExperiment` | Nothing |
//! | An experiment's metric | `0` |
//! | An experiment's exit condition | `false` |
//!
//! A procedure that uses the extension is already a stand-in ([`crate::features::disable`]), so a
//! button that only calls one needs nothing and is left alone: only a field that names a
//! primitive of the extension itself is replaced.

use logos_nlogox::{Element, Nlogox};
use logos_project::carry::{DisabledWidget, field_identity};
use logos_syntax::{SyntaxKind, lex};

use crate::features::Feature;

/// What a field holds, and so what can stand in for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A reporter that gives a value to show: a monitor.
    Shown,
    /// A reporter that gives a number: an experiment's metric.
    Metric,
    /// A reporter that gives true or false: an experiment's exit condition.
    Condition,
    /// Commands that a person or a run depends on.
    Command,
    /// Commands that can be left out.
    Optional,
}

/// A field of the interface or of an experiment, found by walking the file.
struct Field {
    path: Vec<usize>,
    what: String,
    kind: Kind,
    text: String,
}

/// NetLogo's string literal for `text`.
fn netlogo_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The stand-in for a field of this kind, for the extension.
fn stand_in(kind: Kind, extension: &str) -> String {
    let message = format!("needs the {extension} extension");
    match kind {
        Kind::Shown => netlogo_string(&message),
        Kind::Metric => "0".to_owned(),
        Kind::Condition => "false".to_owned(),
        Kind::Command => format!("error {}", netlogo_string(&message)),
        Kind::Optional => String::new(),
    }
}

/// Whether `code` names a primitive of `extension` (a name that starts with `extension:`).
fn mentions(code: &str, extension: &str) -> bool {
    let prefix = format!("{}:", extension.to_ascii_lowercase());
    let (tokens, _) = lex(code);
    tokens.iter().any(|t| {
        t.kind == SyntaxKind::IDENT
            && code[t.span.clone()]
                .to_ascii_lowercase()
                .starts_with(&prefix)
    })
}

fn label(model: &Nlogox, e: &Element, kind: &str) -> String {
    // Widgets and pens have a `display`; an experiment has a `name`.
    match model
        .attribute_value(e, "display")
        .or_else(|| model.attribute_value(e, "name"))
    {
        Some(d) if !d.is_empty() => format!("{kind} \"{d}\""),
        _ => kind.to_owned(),
    }
}

/// The fields under `e` that hold code, with what each is.
fn collect(
    model: &Nlogox,
    e: &Element,
    path: &mut Vec<usize>,
    trail: &str,
    out: &mut Vec<Field>,
) -> Result<(), String> {
    for (i, child) in e.elements().enumerate() {
        path.push(i);
        let name = child.name.as_str();
        let leaf = child.elements().next().is_none();
        let field = |kind: Kind, what: String, out: &mut Vec<Field>, path: &[usize]| {
            let text = model.element_text(child).map_err(|e| e.to_string())?;
            out.push(Field {
                path: path.to_vec(),
                what,
                kind,
                text,
            });
            Ok::<(), String>(())
        };
        match (e.name.as_str(), name) {
            ("widgets", "monitor") if leaf => {
                field(Kind::Shown, label(model, child, "monitor"), out, path)?
            }
            ("widgets", "button") if leaf => {
                field(Kind::Command, label(model, child, "button"), out, path)?
            }
            ("plot" | "pen", "setup" | "update") if leaf => {
                field(Kind::Optional, format!("{trail} {name} code"), out, path)?
            }
            ("experiment", "setup" | "go") if leaf => {
                field(Kind::Command, format!("{trail} {name}"), out, path)?
            }
            ("experiment", "preExperiment" | "final" | "postRun" | "postExperiment") if leaf => {
                field(Kind::Optional, format!("{trail} {name}"), out, path)?
            }
            ("experiment", "exitCondition") if leaf => field(
                Kind::Condition,
                format!("{trail} exit condition"),
                out,
                path,
            )?,
            ("metrics", "metric") if leaf => {
                field(Kind::Metric, format!("{trail} metric"), out, path)?
            }
            _ => {}
        }
        if !leaf {
            let here = match name {
                "plot" => label(model, child, "plot"),
                "pen" => format!("{trail} pen {}", {
                    model
                        .attribute_value(child, "display")
                        .map(|d| format!("\"{d}\""))
                        .unwrap_or_default()
                }),
                "experiment" => label(model, child, "experiment"),
                _ => trail.to_owned(),
            };
            collect(model, child, path, &here, out)?;
        }
        path.pop();
    }
    Ok(())
}

/// The sliders whose minimum, maximum or increment names a primitive of the feature's extensions
/// (`multiplex:layer-count` as a slider's maximum), each as `slider "name" (min)`. NetLogo
/// evaluates those bounds as code, so it would refuse to open the model; there is no stand-in
/// that keeps the slider's meaning, so the export refuses the model instead.
pub fn sliders_naming(model: &Nlogox, feature: &Feature) -> Vec<String> {
    let Some(path) = model.section_path("widgets") else {
        return Vec::new();
    };
    let Some(widgets) = model.root().at(&path) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for slider in widgets.elements().filter(|e| e.name == "slider") {
        for bound in ["min", "max", "step"] {
            let Some(value) = model.attribute_value(slider, bound) else {
                continue;
            };
            if feature.extensions.iter().any(|x| mentions(&value, x)) {
                found.push(format!("{} ({bound})", label(model, slider, "slider")));
            }
        }
    }
    found
}

/// Replaces every field of the interface and of the experiments that names a primitive of the
/// feature's extensions with its stand-in, and says what it replaced.
pub fn disable(model: &mut Nlogox, feature: &Feature) -> Result<Vec<DisabledWidget>, String> {
    let mut fields = Vec::new();
    for section in ["widgets", "experiments"] {
        let Some(path) = model.section_path(section) else {
            continue;
        };
        let Some(element) = model.root().at(&path) else {
            continue;
        };
        let mut path = path.clone();
        collect(model, element, &mut path, "", &mut fields)?;
    }
    let mut found = Vec::new();
    for field in fields {
        for extension in feature.extensions {
            if !mentions(&field.text, extension) {
                continue;
            }
            found.push(DisabledWidget {
                feature: feature.id.to_owned(),
                path: field.path.clone(),
                identity: field_identity(model, &field.path).unwrap_or_default(),
                what: field.what.trim().to_owned(),
                original: field.text.clone(),
                stand_in: stand_in(field.kind, extension),
            });
            break;
        }
    }
    for w in &found {
        model
            .set_text(&w.path, &w.stand_in)
            .map_err(|e| format!("cannot write the stand-in for {}: {e}", w.what))?;
    }
    Ok(found)
}
