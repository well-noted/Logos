//! Logos's own primitive table (`logos_syntax::builtin`) compared with NetLogo's, which
//! the conformance recorder saved in `corpus/reference/conformance/primitives.json`.
//! The saved table is not part of the shipped tree, so these tests do nothing where it
//! is missing.
//!
//! `entries_match_netlogo` compares the two entry by entry and prints every difference with
//! its reason; a difference that `known` doesn't list fails it, and so does a reason that no
//! longer has a difference. `models_parse_the_same` parses code with both tables and compares
//! the trees: the AA4 model in the corpus always, and with `--ignored` every model in the
//! NetLogo 7.0.4 Models Library.
//!
//! ```text
//! cargo test -p logos-syntax --test builtin -- --nocapture
//! cargo test -p logos-syntax --test builtin -- --ignored --nocapture
//! ```
//!
//! Types are compared by NetLogo's names for them and by the masks the parser reads
//! (`typeMasks`), since the built-in table's bits are its own; precedences by their rank among
//! the table's precedences, since its numbers are its own too.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use logos_protocol::{ArgType, BreedKind, PrimitiveInfo, PrimitiveKind, PrimitivesResult};
use logos_syntax::{Context, Language, builtin};

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

/// NetLogo's table, if this repository has it.
fn saved() -> Option<PrimitivesResult> {
    let path = corpus().join("reference/conformance/primitives.json");
    let text = std::fs::read_to_string(&path).ok()?;
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    Some(serde_json::from_value(file["primitives"].clone()).unwrap())
}

/// The masks the parser reads, by their names in `typeMasks`.
const PARSER_MASKS: [&str; 11] = [
    "number",
    "list",
    "command",
    "reporter",
    "reference",
    "commandBlock",
    "reporterBlock",
    "repeatable",
    "optional",
    "codeBlock",
    "symbol",
];

/// A type as both tables can be compared on: its name and the parser's masks it has.
fn meaning(t: Option<&ArgType>, masks: &BTreeMap<String, i64>) -> String {
    let Some(t) = t else {
        return "none".into();
    };
    let mask = i64::from(t.mask);
    let has: Vec<&str> = PARSER_MASKS
        .iter()
        .copied()
        .filter(|n| mask & masks[*n] != 0)
        .collect();
    let wildcard = if mask == masks["wildcard"] {
        " =wildcard"
    } else {
        ""
    };
    format!("{} [{}]{wildcard}", t.name, has.join(" "))
}

/// Each precedence's rank among all of a table's precedences, lowest first.
fn ranks(t: &PrimitivesResult) -> BTreeMap<i32, usize> {
    let mut all: BTreeSet<i32> = t
        .primitives
        .iter()
        .chain(t.breed_primitives.iter().map(|b| &b.primitive))
        .map(|p| p.precedence)
        .collect();
    all.insert(t.type_masks["commandPrecedence"] as i32);
    all.insert(t.type_masks["normalPrecedence"] as i32);
    all.into_iter().enumerate().map(|(i, p)| (p, i)).collect()
}

/// One difference: `key` names it for `known`, `detail` shows both sides.
struct Difference {
    key: String,
    detail: String,
}

struct Compare<'a> {
    ours: &'a PrimitivesResult,
    theirs: &'a PrimitivesResult,
    our_ranks: BTreeMap<i32, usize>,
    their_ranks: BTreeMap<i32, usize>,
    out: Vec<Difference>,
}

