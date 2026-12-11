//! Detecting unbound parameters, commands, and reporters in NetLogo code and inferring
//! appropriate interface widget types and bounds.

use std::collections::{BTreeSet, HashSet};

use logos_nlogox::{Nlogox, Widget};
use logos_syntax::{
    Language, Procedure, SourceFile, Structure, SyntaxKind, Token, lex, structure_of,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// An unbound identifier or procedure in the model's code that can be promoted to an
/// Interface widget or declared in `globals [...]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnboundItem {
    /// The identifier or procedure name as written in the first occurrence.
    pub name: String,
    /// `"parameter"`, `"command"`, or `"reporter"`.
    pub role: String,
    /// Inferred widget kind: `"slider"`, `"switch"`, `"chooser"`, `"input"`, `"button"`, or `"monitor"`.
    pub widget_kind: String,
    /// Why this widget kind and range were inferred.
    pub reason: String,
    /// 1-based line number of the first occurrence in the code.
    pub line: usize,
    /// 1-based character column of the first occurrence in the code.
    pub column: usize,
    /// Byte start offset in the code section.
    pub start: usize,
    /// Byte end offset in the code section.
    pub end: usize,
    /// For a slider: minimum bound (e.g. `"0.0"` or `"1"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<String>,
    /// For a slider: maximum bound (e.g. `"1.0"` or `"100"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<String>,
    /// For a slider: increment step (e.g. `"0.01"` or `"1"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    /// For a slider: default numeric value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_value: Option<f64>,
    /// For a switch: default boolean state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
    /// For a chooser: inferred string choices in source order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// For a button: whether the command calls `tick` and should default to `forever = true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forever: Option<bool>,
    /// For a monitor or plot a concept chart suggests: the widget's label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    /// For a monitor or plot a concept chart suggests: the monitor's reporter, or the command
    /// the plot's pen runs each tick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// For a plot a concept chart suggests: the axis labels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_axis: Option<String>,
}

/// Result of `widget.infer_unbound` for a model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnboundReport {
    pub parameters: Vec<UnboundItem>,
    pub commands: Vec<UnboundItem>,
    pub reporters: Vec<UnboundItem>,
    /// Monitors and plots that the model's concept chart suggests and the model doesn't have
    /// yet; role `"output"`.
    #[serde(default)]
    pub chart: Vec<UnboundItem>,
}

/// Built-in NetLogo keywords, constants, commands, reporters, and agent variables used when
/// no live NetLogo primitive table is loaded.
const FALLBACK_BUILTINS: &[&str] = &[
    "__includes",
    "extensions",
    "globals",
    "turtles-own",
    "patches-own",
    "links-own",
    "breed",
    "directed-link-breed",
    "undirected-link-breed",
    "to",
    "to-report",
    "end",
    "true",
    "false",
    "nobody",
    "pi",
    "e",
    "black",
    "gray",
    "grey",
    "white",
    "red",
    "orange",
    "brown",
    "yellow",
    "green",
    "lime",
    "turquoise",
    "cyan",
    "sky",
    "blue",
    "violet",
    "magenta",
    "pink",
    " ticks",
    "ticks",
    "who",
    "color",
    "heading",
    "xcor",
    "ycor",
    "shape",
    "label",
    "label-color",
    "breed",
    "hidden?",
    "size",
    "pen-size",
    "pen-mode",
    "pxcor",
    "pycor",
    "pcolor",
    "plabel",
    "plabel-color",
    "end1",
    "end2",
    "Llabel",
    "label",
    "thickness",
    "tie-mode",
    "let",
    "set",
    "if",
    "ifelse",
    "ifelse-value",
    "report",
    "stop",
    "tick",
    "reset-ticks",
    "clear-all",
    "ca",
    "clear-turtles",
    "ct",
    "clear-patches",
    "cp",
    "clear-drawing",
    "cd",
    "clear-output",
    "clear-all-plots",
    "ask",
    "of",
    "with",
    "with-min",
    "with-max",
    "one-of",
    "n-of",
    "min-one-of",
    "max-one-of",
    "up-to-n-of",
    "turtles",
    "patches",
    "links",
    "other",
    "self",
    "myself",
    "turtles-here",
    "turtles-on",
    "turtles-at",
    "patch-here",
    "patch-at",
    "patch-ahead",
    "neighbors",
    "neighbors4",
    "in-radius",
    "in-cone",
    "create-turtles",
    "crt",
    "create-ordered-turtles",
    "cro",
    "sprout",
    "hatch",
    "die",
    "forward",
    "fd",
    "back",
    "bk",
    "left",
    "lt",
    "right",
    "rt",
    "jump",
    "move-to",
    "face",
    "setxy",
    "home",
    "can-move?",
    "distance",
    "distancexy",
    "towards",
    "towardsxy",
    "random",
    "random-float",
    "random-normal",
    "random-poisson",
    "random-exponential",
    "random-gamma",
    "random-xcor",
    "random-ycor",
    "random-pxcor",
    "random-pycor",
    "random-seed",
    "count",
    "any?",
    "all?",
    "sum",
    "mean",
    "median",
    "min",
    "max",
    "standard-deviation",
    "variance",
    "sin",
    "cos",
    "tan",
    "asin",
    "acos",
    "atan",
    "sqrt",
    "abs",
    "exp",
    "ln",
    "log",
    "pow",
    "floor",
    "ceiling",
    "round",
    "precision",
    "mod",
    "remainder",
    "and",
    "or",
    "not",
    "xor",
    "+",
    "-",
    "*",
    "/",
    "^",
    "=",
    "!=",
    "<",
    ">",
    "<=",
    ">=",
    "list",
    "sentence",
    "se",
    "fput",
    "lput",
    "item",
    "first",
    "last",
    "but-first",
    "bf",
    "but-last",
    "bl",
    "length",
    "empty?",
    "member?",
    "position",
    "remove",
    "remove-duplicates",
    "remove-item",
    "replace-item",
    "reverse",
    "shuffle",
    "sort",
    "sort-by",
    "sort-on",
    "sublist",
    "n-values",
    "range",
    "map",
    "filter",
    "reduce",
    "foreach",
    "word",
    "substring",
    "is-number?",
    "is-string?",
    "is-boolean?",
    "is-list?",
    "is-agent?",
    "is-agentset?",
    "is-turtle?",
    "is-patch?",
    "is-link?",
    "print",
    "show",
    "type",
    "write",
    "output-print",
    "output-show",
    "output-type",
    "output-write",
    "file-open",
    "file-close",
    "file-close-all",
    "file-read",
    "file-read-line",
    "file-read-characters",
    "file-at-end?",
    "file-exists?",
    "file-print",
    "file-show",
    "file-type",
    "file-write",
    "carefully",
    "error",
    "error-message",
    "run",
    "runresult",
    "wait",
    "timer",
    "reset-timer",
    "display",
    "no-display",
    "export-view",
    "user-message",
    "user-yes-or-no?",
    "user-input",
    "set-current-plot",
    "set-current-plot-pen",
    "plot",
    "plotxy",
    "plot-pen-up",
    "plot-pen-down",
    "plot-pen-reset",
    "clear-plot",
    "auto-plot-off",
    "auto-plot-on",
    "set-plot-x-range",
    "set-plot-y-range",
    " set-histogram-num-bars",
    "histogram",
    "create-link-with",
    "create-links-with",
    "create-link-to",
    "create-links-to",
    "create-link-from",
    "create-links-from",
    "link-neighbors",
    "in-link-neighbors",
    "out-link-neighbors",
    "my-links",
    "my-in-links",
    "my-out-links",
    "both-ends",
    "other-end",
];

