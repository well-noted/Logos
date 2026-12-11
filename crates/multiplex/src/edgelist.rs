//! Extended edge lists, the format of muxViz that the Alaska data use: one link per line as
//! `nodeFrom layerFrom nodeTo layerTo weight`, numbers separated by spaces, tabs or commas.
//! A line that starts with `#` is skipped, and so is a first line of column names (one with no
//! number in it). A row whose two layers differ is an interlayer link: it is kept in the list
//! and left out of the multiplex.
//!
//! A [`LayerKey`] says what each layer number is: one line per layer as
//! `number name directed|undirected attribute=value ...`, in the order the layers are to have.

use crate::network::{Edge, Error, Layer, Multiplex};

/// One line of an edge list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row {
    pub from: i64,
    pub layer_from: i64,
    pub to: i64,
    pub layer_to: i64,
    pub weight: f64,
}

impl Row {
    /// Whether the row joins two layers.
    pub fn is_interlayer(&self) -> bool {
        self.layer_from != self.layer_to
    }
}

/// An edge list, its rows in file order.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeList {
    pub rows: Vec<Row>,
}

impl EdgeList {
    /// Reads an edge list. A row with four numbers has the weight 1.
    pub fn parse(text: &str) -> Result<EdgeList, Error> {
        let mut rows = Vec::new();
        let mut first = true;
        // A file saved with a byte-order mark starts with one; it is not part of the first row.
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        for (number, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|field| !field.is_empty())
                .collect();
            if fields.is_empty() {
                continue;
            }
            // Column names have no number among them; a row with one bad field is an error.
            let column_names = first && fields.iter().all(|f| f.parse::<f64>().is_err());
            first = false;
            if column_names {
                continue;
            }
            let bad = |what: &str| {
                Error::Argument(format!("line {} of the edge list: {what}", number + 1))
            };
            if fields.len() != 4 && fields.len() != 5 {
                return Err(bad(
                    "a row is nodeFrom layerFrom nodeTo layerTo weight, or the first four",
                ));
            }
            let whole = |field: &str| -> Result<i64, Error> {
                let value: f64 = field
                    .parse()
                    .map_err(|_| bad(&format!("\"{field}\" is not a number")))?;
                if value.fract() != 0.0 || value.abs() > 9.0e15 {
                    return Err(bad(&format!("\"{field}\" is not a whole number")));
                }
                Ok(value as i64)
            };
            let weight = match fields.get(4) {
                Some(field) => {
                    let value: f64 = field
                        .parse()
                        .map_err(|_| bad(&format!("\"{field}\" is not a number")))?;
                    if !value.is_finite() {
                        return Err(bad(&format!("the weight {field} is not a number")));
                    }
                    value
                }
                None => 1.0,
            };
            rows.push(Row {
                from: whole(fields[0])?,
                layer_from: whole(fields[1])?,
                to: whole(fields[2])?,
                layer_to: whole(fields[3])?,
                weight,
            });
        }
        Ok(EdgeList { rows })
    }

    /// The node numbers of the rows, each once, in rising order.
    pub fn nodes(&self) -> Vec<i64> {
        let mut nodes: Vec<i64> = self.rows.iter().flat_map(|r| [r.from, r.to]).collect();
        nodes.sort_unstable();
        nodes.dedup();
        nodes
    }

    /// The layer numbers of the rows, each once, in rising order.
    pub fn layers(&self) -> Vec<i64> {
        let mut layers: Vec<i64> = self
            .rows
            .iter()
            .flat_map(|r| [r.layer_from, r.layer_to])
            .collect();
        layers.sort_unstable();
        layers.dedup();
        layers
    }

    /// The rows that join two layers.
    pub fn interlayer(&self) -> Vec<Row> {
        self.rows
            .iter()
            .filter(|r| r.is_interlayer())
            .copied()
            .collect()
    }

    /// The multiplex of the rows within layers: the nodes are the list's node numbers (as who
    /// numbers), the layers are the key's, in its order, each with its rows in file order. A
    /// row in a layer the key doesn't have is an error.
    pub fn multiplex(&self, key: &LayerKey) -> Result<Multiplex, Error> {
        self.multiplex_over(self.nodes(), key)
    }

    /// The same over nodes of the caller's choosing (in rising order), which must include
    /// every node of the rows: for a list that leaves out nodes without links.
    pub fn multiplex_over(&self, nodes: Vec<i64>, key: &LayerKey) -> Result<Multiplex, Error> {
        let mut layers: Vec<Layer> = key
            .layers
            .iter()
            .map(|k| {
                let mut layer = Layer::new(&k.name, k.directed, Vec::new());
                layer.attributes = k.attributes.clone();
                layer
            })
            .collect();
        for row in self.rows.iter().filter(|r| !r.is_interlayer()) {
            let place = key
                .layers
                .iter()
                .position(|k| k.number == row.layer_from)
                .ok_or_else(|| {
                    Error::Argument(format!(
                        "the edge list has a layer {} that the layer key doesn't",
                        row.layer_from
                    ))
                })?;
            let end = |who: i64| {
                nodes
                    .binary_search(&who)
                    .map_err(|_| Error::UnknownNode(who))
            };
            layers[place].edges.push(Edge {
                from: end(row.from)?,
                to: end(row.to)?,
                weight: row.weight,
            });
        }
        Multiplex::new(nodes, layers)
    }

    /// The edge list of a multiplex: every link as a row, layer by layer, the layers numbered
    /// from 1 in context order and the nodes by their who numbers.
    pub fn of(net: &Multiplex) -> EdgeList {
        let mut rows = Vec::new();
        for (place, layer) in net.layers().iter().enumerate() {
            let number = place as i64 + 1;
            for edge in &layer.edges {
                rows.push(Row {
                    from: net.who()[edge.from],
                    layer_from: number,
                    to: net.who()[edge.to],
                    layer_to: number,
                    weight: edge.weight,
                });
            }
        }
        EdgeList { rows }
    }

    /// The list as text, one row per line, numbers separated by one space. A weight is written
    /// with the fewest digits that read back as the same number.
    pub fn write(&self) -> String {
        let mut text = String::new();
        for row in &self.rows {
            text.push_str(&format!(
                "{} {} {} {} {}\n",
                row.from, row.layer_from, row.to, row.layer_to, row.weight
            ));
        }
        text
    }
}

