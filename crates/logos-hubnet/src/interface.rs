//! The client's interface, which the server sends a client that logs in
//! (`HandshakeFromServer`): the activity's name, the widgets of the model's HubNet client
//! interface (its `<hubNetClient>` section), and its turtle and link shapes, as NetLogo's
//! objects (`org.nlogo.core`'s widgets, `org.nlogo.shape`'s shapes), each written with the
//! values NetLogo's server gives it, as recorded
//! (`crates/logos-native-bridge/tests/hubnet.rs`).

use logos_nlogox::widgets::{AgentKind, Choice};
use logos_nlogox::{Element, Nlogox, Node, Widget, WidgetData};

use crate::java::{self, Out, Value};

/// A turtle shape's element, its coordinates in the shape's 300 by 300 box.
#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Polygon { xs: Vec<i32>, ys: Vec<i32> },
    Circle { x: i32, y: i32, diameter: i32 },
    Rectangle { x0: i32, y0: i32, x1: i32, y1: i32 },
    Line { x0: i32, y0: i32, x1: i32, y1: i32 },
}

#[derive(Debug, Clone, PartialEq)]
struct Part {
    piece: Piece,
    /// Java's ARGB.
    color: i32,
    filled: bool,
    marked: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct Shape {
    name: String,
    rotatable: bool,
    editable_color: i32,
    parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq)]
struct LinkLine {
    x: f64,
    visible: bool,
    dashes: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq)]
struct LinkShape {
    name: String,
    curviness: f64,
    lines: Vec<LinkLine>,
    indicator: Option<Shape>,
}

/// What a client gets when it logs in.
#[derive(Debug, Clone, PartialEq)]
pub struct Interface {
    pub activity: String,
    widgets: Vec<Widget>,
    turtle_shapes: Vec<Shape>,
    link_shapes: Vec<LinkShape>,
}

/// A color as a model file writes it (red, green, blue, alpha from the highest byte) as
/// Java's ARGB.
fn argb(file: Option<String>) -> i32 {
    let rgba = file
        .and_then(|v| v.trim().parse::<i64>().ok())
        .unwrap_or(-1920102913) as u32;
    (rgba.rotate_right(8)) as i32
}

fn children(e: &Element) -> impl Iterator<Item = &Element> {
    e.children.iter().filter_map(|n| match n {
        Node::Element(c) => Some(c),
        _ => None,
    })
}

impl Interface {
    /// An interface with no widgets and no shapes, for a model without a file.
    pub fn new(activity: &str) -> Interface {
        Interface {
            activity: activity.to_string(),
            widgets: Vec::new(),
            turtle_shapes: Vec::new(),
            link_shapes: Vec::new(),
        }
    }

