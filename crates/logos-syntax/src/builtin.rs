//! Logos's own primitive table: what the parser and the native engine use when NetLogo
//! isn't installed. `builtin.txt` holds it, written from the NetLogo 7.0.4 Dictionary, with the
//! reasons for what the Dictionary doesn't say. [`table`] gives it in the shape of
//! `engine.primitives`, so [`Language::from_table`] reads it as it reads NetLogo's own. The
//! extensions' primitives are in `extensions.txt`, written the same way ([`extension_primitives`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use logos_protocol::{
    AgentVariables, ArgType, BreedKind, BreedPrimitiveInfo, ConstantInfo, PrimitiveInfo,
    PrimitiveKind, PrimitivesResult, VariableInfo,
};

use crate::Language;

const TEXT: &str = include_str!("builtin.txt");

/// The NetLogo version whose Dictionary the table is written from.
pub const NETLOGO_VERSION: &str = "NetLogo 7.0.4";

// The types' bit masks. The Dictionary names types but gives no numbers, so these are Logos's
// own: one bit for each type `builtin.txt` names, in alphabetical order of those names. The
// parser reads the masks it needs from `typeMasks` by name, so they need not be NetLogo's.
const BOOLEAN: u32 = 1 << 0;
const BOOLEAN_BLOCK: u32 = 1 << 1;
const CODE_BLOCK: u32 = 1 << 2;
const COMMAND: u32 = 1 << 3;
const COMMAND_BLOCK: u32 = 1 << 4;
const LINK: u32 = 1 << 5;
const LINKSET: u32 = 1 << 6;
const LIST: u32 = 1 << 7;
const NOBODY: u32 = 1 << 8;
const NUMBER: u32 = 1 << 9;
const NUMBER_BLOCK: u32 = 1 << 10;
/// A reporter block of any other value.
const OTHER_BLOCK: u32 = 1 << 11;
const PATCH: u32 = 1 << 12;
const PATCHSET: u32 = 1 << 13;
const REPORTER: u32 = 1 << 14;
const STRING: u32 = 1 << 15;
const SYMBOL: u32 = 1 << 16;
const TURTLE: u32 = 1 << 17;
const TURTLESET: u32 = 1 << 18;
const VARIABLE: u32 = 1 << 19;
const OPTIONAL: u32 = 1 << 20;
const REPEATABLE: u32 = 1 << 21;

const AGENT: u32 = TURTLE | PATCH | LINK;
const AGENTSET: u32 = TURTLESET | PATCHSET | LINKSET;
const REPORTER_BLOCK: u32 = BOOLEAN_BLOCK | NUMBER_BLOCK | OTHER_BLOCK;
const ANYTHING: u32 =
    NUMBER | BOOLEAN | STRING | LIST | AGENT | AGENTSET | NOBODY | COMMAND | REPORTER;
/// Any value but an anonymous procedure: what some extensions' inputs take (`extensions.txt`).
const VALUE: u32 = ANYTHING & !(COMMAND | REPORTER);

/// The type names `builtin.txt` uses.
const TYPES: [(&str, u32); 24] = [
    ("number", NUMBER),
    ("boolean", BOOLEAN),
    ("string", STRING),
    ("list", LIST),
    ("turtle", TURTLE),
    ("patch", PATCH),
    ("link", LINK),
    ("agent", AGENT),
    ("turtleset", TURTLESET),
    ("patchset", PATCHSET),
    ("linkset", LINKSET),
    ("agentset", AGENTSET),
    ("nobody", NOBODY),
    ("anything", ANYTHING),
    ("value", VALUE),
    ("command", COMMAND),
    ("reporter", REPORTER),
    ("[commands]", COMMAND_BLOCK),
    ("[reporter]", REPORTER_BLOCK),
    ("[boolean]", BOOLEAN_BLOCK),
    ("[number]", NUMBER_BLOCK),
    ("[code]", CODE_BLOCK),
    ("variable", VARIABLE),
    ("symbol", SYMBOL),
];

