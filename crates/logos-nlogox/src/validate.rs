//! Checks of the `<widgets>` section that need no engine: a slider with no variable, a minimum
//! that isn't a number, a chooser with nothing to choose, two widgets for one variable, a plot
//! that can't draw anything. Each problem names its widget, as the interface shows it.
//!
//! The code a widget holds (monitor reporters, button, plot and pen commands) is compiled by the
//! caller, which has an engine: [`widget_code`] lists it as procedures to compile.

use std::collections::HashMap;

use crate::Nlogox;
use crate::widgets::{AgentKind, Choice, Pen, Widget, WidgetData};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Might not be what the modeler meant (an empty monitor, a plot with no pens).
    Warning,
    /// The widget can't work as it is.
    Error,
}

/// One problem with one widget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetProblem {
    /// The widget's index in the `<widgets>` section (as [`Widget::index`]).
    pub index: usize,
    /// How the widget is named in a message: `slider "tree-bonus" (widget 4)`.
    pub widget: String,
    pub level: Level,
    pub message: String,
}

impl WidgetProblem {
    /// `slider "tree-bonus" (widget 4): max="four" is not a number ...`
    pub fn text(&self) -> String {
        format!("{}: {}", self.widget, self.message)
    }
}

/// The names the model's code defines, in lower case, so that a slider limit written as a
/// reporter (`max="max-trees"`) can be told from a typo. `unknown` is true when the model
/// includes files whose names are not read here: no name is then reported missing.
#[derive(Debug, Clone, Default)]
pub struct Names {
    pub names: Vec<String>,
    pub unknown: bool,
}

impl Names {
    fn has(&self, name: &str) -> bool {
        self.unknown || self.names.iter().any(|n| n.eq_ignore_ascii_case(name))
    }
}

/// How a widget is named in a message.
pub fn widget_name(w: &Widget) -> String {
    let n = w.index + 1;
    let name = match &w.data {
        WidgetData::Slider { variable, .. }
        | WidgetData::Switch { variable, .. }
        | WidgetData::Chooser { variable, .. }
        | WidgetData::Input { variable, .. }
            if !variable.is_empty() =>
        {
            Some(variable.clone())
        }
        _ => w.display.clone().filter(|d| !d.is_empty()),
    };
    match name {
        Some(name) => format!("{} \"{name}\" (widget {n})", w.element),
        None => format!("{} (widget {n})", w.element),
    }
}

fn valid_variable(name: &str) -> bool {
    !name.is_empty()
        && !name.chars().any(|c| {
            c.is_whitespace() || matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | '"' | '\'' | ';')
        })
}

/// A bare name: what a slider limit looks like when it is a reporter such as `max-trees`.
fn is_bare_name(s: &str) -> bool {
    let mut cs = s.chars();
    cs.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && cs.all(|c| c.is_alphanumeric() || "-_?!*<>=/+.:%$&^~".contains(c))
}

/// Checks every widget. `names` is what the model's code defines (see [`Names`]).
pub fn validate_widgets(file: &Nlogox, names: &Names) -> Vec<WidgetProblem> {
    let widgets = file.typed_widgets();
    let mut out = Vec::new();
    // Every name a widget defines, lower case, with the widget that has it first.
    let mut variables: HashMap<String, String> = HashMap::new();
    let mut plots: HashMap<String, String> = HashMap::new();
    let mut known = names.clone();
    for w in &widgets {
        if let Some(v) = w.data.variable() {
            known.names.push(v.to_string());
        }
    }
    for w in &widgets {
        let label = widget_name(w);
        let mut report = Report {
            out: &mut out,
            index: w.index,
            label: &label,
        };
        check_attributes(w, &mut report);
        if let Some(v) = w.data.variable() {
            check_variable(v, &w.element, &mut variables, &mut report);
        }
        match &w.data {
            WidgetData::Slider {
                min,
                max,
                step,
                value,
                ..
            } => check_slider([min, max, step], *value, &known, &mut report),
            WidgetData::Chooser {
                choices, current, ..
            } => check_chooser(choices, *current, &mut report),
            WidgetData::Input {
                input_type, value, ..
            } => check_input(input_type, value, &mut report),
            WidgetData::Monitor {
                source, precision, ..
            } => check_monitor(source, *precision, &mut report),
            WidgetData::Button { source, .. } => check_button(source, &mut report),
            WidgetData::View {
                min_pxcor,
                max_pxcor,
                min_pycor,
                max_pycor,
                patch_size,
                ..
            } => check_view(
                [*min_pxcor, *max_pxcor, *min_pycor, *max_pycor],
                *patch_size,
                &mut report,
            ),
            WidgetData::Plot {
                x_min,
                x_max,
                y_min,
                y_max,
                update,
                pens,
                ..
            } => {
                let name = w.display.clone().unwrap_or_default();
                check_plot(&name, &mut plots, &mut report);
                check_plot_ranges([*x_min, *x_max, *y_min, *y_max], &mut report);
                check_pens(pens, update, &mut report);
            }
            WidgetData::Switch { .. } | WidgetData::Output { .. } | WidgetData::Note { .. } => {}
            WidgetData::Unknown => {}
        }
    }
    out
}

