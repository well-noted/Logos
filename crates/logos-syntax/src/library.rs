//! Shared plain-NetLogo libraries that Logos recognizes by hash and runs natively where bit
//! equality with NetLogo 7.0.4 is proven.
//!
//! A model includes a library as ordinary NetLogo (`__includes [ "lib/landscape.nls" ]`) and
//! carries nothing else, so NetLogo runs it as written. The native engine hashes each included
//! source with the normalization of [`crate::native`] (each line `trim_end`, joined with `\n`,
//! SHA-256) and looks the hash up in a [`Registry`] shipped with the engine. [`view`] is what the
//! engine compiles: in a recognized source, each procedure that has a `conformance` record, and
//! whose whole group has records, becomes a one-line stub that calls the hidden `__` primitive
//! (`to-report ls-hillshade [ z ] report __hillshade-grid z end`). The removed lines become
//! spaces, so every line and every offset outside the stub is where the file has it. A source
//! with another hash, or one a library's procedures appear in but whose text was edited, is not
//! trusted: it runs as written. The file itself is never rewritten.
//!
//! Hidden `__` names are accepted only in text the engine rewrote ([`reserved_uses`] finds them
//! in a model's own text so the compile can refuse it). The shipped registry is empty: no model
//! changes until an entry names a hash a model includes.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::OnceLock;

use sha2::{Digest, Sha256};

use crate::{SyntaxKind, ast::SourceFile, lexer};

/// Hidden primitives that exist (or are reserved) whether or not a registry entry names them.
/// A name here is refused in a model's own text.
pub const RESERVED: &[&str] = &[];

const SHIPPED: &str = include_str!("../data/libraries.toml");

/// The SHA-256 of a source's normalized text, lower-case hex: each line `trim_end`, joined with
/// `\n` (the same as `native.rs`'s block hash, so a CRLF copy or one with trailing spaces hashes
/// equal).
pub fn hash_text(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    Sha256::digest(lines.join("\n").as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A registry entry for one procedure of a library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcedureEntry {
    /// The procedure's name as the file writes it (matched without regard to case).
    pub name: String,
    /// The hidden primitive: the stub calls `__<native>`.
    pub native: String,
    /// The swap unit; a procedure with no group is its own.
    pub group: Option<String>,
    /// The record of the NetLogo 7.0.4 run that proved bit equality; without it the procedure
    /// runs as written.
    pub conformance: Option<String>,
    /// The arguments the stub passes, when they are not the procedure's own.
    pub call: Option<String>,
}

impl ProcedureEntry {
    fn group_key(&self) -> String {
        self.group
            .clone()
            .unwrap_or_else(|| self.name.to_ascii_lowercase())
    }

    fn hidden(&self) -> String {
        hidden_name(&self.native)
    }
}

/// `native` as the hidden primitive's name: `__native`.
pub fn hidden_name(native: &str) -> String {
    if native.starts_with("__") {
        native.to_owned()
    } else {
        format!("__{native}")
    }
}

/// One version of one library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryEntry {
    pub name: String,
    pub version: String,
    /// The normalized text's hash, lower-case hex.
    pub sha256: String,
    pub procedures: Vec<ProcedureEntry>,
}

/// The libraries Logos knows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Registry {
    pub libraries: Vec<LibraryEntry>,
}

