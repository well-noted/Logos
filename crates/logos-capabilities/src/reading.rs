//! What a session that may not run the model may still ask of it: the reporters that can have
//! no side effect.
//!
//! Everything here is a list of what is allowed. A reporter may use numbers, strings, lists,
//! the model's variables and breeds, and the built-in reporters in [`READERS`]; any other name
//! is refused, so a primitive nobody has looked at is refused too. The model's own procedures
//! may write files or change the world, extensions may do anything, and `runresult`,
//! `read-from-string` and the file, HubNet and `user-` primitives reach further than the
//! world.
//!
//! A variable may hold an anonymous reporter the model made, and `map`, `filter`, `reduce`,
//! `sort-by` and `n-values` would run it. So the reporter they are given must be written out
//! where they are used.

use std::collections::HashSet;

use logos_protocol::ProgramResult;
use logos_syntax::{Structure, SyntaxKind, lex};

use crate::CallError;
use crate::engine::Observed;

/// The built-in reporters and constants that only read the world or work out a value. The
/// random ones draw from the copy of the generator every observation has.
const READERS: &[&str] = &[
    // Arithmetic, comparison and logic.
    "+",
    "-",
    "*",
    "/",
    "^",
    "<",
    ">",
    "<=",
    ">=",
    "=",
    "!=",
    "abs",
    "acos",
    "and",
    "asin",
    "atan",
    "ceiling",
    "cos",
    "exp",
    "floor",
    "ifelse-value",
    "int",
    "ln",
    "log",
    "max",
    "mean",
    "median",
    "min",
    "mod",
    "modes",
    "not",
    "or",
    "precision",
    "remainder",
    "round",
    "sin",
    "sqrt",
    "standard-deviation",
    "subtract-headings",
    "sum",
    "tan",
    "variance",
    "xor",
    // Lists and strings.
    "but-first",
    "butfirst",
    "bf",
    "but-last",
    "butlast",
    "bl",
    "empty?",
    "filter",
    "first",
    "fput",
    "insert-item",
    "item",
    "last",
    "length",
    "list",
    "lput",
    "map",
    "member?",
    "n-values",
    "position",
    "range",
    "reduce",
    "remove",
    "remove-duplicates",
    "remove-item",
    "replace-item",
    "reverse",
    "sentence",
    "se",
    "shuffle",
    "sort",
    "sort-by",
    "sort-on",
    "sublist",
    "substring",
    "word",
    // What a value is.
    "is-agent?",
    "is-agentset?",
    "is-anonymous-command?",
    "is-anonymous-reporter?",
    "is-boolean?",
    "is-directed-link?",
    "is-link?",
    "is-link-set?",
    "is-list?",
    "is-number?",
    "is-patch?",
    "is-patch-set?",
    "is-string?",
    "is-turtle?",
    "is-turtle-set?",
    "is-undirected-link?",
    // Agents and agentsets.
    "all?",
    "any?",
    "at-points",
    "both-ends",
    "can-move?",
    "count",
    "distance",
    "distancexy",
    "dx",
    "dy",
    "in-cone",
    "in-link-from",
    "in-link-neighbor?",
    "in-link-neighbors",
    "in-radius",
    "link",
    "link-heading",
    "link-length",
    "link-neighbor?",
    "link-neighbors",
    "link-set",
    "link-with",
    "links",
    "max-n-of",
    "max-one-of",
    "min-n-of",
    "min-one-of",
    "my-in-links",
    "my-links",
    "my-out-links",
    "myself",
    "n-of",
    "neighbors",
    "neighbors4",
    "no-links",
    "no-patches",
    "no-turtles",
    "of",
    "one-of",
    "other",
    "other-end",
    "out-link-neighbor?",
    "out-link-neighbors",
    "out-link-to",
    "patch",
    "patch-ahead",
    "patch-at",
    "patch-at-heading-and-distance",
    "patch-here",
    "patch-left-and-ahead",
    "patch-right-and-ahead",
    "patch-set",
    "patches",
    "self",
    "subject",
    "towards",
    "towardsxy",
    "turtle",
    "turtle-set",
    "turtles",
    "turtles-at",
    "turtles-here",
    "turtles-on",
    "up-to-n-of",
    "who-are-not",
    "with",
    "with-max",
    "with-min",
    // Random numbers.
    "random",
    "random-exponential",
    "random-float",
    "random-gamma",
    "random-normal",
    "random-poisson",
    "random-pxcor",
    "random-pycor",
    "random-xcor",
    "random-ycor",
    // The world, the clock, plots and colors.
    "approximate-hsb",
    "approximate-rgb",
    "autoplot?",
    "autoplotx?",
    "autoploty?",
    "base-colors",
    "behaviorspace-experiment-name",
    "behaviorspace-run-number",
    "date-and-time",
    "extract-hsb",
    "extract-rgb",
    "hsb",
    "link-shapes",
    "max-pxcor",
    "max-pycor",
    "min-pxcor",
    "min-pycor",
    "netlogo-version",
    "netlogo-web?",
    "patch-size",
    "plot-name",
    "plot-pen-exists?",
    "plot-x-max",
    "plot-x-min",
    "plot-y-max",
    "plot-y-min",
    "rgb",
    "scale-color",
    "shade-of?",
    "shapes",
    "ticks",
    "timer",
    "world-height",
    "world-width",
    "wrap-color",
    // Constants.
    "black",
    "blue",
    "brown",
    "cyan",
    "e",
    "false",
    "gray",
    "green",
    "grey",
    "lime",
    "magenta",
    "nobody",
    "orange",
    "pi",
    "pink",
    "red",
    "sky",
    "true",
    "turquoise",
    "violet",
    "white",
    "yellow",
];

