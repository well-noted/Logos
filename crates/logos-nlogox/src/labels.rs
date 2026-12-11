//! Widget labels and their variables.
//!
//! NetLogo 7.0.4 names the global of a slider and of a chooser from the widget's `display` text,
//! not from its `variable` (as observed in NetLogo's own application: a switch, an input
//! box, a monitor, a plot and a button are not affected: a switch is named by its variable, an
//! input box has no label, and the rest have no global). A model whose slider reads
//! `display="ridge-wear (assumption)" variable="ridge-wear"` therefore defines a global called
//! `RIDGE-WEAR (ASSUMPTION)`, and its code fails to compile in NetLogo with "Nothing named
//! RIDGE-WEAR has been defined". A reader that goes by `variable` alone would not see the problem.
//!
//! So the file's `display` of a slider or chooser is always its variable, and a label of the
//! user's own is a Logos-only label: a comment line in the model's code,
//!
//! ```text
//! ; @widget-label ridge-wear ridge-wear (assumption)
//! ```
//!
//! which the `.nlogox` carries with the model, NetLogo keeps and ignores (so NetLogo shows the
//! variable's name and the model compiles there), and Logos reads again to show the label on
//! the widget. It follows the variable when that is renamed and goes when the widget does.
//! Like `; @interface-background` it is a comment the compiler ignores, so changing one is no
//! change to apply.
//!
//! A file that already has a different `display` is reported, with a repair the user asks for
//! ([`Nlogox::repair_labels`]) that sets `display` to the variable and keeps the old text as the
//! Logos label; it never repairs on its own.

use crate::{Nlogox, WidgetEditError};

/// The widget elements NetLogo names by their label text, so their file label must be their variable.
pub const NAMED_BY_LABEL: &[&str] = &["slider", "chooser"];

/// The tag of a label line, as written after the semicolon. Labels are written with this spelling.
pub const TAG: &str = "@widget-label";

/// An older, vendor-prefixed spelling: still read (and replaced by [`TAG`] when a label is set), never written.
pub const LEGACY_TAG: &str = "@logos:label";

/// The older spelling of `tag`, if it has one.
fn legacy_of(tag: &str) -> Option<&'static str> {
    (tag == TAG).then_some(LEGACY_TAG)
}

/// A widget whose `display` differs from its variable (ignoring case, which NetLogo ignores).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct LabelMismatch {
    pub index: usize,
    /// `slider` or `chooser`.
    pub element: String,
    pub variable: String,
    /// The `display` text as the file has it.
    pub label: String,
}

/// What [`Nlogox::repair_labels`] did to one widget.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct LabelRepair {
    pub index: usize,
    pub element: String,
    pub variable: String,
    /// The `display` the file had.
    pub old_label: String,
    /// The Logos label the widget has now: the old text, or the Logos label it already had.
    pub label: String,
    /// The old text, when the widget already had a Logos label that was kept instead.
    pub dropped: Option<String>,
}

/// Whether a label and a variable are the same name to NetLogo, which ignores case (a slider
/// labeled `V` for variable `v` compiles; checked in NetLogo 7.0.4's own application).
pub fn same_name(label: &str, variable: &str) -> bool {
    label.to_lowercase() == variable.to_lowercase()
}

// ---- the directive lines in the code (pure string functions, as `logos_project::background`) ----

/// What follows `tag` on a line that carries it as a comment, or `None` for any other line (shared
/// with [`crate::colors`]).
pub(crate) fn tagged_with<'a>(tag: &str, line: &'a str) -> Option<&'a str> {
    let t = line.trim_start();
    if !t.starts_with(';') {
        return None;
    }
    let after_semicolon = t.trim_start_matches(';').trim_start();
    let rest = after_semicolon
        .strip_prefix(tag)
        .or_else(|| legacy_of(tag).and_then(|old| after_semicolon.strip_prefix(old)))?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then_some(rest)
}

/// The variable and the text a line declares, or `None` when it isn't a complete declaration.
pub(crate) fn declared_with(tag: &str, line: &str) -> Option<(String, String)> {
    let (variable, label) = tagged_with(tag, line)?
        .trim()
        .split_once(char::is_whitespace)?;
    let label = label.trim();
    (!label.is_empty()).then(|| (variable.to_string(), label.to_string()))
}