impl Registry {
    /// The registry the engine ships (`data/libraries.toml`).
    pub fn shipped() -> &'static Registry {
        static SHIPPED_REGISTRY: OnceLock<Registry> = OnceLock::new();
        SHIPPED_REGISTRY.get_or_init(|| {
            Registry::parse(SHIPPED).expect("the shipped library registry is well formed")
        })
    }

    pub fn is_empty(&self) -> bool {
        self.libraries.is_empty()
    }

    /// A registry from TOML text: `[[library]]` with `name`, `version`, `sha256`, and
    /// `[[library.procedure]]` with `name`, `native`, and optionally `group`, `conformance`
    /// and `call`.
    pub fn parse(text: &str) -> Result<Registry, String> {
        let table: toml::Table = text.parse().map_err(|e| format!("library registry: {e}"))?;
        let mut libraries = Vec::new();
        let Some(list) = table.get("library") else {
            return Ok(Registry { libraries });
        };
        let list = list
            .as_array()
            .ok_or("library registry: `library` is not a list of tables")?;
        for item in list {
            let t = item
                .as_table()
                .ok_or("library registry: a library is not a table")?;
            let field = |k: &str| -> Result<String, String> {
                t.get(k)
                    .and_then(toml::Value::as_str)
                    .map(str::to_owned)
                    .ok_or_else(|| format!("library registry: a library has no `{k}`"))
            };
            let sha256 = field("sha256")?.to_ascii_lowercase();
            if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("library registry: `sha256` is not 64 hex digits".into());
            }
            let mut procedures = Vec::new();
            if let Some(ps) = t.get("procedure") {
                for p in ps
                    .as_array()
                    .ok_or("library registry: `procedure` is not a list of tables")?
                {
                    let p = p
                        .as_table()
                        .ok_or("library registry: a procedure is not a table")?;
                    let get = |k: &str| p.get(k).and_then(toml::Value::as_str).map(str::to_owned);
                    let need = |k: &str| {
                        get(k).ok_or_else(|| format!("library registry: a procedure has no `{k}`"))
                    };
                    procedures.push(ProcedureEntry {
                        name: need("name")?,
                        native: need("native")?,
                        group: get("group"),
                        conformance: get("conformance").filter(|c| !c.trim().is_empty()),
                        call: get("call"),
                    });
                }
            }
            libraries.push(LibraryEntry {
                name: field("name")?,
                version: field("version")?,
                sha256,
                procedures,
            });
        }
        Ok(Registry { libraries })
    }

    fn hidden_names(&self) -> Vec<String> {
        let mut v: Vec<String> = RESERVED.iter().map(|s| hidden_name(s)).collect();
        for l in &self.libraries {
            v.extend(l.procedures.iter().map(ProcedureEntry::hidden));
        }
        v
    }
}

/// What [`view`] found in one source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Which source: 0 is the code tab, then the `__includes` files in order.
    pub source: usize,
    pub library: String,
    pub version: String,
    /// Whether the text is the registered one. When it is not, nothing swaps.
    pub trusted: bool,
    /// The procedures that run natively.
    pub swapped: Vec<String>,
    /// The procedures that run as written, each with why.
    pub kept: Vec<(String, String)>,
}

impl Note {
    /// One line for the console or the Info note; `place` names the source.
    pub fn message(&self, place: &str) -> String {
        let head = format!("Library {} {} in {place}", self.library, self.version);
        if !self.trusted {
            return format!(
                "{head} was edited after it was registered (its hash differs), so it runs as written."
            );
        }
        let mut s = format!("{head} recognized");
        if self.swapped.is_empty() {
            s.push_str(": no procedure has a proven native version, so it runs as written");
        } else {
            s.push_str(&format!(": {} swapped", self.swapped.join(", ")));
        }
        if !self.kept.is_empty() {
            let kept: Vec<String> = self
                .kept
                .iter()
                .map(|(n, why)| format!("{n} runs the library ({why})"))
                .collect();
            s.push_str(&format!("; {}", kept.join("; ")));
        }
        s.push('.');
        s
    }
}

/// The sources the native engine compiles, and what became of each library.
#[derive(Debug, Clone)]
pub struct View<'a> {
    pub code: Vec<Cow<'a, str>>,
    pub notes: Vec<Note>,
}

/// A line with each UTF-16 unit of it replaced by a space.
fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// `tokens` as one line at the start of `span`, in place of `span`'s text: the span keeps its
/// line breaks, and the stub's length beyond the first line is taken from the blank lines that
/// follow, so the span is as long as it was and every line and offset after it is where it was.
/// `None` when the stub is longer than the span's text.
fn lay_out(span: &str, tokens: &[String]) -> Option<String> {
    let stub = tokens.join(" ");
    let mut out = String::with_capacity(span.len());
    let mut owed = 0;
    for (i, seg) in span.split_inclusive('\n').enumerate() {
        let content = seg.trim_end_matches(['\n', '\r']);
        let cap = units(content);
        if i == 0 {
            let len = units(&stub);
            out.push_str(&stub);
            out.push_str(&" ".repeat(cap.saturating_sub(len)));
            owed = len.saturating_sub(cap);
        } else {
            let take = owed.min(cap);
            owed -= take;
            out.push_str(&" ".repeat(cap - take));
        }
        out.push_str(&seg[content.len()..]);
    }
    (owed == 0).then_some(out)
}

struct Found {
    span: Range<usize>,
    reporter: bool,
    keyword: String,
    name: String,
    params: Vec<String>,
}