/// What NetLogo's compiler calls each type in its errors ("expected this input to be an agent
/// or number or string", "a number or TRUE/FALSE or string or list or NOBODY"), in the order
/// it lists them (behavior), so hover text reads the same with either table. A type made of
/// several is named by its parts, joined with "or"; an optional one ends in "(optional)", as
/// in "CRT expected 1 input, a number and a command block (optional)."
const NAMES: [(u32, &str); 22] = [
    (AGENT, "agent"),
    (NUMBER, "number"),
    (BOOLEAN, "TRUE/FALSE"),
    (STRING, "string"),
    (LIST, "list"),
    (AGENTSET, "agentset"),
    (TURTLESET, "turtle agentset"),
    (PATCHSET, "patch agentset"),
    (LINKSET, "link agentset"),
    (TURTLE, "turtle"),
    (PATCH, "patch"),
    (LINK, "link"),
    (NOBODY, "NOBODY"),
    (COMMAND, "anonymous command"),
    (REPORTER, "anonymous reporter"),
    (COMMAND_BLOCK, "command block"),
    (REPORTER_BLOCK, "reporter block"),
    (BOOLEAN_BLOCK, "TRUE/FALSE block"),
    (NUMBER_BLOCK, "number block"),
    (CODE_BLOCK, "code block"),
    (VARIABLE, "variable"),
    (SYMBOL, "symbol"),
];

// Precedences. The Programming Guide gives their order but no numbers; these keep its order,
// lowest first, with commands below every reporter (and who-are-not below `with`, from
// behavior: see `builtin.txt`).
const COMMAND_PRECEDENCE: i32 = 0;
const NORMAL_PRECEDENCE: i32 = 8;
const LEVELS: [(&str, i32); 11] = [
    ("ifelse-value", 1),
    ("logic", 2),
    ("equal", 3),
    ("compare", 4),
    ("sum", 5),
    ("product", 6),
    ("power", 7),
    ("normal", NORMAL_PRECEDENCE),
    ("of", 9),
    ("who-are-not", 10),
    ("with", 11),
];

/// The table, as `engine.primitives` would give it.
pub fn table() -> PrimitivesResult {
    parse(TEXT).unwrap_or_else(|e| panic!("builtin.txt: {e}"))
}

/// The primitives of the extensions Logos knows (the ones NetLogo 7.0.4 ships, the library
/// extensions the Models Library uses, `import-a` and `fetch`), written from their documentation
/// in the same format as `builtin.txt`: their names and syntax, so a model that uses them
/// reads without NetLogo. The saved NetLogo table they are tested against stays private.
const EXTENSIONS: &str = include_str!("extensions.txt");

/// The extensions' primitives, as `extensions.txt` writes them, each marked with the extension
/// its name starts with.
fn extension_rows() -> &'static [PrimitiveInfo] {
    static ROWS: OnceLock<Vec<PrimitiveInfo>> = OnceLock::new();
    ROWS.get_or_init(|| {
        let mut rows = Vec::new();
        for (n, raw) in EXTENSIONS.lines().enumerate() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() || line == "[primitives]" {
                continue;
            }
            let found =
                primitive(line).unwrap_or_else(|e| panic!("extensions.txt line {}: {e}", n + 1));
            for mut p in found {
                let (extension, _) = p.name.split_once(':').unwrap_or_else(|| {
                    panic!("extensions.txt line {}: {} has no extension", n + 1, p.name)
                });
                p.extension = Some(extension.to_owned());
                rows.push(p);
            }
        }
        rows
    })
}

/// The extensions whose primitives Logos's own table has ([`extension_primitives`]).
pub fn extension_names() -> BTreeSet<String> {
    extension_rows()
        .iter()
        .filter_map(|p| p.extension.clone())
        .collect()
}

/// The extensions' primitives, in this table's terms for types and precedences.
pub fn extension_primitives() -> Vec<PrimitiveInfo> {
    extension_rows().to_vec()
}

