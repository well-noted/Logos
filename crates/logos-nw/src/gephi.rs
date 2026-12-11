//! Networks in the formats the extension reads and writes through its graph library (Gephi
//! 0.9.7, bundled with `nw` 4.1.1): GML, GEXF, GDF, VNA, Pajek and DL. What goes where is
//! research into the library's and the extension's source (the facts, no code), checked
//! against NetLogo's recorded files (`crates/logos-native-bridge/tests/nw_files.rs`).
//!
//! The extension hands the library a node for each turtle of the context, in who order, named
//! by the turtle with a hyphen for the space (`node-0`), with its label and color and a value
//! for each turtle variable; and an edge for each link of the context, with its label, color
//! and weight (the link's `weight`, else 1) and a value for each link variable. It sets no
//! position or size, so every node is written at the origin with size 0. A column's type is
//! the extension's choice: a number when every turtle's (or link's) value is one, true or
//! false when every value is, otherwise text.

pub mod read;

use crate::jvm::{double_to_string, float_to_string};

/// The type of a column's values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Number,
    Boolean,
    Text,
}

impl Kind {
    /// The type's name in GEXF and in a GDF header.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Kind::Number => ("double", "DOUBLE"),
            Kind::Boolean => ("boolean", "BOOLEAN"),
            Kind::Text => ("string", "VARCHAR"),
        }
    }
}

/// A column of values: its title (the variable's name; its id is the title in lower case) and
/// its type.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub title: String,
    pub kind: Kind,
}

/// A color as the library keeps it: red, green, blue and alpha, from 0 to 255.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

/// A node: its id, label, color, and its value for each node column (as text: a number as
/// Java writes it, `true` or `false`, or the text), `None` where it has none.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub label: String,
    pub color: Rgba,
    pub values: Vec<Option<String>>,
}

/// An edge: its ends (places among the nodes), whether it is directed, its label, weight and
/// color, and its value for each edge column.
#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub source: usize,
    pub target: usize,
    pub directed: bool,
    pub label: String,
    pub weight: f64,
    pub color: Rgba,
    pub values: Vec<Option<String>>,
}

/// A network to write.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Network {
    pub node_columns: Vec<Column>,
    pub edge_columns: Vec<Column>,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

/// The formats the library writes. `Spreadsheet` is its table of edges, which `nw:save` writes
/// for a `.tsv` name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Gml,
    Gexf,
    Gdf,
    Vna,
    Pajek,
    Dl,
    Spreadsheet,
}

/// What the library does for a file name given to `nw:save`: the format of the first of its
/// writers whose extension ends the name, in the case given, after at least two more
/// characters (so `n.gml` matches none); or the extension's refusal.
pub fn writer_for(file_name: &str) -> Result<Format, &'static str> {
    const CSV: &str = "Exporting CSV files is not supported.";
    const GRAPHML: &str = "You must use nw:save-graphml to save graphml files.";
    let writers: [(&str, Result<Format, &str>); 10] = [
        (".csv", Err(CSV)),
        (".edges", Err(CSV)),
        (".dl", Ok(Format::Dl)),
        (".gdf", Ok(Format::Gdf)),
        (".gexf", Ok(Format::Gexf)),
        (".gml", Ok(Format::Gml)),
        (".graphml", Err(GRAPHML)),
        (".net", Ok(Format::Pajek)),
        (".tsv", Ok(Format::Spreadsheet)),
        (".vna", Ok(Format::Vna)),
    ];
    let length = file_name.encode_utf16().count();
    writers
        .into_iter()
        .find(|(ext, _)| length > ext.len() + 1 && file_name.ends_with(ext))
        .map(|(_, w)| w)
        .unwrap_or(Err(""))
}

/// How the library sees the whole graph: undirected when all its edges are undirected, mixed
/// when it has both kinds, and otherwise (only directed edges, or none) directed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Directed,
    Undirected,
    Mixed,
}

impl Network {
    fn shape(&self) -> Shape {
        let directed = self.edges.iter().any(|e| e.directed);
        let undirected = self.edges.iter().any(|e| !e.directed);
        match (directed, undirected) {
            (true, true) => Shape::Mixed,
            (false, true) => Shape::Undirected,
            _ => Shape::Directed,
        }
    }
}

