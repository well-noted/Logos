//! Logos's own table of the extensions' primitives (`logos_syntax::builtin::extension_primitives`,
//! written from the extensions' documentation in `src/extensions.txt`) compared with
//! NetLogo's, which was saved in `corpus/reference/extension-primitives.json`. The saved
//! table is not part of the shipped tree, so `rows_match_netlogo` does nothing where it
//! is missing.
//!
//! `rows_match_netlogo` compares the two primitive by primitive and prints every difference with
//! its reason; a difference that `KNOWN` doesn't list fails it, and so does a reason that no
//! longer has a difference.
//!
//! ```text
//! cargo test -p logos-syntax --test extensions -- --nocapture
//! ```
//!
//! Types are compared by their bits, translated from NetLogo's into the table's own
//! (`from_netlogo_mask`), and precedences by their levels (`from_netlogo_precedence`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use logos_protocol::{ArgType, PrimitiveInfo, PrimitivesResult};
use logos_syntax::{Context, Language, builtin};

/// NetLogo's rows, if this repository has them, in the table's own bits and levels.
fn saved() -> Option<Vec<PrimitiveInfo>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/reference/extension-primitives.json");
    let text = std::fs::read_to_string(path).ok()?;
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut rows: Vec<PrimitiveInfo> = serde_json::from_value(file["primitives"].clone()).unwrap();
    for p in &mut rows {
        for t in p.args.iter_mut().chain(&mut p.left).chain(&mut p.returns) {
            t.mask = builtin::from_netlogo_mask(t.mask);
        }
        p.precedence = builtin::from_netlogo_precedence(p.precedence);
    }
    Some(rows)
}

/// The table's bits for an optional input and a repeatable one (`builtin.rs`).
const OPTIONAL_OR_REPEATABLE: u32 = (1 << 20) | (1 << 21);

fn kinds(t: Option<&ArgType>) -> String {
    t.map_or("none".into(), |t| format!("{:#x}", t.mask))
}

/// What differs between two rows of one name: a field and both sides of it.
fn differences(name: &str, a: &PrimitiveInfo, b: &PrimitiveInfo) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut field = |what: &str, ours: String, theirs: String| {
        if ours != theirs {
            out.push((
                format!("{name} {what}"),
                format!("{name} {what}: Logos {ours}; NetLogo {theirs}"),
            ));
        }
    };
    let inputs = |p: &PrimitiveInfo| {
        p.args
            .iter()
            .map(|t| kinds(Some(t)))
            .collect::<Vec<_>>()
            .join(" ")
    };
    field("kind", format!("{:?}", a.kind), format!("{:?}", b.kind));
    field("left", kinds(a.left.as_ref()), kinds(b.left.as_ref()));
    field("inputs", inputs(a), inputs(b));
    field(
        "result",
        kinds(a.returns.as_ref()),
        kinds(b.returns.as_ref()),
    );
    field(
        "default count",
        a.default_arg_count.to_string(),
        b.default_arg_count.to_string(),
    );
    // NetLogo's record has the number of inputs as the minimum of every extension primitive with
    // an optional or repeatable one, and its compiler takes fewer (`(csv:from-row)` compiles):
    // the table says what compiles, so those counts aren't compared.
    if !a.args.iter().any(|t| t.mask & OPTIONAL_OR_REPEATABLE != 0) {
        field(
            "minimum count",
            a.minimum_arg_count.to_string(),
            b.minimum_arg_count.to_string(),
        );
    }
    field("variadic", a.variadic.to_string(), b.variadic.to_string());
    field(
        "precedence",
        a.precedence.to_string(),
        b.precedence.to_string(),
    );
    field(
        "right associative",
        a.is_right_associative.to_string(),
        b.is_right_associative.to_string(),
    );
    field("agents", a.agent_class.clone(), b.agent_class.clone());
    field(
        "block agents",
        format!("{:?}", a.block_agent_class),
        format!("{:?}", b.block_agent_class),
    );
    field(
        "introduces context",
        a.introduces_context.to_string(),
        b.introduces_context.to_string(),
    );
    out
}

