//! How a note of a concept chart looks: a boxed note or plain text anywhere on the chart, at
//! any size, in a font from a short list that works offline, bold, italic or underlined, in a
//! color, aligned, and turned to read up or down a column. A note without a style is drawn as
//! a sheet with a folded corner and small italic text.
//!
//! Words within a note can have styles of their own: the note's style then has `runs`, pieces
//! of its text in order, each with the bold, italic, underline, color and size that differ
//! from the note's.
//!
//! The app measures the text to draw it; [`NoteStyle::size`] estimates the same size for the
//! diagram the host gives (the assistant reads it, and edges attach to it).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A note's font. Each is a font the app bundles or a family every system has, since the app
/// loads no fonts from the web.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum NoteFont {
    /// The app's own sans serif (IBM Plex Sans).
    #[default]
    Sans,
    /// The system's interface font.
    System,
    /// The system's serif.
    Serif,
    /// The app's monospace (IBM Plex Mono).
    Mono,
    /// The system's handwriting font.
    Hand,
}

/// How the lines of a note line up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum TextAlign {
    Left,
    #[default]
    Center,
    Right,
}

/// A note turned a quarter turn, to label a column or a section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Vertical {
    /// Turned to the left: it reads from bottom to top.
    Up,
    /// Turned to the right: it reads from top to bottom.
    Down,
}

/// The style of a concept chart's note. Every field is optional; one left out has its
/// default, so `{}` is a note with the default look.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoteStyle {
    /// Plain text, with no box around it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plain: bool,
    /// The size of the text in pixels at 100% zoom, from 4 to 400; 12 when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<NoteFont>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    /// Left out, a boxed note is italic and plain text isn't.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    /// The text's color as `#rrggbb`; the theme's text color when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Centered when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<TextAlign>,
    /// Turned a quarter turn; left out, it reads across.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertical: Option<Vertical>,
    /// The width its lines wrap at, in pixels along the text (before it is turned). Left out,
    /// a boxed note is as wide as other blocks and plain text is as wide as its longest line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// The note's text in pieces, each with its own style, when some of its words differ from
    /// the rest; joined, their texts are the note's text exactly. Left out, the whole note has
    /// the style above.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<TextRun>,
}

/// A piece of a note's text with a style of its own; a field left out is the note's.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TextRun {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    /// `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// From 4 to 400 pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
}

/// Refuses a size out of range or a color that isn't `#rrggbb`.
fn check_size_color(size: Option<f64>, color: Option<&str>) -> Result<(), String> {
    if let Some(s) = size
        && !(MIN_SIZE..=MAX_SIZE).contains(&s)
    {
        return Err(format!(
            "a note's text size is from {MIN_SIZE} to {MAX_SIZE} pixels, not {s}"
        ));
    }
    if let Some(c) = color {
        let hex = c.strip_prefix('#').unwrap_or("");
        if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("a note's color is written #rrggbb, not \"{c}\""));
        }
    }
    Ok(())
}

/// The size of a note's text when its style doesn't set one.
pub const DEFAULT_SIZE: f64 = 12.0;
/// The smallest and largest text sizes.
pub const MIN_SIZE: f64 = 4.0;
pub const MAX_SIZE: f64 = 400.0;
/// The narrowest and widest a note's lines wrap.
pub const MIN_WIDTH: f64 = 16.0;
pub const MAX_WIDTH: f64 = 4000.0;

impl NoteStyle {
    /// Refuses values the chart can't draw: a size or width out of range, a color that isn't
    /// `#rrggbb`, or an empty run.
    pub fn check(&self) -> Result<(), String> {
        check_size_color(self.size, self.color.as_deref())?;
        for r in &self.runs {
            if r.text.is_empty() {
                return Err("a run of a note's text has no text".into());
            }
            check_size_color(r.size, r.color.as_deref())?;
        }
        if let Some(w) = self.width
            && !(MIN_WIDTH..=MAX_WIDTH).contains(&w)
        {
            return Err(format!(
                "a note's width is from {MIN_WIDTH} to {MAX_WIDTH} pixels, not {w}"
            ));
        }
        Ok(())
    }

    /// Whether the runs, if any, are the note's text `text` in pieces.
    pub fn runs_fit(&self, text: &str) -> bool {
        self.runs.is_empty()
            || self
                .runs
                .iter()
                .map(|r| r.text.as_str())
                .collect::<String>()
                == text
    }

