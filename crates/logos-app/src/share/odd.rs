//! "ODD from the model": the ODD 2020 elements, drafted by
//! `logos_project::odd_draft` from the model's code (its included files and both halves of a dual
//! file), its Interface, its experiments and the project's files. Every sentence of a draft is
//! read from the model, quoted from its author, or marked "To write" for the author. Each element
//! is a Markdown cell that starts with [`DRAFTED`] until the researcher checks it; the notebook
//! copies the checked ones into the Info tab.
//!
//! Each element also records what it was drafted from: with the `llm-and-publishing` feature the ODD
//! is kept as data beside the model (`logos_project::odd`, `<model>.odd.json`), drafted again when
//! the model changes, and a checked element whose sources changed is marked stale.

#[cfg(feature = "llm-and-publishing")]
use std::path::Path;

use logos_nlogox::Nlogox;
use logos_project::odd::Source;

/// The line a drafted element starts with. Removing it (the cell's Mark checked) marks the
/// element checked.
pub const DRAFTED: &str =
    "> **Drafted by Logos from the model.** Check it and edit it, then mark it checked.";

/// One ODD element: its id (kept in the cell's metadata), title and Markdown, what it was
/// drafted from, and how its notebook cell is marked.
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub id: String,
    pub title: String,
    pub markdown: String,
    /// The parts of the model the draft read, each fingerprinted; read only with the
    /// `llm-and-publishing` feature, which keeps the ODD as data.
    #[cfg_attr(not(feature = "llm-and-publishing"), allow(dead_code))]
    pub sources: Vec<Source>,
    pub mark: Mark,
}

/// How an element's notebook cell starts. Without the `llm-and-publishing` feature every element is drafted.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(feature = "llm-and-publishing"), allow(dead_code))]
pub enum Mark {
    /// Logos's draft, not checked yet: [`DRAFTED`].
    Drafted,
    /// The researcher's checked text: no mark.
    Checked,
    /// Checked text whose sources changed since (the kinds of source): [`STALE`].
    Stale(Vec<String>),
}

/// The line a checked element whose sources changed starts with (with the `llm-and-publishing` feature),
/// followed by what changed. Mark checked removes it, as it removes [`DRAFTED`].
pub const STALE: &str = "> **The model changed since this was checked.**";

/// Drafts the ODD elements from the model, what [`logos_project::odd_draft::gather`] read
/// beside it, and its experiments: (name, metrics). Every sentence of the draft is read from
/// the model, quoted from its author, or marked for the author to write (see
/// `logos_project::odd_draft`).
pub fn draft(
    model: &Nlogox,
    gathered: &logos_project::odd_draft::Gathered,
    experiments: &[(String, Vec<String>)],
) -> Vec<Element> {
    logos_project::odd_draft::draft(model, gathered, experiments)
        .into_iter()
        .map(|d| Element {
            id: d.id,
            title: d.title,
            markdown: d.text,
            sources: d.sources,
            mark: Mark::Drafted,
        })
        .collect()
}

/// The element as a notebook cell's Markdown: its heading, its mark, and its text.
pub fn cell_markdown(index: usize, e: &Element) -> String {
    let mark = match &e.mark {
        Mark::Drafted => format!("{DRAFTED}\n\n"),
        Mark::Checked => String::new(),
        Mark::Stale(changed) => format!(
            "{STALE} Its sources changed: {}. Check it against the model, edit it, and mark it \
             checked again.\n\n",
            changed.join(", ")
        ),
    };
    format!(
        "#### {}. {}\n\n{mark}{}",
        index + 1,
        e.title,
        e.markdown.trim_end()
    )
}

/// The drafted elements as the ODD data's drafts.
#[cfg(feature = "llm-and-publishing")]
pub fn drafts(elements: &[Element]) -> Vec<logos_project::odd::Drafted> {
    elements
        .iter()
        .map(|e| logos_project::odd::Drafted {
            id: e.id.clone(),
            title: e.title.clone(),
            text: e.markdown.trim_end().to_owned(),
            sources: e.sources.clone(),
        })
        .collect()
}

/// Keeps the ODD beside `model` in step with `elements`, Logos's draft of it now: makes the
/// file when `create` and the model has none, and writes it when something changed. `None`
/// when the model has no ODD file and `create` is off.
#[cfg(feature = "llm-and-publishing")]
pub fn sync(
    model: &Path,
    elements: &[Element],
    create: bool,
) -> Result<Option<logos_project::odd::OddDoc>, String> {
    let (mut doc, new) = match logos_project::odd::OddDoc::load(model)? {
        Some(d) => (d, false),
        None if create => (logos_project::odd::OddDoc::default(), true),
        None => return Ok(None),
    };
    let changes = doc.sync(&drafts(elements));
    if new || !changes.is_empty() {
        doc.save(model)?;
    }
    Ok(Some(doc))
}

/// The ODD's elements as notebook cells: drafted ones marked drafted, stale ones marked with
/// what changed, checked ones as the researcher wrote them.
#[cfg(feature = "llm-and-publishing")]
pub fn from_data(doc: &logos_project::odd::OddDoc) -> Vec<Element> {
    use logos_project::odd::State;
    doc.elements
        .iter()
        .map(|e| Element {
            id: e.id.clone(),
            title: e.title.clone(),
            markdown: e.text.clone(),
            sources: e.sources.clone(),
            mark: match e.state {
                State::Drafted => Mark::Drafted,
                State::Checked if e.is_stale() => Mark::Stale(e.changed.clone()),
                State::Checked => Mark::Checked,
            },
        })
        .collect()
}