    /// The interface of a model's file; `activity` is its name.
    pub fn of(file: &Nlogox, activity: &str) -> Interface {
        let attr = |e: &Element, name: &str| file.attribute_value(e, name);
        let int = |e: &Element, name: &str| -> i32 {
            attr(e, name)
                .and_then(|v| v.trim().parse::<f64>().ok())
                .map_or(0, |v| v as i32)
        };
        let flag = |e: &Element, name: &str| attr(e, name).is_some_and(|v| v.trim() == "true");
        let shape = |s: &Element| -> Shape {
            let parts = children(s)
                .filter_map(|e| {
                    let piece = match e.name.as_str() {
                        "polygon" => {
                            let points: Vec<&Element> =
                                children(e).filter(|p| p.name == "point").collect();
                            Piece::Polygon {
                                xs: points.iter().map(|p| int(p, "x")).collect(),
                                ys: points.iter().map(|p| int(p, "y")).collect(),
                            }
                        }
                        "circle" => Piece::Circle {
                            x: int(e, "x"),
                            y: int(e, "y"),
                            diameter: int(e, "diameter"),
                        },
                        "rectangle" => Piece::Rectangle {
                            x0: int(e, "startX"),
                            y0: int(e, "startY"),
                            x1: int(e, "endX"),
                            y1: int(e, "endY"),
                        },
                        "line" => Piece::Line {
                            x0: int(e, "startX"),
                            y0: int(e, "startY"),
                            x1: int(e, "endX"),
                            y1: int(e, "endY"),
                        },
                        _ => return None,
                    };
                    Some(Part {
                        piece,
                        color: argb(attr(e, "color")),
                        filled: flag(e, "filled"),
                        marked: flag(e, "marked"),
                    })
                })
                .collect();
            Shape {
                name: attr(s, "name").unwrap_or_default(),
                rotatable: flag(s, "rotatable"),
                editable_color: int(s, "editableColorIndex"),
                parts,
            }
        };
        let section = |name: &str| -> Vec<&Element> {
            file.section(name)
                .map(|s| children(s).filter(|c| c.name == "shape").collect())
                .unwrap_or_default()
        };
        let turtle_shapes = section("turtleShapes").into_iter().map(shape).collect();
        let link_shapes = section("linkShapes")
            .into_iter()
            .map(|s| LinkShape {
                name: attr(s, "name").unwrap_or_default(),
                curviness: attr(s, "curviness")
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(0.0),
                lines: children(s)
                    .filter(|c| c.name == "lines")
                    .flat_map(children)
                    .filter(|l| l.name == "line")
                    .map(|l| LinkLine {
                        x: attr(l, "x")
                            .and_then(|v| v.trim().parse().ok())
                            .unwrap_or(0.0),
                        visible: flag(l, "visible"),
                        dashes: children(l)
                            .filter(|d| d.name == "dash")
                            .map(|d| {
                                attr(d, "value")
                                    .and_then(|v| v.trim().parse().ok())
                                    .unwrap_or(0.0)
                            })
                            .collect(),
                    })
                    .collect(),
                indicator: children(s)
                    .filter(|c| c.name == "indicator")
                    .flat_map(children)
                    .find(|c| c.name == "shape")
                    .map(shape),
            })
            .collect();
        Interface {
            activity: activity.to_string(),
            widgets: file
                .hubnet_client_widgets()
                .into_iter()
                .filter(|w| !matches!(w.data, WidgetData::Unknown))
                .collect(),
            turtle_shapes,
            link_shapes,
        }
    }

    /// Whether a widget of the client's interface takes values the server sends with this
    /// tag, its label: a slider, switch, chooser, input box, monitor or plot, not the view, a
    /// button or a note (NetLogo's answers, `crates/logos-native-bridge/tests/hubnet.rs`).
    pub fn takes_tag(&self, tag: &str) -> bool {
        self.widgets.iter().any(|w| {
            !matches!(
                w.data,
                WidgetData::View { .. } | WidgetData::Button { .. } | WidgetData::Note { .. }
            ) && tag_of(w).as_deref() == Some(tag)
        })
    }

    /// Whether the client's interface has a view.
    pub fn has_view(&self) -> bool {
        self.widgets
            .iter()
            .any(|w| matches!(w.data, WidgetData::View { .. }))
    }

    /// The `HandshakeFromServer` message.
    pub(crate) fn write(&self, out: &mut Out) {
        out.object(&java::HANDSHAKE_SERVER);
        out.string(&self.activity);
        out.object(&java::COMPUTER_INTERFACE);
        // The choosers' choices, by tag.
        let choosers: Vec<(String, &Vec<Choice>)> = self
            .widgets
            .iter()
            .filter_map(|w| match &w.data {
                WidgetData::Chooser { choices, .. } => tag_of(w).map(|t| (t, choices)),
                _ => None,
            })
            .collect();
        out.hash_map(choosers.len(), |o, i| {
            o.string(&choosers[i].0);
            let values: Vec<Value> = choosers[i].1.iter().map(choice_value).collect();
            o.logo_value(&Value::List(values));
        });
        let mut recolorable = None;
        out.list(self.link_shapes.len(), |o, i| {
            write_link_shape(o, &self.link_shapes[i], &mut recolorable)
        });
        out.list(self.turtle_shapes.len(), |o, i| {
            write_shape(o, &self.turtle_shapes[i], &mut recolorable)
        });
        out.list(self.widgets.len(), |o, i| write_widget(o, &self.widgets[i]));
    }
}

/// The tag a widget answers to: its label.
fn tag_of(w: &Widget) -> Option<String> {
    match &w.data {
        WidgetData::View { .. } => Some("View".into()),
        data => w
            .display
            .clone()
            .or_else(|| data.variable().map(String::from)),
    }
}

/// A chooser's choice as NetLogo's value.
fn choice_value(c: &Choice) -> Value {
    match c.kind.as_str() {
        "double" => Value::Number(c.code.trim().parse().unwrap_or(0.0)),
        "boolean" => Value::Boolean(c.code.trim() == "true"),
        "list" => literal(&c.code).unwrap_or(Value::List(Vec::new())),
        _ => Value::String(c.label.clone()),
    }
}

