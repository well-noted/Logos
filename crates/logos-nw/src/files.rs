//! Network files as the extension writes and reads them (research into its source: the
//! facts, no code, and NetLogo's recorded files, `crates/logos-native-bridge/tests/nw_files.rs`).
//!
//! The adjacency matrix (`nw:save-matrix`, `nw:load-matrix`): a row for each turtle of the
//! context in who order, a column for each, the number of links from the row's turtle to the
//! column's (an undirected link counting both ways), written as `%4.2f` with spaces between and
//! each row ended by a line feed. Reading takes rows of numbers separated by white space up to
//! the end or an empty line; each row must have as many numbers as there are rows; a number that
//! isn't 0 makes a link from the row's turtle to the column's.

/// The matrix of a network of `n` turtles with these arcs (from, to), as the extension writes
/// it.
pub fn matrix_text(n: usize, arcs: impl Iterator<Item = (usize, usize)>) -> String {
    let mut counts = vec![0u32; n * n];
    for (from, to) in arcs {
        counts[from * n + to] += 1;
    }
    let mut out = String::new();
    for i in 0..n {
        let row: Vec<String> = (0..n)
            .map(|j| format!("{:4.2}", f64::from(counts[i * n + j])))
            .collect();
        out.push_str(&row.join(" "));
        out.push('\n');
    }
    out
}

/// The numbers of a matrix file, row by row, or why the extension's library refuses it.
pub fn parse_matrix(text: &str) -> Result<Vec<Vec<f64>>, String> {
    let mut rows: Vec<Vec<f64>> = Vec::new();
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let tokens: Vec<&str> = line
            .split([' ', '\t', '\r', '\u{c}'])
            .filter(|t| !t.is_empty())
            .collect();
        if tokens.is_empty() {
            break;
        }
        let mut row = Vec::with_capacity(tokens.len());
        for t in tokens {
            row.push(t.parse::<f64>().map_err(|_| {
                format!("java.lang.NumberFormatException: For input string: \"{t}\"")
            })?);
        }
        rows.push(row);
    }
    let n = rows.len();
    if rows.iter().any(|r| r.len() != n) {
        return Err(
            "java.lang.IllegalArgumentException: Matrix must have the same number of rows as columns"
                .into(),
        );
    }
    Ok(rows)
}

/// A variable written to a GraphML file: its name (the key's id), its type for `attr.type`
/// (none when unknown), and each agent's value as text, `None` for an agent without it.
pub struct GraphMlKey {
    pub name: String,
    pub kind: Option<&'static str>,
    pub values: Vec<Option<String>>,
}

/// A network as `nw:save-graphml` writes it (the module's notes): its turtles' ids, its links'
/// ends (places among the turtles), whether the graph is directed, and the keys for turtles and
/// for links.
pub fn graphml_text(
    nodes: &[String],
    edges: &[(usize, usize)],
    directed: bool,
    node_keys: &[GraphMlKey],
    edge_keys: &[GraphMlKey],
) -> String {
    use crate::jvm::{java_hash_map_order, string_hash};
    let order = |keys: &[GraphMlKey]| -> Vec<usize> {
        java_hash_map_order(
            &keys
                .iter()
                .map(|k| string_hash(&k.name))
                .collect::<Vec<_>>(),
        )
    };
    let (node_order, edge_order) = (order(node_keys), order(edge_keys));
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<graphml xmlns=\"http://graphml.graphdrawing.org/xmlns/graphml\"\nxmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"  \nxsi:schemaLocation=\"http://graphml.graphdrawing.org/xmlns/graphml\">\n",
    );
    let spec = |out: &mut String, key: &GraphMlKey, domain: &str| {
        out.push_str(&format!("<key id=\"{}\" for=\"{domain}\"", key.name));
        if let Some(kind) = key.kind {
            out.push_str(&format!(" attr.name=\"{}\" attr.type=\"{kind}\"", key.name));
        }
        out.push_str("/>\n");
    };
    for &k in &node_order {
        spec(&mut out, &node_keys[k], "node");
    }
    for &k in &edge_order {
        spec(&mut out, &edge_keys[k], "edge");
    }
    out.push_str(if directed {
        "<graph edgedefault=\"directed\">\n"
    } else {
        "<graph edgedefault=\"undirected\">\n"
    });
    let element = |out: &mut String,
                   open: String,
                   tag: &str,
                   keys: &[GraphMlKey],
                   order: &[usize],
                   i: usize| {
        let data: Vec<String> = order
            .iter()
            .filter_map(|&k| {
                keys[k].values[i]
                    .as_ref()
                    .map(|v| format!("<data key=\"{}\">{v}</data>\n", keys[k].name))
            })
            .collect();
        if data.is_empty() {
            out.push_str(&format!("{open}/>\n"));
        } else {
            out.push_str(&format!("{open}>\n"));
            for d in data {
                out.push_str(&d);
            }
            out.push_str(&format!("</{tag}>\n"));
        }
    };
    for (i, id) in nodes.iter().enumerate() {
        element(
            &mut out,
            format!("<node id=\"{id}\""),
            "node",
            node_keys,
            &node_order,
            i,
        );
    }
    for (i, &(a, b)) in edges.iter().enumerate() {
        let open = format!("<edge source=\"{}\" target=\"{}\"", nodes[a], nodes[b]);
        element(&mut out, open, "edge", edge_keys, &edge_order, i);
    }
    out.push_str("</graph>\n</graphml>\n");
    out
}