    /// The text size it draws at.
    pub fn text_size(&self) -> f64 {
        self.size.unwrap_or(DEFAULT_SIZE)
    }

    /// About how wide and tall a note with this style is, drawn with `text`: lines wrapped at
    /// its width with an average character width, then turned when it is vertical. The app
    /// measures the text itself; this is close enough for the diagram the host gives.
    pub fn size(&self, text: &str) -> (f64, f64) {
        // Runs in bigger text make every line about as tall as the biggest.
        let size = self
            .runs
            .iter()
            .filter_map(|r| r.size)
            .fold(self.text_size(), f64::max);
        let char_w = size
            * match (self.font.unwrap_or_default(), self.bold) {
                (NoteFont::Mono, _) => 0.6,
                (_, true) => 0.58,
                _ => 0.53,
            };
        let line_h = (size * LINE_HEIGHT).round();
        let pad = if self.plain { PLAIN_PAD } else { BOX_PAD_X };
        let wrap = self.width.or((!self.plain).then_some(super::BLOCK_WIDTH));
        let per = wrap.map(|w| (((w - 2.0 * pad) / char_w).floor() as usize).max(1));
        let mut lines = 0usize;
        let mut longest = 0usize;
        for para in text.split('\n') {
            let n = para.chars().count();
            let rows = per.map_or(1, |p| n.div_ceil(p).max(1));
            lines += rows;
            longest = longest.max(per.map_or(n, |p| n.min(p)));
        }
        let w = wrap.unwrap_or(longest as f64 * char_w + 2.0 * pad).ceil();
        let h = if self.plain {
            lines as f64 * line_h + 2.0 * PLAIN_PAD
        } else {
            (lines as f64 * line_h + 2.0 * BOX_PAD_Y).max(super::concept::CONCEPT_HEIGHT)
        };
        match self.vertical {
            Some(_) => (h, w),
            None => (w, h),
        }
    }
}

