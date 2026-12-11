//! Widget colors: the `; @widget-color` lines (docs/widget-colors.md, a format any
//! NetLogo-compatible tool can read).
//!
//! An author can color-coordinate a model's controls (every wolf setting violet, every sheep
//! setting orange) with a comment line in the model's code per widget,
//!
//! ```text
//! ; @widget-color wolf-gain-from-food violet
//! ```
//!
//! naming the widget by its variable (a slider, switch, chooser or input box) and a color in
//! NetLogo's own vocabulary: one of its 14 base color names ([`NAMES`]), a NetLogo color number
//! (`105`, `15.5`: its hue family is the base name it belongs to), or `#rrggbb`. A tool draws a name
//! or a number in a shade that reads in its theme; a hex as given. The line is a comment, so
//! NetLogo 7.0.4 keeps it and ignores it (the model opens and runs there unchanged), the compiler
//! ignores it (changing one is no change to apply), and it is no part of the model's stamp (a
//! widget's look never changes results). It follows the variable when that is renamed and goes when
//! the widget does.

use crate::labels::{declared_with, parse_with, rename_with, same_name, set_with, strip_with};
use crate::{Nlogox, WidgetEditError};

/// The tag of a color line, as written after the semicolon.
pub const TAG: &str = "@widget-color";

/// The widget elements that can have a color: the ones with a variable.
pub const COLORED: &[&str] = &["slider", "switch", "chooser", "input"];

/// NetLogo's 14 base color names, in the order of their numbers: `gray` is 5, `red` 15, ... `pink`
/// 135. A color number's hue family is `NAMES[(n mod 140) / 10]`.
pub const NAMES: &[&str] = &[
    "gray",
    "red",
    "orange",
    "brown",
    "yellow",
    "green",
    "lime",
    "turquoise",
    "cyan",
    "sky",
    "blue",
    "violet",
    "magenta",
    "pink",
];

/// Other spellings a reader accepts, and the base name each stands for. A writer writes the base
/// name.
pub const ALIASES: &[(&str, &str)] = &[
    ("grey", "gray"),
    ("teal", "turquoise"),
    ("purple", "violet"),
];

/// A color as the code should carry it: a base name in lower case (an alias as its base name), a
/// NetLogo color number as written (`105`, `15.5`, `-3`), or `#rrggbb` in lower case; `None` for
/// anything else.
pub fn normalize(color: &str) -> Option<String> {
    let c = color.trim().to_ascii_lowercase();
    let c = ALIASES
        .iter()
        .find(|(a, _)| *a == c)
        .map_or(c.clone(), |(_, n)| (*n).to_owned());
    if NAMES.contains(&c.as_str()) {
        return Some(c);
    }
    if number(&c).is_some() {
        return Some(c);
    }
    let hex = c.strip_prefix('#')?;
    (hex.len() == 6 && hex.chars().all(|ch| ch.is_ascii_hexdigit())).then_some(c)
}

/// A NetLogo color number: digits with an optional sign and decimal part, finite.
fn number(c: &str) -> Option<f64> {
    let body = c.strip_prefix('-').unwrap_or(c);
    let (int, frac) = body.split_once('.').unwrap_or((body, "0"));
    if int.is_empty()
        || !int.chars().all(|d| d.is_ascii_digit())
        || frac.is_empty()
        || !frac.chars().all(|d| d.is_ascii_digit())
    {
        return None;
    }
    c.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// The base name of a color: itself for a name, its hue family for a NetLogo number (wrapped into
/// 0 to 140 the way NetLogo wraps colors), `None` for a hex color.
pub fn family(color: &str) -> Option<&'static str> {
    let c = normalize(color)?;
    if let Some(n) = NAMES.iter().find(|n| **n == c) {
        return Some(n);
    }
    let v = number(&c)?.rem_euclid(140.0);
    NAMES.get((v / 10.0).floor() as usize).copied()
}

/// The colors the code declares, as (variable, color): the first line for each variable counts,
/// and a line whose color isn't one Logos reads is left out.
pub fn parse(code: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (v, c) in parse_with(TAG, code) {
        // parse_with keeps the first line per variable, so a bad first line hides later ones,
        // as a second label line is ignored.
        if let Some(c) = normalize(&c) {
            out.push((v, c));
        }
    }
    out
}

/// The code without its color lines.
pub fn strip(code: &str) -> String {
    strip_with(TAG, code)
}

/// Whether a line of code is a color line (for the stamp, which leaves them out).
pub fn is_color_line(line: &str) -> bool {
    crate::labels::tagged_with(TAG, line).is_some()
}

/// The code with the color of `variable` set (its line changed in place, or added after the last
/// color line or at the end of the code), or its lines removed for `None`.
pub fn set(code: &str, variable: &str, color: Option<&str>) -> String {
    set_with(TAG, code, variable, color)
}

