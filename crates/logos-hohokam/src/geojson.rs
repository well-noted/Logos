//! The canal layer as GeoJSON: LineString features in the world's own projection (a `.prj`
//! beside the file names it), each with the properties the model reads: `canal_id`, `name`, `order`, `source`, `confidence`, `method`, and `length_m`.

/// One canal, or one segment of one.
#[derive(Clone, Debug, PartialEq)]
pub struct CanalFeature {
    pub canal_id: String,
    pub name: String,
    /// `main`, `distributary` or `lateral`.
    pub order: String,
    /// `turney1929`, `osm`, `derived` or `drawn`.
    pub source: String,
    /// 0 to 1.
    pub confidence: f64,
    pub method: String,
    /// The line's points in the projection's units (meters).
    pub line: Vec<(f64, f64)>,
}

impl CanalFeature {
    pub fn length_m(&self) -> f64 {
        self.line
            .windows(2)
            .map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt())
            .sum()
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// The layer as GeoJSON text. Coordinates are written to the millimeter.
pub fn write(features: &[CanalFeature]) -> String {
    let mut out = String::from("{\"type\":\"FeatureCollection\",\"features\":[\n");
    for (i, f) in features.iter().enumerate() {
        let coords: Vec<String> = f
            .line
            .iter()
            .map(|(x, y)| format!("[{x:.3},{y:.3}]"))
            .collect();
        out.push_str(&format!(
            "{{\"type\":\"Feature\",\"properties\":{{\"canal_id\":\"{}\",\"name\":\"{}\",\"order\":\"{}\",\"source\":\"{}\",\"confidence\":{:.3},\"method\":\"{}\",\"length_m\":{:.1}}},\"geometry\":{{\"type\":\"LineString\",\"coordinates\":[{}]}}}}",
            escape(&f.canal_id),
            escape(&f.name),
            escape(&f.order),
            escape(&f.source),
            f.confidence,
            escape(&f.method),
            f.length_m(),
            coords.join(",")
        ));
        out.push_str(if i + 1 < features.len() { ",\n" } else { "\n" });
    }
    out.push_str("]}\n");
    out
}
