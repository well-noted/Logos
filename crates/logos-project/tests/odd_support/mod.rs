//! What the ODD drafter's tests share: drafting a model of the repository, and checking a
//! draft against its model's code.

#![allow(dead_code)]

use std::path::PathBuf;

use logos_nlogox::Nlogox;
use logos_project::odd_draft::{Draft, Gathered, TO_WRITE, draft, gather};

pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The model at `rel` (from the repository's root), drafted with what is beside it.
pub fn drafted(rel: &str) -> (Nlogox, Gathered, Vec<Draft>) {
    let path = root().join(rel);
    let model = Nlogox::parse(std::fs::read_to_string(&path).unwrap()).unwrap();
    let g = gather(&path, &model);
    let d = draft(&model, &g, &[]);
    (model, g, d)
}

pub fn of<'a>(d: &'a [Draft], id: &str) -> &'a str {
    &d.iter().find(|e| e.id == id).unwrap().text
}

/// Checks a model's draft against its code: every name the draft gives in backticks as a
/// procedure, variable or breed is in the code; every condition, agentset and expression it
/// quotes is in the code as written (white space aside); every step it lists is a procedure,
/// `tick`, `stop`, `run` or an extension's command; every element has what the author writes.
pub fn matches_its_code(rel: &str) {
    {
        let (model, g, d) = drafted(rel);
        // The whole program's text, one space between words, lower case.
        let mut code = model.code().unwrap_or_default();
        for (_, t) in &g.includes {
            code.push('\n');
            code.push_str(t.as_deref().unwrap_or(""));
        }
        let plain_words = |s: &str| -> String {
            // Code with comment markers removed (a native block's lines are code too), and
            // white space made single spaces.
            s.lines()
                .map(|l| l.trim_start().trim_start_matches(';').trim())
                .collect::<Vec<_>>()
                .join(" ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_lowercase()
        };
        let program = plain_words(&code);
        let has_word = |w: &str| {
            let w = w.to_ascii_lowercase();
            program
                .split(|c: char| c.is_whitespace() || "[]()".contains(c))
                .any(|x| x == w)
        };
        // Submodels: each listed procedure is defined.
        for line in of(&d, "submodels").lines() {
            if let Some(rest) = line.strip_prefix("- `") {
                let name = rest.split('`').next().unwrap();
                assert!(
                    program.contains(&format!("to {name} "))
                        || program.contains(&format!("to-report {name} "))
                        || program.ends_with(&format!("to {name}")),
                    "{rel}: submodel `{name}` isn't defined"
                );
            }
        }
        // Entities: each variable or breed name is a word of the code.
        for line in of(&d, "entities").lines() {
            if !line.starts_with("- ") || line.starts_with("- `") {
                continue;
            }
            for (i, part) in line.split('`').enumerate() {
                if i % 2 == 1 && !part.contains(' ') && !part.contains('/') && !part.contains('.') {
                    assert!(has_word(part), "{rel}: `{part}` isn't in the code ({line})");
                }
            }
        }
        // Schedules: each step is a procedure or a known primitive; each quote is code.
        for id in ["process", "initialization"] {
            for line in of(&d, id).lines() {
                let t = line.trim_start();
                let Some(rest) = t.strip_prefix("- `") else {
                    continue;
                };
                let step = rest.split('`').next().unwrap();
                let first = step.split_whitespace().next().unwrap_or_default();
                assert!(
                    has_word(first)
                        || ["tick", "stop", "run", "reset-ticks", "tick-advance"].contains(&first)
                        || first.contains(':'),
                    "{rel}: step `{step}` isn't in the code"
                );
                // After the step's own name, the odd parts are prose and the even ones quotes.
                for (i, part) in rest.split('`').enumerate().skip(1) {
                    if i % 2 == 1 {
                        continue;
                    }
                    // Words of prose quoted in backticks are primitives' names: skip those.
                    let quote = part.trim_end_matches(" …").trim();
                    if quote.is_empty()
                        || [
                            "ask",
                            "foreach",
                            "with-local-randomness",
                            "carefully",
                            "every",
                            "loop",
                            "ask-concurrent",
                            "stop",
                            "tick",
                        ]
                        .contains(&quote)
                        || quote.contains(':') && !quote.contains(' ')
                    {
                        continue;
                    }
                    let q = plain_words(quote);
                    assert!(
                        program.contains(&q) || q.split(' ').all(has_word),
                        "{rel}: `{quote}` isn't code of the model ({line})"
                    );
                }
            }
        }
        // Every element ends with what only the author can write.
        for e in &d {
            assert!(e.text.contains(TO_WRITE), "{rel}: {} has no To write", e.id);
        }
    }
}

/// Sentences that are false for some model; the drafter must never write them.
pub fn says_nothing_the_old_drafter_got_wrong(rel: &str) {
    let (_, _, d) = drafted(rel);
    for e in &d {
        for bad in [
            "a grid of",
            "doesn't read data files",
            "it uses no external input",
            "The code uses none of NetLogo's random primitives",
            "so the order in which agents act is random",
            "The model has no `setup` procedure",
            "with their values as saved: ",
        ] {
            assert!(!e.text.contains(bad), "{rel}, {}: {bad}", e.id);
        }
    }
}
