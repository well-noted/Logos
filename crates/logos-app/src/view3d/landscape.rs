//! The 3D landscape view's patch data: one value per patch for
//! each variable or reporter the view asks for, in the order the 2D view draws patches (the
//! same `sort patches` order the view overlays use), as bytes the page reads without parsing
//! text. The values come from `workspace.observe`, so a run in progress is not interrupted.

use logos_native_bridge::shapes::{Piece, Shape, Shapes};
use logos_nlogox::Nlogox;
use logos_protocol::binary::LinkColumns;
use logos_protocol::{AgentFrame, NlValue, RpcError, TurtleColumns};
use serde_json::{Value as Json, json};

/// The reporter that lists `expr` for every patch, in view order. A value that is not a number,
/// or is NaN (what `gis:apply-raster` leaves where a raster has no data), is reported as -9999:
/// a list holding NaN made `workspace.observe` on NetLogo never answer, and the view
/// treats -9999 as no data.
pub fn per_patch(expr: &str) -> String {
    format!("{NO_NAN} map [ p -> [ {expr} ] of p ] sort patches")
}

const NO_NAN: &str = "map [ v -> ifelse-value (is-number? v) [ ifelse-value (v >= -1e300) [ v ] [ -9999 ] ] [ -9999 ] ]";

/// The reply: a description's length in bytes (u32, little endian), the number of columns (u32),
/// the patches in each column (u32), the description (JSON, `{"ticks": number or null, "errors":
/// [string or null, ...]}`, padded with spaces to a multiple of 4 bytes), then one f32 column per
/// requested reporter. A value that isn't a number is NaN; a column whose reporter failed, or whose
/// list is not as long as the others', is all NaN and has its error in the description.
pub fn encode(ticks: Option<f64>, values: &[Result<NlValue, RpcError>]) -> Vec<u8> {
    // The patch count is the length of the first list that came back.
    let n = values
        .iter()
        .find_map(|v| match v {
            Ok(NlValue::List(items)) => Some(items.len()),
            _ => None,
        })
        .unwrap_or(0);
    let mut errors: Vec<Option<String>> = Vec::new();
    let mut columns: Vec<Vec<f32>> = Vec::new();
    for v in values {
        match v {
            Ok(NlValue::List(items)) if items.len() == n => {
                errors.push(None);
                columns.push(
                    items
                        .iter()
                        .map(|x| match x {
                            NlValue::Number(x) => *x as f32,
                            _ => f32::NAN,
                        })
                        .collect(),
                );
            }
            Ok(_) => {
                errors.push(Some("the reporter isn't a value per patch".into()));
                columns.push(vec![f32::NAN; n]);
            }
            Err(e) => {
                errors.push(Some(e.message.clone()));
                columns.push(vec![f32::NAN; n]);
            }
        }
    }
    let mut desc =
        serde_json::to_vec(&json!({ "ticks": ticks, "errors": errors })).unwrap_or_default();
    while !desc.len().is_multiple_of(4) {
        desc.push(b' ');
    }
    let mut out = Vec::with_capacity(12 + desc.len() + columns.len() * n * 4);
    out.extend_from_slice(&(desc.len() as u32).to_le_bytes());
    out.extend_from_slice(&(columns.len() as u32).to_le_bytes());
    out.extend_from_slice(&(n as u32).to_le_bytes());
    out.extend_from_slice(&desc);
    for c in &columns {
        for v in c {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out
}

/// The turtles and links of the latest agent frame, without its patch colors (which the 3D
/// view reads another way) so keeping it costs a few bytes an agent.
#[derive(Debug, Clone)]
pub struct AgentsLite {
    pub sequence: u64,
    pub ticks: Option<f64>,
    pub turtles: TurtleColumns,
    pub links: LinkColumns,
}

impl AgentsLite {
    pub fn of(a: AgentFrame) -> AgentsLite {
        AgentsLite {
            sequence: a.sequence,
            ticks: a.ticks,
            turtles: a.turtles,
            links: a.links,
        }
    }
}

/// The agent state the 3D view draws turtles from: a description's length in bytes (u32, little
/// endian), the turtle count `n` (u32), the description (JSON, `{"ticks": number or null,
/// "sequence": number}`, padded with spaces to a multiple of 8 bytes), then the columns:
/// `who`, `xcor`, `ycor` (f64 each), `heading`, `size` (f32 each), `color` (4 bytes a turtle: R, G,
/// B, A), `shape`, `breed` (u16 each, as in the agent frame) and `hidden` (u8). Every column
/// has `n` entries; the 4-byte and 2-byte columns are not padded. Then the links: their count
/// (u32) and the columns `end1`, `end2` (f64 each, the ends' `who`), `thickness` (f32), `color`
/// (4 bytes a link), `hidden` and `directed` (u8 each), not padded either.
pub fn encode_agents(a: &AgentsLite) -> Vec<u8> {
    let t = &a.turtles;
    let n = t.len();
    let mut desc = serde_json::to_vec(&json!({ "ticks": a.ticks, "sequence": a.sequence }))
        .unwrap_or_default();
    while !desc.len().is_multiple_of(8) {
        desc.push(b' ');
    }
    let l = &a.links;
    let mut out = Vec::with_capacity(12 + desc.len() + n * 41 + l.len() * 26);
    out.extend_from_slice(&(desc.len() as u32).to_le_bytes());
    out.extend_from_slice(&(n as u32).to_le_bytes());
    out.extend_from_slice(&desc);
    for col in [&t.who, &t.xcor, &t.ycor] {
        for v in col {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    for col in [&t.heading, &t.size] {
        for v in col {
            out.extend_from_slice(&(*v as f32).to_le_bytes());
        }
    }
    for c in &t.color {
        out.extend_from_slice(c);
    }
    for col in [&t.shape, &t.breed] {
        for v in col {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out.extend(t.hidden.iter().map(|&h| u8::from(h)));
    out.extend_from_slice(&(l.len() as u32).to_le_bytes());
    for col in [&l.end1, &l.end2] {
        for v in col {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    for v in &l.thickness {
        out.extend_from_slice(&(*v as f32).to_le_bytes());
    }
    for c in &l.color {
        out.extend_from_slice(c);
    }
    for col in [&l.hidden, &l.directed] {
        out.extend(col.iter().map(|&b| u8::from(b)));
    }
    out
}

fn shape_json(s: &Shape) -> Json {
    let parts: Vec<Json> = s
        .parts
        .iter()
        .map(|p| {
            let mut v = match &p.piece {
                Piece::Polygon { points, filled } => json!({
                    "kind": "polygon",
                    "points": points.iter().map(|(x, y)| json!([x, y])).collect::<Vec<_>>(),
                    "filled": filled,
                }),
                Piece::Circle {
                    x,
                    y,
                    diameter,
                    filled,
                } => json!({ "kind": "circle", "x": x, "y": y, "diameter": diameter, "filled": filled }),
                Piece::Rectangle {
                    x0,
                    y0,
                    x1,
                    y1,
                    filled,
                } => json!({ "kind": "rectangle", "x0": x0, "y0": y0, "x1": x1, "y1": y1, "filled": filled }),
                Piece::Line { x0, y0, x1, y1 } => {
                    json!({ "kind": "line", "x0": x0, "y0": y0, "x1": x1, "y1": y1, "filled": false })
                }
            };
            v["rgba"] = json!(p.rgba);
            v["marked"] = json!(p.marked);
            v
        })
        .collect();
    json!({ "name": s.name, "rotatable": s.rotatable, "parts": parts })
}

/// The model's turtle shapes in the order an agent frame numbers them (`default` first, then the
/// others by name; protocol/PROTOCOL.md section 6.2), as JSON the page triangulates:
/// `[{name, rotatable, parts: [{kind, ..., filled, rgba, marked}]}]`. A shape the file doesn't
/// define (`default` in a model without one) is NetLogo's arrow.
pub fn shape_list(nlogox: &Nlogox) -> Json {
    let mut names: Vec<String> = nlogox
        .section("turtleShapes")
        .map(|sec| {
            sec.children
                .iter()
                .filter_map(|n| match n {
                    logos_nlogox::Node::Element(e) if e.name == "shape" => {
                        nlogox.attribute_value(e, "name")
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names.dedup();
    match names.iter().position(|n| n == "default") {
        Some(i) => {
            let d = names.remove(i);
            names.insert(0, d);
        }
        None => names.insert(0, "default".into()),
    }
    let shapes = Shapes::read(nlogox);
    Json::Array(
        names
            .iter()
            .map(|n| {
                let mut j = shape_json(shapes.turtle(&n.to_ascii_lowercase()));
                j["name"] = json!(n.to_ascii_lowercase());
                j
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(v: &[f64]) -> Result<NlValue, RpcError> {
        Ok(NlValue::List(
            v.iter().map(|&x| NlValue::Number(x)).collect(),
        ))
    }

    fn header(b: &[u8]) -> (usize, usize, usize) {
        let r = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
        (r(0), r(4), r(8))
    }

    fn column(b: &[u8], desc: usize, n: usize, c: usize) -> Vec<f32> {
        let at = 12 + desc + c * n * 4;
        (0..n)
            .map(|i| f32::from_le_bytes(b[at + i * 4..at + i * 4 + 4].try_into().unwrap()))
            .collect()
    }

    #[test]
    fn a_reporter_lists_a_value_per_patch_in_view_order() {
        let r = per_patch("elevation");
        assert!(r.ends_with("map [ p -> [ elevation ] of p ] sort patches"));
        assert!(r.starts_with("map [ v -> ifelse-value (is-number? v)"));
    }

    #[test]
    fn columns_follow_a_description() {
        let b = encode(Some(3.0), &[list(&[1.0, 2.5, 3.0]), list(&[4.0, 5.0, 6.0])]);
        let (desc, cols, n) = header(&b);
        assert_eq!((cols, n), (2, 3));
        assert_eq!(desc % 4, 0);
        let d: serde_json::Value = serde_json::from_slice(&b[12..12 + desc]).unwrap();
        assert_eq!(d["ticks"], 3.0);
        assert_eq!(d["errors"], json!([null, null]));
        assert_eq!(column(&b, desc, n, 0), [1.0, 2.5, 3.0]);
        assert_eq!(column(&b, desc, n, 1), [4.0, 5.0, 6.0]);
        assert_eq!(b.len(), 12 + desc + 2 * 3 * 4);
    }

    #[test]
    fn a_value_that_isnt_a_number_is_nan_and_a_failed_column_is_all_nan() {
        let items = Ok(NlValue::List(vec![
            NlValue::Number(1.0),
            NlValue::Boolean(true),
        ]));
        let failed = Err(RpcError {
            code: -1,
            message: "nothing called q".into(),
            data: None,
        });
        let b = encode(None, &[items, failed, list(&[1.0])]);
        let (desc, cols, n) = header(&b);
        assert_eq!((cols, n), (3, 2));
        let d: serde_json::Value = serde_json::from_slice(&b[12..12 + desc]).unwrap();
        assert_eq!(d["ticks"], serde_json::Value::Null);
        assert_eq!(
            d["errors"],
            json!([
                null,
                "nothing called q",
                "the reporter isn't a value per patch"
            ])
        );
        let c0 = column(&b, desc, n, 0);
        assert_eq!(c0[0], 1.0);
        assert!(c0[1].is_nan());
        assert!(column(&b, desc, n, 1).iter().all(|v| v.is_nan()));
        assert!(column(&b, desc, n, 2).iter().all(|v| v.is_nan()));
    }

    #[test]
    fn nothing_sampled_is_an_empty_reply() {
        let b = encode(None, &[]);
        assert_eq!(header(&b).1, 0);
        assert_eq!(header(&b).2, 0);
    }

    #[test]
    fn agent_state_lays_out_its_columns_after_a_description() {
        let t = TurtleColumns {
            who: vec![3.0, 17_000_000.0],
            xcor: vec![1.5, -2.0],
            ycor: vec![0.0, 4.0],
            heading: vec![90.0, 180.0],
            color: vec![[10, 20, 30, 255], [1, 2, 3, 255]],
            size: vec![1.0, 2.5],
            shape: vec![0, 2],
            breed: vec![0, 1],
            hidden: vec![false, true],
        };
        let b = encode_agents(&AgentsLite {
            sequence: 9,
            ticks: Some(4.0),
            turtles: t,
            links: LinkColumns {
                end1: vec![3.0],
                end2: vec![17_000_000.0],
                color: vec![[7, 8, 9, 255]],
                thickness: vec![0.5],
                shape: vec![0],
                breed: vec![0],
                hidden: vec![false],
                directed: vec![true],
            },
        });
        let r32 = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
        let (desc, n) = (r32(0), r32(4));
        assert_eq!(n, 2);
        assert_eq!(desc % 8, 0);
        let d: serde_json::Value = serde_json::from_slice(&b[8..8 + desc]).unwrap();
        assert_eq!(
            (d["ticks"].as_f64(), d["sequence"].as_u64()),
            (Some(4.0), Some(9))
        );
        let f64at = |i: usize| f64::from_le_bytes(b[i..i + 8].try_into().unwrap());
        let at = 8 + desc;
        assert_eq!(f64at(at + 8), 17_000_000.0); // who is exact beyond f32's range
        assert_eq!(f64at(at + 16), 1.5);
        let heading = at + 6 * 8;
        assert_eq!(
            f32::from_le_bytes(b[heading..heading + 4].try_into().unwrap()),
            90.0
        );
        let color = heading + 2 * 4 + 2 * 4;
        assert_eq!(&b[color..color + 4], &[10, 20, 30, 255]);
        let shape = color + 8;
        assert_eq!(
            u16::from_le_bytes(b[shape + 2..shape + 4].try_into().unwrap()),
            2
        );
        let links = at + 2 * 41;
        assert_eq!(b[links - 1], 1); // the second turtle is hidden
        assert_eq!(r32(links), 1);
        assert_eq!((f64at(links + 4), f64at(links + 12)), (3.0, 17_000_000.0));
        assert_eq!(
            f32::from_le_bytes(b[links + 20..links + 24].try_into().unwrap()),
            0.5
        );
        assert_eq!(&b[links + 24..], &[7, 8, 9, 255, 0, 1]);
    }

    fn model(shapes: &str) -> Nlogox {
        Nlogox::parse(format!(
            "<?xml version=\"1.0\"?><model version=\"NetLogo 7.0.0\"><code></code><widgets></widgets><info></info>{shapes}</model>"
        ))
        .unwrap()
    }

    #[test]
    fn shapes_come_default_first_then_by_name_and_keep_their_marks() {
        let nl = model(
            r#"<turtleShapes><shape name="zebra" rotatable="false" editableColorIndex="0"><rectangle startX="10" startY="20" endX="30" endY="40" color="-16777216" filled="true" marked="false"/></shape><shape name="default" rotatable="true" editableColorIndex="0"><polygon color="-1920102913" filled="true" marked="true"><point x="150" y="5"/><point x="40" y="250"/><point x="150" y="205"/></polygon></shape><shape name="ant" rotatable="true" editableColorIndex="0"><circle x="1" y="2" diameter="3" color="-1" filled="false" marked="true"/></shape></turtleShapes>"#,
        );
        let list = shape_list(&nl);
        let names: Vec<&str> = list
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["default", "ant", "zebra"]);
        assert_eq!(list[0]["parts"][0]["kind"], "polygon");
        assert_eq!(list[0]["parts"][0]["marked"], true);
        assert_eq!(list[0]["parts"][0]["points"][1], json!([40.0, 250.0]));
        assert_eq!(list[2]["rotatable"], false);
        assert_eq!(list[2]["parts"][0]["kind"], "rectangle");
        assert_eq!(list[1]["parts"][0]["filled"], false);
    }

    #[test]
    fn a_model_without_a_default_shape_gets_the_arrow() {
        let list = shape_list(&model(""));
        assert_eq!(list.as_array().unwrap().len(), 1);
        assert_eq!(list[0]["name"], "default");
        assert!(!list[0]["parts"].as_array().unwrap().is_empty());
    }
}
