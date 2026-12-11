//! Logos IDE extensions: a folder with a `logos-ext.toml` that adds
//! notebook analysis templates, NetLogo code snippets and commands to the app.
//!
//! Extensions are declarative: they add text and links, and loading one runs nothing. A
//! command opens a web page or a file in the extension's folder, inserts a snippet, or inserts
//! an analysis. The format is described in `docs/logos-extensions.md`.
//!
//! ```toml
//! [extension]
//! id = "lab-tools"
//! name = "Lab tools"
//!
//! [[template]]
//! id = "variance"
//! title = "Variance over time"
//! slots = [{ name = "metric", label = "Metric", kind = "metric" }]
//! python = '''
//! df.groupby("[step]")[{{metric}}].var().plot()
//! '''
//! ```

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::notebook::{AnalysisSlotDescriptor, ExtensionTemplate};

/// The manifest's file name.
pub const MANIFEST: &str = "logos-ext.toml";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    extension: Meta,
    #[serde(default)]
    template: Vec<TemplateDef>,
    #[serde(default)]
    snippet: Vec<SnippetDef>,
    #[serde(default)]
    command: Vec<CommandDef>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Meta {
    id: String,
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    author: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct TemplateDef {
    id: String,
    title: String,
    /// The catalog group; the extension's name if not given.
    discipline: Option<String>,
    #[serde(default)]
    purpose: String,
    #[serde(default)]
    slots: Vec<SlotDef>,
    /// Whether the analysis takes the experiment's list of metrics as `{{metrics}}`.
    #[serde(default)]
    metrics_list: bool,
    python: Option<String>,
    r: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct SlotDef {
    name: String,
    label: Option<String>,
    /// `metric`, `parameter` or `text`.
    #[serde(default = "metric")]
    kind: String,
    #[serde(default = "yes")]
    required: bool,
    default: Option<String>,
}

fn metric() -> String {
    "metric".into()
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct SnippetDef {
    id: String,
    title: String,
    #[serde(default)]
    description: String,
    code: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandDef {
    id: String,
    title: String,
    url: Option<String>,
    file: Option<String>,
    snippet: Option<String>,
    analysis: Option<String>,
}

/// A NetLogo code snippet an extension adds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snippet {
    pub id: String,
    pub title: String,
    pub description: String,
    pub code: String,
}

/// What a command does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    /// Opens a web page in the browser.
    Url { url: String },
    /// Opens a file in the extension's folder with the system's program for it.
    File { path: PathBuf },
    /// Inserts one of the extension's snippets at the cursor in the Code tab.
    Snippet { snippet: String },
    /// Opens the analysis picker on one of the extension's templates.
    Analysis { kind: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Command {
    pub id: String,
    pub title: String,
    pub action: Action,
}

/// One loaded extension. An extension with problems is listed with them and adds nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdeExtension {
    /// The extension's id, or the folder's name when the manifest can't be read.
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub dir: PathBuf,
    pub enabled: bool,
    pub problems: Vec<String>,
    /// Titles of the templates, for the list.
    pub templates: Vec<String>,
    #[serde(skip)]
    pub template_defs: Vec<ExtensionTemplate>,
    pub snippets: Vec<Snippet>,
    pub commands: Vec<Command>,
}

fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// The `{{name}}` placeholders in a template's code.
pub fn placeholders(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = code;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else { break };
        out.push(after[..end].trim().to_owned());
        rest = &after[end + 2..];
    }
    out
}

/// A path inside the extension's folder, or None for an absolute path or one that leaves it.
fn inside(dir: &Path, rel: &str) -> Option<PathBuf> {
    let p = Path::new(rel);
    p.components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
        .then(|| dir.join(p))
}

/// Reads one extension's folder.
pub fn load(dir: &Path) -> IdeExtension {
    let folder = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut ext = IdeExtension {
        id: folder.clone(),
        name: folder,
        version: String::new(),
        description: String::new(),
        author: String::new(),
        dir: dir.to_path_buf(),
        enabled: true,
        problems: Vec::new(),
        templates: Vec::new(),
        template_defs: Vec::new(),
        snippets: Vec::new(),
        commands: Vec::new(),
    };
    let text = match std::fs::read_to_string(dir.join(MANIFEST)) {
        Ok(t) => t,
        Err(e) => {
            ext.problems.push(format!("{MANIFEST} can't be read: {e}"));
            return ext;
        }
    };
    let m: Manifest = match toml::from_str(&text) {
        Ok(m) => m,
        Err(e) => {
            ext.problems.push(format!("{MANIFEST}: {}", e.message()));
            return ext;
        }
    };
    let problems = &mut ext.problems;
    if !valid_id(&m.extension.id) {
        problems.push(format!(
            "The id \"{}\" must be lower-case letters, digits, - and _",
            m.extension.id
        ));
    }
    let mut seen = BTreeSet::new();
    for t in &m.template {
        let what = format!("Template \"{}\"", t.id);
        if !valid_id(&t.id) || !seen.insert(("template", t.id.clone())) {
            problems.push(format!("{what}: the id is not valid or is used twice"));
        }
        if t.python.is_none() && t.r.is_none() {
            problems.push(format!("{what} has no python or r code"));
        }
        let mut names: BTreeSet<&str> = t.slots.iter().map(|s| s.name.as_str()).collect();
        names.insert("variables");
        if t.metrics_list {
            names.insert("metrics");
        }
        for s in &t.slots {
            if !valid_id(&s.name) || s.name == "metrics" || s.name == "variables" {
                problems.push(format!("{what}: the slot name \"{}\" is not valid", s.name));
            }
            if !matches!(s.kind.as_str(), "metric" | "parameter" | "text") {
                problems.push(format!(
                    "{what}: slot \"{}\" has kind \"{}\"; use metric, parameter or text",
                    s.name, s.kind
                ));
            }
        }
        for code in [&t.python, &t.r].into_iter().flatten() {
            for p in placeholders(code) {
                if !names.contains(p.as_str()) {
                    problems.push(format!("{what} uses {{{{{p}}}}}, which is not a slot"));
                }
            }
        }
    }
    for s in &m.snippet {
        if !valid_id(&s.id) || !seen.insert(("snippet", s.id.clone())) {
            problems.push(format!(
                "Snippet \"{}\": the id is not valid or is used twice",
                s.id
            ));
        }
    }
    let mut commands = Vec::new();
    for c in &m.command {
        let what = format!("Command \"{}\"", c.id);
        if !valid_id(&c.id) || !seen.insert(("command", c.id.clone())) {
            problems.push(format!("{what}: the id is not valid or is used twice"));
        }
        let set = [&c.url, &c.file, &c.snippet, &c.analysis]
            .iter()
            .filter(|x| x.is_some())
            .count();
        if set != 1 {
            problems.push(format!(
                "{what} needs exactly one of url, file, snippet and analysis"
            ));
            continue;
        }
        let action = if let Some(url) = &c.url {
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                problems.push(format!(
                    "{what}: the url must start with https:// or http://"
                ));
                continue;
            }
            Action::Url { url: url.clone() }
        } else if let Some(file) = &c.file {
            match inside(dir, file) {
                Some(path) if path.is_file() => Action::File { path },
                Some(_) => {
                    problems.push(format!("{what}: {file} isn't in the extension's folder"));
                    continue;
                }
                None => {
                    problems.push(format!(
                        "{what}: the file must be a path inside the extension's folder"
                    ));
                    continue;
                }
            }
        } else if let Some(s) = &c.snippet {
            if !m.snippet.iter().any(|x| &x.id == s) {
                problems.push(format!("{what}: there is no snippet \"{s}\""));
                continue;
            }
            Action::Snippet { snippet: s.clone() }
        } else {
            let a = c.analysis.as_ref().unwrap();
            if !m.template.iter().any(|x| &x.id == a) {
                problems.push(format!("{what}: there is no template \"{a}\""));
                continue;
            }
            Action::Analysis {
                kind: template_kind(&m.extension.id, a),
            }
        };
        commands.push(Command {
            id: c.id.clone(),
            title: c.title.clone(),
            action,
        });
    }
    ext.id = m.extension.id.clone();
    ext.name = m.extension.name.clone();
    ext.version = m.extension.version.clone();
    ext.description = m.extension.description.clone();
    ext.author = m.extension.author.clone();
    if !ext.problems.is_empty() {
        return ext;
    }
    ext.templates = m.template.iter().map(|t| t.title.clone()).collect();
    ext.template_defs = m
        .template
        .iter()
        .map(|t| ExtensionTemplate {
            kind: template_kind(&m.extension.id, &t.id),
            discipline: t
                .discipline
                .clone()
                .unwrap_or_else(|| m.extension.name.clone()),
            title: t.title.clone(),
            purpose: t.purpose.clone(),
            slots: t
                .slots
                .iter()
                .map(|s| AnalysisSlotDescriptor {
                    name: s.name.clone(),
                    label: s.label.clone().unwrap_or_else(|| s.name.clone()),
                    kind: s.kind.clone(),
                    required: s.required,
                    default_value: s.default.clone(),
                })
                .collect(),
            accepts_metrics_list: t.metrics_list,
            python: t.python.clone(),
            r: t.r.clone(),
        })
        .collect();
    ext.snippets = m
        .snippet
        .iter()
        .map(|s| Snippet {
            id: s.id.clone(),
            title: s.title.clone(),
            description: s.description.clone(),
            code: s.code.clone(),
        })
        .collect();
    ext.commands = commands;
    ext
}

/// An extension template's kind in the catalog: `ext.<extension>.<template>`.
pub fn template_kind(extension: &str, template: &str) -> String {
    format!("ext.{extension}.{template}")
}

/// Every extension in `root` (one folder each), sorted by name. Extensions whose id is in
/// `disabled` are listed but off; of two with the same id, the second has a problem.
pub fn load_all(root: &Path, disabled: &[String]) -> Vec<IdeExtension> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.join(MANIFEST).is_file())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    let mut out: Vec<IdeExtension> = Vec::new();
    for d in dirs {
        let mut e = load(&d);
        if out.iter().any(|x| x.id == e.id) {
            e.problems
                .push(format!("Another extension already has the id \"{}\"", e.id));
            e.template_defs.clear();
            e.snippets.clear();
            e.commands.clear();
        }
        e.enabled = !disabled.contains(&e.id);
        out.push(e);
    }
    out.sort_by_key(|e| e.name.to_lowercase());
    out
}

