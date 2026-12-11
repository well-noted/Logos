//! A model file read into what the native engine builds a model from: the interface's
//! globals and plots, the view's world, and the shapes' names.

use logos_engine_native::{Interface, Model, Plot, Topology, Value};
use logos_nlogox::Nlogox;
use logos_nlogox::widgets::WidgetData;

/// The interface's globals with the values its widgets hold, and its plots' code.
pub fn interface(model: &Nlogox) -> Result<Interface, String> {
    let mut out = Interface::default();
    for w in model.typed_widgets() {
        if let WidgetData::Plot {
            x_min,
            x_max,
            y_min,
            y_max,
            auto_plot_x,
            auto_plot_y,
            legend,
            setup,
            update,
            pens,
            ..
        } = &w.data
        {
            out.plots.push(Plot {
                name: w.display.clone().unwrap_or_default(),
                x_range: (*x_min, *x_max),
                y_range: (*y_min, *y_max),
                setup: setup.clone(),
                update: update.clone(),
                pens: pens
                    .iter()
                    .map(|p| (p.setup.clone(), p.update.clone()))
                    .collect(),
                auto_plot: (*auto_plot_x, *auto_plot_y),
                legend: *legend,
                pen_specs: pens
                    .iter()
                    .map(|p| logos_engine_native::plots::PenSpec {
                        name: p.display.clone(),
                        color: p.color as u32,
                        mode: p.mode,
                        interval: p.interval,
                        in_legend: p.legend,
                    })
                    .collect(),
            });
            continue;
        }
        let bad = |variable: &str, what: &str| format!("the widget for {variable} has {what}");
        let (variable, value) = match &w.data {
            WidgetData::Slider {
                variable, value, ..
            } => (variable, Value::Number(*value)),
            WidgetData::Switch { variable, on } => (variable, Value::Boolean(*on)),
            WidgetData::Chooser {
                variable,
                choices,
                current,
            } => {
                let c = choices
                    .get(*current)
                    .ok_or_else(|| bad(variable, "no current choice"))?;
                let v = match c.kind.as_str() {
                    "double" => Value::Number(
                        c.label
                            .parse()
                            .map_err(|_| bad(variable, "a choice that isn't a number"))?,
                    ),
                    "boolean" => Value::Boolean(c.label == "true"),
                    "string" => Value::string(&c.label),
                    other => return Err(bad(variable, &format!("a choice of kind {other}"))),
                };
                (variable, v)
            }
            WidgetData::Input {
                variable,
                input_type,
                value,
                ..
            } => {
                let t = input_type.to_ascii_lowercase();
                let v = if t.starts_with("num") || t.starts_with("color") {
                    Value::Number(
                        value
                            .trim()
                            .parse()
                            .map_err(|_| bad(variable, "a value that isn't a number"))?,
                    )
                } else {
                    Value::string(value)
                };
                (variable, v)
            }
            _ => continue,
        };
        if !variable.is_empty() {
            out.globals.push((variable.clone(), value));
        }
    }
    Ok(out)
}

/// The view's world: min and max pxcor, min and max pycor, and whether x and y wrap.
pub type View = (i32, i32, i32, i32, bool, bool);

/// The view's world ([`View`]); an error when the model has no view.
pub fn view(model: &Nlogox) -> Result<View, String> {
    let view = model
        .typed_widgets()
        .into_iter()
        .find_map(|w| match w.data {
            WidgetData::View {
                min_pxcor,
                max_pxcor,
                min_pycor,
                max_pycor,
                wrap_x,
                wrap_y,
                ..
            } => Some((min_pxcor, max_pxcor, min_pycor, max_pycor, wrap_x, wrap_y)),
            _ => None,
        });
    view.ok_or_else(|| "the model has no view".to_owned())
}

/// The world the model's view shows: its size and which edges wrap.
pub fn topology(model: &Nlogox) -> Result<Topology, String> {
    let (min_x, max_x, min_y, max_y, wrap_x, wrap_y) = view(model)?;
    Topology::new((min_x, max_x), (min_y, max_y), wrap_x, wrap_y).map_err(|e| e.to_string())
}

/// The names of the model's turtle shapes, in lower case.
pub fn turtle_shape_names(model: &Nlogox) -> Vec<String> {
    shape_names(model, "turtleShapes")
}

/// The names of the model's link shapes, in the file's order, lower case.
pub fn link_shape_names(model: &Nlogox) -> Vec<String> {
    shape_names(model, "linkShapes")
}

fn shape_names(model: &Nlogox, section: &str) -> Vec<String> {
    let Some(section) = model.section(section) else {
        return Vec::new();
    };
    section
        .children
        .iter()
        .filter_map(|n| match n {
            logos_nlogox::Node::Element(e) if e.name == "shape" => model
                .attribute_value(e, "name")
                .map(|v| v.to_ascii_lowercase()),
            _ => None,
        })
        .collect()
}

/// The view's pixels per patch (13, NetLogo's default, if the model has no view).
pub fn patch_size(model: &Nlogox) -> f64 {
    model
        .typed_widgets()
        .into_iter()
        .find_map(|w| match w.data {
            WidgetData::View { patch_size, .. } => Some(patch_size),
            _ => None,
        })
        .unwrap_or(13.0)
}

/// The view's font size (10, NetLogo's default, if the model has no view).
pub fn view_font_size(model: &Nlogox) -> i32 {
    model
        .typed_widgets()
        .into_iter()
        .find_map(|w| match w.data {
            WidgetData::View { font_size, .. } => Some(font_size),
            _ => None,
        })
        .unwrap_or(10)
}

/// A reporter's value on a clone of the main generator, which is put back afterwards, so
/// that reading the model never changes a run.
pub fn observe(
    model: &mut Model,
    reporter: &str,
) -> Result<Value, logos_engine_native::ModelError> {
    let saved = model.world_mut().rng().clone();
    let value = model.report(reporter);
    *model.world_mut().rng() = saved;
    value
}