/// The text of a network in a format. GEXF files carry the day they were written
/// (`yyyy-MM-dd`). A DL file is empty when two or more labels repeat others: the library's
/// writer fails then, before it writes anything, as NetLogo's files show.
pub fn write(format: Format, net: &Network, date: &str) -> String {
    match format {
        Format::Gml => gml(net),
        Format::Gexf => gexf(net, date),
        Format::Gdf => gdf(net),
        Format::Vna => vna(net),
        Format::Pajek => pajek(net),
        Format::Dl => dl(net),
        Format::Spreadsheet => spreadsheet(net),
    }
}

/// `#rrggbb`.
fn hex(c: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

/// GML: nested `key value` lists indented by two spaces, text in double quotes as it is, with
/// the attributes after the library's own keys.
fn gml(net: &Network) -> String {
    // A title without quotes, brackets, spaces or `#`, after `column` if it starts with a digit.
    let title = |t: &str| {
        let kept: String = t
            .chars()
            .filter(|c| !matches!(c, '"' | '\'' | '[' | ']' | ' ' | '#'))
            .collect();
        if t.starts_with(|c: char| c.is_ascii_digit()) {
            format!("column{kept}")
        } else {
            kept
        }
    };
    // A value with spaces for line breaks and double quotes.
    let value = |v: &str| v.replace("\r\n", " ").replace(['\n', '"'], " ");
    let shape = net.shape();
    let mut out = String::from("graph\n[\n  Creator \"Gephi\"\n");
    out.push_str(if shape == Shape::Undirected {
        "  directed 0\n"
    } else {
        "  directed 1\n"
    });
    let attributes = |out: &mut String, columns: &[Column], values: &[Option<String>]| {
        for (c, v) in columns.iter().zip(values) {
            if let Some(v) = v {
                out.push_str(&format!("    {} \"{}\"\n", title(&c.title), value(v)));
            }
        }
    };
    for n in &net.nodes {
        out.push_str(&format!(
            "  node\n  [\n    id {}\n    label \"{}\"\n    graphics\n    [\n",
            n.id, n.label
        ));
        for key in ["x", "y", "z", "w", "h", "d"] {
            out.push_str(&format!("      {key} 0.0\n"));
        }
        out.push_str(&format!("      fill \"{}\"\n    ]\n", hex(n.color)));
        attributes(&mut out, &net.node_columns, &n.values);
        out.push_str("  ]\n");
    }
    for (i, e) in net.edges.iter().enumerate() {
        out.push_str(&format!(
            "  edge\n  [\n    id {i}\n    source {}\n    target {}\n    label \"{}\"\n    value {}\n",
            net.nodes[e.source].id,
            net.nodes[e.target].id,
            e.label,
            double_to_string(e.weight)
        ));
        if shape == Shape::Mixed {
            out.push_str(if e.directed {
                "    directed 1\n"
            } else {
                "    directed 0\n"
            });
        }
        if e.color.3 != 0 {
            out.push_str(&format!("    fill \"{}\"\n", hex(e.color)));
        }
        attributes(&mut out, &net.edge_columns, &e.values);
        out.push_str("  ]\n");
    }
    out.push_str("]\n");
    out
}

/// Text in an XML attribute as the library's writer escapes it (`>` stays).
fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

/// GEXF 1.3, indented by two spaces, an element without content closed with ` />`, and no line
/// break after the last tag.
fn gexf(net: &Network, date: &str) -> String {
    let mut out = String::from(
        "<?xml version='1.0' encoding='UTF-8'?>\n<gexf xmlns=\"http://gexf.net/1.3\" version=\"1.3\" xmlns:viz=\"http://gexf.net/1.3/viz\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:schemaLocation=\"http://gexf.net/1.3 http://gexf.net/1.3/gexf.xsd\">\n",
    );
    out.push_str(&format!(
        "  <meta lastmodifieddate=\"{date}\">\n    <creator>Gephi 0.9.3</creator>\n    <description></description>\n  </meta>\n"
    ));
    out.push_str(match net.shape() {
        Shape::Directed => "  <graph defaultedgetype=\"directed\" mode=\"static\">\n",
        Shape::Undirected => "  <graph defaultedgetype=\"undirected\" mode=\"static\">\n",
        Shape::Mixed => "  <graph mode=\"static\">\n",
    });
    for (class, columns) in [("node", &net.node_columns), ("edge", &net.edge_columns)] {
        if columns.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "    <attributes class=\"{class}\" mode=\"static\">\n"
        ));
        for c in columns.iter() {
            out.push_str(&format!(
                "      <attribute id=\"{}\" title=\"{}\" type=\"{}\" />\n",
                xml(&c.title.to_lowercase()),
                xml(&c.title),
                c.kind.names().0
            ));
        }
        out.push_str("    </attributes>\n");
    }
    let values = |out: &mut String, columns: &[Column], values: &[Option<String>]| {
        if columns.is_empty() {
            return;
        }
        let present: Vec<String> = columns
            .iter()
            .zip(values)
            .filter_map(|(c, v)| {
                v.as_ref().map(|v| {
                    format!(
                        "          <attvalue for=\"{}\" value=\"{}\" />\n",
                        xml(&c.title.to_lowercase()),
                        xml(v)
                    )
                })
            })
            .collect();
        if present.is_empty() {
            out.push_str("        <attvalues />\n");
        } else {
            out.push_str("        <attvalues>\n");
            present.iter().for_each(|p| out.push_str(p));
            out.push_str("        </attvalues>\n");
        }
    };
    // The color, unless black; its alpha when it isn't opaque.
    let color = |c: Rgba| -> Option<String> {
        if c.0 == 0 && c.1 == 0 && c.2 == 0 {
            return None;
        }
        let mut s = format!(
            "        <viz:color r=\"{}\" g=\"{}\" b=\"{}\"",
            c.0, c.1, c.2
        );
        if c.3 != 255 {
            s.push_str(&format!(
                " a=\"{}\"",
                float_to_string(f32::from(c.3) / 255.0)
            ));
        }
        s.push_str(" />\n");
        Some(s)
    };
    if net.nodes.is_empty() {
        out.push_str("    <nodes />\n");
    } else {
        out.push_str("    <nodes>\n");
        for n in &net.nodes {
            out.push_str(&format!("      <node id=\"{}\"", xml(&n.id)));
            if !n.label.is_empty() {
                out.push_str(&format!(" label=\"{}\"", xml(&n.label)));
            }
            out.push_str(">\n");
            values(&mut out, &net.node_columns, &n.values);
            if let Some(c) = color(n.color) {
                out.push_str(&c);
            }
            out.push_str("      </node>\n");
        }
        out.push_str("    </nodes>\n");
    }
    let shape = net.shape();
    if net.edges.is_empty() {
        out.push_str("    <edges />\n");
    } else {
        out.push_str("    <edges>\n");
        for (i, e) in net.edges.iter().enumerate() {
            out.push_str(&format!(
                "      <edge id=\"{i}\" source=\"{}\" target=\"{}\"",
                xml(&net.nodes[e.source].id),
                xml(&net.nodes[e.target].id)
            ));
            if shape == Shape::Mixed {
                out.push_str(if e.directed {
                    " type=\"directed\""
                } else {
                    " type=\"undirected\""
                });
            }
            if !e.label.is_empty() {
                out.push_str(&format!(" label=\"{}\"", xml(&e.label)));
            }
            out.push_str(" kind=\"1\"");
            if e.weight != 1.0 {
                out.push_str(&format!(" weight=\"{}\"", double_to_string(e.weight)));
            }
            out.push_str(">\n");
            if e.color.3 != 0
                && let Some(c) = color(e.color)
            {
                out.push_str(&c);
            }
            values(&mut out, &net.edge_columns, &e.values);
            out.push_str("      </edge>\n");
        }
        out.push_str("    </edges>\n");
    }
    out.push_str("  </graph>\n</gexf>");
    out
}