/// The variables every turtle, patch or link has.
const AGENT_VARIABLES: &[&str] = &[
    "breed",
    "color",
    "end1",
    "end2",
    "heading",
    "hidden?",
    "label",
    "label-color",
    "pcolor",
    "pen-mode",
    "pen-size",
    "plabel",
    "plabel-color",
    "pxcor",
    "pycor",
    "shape",
    "size",
    "thickness",
    "tie-mode",
    "who",
    "xcor",
    "ycor",
];

/// What NetLogo derives from a turtle breed, all of it reading (`P` the plural, `S` the
/// singular).
const TURTLE_BREED_READERS: &[&str] = &["P", "S", "P-at", "P-here", "P-on", "is-S?"];

/// What NetLogo derives from a link breed, all of it reading.
const LINK_BREED_READERS: &[&str] = &[
    "P",
    "S",
    "S-neighbor?",
    "S-neighbors",
    "S-with",
    "in-S-from",
    "in-S-neighbor?",
    "in-S-neighbors",
    "is-S?",
    "my-P",
    "my-in-P",
    "my-out-P",
    "out-S-neighbor?",
    "out-S-neighbors",
    "out-S-to",
];

/// The reporters that run a reporter they are given, first.
const RUN_THEIR_FIRST: &[&str] = &["filter", "map", "reduce", "sort-by"];

/// The primitives that can stand for a reporter as they are (`reduce + list`): between two
/// inputs, so nothing after them can be taken as the reporter.
const OPERATORS: &[&str] = &["+", "-", "*", "/", "^", "<", ">", "<=", ">=", "=", "!="];

/// The names a running model defines, lower case.
#[derive(Debug, Clone, Default)]
pub struct ModelNames {
    /// Its variables, and the reporters its breeds give.
    readable: HashSet<String>,
    procedures: HashSet<String>,
}

