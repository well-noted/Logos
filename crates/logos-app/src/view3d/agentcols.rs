//! Per-agent numbers and words for the 3D network view (docs/view3d-network.md): the turtles of a breed, or the links, each with a
//! column per reporter the view asks for, as bytes the page reads without parsing text. The values come from `workspace.observe`
//! (a copy of the random numbers), so reading never changes a run.

use logos_protocol::{NlValue, RpcError};
use serde_json::{Value as Json, json};

/// The most agents a call returns, and the most reporters it is asked for.
pub const MAX_AGENTS: usize = 200_000;
pub const MAX_COLUMNS: usize = 64;
/// The most distinct words a word column holds (a variable with more is not a way to tell layers apart).
pub const MAX_WORDS: usize = 10_000;

/// A value that is not a number, or is NaN, is -1e308 in the lists that cross the bridge: a list holding NaN made `workspace.observe` on
/// NetLogo never answer. The host turns it back into NaN. (-9999 is a real value in many models, so it is not the mark.)
const NO_NAN: &str = "map [ v -> ifelse-value (is-number? v) [ ifelse-value (v >= -1e300) [ v ] [ -1e308 ] ] [ -1e308 ] ]";

/// What a reporter's values are: numbers (a column of f64, NaN where the value is not a number), or words (a column of indexes into a
/// table of the distinct words, in the order they first appear).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColumnKind {
    Num,
    Cat,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct ColumnAsk {
    /// A NetLogo reporter run for each agent; it may only read the model.
    pub text: String,
    pub kind: ColumnKind,
}

/// The agents a call is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    /// `turtles` or a turtle breed.
    Turtles(String),
    Links,
}

/// A name that is a NetLogo name and nothing else.
fn plain_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_?!*<>=-".contains(c))
}

pub fn parse_who(agents: &str) -> Result<Who, String> {
    match agents.trim() {
        "links" => Ok(Who::Links),
        "turtles" => Ok(Who::Turtles("turtles".into())),
        b if plain_name(b) && logos_capabilities::view_hints::is_reader(b) => {
            Ok(Who::Turtles(b.to_owned()))
        }
        other => Err(format!(
            "agents is `links`, `turtles` or a turtle breed's name, not {other:?}"
        )),
    }
}

/// The reporters one call observes, in order: the count of the agents (so a model with too many is not listed at all), the columns
/// that say which agents these are (a turtle's `who`; a link's two ends, its breed's number and whether it is directed), then one
/// column per asked reporter. Every list is over `sort <agents>`, so the columns line up.
pub fn reporters(who: &Who, breeds: &[String], asks: &[ColumnAsk]) -> Result<Vec<String>, String> {
    if asks.len() > MAX_COLUMNS {
        return Err(format!("at most {MAX_COLUMNS} reporters at once"));
    }
    if breeds
        .iter()
        .any(|b| !plain_name(b) || !logos_capabilities::view_hints::is_reader(b))
    {
        return Err("a breed is a name".into());
    }
    for a in asks {
        if !logos_capabilities::view_hints::is_reader(&a.text) {
            return Err(format!(
                "{:?} is not a reporter that only reads the model",
                a.text
            ));
        }
    }
    let set = match who {
        Who::Turtles(s) => s.as_str(),
        Who::Links => "links",
    };
    let guard =
        |list: String| format!("ifelse-value (count {set} > {MAX_AGENTS}) [ [] ] [ {list} ]");
    let over = |expr: &str| format!("map [ a -> [ {expr} ] of a ] sort {set}");
    let number = |expr: &str| format!("{NO_NAN} {}", over(expr));
    let mut out = vec![format!("count {set}")];
    match who {
        Who::Turtles(_) => out.push(guard(number("who"))),
        Who::Links => {
            out.push(guard(number("[ who ] of end1")));
            out.push(guard(number("[ who ] of end2")));
            let mut breed = String::from("0");
            for (i, b) in breeds.iter().enumerate().rev() {
                breed = format!("ifelse-value (breed = {b}) [ {} ] [ {breed} ]", i + 1);
            }
            out.push(guard(number(&breed)));
            out.push(guard(number(
                "ifelse-value is-directed-link? self [ 1 ] [ 0 ]",
            )));
        }
    }
    for a in asks {
        out.push(guard(match a.kind {
            ColumnKind::Num => number(&a.text),
            ColumnKind::Cat => over(&format!("(word {})", a.text)),
        }));
    }
    Ok(out)
}