impl Compare<'_> {
    fn differ(
        &mut self,
        key: String,
        ours: impl std::fmt::Display,
        theirs: impl std::fmt::Display,
    ) {
        let detail = format!("{key}: built-in {ours}; NetLogo {theirs}");
        self.out.push(Difference { key, detail });
    }

    fn field<T: PartialEq + std::fmt::Display>(&mut self, what: &str, field: &str, a: T, b: T) {
        if a != b {
            self.differ(format!("{what} {field}"), a, b);
        }
    }

    fn primitive(&mut self, what: &str, a: &PrimitiveInfo, b: &PrimitiveInfo) {
        let (am, bm) = (&self.ours.type_masks, &self.theirs.type_masks);
        self.field(
            what,
            "left",
            meaning(a.left.as_ref(), am),
            meaning(b.left.as_ref(), bm),
        );
        let args = |p: &PrimitiveInfo, m: &BTreeMap<String, i64>| {
            p.args
                .iter()
                .map(|t| meaning(Some(t), m))
                .collect::<Vec<_>>()
                .join(", ")
        };
        self.field(what, "inputs", args(a, am), args(b, bm));
        self.field(
            what,
            "result",
            meaning(a.returns.as_ref(), am),
            meaning(b.returns.as_ref(), bm),
        );
        self.field(
            what,
            "default count",
            a.default_arg_count,
            b.default_arg_count,
        );
        self.field(
            what,
            "minimum count",
            a.minimum_arg_count,
            b.minimum_arg_count,
        );
        self.field(what, "variadic", a.variadic, b.variadic);
        let (ra, rb) = (
            self.our_ranks[&a.precedence],
            self.their_ranks[&b.precedence],
        );
        self.field(what, "precedence rank", ra, rb);
        self.field(
            what,
            "right associative",
            a.is_right_associative,
            b.is_right_associative,
        );
        self.field(
            what,
            "agents",
            a.agent_class.as_str(),
            b.agent_class.as_str(),
        );
        let block = |p: &PrimitiveInfo| p.block_agent_class.clone().unwrap_or("none".into());
        self.field(what, "block agents", block(a), block(b));
        self.field(
            what,
            "introduces context",
            a.introduces_context,
            b.introduces_context,
        );
        self.field(what, "concise", a.can_be_concise, b.can_be_concise);
    }

    /// Primitives by name: those only one table has, and the differences of the others.
    fn entries(
        &mut self,
        ours: &BTreeMap<String, PrimitiveInfo>,
        theirs: &BTreeMap<String, PrimitiveInfo>,
    ) {
        for name in ours.keys().chain(theirs.keys()).collect::<BTreeSet<_>>() {
            match (ours.get(name), theirs.get(name)) {
                (Some(a), Some(b)) => self.primitive(name, a, b),
                (Some(_), None) => self.differ(name.clone(), "has it", "doesn't"),
                (None, _) => self.differ(name.clone(), "doesn't have it", "has it"),
            }
        }
    }
}

fn kind(k: PrimitiveKind) -> &'static str {
    match k {
        PrimitiveKind::Command => "command",
        PrimitiveKind::Reporter => "reporter",
    }
}

fn breed_kind(k: BreedKind) -> &'static str {
    match k {
        BreedKind::Turtle => "turtle",
        BreedKind::DirectedLink => "directed-link",
        BreedKind::UndirectedLink => "undirected-link",
    }
}

