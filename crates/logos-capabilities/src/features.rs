//! The Logos-only features of a model and what an export does with each.
//!
//! [`table`] lists every feature Logos adds to a model that the export target can't take as it
//! is, with its export rule and its import rule. The export ([`crate::export`]) follows the
//! rules and its report says what each did. The tests here read the features from the
//! capability table and from the code (the comment tags Logos writes, the files it writes beside
//! a model, the native engine's primitives) and fail for one without a row.

use std::ops::Range;

use logos_syntax::{SyntaxKind, lex, parse};
use schemars::JsonSchema;
use serde::Serialize;

/// Where a model is exported to. NetLogo is the only target; another target would have its own
/// rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Target {
    /// NetLogo 7.0.4 as it ships.
    NetLogo,
}

/// What the export does with a feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ExportRule {
    /// Replaced by target code, given in files beside the model.
    Translate,
    /// Its files are written beside the model, as they are; the target runs them.
    CarryFiles,
    /// It is comments in the code already, which the target keeps and ignores.
    CarryComments,
    /// Its files travel in the Logos block at the end of the code.
    CarryBlock,
    /// The code using it is held in `@logos:disabled` comments with a stand-in the target runs.
    Disable,
    /// It is kept as it is, and the export's report says what the target needs installed to
    /// run it (`Feature::needs`), as for an extension the target's own library offers.
    Require,
    /// The export stops and says why.
    Refuse,
}

/// What opening the exported model in Logos does with a feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ImportRule {
    /// Nothing to do: Logos reads it from the code or the files beside the model.
    AsIs,
    /// Logos recognizes the translation and runs it as the feature (the native queue for
    /// `logos-time.nls`).
    Recognize,
    /// Its files are written back beside the model from the Logos block.
    RestoreFiles,
    /// The disabled code is put back.
    Reenable,
}

/// One Logos-only feature.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Feature {
    pub id: &'static str,
    pub name: &'static str,
    pub export: ExportRule,
    pub import: ImportRule,
    /// The files Logos writes beside the model for it: `<model>` is the model's name without
    /// its extension, `<name>` any name.
    pub files: &'static [&'static str],
    /// The comment tags it writes in the code (`section` for `; --- @logos:section ... ---`).
    pub tags: &'static [&'static str],
    /// Capabilities that add it to a model.
    pub capabilities: &'static [&'static str],
    /// Extensions the native engine runs and the target doesn't ship.
    pub extensions: &'static [&'static str],
    /// What the target needs installed to run it, for a feature it keeps (`Require`); empty
    /// otherwise.
    pub needs: &'static str,
}

