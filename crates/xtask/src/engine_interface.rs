//! `cargo xtask check-engine-interface`: `docs/engine-interface.md` must have a row for every
//! method and notification of the bridge protocol, every kind of binary frame, and every method
//! of the `Engine` trait. A test runs the check on the repository, so `cargo test` fails when
//! one is added without a row.
//!
//! What the check reads:
//! - `protocol/PROTOCOL.md`, Section 5: a line that starts with a bold method name
//!   (`` **`workspace.open`** ``), the first cell of each row of the notifications table
//!   (5.5), and the lines of the code block in 5.6 that start with a method name; and the
//!   headings `### 6.N` of Section 6, one per kind of binary frame (key `6.N`).
//! - `crates/logos-capabilities/src/engine.rs`: the `fn` lines inside `pub trait Engine`
//!   (key `Engine::name`).
//! - The sources that send or answer protocol messages (the client, the native bridge and the
//!   Java bridge): every string that is exactly a method name of the protocol's namespaces. A
//!   method that code has and `PROTOCOL.md` hasn't is caught the same way.
//! - `docs/engine-interface.md`: the backticked names in the first cell of each table row.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context, Result};

/// The protocol's method namespaces, for finding method names in source files.
const NAMESPACES: &[&str] = &[
    "engine",
    "workspace",
    "model",
    "experiment",
    "hubnet",
    "run",
];

/// Sources that send or answer protocol messages.
const CODE: &[&str] = &[
    "crates/logos-bridge-client/src/client.rs",
    "crates/logos-native-bridge/src/server.rs",
    "crates/logos-native-bridge/src/workspace.rs",
    "bridge/src/main/java/org/logos/bridge/Bridge.java",
    "bridge/src/main/java/org/logos/bridge/Workspaces.java",
    "bridge/src/main/java/org/logos/bridge/HubNetClients.java",
];

/// The families a row's Family cell may name (the list in the document's "How to read the
/// tables").
const FAMILIES: &[&str] = &[
    "core",
    "netlogo-language",
    "view",
    "plots",
    "behaviorspace",
    "hubnet",
    "dialogs",
    "media",
    "native-engine",
    "test-only",
];

const DOCUMENT: &str = "docs/engine-interface.md";
const PROTOCOL: &str = "protocol/PROTOCOL.md";
const TRAIT: &str = "crates/logos-capabilities/src/engine.rs";

/// What the repository's files say exists.
pub struct Sources {
    pub protocol: String,
    pub engine_trait: String,
    pub document: String,
    /// Source files that mention protocol methods, with their paths.
    pub code: Vec<(String, String)>,
}

impl Sources {
    pub fn load(root: &Path) -> Result<Sources> {
        let read = |rel: &str| {
            std::fs::read_to_string(root.join(rel)).with_context(|| format!("cannot read {rel}"))
        };
        let mut code = Vec::new();
        for rel in CODE {
            code.push((rel.to_string(), read(rel)?));
        }
        Ok(Sources {
            protocol: read(PROTOCOL)?,
            engine_trait: read(TRAIT)?,
            document: read(DOCUMENT)?,
            code,
        })
    }
}

/// The backticked text in `cell`.
fn ticked(cell: &str) -> Vec<&str> {
    cell.split('`').skip(1).step_by(2).collect()
}

/// A name like `workspace.open`: a protocol namespace, a dot, letters.
fn is_method(s: &str) -> bool {
    s.split_once('.').is_some_and(|(ns, name)| {
        NAMESPACES.contains(&ns)
            && !name.is_empty()
            && name.chars().all(|c| c.is_ascii_alphabetic())
    })
}

/// Everything `PROTOCOL.md` defines that the document needs a row for, in the order the
/// protocol gives it, with where it is defined.
pub fn protocol_keys(md: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut section = String::new();
    let mut in_block = false;
    for line in md.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            section = h
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches('.')
                .into();
            continue;
        }
        if let Some(h) = line.strip_prefix("### ") {
            section = h.split_whitespace().next().unwrap_or("").into();
            if section.starts_with("6.") {
                out.push((section.clone(), format!("Section {section}")));
            }
            continue;
        }
        if line.starts_with("```") {
            in_block = !in_block;
            continue;
        }
        let place = || format!("Section {section}");
        if section.starts_with("5.") {
            if in_block {
                if section == "5.6" {
                    let name = line.split_whitespace().next().unwrap_or("");
                    if is_method(name) {
                        out.push((name.to_owned(), place()));
                    }
                }
            } else if let Some(rest) = line.strip_prefix("**`")
                && let Some((name, _)) = rest.split_once("`**")
                && is_method(name)
            {
                out.push((name.to_owned(), place()));
            } else if section == "5.5"
                && line.starts_with('|')
                && let Some(name) = ticked(line.split('|').nth(1).unwrap_or("")).first()
                && is_method(name)
            {
                out.push(((*name).to_owned(), place()));
            }
        }
    }
    out
}

