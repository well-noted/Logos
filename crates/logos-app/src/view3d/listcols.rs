//! The lists a model reports for the 3D conversation view (docs/view3d-points.md): reporters without inputs that each report a list with
//! one entry per turn (the places, the speakers, the texts, the measured gaps), and single numbers for the markers. The values come from
//! `workspace.observe` (a copy of the random numbers), so reading never changes a run.

use logos_protocol::{NlValue, RpcError};
use serde_json::{Value as Json, json};

/// The most turns a list may hold, and the most reporters one call asks for.
pub const MAX_ENTRIES: usize = 50_000;
pub const MAX_ASKS: usize = 32;
/// The longest word a list entry may be (a hover text, cut by the model to about 90 characters).
pub const MAX_WORD: usize = 400;

/// A number that is not one, or is NaN, is -1e308 when it crosses the bridge: a list holding NaN made `workspace.observe` on NetLogo
/// never answer. The host turns it back into NaN (see `agentcols`).
const NO_NAN: &str = "map [ v -> ifelse-value (is-number? v) [ ifelse-value (v >= -1e300) [ v ] [ -1e308 ] ] [ -1e308 ] ]";

/// What a reporter reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ListKind {
    /// A list of numbers.
    Nums,
    /// A list of words or numbers, each read as text.
    Words,
    /// One number.
    One,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct ListAsk {
    /// A NetLogo reporter without inputs; it may only read the model.
    pub text: String,
    pub kind: ListKind,
}

/// The reporters one call observes, one for each ask, in order.
pub fn reporters(asks: &[ListAsk]) -> Result<Vec<String>, String> {
    if asks.len() > MAX_ASKS {
        return Err(format!("at most {MAX_ASKS} reporters at once"));
    }
    let mut out = Vec::new();
    for a in asks {
        let t = a.text.trim();
        let plain = !t.is_empty()
            && t.chars()
                .all(|c| c.is_ascii_alphanumeric() || "_?!*<>=-".contains(c));
        if !plain || !logos_capabilities::view_hints::is_reader(t) {
            return Err(format!(
                "{:?} is not a reporter that only reads the model",
                a.text
            ));
        }
        out.push(match a.kind {
            ListKind::Nums => format!("{NO_NAN} {t}"),
            ListKind::Words => format!("map [ v -> (word v) ] {t}"),
            ListKind::One => {
                format!("ifelse-value (is-number? {t}) [ {t} ] [ -1e308 ]")
            }
        });
    }
    Ok(out)
}

/// The answer, as JSON: `{"ticks": number or null, "columns": [...]}`. A column is `{"kind": "nums", "values": [number or null]}`
/// (null where the value is not a number), `{"kind": "words", "values": [string]}`, `{"kind": "one", "value": number or null}`, and
/// `"error"` instead when the reporter failed or reported something else than the ask said.
pub fn encode(
    ticks: Option<f64>,
    asks: &[ListAsk],
    values: &[Result<NlValue, RpcError>],
) -> Result<Json, String> {
    if values.len() != asks.len() {
        return Err("the engine answered with a different number of values".into());
    }
    let number = |x: &NlValue| match x {
        NlValue::Number(v) if *v > -1e307 && v.is_finite() => json!(v),
        _ => Json::Null,
    };
    let mut columns = Vec::new();
    for (a, v) in asks.iter().zip(values) {
        let col = match (a.kind, v) {
            (_, Err(e)) => json!({ "error": e.message }),
            (ListKind::One, Ok(x)) => json!({ "kind": "one", "value": number(x) }),
            (_, Ok(NlValue::List(items))) if items.len() > MAX_ENTRIES => {
                json!({ "error": format!("{} entries is more than the {MAX_ENTRIES} this view reads", items.len()) })
            }
            (ListKind::Nums, Ok(NlValue::List(items))) => {
                json!({ "kind": "nums", "values": items.iter().map(number).collect::<Vec<_>>() })
            }
            (ListKind::Words, Ok(NlValue::List(items))) => {
                let words: Vec<String> = items
                    .iter()
                    .map(|x| match x {
                        NlValue::String(s) => s.chars().take(MAX_WORD).collect(),
                        NlValue::Number(n) if *n > -1e307 => n.to_string(),
                        _ => String::new(),
                    })
                    .collect();
                json!({ "kind": "words", "values": words })
            }
            (_, Ok(_)) => json!({ "error": "the reporter does not report a list" }),
        };
        columns.push(col);
    }
    Ok(json!({ "ticks": ticks, "columns": columns }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(text: &str, kind: ListKind) -> ListAsk {
        ListAsk {
            text: text.into(),
            kind,
        }
    }

    fn nums(v: &[f64]) -> Result<NlValue, RpcError> {
        Ok(NlValue::List(
            v.iter().map(|x| NlValue::Number(*x)).collect(),
        ))
    }

    #[test]
    fn reporters_are_wrapped_so_a_bad_number_cannot_cross_the_bridge() {
        let r = reporters(&[
            ask("view3d-x", ListKind::Nums),
            ask("view3d-label", ListKind::Words),
            ask("topic-x", ListKind::One),
        ])
        .unwrap();
        assert!(r[0].ends_with(" view3d-x") && r[0].contains("-1e308"));
        assert_eq!(r[1], "map [ v -> (word v) ] view3d-label");
        assert!(r[2].starts_with("ifelse-value (is-number? topic-x)"));
        assert!(reporters(&[ask("die", ListKind::Nums)]).is_err());
        assert!(reporters(&[ask("a b", ListKind::Nums)]).is_err());
        assert!(reporters(&[ask("", ListKind::One)]).is_err());
        let many: Vec<ListAsk> = (0..MAX_ASKS + 1).map(|_| ask("x", ListKind::One)).collect();
        assert!(reporters(&many).is_err());
    }

    #[test]
    fn the_answer_keeps_exact_numbers_and_marks_what_is_not_one() {
        let asks = [
            ask("x", ListKind::Nums),
            ask("s", ListKind::Words),
            ask("t", ListKind::One),
            ask("bad", ListKind::Nums),
            ask("single", ListKind::Nums),
        ];
        let values = vec![
            nums(&[0.615, -1e308, 2.0]),
            Ok(NlValue::List(vec![
                NlValue::String("A, turn 1".into()),
                NlValue::Number(3.0),
            ])),
            Ok(NlValue::Number(1.5)),
            Err(RpcError {
                code: 1,
                message: "Nothing named BAD".into(),
                data: None,
            }),
            Ok(NlValue::Number(4.0)),
        ];
        let j = encode(Some(7.0), &asks, &values).unwrap();
        assert_eq!(j["ticks"], json!(7.0));
        let c = &j["columns"];
        assert_eq!(c[0]["values"], json!([0.615, null, 2.0]));
        assert_eq!(c[1]["values"], json!(["A, turn 1", "3"]));
        assert_eq!(c[2]["value"], json!(1.5));
        assert_eq!(c[3]["error"], json!("Nothing named BAD"));
        assert_eq!(c[4]["error"], json!("the reporter does not report a list"));
        assert!(encode(None, &asks, &values[..2]).is_err());
    }

    #[test]
    fn a_list_longer_than_the_limit_is_refused_not_sent() {
        let asks = [ask("x", ListKind::Nums)];
        let big = nums(&vec![1.0; MAX_ENTRIES + 1]);
        let j = encode(None, &asks, &[big]).unwrap();
        assert!(
            j["columns"][0]["error"]
                .as_str()
                .unwrap()
                .contains("more than")
        );
    }
}