/// Whether a name is one of NetLogo's own (a keyword, constant, primitive or built-in agent
/// variable), from the names Logos knows without a live primitive table.
pub fn is_builtin(name: &str) -> bool {
    FALLBACK_BUILTINS
        .iter()
        .any(|b| b.trim().eq_ignore_ascii_case(name))
}

const BUILTIN_BREED_PATTERNS: &[&str] = &[
    "create-<breeds>",
    "create-ordered-<breeds>",
    "hatch-<breeds>",
    "sprout-<breeds>",
    "<breeds>-here",
    "<breeds>-at",
    "<breeds>-on",
    "<breed>",
    "is-<breed>?",
    "create-<breed>-with",
    "create-<breeds>-with",
    "create-<breed>-to",
    "create-<breeds>-to",
    "create-<breed>-from",
    "create-<breeds>-from",
    "<breed>-neighbors",
    "in-<breed>-neighbors",
    "out-<breed>-neighbors",
    "<breed>-with",
    "in-<breed>-from",
    "out-<breed>-to",
    "my-<breeds>",
    "my-in-<breeds>",
    "my-out-<breeds>",
];

fn line_col(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count() + 1;
    let col = before[before.rfind('\n').map_or(0, |i| i + 1)..]
        .chars()
        .count()
        + 1;
    (line, col)
}

/// Infers unbound parameters, commands, and reporters for a parsed `.nlogox` model and its
/// optional `__includes` sources.
pub fn infer_unbound(
    model: &Nlogox,
    extra_sources: &[String],
    language: Option<&Language>,
) -> UnboundReport {
    let code = model.code().unwrap_or_default();
    let mut all_sources = vec![code.as_str()];
    for s in extra_sources {
        all_sources.push(s.as_str());
    }
    let structure = structure_of(all_sources.iter().copied());
    let widgets = model.typed_widgets();

    // 1. Collect all defined names (upper case).
    let defined = defined_names(&structure, &widgets, language);

    // 2. Scan procedure bodies in `code` for unbound identifiers and usage contexts.
    let parsed = logos_syntax::parse(&code);
    let file = parsed.source_file();
    let (all_tokens, _) = lex(&code);
    let sig: Vec<&Token> = all_tokens.iter().filter(|t| !t.kind.is_trivia()).collect();
    let mut unbound_names_order = unbound_identifiers(&file, &code, &sig, &defined);

    // 3. For each unbound identifier, analyze all occurrences across `sig` to infer widget kind & bounds.
    // Without NetLogo's primitive table every primitive missing from the short built-in list
    // would look undefined, so no parameters are offered then.
    let mut parameters = Vec::new();
    if language.is_none() {
        unbound_names_order.clear();
    }
    for (name, start, end) in unbound_names_order {
        let upper = name.to_ascii_uppercase();
        let (line, column) = line_col(&code, start);
        let item = infer_parameter_spec(&name, &upper, line, column, start, end, &code, &sig);
        parameters.push(item);
    }

    // 4. Entry points without a widget: procedures without inputs that nothing calls, not the
    // code, the included files, a widget (button, monitor, plot pen) or an experiment. A helper
    // that `go` calls needs no button of its own.
    let used = used_words(model, &file, &code, extra_sources);
    let (commands, reporters) = entry_points(&file, &code, &sig, &used);

    UnboundReport {
        parameters,
        commands,
        reporters,
        chart: Vec::new(),
    }
}

/// Every name the model defines, in upper case: the built-ins, the globals and agent
/// variables, each breed's names and primitives, the procedures, the widgets' variables, and,
/// with a language, its primitives, constants and agent variables.
fn defined_names(
    structure: &Structure,
    widgets: &[Widget],
    language: Option<&Language>,
) -> HashSet<String> {
    let mut defined: HashSet<String> = HashSet::new();
    for b in FALLBACK_BUILTINS {
        defined.insert(b.trim().to_ascii_uppercase());
    }
    for g in &structure.globals {
        defined.insert(g.to_ascii_uppercase());
    }
    for v in structure
        .turtles_own
        .iter()
        .chain(&structure.patches_own)
        .chain(&structure.links_own)
    {
        defined.insert(v.to_ascii_uppercase());
    }
    for b in &structure.breeds {
        let plural = b.name.to_ascii_lowercase();
        let singular = b.singular.as_deref().unwrap_or("").to_ascii_lowercase();
        defined.insert(b.name.to_ascii_uppercase());
        if let Some(s) = &b.singular {
            defined.insert(s.to_ascii_uppercase());
        }
        for own in &b.owns {
            defined.insert(own.to_ascii_uppercase());
        }
        for pat in BUILTIN_BREED_PATTERNS {
            let p = pat
                .replace("<breeds>", &plural)
                .replace("<breed>", &singular);
            defined.insert(p.to_ascii_uppercase());
        }
        if let Some(lang) = language {
            for bp in &lang.breed_primitives {
                let p = bp
                    .pattern
                    .replace("<breeds>", &plural)
                    .replace("<breed>", &singular);
                defined.insert(p.to_ascii_uppercase());
            }
        }
    }
    for (proc_name, _, _) in &structure.procedures {
        defined.insert(proc_name.to_ascii_uppercase());
    }
    for w in widgets {
        if let Some(var) = w.data.variable()
            && !var.trim().is_empty()
        {
            defined.insert(var.trim().to_ascii_uppercase());
        }
    }
    if let Some(lang) = language {
        for k in lang
            .commands
            .keys()
            .chain(lang.reporters.keys())
            .chain(lang.extension_commands.keys())
            .chain(lang.extension_reporters.keys())
            .chain(lang.constants.iter())
        {
            defined.insert(k.to_ascii_uppercase());
        }
        for v in lang
            .turtle_variables
            .iter()
            .chain(&lang.patch_variables)
            .chain(&lang.link_variables)
            .chain(&lang.observer_variables)
        {
            defined.insert(v.to_ascii_uppercase());
        }
    }
    defined
}

/// The identifiers in the procedure bodies that are neither defined nor local, each once, in
/// the order they first appear, with the span of that first use.
fn unbound_identifiers(
    file: &SourceFile,
    code: &str,
    sig: &[&Token],
    defined: &HashSet<String>,
) -> Vec<(String, usize, usize)> {
    let mut unbound_names_order: Vec<(String, usize, usize)> = Vec::new();
    let mut seen_unbound: HashSet<String> = HashSet::new();

    for proc in file.procedures() {
        let Some(body) = proc.body() else { continue };
        let body_start: usize = body.text_range().start().into();
        let body_end: usize = body.text_range().end().into();

        // Collect indices into `sig` that fall within this procedure's body.
        let body_indices: Vec<usize> = sig
            .iter()
            .enumerate()
            .filter(|(_, t)| t.span.start >= body_start && t.span.end <= body_end)
            .map(|(idx, _)| idx)
            .collect();
        let proc_locals = procedure_locals(&proc, &body_indices, sig, code);

        // Now check every IDENT token in the procedure body.
        for &ti in &body_indices {
            let tok = sig[ti];
            if tok.kind != SyntaxKind::IDENT {
                continue;
            }
            let raw = &code[tok.span.clone()];
            if raw == "->" || raw.contains(':') {
                continue;
            }
            let upper = raw.to_ascii_uppercase();
            if defined.contains(&upper) || proc_locals.contains(&upper) {
                continue;
            }
            if seen_unbound.insert(upper) {
                unbound_names_order.push((raw.to_owned(), tok.span.start, tok.span.end));
            }
        }
    }
    unbound_names_order
}