/// The methods of `pub trait Engine`, as `Engine::name`.
pub fn trait_keys(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in src.lines() {
        if line.starts_with("pub trait Engine") {
            inside = true;
        } else if inside && line == "}" {
            break;
        } else if inside && let Some(rest) = line.strip_prefix("    fn ") {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            out.push(format!("Engine::{name}"));
        }
    }
    out
}

/// Protocol method names that appear as whole strings in `src`.
pub fn code_methods(src: &str) -> BTreeSet<String> {
    src.lines()
        .flat_map(|line| line.split('"'))
        .filter(|s| is_method(s))
        .map(str::to_owned)
        .collect()
}

/// The names the document has rows for.
pub fn document_keys(doc: &str) -> BTreeSet<String> {
    doc.lines()
        .filter(|l| l.starts_with('|'))
        .filter_map(|l| l.split('|').nth(1))
        .flat_map(ticked)
        .map(str::to_owned)
        .collect()
}

/// A name like `6.1` or `Engine::command` or a protocol method: a key that needs a family.
fn is_key(s: &str) -> bool {
    is_method(s)
        || s.starts_with("Engine::")
        || s.split_once('.').is_some_and(|(a, b)| {
            a == "6" && !b.is_empty() && b.chars().all(|c| c.is_ascii_digit())
        })
}

/// Rows whose Family cell is missing or names no family. A table with a Family column in its
/// header must give every row a known family; a table with a row key and no Family column
/// is reported once for each of its rows.
pub fn family_problems(doc: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut family_col: Option<usize> = None;
    let mut in_table = false;
    for line in doc.lines() {
        if !line.starts_with('|') {
            in_table = false;
            continue;
        }
        let cells: Vec<&str> = line.split('|').collect();
        if !in_table {
            in_table = true;
            family_col = cells.iter().position(|c| c.trim() == "Family");
            continue;
        }
        let Some(key) = ticked(cells.get(1).copied().unwrap_or("")).first().copied() else {
            continue;
        };
        if !is_key(key) {
            continue;
        }
        let family = family_col
            .and_then(|i| cells.get(i))
            .map_or("", |c| c.trim());
        if family.is_empty() {
            out.push(format!("{DOCUMENT} has no Family for `{key}`"));
        } else if !FAMILIES.contains(&family) {
            out.push(format!(
                "{DOCUMENT} gives `{key}` the Family `{family}`, which is not one of: {}",
                FAMILIES.join(", ")
            ));
        }
    }
    out
}

/// What is missing from or stale in the document; empty when it is complete.
pub fn problems(s: &Sources) -> Vec<String> {
    let rows = document_keys(&s.document);
    let mut out = Vec::new();
    let mut expected: BTreeSet<String> = BTreeSet::new();
    for (key, place) in protocol_keys(&s.protocol) {
        if !rows.contains(&key) {
            out.push(format!(
                "{PROTOCOL} {place} defines `{key}`, which {DOCUMENT} has no row for"
            ));
        }
        expected.insert(key);
    }
    for key in trait_keys(&s.engine_trait) {
        if !rows.contains(&key) {
            out.push(format!(
                "{TRAIT} has the method `{key}`, which {DOCUMENT} has no row for"
            ));
        }
        expected.insert(key);
    }
    for (path, text) in &s.code {
        for key in code_methods(text) {
            if !rows.contains(&key) {
                out.push(format!(
                    "{path} uses the protocol method `{key}`, which {DOCUMENT} has no row for \
                     (add it to {PROTOCOL} too)"
                ));
            }
        }
    }
    for key in &rows {
        let looks_like_one = is_key(key);
        if looks_like_one && !expected.contains(key) {
            out.push(format!(
                "{DOCUMENT} has a row for `{key}`, which neither {PROTOCOL} nor the Engine trait \
                 defines"
            ));
        }
    }
    out.extend(family_problems(&s.document));
    out.sort();
    out.dedup();
    out
}

