//! JSON: the values the requests are written in and the replies read from, the schemas a model
//! gives (checked, and made strict as the extension makes them), and JSON as NetLogo values.

use super::*;

/// A schema given as text, checked and made strict as the extension makes it: every object
/// lists all its properties as required and allows no others (OpenAI and Anthropic require
/// it; the extension does it for every provider).
pub(super) fn schema(text: &str, who: &str) -> std::result::Result<J, String> {
    let v = parse(text.trim()).map_err(|e| format!("{who}: Schema is not valid JSON: {e}"))?;
    if !v.is_object() {
        let kind = match v {
            J::Array(_) => "an array",
            J::String(_) => "a string",
            J::Number(_) => "a number",
            J::Bool(_) => "a boolean",
            _ => "null",
        };
        return Err(format!(
            "{who}: Schema must be a JSON object, but got {kind}. Example: {{\"type\":\"object\",\"properties\":{{\"action\":{{\"type\":\"string\"}}}}}}"
        ));
    }
    check_schema(&v, "$", who)?;
    Ok(strict(v))
}

pub(super) fn check_schema(v: &J, at: &str, who: &str) -> std::result::Result<(), String> {
    const TYPES: [&str; 7] = [
        "object", "array", "string", "number", "integer", "boolean", "null",
    ];
    if let Some(e) = v.get("enum")
        && !e.as_array().is_some_and(|xs| !xs.is_empty())
    {
        return Err(format!("{who}: 'enum' at {at} must be a non-empty array"));
    }
    let kind = v.get("type").and_then(J::as_str);
    match kind {
        Some("object") => {
            let props = match v.get("properties").and_then(J::as_object) {
                Some(p) if !p.is_empty() => p,
                _ => {
                    return Err(format!(
                        "{who}: schema of type 'object' is missing 'properties'. An object schema with no properties constrains nothing, so no provider can enforce it."
                    ));
                }
            };
            for (k, p) in props {
                check_schema(p, &format!("{at}.{k}"), who)?;
            }
        }
        Some("array") => {
            let items = v.get("items").ok_or_else(|| {
                format!("{who}: schema of type 'array' at {at} is missing 'items'")
            })?;
            check_schema(items, &format!("{at}[]"), who)?;
        }
        Some(t) if TYPES.contains(&t) => {}
        Some(t) => {
            return Err(format!(
                "{who}: unsupported type '{t}' at {at}. Supported: {}",
                TYPES.join(", ")
            ));
        }
        None if v.get("enum").is_some() => {}
        None => return Err(format!("{who}: schema at {at} has no 'type'")),
    }
    Ok(())
}

pub(super) fn strict(v: J) -> J {
    let J::Object(mut fields) = v else {
        return v;
    };
    if let Some(items) = fields.get_mut("items") {
        *items = strict(items.take());
    }
    if let Some(J::Object(props)) = fields.get_mut("properties") {
        for p in props.values_mut() {
            *p = strict(p.take());
        }
    }
    if fields.get("type").and_then(J::as_str) == Some("object") {
        let names: Vec<J> = fields
            .get("properties")
            .and_then(J::as_object)
            .map(|props| props.keys().map(|k| jstr(k)).collect())
            .unwrap_or_default();
        fields.insert("additionalProperties".into(), J::Bool(false));
        fields.insert("required".into(), J::Array(names));
    }
    J::Object(fields)
}

/// JSON as NetLogo values: an object as a list of `[key value]` pairs, null as `""`.
pub(super) fn to_netlogo(v: &J) -> Value {
    match v {
        J::Null => Value::string(""),
        J::Bool(b) => Value::Boolean(*b),
        J::Number(n) => Value::Number(n.as_f64().unwrap_or(0.0)),
        J::String(s) => Value::string(s),
        J::Array(xs) => list(xs.iter().map(to_netlogo).collect()),
        J::Object(fields) => list(
            fields
                .iter()
                .map(|(k, v)| list(vec![Value::string(k), to_netlogo(v)]))
                .collect(),
        ),
    }
}

/// JSON values, which the requests are written in and the replies read from. `serde_json`
/// keeps an object's members sorted by name; JSON doesn't give them an order.
pub(super) type J = serde_json::Value;

/// A JSON string.
pub(super) fn jstr(s: &str) -> J {
    J::String(s.to_owned())
}

/// A JSON number, whole numbers as integers (`4000`, not `4000.0`), as the extension sends
/// them.
pub(super) fn jnum(n: f64) -> J {
    if n.fract() == 0.0 && n.abs() < 9.0e15 {
        J::from(n as i64)
    } else {
        serde_json::Number::from_f64(n).map_or(J::Null, J::Number)
    }
}

/// A JSON object.
pub(super) fn jobj<K: Into<String>>(fields: impl IntoIterator<Item = (K, J)>) -> J {
    J::Object(fields.into_iter().map(|(k, v)| (k.into(), v)).collect())
}

/// Reads one JSON value, the whole text, strictly.
pub(super) fn parse(text: &str) -> std::result::Result<J, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}
