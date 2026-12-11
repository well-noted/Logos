//! The `.nlogox` diff by element: what changed in a model file, named the
//! way a modeler thinks of it: procedures and declarations of the code, the Info tab, widgets,
//! BehaviorSpace experiments and the file's other sections. Approval cards show it.

use std::collections::BTreeMap;

use logos_nlogox::{Element, Nlogox};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Lines of unchanged text shown around each changed line.
const CONTEXT: usize = 2;
/// Above this many cells, a line diff shows the old and new text as one block each.
const MAX_CELLS: usize = 4_000_000;
/// Values longer than this are shortened in the details.
const MAX_VALUE: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ElementPart {
    Code,
    Info,
    Widget,
    Experiment,
    /// Another section of the file, such as turtle shapes or preview commands.
    Section,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Added,
    Removed,
    Changed,
    /// Only its position or size changed (widgets).
    Moved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum LineKind {
    Same,
    Removed,
    Added,
    /// Lines left out between two hunks.
    Gap,
}

/// One line of a text diff, with its line numbers before and after (from 1, in the code or
/// the Info text).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub kind: LineKind,
    pub text: String,
    pub old: Option<usize>,
    pub new: Option<usize>,
}

/// One element that changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ElementChange {
    pub part: ElementPart,
    /// The element, as a modeler names it: `procedure go`, `globals`, `slider fertility`,
    /// `experiment N3-limit1`, `turtle shape house`.
    pub name: String,
    pub action: Action,
    /// For widgets, experiments and other elements: each setting that changed, as
    /// `setting: before → after`.
    pub details: Vec<String>,
    /// For code and Info: the changed lines with a little context.
    pub lines: Vec<DiffLine>,
}

/// The diff of two versions of a model file. `elements` is empty when they are the same.
pub fn model_diff(before: &str, after: &str) -> Option<Vec<ElementChange>> {
    if before == after {
        return Some(Vec::new());
    }
    let (a, b) = (Nlogox::parse(before).ok()?, Nlogox::parse(after).ok()?);
    let mut out = Vec::new();
    let code = (a.code().ok()?, b.code().ok()?);
    if code.0 != code.1 {
        out.extend(code_diff(&code.0, &code.1));
    }
    let info = (a.info().ok()?, b.info().ok()?);
    if info.0 != info.1 {
        out.push(ElementChange {
            part: ElementPart::Info,
            name: "Info tab".into(),
            action: Action::Changed,
            details: Vec::new(),
            lines: line_diff(&info.0, &info.1, 1, 1),
        });
    }
    out.extend(widget_diff(&a, &b));
    out.extend(keyed_diff(
        &a,
        &b,
        &a.experiment_elements(),
        &b.experiment_elements(),
        ElementPart::Experiment,
        "experiment",
    ));
    out.extend(other_sections(&a, &b));
    if out.is_empty() {
        // Something differs that no element accounts for, such as the order of procedures or
        // whitespace between sections: show the file's lines.
        out.push(ElementChange {
            part: ElementPart::Section,
            name: "file layout".into(),
            action: Action::Changed,
            details: Vec::new(),
            lines: line_diff(before, after, 1, 1),
        });
    }
    Some(out)
}

// ---- code -------------------------------------------------------------------------------

/// The code's elements: declarations and procedures by name, in file order.
fn code_elements(code: &str) -> Vec<(String, std::ops::Range<usize>)> {
    let file = logos_syntax::parse(code).source_file();
    let mut items: Vec<(String, std::ops::Range<usize>)> = Vec::new();
    for d in file.declarations() {
        let kw = d.keyword_lower();
        let name = match kw.as_str() {
            // Several breed declarations: name each by its breed.
            "breed" | "directed-link-breed" | "undirected-link-breed" => {
                let first = d.names().first().map(|t| t.text().to_ascii_lowercase());
                format!("{kw} {}", first.unwrap_or_default())
            }
            _ => kw,
        };
        items.push((name, d.span()));
    }
    for p in file.procedures() {
        let name = p
            .name()
            .map(|t| t.text().to_ascii_lowercase())
            .unwrap_or_default();
        let kind = if p.is_reporter() {
            "reporter"
        } else {
            "procedure"
        };
        items.push((format!("{kind} {name}"), p.span()));
    }
    items.sort_by_key(|(_, r)| r.start);
    items
}