/// NetLogo's bit for each type in the masks its `engine.primitives` gives (its `typeMasks`),
/// and this table's bit for the same type.
const NETLOGO_TYPES: [(u32, u32); 22] = [
    (1, NUMBER),
    (2, BOOLEAN),
    (4, STRING),
    (8, LIST),
    (16, TURTLESET),
    (32, PATCHSET),
    (64, LINKSET),
    (128, NOBODY),
    (256, TURTLE),
    (512, PATCH),
    (1024, LINK),
    (2048, COMMAND),
    (4096, REPORTER),
    (8192, VARIABLE),
    (16384, COMMAND_BLOCK),
    (32768, BOOLEAN_BLOCK),
    (65536, NUMBER_BLOCK),
    (131072, OTHER_BLOCK),
    (262144, REPEATABLE),
    (524288, OPTIONAL),
    (1048576, CODE_BLOCK),
    (2097152, SYMBOL),
];

/// A mask in this table's bits, from NetLogo's (for comparing with a table NetLogo gave).
pub fn from_netlogo_mask(mask: u32) -> u32 {
    NETLOGO_TYPES
        .iter()
        .filter(|(netlogo, _)| mask & netlogo != 0)
        .fold(0, |m, (_, ours)| m | ours)
}

/// A precedence in this table's levels, from NetLogo's: NetLogo's put commands at 0 and the
/// levels from `ifelse-value` up at 3 to 13; this table's are the same levels from 1 to 11.
pub fn from_netlogo_precedence(p: i32) -> i32 {
    if p >= 3 { p - 2 } else { p }
}

/// A mask in NetLogo's bits, for a table NetLogo gave.
fn to_netlogo_mask(mask: u32) -> u32 {
    NETLOGO_TYPES
        .iter()
        .filter(|(_, ours)| mask & ours != 0)
        .fold(0, |m, (netlogo, _)| m | netlogo)
}

/// This table's precedences put commands at 0 and the levels from `ifelse-value` up at 1 to 11;
/// NetLogo's put the same levels at 3 to 13.
fn to_netlogo_precedence(p: i32) -> i32 {
    if p >= 1 { p + 2 } else { p }
}

/// The extensions' primitives with NetLogo's type bits and precedences, to add to a table
/// NetLogo gave.
fn netlogo_extension_primitives() -> Vec<PrimitiveInfo> {
    let mut rows = extension_primitives();
    for p in &mut rows {
        for t in p.args.iter_mut().chain(&mut p.left).chain(&mut p.returns) {
            t.mask = to_netlogo_mask(t.mask);
        }
        p.precedence = to_netlogo_precedence(p.precedence);
    }
    rows
}

/// A table with the primitives of each extension Logos knows ([`extension_names`]) that it
/// has none of added, in the table's own terms: as NetLogo gives them for a table NetLogo gave
/// (its type masks are NetLogo's), translated for this one's. A table NetLogo gave
/// with the extensions of its own folder still gets the library extensions' (`import-a`).
pub fn with_extensions(mut table: PrimitivesResult) -> PrimitivesResult {
    let has: BTreeSet<String> = table
        .primitives
        .iter()
        .filter_map(|p| p.extension.clone())
        .collect();
    // NetLogo's "number" is bit 1, this table's bit 512.
    let netlogos = table.type_masks.get("number") == Some(&1);
    let rows = if netlogos {
        netlogo_extension_primitives()
    } else {
        extension_primitives()
    };
    table.primitives.extend(
        rows.into_iter()
            .filter(|p| p.extension.as_ref().is_some_and(|e| !has.contains(e))),
    );
    table
}

/// The language from the table and the bundled extensions, built once.
pub fn language() -> Arc<Language> {
    static LANGUAGE: OnceLock<Arc<Language>> = OnceLock::new();
    LANGUAGE
        .get_or_init(|| {
            Arc::new(Language::from_table(&with_extensions(table())).expect("the built-in table"))
        })
        .clone()
}