/// A procedure's local variables, in upper case, so that locals are never treated as unbound
/// globals: its parameters, its `let` definitions, and its `->` lambda parameters.
/// `body_indices` are the indices into `sig` of the tokens of its body.
fn procedure_locals(
    proc: &Procedure,
    body_indices: &[usize],
    sig: &[&Token],
    code: &str,
) -> HashSet<String> {
    let mut proc_locals: HashSet<String> = HashSet::new();
    for p in proc.params() {
        proc_locals.insert(p.text().to_ascii_uppercase());
    }

    // Scan for `let <name>` or `let [ a b ]` and `[ x ->` or `[[ x y ] ->` within the body.
    for (pos_in_body, &ti) in body_indices.iter().enumerate() {
        let tok = sig[ti];
        let text = &code[tok.span.clone()];
        if tok.kind == SyntaxKind::IDENT && text.eq_ignore_ascii_case("let") {
            if let Some(&next_ti) = body_indices.get(pos_in_body + 1) {
                let next_tok = sig[next_ti];
                if next_tok.kind == SyntaxKind::IDENT {
                    proc_locals.insert(code[next_tok.span.clone()].to_ascii_uppercase());
                } else if next_tok.kind == SyntaxKind::L_BRACKET {
                    let mut k = pos_in_body + 2;
                    let mut depth = 1usize;
                    while let Some(&inner_ti) = body_indices.get(k) {
                        let itok = sig[inner_ti];
                        match itok.kind {
                            SyntaxKind::L_BRACKET => depth += 1,
                            SyntaxKind::R_BRACKET => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            SyntaxKind::IDENT => {
                                proc_locals.insert(code[itok.span.clone()].to_ascii_uppercase());
                            }
                            _ => {}
                        }
                        k += 1;
                    }
                }
            }
        } else if tok.kind == SyntaxKind::IDENT && text == "->" {
            // Walk backwards to the opening `[` of the lambda parameter list.
            let mut k = pos_in_body;
            while k > 0 {
                k -= 1;
                let prev_tok = sig[body_indices[k]];
                if prev_tok.kind == SyntaxKind::L_BRACKET {
                    // If preceded by another `[` (`[[x y] ->`), include that too.
                    break;
                } else if prev_tok.kind == SyntaxKind::R_BRACKET {
                    continue;
                } else if prev_tok.kind == SyntaxKind::IDENT {
                    proc_locals.insert(code[prev_tok.span.clone()].to_ascii_uppercase());
                } else {
                    break;
                }
            }
        }
    }
    proc_locals
}

/// Every word, in upper case, that the code, the included files, the widgets or the
/// experiments use. A procedure's own name in `to name` is not a use.
fn used_words(
    model: &Nlogox,
    file: &SourceFile,
    code: &str,
    extra_sources: &[String],
) -> HashSet<String> {
    let mut used: HashSet<String> = HashSet::new();
    let mut words_of = |text: &str| {
        let (toks, _) = lex(text);
        for t in toks {
            if t.kind == SyntaxKind::IDENT {
                used.insert(text[t.span].to_ascii_uppercase());
            }
        }
    };
    for proc in file.procedures() {
        // The words of each procedure after its name: its own name in `to name` isn't a call.
        let span = proc.span();
        let name_end = proc.name_span().map_or(span.start, |n| n.end);
        words_of(&code[name_end..span.end]);
    }
    for extra in extra_sources {
        let parsed = logos_syntax::parse(extra);
        for proc in parsed.source_file().procedures() {
            let span = proc.span();
            let name_end = proc.name_span().map_or(span.start, |n| n.end);
            words_of(&extra[name_end..span.end]);
        }
    }
    for section in ["widgets", "experiments"] {
        if let Some(e) = model.section(section) {
            // Tags off, or `total-wealth</update>` would read as one name.
            let text: String = model.text()[e.span.clone()]
                .chars()
                .map(|c| if c == '<' || c == '>' { ' ' } else { c })
                .collect();
            words_of(&text);
        }
    }
    used
}

/// The procedures without inputs that nothing in `used` calls, as buttons (commands) and
/// monitors (reporters). Internal and generated procedures are left out.
fn entry_points(
    file: &SourceFile,
    code: &str,
    sig: &[&Token],
    used: &HashSet<String>,
) -> (Vec<UnboundItem>, Vec<UnboundItem>) {
    let mut commands = Vec::new();
    let mut reporters = Vec::new();

    for proc in file.procedures() {
        let Some(name_tok) = proc.name() else {
            continue;
        };
        let Some(name_span) = proc.name_span() else {
            continue;
        };
        let raw_name = name_tok.text();
        let lower_name = raw_name.to_ascii_lowercase();
        let upper_name = raw_name.to_ascii_uppercase();

        // Skip internal/generated procedures (`logos-*`, `llm-*`, `__*`) or parameterized helpers.
        if lower_name.starts_with("logos-")
            || lower_name.starts_with("llm-")
            || lower_name.starts_with("__")
            || !proc.params().is_empty()
        {
            continue;
        }

        if used.contains(&upper_name) {
            continue;
        }
        let (line, column) = line_col(code, name_span.start);
        if proc.is_reporter() {
            reporters.push(UnboundItem {
                name: raw_name.to_owned(),
                role: "reporter".into(),
                widget_kind: "monitor".into(),
                reason: "A reporter without inputs that no code, monitor, plot or experiment uses"
                    .into(),
                line,
                column,
                start: name_span.start,
                end: name_span.end,
                min: None,
                max: None,
                step: None,
                default_value: None,
                on: None,
                choices: Vec::new(),
                forever: None,
                display: None,
                source: None,
                x_axis: None,
                y_axis: None,
            });
        } else {
            // Check if the command body calls `tick` (e.g. `go`), which implies a forever button.
            let body_calls_tick = proc.body().is_some_and(|b| {
                let b_start: usize = b.text_range().start().into();
                let b_end: usize = b.text_range().end().into();
                sig.iter()
                    .filter(|t| t.span.start >= b_start && t.span.end <= b_end)
                    .any(|t| {
                        t.kind == SyntaxKind::IDENT
                            && code[t.span.clone()].eq_ignore_ascii_case("tick")
                    })
            });
            commands.push(UnboundItem {
                name: raw_name.to_owned(),
                role: "command".into(),
                widget_kind: "button".into(),
                reason: if body_calls_tick {
                    "A procedure that calls tick and that no code or button runs".into()
                } else {
                    "A procedure that no code or button runs".into()
                },
                line,
                column,
                start: name_span.start,
                end: name_span.end,
                min: None,
                max: None,
                step: None,
                default_value: None,
                on: None,
                choices: Vec::new(),
                forever: Some(button_forever(raw_name, body_calls_tick)),
                display: None,
                source: None,
                x_axis: None,
                y_axis: None,
            });
        }
    }
    (commands, reporters)
}

// ---- Guessing a slider's limits, a chooser's choices and a button's mode ---------------------
//
// All of this reads only the literals in the code and the name; it is deterministic, and when
// nothing is known the plain defaults come out.

/// What the code says about one undefined number.
#[derive(Debug, Clone, Default)]
pub(crate) struct NumericFacts {
    /// The first `set x NUMBER` (a plain literal), preferring one in `setup`.
    pub init: Option<f64>,
    /// Decimals written in that literal.
    pub init_decimals: usize,
    /// Numbers compared with the name, in source order, with the decimals written.
    pub comps: Vec<(f64, usize)>,
    pub probability: bool,
    pub percent: bool,
    pub count: bool,
}

/// A slider's guessed settings.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SliderSpec {
    pub min: String,
    pub max: String,
    pub step: String,
    pub value: f64,
    /// A short clause for the reason, such as "starts at 5".
    pub note: Option<String>,
}

const MAX_ABS: f64 = 1e9;
const MAX_DECIMALS: usize = 6;

