//! The names the agent behavior and ecology libraries add to a model.
//!
//! The libraries name what they add by what it is: a paradigm's or a process's name, not
//! Logos's (`satisficing-aspiration`, `q-epsilon`, `homesteads-paradigm`, `replicate`). Their
//! generators write names that start with the older `logos-` prefix, and a [`NameMap`] turns them
//! into the current ones. The same map renames a model made with the older names (Model >
//! Agent behavior... offers it), and is written beside the model so that results saved under
//! the old names still read under the new ones.

use std::collections::{BTreeMap, BTreeSet};

use logos_nlogox::Nlogox;

/// The prefix of the older names the libraries' generators write.
pub const LEGACY_PREFIX: &str = "logos-";

/// Whether a character continues a NetLogo name (names can hold `-`, `?` and other marks, so a
/// name only matches where neither side continues it).
pub fn continues_code(c: char) -> bool {
    c.is_alphanumeric() || "-_?!.%*<>=+/:'".contains(c)
}

/// The same outside the code of a `.nlogox` file, where `<` and `>` are the XML's tags.
pub fn continues_xml(c: char) -> bool {
    c.is_alphanumeric() || "-_?!.%*=+/:'".contains(c)
}

/// Old names to new ones, matched as whole names and without regard to case.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NameMap {
    /// Longest old name first, so a name isn't replaced inside a longer one it begins.
    pairs: Vec<(String, String)>,
}

impl NameMap {
    /// A map that changes nothing: a model that keeps the older names.
    pub fn identity() -> Self {
        Self::default()
    }

    pub fn from_pairs(pairs: impl IntoIterator<Item = (String, String)>) -> Self {
        let mut seen = BTreeSet::new();
        let mut pairs: Vec<(String, String)> = pairs
            .into_iter()
            .filter(|(a, b)| a != b)
            .filter(|(a, _)| seen.insert(a.to_ascii_lowercase()))
            .collect();
        pairs.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
        Self { pairs }
    }

    pub fn is_identity(&self) -> bool {
        self.pairs.is_empty()
    }

    /// (old, new), longest old name first.
    pub fn pairs(&self) -> &[(String, String)] {
        &self.pairs
    }

    /// The new name of `old`, or `old` when the map doesn't rename it.
    pub fn name(&self, old: &str) -> String {
        self.pairs
            .iter()
            .find(|(a, _)| a.eq_ignore_ascii_case(old))
            .map_or_else(|| old.to_owned(), |(_, b)| b.clone())
    }

    /// `text` (NetLogo code, or a file of it) with every whole old name renamed.
    pub fn apply(&self, text: &str) -> String {
        rename_with(text, &self.pairs, continues_code)
    }

    /// `text` outside NetLogo code, such as a `.nlogox` file's XML around its code.
    pub fn apply_xml(&self, text: &str) -> String {
        rename_with(text, &self.pairs, continues_xml)
    }

    /// Every string in `v` with its names renamed (an analysis's bindings and metrics).
    pub fn apply_json(&self, v: &mut serde_json::Value) {
        match v {
            serde_json::Value::String(s) => *s = self.apply(s),
            serde_json::Value::Array(a) => a.iter_mut().for_each(|x| self.apply_json(x)),
            serde_json::Value::Object(o) => o.values_mut().for_each(|x| self.apply_json(x)),
            _ => {}
        }
    }

    /// The map as the file beside a renamed model writes it.
    pub fn to_map(&self) -> BTreeMap<String, String> {
        self.pairs.iter().cloned().collect()
    }
}