fn type_masks() -> BTreeMap<String, i64> {
    let named = [
        ("number", NUMBER),
        ("boolean", BOOLEAN),
        ("string", STRING),
        ("list", LIST),
        ("turtle", TURTLE),
        ("patch", PATCH),
        ("link", LINK),
        ("agent", AGENT),
        ("turtleset", TURTLESET),
        ("patchset", PATCHSET),
        ("linkset", LINKSET),
        ("agentset", AGENTSET),
        ("nobody", NOBODY),
        ("command", COMMAND),
        ("reporter", REPORTER),
        ("reference", VARIABLE),
        ("commandBlock", COMMAND_BLOCK),
        ("reporterBlock", REPORTER_BLOCK),
        ("booleanBlock", BOOLEAN_BLOCK),
        ("numberBlock", NUMBER_BLOCK),
        ("otherBlock", OTHER_BLOCK),
        ("codeBlock", CODE_BLOCK),
        ("symbol", SYMBOL),
        ("repeatable", REPEATABLE),
        ("optional", OPTIONAL),
        ("wildcard", ANYTHING),
    ];
    let mut m: BTreeMap<String, i64> = named
        .iter()
        .map(|(n, v)| (n.to_string(), i64::from(*v)))
        .collect();
    m.insert("commandPrecedence".into(), COMMAND_PRECEDENCE.into());
    m.insert("normalPrecedence".into(), NORMAL_PRECEDENCE.into());
    m
}

/// A type's name, as NetLogo's compiler writes it.
fn type_name(mask: u32) -> String {
    let mut rest = mask & !(OPTIONAL | REPEATABLE);
    let mut name = if rest & ANYTHING == ANYTHING {
        "anything".to_owned()
    } else {
        let mut parts = Vec::new();
        for (bits, name) in NAMES {
            if rest & bits == bits && rest != 0 {
                parts.push(name);
                rest &= !bits;
            }
        }
        parts.join(" or ")
    };
    if mask & OPTIONAL != 0 {
        name.push_str(" (optional)");
    }
    name
}

fn arg_type(mask: u32) -> ArgType {
    ArgType {
        name: type_name(mask),
        mask,
    }
}

/// A type written as `builtin.txt` writes it: names joined with `|`, then `?` or `*`.
fn parse_type(word: &str) -> Result<u32, String> {
    let (word, flag) = if let Some(w) = word.strip_suffix('?') {
        (w, OPTIONAL)
    } else if let Some(w) = word.strip_suffix('*') {
        (w, REPEATABLE)
    } else {
        (word, 0)
    };
    let mut mask = flag;
    for part in word.split('|') {
        let (_, bits) = TYPES
            .iter()
            .find(|(n, _)| *n == part)
            .ok_or_else(|| format!("unknown type {part}"))?;
        mask |= bits;
    }
    Ok(mask)
}

fn is_option(word: &str) -> bool {
    word == "right" || word == "context" || word.contains(':')
}

fn agents(word: &str) -> Result<String, String> {
    let ok = word.len() == 4
        && word
            .chars()
            .zip("OTPL".chars())
            .all(|(c, a)| c == a || c == '-');
    if ok {
        Ok(word.to_owned())
    } else {
        Err(format!("{word} is not who can run a primitive"))
    }
}

