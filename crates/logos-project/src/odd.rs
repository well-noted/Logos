//! A model's ODD kept as structured data.
//!
//! The ODD protocol (Grimm et al. 2020; ODD+D, Müller et al. 2013, where it applies) describes a
//! model element by element. Logos keeps it beside the model in `<model>.odd.json`
//! ([`file_for`]), one entry per element: its id, title and text, whether the text is still
//! Logos's draft or was checked by the researcher, and what each drafted part was derived from
//! (the declarations, the Interface's parameters, `go`'s steps, the experiments' metrics, the
//! data dictionaries), each with a fingerprint of what it said at the time.
//!
//! [`OddDoc::sync`] takes a fresh draft from the model (the app drafts it,
//! `crates/logos-app/src/share/odd.rs`) and keeps the file in step: a drafted element takes the new
//! draft and says which of its sources changed; a checked element keeps the researcher's text
//! word for word and is marked stale, with Logos's newer draft beside it, until it is checked
//! again. Elements Logos doesn't draft (ODD+D's additions, an extension of the protocol such as
//! one for models that call language models) are the researcher's and are never touched.
//!
//! [`markdown`] renders the ODD for the publishing package's `docs/`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The file's `format` field.
pub const FORMAT: &str = "logos-odd";
/// The file's format version.
pub const VERSION: u32 = 1;

/// The ODD file of a model: `Wolf Sheep.nlogox` has `Wolf Sheep.odd.json`.
pub fn file_for(model: &Path) -> PathBuf {
    let stem = model
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    model.with_file_name(format!("{stem}.odd.json"))
}

/// Which protocol the ODD follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Protocol {
    /// ODD as updated by Grimm et al. (2020).
    #[default]
    #[serde(rename = "ODD 2020")]
    Odd2020,
    /// ODD+D (Müller et al. 2013), for models of human decisions: ODD 2020's elements and
    /// ODD+D's additions.
    #[serde(rename = "ODD+D")]
    OddD,
}

/// An element of a protocol: its id and title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogEntry {
    pub id: &'static str,
    pub title: &'static str,
}

const fn entry(id: &'static str, title: &'static str) -> CatalogEntry {
    CatalogEntry { id, title }
}

/// ODD 2020's seven elements, in the protocol's order. Logos drafts each of them.
pub const ODD_2020: &[CatalogEntry] = &[
    entry("purpose", "Purpose and patterns"),
    entry("entities", "Entities, state variables and scales"),
    entry("process", "Process overview and scheduling"),
    entry("design", "Design concepts"),
    entry("initialization", "Initialization"),
    entry("input", "Input data"),
    entry("submodels", "Submodels"),
];

/// ODD+D's additions to ODD 2020, each with the element it follows. Logos drafts none of them.
pub const ODD_D_ADDED: &[(CatalogEntry, &str)] = &[
    (
        entry("background", "Theoretical and empirical background"),
        "process",
    ),
    (
        entry("decision", "Individual decision-making"),
        "background",
    ),
    (entry("implementation", "Implementation details"), "design"),
];

/// The elements of `protocol`, in order. An extension (one for models that call
/// language models) adds its own list here; a file may also hold elements no list names.
pub fn catalog(protocol: Protocol) -> Vec<CatalogEntry> {
    let mut out = ODD_2020.to_vec();
    if protocol == Protocol::OddD {
        for (added, after) in ODD_D_ADDED {
            let at = out
                .iter()
                .position(|e| e.id == *after)
                .map_or(out.len(), |i| i + 1);
            out.insert(at, *added);
        }
    }
    out
}

/// What a drafted part was derived from, and a fingerprint of what that source said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    /// `info`, `declarations`, `parameters`, `view`, `schedule`, `primitives`, `metrics`,
    /// `outputs`, `procedures` or `dictionaries` (see the app's drafting). Open, so a new kind
    /// of source needs no format change.
    pub kind: String,
    /// The SHA-256 of what the source said, in hex.
    pub hash: String,
}

impl Source {
    /// The source `kind`, fingerprinted from `content`: the part of the model the draft read.
    pub fn of(kind: &str, content: &str) -> Source {
        Source {
            kind: kind.to_owned(),
            hash: Sha256::digest(content.as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        }
    }
}

/// Whether an element's text is Logos's draft or the researcher's checked text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    Drafted,
    Checked,
}