/// The labels the code declares, as (variable, label): the first line for each variable counts.
pub fn parse(code: &str) -> Vec<(String, String)> {
    parse_with(TAG, code)
}

pub(crate) fn parse_with(tag: &str, code: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for l in code.lines() {
        if let Some((v, text)) = declared_with(tag, l)
            && !out.iter().any(|(o, _)| same_name(o, &v))
        {
            out.push((v, text));
        }
    }
    out
}

/// The code without its label lines (every line that carries the tag), for telling whether the
/// code NetLogo compiles changed.
pub fn strip(code: &str) -> String {
    strip_with(TAG, code)
}

pub(crate) fn strip_with(tag: &str, code: &str) -> String {
    if !code.lines().any(|l| tagged_with(tag, l).is_some()) {
        return code.to_owned();
    }
    code.split_inclusive('\n')
        .filter(|l| tagged_with(tag, l).is_none())
        .collect()
}

fn ending_of(line: &str) -> &str {
    &line[line.trim_end_matches(['\r', '\n']).len()..]
}

/// The code with the label of `variable` set to `label` (changing its line in place and dropping
/// any others, or adding a line after the last label line, or at the end of the code), or with
/// its lines removed for `None`. A label is one line: its line breaks become spaces.
pub fn set(code: &str, variable: &str, label: Option<&str>) -> String {
    set_with(TAG, code, variable, label)
}

pub(crate) fn set_with(tag: &str, code: &str, variable: &str, label: Option<&str>) -> String {
    let tagged = |l: &str| tagged_with(tag, l).is_some();
    let declared = |l: &str| declared_with(tag, l);
    let eol = if code.contains("\r\n") { "\r\n" } else { "\n" };
    let mine = |l: &str| declared(l).is_some_and(|(v, _)| same_name(&v, variable));
    let Some(label) = label else {
        if !code.lines().any(mine) {
            return code.to_owned();
        }
        let out: String = code.split_inclusive('\n').filter(|l| !mine(l)).collect();
        // A line that was the last takes the one blank line setting it added along, and no more
        // of the code's own trailing lines.
        if code.lines().last().is_some_and(mine) {
            for blank in ["\r\n\r\n", "\n\n"] {
                if let Some(kept) = out.strip_suffix(blank) {
                    return if kept.trim().is_empty() {
                        String::new()
                    } else {
                        format!("{kept}{}", &blank[..blank.len() / 2])
                    };
                }
            }
            if out.trim().is_empty() {
                return String::new();
            }
        }
        return out;
    };
    let one_line = label.split_whitespace().collect::<Vec<_>>().join(" ");
    let line = format!("; {tag} {variable} {one_line}");
    let lines: Vec<&str> = code.split_inclusive('\n').collect();
    let last_label = lines.iter().rposition(|l| tagged(l));
    let mut out = String::with_capacity(code.len() + line.len() + 2);
    let mut placed = false;
    for (i, l) in lines.iter().enumerate() {
        if mine(l) {
            if !placed {
                placed = true;
                out.push_str(&line);
                out.push_str(ending_of(l));
            }
            continue;
        }
        out.push_str(l);
        if !placed && last_label == Some(i) {
            // After the last label line, a new one of its own.
            if !l.ends_with('\n') {
                out.push_str(eol);
            }
            placed = true;
            out.push_str(&line);
            out.push_str(eol);
        }
    }
    if !placed {
        if !out.is_empty() {
            if !out.ends_with('\n') {
                out.push_str(eol);
            }
            // A blank line apart from the code above.
            if !out.ends_with("\n\n") && !out.ends_with("\r\n\r\n") {
                out.push_str(eol);
            }
        }
        out.push_str(&line);
        out.push_str(eol);
    }
    out
}

/// The code with the label of `from` moved to `to` (a variable renamed), the text unchanged.
pub fn rename(code: &str, from: &str, to: &str) -> String {
    rename_with(TAG, code, from, to)
}