/// Every difference between the two tables.
fn differences(ours: &PrimitivesResult, theirs: &PrimitivesResult) -> Vec<Difference> {
    let mut c = Compare {
        ours,
        theirs,
        our_ranks: ranks(ours),
        their_ranks: ranks(theirs),
        out: Vec::new(),
    };
    let core = |t: &PrimitivesResult| -> BTreeMap<String, PrimitiveInfo> {
        t.primitives
            .iter()
            .filter(|p| p.extension.is_none())
            .map(|p| (format!("{} {}", p.name, kind(p.kind)), p.clone()))
            .collect()
    };
    c.entries(&core(ours), &core(theirs));
    let breeds = |t: &PrimitivesResult| -> BTreeMap<String, PrimitiveInfo> {
        t.breed_primitives
            .iter()
            .map(|b| {
                let p = &b.primitive;
                let key = format!(
                    "{} {} for {}",
                    p.name,
                    kind(p.kind),
                    breed_kind(b.breed_kind)
                );
                (key, p.clone())
            })
            .collect()
    };
    c.entries(&breeds(ours), &breeds(theirs));
    let vars = [
        (
            "observer",
            &ours.agent_variables.observer,
            &theirs.agent_variables.observer,
        ),
        (
            "turtle",
            &ours.agent_variables.turtle,
            &theirs.agent_variables.turtle,
        ),
        (
            "patch",
            &ours.agent_variables.patch,
            &theirs.agent_variables.patch,
        ),
        (
            "link",
            &ours.agent_variables.link,
            &theirs.agent_variables.link,
        ),
    ];
    for (owner, a, b) in vars {
        let names = |v: &Vec<logos_protocol::VariableInfo>| {
            v.iter()
                .map(|v| v.name.clone())
                .collect::<Vec<_>>()
                .join(" ")
        };
        c.field(&format!("{owner} variables"), "names", names(a), names(b));
        for x in a {
            if let Some(y) = b.iter().find(|y| y.name == x.name) {
                c.field(
                    &format!("{owner} variable {}", x.name),
                    "type",
                    meaning(Some(&x.kind), &ours.type_masks),
                    meaning(Some(&y.kind), &theirs.type_masks),
                );
            }
        }
    }
    let constants = |t: &PrimitivesResult| -> BTreeMap<String, String> {
        t.constants
            .iter()
            .map(|k| {
                // Numbers compare by value: 0 and 0.0 are the same.
                let v = k
                    .value
                    .as_f64()
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| k.value.to_string());
                (k.name.clone(), v)
            })
            .collect()
    };
    let (a, b) = (constants(ours), constants(theirs));
    for name in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
        let show = |v: Option<&String>| v.cloned().unwrap_or("none".into());
        c.field(
            &format!("constant {name}"),
            "value",
            show(a.get(name)),
            show(b.get(name)),
        );
    }
    let (a, b): (BTreeSet<_>, BTreeSet<_>) = (
        ours.keywords.iter().collect(),
        theirs.keywords.iter().collect(),
    );
    for k in a.symmetric_difference(&b) {
        let has = |s: &BTreeSet<&String>| if s.contains(k) { "has it" } else { "doesn't" };
        c.differ(format!("keyword {k}"), has(&a), has(&b));
    }
    for name in theirs.type_masks.keys() {
        if !ours.type_masks.contains_key(name) {
            c.differ(format!("type mask {name}"), "doesn't name it", "names it");
        }
    }
    c.out
}

/// The differences left, each with its reason. Every one was looked at in the Dictionary and
/// in NetLogo 7.0.4's behavior ("behavior" is what NetLogo does with code compiled or
/// run in it). A `*` in a difference's name stands for any text.
const KNOWN: &[(&str, &[&str])] = &[
    (
        "NetLogo's `__` primitives, which the Dictionary doesn't document. The built-in table has \
         the two it does, the keyword __includes and __set-line-thickness, __check-syntax, \
         which two HubNet models of the Models Library use, and the four __hubnet- primitives \
         two others use.",
        &["__*"],
    ),
    (
        "In NetLogo's table, but NetLogo 7.0.4 doesn't compile it: \"Nothing named \
         netlogo-applet? has been defined.\" (behavior).",
        &["netlogo-applet? reporter"],
    ),
    (
        "In the Dictionary, and `set-plot-background-color red` compiles in NetLogo 7.0.4 \
         (behavior), but NetLogo's saved table doesn't list it.",
        &["set-plot-background-color command"],
    ),
    (
        "NetLogo's table counts the optional command block in the fewest inputs, but `(crt 5)`, \
         `(hatch 1)` and `(create-link-with turtle 1)` compile with one (behavior). The parser \
         doesn't use the fewest inputs.",
        &[
            "create-*minimum count",
            "crt command minimum count",
            "cro command minimum count",
            "hatch*minimum count",
            "sprout*minimum count",
        ],
    ),
    (
        "NetLogo says \"FOREACH expected at least 2 inputs\" when given none, but `(foreach [ -> \
         ])` and `(map [ -> 1 ])` compile and run (behavior), as the Version History says map \
         and foreach handle no lists. The parser doesn't use the fewest inputs.",
        &[
            "foreach command minimum count",
            "map reporter minimum count",
        ],
    ),
    (
        "The Dictionary says the elsereporter may be left out, and `(ifelse-value true [1])` \
         reports 1 (behavior). The parser doesn't use the fewest inputs.",
        &["ifelse-value reporter minimum count"],
    ),
    (
        "`(range)` compiles and fails only when run (behavior); the Dictionary's shortest form \
         has one input. The parser doesn't use the fewest inputs.",
        &["range reporter minimum count"],
    ),
    (
        "NetLogo's table says turtles only, but NetLogo compiles these in observer code and \
         says \"FACE is observer/turtle-only\" (behavior); the 7.0.4 Dictionary shows no \
         observer icon.",
        &[
            "face command agents",
            "facexy command agents",
            "move-to command agents",
        ],
    ),
    (
        "NetLogo's table gives these the agents of a block, but neither takes a block (the \
         Dictionary: two strings and an agent or agentset; an anonymous reporter and a list), \
         so nothing shows it.",
        &[
            "hubnet-clear-override command block agents",
            "hubnet-clear-override command introduces context",
            "sort-by reporter block agents",
            "sort-by reporter introduces context",
        ],
    ),
    (
        "NetLogo's table takes anything as the variable. The Dictionary says it is a variable's \
         name (a new one for let), and NetLogo's parser and this one both read it on their own, \
         so behavior doesn't show a type.",
        &["let command inputs", "set command inputs"],
    ),
    (
        "NetLogo's table says link agentset, but NetLogo's compiler names `breed` in link code \
         \"an agentset\" (behavior: `ask links [ file-open breed ]`), as the Dictionary does: \
         \"the agentset of all turtles or links of the same breed\".",
        &["link variable breed type"],
    ),
];

