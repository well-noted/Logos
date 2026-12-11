//! Network files read as the extension's graph library reads them (Gephi 0.9.7): research
//! into its importers' source (the facts, no code), checked against NetLogo's recorded
//! loads (`crates/logos-native-bridge/tests/nw_files.rs`).
//!
//! A reader leaves what the extension then turns into turtles and links: the nodes in the order
//! the file gives them (a second node with an id already read is passed over; an edge naming a
//! node not read yet makes it, at the end), the edges in order (one with an id already read, or
//! a direction the file's default contradicts, is passed over; self-loops and parallel edges
//! stay), each with its label, color and values by column, an edge with its weight (1 unless
//! the file gives one) and the direction the file gives it, if any; and the file's default
//! direction. The library checks nothing more on this path: an edge of weight 0 stays.

use std::collections::{HashMap, HashSet};

use super::Rgba;

/// A value as a reader leaves it.
#[derive(Clone, Debug, PartialEq)]
pub enum Datum {
    Number(f64),
    Boolean(bool),
    Text(String),
    List(Vec<Datum>),
}

/// A node or an edge read from a file: its id, label, color and label color if the file gives
/// them, and its values by column (missing ones `None`; the list may be shorter than the
/// columns).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    pub id: String,
    pub label: Option<String>,
    pub color: Option<Rgba>,
    pub label_color: Option<Rgba>,
    pub values: Vec<Option<Datum>>,
}

impl Element {
    /// An element with this id and nothing else.
    pub fn new(id: impl Into<String>) -> Element {
        Element {
            id: id.into(),
            ..Element::default()
        }
    }

    fn set(&mut self, column: usize, value: Datum) {
        if self.values.len() <= column {
            self.values.resize(column + 1, None);
        }
        self.values[column] = Some(value);
    }
}

/// An edge read from a file: its element, its ends (places among the nodes), the direction the
/// file gives it (`None` when it gives none) and its weight.
#[derive(Clone, Debug, PartialEq)]
pub struct ReadEdge {
    pub element: Element,
    pub source: usize,
    pub target: usize,
    pub directed: Option<bool>,
    pub weight: f64,
}

/// What a reader read: the file's default direction (`None` when it allows both), the columns'
/// ids, the nodes and the edges.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Imported {
    pub directed: Option<bool>,
    pub node_columns: Vec<String>,
    pub edge_columns: Vec<String>,
    pub nodes: Vec<Element>,
    pub edges: Vec<ReadEdge>,
    node_ids: HashMap<String, usize>,
    edge_ids: HashSet<String>,
}

impl Imported {
    /// Adds a node, unless one with its id was read before; its place either way.
    pub fn add_node(&mut self, node: Element) -> usize {
        if let Some(&i) = self.node_ids.get(&node.id) {
            return i;
        }
        let i = self.nodes.len();
        self.node_ids.insert(node.id.clone(), i);
        self.nodes.push(node);
        i
    }

    /// The node with this id, made (at the end) if none was read.
    pub fn node(&mut self, id: &str) -> usize {
        match self.node_ids.get(id) {
            Some(&i) => i,
            None => self.add_node(Element::new(id)),
        }
    }

    /// Whether a node with this id was read.
    pub fn has_node(&self, id: &str) -> bool {
        self.node_ids.contains_key(id)
    }

    /// Whether an edge from `source` to `target` was read.
    fn has_edge(&self, source: usize, target: usize) -> bool {
        self.edges
            .iter()
            .any(|e| e.source == source && e.target == target)
    }

    /// The node with this id, made if none was read, or the library's exception for an empty id.
    fn node_named(&mut self, id: &str) -> Result<usize, String> {
        if id.is_empty() {
            Err(EMPTY_ID.into())
        } else {
            Ok(self.node(id))
        }
    }

    /// Adds an edge read without an id, weight or direction of its own.
    fn add_plain_edge(
        &mut self,
        auto: &mut u64,
        source: usize,
        target: usize,
        weight: f64,
    ) -> usize {
        *auto += 1;
        self.add_edge(ReadEdge {
            element: Element::new((*auto - 1).to_string()),
            source,
            target,
            directed: None,
            weight,
        });
        self.edges.len() - 1
    }

    /// Adds an edge, unless its id was read before or the file's default direction contradicts
    /// the one it has; whether it was added.
    pub fn add_edge(&mut self, edge: ReadEdge) -> bool {
        if !edge.element.id.is_empty() && !self.edge_ids.insert(edge.element.id.clone()) {
            return false;
        }
        if let (Some(d), Some(e)) = (self.directed, edge.directed)
            && d != e
        {
            return false;
        }
        self.edges.push(edge);
        true
    }

    /// The column with this id for nodes (`edges` false) or edges, made if new.
    pub fn column(&mut self, id: &str, edges: bool) -> usize {
        let columns = if edges {
            &mut self.edge_columns
        } else {
            &mut self.node_columns
        };
        match columns.iter().position(|c| c == id) {
            Some(i) => i,
            None => {
                columns.push(id.to_string());
                columns.len() - 1
            }
        }
    }

    /// Sets a node's value in a column, made if new.
    pub fn set_node_value(&mut self, node: usize, column: &str, value: Datum) {
        let c = self.column(column, false);
        self.nodes[node].set(c, value);
    }

    /// Sets an element's value in a column of nodes or edges, made if new.
    pub fn set_value(element: &mut Element, columns: &mut Vec<String>, column: &str, value: Datum) {
        let c = match columns.iter().position(|c| c == column) {
            Some(i) => i,
            None => {
                columns.push(column.to_string());
                columns.len() - 1
            }
        };
        element.set(c, value);
    }
}

/// The library's readers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reader {
    Gml,
    Gexf,
    Gdf,
    Vna,
    Pajek,
    Dl,
    Tgf,
    Tlp,
    Dot,
}

/// The reader `nw:load` picks for a file by the extension of its name, in any case, or the
/// extension's refusal ("" when no reader has it).
pub fn reader_for(file_name: &str) -> Result<Reader, &'static str> {
    let ext = file_name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "gml" => Ok(Reader::Gml),
        "gexf" => Ok(Reader::Gexf),
        "gdf" => Ok(Reader::Gdf),
        "vna" => Ok(Reader::Vna),
        "net" => Ok(Reader::Pajek),
        "dl" => Ok(Reader::Dl),
        "tgf" => Ok(Reader::Tgf),
        "tlp" => Ok(Reader::Tlp),
        "dot" | "gv" => Ok(Reader::Dot),
        "csv" | "tsv" | "edges" => Err("Importing CSV files is not supported."),
        "graphml" => Err("You must use nw:load-graphml to load graphml files."),
        // The library reads workbooks too; the native engine doesn't.
        "xls" | "xlsx" => Err("Reading Excel workbooks is not supported by the native engine."),
        _ => Err(""),
    }
}

/// Reads a file's text with a reader: what it read, or the library's exception as NetLogo
/// reports it: inside the exception the reader wraps it in (twice for Pajek); GEXF's own
/// exceptions as they are.
pub fn read(reader: Reader, text: &str) -> Result<Imported, String> {
    let wrapped = |e: String| format!("java.lang.RuntimeException: {e}");
    match reader {
        Reader::Gml => gml(text).map_err(wrapped),
        Reader::Gexf => gexf(text),
        Reader::Gdf => gdf(text).map_err(wrapped),
        Reader::Vna => Ok(vna(text)),
        Reader::Dl => dl(text).map_err(wrapped),
        Reader::Pajek => pajek(text).map_err(|e| wrapped(wrapped(e))),
        Reader::Tgf => tgf(text).map_err(wrapped),
        Reader::Tlp => tlp(text).map_err(wrapped),
        Reader::Dot => dot(text).map_err(wrapped),
    }
}

/// The library's exception for a node or edge id that is empty.
const EMPTY_ID: &str = "java.lang.IllegalArgumentException: The id can't be empty";

/// Java's message for an index outside a list or array.
fn out_of_bounds(array: bool, index: usize, length: usize) -> String {
    format!(
        "java.lang.{}: Index {index} out of bounds for length {length}",
        if array {
            "ArrayIndexOutOfBoundsException"
        } else {
            "IndexOutOfBoundsException"
        }
    )
}

/// Java's message for text that isn't a whole number.
fn not_a_number(s: &str) -> String {
    format!("java.lang.NumberFormatException: For input string: \"{s}\"")
}

// --- Java's readings of text ----------------------------------------------------------------

/// Java's `String.trim`: characters up to a space off both ends.
fn java_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c <= ' ')
}

/// Java's `Double.parseDouble`, `None` where it throws: blanks around, a sign, `NaN`,
/// `Infinity`, decimals with an optional point and exponent, a hexadecimal form with a binary
/// exponent, and a type letter after.
pub fn java_double(s: &str) -> Option<f64> {
    java_number(s).map(|(text, negative, special)| {
        let v = match special {
            Some(v) => v,
            None => text.parse::<f64>().ok()?,
        };
        Some(if negative { -v } else { v })
    })?
}

/// Java's `Float.parseFloat`, widened to a double.
pub fn java_float(s: &str) -> Option<f64> {
    java_number(s).map(|(text, negative, special)| {
        let v = match special {
            Some(v) => v,
            None => f64::from(text.parse::<f32>().ok()?),
        };
        Some(if negative { -v } else { v })
    })?
}

