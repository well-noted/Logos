//! View overlays (docs/view-overlays.md): layers the view draws over NetLogo's frame from the
//! model's patch values, declared in the code with `; @view-overlay <name> <kind> <values...>
//! [option=value...]`. The host samples them with `workspace.observe` and sends them to the
//! view as binary messages of kind 3.

use std::collections::BTreeMap;

use logos_protocol::{NlValue, RpcError};
use serde::Serialize;
use serde_json::json;

/// The tag of an overlay line. `@logos:overlay` is an alternate spelling, also read.
pub const TAG: &str = "@view-overlay";
pub const LEGACY_TAG: &str = "@logos:overlay";

/// What an overlay draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OverlayKind {
    /// Two values per patch: the field's east and north parts.
    Vector,
    /// A heading and a speed, sent to the view as a vector.
    Heading,
    /// One value per patch, drawn as a heat map.
    Scalar,
}

impl OverlayKind {
    fn parse(s: &str) -> Option<OverlayKind> {
        match s.to_ascii_lowercase().as_str() {
            "vector" => Some(OverlayKind::Vector),
            "heading" => Some(OverlayKind::Heading),
            "scalar" => Some(OverlayKind::Scalar),
            _ => None,
        }
    }

    /// How many patch values the declaration names.
    fn values(self) -> usize {
        match self {
            OverlayKind::Scalar => 1,
            OverlayKind::Vector | OverlayKind::Heading => 2,
        }
    }
}

/// One declared overlay.
#[derive(Debug, Clone, PartialEq)]
pub struct Overlay {
    pub name: String,
    pub kind: OverlayKind,
    /// The patch variables or reporters the declaration names.
    pub values: Vec<String>,
    pub options: BTreeMap<String, String>,
}

/// A declaration that couldn't be read: its line (from 1) and why.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Problem {
    pub line: usize,
    pub message: String,
}

/// The overlays the code declares, and the declarations it couldn't read.
pub fn parse(code: &str) -> (Vec<Overlay>, Vec<Problem>) {
    let mut out = Vec::new();
    let mut problems = Vec::new();
    for (i, line) in code.lines().enumerate() {
        let t = line.trim_start();
        if !t.starts_with(';') {
            continue;
        }
        let after_semicolon = t.trim_start_matches(';').trim_start();
        let Some(rest) = after_semicolon
            .strip_prefix(TAG)
            .or_else(|| after_semicolon.strip_prefix(LEGACY_TAG))
        else {
            continue;
        };
        if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
            continue;
        }
        match parse_one(rest) {
            Ok(o) if out.iter().any(|p: &Overlay| p.name == o.name) => problems.push(Problem {
                line: i + 1,
                message: format!("there is already an overlay called {}", o.name),
            }),
            Ok(o) => out.push(o),
            Err(message) => problems.push(Problem {
                line: i + 1,
                message,
            }),
        }
    }
    (out, problems)
}

fn parse_one(rest: &str) -> Result<Overlay, String> {
    let mut words = rest.split_whitespace();
    let name = words
        .next()
        .ok_or("an overlay needs a name, a kind and its patch values")?;
    let kind_word = words
        .next()
        .ok_or_else(|| format!("overlay {name} needs a kind: vector, heading or scalar"))?;
    let kind = OverlayKind::parse(kind_word).ok_or_else(|| {
        format!("overlay {name}: {kind_word} isn't a kind; use vector, heading or scalar")
    })?;
    let mut values = Vec::new();
    let mut options = BTreeMap::new();
    for w in words {
        if let Some((k, v)) = w.split_once('=') {
            options.insert(k.to_ascii_lowercase(), v.to_string());
        } else if w.contains(['[', ']', '(', ')', '"']) {
            return Err(format!(
                "overlay {name}: {w} isn't a patch variable or reporter name"
            ));
        } else {
            values.push(w.to_string());
        }
    }
    if values.len() != kind.values() {
        let want = match kind {
            OverlayKind::Vector => "an x and a y value",
            OverlayKind::Heading => "a heading and a speed",
            OverlayKind::Scalar => "one value",
        };
        return Err(format!(
            "overlay {name} ({kind_word}) needs {want}, and has {}",
            values.len()
        ));
    }
    Ok(Overlay {
        name: name.to_string(),
        kind,
        values,
        options,
    })
}

/// The reporters that sample an overlay: one list per column, a value per patch, row by row
/// from the top-left patch (the order of `sort patches`).
pub fn reporters(o: &Overlay) -> Vec<String> {
    let per_patch = |e: &str| format!("map [ p -> [ {e} ] of p ] sort patches");
    match o.kind {
        OverlayKind::Heading => {
            let (h, s) = (&o.values[0], &o.values[1]);
            vec![
                per_patch(&format!("({s}) * sin ({h})")),
                per_patch(&format!("({s}) * cos ({h})")),
            ]
        }
        _ => o.values.iter().map(|v| per_patch(v)).collect(),
    }
}

