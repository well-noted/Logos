//! Removing a block's code from the model, when the user deletes the block on the Flowchart and
//! confirms that its code goes too. This is the one place the Flowchart takes code out: the
//! rule that the diagram only adds code holds for everything else.
//!
//! Only the definition goes: a procedure's `to ... end`, a variable's name in its declaration
//! (the declaration too when it was the only name), or a breed's `breed [ ... ]` line with its
//! `-own` line. Calls and other uses elsewhere stay, and are listed so the user knows the
//! Code tab will show them as problems.

use std::ops::Range;

use logos_nlogox::Nlogox;
use logos_syntax::parse;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{BlockKind, Diagram, EdgeKind};

/// What removing a block's code does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Removal {
    /// One line for each thing taken out of the code.
    pub summary: Vec<String>,
    /// What still uses it ("go calls it"), which the Code tab will show as problems.
    pub still_used: Vec<String>,
}

/// Takes the code of block `id` out of the model, which the diagram `d` was read from.
pub fn remove_code(
    model: &mut Nlogox,
    code: &str,
    d: &Diagram,
    id: &str,
) -> Result<Removal, String> {
    let (new, removal) = removed(code, d, id)?;
    model.set_code(&new).map_err(|e| e.to_string())?;
    Ok(removal)
}

/// The code without block `id`'s definition, and what that does.
pub fn removed(code: &str, d: &Diagram, id: &str) -> Result<(String, Removal), String> {
    let b = d
        .blocks
        .iter()
        .find(|b| b.id == id)
        .ok_or_else(|| format!("{id} is not in the diagram"))?;
    if let Some(file) = b.location.as_ref().and_then(|l| l.file.as_ref()) {
        return Err(format!(
            "{} is defined in {file}; open that file to remove it there.",
            b.name
        ));
    }
    let parsed = parse(code);
    let source = parsed.source_file();
    let mut cuts: Vec<Range<usize>> = Vec::new();
    let mut summary = Vec::new();
    match b.kind {
        BlockKind::Process | BlockKind::Reporter => {
            let p = source
                .procedures()
                .find(|p| {
                    p.name()
                        .is_some_and(|n| n.text().eq_ignore_ascii_case(&b.name))
                })
                .ok_or_else(|| format!("the code has no procedure {}", b.name))?;
            cuts.push(lines(code, p.span()));
            let what = if b.kind == BlockKind::Reporter {
                "reporter"
            } else {
                "procedure"
            };
            summary.push(format!("Removes the {what} {}", b.name));
        }
        BlockKind::Variable => {
            let owner = b.owner.as_deref().unwrap_or("agent:OBSERVER");
            let keyword = match owner {
                "agent:OBSERVER" => "globals".to_owned(),
                o => format!(
                    "{}-own",
                    o.trim_start_matches("agent:").to_ascii_lowercase()
                ),
            };
            let decl = source
                .declarations()
                .find(|dc| {
                    dc.keyword_lower() == keyword
                        && dc
                            .names()
                            .iter()
                            .any(|n| n.text().eq_ignore_ascii_case(&b.name))
                })
                .ok_or_else(|| format!("the code doesn't declare {} in {keyword}", b.name))?;
            let names = decl.names();
            if names.len() == 1 {
                cuts.push(lines(code, decl.span()));
            } else {
                let i = names
                    .iter()
                    .position(|n| n.text().eq_ignore_ascii_case(&b.name))
                    .expect("found above");
                let r = names[i].text_range();
                let (start, end): (usize, usize) = (r.start().into(), r.end().into());
                // The name and the space before it (after it, for the first name).
                let cut = if i > 0 {
                    usize::from(names[i - 1].text_range().end())..end
                } else {
                    start..usize::from(names[1].text_range().start())
                };
                cuts.push(cut);
            }
            summary.push(format!("Removes {} from {keyword}", b.name));
        }
        BlockKind::Agent => {
            if matches!(
                id,
                "agent:OBSERVER" | "agent:PATCHES" | "agent:TURTLES" | "agent:LINKS"
            ) {
                return Err(format!(
                    "{} are part of every NetLogo model and can't be removed.",
                    b.name
                ));
            }
            let own = format!("{}-own", b.name.to_ascii_lowercase());
            for dc in source.declarations() {
                let kw = dc.keyword_lower();
                let is_breed = matches!(
                    kw.as_str(),
                    "breed" | "directed-link-breed" | "undirected-link-breed"
                ) && dc
                    .names()
                    .first()
                    .is_some_and(|n| n.text().eq_ignore_ascii_case(&b.name));
                if is_breed || kw == own {
                    cuts.push(lines(code, dc.span()));
                    summary.push(format!("Removes the line {}", line_text(code, dc.span())));
                }
            }
            if cuts.is_empty() {
                return Err(format!("the code doesn't declare the breed {}", b.name));
            }
        }
        BlockKind::Parameter | BlockKind::Metric => {
            return Err(format!(
                "{} is a widget; remove it on the Interface tab.",
                b.name
            ));
        }
        _ => return Err(format!("{} has no code that can be removed here.", b.name)),
    }
    let still_used = uses(d, id, &b.name);
    cuts.sort_by_key(|c| c.start);
    let mut out = String::with_capacity(code.len());
    let mut at = 0;
    for c in &cuts {
        out.push_str(&code[at..c.start.max(at)]);
        at = at.max(c.end);
    }
    out.push_str(&code[at..]);
    Ok((
        out,
        Removal {
            summary,
            still_used,
        },
    ))
}

