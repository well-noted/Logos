//! A typed view of the `<widgets>` section, read from the element tree.
//!
//! Reading is tolerant: a missing or unreadable attribute takes the value NetLogo 7.0.4 would
//! show for a new widget and is listed in [`Widget::problems`], and an element Logos doesn't
//! know becomes [`WidgetData::Unknown`], so every widget in a file is listed and none is lost.
//! Writes go through [`Nlogox::set_attribute`] and [`Nlogox::set_text`], which replace only the
//! bytes they change.

use crate::{EditError, Element, Nlogox};

/// One widget, with its index in the `<widgets>` section.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct Widget {
    pub index: usize,
    /// The element name as written (`slider`, `view`, ...).
    pub element: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// `sizeVersion="0"`: a widget converted from a model saved before NetLogo 6.4 that keeps
    /// its old size.
    pub old_size: bool,
    /// The label NetLogo shows, when the file sets one.
    pub display: Option<String>,
    /// The label of a slider or chooser that only Logos shows (a `; @widget-label` line in the
    /// code); NetLogo shows the variable's name.
    pub label: Option<String>,
    /// The color of a slider, switch, chooser or input box (a `; @widget-color` line in the
    /// code), as [`crate::colors::normalize`] writes it: a NetLogo color name, a NetLogo color
    /// number, or `#rrggbb`.
    pub color: Option<String>,
    pub data: WidgetData,
    /// Attributes that were missing or unreadable, with the value used instead.
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub enum AgentKind {
    Observer,
    Turtle,
    Patch,
    Link,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct Pen {
    pub display: String,
    pub interval: f64,
    /// 0 line, 1 bar, 2 point.
    pub mode: i32,
    /// NetLogo stores colors as Java ARGB integers.
    pub color: i32,
    pub legend: bool,
    pub setup: String,
    pub update: String,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct Choice {
    /// `string`, `double`, `boolean` or `list`.
    pub kind: String,
    /// The value as NetLogo code, ready to put after `set <variable>`: strings are quoted.
    pub code: String,
    /// The value as the chooser shows it.
    pub label: String,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(
    feature = "serde",
    serde(
        tag = "kind",
        rename_all = "camelCase",
        rename_all_fields = "camelCase"
    )
)]
pub enum WidgetData {
    View {
        min_pxcor: i32,
        max_pxcor: i32,
        min_pycor: i32,
        max_pycor: i32,
        patch_size: f64,
        wrap_x: bool,
        wrap_y: bool,
        font_size: i32,
        /// 0 continuous, 1 on ticks.
        update_mode: i32,
        show_tick_counter: bool,
        tick_counter_label: Option<String>,
        frame_rate: f64,
    },
    Button {
        source: String,
        forever: bool,
        agent_kind: AgentKind,
        action_key: Option<char>,
        disable_until_ticks: bool,
    },
    Slider {
        variable: String,
        /// Minimum, maximum and step are reporters in NetLogo, kept as written.
        min: String,
        max: String,
        step: String,
        value: f64,
        units: Option<String>,
        vertical: bool,
    },
    Switch {
        variable: String,
        on: bool,
    },
    Chooser {
        variable: String,
        choices: Vec<Choice>,
        current: usize,
    },
    Input {
        variable: String,
        /// `number`, `color`, `string`, `reporter` or `command`.
        input_type: String,
        value: String,
        multiline: bool,
    },
    Monitor {
        source: String,
        precision: i32,
        font_size: i32,
        units: Option<String>,
    },
    Plot {
        x_axis: Option<String>,
        y_axis: Option<String>,
        x_min: f64,
        x_max: f64,
        y_min: f64,
        y_max: f64,
        auto_plot_x: bool,
        auto_plot_y: bool,
        legend: bool,
        setup: String,
        update: String,
        pens: Vec<Pen>,
    },
    Output {
        font_size: i32,
    },
    Note {
        text: String,
        font_size: i32,
        markdown: bool,
        text_color_light: Option<i32>,
        text_color_dark: Option<i32>,
        background_light: Option<i32>,
        background_dark: Option<i32>,
    },
    /// An element NetLogo 7.0.4 doesn't read either (`view3d` and anything newer).
    Unknown,
}

impl WidgetData {
    /// The global variable the widget defines, for sliders, switches, choosers and input boxes.
    pub fn variable(&self) -> Option<&str> {
        match self {
            WidgetData::Slider { variable, .. }
            | WidgetData::Switch { variable, .. }
            | WidgetData::Chooser { variable, .. }
            | WidgetData::Input { variable, .. } => Some(variable),
            _ => None,
        }
    }
}

/// Reads attributes of one element, collecting problems.
struct Reader<'a> {
    file: &'a Nlogox,
    element: &'a Element,
    problems: Vec<String>,
}

impl Reader<'_> {
    fn opt(&self, name: &str) -> Option<String> {
        self.file.attribute_value(self.element, name)
    }

    fn string(&mut self, name: &str, default: &str) -> String {
        self.opt(name).unwrap_or_else(|| {
            self.problems
                .push(format!("missing {name}; using \"{default}\""));
            default.to_string()
        })
    }

    fn int(&mut self, name: &str, default: i32) -> i32 {
        match self.opt(name) {
            Some(v) => v.trim().parse().unwrap_or_else(|_| {
                self.problems
                    .push(format!("{name}=\"{v}\" is not an integer; using {default}"));
                default
            }),
            None => {
                self.problems
                    .push(format!("missing {name}; using {default}"));
                default
            }
        }
    }

    fn opt_int(&mut self, name: &str) -> Option<i32> {
        let v = self.opt(name)?;
        match v.trim().parse() {
            Ok(n) => Some(n),
            Err(_) => {
                self.problems
                    .push(format!("{name}=\"{v}\" is not an integer; ignored"));
                None
            }
        }
    }

    fn float(&mut self, name: &str, default: f64) -> f64 {
        match self.opt(name) {
            Some(v) => v.trim().parse().unwrap_or_else(|_| {
                self.problems
                    .push(format!("{name}=\"{v}\" is not a number; using {default}"));
                default
            }),
            None => {
                self.problems
                    .push(format!("missing {name}; using {default}"));
                default
            }
        }
    }

    fn boolean(&mut self, name: &str, default: bool) -> bool {
        match self.opt(name).as_deref() {
            Some("true") => true,
            Some("false") => false,
            Some(v) => {
                self.problems.push(format!(
                    "{name}=\"{v}\" is not true or false; using {default}"
                ));
                default
            }
            None => {
                self.problems
                    .push(format!("missing {name}; using {default}"));
                default
            }
        }
    }

    fn text_of(&mut self, e: &Element) -> String {
        self.file.element_text(e).unwrap_or_else(|err| {
            self.problems
                .push(format!("<{}> text can't be read: {err}", e.name));
            String::new()
        })
    }

    fn child_text(&mut self, e: &Element, name: &str) -> String {
        match e.child(name) {
            Some(c) => self.text_of(c),
            None => String::new(),
        }
    }
}

