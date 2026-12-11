//! Watching a model run in the Flowchart.
//!
//! [`instrument`] makes a run-only copy of the model's code: before each top-level statement
//! of an entry procedure (`setup`, `go`) that runs steps, a call to `logos-flow-at` names the
//! steps it runs, and a last call before `end` says the procedure has finished. While
//! the copy is compiled in, `logos-flow-at` prints a line Logos catches (and doesn't show).
//! The bridge that reads the line pauses the model there for the time Logos sets
//! (`workspace.flowPause`), so the steps can be followed one at a time; the copy has no
//! pause code and no global of its own. The copy is compiled into the workspace only; the
//! model and its file never see it, and stopping the watch compiles the code without
//! it. It only adds text, so every other line runs as written.

use std::collections::BTreeSet;

use logos_syntax::{
    Context, Language, SyntaxKind, SyntaxNode, Target, ast::SourceFile, parse_with, structure_of,
};

/// What `logos-flow-at` prints first, so Logos and the bridge can tell its lines from the
/// model's own.
pub const MARK: &str = "@logos-flow ";
const AT: &str = "logos-flow-at";

/// The steps an entry procedure is running, from one printed line: the procedure's block id
/// and the indices of its steps (as in [`super::Schedule::steps`]); no steps when it finished.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct At {
    pub entry: String,
    pub steps: Vec<usize>,
}

/// Reads a line `logos-flow-at` printed, or `None` for any other line.
pub fn read_line(line: &str) -> Option<At> {
    let rest = line.trim_end().strip_prefix(MARK)?;
    let (entry, list) = rest.split_once(' ')?;
    let list = list.trim().strip_prefix('[')?.strip_suffix(']')?;
    let steps = list
        .split_whitespace()
        .map(|n| n.parse::<usize>().ok())
        .collect::<Option<Vec<_>>>()?;
    Some(At {
        entry: entry.to_owned(),
        steps,
    })
}