/// GDF: a header of columns with their types, then a line of values separated by commas for
/// each node; the same for the edges. Text in double quotes as it is, colors as `'r,g,b'`. An
/// attribute named like one of the library's own columns is left out.
fn gdf(net: &Network) -> String {
    const NODE_OWN: [&str; 10] = [
        "label",
        "visible",
        "labelvisible",
        "width",
        "height",
        "x",
        "y",
        "color",
        "fixed",
        "style",
    ];
    const EDGE_OWN: [&str; 7] = [
        "id",
        "label",
        "weight",
        "directed",
        "color",
        "visible",
        "labelvisible",
    ];
    let kept = |columns: &[Column], own: &[&str]| -> Vec<usize> {
        (0..columns.len())
            .filter(|&i| {
                !own.iter()
                    .any(|o| o.eq_ignore_ascii_case(&columns[i].title))
            })
            .collect()
    };
    let header = |out: &mut String, columns: &[Column], kept: &[usize]| {
        for &i in kept {
            out.push_str(&format!(
                "{} {},",
                columns[i].title,
                columns[i].kind.names().1
            ));
        }
        out.pop();
        out.push('\n');
    };
    let row = |out: &mut String, columns: &[Column], kept: &[usize], values: &[Option<String>]| {
        for &i in kept {
            match &values[i] {
                Some(v) if columns[i].kind == Kind::Text => out.push_str(&format!("\"{v}\"")),
                Some(v) => out.push_str(v),
                None => {}
            }
            out.push(',');
        }
        out.pop();
        out.push('\n');
    };
    // The channel as the writer computes it from the library's fraction.
    let channel = |c: u8| ((f32::from(c) / 255.0) * 255.0) as i32;
    let rgb = |c: Rgba| format!("'{},{},{}'", channel(c.0), channel(c.1), channel(c.2));
    let mut out = String::from(
        "nodedef> name VARCHAR,label VARCHAR,width DOUBLE,height DOUBLE,x DOUBLE,y DOUBLE,color VARCHAR,",
    );
    let node_kept = kept(&net.node_columns, &NODE_OWN);
    header(&mut out, &net.node_columns, &node_kept);
    for n in &net.nodes {
        out.push_str(&format!(
            "{},\"{}\",0.0,0.0,0.0,0.0,{},",
            n.id,
            n.label,
            rgb(n.color)
        ));
        row(&mut out, &net.node_columns, &node_kept, &n.values);
    }
    let labels = net.edges.iter().any(|e| !e.label.is_empty());
    let colors = net.edges.iter().any(|e| e.color.3 != 0);
    out.push_str("edgedef> node1,node2,");
    if labels {
        out.push_str("label VARCHAR,");
    }
    out.push_str("weight DOUBLE,directed BOOLEAN,");
    if colors {
        out.push_str("color VARCHAR,");
    }
    let edge_kept = kept(&net.edge_columns, &EDGE_OWN);
    header(&mut out, &net.edge_columns, &edge_kept);
    for e in &net.edges {
        out.push_str(&format!(
            "{},{},",
            net.nodes[e.source].id, net.nodes[e.target].id
        ));
        if labels {
            out.push_str(&format!("\"{}\",", e.label));
        }
        out.push_str(&format!("{},{},", double_to_string(e.weight), e.directed));
        if colors {
            if e.color.3 != 0 {
                out.push_str(&rgb(e.color));
            }
            out.push(',');
        }
        row(&mut out, &net.edge_columns, &edge_kept, &e.values);
    }
    out
}