/// Quotes a string as a NetLogo string literal.
pub fn netlogo_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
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

fn read_widget(
    file: &Nlogox,
    index: usize,
    e: &Element,
    labels: &[(String, String)],
    colors: &[(String, String)],
) -> Widget {
    let mut r = Reader {
        file,
        element: e,
        problems: Vec::new(),
    };
    let x = r.int("x", 0);
    let y = r.int("y", 0);
    let width = r.int("width", 0);
    let height = r.int("height", 0);
    let old_size = r.opt("sizeVersion").as_deref() == Some("0");
    let display = r.opt("display");
    let data = match e.name.as_str() {
        "view" => WidgetData::View {
            min_pxcor: r.int("minPxcor", -16),
            max_pxcor: r.int("maxPxcor", 16),
            min_pycor: r.int("minPycor", -16),
            max_pycor: r.int("maxPycor", 16),
            patch_size: r.float("patchSize", 13.0),
            wrap_x: r.boolean("wrappingAllowedX", true),
            wrap_y: r.boolean("wrappingAllowedY", true),
            font_size: r.int("fontSize", 10),
            update_mode: r.int("updateMode", 1),
            show_tick_counter: r.boolean("showTickCounter", true),
            tick_counter_label: r.opt("tickCounterLabel"),
            frame_rate: r.float("frameRate", 30.0),
        },
        "button" => {
            let agent_kind = match r.opt("kind").as_deref() {
                Some("Observer") | None => AgentKind::Observer,
                Some("Turtle") => AgentKind::Turtle,
                Some("Patch") => AgentKind::Patch,
                Some("Link") => AgentKind::Link,
                Some(other) => {
                    r.problems
                        .push(format!("kind=\"{other}\" is unknown; using Observer"));
                    AgentKind::Observer
                }
            };
            WidgetData::Button {
                source: r.text_of(e),
                forever: r.boolean("forever", false),
                agent_kind,
                action_key: r.opt("actionKey").and_then(|k| k.chars().next()),
                disable_until_ticks: r.boolean("disableUntilTicks", false),
            }
        }
        "slider" => WidgetData::Slider {
            variable: r.string("variable", ""),
            min: r.string("min", "0"),
            max: r.string("max", "100"),
            step: r.string("step", "1"),
            value: r.float("default", 50.0),
            units: r.opt("units"),
            vertical: r.opt("direction").as_deref() == Some("Vertical"),
        },
        "switch" => WidgetData::Switch {
            variable: r.string("variable", ""),
            on: r.boolean("on", false),
        },
        "chooser" => {
            let choices = e
                .elements()
                .filter(|c| c.name == "choice")
                .map(|c| {
                    let kind = file
                        .attribute_value(c, "type")
                        .unwrap_or_else(|| "string".into());
                    let value = file.attribute_value(c, "value").unwrap_or_default();
                    match kind.as_str() {
                        "string" => Choice {
                            code: netlogo_string(&value),
                            label: value,
                            kind,
                        },
                        "list" => {
                            let text = r.text_of(c);
                            Choice {
                                code: text.clone(),
                                label: text,
                                kind,
                            }
                        }
                        _ => Choice {
                            code: value.clone(),
                            label: value,
                            kind,
                        },
                    }
                })
                .collect();
            WidgetData::Chooser {
                variable: r.string("variable", ""),
                choices,
                current: r.int("current", 0).max(0) as usize,
            }
        }
        "input" => WidgetData::Input {
            variable: r.string("variable", ""),
            input_type: r.string("type", "string"),
            value: file.element_text(e).unwrap_or_default(),
            multiline: r.opt("multiline").as_deref() == Some("true"),
        },
        "monitor" => WidgetData::Monitor {
            source: r.text_of(e),
            precision: r.int("precision", 17),
            font_size: r.int("fontSize", 11),
            units: r.opt("units"),
        },
        "plot" => {
            let pens = e
                .elements()
                .filter(|p| p.name == "pen")
                .map(|p| {
                    let mut pr = Reader {
                        file,
                        element: p,
                        problems: Vec::new(),
                    };
                    let pen = Pen {
                        display: pr.string("display", "default"),
                        interval: pr.float("interval", 1.0),
                        mode: pr.int("mode", 0),
                        color: pr.int("color", -16777216),
                        legend: pr.boolean("legend", true),
                        setup: pr.child_text(p, "setup"),
                        update: pr.child_text(p, "update"),
                    };
                    r.problems
                        .extend(pr.problems.into_iter().map(|m| format!("pen: {m}")));
                    pen
                })
                .collect();
            WidgetData::Plot {
                x_axis: r.opt("xAxis"),
                y_axis: r.opt("yAxis"),
                x_min: r.float("xMin", 0.0),
                x_max: r.float("xMax", 10.0),
                y_min: r.float("yMin", 0.0),
                y_max: r.float("yMax", 10.0),
                auto_plot_x: r.boolean("autoPlotX", true),
                auto_plot_y: r.boolean("autoPlotY", true),
                legend: r.boolean("legend", false),
                setup: r.child_text(e, "setup"),
                update: r.child_text(e, "update"),
                pens,
            }
        }
        "output" => WidgetData::Output {
            font_size: r.int("fontSize", 12),
        },
        "note" => WidgetData::Note {
            text: r.text_of(e),
            font_size: r.int("fontSize", 12),
            markdown: r.opt("markdown").as_deref() == Some("true"),
            text_color_light: r.opt_int("textColorLight"),
            text_color_dark: r.opt_int("textColorDark"),
            background_light: r.opt_int("backgroundLight"),
            background_dark: r.opt_int("backgroundDark"),
        },
        _ => WidgetData::Unknown,
    };
    if crate::labels::NAMED_BY_LABEL.contains(&e.name.as_str())
        && let (Some(label), Some(variable)) = (&display, data.variable())
        && !crate::labels::same_name(label, variable)
    {
        r.problems.push(format!(
            "label \"{label}\" differs from variable \"{variable}\"; NetLogo 7.0.4 names the {} by its label",
            e.name
        ));
    }
    let logos_label = data
        .variable()
        .filter(|_| crate::labels::NAMED_BY_LABEL.contains(&e.name.as_str()))
        .and_then(|v| labels.iter().find(|(o, _)| crate::labels::same_name(o, v)))
        .map(|(_, l)| l.clone());
    let logos_color = data
        .variable()
        .filter(|_| crate::colors::COLORED.contains(&e.name.as_str()))
        .and_then(|v| colors.iter().find(|(o, _)| crate::labels::same_name(o, v)))
        .map(|(_, c)| c.clone());
    Widget {
        index,
        element: e.name.clone(),
        x,
        y,
        width,
        height,
        old_size,
        display,
        label: logos_label,
        color: logos_color,
        data,
        problems: r.problems,
    }
}