/// A NetLogo literal list, number, string or boolean, as a chooser's list choice is written.
fn literal(code: &str) -> Option<Value> {
    fn value(s: &mut std::iter::Peekable<std::str::Chars>) -> Option<Value> {
        while s.peek().is_some_and(|c| c.is_whitespace()) {
            s.next();
        }
        match s.peek()? {
            '[' => {
                s.next();
                let mut items = Vec::new();
                loop {
                    while s.peek().is_some_and(|c| c.is_whitespace()) {
                        s.next();
                    }
                    if s.peek() == Some(&']') {
                        s.next();
                        return Some(Value::List(items));
                    }
                    items.push(value(s)?);
                }
            }
            '"' => {
                s.next();
                let mut text = String::new();
                while let Some(c) = s.next() {
                    match c {
                        '"' => return Some(Value::String(text)),
                        '\\' => match s.next()? {
                            'n' => text.push('\n'),
                            't' => text.push('\t'),
                            other => text.push(other),
                        },
                        c => text.push(c),
                    }
                }
                None
            }
            _ => {
                let mut word = String::new();
                while let Some(&c) = s.peek() {
                    if c.is_whitespace() || c == '[' || c == ']' {
                        break;
                    }
                    word.push(c);
                    s.next();
                }
                match word.as_str() {
                    "true" => Some(Value::Boolean(true)),
                    "false" => Some(Value::Boolean(false)),
                    w => w.parse().ok().map(Value::Number),
                }
            }
        }
    }
    value(&mut code.chars().peekable())
}

fn java_color(o: &mut Out, argb: i32) {
    o.object(&java::COLOR);
    o.float(0.0);
    o.int(argb);
    o.null();
    o.null();
    o.null();
}

fn point(o: &mut Out, x: i32, y: i32) {
    o.object(&java::POINT);
    o.int(x);
    o.int(y);
}

/// A vector shape. Every shape's "recolorable" value is the same object, written once.
fn write_shape(o: &mut Out, s: &Shape, recolorable: &mut Option<u32>) {
    let shape = o.object(&java::VECTOR_SHAPE);
    o.int(s.editable_color);
    o.boolean(s.rotatable);
    match *recolorable {
        Some(h) => o.same(h),
        None => {
            let h = o.object(&java::ENUM_VAL);
            *recolorable = Some(h);
            o.module(&java::RECOLORABLE);
            o.module(&java::RECOLORABLE);
            o.int(0);
            o.null();
        }
    }
    o.array_buffer(s.parts.len(), |o, i| write_part(o, &s.parts[i]));
    o.string(&s.name);
    o.object(&java::PROPERTY_CHANGE);
    o.int(2);
    o.null();
    o.same(shape);
    // The listeners written after the fields: none, then the end of the list.
    o.null();
    o.end_block();
}

fn write_part(o: &mut Out, p: &Part) {
    let element = |o: &mut Out| {
        o.boolean(p.filled);
        o.boolean(p.marked);
        o.boolean(false);
        java_color(o, p.color);
    };
    match &p.piece {
        Piece::Polygon { xs, ys } => {
            o.object(&java::POLYGON);
            element(o);
            for _ in 0..4 {
                o.int(0);
            }
            o.ints_array(xs);
            o.ints_array(ys);
            o.int(-1);
            o.boolean(false);
        }
        Piece::Circle { x, y, diameter } => {
            o.object(&java::CIRCLE);
            element(o);
            o.int(*x);
            o.int(*diameter);
            o.int(*y);
            o.int(*diameter);
        }
        Piece::Rectangle { x0, y0, x1, y1 } => {
            o.object(&java::RECTANGLE);
            element(o);
            let (xmin, xmax) = (*x0.min(x1), *x0.max(x1));
            let (ymin, ymax) = (*y0.min(y1), *y0.max(y1));
            o.int(xmax);
            o.int(xmin);
            o.int(ymax);
            o.int(ymin);
            point(o, xmin, ymax);
            point(o, xmax, ymax);
            o.null();
            point(o, xmin, ymin);
            point(o, xmax, ymin);
        }
        Piece::Line { x0, y0, x1, y1 } => {
            o.object(&java::LINE);
            element(o);
            point(o, *x1, *y1);
            o.null();
            point(o, *x0, *y0);
        }
    }
}