/// The checked text of a Java floating-point number without its sign and type letter, whether
/// it is negative, and its value when it is `NaN`, `Infinity` or hexadecimal.
fn java_number(s: &str) -> Option<(String, bool, Option<f64>)> {
    let t = java_trim(s);
    let (negative, body) = match t.as_bytes().first()? {
        b'-' => (true, &t[1..]),
        b'+' => (false, &t[1..]),
        _ => (false, t),
    };
    if body == "NaN" {
        return Some((String::new(), false, Some(f64::NAN)));
    }
    if body == "Infinity" {
        return Some((String::new(), negative, Some(f64::INFINITY)));
    }
    let body = body.strip_suffix(['f', 'F', 'd', 'D']).unwrap_or(body);
    if let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        return hex_float(hex).map(|v| (String::new(), negative, Some(v)));
    }
    let bytes = body.as_bytes();
    let mut i = 0;
    let digits = |i: &mut usize| {
        let start = *i;
        while *i < bytes.len() && bytes[*i].is_ascii_digit() {
            *i += 1;
        }
        *i - start
    };
    let mut count = digits(&mut i);
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        count += digits(&mut i);
    }
    if count == 0 {
        return None;
    }
    if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        i += 1;
        if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
            i += 1;
        }
        if digits(&mut i) == 0 {
            return None;
        }
    }
    (i == bytes.len()).then(|| (body.to_string(), negative, None))
}

/// A hexadecimal floating-point number's value: digits, an optional point and more, then `p`
/// and a binary exponent.
fn hex_float(s: &str) -> Option<f64> {
    let (mantissa, exp) = s.split_once(['p', 'P'])?;
    let exp: i32 = exp.parse().ok()?;
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    let mut v = 0.0f64;
    for c in whole.chars().chain(fraction.chars()) {
        v = v * 16.0 + f64::from(c.to_digit(16)?);
    }
    Some(v * 2f64.powi(exp - 4 * fraction.len() as i32))
}

/// Java's `Integer.parseInt` (32 bits) or `Long.parseLong` (64): a sign, then digits only.
fn java_integer(s: &str, bits: u32) -> Option<i64> {
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v: i64 = s.parse().ok()?;
    let limit = 1i64.checked_shl(bits - 1).unwrap_or(i64::MAX);
    (bits == 64 || (-limit..limit).contains(&v)).then_some(v)
}

/// The library's reading of a color name or number: Java's eleven color names (in lower case,
/// spaces left out), else a number (decimal, `#` or `0x` for hexadecimal, a leading `0` for
/// octal) whose last three bytes are red, green and blue. The library also knows a table of
/// other names, which the native engine doesn't know.
fn named_color(s: &str) -> Option<Rgba> {
    let t: String = s.to_lowercase().replace(' ', "");
    let rgb = |r, g, b| Some(Rgba(r, g, b, 255));
    match t.as_str() {
        "white" => return rgb(255, 255, 255),
        "gray" => return rgb(128, 128, 128),
        "black" => return rgb(0, 0, 0),
        "red" => return rgb(255, 0, 0),
        "pink" => return rgb(255, 175, 175),
        "orange" => return rgb(255, 200, 0),
        "yellow" => return rgb(255, 255, 0),
        "green" => return rgb(0, 255, 0),
        "magenta" => return rgb(255, 0, 255),
        "cyan" => return rgb(0, 255, 255),
        "blue" => return rgb(0, 0, 255),
        _ => {}
    }
    let (negative, body) = match t.as_bytes().first()? {
        b'-' => (true, &t[1..]),
        b'+' => (false, &t[1..]),
        _ => (false, t.as_str()),
    };
    let (radix, digits) = if let Some(h) = body
        .strip_prefix("0x")
        .or_else(|| body.strip_prefix("0X"))
        .or_else(|| body.strip_prefix('#'))
    {
        (16, h)
    } else if body.len() > 1 && body.starts_with('0') {
        (8, &body[1..])
    } else {
        (10, body)
    };
    if digits.is_empty() || digits.starts_with(['+', '-']) {
        return None;
    }
    let magnitude = i64::from_str_radix(digits, radix).ok()?;
    let v = if negative { -magnitude } else { magnitude };
    let v = i32::try_from(v).ok()?;
    Some(Rgba(
        ((v >> 16) & 255) as u8,
        ((v >> 8) & 255) as u8,
        (v & 255) as u8,
        255,
    ))
}

/// Text after the library's rule for typed values: each `INF` (in capitals) becomes
/// `Infinity`, in text too.
fn infinity(s: &str) -> String {
    s.replace("INF", "Infinity")
}

/// Java's message for an object that isn't of the class it was taken for.
fn cast_error(from: &str, to: &str) -> String {
    format!(
        "java.lang.ClassCastException: class {from} cannot be cast to class {to} ({from} and {to} are in module java.base of loader 'bootstrap')"
    )
}

/// The lines of a text as Java's line readers give them: ended by a line feed, a carriage
/// return or both.
fn java_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        match rest.find(['\n', '\r']) {
            Some(i) => {
                lines.push(&rest[..i]);
                let skip = if rest[i..].starts_with("\r\n") { 2 } else { 1 };
                rest = &rest[i + skip..];
            }
            None => {
                lines.push(rest);
                rest = "";
            }
        }
    }
    lines
}

// --- GML ------------------------------------------------------------------------------------

/// A GML value as the library's tokenizer makes it.
#[derive(Clone, Debug, PartialEq)]
enum Gml {
    Long(i64),
    Double(f64),
    Text(String),
    List(Vec<Gml>),
}

impl Gml {
    /// The value written as text: a whole number plainly, a decimal as Java writes it, a list
    /// in brackets with commas.
    fn text(&self) -> String {
        match self {
            Gml::Long(n) => n.to_string(),
            Gml::Double(d) => crate::jvm::double_to_string(*d),
            Gml::Text(s) => s.clone(),
            Gml::List(items) => format!(
                "[{}]",
                items.iter().map(Gml::text).collect::<Vec<_>>().join(", ")
            ),
        }
    }

    fn java_class(&self) -> &'static str {
        match self {
            Gml::Long(_) => "java.lang.Long",
            Gml::Double(_) => "java.lang.Double",
            Gml::Text(_) => "java.lang.String",
            Gml::List(_) => "java.util.ArrayList",
        }
    }

    /// Java's `(int)` of a number.
    fn int(&self) -> Option<i32> {
        match self {
            Gml::Long(n) => Some(*n as i32),
            Gml::Double(d) => Some(if d.is_nan() { 0 } else { *d as i32 }),
            _ => None,
        }
    }

    fn number(&self) -> Option<f64> {
        match self {
            Gml::Long(n) => Some(*n as f64),
            Gml::Double(d) => Some(*d),
            _ => None,
        }
    }

    fn datum(&self) -> Datum {
        match self {
            Gml::Long(n) => Datum::Number(*n as f64),
            Gml::Double(d) => Datum::Number(*d),
            Gml::Text(s) => Datum::Text(s.clone()),
            Gml::List(items) => Datum::List(items.iter().map(Gml::datum).collect()),
        }
    }
}

/// The library's GML tokens: spaces, tabs and line breaks separate words; brackets open and
/// close lists at once (a word written against `[` follows the list, one against `]` is
/// lost); a double quote starts text that runs to the next one, with no escapes (a word
/// written against it starts the text). A word is a whole number, else a decimal, else text.
/// A `]` at the top ends the file; what is open at its end closes, and an unfinished word or
/// text is dropped.
fn gml_tokens(text: &str) -> Vec<Gml> {
    let word = |w: &str| {
        if let Some(n) = java_integer(w, 64) {
            Gml::Long(n)
        } else if let Some(d) = java_double(w) {
            Gml::Double(d)
        } else {
            Gml::Text(w.to_string())
        }
    };
    let mut stack: Vec<(Vec<Gml>, String)> = vec![(Vec::new(), String::new())];
    let mut quoted: Option<String> = None;
    let mut chars = text.chars().peekable();
    while let Some(mut c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            c = '\n';
        }
        let top = stack.last_mut().expect("the top level");
        if let Some(q) = quoted.as_mut() {
            if c == '"' {
                let s = quoted.take().expect("a quoted text");
                top.0.push(Gml::Text(s));
            } else {
                q.push(c);
            }
            continue;
        }
        match c {
            ' ' | '\t' | '\n' => {
                if !top.1.is_empty() {
                    let w = std::mem::take(&mut top.1);
                    top.0.push(word(&w));
                }
            }
            '[' => stack.push((Vec::new(), String::new())),
            ']' | '\u{FFFF}' => {
                if stack.len() == 1 {
                    break;
                }
                let (items, _) = stack.pop().expect("an open list");
                stack
                    .last_mut()
                    .expect("its parent")
                    .0
                    .push(Gml::List(items));
            }
            '"' => quoted = Some(std::mem::take(&mut top.1)),
            _ => top.1.push(c),
        }
    }
    while stack.len() > 1 {
        let (items, _) = stack.pop().expect("an open list");
        stack
            .last_mut()
            .expect("its parent")
            .0
            .push(Gml::List(items));
    }
    stack.pop().expect("the top level").0
}

/// A record's key-value pairs, as the library takes them: each key must be text, and each key
/// must have a value.
fn gml_pairs(items: &[Gml]) -> Result<Vec<(&str, &Gml)>, String> {
    let mut out = Vec::with_capacity(items.len() / 2);
    for i in (0..items.len()).step_by(2) {
        let Gml::Text(key) = &items[i] else {
            return Err(cast_error(items[i].java_class(), "java.lang.String"));
        };
        let value = items.get(i + 1).ok_or_else(|| {
            format!(
                "java.lang.IndexOutOfBoundsException: Index {} out of bounds for length {}",
                items.len(),
                items.len()
            )
        })?;
        out.push((key.as_str(), value));
    }
    Ok(out)
}