/// Formats a number the way NetLogo writes slider values (`34.0`, `0.155`).
fn format_double(v: f64) -> String {
    if v.is_finite() && v == v.trunc() && v.abs() < 1e15 {
        format!("{v:.1}")
    } else {
        format!("{v}")
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum WidgetEditError {
    #[error("no widget {0}")]
    NoSuchWidget(usize),
    #[error("widget {index} is a {element}, which has no {what}")]
    WrongKind {
        index: usize,
        element: String,
        what: &'static str,
    },
    #[error("choice {choice} is out of range for widget {index}")]
    NoSuchChoice { index: usize, choice: usize },
    #[error("widget {index} has no part {part}")]
    NoSuchPart { index: usize, part: String },
    #[error(
        "NetLogo 7.0.4 names a {element} by its label, so widget {index}'s `display` in the file must be \"{variable}\" (it was given \"{label}\"); add the widget with its variable as `display`, then set its Logos label"
    )]
    LabelIsVariable {
        index: usize,
        element: String,
        variable: String,
        label: String,
    },
    #[error(transparent)]
    BadColor(#[from] crate::colors::BadColor),
    #[error("pen {name}: {why}")]
    BadPenValue { name: String, why: String },
    #[error("the world must contain the origin and patches must have a positive size")]
    InvalidWorld,
    #[error(transparent)]
    Edit(#[from] EditError),
    #[error(transparent)]
    Decode(#[from] crate::text::DecodeError),
}

impl Nlogox {
    /// Every widget in the `<widgets>` section, in file order.
    pub fn typed_widgets(&self) -> Vec<Widget> {
        let labels = self.widget_labels();
        let colors = self.widget_colors();
        self.widgets()
            .into_iter()
            .enumerate()
            .map(|(i, e)| read_widget(self, i, e, &labels, &colors))
            .collect()
    }

    /// The widgets of the HubNet client's interface (the `<hubNetClient>` section), in file
    /// order; none when the model has no client interface.
    pub fn hubnet_client_widgets(&self) -> Vec<Widget> {
        self.section("hubNetClient")
            .map(|s| {
                s.elements()
                    .enumerate()
                    .map(|(i, e)| read_widget(self, i, e, &[], &[]))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// One widget.
    pub fn typed_widget(&self, index: usize) -> Option<Widget> {
        let labels = self.widget_labels();
        let colors = self.widget_colors();
        self.widgets()
            .get(index)
            .map(|e| read_widget(self, index, e, &labels, &colors))
    }

    fn widget_element_path(&self, index: usize) -> Result<Vec<usize>, WidgetEditError> {
        self.widget_path(index)
            .ok_or(WidgetEditError::NoSuchWidget(index))
    }

    /// Moves and resizes a widget.
    pub fn set_widget_bounds(
        &mut self,
        index: usize,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> Result<(), WidgetEditError> {
        let path = self.widget_element_path(index)?;
        for (name, value) in [("x", x), ("y", y), ("width", width), ("height", height)] {
            self.set_attribute(&path, name, &value.to_string())?;
        }
        Ok(())
    }

    /// Stores a widget's current value, as NetLogo does when it saves a model: a slider's
    /// `default`, a switch's `on`, a chooser's `current`, an input box's text.
    pub fn set_widget_value(
        &mut self,
        index: usize,
        value: &WidgetValue,
    ) -> Result<(), WidgetEditError> {
        let w = self
            .typed_widget(index)
            .ok_or(WidgetEditError::NoSuchWidget(index))?;
        let path = self.widget_element_path(index)?;
        let wrong = |what| WidgetEditError::WrongKind {
            index,
            element: w.element.clone(),
            what,
        };
        match (&w.data, value) {
            (WidgetData::Slider { .. }, WidgetValue::Number(v)) => {
                self.set_attribute(&path, "default", &format_double(*v))?
            }
            (WidgetData::Switch { .. }, WidgetValue::Bool(on)) => {
                self.set_attribute(&path, "on", if *on { "true" } else { "false" })?
            }
            (WidgetData::Chooser { choices, .. }, WidgetValue::Choice(i)) => {
                if *i >= choices.len() {
                    return Err(WidgetEditError::NoSuchChoice { index, choice: *i });
                }
                self.set_attribute(&path, "current", &i.to_string())?
            }
            (WidgetData::Input { .. }, WidgetValue::Text(t)) => self.set_text(&path, t)?,
            (_, WidgetValue::Number(_)) => return Err(wrong("number value")),
            (_, WidgetValue::Bool(_)) => return Err(wrong("on/off value")),
            (_, WidgetValue::Choice(_)) => return Err(wrong("choice")),
            (_, WidgetValue::Text(_)) => return Err(wrong("text value")),
        }
        Ok(())
    }
}

/// The XML of a new widget of `kind` at (x, y), with the sizes and defaults Logos uses for new
/// widgets. `name` is the variable for sliders, switches, choosers and input boxes, and the
/// commands or reporter for buttons and monitors. Attributes are in the order NetLogo 7.0.4
/// writes them in the files it saves.
pub fn new_widget_xml(kind: &str, x: i32, y: i32, name: &str) -> Option<String> {
    let a = |s: &str| crate::text::encode_attribute(s, b'"');
    let t = |s: &str| crate::text::encode_content(s, "\n");
    Some(match kind {
        "button" => format!(
            r#"<button x="{x}" y="{y}" height="40" disableUntilTicks="false" forever="false" kind="Observer" width="90">{}</button>"#,
            t(name)
        ),
        "slider" => format!(
            r#"<slider x="{x}" step="1" y="{y}" max="100" width="170" display="{n}" height="50" min="0" direction="Horizontal" default="50.0" variable="{n}"></slider>"#,
            n = a(name)
        ),
        "switch" => format!(
            r#"<switch x="{x}" y="{y}" height="40" on="false" variable="{n}" width="150" display="{n}"></switch>"#,
            n = a(name)
        ),
        "chooser" => format!(
            r#"<chooser x="{x}" y="{y}" height="60" variable="{n}" current="0" width="150" display="{n}">
  <choice type="string" value="first"></choice>
  <choice type="string" value="second"></choice>
</chooser>"#,
            n = a(name)
        ),
        "input" => format!(
            r#"<input x="{x}" y="{y}" height="60" variable="{n}" multiline="false" width="170" type="string"></input>"#,
            n = a(name)
        ),
        "monitor" => format!(
            r#"<monitor x="{x}" precision="17" y="{y}" height="60" fontSize="11" width="100">{}</monitor>"#,
            t(name)
        ),
        "plot" => format!(
            r#"<plot x="{x}" autoPlotX="true" yMax="10.0" autoPlotY="true" y="{y}" xMin="0.0" height="160" legend="false" xMax="10.0" yMin="0.0" width="230" display="{n}">
  <setup></setup>
  <update></update>
  <pen interval="1.0" mode="0" display="default" color="-16777216" legend="true">
    <setup></setup>
    <update></update>
  </pen>
</plot>"#,
            n = a(name)
        ),
        "output" => {
            format!(r#"<output x="{x}" y="{y}" height="120" fontSize="12" width="250"></output>"#)
        }
        "note" => format!(
            r#"<note x="{x}" y="{y}" height="40" fontSize="12" width="150" markdown="false">{}</note>"#,
            t(name)
        ),
        _ => return None,
    })
}

impl Nlogox {
    /// Adds a widget at the end of the `<widgets>` section and returns its index. A slider or
    /// chooser whose label differs from its variable is refused (see [`crate::labels`]).
    pub fn add_widget(&mut self, xml: &str) -> Result<usize, WidgetEditError> {
        let path = self
            .section_path("widgets")
            .ok_or(EditError::NoSection("widgets".into()))?;
        let mut trial = self.clone();
        trial.insert_element(&path, None, xml)?;
        let index = trial.widgets().len() - 1;
        if let Some(m) = trial.label_mismatch_at(index) {
            return Err(WidgetEditError::LabelIsVariable {
                index,
                element: m.element,
                variable: m.variable,
                label: m.label,
            });
        }
        *self = trial;
        Ok(index)
    }

    /// Removes a widget.
    pub fn delete_widget(&mut self, index: usize) -> Result<(), WidgetEditError> {
        let path = self.widget_element_path(index)?;
        // A slider's or chooser's Logos label goes with it.
        self.move_label(index, None)?;
        // And any widget's color line.
        self.move_color(index, None)?;
        self.remove_element(&path)?;
        Ok(())
    }

    /// Sets one attribute of a widget, as written in the file (`display`, `min`, `forever`).
    ///
    /// For a slider or chooser the file's `display` is its variable ([`crate::labels`]): setting
    /// `variable` sets `display` with it (unless it already differed, which is left for the user's
    /// repair) and moves the widget's Logos label to the new name, and setting `display` sets the
    /// Logos-only label (a comment line in the code) and leaves the file's `display` as it is.
    pub fn set_widget_attribute(
        &mut self,
        index: usize,
        name: &str,
        value: &str,
    ) -> Result<(), WidgetEditError> {
        let path = self.widget_element_path(index)?;
        // A widget's color is a line in the code, not an attribute (crate::colors).
        if name == crate::colors::LOGOS_COLOR_ATTRIBUTE {
            return self.set_widget_color(index, Some(value));
        }
        if name == "variable" {
            self.move_color(index, Some(value))?;
        }
        let named = self.widgets().get(index).and_then(|e| {
            crate::labels::NAMED_BY_LABEL
                .contains(&e.name.as_str())
                .then(|| {
                    (
                        self.attribute_value(e, "variable"),
                        self.attribute_value(e, "display"),
                    )
                })
        });
        if let Some((Some(variable), display)) = named {
            match name {
                "display" => {
                    self.set_widget_label(index, Some(value))?;
                    return Ok(());
                }
                "variable" => {
                    self.move_label(index, Some(value))?;
                    self.set_attribute(&path, "variable", value)?;
                    // The file's display follows the variable, unless it already differed: that
                    // is the user's to repair (the old text kept as the Logos label), not
                    // rewritten here.
                    if display
                        .as_deref()
                        .is_none_or(|d| crate::labels::same_name(d, &variable))
                    {
                        self.set_attribute(&path, "display", value)?;
                    }
                    return Ok(());
                }
                _ => {}
            }
        }
        self.set_attribute(&path, name, value)?;
        Ok(())
    }

    /// Sets the text of a widget: a button's commands, a monitor's reporter, a note's text.
    pub fn set_widget_text(&mut self, index: usize, text: &str) -> Result<(), WidgetEditError> {
        let path = self.widget_element_path(index)?;
        self.set_text(&path, text)?;
        Ok(())
    }

    /// Sets the text of a part inside a widget, named by a path of element names separated by
    /// `/`, each optionally followed by `.n` for the n-th element of that name (from 0): a
    /// plot's `setup` or `update`, or `pen.1/update` for the second pen's update commands.
    pub fn set_widget_part(
        &mut self,
        index: usize,
        part: &str,
        text: &str,
    ) -> Result<(), WidgetEditError> {
        let mut path = self.widget_element_path(index)?;
        let missing = || WidgetEditError::NoSuchPart {
            index,
            part: part.to_string(),
        };
        for step in part.split('/') {
            let (name, nth) = match step.split_once('.') {
                Some((n, k)) => (n, k.parse::<usize>().map_err(|_| missing())?),
                None => (step, 0),
            };
            let e = self.root.at(&path).ok_or_else(missing)?;
            let i = e
                .elements()
                .enumerate()
                .filter(|(_, c)| c.name == name)
                .nth(nth)
                .map(|(i, _)| i)
                .ok_or_else(missing)?;
            path.push(i);
        }
        self.set_text(&path, text)?;
        Ok(())
    }

    /// The path of the `n`-th `<pen>` of the plot widget at `index`.
    fn pen_element_path(&self, index: usize, pen: usize) -> Result<Vec<usize>, WidgetEditError> {
        let mut path = self.widget_element_path(index)?;
        let e = self
            .root
            .at(&path)
            .ok_or(WidgetEditError::NoSuchWidget(index))?;
        if e.name != "plot" {
            return Err(WidgetEditError::WrongKind {
                index,
                element: e.name.clone(),
                what: "pen",
            });
        }
        let i = e
            .elements()
            .enumerate()
            .filter(|(_, c)| c.name == "pen")
            .nth(pen)
            .map(|(i, _)| i)
            .ok_or_else(|| WidgetEditError::NoSuchPart {
                index,
                part: format!("pen.{pen}"),
            })?;
        path.push(i);
        Ok(path)
    }

    /// The display names of the pens of the plot at `index`, other than pen `except`.
    fn other_pen_names(&self, index: usize, except: Option<usize>) -> Vec<String> {
        let Some(e) = self.widgets().get(index).copied() else {
            return Vec::new();
        };
        e.elements()
            .filter(|c| c.name == "pen")
            .enumerate()
            .filter(|(i, _)| Some(*i) != except)
            .filter_map(|(_, c)| self.attribute_value(c, "display"))
            .collect()
    }

    /// Adds a pen to the plot at `index`, as NetLogo's plot dialog does: a line pen of interval
    /// 1.0 that shows in the legend, with empty setup and update commands, after the plot's
    /// other pens. `display` must be a name no other pen of the plot has (NetLogo looks pens up
    /// by name, ignoring case). Returns the new pen's index.
    pub fn add_pen(
        &mut self,
        index: usize,
        display: &str,
        color: i32,
    ) -> Result<usize, WidgetEditError> {
        let path = self.widget_element_path(index)?;
        if self.root.at(&path).is_some_and(|e| e.name != "plot") {
            return Err(WidgetEditError::WrongKind {
                index,
                element: self
                    .root
                    .at(&path)
                    .map(|e| e.name.clone())
                    .unwrap_or_default(),
                what: "pen",
            });
        }
        check_pen_name(display, &self.other_pen_names(index, None))?;
        let xml = format!(
            "<pen interval=\"1.0\" mode=\"0\" display=\"{}\" color=\"{color}\" legend=\"true\">\n  <setup></setup>\n  <update></update>\n</pen>",
            crate::text::encode_attribute(display, b'"')
        );
        self.insert_element(&path, None, &xml)?;
        Ok(self.other_pen_names(index, None).len() - 1)
    }

    /// Removes pen `pen` of the plot at `index`.
    pub fn delete_pen(&mut self, index: usize, pen: usize) -> Result<(), WidgetEditError> {
        let path = self.pen_element_path(index, pen)?;
        self.remove_element(&path)?;
        Ok(())
    }

    /// Sets one attribute of a pen: `display` (a name no other pen of the plot has), `interval`
    /// (a number above 0), `mode` (0 line, 1 bar, 2 point), `color` (a NetLogo ARGB integer) or
    /// `legend` (`true` or `false`). Values are written the way NetLogo writes them.
    pub fn set_pen_attribute(
        &mut self,
        index: usize,
        pen: usize,
        name: &str,
        value: &str,
    ) -> Result<(), WidgetEditError> {
        let path = self.pen_element_path(index, pen)?;
        let bad = |why: &str| WidgetEditError::BadPenValue {
            name: name.to_string(),
            why: why.to_string(),
        };
        let value = match name {
            "display" => {
                check_pen_name(value, &self.other_pen_names(index, Some(pen)))?;
                value.to_string()
            }
            "interval" => {
                let v: f64 = value.trim().parse().map_err(|_| bad("not a number"))?;
                if !v.is_finite() || v <= 0.0 {
                    return Err(bad("must be more than 0"));
                }
                format!("{v:?}")
            }
            "mode" => match value.trim() {
                m @ ("0" | "1" | "2") => m.to_string(),
                _ => return Err(bad("must be 0 (line), 1 (bar) or 2 (point)")),
            },
            "color" => value
                .trim()
                .parse::<i32>()
                .map_err(|_| bad("not a NetLogo color number"))?
                .to_string(),
            "legend" => match value.trim() {
                b @ ("true" | "false") => b.to_string(),
                _ => return Err(bad("must be true or false")),
            },
            _ => return Err(bad("not a pen attribute")),
        };
        self.set_attribute(&path, name, &value)?;
        Ok(())
    }

    /// Sets the world's size and patch size on the view widget at `index`, and resizes the
    /// view to match. The view's width and height keep the difference they had from the
    /// world's size in pixels (its frame), so a model's own frame is kept as it is.
    pub fn set_world(&mut self, index: usize, world: &World) -> Result<(), WidgetEditError> {
        let w = self
            .typed_widget(index)
            .ok_or(WidgetEditError::NoSuchWidget(index))?;
        let WidgetData::View {
            min_pxcor,
            max_pxcor,
            min_pycor,
            max_pycor,
            patch_size,
            ..
        } = w.data
        else {
            return Err(WidgetEditError::WrongKind {
                index,
                element: w.element.clone(),
                what: "world",
            });
        };
        if world.min_pxcor > 0
            || world.max_pxcor < 0
            || world.min_pycor > 0
            || world.max_pycor < 0
            || world.patch_size.is_nan()
            || world.patch_size <= 0.0
        {
            return Err(WidgetEditError::InvalidWorld);
        }
        let px = |lo: i32, hi: i32, ps: f64| f64::from(hi - lo + 1) * ps;
        let frame_x = f64::from(w.width) - px(min_pxcor, max_pxcor, patch_size);
        let frame_y = f64::from(w.height) - px(min_pycor, max_pycor, patch_size);
        let width = (px(world.min_pxcor, world.max_pxcor, world.patch_size) + frame_x).round();
        let height = (px(world.min_pycor, world.max_pycor, world.patch_size) + frame_y).round();
        let path = self.widget_element_path(index)?;
        let ps = if world.patch_size.fract() == 0.0 {
            format!("{:.1}", world.patch_size)
        } else {
            world.patch_size.to_string()
        };
        for (name, value) in [
            ("minPxcor", world.min_pxcor.to_string()),
            ("maxPxcor", world.max_pxcor.to_string()),
            ("minPycor", world.min_pycor.to_string()),
            ("maxPycor", world.max_pycor.to_string()),
            ("patchSize", ps),
            ("width", (width as i64).to_string()),
            ("height", (height as i64).to_string()),
        ] {
            self.set_attribute(&path, name, &value)?;
        }
        Ok(())
    }
}

/// A pen name NetLogo accepts: not empty, and not the name of another pen of the plot (pens
/// are looked up by name, ignoring case).
fn check_pen_name(name: &str, others: &[String]) -> Result<(), WidgetEditError> {
    if name.trim().is_empty() {
        return Err(WidgetEditError::BadPenValue {
            name: "display".into(),
            why: "a pen needs a name".into(),
        });
    }
    if others.iter().any(|o| o.eq_ignore_ascii_case(name)) {
        return Err(WidgetEditError::BadPenValue {
            name: "display".into(),
            why: format!("the plot already has a pen named \"{name}\""),
        });
    }
    Ok(())
}

/// The world's size and patch size, as in NetLogo's Model Settings.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct World {
    pub min_pxcor: i32,
    pub max_pxcor: i32,
    pub min_pycor: i32,
    pub max_pycor: i32,
    pub patch_size: f64,
}

/// A value set from the Interface tab.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(tag = "kind", content = "value", rename_all = "camelCase")
)]
pub enum WidgetValue {
    Number(f64),
    Bool(bool),
    Choice(usize),
    Text(String),
}

#[cfg(test)]
mod tests;