/// `text` with each whole name of `names` renamed. A name written in upper case (a flowchart
/// block's id) is renamed in upper case.
pub fn rename_with(text: &str, names: &[(String, String)], continues: fn(char) -> bool) -> String {
    if names.is_empty() {
        return text.to_owned();
    }
    let lower = text.to_ascii_lowercase();
    let froms: Vec<String> = names.iter().map(|(f, _)| f.to_ascii_lowercase()).collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut before: Option<char> = None;
    'scan: while i < text.len() {
        if !before.is_some_and(continues) {
            for ((from, to), lower_from) in names.iter().zip(&froms) {
                if lower[i..].starts_with(lower_from.as_str()) {
                    // A full stop or colon that ends a sentence in a comment ends the name.
                    let mut rest = text[i + from.len()..].chars();
                    let after = rest.next();
                    let ends = !after.is_some_and(continues)
                        || (matches!(after, Some('.' | ':'))
                            && !rest.next().is_some_and(continues));
                    if ends {
                        let found = &text[i..i + from.len()];
                        let upper = found.chars().any(|c| c.is_ascii_uppercase())
                            && !found.chars().any(|c| c.is_ascii_lowercase());
                        out.push_str(&if upper {
                            to.to_ascii_uppercase()
                        } else {
                            to.clone()
                        });
                        i += from.len();
                        before = found.chars().next_back();
                        continue 'scan;
                    }
                }
            }
        }
        let c = text[i..].chars().next().expect("a character");
        out.push(c);
        i += c.len_utf8();
        before = Some(c);
    }
    out
}

/// Every name in `text` that starts with [`LEGACY_PREFIX`], comments and strings included, in
/// order and without repeats, in lower case.
pub fn legacy_names(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut word = String::new();
    for c in text.chars().chain(std::iter::once(' ')) {
        if continues_code(c) {
            word.push(c);
            continue;
        }
        let w = std::mem::take(&mut word).to_ascii_lowercase();
        // A name ends before a mark that only continues it (`logos-action]` has none, but
        // `logos-x.` at the end of a sentence has one).
        let w = w.trim_end_matches(['.', ':', ',']).to_owned();
        if w.starts_with(LEGACY_PREFIX) && seen.insert(w.clone()) {
            out.push(w);
        }
    }
    out
}

/// The names a model already uses, in lower case: its globals, breeds and their variables,
/// procedures and Interface variables, in its code and the `__includes` given in `others`.
/// `ours` are left out: the names a library made earlier in the same model, which it may use again.
pub fn model_names(model: &Nlogox, others: &[String], ours: &BTreeSet<String>) -> BTreeSet<String> {
    let code = model.code().unwrap_or_default();
    let s = logos_syntax::structure_of(
        std::iter::once(code.as_str()).chain(others.iter().map(String::as_str)),
    );
    let mut out: BTreeSet<String> = BTreeSet::new();
    out.extend(s.globals);
    out.extend(s.turtles_own);
    out.extend(s.patches_own);
    out.extend(s.links_own);
    for b in s.breeds {
        out.insert(b.name);
        out.extend(b.singular);
        out.extend(b.owns);
    }
    out.extend(s.procedures.into_iter().map(|p| p.0));
    out.extend(
        model
            .typed_widgets()
            .iter()
            .filter_map(|w| w.data.variable().map(str::to_owned)),
    );
    out.into_iter()
        .map(|n| n.to_ascii_lowercase())
        .filter(|n| !ours.contains(n) && !n.starts_with(LEGACY_PREFIX))
        .collect()
}