impl ModelNames {
    /// `breeds`: the plural, the singular, and whether it is a link breed.
    pub fn new<'a>(
        variables: impl IntoIterator<Item = &'a String>,
        breeds: impl IntoIterator<Item = (&'a str, &'a str, bool)>,
        procedures: impl IntoIterator<Item = &'a str>,
    ) -> ModelNames {
        let mut readable: HashSet<String> = variables
            .into_iter()
            .map(|v| v.to_ascii_lowercase())
            .collect();
        for (plural, singular, is_link) in breeds {
            let patterns = if is_link {
                LINK_BREED_READERS
            } else {
                TURTLE_BREED_READERS
            };
            let (plural, singular) = (plural.to_ascii_lowercase(), singular.to_ascii_lowercase());
            readable.extend(patterns.iter().map(|p| of_breed(p, &plural, &singular)));
        }
        ModelNames {
            readable,
            procedures: procedures
                .into_iter()
                .map(str::to_ascii_lowercase)
                .collect(),
        }
    }

    /// The names of the program a workspace runs.
    pub fn of_program(p: &ProgramResult) -> ModelNames {
        ModelNames::new(
            [
                &p.globals,
                &p.interface_globals,
                &p.turtles_own,
                &p.patches_own,
                &p.links_own,
            ]
            .into_iter()
            .chain(p.breeds.iter().map(|b| &b.owns))
            .flatten(),
            p.breeds
                .iter()
                .map(|b| (b.name.as_str(), b.singular.as_str(), b.is_link_breed)),
            p.procedures.iter().map(|p| p.name.as_str()),
        )
    }

    /// The names of the code a workspace runs, for when it can't be asked. A name from an
    /// included file isn't among them, so it is refused.
    pub fn of_code(code: &Structure, interface_globals: &[String]) -> ModelNames {
        ModelNames::new(
            [
                &code.globals,
                &code.turtles_own,
                &code.patches_own,
                &code.links_own,
            ]
            .into_iter()
            .chain(code.breeds.iter().map(|b| &b.owns))
            .flatten()
            .chain(interface_globals),
            code.breeds
                .iter()
                // Without a singular, the names made from it don't exist; asking for one is the
                // engine's error.
                .map(|b| {
                    let singular = b.singular.as_deref().unwrap_or(&b.name);
                    (b.name.as_str(), singular, b.is_link)
                }),
            code.procedures.iter().map(|(name, _, _)| name.as_str()),
        )
    }
}

/// `pattern` with `P` and `S` as the breed's names. The rest of a pattern is lower case.
fn of_breed(pattern: &str, plural: &str, singular: &str) -> String {
    pattern.replace('P', plural).replace('S', singular)
}

/// Why the session may not ask this, as the client sees it.
fn refusal(why: &str) -> String {
    format!("{why}, and this session may only read the model, not run its code")
}

/// Observes the reporters that only read with `observe`, and answers each other one with why
/// it was not asked.
pub fn observe(
    reporters: &[String],
    names: &ModelNames,
    observe: impl FnOnce(&[String]) -> Result<Vec<Observed>, CallError>,
) -> Result<Vec<Observed>, CallError> {
    let checked: Vec<Result<(), String>> = reporters.iter().map(|r| check(r, names)).collect();
    let allowed: Vec<String> = reporters
        .iter()
        .zip(&checked)
        .filter(|(_, c)| c.is_ok())
        .map(|(r, _)| r.clone())
        .collect();
    let mut seen = observe(&allowed)?.into_iter();
    Ok(reporters
        .iter()
        .zip(checked)
        .filter_map(|(reporter, c)| match c {
            Ok(()) => seen.next(),
            Err(why) => Some(Observed {
                reporter: reporter.clone(),
                value: None,
                error: Some(refusal(&why)),
            }),
        })
        .collect())
}

struct Word<'a> {
    kind: SyntaxKind,
    text: &'a str,
}

/// A bracket that is open: where, and the inputs its anonymous reporter names.
struct Open<'a> {
    at: usize,
    inputs: Vec<&'a str>,
}