/// GML as the library reads it.
fn gml(text: &str) -> Result<Imported, String> {
    let mut net = Imported::default();
    let top = gml_tokens(text);
    // The columns' types, set by the first value each takes: a whole number, a decimal or text.
    let mut types: HashMap<(bool, String), &'static str> = HashMap::new();
    let mut auto_node = 0u64;
    let mut auto_edge = 0u64;
    for i in 0..top.len() {
        let (Gml::Text(key), Some(Gml::List(graph))) = (&top[i], top.get(i + 1)) else {
            continue;
        };
        if key != "graph" || graph.len() % 2 == 1 {
            continue;
        }
        for pair in graph.chunks(2) {
            let Gml::Text(key) = &pair[0] else { continue };
            match key.as_str() {
                "node" | "edge" => {
                    let Gml::List(record) = &pair[1] else {
                        return Err(cast_error(pair[1].java_class(), "java.util.ArrayList"));
                    };
                    if key == "node" {
                        gml_node(&mut net, record, &mut types, &mut auto_node)?;
                    } else {
                        gml_edge(&mut net, record, &mut types, &mut auto_edge)?;
                    }
                }
                "directed" => {
                    if let Some(d) = pair[1].int() {
                        net.directed = Some(d == 1);
                    }
                }
                _ => {}
            }
        }
    }
    Ok(net)
}

/// Sets a GML value into an element's column unless the column holds another type.
fn gml_value(
    columns: &mut Vec<String>,
    types: &mut HashMap<(bool, String), &'static str>,
    edges: bool,
    element: &mut Element,
    key: &str,
    value: &Gml,
) {
    let id = java_trim(&key.to_lowercase()).to_string();
    let class = value.java_class();
    let kind = types.entry((edges, id.clone())).or_insert(class);
    if *kind == class {
        Imported::set_value(element, columns, &id, value.datum());
    }
}

/// The library's walk through a record's pairs and the lists in them, for the values it keeps
/// as columns: `skip` keys are passed over at every depth; `special` takes the rest first and
/// says whether it used the pair.
fn gml_walk(
    items: &[Gml],
    skip: &[&str],
    special: &mut dyn FnMut(&str, &Gml) -> bool,
    keep: &mut dyn FnMut(&str, &Gml),
) -> Result<(), String> {
    for (key, value) in gml_pairs(items)? {
        if skip.iter().any(|s| s.eq_ignore_ascii_case(key)) {
            continue;
        }
        if let Gml::List(inner) = value {
            gml_walk(inner, skip, special, keep)?;
        } else if !special(key, value) {
            keep(key, value);
        }
    }
    Ok(())
}

/// A color from GML's `fill`: text read as a name or number, a number's last three bytes.
fn gml_fill(value: &Gml) -> Option<Rgba> {
    match value {
        Gml::Text(s) => named_color(s),
        _ => value.int().map(|v| {
            Rgba(
                ((v >> 16) & 255) as u8,
                ((v >> 8) & 255) as u8,
                (v & 255) as u8,
                255,
            )
        }),
    }
}

fn gml_node(
    net: &mut Imported,
    record: &[Gml],
    types: &mut HashMap<(bool, String), &'static str>,
    auto: &mut u64,
) -> Result<(), String> {
    let pairs = gml_pairs(record)?;
    let last = |name: &str| {
        pairs
            .iter()
            .rev()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.text())
    };
    let id = last("id").unwrap_or_else(|| {
        *auto += 1;
        (*auto - 1).to_string()
    });
    let mut node = Element::new(id);
    node.label = last("label");
    let mut color = None;
    let mut kept: Vec<(String, Gml)> = Vec::new();
    gml_walk(
        record,
        &["id", "label"],
        &mut |key, value| {
            let k = key.to_ascii_lowercase();
            match k.as_str() {
                "x" | "y" | "z" | "w" => value.number().is_some(),
                "h" | "d" => true,
                "fill" => {
                    if let Some(c) = gml_fill(value) {
                        color = Some(c);
                    }
                    true
                }
                _ => false,
            }
        },
        &mut |key, value| kept.push((key.to_string(), value.clone())),
    )?;
    node.color = color;
    for (key, value) in &kept {
        gml_value(&mut net.node_columns, types, false, &mut node, key, value);
    }
    net.add_node(node);
    Ok(())
}

fn gml_edge(
    net: &mut Imported,
    record: &[Gml],
    types: &mut HashMap<(bool, String), &'static str>,
    auto: &mut u64,
) -> Result<(), String> {
    let pairs = gml_pairs(record)?;
    let id = pairs
        .iter()
        .rev()
        .find(|(k, _)| k.eq_ignore_ascii_case("id"))
        .map(|(_, v)| v.text())
        .unwrap_or_else(|| {
            *auto += 1;
            (*auto - 1).to_string()
        });
    let mut edge = Element::new(id);
    let (mut source, mut target, mut weight) = (None, None, 1.0);
    for (key, value) in &pairs {
        match *key {
            "source" | "target" => {
                let end = value.text();
                if end.is_empty() {
                    return Err("java.lang.IllegalArgumentException: The id can't be empty".into());
                }
                let place = Some(net.node(&end));
                if *key == "source" {
                    source = place;
                } else {
                    target = place;
                }
            }
            "value" | "weight" => {
                if let Some(w) = value.number() {
                    weight = w;
                }
            }
            "label" => edge.label = Some(value.text()),
            _ => {}
        }
    }
    let (mut directed, mut color) = (None, None);
    let mut kept: Vec<(String, Gml)> = Vec::new();
    gml_walk(
        record,
        &["id", "source", "target", "value", "weight", "label"],
        &mut |key, value| {
            let k = key.to_ascii_lowercase();
            match k.as_str() {
                "directed" => {
                    if let Some(d) = value.int() {
                        directed = Some(d == 1);
                    }
                    true
                }
                "fill" => {
                    if let Some(c) = gml_fill(value) {
                        color = Some(c);
                    }
                    true
                }
                _ => false,
            }
        },
        &mut |key, value| kept.push((key.to_string(), value.clone())),
    )?;
    edge.color = color;
    for (key, value) in &kept {
        gml_value(&mut net.edge_columns, types, true, &mut edge, key, value);
    }
    if let (Some(source), Some(target)) = (source, target) {
        net.add_edge(ReadEdge {
            element: edge,
            source,
            target,
            directed,
            weight,
        });
    }
    Ok(())
}

// --- GEXF -----------------------------------------------------------------------------------

/// A column's type as GEXF declares it, for reading its values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Typed {
    Text,
    Boolean,
    Integer(u32),
    Float,
    Double,
    Char,
    Big,
    List(ListOf),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ListOf {
    Text,
    Boolean,
    Integer(u32),
    Float,
    Double,
    Char,
    Big,
}

impl Typed {
    fn named(name: &str) -> Option<Typed> {
        let n = name.to_lowercase();
        let scalar = |s: &str| -> Option<ListOf> {
            Some(match s {
                "boolean" | "bool" => ListOf::Boolean,
                "integer" | "int" => ListOf::Integer(32),
                "long" => ListOf::Integer(64),
                "short" => ListOf::Integer(16),
                "byte" => ListOf::Integer(8),
                "float" => ListOf::Float,
                "double" => ListOf::Double,
                "string" => ListOf::Text,
                "char" | "character" => ListOf::Char,
                "bigdecimal" | "biginteger" => ListOf::Big,
                _ => return None,
            })
        };
        if let Some(inner) = n.strip_prefix("list") {
            return scalar(inner).map(Typed::List);
        }
        Some(match scalar(&n)? {
            ListOf::Text => Typed::Text,
            ListOf::Boolean => Typed::Boolean,
            ListOf::Integer(b) => Typed::Integer(b),
            ListOf::Float => Typed::Float,
            ListOf::Double => Typed::Double,
            ListOf::Char => Typed::Char,
            ListOf::Big => Typed::Big,
        })
    }
}

/// A value read by its type, after the `INF` rule; `None` where it doesn't parse.
fn typed_value(kind: Typed, raw: &str) -> Option<Datum> {
    let s = infinity(raw);
    let one = |k: ListOf, s: &str| -> Option<Datum> {
        Some(match k {
            ListOf::Text => Datum::Text(s.to_string()),
            ListOf::Boolean => Datum::Boolean(match s {
                "1" => true,
                "0" => false,
                _ => s.eq_ignore_ascii_case("true"),
            }),
            ListOf::Integer(bits) => Datum::Number(java_integer(s, bits)? as f64),
            ListOf::Float => Datum::Number(java_float(s)?),
            ListOf::Double => Datum::Number(java_double(s)?),
            ListOf::Char => {
                let mut cs = s.chars();
                let c = cs.next()?;
                if cs.next().is_some() {
                    return None;
                }
                Datum::Text(c.to_string())
            }
            ListOf::Big => {
                let t = s.trim_end_matches(['f', 'F', 'd', 'D']);
                if t != s || s.chars().any(char::is_whitespace) {
                    return None;
                }
                Datum::Number(java_double(s)?)
            }
        })
    };
    match kind {
        Typed::Text => one(ListOf::Text, &s),
        Typed::Boolean => one(ListOf::Boolean, &s),
        Typed::Integer(b) => one(ListOf::Integer(b), &s),
        Typed::Float => one(ListOf::Float, &s),
        Typed::Double => one(ListOf::Double, &s),
        Typed::Char => one(ListOf::Char, &s),
        Typed::Big => one(ListOf::Big, &s),
        Typed::List(k) => {
            let items = list_items(&s)?;
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Some(t) => {
                        // A whole-number list leaves out what follows a point.
                        let t = match k {
                            ListOf::Integer(_) => t.split('.').next().unwrap_or("").to_string(),
                            _ => t,
                        };
                        out.push(one(k, &t)?);
                    }
                    None if k == ListOf::Text => out.push(Datum::Text(String::new())),
                    None => return None,
                }
            }
            Some(Datum::List(out))
        }
    }
}