/// The differences Logos's table has on purpose, each with its reason: the names of the
/// differences (a primitive's name and a field, `*` for any run of characters).
const KNOWN: &[(&str, &[&str])] = &[
    (
        "`fetch` isn't installed on the computer where NetLogo's table was saved, so the saved table has none of it; its rows are written from its README",
        &[
            "fetch:file presence",
            "fetch:file-async presence",
            "fetch:url presence",
            "fetch:url-async presence",
            "fetch:user-file presence",
            "fetch:user-file-async presence",
        ],
    ),
    (
        "`landscape` is Logos's own extension (docs/landscape-design.md): NetLogo has none; its rows are written from landscape/primitives.toml",
        &["landscape:* presence"],
    ),
    (
        "five `llm:` primitives are Logos's own additions to NetLogo's LLM extension, which has no embeddings (docs/llm-embeddings.md)",
        &[
            "llm:embed presence",
            "llm:embed-all presence",
            "llm:set-embedding-model presence",
            "llm:cosine presence",
            "llm:nearest presence",
        ],
    ),
    (
        "`llm` isn't in the saved table either: NetLogo 7.0.4 doesn't ship it, and it was installed after the table was saved; its rows are written from its API reference and checked by compiling",
        &[
            "llm:active presence",
            "llm:chat presence",
            "llm:chat-all presence",
            "llm:chat-async presence",
            "llm:chat-json presence",
            "llm:chat-with-schema presence",
            "llm:chat-with-template presence",
            "llm:chat-with-thinking presence",
            "llm:choose presence",
            "llm:clear-history presence",
            "llm:compile-error presence",
            "llm:config presence",
            "llm:decide presence",
            "llm:decide-all presence",
            "llm:get presence",
            "llm:history presence",
            "llm:list-models presence",
            "llm:load-config presence",
            "llm:load-profile presence",
            "llm:profile presence",
            "llm:profiles presence",
            "llm:provider-help presence",
            "llm:provider-status presence",
            "llm:providers presence",
            "llm:providers-all presence",
            "llm:set-api-key presence",
            "llm:set-history presence",
            "llm:set-model presence",
            "llm:set-provider presence",
            "llm:set-reasoning-effort presence",
            "llm:set-thinking presence",
            "llm:set-thinking-budget presence",
            "llm:usage presence",
            "llm:usage-total presence",
            "llm:use-profile presence",
        ],
    ),
    (
        "NetLogo's record of a reporter that takes no block still has a block's agents and a context for it; the table has none",
        &[
            "view2.5d:get-observer-xy-focus block agents",
            "view2.5d:get-observer-xy-focus introduces context",
        ],
    ),
    (
        "`multiplex` is Logos's own extension (`multiplex/primitives.toml`), which no NetLogo has",
        &["multiplex:* presence"],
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
fn rows_match_netlogo() {
    let Some(theirs) = saved() else {
        eprintln!(
            "skipped: rows_match_netlogo: the saved extension table \
             (corpus/reference/extension-primitives.json) isn't in this tree; it is never \
             published"
        );
        return;
    };
    let ours = builtin::extension_primitives();
    let by_name = |rows: &[PrimitiveInfo]| -> BTreeMap<String, PrimitiveInfo> {
        rows.iter().map(|p| (p.name.clone(), p.clone())).collect()
    };
    let (ours, theirs) = (by_name(&ours), by_name(&theirs));
    let mut found: Vec<(String, String)> = Vec::new();
    for name in ours.keys().chain(theirs.keys()).collect::<BTreeSet<_>>() {
        match (ours.get(name), theirs.get(name)) {
            (Some(a), Some(b)) => found.extend(differences(name, a, b)),
            (Some(_), None) => found.push((
                format!("{name} presence"),
                format!("{name}: Logos has it; NetLogo's table doesn't"),
            )),
            (None, _) => found.push((
                format!("{name} presence"),
                format!("{name}: Logos doesn't have it; NetLogo's table does"),
            )),
        }
    }
    let mut unexplained = Vec::new();
    let mut reasons: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut used = BTreeSet::new();
    for (key, detail) in &found {
        let why = KNOWN.iter().find_map(|(why, keys)| {
            let k = keys.iter().find(|k| matches(k, key))?;
            used.insert(*k);
            Some(*why)
        });
        match why {
            Some(why) => reasons.entry(why).or_default().push(detail),
            None => unexplained.push(detail),
        }
    }
    let stale: Vec<&str> = KNOWN
        .iter()
        .flat_map(|(_, keys)| keys.iter().copied())
        .filter(|k| !used.contains(k))
        .collect();
    println!(
        "{} primitives here; {} in NetLogo's table; {} differences",
        ours.len(),
        theirs.len(),
        found.len()
    );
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

#[test]
fn the_extensions_table_reads() {
    let rows = builtin::extension_primitives();
    let mut seen = BTreeSet::new();
    for p in &rows {
        assert!(seen.insert(p.name.clone()), "{} twice", p.name);
        let prefix = p.name.split(':').next().unwrap();
        assert_eq!(p.extension.as_deref(), Some(prefix), "{}", p.name);
    }
    let names = builtin::extension_names();
    for e in [
        "array",
        "arduino",
        "bitmap",
        "csv",
        "fetch",
        "gis",
        "gogo",
        "import-a",
        "landscape",
        "llm",
        "ls",
        "matrix",
        "multiplex",
        "nw",
        "palette",
        "profiler",
        "py",
        "resource",
        "rnd",
        "sample",
        "sample-scala",
        "sound",
        "sr",
        "table",
        "time",
        "vid",
        "view2.5d",
    ] {
        assert!(names.contains(e), "{e}");
    }
    assert_eq!(names.len(), 27, "{names:?}");
}

/// NetLogo's own table with the extensions' rows as NetLogo's table gave them (not translated),
/// from the two saved tables.
fn netlogos_table() -> Option<PrimitivesResult> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/reference");
    let core = std::fs::read_to_string(root.join("conformance/primitives.json")).ok()?;
    let core: serde_json::Value = serde_json::from_str(&core).unwrap();
    let mut table: PrimitivesResult = serde_json::from_value(core["primitives"].clone()).unwrap();
    let ext = std::fs::read_to_string(root.join("extension-primitives.json")).ok()?;
    let ext: serde_json::Value = serde_json::from_str(&ext).unwrap();
    let rows: Vec<PrimitiveInfo> = serde_json::from_value(ext["primitives"].clone()).unwrap();
    table.primitives.extend(rows);
    Some(table)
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

/// A parse as a string: the tree, the errors and what each name refers to.
fn parse_report(lang: &Language, code: &str) -> String {
    let structure = logos_syntax::structure_of([code]);
    let ctx = Context {
        language: lang,
        structure: &structure,
        interface_globals: &[],
    };
    let parse = logos_syntax::parse_with(code, &ctx);
    format!(
        "{:#?}
{:?}
{:?}",
        parse.parse.syntax(),
        parse.parse.errors,
        parse.references
    )
}

/// Every Models Library model that uses an extension parses as it does with NetLogo's rows for
/// the extensions in place of Logos's.
#[test]
#[ignore = "reads the Models Library from a NetLogo install"]
fn extension_models_parse_the_same() {
    let Some(table) = netlogos_table() else {
        eprintln!(
            "skipped: extension_models_parse_the_same: the saved primitive tables              (corpus/reference) aren't in this tree; they are never published"
        );
        return;
    };
    let theirs = Language::from_table(&table).unwrap();
    let ours = builtin::language();
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let mut files = Vec::new();
    nlogox_files(&home.join("models"), &mut files);
    files.sort();
    let (mut checked, mut differ) = (0, Vec::new());
    for f in &files {
        let Some(code) = std::fs::read_to_string(f)
            .ok()
            .and_then(|t| logos_nlogox::Nlogox::parse(t).ok())
            .and_then(|n| n.code().ok())
        else {
            continue;
        };
        if !code.to_lowercase().contains("extensions [") {
            continue;
        }
        checked += 1;
        if parse_report(&ours, &code) != parse_report(&theirs, &code) {
            differ.push(f.display().to_string());
        }
    }
    println!(
        "{checked} models use extensions; {} parse differently",
        differ.len()
    );
    for f in &differ {
        println!("  {f}");
    }
    assert!(checked > 50, "{checked} models use extensions");
    assert!(
        differ.is_empty(),
        "{} models parse differently",
        differ.len()
    );
}