/// Save As: the ODD goes with the model, unless the new name has one already.
#[cfg(feature = "llm-and-publishing")]
pub fn follow_save_as(old: &Path, new: &Path) -> Result<(), String> {
    let (from, to) = (
        logos_project::odd::file_for(old),
        logos_project::odd::file_for(new),
    );
    if from == to || !from.is_file() || to.exists() {
        return Ok(());
    }
    std::fs::copy(&from, &to).map(|_| ()).map_err(|e| {
        format!(
            "Saved the model, but its ODD wasn't copied to {}: {e}",
            to.display()
        )
    })
}

/// An element's text from its notebook cell: without the `#### n. Title` heading and the
/// drafted or stale line.
#[cfg(feature = "llm-and-publishing")]
pub fn text_of_cell(source: &str) -> String {
    let source = source.replace("\r\n", "\n");
    let mut lines: Vec<&str> = source.lines().collect();
    if lines.first().is_some_and(|l| l.starts_with("#### ")) {
        lines.remove(0);
    }
    lines.retain(|l| !l.starts_with(DRAFTED) && !l.starts_with(STALE));
    lines.join("\n").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fire() -> Nlogox {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/conformance-models/Sample Models/Earth Science/Fire.nlogox");
        Nlogox::parse(std::fs::read_to_string(p).unwrap()).unwrap()
    }

    fn draft_of(model: &Nlogox) -> Vec<Element> {
        draft(
            model,
            &logos_project::odd_draft::Gathered::default(),
            &[("spread".into(), vec!["burned-trees".into()])],
        )
    }

    #[test]
    fn fire_is_drafted_as_notebook_cells() {
        let elements = draft_of(&fire());
        let ids: Vec<&str> = elements.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "purpose",
                "entities",
                "process",
                "design",
                "initialization",
                "input",
                "submodels"
            ]
        );
        assert!(elements.iter().all(|e| e.mark == Mark::Drafted));
        let cell = cell_markdown(0, &elements[0]);
        assert!(cell.starts_with("#### 1. Purpose and patterns\n\n> **Drafted by Logos"));
        let of = |id: &str| &elements.iter().find(|e| e.id == id).unwrap().markdown;
        assert!(
            of("design").contains("Experiment `spread` records `burned-trees`"),
            "{}",
            of("design")
        );
    }

    /// A change to a slider changes the parameters' fingerprint and nothing else's.
    #[test]
    fn a_changed_parameter_changes_only_its_sources() {
        let model = fire();
        let a = draft_of(&model);
        let m2 = Nlogox::parse(model.text().replacen("max=\"99.0\"", "max=\"100.0\"", 1)).unwrap();
        let b = draft_of(&m2);
        let of =
            |els: &[Element], id: &str| els.iter().find(|e| e.id == id).unwrap().sources.clone();
        let differ = |id: &str| -> Vec<String> {
            of(&a, id)
                .iter()
                .zip(of(&b, id))
                .filter(|(x, y)| *x != y)
                .map(|(x, _)| x.kind.clone())
                .collect()
        };
        assert_eq!(differ("entities"), ["parameters"]);
        for id in ["process", "design", "initialization", "input", "submodels"] {
            assert!(differ(id).is_empty(), "{id}: {:?}", differ(id));
        }
    }

    /// The ODD kept as data: made from the draft, checked text kept when the model
    /// changes, and the notebook's cells made from it.
    #[cfg(feature = "llm-and-publishing")]
    #[test]
    fn the_odd_beside_the_model_follows_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Fire.nlogox");
        let model = fire();
        let a = draft_of(&model);
        assert_eq!(
            sync(&path, &a, false).unwrap(),
            None,
            "made only when asked"
        );
        assert!(!logos_project::odd::file_for(&path).exists());
        let doc = sync(&path, &a, true).unwrap().unwrap();
        assert_eq!(doc.elements.len(), 7);
        assert!(logos_project::odd::file_for(&path).is_file());

        // The researcher checks Entities in the notebook.
        let cell = cell_markdown(1, &from_data(&doc)[1]);
        assert!(cell.contains(DRAFTED));
        let mine = "Patches are forest; `density` is the share of patches with trees.";
        let edited = cell.replace(&a[1].markdown.trim_end().to_owned(), mine);
        assert_eq!(text_of_cell(&edited), mine);
        let mut doc = logos_project::odd::OddDoc::load(&path).unwrap().unwrap();
        doc.check("entities", &text_of_cell(&edited), &drafts(&a));
        doc.save(&path).unwrap();

        // The slider's range changes and the model is saved: Entities is stale, its text kept.
        let m2 = Nlogox::parse(model.text().replacen("max=\"99.0\"", "max=\"100.0\"", 1)).unwrap();
        let b = draft_of(&m2);
        let doc = sync(&path, &b, false).unwrap().unwrap();
        let e = doc.element("entities").unwrap();
        assert_eq!(e.text, mine);
        assert_eq!(e.changed, ["parameters"]);
        let cells = from_data(&doc);
        assert_eq!(cells[1].mark, Mark::Stale(vec!["parameters".into()]));
        let cell = cell_markdown(1, &cells[1]);
        assert!(
            cell.starts_with(
                "#### 2. Entities, state variables and scales\n\n> **The model changed since \
                 this was checked.** Its sources changed: parameters."
            ),
            "{cell}"
        );
        assert_eq!(text_of_cell(&cell), mine);
        // Initialization, still drafted, doesn't depend on a slider's range.
        assert!(doc.element("initialization").unwrap().changed.is_empty());

        // Save As takes the ODD along.
        let other = dir.path().join("Mine.nlogox");
        follow_save_as(&path, &other).unwrap();
        assert_eq!(logos_project::odd::OddDoc::load(&other).unwrap(), Some(doc));
    }
}