/// One element of the ODD.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Element {
    pub id: String,
    pub title: String,
    /// What the ODD says: Logos's draft, or the researcher's text once checked.
    pub text: String,
    pub state: State,
    /// What `text` was derived from, as it was when drafted, or when checked. Empty for an
    /// element Logos doesn't draft.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
    /// The kinds of source that changed: for a checked element, since it was checked (it is
    /// stale); for a drafted one, when it was last drafted again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<String>,
    /// For a stale checked element, Logos's draft from the model as it is now, to compare
    /// with the checked text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<String>,
    /// Fields a later version of Logos wrote, kept as they are.
    #[serde(flatten)]
    pub other: serde_json::Map<String, serde_json::Value>,
}

impl Element {
    /// A checked element whose sources changed since it was checked.
    pub fn is_stale(&self) -> bool {
        self.state == State::Checked && !self.changed.is_empty()
    }
}

/// An element as Logos drafts it from the model now.
#[derive(Debug, Clone, PartialEq)]
pub struct Drafted {
    pub id: String,
    pub title: String,
    pub text: String,
    pub sources: Vec<Source>,
}

/// What [`OddDoc::sync`] did to one element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The element is new, drafted.
    Added(String),
    /// A drafted element took a new draft; the kinds of source that changed.
    Redrafted(String, Vec<String>),
    /// A checked element's sources changed (its text is kept); the kinds that changed.
    Stale(String, Vec<String>),
    /// A stale element's sources are back to what they were when it was checked.
    Fresh(String),
}

/// A model's ODD: the contents of `<model>.odd.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OddDoc {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub protocol: Protocol,
    pub elements: Vec<Element>,
    /// Fields a later version of Logos wrote, kept as they are.
    #[serde(flatten)]
    pub other: serde_json::Map<String, serde_json::Value>,
}

impl Default for OddDoc {
    fn default() -> Self {
        OddDoc {
            format: FORMAT.into(),
            version: VERSION,
            protocol: Protocol::default(),
            elements: Vec::new(),
            other: serde_json::Map::new(),
        }
    }
}

/// The kinds whose fingerprints differ between two lists of sources, in `now`'s order then
/// those only `then` had.
pub fn differing(then: &[Source], now: &[Source]) -> Vec<String> {
    let mut out: Vec<String> = now
        .iter()
        .filter(|n| !then.contains(n))
        .map(|n| n.kind.clone())
        .collect();
    for t in then {
        if !now.iter().any(|n| n.kind == t.kind) && !out.contains(&t.kind) {
            out.push(t.kind.clone());
        }
    }
    out.dedup();
    out
}

impl OddDoc {
    /// Reads an ODD file's text.
    pub fn parse(text: &str) -> Result<OddDoc, String> {
        let doc: OddDoc = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if doc.format != FORMAT {
            return Err(format!("not a Logos ODD file (format {:?})", doc.format));
        }
        if doc.version > VERSION {
            return Err(format!(
                "written by a newer Logos (format version {}; this one reads up to {VERSION})",
                doc.version
            ));
        }
        Ok(doc)
    }

    /// The file's text: pretty JSON, ending in a line break.
    pub fn to_text(&self) -> String {
        let mut s = serde_json::to_string_pretty(self).expect("the ODD serializes");
        s.push('\n');
        s
    }