/// The run-only copy of `code`, with markers in the entry procedures (upper-case names) that
/// are in it. Needs NetLogo's primitive table: only the full parse knows where a statement
/// starts.
pub fn instrument(
    code: &str,
    language: &Language,
    interface_globals: &[String],
    entries: &[String],
) -> Result<String, String> {
    let structure = structure_of([code]);
    let up = AT.to_ascii_uppercase();
    if structure.globals.contains(&up)
        || structure.procedures.iter().any(|(p, _, _)| *p == up)
        || interface_globals.contains(&up)
    {
        return Err(format!(
            "The model already uses the name {AT}, which watching the flow needs."
        ));
    }
    let commands: BTreeSet<String> = structure
        .procedures
        .iter()
        .filter(|(_, reporter, _)| !reporter)
        .map(|(p, _, _)| p.clone())
        .collect();
    let full = parse_with(
        code,
        &Context {
            language,
            structure: &structure,
            interface_globals,
        },
    );
    if let Some(e) = full.parse.errors.first() {
        let line = code[..e.span.start.min(code.len())].matches('\n').count() + 1;
        return Err(format!(
            "The code has to compile before the flow can be watched: line {line}: {}",
            e.message
        ));
    }
    let file = SourceFile::cast(full.parse.syntax()).ok_or("no source file")?;
    let mut ins: Vec<(usize, String)> = Vec::new();
    for p in file.procedures() {
        let Some(name) = p.name() else { continue };
        let upper = name.text().to_ascii_uppercase();
        if !entries.contains(&upper) || p.is_reporter() {
            continue;
        }
        let Some(body) = p.body() else { continue };
        let range = |n: &SyntaxNode| -> (usize, usize) {
            (n.text_range().start().into(), n.text_range().end().into())
        };
        let (b0, b1) = range(&body);
        // The steps, in code order: calls to command procedures.
        let steps: Vec<usize> = full
            .references
            .iter()
            .filter(|r| r.span.start >= b0 && r.span.end <= b1)
            .filter(|r| matches!(&r.target, Target::Procedure(n) if commands.contains(n)))
            .map(|r| r.span.start)
            .collect();
        let entry = format!("proc:{upper}");
        let indent = body
            .children()
            .find(|n| n.kind() == SyntaxKind::STATEMENT)
            .map(|n| indent_at(code, range(&n).0))
            .filter(|i| !i.is_empty())
            .unwrap_or_else(|| "  ".into());
        for st in body
            .children()
            .filter(|n| n.kind() == SyntaxKind::STATEMENT)
        {
            let (s0, s1) = range(&st);
            let mine: Vec<String> = steps
                .iter()
                .enumerate()
                .filter(|(_, at)| **at >= s0 && **at < s1)
                .map(|(i, _)| i.to_string())
                .collect();
            if mine.is_empty() {
                continue;
            }
            let call = format!("{AT} \"{entry}\" [ {} ]", mine.join(" "));
            let text = if starts_line(code, s0) {
                format!("{call}\n{}", indent_at(code, s0))
            } else {
                format!("{call} ")
            };
            ins.push((s0, text));
        }
        // Finished: before `end`.
        let end = p.span().end;
        let end_kw = code[..end]
            .rfind(|c: char| !c.is_ascii_alphabetic())
            .map_or(0, |i| i + 1);
        let call = format!("{AT} \"{entry}\" [ ]");
        if starts_line(code, end_kw) {
            let ls = code[..end_kw].rfind('\n').map_or(0, |i| i + 1);
            ins.push((ls, format!("{indent}{call}\n")));
        } else {
            ins.push((end_kw, format!("{call} ")));
        }
    }
    let tail = format!(
        "{}\nto {AT} [ entry steps ]\n  print (word \"{MARK}\" entry \" \" steps)\nend\n",
        if code.ends_with('\n') { "" } else { "\n" }
    );
    ins.push((code.len(), tail));
    ins.sort_by_key(|(at, _)| *at);
    let mut out = String::with_capacity(code.len() + 512);
    let mut last = 0;
    for (at, text) in &ins {
        out.push_str(&code[last..*at]);
        out.push_str(text);
        last = *at;
    }
    out.push_str(&code[last..]);
    Ok(out)
}

fn starts_line(code: &str, at: usize) -> bool {
    let ls = code[..at].rfind('\n').map_or(0, |i| i + 1);
    code[ls..at].trim().is_empty()
}