/// Whether `reporter` can only read, in a model with these names; if not, why.
pub fn check(reporter: &str, names: &ModelNames) -> Result<(), String> {
    use SyntaxKind::*;
    let words = words(reporter)?;
    let closed_at = matching(&words)?;
    let mut open: Vec<Open> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let w = &words[i];
        match w.kind {
            NUMBER | STRING => {}
            L_BRACKET => {
                let (inputs, body) = inputs(&words, &closed_at, i, names)?;
                open.push(Open { at: i, inputs });
                i = body;
                continue;
            }
            L_PAREN => open.push(Open {
                at: i,
                inputs: Vec::new(),
            }),
            R_BRACKET | R_PAREN => {
                let o = open.pop();
                debug_assert!(o.is_some_and(|o| closed_at[o.at] == i));
            }
            IDENT => {
                let name = w.text.to_ascii_lowercase();
                let is_input = open
                    .iter()
                    .any(|o| o.inputs.iter().any(|n| n.eq_ignore_ascii_case(&name)));
                if !is_input {
                    known(w.text, &name, names)?;
                    let after = if RUN_THEIR_FIRST.contains(&name.as_str()) {
                        Some(i + 1)
                    } else if name == "n-values" {
                        Some(after_number(&words, &closed_at, i + 1))
                    } else {
                        None
                    };
                    if let Some(at) = after
                        && !written_out(&words, &closed_at, at)
                    {
                        return Err(if name == "n-values" {
                            "`n-values` needs its number in parentheses and its reporter written \
                             out in brackets"
                                .into()
                        } else {
                            format!("`{name}` needs its reporter written out in brackets")
                        });
                    }
                }
            }
            _ => return Err(unknown(w.text)),
        }
        i += 1;
    }
    Ok(())
}

fn unknown(text: &str) -> String {
    format!("`{text}` isn't a variable or a primitive known to only read")
}

/// The tokens that mean something. A comment would hide what the engine puts after the
/// reporter, and characters NetLogo might read differently are refused.
fn words(reporter: &str) -> Result<Vec<Word<'_>>, String> {
    let (tokens, errors) = lex(reporter);
    if let Some(e) = errors.first() {
        return Err(format!("its text can't be read ({})", e.message));
    }
    let mut words = Vec::new();
    for t in tokens {
        let text = &reporter[t.span.clone()];
        match t.kind {
            SyntaxKind::WHITESPACE => {
                if !text.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r')) {
                    return Err("it has a space NetLogo code doesn't use".into());
                }
            }
            SyntaxKind::COMMENT => return Err("it has a comment".into()),
            SyntaxKind::STRING if !plain_string(text) => {
                return Err("it has a string with characters that can't be checked".into());
            }
            kind => words.push(Word { kind, text }),
        }
    }
    Ok(words)
}

/// Whether every escape in a string literal is one NetLogo has, and nothing in it could end a
/// line.
fn plain_string(literal: &str) -> bool {
    let mut chars = literal.chars();
    while let Some(c) = chars.next() {
        let good = match c {
            '\\' => matches!(chars.next(), Some('n' | 't' | 'r' | '\\' | '"')),
            '\u{2028}' | '\u{2029}' => false,
            c => !c.is_control() || c == '\t',
        };
        if !good {
            return false;
        }
    }
    true
}

/// Where each opening bracket or parenthesis is closed. Every one is, and nothing closes what
/// isn't open, so the reporter can't end the procedure the engine puts it in.
fn matching(words: &[Word]) -> Result<Vec<usize>, String> {
    use SyntaxKind::*;
    let mut closed_at = vec![0; words.len()];
    let mut open: Vec<usize> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let opening = match w.kind {
            L_BRACKET | L_PAREN => {
                open.push(i);
                continue;
            }
            R_BRACKET => L_BRACKET,
            R_PAREN => L_PAREN,
            _ => continue,
        };
        match open.pop() {
            Some(o) if words[o].kind == opening => closed_at[o] = i,
            _ => return Err("its brackets don't match".into()),
        }
    }
    if open.is_empty() {
        Ok(closed_at)
    } else {
        Err("its brackets don't match".into())
    }
}