/// The new names, with any the model already uses given `<prefix>-` (the breed's or the
/// process's name). `overrides` holds the names given so before (the usual name, then the one
/// used) and gets the new ones. A name taken with and without the prefix is an error that says
/// which.
pub fn resolve(
    defaults: &[(String, String)],
    taken: &BTreeSet<String>,
    prefix: &str,
    overrides: &mut BTreeMap<String, String>,
    library: &str,
) -> Result<NameMap, String> {
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut out = Vec::new();
    for (old, new) in defaults {
        let chosen = match overrides.get(new) {
            Some(o) if !taken.contains(&o.to_ascii_lowercase()) => o.clone(),
            _ if !taken.contains(&new.to_ascii_lowercase()) => {
                overrides.remove(new);
                new.clone()
            }
            _ => {
                let alt = format!("{prefix}-{new}");
                if new.starts_with(&format!("{prefix}-"))
                    || taken.contains(&alt.to_ascii_lowercase())
                {
                    return Err(format!(
                        "The model already uses the name `{new}`, which the {library} needs. \
                         Rename the model's `{new}`, then apply again."
                    ));
                }
                overrides.insert(new.clone(), alt.clone());
                alt
            }
        };
        if !used.insert(chosen.to_ascii_lowercase()) && !old.eq_ignore_ascii_case(&chosen) {
            // Two of the library's names fell on one (an override equal to a usual name).
            return Err(format!(
                "The {library} would give two things the name `{chosen}`. Rename the model's \
                 `{new}`, then apply again."
            ));
        }
        out.push((old.clone(), chosen));
    }
    Ok(NameMap::from_pairs(out))
}

/// The file beside a renamed model that maps the older names to the new ones, for results saved
/// under the older names (their columns keep them) and anything else that reads them.
pub fn renamed_file(model_path: &std::path::Path) -> std::path::PathBuf {
    let stem = model_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "model".into());
    model_path.with_file_name(format!("{stem}.renamed.json"))
}

/// The text of [`renamed_file`]: the map, with a line on what it is for.
pub fn renamed_json(map: &BTreeMap<String, String>) -> String {
    let v = serde_json::json!({
        "about": "The agent behavior library's names before they were renamed, and the names \
                  they have now. Results saved before keep the old names as their column names; \
                  notebooks and comparisons read them under the new ones with this map.",
        "renamed": map,
    });
    serde_json::to_string_pretty(&v).unwrap_or_default() + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_renamed_whole_and_in_their_case() {
        let m = NameMap::from_pairs([
            ("logos-action".to_string(), "action".to_string()),
            ("logos-action-idx".to_string(), "q-action-index".to_string()),
        ]);
        assert_eq!(
            m.apply("set logos-action-idx 1 set logos-action [logos-action] of x logos-actions"),
            "set q-action-index 1 set action [action] of x logos-actions"
        );
        assert_eq!(m.apply("PROC LOGOS-ACTION"), "PROC ACTION");
        // In the XML around the code, a tag ends a name.
        assert_eq!(
            m.apply_xml("<metric>logos-action</metric>"),
            "<metric>action</metric>"
        );
        assert_eq!(
            m.apply("<metric>logos-action</metric>"),
            "<metric>logos-action</metric>"
        );
    }

    #[test]
    fn a_name_the_model_uses_gets_the_prefix_or_says_so() {
        let defaults = vec![
            ("logos-action".to_string(), "action".to_string()),
            ("logos-replicate".to_string(), "replicate".to_string()),
        ];
        let mut overrides = BTreeMap::new();
        let taken: BTreeSet<String> = ["action".to_string()].into();
        let m = resolve(&defaults, &taken, "homesteads", &mut overrides, "library").unwrap();
        assert_eq!(m.name("logos-action"), "homesteads-action");
        assert_eq!(m.name("logos-replicate"), "replicate");
        assert_eq!(overrides["action"], "homesteads-action");
        // Applied again, the override stays.
        let again = resolve(&defaults, &taken, "homesteads", &mut overrides, "library").unwrap();
        assert_eq!(again, m);
        let both: BTreeSet<String> = ["action".to_string(), "homesteads-action".to_string()].into();
        let err = resolve(
            &defaults,
            &both,
            "homesteads",
            &mut BTreeMap::new(),
            "agent behavior library",
        )
        .unwrap_err();
        assert!(err.contains("`action`"), "{err}");
    }

    #[test]
    fn legacy_names_are_found_in_code_comments_and_strings() {
        let t = "; made from logos-behavior.toml.\nset logos-action \"logos-x\" [logos-q-values]";
        assert_eq!(
            legacy_names(t),
            [
                "logos-behavior.toml",
                "logos-action",
                "logos-x",
                "logos-q-values"
            ]
        );
    }
}