/// A key of a GraphML file: its id, what it is for (`node`, `edge`, `graph` or `all`), its
/// attribute name and type, and its default value.
#[derive(Debug, Clone, Default)]
pub struct Key {
    pub id: String,
    pub domain: String,
    pub name: Option<String>,
    pub kind: Option<String>,
    pub default: Option<String>,
}

/// A node or an edge of a GraphML file: its id, an edge's ends and whether it says it is
/// directed, and its data by key, in the file's order.
#[derive(Debug, Clone, Default)]
pub struct Element {
    pub id: String,
    pub source: String,
    pub target: String,
    pub directed: Option<bool>,
    pub data: Vec<(String, String)>,
}

/// A GraphML file's keys, default edge direction, nodes and edges.
#[derive(Debug, Clone, Default)]
pub struct GraphMl {
    pub keys: Vec<Key>,
    pub directed: bool,
    pub nodes: Vec<Element>,
    pub edges: Vec<Element>,
}

/// A GraphML file read as XML. Where the XML goes wrong, the reading stops and keeps what it
/// read, the element it was in with its data so far, as the extension's library does
/// (NetLogo's own files can hold a `<` or `&` unescaped).
pub fn parse_graphml(text: &str) -> GraphMl {
    use quick_xml::Reader;
    use quick_xml::events::{BytesStart, Event};
    let mut reader = Reader::from_str(text);
    let mut doc = GraphMl::default();
    let mut key: Option<usize> = None;
    let mut in_default = false;
    let mut element: Option<(bool, Element)> = None;
    let mut data: Option<(String, String)> = None;
    let attr = |e: &BytesStart<'_>, name: &str| -> Option<String> {
        e.attributes()
            .flatten()
            .find(|a| a.key.as_ref() == name.as_bytes())
            .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
    };
    let new_element = |e: &BytesStart<'_>, node: bool| -> Element {
        Element {
            id: attr(e, "id").unwrap_or_default(),
            source: if node {
                String::new()
            } else {
                attr(e, "source").unwrap_or_default()
            },
            target: if node {
                String::new()
            } else {
                attr(e, "target").unwrap_or_default()
            },
            directed: attr(e, "directed").map(|d| d == "true"),
            data: Vec::new(),
        }
    };
    while let Ok(event) = reader.read_event() {
        let empty = matches!(event, Event::Empty(_));
        match event {
            Event::Eof => break,
            Event::Start(e) | Event::Empty(e) => match e.local_name().as_ref() {
                b"key" => {
                    doc.keys.push(Key {
                        id: attr(&e, "id").unwrap_or_default(),
                        domain: attr(&e, "for").unwrap_or_else(|| "all".into()),
                        name: attr(&e, "attr.name"),
                        kind: attr(&e, "attr.type"),
                        default: None,
                    });
                    key = (!empty).then(|| doc.keys.len() - 1);
                }
                b"default" => in_default = !empty,
                b"graph" => doc.directed = attr(&e, "edgedefault").as_deref() == Some("directed"),
                tag @ (b"node" | b"edge") => {
                    let el = new_element(&e, tag == b"node");
                    if empty {
                        if tag == b"node" {
                            doc.nodes.push(el);
                        } else {
                            doc.edges.push(el);
                        }
                    } else {
                        element = Some((tag == b"node", el));
                    }
                }
                b"data" if !empty => {
                    data = Some((attr(&e, "key").unwrap_or_default(), String::new()))
                }
                _ => {}
            },
            Event::Text(_) | Event::GeneralRef(_) | Event::CData(_) => {
                let text = match &event {
                    Event::Text(t) => t.xml10_content().ok().map(|t| t.into_owned()),
                    Event::CData(t) => t.xml10_content().ok().map(|t| t.into_owned()),
                    Event::GeneralRef(r) => match r.resolve_char_ref() {
                        Ok(Some(c)) => Some(c.to_string()),
                        Ok(None) => r
                            .decode()
                            .ok()
                            .and_then(|name| quick_xml::escape::resolve_predefined_entity(&name))
                            .map(str::to_string),
                        Err(_) => None,
                    },
                    _ => None,
                };
                // A reference to an entity XML doesn't define is an error.
                let Some(text) = text else {
                    break;
                };
                if let Some((_, value)) = data.as_mut() {
                    value.push_str(&text);
                } else if in_default && let Some(k) = key {
                    doc.keys[k]
                        .default
                        .get_or_insert_with(String::new)
                        .push_str(&text);
                }
            }
            Event::End(e) => match e.local_name().as_ref() {
                b"key" => key = None,
                b"default" => in_default = false,
                b"data" => {
                    if let (Some(d), Some((_, el))) = (data.take(), element.as_mut()) {
                        el.data.push(d);
                    }
                }
                b"node" | b"edge" => {
                    if let Some((node, el)) = element.take() {
                        if node {
                            doc.nodes.push(el);
                        } else {
                            doc.edges.push(el);
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    // An element cut short by an error stands with what it had.
    if let (Some(d), Some((_, el))) = (data.take(), element.as_mut()) {
        el.data.push(d);
    }
    if let Some((node, el)) = element.take() {
        if node {
            doc.nodes.push(el);
        } else {
            doc.edges.push(el);
        }
    }
    doc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrices_round_trip() {
        let text = matrix_text(3, [(0, 1), (1, 0), (2, 0)].into_iter());
        assert_eq!(text, "0.00 1.00 0.00\n1.00 0.00 0.00\n1.00 0.00 0.00\n");
        let rows = parse_matrix(&text).unwrap();
        assert_eq!(rows[2], vec![1.0, 0.0, 0.0]);
        assert!(parse_matrix("1 0\n0\n").is_err());
    }
}