const NETLOGO: &[Feature] = &[
    Feature {
        id: "split-sections",
        name: "Split code in marked sections",
        export: ExportRule::CarryComments,
        import: ImportRule::AsIs,
        files: &[],
        tags: &["section"],
        capabilities: &[],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "included-code",
        name: "Code in included .nls files (split sections moved to files, the model's own)",
        export: ExportRule::CarryFiles,
        import: ImportRule::AsIs,
        files: &["<name>.nls", "<folder>/<name>.nls"],
        tags: &[],
        capabilities: &[],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "continuous-time",
        name: "Continuous time: events and state interrupts",
        export: ExportRule::Translate,
        import: ImportRule::Recognize,
        files: &["logos-time.nls"],
        tags: &[],
        capabilities: &[],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "behavior-library",
        name: "The Module Library's behavior code",
        export: ExportRule::CarryFiles,
        import: ImportRule::AsIs,
        files: &["behavior.nls", "logos-behavior.nls"],
        tags: &[],
        capabilities: &["behavior.apply", "behavior.tournament", "behavior.rename"],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "behavior-settings",
        name: "The Module Library's behavior settings",
        export: ExportRule::CarryBlock,
        import: ImportRule::RestoreFiles,
        // `<model>.renamed.json`: the old names of a model renamed, for its results.
        files: &["behavior.toml", "logos-behavior.toml", "*.renamed.json"],
        tags: &[],
        capabilities: &["behavior.apply", "behavior.tournament", "behavior.rename"],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "ecology-library",
        name: "The ecological process library's code",
        export: ExportRule::CarryFiles,
        import: ImportRule::AsIs,
        files: &["ecology.nls", "logos-ecology.nls"],
        tags: &[],
        capabilities: &["ecology.apply", "ecology.tournament"],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "ecology-settings",
        name: "The ecological process library's settings",
        export: ExportRule::CarryBlock,
        import: ImportRule::RestoreFiles,
        files: &["ecology.toml", "logos-ecology.toml"],
        tags: &[],
        capabilities: &["ecology.apply", "ecology.tournament"],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "fire-spread-library",
        name: "The fire-spread library's code",
        export: ExportRule::CarryFiles,
        import: ImportRule::AsIs,
        files: &["fire-spread.nls"],
        tags: &[],
        capabilities: &["fire_spread.apply"],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "noise-color-library",
        name: "The noise-color (DFA) library's code",
        export: ExportRule::CarryFiles,
        import: ImportRule::AsIs,
        files: &["noise-color.nls"],
        tags: &[],
        capabilities: &["noise_color.apply"],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "resilience-indicators-library",
        name: "The resilience-indicators (early-warning signals) library's code",
        export: ExportRule::CarryFiles,
        import: ImportRule::AsIs,
        files: &["resilience-indicators.nls"],
        tags: &[],
        capabilities: &["resilience_indicators.apply"],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "quantwealth-library",
        name: "The QuantWealth grave-wealth library's code",
        export: ExportRule::CarryFiles,
        import: ImportRule::AsIs,
        files: &["quantwealth.nls"],
        tags: &[],
        capabilities: &["quantwealth.apply"],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "economics-library",
        name: "The economics paradigms library's code",
        export: ExportRule::CarryFiles,
        import: ImportRule::AsIs,
        files: &["economics-paradigms.nls"],
        tags: &[],
        capabilities: &["economics.apply"],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "memetics-library",
        name: "The memetics (cultural-transmission) library's code",
        export: ExportRule::CarryFiles,
        import: ImportRule::AsIs,
        files: &["memetics.nls"],
        tags: &[],
        capabilities: &["memetics.apply"],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "llm-bridge",
        name: "The LLM bridge: its procedures, Python module and settings, which NetLogo runs \
               through the py extension",
        export: ExportRule::CarryFiles,
        import: ImportRule::AsIs,
        files: &["logos-llm.nls", "logos_llm.py", "logos-llm.toml"],
        tags: &[],
        capabilities: &["llm_bridge.add", "llm_bridge.set_settings"],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "diagram",
        name: "The Flowchart's diagrams: placement, notes, planned blocks, concept charts",
        export: ExportRule::CarryBlock,
        import: ImportRule::RestoreFiles,
        files: &["<model>.flow.json", "<model>.<name>.flow.json"],
        tags: &[],
        capabilities: &["flow.build", "flow.concept", "flow.add", "flow.fill"],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "project-settings",
        name: "Logos settings (logos.toml): the engine, split code, files, Python, secret names",
        export: ExportRule::CarryBlock,
        import: ImportRule::RestoreFiles,
        files: &["logos.toml"],
        tags: &[],
        capabilities: &[],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "experiment-designs",
        name: "Logos-only experiment settings: Latin hypercube, Sobol and Morris designs",
        export: ExportRule::CarryBlock,
        import: ImportRule::RestoreFiles,
        files: &["<model>.experiments.toml"],
        tags: &[],
        capabilities: &["behavior.tournament", "ecology.tournament"],
        extensions: &[],
        needs: "",
    },
    // Classroom experiments keep these in the experiment settings file too, which the block
    // carries whole; their own rows say so in the export's list of what the model uses.
    Feature {
        id: "experiment-notes",
        name: "An experiment's hypothesis, reasoning and answers",
        export: ExportRule::CarryBlock,
        import: ImportRule::RestoreFiles,
        files: &["<model>.experiments.toml"],
        tags: &[],
        capabilities: &[],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "experiment-presets",
        name: "Instructor presets: an experiment's values, locked settings and questions, and the \
               settings a student unlocked",
        export: ExportRule::CarryBlock,
        import: ImportRule::RestoreFiles,
        files: &["<model>.experiments.toml"],
        tags: &[],
        capabilities: &[],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "assignment",
        name: "A Logos assignment's description beside its unpacked model (assignment.toml): the \
               title, instructions, parts and the model's SHA-256",
        export: ExportRule::CarryBlock,
        import: ImportRule::RestoreFiles,
        files: &["assignment.toml"],
        tags: &[],
        capabilities: &[],
        extensions: &[],
        needs: "",
    },
    // the ODD kept as data beside the model.
    #[cfg(feature = "llm-and-publishing")]
    Feature {
        id: "odd",
        name: "The model's ODD kept as data: each element's text, whether it is checked, and \
               what Logos drafted it from",
        export: ExportRule::CarryBlock,
        import: ImportRule::RestoreFiles,
        files: &["<model>.odd.json"],
        tags: &[],
        capabilities: &[],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "data-dictionaries",
        name: "Data dictionaries of the files the model reads",
        export: ExportRule::CarryBlock,
        import: ImportRule::RestoreFiles,
        files: &["<name>.dictionary.toml"],
        tags: &[],
        capabilities: &["data.derive"],
        extensions: &[],
        needs: "",
    },
    Feature {
        id: "view-overlays",
        name: "View overlays (`; @view-overlay`; `; @logos:overlay` is still read)",
        export: ExportRule::CarryComments,
        import: ImportRule::AsIs,
        files: &[],
        tags: &["overlay"],
        capabilities: &[],
        extensions: &[],
        needs: "",
    },
    // NetLogo has no setting for the Interface tab's background. The choice is a comment line
    // in the code (`logos_project::background`), which the `.nlogox` carries, NetLogo keeps and
    // ignores, and Logos reads again on import.
    Feature {
        id: "interface-background",
        name: "The Interface tab's background for this model (`; @interface-background`; `; @logos:background` is still read)",
        export: ExportRule::CarryComments,
        import: ImportRule::AsIs,
        files: &[],
        tags: &["background"],
        capabilities: &[],
        extensions: &[],
        needs: "",
    },
    // NetLogo 7.0.4 names a slider's or chooser's global from its label, so the file's label is
    // always the variable and a label of the user's own is a comment line in the code
    // (`logos_nlogox::labels`), which the `.nlogox` carries, NetLogo keeps and ignores (it shows
    // the variable's name), and Logos reads again on import.
    Feature {
        id: "widget-labels",
        name: "Labels of sliders and choosers that only Logos shows (`; @widget-label`; `; @logos:label` is still read)",
        export: ExportRule::CarryComments,
        import: ImportRule::AsIs,
        files: &[],
        tags: &["label"],
        capabilities: &[],
        extensions: &[],
        needs: "",
    },
    // A slider's, switch's, chooser's or input box's color of the author's own: a comment line in
    // the code (`logos_nlogox::colors`) that the `.nlogox` carries, NetLogo keeps and ignores, and
    // Logos reads again on import (docs/widget-colors.md).
    Feature {
        id: "widget-colors",
        name: "Colors of sliders, switches, choosers and input boxes (`; @widget-color`, docs/widget-colors.md)",
        export: ExportRule::CarryComments,
        import: ImportRule::AsIs,
        files: &[],
        // The line names no vendor (`@widget-color`, not `@logos:...`), so it has no tag here.
        tags: &[],
        capabilities: &[],
        extensions: &[],
        needs: "",
    },
    // The cards shown when you point at or tap a turtle or a link (`; @view-hover`, docs/view-hover.md), which the assistant edits with
    // these capabilities. Comments only: NetLogo keeps and ignores them, and the model's numbers never depend on them.
    Feature {
        id: "view-hover",
        name: "Hover and tap cards for turtles and links (`; @view-hover`, docs/view-hover.md)",
        export: ExportRule::CarryComments,
        import: ImportRule::AsIs,
        files: &[],
        // The line names no vendor, so it has no tag here.
        tags: &[],
        capabilities: &["model.add_view_hover", "model.remove_view_hover"],
        extensions: &[],
        needs: "",
    },
    // A monitor that wraps its text over several lines (`; @widget-wrap`, docs/widget-wrap.md): a comment NetLogo keeps and ignores.
    Feature {
        id: "widget-wrap",
        name: "Monitors that wrap their text (`; @widget-wrap`, docs/widget-wrap.md)",
        export: ExportRule::CarryComments,
        import: ImportRule::AsIs,
        files: &[],
        tags: &[],
        capabilities: &[],
        extensions: &[],
        needs: "",
    },
    // NetLogo 7.0.4 doesn't ship `fetch` (its Extensions Manager installs it), so a model that
    // names it doesn't compile there; the export disables the code that uses it so the rest of
    // the model opens and runs.
    Feature {
        id: "fetch",
        name: "The fetch extension, which the native engine runs and NetLogo 7.0.4 doesn't ship",
        export: ExportRule::Disable,
        import: ImportRule::Reenable,
        files: &[],
        tags: &[],
        capabilities: &[],
        extensions: &["fetch"],
        needs: "",
    },
    // The 3D view's first height and color, named in the model's code as a comment
    // (`; @view3d height=<patch variable> color=<patch variable>`, app/src/landscape3dlogic.ts).
    // NetLogo ignores and keeps the comment.
    Feature {
        id: "view-3d-settings",
        name: "The 3D view's first height and color (`; @view3d`; `; @logos:view3d` is still read)",
        export: ExportRule::CarryComments,
        import: ImportRule::AsIs,
        files: &[],
        tags: &["view"],
        capabilities: &[],
        extensions: &[],
        needs: "",
    },
    // The 3D view's legend and labels (`; @view3d-class`, `-water`, `-river`, `-place`, `-count`,
    // `-about`, `-show`, `-scenario`, `-reference`), which the
    // Legend and labels panel writes and the assistant writes with these capabilities. They are
    // comments only: NetLogo keeps and ignores them, and the model's numbers never depend on them.
    Feature {
        id: "view-3d-legend",
        name: "The 3D view's legend and labels (`; @view3d-class` and its kin; the `@logos:view3d-` spellings are still read)",
        export: ExportRule::CarryComments,
        import: ImportRule::AsIs,
        files: &[],
        tags: &[],
        capabilities: &[
            "model.add_view_hint",
            "model.replace_view_hint",
            "model.remove_view_hint",
        ],
        extensions: &[],
        needs: "",
    },
    // A model with a plain-NetLogo version of what its native code does holds both, so it falls
    // back to pure NetLogo when loaded there: the live code is plain NetLogo and the native
    // lines are comments inside `@logos:native` blocks that Logos's engine reads
    // (`logos_syntax::native`). NetLogo keeps the comments, so there is nothing to translate or
    // restore.
    Feature {
        id: "native-fallback",
        name: "Native blocks: native code held beside its plain-NetLogo fallback",
        export: ExportRule::CarryComments,
        import: ImportRule::AsIs,
        files: &[],
        tags: &["native", "plain"],
        capabilities: &[],
        extensions: &[],
        needs: "",
    },
    // The landscape extension is Logos's own, and no NetLogo has it. A model that names it would
    // not compile in NetLogo, and every exported model must open there, even if degraded, so, as
    // for `multiplex`, the export disables the procedures that use it and the interface fields
    // that name it. This is the net for a model with no plain-NetLogo fallback: a model that has
    // one holds it in `@logos:native` blocks (the `native-fallback` row), uses no `landscape:`
    // primitive in its live code, and opens and runs in NetLogo as it is. If NetLogo gains such
    // an extension, the rule would become `Require`.
    Feature {
        id: "landscape-extension",
        name: "The landscape extension, which the native engine runs and NetLogo doesn't have",
        export: ExportRule::Disable,
        import: ImportRule::Reenable,
        files: &[],
        tags: &[],
        capabilities: &[],
        extensions: &["landscape"],
        needs: "",
    },
    #[cfg(feature = "llm-and-publishing")]
    // NetLogo 7.0.4 doesn't ship NetLogo's own LLM extension either, but its Extensions Manager
    // installs it, and in a model that uses it the calls are what the model is about: the export
    // keeps the code as it is and says what NetLogo needs.
    Feature {
        id: "llm-extension",
        name: "NetLogo's LLM extension, which the native engine runs and NetLogo 7.0.4 doesn't ship",
        export: ExportRule::Require,
        import: ImportRule::AsIs,
        files: &[],
        tags: &[],
        capabilities: &[],
        extensions: &["llm"],
        needs: "NetLogo's LLM extension 1.1.0, installed from NetLogo's Extensions Manager",
    },
    // `multiplex` is Logos's own extension, and no NetLogo has it. A model that names it would
    // not compile in NetLogo, and every exported model must open there, even if degraded, so the
    // export disables the procedures that use it, as for `fetch`: the rest of the model opens and
    // runs, and each procedure that used the extension stops with a message. Logos puts the code
    // back on import. If NetLogo gains such an extension, the rule would become `Require`, with
    // what NetLogo needs installed.
    Feature {
        id: "multiplex-extension",
        name: "The multiplex extension, which the native engine runs and NetLogo doesn't have",
        export: ExportRule::Disable,
        import: ImportRule::Reenable,
        files: &[],
        tags: &[],
        capabilities: &[],
        extensions: &["multiplex"],
        needs: "",
    },
];