/// One primitive's line: its names and their syntax.
fn primitive(line: &str) -> Result<Vec<PrimitiveInfo>, String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let k = words
        .iter()
        .position(|w| *w == "command" || *w == "reporter")
        .ok_or("no kind")?;
    if k == 0 {
        return Err("no name".into());
    }
    let kind = if words[k] == "command" {
        PrimitiveKind::Command
    } else {
        PrimitiveKind::Reporter
    };
    let agent_class = agents(words.get(k + 1).ok_or("no agents")?)?;
    let rest = &words[k + 2..];
    let mut i = 0;
    let (mut left, mut args, mut named) = (None, Vec::new(), false);
    while i < rest.len() && rest[i] != "->" && !is_option(rest[i]) {
        match rest[i] {
            "_" if !named => named = true,
            w if named => args.push(parse_type(w)?),
            w if left.is_none() => left = Some(parse_type(w)?),
            w => return Err(format!("{w}: one input before the primitive at most")),
        }
        i += 1;
    }
    if !named {
        return Err("no _ in the syntax".into());
    }
    let mut returns = None;
    if rest.get(i) == Some(&"->") {
        returns = Some(parse_type(rest.get(i + 1).ok_or("no result after ->")?)?);
        i += 2;
    }
    if (kind == PrimitiveKind::Reporter) != returns.is_some() {
        return Err("a reporter has a result and a command doesn't".into());
    }
    let mut precedence = match kind {
        PrimitiveKind::Command => COMMAND_PRECEDENCE,
        PrimitiveKind::Reporter => NORMAL_PRECEDENCE,
    };
    let (mut right, mut context, mut block) = (false, false, None);
    let (mut default, mut minimum) = (None, None);
    for option in &rest[i..] {
        let count = |v: &str| {
            v.parse::<u32>()
                .map_err(|_| format!("{option}: not a count"))
        };
        match option.split_once(':') {
            None if *option == "right" => right = true,
            None if *option == "context" => context = true,
            Some(("prec", level)) => {
                precedence = LEVELS
                    .iter()
                    .find(|(n, _)| *n == level)
                    .map(|(_, p)| *p)
                    .ok_or_else(|| format!("unknown precedence {level}"))?;
            }
            Some(("block", a)) if a == "?" => block = Some(a.to_owned()),
            Some(("block", a)) => block = Some(agents(a)?),
            Some(("default", n)) => default = Some(count(n)?),
            Some(("min", n)) => minimum = Some(count(n)?),
            _ => return Err(format!("unknown option {option}")),
        }
    }
    let optional = args.last().is_some_and(|t| t & OPTIONAL != 0);
    let default = default.unwrap_or(args.len() as u32);
    let minimum = minimum.unwrap_or(default - u32::from(optional));
    let info = |name: &str| PrimitiveInfo {
        name: name.to_owned(),
        kind,
        left: left.map(arg_type),
        args: args.iter().copied().map(arg_type).collect(),
        returns: returns.map(arg_type),
        default_arg_count: default,
        minimum_arg_count: minimum,
        variadic: args.iter().any(|t| t & REPEATABLE != 0),
        precedence,
        is_right_associative: right,
        agent_class: agent_class.clone(),
        block_agent_class: block.clone(),
        introduces_context: context || block.is_some(),
        can_be_concise: true,
        extension: None,
    };
    Ok(words[..k].iter().map(|n| info(n)).collect())
}

/// A constant's value, in the protocol's encoding.
fn constant(word: &str) -> Result<serde_json::Value, String> {
    match word {
        "true" => Ok(true.into()),
        "false" => Ok(false.into()),
        "nobody" => Ok(serde_json::json!({ "nobody": true })),
        n => n
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map(serde_json::Value::Number)
            .ok_or_else(|| format!("{n} is not a value")),
    }
}