/// Where the checks of one widget put its problems.
struct Report<'a> {
    out: &'a mut Vec<WidgetProblem>,
    index: usize,
    /// The widget's name in a message (see [`widget_name`]).
    label: &'a str,
}

impl Report<'_> {
    fn add(&mut self, level: Level, message: String) {
        self.out.push(WidgetProblem {
            index: self.index,
            widget: self.label.to_string(),
            level,
            message,
        })
    }
}

/// Attributes the reader could not use.
fn check_attributes(w: &Widget, report: &mut Report) {
    for p in &w.problems {
        if p.starts_with("label \"") {
            continue;
        }
        let wrong = p.contains("is not ") || p.contains("is unknown");
        // A missing `variable` is said by `check_variable`, in the widget's own words.
        if p.starts_with("missing variable") {
            continue;
        }
        if wrong || p.starts_with("missing ") {
            let level = if wrong { Level::Error } else { Level::Warning };
            report.add(level, format!("attribute {p}"));
        }
    }
}

/// The variable a slider, switch, chooser or input box sets: present, a valid name, and not
/// set by an earlier widget. `variables` holds the names seen so far.
fn check_variable(
    v: &str,
    element: &str,
    variables: &mut HashMap<String, String>,
    report: &mut Report,
) {
    if v.is_empty() {
        report.add(
            Level::Error,
            format!(
                "has no variable, so the widget does nothing; give the {element} a variable name"
            ),
        );
    } else if !valid_variable(v) {
        report.add(
            Level::Error,
            format!(
                "variable \"{v}\" is not a valid NetLogo name (no spaces, brackets, quotes or semicolons)"
            ),
        );
    } else if let Some(first) = variables.get(&v.to_lowercase()) {
        report.add(
            Level::Error,
            format!(
                "variable \"{v}\" is already defined by {first}; each widget needs its own variable"
            ),
        );
    } else {
        variables.insert(v.to_lowercase(), report.label.to_string());
    }
}

/// A slider's min, max and step (each a number or a reporter), and its value within them.
fn check_slider(limits: [&String; 3], value: f64, known: &Names, report: &mut Report) {
    let mut nums = [None, None, None];
    for (i, (what, text)) in ["min", "max", "step"].into_iter().zip(limits).enumerate() {
        let t = text.trim();
        if t.is_empty() {
            report.add(
                Level::Error,
                format!("{what} is empty; give a number or a reporter"),
            );
        } else if let Ok(n) = t.parse::<f64>() {
            if n.is_finite() {
                nums[i] = Some(n);
            } else {
                report.add(
                    Level::Error,
                    format!("{what}=\"{t}\" is not a finite number"),
                );
            }
        } else if is_bare_name(t) && !known.has(t) {
            report.add(
                Level::Error,
                format!(
                    "{what}=\"{t}\" is not a number, and the model defines no variable or reporter called {t}"
                ),
            );
        }
        // Any other text is a NetLogo expression; compiling it checks it.
    }
    if let [Some(lo), Some(hi), step] = nums {
        if lo > hi {
            report.add(
                Level::Error,
                format!("min ({lo}) is greater than max ({hi})"),
            );
        } else if value.is_finite() && (value < lo || value > hi) {
            report.add(
                Level::Error,
                format!("value {value} is outside min {lo} to max {hi}"),
            );
        }
        if let Some(s) = step
            && s <= 0.0
        {
            report.add(Level::Error, format!("step ({s}) must be greater than 0"));
        }
    } else if let [_, _, Some(s)] = nums
        && s <= 0.0
    {
        report.add(Level::Error, format!("step ({s}) must be greater than 0"));
    }
}