/// The inputs an anonymous reporter starting at the bracket `at` names (`[ x -> ... ]`,
/// `[ [x y] -> ... ]`), and where its body starts. A name that means something else in a
/// model is refused, so that it can't stand for a primitive or a procedure.
fn inputs<'a>(
    words: &[Word<'a>],
    closed_at: &[usize],
    at: usize,
    names: &ModelNames,
) -> Result<(Vec<&'a str>, usize), String> {
    let is_arrow = |i: usize| {
        words
            .get(i)
            .is_some_and(|w| w.kind == SyntaxKind::IDENT && w.text == "->")
    };
    let first = at + 1;
    let (named, body) = if is_arrow(first) {
        (first..first, first + 1)
    } else if is_arrow(first + 1) {
        (first..first + 1, first + 2)
    } else if words[first].kind == SyntaxKind::L_BRACKET && is_arrow(closed_at[first] + 1) {
        (first + 1..closed_at[first], closed_at[first] + 2)
    } else {
        return Ok((Vec::new(), first));
    };
    let builtin = logos_syntax::builtin::language();
    let mut inputs = Vec::new();
    for w in &words[named] {
        let name = w.text.to_ascii_lowercase();
        let taken = w.kind != SyntaxKind::IDENT
            || name.contains(':')
            || name.starts_with("__")
            || names.procedures.contains(&name)
            || names.readable.contains(&name)
            || builtin.commands.contains_key(&name)
            || builtin.reporters.contains_key(&name)
            || builtin.constants.contains(&name)
            || builtin.is_keyword(&name)
            || AGENT_VARIABLES.contains(&name.as_str());
        if taken {
            return Err(format!("`{}` can't be the name of an input", w.text));
        }
        inputs.push(w.text);
    }
    Ok((inputs, body))
}

/// Whether a name (`name` is `text` in lower case) only reads.
fn known(text: &str, name: &str, names: &ModelNames) -> Result<(), String> {
    if names.procedures.contains(name) {
        Err(format!("`{text}` is one of the model's procedures"))
    } else if name.contains(':') {
        Err(format!("`{text}` belongs to an extension"))
    } else if READERS.contains(&name)
        || AGENT_VARIABLES.contains(&name)
        || names.readable.contains(name)
    {
        Ok(())
    } else {
        Err(unknown(text))
    }
}

/// Whether the reporter at `at` is written out there: in brackets, or an operator's name. What
/// is in brackets before `of` is worked out for an agent and could be a variable's reporter.
fn written_out(words: &[Word], closed_at: &[usize], at: usize) -> bool {
    match words.get(at) {
        Some(w) if w.kind == SyntaxKind::L_BRACKET => !words
            .get(closed_at[at] + 1)
            .is_some_and(|w| w.text.eq_ignore_ascii_case("of")),
        Some(w) => w.kind == SyntaxKind::IDENT && OPERATORS.contains(&w.text),
        None => false,
    }
}