fn pad(b: &mut Vec<u8>) {
    while !b.len().is_multiple_of(8) {
        b.push(0);
    }
}

/// The reply. All numbers are little endian. A description's length in bytes (u32), the number of agents `n` (u32), the description
/// (JSON `{"ticks": number or null, "kind": "turtles" or "links", "columns": [{"kind": "num" or "cat", "words": [string] (cat only),
/// "error": string or null}]}`, padded with spaces to a multiple of 8 bytes), then the columns, each padded with zero bytes to a
/// multiple of 8 bytes: for turtles `who` (f64); for links `end1` and `end2` (f64 each), the breed (u16: 0 for `links`, then the
/// breeds asked for from 1, 65535 when none) and `directed` (u8); then for each reporter a number column (f64, NaN where the value is
/// not a number) or a word column (u32 index into its `words`, 4294967295 where there is none). A reporter that failed is a column of
/// NaN or of missing words, with its error in the description.
pub fn encode(
    who: &Who,
    ticks: Option<f64>,
    asks: &[ColumnAsk],
    values: &[Result<NlValue, RpcError>],
) -> Result<Vec<u8>, String> {
    let fixed = match who {
        Who::Turtles(_) => 1,
        Who::Links => 4,
    };
    if values.len() != 1 + fixed + asks.len() {
        return Err("the engine answered with a different number of values".into());
    }
    let n = match &values[0] {
        Ok(NlValue::Number(n)) if *n >= 0.0 => *n as usize,
        Ok(_) => return Err("the engine did not say how many agents there are".into()),
        Err(e) => return Err(e.message.clone()),
    };
    if n > MAX_AGENTS {
        return Err(format!(
            "{n} agents is more than the {MAX_AGENTS} this view reads"
        ));
    }
    let list = |v: &Result<NlValue, RpcError>| -> Result<Vec<NlValue>, String> {
        match v {
            Ok(NlValue::List(items)) if items.len() == n => Ok(items.clone()),
            Ok(_) => Err("the reporter isn't a value per agent".into()),
            Err(e) => Err(e.message.clone()),
        }
    };
    let number = |x: &NlValue| match x {
        NlValue::Number(v) if *v > -1e307 => *v,
        _ => f64::NAN,
    };
    let mut ids: Vec<Vec<f64>> = Vec::new();
    for v in &values[1..1 + fixed] {
        let l = list(v).map_err(|e| format!("the agents' own columns: {e}"))?;
        ids.push(l.iter().map(number).collect());
    }
    let mut body: Vec<u8> = Vec::new();
    let wide = if *who == Who::Links { 2 } else { 1 };
    for c in ids.iter().take(wide) {
        for v in c {
            body.extend_from_slice(&v.to_le_bytes());
        }
    }
    if *who == Who::Links {
        for v in &ids[2] {
            let b = if v.is_nan() { u16::MAX } else { *v as u16 };
            body.extend_from_slice(&b.to_le_bytes());
        }
        pad(&mut body);
        body.extend(ids[3].iter().map(|v| u8::from(*v == 1.0)));
        pad(&mut body);
    }
    let mut columns: Vec<Json> = Vec::new();
    for (a, v) in asks.iter().zip(&values[1 + fixed..]) {
        let got = list(v);
        let error = got.as_ref().err().cloned();
        match a.kind {
            ColumnKind::Num => {
                for i in 0..n {
                    let x = match &got {
                        Ok(l) => number(&l[i]),
                        Err(_) => f64::NAN,
                    };
                    body.extend_from_slice(&x.to_le_bytes());
                }
                columns.push(json!({ "kind": "num", "error": error }));
            }
            ColumnKind::Cat => {
                let mut words: Vec<String> = Vec::new();
                let mut seen: std::collections::HashMap<String, u32> = Default::default();
                let mut col: Vec<u32> = vec![u32::MAX; n];
                let mut error = error;
                let mut overflow = false;
                if let Ok(l) = &got {
                    for (slot, x) in col.iter_mut().zip(l) {
                        let w = match x {
                            NlValue::String(s) => s.clone(),
                            NlValue::Number(v) if *v > -1e307 => v.to_string(),
                            _ => continue,
                        };
                        let i = match seen.get(&w) {
                            Some(i) => *i,
                            None if words.len() >= MAX_WORDS => {
                                overflow = true;
                                break;
                            }
                            None => {
                                words.push(w.clone());
                                seen.insert(w, words.len() as u32 - 1);
                                words.len() as u32 - 1
                            }
                        };
                        *slot = i;
                    }
                }
                if overflow {
                    error = Some(format!("more than {MAX_WORDS} different values"));
                    col = vec![u32::MAX; n];
                    words.clear();
                }
                for v in col {
                    body.extend_from_slice(&v.to_le_bytes());
                }
                columns.push(json!({ "kind": "cat", "words": words, "error": error }));
            }
        }
        pad(&mut body);
    }
    pad(&mut body);
    let kind = if *who == Who::Links {
        "links"
    } else {
        "turtles"
    };
    let mut desc = serde_json::to_vec(&json!({ "ticks": ticks, "kind": kind, "columns": columns }))
        .unwrap_or_default();
    while !desc.len().is_multiple_of(8) {
        desc.push(b' ');
    }
    let mut out = Vec::with_capacity(8 + desc.len() + body.len());
    out.extend_from_slice(&(desc.len() as u32).to_le_bytes());
    out.extend_from_slice(&(n as u32).to_le_bytes());
    out.extend_from_slice(&desc);
    out.extend_from_slice(&body);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nums(v: &[f64]) -> Result<NlValue, RpcError> {
        Ok(NlValue::List(
            v.iter().map(|x| NlValue::Number(*x)).collect(),
        ))
    }

    fn ask(text: &str, kind: ColumnKind) -> ColumnAsk {
        ColumnAsk {
            text: text.into(),
            kind,
        }
    }

    fn f64s(b: &[u8]) -> Vec<f64> {
        b.chunks(8)
            .map(|c| f64::from_le_bytes(c.try_into().unwrap()))
            .collect()
    }

    #[test]
    fn links_come_back_with_ends_breed_directed_numbers_and_words() {
        let asks = [ask("pounds", ColumnKind::Num), ask("kind", ColumnKind::Cat)];
        let values = vec![
            Ok(NlValue::Number(3.0)),
            nums(&[0.0, 0.0, 1.0]),
            nums(&[1.0, 2.0, 2.0]),
            nums(&[1.0, 2.0, 1.0]),
            nums(&[1.0, 0.0, 0.0]),
            nums(&[10.5, -1e308, 7.0]),
            Ok(NlValue::List(vec![
                NlValue::String("a".into()),
                NlValue::String("b".into()),
                NlValue::String("a".into()),
            ])),
        ];
        let bytes = encode(&Who::Links, Some(4.0), &asks, &values).unwrap();
        let dl = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
        let n = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        assert_eq!((n, dl % 8), (3, 0));
        let desc: Json = serde_json::from_slice(&bytes[8..8 + dl]).unwrap();
        assert_eq!(desc["ticks"], 4.0);
        assert_eq!(desc["kind"], "links");
        assert_eq!(desc["columns"][1]["words"], json!(["a", "b"]));
        let body = &bytes[8 + dl..];
        // end1, end2 (3 f64 each), breed (3 u16 padded to 8), directed (3 u8 padded to 8), pounds (3 f64), kind (3 u32 padded to 16).
        assert_eq!(f64s(&body[0..24]), vec![0.0, 0.0, 1.0]);
        assert_eq!(f64s(&body[24..48]), vec![1.0, 2.0, 2.0]);
        assert_eq!(&body[48..54], &[1, 0, 2, 0, 1, 0]);
        assert_eq!(&body[56..59], &[1, 0, 0]);
        let pounds = f64s(&body[64..88]);
        assert_eq!(pounds[0], 10.5);
        assert!(pounds[1].is_nan(), "-1e308 is the guard's no value");
        assert_eq!(pounds[2], 7.0);
        let kind: Vec<u32> = body[88..100]
            .chunks(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        assert_eq!(kind, vec![0, 1, 0]);
        assert_eq!(body.len(), 104);
    }

    #[test]
    fn turtles_come_back_in_who_order_and_a_failed_reporter_is_all_nan_with_its_error() {
        let asks = [ask("size", ColumnKind::Num)];
        let values = vec![
            Ok(NlValue::Number(2.0)),
            nums(&[0.0, 1.0]),
            Err(RpcError {
                code: -1,
                message: "boom".into(),
                data: None,
            }),
        ];
        let bytes = encode(&Who::Turtles("turtles".into()), None, &asks, &values).unwrap();
        let dl = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
        let desc: Json = serde_json::from_slice(&bytes[8..8 + dl]).unwrap();
        assert_eq!(desc["columns"][0]["error"], "boom");
        let body = f64s(&bytes[8 + dl..]);
        assert_eq!(&body[0..2], &[0.0, 1.0]);
        assert!(body[2].is_nan() && body[3].is_nan());
    }

    #[test]
    fn too_many_agents_or_a_wrong_number_of_values_is_an_error() {
        let asks: [ColumnAsk; 0] = [];
        let big = vec![Ok(NlValue::Number(200_001.0)), Ok(NlValue::List(vec![]))];
        let e = encode(&Who::Turtles("turtles".into()), None, &asks, &big).unwrap_err();
        assert!(e.contains("200000"), "{e}");
        assert!(encode(&Who::Links, None, &asks, &big).is_err());
    }

    #[test]
    fn what_is_asked_for_is_checked_before_anything_is_sent() {
        assert_eq!(parse_who("links").unwrap(), Who::Links);
        assert_eq!(
            parse_who(" households ").unwrap(),
            Who::Turtles("households".into())
        );
        assert!(parse_who("turtles with [ true ]").is_err());
        assert!(parse_who("die").is_err());
        let w = Who::Links;
        let breeds = vec!["beluga-links".to_owned(), "help-links".to_owned()];
        let r = reporters(&w, &breeds, &[ask("pounds", ColumnKind::Num)]).unwrap();
        assert_eq!(r.len(), 1 + 4 + 1);
        assert_eq!(r[0], "count links");
        assert!(r[3].contains("ifelse-value (breed = beluga-links) [ 1 ]"));
        assert!(r[3].contains("(breed = help-links) [ 2 ]"));
        assert!(r[5].contains("[ pounds ] of a"));
        assert!(reporters(&w, &breeds, &[ask("ask turtles [ die ]", ColumnKind::Num)]).is_err());
        let many: Vec<ColumnAsk> = (0..=MAX_COLUMNS)
            .map(|_| ask("who", ColumnKind::Num))
            .collect();
        assert!(reporters(&w, &breeds, &many).is_err());
        assert!(reporters(&w, &["x y".to_owned()], &[]).is_err());
    }
}

#[cfg(test)]
mod fixture {
    use super::*;

    /// The bytes the page's reader is tested with (app/tests/network3dlogic.test.ts), matching the
    /// layout above.
    const HEX: &str = include_str!("../../../../app/tests/fixtures/agent-columns-links.hex");

    #[test]
    fn the_bytes_are_the_ones_the_page_reads() {
        let asks = [
            ColumnAsk {
                text: "pounds".into(),
                kind: ColumnKind::Num,
            },
            ColumnAsk {
                text: "kind".into(),
                kind: ColumnKind::Cat,
            },
        ];
        let l = |v: &[f64]| -> Result<NlValue, RpcError> {
            Ok(NlValue::List(
                v.iter().map(|x| NlValue::Number(*x)).collect(),
            ))
        };
        let values = vec![
            Ok(NlValue::Number(3.0)),
            l(&[0.0, 0.0, 1.0]),
            l(&[1.0, 2.0, 2.0]),
            l(&[1.0, 0.0, 2.0]),
            l(&[1.0, 0.0, 0.0]),
            l(&[10.5, -1e308, 7.0]),
            Ok(NlValue::List(
                ["a", "b", "a"]
                    .iter()
                    .map(|s| NlValue::String((*s).into()))
                    .collect(),
            )),
        ];
        let bytes = encode(&Who::Links, Some(4.0), &asks, &values).unwrap();
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, HEX.trim());
    }
}