/// The smallest 1, 2 or 5 times a power of ten that is at least `x`; 1 for anything else.
pub(crate) fn nice_ceiling(x: f64) -> f64 {
    if !x.is_finite() || x <= 0.0 {
        return 1.0;
    }
    let k = x.log10().floor() as i32;
    for e in (k - 1)..=(k + 1) {
        for m in [1.0, 2.0, 5.0] {
            let c = if e >= 0 {
                m * 10f64.powi(e)
            } else {
                m / 10f64.powi(-e)
            };
            if c >= x * (1.0 - 1e-9) {
                return c;
            }
        }
    }
    10f64.powi(k + 2)
}

fn round_to(v: f64, d: usize) -> f64 {
    let p = 10f64.powi(d as i32);
    (v * p).round() / p
}

fn fmt_limit(v: f64, frac: bool) -> String {
    if frac {
        format!("{v:.1}")
    } else {
        format!("{}", v.round() as i64)
    }
}

fn step_for(d: usize) -> (String, bool) {
    if d == 0 {
        ("1".to_owned(), false)
    } else {
        (format!("{:.*}", d, 1.0 / 10f64.powi(d as i32)), true)
    }
}

fn out_of(note: Option<String>, init: Option<f64>, lo: f64, hi: f64) -> Option<String> {
    match init {
        Some(v) if !(lo..=hi).contains(&v) => note.map(|n| format!("{n}, outside {lo}..{hi}")),
        _ => note,
    }
}

fn unit_spec(init: Option<f64>, decimals: usize, note: Option<String>) -> SliderSpec {
    let sd = if decimals >= 3 { 3 } else { 2 };
    let value = init
        .filter(|v| (0.0..=1.0).contains(v))
        .map_or(0.5, |v| round_to(v, sd));
    SliderSpec {
        min: "0.0".into(),
        max: "1.0".into(),
        step: step_for(sd).0,
        value,
        note: out_of(note, init, 0.0, 1.0),
    }
}

/// Limits, step and value for a slider, from `f`.
pub(crate) fn slider_spec(f: &NumericFacts) -> SliderSpec {
    let ok = |v: &f64| v.is_finite() && v.abs() <= MAX_ABS;
    let init = f.init.filter(ok);
    let comps: Vec<(f64, usize)> = f.comps.iter().copied().filter(|(v, _)| ok(v)).collect();
    let known: Vec<f64> = init
        .iter()
        .copied()
        .chain(comps.iter().map(|c| c.0))
        .collect();
    let decimals = comps
        .iter()
        .map(|c| c.1)
        .chain(init.map(|_| f.init_decimals))
        .max()
        .unwrap_or(0)
        .min(MAX_DECIMALS);
    let note = match (init, comps.first()) {
        (Some(v), _) => Some(format!("starts at {v}")),
        (None, Some((c, _))) => Some(format!("compared with {c}")),
        _ => None,
    };

    if f.probability {
        return unit_spec(init, decimals, note);
    }
    if f.percent {
        let (step, frac) = step_for(decimals);
        let value = init
            .filter(|v| (0.0..=100.0).contains(v))
            .map_or(50.0, |v| round_to(v, decimals));
        return SliderSpec {
            min: fmt_limit(0.0, frac),
            max: fmt_limit(100.0, frac),
            step,
            value,
            note: out_of(note, init, 0.0, 100.0),
        };
    }
    if known.is_empty() {
        return SliderSpec {
            min: "1".into(),
            max: "100".into(),
            step: "1".into(),
            value: 50.0,
            note: None,
        };
    }
    let is_frac = |v: &f64| v.fract().abs() > 1e-12;
    if known.iter().all(|v| (0.0..=1.0).contains(v)) && known.iter().any(is_frac) {
        return unit_spec(init, decimals, note);
    }
    let max_abs = known.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    let (step, frac) = step_for(decimals);
    let hi = nice_ceiling(2.0 * max_abs).max(if frac { 1.0 } else { 10.0 });
    let lo = if known.iter().any(|v| *v < 0.0) {
        -hi
    } else if f.count && known.iter().all(|v| *v > 0.0) {
        1.0
    } else {
        0.0
    };
    let value = round_to(init.unwrap_or((lo + hi) / 2.0), decimals);
    SliderSpec {
        min: fmt_limit(lo, frac),
        max: fmt_limit(hi, frac),
        step,
        value,
        note,
    }
}

/// A chooser's choices: the value `setup` gives first, then source order; no repeats, no empty
/// text.
pub(crate) fn chooser_order(initial: Option<String>, found: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in initial.into_iter().chain(found) {
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// Whether the button for a procedure runs until pressed again. NetLogo's own default for a
/// button is once; `go` runs forever, and so does a procedure that calls `tick`, unless its
/// name says it runs one step.
pub(crate) fn button_forever(name: &str, calls_tick: bool) -> bool {
    let n = name.to_ascii_lowercase();
    if n == "go" {
        return true;
    }
    if n.starts_with("setup") || ["once", "step", "-1"].iter().any(|k| n.contains(k)) {
        return false;
    }
    calls_tick
}

/// Decimals written in a number literal; `None` when it is written with an exponent.
fn literal_decimals(text: &str) -> Option<usize> {
    if text.contains(['e', 'E']) {
        return None;
    }
    Some(text.split_once('.').map_or(0, |(_, f)| f.len()))
}

/// Whether `text` goes on with an operator, so the number before it isn't the whole value.
fn continues_expression(text: &str) -> bool {
    matches!(
        text.to_ascii_lowercase().as_str(),
        "+" | "-"
            | "*"
            | "/"
            | "^"
            | "<"
            | ">"
            | "="
            | "!="
            | "<="
            | ">="
            | "mod"
            | "and"
            | "or"
            | "xor"
    )
}

#[allow(clippy::too_many_arguments)]
fn infer_parameter_spec(
    name: &str,
    upper: &str,
    line: usize,
    column: usize,
    start: usize,
    end: usize,
    code: &str,
    sig: &[&Token],
) -> UnboundItem {
    let lower = name.to_ascii_lowercase();
    let mut clues = Clues::new(&lower);
    let tokens = Tokens { code, sig };

    for (i, &t) in sig.iter().enumerate() {
        if t.kind != SyntaxKind::IDENT || !code[t.span.clone()].eq_ignore_ascii_case(upper) {
            continue;
        }
        let at = Around {
            i,
            prev1: i.checked_sub(1).and_then(|j| tokens.text(j)).unwrap_or(""),
            prev2: i.checked_sub(2).and_then(|j| tokens.text(j)).unwrap_or(""),
            next1: tokens.text(i + 1).unwrap_or(""),
            next2: tokens.text(i + 2).unwrap_or(""),
        };
        clues.boolean_context(&at);
        clues.compared_text(&at, &tokens);
        clues.set_or_member(&at, &tokens);
        clues.random_comparison(&at, &tokens);
        clues.count_context(&at);
        clues.number_comparisons(&at, &tokens);
    }
    clues.name_hints(&lower);
    clues.item(name, line, column, start, end)
}

/// The non-trivia tokens of the code, with the code they index.
struct Tokens<'a> {
    code: &'a str,
    sig: &'a [&'a Token],
}