fn procedures_of(source: &str) -> Vec<Found> {
    let parse = crate::parse(source);
    let Some(file) = SourceFile::cast(parse.syntax()) else {
        return Vec::new();
    };
    file.procedures()
        .filter(|p| p.has_end())
        .filter_map(|p| {
            let name = p.name()?;
            let span = p.span();
            let keyword = source[span.clone()]
                .split_whitespace()
                .next()
                .unwrap_or("to")
                .to_owned();
            Some(Found {
                reporter: p.is_reporter(),
                keyword,
                name: name.text().to_owned(),
                params: p.params().iter().map(|t| t.text().to_owned()).collect(),
                span,
            })
        })
        .collect()
}

/// The stub text for one procedure laid over its lines, or why it can't be.
fn stub(source: &str, f: &Found, e: &ProcedureEntry) -> Result<String, String> {
    let mut tokens = vec![f.keyword.clone(), f.name.clone()];
    if !f.params.is_empty() {
        tokens.push("[".into());
        tokens.extend(f.params.iter().cloned());
        tokens.push("]".into());
    }
    if f.reporter {
        tokens.push("report".into());
    }
    tokens.push(e.hidden());
    match &e.call {
        Some(call) => tokens.extend(call.split_whitespace().map(str::to_owned)),
        None => tokens.extend(f.params.iter().cloned()),
    }
    tokens.push("end".into());
    lay_out(&source[f.span.clone()], &tokens)
        .ok_or_else(|| "its stub is longer than the procedure".to_owned())
}

/// The sources with each recognized library's proven procedures swapped for their stubs. With an
/// empty registry, or a model that includes no registered library, every source comes back as it
/// is and there is nothing to report.
pub fn view<'a>(sources: &[&'a str], registry: &Registry) -> View<'a> {
    let mut code: Vec<Cow<'a, str>> = sources.iter().map(|s| Cow::Borrowed(*s)).collect();
    let mut notes = Vec::new();
    if registry.is_empty() {
        return View { code, notes };
    }
    for (index, source) in sources.iter().enumerate().skip(1) {
        let hash = hash_text(source);
        let found = procedures_of(source);
        let has = |name: &str| found.iter().any(|f| f.name.eq_ignore_ascii_case(name));
        if let Some(lib) = registry.libraries.iter().find(|l| l.sha256 == hash) {
            let (text, note) = swap(source, &found, lib, index);
            if !note.swapped.is_empty() {
                code[index] = Cow::Owned(text);
            }
            notes.push(note);
        } else if let Some(lib) = registry
            .libraries
            .iter()
            .find(|l| l.procedures.iter().any(|p| has(&p.name)))
        {
            notes.push(Note {
                source: index,
                library: lib.name.clone(),
                version: lib.version.clone(),
                trusted: false,
                swapped: Vec::new(),
                kept: Vec::new(),
            });
        }
    }
    View { code, notes }
}

fn swap(source: &str, found: &[Found], lib: &LibraryEntry, index: usize) -> (String, Note) {
    // A group swaps only when every one of its procedures is in the file, has a record, and
    // has a stub that fits.
    let mut groups: BTreeMap<String, Vec<&ProcedureEntry>> = BTreeMap::new();
    for p in &lib.procedures {
        groups.entry(p.group_key()).or_default().push(p);
    }
    let find = |name: &str| found.iter().find(|f| f.name.eq_ignore_ascii_case(name));
    let mut replacements: Vec<(Range<usize>, String)> = Vec::new();
    let mut swapped = Vec::new();
    let mut kept = Vec::new();
    for (group, members) in &groups {
        let mut parts = Vec::new();
        let mut blocked: Option<String> = None;
        for p in members {
            let reason = if p.conformance.is_none() {
                Some("no proof of equal bits".to_owned())
            } else {
                None
            };
            let Some(f) = find(&p.name) else {
                blocked = blocked.or(Some(format!("{} is not in the file", p.name)));
                continue;
            };
            match (reason, stub(source, f, p)) {
                (None, Ok(text)) => parts.push((f.span.clone(), text, p.name.clone())),
                (Some(r), _) => blocked = blocked.or(Some(r)),
                (None, Err(r)) => blocked = blocked.or(Some(r)),
            }
        }
        if blocked.is_none() && parts.len() == members.len() {
            for (span, text, name) in parts {
                replacements.push((span, text));
                swapped.push(name);
            }
        } else {
            let why = blocked.unwrap_or_default();
            for p in members {
                let own = if p.conformance.is_none() {
                    why.clone()
                } else if members.len() > 1 {
                    format!("its group {group} is not all proven: {why}")
                } else {
                    why.clone()
                };
                kept.push((p.name.clone(), own));
            }
        }
    }
    replacements.sort_by_key(|(span, _)| span.start);
    let mut out = String::with_capacity(source.len());
    let mut at = 0;
    for (span, text) in &replacements {
        out.push_str(&source[at..span.start]);
        out.push_str(text);
        at = span.end;
    }
    out.push_str(&source[at..]);
    (
        out,
        Note {
            source: index,
            library: lib.name.clone(),
            version: lib.version.clone(),
            trusted: true,
            swapped,
            kept,
        },
    )
}