/// A chooser's choices: at least one, the current one among them, and each of its kind.
fn check_chooser(choices: &[Choice], current: usize, report: &mut Report) {
    if choices.is_empty() {
        report.add(Level::Error, "has no choices; add at least one".to_string());
    } else if current >= choices.len() {
        report.add(
            Level::Error,
            format!(
                "current choice {current} is past the last of its {} choices",
                choices.len()
            ),
        );
    }
    for (i, c) in choices.iter().enumerate() {
        if c.kind == "double" && c.code.trim().parse::<f64>().is_err() {
            report.add(
                Level::Error,
                format!("choice {} (\"{}\") is not a number", i + 1, c.label),
            );
        }
        if c.kind == "boolean" && !matches!(c.code.trim(), "true" | "false") {
            report.add(
                Level::Error,
                format!("choice {} (\"{}\") is not true or false", i + 1, c.label),
            );
        }
    }
}

/// An input box's type, and a number where the type needs one.
fn check_input(input_type: &str, value: &str, report: &mut Report) {
    match input_type {
        "number" | "color" => {
            if value.trim().parse::<f64>().is_err() {
                report.add(
                    Level::Error,
                    format!(
                        "is a {input_type} input but its value \"{}\" is not a number",
                        value.trim()
                    ),
                );
            }
        }
        "string" | "reporter" | "command" => {}
        other => report.add(
            Level::Error,
            format!("type=\"{other}\" is unknown; use number, color, string, reporter or command"),
        ),
    }
}

/// A monitor's reporter and its decimal places.
fn check_monitor(source: &str, precision: i32, report: &mut Report) {
    if source.trim().is_empty() {
        report.add(
            Level::Warning,
            "has no reporter, so it shows nothing".to_string(),
        );
    }
    if !(0..=17).contains(&precision) {
        report.add(
            Level::Error,
            format!("decimal places ({precision}) must be from 0 to 17"),
        );
    }
}

/// A button's commands.
fn check_button(source: &str, report: &mut Report) {
    if source.trim().is_empty() {
        report.add(
            Level::Warning,
            "has no commands, so pressing it does nothing".to_string(),
        );
    }
}

/// The view's world, which must contain the origin, and its patch size.
fn check_view(corners: [i32; 4], patch_size: f64, report: &mut Report) {
    let [min_pxcor, max_pxcor, min_pycor, max_pycor] = corners;
    if min_pxcor > 0 || max_pxcor < 0 || min_pycor > 0 || max_pycor < 0 {
        report.add(
            Level::Error,
            format!(
                "the world ({min_pxcor} to {max_pxcor}, {min_pycor} to {max_pycor}) must contain the origin (0, 0)"
            ),
        );
    }
    if patch_size.is_nan() || patch_size <= 0.0 {
        report.add(
            Level::Error,
            format!("patch size ({patch_size}) must be greater than 0"),
        );
    }
}

/// A plot's name: present, and not the name of an earlier plot. `plots` holds the names seen
/// so far.
fn check_plot(name: &str, plots: &mut HashMap<String, String>, report: &mut Report) {
    if name.trim().is_empty() {
        report.add(
            Level::Error,
            "has no name; code reaches a plot by its name (set-current-plot)".to_string(),
        );
    } else if let Some(first) = plots.get(&name.to_lowercase()) {
        report.add(
            Level::Error,
            format!("has the same name as {first}; plot names must be different"),
        );
    } else {
        plots.insert(name.to_lowercase(), report.label.to_string());
    }
}