/// Makes the templates of the enabled extensions without problems part of the analysis
/// catalog.
pub fn register(extensions: &[IdeExtension]) {
    crate::notebook::set_extension_templates(
        extensions
            .iter()
            .filter(|e| e.enabled && e.problems.is_empty())
            .flat_map(|e| e.template_defs.iter().cloned())
            .collect(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notebook::{AnalysisItem, analysis_catalog_with, render_extension_template};

    const GOOD: &str = r#"
[extension]
id = "lab-tools"
name = "Lab tools"
version = "1.0"

[[template]]
id = "variance"
title = "Variance over time"
purpose = "The variance of a metric across runs at each step."
slots = [{ name = "metric", label = "Metric" }, { name = "group", kind = "parameter", required = false }]
metrics_list = true
python = '''
col = {{metric}}
print(df.groupby({{group}})[col].var(), {{metrics}}, {{variables}})
'''
r = '''
print(var(df[[{{metric}}]]))
'''

[[snippet]]
id = "count-by-color"
title = "Count turtles by color"
code = "show map [c -> count turtles with [color = c]] base-colors"

[[command]]
id = "insert-count"
title = "Insert: count turtles by color"
snippet = "count-by-color"

[[command]]
id = "handbook"
title = "Lab handbook"
url = "https://example.org/handbook"

[[command]]
id = "readme"
title = "Read me"
file = "README.md"

[[command]]
id = "variance"
title = "Variance analysis"
analysis = "variance"
"#;

    fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
        let d = dir.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(MANIFEST), text).unwrap();
        d
    }

    #[test]
    fn loads_an_extension_and_adds_its_template() {
        let tmp = tempfile::tempdir().unwrap();
        let d = write(tmp.path(), "lab", GOOD);
        std::fs::write(d.join("README.md"), "hello").unwrap();
        let all = load_all(tmp.path(), &[]);
        assert_eq!(all.len(), 1);
        let e = &all[0];
        assert!(e.problems.is_empty(), "{:?}", e.problems);
        assert_eq!(e.commands.len(), 4);
        assert_eq!(
            e.commands[0].action,
            Action::Snippet {
                snippet: "count-by-color".into()
            }
        );
        assert_eq!(
            e.commands[2].action,
            Action::File {
                path: d.join("README.md")
            }
        );
        // The global registry is left alone: other tests run every template in the catalog.
        let cat = analysis_catalog_with(&e.template_defs);
        let t = cat
            .templates
            .iter()
            .find(|t| t.kind == "ext.lab-tools.variance")
            .unwrap();
        assert_eq!(t.discipline, "Lab tools");
        assert!(cat.disciplines.contains(&"Lab tools".to_owned()));
        let item = AnalysisItem {
            kind: t.kind.clone(),
            bindings: [("metric".to_owned(), "count \"sheep\"".to_owned())].into(),
            ..AnalysisItem::default()
        };
        let metrics = vec!["a".to_owned(), "b".to_owned()];
        let vars = vec!["density".to_owned()];
        let def = &e.template_defs[0];
        let py = render_extension_template(def, &item, "python", &metrics, &vars);
        assert_eq!(py.len(), 1);
        assert!(
            py[0].1.contains(r#"col = "count \"sheep\"""#),
            "{}",
            py[0].1
        );
        assert!(py[0].1.contains(r#"["a","b"], ["density"]"#), "{}", py[0].1);
        // An optional slot left empty is None in Python.
        assert!(py[0].1.contains("groupby(None)"), "{}", py[0].1);
        let r = render_extension_template(def, &item, "r", &metrics, &vars);
        assert!(r[0].1.contains(r#"df[["count \"sheep\""]]"#), "{}", r[0].1);
    }

    #[test]
    fn reports_problems_and_adds_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "bad",
            r#"
[extension]
id = "Bad Id"
name = "Bad"

[[template]]
id = "t"
title = "T"
python = "print({{nope}})"

[[command]]
id = "c"
title = "C"
file = "../outside.txt"

[[command]]
id = "d"
title = "D"
url = "https://a"
snippet = "x"
"#,
        );
        write(
            tmp.path(),
            "typo",
            "[extension]\nid = \"x\"\nname = \"X\"\nnmae = 1\n",
        );
        let all = load_all(tmp.path(), &[]);
        let bad = all.iter().find(|e| e.name == "Bad").unwrap();
        let text = bad.problems.join("\n");
        assert!(text.contains("lower-case"), "{text}");
        assert!(text.contains("{{nope}}"), "{text}");
        assert!(text.contains("inside the extension's folder"), "{text}");
        assert!(text.contains("exactly one"), "{text}");
        assert!(bad.template_defs.is_empty() && bad.commands.is_empty());
        let typo = all.iter().find(|e| e.id == "typo").unwrap();
        assert!(typo.problems[0].contains("nmae"), "{:?}", typo.problems);
    }

    #[test]
    fn disabled_and_duplicate_extensions() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "a",
            GOOD.replace("file = \"README.md\"", "url = \"https://x\"")
                .as_str(),
        );
        write(
            tmp.path(),
            "b",
            GOOD.replace("file = \"README.md\"", "url = \"https://x\"")
                .as_str(),
        );
        let all = load_all(tmp.path(), &["lab-tools".to_owned()]);
        assert!(all.iter().all(|e| !e.enabled));
        assert!(all[1].problems[0].contains("already has the id"));
    }
}
