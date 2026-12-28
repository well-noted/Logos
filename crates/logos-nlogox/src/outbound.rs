//! The one guard every outbound writer uses so an instructor's answer keys never leave the
//! instructor's own folder.
//!
//! Answer keys live in `<model>.experiments.toml`, in a preset's `keys = [{ question, expected, ..}]`.
//! Anything that makes a file for someone else (an assignment `.lga`, a submission `.lgs`, a
//! NetLogo export's Logos block, a Publish package, a replay file, a notebook's RO-Crate, a web
//! page) passes each file through [`scrub`] (strips them) or [`ensure_clean`] (refuses when a
//! file holds any, for writers whose files are hashed before they are written).
//!
//! The guard fails closed: a `*.experiments.toml` that is not UTF-8 or does not parse is an
//! error, not a pass-through, and a file the strip could not clear is an error.

use std::borrow::Cow;

use toml_edit::{DocumentMut, Item, Table, TableLike, Value};

/// The table key a preset keeps its answer keys under.
const KEYS: &str = "keys";

/// Whether `name` (a path or a bare file name) is a Logos settings file.
pub fn is_settings_file(name: &str) -> bool {
    base(name)
        .to_ascii_lowercase()
        .ends_with(".experiments.toml")
}

fn base(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

fn is_toml(name: &str) -> bool {
    base(name).to_ascii_lowercase().ends_with(".toml")
}

/// An entry that is an answer: a table with an `expected` and a `question`.
fn is_answer(t: &dyn TableLike) -> bool {
    t.contains_key("expected") && t.contains_key("question")
}

/// Whether `item` is a list holding at least one answer.
fn holds_answers(item: &Item) -> bool {
    match item {
        Item::ArrayOfTables(a) => a.iter().any(|t| is_answer(t)),
        Item::Value(Value::Array(a)) => a
            .iter()
            .any(|v| v.as_inline_table().is_some_and(|t| is_answer(t))),
        _ => false,
    }
}

/// Removes every answer list (a `keys` entry holding answers) under `t`; how many.
fn strip_table(t: &mut dyn TableLike) -> usize {
    let mut n = 0;
    let names: Vec<String> = t.iter().map(|(k, _)| k.to_owned()).collect();
    for k in names {
        if k == KEYS && t.get(&k).is_some_and(holds_answers) {
            t.remove(&k);
            n += 1;
        } else if let Some(child) = t.get_mut(&k) {
            n += strip_item(child);
        }
    }
    n
}

fn strip_item(item: &mut Item) -> usize {
    match item {
        Item::Table(t) => strip_table(t),
        Item::ArrayOfTables(a) => a.iter_mut().map(|t: &mut Table| strip_table(t)).sum(),
        Item::Value(v) => strip_value(v),
        Item::None => 0,
    }
}

fn strip_value(v: &mut Value) -> usize {
    match v {
        Value::InlineTable(t) => strip_table(t),
        Value::Array(a) => a.iter_mut().map(strip_value).sum(),
        _ => 0,
    }
}

/// Whether any table under `item` is an answer (the check after a strip, whatever its key).
fn has_answer(item: &Item) -> bool {
    match item {
        Item::Table(t) => table_has_answer(t),
        Item::ArrayOfTables(a) => a.iter().any(|t| table_has_answer(t)),
        Item::Value(v) => value_has_answer(v),
        Item::None => false,
    }
}

fn table_has_answer(t: &dyn TableLike) -> bool {
    is_answer(t) || t.iter().any(|(_, i)| has_answer(i))
}

fn value_has_answer(v: &Value) -> bool {
    match v {
        Value::InlineTable(t) => table_has_answer(t),
        Value::Array(a) => a.iter().any(value_has_answer),
        _ => false,
    }
}

/// `text` (a settings file) without any preset's answer keys; unchanged, byte for byte, when it
/// has none. An error when it does not parse or when an answer is still in it after the strip.
pub fn strip_answer_keys(text: &str) -> Result<String, String> {
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e| format!("the settings do not parse, so they are not shared: {e}"))?;
    if strip_item(doc.as_item_mut()) == 0 {
        return if table_has_answer(doc.as_table()) {
            Err("an answer key is in the settings where it cannot be removed, so they are not shared".into())
        } else {
            Ok(text.to_owned())
        };
    }
    let out = doc.to_string();
    if table_has_answer(doc.as_table()) {
        return Err(
            "an answer key is in the settings where it cannot be removed, so they are not shared"
                .into(),
        );
    }
    Ok(out)
}