/// `span` widened to whole lines, with its line ending, and with the blank line before it when
/// a blank line or the end of the code follows, so no two blank lines are left together.
fn lines(code: &str, span: Range<usize>) -> Range<usize> {
    let start = code[..span.start].rfind('\n').map_or(0, |i| i + 1);
    let end = code[span.end..]
        .find('\n')
        .map_or(code.len(), |i| span.end + i + 1);
    if code[..start].ends_with("\n\n") && (end == code.len() || code[end..].starts_with('\n')) {
        return start - 1..end;
    }
    start..end
}

fn line_text(code: &str, span: Range<usize>) -> String {
    code[span].split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What in the diagram still uses block `id`: callers, readers and writers, buttons and
/// experiments that run it, and code that creates or asks a breed.
fn uses(d: &Diagram, id: &str, name: &str) -> Vec<String> {
    let label = |other: &str| {
        d.blocks
            .iter()
            .find(|b| b.id == other)
            .map_or_else(|| other.to_owned(), |b| b.name.clone())
    };
    // A breed's variables go with it, so their uses count too.
    let ids: Vec<&str> = std::iter::once(id)
        .chain(
            d.blocks
                .iter()
                .filter(|b| b.kind == BlockKind::Variable && b.owner.as_deref() == Some(id))
                .map(|b| b.id.as_str()),
        )
        .collect();
    let mut out = Vec::new();
    if let Some(entry) = d
        .blocks
        .iter()
        .find(|b| b.id == id)
        .and_then(|b| b.entry.clone())
    {
        out.push(format!("a {entry} runs {name}"));
    }
    for e in &d.edges {
        if e.planned || ids.contains(&e.from.as_str()) && ids.contains(&e.to.as_str()) {
            continue;
        }
        let by = label(&e.from);
        let line = if ids.contains(&e.to.as_str()) {
            match e.kind {
                EdgeKind::Calls => format!("{by} calls it"),
                EdgeKind::Reads => format!("{by} reads {}", label(&e.to)),
                EdgeKind::Writes => format!("{by} sets {}", label(&e.to)),
                EdgeKind::Creates => format!("{by} creates them"),
                EdgeKind::Removes => format!("{by} removes them"),
                _ => continue,
            }
        } else if e.context.as_deref() == Some(id) {
            format!("{by} asks them")
        } else {
            continue;
        };
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::diagram;

    fn model(code: &str) -> Nlogox {
        let text = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n  <experiments>\n  </experiments>\n</model>\n"
        );
        Nlogox::parse(text).expect("test model parses")
    }

    const CODE: &str = "breed [ sheep a-sheep ]
sheep-own [ energy ]
patches-own [ grass countdown ]
globals [ max-sheep ]

to setup
  clear-all
  set max-sheep 300
  create-sheep 10 [ set energy 5 ]
  reset-ticks
end

to go
  ask sheep [ eat-grass ]
  tick
end

to eat-grass  ; sheep procedure
  set energy energy + 1
end
";

    fn remove(id: &str) -> Result<(String, Removal), String> {
        let m = model(CODE);
        let d = diagram(&m, &[], None);
        removed(CODE, &d, id)
    }

    #[test]
    fn a_procedure_goes_with_its_blank_line_and_its_callers_are_listed() {
        let (code, r) = remove("proc:EAT-GRASS").unwrap();
        assert!(!code.contains("to eat-grass"));
        assert!(code.ends_with("  tick\nend\n"), "{code:?}");
        assert!(code.contains("ask sheep [ eat-grass ]"));
        assert_eq!(r.summary, ["Removes the procedure eat-grass"]);
        assert_eq!(r.still_used, ["go calls it"]);
        // Everything else is as it was: taking the procedure's lines out of the original
        // gives the new code.
        let gone = "\nto eat-grass  ; sheep procedure\n  set energy energy + 1\nend\n";
        assert_eq!(CODE.replace(gone, ""), code);
    }

    #[test]
    fn a_variable_leaves_its_declaration_or_takes_it_along() {
        let (code, r) = remove("var:PATCHES:GRASS").unwrap();
        assert!(code.contains("patches-own [ countdown ]"), "{code}");
        assert_eq!(r.summary, ["Removes grass from patches-own"]);
        assert!(r.still_used.is_empty());
        let (code, _) = remove("var:PATCHES:COUNTDOWN").unwrap();
        assert!(code.contains("patches-own [ grass ]"), "{code}");
        // The only name: the declaration goes.
        let (code, r) = remove("var:OBSERVER:MAX-SHEEP").unwrap();
        assert!(!code.contains("globals"), "{code}");
        assert_eq!(r.still_used, ["setup sets max-sheep"]);
    }

    #[test]
    fn a_breed_goes_with_its_own_line_and_its_uses_are_listed() {
        let (code, r) = remove("agent:SHEEP").unwrap();
        assert!(!code.contains("breed ["));
        assert!(!code.contains("sheep-own"));
        assert!(code.starts_with("patches-own"), "{code}");
        assert_eq!(
            r.summary,
            [
                "Removes the line breed [ sheep a-sheep ]",
                "Removes the line sheep-own [ energy ]"
            ]
        );
        assert!(
            r.still_used.contains(&"setup creates them".to_owned()),
            "{:?}",
            r.still_used
        );
        assert!(
            r.still_used.contains(&"go asks them".to_owned()),
            "{:?}",
            r.still_used
        );
    }

    #[test]
    fn built_in_agents_and_widgets_are_refused() {
        assert!(
            remove("agent:PATCHES")
                .unwrap_err()
                .contains("every NetLogo model")
        );
        assert!(remove("agent:OBSERVER").is_err());
        assert!(remove("proc:NOPE").is_err());
        // The result still parses into the same diagram less the block.
        let (code, _) = remove("proc:GO").unwrap();
        let d = diagram(&model(&code), &[], None);
        assert!(!d.blocks.iter().any(|b| b.id == "proc:GO"));
        assert!(d.blocks.iter().any(|b| b.id == "proc:SETUP"));
    }
}
