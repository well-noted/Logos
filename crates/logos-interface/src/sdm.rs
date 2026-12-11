//! The procedures NetLogo's System Dynamics Modeler adds to a model that has a stock-and-flow
//! diagram (the `<systemDynamics>` section): `system-dynamics-setup`, `system-dynamics-go`,
//! `system-dynamics-do-plot`, a reporter for each flow and each variable, and globals for the
//! stocks, the constants and `dt`. NetLogo makes them when it reads the model and compiles them
//! with the model's code. The native engine compiles the same procedures, so the arithmetic
//! and its order are NetLogo's: which parts become globals and which reporters, the order of
//! the stocks (those with a constant starting value first, then by name), Euler's step with
//! every flow worked out before any stock changes, and each flow times `dt` follow what
//! NetLogo 7.0.4 does. The text is Logos's own.

use logos_nlogox::{Element, Nlogox};

/// One element of the diagram. The flows name their ends by their place among the diagram's
/// elements.
enum Part {
    Stock {
        name: String,
        initial: String,
        non_negative: bool,
    },
    Rate {
        name: String,
        expression: String,
        from: Option<usize>,
        to: Option<usize>,
    },
    Converter {
        name: String,
        expression: String,
    },
    /// A cloud (a source or sink outside the model), a link between elements, or anything else.
    Other,
}

/// The source the diagram adds to the model, or `None` when the model has no diagram.
pub fn source(nlogox: &Nlogox) -> Option<String> {
    let section = nlogox.section("systemDynamics")?;
    let attr = |e: &Element, name: &str| nlogox.attribute_value(e, name).unwrap_or_default();
    let text = |e: &Element| nlogox.element_text(e).unwrap_or_default().trim().to_owned();
    let place = |e: &Element, name: &str| attr(e, name).trim().parse::<usize>().ok();
    let parts: Vec<Part> = section
        .elements()
        .map(|e| match e.name.as_str() {
            "stock" => Part::Stock {
                name: attr(e, "name"),
                initial: text(e),
                non_negative: attr(e, "allowNegative").trim() == "false",
            },
            "rate" => Part::Rate {
                name: attr(e, "name"),
                expression: text(e),
                from: place(e, "startFigure"),
                to: place(e, "endFigure"),
            },
            "converter" => Part::Converter {
                name: attr(e, "name"),
                expression: text(e),
            },
            _ => Part::Other,
        })
        .collect();
    let dt = attr(section, "dt");
    let dt = if dt.trim().is_empty() {
        "1".to_owned()
    } else {
        dt.trim().to_owned()
    };
    Some(write(&parts, &dt))
}

/// A stock's name, for a flow's end: none for a cloud.
fn stock_at(parts: &[Part], i: Option<usize>) -> Option<&str> {
    match parts.get(i?) {
        Some(Part::Stock { name, .. }) => Some(name),
        _ => None,
    }
}