/// Each use of a hidden library primitive (`__hillshade-grid`) in a model's own text, as the
/// source's index, the name's byte range and the name. A model may not use one: NetLogo has no
/// such primitive, so the model would not open there. Run it on the sources as the user wrote
/// them, before [`view`].
pub fn reserved_uses(sources: &[&str], registry: &Registry) -> Vec<(usize, Range<usize>, String)> {
    let hidden = registry.hidden_names();
    let mut out = Vec::new();
    if hidden.is_empty() {
        return out;
    }
    for (index, source) in sources.iter().enumerate() {
        if !source.contains("__") {
            continue;
        }
        let (tokens, _) = lexer::lex(source);
        for t in tokens {
            if t.kind == SyntaxKind::IDENT {
                let text = &source[t.span.clone()];
                if hidden.iter().any(|h| h.eq_ignore_ascii_case(text)) {
                    out.push((index, t.span, text.to_owned()));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIB: &str = "\
; fake library
to-report fake-double [ x ]
  ; the plain code
  report x * 2
end

to-report fake-triple [ x ]
  ; multiply by three, the long way round
  report x * 3
end

to fake-note
  print \"hello\"
end
";

    fn registry(procs: &str) -> Registry {
        Registry::parse(&format!(
            "[[library]]\nname = \"fake\"\nversion = \"1.0.0\"\nsha256 = \"{}\"\n{procs}",
            hash_text(LIB)
        ))
        .unwrap()
    }

    fn proc_entry(name: &str, group: &str, proven: bool) -> String {
        let conf = if proven { "conformance = \"r1\"\n" } else { "" };
        format!(
            "[[library.procedure]]\nname = \"{name}\"\nnative = \"{name}-grid\"\ngroup = \"{group}\"\n{conf}"
        )
    }

    #[test]
    fn shipped_registry_is_empty() {
        assert!(Registry::shipped().is_empty());
    }

    #[test]
    fn empty_registry_changes_nothing() {
        let v = view(&["globals [ a ]", LIB], &Registry::default());
        assert!(v.code.iter().all(|c| matches!(c, Cow::Borrowed(_))));
        assert!(v.notes.is_empty());
        let v = view(&["globals [ a ]", LIB], Registry::shipped());
        assert!(v.code.iter().all(|c| matches!(c, Cow::Borrowed(_))));
        assert!(v.notes.is_empty());
    }

    #[test]
    fn hash_matches_the_native_block_hash() {
        let inner = "; a  \r\nset x 1\t\n";
        let b = crate::native::block("landscape", "", inner);
        let hash_line = b.lines().nth(1).unwrap().strip_prefix("; sha256 ").unwrap();
        let body: Vec<&str> = b
            .lines()
            .skip(2)
            .take_while(|l| !l.contains("@logos:end"))
            .collect();
        assert_eq!(hash_line, hash_text(&body.join("\n")));
    }

    #[test]
    fn crlf_and_trailing_spaces_hash_equal() {
        let crlf = LIB.replace('\n', "\r\n");
        let spaced = LIB.replace('\n', "   \n");
        assert_eq!(hash_text(LIB), hash_text(&crlf));
        assert_eq!(hash_text(LIB), hash_text(&spaced));
        let r = registry(&proc_entry("fake-double", "g", true));
        for copy in [&crlf, &spaced] {
            let v = view(&["", copy], &r);
            assert!(v.notes[0].trusted);
            assert_eq!(v.notes[0].swapped, ["fake-double"]);
        }
    }

    #[test]
    fn an_edited_file_is_not_trusted() {
        let r = registry(&proc_entry("fake-double", "g", true));
        let edited = LIB.replace("x * 2", "x * 2 + 0");
        let v = view(&["", &edited], &r);
        assert_eq!(v.code[1], edited);
        assert!(!v.notes[0].trusted);
        assert!(v.notes[0].swapped.is_empty());
        assert!(v.notes[0].message("lib.nls").contains("edited"));
        // A file with no procedure of any library is no library at all.
        let other = view(&["", "to foo end"], &r);
        assert!(other.notes.is_empty());
    }

    #[test]
    fn one_proven_procedure_swaps_and_positions_stay() {
        let r = registry(&format!(
            "{}{}",
            proc_entry("fake-double", "a", true),
            proc_entry("fake-triple", "b", false)
        ));
        let v = view(&["", LIB], &r);
        let out = v.code[1].as_ref();
        assert_eq!(out.len(), LIB.len());
        assert_eq!(out.lines().count(), LIB.lines().count());
        let double = out.lines().nth(1).unwrap();
        assert!(
            double.starts_with("to-report fake-double [ x ] report __fake-double-grid x end"),
            "{double:?}"
        );
        // The rest of the procedure is blank, and the line after it starts where it did.
        for n in [2, 3, 4] {
            assert!(out.lines().nth(n).unwrap().trim().is_empty());
        }
        let offset = |t: &str| t.find("to-report fake-triple").unwrap();
        assert_eq!(offset(LIB), offset(out));
        let (orig, new): (Vec<&str>, Vec<&str>) = (LIB.lines().collect(), out.lines().collect());
        for n in 5..orig.len() {
            assert_eq!(orig[n], new[n]);
        }
        assert_eq!(v.notes[0].swapped, ["fake-double"]);
        assert_eq!(v.notes[0].kept.len(), 1);
        let msg = v.notes[0].message("lib.nls");
        assert!(msg.contains("fake-double swapped"), "{msg}");
        assert!(msg.contains("fake-triple runs the library"), "{msg}");
    }

    #[test]
    fn a_group_swaps_all_or_nothing() {
        let r = registry(&format!(
            "{}{}",
            proc_entry("fake-double", "g", true),
            proc_entry("fake-triple", "g", false)
        ));
        let v = view(&["", LIB], &r);
        assert_eq!(v.code[1], LIB);
        assert!(v.notes[0].swapped.is_empty());
        assert!(v.notes[0].kept.iter().any(|(n, _)| n == "fake-double"));
        let both = registry(&format!(
            "{}{}",
            proc_entry("fake-double", "g", true),
            proc_entry("fake-triple", "g", true)
        ));
        let v = view(&["", LIB], &both);
        assert_eq!(v.notes[0].swapped.len(), 2);
        // A procedure the registry names but the file lacks blocks its group.
        let missing = registry(&format!(
            "{}{}",
            proc_entry("fake-double", "g", true),
            proc_entry("fake-absent", "g", true)
        ));
        let v = view(&["", LIB], &missing);
        assert_eq!(v.code[1], LIB);
    }

    #[test]
    fn a_command_procedure_and_custom_call() {
        let r = registry(
            "[[library.procedure]]\nname = \"fake-note\"\nnative = \"note\"\nconformance = \"r\"\ncall = \"1 2\"\n",
        );
        let v = view(&["", LIB], &r);
        assert!(v.code[1].contains("to fake-note __note 1 2 end"));
    }

    #[test]
    fn hidden_names_are_refused_in_user_text() {
        let r = registry(&proc_entry("fake-double", "g", true));
        let uses = reserved_uses(&["to go let a __fake-double-grid 1 end"], &r);
        assert_eq!(uses.len(), 1);
        assert_eq!(uses[0].2, "__fake-double-grid");
        // A comment or a string is not a use; neither is NetLogo's own `__includes`.
        let none = reserved_uses(&["; __fake-double-grid\n__includes [ \"a\" ]"], &r);
        assert!(none.is_empty());
        assert!(reserved_uses(&["__fake-double-grid"], &Registry::default()).is_empty());
    }

    #[test]
    fn a_bad_registry_is_an_error() {
        assert!(Registry::parse("[[library]]\nname = \"x\"").is_err());
        assert!(Registry::parse("[[library]]\nname=\"x\"\nversion=\"1\"\nsha256=\"abc\"").is_err());
        assert!(Registry::parse("").unwrap().is_empty());
    }
}
