//! The hover and tap cards of the views as capabilities: read them, add one, remove one.
//!
//! A model's `; @view-hover <agents> <reporter> "<label>" ["<note>"] [decimals=<n>]` comment lines say what a card shows when the
//! pointer rests on a turtle or a link (docs/view-hover.md). The lines are comments, so NetLogo ignores them and a model's numbers do
//! not depend on them. The tag names no tool, so other NetLogo-compatible tools can adopt it. As with the view hints, only these lines change in an edit (every other line is kept byte for byte, line endings
//! included), and a reporter may only read the model.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::edit::{Edit, EditSpec};
use crate::view_hints::{is_reader, q, words};
use crate::{CallError, Capability, Category, Context, ErrorKind};

/// One row of a card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HoverRow {
    /// `turtles`, `links`, a breed's plural name, or `patches` (read, but no card is drawn for patches). Lower case.
    pub agents: String,
    /// A turtle or link variable, or a reporter with no inputs, run in the agent's context. It may only read.
    pub reporter: String,
    /// The words before the value on the card.
    pub label: String,
    /// Small text after the value, such as units.
    #[serde(default)]
    pub note: Option<String>,
    /// Digits after the point (0 to 10), asked for as `precision (<reporter>) <n>`.
    #[serde(default)]
    pub decimals: Option<u8>,
}

/// A hover line that is not understood: kept as it is.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct HoverLeftover {
    /// The line's number, counting from 1.
    pub line: usize,
    pub text: String,
    /// What is wrong, in words for the person who wrote the line.
    pub why: String,
}

/// The hover lines of a model's code.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct HoverDoc {
    pub rows: Vec<HoverRow>,
    pub leftover: Vec<HoverLeftover>,
}

/// The breeds a model declares (plural and singular names) and the names of its procedures, lower case.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BreedTable {
    pub turtle: Vec<(String, String)>,
    pub link: Vec<(String, String)>,
    /// The model's own procedures and reporters: a card may not call one, because `workspace.observe` keeps the random numbers of a run
    /// but not the world, and a model's procedure could change the world.
    pub procedures: Vec<String>,
}

impl BreedTable {
    pub fn of(code: &str) -> BreedTable {
        let mut t = BreedTable::default();
        let structure = logos_syntax::structure_of([code]);
        t.procedures = structure
            .procedures
            .iter()
            .map(|(name, _, _)| name.to_ascii_lowercase())
            .collect();
        for b in structure.breeds {
            let plural = b.name.to_ascii_lowercase();
            let singular = b
                .singular
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_else(|| plural.clone());
            if b.is_link {
                t.link.push((plural, singular));
            } else {
                t.turtle.push((plural, singular));
            }
        }
        t
    }

    fn has(&self, plural: &str) -> bool {
        self.turtle
            .iter()
            .chain(&self.link)
            .any(|(p, _)| p == plural)
    }
}

const TAG: &str = "@view-hover";

fn tag_of(line: &str) -> Option<&'static str> {
    let t = line.trim_start();
    if !t.starts_with(';') {
        return None;
    }
    let rest = t.trim_start_matches(';').trim_start();
    (rest.starts_with(TAG)
        && rest[TAG.len()..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace))
    .then_some(TAG)
}

/// Whether a line of code is a hover line: after leading spaces and `;`s it starts with `@view-hover`
/// followed by a space or the end of the line.
pub fn is_hover_line(line: &str) -> bool {
    tag_of(line.trim_end_matches('\r')).is_some()
}

/// Checks a row: the agentset is one the model has, the reporter only reads, the words are not empty and the digits are 0 to 10.
pub fn check(r: &HoverRow, breeds: &BreedTable) -> Result<(), String> {
    let a = r.agents.to_ascii_lowercase();
    if !(["turtles", "links", "patches"].contains(&a.as_str()) || breeds.has(&a)) {
        return Err(format!("\"{}\" is not a breed in this model", r.agents));
    }
    if r.reporter.trim().is_empty() {
        return Err("the value to show is missing".into());
    }
    if !is_reader(&r.reporter) {
        return Err("the value may only be read from the model, not changed".into());
    }
    if let Some(p) = r
        .reporter
        .to_ascii_lowercase()
        .split(|c: char| c.is_whitespace() || "[]()".contains(c))
        .find(|w| breeds.procedures.iter().any(|p| p == w))
    {
        return Err(format!(
            "the value may not call the model's own procedure \"{p}\": it could change the model"
        ));
    }
    if r.label.trim().is_empty() {
        return Err("the label is missing".into());
    }
    if r.decimals.is_some_and(|d| d > 10) {
        return Err("decimals must be a whole number from 0 to 10".into());
    }
    if r.note.as_deref().is_some_and(|n| n.contains('\n')) {
        return Err("the note must be on one line".into());
    }
    Ok(())
}