fn write(parts: &[Part], dt: &str) -> String {
    let mut stocks: Vec<(&str, &str, bool)> = Vec::new();
    let mut rates: Vec<(&str, &str, Option<&str>, Option<&str>)> = Vec::new();
    let mut constants: Vec<(&str, &str)> = Vec::new();
    let mut variables: Vec<(&str, &str)> = Vec::new();
    for p in parts {
        match p {
            Part::Stock {
                name,
                initial,
                non_negative,
            } if !name.is_empty() => stocks.push((name, initial, *non_negative)),
            Part::Rate {
                name,
                expression,
                from,
                to,
            } if !name.is_empty() && !expression.is_empty() => {
                rates.push((
                    name,
                    expression,
                    stock_at(parts, *from),
                    stock_at(parts, *to),
                ));
            }
            Part::Converter { name, expression } if !name.is_empty() && !expression.is_empty() => {
                if is_literal(expression) {
                    constants.push((name, expression));
                } else {
                    variables.push((name, expression));
                }
            }
            _ => {}
        }
    }
    // Stocks that start at a constant first, then by name; a stable sort keeps the file's order
    // for the rest.
    stocks.sort_by(|a, b| {
        (!is_literal(a.1), a.0.to_uppercase()).cmp(&(!is_literal(b.1), b.0.to_uppercase()))
    });

    let mut out = String::from(";; The System Dynamics Modeler's procedures (Logos)\nglobals [\n");
    for (name, _) in &constants {
        out += &format!("  {name}\n");
    }
    for (name, ..) in &stocks {
        out += &format!("  {name}\n");
    }
    out += "  dt\n]\n\nto system-dynamics-setup\n  reset-ticks\n";
    out += &format!("  set dt {dt}\n");
    for (name, expression) in &constants {
        out += &format!("  set {name} {expression}\n");
    }
    for (name, initial, _) in &stocks {
        let initial = if initial.is_empty() { "0" } else { initial };
        out += &format!("  set {name} {initial}\n");
    }
    out += "end\n\nto system-dynamics-go\n";
    // Every variable and flow once, before any stock changes.
    for (name, _) in &variables {
        out += &format!("  let local-{name} {name}\n");
    }
    for (name, ..) in &rates {
        out += &format!("  let local-{name} {name}\n");
    }
    for (name, _, non_negative) in &stocks {
        let mut sum = format!("{name} ");
        for (rate, _, from, to) in &rates {
            if *from == Some(*name) {
                sum += &format!("- local-{rate} ");
            }
            if *to == Some(*name) {
                sum += &format!("+ local-{rate} ");
            }
        }
        if *non_negative {
            out += &format!("  let new-{name} max (list 0 ({sum}))\n");
        } else {
            out += &format!("  let new-{name} ({sum})\n");
        }
    }
    for (name, ..) in &stocks {
        out += &format!("  set {name} new-{name}\n");
    }
    out += "  tick-advance dt\nend\n\nto system-dynamics-do-plot\n";
    for (name, ..) in &stocks {
        out += &format!(
            "  if plot-pen-exists? \"{name}\" [\n    set-current-plot-pen \"{name}\"\n    plotxy ticks {name}\n  ]\n"
        );
    }
    out += "end\n";
    // A flow is its expression times dt; the line break lets the expression end in a comment.
    for (name, expression, ..) in &rates {
        out += &format!("\nto-report {name}\n  report ( {expression}\n  ) * dt\nend\n");
    }
    for (name, expression) in &variables {
        out += &format!("\nto-report {name}\n  report {expression}\nend\n");
    }
    out
}

/// Whether text is a constant NetLogo reads as a value (`read-from-string` would): a number,
/// true or false, a string, or a list.
fn is_literal(text: &str) -> bool {
    let t = text.trim();
    if t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("false") {
        return true;
    }
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        return true;
    }
    if t.starts_with('[') && t.ends_with(']') {
        return true;
    }
    let number_chars = t
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | 'e' | 'E'));
    number_chars && t.chars().any(|c| c.is_ascii_digit()) && t.parse::<f64>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIAGRAM: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[]]></code>
  <widgets></widgets>
  <info></info>
  <systemDynamics dt="0.5">
    <stock name="sheep" allowNegative="false" x="0" y="0">100</stock>
    <stock name="grass" allowNegative="true" x="0" y="0">sheep * 2</stock>
    <reservoir x="0" y="0"></reservoir>
    <rate name="births" bivalent="false" startFigure="2" endFigure="0">sheep * rate</rate>
    <rate name="eaten" bivalent="false" startFigure="1" endFigure="0">sheep</rate>
    <converter name="rate" x="0" y="0">.04</converter>
    <converter name="half" x="0" y="0">rate / 2</converter>
    <binding startFigure="5" endFigure="3"></binding>
  </systemDynamics>
</model>
"#;

    #[test]
    fn the_diagram_becomes_procedures() {
        let nlogox = Nlogox::parse(DIAGRAM.to_owned()).unwrap();
        let s = source(&nlogox).unwrap();
        // The constant is a global; the stock with a constant start comes first.
        assert!(
            s.contains("globals [\n  rate\n  sheep\n  grass\n  dt\n]"),
            "{s}"
        );
        assert!(
            s.contains("  set dt 0.5\n  set rate .04\n  set sheep 100\n  set grass sheep * 2\n"),
            "{s}"
        );
        assert!(
            s.contains(
                "  let local-half half\n  let local-births births\n  let local-eaten eaten\n"
            ),
            "{s}"
        );
        assert!(
            s.contains("  let new-sheep max (list 0 (sheep + local-births + local-eaten ))\n"),
            "{s}"
        );
        assert!(
            s.contains("  let new-grass (grass - local-eaten )\n"),
            "{s}"
        );
        assert!(
            s.contains("to-report births\n  report ( sheep * rate\n  ) * dt\nend"),
            "{s}"
        );
        assert!(s.contains("to-report half\n  report rate / 2\nend"), "{s}");
    }

    #[test]
    fn literals() {
        for t in [".04", "3.0E-4", "-5", "100", "true", "\"a\"", "[1 2]"] {
            assert!(is_literal(t), "{t}");
        }
        for t in ["growth-rate-slider", "sheep * 2", "e", "-", ""] {
            assert!(!is_literal(t), "{t}");
        }
    }
}