fn parse(text: &str) -> Result<PrimitivesResult, String> {
    let mut t = PrimitivesResult {
        netlogo_version: NETLOGO_VERSION.into(),
        primitives: Vec::new(),
        agent_variables: AgentVariables::default(),
        constants: Vec::new(),
        keywords: Vec::new(),
        breed_primitives: Vec::new(),
        type_masks: type_masks(),
    };
    let mut section = "";
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']'))
            && !name.contains(' ')
        {
            section = name;
            continue;
        }
        let at = |e: String| format!("line {}: {e}", n + 1);
        match section {
            "primitives" => t.primitives.extend(primitive(line).map_err(at)?),
            "breeds" => {
                let (kind, rest) = line.split_once(' ').ok_or_else(|| at("no breed".into()))?;
                let kinds = match kind {
                    "turtle" => vec![BreedKind::Turtle],
                    "directed-link" => vec![BreedKind::DirectedLink],
                    "undirected-link" => vec![BreedKind::UndirectedLink],
                    "link" => vec![BreedKind::DirectedLink, BreedKind::UndirectedLink],
                    other => return Err(at(format!("{other} is not a kind of breed"))),
                };
                for p in primitive(rest).map_err(at)? {
                    for breed_kind in &kinds {
                        t.breed_primitives.push(BreedPrimitiveInfo {
                            primitive: p.clone(),
                            breed_kind: *breed_kind,
                        });
                    }
                }
            }
            "variables" => {
                let words: Vec<&str> = line.split_whitespace().collect();
                let [owner, name, kind] = words[..] else {
                    return Err(at("a variable is: owner name type".into()));
                };
                let v = VariableInfo {
                    name: name.to_owned(),
                    kind: arg_type(parse_type(kind).map_err(at)?),
                };
                let vars = &mut t.agent_variables;
                match owner {
                    "observer" => vars.observer.push(v),
                    "turtle" => vars.turtle.push(v),
                    "patch" => vars.patch.push(v),
                    "link" => vars.link.push(v),
                    other => return Err(at(format!("{other} is not an agent"))),
                }
            }
            "constants" => {
                let words: Vec<&str> = line.split_whitespace().collect();
                let [name, value] = words[..] else {
                    return Err(at("a constant is: name value".into()));
                };
                t.constants.push(ConstantInfo {
                    name: name.to_owned(),
                    value: constant(value).map_err(at)?,
                });
            }
            "keywords" => t
                .keywords
                .extend(line.split_whitespace().map(str::to_owned)),
            other => return Err(at(format!("unknown section [{other}]"))),
        }
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn the_table_reads() {
        let t = table();
        assert!(t.primitives.len() > 300, "{}", t.primitives.len());
        let mut seen = HashSet::new();
        for p in &t.primitives {
            assert!(
                seen.insert((p.name.clone(), p.kind == PrimitiveKind::Command)),
                "{} twice",
                p.name
            );
        }
        let lang = language();
        assert!(lang.commands.contains_key("fd") && lang.commands.contains_key("forward"));
        assert!(lang.reporters.contains_key("of") && lang.constants.contains("nobody"));
        assert_eq!(lang.turtle_variables[..3], ["who", "color", "heading"]);
        assert!(lang.is_keyword("to-report") && lang.is_keyword("wolves-own"));
    }

    #[test]
    fn types_are_named_as_netlogo_names_them() {
        let name = |w: &str| type_name(parse_type(w).unwrap());
        assert_eq!(name("boolean"), "TRUE/FALSE");
        assert_eq!(name("agent|agentset"), "agent or agentset");
        assert_eq!(name("number|string|agent"), "agent or number or string");
        assert_eq!(name("list|string"), "string or list");
        assert_eq!(name("turtle|turtleset"), "turtle agentset or turtle");
        assert_eq!(name("anything*"), "anything");
        assert_eq!(name("[boolean]"), "TRUE/FALSE block");
        assert_eq!(name("[commands]?"), "command block (optional)");
        assert_eq!(
            name("number|boolean|string|list|nobody"),
            "number or TRUE/FALSE or string or list or NOBODY"
        );
    }

    #[test]
    fn mistakes_are_reported() {
        let bad = |line: &str| primitive(line).unwrap_err();
        assert!(bad("fd command -T-- _ numbr").contains("unknown type numbr"));
        assert!(bad("fd command -X-- _ number").contains("who can run"));
        assert!(bad("abs reporter OTPL _ number").contains("has a result"));
        assert!(bad("of reporter OTPL list list _ list -> list").contains("one input before"));
    }

    #[test]
    fn code_parses_with_it() {
        let lang = language();
        let src =
            "to go\n  ask turtles with [ color = red ] [ fd 1 ]\n  show [ who ] of turtles\nend\n";
        let structure = crate::structure_of([src]);
        let ctx = crate::Context {
            language: &lang,
            structure: &structure,
            interface_globals: &[],
        };
        let parse = crate::parse_with(src, &ctx);
        assert!(parse.parse.errors.is_empty(), "{:?}", parse.parse.errors);
    }
}