/// A list's items as the library reads them: separated by commas, brackets and blanks between
/// them left out, quoted items (with `\` escaping) kept as they are, others trimmed, `null` a
/// missing item, `<empty>` no items.
fn list_items(s: &str) -> Option<Vec<Option<String>>> {
    let t = s.trim();
    if t.eq_ignore_ascii_case("<empty>") {
        return Some(Vec::new());
    }
    let t = t
        .strip_prefix(['[', '('])
        .map(|t| t.strip_suffix([']', ')']).unwrap_or(t))
        .unwrap_or(t);
    let mut items = Vec::new();
    let mut chars = t.chars().peekable();
    loop {
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        let Some(&c) = chars.peek() else { break };
        if c == '"' || c == '\'' {
            chars.next();
            let mut item = String::new();
            loop {
                match chars.next()? {
                    '\\' => item.push(chars.next()?),
                    q if q == c => break,
                    other => item.push(other),
                }
            }
            items.push(Some(item));
            while chars.peek().is_some_and(|c| c.is_whitespace()) {
                chars.next();
            }
            match chars.next() {
                Some(',') | None => {}
                Some(_) => return None,
            }
        } else {
            let mut item = String::new();
            for c in chars.by_ref() {
                if c == ',' {
                    break;
                }
                item.push(c);
            }
            let item = item.trim().to_string();
            items.push(if item == "null" { None } else { Some(item) });
        }
    }
    Some(items)
}

/// A GEXF file as the library reads it: elements and attributes by their local names in any
/// case; `node` and `edge` wherever they are; each attribute's values by its id; an edge's
/// direction from its `type`, the graph's from `defaultedgetype` (none given: both); the
/// weight as a 32-bit number. Bad XML, or a color channel that isn't a whole number, fails the
/// whole file.
fn gexf(text: &str) -> Result<Imported, String> {
    use quick_xml::Reader as Xml;
    use quick_xml::events::{BytesStart, Event};
    let attr = |e: &BytesStart<'_>, name: &str| -> Option<String> {
        e.attributes()
            .flatten()
            .filter(|a| {
                String::from_utf8_lossy(a.key.local_name().as_ref()).eq_ignore_ascii_case(name)
            })
            .last()
            .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
    };
    let failed = |e: String| format!("java.lang.RuntimeException: {e}");
    let mut net = Imported::default();
    let mut types: [HashMap<String, Typed>; 2] = [HashMap::new(), HashMap::new()];
    // Where values go: the node or edge being read (an edge that wasn't added keeps its own).
    enum Into {
        Node(usize),
        Edge(Option<usize>, Box<Element>),
    }
    let mut stack: Vec<(String, Option<Into>)> = Vec::new();
    let mut class: Option<bool> = None;
    let mut auto_edge = 0u64;
    let mut reader = Xml::from_str(text);
    loop {
        let event = reader.read_event().map_err(|e| failed(e.to_string()))?;
        let (e, empty) = match &event {
            Event::Start(e) => (e.clone(), false),
            Event::Empty(e) => (e.clone(), true),
            Event::End(_) => {
                stack.pop();
                continue;
            }
            Event::Eof => break,
            _ => continue,
        };
        let name = String::from_utf8_lossy(e.local_name().as_ref()).to_lowercase();
        let inside_node = stack
            .iter()
            .rev()
            .find_map(|(_, i)| i.as_ref())
            .and_then(|i| match i {
                Into::Node(n) => Some(*n),
                _ => None,
            });
        let mut into = None;
        match name.as_str() {
            "graph" => {
                net.directed = match attr(&e, "defaultedgetype")
                    .map(|t| t.to_lowercase())
                    .as_deref()
                {
                    Some("directed") => Some(true),
                    Some("undirected") => Some(false),
                    _ => None,
                };
            }
            "attributes" => {
                class = match attr(&e, "class").map(|c| c.to_lowercase()).as_deref() {
                    Some("node") | None => Some(false),
                    Some("edge") => Some(true),
                    Some(_) => None,
                };
            }
            "attribute" => {
                if let (Some(id), Some(kind), Some(edges)) =
                    (attr(&e, "id"), attr(&e, "type"), class)
                {
                    let key = java_trim(&id.to_lowercase()).to_string();
                    if !key.is_empty()
                        && let Some(t) = Typed::named(&kind)
                        && !types[usize::from(edges)].contains_key(&key)
                    {
                        types[usize::from(edges)].insert(key.clone(), t);
                        net.column(&key, edges);
                    }
                }
            }
            "node" => {
                if let Some(id) = attr(&e, "id").filter(|i| !i.is_empty()) {
                    let n = net.node(&id);
                    net.nodes[n].label = Some(attr(&e, "label").unwrap_or_default());
                    into = Some(Into::Node(n));
                }
            }
            "edge" if inside_node.is_none() => {
                let id = attr(&e, "id").filter(|i| !i.is_empty()).unwrap_or_else(|| {
                    auto_edge += 1;
                    (auto_edge - 1).to_string()
                });
                let source = attr(&e, "source").filter(|s| !s.is_empty());
                let ends = source.map(|s| {
                    let a = net.node(&s);
                    attr(&e, "target")
                        .filter(|t| !t.is_empty())
                        .map(|t| (a, net.node(&t)))
                });
                let mut element = Element::new(id);
                element.label = attr(&e, "label").filter(|l| !l.is_empty());
                let directed = match attr(&e, "type").map(|t| t.to_lowercase()).as_deref() {
                    Some("directed") => Some(true),
                    Some("undirected") => Some(false),
                    _ => None,
                };
                let weight = attr(&e, "weight")
                    .and_then(|w| java_float(&w))
                    .unwrap_or(1.0);
                let added = match ends.flatten() {
                    Some((source, target)) => {
                        let before = net.edges.len();
                        net.add_edge(ReadEdge {
                            element: element.clone(),
                            source,
                            target,
                            directed,
                            weight,
                        })
                        .then_some(before)
                    }
                    None => None,
                };
                into = Some(Into::Edge(added, Box::new(element)));
            }
            "attvalue" => {
                let target = stack.iter_mut().rev().find_map(|(_, i)| i.as_mut());
                let key = attr(&e, "for").or_else(|| attr(&e, "id"));
                let value = attr(&e, "value").filter(|v| !v.is_empty());
                if let (Some(target), Some(key), Some(value)) = (target, key, value) {
                    let edges = matches!(target, Into::Edge(..));
                    let key = key.to_lowercase();
                    if let Some(&kind) = types[usize::from(edges)].get(&key)
                        && let Some(v) = typed_value(kind, &value)
                    {
                        let c = net.column(&key, edges);
                        match target {
                            Into::Node(n) => net.nodes[*n].set(c, v),
                            Into::Edge(Some(i), _) => net.edges[*i].element.set(c, v),
                            Into::Edge(None, element) => element.set(c, v),
                        }
                    }
                }
            }
            "color" => {
                let channel = |name: &str| -> Result<u8, String> {
                    match attr(&e, name) {
                        None => Ok(0),
                        Some(v) => {
                            let n = java_integer(&v, 32).ok_or_else(|| {
                                format!(
                                    "java.lang.NumberFormatException: For input string: \"{v}\""
                                )
                            })?;
                            Ok(u8::try_from(n).unwrap_or(0))
                        }
                    }
                };
                let alpha = attr(&e, "a");
                let check_alpha = || -> Result<(), String> {
                    if let Some(a) = &alpha {
                        let t = java_trim(a);
                        if t.is_empty() {
                            return Err("java.lang.NumberFormatException: empty String".into());
                        }
                        java_float(t).ok_or_else(|| not_a_number(t))?;
                    }
                    Ok(())
                };
                let target = stack.iter_mut().rev().find_map(|(_, i)| i.as_mut());
                let previous = match &target {
                    Some(Into::Node(n)) => net.nodes[*n].color,
                    Some(Into::Edge(Some(i), _)) => net.edges[*i].element.color,
                    Some(Into::Edge(None, element)) => element.color,
                    None => None,
                };
                let color = match attr(&e, "hex").filter(|h| !h.is_empty()) {
                    None => {
                        let c = Rgba(channel("r")?, channel("g")?, channel("b")?, 255);
                        check_alpha()?;
                        Some(c)
                    }
                    Some(hex) => {
                        let c = named_color(&hex).or(previous);
                        check_alpha()?;
                        match (c, &alpha) {
                            (None, Some(_)) => return Err("java.lang.NullPointerException".into()),
                            // With an alpha the library makes the color again, taking each
                            // channel from 0 to 255 as a fraction from 0 to 1.
                            (Some(c), Some(_)) => {
                                let over: String = [(" Red", c.0), (" Green", c.1), (" Blue", c.2)]
                                    .iter()
                                    .filter(|(_, v)| *v > 1)
                                    .map(|(n, _)| *n)
                                    .collect();
                                if !over.is_empty() {
                                    return Err(format!(
                                        "java.lang.IllegalArgumentException: Color parameter outside of expected range:{over}"
                                    ));
                                }
                                Some(Rgba(c.0 * 255, c.1 * 255, c.2 * 255, 255))
                            }
                            (c, None) => c,
                        }
                    }
                };
                if let (Some(c), Some(target)) = (color, target) {
                    match target {
                        Into::Node(n) => net.nodes[*n].color = Some(c),
                        Into::Edge(Some(i), _) => net.edges[*i].element.color = Some(c),
                        Into::Edge(None, element) => element.color = Some(c),
                    }
                }
            }
            _ => {}
        }
        if !empty {
            stack.push((name, into));
        }
    }
    Ok(net)
}

// --- GDF ------------------------------------------------------------------------------------