impl<'a> Tokens<'a> {
    fn text(&self, idx: usize) -> Option<&'a str> {
        let code: &'a str = self.code;
        self.sig.get(idx).map(|t| &code[t.span.clone()])
    }

    fn kind(&self, idx: usize) -> Option<SyntaxKind> {
        self.sig.get(idx).map(|t| t.kind)
    }

    /// Whether token `idx` is inside a procedure called setup...
    fn in_setup(&self, idx: usize) -> bool {
        (0..idx)
            .rev()
            .find(|&j| self.text(j).is_some_and(|t| t.eq_ignore_ascii_case("to")))
            .and_then(|j| self.text(j + 1))
            .is_some_and(|n| n.to_ascii_lowercase().starts_with("setup"))
    }

    /// The text literals of the list that opens at `open`, up to its `]`.
    fn strings_in_list(&self, open: usize) -> Vec<String> {
        let mut out = Vec::new();
        for k in open + 1..self.sig.len() {
            match self.sig[k].kind {
                SyntaxKind::STRING => {
                    out.push(
                        self.code[self.sig[k].span.clone()]
                            .trim_matches('"')
                            .to_owned(),
                    );
                }
                SyntaxKind::R_BRACKET | SyntaxKind::L_BRACKET => break,
                _ => {}
            }
        }
        out
    }
}

/// One use of the name: token `i`, and the text of the two tokens on each side.
struct Around<'a> {
    i: usize,
    prev1: &'a str,
    prev2: &'a str,
    next1: &'a str,
    next2: &'a str,
}

/// What the uses of one unbound name, and the name itself, say about the widget it needs.
struct Clues {
    is_bool: bool,
    bool_reason: String,
    string_choices: Vec<String>,
    seen_choices: BTreeSet<String>,
    is_unit_float: bool,
    unit_reason: String,
    is_int_count: bool,
    int_reason: String,
    numeric_comparisons: Vec<(f64, usize)>,
    // `set x 5` and `set x "a"` (the first one, or the first in a `setup` procedure).
    init_num: Option<(f64, usize, bool)>,
    init_str: Option<(String, bool)>,
    is_percent: bool,
    percent_reason: String,
}

impl Clues {
    /// `lower` is the name in lower case.
    fn new(lower: &str) -> Clues {
        let is_bool = lower.ends_with('?');
        Clues {
            is_bool,
            bool_reason: if is_bool {
                "Its name ends with ?, as true-or-false names do".to_owned()
            } else {
                String::new()
            },
            string_choices: Vec::new(),
            seen_choices: BTreeSet::new(),
            is_unit_float: false,
            unit_reason: String::new(),
            is_int_count: false,
            int_reason: String::new(),
            numeric_comparisons: Vec::new(),
            init_num: None,
            init_str: None,
            is_percent: false,
            percent_reason: String::new(),
        }
    }

    /// Boolean context:
    /// - Preceded by `if`, `ifelse`, `ifelse-value`, `not`, `and`, `or`, `xor`
    /// - Followed by `and`, `or`, `xor`, `[` (when preceded by `if` or `ifelse`)
    /// - Compared to `true` or `false`
    fn boolean_context(&mut self, at: &Around) {
        let Around {
            prev1,
            prev2,
            next1,
            next2,
            ..
        } = *at;
        if matches!(
            prev1.to_ascii_lowercase().as_str(),
            "if" | "ifelse" | "ifelse-value" | "not" | "and" | "or" | "xor"
        ) && !matches!(
            next1,
            "=" | "!=" | "<" | ">" | "<=" | ">=" | "+" | "-" | "*" | "/" | "^"
        ) {
            self.is_bool = true;
            if self.bool_reason.is_empty() {
                self.bool_reason = format!(
                    "Used as a true-or-false condition after {}",
                    prev1.to_ascii_lowercase()
                );
            }
        }
        if matches!(next1.to_ascii_lowercase().as_str(), "and" | "or" | "xor") {
            self.is_bool = true;
            if self.bool_reason.is_empty() {
                self.bool_reason = format!(
                    "Used with {}, as a true-or-false value",
                    next1.to_ascii_lowercase()
                );
            }
        }
        if matches!(next1, "=" | "!=")
            && matches!(next2.to_ascii_lowercase().as_str(), "true" | "false")
        {
            self.is_bool = true;
            if self.bool_reason.is_empty() {
                self.bool_reason = format!("Compared with {}", next2.to_ascii_lowercase());
            }
        }
        if matches!(prev1, "=" | "!=")
            && matches!(prev2.to_ascii_lowercase().as_str(), "true" | "false")
        {
            self.is_bool = true;
            if self.bool_reason.is_empty() {
                self.bool_reason = format!("Compared with {}", prev2.to_ascii_lowercase());
            }
        }
    }

    /// A choice for a chooser, once.
    fn add_choice(&mut self, choice: String) {
        if self.seen_choices.insert(choice.clone()) {
            self.string_choices.push(choice);
        }
    }

    /// String literal comparison, a chooser: `<id> = "choice"` or `"choice" = <id>`.
    fn compared_text(&mut self, at: &Around, tokens: &Tokens) {
        let i = at.i;
        if matches!(at.next1, "=" | "!=") && tokens.kind(i + 2) == Some(SyntaxKind::STRING) {
            self.add_choice(at.next2.trim_matches('"').to_owned());
        }
        if matches!(at.prev1, "=" | "!=")
            && i >= 2
            && tokens.kind(i - 2) == Some(SyntaxKind::STRING)
        {
            self.add_choice(at.prev2.trim_matches('"').to_owned());
        }
    }

    /// Text the name is set to or checked against: `set x "a"`, `set x one-of ["a" "b"]`,
    /// `member? x ["a" "b"]`. Mixed with numbers the text wins. Also the number in `set x 5`.
    fn set_or_member(&mut self, at: &Around, tokens: &Tokens) {
        let Around {
            i,
            prev1,
            next1,
            next2,
            ..
        } = *at;
        let next1_kind = tokens.kind(i + 1);
        let mut text_found: Vec<String> = Vec::new();
        if prev1.eq_ignore_ascii_case("set") {
            if next1_kind == Some(SyntaxKind::STRING) {
                let v = next1.trim_matches('"').to_owned();
                text_found.push(v.clone());
                let setup = tokens.in_setup(i);
                if self.init_str.is_none()
                    || (setup && !self.init_str.as_ref().is_some_and(|x| x.1))
                {
                    self.init_str = Some((v, setup));
                }
            } else if next1.eq_ignore_ascii_case("one-of") && next2 == "[" {
                text_found.extend(tokens.strings_in_list(i + 2));
            } else if next1_kind == Some(SyntaxKind::NUMBER)
                && !continues_expression(tokens.text(i + 2).unwrap_or(""))
                && !(tokens.kind(i + 2) == Some(SyntaxKind::NUMBER)
                    && tokens.text(i + 2).unwrap_or("").starts_with('-'))
                && let Some(d) = literal_decimals(next1)
                && let Ok(v) = next1.parse::<f64>()
            {
                let setup = tokens.in_setup(i);
                if self.init_num.is_none() || (setup && !self.init_num.is_some_and(|x| x.2)) {
                    self.init_num = Some((v, d, setup));
                }
            }
        }
        if prev1.eq_ignore_ascii_case("member?") && next1 == "[" {
            text_found.extend(tokens.strings_in_list(i + 1));
        }
        for v in text_found {
            self.add_choice(v);
        }
    }

    /// `random 100 < x` and `x > random 100`: a percent. `random-float 1.0 < <id>` or
    /// `<id> > random-float 1.0`: the unit interval [0.0, 1.0].
    fn random_comparison(&mut self, at: &Around, tokens: &Tokens) {
        let Around {
            i,
            prev1,
            prev2,
            next1,
            next2,
        } = *at;
        if (matches!(prev1, "<" | ">" | "<=" | ">=")
            && prev2 == "100"
            && i.checked_sub(3)
                .and_then(|j| tokens.text(j))
                .is_some_and(|t| t.eq_ignore_ascii_case("random")))
            || (matches!(next1, "<" | ">" | "<=" | ">=")
                && next2.eq_ignore_ascii_case("random")
                && tokens.text(i + 3) == Some("100"))
        {
            self.is_percent = true;
            self.percent_reason = "Compared with random 100, so a percent from 0 to 100".into();
        }

        let prev3 = i.checked_sub(3).and_then(|j| tokens.text(j)).unwrap_or("");
        if (matches!(prev1, "<" | ">" | "<=" | ">=") && prev3.eq_ignore_ascii_case("random-float"))
            || (matches!(next1, "<" | ">" | "<=" | ">=")
                && next2.eq_ignore_ascii_case("random-float"))
        {
            self.is_unit_float = true;
            if self.unit_reason.is_empty() {
                self.unit_reason =
                    "Compared with random-float 1, so a probability from 0 to 1".into();
            }
        }
    }