/// Whether a difference's name matches a name in `KNOWN`.
fn matches(pattern: &str, key: &str) -> bool {
    match pattern.split_once('*') {
        Some((start, end)) => {
            key.len() >= start.len() + end.len() && key.starts_with(start) && key.ends_with(end)
        }
        None => pattern == key,
    }
}

#[test]
fn entries_match_netlogo() {
    let Some(theirs) = saved() else {
        eprintln!(
            "skipped: entries_match_netlogo: the saved primitive table \
             (corpus/reference/conformance/primitives.json) isn't in this tree; it is never \
             published"
        );
        return;
    };
    let ours = builtin::table();
    let found = differences(&ours, &theirs);
    let mut unexplained = Vec::new();
    let mut reasons: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut used = BTreeSet::new();
    for d in &found {
        let why = KNOWN.iter().find_map(|(why, keys)| {
            let k = keys.iter().find(|k| matches(k, &d.key))?;
            used.insert(*k);
            Some(*why)
        });
        match why {
            Some(why) => reasons.entry(why).or_default().push(&d.detail),
            None => unexplained.push(&d.detail),
        }
    }
    let stale: Vec<&str> = KNOWN
        .iter()
        .flat_map(|(_, keys)| keys.iter().copied())
        .filter(|k| !used.contains(k))
        .collect();
    println!(
        "{} primitives and {} breed primitives here; {} and {} in NetLogo's table",
        ours.primitives.len(),
        ours.breed_primitives.len(),
        theirs.primitives.len(),
        theirs.breed_primitives.len()
    );
    println!("{} differences", found.len());
    for (why, details) in &reasons {
        println!("\n{why}");
        for d in details {
            println!("  {d}");
        }
    }
    if !unexplained.is_empty() {
        println!("\nNot explained:");
        for d in &unexplained {
            println!("  {d}");
        }
    }
    assert!(
        unexplained.is_empty(),
        "{} differences have no reason",
        unexplained.len()
    );
    assert!(stale.is_empty(), "no difference any more: {stale:?}");
}

/// What a parse says about some code: its tree, its errors and what each name refers to; and
/// its errors alone, each with the code it is about.
fn parse_report(lang: &Language, sources: &[String]) -> (String, Vec<String>) {
    let structure = logos_syntax::structure_of(sources.iter().map(String::as_str));
    let ctx = Context {
        language: lang,
        structure: &structure,
        interface_globals: &[],
    };
    let parse = logos_syntax::parse_with(&sources[0], &ctx);
    let errors = parse
        .parse
        .errors
        .iter()
        .map(|e| {
            let code = sources[0].get(e.span.clone()).unwrap_or("");
            format!("{} ({code:?})", e.message)
        })
        .collect();
    let report = format!(
        "{:#?}\n{:?}\n{:?}",
        parse.parse.syntax(),
        parse.parse.errors,
        parse.references
    );
    (report, errors)
}