/// A plot's x and y ranges.
fn check_plot_ranges(ranges: [f64; 4], report: &mut Report) {
    let [x_min, x_max, y_min, y_max] = ranges;
    if x_min >= x_max {
        report.add(
            Level::Error,
            format!("x min ({x_min}) must be less than x max ({x_max})"),
        );
    }
    if y_min >= y_max {
        report.add(
            Level::Error,
            format!("y min ({y_min}) must be less than y max ({y_max})"),
        );
    }
}

/// A plot's pens: at least one, each named once, and each with something that draws it.
/// `update` is the plot's own update commands.
fn check_pens(pens: &[Pen], update: &str, report: &mut Report) {
    if pens.is_empty() {
        report.add(
            Level::Warning,
            "has no pens, so it can't draw anything".to_string(),
        );
    }
    let mut seen: Vec<String> = Vec::new();
    for pen in pens {
        let pn = pen.display.trim().to_lowercase();
        if pn.is_empty() {
            report.add(Level::Error, "has a pen with no name".to_string());
        } else if seen.contains(&pn) {
            report.add(
                Level::Error,
                format!("has two pens named \"{}\"", pen.display),
            );
        }
        seen.push(pn);
        if pen.update.trim().is_empty() && update.trim().is_empty() {
            report.add(
                Level::Warning,
                format!(
                    "pen \"{}\" has no update command and the plot has none, so nothing is drawn unless the code plots into it",
                    pen.display
                ),
            );
        }
    }
}

/// A piece of code a widget holds, as a procedure that compiles when the code does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetCode {
    pub index: usize,
    pub widget: String,
    /// What the code is: `reporter`, `commands`, `setup commands`, `update commands`,
    /// `pen "x" update commands`.
    pub what: String,
    /// A procedure holding the code, to add to the model's code to compile it.
    pub procedure: String,
}