    /// Integer count / radius [1, 100]: passed to `create-*`, `crt`, `cro`, `sprout*`,
    /// `hatch*`, `n-values`, `in-radius`, `random`, `n-of`.
    fn count_context(&mut self, at: &Around) {
        let p1_lower = at.prev1.to_ascii_lowercase();
        if p1_lower.starts_with("create-")
            || p1_lower.starts_with("sprout")
            || p1_lower.starts_with("hatch")
            || matches!(
                p1_lower.as_str(),
                "crt" | "cro" | "n-values" | "in-radius" | "random" | "n-of" | "up-to-n-of"
            )
        {
            self.is_int_count = true;
            if self.int_reason.is_empty() {
                self.int_reason = format!("Used as the count or distance for {p1_lower}");
            }
        }
    }

    /// Numeric literal comparisons (`<id> < 50`, etc.).
    fn number_comparisons(&mut self, at: &Around, tokens: &Tokens) {
        let Around {
            i,
            prev1,
            prev2,
            next1,
            next2,
        } = *at;
        if matches!(next1, "=" | "!=" | "<" | ">" | "<=" | ">=")
            && tokens.kind(i + 2) == Some(SyntaxKind::NUMBER)
            && let Ok(v) = next2.parse::<f64>()
            && let Some(d) = literal_decimals(next2)
        {
            self.numeric_comparisons.push((v, d));
        }
        if matches!(prev1, "=" | "!=" | "<" | ">" | "<=" | ">=")
            && i >= 2
            && tokens.kind(i - 2) == Some(SyntaxKind::NUMBER)
            && let Ok(v) = prev2.parse::<f64>()
            && let Some(d) = literal_decimals(prev2)
        {
            self.numeric_comparisons.push((v, d));
        }
    }

    /// Lexical naming heuristics, for what the uses did not settle. `lower` is the name in
    /// lower case.
    fn name_hints(&mut self, lower: &str) {
        const UNIT_SUFFIXES: &[&str] = &[
            "-rate",
            "-prob",
            "-probability",
            "-share",
            "-alpha",
            "-beta",
            "-epsilon",
            "-gamma",
            "-eta",
            "-mu",
            "-thresh",
            "-threshold",
            "-fraction",
            "-ratio",
            "-weight",
            "-decay",
            "-discount",
        ];
        const UNIT_EXACT: &[&str] = &[
            "rate",
            "prob",
            "probability",
            "alpha",
            "beta",
            "epsilon",
            "gamma",
            "eta",
            "mu",
            "threshold",
        ];
        if !self.is_percent
            && (lower
                .split('-')
                .any(|p| matches!(p, "percent" | "pct" | "percentage"))
                || lower.ends_with('%'))
        {
            self.is_percent = true;
            self.percent_reason = "Its name suggests a percent from 0 to 100".to_owned();
        }
        if !self.is_unit_float
            && !self.is_percent
            && (UNIT_SUFFIXES.iter().any(|s| lower.ends_with(s)) || UNIT_EXACT.contains(&lower))
        {
            self.is_unit_float = true;
            self.unit_reason = "Its name suggests a rate or probability from 0 to 1".to_owned();
        }

        const INT_PREFIXES: &[&str] = &["num-", "number-", "max-", "min-", "initial-", "init-"];
        const INT_SUFFIXES: &[&str] = &[
            "-radius",
            "-count",
            "-size",
            "-limit",
            "-capacity",
            "-steps",
            "-ticks",
            "-population",
        ];
        if !self.is_int_count
            && (INT_PREFIXES.iter().any(|p| lower.starts_with(p))
                || INT_SUFFIXES.iter().any(|s| lower.ends_with(s)))
        {
            self.is_int_count = true;
            self.int_reason = "Its name suggests a count or a distance".to_owned();
        }
    }