    /// Reads the ODD beside `model`; `None` when it has none.
    pub fn load(model: &Path) -> Result<Option<OddDoc>, String> {
        let path = file_for(model);
        match std::fs::read_to_string(&path) {
            Ok(text) => OddDoc::parse(&text)
                .map(Some)
                .map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Writes the ODD beside `model`.
    pub fn save(&self, model: &Path) -> Result<(), String> {
        let path = file_for(model);
        std::fs::write(&path, self.to_text()).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn element(&self, id: &str) -> Option<&Element> {
        self.elements.iter().find(|e| e.id == id)
    }

    /// Keeps the ODD in step with the model, from Logos's draft of it now. A new element is
    /// added, drafted, after the element it follows in `drafts`. A drafted element takes the
    /// new draft. A checked element's text is never changed: when its sources differ from
    /// those it was checked against it is marked stale, with the new draft beside it. Elements
    /// `drafts` doesn't name are left alone.
    pub fn sync(&mut self, drafts: &[Drafted]) -> Vec<Change> {
        let mut changes = Vec::new();
        for (i, d) in drafts.iter().enumerate() {
            let Some(e) = self.elements.iter_mut().find(|e| e.id == d.id) else {
                let at = drafts[..i]
                    .iter()
                    .rev()
                    .find_map(|p| self.elements.iter().position(|e| e.id == p.id))
                    .map_or(0, |p| p + 1);
                self.elements.insert(
                    at,
                    Element {
                        id: d.id.clone(),
                        title: d.title.clone(),
                        text: d.text.clone(),
                        state: State::Drafted,
                        sources: d.sources.clone(),
                        changed: Vec::new(),
                        draft: None,
                        other: serde_json::Map::new(),
                    },
                );
                changes.push(Change::Added(d.id.clone()));
                continue;
            };
            let changed = differing(&e.sources, &d.sources);
            match e.state {
                State::Drafted => {
                    e.title = d.title.clone();
                    e.draft = None;
                    if e.text != d.text || !changed.is_empty() {
                        e.text = d.text.clone();
                        e.sources = d.sources.clone();
                        e.changed = changed.clone();
                        changes.push(Change::Redrafted(d.id.clone(), changed));
                    }
                }
                State::Checked if changed.is_empty() => {
                    if e.is_stale() {
                        changes.push(Change::Fresh(d.id.clone()));
                    }
                    e.changed.clear();
                    e.draft = None;
                }
                State::Checked => {
                    if e.changed != changed || e.draft.as_deref() != Some(&d.text) {
                        changes.push(Change::Stale(d.id.clone(), changed.clone()));
                    }
                    e.changed = changed;
                    e.draft = Some(d.text.clone());
                }
            }
        }
        changes
    }

    /// Marks the element `id` checked with the researcher's `text`, against the sources Logos
    /// drafts it from now (from `drafts`; none for an element Logos doesn't draft). An element
    /// the ODD doesn't have yet is added, with the title its draft or the catalog gives it.
    pub fn check(&mut self, id: &str, text: &str, drafts: &[Drafted]) {
        let draft = drafts.iter().find(|d| d.id == id);
        let sources = draft.map(|d| d.sources.clone()).unwrap_or_default();
        if let Some(e) = self.elements.iter_mut().find(|e| e.id == id) {
            e.text = text.to_owned();
            e.state = State::Checked;
            e.sources = sources;
            e.changed.clear();
            e.draft = None;
            return;
        }
        let title = draft.map(|d| d.title.clone()).unwrap_or_else(|| {
            catalog(Protocol::OddD)
                .iter()
                .find(|c| c.id == id)
                .map_or_else(|| id.to_owned(), |c| c.title.to_owned())
        });
        self.elements.push(Element {
            id: id.to_owned(),
            title,
            text: text.to_owned(),
            state: State::Checked,
            sources,
            changed: Vec::new(),
            draft: None,
            other: serde_json::Map::new(),
        });
    }
}

/// The ODD as Markdown, for the publishing package's `docs/`: a title naming
/// `model_title` and the protocol, then one `##` section per element in the file's order,
/// followed by the protocol's elements the file doesn't have, each marked not written. An
/// element still drafted says it was drafted by Logos and not yet checked; a stale one says
/// which parts of the model changed since it was checked. The text is the element's own,
/// unchanged; Logos's newer draft of a stale element is not included.
pub fn markdown(doc: &OddDoc, model_title: &str) -> String {
    let protocol = match doc.protocol {
        Protocol::Odd2020 => "the ODD protocol (Grimm et al. 2020)",
        Protocol::OddD => {
            "the ODD+D protocol (Müller et al. 2013), extending ODD (Grimm et al. 2020)"
        }
    };
    let mut out = format!(
        "# ODD protocol: {model_title}\n\nThis describes the model following {protocol}.\n"
    );
    for (i, e) in doc.elements.iter().enumerate() {
        out.push_str(&format!("\n## {}. {}\n\n", i + 1, e.title));
        match e.state {
            State::Drafted => out
                .push_str("> Drafted by Logos from the model; not yet checked by the authors.\n\n"),
            State::Checked if e.is_stale() => out.push_str(&format!(
                "> The model changed since this was checked ({}).\n\n",
                e.changed.join(", ")
            )),
            State::Checked => {}
        }
        let text = e.text.trim();
        out.push_str(if text.is_empty() {
            "_Not written yet._"
        } else {
            text
        });
        out.push('\n');
    }
    let mut n = doc.elements.len();
    for c in catalog(doc.protocol) {
        if doc.element(c.id).is_none() {
            n += 1;
            out.push_str(&format!("\n## {n}. {}\n\n_Not written yet._\n", c.title));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drafted(id: &str, text: &str, sources: &[(&str, &str)]) -> Drafted {
        Drafted {
            id: id.into(),
            title: ODD_2020
                .iter()
                .find(|c| c.id == id)
                .map_or(id, |c| c.title)
                .into(),
            text: text.into(),
            sources: sources.iter().map(|(k, c)| Source::of(k, c)).collect(),
        }
    }

    fn model_a() -> Vec<Drafted> {
        vec![
            drafted(
                "purpose",
                "A model of fire.",
                &[("info", "A model of fire.")],
            ),
            drafted(
                "entities",
                "- **Patches**\n- `density` (slider, 0 to 99, 57)",
                &[
                    ("declarations", "patches"),
                    ("parameters", "density 0 99 57"),
                ],
            ),
            drafted("process", "1. `go`", &[("schedule", "go")]),
        ]
    }

    #[test]
    fn a_new_odd_takes_the_draft_in_order() {
        let mut doc = OddDoc::default();
        let changes = doc.sync(&model_a());
        assert_eq!(changes.len(), 3);
        let ids: Vec<&str> = doc.elements.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["purpose", "entities", "process"]);
        assert!(doc.elements.iter().all(|e| e.state == State::Drafted));
        // A second sync with the same model changes nothing.
        assert!(doc.sync(&model_a()).is_empty());
    }

    #[test]
    fn drafted_parts_follow_the_model_and_say_what_changed() {
        let mut doc = OddDoc::default();
        doc.sync(&model_a());
        let mut b = model_a();
        b[1] = drafted(
            "entities",
            "- **Patches**\n- `density` (slider, 0 to 99, 70)",
            &[
                ("declarations", "patches"),
                ("parameters", "density 0 99 70"),
            ],
        );
        let changes = doc.sync(&b);
        assert_eq!(
            changes,
            [Change::Redrafted(
                "entities".into(),
                vec!["parameters".into()]
            )]
        );
        let e = doc.element("entities").unwrap();
        assert!(e.text.contains("70"));
        assert_eq!(e.changed, ["parameters"]);
        assert_eq!(e.state, State::Drafted);
    }

    #[test]
    fn checked_text_is_never_overwritten_only_marked_stale() {
        let mut doc = OddDoc::default();
        doc.sync(&model_a());
        let mine = "Patches are 10 m squares of forest; `density` is the share that has trees.";
        doc.check("entities", mine, &model_a());
        assert_eq!(doc.element("entities").unwrap().state, State::Checked);

        // The model's parameters change: the checked text stays, marked stale.
        let mut b = model_a();
        b[1] = drafted(
            "entities",
            "- **Patches**\n- `density` (slider, 0 to 100, 57)",
            &[
                ("declarations", "patches"),
                ("parameters", "density 0 100 57"),
            ],
        );
        let changes = doc.sync(&b);
        assert_eq!(
            changes,
            [Change::Stale("entities".into(), vec!["parameters".into()])]
        );
        let e = doc.element("entities").unwrap();
        assert_eq!(e.text, mine);
        assert!(e.is_stale());
        assert_eq!(e.draft.as_deref(), Some(b[1].text.as_str()));
        // Syncing again keeps it stale, and reports nothing new.
        assert!(doc.sync(&b).is_empty());
        assert!(doc.element("entities").unwrap().is_stale());
        assert_eq!(doc.element("entities").unwrap().text, mine);

        // Checking it again, against the model as it is now, clears the mark.
        doc.check("entities", mine, &b);
        assert!(!doc.element("entities").unwrap().is_stale());
        assert!(doc.sync(&b).is_empty());

        // A change undone makes a stale element fresh again.
        doc.sync(&model_a());
        assert!(doc.element("entities").unwrap().is_stale());
        assert_eq!(doc.sync(&b), [Change::Fresh("entities".into())]);
        assert_eq!(doc.element("entities").unwrap().text, mine);
    }

    #[test]
    fn elements_logos_does_not_draft_are_kept_and_new_ones_go_in_order() {
        let mut doc = OddDoc {
            protocol: Protocol::OddD,
            ..OddDoc::default()
        };
        doc.check(
            "decision",
            "Farmers choose the crop with the best expected yield.",
            &[],
        );
        doc.check("llm-prompts", "The prompts are in `prompts/`.", &[]);
        let mut drafts = model_a();
        drafts.remove(1);
        doc.sync(&drafts);
        drafts.insert(1, model_a().remove(1));
        doc.sync(&drafts);
        let ids: Vec<&str> = doc.elements.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(
            ids,
            ["purpose", "entities", "process", "decision", "llm-prompts"]
        );
        assert_eq!(
            doc.element("decision").unwrap().title,
            "Individual decision-making"
        );
        assert_eq!(doc.element("llm-prompts").unwrap().title, "llm-prompts");
        assert_eq!(doc.element("decision").unwrap().state, State::Checked);
    }

    #[test]
    fn the_file_reads_back_and_keeps_what_it_does_not_know() {
        let mut doc = OddDoc::default();
        doc.sync(&model_a());
        doc.check("purpose", "To study fire.", &model_a());
        let text = doc.to_text();
        assert!(text.contains("\"format\": \"logos-odd\""), "{text}");
        assert!(text.contains("\"protocol\": \"ODD 2020\""), "{text}");
        assert!(text.contains("\"state\": \"checked\""), "{text}");
        assert_eq!(OddDoc::parse(&text).unwrap(), doc);

        let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
        v["reviewedBy"] = "someone".into();
        v["elements"][0]["note"] = "kept".into();
        let back = OddDoc::parse(&v.to_string()).unwrap();
        let again: serde_json::Value = serde_json::from_str(&back.to_text()).unwrap();
        assert_eq!(again["reviewedBy"], "someone");
        assert_eq!(again["elements"][0]["note"], "kept");

        assert!(OddDoc::parse("{\"format\":\"other\",\"version\":1,\"elements\":[]}").is_err());
        assert!(
            OddDoc::parse("{\"format\":\"logos-odd\",\"version\":99,\"elements\":[]}").is_err()
        );
    }

    #[test]
    fn load_and_save_use_the_file_named_after_the_model() {
        let dir = tempfile::tempdir().unwrap();
        let model = dir.path().join("Wolf Sheep.nlogox");
        assert_eq!(file_for(&model), dir.path().join("Wolf Sheep.odd.json"));
        assert_eq!(OddDoc::load(&model).unwrap(), None);
        let mut doc = OddDoc::default();
        doc.sync(&model_a());
        doc.save(&model).unwrap();
        assert_eq!(OddDoc::load(&model).unwrap(), Some(doc));
        std::fs::write(file_for(&model), "not json").unwrap();
        assert!(OddDoc::load(&model).is_err());
    }

    #[test]
    fn the_markdown_marks_drafted_stale_and_missing_elements() {
        let mut doc = OddDoc::default();
        doc.sync(&model_a());
        doc.check("purpose", "To study how fire spreads.", &model_a());
        doc.check("process", "Each tick, fires spread.", &model_a());
        let mut b = model_a();
        b[2] = drafted("process", "1. `go`\n2. `fade`", &[("schedule", "go fade")]);
        doc.sync(&b);
        let md = markdown(&doc, "Fire");
        assert!(md.starts_with("# ODD protocol: Fire\n\nThis describes the model following the ODD protocol (Grimm et al. 2020).\n"), "{md}");
        assert!(
            md.contains("\n## 1. Purpose and patterns\n\nTo study how fire spreads.\n"),
            "{md}"
        );
        assert!(md.contains("\n## 2. Entities, state variables and scales\n\n> Drafted by Logos from the model; not yet checked by the authors.\n\n- **Patches**"), "{md}");
        assert!(md.contains("\n## 3. Process overview and scheduling\n\n> The model changed since this was checked (schedule).\n\nEach tick, fires spread.\n"), "{md}");
        assert!(
            !md.contains("fade"),
            "a stale element's new draft is not published: {md}"
        );
        assert!(
            md.contains("\n## 4. Design concepts\n\n_Not written yet._\n"),
            "{md}"
        );
        assert!(
            md.ends_with("\n## 7. Submodels\n\n_Not written yet._\n"),
            "{md}"
        );

        let d = OddDoc {
            protocol: Protocol::OddD,
            ..OddDoc::default()
        };
        let md = markdown(&d, "Farms");
        let titles: Vec<&str> = md.lines().filter(|l| l.starts_with("## ")).collect();
        assert_eq!(
            titles,
            [
                "## 1. Purpose and patterns",
                "## 2. Entities, state variables and scales",
                "## 3. Process overview and scheduling",
                "## 4. Theoretical and empirical background",
                "## 5. Individual decision-making",
                "## 6. Design concepts",
                "## 7. Implementation details",
                "## 8. Initialization",
                "## 9. Input data",
                "## 10. Submodels",
            ]
        );
    }
}