/// The features an export to `target` knows, each with its rules.
pub fn table(target: Target) -> &'static [Feature] {
    match target {
        Target::NetLogo => NETLOGO,
    }
}

/// The row with this id.
pub fn feature(target: Target, id: &str) -> Option<&'static Feature> {
    table(target).iter().find(|f| f.id == id)
}

/// A span of the code and what stands in for it.
type Edit = (Range<usize>, String);

/// The edits that disable a feature in one source, with the names of what was disabled.
struct Disabling {
    edits: Vec<Edit>,
    names: Vec<String>,
}

/// NetLogo's string literal for `text` (which has no line breaks).
fn netlogo_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Extensions that are Logos's own: no NetLogo has them, so there is nothing to install.
const LOGOS_OWN: &[&str] = &["landscape", "multiplex"];

/// The procedures that use `extension`'s primitives, each replaced by one that stops with a
/// message, and the `extensions` entry, which loses the extension.
fn disabling(code: &str, extension: &str) -> Disabling {
    let prefix = format!("{}:", extension.to_ascii_lowercase());
    let (tokens, _) = lex(code);
    let uses = |span: &Range<usize>| {
        tokens.iter().any(|t| {
            t.span.start >= span.start
                && t.span.end <= span.end
                && t.kind == SyntaxKind::IDENT
                && code[t.span.clone()]
                    .to_ascii_lowercase()
                    .starts_with(&prefix)
        })
    };
    let file = parse(code).source_file();
    let mut edits = Vec::new();
    let mut names = Vec::new();
    for d in file.declarations() {
        if d.keyword_lower() != "extensions" {
            continue;
        }
        let names_in: Vec<String> = d.names().iter().map(|t| t.text().to_owned()).collect();
        if !names_in.iter().any(|n| n.eq_ignore_ascii_case(extension)) {
            continue;
        }
        let kept: Vec<&str> = names_in
            .iter()
            .filter(|n| !n.eq_ignore_ascii_case(extension))
            .map(String::as_str)
            .collect();
        edits.push((d.span(), format!("extensions [ {} ]", kept.join(" "))));
        names.push("the extensions entry".to_owned());
    }
    for p in file.procedures() {
        let span = p.span();
        if !uses(&span) {
            continue;
        }
        let name = p.name().map(|t| t.text().to_owned()).unwrap_or_default();
        let params: Vec<String> = p.params().iter().map(|t| t.text().to_owned()).collect();
        let header = format!(
            "{} {name}{}",
            if p.is_reporter() { "to-report" } else { "to" },
            if params.is_empty() {
                String::new()
            } else {
                format!(" [ {} ]", params.join(" "))
            }
        );
        let message = netlogo_string(&if LOGOS_OWN.contains(&extension) {
            format!(
                "{name} uses the {extension} extension, which is Logos's own and NetLogo \
                 doesn't have. The export to NetLogo kept its code in the comments above; \
                 open the model in Logos, which restores it."
            )
        } else {
            format!(
                "{name} uses the {extension} extension, which NetLogo 7.0.4 doesn't ship. The \
                 export to NetLogo kept its code in the comments above; install {extension} \
                 from NetLogo's Extensions Manager and put it back, or open the model in \
                 Logos, which restores it."
            )
        });
        edits.push((span, format!("{header}\n  error {message}\nend")));
        names.push(name);
    }
    Disabling { edits, names }
}