/// What one layer number is.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyLayer {
    pub number: i64,
    pub name: String,
    pub directed: bool,
    pub attributes: Vec<(String, String)>,
}

/// What each layer number of an edge list is, in the order the layers are to have.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerKey {
    pub layers: Vec<KeyLayer>,
}

impl LayerKey {
    /// Reads a key: one line per layer as `number name directed|undirected attribute=value
    /// ...`; lines that start with `#` are skipped. Names and values have no spaces. An
    /// attribute given twice keeps its last value.
    pub fn parse(text: &str) -> Result<LayerKey, Error> {
        let mut layers: Vec<KeyLayer> = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let bad = |what: &str| {
                Error::Argument(format!("line {} of the layer key: {what}", number + 1))
            };
            let mut fields = line.split_whitespace();
            let layer: i64 = fields
                .next()
                .and_then(|field| field.parse().ok())
                .ok_or_else(|| bad("a line starts with the layer's number"))?;
            let name = fields.next().ok_or_else(|| bad("the layer has no name"))?;
            let directed = match fields.next() {
                Some("directed") => true,
                Some("undirected") => false,
                _ => return Err(bad("after the name comes \"directed\" or \"undirected\"")),
            };
            let mut attributes: Vec<(String, String)> = Vec::new();
            for field in fields {
                let (attribute, value) = field
                    .split_once('=')
                    .ok_or_else(|| bad(&format!("\"{field}\" is not attribute=value")))?;
                match attributes.iter_mut().find(|(a, _)| a == attribute) {
                    Some(entry) => entry.1 = value.to_string(),
                    None => attributes.push((attribute.to_string(), value.to_string())),
                }
            }
            if layers.iter().any(|k| k.number == layer || k.name == name) {
                return Err(bad("the layer's number or name is used twice"));
            }
            layers.push(KeyLayer {
                number: layer,
                name: name.to_string(),
                directed,
                attributes,
            });
        }
        Ok(LayerKey { layers })
    }

    /// A key that only names the layers: `layer-1`, `layer-2` and so on by their numbers, in
    /// the order given, without attributes.
    pub fn plain(numbers: &[i64], directed: bool) -> LayerKey {
        LayerKey {
            layers: numbers
                .iter()
                .map(|&number| KeyLayer {
                    number,
                    name: format!("layer-{number}"),
                    directed,
                    attributes: Vec::new(),
                })
                .collect(),
        }
    }

    /// The key of a multiplex, its layers numbered from 1 in context order.
    pub fn of(net: &Multiplex) -> LayerKey {
        LayerKey {
            layers: net
                .layers()
                .iter()
                .enumerate()
                .map(|(place, layer)| KeyLayer {
                    number: place as i64 + 1,
                    name: layer.name.clone(),
                    directed: layer.directed,
                    attributes: layer.attributes.clone(),
                })
                .collect(),
        }
    }

    /// The key as text, one layer per line. An error when a name, an attribute or a value
    /// would not read back: one that is empty or has a space in it, or an attribute with `=`.
    pub fn write(&self) -> Result<String, Error> {
        let mut text = String::new();
        for layer in &self.layers {
            let words = std::iter::once(&layer.name)
                .chain(layer.attributes.iter().flat_map(|(a, v)| [a, v]));
            for word in words {
                if word.is_empty() || word.contains(char::is_whitespace) {
                    return Err(Error::Argument(format!(
                        "\"{word}\" can't go in a layer key: names and values are single words"
                    )));
                }
            }
            if let Some((attribute, _)) = layer.attributes.iter().find(|(a, _)| a.contains('=')) {
                return Err(Error::Argument(format!(
                    "\"{attribute}\" can't go in a layer key: an attribute's name has no ="
                )));
            }
            text.push_str(&format!(
                "{} {} {}",
                layer.number,
                layer.name,
                if layer.directed {
                    "directed"
                } else {
                    "undirected"
                }
            ));
            for (attribute, value) in &layer.attributes {
                text.push_str(&format!(" {attribute}={value}"));
            }
            text.push('\n');
        }
        Ok(text)
    }
}