/// A GDF line's fields as the library's pattern finds them: a field starts at the line's start
/// or after a comma; one in double (or single) quotes runs to that quote before a comma (not
/// after a backslash) or at the line's end, one not in quotes to the next comma; a comma at the
/// end makes one more, empty. Each field is trimmed, and `null` or nothing is no value. A quote
/// that doesn't close makes no field at all.
fn gdf_fields(line: &str) -> Vec<Option<String>> {
    let c: Vec<char> = line.chars().collect();
    let n = c.len();
    let quoted = |i: usize, q: char| -> Option<usize> {
        if i == 0 || c[i - 1] != q || !(i == 1 || c[i - 2] == ',') {
            return None;
        }
        (i..n).find(|&j| {
            c[j] == q && ((j + 1 < n && c[j + 1] == ',' && c[j - 1] != '\\') || j + 1 == n)
        })
    };
    let at = |i: usize| -> Option<(usize, usize)> {
        if let Some(j) = quoted(i, '"').or_else(|| quoted(i, '\'')) {
            return Some((i, j));
        }
        if (i == 0 || c[i - 1] == ',') && i < n && c[i] != '\'' && c[i] != '"' {
            let j = (i..n).find(|&j| c[j] == ',').unwrap_or(n);
            return Some((i, j));
        }
        (i == n && i > 0 && c[i - 1] == ',').then_some((i, i))
    };
    let mut fields = Vec::new();
    let mut from = 0;
    while from <= n {
        let Some((s, e)) = (from..=n).find_map(at) else {
            break;
        };
        let text: String = c[s..e].iter().collect();
        let t = java_trim(&text);
        fields.push((!t.is_empty() && !t.eq_ignore_ascii_case("null")).then(|| t.to_string()));
        from = if e > s { e } else { e + 1 };
    }
    fields
}

/// What a GDF header column is: one of the library's own, or a column of values.
#[derive(Clone, Debug, PartialEq)]
enum GdfColumn {
    Own(String),
    Values(String, Typed),
    /// A column named like an earlier one, whose values are dropped.
    Dropped,
}

/// A GDF header's columns after the first (`skip`) ones.
fn gdf_header(line: &str, skip: usize, own: &[&str]) -> Vec<GdfColumn> {
    let mut pieces: Vec<&str> = line.split(',').collect();
    while pieces.last().is_some_and(|p| p.is_empty()) {
        pieces.pop();
    }
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for (i, piece) in pieces.iter().enumerate().skip(skip) {
        let (name, kind) = match piece.rfind(' ') {
            Some(at) => (
                java_trim(&piece[..at]).to_lowercase(),
                java_trim(&piece[at + 1..]).to_lowercase(),
            ),
            None => (java_trim(piece).to_lowercase(), String::new()),
        };
        let name = if name.is_empty() {
            format!("default{}", i + 1 - skip.min(1))
        } else {
            name
        };
        // Digits in brackets after a type are left out: VARCHAR(255).
        let kind = match kind.split_once('(') {
            Some((k, rest))
                if rest
                    .trim_end_matches(')')
                    .bytes()
                    .all(|b| b.is_ascii_digit()) =>
            {
                k.to_string()
            }
            _ => kind,
        };
        if own.contains(&name.as_str()) {
            out.push(GdfColumn::Own(name));
            continue;
        }
        if seen.contains(&name) {
            out.push(GdfColumn::Dropped);
            continue;
        }
        seen.push(name.clone());
        let typed = match kind.as_str() {
            "bool" | "boolean" => Typed::Boolean,
            "integer" | "int" | "tinyint" => Typed::Integer(32),
            "double" => Typed::Double,
            "float" => Typed::Float,
            _ => Typed::Text,
        };
        out.push(GdfColumn::Values(name, typed));
    }
    out
}

/// A GDF color: three whole numbers separated by commas, else a name or number.
fn gdf_color(s: &str) -> Option<Rgba> {
    let t = s.replace(' ', "");
    let mut parts: Vec<&str> = t.split(',').collect();
    while parts.last().is_some_and(|p| p.is_empty()) {
        parts.pop();
    }
    if parts.len() == 3 {
        let mut rgb = [0u8; 3];
        for (slot, p) in rgb.iter_mut().zip(&parts) {
            *slot = java_integer(p, 32)?.clamp(0, 255) as u8;
        }
        return Some(Rgba(rgb[0], rgb[1], rgb[2], 255));
    }
    named_color(&t)
}

/// GDF as the library reads it: a `nodedef>` line, node lines, an `edgedef>` line and edge
/// lines; edges undirected unless a `directed` column says `true`.
fn gdf(text: &str) -> Result<Imported, String> {
    const NODE_OWN: [&str; 10] = [
        "x",
        "y",
        "width",
        "height",
        "visible",
        "style",
        "fixed",
        "labelvisible",
        "label",
        "color",
    ];
    const EDGE_OWN: [&str; 6] = [
        "weight",
        "directed",
        "label",
        "labelvisible",
        "color",
        "visible",
    ];
    let lines = java_lines(text);
    let first = lines.first().copied().unwrap_or("");
    let starts = [
        "nodedef>name",
        "nodedef> name",
        "Nodedef>name",
        "Nodedef> name",
        "nodedef>\"name",
        "nodedef> \"name",
        "Nodedef>\"name",
        "Nodedef> \"name",
    ];
    if !starts.iter().any(|s| first.contains(s)) {
        return Err(
            "java.lang.RuntimeException: The file must start with the \"nodedef> name\" line."
                .into(),
        );
    }
    let mut net = Imported::default();
    let node_columns = gdf_header(first, 1, &NODE_OWN);
    let mut edge_columns: Vec<GdfColumn> = Vec::new();
    for c in &node_columns {
        if let GdfColumn::Values(name, _) = c {
            net.column(name, false);
        }
    }
    // Node lines first, then edge lines, each part as the file gives it.
    let mut node_lines: Vec<&str> = Vec::new();
    let mut edge_lines: Vec<&str> = Vec::new();
    let mut in_edges = false;
    for line in &lines[1..] {
        if line.contains("edgedef>") || line.contains("Edgedef>") {
            in_edges = true;
            let defs = gdf_header(line, 2, &EDGE_OWN);
            let mut pieces: Vec<&str> = line.split(',').collect();
            while pieces.last().is_some_and(|p| p.is_empty()) {
                pieces.pop();
            }
            if pieces.len() < 2 {
                return Err("java.lang.NegativeArraySizeException: -1".into());
            }
            for c in defs {
                match &c {
                    GdfColumn::Values(name, _) if net.edge_columns.contains(name) => {
                        edge_columns.push(GdfColumn::Dropped);
                    }
                    GdfColumn::Values(name, _) => {
                        net.column(name, true);
                        edge_columns.push(c);
                    }
                    _ => edge_columns.push(c),
                }
            }
        } else if in_edges {
            edge_lines.push(line);
        } else {
            node_lines.push(line);
        }
    }
    let set =
        |net: &mut Imported, element: &mut Element, edges: bool, column: &GdfColumn, v: &str| {
            if let GdfColumn::Values(name, kind) = column
                && let Some(d) = typed_value(*kind, v)
            {
                let c = net.column(name, edges);
                element.set(c, d);
            }
        };
    for line in node_lines {
        let fields = gdf_fields(line);
        let Some(Some(id)) = fields.first() else {
            return Err("java.lang.NullPointerException".into());
        };
        let mut node = Element::new(id.clone());
        for (field, column) in fields.iter().skip(1).zip(&node_columns) {
            let Some(v) = field else { continue };
            match column {
                GdfColumn::Own(name) if name == "label" => node.label = Some(v.clone()),
                GdfColumn::Own(name) if name == "color" => {
                    if let Some(c) = gdf_color(v) {
                        node.color = Some(c);
                    }
                }
                GdfColumn::Own(_) | GdfColumn::Dropped => {}
                values => set(&mut net, &mut node, false, values, v),
            }
        }
        if !net.has_node(id) {
            net.add_node(node);
        }
    }
    let mut auto_edge = 0u64;
    for line in edge_lines {
        let fields = gdf_fields(line);
        let end =
            |net: &mut Imported, i: usize| fields.get(i).cloned().flatten().map(|id| net.node(&id));
        let source = end(&mut net, 0);
        let target = end(&mut net, 1);
        auto_edge += 1;
        let mut edge = Element::new((auto_edge - 1).to_string());
        let (mut directed, mut weight) = (false, 1.0);
        for (field, column) in fields.iter().skip(2).zip(&edge_columns) {
            let Some(v) = field else { continue };
            match column {
                GdfColumn::Own(name) => match name.as_str() {
                    "weight" => {
                        if let Some(w) = java_float(v) {
                            weight = w;
                        }
                    }
                    "directed" => directed = v.eq_ignore_ascii_case("true"),
                    "label" => edge.label = Some(v.clone()),
                    "color" => {
                        if let Some(c) = gdf_color(v) {
                            edge.color = Some(c);
                        }
                    }
                    _ => {}
                },
                GdfColumn::Dropped => {}
                values => set(&mut net, &mut edge, true, values, v),
            }
        }
        if let (Some(source), Some(target)) = (source, target) {
            net.add_edge(ReadEdge {
                element: edge,
                source,
                target,
                directed: Some(directed),
                weight,
            });
        }
    }
    Ok(net)
}

// --- VNA ------------------------------------------------------------------------------------

/// VNA as the library reads it: sections of node data, node properties and ties, each a
/// header line and rows; a row is used only when it has as many items as its header. Values
/// are text (after the `INF` rule; an empty one is no value), a node's color the red, green and
/// blue of a number (as the library's own VNA files write only red, theirs come back blue),
/// the weight the last `strength` column. Nothing has a direction. A problem stops the reading
/// there and keeps what was read.
fn vna(text: &str) -> Imported {
    let mut net = Imported::default();
    let _ = vna_into(&mut net, text);
    net
}