/// The code with the color of `from` moved to `to` (a variable renamed).
pub fn rename(code: &str, from: &str, to: &str) -> String {
    rename_with(TAG, code, from, to)
}

/// The name the property sheet and the `model.set_widget_attribute` tool use for a widget's
/// color: it writes the color line in the code, never an attribute in the file.
pub const LOGOS_COLOR_ATTRIBUTE: &str = "logosColor";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error(
    "\"{0}\" is not a widget color: use one of NetLogo's color names (gray, red, orange, brown, yellow, green, lime, turquoise, cyan, sky, blue, violet, magenta, pink), a NetLogo color number such as 105, or #rrggbb"
)]
pub struct BadColor(pub String);

impl Nlogox {
    /// The widget colors the model's code declares, as (variable, color).
    pub fn widget_colors(&self) -> Vec<(String, String)> {
        parse(&self.code().unwrap_or_default())
    }

    /// The variable of widget `index` when it is a kind that can have a color.
    fn colored_variable(&self, index: usize) -> Option<String> {
        let e = *self.widgets().get(index)?;
        if !COLORED.contains(&e.name.as_str()) {
            return None;
        }
        self.attribute_value(e, "variable")
            .filter(|v| !v.is_empty() && !v.contains(char::is_whitespace))
    }

    /// Sets the color of a slider, switch, chooser or input box (its `; @widget-color` line), or removes it for
    /// `None` or an empty text. The widget's element is not touched.
    pub fn set_widget_color(
        &mut self,
        index: usize,
        color: Option<&str>,
    ) -> Result<(), WidgetEditError> {
        let variable =
            self.colored_variable(index)
                .ok_or_else(|| match self.widgets().get(index) {
                    Some(e) => WidgetEditError::WrongKind {
                        index,
                        element: e.name.clone(),
                        what: "widget color",
                    },
                    None => WidgetEditError::NoSuchWidget(index),
                })?;
        let wanted = match color.map(str::trim).filter(|c| !c.is_empty()) {
            None => None,
            Some(c) => Some(
                normalize(c).ok_or_else(|| WidgetEditError::BadColor(BadColor(c.to_owned())))?,
            ),
        };
        let code = self.code()?;
        let new = set(&code, &variable, wanted.as_deref());
        if new != code {
            self.set_code(&new)?;
        }
        Ok(())
    }