/// Everything a sample asks for: each overlay's columns in order, then the `show` reporter of
/// each overlay that has one (a switch's variable, say), which says whether it is drawn.
pub fn sample_reporters(overlays: &[Overlay]) -> Vec<String> {
    let mut out: Vec<String> = overlays.iter().flat_map(reporters).collect();
    out.extend(
        overlays
            .iter()
            .filter_map(|o| o.options.get("show").cloned()),
    );
    out
}

/// The world's patch bounds: min and max pxcor, min and max pycor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub min_pxcor: i32,
    pub max_pxcor: i32,
    pub min_pycor: i32,
    pub max_pycor: i32,
}

impl Bounds {
    pub fn patches(&self) -> usize {
        let w = (self.max_pxcor - self.min_pxcor + 1).max(0) as usize;
        let h = (self.max_pycor - self.min_pycor + 1).max(0) as usize;
        w * h
    }
}

/// An overlay message (kind 3): the 32-byte header; min/max pxcor and pycor (4 × i32); the
/// description's length in bytes and the number of columns (2 × u32); the description, JSON
/// padded with spaces to 4 bytes; then one f32 column per patch value, a value per patch.
/// The description is `{"overlays": [...], "problems": [...]}`, each overlay with its name,
/// kind ("vector" or "scalar"), options, error, and whether it is `shown` (its `show` reporter
/// reported true, or it has none; 0, a global not set yet, is false like false itself). `values` are what `sample_reporters` asked for, in order. A
/// value that isn't a number is NaN; a column whose reporter failed, or whose list isn't a value
/// per patch, is all NaN and its overlay carries the error.
pub fn encode(
    sequence: u64,
    ticks: Option<f64>,
    bounds: Bounds,
    overlays: &[Overlay],
    problems: &[Problem],
    values: &[Result<NlValue, RpcError>],
) -> Vec<u8> {
    let n = bounds.patches();
    let mut columns: Vec<Vec<f32>> = Vec::new();
    let mut described = Vec::new();
    let count: usize = overlays.iter().map(|o| reporters(o).len()).sum();
    let (values, mut shows) = values.split_at(count.min(values.len()));
    let mut next = values.iter();
    for o in overlays {
        let mut error: Option<String> = None;
        for _ in 0..reporters(o).len() {
            let col = match next.next() {
                Some(Ok(NlValue::List(items))) if items.len() == n => items
                    .iter()
                    .map(|v| match v {
                        NlValue::Number(x) => *x as f32,
                        _ => f32::NAN,
                    })
                    .collect(),
                Some(Ok(_)) => {
                    error.get_or_insert_with(|| "the sample isn't a value per patch".into());
                    vec![f32::NAN; n]
                }
                Some(Err(e)) => {
                    error.get_or_insert_with(|| e.message.clone());
                    vec![f32::NAN; n]
                }
                None => {
                    error.get_or_insert_with(|| "not sampled".into());
                    vec![f32::NAN; n]
                }
            };
            columns.push(col);
        }
        let shown = match o.options.get("show") {
            None => true,
            Some(r) => {
                let (v, rest) = shows
                    .split_first()
                    .map_or((None, shows), |(v, rest)| (Some(v), rest));
                shows = rest;
                match v {
                    Some(Ok(NlValue::Boolean(b))) => *b,
                    // A global the model hasn't set yet is 0, as before setup: not shown, and
                    // nothing wrong.
                    Some(Ok(NlValue::Number(n))) if *n == 0.0 => false,
                    Some(Ok(_)) => {
                        error.get_or_insert_with(|| format!("show={r} isn't true or false"));
                        false
                    }
                    Some(Err(e)) => {
                        error.get_or_insert_with(|| format!("show={r}: {}", e.message));
                        false
                    }
                    None => false,
                }
            }
        };
        let kind = match o.kind {
            OverlayKind::Scalar => "scalar",
            _ => "vector",
        };
        described.push(json!({
            "name": o.name,
            "kind": kind,
            "options": o.options,
            "error": error,
            "shown": shown,
        }));
    }
    let mut desc = serde_json::to_vec(&json!({ "overlays": described, "problems": problems }))
        .unwrap_or_default();
    while !desc.len().is_multiple_of(4) {
        desc.push(b' ');
    }
    let mut out = Vec::with_capacity(56 + desc.len() + columns.len() * n * 4);
    crate::session::header(&mut out, 3, sequence, ticks);
    for v in [
        bounds.min_pxcor,
        bounds.max_pxcor,
        bounds.min_pycor,
        bounds.max_pycor,
    ] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&(desc.len() as u32).to_le_bytes());
    out.extend_from_slice(&(columns.len() as u32).to_le_bytes());
    out.extend_from_slice(&desc);
    for c in &columns {
        for v in c {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declarations_are_read_from_comment_lines() {
        let code = "\
; @logos:overlay wind vector wind-x wind-y color=white max=2
;; @logos:overlay gust heading wind-dir wind-speed
to go ; @logos:overlay not-on-a-code-line vector a b
end
; @logos:overlays isn't the tag
  ;@logos:overlay dust scalar dust-in-air
";
        let (o, problems) = parse(code);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(o.len(), 3);
        assert_eq!(o[0].name, "wind");
        assert_eq!(o[0].kind, OverlayKind::Vector);
        assert_eq!(o[0].values, ["wind-x", "wind-y"]);
        assert_eq!(o[0].options["color"], "white");
        assert_eq!(o[0].options["max"], "2");
        assert_eq!(o[1].kind, OverlayKind::Heading);
        assert_eq!(o[2].kind, OverlayKind::Scalar);
        assert_eq!(o[2].values, ["dust-in-air"]);
    }

    #[test]
    fn declarations_that_cant_be_read_are_problems() {
        let code = "\
; @logos:overlay
; @logos:overlay wind
; @logos:overlay wind breeze wind-x wind-y
; @logos:overlay wind vector wind-x
; @logos:overlay wind vector [wind-x] wind-y
; @logos:overlay wind vector wind-x wind-y
; @logos:overlay wind scalar wind-x
";
        let (o, problems) = parse(code);
        assert_eq!(o.len(), 1);
        let lines: Vec<usize> = problems.iter().map(|p| p.line).collect();
        assert_eq!(lines, [1, 2, 3, 4, 5, 7]);
        assert!(
            problems[2].message.contains("breeze isn't a kind"),
            "{problems:?}"
        );
        assert!(
            problems[3]
                .message
                .contains("needs an x and a y value, and has 1")
        );
        assert!(
            problems[5]
                .message
                .contains("already an overlay called wind")
        );
    }

    #[test]
    fn reporters_list_patches_in_view_order() {
        let (o, _) = parse("; @logos:overlay w vector u v\n; @logos:overlay h heading dir speed\n");
        assert_eq!(
            reporters(&o[0]),
            [
                "map [ p -> [ u ] of p ] sort patches",
                "map [ p -> [ v ] of p ] sort patches"
            ]
        );
        assert_eq!(
            reporters(&o[1]),
            [
                "map [ p -> [ (speed) * sin (dir) ] of p ] sort patches",
                "map [ p -> [ (speed) * cos (dir) ] of p ] sort patches"
            ]
        );
    }

    fn list(v: &[f64]) -> Result<NlValue, RpcError> {
        Ok(NlValue::List(
            v.iter().map(|&x| NlValue::Number(x)).collect(),
        ))
    }

    #[test]
    fn samples_encode_as_columns_after_a_description() {
        let (o, _) =
            parse("; @logos:overlay w vector u v speed=3\n; @logos:overlay d scalar dust\n");
        let bounds = Bounds {
            min_pxcor: 0,
            max_pxcor: 1,
            min_pycor: 0,
            max_pycor: 0,
        };
        let values = vec![
            list(&[1.0, -0.5]),
            Ok(NlValue::List(vec![
                NlValue::Number(2.0),
                NlValue::Boolean(false),
            ])),
            Err(RpcError {
                code: 1,
                message: "Nothing named DUST has been defined.".into(),
                data: None,
            }),
        ];
        let problems = [Problem {
            line: 3,
            message: "why".into(),
        }];
        let b = encode(9, Some(4.0), bounds, &o, &problems, &values);
        assert_eq!(b[0], 3);
        assert_eq!(u64::from_le_bytes(b[8..16].try_into().unwrap()), 9);
        assert_eq!(f64::from_le_bytes(b[16..24].try_into().unwrap()), 4.0);
        let i32_at = |i: usize| i32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        assert_eq!(
            [i32_at(32), i32_at(36), i32_at(40), i32_at(44)],
            [0, 1, 0, 0]
        );
        let len = u32::from_le_bytes(b[48..52].try_into().unwrap()) as usize;
        let cols = u32::from_le_bytes(b[52..56].try_into().unwrap());
        assert_eq!(cols, 3);
        assert_eq!(len % 4, 0);
        let desc: serde_json::Value = serde_json::from_slice(&b[56..56 + len]).unwrap();
        let d = &desc["overlays"];
        assert_eq!(d[0]["name"], "w");
        assert_eq!(d[0]["kind"], "vector");
        assert_eq!(d[0]["options"]["speed"], "3");
        assert!(d[0]["error"].is_null());
        assert_eq!(d[1]["kind"], "scalar");
        assert!(d[1]["error"].as_str().unwrap().contains("DUST"));
        assert_eq!(desc["problems"][0]["line"], 3);
        let f: Vec<f32> = b[56 + len..]
            .chunks(4)
            .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        assert_eq!(f.len(), 6);
        assert_eq!(&f[..3], &[1.0, -0.5, 2.0]);
        assert!(f[3].is_nan() && f[4].is_nan() && f[5].is_nan());
    }

    #[test]
    fn a_sample_of_the_wrong_size_is_an_error() {
        let (o, _) = parse("; @logos:overlay d scalar dust\n");
        let bounds = Bounds {
            min_pxcor: -1,
            max_pxcor: 1,
            min_pycor: -1,
            max_pycor: 1,
        };
        let b = encode(1, None, bounds, &o, &[], &[list(&[1.0, 2.0])]);
        let len = u32::from_le_bytes(b[48..52].try_into().unwrap()) as usize;
        let desc: serde_json::Value = serde_json::from_slice(&b[56..56 + len]).unwrap();
        assert!(
            desc["overlays"][0]["error"]
                .as_str()
                .unwrap()
                .contains("per patch")
        );
        assert_eq!(b.len(), 56 + len + 9 * 4);
    }

    #[test]
    fn a_show_reporter_says_whether_an_overlay_is_drawn() {
        let (o, _) = parse(
            "; @logos:overlay a scalar x show=show-wind?\n; @logos:overlay b scalar y\n; @logos:overlay c scalar z show=count-it\n",
        );
        // The columns first, then the show reporters of the overlays that have one.
        let asked = sample_reporters(&o);
        assert_eq!(&asked[3..], ["show-wind?", "count-it"]);
        let bounds = Bounds {
            min_pxcor: 0,
            max_pxcor: 0,
            min_pycor: 0,
            max_pycor: 0,
        };
        let values = [
            list(&[1.0]),
            list(&[2.0]),
            list(&[3.0]),
            Ok(NlValue::Boolean(false)),
            Ok(NlValue::Number(4.0)),
        ];
        let b = encode(1, None, bounds, &o, &[], &values);
        let len = u32::from_le_bytes(b[48..52].try_into().unwrap()) as usize;
        let desc: serde_json::Value = serde_json::from_slice(&b[56..56 + len]).unwrap();
        let d = &desc["overlays"];
        assert_eq!(d[0]["shown"], false);
        assert!(d[0]["error"].is_null());
        assert_eq!(d[1]["shown"], true);
        assert_eq!(d[2]["shown"], false);
        assert!(
            d[2]["error"]
                .as_str()
                .unwrap()
                .contains("isn't true or false")
        );
    }

    #[test]
    fn a_show_global_that_is_not_set_yet_hides_the_overlay_without_an_error() {
        // NetLogo's globals are 0 until the model sets them, as before setup.
        let (o, _) = parse("; @logos:overlay dust scalar x show=storm?");
        let bounds = Bounds {
            min_pxcor: 0,
            max_pxcor: 0,
            min_pycor: 0,
            max_pycor: 0,
        };
        let described = |show: NlValue| {
            let b = encode(1, None, bounds, &o, &[], &[list(&[1.0]), Ok(show)]);
            let len = u32::from_le_bytes(b[48..52].try_into().unwrap()) as usize;
            let desc: serde_json::Value = serde_json::from_slice(&b[56..56 + len]).unwrap();
            desc["overlays"][0].clone()
        };
        let unset = described(NlValue::Number(0.0));
        assert_eq!(unset["shown"], false);
        assert!(unset["error"].is_null(), "{unset}");
        // Any other number is still a mistake in the declaration, and said so.
        let odd = described(NlValue::Number(1.0));
        assert_eq!(odd["shown"], false);
        assert!(odd["error"].is_string(), "{odd}");
        let on = described(NlValue::Boolean(true));
        assert_eq!(on["shown"], true);
        assert!(on["error"].is_null(), "{on}");
    }
}

#[cfg(test)]
mod neutral_spelling {
    use super::*;

    #[test]
    fn view_overlay_is_the_tag_and_the_older_one_is_still_read() {
        let (new, problems) =
            parse("; @view-overlay wind vector wind-x wind-y color=white max=2\n");
        assert!(problems.is_empty(), "{problems:?}");
        let (old, problems) =
            parse("; @logos:overlay wind vector wind-x wind-y color=white max=2\n");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(new.len(), 1);
        assert_eq!(new[0].name, old[0].name);
        assert!(parse("; @view-overlays wind vector a b\n").0.is_empty());
    }
}