fn vna_into(net: &mut Imported, text: &str) -> Result<(), ()> {
    #[derive(Clone, Copy, PartialEq)]
    enum Part {
        Nodes,
        Properties,
        Ties,
    }
    let blank = |c: char| matches!(c, ' ' | '\t' | '\u{b}' | '\u{c}');
    let marker = |line: &str| -> Option<Part> {
        let t = line.trim_end_matches(blank);
        if t.eq_ignore_ascii_case("*node data") {
            Some(Part::Nodes)
        } else if t.eq_ignore_ascii_case("*node properties") {
            Some(Part::Properties)
        } else if t.eq_ignore_ascii_case("*tie data") {
            Some(Part::Ties)
        } else {
            None
        }
    };
    // A header's names: split at blanks and commas, an empty first name if it starts with one.
    let names = |line: &str| -> Vec<String> {
        let mut out: Vec<String> = line
            .split(|c: char| blank(c) || c == ',' || c == '\n' || c == '\r')
            .map(str::to_string)
            .collect();
        // Runs of separators make one break; a leading run leaves one empty name.
        let leading = out.first().is_some_and(String::is_empty);
        out.retain(|n| !n.is_empty());
        if leading && !out.is_empty() {
            out.insert(0, String::new());
        }
        out
    };
    // A row's items: runs of characters other than blanks and double quotes, or quoted text.
    let items = |line: &str| -> Vec<String> {
        let mut out = Vec::new();
        let c: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < c.len() {
            if c[i] == '"' {
                match c[i + 1..].iter().position(|&x| x == '"') {
                    Some(k) => {
                        out.push(c[i + 1..i + 1 + k].iter().collect());
                        i += k + 2;
                    }
                    None => i += 1,
                }
            } else if blank(c[i]) {
                i += 1;
            } else {
                let start = i;
                while i < c.len() && !blank(c[i]) && c[i] != '"' {
                    i += 1;
                }
                out.push(c[start..i].iter().collect());
            }
        }
        out
    };
    let node = |net: &mut Imported, id: &str| -> Result<usize, ()> {
        if id.is_empty() {
            Err(())
        } else {
            Ok(net.node(id))
        }
    };
    let mut part: Option<Part> = None;
    let mut header: Option<Vec<String>> = None;
    let mut auto_edge = 0u64;
    for line in java_lines(text).into_iter().filter(|l| !l.is_empty()) {
        if let Some(p) = marker(line) {
            part = Some(p);
            header = None;
            continue;
        }
        let Some(p) = part else { continue };
        let Some(h) = header.as_ref() else {
            let h = names(line);
            match p {
                Part::Nodes => {
                    for n in h.iter().skip(1) {
                        net.column(java_trim(&n.to_lowercase()), false);
                    }
                }
                Part::Properties => {
                    let known = ["x", "y", "color", "size", "shortlabel", "shape"];
                    if h.iter()
                        .skip(1)
                        .any(|n| !known.iter().any(|k| k.eq_ignore_ascii_case(n)))
                    {
                        return Err(());
                    }
                }
                Part::Ties => {
                    if h.len() < 2 {
                        return Err(());
                    }
                    for n in h.iter().skip(2) {
                        if !n.eq_ignore_ascii_case("strength") {
                            net.column(java_trim(&n.to_lowercase()), true);
                        }
                    }
                }
            }
            header = Some(h);
            continue;
        };
        let row = items(line);
        if row.len() != h.len() {
            continue;
        }
        if h.is_empty() {
            return Err(());
        }
        match p {
            Part::Nodes => {
                let n = node(net, &row[0])?;
                for (name, v) in h.iter().zip(&row).skip(1) {
                    let v = infinity(v);
                    if !v.is_empty() {
                        net.set_node_value(n, java_trim(&name.to_lowercase()), Datum::Text(v));
                    }
                }
            }
            Part::Properties => {
                let n = node(net, &row[0])?;
                for (name, v) in h.iter().zip(&row).skip(1) {
                    match name.to_ascii_lowercase().as_str() {
                        "x" | "y" | "size" => {
                            if java_float(v).is_none() {
                                break;
                            }
                        }
                        "color" => {
                            if let Some(c) = named_color(v) {
                                net.nodes[n].color = Some(c);
                            }
                        }
                        "shortlabel" => net.nodes[n].label = Some(v.clone()),
                        _ => {}
                    }
                }
            }
            Part::Ties => {
                let source = node(net, &row[0])?;
                let target = node(net, &row[1])?;
                auto_edge += 1;
                let mut edge = Element::new((auto_edge - 1).to_string());
                let mut weight = 1.0;
                let mut columns = std::mem::take(&mut net.edge_columns);
                for (name, v) in h.iter().zip(&row).skip(2) {
                    if name.eq_ignore_ascii_case("strength") {
                        match java_float(v) {
                            Some(w) => weight = w,
                            None => break,
                        }
                    } else {
                        let v = infinity(v);
                        if !v.is_empty() {
                            Imported::set_value(
                                &mut edge,
                                &mut columns,
                                java_trim(&name.to_lowercase()),
                                Datum::Text(v),
                            );
                        }
                    }
                }
                net.edge_columns = columns;
                net.add_edge(ReadEdge {
                    element: edge,
                    source,
                    target,
                    directed: None,
                    weight,
                });
            }
        }
    }
    Ok(())
}

// --- Pajek ----------------------------------------------------------------------------------

/// Pajek (`.net`) as the library reads it: lines up to `*Vertices n`, which makes nodes `1`
/// to `n` labeled by their numbers; vertex lines (a number, a label in quotes or one word, and
/// after it `ic` and a color name); then up to two sections of `*Arcs` or `*Edges` (or their
/// `list` forms) by number, with a weight. Nothing has a direction.
fn pajek(text: &str) -> Result<Imported, String> {
    let lines = java_lines(text);
    let tokens = |s: &str| -> Vec<String> {
        s.split([' ', '\t', '\r', '\n', '\u{c}'])
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .collect()
    };
    let words = |s: &str| -> Vec<String> {
        s.split(char::is_whitespace)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .collect()
    };
    let no_such = "java.util.NoSuchElementException".to_string();
    let Some(head) = lines
        .iter()
        .position(|l| java_trim(l).to_lowercase().starts_with("*vertices"))
    else {
        return Err(
            "java.lang.RuntimeException: The file must start with the \"*vertices\" line.".into(),
        );
    };
    let count = tokens(java_trim(lines[head]));
    let n = count.get(1).ok_or_else(|| no_such.clone())?;
    let n = java_integer(n, 32).ok_or_else(|| not_a_number(n))?;
    let n = usize::try_from(n).map_err(|_| format!("java.lang.NegativeArraySizeException: {n}"))?;
    let mut nodes: Vec<Element> = (1..=n)
        .map(|i| {
            let mut e = Element::new(i.to_string());
            e.label = Some(i.to_string());
            e
        })
        .collect();
    // A vertex's number as a place among the nodes.
    let index = |s: &str| -> Result<usize, String> {
        let k = java_integer(s, 32).ok_or_else(|| not_a_number(s))? - 1;
        if (0..n as i64).contains(&k) {
            Ok(k as usize)
        } else {
            Err(format!(
                "java.lang.ArrayIndexOutOfBoundsException: Index {k} out of bounds for length {n}"
            ))
        }
    };
    // The vertex lines.
    let mut i = head + 1;
    while i < lines.len() && !lines[i].starts_with('*') {
        let line = lines[i];
        i += 1;
        if line.is_empty() {
            continue;
        }
        let t = java_trim(line);
        let (number, label, rest): (String, Option<String>, Vec<String>) = if t.contains('"') {
            let mut pieces: Vec<&str> = t.split('"').collect();
            while pieces.last().is_some_and(|p| p.is_empty()) {
                pieces.pop();
            }
            if pieces.is_empty() {
                return Err(out_of_bounds(true, 0, 0));
            }
            let label = pieces.get(1).map(|p| java_trim(p).to_string());
            let rest = if pieces.len() == 3 {
                words(java_trim(pieces[2]))
            } else {
                Vec::new()
            };
            (java_trim(pieces[0]).to_string(), label, rest)
        } else {
            let w = words(t);
            match w.len() {
                1 => (w[0].clone(), None, Vec::new()),
                2 => (w[0].clone(), Some(w[1].clone()), Vec::new()),
                3 => (w[0].clone(), None, w[1..].to_vec()),
                4 => (w[0].clone(), None, w[2..].to_vec()),
                _ => (w.first().cloned().unwrap_or_default(), None, Vec::new()),
            }
        };
        let k = index(&number)?;
        if let Some(l) = label.filter(|l| !l.is_empty()) {
            nodes[k].label = Some(l);
        }
        if rest.len() >= 2 {
            // Coordinates, then a size, move a cursor; the color follows `ic` after it.
            let mut at = 0;
            if java_float(&rest[0]).is_some() && java_float(&rest[1]).is_some() {
                at += 1;
            }
            if at + 1 < rest.len() && java_float(&rest[at]).is_some() {
                at += 1;
            }
            if let Some(j) = (at..rest.len() - 1).find(|&j| rest[j] == "ic")
                && let Some(c) = named_color(&rest[j + 1])
            {
                nodes[k].color = Some(c);
            }
        }
    }
    let mut net = Imported::default();
    for node in nodes {
        net.add_node(node);
    }
    // The line that ended the vertices (the last one read at the end of the file), then the
    // one that ends the first edge section.
    let mut auto = 0u64;
    let mut ended = if i < lines.len() {
        Some(i)
    } else if i > head + 1 {
        Some(i - 1)
    } else {
        return Err("java.lang.NullPointerException".into());
    };
    for _ in 0..2 {
        let Some(h) = ended else { break };
        let header = lines[h].to_lowercase();
        if !(header.starts_with("*arcs") || header.starts_with("*edges")) {
            break;
        }
        let list = header.ends_with("list");
        let mut j = h + 1;
        while j < lines.len() && !lines[j].starts_with('*') {
            let line = lines[j];
            j += 1;
            if line.is_empty() {
                continue;
            }
            let t = tokens(line);
            let source = t.first().ok_or_else(|| no_such.clone())?;
            let source = index(source)?;
            if list {
                if t.len() < 2 {
                    return Err(no_such);
                }
                for target in &t[1..] {
                    let target = index(target)?;
                    net.add_plain_edge(&mut auto, source, target, 1.0);
                }
            } else {
                let target = t.get(1).ok_or_else(|| no_such.clone())?;
                let target = index(target)?;
                let weight = t.get(2).map_or(1.0, |w| java_double(w).unwrap_or(1.0));
                net.add_plain_edge(&mut auto, source, target, weight);
            }
        }
        ended = (j < lines.len()).then_some(j);
    }
    Ok(net)
}