    /// The widget the clues point to, in priority order: a chooser if the name is compared
    /// with text, a switch if it is true or false, otherwise a slider.
    fn item(self, name: &str, line: usize, column: usize, start: usize, end: usize) -> UnboundItem {
        // 1. Chooser if compared against string literals
        let string_choices = chooser_order(self.init_str.map(|x| x.0), self.string_choices);
        if !string_choices.is_empty() {
            return UnboundItem {
                name: name.to_owned(),
                role: "parameter".into(),
                widget_kind: "chooser".into(),
                reason: format!(
                    "Set to or compared with the text {}",
                    string_choices
                        .iter()
                        .map(|c| format!("\"{c}\""))
                        .collect::<Vec<_>>()
                        .join(" and ")
                ),
                line,
                column,
                start,
                end,
                min: None,
                max: None,
                step: None,
                default_value: None,
                on: None,
                choices: string_choices,
                forever: None,
                display: None,
                source: None,
                x_axis: None,
                y_axis: None,
            };
        }

        // 2. Switch if boolean
        if self.is_bool {
            return UnboundItem {
                name: name.to_owned(),
                role: "parameter".into(),
                widget_kind: "switch".into(),
                reason: self.bool_reason,
                line,
                column,
                start,
                end,
                min: None,
                max: None,
                step: None,
                default_value: None,
                on: Some(true),
                choices: Vec::new(),
                forever: None,
                display: None,
                source: None,
                x_axis: None,
                y_axis: None,
            };
        }

        // 3. A slider. Its limits, step and value come from the literals the code gives (see
        // `slider_spec`); with nothing known they are the plain defaults.
        let init_num = self.init_num;
        let facts = NumericFacts {
            init: init_num.map(|x| x.0),
            init_decimals: init_num.map_or(0, |x| x.1),
            comps: self.numeric_comparisons.clone(),
            probability: self.is_unit_float,
            percent: self.is_percent && !self.is_unit_float,
            count: self.is_int_count,
        };
        let spec = slider_spec(&facts);
        let base = if self.is_unit_float {
            self.unit_reason
        } else if self.is_percent {
            self.percent_reason
        } else if self.is_int_count {
            self.int_reason
        } else if spec.max == "1.0" && !self.numeric_comparisons.is_empty() {
            "Compared with a number between 0 and 1".to_owned()
        } else {
            "Used as a number".to_owned()
        };
        let reason = match (&spec.note, init_num.is_some_and(|x| x.2)) {
            (Some(n), true) => {
                format!("{base}; {n} (setup sets it, so setup will overwrite the slider)")
            }
            (Some(n), false) => format!("{base}; {n}"),
            (None, _) => base,
        };
        UnboundItem {
            name: name.to_owned(),
            role: "parameter".into(),
            widget_kind: "slider".into(),
            reason,
            line,
            column,
            start,
            end,
            min: Some(spec.min),
            max: Some(spec.max),
            step: Some(spec.step),
            default_value: Some(spec.value),
            on: None,
            choices: Vec::new(),
            forever: None,
            display: None,
            source: None,
            x_axis: None,
            y_axis: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="false">
  <code><![CDATA[breed [ households household ]
households-own [ wealth ]

to setup
  clear-all
  create-households num-agents [
    set wealth 10
  ]
  reset-ticks
end

to go
  ask households [
    let local-temp 5
    if social-learning? [
      if random-float 1.0 < imitation-rate [
        set wealth wealth + 1
      ]
    ]
    if decision-mode = "satisficing" [
      set wealth wealth + 2
    ]
    if decision-mode = "optimizing" [
      set wealth wealth + 3
    ]
    let peers households in-radius vision-radius
  ]
  tick
end

to-report mean-wealth
  report mean [ wealth ] of households
end

to-report total-wealth
  report sum [ wealth ] of households
end

to grow
  ask households [ set wealth wealth * 1.01 ]
end

to-report richest
  report max [ wealth ] of households
end

to tidy
  grow
  if richest > 100 [ stop ]
end
]]></code>
  <widgets>
    <view x="200" y="10" width="400" height="400" minPxcor="-16" maxPxcor="16" minPycor="-16" maxPycor="16" patchSize="12.0"></view>
    <plot x="10" y="420" width="300" height="200" display="Wealth" xAxis="ticks" yAxis="wealth" xMin="0.0" xMax="10.0" yMin="0.0" yMax="10.0" autoPlotX="true" autoPlotY="true" legend="false">
      <pen display="total" interval="1.0" mode="0" color="-16777216" legend="true">
        <update>plot total-wealth</update>
      </pen>
    </plot>
  </widgets>
  <info></info>
</model>"#;

    /// A primitive table without primitives: the built-in list covers the test model, and
    /// parameters are inferred only when a table is there.
    fn table() -> Language {
        let t: logos_protocol::PrimitivesResult = serde_json::from_value(serde_json::json!({
            "netlogoVersion": "test", "constants": [], "keywords": ["to", "end"],
            "primitives": [{
                "name": "stop", "kind": "command", "left": null, "args": [], "returns": null,
                "defaultArgCount": 0, "minimumArgCount": 0, "variadic": false, "precedence": 0,
                "isRightAssociative": false, "agentClass": "OTPL", "blockAgentClass": null,
                "introducesContext": false, "canBeConcise": false, "extension": null
            }],
            "typeMasks": {
                "number": 1, "list": 8, "command": 0x100, "reporter": 0x200, "reference": 0x400,
                "commandBlock": 0x800, "reporterBlock": 0x1000, "repeatable": 0x2000,
                "optional": 0x4000, "codeBlock": 0x8000, "symbol": 0x10000, "wildcard": 0xff,
                "commandPrecedence": 0, "normalPrecedence": 10
            }
        }))
        .unwrap();
        Language::from_table(&t).unwrap()
    }

    #[test]
    fn without_a_primitive_table_no_parameters_are_guessed() {
        let model = Nlogox::parse(TEST_MODEL).unwrap();
        let report = infer_unbound(&model, &[], None);
        assert!(report.parameters.is_empty());
        assert!(!report.commands.is_empty());
    }

    #[test]
    fn infers_switches_choosers_sliders_and_unbound_procedures() {
        let model = Nlogox::parse(TEST_MODEL).unwrap();
        let report = infer_unbound(&model, &[], Some(&table()));

        let names: Vec<&str> = report.parameters.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "num-agents",
                "social-learning?",
                "imitation-rate",
                "decision-mode",
                "vision-radius"
            ]
        );

        // 1. num-agents -> Slider 1..100 step 1
        let p0 = &report.parameters[0];
        assert_eq!(p0.widget_kind, "slider");
        assert_eq!(p0.min.as_deref(), Some("1"));
        assert_eq!(p0.max.as_deref(), Some("100"));
        assert_eq!(p0.step.as_deref(), Some("1"));

        // 2. social-learning? -> Switch
        let p1 = &report.parameters[1];
        assert_eq!(p1.widget_kind, "switch");
        assert_eq!(p1.on, Some(true));

        // 3. imitation-rate -> Slider 0.0..1.0 step 0.01
        let p2 = &report.parameters[2];
        assert_eq!(p2.widget_kind, "slider");
        assert_eq!(p2.min.as_deref(), Some("0.0"));
        assert_eq!(p2.max.as_deref(), Some("1.0"));
        assert_eq!(p2.step.as_deref(), Some("0.01"));

        // 4. decision-mode -> Chooser ["satisficing", "optimizing"]
        let p3 = &report.parameters[3];
        assert_eq!(p3.widget_kind, "chooser");
        assert_eq!(p3.choices, vec!["satisficing", "optimizing"]);

        // 5. vision-radius -> Slider 1..100 step 1
        let p4 = &report.parameters[4];
        assert_eq!(p4.widget_kind, "slider");
        assert_eq!(p4.min.as_deref(), Some("1"));
        assert_eq!(p4.max.as_deref(), Some("100"));
        assert_eq!(p4.step.as_deref(), Some("1"));

        // Unbound commands: setup (forever=false), go (forever=true) and tidy, which nothing
        // calls; grow is called by tidy, total-wealth is plotted and richest is used by tidy.
        let commands: Vec<&str> = report.commands.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(commands, ["setup", "go", "tidy"]);
        assert_eq!(report.commands[0].name, "setup");
        assert_eq!(report.commands[0].forever, Some(false));
        assert_eq!(report.commands[1].name, "go");
        assert_eq!(report.commands[1].forever, Some(true));

        // Unbound reporters: mean-wealth
        assert_eq!(report.reporters.len(), 1);
        assert_eq!(report.reporters[0].name, "mean-wealth");
        assert_eq!(report.reporters[0].widget_kind, "monitor");
    }

    // ---- guessed slider limits, chooser choices and button modes --------------------------

    fn check(s: &SliderSpec, min: &str, max: &str, step: &str, value: f64) {
        assert_eq!(
            (s.min.as_str(), s.max.as_str(), s.step.as_str()),
            (min, max, step),
            "{s:?}"
        );
        assert!((s.value - value).abs() < 1e-9, "value {s:?}");
    }

    fn init(v: f64, d: usize) -> NumericFacts {
        NumericFacts {
            init: Some(v),
            init_decimals: d,
            ..Default::default()
        }
    }

    #[test]
    fn nothing_known_keeps_the_old_defaults() {
        let s = slider_spec(&NumericFacts::default());
        check(&s, "1", "100", "1", 50.0);
        assert!(s.note.is_none());
        let counted = NumericFacts {
            count: true,
            ..Default::default()
        };
        check(&slider_spec(&counted), "1", "100", "1", 50.0);
        let p = NumericFacts {
            probability: true,
            ..Default::default()
        };
        check(&slider_spec(&p), "0.0", "1.0", "0.01", 0.5);
    }

    #[test]
    fn probability_rules() {
        let p = |v, d| NumericFacts {
            probability: true,
            ..init(v, d)
        };
        check(&slider_spec(&p(0.3, 1)), "0.0", "1.0", "0.01", 0.3);
        check(&slider_spec(&p(1.0, 0)), "0.0", "1.0", "0.01", 1.0);
        let s = slider_spec(&p(5.0, 0));
        check(&s, "0.0", "1.0", "0.01", 0.5);
        assert!(s.note.unwrap().contains("outside"));
        check(&slider_spec(&p(-0.2, 1)), "0.0", "1.0", "0.01", 0.5);
        check(&slider_spec(&p(0.125, 3)), "0.0", "1.0", "0.001", 0.125);
    }

    #[test]
    fn percent_rules() {
        let p = |v, d| NumericFacts {
            percent: true,
            ..init(v, d)
        };
        check(&slider_spec(&p(25.0, 0)), "0", "100", "1", 25.0);
        check(&slider_spec(&p(150.0, 0)), "0", "100", "1", 50.0);
        let none = NumericFacts {
            percent: true,
            ..Default::default()
        };
        check(&slider_spec(&none), "0", "100", "1", 50.0);
        check(&slider_spec(&p(12.5, 1)), "0.0", "100.0", "0.1", 12.5);
    }