/// VNA: the nodes' values, their properties (the origin, size 0, the red of the color, the
/// label) and the ties with their weights and values, separated by spaces. A value has spaces
/// for line breaks and double quotes, is quoted when it has a space, and is `""` when missing.
/// An undirected edge is written both ways.
fn vna(net: &Network) -> String {
    let p = |v: &str| {
        let s = v.replace("\r\n", " ").replace(['\r', '\n', '"'], " ");
        if s.contains(' ') {
            format!("\"{s}\"")
        } else {
            s
        }
    };
    let values = |out: &mut String, values: &[Option<String>]| {
        for v in values {
            out.push(' ');
            match v {
                Some(v) => out.push_str(&p(v)),
                None => out.push_str("\"\""),
            }
        }
        out.push('\n');
    };
    let mut out = String::new();
    if !net.node_columns.is_empty() {
        out.push_str("*Node data\nID");
        for c in &net.node_columns {
            out.push_str(&format!(" {}", c.title.replace(' ', "_")));
        }
        out.push('\n');
        for n in &net.nodes {
            out.push_str(&p(&n.id));
            values(&mut out, &n.values);
        }
    }
    out.push_str("*Node properties\nID x y size color shortlabel\n");
    for n in &net.nodes {
        let red = (f32::from(n.color.0) / 255.0 * 255.0) as i32;
        out.push_str(&format!("{} 0.0 0.0 0.0 {red} {}\n", n.id, p(&n.label)));
    }
    out.push_str("*Tie data\nfrom to strength");
    for c in &net.edge_columns {
        out.push_str(&format!(" {}", p(&c.title).replace(' ', "_")));
    }
    out.push('\n');
    for e in &net.edges {
        let mut tie = |from: usize, to: usize| {
            out.push_str(&format!(
                "{} {} {}",
                p(&net.nodes[from].id),
                p(&net.nodes[to].id),
                double_to_string(e.weight)
            ));
            values(&mut out, &e.values);
        };
        tie(e.source, e.target);
        if !e.directed && e.source != e.target {
            tie(e.target, e.source);
        }
    }
    out
}