// --- TGF ------------------------------------------------------------------------------------

/// TGF as the library reads it: node lines (an id, then its label from the first space on, or
/// the id as its label), a line `#`, then edge lines (two ids and a label from the second space
/// on); an edge from the same node to the same node as an earlier one is passed over.
fn tgf(text: &str) -> Result<Imported, String> {
    let mut node_lines: Vec<&str> = Vec::new();
    let mut edge_lines: Vec<&str> = Vec::new();
    let mut edges = false;
    for line in java_lines(text).into_iter().map(java_trim) {
        if line.is_empty() {
            continue;
        }
        if line == "#" {
            edges = true;
        } else if edges {
            edge_lines.push(line);
        } else {
            node_lines.push(line);
        }
    }
    if node_lines.is_empty() {
        return Err("java.lang.RuntimeException: No nodes found".into());
    }
    let mut net = Imported::default();
    for line in node_lines {
        let (id, label) = match line.find(' ') {
            Some(at) => (&line[..at], &line[at..]),
            None => (line, line),
        };
        if !net.has_node(id) {
            let mut node = Element::new(id);
            node.label = Some(label.to_string());
            net.add_node(node);
        }
    }
    let mut auto = 0u64;
    for line in edge_lines {
        let pieces: Vec<&str> = line.split(' ').collect();
        if pieces.len() < 2 {
            return Err(out_of_bounds(true, 1, 1));
        }
        let source = net.node_named(pieces[0])?;
        let target = net.node_named(pieces[1])?;
        if net.has_edge(source, target) {
            continue;
        }
        let label = line
            .match_indices(' ')
            .nth(1)
            .map(|(at, _)| line[at..].to_string());
        let e = net.add_plain_edge(&mut auto, source, target, 1.0);
        net.edges[e].element.label = label;
    }
    Ok(net)
}

// --- TLP ------------------------------------------------------------------------------------

/// Tulip's TLP as the library reads it: lines, the first word of each saying what it is,
/// `(nodes` with the nodes' ids and `(edge` with an edge's id and its ends, up to the first
/// `(property`; `;` starts a comment line.
fn tlp(text: &str) -> Result<Imported, String> {
    let mut net = Imported::default();
    for line in java_lines(text) {
        if line.starts_with(';') {
            continue;
        }
        let mut tokens: Vec<&str> = line
            .split([' ', '\t', '\n', '\r', '\u{c}', '\u{b}', ')'])
            .collect();
        while tokens.last().is_some_and(|t| t.is_empty()) {
            tokens.pop();
        }
        match tokens.first().copied() {
            Some("(nodes") => {
                for id in &tokens[1..] {
                    net.add_node(Element::new(*id));
                }
            }
            Some("(edge") => {
                let get = |k: usize| {
                    tokens
                        .get(k)
                        .copied()
                        .ok_or_else(|| out_of_bounds(true, tokens.len(), tokens.len()))
                };
                let id = get(1)?;
                let (source, target) = (get(2)?, get(3)?);
                let source = net.node_named(source)?;
                let target = net.node_named(target)?;
                net.add_edge(ReadEdge {
                    element: Element::new(id),
                    source,
                    target,
                    directed: None,
                    weight: 1.0,
                });
            }
            Some("(property") => break,
            _ => {}
        }
    }
    Ok(net)
}

// --- DOT ------------------------------------------------------------------------------------

/// A token of the library's DOT reader.
#[derive(Clone, Debug, PartialEq)]
enum Dot {
    Word(String),
    Quoted(String),
    Mark(char),
    End,
}

impl Dot {
    /// A word's or quoted text's text.
    fn text(&self) -> Option<&str> {
        match self {
            Dot::Word(s) | Dot::Quoted(s) => Some(s),
            _ => None,
        }
    }
}

/// The DOT tokens as the library's tokenizer reads them: blanks, control characters and `;`
/// between; `[ ] { } - > / * , =` each a token; double-quoted text with backslash escapes,
/// across lines; `/* */` and `//` comments; every other character part of a word (`#` too).
fn dot_tokens(text: &str) -> Vec<Dot> {
    let c: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mark = |ch: char| {
        matches!(
            ch,
            '[' | ']' | '{' | '}' | '-' | '>' | '/' | '*' | ',' | '='
        )
    };
    while i < c.len() {
        let ch = c[i];
        if ch <= ' ' || ch == ';' {
            i += 1;
        } else if ch == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' && c[i] != '\r' {
                i += 1;
            }
        } else if ch == '/' && c.get(i + 1) == Some(&'*') {
            i += 2;
            while i < c.len() && !(c[i] == '*' && c.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i += 2;
        } else if mark(ch) {
            out.push(Dot::Mark(ch));
            i += 1;
        } else if ch == '"' {
            i += 1;
            let mut s = String::new();
            while i < c.len() && c[i] != '"' {
                if c[i] == '\\' && i + 1 < c.len() {
                    i += 1;
                    let e = c[i];
                    match e {
                        'a' => s.push('\u{7}'),
                        'b' => s.push('\u{8}'),
                        'f' => s.push('\u{c}'),
                        'n' => s.push('\n'),
                        'r' => s.push('\r'),
                        't' => s.push('\t'),
                        'v' => s.push('\u{b}'),
                        '0'..='7' => {
                            let mut v = e.to_digit(8).expect("an octal digit");
                            let most = if e <= '3' { 3 } else { 2 };
                            let mut taken = 1;
                            while taken < most
                                && let Some(d) = c.get(i + 1).and_then(|d| d.to_digit(8))
                            {
                                v = v * 8 + d;
                                i += 1;
                                taken += 1;
                            }
                            s.push(char::from_u32(v).unwrap_or('\u{fffd}'));
                        }
                        other => s.push(other),
                    }
                } else {
                    s.push(c[i]);
                }
                i += 1;
            }
            i += 1;
            out.push(Dot::Quoted(s));
        } else {
            let start = i;
            while i < c.len() && c[i] > ' ' && c[i] != ';' && c[i] != '"' && !mark(c[i]) {
                i += 1;
            }
            out.push(Dot::Word(c[start..i].iter().collect()));
        }
    }
    out
}

/// Java's conversion of a hue, saturation and brightness to a color.
fn hsb(h: f32, s: f32, b: f32) -> Rgba {
    let channel = |v: f32| (v * 255.0 + 0.5) as i32;
    let (r, g, bl) = if s == 0.0 {
        let v = channel(b);
        (v, v, v)
    } else {
        let sector = (h - h.floor()) * 6.0;
        let f = sector - sector.floor();
        let p = b * (1.0 - s);
        let q = b * (1.0 - s * f);
        let t = b * (1.0 - s * (1.0 - f));
        match sector as i32 {
            0 => (channel(b), channel(t), channel(p)),
            1 => (channel(q), channel(b), channel(p)),
            2 => (channel(p), channel(b), channel(t)),
            3 => (channel(p), channel(q), channel(b)),
            4 => (channel(t), channel(p), channel(b)),
            5 => (channel(b), channel(p), channel(q)),
            _ => (0, 0, 0),
        }
    };
    let packed = (r << 16) | (g << 8) | bl;
    Rgba(
        ((packed >> 16) & 255) as u8,
        ((packed >> 8) & 255) as u8,
        (packed & 255) as u8,
        255,
    )
}

/// A DOT color value: quoted `#` and hexadecimal (its last three bytes), a name or number, or
/// three numbers for hue, saturation and brightness. `Ok(None)` where it isn't a color; the
/// library's exception where a number in it isn't one.
fn dot_color(token: &Dot) -> Result<Option<Rgba>, String> {
    if let Dot::Quoted(s) = token
        && let Some(hex) = s.strip_prefix('#')
    {
        let digits = hex.strip_prefix(['+', '-']).unwrap_or(hex);
        let v = i64::from_str_radix(digits, 16)
            .ok()
            .filter(|_| !digits.is_empty() && !digits.starts_with(['+', '-']))
            .map(|v| if hex.starts_with('-') { -v } else { v })
            .and_then(|v| i32::try_from(v).ok())
            .ok_or_else(|| {
                format!(
                    "java.lang.NumberFormatException: For input string: \"{hex}\" under radix 16"
                )
            })?;
        return Ok(Some(Rgba(
            ((v >> 16) & 255) as u8,
            ((v >> 8) & 255) as u8,
            (v & 255) as u8,
            255,
        )));
    }
    let Some(text) = token.text() else {
        return Ok(None);
    };
    if let Some(c) = named_color(text) {
        return Ok(Some(c));
    }
    let t = text.replace(", ", ",");
    let mut parts: Vec<&str> = t.split(' ').collect();
    if parts.len() != 3 {
        parts = t.split(',').collect();
    }
    if parts.len() != 3 {
        return Ok(None);
    }
    let mut hsbv = [0f32; 3];
    for (slot, p) in hsbv.iter_mut().zip(&parts) {
        *slot = java_float(p).ok_or_else(|| not_a_number(java_trim(p)))? as f32;
    }
    Ok(Some(hsb(hsbv[0], hsbv[1], hsbv[2])))
}

