//! A model's declarations and procedures, as the Model panel lists them.

use std::sync::Arc;

use logos_syntax::Language;
use schemars::JsonSchema;
use serde::Serialize;

/// One row of a model's outline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OutlineEntry {
    pub name: String,
    /// `extensions`, `includes`, `globals`, `breed`, `variables`, `procedure` or `reporter`.
    pub kind: String,
    /// A procedure's parameters (`[a b]`) or a breed's singular name.
    pub detail: Option<String>,
    /// For an agent variable or a breed, the declaration it is in: `turtles-own`,
    /// `wolves-own`, `breed`, `directed-link-breed`, ...
    pub group: Option<String>,
    /// For a reporter, the type it returns, where that can be told.
    pub returns: Option<String>,
    /// Byte offsets in the code.
    pub start: usize,
    pub end: usize,
    /// The line in the code, from 1.
    pub line: usize,
}

/// Declarations and procedures of a model's code, for the side panel: one entry for each
/// declared name and each procedure. A breed is one entry: its plural name, with the singular
/// as its detail. `language` gives NetLogo's primitive table for a list of extensions, if it
/// can be had; without it, fewer reporters have a known return type.
pub fn outline(
    code: &str,
    language: &dyn Fn(&[String]) -> Option<Arc<Language>>,
) -> Vec<OutlineEntry> {
    use logos_lsp::analysis::{Analysis, Source, SymbolKind};
    let extensions: Vec<String> = logos_syntax::structure_of([code])
        .extensions
        .iter()
        .map(|e| e.to_ascii_lowercase())
        .collect();
    let a = Analysis::new(
        vec![Source {
            name: "model".into(),
            code: code.to_string(),
        }],
        Vec::new(),
        language(&extensions),
    );
    let returns = a.report_types(0);
    let line = |at: usize| code[..at.min(code.len())].matches('\n').count() + 1;
    let mut out = Vec::new();
    for s in a.outline(0) {
        let keyword = s.name.to_ascii_lowercase();
        let entry = |name: String, kind: &str, range: std::ops::Range<usize>| OutlineEntry {
            line: line(range.start),
            name,
            kind: kind.into(),
            detail: None,
            group: None,
            returns: None,
            start: range.start,
            end: range.end,
        };
        match s.kind {
            SymbolKind::Command | SymbolKind::Reporter => {
                let reporter = s.kind == SymbolKind::Reporter;
                out.push(OutlineEntry {
                    detail: s.detail,
                    returns: reporter
                        .then(|| returns.get(&s.name.to_ascii_uppercase()).cloned())
                        .flatten(),
                    ..entry(
                        s.name,
                        if reporter { "reporter" } else { "procedure" },
                        s.range,
                    )
                });
            }
            SymbolKind::Breed => {
                let mut names = s.names.into_iter();
                let Some((plural, _)) = names.next() else {
                    continue;
                };
                out.push(OutlineEntry {
                    detail: names.next().map(|(n, _)| n),
                    group: Some(keyword.clone()),
                    ..entry(plural, "breed", s.range)
                });
            }
            SymbolKind::Global | SymbolKind::Variable | SymbolKind::Extension => {
                let (kind, group) = match s.kind {
                    SymbolKind::Global => ("globals", None),
                    SymbolKind::Variable => ("variables", Some(keyword.clone())),
                    _ if keyword == "__includes" => ("includes", None),
                    _ => ("extensions", None),
                };
                for (name, range) in s.names {
                    out.push(OutlineEntry {
                        group: group.clone(),
                        ..entry(name.trim_matches('"').to_owned(), kind, range)
                    });
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outline_of_code() {
        let code = "extensions [ nw ]\nglobals [ a b ]\nbreed [ wolves wolf ]\n\
            directed-link-breed [ roads road ]\nturtles-own [ energy ]\n\
            wolves-own [ hunger age ]\npatches-own [ grass ]\n\
            to setup\nend\nto-report x [ y ]\n  report y\nend\nto-report five report 5 end\n";
        let o = outline(code, &|_| None);
        let rows: Vec<_> = o
            .iter()
            .map(|e| {
                (
                    e.kind.as_str(),
                    e.name.as_str(),
                    e.detail.as_deref(),
                    e.group.as_deref(),
                    e.returns.as_deref(),
                    e.line,
                )
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                ("extensions", "nw", None, None, None, 1),
                ("globals", "a", None, None, None, 2),
                ("globals", "b", None, None, None, 2),
                ("breed", "wolves", Some("wolf"), Some("breed"), None, 3),
                (
                    "breed",
                    "roads",
                    Some("road"),
                    Some("directed-link-breed"),
                    None,
                    4
                ),
                ("variables", "energy", None, Some("turtles-own"), None, 5),
                ("variables", "hunger", None, Some("wolves-own"), None, 6),
                ("variables", "age", None, Some("wolves-own"), None, 6),
                ("variables", "grass", None, Some("patches-own"), None, 7),
                ("procedure", "setup", None, None, None, 8),
                ("reporter", "x", Some("[y]"), None, None, 10),
                ("reporter", "five", None, None, Some("number"), 13),
            ]
        );
        // A name's entry covers the name, for revealing it in the code.
        let b = &o[2];
        assert_eq!(&code[b.start..b.end], "b");
    }
}