    /// The variable of widget `index` is renamed to `to` (or the widget is gone, `None`): its
    /// color follows, or goes.
    pub(crate) fn move_color(
        &mut self,
        index: usize,
        to: Option<&str>,
    ) -> Result<(), WidgetEditError> {
        let Some(from) = self.colored_variable(index) else {
            return Ok(());
        };
        let code = self.code()?;
        if !code
            .lines()
            .any(|l| declared_with(TAG, l).is_some_and(|(v, _)| same_name(&v, &from)))
        {
            return Ok(());
        }
        let new = match to {
            Some(to) if to.is_empty() || to.contains(char::is_whitespace) => {
                set(&code, &from, None)
            }
            Some(to) => {
                let base = if same_name(to, &from) {
                    code.clone()
                } else {
                    set(&code, to, None)
                };
                rename(&base, &from, to)
            }
            None => set(&code, &from, None),
        };
        if new != code {
            self.set_code(&new)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model_with(code: &str) -> Nlogox {
        Nlogox::parse(format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n{WIDGETS}\n  </widgets>\n  <info></info>\n</model>\n"
        ))
        .unwrap()
    }

    const WIDGETS: &str = r#"    <slider x="1" step="1" y="1" max="9" width="5" display="wolf-gain" height="5" min="0" direction="Horizontal" default="1" variable="wolf-gain"></slider>
    <switch x="1" y="1" height="4" on="true" variable="show?" width="5" display="show?"></switch>
    <chooser x="1" y="1" height="4" variable="kind" current="0" width="5" display="kind"><choice type="string" value="x"></choice></chooser>
    <input x="1" y="1" height="4" variable="rate" width="5" multiline="false" type="number">1</input>
    <monitor x="1" precision="3" y="1" height="4" fontSize="11" width="5" display="m">ticks</monitor>"#;

    #[test]
    fn netlogo_names_numbers_and_hex_colors_are_read_and_others_are_not() {
        assert_eq!(normalize(" Violet ").as_deref(), Some("violet"));
        for n in NAMES {
            assert_eq!(normalize(n).as_deref(), Some(*n));
        }
        // Aliases are read as their base names, which is what a writer writes.
        assert_eq!(normalize("grey").as_deref(), Some("gray"));
        assert_eq!(normalize("Purple").as_deref(), Some("violet"));
        assert_eq!(normalize("teal").as_deref(), Some("turquoise"));
        assert_eq!(normalize("105").as_deref(), Some("105"));
        assert_eq!(normalize("15.5").as_deref(), Some("15.5"));
        assert_eq!(normalize("-3").as_deref(), Some("-3"));
        assert_eq!(normalize("#A1b2C3").as_deref(), Some("#a1b2c3"));
        for bad in [
            "#abc",
            "chartreuse",
            "#ggg000",
            "1e3",
            "5.",
            ".5",
            "1,5",
            "nan",
            "black",
            "white",
            "",
        ] {
            assert_eq!(normalize(bad), None, "{bad}");
        }
        // A number's hue family is NetLogo's: 105 is blue, 15.5 red, 0 to 9.9 gray, 140 wraps to
        // gray, -3 wraps to 137 (pink), 139.9 is pink.
        for (c, f) in [
            ("105", "blue"),
            ("15.5", "red"),
            ("0", "gray"),
            ("9.9", "gray"),
            ("140", "gray"),
            ("-3", "pink"),
            ("139.9", "pink"),
            ("55", "green"),
            ("65", "lime"),
            ("75", "turquoise"),
            ("85", "cyan"),
            ("95", "sky"),
            ("115", "violet"),
            ("125", "magenta"),
            ("lime", "lime"),
        ] {
            assert_eq!(family(c), Some(f), "{c}");
        }
        assert_eq!(family("#123456"), None);
        let code = "; @widget-color a red\n;; @widget-color b #00FF00\n; @widget-color c chartreuse\n; @widget-colors d red\n; @widget-color e 105\nto go end\n";
        assert_eq!(
            parse(code),
            [
                ("a".to_string(), "red".to_string()),
                ("b".to_string(), "#00ff00".to_string()),
                ("e".to_string(), "105".to_string())
            ]
        );
        assert_eq!(strip(code), "; @widget-colors d red\nto go end\n");
        assert!(is_color_line("  ; @widget-color a red"));
        assert!(!is_color_line("; @logos:label a red"));
        // The vendor-prefixed spelling is not read.
        assert!(parse("; @logos:color a red\n").is_empty());
    }

    #[test]
    fn every_widget_with_a_variable_takes_a_color_and_the_widget_shows_it() {
        let mut n = model_with("to go end\n");
        for (i, c) in [(0, "purple"), (1, "#123ABC"), (2, "Turquoise"), (3, "15.5")] {
            n.set_widget_color(i, Some(c)).unwrap();
        }
        assert_eq!(
            n.code().unwrap(),
            "to go end\n\n; @widget-color wolf-gain violet\n; @widget-color show? #123abc\n; @widget-color kind turquoise\n; @widget-color rate 15.5\n"
        );
        let colors: Vec<_> = n.typed_widgets().into_iter().map(|w| w.color).collect();
        assert_eq!(
            colors,
            [
                Some("violet".to_string()),
                Some("#123abc".to_string()),
                Some("turquoise".to_string()),
                Some("15.5".to_string()),
                None
            ]
        );
        // The elements themselves are as they were: NetLogo reads the same widgets.
        assert!(n.text().contains(r#"display="wolf-gain" height="5""#));
        assert!(matches!(
            n.set_widget_color(4, Some("red")),
            Err(WidgetEditError::WrongKind { .. })
        ));
        assert!(matches!(
            n.set_widget_color(0, Some("chartreuse")),
            Err(WidgetEditError::BadColor(_))
        ));
        n.set_widget_color(0, None).unwrap();
        n.set_widget_color(1, Some("")).unwrap();
        assert_eq!(
            n.code().unwrap(),
            "to go end\n\n; @widget-color kind turquoise\n; @widget-color rate 15.5\n"
        );
    }

    #[test]
    fn a_color_follows_its_variable_and_goes_with_its_widget() {
        let mut n = model_with(
            "to go end\n; @widget-color wolf-gain violet\n; @widget-color kind turquoise\n",
        );
        n.set_widget_attribute(0, "variable", "wolf-gain-from-food")
            .unwrap();
        assert!(
            n.code()
                .unwrap()
                .contains("; @widget-color wolf-gain-from-food violet\n")
        );
        assert_eq!(n.typed_widget(0).unwrap().color.as_deref(), Some("violet"));
        n.delete_widget(2).unwrap();
        assert!(!n.code().unwrap().contains("kind"));
        // The property sheet's field is a pseudo-attribute that writes the line, not the element.
        n.set_widget_attribute(0, LOGOS_COLOR_ATTRIBUTE, "orange")
            .unwrap();
        assert_eq!(n.typed_widget(0).unwrap().color.as_deref(), Some("orange"));
        assert!(!n.text().contains("logosColor=\""));
    }
}