pub(crate) fn rename_with(tag: &str, code: &str, from: &str, to: &str) -> String {
    let declared = |l: &str| declared_with(tag, l);
    if !code
        .lines()
        .any(|l| declared(l).is_some_and(|(v, _)| same_name(&v, from)))
    {
        return code.to_owned();
    }
    let mut done = false;
    code.split_inclusive('\n')
        .filter_map(|l| match declared(l) {
            Some((v, text)) if same_name(&v, from) => {
                // Two lines for one variable: the first one moves, the rest go.
                (!std::mem::replace(&mut done, true))
                    .then(|| format!("; {tag} {to} {text}{}", ending_of(l)))
            }
            _ => Some(l.to_string()),
        })
        .collect()
}

// ---- the widgets ----

impl Nlogox {
    /// The Logos-only labels the model's code declares, as (variable, label).
    pub fn widget_labels(&self) -> Vec<(String, String)> {
        parse(&self.code().unwrap_or_default())
    }

    /// The label and variable of widget `index` when it is one NetLogo names by its label.
    fn named_variable(&self, index: usize) -> Option<String> {
        let e = *self.widgets().get(index)?;
        if !NAMED_BY_LABEL.contains(&e.name.as_str()) {
            return None;
        }
        self.attribute_value(e, "variable")
            .filter(|v| !v.is_empty())
    }

    /// Sets the Logos-only label of a slider or chooser, or removes it for `None`, an empty text,
    /// or a label that is the variable itself. The file's `display` is not touched.
    pub fn set_widget_label(
        &mut self,
        index: usize,
        label: Option<&str>,
    ) -> Result<(), WidgetEditError> {
        let variable =
            self.named_variable(index)
                .ok_or_else(|| match self.widgets().get(index) {
                    Some(e) => WidgetEditError::WrongKind {
                        index,
                        element: e.name.clone(),
                        what: "Logos label",
                    },
                    None => WidgetEditError::NoSuchWidget(index),
                })?;
        let wanted = label
            .map(str::trim)
            .filter(|l| !l.is_empty() && !same_name(l, &variable));
        let code = self.code()?;
        let new = set(&code, &variable, wanted);
        if new != code {
            self.set_code(&new)?;
        }
        Ok(())
    }