fn write_link_shape(o: &mut Out, s: &LinkShape, recolorable: &mut Option<u32>) {
    o.object(&java::LINK_SHAPE);
    o.double(s.curviness);
    o.int(0);
    o.boolean(true);
    match &s.indicator {
        Some(indicator) => write_shape(o, indicator, recolorable),
        None => o.null(),
    }
    o.objects_array(&java::LINK_LINES, s.lines.len(), |o, i| {
        let line = &s.lines[i];
        o.object(&java::LINK_LINE);
        o.boolean(line.visible);
        o.double(line.x);
        o.floats_array(&line.dashes);
    });
    o.string(&s.name);
}

fn agent_kind(o: &mut Out, kind: AgentKind) {
    o.module(match kind {
        AgentKind::Observer => &java::OBSERVER,
        AgentKind::Turtle => &java::TURTLE,
        AgentKind::Patch => &java::PATCH,
        AgentKind::Link => &java::LINK,
    });
}

fn optional(o: &mut Out, s: &str) {
    o.some_string((!s.is_empty()).then_some(s));
}

fn write_widget(o: &mut Out, w: &Widget) {
    let display = w.display.as_deref();
    match &w.data {
        WidgetData::View {
            min_pxcor,
            max_pxcor,
            min_pycor,
            max_pycor,
            patch_size,
            wrap_x,
            wrap_y,
            font_size,
            update_mode,
            show_tick_counter,
            tick_counter_label,
            frame_rate,
        } => {
            o.object(&java::VIEW);
            o.int(*font_size);
            o.double(*frame_rate);
            o.int(w.height);
            o.int(*max_pxcor);
            o.int(*max_pycor);
            o.int(*min_pxcor);
            o.int(*min_pycor);
            o.double(*patch_size);
            o.boolean(*show_tick_counter);
            o.int(w.width);
            o.boolean(*wrap_x);
            o.boolean(*wrap_y);
            o.int(w.x);
            o.int(w.y);
            o.object(&java::WORLD_DIMENSIONS);
            o.int(*max_pxcor);
            o.int(*max_pycor);
            o.int(*min_pxcor);
            o.int(*min_pycor);
            o.double(*patch_size);
            o.boolean(*wrap_x);
            o.boolean(*wrap_y);
            o.some_string(tick_counter_label.as_deref());
            o.module(if *update_mode == 0 {
                &java::CONTINUOUS
            } else {
                &java::TICK_BASED
            });
        }
        WidgetData::Button {
            source,
            forever,
            agent_kind: kind,
            action_key,
            disable_until_ticks,
        } => {
            o.object(&java::BUTTON);
            o.boolean(*disable_until_ticks);
            o.boolean(*forever);
            o.int(w.height);
            o.boolean(w.old_size);
            o.int(w.width);
            o.int(w.x);
            o.int(w.y);
            match action_key {
                Some(c) => o.some(|o| o.java_char(*c)),
                None => o.none(),
            }
            agent_kind(o, *kind);
            o.some_string(display);
            optional(o, source);
        }
        WidgetData::Slider {
            variable,
            min,
            max,
            step,
            value,
            units,
            vertical,
        } => {
            let number = |s: &str| s.trim().parse::<f64>().unwrap_or(0.0);
            o.object(&java::SLIDER);
            o.double(*value);
            o.int(w.height);
            o.boolean(w.old_size);
            o.int(w.width);
            o.int(w.x);
            o.int(w.y);
            o.object(&java::BOUNDED);
            o.java_double(*value);
            o.java_double(number(step));
            o.java_double(number(min));
            o.java_double(number(max));
            o.module(if *vertical {
                &java::VERTICAL
            } else {
                &java::HORIZONTAL
            });
            o.some_string(display);
            o.string(max);
            o.string(min);
            o.string(step);
            o.some_string(units.as_deref());
            o.some_string(Some(variable));
        }
        WidgetData::Switch { variable, on } => {
            o.object(&java::SWITCH);
            o.int(w.height);
            o.boolean(w.old_size);
            o.boolean(*on);
            o.int(w.width);
            o.int(w.x);
            o.int(w.y);
            o.some_string(display);
            o.some_string(Some(variable));
        }
        WidgetData::Chooser {
            variable,
            choices,
            current,
        } => {
            o.object(&java::CHOOSER);
            o.int(*current as i32);
            o.int(w.height);
            o.boolean(w.old_size);
            o.int(w.width);
            o.int(w.x);
            o.int(w.y);
            o.list(choices.len(), |o, i| match choice_value(&choices[i]) {
                Value::Number(n) => {
                    o.object(&java::CHOOSEABLE_DOUBLE);
                    o.java_double(n);
                }
                Value::Boolean(b) => {
                    o.object(&java::CHOOSEABLE_BOOLEAN);
                    o.java_boolean(b);
                }
                list @ Value::List(_) => {
                    o.object(&java::CHOOSEABLE_LIST);
                    o.logo_value(&list);
                }
                other => {
                    o.object(&java::CHOOSEABLE_STRING);
                    o.logo_value(&other);
                }
            });
            o.some_string(display);
            o.some_string(Some(variable));
        }
        WidgetData::Input {
            variable,
            input_type,
            value,
            multiline,
        } => {
            o.object(&java::INPUT_BOX);
            o.int(w.height);
            o.boolean(w.old_size);
            o.int(w.width);
            o.int(w.x);
            o.int(w.y);
            match input_type.as_str() {
                "number" | "color" => {
                    o.object(&java::NUMERIC_INPUT);
                    o.double(value.trim().parse().unwrap_or(0.0));
                    o.module(if input_type == "color" {
                        &java::COLOR_LABEL
                    } else {
                        &java::NUMBER_LABEL
                    });
                }
                kind => {
                    o.object(&java::STRING_INPUT);
                    o.boolean(*multiline);
                    o.module(match kind {
                        "reporter" => &java::REPORTER_LABEL,
                        "command" => &java::COMMAND_LABEL,
                        _ => &java::STRING_LABEL,
                    });
                    o.string(value);
                }
            }
            o.some_string(Some(variable));
        }
        WidgetData::Monitor {
            source,
            precision,
            font_size,
            units,
        } => {
            o.object(&java::MONITOR);
            o.int(*font_size);
            o.int(w.height);
            o.boolean(w.old_size);
            o.int(*precision);
            o.int(w.width);
            o.int(w.x);
            o.int(w.y);
            o.some_string(display);
            // A monitor's reporter, even an empty one (a button's empty source is none).
            o.some_string(Some(source));
            o.some_string(units.as_deref());
        }
        WidgetData::Plot {
            x_axis,
            y_axis,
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
        } => {
            o.object(&java::PLOT);
            o.boolean(*auto_plot_x);
            o.boolean(*auto_plot_y);
            o.int(w.height);
            o.boolean(*legend);
            o.boolean(w.old_size);
            o.int(w.width);
            o.int(w.x);
            o.double(*x_max);
            o.double(*x_min);
            o.int(w.y);
            o.double(*y_max);
            o.double(*y_min);
            o.some_string(display);
            o.list(pens.len(), |o, i| {
                let pen = &pens[i];
                o.object(&java::PEN);
                o.int(pen.color);
                o.boolean(pen.legend);
                o.double(pen.interval);
                o.int(pen.mode);
                o.string(&pen.display);
                o.string(&pen.setup);
                o.string(&pen.update);
            });
            o.string(setup);
            o.string(update);
            o.some_string(x_axis.as_deref());
            o.some_string(y_axis.as_deref());
        }
        WidgetData::Note {
            text,
            font_size,
            markdown,
            text_color_light,
            text_color_dark,
            background_light,
            background_dark,
        } => {
            let color = |o: &mut Out, c: &Option<i32>| match c {
                Some(c) => o.some(|o| o.java_integer(*c)),
                None => o.none(),
            };
            o.object(&java::TEXT_BOX);
            o.int(*font_size);
            o.int(w.height);
            o.boolean(*markdown);
            o.int(w.width);
            o.int(w.x);
            o.int(w.y);
            color(o, background_dark);
            color(o, background_light);
            o.some_string(Some(text));
            color(o, text_color_dark);
            color(o, text_color_light);
        }
        // An output area or a widget NetLogo's client doesn't take: nothing (it was left out
        // of the list).
        WidgetData::Output { .. } | WidgetData::Unknown => o.null(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_and_literals() {
        assert_eq!(argb(Some("-1920102913".into())), -7500403);
        assert_eq!(argb(Some("255".into())), -16777216);
        assert_eq!(
            literal("[1 \"a\" [true]]"),
            Some(Value::List(vec![
                Value::Number(1.0),
                Value::String("a".into()),
                Value::List(vec![Value::Boolean(true)])
            ]))
        );
    }
}