/// `code` with the code that uses `feature`'s extension in disabled blocks, and the names of
/// what was disabled (procedures, the extensions entry); unchanged when nothing uses it.
pub fn disable(code: &str, feature: &Feature) -> (String, Vec<String>) {
    let mut out = code.to_owned();
    let mut all_names = Vec::new();
    for ext in feature.extensions {
        let Disabling { mut edits, names } = disabling(&out, ext);
        if edits.is_empty() {
            continue;
        }
        all_names.extend(names);
        edits.sort_by_key(|(span, _)| span.start);
        // Whole lines, with edits that share a line in one block.
        let mut regions: Vec<(Range<usize>, Vec<Edit>)> = Vec::new();
        for (span, with) in edits {
            let lines = logos_project::carry::whole_lines(&out, span.clone());
            match regions.last_mut() {
                Some((r, e)) if lines.start < r.end => {
                    r.end = r.end.max(lines.end);
                    e.push((span, with));
                }
                _ => regions.push((lines, vec![(span, with)])),
            }
        }
        for (region, edits) in regions.into_iter().rev() {
            let original = &out[region.clone()];
            let mut stand_in = original.to_owned();
            for (span, with) in edits.iter().rev() {
                stand_in.replace_range(span.start - region.start..span.end - region.start, with);
            }
            let block = logos_project::carry::disabled_block(feature.id, original, &stand_in);
            out.replace_range(region, &block);
        }
    }
    (out, all_names)
}

#[cfg(test)]
mod tests;