fn parse_line(line: &str, tag: &str, breeds: &BreedTable) -> Result<HoverRow, String> {
    let rest = line.trim_start().trim_start_matches(';').trim_start();
    let w = words(rest[tag.len()..].trim());
    if w.len() < 3 {
        return Err("a hover line needs the agents, the value and a quoted label".into());
    }
    let mut note = None;
    let mut decimals = None;
    for x in &w[3..] {
        if let Some(n) = x.strip_prefix("decimals=") {
            decimals = Some(
                n.parse::<u8>()
                    .ok()
                    .filter(|d| *d <= 10)
                    .ok_or("decimals must be a whole number from 0 to 10")?,
            );
        } else if let Some((k, _)) = x.split_once('=')
            && !k.is_empty()
            && k.chars().all(|c| c.is_ascii_lowercase() || c == '-')
        {
            return Err(format!("\"{k}\" is not an option of a hover line"));
        } else if note.is_none() {
            note = Some(x.clone());
        } else {
            return Err("a hover line has at most one note".into());
        }
    }
    let row = HoverRow {
        agents: w[0].to_ascii_lowercase(),
        reporter: w[1].clone(),
        label: w[2].clone(),
        note,
        decimals,
    };
    check(&row, breeds)?;
    Ok(row)
}

/// The hover lines in a model's code.
pub fn parse(code: &str) -> HoverDoc {
    let breeds = BreedTable::of(code);
    let mut d = HoverDoc::default();
    for (i, raw) in code.split('\n').enumerate() {
        let line = raw.trim_end_matches('\r');
        let Some(tag) = tag_of(line) else { continue };
        match parse_line(line, tag, &breeds) {
            Ok(r) => d.rows.push(r),
            Err(why) => d.leftover.push(HoverLeftover {
                line: i + 1,
                text: line.to_owned(),
                why,
            }),
        }
    }
    d
}

fn line_of(r: &HoverRow) -> String {
    let reporter = if r.reporter.contains(char::is_whitespace) || r.reporter.contains('"') {
        q(&r.reporter)
    } else {
        r.reporter.clone()
    };
    let mut s = format!("; @view-hover {} {} {}", r.agents, reporter, q(&r.label));
    if let Some(n) = &r.note {
        s.push(' ');
        s.push_str(&q(n));
    }
    if let Some(d) = r.decimals {
        s.push_str(&format!(" decimals={d}"));
    }
    s
}

/// The code with its hover lines replaced by those of `d`: where the first hover line was (or at the top when there was none), every
/// other line untouched and the file's line endings kept. A line that is not understood is kept as it is.
pub fn write(code: &str, d: &HoverDoc) -> String {
    let crlf = code.contains("\r\n");
    let lines: Vec<&str> = code.split('\n').collect();
    let first = lines.iter().position(|l| is_hover_line(l));
    let kept: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| !is_hover_line(l))
        .collect();
    let mut block: Vec<String> = d.rows.iter().map(line_of).collect();
    block.extend(d.leftover.iter().map(|l| l.text.clone()));
    if crlf {
        block = block.into_iter().map(|l| format!("{l}\r")).collect();
    }
    if block.is_empty() && first.is_none() {
        return code.to_owned();
    }
    if first.is_none() && kept.len() == 1 && kept[0].is_empty() {
        return format!("{}\n", block.join("\n"));
    }
    let at = first.unwrap_or(0);
    let mut out: Vec<String> = kept[..at].iter().map(|s| (*s).to_owned()).collect();
    out.extend(block);
    out.extend(kept[at..].iter().map(|s| (*s).to_owned()));
    out.join("\n")
}

/// The code without any hover line: what must be the same before and after an edit.
pub fn strip(code: &str) -> String {
    code.split('\n')
        .filter(|l| !is_hover_line(l))
        .collect::<Vec<_>>()
        .join("\n")
}

fn invalid(message: impl Into<String>) -> CallError {
    CallError::new(ErrorKind::InvalidParams, message)
}