/// Pajek: the vertices numbered from 1 with their labels at the origin, then the edges (when
/// all are undirected) or arcs by number with their weights.
fn pajek(net: &Network) -> String {
    let mut out = format!("*Vertices {}\n", net.nodes.len());
    for (i, n) in net.nodes.iter().enumerate() {
        out.push_str(&format!("{} \"{}\" 0.0 0.0 0.0\n", i + 1, n.label));
    }
    out.push_str(if net.shape() == Shape::Undirected {
        "*Edges\n"
    } else {
        "*Arcs\n"
    });
    for e in &net.edges {
        out.push_str(&format!(
            "{} {} {}\n",
            e.source + 1,
            e.target + 1,
            double_to_string(e.weight)
        ));
    }
    out
}

/// DL as an edge list with the labels in it (spaces made underscores), an undirected edge both
/// ways. A label that repeats an earlier one takes the first `_0`, `_1`, ... free after it.
fn dl(net: &Network) -> String {
    let mut used: Vec<String> = Vec::new();
    let mut names: Vec<String> = Vec::with_capacity(net.nodes.len());
    let mut repeats = 0;
    for n in &net.nodes {
        let name = if used.contains(&n.label) {
            repeats += 1;
            (0..)
                .map(|i| format!("{}_{i}", n.label))
                .find(|s| !used.contains(s))
                .expect("a free name")
        } else {
            n.label.clone()
        };
        used.push(name.clone());
        names.push(name.replace(' ', "_"));
    }
    if repeats >= 2 {
        return String::new();
    }
    let mut out = format!(
        "dl\nformat = edgelist1\nn = {}\nlabels embedded:\ndata:\n",
        net.nodes.len()
    );
    for e in &net.edges {
        let w = double_to_string(e.weight);
        out.push_str(&format!("{} {} {w}\n", names[e.source], names[e.target]));
        if !e.directed {
            out.push_str(&format!("{} {} {w}\n", names[e.target], names[e.source]));
        }
    }
    out
}

/// The table of edges as comma-separated values, lines ended by CR LF: the ends, the type,
/// the kind, the id, label, time set and weight, then the edge columns. A number has at most
/// six decimals, rounded half to even, without trailing zeros; a field is quoted (its quotes
/// doubled) when it is empty at the start of a line, starts with a character up to `#`, ends
/// with one up to a space, or has a comma, quote or line break.
fn spreadsheet(net: &Network) -> String {
    let field = |out: &mut String, v: &str, first: bool| {
        if !first {
            out.push(',');
        }
        let quote = match (v.chars().next(), v.chars().last()) {
            (None, _) => first,
            (Some(c), Some(l)) => c <= '#' || l <= ' ' || v.contains([',', '"', '\n', '\r']),
            _ => false,
        };
        if quote {
            out.push('"');
            out.push_str(&v.replace('"', "\"\""));
            out.push('"');
        } else {
            out.push_str(v);
        }
    };
    let mut out = String::new();
    let kind = !net.edges.is_empty();
    let mut header = vec!["Source", "Target", "Type"];
    if kind {
        header.push("Kind");
    }
    header.extend(["Id", "Label", "timeset", "Weight"]);
    for (i, h) in header
        .iter()
        .copied()
        .chain(net.edge_columns.iter().map(|c| c.title.as_str()))
        .enumerate()
    {
        field(&mut out, h, i == 0);
    }
    out.push_str("\r\n");
    for (i, e) in net.edges.iter().enumerate() {
        let mut row = vec![
            net.nodes[e.source].id.clone(),
            net.nodes[e.target].id.clone(),
            if e.directed { "Directed" } else { "Undirected" }.to_string(),
        ];
        if kind {
            row.push("1".into());
        }
        row.extend([
            i.to_string(),
            e.label.clone(),
            String::new(),
            six_decimals(e.weight),
        ]);
        for (c, v) in net.edge_columns.iter().zip(&e.values) {
            row.push(match v {
                Some(v) if c.kind == Kind::Number => {
                    six_decimals(v.parse().expect("a number column holds numbers"))
                }
                Some(v) => v.clone(),
                None => String::new(),
            });
        }
        for (j, v) in row.iter().enumerate() {
            field(&mut out, v, j == 0);
        }
        out.push_str("\r\n");
    }
    out
}