fn line_at(text: &str, offset: usize) -> usize {
    text[..offset].matches('\n').count() + 1
}

fn code_diff(before: &str, after: &str) -> Vec<ElementChange> {
    let index = |code: &str| {
        let mut m: BTreeMap<String, Vec<std::ops::Range<usize>>> = BTreeMap::new();
        let mut order = Vec::new();
        for (name, r) in code_elements(code) {
            if !m.contains_key(&name) {
                order.push(name.clone());
            }
            m.entry(name).or_default().push(r);
        }
        (m, order)
    };
    let (old, old_order) = index(before);
    let (new, new_order) = index(after);
    let mut out = Vec::new();
    let text_of = |code: &str, rs: &[std::ops::Range<usize>]| {
        rs.iter()
            .map(|r| &code[r.clone()])
            .collect::<Vec<_>>()
            .join("\n")
    };
    let first_line = |code: &str, rs: &[std::ops::Range<usize>]| {
        rs.first().map_or(1, |r| line_at(code, r.start))
    };
    let mut names: Vec<&String> = old_order.iter().collect();
    names.extend(new_order.iter().filter(|n| !old.contains_key(*n)));
    for name in names {
        let (part, action, lines) = match (old.get(name), new.get(name)) {
            (Some(o), Some(n)) => {
                let (a, b) = (text_of(before, o), text_of(after, n));
                if a == b {
                    continue;
                }
                (
                    ElementPart::Code,
                    Action::Changed,
                    line_diff(&a, &b, first_line(before, o), first_line(after, n)),
                )
            }
            (Some(o), None) => {
                let a = text_of(before, o);
                (
                    ElementPart::Code,
                    Action::Removed,
                    line_diff(&a, "", first_line(before, o), 1),
                )
            }
            (None, Some(n)) => {
                let b = text_of(after, n);
                (
                    ElementPart::Code,
                    Action::Added,
                    line_diff("", &b, 1, first_line(after, n)),
                )
            }
            (None, None) => continue,
        };
        out.push(ElementChange {
            part,
            name: name.clone(),
            action,
            details: Vec::new(),
            lines,
        });
    }
    // Text outside declarations and procedures (comments, blank lines).
    let outside = |code: &str| {
        let mut s = String::new();
        let mut at = 0;
        for (_, r) in code_elements(code) {
            s.push_str(&code[at..r.start]);
            at = r.end;
        }
        s.push_str(&code[at..]);
        s.lines()
            .map(str::trim_end)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let (oa, ob) = (outside(before), outside(after));
    if oa != ob {
        out.push(ElementChange {
            part: ElementPart::Code,
            name: "comments outside procedures".into(),
            action: Action::Changed,
            details: Vec::new(),
            lines: line_diff(&oa, &ob, 1, 1),
        });
    }
    if out.is_empty() {
        out.push(ElementChange {
            part: ElementPart::Code,
            name: "code layout".into(),
            action: Action::Changed,
            details: vec!["the order of procedures or the blank lines between them".into()],
            lines: line_diff(before, after, 1, 1),
        });
    }
    out
}

// ---- lines ------------------------------------------------------------------------------

/// The lines that differ between `a` and `b`, with `CONTEXT` lines around each change.
/// `a_start` and `b_start` are the line numbers of the first lines.
pub fn line_diff(a: &str, b: &str, a_start: usize, b_start: usize) -> Vec<DiffLine> {
    let al: Vec<&str> = if a.is_empty() {
        Vec::new()
    } else {
        a.lines().collect()
    };
    let bl: Vec<&str> = if b.is_empty() {
        Vec::new()
    } else {
        b.lines().collect()
    };
    let ops = edit_script(&al, &bl);
    // Keep changed lines and CONTEXT lines on either side.
    let keep: Vec<bool> = (0..ops.len())
        .map(|i| {
            let lo = i.saturating_sub(CONTEXT);
            let hi = (i + CONTEXT + 1).min(ops.len());
            ops[lo..hi].iter().any(|o| o.0 != LineKind::Same)
        })
        .collect();
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut skipped = false;
    for (k, (kind, _)) in ops.iter().enumerate() {
        let line = match kind {
            LineKind::Same => {
                let l = DiffLine {
                    kind: LineKind::Same,
                    text: al[i].to_owned(),
                    old: Some(a_start + i),
                    new: Some(b_start + j),
                };
                i += 1;
                j += 1;
                l
            }
            LineKind::Removed => {
                let l = DiffLine {
                    kind: LineKind::Removed,
                    text: al[i].to_owned(),
                    old: Some(a_start + i),
                    new: None,
                };
                i += 1;
                l
            }
            LineKind::Added => {
                let l = DiffLine {
                    kind: LineKind::Added,
                    text: bl[j].to_owned(),
                    old: None,
                    new: Some(b_start + j),
                };
                j += 1;
                l
            }
            LineKind::Gap => unreachable!(),
        };
        if keep[k] {
            if skipped && !out.is_empty() {
                out.push(DiffLine {
                    kind: LineKind::Gap,
                    text: String::new(),
                    old: None,
                    new: None,
                });
            }
            skipped = false;
            out.push(line);
        } else {
            skipped = true;
        }
    }
    out
}

/// A shortest edit script by longest common subsequence, after trimming the common start and
/// end. Very large differences come back as removing all, then adding all.
fn edit_script(a: &[&str], b: &[&str]) -> Vec<(LineKind, ())> {
    let pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let suf = a[pre..]
        .iter()
        .rev()
        .zip(b[pre..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (am, bm) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let mut ops = vec![(LineKind::Same, ()); pre];
    if am.len() * bm.len() > MAX_CELLS {
        ops.extend(std::iter::repeat_n((LineKind::Removed, ()), am.len()));
        ops.extend(std::iter::repeat_n((LineKind::Added, ()), bm.len()));
    } else {
        // lcs[i][j]: the common subsequence length of am[i..] and bm[j..].
        let w = bm.len() + 1;
        let mut lcs = vec![0u32; (am.len() + 1) * w];
        for i in (0..am.len()).rev() {
            for j in (0..bm.len()).rev() {
                lcs[i * w + j] = if am[i] == bm[j] {
                    lcs[(i + 1) * w + j + 1] + 1
                } else {
                    lcs[(i + 1) * w + j].max(lcs[i * w + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < am.len() || j < bm.len() {
            if i < am.len() && j < bm.len() && am[i] == bm[j] {
                ops.push((LineKind::Same, ()));
                i += 1;
                j += 1;
            } else if j < bm.len() && (i == am.len() || lcs[i * w + j + 1] >= lcs[(i + 1) * w + j])
            {
                ops.push((LineKind::Added, ()));
                j += 1;
            } else {
                ops.push((LineKind::Removed, ()));
                i += 1;
            }
        }
        // Removals before additions within each changed run reads better.
        let mut k = pre;
        while k < ops.len() {
            if ops[k].0 == LineKind::Same {
                k += 1;
                continue;
            }
            let end = (k..ops.len())
                .find(|&e| ops[e].0 == LineKind::Same)
                .unwrap_or(ops.len());
            ops[k..end].sort_by_key(|o| o.0 != LineKind::Removed);
            k = end;
        }
    }
    ops.extend(std::iter::repeat_n((LineKind::Same, ()), suf));
    ops
}

// ---- elements ---------------------------------------------------------------------------

fn short(v: &str) -> String {
    let one = v.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > MAX_VALUE {
        format!("{}…", one.chars().take(MAX_VALUE).collect::<String>())
    } else {
        one
    }
}

/// An element's settings as `path → value`: attributes, text, and children's in turn (named
/// by their `display` or `name` attribute when they have one).
fn flatten(doc: &Nlogox, e: &Element, prefix: &str, out: &mut BTreeMap<String, String>) {
    for a in &e.attributes {
        let v = doc.attribute_value(e, &a.name).unwrap_or_default();
        out.insert(format!("{prefix}{}", a.name), v);
    }
    let has_elements = e.elements().next().is_some();
    if !has_elements {
        if let Ok(t) = doc.element_text(e)
            && !t.is_empty()
        {
            let key = if prefix.is_empty() {
                "text".to_owned()
            } else {
                prefix.trim_end_matches('.').to_owned()
            };
            out.insert(key, t);
        }
        return;
    }
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for c in e.elements() {
        let label = doc
            .attribute_value(c, "display")
            .or_else(|| doc.attribute_value(c, "name"))
            .or_else(|| doc.attribute_value(c, "variable"));
        let mut seg = match label {
            Some(l) => format!("{} {l}", c.name),
            None => c.name.clone(),
        };
        let n = seen.entry(seg.clone()).or_default();
        *n += 1;
        if *n > 1 {
            seg = format!("{seg} {n}");
        }
        flatten(doc, c, &format!("{prefix}{seg}."), out);
    }
}

fn details(a: &Nlogox, ea: &Element, b: &Nlogox, eb: &Element, skip: &[&str]) -> Vec<String> {
    let (mut fa, mut fb) = (BTreeMap::new(), BTreeMap::new());
    flatten(a, ea, "", &mut fa);
    flatten(b, eb, "", &mut fb);
    let mut keys: Vec<&String> = fa.keys().chain(fb.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|k| !skip.contains(&k.as_str()))
        .filter_map(|k| match (fa.get(k), fb.get(k)) {
            (Some(x), Some(y)) if x == y => None,
            (Some(x), Some(y)) => Some(format!("{k}: {} → {}", short(x), short(y))),
            (Some(x), None) => Some(format!("{k}: {} → (none)", short(x))),
            (None, Some(y)) => Some(format!("{k}: (none) → {}", short(y))),
            (None, None) => None,
        })
        .collect()
}

const BOUNDS: &[&str] = &["x", "y", "width", "height"];

/// The name a modeler knows a widget by (matching `crates/logos-nlogox/src/widgets.rs`).
fn widget_name(doc: &Nlogox, e: &Element) -> String {
    let attr = |n: &str| doc.attribute_value(e, n).filter(|v| !v.trim().is_empty());
    let text = || doc.element_text(e).ok().filter(|t| !t.trim().is_empty());
    let label = match e.name.as_str() {
        "slider" | "switch" | "chooser" | "input" => attr("variable"),
        "button" | "monitor" => attr("display").or_else(text),
        "plot" => attr("display"),
        "note" => text(),
        _ => None,
    };
    match label {
        Some(l) => format!("{} {}", e.name, short(&l)),
        None => e.name.clone(),
    }
}

fn widget_diff(a: &Nlogox, b: &Nlogox) -> Vec<ElementChange> {
    let (wa, wb) = (a.widgets(), b.widgets());
    let names = |doc: &Nlogox, ws: &[&Element]| -> Vec<String> {
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        ws.iter()
            .map(|w| {
                let n = widget_name(doc, w);
                let c = seen.entry(n.clone()).or_default();
                *c += 1;
                if *c > 1 { format!("{n} ({c})") } else { n }
            })
            .collect()
    };
    let (na, nb) = (names(a, &wa), names(b, &wb));
    let mut out = Vec::new();
    let mut matched_b = vec![false; wb.len()];
    let mut unmatched_a = Vec::new();
    for (i, n) in na.iter().enumerate() {
        match nb.iter().position(|m| m == n) {
            Some(j) => {
                matched_b[j] = true;
                if let Some(c) = compare_widget(a, wa[i], b, wb[j], n) {
                    out.push(c);
                }
            }
            None => unmatched_a.push(i),
        }
    }
    // A widget whose name changed (a slider's variable, a button's label): the same kind at
    // the same place in the file.
    let mut added: Vec<usize> = (0..wb.len()).filter(|&j| !matched_b[j]).collect();
    let mut removed = Vec::new();
    for i in unmatched_a {
        match added
            .iter()
            .position(|&j| j == i && wb[j].name == wa[i].name)
        {
            Some(k) => {
                let j = added.remove(k);
                let mut c = compare_widget(a, wa[i], b, wb[j], &nb[j]).unwrap_or(ElementChange {
                    part: ElementPart::Widget,
                    name: nb[j].clone(),
                    action: Action::Changed,
                    details: Vec::new(),
                    lines: Vec::new(),
                });
                c.action = Action::Changed;
                c.name = format!("{} (was {})", nb[j], na[i]);
                out.push(c);
            }
            None => removed.push(i),
        }
    }
    for i in removed {
        out.push(ElementChange {
            part: ElementPart::Widget,
            name: na[i].clone(),
            action: Action::Removed,
            details: Vec::new(),
            lines: Vec::new(),
        });
    }
    for j in added {
        out.push(ElementChange {
            part: ElementPart::Widget,
            name: nb[j].clone(),
            action: Action::Added,
            details: details_of_new(b, wb[j]),
            lines: Vec::new(),
        });
    }
    out
}

fn details_of_new(doc: &Nlogox, e: &Element) -> Vec<String> {
    let at = |n: &str| doc.attribute_value(e, n).unwrap_or_default();
    vec![format!(
        "at ({}, {}), {} × {}",
        at("x"),
        at("y"),
        at("width"),
        at("height")
    )]
}

fn compare_widget(
    a: &Nlogox,
    ea: &Element,
    b: &Nlogox,
    eb: &Element,
    name: &str,
) -> Option<ElementChange> {
    if a.raw(&ea.span) == b.raw(&eb.span) {
        return None;
    }
    let settings = details(a, ea, b, eb, BOUNDS);
    let bounds: Vec<String> = details(a, ea, b, eb, &[])
        .into_iter()
        .filter(|d| BOUNDS.iter().any(|k| d.starts_with(&format!("{k}: "))))
        .collect();
    let action = if settings.is_empty() {
        Action::Moved
    } else {
        Action::Changed
    };
    let mut all = settings;
    all.extend(bounds);
    if all.is_empty() {
        all.push("its formatting in the file".into());
    }
    Some(ElementChange {
        part: ElementPart::Widget,
        name: name.to_owned(),
        action,
        details: all,
        lines: Vec::new(),
    })
}

/// Elements matched by their `name` attribute (experiments, shapes).
fn keyed_diff(
    a: &Nlogox,
    b: &Nlogox,
    ea: &[&Element],
    eb: &[&Element],
    part: ElementPart,
    noun: &str,
) -> Vec<ElementChange> {
    let key = |doc: &Nlogox, e: &Element, i: usize| {
        doc.attribute_value(e, "name")
            .unwrap_or_else(|| format!("{}", i + 1))
    };
    let ka: Vec<String> = ea.iter().enumerate().map(|(i, e)| key(a, e, i)).collect();
    let kb: Vec<String> = eb.iter().enumerate().map(|(i, e)| key(b, e, i)).collect();
    let mut out = Vec::new();
    for (i, k) in ka.iter().enumerate() {
        let change = match kb.iter().position(|m| m == k) {
            Some(j) if a.raw(&ea[i].span) == b.raw(&eb[j].span) => continue,
            Some(j) => {
                let mut d = details(a, ea[i], b, eb[j], &[]);
                if d.is_empty() {
                    d.push("its formatting in the file".into());
                }
                (Action::Changed, d)
            }
            None => (Action::Removed, Vec::new()),
        };
        out.push(ElementChange {
            part,
            name: format!("{noun} {k}"),
            action: change.0,
            details: change.1,
            lines: Vec::new(),
        });
    }
    for k in kb.iter().filter(|k| !ka.contains(k)) {
        out.push(ElementChange {
            part,
            name: format!("{noun} {k}"),
            action: Action::Added,
            details: Vec::new(),
            lines: Vec::new(),
        });
    }
    out
}

/// Sections other than code, info, widgets and experiments, and the root's attributes.
fn other_sections(a: &Nlogox, b: &Nlogox) -> Vec<ElementChange> {
    const DONE: &[&str] = &["code", "info", "widgets", "experiments"];
    let mut out = Vec::new();
    let root_attrs = |doc: &Nlogox| {
        doc.root()
            .attributes
            .iter()
            .map(|x| {
                (
                    x.name.clone(),
                    doc.attribute_value(doc.root(), &x.name).unwrap_or_default(),
                )
            })
            .collect::<BTreeMap<_, _>>()
    };
    let (ra, rb) = (root_attrs(a), root_attrs(b));
    if ra != rb {
        let mut d = Vec::new();
        for k in ra.keys().chain(rb.keys().filter(|k| !ra.contains_key(*k))) {
            let (x, y) = (ra.get(k), rb.get(k));
            if x != y {
                d.push(format!(
                    "{k}: {} → {}",
                    x.map_or("(none)".into(), |v| short(v)),
                    y.map_or("(none)".into(), |v| short(v))
                ));
            }
        }
        out.push(ElementChange {
            part: ElementPart::Section,
            name: "model attributes".into(),
            action: Action::Changed,
            details: d,
            lines: Vec::new(),
        });
    }
    let names = |doc: &Nlogox| {
        doc.root()
            .elements()
            .map(|e| e.name.clone())
            .filter(|n| !DONE.contains(&n.as_str()))
            .collect::<Vec<_>>()
    };
    let mut all = names(a);
    for n in names(b) {
        if !all.contains(&n) {
            all.push(n);
        }
    }
    for n in all {
        let (sa, sb) = (a.section(&n), b.section(&n));
        let label = section_label(&n);
        match (sa, sb) {
            (Some(x), Some(y)) if a.raw(&x.span) == b.raw(&y.span) => {}
            (Some(x), Some(y)) => {
                let named = |doc: &Nlogox, e: &Element| {
                    e.elements().next().is_some()
                        && e.elements()
                            .all(|c| doc.attribute_value(c, "name").is_some())
                };
                if named(a, x) && named(b, y) {
                    let (ca, cb): (Vec<&Element>, Vec<&Element>) =
                        (x.elements().collect(), y.elements().collect());
                    let noun = singular(&label);
                    let found = keyed_diff(a, b, &ca, &cb, ElementPart::Section, &noun);
                    if !found.is_empty() {
                        out.extend(found);
                        continue;
                    }
                }
                let mut d = details(a, x, b, y, &[]);
                if d.is_empty() {
                    d.push("its formatting in the file".into());
                }
                out.push(ElementChange {
                    part: ElementPart::Section,
                    name: label,
                    action: Action::Changed,
                    details: d,
                    lines: Vec::new(),
                });
            }
            (Some(_), None) | (None, Some(_)) => out.push(ElementChange {
                part: ElementPart::Section,
                name: label,
                action: if sa.is_some() {
                    Action::Removed
                } else {
                    Action::Added
                },
                details: Vec::new(),
                lines: Vec::new(),
            }),
            (None, None) => {}
        }
    }
    out
}

/// `turtleShapes` → `turtle shapes`.
fn section_label(name: &str) -> String {
    let mut s = String::new();
    for c in name.chars() {
        if c.is_uppercase() {
            s.push(' ');
            s.extend(c.to_lowercase());
        } else {
            s.push(c);
        }
    }
    s
}

fn singular(label: &str) -> String {
    label.strip_suffix('s').unwrap_or(label).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use logos_nlogox::widgets::new_widget_xml;

    const AA4: &str = include_str!("../../../corpus/own/aa4-combined/AA4-Combined.nlogox");

    #[test]
    fn line_diff_hunks_and_gaps() {
        let a = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10";
        let b = "1\n2-changed\n3\n4\n5\n6\n7\n8\n9-changed\n10";
        let lines = line_diff(a, b, 10, 20);
        assert!(lines.iter().any(|l| l.kind == LineKind::Gap));
        assert!(
            lines
                .iter()
                .any(|l| l.kind == LineKind::Removed && l.text == "2" && l.old == Some(11))
        );
        assert!(
            lines
                .iter()
                .any(|l| l.kind == LineKind::Added && l.text == "2-changed" && l.new == Some(21))
        );
        assert!(
            lines
                .iter()
                .any(|l| l.kind == LineKind::Removed && l.text == "9" && l.old == Some(18))
        );
        assert!(
            lines
                .iter()
                .any(|l| l.kind == LineKind::Added && l.text == "9-changed" && l.new == Some(28))
        );
        assert!(line_diff("same\ntext", "same\ntext", 1, 1).is_empty());
    }

    /// For a single edit to the AA4 model, `model_diff` names only the edited element.
    #[test]
    fn s3_aa4_edits_name_only_the_edited_element() {
        assert_eq!(model_diff(AA4, AA4), Some(Vec::new()));

        // 1. Code edit inside a single procedure (`setup`).
        let mut m = Nlogox::parse(AA4).unwrap();
        let code = m.code().unwrap();
        m.set_code(&code.replacen("to setup", "to setup\n  ; S3 check", 1))
            .unwrap();
        let d = model_diff(AA4, m.text()).unwrap();
        assert_eq!(d.len(), 1, "{d:#?}");
        assert_eq!(d[0].part, ElementPart::Code);
        assert_eq!(d[0].name, "procedure setup");
        assert_eq!(d[0].action, Action::Changed);
        assert!(
            d[0].lines
                .iter()
                .any(|l| l.kind == LineKind::Added && l.text.contains("; S3 check"))
        );

        // 2. Info tab edit.
        let mut m = Nlogox::parse(AA4).unwrap();
        let info = m.info().unwrap();
        m.set_info(&format!("{info}\n\n## S3 section\nAdded line."))
            .unwrap();
        let d = model_diff(AA4, m.text()).unwrap();
        assert_eq!(d.len(), 1, "{d:#?}");
        assert_eq!(d[0].part, ElementPart::Info);
        assert_eq!(d[0].name, "Info tab");
        assert_eq!(d[0].action, Action::Changed);
        assert!(
            d[0].lines
                .iter()
                .any(|l| l.kind == LineKind::Added && l.text == "## S3 section")
        );

        // 3. Adding one widget of each kind.
        for (kind, expected_name) in [
            ("button", "button new-item"),
            ("slider", "slider new-item"),
            ("switch", "switch new-item"),
            ("chooser", "chooser new-item"),
            ("input", "input new-item"),
            ("monitor", "monitor new-item"),
            ("plot", "plot new-item"),
            ("output", "output"),
            ("note", "note new-item"),
        ] {
            let mut m = Nlogox::parse(AA4).unwrap();
            let xml = new_widget_xml(kind, 12, 34, "new-item").unwrap();
            m.add_widget(&xml).unwrap();
            let d = model_diff(AA4, m.text()).unwrap();
            assert_eq!(d.len(), 1, "{kind}: {d:#?}");
            assert_eq!(d[0].part, ElementPart::Widget);
            assert_eq!(d[0].name, expected_name);
            assert_eq!(d[0].action, Action::Added);
        }

        // 4. Moving one widget (changing only bounds -> Action::Moved).
        let mut m = Nlogox::parse(AA4).unwrap();
        let target = m
            .typed_widgets()
            .into_iter()
            .find(|w| w.element == "slider")
            .unwrap();
        let expected_slider = format!("slider {}", target.data.variable().unwrap());
        m.set_widget_bounds(
            target.index,
            target.x + 25,
            target.y + 10,
            target.width,
            target.height,
        )
        .unwrap();
        let d = model_diff(AA4, m.text()).unwrap();
        assert_eq!(d.len(), 1, "{d:#?}");
        assert_eq!(d[0].part, ElementPart::Widget);
        assert_eq!(d[0].name, expected_slider);
        assert_eq!(d[0].action, Action::Moved);

        // 5. Deleting one widget.
        let mut m = Nlogox::parse(AA4).unwrap();
        m.delete_widget(target.index).unwrap();
        let d = model_diff(AA4, m.text()).unwrap();
        assert_eq!(d.len(), 1, "{d:#?}");
        assert_eq!(d[0].part, ElementPart::Widget);
        assert_eq!(d[0].name, expected_slider);
        assert_eq!(d[0].action, Action::Removed);
    }
}