fn indent_at(code: &str, at: usize) -> String {
    let ls = code[..at].rfind('\n').map_or(0, |i| i + 1);
    code[ls..]
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small primitive table with made-up masks, enough for the test models.
    fn language() -> Language {
        let ty = |name: &str, mask: u32| serde_json::json!({"name": name, "mask": mask});
        let prim = |name: &str,
                    kind: &str,
                    left: serde_json::Value,
                    args: Vec<serde_json::Value>,
                    returns: serde_json::Value,
                    precedence: i32| {
            let n = args.len();
            serde_json::json!({
                "name": name, "kind": kind, "left": left, "args": args, "returns": returns,
                "defaultArgCount": n, "minimumArgCount": n, "variadic": false,
                "precedence": precedence, "isRightAssociative": false, "agentClass": "OTPL",
                "blockAgentClass": null, "introducesContext": false, "canBeConcise": false,
                "extension": null
            })
        };
        let (number, boolean, agentset, wildcard) = (1, 2, 16, 0xff);
        let (command_block, reference, string) = (0x800, 0x400, 4);
        let null = serde_json::Value::Null;
        let c = |name: &str, args: Vec<serde_json::Value>| {
            prim(name, "command", null.clone(), args, null.clone(), 0)
        };
        // `word` takes any number of inputs in parentheses.
        let mut word = prim(
            "word",
            "reporter",
            null.clone(),
            vec![ty("value", wildcard | 0x2000)],
            ty("string", string),
            10,
        );
        word["variadic"] = serde_json::json!(true);
        word["defaultArgCount"] = serde_json::json!(2);
        let mut list = prim(
            "list",
            "reporter",
            null.clone(),
            vec![ty("value", wildcard | 0x2000)],
            ty("list", 8),
            10,
        );
        list["variadic"] = serde_json::json!(true);
        list["defaultArgCount"] = serde_json::json!(2);
        let t: logos_protocol::PrimitivesResult = serde_json::from_value(serde_json::json!({
            "netlogoVersion": "test",
            "primitives": [
                c("ask", vec![ty("agentset", agentset), ty("commands", command_block)]),
                c("if", vec![ty("condition", boolean), ty("commands", command_block)]),
                c("ifelse", vec![ty("condition", boolean), ty("commands", command_block), ty("commands", command_block)]),
                c("set", vec![ty("variable", reference), ty("value", wildcard)]),
                c("print", vec![ty("value", wildcard)]),
                c("wait", vec![ty("seconds", number)]),
                c("tick", vec![]),
                c("fd", vec![ty("steps", number)]),
                prim("turtles", "reporter", null.clone(), vec![], ty("agentset", agentset), 10),
                prim(">", "reporter", ty("number", number), vec![ty("number", number)], ty("TRUE/FALSE", boolean), 6),
                prim("=", "reporter", ty("value", wildcard), vec![ty("value", wildcard)], ty("TRUE/FALSE", boolean), 6),
                prim("not", "reporter", null.clone(), vec![ty("condition", boolean)], ty("TRUE/FALSE", boolean), 10),
                prim("+", "reporter", ty("number", number), vec![ty("number", number)], ty("number", number), 7),
                word,
                list,
                c("clear-all", vec![]),
                c("let", vec![ty("variable", reference), ty("value", wildcard)]),
                prim("item", "reporter", null.clone(), vec![ty("index", number), ty("list", 8)], ty("value", wildcard), 10),
            ],
            "constants": [{"name": "true", "value": true}, {"name": "false", "value": false}],
            "keywords": ["to", "to-report", "end", "globals", "turtles-own"],
            "typeMasks": {
                "number": number, "boolean": boolean, "string": string, "agentset": agentset,
                "list": 8, "command": 0x100, "reporter": 0x200,
                "reference": reference, "commandBlock": command_block, "reporterBlock": 0x1000,
                "repeatable": 0x2000, "optional": 0x4000, "codeBlock": 0x8000,
                "symbol": 0x10000, "wildcard": wildcard, "commandPrecedence": 0,
                "normalPrecedence": 10
            }
        }))
        .unwrap();
        Language::from_table(&t).unwrap()
    }

    const CODE: &str = "globals [ x ]

to setup
  set x 0
  ask turtles [ move ]
end

to go
  if x > 1 [ grow ]
  ask turtles [
    move
    grow
  ]
  set x x + 1
  tick
end

to move fd 1 end

to grow
end
";

    #[test]
    fn markers_before_the_statements_that_run_steps() {
        let lang = language();
        let out = instrument(CODE, &lang, &[], &["SETUP".into(), "GO".into()]).unwrap();
        // No pause code and no global of its own: the bridge pauses at the markers.
        assert!(out.starts_with("globals [ x ]\n"), "{out}");
        assert!(
            !out.contains("logos-flow-pause") && !out.contains("wait"),
            "{out}"
        );
        assert!(
            out.ends_with(
                "\nto logos-flow-at [ entry steps ]\n  print (word \"@logos-flow \" entry \" \" steps)\nend\n"
            ),
            "{out}"
        );
        assert!(
            out.contains(
                "to go\n  logos-flow-at \"proc:GO\" [ 0 ]\n  if x > 1 [ grow ]\n  logos-flow-at \"proc:GO\" [ 1 2 ]\n  ask turtles [\n    move\n    grow\n  ]\n  set x x + 1\n  tick\n  logos-flow-at \"proc:GO\" [ ]\nend"
            ),
            "{out}"
        );
        assert!(out.contains("  set x 0\n  logos-flow-at \"proc:SETUP\" [ 0 ]\n  ask turtles [ move ]\n  logos-flow-at \"proc:SETUP\" [ ]\nend"), "{out}");
        // Only additions: the original lines are all there, in order, as written.
        let mut rest = out.as_str();
        for line in CODE.lines() {
            let at = rest
                .find(line)
                .unwrap_or_else(|| panic!("{line:?} missing"));
            rest = &rest[at + line.len()..];
        }
        // The copy parses with the marker procedure in it.
        let s = structure_of([out.as_str()]);
        let full = parse_with(
            &out,
            &Context {
                language: &lang,
                structure: &s,
                interface_globals: &[],
            },
        );
        assert_eq!(full.parse.errors, Vec::new(), "{out}");
    }

    #[test]
    fn clear_all_is_left_as_written() {
        let lang = language();
        let code = "to setup\n  clear-all\n  ask turtles [ move ]\nend\nto move fd 1 end\n";
        let out = instrument(code, &lang, &[], &["SETUP".into()]).unwrap();
        assert!(
            out.starts_with("to setup\n  clear-all\n  logos-flow-at \"proc:SETUP\" [ 0 ]\n  ask turtles [ move ]\n  logos-flow-at \"proc:SETUP\" [ ]\nend\nto move fd 1 end\n"),
            "{out}"
        );
        assert!(!out.contains("logos-flow-keep") && !out.contains("logos-flow-pause"));
        let s = structure_of([out.as_str()]);
        let full = parse_with(
            &out,
            &Context {
                language: &lang,
                structure: &s,
                interface_globals: &[],
            },
        );
        assert_eq!(full.parse.errors, Vec::new(), "{out}");
    }

    #[test]
    fn one_line_procedures_and_no_globals() {
        let lang = language();
        let code = "to go ask turtles [ fd 1 ] tick end\nto setup end";
        let out = instrument(code, &lang, &[], &["GO".into()]).unwrap();
        // No steps of the model's own here, so only the "finished" marker.
        assert!(
            out.starts_with(
                "to go ask turtles [ fd 1 ] tick logos-flow-at \"proc:GO\" [ ] end\nto setup end\n"
            ),
            "{out}"
        );
    }

    #[test]
    fn names_it_needs_and_code_that_doesnt_compile() {
        let lang = language();
        let err = instrument(
            "to logos-flow-at end\nto go end",
            &lang,
            &[],
            &["GO".into()],
        );
        assert!(err.unwrap_err().contains("logos-flow-at"));
        let err = instrument(
            "to go end",
            &lang,
            &["LOGOS-FLOW-AT".into()],
            &["GO".into()],
        );
        assert!(err.unwrap_err().contains("logos-flow-at"));
        // The copy declares no global, so the model can use the name `logos-flow-pause` itself.
        let out = instrument(
            "globals [ logos-flow-pause ]\nto go end",
            &lang,
            &[],
            &["GO".into()],
        )
        .unwrap();
        assert!(
            out.starts_with("globals [ logos-flow-pause ]\nto go logos-flow-at"),
            "{out}"
        );
        let err = instrument("to go ] end", &lang, &[], &["GO".into()]);
        assert!(err.unwrap_err().starts_with("The code has to compile"));
    }

    #[test]
    fn lines_logos_catches() {
        assert_eq!(
            read_line("@logos-flow proc:GO [1 2]\n"),
            Some(At {
                entry: "proc:GO".into(),
                steps: vec![1, 2]
            })
        );
        assert_eq!(
            read_line("@logos-flow proc:GO []"),
            Some(At {
                entry: "proc:GO".into(),
                steps: vec![]
            })
        );
        assert_eq!(read_line("observer: 3"), None);
    }
}