/// A number with at most six decimals, as Java's `DecimalFormat("0.######")` writes it.
fn six_decimals(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    // The shortest digits when they need no more than six decimals, else the exact value
    // rounded half to even.
    let shortest = format!("{x}");
    let decimals = shortest.split_once('.').map_or(0, |(_, d)| d.len());
    let mut s = if decimals <= 6 && !shortest.contains('e') {
        shortest
    } else {
        format!("{x:.6}")
    };
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writers_by_name() {
        assert_eq!(writer_for("byname.gml"), Ok(Format::Gml));
        assert_eq!(writer_for("n.gml"), Err(""));
        assert_eq!(writer_for("ab.gml"), Ok(Format::Gml));
        assert_eq!(writer_for("byname.GML"), Err(""));
        assert_eq!(writer_for("x.edges"), Err(""));
        assert_eq!(
            writer_for("xy.edges"),
            Err("Exporting CSV files is not supported.")
        );
        assert_eq!(writer_for("byname.tsv"), Ok(Format::Spreadsheet));
        assert_eq!(six_decimals(2.0), "2");
        assert_eq!(six_decimals(9.9), "9.9");
        assert_eq!(six_decimals(0.12345678), "0.123457");
    }

    fn two_nodes(directed: bool) -> Network {
        let node = |id: &str, label: &str| Node {
            id: id.into(),
            label: label.into(),
            color: Rgba(45, 141, 190, 255),
            values: vec![Some("0.0".into()), Some("a \\\"b\\\"".into())],
        };
        Network {
            node_columns: vec![
                Column {
                    title: "WHO".into(),
                    kind: Kind::Number,
                },
                Column {
                    title: "NAME".into(),
                    kind: Kind::Text,
                },
            ],
            edge_columns: vec![],
            nodes: vec![node("turtle-0", "x y"), node("turtle-1", "x y")],
            edges: vec![Edge {
                source: 0,
                target: 1,
                directed,
                label: String::new(),
                weight: 2.0,
                color: Rgba(141, 141, 141, 0),
                values: vec![],
            }],
        }
    }

    #[test]
    fn formats_follow_the_library() {
        let net = two_nodes(false);
        let gml = write(Format::Gml, &net, "");
        assert!(gml.contains("  directed 0\n"));
        assert!(gml.contains("    NAME \"a \\ b\\ \"\n"));
        assert!(!gml.contains("    fill \"#8d8d8d\""));
        let gdf = write(Format::Gdf, &net, "");
        assert!(gdf.ends_with("turtle-0,turtle-1,2.0,false\n"));
        let vna = write(Format::Vna, &net, "");
        assert!(vna.contains("turtle-1 turtle-0 2.0\n"));
        assert_eq!(
            write(Format::Pajek, &two_nodes(true), ""),
            "*Vertices 2\n1 \"x y\" 0.0 0.0 0.0\n2 \"x y\" 0.0 0.0 0.0\n*Arcs\n1 2 2.0\n"
        );
        assert!(write(Format::Dl, &net, "").ends_with("x_y x_y_0 2.0\nx_y_0 x_y 2.0\n"));
        let gexf = write(Format::Gexf, &net, "2026-10-27");
        assert!(gexf.contains("<attvalue for=\"name\" value=\"a \\&quot;b\\&quot;\" />"));
        assert!(gexf.ends_with("</gexf>"));
    }
}
