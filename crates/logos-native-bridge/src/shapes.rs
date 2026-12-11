//! A model's turtle and link shapes, read from its file (`<turtleShapes>`, `<linkShapes>`).
//!
//! A turtle shape is drawn in a box of 300 by 300 units with its center at (150, 150), y
//! down: polygons, circles (by the top-left corner of their box and their diameter),
//! rectangles and lines. An element that is "marked" takes the turtle's color; the others
//! keep their own. Colors are written as one integer, red, green, blue and alpha from the
//! highest byte down (`-1920102913` is 141, 141, 141, opaque). A link shape is up to three
//! parallel lines, each with its dash pattern, and an indicator shape for directed links.

use std::collections::HashMap;

use logos_nlogox::{Element, Nlogox, Node};

/// One piece of a turtle shape.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Polygon {
        points: Vec<(f32, f32)>,
        filled: bool,
    },
    Circle {
        x: f32,
        y: f32,
        diameter: f32,
        filled: bool,
    },
    Rectangle {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        filled: bool,
    },
    Line {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
    },
}

/// A piece with its color, and whether it takes the agent's color instead.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub piece: Piece,
    pub rgba: [u8; 4],
    pub marked: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub name: String,
    pub rotatable: bool,
    pub parts: Vec<Part>,
}

/// One of a link shape's lines: how far it is from the middle line (in patches, scaled by the
/// link's thickness), and its dashes.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkLine {
    pub offset: f32,
    pub visible: bool,
    pub dashes: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LinkShape {
    pub name: String,
    pub curviness: f32,
    pub lines: Vec<LinkLine>,
    /// The shape drawn on a directed link to show its direction.
    pub indicator: Option<Shape>,
}

/// A model's shapes, by lower-case name.
#[derive(Debug, Clone, Default)]
pub struct Shapes {
    pub turtles: HashMap<String, Shape>,
    pub links: HashMap<String, LinkShape>,
}

fn color(value: Option<String>) -> [u8; 4] {
    let c = value
        .and_then(|v| v.trim().parse::<i64>().ok())
        .unwrap_or(-1920102913) as u32;
    [(c >> 24) as u8, (c >> 16) as u8, (c >> 8) as u8, c as u8]
}

fn children<'a>(e: &'a Element, name: &'a str) -> impl Iterator<Item = &'a Element> {
    e.children.iter().filter_map(move |n| match n {
        Node::Element(c) if c.name == name => Some(c),
        _ => None,
    })
}

fn elements(e: &Element) -> impl Iterator<Item = &Element> {
    e.children.iter().filter_map(|n| match n {
        Node::Element(c) => Some(c),
        _ => None,
    })
}

impl Shapes {
    pub fn read(nlogox: &Nlogox) -> Shapes {
        let attr = |e: &Element, name: &str| nlogox.attribute_value(e, name);
        let num = |e: &Element, name: &str| -> f32 {
            attr(e, name)
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(0.0)
        };
        let flag = |e: &Element, name: &str| attr(e, name).is_some_and(|v| v.trim() == "true");
        let turtle_shape = |s: &Element| -> Shape {
            let parts = elements(s)
                .filter_map(|e| {
                    let piece = match e.name.as_str() {
                        "polygon" => Piece::Polygon {
                            points: children(e, "point")
                                .map(|p| (num(p, "x"), num(p, "y")))
                                .collect(),
                            filled: flag(e, "filled"),
                        },
                        "circle" => Piece::Circle {
                            x: num(e, "x"),
                            y: num(e, "y"),
                            diameter: num(e, "diameter"),
                            filled: flag(e, "filled"),
                        },
                        "rectangle" => Piece::Rectangle {
                            x0: num(e, "startX"),
                            y0: num(e, "startY"),
                            x1: num(e, "endX"),
                            y1: num(e, "endY"),
                            filled: flag(e, "filled"),
                        },
                        "line" => Piece::Line {
                            x0: num(e, "startX"),
                            y0: num(e, "startY"),
                            x1: num(e, "endX"),
                            y1: num(e, "endY"),
                        },
                        _ => return None,
                    };
                    Some(Part {
                        piece,
                        rgba: color(attr(e, "color")),
                        marked: flag(e, "marked"),
                    })
                })
                .collect();
            Shape {
                name: attr(s, "name").unwrap_or_default().to_ascii_lowercase(),
                rotatable: flag(s, "rotatable"),
                parts,
            }
        };
        let mut out = Shapes::default();
        if let Some(section) = nlogox.section("turtleShapes") {
            for s in children(section, "shape") {
                let shape = turtle_shape(s);
                out.turtles.insert(shape.name.clone(), shape);
            }
        }
        if let Some(section) = nlogox.section("linkShapes") {
            for s in children(section, "shape") {
                let lines = children(s, "lines")
                    .flat_map(|ls| children(ls, "line"))
                    .map(|l| LinkLine {
                        offset: num(l, "x"),
                        visible: flag(l, "visible"),
                        dashes: children(l, "dash").map(|d| num(d, "value")).collect(),
                    })
                    .collect();
                let indicator = children(s, "indicator")
                    .flat_map(|i| children(i, "shape"))
                    .map(turtle_shape)
                    .next();
                let shape = LinkShape {
                    name: attr(s, "name").unwrap_or_default().to_ascii_lowercase(),
                    curviness: num(s, "curviness"),
                    lines,
                    indicator,
                };
                out.links.insert(shape.name.clone(), shape);
            }
        }
        out
    }

    /// A turtle shape by name, else `default`, else NetLogo's default arrow.
    pub fn turtle(&self, name: &str) -> &Shape {
        self.turtles
            .get(name)
            .or_else(|| self.turtles.get("default"))
            .unwrap_or(&DEFAULT_ARROW)
    }

    /// A link shape by name, else `default`, else the default shape of a new model.
    pub fn link(&self, name: &str) -> &LinkShape {
        self.links
            .get(name)
            .or_else(|| self.links.get("default"))
            .unwrap_or(&DEFAULT_LINK)
    }
}

/// The link shape NetLogo draws when a model has no `default` link shape: a new model's, one
/// solid line with the two-line arrowhead.
static DEFAULT_LINK: std::sync::LazyLock<LinkShape> = std::sync::LazyLock::new(|| {
    let line = |offset: f32, visible: bool| LinkLine {
        offset,
        visible,
        dashes: if visible {
            vec![1.0, 0.0]
        } else {
            vec![0.0, 1.0]
        },
    };
    let stroke = |x1: f32| Part {
        piece: Piece::Line {
            x0: 150.0,
            y0: 150.0,
            x1,
            y1: 180.0,
        },
        rgba: [141, 141, 141, 255],
        marked: true,
    };
    LinkShape {
        name: "default".into(),
        curviness: 0.0,
        lines: vec![line(-0.2, false), line(0.0, true), line(0.2, false)],
        indicator: Some(Shape {
            name: "link direction".into(),
            rotatable: true,
            parts: vec![stroke(90.0), stroke(210.0)],
        }),
    }
});

/// The arrow NetLogo draws when a model has no `default` shape: the default shape of a new
/// model.
static DEFAULT_ARROW: std::sync::LazyLock<Shape> = std::sync::LazyLock::new(|| Shape {
    name: "default".into(),
    rotatable: true,
    parts: vec![Part {
        piece: Piece::Polygon {
            points: vec![(150.0, 5.0), (40.0, 250.0), (150.0, 205.0), (260.0, 250.0)],
            filled: true,
        },
        rgba: [141, 141, 141, 255],
        marked: true,
    }],
});