    /// The variable of widget `index` has been renamed (or the widget is gone): its label follows,
    /// or goes. Does nothing for a widget NetLogo doesn't name by its label.
    pub(crate) fn move_label(
        &mut self,
        index: usize,
        to: Option<&str>,
    ) -> Result<(), WidgetEditError> {
        let Some(from) = self.named_variable(index) else {
            return Ok(());
        };
        let code = self.code()?;
        let new = match to {
            // A name a directive can't carry (empty, or with a space) can't keep the label.
            Some(to) if to.is_empty() || to.contains(char::is_whitespace) => {
                set(&code, &from, None)
            }
            Some(to) => {
                // A label already declared for the new name gives way to the one that moves; a
                // change of case alone is the same variable.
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

    /// The label problem of widget `index`, if it is one NetLogo names by its label and the file's
    /// `display` differs from its `variable`. A widget without a `display` has none.
    pub fn label_mismatch_at(&self, index: usize) -> Option<LabelMismatch> {
        let e = *self.widgets().get(index)?;
        if !NAMED_BY_LABEL.contains(&e.name.as_str()) {
            return None;
        }
        let label = self.attribute_value(e, "display")?;
        let variable = self.attribute_value(e, "variable").unwrap_or_default();
        (!same_name(&label, &variable)).then(|| LabelMismatch {
            index,
            element: e.name.clone(),
            variable,
            label,
        })
    }

    /// Every widget NetLogo names by its label whose `display` differs from its variable.
    pub fn label_mismatches(&self) -> Vec<LabelMismatch> {
        (0..self.widgets().len())
            .filter_map(|i| self.label_mismatch_at(i))
            .collect()
    }

    /// Sets each mismatched `display` to its variable and keeps the old text as the widget's
    /// Logos label, so the widget looks the same in Logos and NetLogo shows the variable's name.
    /// A widget that already has a Logos label keeps that one (the old text is reported as
    /// dropped). Touches nothing else, and does nothing when no `display` differs.
    pub fn repair_labels(&mut self) -> Result<Vec<LabelRepair>, WidgetEditError> {
        let mut done = Vec::new();
        for m in self.label_mismatches() {
            let path = self
                .widget_path(m.index)
                .ok_or(WidgetEditError::NoSuchWidget(m.index))?;
            let existing = self
                .widget_labels()
                .into_iter()
                .find(|(v, _)| same_name(v, &m.variable))
                .map(|(_, l)| l);
            let (label, dropped) = match existing {
                Some(kept) => (kept, Some(m.label.clone())),
                None => {
                    self.set_widget_label(m.index, Some(&m.label))?;
                    // Nothing is stored for a label that is the variable with a stray space.
                    let stored = self
                        .widget_labels()
                        .into_iter()
                        .find(|(v, _)| same_name(v, &m.variable))
                        .map_or_else(|| m.variable.clone(), |(_, l)| l);
                    (stored, None)
                }
            };
            self.set_attribute(&path, "display", &m.variable)?;
            done.push(LabelRepair {
                index: m.index,
                element: m.element,
                variable: m.variable,
                old_label: m.label,
                label,
                dropped,
            });
        }
        Ok(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model_with(code: &str, widgets: &str) -> Nlogox {
        Nlogox::parse(format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n{widgets}\n  </widgets>\n  <info></info>\n</model>\n"
        ))
        .unwrap()
    }

    fn model(widgets: &str) -> Nlogox {
        model_with("to setup end\n", widgets)
    }

    const OK: &str = r#"    <slider x="1" step="1" y="1" max="9" width="5" display="a" height="5" min="0" direction="Horizontal" default="1" variable="a"></slider>
    <chooser x="1" y="1" height="4" variable="b" current="0" width="5" display="b"><choice type="string" value="x"></choice></chooser>"#;
    const BAD: &str = r#"    <slider x="1" step="1" y="1" max="9" width="5" display="ridge-wear (assumption)" height="5" min="0" direction="Horizontal" default="1" variable="ridge-wear" units="%/month"></slider>
    <slider x="1" step="1" y="9" max="9" width="5" display="Topsoil" height="5" min="0" direction="Horizontal" default="1" variable="topsoil-quality"></slider>
    <chooser x="1" y="1" height="4" variable="c" current="0" width="5" display="Choice (x)"><choice type="string" value="x"></choice></chooser>
    <switch x="1" y="1" height="4" on="true" variable="b?" width="5" display="b? (note)"></switch>
    <monitor x="1" precision="3" y="1" height="4" fontSize="11" width="5" display="a free label">ticks</monitor>"#;

    // ---- the directive lines ----

    #[test]
    fn a_directive_is_a_comment_line_with_a_variable_and_a_text() {
        let code = "; @widget-label ridge-wear ridge-wear (assumption)\n;; @widget-label  b?   Is it on?  \nto go end\n";
        assert_eq!(
            parse(code),
            [
                (
                    "ridge-wear".to_string(),
                    "ridge-wear (assumption)".to_string()
                ),
                ("b?".to_string(), "Is it on?".to_string())
            ]
        );
        // The first line for a variable counts; other tags, code lines and half lines don't.
        let odd = "; @widget-label a one\n; @widget-label A two\n; @widget-labels c x\n; @widget-label d\n; @widget-label\nshow \"; @widget-label e x\"\nto go ; @widget-label f x\nend\n";
        assert_eq!(parse(odd), [("a".to_string(), "one".to_string())]);
    }

    #[test]
    fn setting_adds_a_line_after_the_others_or_at_the_end_and_removing_gives_the_code_back() {
        let code = "to go\n  tick\nend\n";
        let one = set(code, "a", Some("First"));
        assert_eq!(one, "to go\n  tick\nend\n\n; @widget-label a First\n");
        let two = set(&one, "b", Some("Second"));
        assert_eq!(
            two,
            "to go\n  tick\nend\n\n; @widget-label a First\n; @widget-label b Second\n"
        );
        // Changing one changes its line in place.
        assert_eq!(
            set(&two, "a", Some("Changed")),
            "to go\n  tick\nend\n\n; @widget-label a Changed\n; @widget-label b Second\n"
        );
        // Removing the last gives the code back as it was; removing one leaves the other.
        assert_eq!(set(&set(&two, "b", None), "a", None), code);
        assert_eq!(
            set(&two, "a", None),
            "to go\n  tick\nend\n\n; @widget-label b Second\n"
        );
        // A label is one line.
        assert!(set("", "a", Some("two\nlines")).contains("a two lines"));
        // Nothing to remove changes nothing.
        assert_eq!(set(code, "zzz", None), code);
    }

    #[test]
    fn the_directive_keeps_the_codes_line_endings() {
        let crlf = "to go\r\nend\r\n";
        let one = set(crlf, "a", Some("A label"));
        assert_eq!(one, "to go\r\nend\r\n\r\n; @widget-label a A label\r\n");
        assert_eq!(set(&one, "a", None), crlf);
        // No final line ending in the code.
        assert_eq!(
            set("to go end", "a", Some("L")),
            "to go end\n\n; @widget-label a L\n"
        );
    }

    #[test]
    fn strip_takes_every_label_line_out_for_the_apply_check() {
        let code = "to go end\n\n; @widget-label a One\n; @widget-label b Two\n";
        assert_eq!(strip(code), "to go end\n\n");
        assert_eq!(strip("to go end\n"), "to go end\n");
    }

    #[test]
    fn removing_the_last_label_line_keeps_the_codes_own_trailing_lines() {
        let code = "to go end\n\n\n";
        let with = set(code, "a", Some("L"));
        assert_eq!(with, "to go end\n\n\n; @widget-label a L\n");
        // Removing it takes one blank line along, as `@interface-background` does (the blank line
        // that sets a label apart from the code), and no more of the code's own.
        assert_eq!(set(&with, "a", None), "to go end\n\n");
        assert_eq!(set("", "a", Some("L")), "; @widget-label a L\n");
        assert_eq!(set("; @widget-label a L\n", "a", None), "");
    }

    #[test]
    fn rename_moves_the_label_to_the_new_variable() {
        let code = "to go end\n; @widget-label a One\n; @widget-label b Two\n";
        assert_eq!(
            rename(code, "A", "c"),
            "to go end\n; @widget-label c One\n; @widget-label b Two\n"
        );
        assert_eq!(rename(code, "zzz", "c"), code);
    }

    // ---- the widgets ----

    #[test]
    fn matching_displays_are_no_problem() {
        assert!(model(OK).label_mismatches().is_empty());
    }

    #[test]
    fn a_display_that_differs_from_its_variable_is_found_on_sliders_and_choosers() {
        let m = model(BAD).label_mismatches();
        let found: Vec<(&str, &str, &str)> = m
            .iter()
            .map(|x| (x.element.as_str(), x.variable.as_str(), x.label.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("slider", "ridge-wear", "ridge-wear (assumption)"),
                ("slider", "topsoil-quality", "Topsoil"),
                ("chooser", "c", "Choice (x)"),
            ],
            "a switch's, a monitor's and a button's labels are free"
        );
    }

    #[test]
    fn a_display_that_differs_only_in_case_is_no_problem() {
        // NetLogo ignores case, and a slider labeled V for variable v compiles there.
        let n = model(
            r#"    <slider x="1" step="1" y="1" max="9" width="5" display="V" height="5" min="0" direction="Horizontal" default="1" variable="v"></slider>"#,
        );
        assert!(n.label_mismatches().is_empty());
    }

    #[test]
    fn the_widget_reader_lists_the_mismatch_as_a_problem_and_carries_the_logos_label() {
        let n = model_with("to go end\n; @widget-label ridge-wear My ridge wear\n", BAD);
        let widgets = n.typed_widgets();
        assert!(
            widgets[0].problems.iter().any(|p| p.contains("ridge-wear")),
            "{:?}",
            widgets[0].problems
        );
        assert!(widgets[4].problems.is_empty() && widgets[3].problems.is_empty());
        assert_eq!(widgets[0].label.as_deref(), Some("My ridge wear"));
        assert_eq!(widgets[1].label, None);
        // A switch has no Logos label to carry.
        let n = model_with("; @widget-label b? Nope\n", BAD);
        assert_eq!(n.typed_widgets()[3].label, None);
    }

    #[test]
    fn a_label_set_in_logos_is_a_comment_and_the_file_keeps_the_variable_as_its_display() {
        let mut n = model(OK);
        n.set_widget_attribute(0, "display", "a (assumption)")
            .unwrap();
        let text = n.text().to_string();
        assert!(text.contains(r#"display="a" height="5""#), "{text}");
        assert!(text.contains("; @widget-label a a (assumption)"), "{text}");
        assert!(n.label_mismatches().is_empty());
        assert_eq!(
            n.typed_widgets()[0].label.as_deref(),
            Some("a (assumption)")
        );
        // Setting it to the variable (or to nothing) takes it off again.
        n.set_widget_attribute(0, "display", "A").unwrap();
        assert!(n.widget_labels().is_empty());
        // A label that is free stays free: a switch's, a monitor's.
        let mut m = model(BAD);
        m.set_widget_attribute(3, "display", "another label")
            .unwrap();
        m.set_widget_attribute(4, "display", "another free label")
            .unwrap();
        assert!(m.widget_labels().is_empty());
    }

    #[test]
    fn renaming_the_variable_keeps_the_label() {
        let mut n = model(OK);
        n.set_widget_attribute(0, "display", "Rate of change")
            .unwrap();
        n.set_widget_attribute(0, "variable", "renamed").unwrap();
        let text = n.text().to_string();
        assert!(
            text.contains(r#"display="renamed""#) && text.contains(r#"variable="renamed""#),
            "{text}"
        );
        assert_eq!(
            n.widget_labels(),
            [("renamed".to_string(), "Rate of change".to_string())]
        );
        assert!(n.label_mismatches().is_empty());
        n.set_widget_attribute(1, "variable", "c2").unwrap();
        assert!(n.text().contains(r#"display="c2""#) && n.text().contains(r#"variable="c2""#));
    }

    #[test]
    fn renaming_the_variable_does_not_rewrite_a_display_that_already_differs() {
        let mut n = model(BAD);
        n.set_widget_attribute(0, "variable", "ridge-erosion")
            .unwrap();
        let text = n.text().to_string();
        // Only the variable changed; the old display is still there for Repair labels to deal with.
        assert!(
            text.contains(r#"display="ridge-wear (assumption)""#),
            "{text}"
        );
        assert!(text.contains(r#"variable="ridge-erosion""#), "{text}");
        assert!(n.label_mismatches().iter().any(|m| m.index == 0));
    }

    #[test]
    fn a_rename_to_a_name_a_directive_cant_carry_drops_the_label_and_one_to_a_used_name_wins() {
        let mut n = model(OK);
        n.set_widget_attribute(0, "display", "Rate").unwrap();
        n.set_widget_attribute(1, "display", "Pick").unwrap();
        // The new name is already some other widget's: the label that moves is the one shown.
        n.set_widget_attribute(0, "variable", "b").unwrap();
        assert_eq!(n.widget_labels(), [("b".to_string(), "Rate".to_string())]);
        // A name with a space can't hold a label.
        let mut m = model(OK);
        m.set_widget_attribute(0, "display", "Rate").unwrap();
        m.set_widget_attribute(0, "variable", "my var").unwrap();
        assert!(m.widget_labels().is_empty());
        // A change of case alone keeps it.
        let mut k = model(OK);
        k.set_widget_attribute(0, "display", "Rate").unwrap();
        k.set_widget_attribute(0, "variable", "A").unwrap();
        assert_eq!(k.widget_labels(), [("A".to_string(), "Rate".to_string())]);
    }

    #[test]
    fn removing_the_widget_removes_its_label() {
        let mut n = model_with("to go end\n", OK);
        n.set_widget_attribute(0, "display", "Rate").unwrap();
        n.set_widget_attribute(1, "display", "Pick one").unwrap();
        assert_eq!(n.widget_labels().len(), 2);
        n.delete_widget(0).unwrap();
        assert_eq!(
            n.widget_labels(),
            [("b".to_string(), "Pick one".to_string())]
        );
        n.delete_widget(0).unwrap();
        assert!(n.widget_labels().is_empty());
        assert_eq!(n.code().unwrap(), "to go end\n");
    }

    #[test]
    fn the_label_is_the_same_after_a_save_and_a_reload() {
        let mut n = model(OK);
        n.set_widget_attribute(0, "display", "Rate <of> change & more")
            .unwrap();
        let again = Nlogox::parse(n.text().to_string()).unwrap();
        assert_eq!(
            again.widget_labels(),
            [("a".to_string(), "Rate <of> change & more".to_string())]
        );
        assert_eq!(again.text(), n.text());
    }

    #[test]
    fn repair_sets_display_to_the_variable_and_keeps_the_old_text_as_the_logos_label() {
        let mut n = model_with("to go end\n", BAD);
        let done = n.repair_labels().unwrap();
        assert_eq!(done.len(), 3);
        assert!(n.label_mismatches().is_empty());
        let labels: Vec<(&str, &str)> = done
            .iter()
            .map(|d| (d.variable.as_str(), d.label.as_str()))
            .collect();
        assert_eq!(
            labels,
            [
                ("ridge-wear", "ridge-wear (assumption)"),
                ("topsoil-quality", "Topsoil"),
                ("c", "Choice (x)")
            ]
        );
        let text = n.text().to_string();
        assert!(
            text.contains(r#"display="ridge-wear" height="5""#),
            "{text}"
        );
        // The units are as they were: the text is a label now, not units.
        assert!(text.contains(r#"units="%/month""#), "{text}");
        assert!(
            text.contains("; @widget-label ridge-wear ridge-wear (assumption)"),
            "{text}"
        );
        assert!(
            text.contains("; @widget-label topsoil-quality Topsoil"),
            "{text}"
        );
        // Nothing else changed: the switch's and the monitor's free labels are as they were.
        assert!(text.contains(r#"display="b? (note)"></switch>"#));
        assert!(text.contains(r#"display="a free label">ticks</monitor>"#));
        // The widgets look the same in Logos.
        let widgets = n.typed_widgets();
        assert_eq!(widgets[0].label.as_deref(), Some("ridge-wear (assumption)"));
        // Repairing again does nothing.
        assert!(n.repair_labels().unwrap().is_empty());
    }

    #[test]
    fn repair_keeps_a_logos_label_the_widget_already_had() {
        let mut n = model_with("to go end\n; @widget-label ridge-wear Mine\n", BAD);
        let done = n.repair_labels().unwrap();
        assert_eq!(done[0].label, "Mine");
        assert_eq!(done[0].dropped.as_deref(), Some("ridge-wear (assumption)"));
        assert_eq!(n.widget_labels().len(), 3);
    }

    #[test]
    fn a_widget_added_with_a_different_display_is_refused_and_leaves_the_file_as_it_was() {
        let mut n = model(OK);
        let before = n.text().to_string();
        let xml = r#"<slider x="1" step="1" y="1" max="9" width="5" display="z (assumption)" height="5" min="0" direction="Horizontal" default="1" variable="z"></slider>"#;
        assert!(matches!(
            n.add_widget(xml),
            Err(WidgetEditError::LabelIsVariable { .. })
        ));
        assert_eq!(n.text(), before);
        let fine = xml.replace("z (assumption)", "z");
        assert_eq!(n.add_widget(&fine).unwrap(), 2);
    }

    #[test]
    fn the_widgets_logos_makes_have_matching_displays() {
        for kind in ["slider", "switch", "chooser", "input", "monitor", "button"] {
            let mut n = model("");
            let xml = crate::widgets::new_widget_xml(kind, 10, 10, "some-name (x)").unwrap();
            n.add_widget(&xml).unwrap();
            assert!(n.label_mismatches().is_empty(), "{kind}");
        }
    }
}

#[cfg(test)]
mod legacy_spelling {
    use super::*;

    #[test]
    fn the_older_tag_is_read_and_the_neutral_one_is_written() {
        let old = "to go end\n\n; @logos:label a One\n;; @logos:label  b Two\n";
        let new = "to go end\n\n; @widget-label a One\n;; @widget-label  b Two\n";
        assert_eq!(parse(old), parse(new));
        assert_eq!(parse(new).len(), 2);
        assert_eq!(strip(old), "to go end\n\n");
        assert_eq!(strip(new), "to go end\n\n");
        // Setting a label replaces the older line, in place, with the neutral spelling.
        assert_eq!(
            set(old, "a", Some("Changed")),
            "to go end\n\n; @widget-label a Changed\n;; @logos:label  b Two\n"
        );
        // Removing finds it under either spelling.
        assert_eq!(set(old, "a", None), "to go end\n\n;; @logos:label  b Two\n");
        // Another word is no tag, whichever the spelling.
        assert!(parse("; @widget-labels a x\n; @logos:labels a x\n").is_empty());
    }
}