/// The code in the widgets that is run as NetLogo code: monitor reporters, button commands,
/// plot and pen commands, and slider limits written as reporters.
pub fn widget_code(file: &Nlogox) -> Vec<WidgetCode> {
    let mut out = Vec::new();
    let mut n = 0usize;
    for w in file.typed_widgets() {
        let widget = widget_name(&w);
        let mut push = |what: &str, procedure: String| {
            out.push(WidgetCode {
                index: w.index,
                widget: widget.clone(),
                what: what.to_string(),
                procedure,
            })
        };
        let commands = |n: usize, src: &str| format!("to __logos_widget_check_{n}\n{src}\nend\n");
        match &w.data {
            WidgetData::Monitor { source, .. } if !source.trim().is_empty() => {
                n += 1;
                push(
                    "reporter",
                    format!("to-report __logos_widget_check_{n}\nreport (\n{source}\n)\nend\n"),
                );
            }
            WidgetData::Button {
                source, agent_kind, ..
            } if !source.trim().is_empty() => {
                n += 1;
                let body = match agent_kind {
                    AgentKind::Observer => source.clone(),
                    AgentKind::Turtle => format!("ask turtles [\n{source}\n]"),
                    AgentKind::Patch => format!("ask patches [\n{source}\n]"),
                    AgentKind::Link => format!("ask links [\n{source}\n]"),
                };
                push("commands", commands(n, &body));
            }
            WidgetData::Slider { min, max, step, .. } => {
                for (what, t) in [("min", min), ("max", max), ("step", step)] {
                    let t = t.trim();
                    if t.is_empty() || t.parse::<f64>().is_ok() {
                        continue;
                    }
                    n += 1;
                    push(
                        &format!("{what} reporter"),
                        format!("to-report __logos_widget_check_{n}\nreport (\n{t}\n)\nend\n"),
                    );
                }
            }
            WidgetData::Plot {
                setup,
                update,
                pens,
                ..
            } => {
                if !setup.trim().is_empty() {
                    n += 1;
                    push("setup commands", commands(n, setup));
                }
                if !update.trim().is_empty() {
                    n += 1;
                    push("update commands", commands(n, update));
                }
                for pen in pens {
                    if !pen.setup.trim().is_empty() {
                        n += 1;
                        push(
                            &format!("pen \"{}\" setup commands", pen.display),
                            commands(n, &pen.setup),
                        );
                    }
                    if !pen.update.trim().is_empty() {
                        n += 1;
                        push(
                            &format!("pen \"{}\" update commands", pen.display),
                            commands(n, &pen.update),
                        );
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Compiles each piece of widget code with `compile`, which returns NetLogo's message when the
/// code (the model's `code` plus the procedure) does not compile, and lists the failures.
pub fn check_widget_code(
    file: &Nlogox,
    code: &str,
    mut compile: impl FnMut(&str) -> Option<String>,
) -> Vec<WidgetProblem> {
    widget_code(file)
        .into_iter()
        .filter_map(|c| {
            let source = format!("{code}\n{}", c.procedure);
            compile(&source).map(|message| WidgetProblem {
                index: c.index,
                widget: c.widget,
                level: Level::Error,
                message: format!("{} does not compile: {message}", c.what),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(widgets: &str) -> Nlogox {
        Nlogox::parse(format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[globals [ a ]]]></code>\n  <widgets>\n{widgets}\n  </widgets>\n  <info></info>\n</model>\n"
        ))
        .unwrap()
    }

    fn slider(attrs: &str) -> String {
        format!(
            "<slider x=\"10\" y=\"10\" width=\"100\" height=\"40\" display=\"s\" {attrs} direction=\"Horizontal\"></slider>"
        )
    }

    fn errors(widgets: &str) -> Vec<String> {
        validate_widgets(&model(widgets), &Names::default())
            .into_iter()
            .filter(|p| p.level == Level::Error)
            .map(|p| p.text())
            .collect()
    }

    #[test]
    fn a_good_slider_has_no_problems() {
        let e = errors(&slider(
            "variable=\"s\" min=\"0\" max=\"10\" step=\"1\" default=\"5\"",
        ));
        assert!(e.is_empty(), "{e:?}");
    }

    #[test]
    fn a_slider_with_no_variable_is_an_error_that_names_it() {
        let e = errors(&slider("min=\"0\" max=\"10\" step=\"1\" default=\"5\""));
        assert!(
            e.iter()
                .any(|m| m.starts_with("slider \"s\" (widget 1)") && m.contains("no variable")),
            "{e:?}"
        );
    }

    #[test]
    fn a_non_numeric_limit_is_an_error_unless_the_model_defines_it() {
        let w = slider("variable=\"s\" min=\"0\" max=\"four\" step=\"1\" default=\"1\"");
        let e = errors(&w);
        assert!(
            e.iter().any(|m| m.contains("max=\"four\" is not a number")),
            "{e:?}"
        );
        let names = Names {
            names: vec!["four".into()],
            unknown: false,
        };
        assert!(
            validate_widgets(&model(&w), &names)
                .iter()
                .all(|p| p.level != Level::Error)
        );
        // An expression is the compiler's to check.
        let expr = slider("variable=\"s\" min=\"0\" max=\"2 * a\" step=\"1\" default=\"1\"");
        assert!(errors(&expr).is_empty());
    }

    #[test]
    fn limits_value_and_step_are_ordered() {
        let e = errors(&slider(
            "variable=\"s\" min=\"10\" max=\"0\" step=\"1\" default=\"5\"",
        ));
        assert!(
            e.iter()
                .any(|m| m.contains("min (10) is greater than max (0)")),
            "{e:?}"
        );
        let e = errors(&slider(
            "variable=\"s\" min=\"0\" max=\"10\" step=\"1\" default=\"50\"",
        ));
        assert!(
            e.iter()
                .any(|m| m.contains("value 50 is outside min 0 to max 10")),
            "{e:?}"
        );
        let e = errors(&slider(
            "variable=\"s\" min=\"0\" max=\"10\" step=\"0\" default=\"5\"",
        ));
        assert!(
            e.iter()
                .any(|m| m.contains("step (0) must be greater than 0")),
            "{e:?}"
        );
    }

    #[test]
    fn two_widgets_for_one_variable_is_an_error() {
        let w = format!(
            "{}\n{}",
            slider("variable=\"s\" min=\"0\" max=\"10\" step=\"1\" default=\"5\""),
            "<switch x=\"10\" y=\"60\" height=\"40\" width=\"100\" on=\"false\" variable=\"S\" display=\"S\"></switch>"
        );
        let e = errors(&w);
        assert!(
            e.iter().any(|m| m.starts_with("switch \"S\" (widget 2)")
                && m.contains("already defined by slider \"s\" (widget 1)")),
            "{e:?}"
        );
    }

    #[test]
    fn a_chooser_needs_choices_and_a_current_one_that_exists() {
        let none = "<chooser x=\"1\" y=\"1\" height=\"40\" width=\"100\" display=\"c\" variable=\"c\" current=\"0\"></chooser>";
        assert!(errors(none).iter().any(|m| m.contains("has no choices")));
        let past = "<chooser x=\"1\" y=\"1\" height=\"40\" width=\"100\" display=\"c\" variable=\"c\" current=\"3\"><choice type=\"string\" value=\"a\"></choice></chooser>";
        assert!(
            errors(past)
                .iter()
                .any(|m| m.contains("past the last of its 1 choices"))
        );
    }

    #[test]
    fn an_input_box_checks_its_type_and_value() {
        let bad = "<input x=\"1\" y=\"1\" height=\"40\" width=\"100\" display=\"i\" variable=\"i\" type=\"number\">abc</input>";
        assert!(errors(bad).iter().any(|m| m.contains("is not a number")));
        let kind = "<input x=\"1\" y=\"1\" height=\"40\" width=\"100\" display=\"i\" variable=\"i\" type=\"widget\">1</input>";
        assert!(
            errors(kind)
                .iter()
                .any(|m| m.contains("type=\"widget\" is unknown"))
        );
    }

    #[test]
    fn plots_need_names_ranges_and_something_to_draw() {
        let plot = |name: &str, extra: &str| {
            format!(
                "<plot x=\"1\" y=\"1\" height=\"100\" width=\"100\" display=\"{name}\" xMin=\"0\" xMax=\"10\" yMin=\"0\" yMax=\"10\" autoPlotX=\"true\" autoPlotY=\"true\" legend=\"false\">{extra}</plot>"
            )
        };
        let pen = "<pen display=\"p\" interval=\"1.0\" mode=\"0\" color=\"-16777216\" legend=\"true\"><setup></setup><update></update></pen>";
        let none = plot("trees", "");
        let p = validate_widgets(&model(&none), &Names::default());
        assert!(
            p.iter()
                .any(|p| p.level == Level::Warning && p.message.contains("no pens"))
        );
        let idle = plot("trees", pen);
        let p = validate_widgets(&model(&idle), &Names::default());
        assert!(
            p.iter()
                .any(|p| p.message.contains("pen \"p\" has no update command"))
        );
        let two = format!("{}\n{}", plot("trees", pen), plot("Trees", pen));
        assert!(
            errors(&two)
                .iter()
                .any(|m| m.contains("same name as plot \"trees\""))
        );
        let flat = format!(
            "<plot x=\"1\" y=\"1\" height=\"100\" width=\"100\" display=\"t\" xMin=\"5\" xMax=\"5\" yMin=\"0\" yMax=\"10\" autoPlotX=\"true\" autoPlotY=\"true\" legend=\"false\">{pen}</plot>"
        );
        assert!(
            errors(&flat)
                .iter()
                .any(|m| m.contains("x min (5) must be less than x max (5)"))
        );
    }

    #[test]
    fn widget_code_is_listed_as_procedures_to_compile() {
        let w = format!(
            "<monitor x=\"1\" y=\"1\" height=\"40\" width=\"100\" display=\"m\" precision=\"3\" fontSize=\"11\">count nothing-here</monitor>\n{}",
            slider("variable=\"s\" min=\"0\" max=\"limit\" step=\"1\" default=\"1\"")
        );
        let f = model(&w);
        let code = widget_code(&f);
        assert_eq!(code.len(), 2);
        assert!(
            code[0]
                .procedure
                .contains("report (\ncount nothing-here\n)")
        );
        let found = check_widget_code(&f, "globals [ a ]", |src| {
            src.contains("nothing-here")
                .then(|| "Nothing named NOTHING-HERE".to_string())
        });
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].text(),
            "monitor \"m\" (widget 1): reporter does not compile: Nothing named NOTHING-HERE"
        );
    }
}