/// Checks the repository at `root`.
pub fn check(root: &Path) -> Result<Vec<String>> {
    Ok(problems(&Sources::load(root)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROTOCOL_SAMPLE: &str = "\
## 5. Methods

### 5.1 Engine

**`engine.hello`**

```
params: { \"protocolVersion\": 1 }
```

**`workspace.open`** (protocol 1, G5)

### 5.5 Notifications (bridge to client)

| Method | Params |
|---|---|
| `workspace.output` | `{ \"text\": string }` |
| `run.finished` | `{}` |

### 5.6 HubNet clients for tests

```
hubnet.connect  params: { \"port\": int }
hubnet.send     params: {}
```

## 6. Binary data frames

### 6.1 View frame (`type = 0x01`)

### 6.2 Agent state (`type = 0x02`)

## 7. Values
";

    const TRAIT_SAMPLE: &str = "\
pub trait Engine: Send + Sync {
    /// Runs commands.
    fn command(&self, model: &Path) -> Result<(), CallError>;

    fn experiment_start_design(
        &self,
    ) -> Result<String, CallError> {
        Err(CallError::new())
    }
}

fn engine() {}
";

    fn complete_document() -> String {
        "\
| Method | Family | What |
|---|---|---|
| `engine.hello` | core | x |
| `workspace.open` | core | x |
| `workspace.output` | core | x |
| `run.finished` | core | x |
| `hubnet.connect` | test-only | x |
| `hubnet.send` | test-only | x |
| `6.1` View frame | view | x |
| `6.2` Agent state | core | x |
| `Engine::command` | core | x |
| `Engine::experiment_start_design` | behaviorspace | x |
"
        .into()
    }

    fn sources(document: String) -> Sources {
        Sources {
            protocol: PROTOCOL_SAMPLE.into(),
            engine_trait: TRAIT_SAMPLE.into(),
            document,
            code: vec![(
                "client.rs".into(),
                "self.call(\"workspace.open\", json!({}))".into(),
            )],
        }
    }

    #[test]
    fn reads_what_the_protocol_defines() {
        let keys: Vec<String> = protocol_keys(PROTOCOL_SAMPLE)
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        assert_eq!(
            keys,
            [
                "engine.hello",
                "workspace.open",
                "workspace.output",
                "run.finished",
                "hubnet.connect",
                "hubnet.send",
                "6.1",
                "6.2"
            ]
        );
    }

    #[test]
    fn reads_the_trait_and_the_code() {
        assert_eq!(
            trait_keys(TRAIT_SAMPLE),
            ["Engine::command", "Engine::experiment_start_design"]
        );
        let found = code_methods(
            "x(\"workspace.runSettings\"); \"workspace.\" \"workspace.a_b\" \"a workspace.b\" \"run.plots\"",
        );
        assert_eq!(
            found.into_iter().collect::<Vec<_>>(),
            ["run.plots", "workspace.runSettings"]
        );
    }

    #[test]
    fn a_complete_document_passes() {
        assert_eq!(
            problems(&sources(complete_document())),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_missing_row_is_named() {
        let doc = complete_document().replace("| `workspace.open` | core | x |\n", "");
        let found = problems(&sources(doc));
        assert!(
            found.iter().any(|p| p.contains("`workspace.open`")),
            "{found:?}"
        );
        // Defined in the protocol and used by the client: reported once for each.
        assert_eq!(found.len(), 2, "{found:?}");

        let doc = complete_document().replace("| `Engine::command` | core | x |\n", "");
        let found = problems(&sources(doc));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("`Engine::command`"));

        let doc = complete_document().replace("| `6.2` Agent state | core | x |\n", "");
        let found = problems(&sources(doc));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("`6.2`"));
    }

    #[test]
    fn a_method_only_the_code_has_is_named() {
        let mut s = sources(complete_document());
        s.code.push((
            "Workspaces.java".into(),
            "case \"workspace.rewind\" -> rewind(params);".into(),
        ));
        let found = problems(&s);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("Workspaces.java") && found[0].contains("`workspace.rewind`"));
    }

    #[test]
    fn a_row_for_a_method_that_is_gone_is_named() {
        let doc = complete_document() + "| `workspace.rewind` | core | x |\n";
        let found = problems(&sources(doc));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("`workspace.rewind`"));
    }

    #[test]
    fn prose_does_not_count_as_a_row() {
        let doc = complete_document().replace(
            "| `workspace.open` | core | x |\n",
            "Text that mentions `workspace.open`.\n",
        );
        assert!(
            problems(&sources(doc))
                .iter()
                .any(|p| p.contains("`workspace.open`"))
        );
    }

    #[test]
    fn a_row_without_a_family_is_named() {
        let doc =
            complete_document().replace("| `workspace.open` | core |", "| `workspace.open` |  |");
        let found = problems(&sources(doc));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("no Family for `workspace.open`"),
            "{found:?}"
        );

        let doc = complete_document().replace(
            "| `Engine::command` | core |",
            "| `Engine::command` | cor |",
        );
        let found = problems(&sources(doc));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("`Engine::command`") && found[0].contains("`cor`"));

        // A table with no Family column at all.
        let doc = "| Method | What |
|---|---|
| `Engine::command` | x |
";
        assert_eq!(family_problems(doc).len(), 1);
    }

    /// The repository's own files.
    #[test]
    fn engine_interface_document_is_complete() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let found = check(&root).unwrap();
        assert!(
            found.is_empty(),
            "{DOCUMENT} is out of date (run `cargo xtask check-engine-interface`):\n{}",
            found.join("\n")
        );
    }
}