/// The word after `n-values`' number, which is a number, a variable or what is in parentheses.
/// After anything else (a primitive may have inputs of its own) it isn't known where the
/// reporter starts, so there is no such word.
fn after_number(words: &[Word], closed_at: &[usize], at: usize) -> usize {
    match words.get(at) {
        Some(w) if w.kind == SyntaxKind::L_PAREN => closed_at[at] + 1,
        Some(w)
            if w.kind == SyntaxKind::NUMBER
                || (w.kind == SyntaxKind::IDENT
                    && !READERS.contains(&w.text.to_ascii_lowercase().as_str())) =>
        {
            at + 1
        }
        _ => words.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> ModelNames {
        let code = logos_syntax::structure_of(["globals [ total rule ]
breed [ wolves wolf ]
undirected-link-breed [ friends friend ]
turtles-own [ energy ]
wolves-own [ hunger ]
to-report cost [ n ] report n end
to go tick end"]);
        ModelNames::of_code(&code, &["SPEED".to_owned()])
    }

    #[test]
    fn what_only_reads_is_allowed() {
        for r in [
            "42",
            "ticks",
            "TICKS",
            "total",
            "speed * 2",
            "count turtles",
            "count wolves with [ hunger > 3 and energy < speed ]",
            "mean [ energy ] of turtles",
            "[ (list who xcor ycor) ] of wolf 3",
            "sort [ who ] of wolves",
            "[ count friend-neighbors ] of turtle 0",
            "count wolves-on patch 0 0",
            "is-wolf? one-of turtles",
            "map [ x -> x * 2 ] [ 1 2 3 ]",
            "(map [ [a b] -> a + b ] [ 1 2 ] [ 3 4 ])",
            "map [ x -> map [ y -> x + y ] [ 1 2 ] ] [ 3 4 ]",
            "reduce + [ energy ] of turtles",
            "sort-by > [ energy ] of turtles",
            "filter [ x -> x > total ] [ 1 2 ]",
            "n-values 5 [ i -> i ]",
            "n-values total [ i -> i ]",
            "n-values (count turtles) [ i -> i ]",
            "n-values 3 [ 0 ]",
            "max-one-of turtles [ energy ]",
            "ifelse-value any? turtles [ \"some\\n\" ] [ \"none\" ]",
            "word \"to go tick end run \" total",
            "random 10",
            "[ rule ] of one-of turtles",
        ] {
            assert_eq!(check(r, &names()), Ok(()), "{r}");
        }
    }

    #[test]
    fn what_could_do_more_is_refused() {
        for (r, why) in [
            ("cost 3", "`cost` is one of the model's procedures"),
            ("COST 3", "`COST` is one of the model's procedures"),
            ("count turtles with [ cost 1 > 0 ]", "procedures"),
            ("map cost [ 1 2 ]", "written out"),
            ("map [ x -> cost x ] [ 1 2 ]", "procedures"),
            ("py:runresult \"1\"", "belongs to an extension"),
            ("table:make", "belongs to an extension"),
            // Code in a string, files, the user, the network.
            ("runresult \"cost 3\"", "`runresult`"),
            ("run-result \"cost 3\"", "`run-result`"),
            ("read-from-string \"3\"", "`read-from-string`"),
            ("__check-syntax \"x\"", "`__check-syntax`"),
            ("file-read-line", "`file-read-line`"),
            ("file-exists? \"x\"", "`file-exists?`"),
            ("user-input \"name\"", "`user-input`"),
            ("hubnet-message", "`hubnet-message`"),
            ("no-such-name", "`no-such-name`"),
            // Commands.
            ("[ -> die ]", "`die`"),
            ("[ -> set total 3 ]", "`set`"),
            // A reporter the model made, kept in a variable.
            ("map rule [ 1 2 ]", "written out"),
            ("map (rule) [ 1 2 ]", "written out"),
            ("(map rule [ 1 2 ] [ 3 4 ])", "written out"),
            ("filter rule [ 1 2 ]", "written out"),
            ("reduce rule [ 1 2 ]", "written out"),
            ("sort-by rule [ 1 2 ]", "written out"),
            ("map [ rule ] of turtle 0 [ 1 2 ]", "written out"),
            ("map first (list rule) [ 1 2 ]", "written out"),
            ("n-values 3 rule", "written out"),
            ("n-values (3) rule", "written out"),
            ("n-values 3 [ rule ] of turtle 0", "written out"),
            ("n-values count [ 1 2 ] rule", "written out"),
            ("map [ f -> map f [ 1 ] ] (list rule)", "written out"),
            // Leaving the procedure the engine puts the reporter in.
            ("1 ) end to x ( ", "brackets don't match"),
            ("1 ] [ 2", "brackets don't match"),
            ("( 1 ]", "brackets don't match"),
            ("[ 1 2", "brackets don't match"),
            ("1 end to-report x report 2", "`end`"),
            ("1 ; hidden", "comment"),
            ("{turtle 0}", "`{`"),
            ("{{array: 0}}", "`{{array: 0}}`"),
            ("\"a\\q\"", "string"),
            ("\"a", "can't be read"),
            // An input that would make another name look harmless.
            (
                "map [ runresult -> runresult \"1\" ] [ 1 ]",
                "name of an input",
            ),
            ("map [ [a cost] -> cost 1 ] [ 1 ]", "name of an input"),
            ("map [ py:run -> 1 ] [ 1 ]", "name of an input"),
            ("list map [ q -> q ] [ 1 ] q", "`q`"),
            ("x -> 1", "`x`"),
        ] {
            let got = check(r, &names());
            assert!(got.as_ref().is_err_and(|e| e.contains(why)), "{r}: {got:?}");
        }
    }

    /// Reporters outside [`READERS`], on purpose. A new built-in reporter has to be put in one
    /// of the two lists.
    #[test]
    fn every_builtin_reporter_was_decided() {
        const REFUSED: &[&str] = &[
            "__check-syntax",
            "error-message",
            "file-at-end?",
            "file-exists?",
            "file-read",
            "file-read-characters",
            "file-read-line",
            "home-directory",
            "hubnet-clients-list",
            "hubnet-enter-message?",
            "hubnet-exit-message?",
            "hubnet-message",
            "hubnet-message-source",
            "hubnet-message-tag",
            "hubnet-message-waiting?",
            "mouse-down?",
            "mouse-inside?",
            "mouse-xcor",
            "mouse-ycor",
            "new-seed",
            "read-from-string",
            "runresult",
            "run-result",
            "user-directory",
            "user-file",
            "user-input",
            "user-new-file",
            "user-one-of",
            "user-yes-or-no?",
        ];
        let lang = logos_syntax::builtin::language();
        let mut undecided: Vec<&String> = lang
            .reporters
            .keys()
            .chain(&lang.constants)
            .filter(|r| READERS.contains(&r.as_str()) == REFUSED.contains(&r.as_str()))
            .collect();
        undecided.sort();
        assert!(undecided.is_empty(), "{undecided:?}");
        // Nothing on the list is a command or a name NetLogo doesn't have.
        for r in READERS {
            assert!(!lang.commands.contains_key(*r), "{r}");
            assert!(
                lang.reporters.contains_key(*r) || lang.constants.contains(*r),
                "{r}"
            );
        }
        // Each one that is given a reporter to run is checked for it.
        for r in READERS {
            let given = lang
                .agent_info
                .get(*r)
                .is_some_and(|i| i.inputs.iter().any(|t| t.contains("anonymous reporter")));
            assert_eq!(
                given,
                RUN_THEIR_FIRST.contains(r) || *r == "n-values",
                "{r}: {:?}",
                lang.agent_info.get(*r)
            );
        }
        let mut derived: Vec<String> = lang
            .breed_primitives
            .iter()
            .filter(|b| !b.command)
            .map(|b| b.pattern.replace("<breeds>", "P").replace("<breed>", "S"))
            .collect();
        derived.sort();
        derived.dedup();
        let mut listed: Vec<String> = TURTLE_BREED_READERS
            .iter()
            .chain(LINK_BREED_READERS)
            .map(|p| (*p).to_owned())
            .collect();
        listed.sort();
        listed.dedup();
        assert_eq!(derived, listed);
        let mut variables: Vec<&str> = lang
            .turtle_variables
            .iter()
            .chain(&lang.patch_variables)
            .chain(&lang.link_variables)
            .map(String::as_str)
            .collect();
        variables.sort_unstable();
        variables.dedup();
        assert_eq!(variables, AGENT_VARIABLES);
    }

    #[test]
    fn refused_reporters_keep_their_place() {
        let asked: Vec<String> = ["ticks", "cost 1", "total"].map(String::from).to_vec();
        let seen = observe(&asked, &names(), |r| {
            assert_eq!(r, ["ticks", "total"]);
            Ok(r.iter()
                .map(|r| Observed {
                    reporter: r.clone(),
                    value: Some(format!("value of {r}")),
                    error: None,
                })
                .collect())
        })
        .unwrap();
        let shown: Vec<&str> = seen
            .iter()
            .map(|o| o.value.as_deref().or(o.error.as_deref()).unwrap())
            .collect();
        assert_eq!(
            shown,
            [
                "value of ticks",
                "`cost` is one of the model's procedures, and this session may only read the \
                 model, not run its code",
                "value of total",
            ]
        );
    }
}