/// A local variable, procedure input or anonymous procedure argument of generated code that
/// was renamed because the model already uses its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalRename {
    pub procedure: String,
    pub from: String,
    pub to: String,
}

/// Renames the locals, inputs and task arguments of `generated` (a library's `.nls` file)
/// that NetLogo would refuse in the model around it: names the model's globals, Interface
/// variables, breeds, agent variables, procedures or the primitives use (`beta`, `lambda`, `n`
/// in a model with those globals). Each clash gets the name with `-arg`, then `-arg2`, `-arg3`,
/// ... after it (the first that nothing uses), the same one in every procedure that needs it,
/// and every use of the name inside that procedure follows it. Code with no clash comes back
/// unchanged. `model_code` and `others` are the model's code section and its other
/// `__includes`; `interface_globals` the Interface's variables.
pub fn avoid_local_clashes(
    generated: &str,
    model_code: &str,
    others: &[String],
    interface_globals: &[String],
) -> (String, Vec<LocalRename>) {
    use logos_syntax::{
        Context, LocalKind, NameChecker, SyntaxKind, builtin, lex, parse_with, structure_of,
    };
    let language = builtin::language();
    let structure = structure_of(
        [model_code, generated]
            .into_iter()
            .chain(others.iter().map(String::as_str)),
    );
    let widgets: Vec<String> = interface_globals
        .iter()
        .map(|g| g.to_ascii_uppercase())
        .collect();
    let ctx = Context {
        language: &language,
        structure: &structure,
        interface_globals: &widgets,
    };
    let checker = NameChecker::new(&ctx);
    let full = parse_with(generated, &ctx);
    let (tokens, _) = lex(generated);
    let idents: Vec<(std::ops::Range<usize>, String)> = tokens
        .iter()
        .filter(|t| t.kind == SyntaxKind::IDENT)
        .map(|t| {
            (
                t.span.clone(),
                generated[t.span.clone()].to_ascii_lowercase(),
            )
        })
        .collect();
    let mut used: BTreeSet<String> = idents.iter().map(|(_, n)| n.clone()).collect();
    let mut chosen: BTreeMap<String, String> = BTreeMap::new();
    let mut renames = Vec::new();
    let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    for procedure in full.parse.source_file().procedures() {
        let span = procedure.span();
        let mut clashing: Vec<String> = Vec::new();
        for local in full
            .locals
            .iter()
            .filter(|l| l.span.start >= span.start && l.span.end <= span.end)
        {
            let lower = local.name.to_ascii_lowercase();
            if checker.clash(&lower, local.kind).is_some() && !clashing.contains(&lower) {
                clashing.push(lower);
            }
        }
        let name = procedure
            .name()
            .map(|t| t.text().to_owned())
            .unwrap_or_default();
        for old in clashing {
            let new = match chosen.get(&old) {
                Some(n) => n.clone(),
                None => {
                    let mut n = 1;
                    let new = loop {
                        let candidate = match n {
                            1 => format!("{old}-arg"),
                            _ => format!("{old}-arg{n}"),
                        };
                        if !used.contains(&candidate)
                            && checker.clash(&candidate, LocalKind::Parameter).is_none()
                        {
                            break candidate;
                        }
                        n += 1;
                    };
                    used.insert(new.clone());
                    chosen.insert(old.clone(), new.clone());
                    new
                }
            };
            for (at, text) in &idents {
                if at.start >= span.start && at.end <= span.end && *text == old {
                    edits.push((at.clone(), new.clone()));
                }
            }
            renames.push(LocalRename {
                procedure: name.clone(),
                from: old,
                to: new,
            });
        }
    }
    if edits.is_empty() {
        return (generated.to_owned(), renames);
    }
    edits.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
    let mut out = generated.to_owned();
    for (r, new) in edits {
        out.replace_range(r, &new);
    }
    (out, renames)
}