/// A model's code and the files it includes.
fn model_sources(file: &Path) -> Option<Vec<String>> {
    let nlogox = logos_nlogox::Nlogox::parse(std::fs::read_to_string(file).ok()?).ok()?;
    let code = nlogox.code().ok()?;
    let mut sources = vec![code.clone()];
    for include in logos_syntax::structure_of([code.as_str()]).includes {
        let path = file.parent()?.join(include);
        sources.push(std::fs::read_to_string(path).unwrap_or_default());
    }
    Some(sources)
}

/// A model whose code parses differently with the two tables.
struct Differs {
    file: PathBuf,
    sources: Vec<String>,
    /// The errors only one table gives, or else the first line of the parse that differs.
    why: Vec<String>,
}

fn parse_differently(files: &[PathBuf], theirs: &PrimitivesResult) -> Vec<Differs> {
    let ours = builtin::language();
    let theirs = Arc::new(Language::from_table(theirs).unwrap());
    let mut out = Vec::new();
    for f in files {
        let Some(sources) = model_sources(f) else {
            continue;
        };
        let ((a, a_errors), (b, b_errors)) = (
            parse_report(&ours, &sources),
            parse_report(&theirs, &sources),
        );
        if a == b {
            continue;
        }
        let mut why: Vec<String> = a_errors
            .iter()
            .filter(|e| !b_errors.contains(e))
            .map(|e| format!("built-in only: {e}"))
            .chain(
                b_errors
                    .iter()
                    .filter(|e| !a_errors.contains(e))
                    .map(|e| format!("NetLogo only: {e}")),
            )
            .collect();
        if why.is_empty() {
            why.extend(
                a.lines()
                    .zip(b.lines())
                    .find(|(x, y)| x != y)
                    .map(|(x, y)| format!("built-in: {}; NetLogo: {}", x.trim(), y.trim())),
            );
        }
        out.push(Differs {
            file: f.clone(),
            sources,
            why,
        });
    }
    out
}

#[test]
fn models_parse_the_same() {
    let Some(theirs) = saved() else {
        eprintln!(
            "skipped: models_parse_the_same: the saved primitive table \
             (corpus/reference/conformance/primitives.json) isn't in this tree; it is never \
             published"
        );
        return;
    };
    let aa4 = corpus().join("own/aa4-combined/AA4-Combined.nlogox");
    let differ = parse_differently(&[aa4], &theirs);
    assert!(differ.is_empty(), "{:?}", differ.first().map(|d| &d.why));
}

fn nlogox_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            nlogox_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "nlogox") {
            out.push(p);
        }
    }
}

/// Every model in the Models Library parses as it does with NetLogo's table, but those that use
/// one of NetLogo's `__` primitives the built-in table leaves out (see `KNOWN`).
#[test]
#[ignore = "reads the Models Library from a NetLogo install"]
fn models_library_parses_the_same() {
    let Some(theirs) = saved() else {
        eprintln!(
            "skipped: models_library_parses_the_same: the saved primitive table \
             (corpus/reference/conformance/primitives.json) isn't in this tree; it is never \
             published"
        );
        return;
    };
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let mut files = Vec::new();
    nlogox_files(&home.join("models"), &mut files);
    files.sort();
    let ours = builtin::table();
    let left_out: Vec<&str> = theirs
        .primitives
        .iter()
        .map(|p| p.name.as_str())
        .filter(|n| n.starts_with("__") && !ours.primitives.iter().any(|q| q.name == *n))
        .collect();
    let differ = parse_differently(&files, &theirs);
    println!("{} models; {} parse differently", files.len(), differ.len());
    let mut unexplained = 0;
    for d in &differ {
        let code = d.sources.join("\n").to_lowercase();
        let uses: Vec<&str> = left_out
            .iter()
            .copied()
            .filter(|n| code.contains(n))
            .collect();
        println!("  {} (uses {})", d.file.display(), uses.join(", "));
        if uses.is_empty() {
            unexplained += 1;
            for w in &d.why {
                println!("    {w}");
            }
        }
    }
    assert_eq!(
        unexplained, 0,
        "models that parse differently for another reason"
    );
}