/// Adds a row to the end of the model's hover lines.
pub fn add(d: &mut HoverDoc, mut r: HoverRow, breeds: &BreedTable) -> Result<String, String> {
    r.agents = r.agents.to_ascii_lowercase();
    check(&r, breeds)?;
    d.rows.push(r);
    Ok("Added a hover row".into())
}

/// Removes the `index`th row (counting from 0 in the order of the lines).
pub fn remove(d: &mut HoverDoc, index: usize) -> Result<String, String> {
    if index >= d.rows.len() {
        return Err(format!(
            "the model has no hover row number {index} (counting from 0)"
        ));
    }
    d.rows.remove(index);
    Ok(format!("Removed hover row {index}"))
}

// ------------------------------------------------------------------------------- the capabilities

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ViewHoverParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left out.
    pub model: Option<String>,
}

pub struct ModelViewHover;

impl Capability for ModelViewHover {
    const NAME: &'static str = "model.view_hover";
    const DESCRIPTION: &'static str = "Lists the rows of the hover and tap cards in the model's code (the `; @view-hover <agents> <reporter> \"<label>\" [\"<note>\"] [decimals=<n>]` comment lines): for turtles, links or a breed, a value shown on a card when the pointer rests on one. `rows` are numbered from 0 in the order of the lines; `leftover` are lines that are not understood, with what is wrong. Patch rows are read but no card is drawn for them yet.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = ViewHoverParams;
    type Output = HoverDoc;

    fn call(cx: &Context, p: ViewHoverParams) -> Result<HoverDoc, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let text = cx
            .host
            .text(&model)
            .ok_or_else(|| CallError::not_found(format!("cannot read {}", model.display())))?;
        let m = logos_nlogox::Nlogox::parse(text).map_err(|e| CallError::failed(e.to_string()))?;
        let code = m.code().map_err(|e| CallError::failed(e.to_string()))?;
        Ok(parse(&code))
    }
}

fn edit_code(
    m: &mut logos_nlogox::Nlogox,
    f: impl FnOnce(&mut HoverDoc, &BreedTable) -> Result<String, String>,
) -> Result<String, CallError> {
    let code = m.code().map_err(|e| CallError::failed(e.to_string()))?;
    let breeds = BreedTable::of(&code);
    let mut doc = parse(&code);
    let summary = f(&mut doc, &breeds).map_err(invalid)?;
    let new = write(&code, &doc);
    // Only the hover lines may change.
    if strip(&new) != strip(&code) {
        return Err(CallError::failed(
            "the edit would have changed more than the hover lines; nothing was changed",
        ));
    }
    if new != code {
        m.set_code(&new).map_err(|e| invalid(e.to_string()))?;
    }
    Ok(summary)
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddViewHoverParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left out.
    pub model: Option<String>,
    /// The row to add.
    pub row: HoverRow,
}

pub struct AddViewHover;