/// DOT as the library reads it: from the first `graph` or `digraph` (the file's direction),
/// then from `{` to the end, every word or quoted text but `graph`, `node` and `edge` a node,
/// an edge from it to what follows `->` or `--` (or to each in braces), and an attribute list
/// in brackets after a node or an edge: a node's `label` and `color` and its other values as
/// text, an edge's `label`, `color` and `weight`. Edges have no direction of their own.
fn dot(text: &str) -> Result<Imported, String> {
    let tokens = dot_tokens(text);
    let mut at = 0usize;
    let next = |at: &mut usize| -> Dot {
        let t = tokens.get(*at).cloned().unwrap_or(Dot::End);
        *at += 1;
        t
    };
    let mut net = Imported::default();
    // The header.
    loop {
        match next(&mut at) {
            Dot::End => return Ok(net),
            Dot::Word(w) if w.eq_ignore_ascii_case("digraph") => {
                net.directed = Some(true);
                break;
            }
            Dot::Word(w) if w.eq_ignore_ascii_case("graph") => {
                net.directed = Some(false);
                break;
            }
            _ => {}
        }
    }
    loop {
        match next(&mut at) {
            Dot::End => return Ok(net),
            Dot::Mark('{') => break,
            _ => {}
        }
    }
    let mut auto = 0u64;
    loop {
        let token = next(&mut at);
        let Some(x) = token.text().map(str::to_string) else {
            if token == Dot::End {
                break;
            }
            continue;
        };
        if ["graph", "node", "edge"]
            .iter()
            .any(|k| k.eq_ignore_ascii_case(&x))
        {
            continue;
        }
        let source = net.node_named(&x)?;
        match next(&mut at) {
            Dot::Mark('-') => {
                let arrow = next(&mut at);
                if !matches!(arrow, Dot::Mark('-' | '>')) {
                    // A word after a lone `-` is read again as the next statement.
                    if matches!(arrow, Dot::Word(_)) {
                        at -= 1;
                    }
                    continue;
                }
                let mut last = None;
                match next(&mut at) {
                    Dot::Mark('{') => loop {
                        let t = next(&mut at);
                        match t {
                            Dot::Mark('}') | Dot::End => break,
                            _ => {
                                let name = t.text().unwrap_or("null").to_string();
                                let target = net.node_named(&name)?;
                                last = Some(net.add_plain_edge(&mut auto, source, target, 1.0));
                            }
                        }
                    },
                    t => {
                        let name = t.text().unwrap_or("null").to_string();
                        let target = net.node_named(&name)?;
                        last = Some(net.add_plain_edge(&mut auto, source, target, 1.0));
                    }
                }
                if next(&mut at) == Dot::Mark('[') {
                    dot_edge_attributes(&tokens, &mut at, &mut net, last)?;
                } else {
                    at -= 1;
                }
            }
            Dot::Mark('[') => dot_node_attributes(&tokens, &mut at, &mut net, source)?,
            _ => at -= 1,
        }
    }
    Ok(net)
}

/// The value after `=` in an attribute list, or `None` (the token put back) when there is no
/// `=`.
fn dot_value(tokens: &[Dot], at: &mut usize) -> Option<Dot> {
    if tokens.get(*at) == Some(&Dot::Mark('=')) {
        *at += 1;
        let v = tokens.get(*at).cloned().unwrap_or(Dot::End);
        *at += 1;
        Some(v)
    } else {
        None
    }
}

fn dot_node_attributes(
    tokens: &[Dot],
    at: &mut usize,
    net: &mut Imported,
    node: usize,
) -> Result<(), String> {
    loop {
        let token = tokens.get(*at).cloned().unwrap_or(Dot::End);
        *at += 1;
        let key = match &token {
            Dot::End => {
                *at -= 1;
                return Ok(());
            }
            Dot::Mark(']') => return Ok(()),
            Dot::Mark(_) => continue,
            t => t.text().expect("a word or text").to_string(),
        };
        match key.to_lowercase().as_str() {
            "label" | "pos" => match dot_value(tokens, at) {
                Some(v) if v.text().is_some() => {
                    if key.eq_ignore_ascii_case("label") {
                        net.nodes[node].label = v.text().map(str::to_string);
                    }
                }
                Some(_) => *at -= 1,
                None => {}
            },
            "color" => {
                if let Some(v) = dot_value(tokens, at) {
                    match dot_color(&v)? {
                        Some(c) => net.nodes[node].color = Some(c),
                        None => *at -= 1,
                    }
                }
            }
            "style" => {
                dot_value(tokens, at);
            }
            _ => {
                if let Some(v) = dot_value(tokens, at) {
                    match v.text() {
                        Some("") => {}
                        Some(s) => {
                            let s = s.to_string();
                            net.set_node_value(
                                node,
                                java_trim(&key.to_lowercase()),
                                Datum::Text(s),
                            );
                        }
                        None => *at -= 1,
                    }
                }
            }
        }
    }
}

fn dot_edge_attributes(
    tokens: &[Dot],
    at: &mut usize,
    net: &mut Imported,
    edge: Option<usize>,
) -> Result<(), String> {
    loop {
        let token = tokens.get(*at).cloned().unwrap_or(Dot::End);
        *at += 1;
        let key = match &token {
            Dot::End => {
                *at -= 1;
                return Ok(());
            }
            Dot::Mark(']') => return Ok(()),
            Dot::Mark(_) => continue,
            t => t.text().expect("a word or text").to_lowercase(),
        };
        match key.as_str() {
            "label" => match dot_value(tokens, at) {
                Some(v) if v.text().is_some() => {
                    let e = edge.ok_or("java.lang.NullPointerException")?;
                    net.edges[e].element.label = v.text().map(str::to_string);
                }
                Some(_) => *at -= 1,
                None => {}
            },
            "color" => match dot_value(tokens, at) {
                Some(v) => match dot_color(&v)? {
                    Some(c) => {
                        let e = edge.ok_or("java.lang.NullPointerException")?;
                        net.edges[e].element.color = Some(c);
                    }
                    None => *at -= 1,
                },
                None => {
                    return Err(
                        "java.util.MissingResourceException: Can't find resource for bundle java.util.PropertyResourceBundle, key importerDOT_color_labelunreachable"
                            .into(),
                    );
                }
            },
            "style" => {
                dot_value(tokens, at);
            }
            "weight" => {
                if let Some(v) = dot_value(tokens, at) {
                    match v.text().and_then(java_float) {
                        Some(w) => {
                            if let Some(e) = edge {
                                net.edges[e].weight = w;
                            }
                        }
                        None if v.text().is_none() => *at -= 1,
                        None => {}
                    }
                }
            }
            _ => {}
        }
    }
}

// --- DL -------------------------------------------------------------------------------------

/// DL (UCINET) as the library reads it: a first line starting `DL` or `dl`, header tags
/// (`format`, `n`), optional labels (nodes `1`, `2`, ...), then the data as a full matrix (rows
/// of weights, an edge for each that isn't 0) or an edge list (`source target weight`), blocks
/// separated by `!`. Weights are 32-bit numbers; nothing has a direction.
fn dl(text: &str) -> Result<Imported, String> {
    let lines: Vec<&str> = java_lines(text)
        .into_iter()
        .filter(|l| !l.is_empty())
        .collect();
    let first = lines.first().copied().unwrap_or("");
    if !(first.starts_with("DL") || first.starts_with("dl")) {
        return Err(
            "java.lang.RuntimeException: First line of DL file must begin with 'DL'".into(),
        );
    }
    let marker = |l: &str, end: &str| java_trim(&l.to_lowercase()).ends_with(end);
    let Some(end) =
        (1..lines.len()).find(|&i| marker(lines[i], "data:") || marker(lines[i], "labels:"))
    else {
        return Err(format!(
            "java.lang.IndexOutOfBoundsException: Index {} out of bounds for length {}",
            lines.len(),
            lines.len()
        ));
    };
    let mut tags: HashMap<String, String> = HashMap::new();
    for line in std::iter::once(&first[2..]).chain(lines[1..end].iter().copied()) {
        for piece in line
            .replace(" = ", "=")
            .split([' ', ',', ';'])
            .filter(|p| !p.is_empty())
        {
            let piece = piece.to_lowercase();
            if let Some((k, v)) = piece.split_once('=') {
                tags.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    let list = tags.get("format").map(String::as_str) == Some("edgelist1");
    let n = tags
        .get("n")
        .and_then(|v| java_integer(v, 32))
        .unwrap_or(0)
        .max(0) as usize;
    let mut net = Imported::default();
    let mut search = end;
    if marker(lines[end], "labels:") && end + 1 < lines.len() {
        search = end + 1;
        for (k, label) in lines[end + 1]
            .split(',')
            .filter(|p| !p.is_empty())
            .enumerate()
        {
            let mut node = Element::new((k + 1).to_string());
            node.label = Some(label.to_string());
            net.add_node(node);
        }
    }
    let Some(data) = (search..lines.len()).find(|&i| marker(lines[i], "data:")) else {
        return Ok(net);
    };
    let mut auto_edge = 0u64;
    let mut add = |net: &mut Imported, source: &str, target: &str, weight: f64| {
        let (s, t) = (net.node(source), net.node(target));
        auto_edge += 1;
        net.add_edge(ReadEdge {
            element: Element::new((auto_edge - 1).to_string()),
            source: s,
            target: t,
            directed: None,
            weight: f64::from(weight as f32),
        });
    };
    if list {
        for line in &lines[data + 1..] {
            if java_trim(line) == "!" {
                continue;
            }
            let tokens: Vec<&str> = line
                .split([' ', '\t', '\u{c}'])
                .filter(|t| !t.is_empty())
                .collect();
            if tokens.len() < 2 {
                continue;
            }
            let weight = tokens.get(2).map_or(1.0, |w| java_double(w).unwrap_or(1.0));
            add(&mut net, tokens[0], tokens[1], weight);
        }
    } else {
        let mut row = 0usize;
        for line in &lines[data + 1..] {
            if java_trim(line) == "!" {
                row = 0;
                continue;
            }
            row += 1;
            if row > n + 1 {
                // The row after one too many is passed over and ends the block.
                row = 0;
                continue;
            }
            let mut previous = 0.0;
            for (c, token) in line.split(' ').filter(|t| !t.is_empty()).enumerate() {
                let w = java_double(token).unwrap_or(previous);
                previous = w;
                if w != 0.0 {
                    add(&mut net, &row.to_string(), &(c + 1).to_string(), w);
                }
            }
        }
    }
    Ok(net)
}
