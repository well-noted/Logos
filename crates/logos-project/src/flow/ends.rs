//! When a model's run ends, for the concept chart's loop (`app/src/flowloop.ts`): `go` stopping
//! itself (`if ticks >= 120 [ stop ]`), and each BehaviorSpace experiment's time limit and stop
//! condition.

use logos_nlogox::Nlogox;
use logos_syntax::{SyntaxKind, lex};
use serde::{Deserialize, Serialize};

/// One way a run ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct End {
    /// Who ends it: `go`, or an experiment's name.
    pub by: String,
    /// The condition, as written (`ticks >= 120`); none when `go` stops every time or an
    /// experiment has only a time limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    /// An experiment's time limit, in ticks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<u64>,
}

/// The ends of a model's runs: `go`'s own, then its experiments'.
pub fn ends(model: &Nlogox, code: &str) -> Vec<End> {
    let mut out = go_stops(code);
    for e in model.experiment_elements() {
        let by = model.attribute_value(e, "name").unwrap_or_default();
        let after = model
            .attribute_value(e, "timeLimit")
            .and_then(|t| t.trim().parse::<u64>().ok())
            .filter(|&t| t > 0);
        let condition = e
            .child("exitCondition")
            .and_then(|c| model.element_text(c).ok())
            .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|t| !t.is_empty());
        if after.is_some() || condition.is_some() {
            out.push(End {
                by,
                condition,
                after,
            });
        }
    }
    out
}

/// The conditions under which `go` stops: `if <condition> [ ... stop ... ]`, and a `stop` of its
/// own (no condition).
fn go_stops(code: &str) -> Vec<End> {
    let (tokens, _) = lex(code);
    let t: Vec<_> = tokens
        .into_iter()
        .filter(|t| !matches!(t.kind, SyntaxKind::WHITESPACE | SyntaxKind::COMMENT))
        .collect();
    let word = |i: usize| -> String {
        t.get(i)
            .filter(|t| t.kind == SyntaxKind::IDENT)
            .map(|t| code[t.span.clone()].to_ascii_lowercase())
            .unwrap_or_default()
    };
    // The body of `to go`.
    let Some(start) = (0..t.len()).find(|&i| word(i) == "to" && word(i + 1) == "go") else {
        return Vec::new();
    };
    let end = (start..t.len())
        .find(|&i| word(i) == "end")
        .unwrap_or(t.len());
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut i = start + 2;
    while i < end {
        match t[i].kind {
            SyntaxKind::L_BRACKET => depth += 1,
            SyntaxKind::R_BRACKET => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 && word(i) == "stop" {
            out.push(End {
                by: "go".into(),
                condition: None,
                after: None,
            });
        }
        if depth == 0 && word(i) == "if" {
            // The condition runs to the block that follows it.
            let Some(open) = (i + 1..end).find(|&j| t[j].kind == SyntaxKind::L_BRACKET) else {
                break;
            };
            let mut d = 0usize;
            let mut close = open;
            for (j, tok) in t.iter().enumerate().take(end).skip(open) {
                match tok.kind {
                    SyntaxKind::L_BRACKET => d += 1,
                    SyntaxKind::R_BRACKET => {
                        d -= 1;
                        if d == 0 {
                            close = j;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if (open + 1..close).any(|j| word(j) == "stop") && open > i + 1 {
                let text = &code[t[i + 1].span.start..t[open - 1].span.end];
                out.push(End {
                    by: "go".into(),
                    condition: Some(text.split_whitespace().collect::<Vec<_>>().join(" ")),
                    after: None,
                });
            }
            i = close + 1;
            continue;
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn go_stopping_itself_and_an_experiments_limits() {
        let code = "to go\n  if month = 7 [ harvest ]\n  if not any? turtles\n    [ user-message \"gone\" stop ]\n  \
                    ask turtles [ if energy < 0 [ stop ] ]\n  tick\n  if ticks >= 120 [ stop ]\nend\nto harvest\n  stop\nend\n";
        let model = Nlogox::parse(format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\"><code><![CDATA[{code}]]></code>\
             <widgets></widgets><info></info><experiments>\
             <experiment name=\"ten years\" repetitions=\"1\" timeLimit=\"120\"><setup>setup</setup><go>go</go></experiment>\
             <experiment name=\"until gone\" repetitions=\"1\"><setup>setup</setup><go>go</go><exitCondition>count turtles\n= 0</exitCondition></experiment>\
             <experiment name=\"open-ended\" repetitions=\"1\" timeLimit=\"0\"><setup>setup</setup><go>go</go></experiment>\
             </experiments></model>"
        ))
        .unwrap();
        let conditions: Vec<(String, Option<String>, Option<u64>)> = ends(&model, code)
            .into_iter()
            .map(|e| (e.by, e.condition, e.after))
            .collect();
        assert_eq!(
            conditions,
            [
                ("go".into(), Some("not any? turtles".into()), None),
                ("go".into(), Some("ticks >= 120".into()), None),
                ("ten years".into(), None, Some(120)),
                ("until gone".into(), Some("count turtles = 0".into()), None),
            ]
        );
    }
}