impl EditSpec for AddViewHover {
    const NAME: &'static str = "model.add_view_hover";
    const DESCRIPTION: &'static str = "Adds a row to the hover and tap cards (a `; @view-hover ...` comment line in the model's code): which agents (`turtles`, `links` or a breed's plural name), the variable or read-only reporter to show, its label, and optionally a note and digits after the point. Only these comment lines change: the model's own code and results never do. See model.view_hover for what is there.";
    type Params = AddViewHoverParams;

    fn model(p: &AddViewHoverParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut logos_nlogox::Nlogox, p: &AddViewHoverParams) -> Result<String, CallError> {
        edit_code(m, |d, b| add(d, p.row.clone(), b))
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveViewHoverParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left out.
    pub model: Option<String>,
    /// Which row, counting from 0 in the order model.view_hover lists them.
    pub index: usize,
}

pub struct RemoveViewHover;

impl EditSpec for RemoveViewHover {
    const NAME: &'static str = "model.remove_view_hover";
    const DESCRIPTION: &'static str = "Removes one row of the hover and tap cards (see model.view_hover for the numbers). Only the hover comment lines change.";
    type Params = RemoveViewHoverParams;

    fn model(p: &RemoveViewHoverParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut logos_nlogox::Nlogox, p: &RemoveViewHoverParams) -> Result<String, CallError> {
        edit_code(m, |d, _| remove(d, p.index))
    }
}

/// The capabilities in this module, in table order.
pub(crate) fn entries() -> Vec<crate::Entry> {
    vec![
        crate::entry::<ModelViewHover>(),
        crate::entry::<Edit<AddViewHover>>(),
        crate::entry::<Edit<RemoveViewHover>>(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../../../app/tests/fixtures/view-hover.json");

    #[test]
    fn every_fixture_line_reads_as_the_fixture_says() {
        let f: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        let head = f["code"].as_str().unwrap();
        let cases = f["cases"].as_array().unwrap();
        assert!(cases.len() > 10);
        for c in cases {
            let line = c["line"].as_str().unwrap();
            if c["hoverLine"] == serde_json::json!(false) {
                assert!(!is_hover_line(line), "{line}");
                continue;
            }
            assert!(is_hover_line(line), "{line}");
            let d = parse(&format!("{head}\n{line}\n"));
            if c["expect"].is_null() {
                assert!(d.rows.is_empty(), "{line}");
                assert_eq!(d.leftover.len(), 1, "{line}");
                assert_eq!(d.leftover[0].text, line);
            } else {
                assert!(d.leftover.is_empty(), "{line}: {:?}", d.leftover);
                assert_eq!(d.rows.len(), 1, "{line}");
                let r = &d.rows[0];
                let got = serde_json::json!({"agents": r.agents, "reporter": r.reporter, "label": r.label, "note": r.note, "decimals": r.decimals});
                assert_eq!(got, c["expect"], "{line}");
            }
        }
    }

    #[test]
    fn a_leftover_says_what_is_wrong() {
        let d = parse("breed [farmers farmer]\n; @view-hover settlers age \"Age\"\n");
        assert!(d.leftover[0].why.contains("not a breed in this model"));
        assert_eq!(d.leftover[0].line, 2);
    }

    #[test]
    fn rows_round_trip_and_only_the_hover_lines_change() {
        let f: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        let head = f["code"].as_str().unwrap();
        let code = format!(
            "{head}\n; @view-hover farmers wealth \"Wealth\" \"bushels\" decimals=0\n; keep me\n; @view-hover links link-length \"Length\"\n; @view-hover bad\n"
        );
        let d = parse(&code);
        assert_eq!(d.rows.len(), 2);
        assert_eq!(d.leftover.len(), 1);
        let w = write(&code, &d);
        // The lines move to where the first one was, so a leftover's line number may change; its text and reason do not.
        let back = parse(&w);
        assert_eq!(back.rows, d.rows);
        assert_eq!(
            back.leftover
                .iter()
                .map(|l| (&l.text, &l.why))
                .collect::<Vec<_>>(),
            d.leftover
                .iter()
                .map(|l| (&l.text, &l.why))
                .collect::<Vec<_>>()
        );
        assert_eq!(strip(&w), strip(&code));
    }

    #[test]
    fn a_model_with_no_hover_lines_gets_them_at_the_top_and_crlf_is_kept() {
        let code = "breed [farmers farmer]\r\nto setup\r\nend\r\n";
        let mut d = parse(code);
        let b = BreedTable::of(code);
        add(
            &mut d,
            HoverRow {
                agents: "Farmers".into(),
                reporter: "wealth".into(),
                label: "Wealth".into(),
                note: Some("bushels".into()),
                decimals: Some(1),
            },
            &b,
        )
        .unwrap();
        let w = write(code, &d);
        assert!(w.starts_with(
            "; @view-hover farmers wealth \"Wealth\" \"bushels\" decimals=1\r\nbreed"
        ));
        assert_eq!(strip(&w), strip(code));
        assert_eq!(parse(&w).rows, d.rows);
        assert_eq!(write(code, &HoverDoc::default()), code);
    }

    #[test]
    fn a_row_that_would_change_the_model_is_refused() {
        let code = "breed [farmers farmer]\n";
        let b = BreedTable::of(code);
        let mut d = HoverDoc::default();
        let row = |reporter: &str, agents: &str| HoverRow {
            agents: agents.into(),
            reporter: reporter.into(),
            label: "x".into(),
            note: None,
            decimals: None,
        };
        assert!(add(&mut d, row("ask turtles [ die ]", "farmers"), &b).is_err());
        assert!(add(&mut d, row("count turtles; die", "farmers"), &b).is_err());
        assert!(add(&mut d, row("age", "settlers"), &b).is_err());
        assert!(d.rows.is_empty());
    }
}