    #[test]
    fn comparisons_only_keep_the_middle_as_the_value() {
        let c = |v: f64, d| NumericFacts {
            comps: vec![(v, d)],
            ..Default::default()
        };
        let s = slider_spec(&c(0.3, 1));
        check(&s, "0.0", "1.0", "0.01", 0.5);
        assert_eq!(s.note.as_deref(), Some("compared with 0.3"));
        check(&slider_spec(&c(30.0, 0)), "0", "100", "1", 50.0);
        let zero = NumericFacts {
            count: true,
            ..c(0.0, 0)
        };
        check(&slider_spec(&zero), "0", "10", "1", 5.0);
    }

    #[test]
    fn integer_and_fraction_rules() {
        let s = slider_spec(&init(5.0, 0));
        check(&s, "0", "10", "1", 5.0);
        assert_eq!(s.note.as_deref(), Some("starts at 5"));
        let counted = |v, d| NumericFacts {
            count: true,
            ..init(v, d)
        };
        check(&slider_spec(&counted(20.0, 0)), "1", "50", "1", 20.0);
        check(&slider_spec(&counted(0.0, 0)), "0", "10", "1", 0.0);
        check(&slider_spec(&init(-5.0, 0)), "-10", "10", "1", -5.0);
        check(&slider_spec(&init(2.5, 1)), "0.0", "5.0", "0.1", 2.5);
        check(&slider_spec(&init(0.125, 3)), "0.0", "1.0", "0.001", 0.125);
        check(&slider_spec(&init(-0.05, 2)), "-1.0", "1.0", "0.01", -0.05);
        check(&slider_spec(&init(3e8, 0)), "0", "1000000000", "1", 3e8);
    }

    #[test]
    fn huge_and_non_finite_numbers_are_ignored() {
        check(&slider_spec(&init(5e9, 4)), "1", "100", "1", 50.0);
        check(&slider_spec(&init(f64::NAN, 0)), "1", "100", "1", 50.0);
        let p = NumericFacts {
            probability: true,
            ..init(f64::INFINITY, 0)
        };
        check(&slider_spec(&p), "0.0", "1.0", "0.01", 0.5);
    }

    #[test]
    fn nice_ceiling_picks_one_two_five() {
        for (x, want) in [
            (1.0, 1.0),
            (3.0, 5.0),
            (7.0, 10.0),
            (40.0, 50.0),
            (101.0, 200.0),
            (0.03, 0.05),
            (0.0, 1.0),
            (-4.0, 1.0),
        ] {
            assert!((nice_ceiling(x) - want).abs() < 1e-12, "{x}");
        }
    }

    #[test]
    fn chooser_order_puts_the_setup_value_first() {
        let v = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let got = chooser_order(Some("b".into()), v(&["a", "b", "", "a", "c"]));
        assert_eq!(got, v(&["b", "a", "c"]));
        assert_eq!(chooser_order(None, v(&["A", "a"])), v(&["A", "a"]));
        assert!(chooser_order(Some(String::new()), vec![]).is_empty());
    }

    #[test]
    fn buttons_run_once_unless_go_or_ticking() {
        assert!(button_forever("go", false));
        assert!(button_forever("GO", false));
        assert!(!button_forever("go-once", true));
        assert!(!button_forever("step", true));
        assert!(!button_forever("go-1", true));
        assert!(!button_forever("setup", true));
        assert!(button_forever("run", true));
        assert!(!button_forever("run", false));
    }

    fn unbound_of(code: &str) -> UnboundReport {
        let xml = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"false\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n    <view x=\"200\" y=\"10\" width=\"400\" height=\"400\" minPxcor=\"-16\" maxPxcor=\"16\" minPycor=\"-16\" maxPycor=\"16\" patchSize=\"12.0\"></view>\n  </widgets>\n  <info></info>\n</model>"
        );
        infer_unbound(&Nlogox::parse(&xml).unwrap(), &[], Some(&table()))
    }

    fn param<'a>(r: &'a UnboundReport, name: &str) -> &'a UnboundItem {
        r.parameters.iter().find(|p| p.name == name).unwrap()
    }

    #[test]
    fn a_literal_set_in_setup_gives_the_slider_its_value() {
        let r = unbound_of(
            "to setup\n  clear-all\n  set capacity 30\n  reset-ticks\nend\n\nto go\n  if capacity > 10 [ stop ]\n  tick\nend\n",
        );
        let p = param(&r, "capacity");
        assert_eq!(p.widget_kind, "slider");
        assert_eq!(p.min.as_deref(), Some("0"));
        assert_eq!(p.max.as_deref(), Some("100"));
        assert_eq!(p.step.as_deref(), Some("1"));
        assert_eq!(p.default_value, Some(30.0));
        assert!(p.reason.contains("starts at 30"), "{}", p.reason);
        assert!(p.reason.contains("setup"), "{}", p.reason);
    }

    #[test]
    fn a_fraction_compared_and_set_gets_a_zero_to_one_slider() {
        let r = unbound_of(
            "to go\n  if share > 0.3 [ stop ]\nend\n\nto setup\n  set share 0.25\nend\n",
        );
        let p = param(&r, "share");
        assert_eq!(p.min.as_deref(), Some("0.0"));
        assert_eq!(p.max.as_deref(), Some("1.0"));
        assert_eq!(p.step.as_deref(), Some("0.01"));
        assert_eq!(p.default_value, Some(0.25));
    }

    #[test]
    fn a_probability_and_a_percent_by_use() {
        let r = unbound_of(
            "to go\n  if random-float 1 < flip [ stop ]\n  if random 100 < chance [ stop ]\n  create-turtles random spawns\nend\n",
        );
        let flip = param(&r, "flip");
        assert_eq!(flip.max.as_deref(), Some("1.0"));
        let chance = param(&r, "chance");
        assert_eq!(chance.max.as_deref(), Some("100"));
        assert_eq!(chance.min.as_deref(), Some("0"));
        assert_eq!(param(&r, "spawns").min.as_deref(), Some("1"));
    }

    #[test]
    fn a_percent_by_name_and_expressions_are_not_literals() {
        let r = unbound_of(
            "to go\n  set loss-percent 12\n  set bump 5 * 2\n  if bump > 0 [ stop ]\nend\n",
        );
        let p = param(&r, "loss-percent");
        assert_eq!(
            (p.min.as_deref(), p.max.as_deref()),
            (Some("0"), Some("100"))
        );
        assert_eq!(p.default_value, Some(12.0));
        // `set bump 5 * 2` isn't a literal, so only the comparison with 0 says anything.
        assert_eq!(param(&r, "bump").default_value, Some(5.0));
    }

    #[test]
    fn choices_come_from_every_literal() {
        let r = unbound_of(
            "to setup\n  set mode \"mid\"\nend\n\nto go\n  if mode = \"low\" [ stop ]\n  if \"high\" != mode [ stop ]\n  if member? mode [\"mid\" \"extra\"] [ stop ]\n  set mode one-of [\"low\" \"wild\"]\nend\n",
        );
        let p = param(&r, "mode");
        assert_eq!(p.widget_kind, "chooser");
        assert_eq!(p.choices, ["mid", "low", "high", "extra", "wild"]);
    }

    #[test]
    fn setup_is_a_once_button_and_go_runs_forever() {
        let r = unbound_of(
            "to setup\n  clear-all\n  reset-ticks\nend\n\nto go\n  tick\nend\n\nto go-once\n  tick\nend\n",
        );
        let by = |n: &str| r.commands.iter().find(|c| c.name == n).unwrap().forever;
        assert_eq!(by("setup"), Some(false));
        assert_eq!(by("go"), Some(true));
        assert_eq!(by("go-once"), Some(false));
    }
}