/// `bytes` of the file `name` as it may leave the instructor's folder: a TOML file without any
/// answer keys, any other file as it is. Borrowed when nothing changed. An error when a TOML
/// file named `*.experiments.toml` cannot be read as TOML, or any TOML file that cannot be
/// parsed holds the word `expected` (fail closed).
pub fn scrub<'a>(name: &str, bytes: &'a [u8]) -> Result<Cow<'a, [u8]>, String> {
    if !is_toml(name) {
        return Ok(Cow::Borrowed(bytes));
    }
    let settings = is_settings_file(name);
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Err(format!(
            "{name} is not UTF-8 text, so it cannot be checked for answer keys"
        ));
    };
    match strip_answer_keys(text) {
        Ok(out) if out == text => Ok(Cow::Borrowed(bytes)),
        Ok(out) => Ok(Cow::Owned(out.into_bytes())),
        Err(e) if settings || text.contains("expected") => Err(format!("{name}: {e}")),
        Err(_) => Ok(Cow::Borrowed(bytes)),
    }
}

/// [`scrub`] for text.
pub fn scrub_text(name: &str, text: &str) -> Result<String, String> {
    Ok(String::from_utf8_lossy(&scrub(name, text.as_bytes())?).into_owned())
}

/// Ok when `bytes` of `name` hold no answer key; an error when [`scrub`] would change them or
/// cannot clear them. For writers that hash a file before writing it and so cannot rewrite it.
pub fn ensure_clean(name: &str, bytes: &[u8]) -> Result<(), String> {
    match scrub(name, bytes)? {
        Cow::Borrowed(_) => Ok(()),
        Cow::Owned(_) => Err(format!("{name} holds an answer key, so it is not shared")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYED: &str = "format = 1\n\n[presets.\"Part A\"]\ninstructions = \"Do it\"\nquestions = [\"How many?\"]\nkeys = [\n  { question = \"How many?\", expected = \"CANARY-91\", tolerance = 5.0 },\n]\n\n[presets.B]\nquestions = [\"Why?\"]\n";

    #[test]
    fn strips_keys_from_every_preset_and_keeps_the_rest() {
        let out = strip_answer_keys(KEYED).unwrap();
        assert!(
            !out.contains("CANARY") && !out.contains("expected") && !out.contains("keys"),
            "{out}"
        );
        assert!(
            out.contains("instructions = \"Do it\"") && out.contains("[presets.B]"),
            "{out}"
        );
    }

    #[test]
    fn a_file_without_keys_is_unchanged_byte_for_byte() {
        let plain = "# note\nformat = 1\n[presets.B]\nquestions = [\"Why?\"]\n";
        assert_eq!(strip_answer_keys(plain).unwrap(), plain);
        assert!(matches!(
            scrub("x.experiments.toml", plain.as_bytes()).unwrap(),
            Cow::Borrowed(_)
        ));
    }

    #[test]
    fn keys_in_an_array_of_tables_or_nested_place_are_found_too() {
        let t = "[[presets.A.keys]]\nquestion = \"q\"\nexpected = \"CANARY\"\n";
        // Not under the name the app writes, but still an answer: it goes.
        let out = strip_answer_keys(t);
        assert!(out.is_err() || !out.unwrap().contains("CANARY"));
        let nested =
            "[experiments.e.presets.A]\nkeys = [{ question = \"q\", expected = \"CANARY\" }]\n";
        assert!(!strip_answer_keys(nested).unwrap().contains("CANARY"));
    }

    #[test]
    fn an_answer_under_another_name_is_refused_not_passed() {
        let t = "[presets.A]\nsecret = [{ question = \"q\", expected = \"CANARY\" }]\n";
        assert!(strip_answer_keys(t).is_err());
        assert!(scrub("a.experiments.toml", t.as_bytes()).is_err());
    }

    #[test]
    fn settings_that_do_not_parse_or_are_not_text_fail_closed() {
        assert!(scrub("a.experiments.toml", b"[presets.A\nkeys = [").is_err());
        assert!(scrub("a.experiments.toml", &[0xff, 0xfe, 0x00]).is_err());
        // Other files are not touched, and another TOML that does not parse passes unless it mentions an answer.
        assert!(scrub("a.csv", b"keys, expected").is_ok());
        assert!(scrub("other.toml", b"[x\n").is_ok());
        assert!(scrub("other.toml", b"[x\nexpected = ").is_err());
    }

    #[test]
    fn ensure_clean_refuses_what_scrub_would_change() {
        assert!(ensure_clean("m.experiments.toml", KEYED.as_bytes()).is_err());
        assert!(ensure_clean("m.experiments.toml", b"format = 1\n").is_ok());
        assert!(ensure_clean("m.nlogox", b"expected keys").is_ok());
    }
}