/// A line's height as a multiple of the text size.
pub const LINE_HEIGHT: f64 = 1.2;
/// Room between plain text and its outline when it is selected.
pub const PLAIN_PAD: f64 = 4.0;
/// Room between a boxed note's text and its sides, and its top and bottom.
pub const BOX_PAD_X: f64 = 10.0;
pub const BOX_PAD_Y: f64 = 9.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_style_reads_and_writes_as_nothing() {
        let s: NoteStyle = serde_json::from_str("{}").unwrap();
        assert_eq!(s, NoteStyle::default());
        assert_eq!(serde_json::to_string(&s).unwrap(), "{}");
        // A boxed note with a short text is the size of other blocks.
        assert_eq!(s.size("A note"), (180.0, 56.0));
    }

    #[test]
    fn every_field_round_trips() {
        let json = r##"{"plain":true,"size":28.5,"font":"serif","bold":true,"italic":false,"underline":true,"color":"#aa3300","align":"left","vertical":"up","width":240.0}"##;
        let s: NoteStyle = serde_json::from_str(json).unwrap();
        assert!(s.plain && s.bold && s.underline);
        assert_eq!(s.font, Some(NoteFont::Serif));
        assert_eq!(s.italic, Some(false));
        assert_eq!(s.align, Some(TextAlign::Left));
        assert_eq!(s.vertical, Some(Vertical::Up));
        assert_eq!(serde_json::to_string(&s).unwrap(), json);
        assert!(serde_json::from_str::<NoteStyle>(r#"{"weight":700}"#).is_err());
    }

    #[test]
    fn check_refuses_what_cannot_be_drawn() {
        let ok = NoteStyle {
            size: Some(4.0),
            width: Some(4000.0),
            color: Some("#A0b1C2".into()),
            ..NoteStyle::default()
        };
        assert!(ok.check().is_ok());
        let size = NoteStyle {
            size: Some(401.0),
            ..NoteStyle::default()
        };
        assert!(size.check().unwrap_err().contains("text size"));
        let width = NoteStyle {
            width: Some(2.0),
            ..NoteStyle::default()
        };
        assert!(width.check().unwrap_err().contains("width"));
        for c in ["red", "#abc", "#12345g", "123456"] {
            let s = NoteStyle {
                color: Some(c.into()),
                ..NoteStyle::default()
            };
            assert!(s.check().is_err(), "{c}");
        }
    }

    #[test]
    fn plain_text_is_as_wide_as_its_longest_line_and_turns() {
        let s = NoteStyle {
            plain: true,
            size: Some(20.0),
            ..NoteStyle::default()
        };
        let (w, h) = s.size("Harvest\nSeason");
        // Seven characters at 0.53 of the size, and two lines of 24 pixels.
        assert_eq!(w, (7.0 * 20.0 * 0.53 + 8.0_f64).ceil());
        assert_eq!(h, 2.0 * 24.0 + 8.0);
        let up = NoteStyle {
            vertical: Some(Vertical::Up),
            ..s.clone()
        };
        assert_eq!(up.size("Harvest\nSeason"), (h, w));
        // A width wraps the lines.
        let narrow = NoteStyle {
            width: Some(60.0),
            ..s
        };
        let (w2, h2) = narrow.size("Harvest season");
        assert_eq!(w2, 60.0);
        assert!(h2 > h, "{h2}");
    }

    use super::super::concept::ConceptEdit;
    use super::super::{FlowFile, diagram};

    fn edits(json: &str) -> Vec<ConceptEdit> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn chart_edits_set_check_and_clear_a_notes_style() {
        let mut f = FlowFile::default();
        f.edit_concepts(&edits(
            r##"[
  { "op": "add", "block": { "id": "concept:1", "kind": "note", "name": "Harvest", "x": 0, "y": 0,
    "style": { "plain": true, "size": 32, "bold": true, "vertical": "up" } } },
  { "op": "add", "block": { "id": "concept:2", "kind": "state", "name": "Fish stock", "x": 0, "y": 120 } },
  { "op": "add", "block": { "id": "concept:3", "kind": "note", "name": "Ask about quotas", "x": 300, "y": 0 } }
]"##,
        ))
        .unwrap();
        let style =
            |f: &FlowFile, id: &str| f.planned.iter().find(|p| p.id == id).unwrap().style.clone();
        let s = style(&f, "concept:1").unwrap();
        assert!(s.plain && s.bold);
        assert_eq!((s.size, s.vertical), (Some(32.0), Some(Vertical::Up)));
        assert_eq!(style(&f, "concept:3"), None);

        // A change replaces the whole style.
        f.edit_concepts(&edits(
            r##"[{ "op": "change", "id": "concept:3", "style": { "font": "serif", "color": "#1565c0", "align": "left", "italic": false, "underline": true, "width": 260 } }]"##,
        ))
        .unwrap();
        let s = style(&f, "concept:3").unwrap();
        assert_eq!(
            (s.font, s.align, s.italic),
            (Some(NoteFont::Serif), Some(TextAlign::Left), Some(false))
        );
        assert!(!s.plain && s.underline);

        // What can't be drawn, or a style on a block that isn't a note, changes nothing.
        let before = f.clone();
        for bad in [
            r##"[{ "op": "change", "id": "concept:3", "style": { "size": 0 } }]"##,
            r##"[{ "op": "change", "id": "concept:3", "style": { "color": "blue" } }]"##,
            r##"[{ "op": "change", "id": "concept:2", "style": { "bold": true } }]"##,
            r##"[{ "op": "add", "block": { "id": "concept:4", "kind": "state", "name": "Price", "x": 0, "y": 0, "style": {} } }]"##,
        ] {
            assert!(f.edit_concepts(&edits(bad)).is_err(), "{bad}");
            assert_eq!(f, before);
        }

        // An empty style is none, and a note made another kind loses its style.
        f.edit_concepts(&edits(
            r#"[{ "op": "change", "id": "concept:3", "style": {} }]"#,
        ))
        .unwrap();
        assert_eq!(style(&f, "concept:3"), None);
        f.edit_concepts(&edits(
            r#"[{ "op": "change", "id": "concept:1", "kind": "social" }]"#,
        ))
        .unwrap();
        assert_eq!(style(&f, "concept:1"), None);
    }

    #[test]
    fn older_files_read_as_before_and_styles_round_trip() {
        let old = r#"{
  "format": "logos-flow",
  "version": 2,
  "planned": [ { "id": "concept:1", "kind": "note", "name": "Ask about quotas", "x": 5.0, "y": 6.0 } ]
}"#;
        let f = FlowFile::parse(old).unwrap();
        assert_eq!(f.planned[0].style, None);
        let text = f.to_json();
        assert!(!text.contains("style"), "{text}");
        assert_eq!(FlowFile::parse(&text).unwrap(), f);

        let mut g = f.clone();
        g.edit_concepts(&edits(
            r##"[{ "op": "change", "id": "concept:1", "style": { "plain": true, "size": 40, "font": "hand", "vertical": "down" } }]"##,
        ))
        .unwrap();
        let text = g.to_json();
        assert!(text.contains("\"style\""), "{text}");
        assert_eq!(FlowFile::parse(&text).unwrap(), g);
    }

    #[test]
    fn a_styled_note_is_the_size_of_its_text() {
        let mut f = FlowFile::default();
        f.edit_concepts(&edits(
            r##"[
  { "op": "add", "block": { "id": "concept:1", "kind": "note", "name": "Ask about quotas", "x": 0, "y": 0 } },
  { "op": "add", "block": { "id": "concept:2", "kind": "note", "name": "Each year", "x": 0, "y": 100,
    "style": { "plain": true, "size": 30, "vertical": "up" } } }
]"##,
        ))
        .unwrap();
        let blank = logos_nlogox::Nlogox::parse(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[]]></code>\n  <widgets>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n",
        )
        .unwrap();
        let d = diagram(&blank, &[], Some(&f));
        let b = |id: &str| d.blocks.iter().find(|b| b.id == id).unwrap();
        // A note without a style is drawn in the default look.
        assert_eq!((b("concept:1").width, b("concept:1").height), (180.0, 56.0));
        assert_eq!(b("concept:1").style, None);
        let s = b("concept:2").style.clone().unwrap();
        let (w, h) = s.size("Each year");
        assert_eq!((b("concept:2").width, b("concept:2").height), (w, h));
        // Turned up, it is taller than it is wide.
        assert!(h > w, "{w} x {h}");
    }

    #[test]
    fn runs_style_some_words_and_must_be_the_notes_text() {
        let mut f = FlowFile::default();
        f.edit_concepts(&edits(
            r##"[
  { "op": "add", "block": { "id": "concept:1", "kind": "note", "name": "Plow more when wheat is cheap", "x": 0, "y": 0,
    "style": { "plain": true, "runs": [ { "text": "Plow " }, { "text": "more", "bold": true, "color": "#c62828" },
      { "text": " when wheat is " }, { "text": "cheap", "italic": true, "size": 20 } ] } } }
]"##,
        ))
        .unwrap();
        let style = |f: &FlowFile| f.planned[0].style.clone();
        let s = style(&f).unwrap();
        assert_eq!(s.runs.len(), 4);
        assert_eq!(
            (s.runs[1].bold, s.runs[1].color.as_deref()),
            (Some(true), Some("#c62828"))
        );
        // The file keeps the runs, and reads them back.
        let text = f.to_json();
        assert!(text.contains("\"runs\""), "{text}");
        assert_eq!(FlowFile::parse(&text).unwrap().planned, f.planned);
        // Bigger words make the note taller.
        let plain = NoteStyle {
            plain: true,
            ..NoteStyle::default()
        };
        assert!(s.size(&f.planned[0].name).1 > plain.size(&f.planned[0].name).1);

        // Runs that aren't the note's text, an empty run or a bad color change nothing.
        let before = f.clone();
        for bad in [
            r##"[{ "op": "change", "id": "concept:1", "style": { "runs": [ { "text": "Plow" } ] } }]"##,
            r##"[{ "op": "change", "id": "concept:1", "style": { "runs": [ { "text": "" }, { "text": "Plow more when wheat is cheap" } ] } }]"##,
            r##"[{ "op": "change", "id": "concept:1", "style": { "runs": [ { "text": "Plow more when wheat is cheap", "color": "red" } ] } }]"##,
        ] {
            assert!(f.edit_concepts(&edits(bad)).is_err(), "{bad}");
            assert_eq!(f, before);
        }

        // New words with new runs keep them; new words alone drop the old words' styles
        // and keep the rest of the style.
        f.edit_concepts(&edits(
            r##"[{ "op": "change", "id": "concept:1", "name": "Plow less", "style": { "plain": true, "runs": [ { "text": "Plow " }, { "text": "less", "underline": true } ] } }]"##,
        ))
        .unwrap();
        assert_eq!(style(&f).unwrap().runs[1].underline, Some(true));
        f.edit_concepts(&edits(
            r#"[{ "op": "change", "id": "concept:1", "name": "Plow nothing" }]"#,
        ))
        .unwrap();
        assert_eq!(
            style(&f),
            Some(NoteStyle {
                plain: true,
                ..NoteStyle::default()
            })
        );
    }
}
