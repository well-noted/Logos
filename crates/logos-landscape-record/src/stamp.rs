//! The model stamp (version 2): what a recording or a kept run says it was made from, so the app can tell when the model has changed in
//! a way that can change results. It covers that, and nothing else.
//!
//! In the stamp, in this order, as one text whose SHA-256 is the stamp:
//! - the code: the Code tab, comments included (`@logos:native` blocks live in comments), with its line endings made plain (CRLF as
//!   LF) and its `; @logos:view3d...` and `; @widget-color` lines left out; then each file it includes (`__includes`), the same way, by name (or that it is
//!   missing);
//! - the widgets, in file order, with what can change a run: the world's shape (min and max pxcor and pycor, wrapping), each button's
//!   commands, kind and forever, each slider's variable, min, max, step and value, each switch's variable and value, each chooser's
//!   variable, choices and current choice, each input box's variable, type and value, and each plot's and pen's code (plot code runs
//!   with the model and can draw random numbers);
//! - the data files the model reads, by their SHA-256: the inputs `logos.toml` lists beside the model (`[[files]]` with role
//!   "input"), and every file a string in the code names (a quoted text that is the path, relative to the model's folder, of a file
//!   that is there), sorted by path.
//!
//! Left out: the Info tab, each widget's position, size, label (display name, units) and look (colors, fonts, patch size, update
//! mode, tick counter), monitors, notes and output areas, the view hint lines, and the widgets' colors (`; @widget-color`,
//! docs/widget-colors.md). A file that is not a model file Logos can read is
//! stamped as code alone.

use std::path::{Component, Path};

use logos_nlogox::widgets::WidgetData;
use sha2::{Digest, Sha256};

use crate::strip_view_hints;

/// The stamp's version, written beside it (`"stamp": 2` in recording.json, `stamp = 2` in run.toml). A recording without one was
/// made with stamp 1 (the model file's text with plain line endings and no view hint lines), which can't be compared with this one.
pub const STAMP_VERSION: u64 = 2;

/// How a recorded stamp stands against the saved model's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StampState {
    /// The same stamp: the model has not changed in a way that can change results.
    Current,
    /// The model has changed since.
    Changed,
    /// Made with an older stamp, which can't be compared: it may or may not be current.
    Older,
}

/// Compares a recorded stamp (`version` none is version 1) with the saved model's.
pub fn stamp_state(recorded: Option<&str>, version: Option<u64>, now: &str) -> StampState {
    match version.unwrap_or(1) {
        v if v < STAMP_VERSION => StampState::Older,
        _ if recorded == Some(now) => StampState::Current,
        _ => StampState::Changed,
    }
}

fn plain(text: &str) -> String {
    strip_card_lines(&logos_nlogox::colors::strip(&strip_view_hints(
        &text.replace("\r\n", "\n"),
    )))
}

/// The code without its hover-card lines (`; @view-hover`, docs/view-hover.md) and its wrapping-monitor lines (`; @widget-wrap`,
/// docs/widget-wrap.md): how a card or a monitor looks is not part of what a run computes.
fn strip_card_lines(code: &str) -> String {
    const TAGS: [&str; 2] = ["@view-hover", "@widget-wrap"];
    let card = |line: &str| {
        let t = line.trim_start();
        t.starts_with(';') && {
            let rest = t.trim_start_matches(';').trim_start();
            TAGS.iter().any(|tag| {
                rest.starts_with(tag)
                    && rest[tag.len()..]
                        .chars()
                        .next()
                        .is_none_or(char::is_whitespace)
            })
        }
    };
    code.split('\n')
        .filter(|l| !card(l))
        .collect::<Vec<_>>()
        .join("\n")
}

fn quoted(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

/// The quoted strings of `code` (NetLogo's escapes), outside comments.
fn strings_in(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in code.lines() {
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            match c {
                ';' => break,
                '"' => {
                    let mut s = String::new();
                    while let Some(d) = chars.next() {
                        match d {
                            '\\' => {
                                if let Some(e) = chars.next() {
                                    s.push(e);
                                }
                            }
                            '"' => break,
                            d => s.push(d),
                        }
                    }
                    out.push(s);
                }
                _ => {}
            }
        }
    }
    out
}

/// The files `__includes [ "a.nls" ... ]` names.
fn includes(code: &str) -> Vec<String> {
    let lower = code.to_ascii_lowercase();
    let Some(at) = lower.find("__includes") else {
        return Vec::new();
    };
    match (lower[at..].find('['), lower[at..].find(']')) {
        (Some(a), Some(b)) if a < b => strings_in(&code[at + a..at + b + 1]),
        _ => Vec::new(),
    }
}

fn inside(p: &str) -> bool {
    !p.is_empty()
        && !p.contains(':')
        && Path::new(p)
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

fn sha_of(path: &Path) -> String {
    match std::fs::read(path) {
        Ok(b) => format!("{:x}", Sha256::digest(&b)),
        Err(_) => "missing".into(),
    }
}

fn widget_line(w: &WidgetData) -> Option<String> {
    Some(match w {
        WidgetData::View {
            min_pxcor,
            max_pxcor,
            min_pycor,
            max_pycor,
            wrap_x,
            wrap_y,
            ..
        } => format!("view {min_pxcor} {max_pxcor} {min_pycor} {max_pycor} {wrap_x} {wrap_y}"),
        WidgetData::Button {
            source,
            forever,
            agent_kind,
            ..
        } => format!(
            "button {agent_kind:?} {forever} {}",
            quoted(&source.replace("\r\n", "\n"))
        ),
        WidgetData::Slider {
            variable,
            min,
            max,
            step,
            value,
            ..
        } => format!(
            "slider {} {} {} {} {value:?}",
            quoted(variable),
            quoted(min),
            quoted(max),
            quoted(step)
        ),
        WidgetData::Switch { variable, on } => format!("switch {} {on}", quoted(variable)),
        WidgetData::Chooser {
            variable,
            choices,
            current,
        } => format!(
            "chooser {} {current} [{}]",
            quoted(variable),
            choices
                .iter()
                .map(|c| quoted(&c.code))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        WidgetData::Input {
            variable,
            input_type,
            value,
            multiline,
        } => format!(
            "input {} {} {multiline} {}",
            quoted(variable),
            quoted(input_type),
            quoted(value)
        ),
        WidgetData::Plot {
            setup,
            update,
            pens,
            ..
        } => {
            let mut s = format!("plot {} {}", quoted(setup), quoted(update));
            for p in pens {
                s.push_str(&format!(
                    " pen {} {} {}",
                    quoted(&p.display),
                    quoted(&p.setup),
                    quoted(&p.update)
                ));
            }
            s
        }
        _ => return None,
    })
}

/// The text the stamp is the SHA-256 of (see the module's description).
pub fn stamp_text(model: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(model).map_err(|e| format!("{}: {e}", model.display()))?;
    let dir = model.parent().unwrap_or(Path::new("."));
    let parsed = logos_nlogox::Nlogox::parse(text.clone()).ok();
    let code = match &parsed {
        Some(n) => n.code().map_err(|e| e.to_string())?,
        None => text.clone(),
    };
    let mut out = format!(
        "logos-model-stamp {STAMP_VERSION}\ncode\n{}\n",
        plain(&code)
    );
    let mut all_code = code.clone();
    let names = includes(&code);
    for name in &names {
        match std::fs::read_to_string(dir.join(name)) {
            Ok(t) if inside(name) => {
                out.push_str(&format!("include {}\n{}\n", quoted(name), plain(&t)));
                all_code.push('\n');
                all_code.push_str(&t);
            }
            _ => out.push_str(&format!("include {} missing\n", quoted(name))),
        }
    }
    if let Some(n) = &parsed {
        for w in n.typed_widgets() {
            if let Some(line) = widget_line(&w.data) {
                out.push_str(&line);
                out.push('\n');
            }
        }
    }
    // The data files: logos.toml's inputs, and the files the code names that are there.
    let mut files: Vec<String> = Vec::new();
    if let Ok(t) = std::fs::read_to_string(dir.join("logos.toml"))
        && let Ok(doc) = t.parse::<toml_edit::DocumentMut>()
        && let Some(list) = doc.get("files").and_then(|f| f.as_array_of_tables())
    {
        for f in list.iter() {
            if f.get("role").and_then(|r| r.as_str()) == Some("input")
                && let Some(p) = f.get("path").and_then(|p| p.as_str())
            {
                files.push(p.to_owned());
            }
        }
    }
    let model_name = model
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    for s in strings_in(&all_code) {
        let s = s.replace('\\', "/");
        if inside(&s) && s != model_name && !names.contains(&s) && dir.join(&s).is_file() {
            files.push(s);
        }
    }
    files.sort();
    files.dedup();
    for f in &files {
        let sha = if inside(f) {
            sha_of(&dir.join(f))
        } else {
            "outside".into()
        };
        out.push_str(&format!("file {} {sha}\n", quoted(f)));
    }
    Ok(out)
}

/// The saved model's stamp: the SHA-256 of [`stamp_text`], as 64 hex digits.
pub fn model_stamp(model: &Path) -> Result<String, String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(stamp_text(model)?.as_bytes())
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(code: &str, slider: &str, info: &str, x: u32) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n    <view x=\"210\" wrappingAllowedX=\"true\" y=\"10\" frameRate=\"30.0\" minPycor=\"0\" height=\"100\" showTickCounter=\"true\" patchSize=\"10.0\" fontSize=\"10\" wrappingAllowedY=\"true\" width=\"100\" tickCounterLabel=\"ticks\" maxPycor=\"9\" updateMode=\"1\" maxPxcor=\"9\" minPxcor=\"0\"></view>\n    <slider x=\"{x}\" step=\"1\" y=\"60\" max=\"10\" width=\"190\" display=\"rain\" height=\"50\" min=\"0\" direction=\"Horizontal\" default=\"{slider}\" variable=\"rain\"></slider>\n  </widgets>\n  <info><![CDATA[{info}]]></info>\n</model>\n"
        )
    }

    fn stamp_of(dir: &Path, text: &str) -> String {
        let f = dir.join("m.nlogox");
        std::fs::write(&f, text).unwrap();
        model_stamp(&f).unwrap()
    }

    #[test]
    fn the_stamp_covers_what_can_change_results_and_nothing_else() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        let code = "; @logos:view3d look=natural\nto setup\n  clear-all ; a comment\nend\n";
        let base = stamp_of(p, &model(code, "5", "## WHAT IS IT?\n\nA model.", 10));
        assert_eq!(base.len(), 64);
        // An Info edit, a widget moved, a view hint changed, CRLF line endings: the same stamp.
        assert_eq!(
            base,
            stamp_of(p, &model(code, "5", "Other words, and a picture.", 10))
        );
        assert_eq!(
            base,
            stamp_of(p, &model(code, "5", "## WHAT IS IT?\n\nA model.", 40))
        );
        // A widget's color is look, not code, so it does not move the stamp.
        let colored = format!("{code}; @widget-color rain violet\n");
        assert_eq!(
            base,
            stamp_of(p, &model(&colored, "5", "## WHAT IS IT?\n\nA model.", 10))
        );
        // A hover-card line and a wrapping-monitor line are look too.
        let cards =
            format!("{code}; @view-hover turtles who \"Number\"\n; @widget-wrap \"Story\"\n");
        assert_eq!(
            base,
            stamp_of(p, &model(&cards, "5", "## WHAT IS IT?\n\nA model.", 10))
        );
        let not_a_card = format!("{code}; @widget-wrapper x\n");
        assert_ne!(
            base,
            stamp_of(
                p,
                &model(&not_a_card, "5", "## WHAT IS IT?\n\nA model.", 10)
            )
        );
        let hint = code.replace("look=natural", "look=plain");
        assert_eq!(
            base,
            stamp_of(p, &model(&hint, "5", "## WHAT IS IT?\n\nA model.", 10))
        );
        let crlf = model(code, "5", "## WHAT IS IT?\n\nA model.", 10).replace('\n', "\r\n");
        assert_eq!(base, stamp_of(p, &crlf));
        // A code change, a comment change (a native block lives in one), a slider's default: another stamp.
        let changed = code.replace("clear-all", "clear-all\n  reset-ticks");
        assert_ne!(
            base,
            stamp_of(p, &model(&changed, "5", "## WHAT IS IT?\n\nA model.", 10))
        );
        let comment = code.replace("a comment", "@logos:native");
        assert_ne!(
            base,
            stamp_of(p, &model(&comment, "5", "## WHAT IS IT?\n\nA model.", 10))
        );
        assert_ne!(
            base,
            stamp_of(p, &model(code, "6", "## WHAT IS IT?\n\nA model.", 10))
        );
        // An included file and a data file the code names count by their contents.
        let with = "__includes [ \"more.nls\" ]\nto setup\n  file-open \"data/rain.csv\"\nend\n";
        std::fs::write(p.join("more.nls"), "to more end\n").unwrap();
        std::fs::create_dir_all(p.join("data")).unwrap();
        std::fs::write(p.join("data/rain.csv"), "a\n1\n").unwrap();
        let a = stamp_of(p, &model(with, "5", "", 10));
        std::fs::write(p.join("more.nls"), "to more tick end\n").unwrap();
        let b = stamp_of(p, &model(with, "5", "", 10));
        assert_ne!(a, b);
        std::fs::write(p.join("data/rain.csv"), "a\n2\n").unwrap();
        let c = stamp_of(p, &model(with, "5", "", 10));
        assert_ne!(b, c);
        let t = stamp_text(&p.join("m.nlogox")).unwrap();
        assert!(t.contains("file \"data/rain.csv\" "), "{t}");
        assert!(t.contains("include \"more.nls\"\nto more tick end"), "{t}");
        // An input logos.toml lists.
        std::fs::write(p.join("wind.csv"), "w\n").unwrap();
        std::fs::write(
            p.join("logos.toml"),
            "[[files]]\npath = \"wind.csv\"\nrole = \"input\"\n",
        )
        .unwrap();
        let e = stamp_of(p, &model(with, "5", "", 10));
        assert_ne!(c, e);
        std::fs::write(p.join("wind.csv"), "w\n9\n").unwrap();
        assert_ne!(e, stamp_of(p, &model(with, "5", "", 10)));
    }

    // One test for each rule of the stamp, by name.
    const CODE: &str = "to setup\n  clear-all\nend\n";
    const INFO: &str = "## WHAT IS IT?\n\nA model.";

    #[test]
    fn an_info_edit_leaves_the_stamp_unchanged() {
        let d = tempfile::tempdir().unwrap();
        let base = stamp_of(d.path(), &model(CODE, "5", INFO, 10));
        assert_eq!(
            base,
            stamp_of(
                d.path(),
                &model(CODE, "5", "New words, a picture: ![x](media/x.png)", 10)
            )
        );
        assert_eq!(base, stamp_of(d.path(), &model(CODE, "5", "", 10)));
    }

    #[test]
    fn a_code_edit_changes_the_stamp() {
        let d = tempfile::tempdir().unwrap();
        let base = stamp_of(d.path(), &model(CODE, "5", INFO, 10));
        assert_ne!(
            base,
            stamp_of(
                d.path(),
                &model("to setup\n  clear-all\n  reset-ticks\nend\n", "5", INFO, 10)
            )
        );
    }

    #[test]
    fn a_slider_default_change_changes_the_stamp() {
        let d = tempfile::tempdir().unwrap();
        let base = stamp_of(d.path(), &model(CODE, "5", INFO, 10));
        assert_ne!(base, stamp_of(d.path(), &model(CODE, "6", INFO, 10)));
    }

    #[test]
    fn a_widget_move_or_label_edit_leaves_the_stamp_unchanged() {
        let d = tempfile::tempdir().unwrap();
        let base = stamp_of(d.path(), &model(CODE, "5", INFO, 10));
        // Moved.
        assert_eq!(base, stamp_of(d.path(), &model(CODE, "5", INFO, 300)));
        // Its label (what the Interface shows) and its size.
        let relabeled = model(CODE, "5", INFO, 10)
            .replace("display=\"rain\"", "display=\"Rain this year\"")
            .replace("width=\"190\"", "width=\"240\"");
        assert_ne!(relabeled, model(CODE, "5", INFO, 10));
        assert_eq!(base, stamp_of(d.path(), &relabeled));
    }

    #[test]
    fn an_old_version_stamp_is_read_and_flagged() {
        // A recording with no `stamp` field, or with version 1: an older stamp, whatever its hash.
        assert_eq!(
            stamp_state(Some("anything"), None, "anything"),
            StampState::Older
        );
        assert_eq!(
            stamp_state(Some("anything"), Some(1), "other"),
            StampState::Older
        );
        assert_eq!(
            stamp_state(Some("same"), Some(STAMP_VERSION), "same"),
            StampState::Current
        );
    }

    #[test]
    fn an_older_stamp_is_neither_current_nor_changed() {
        assert_eq!(stamp_state(Some("a"), None, "a"), StampState::Older);
        assert_eq!(stamp_state(Some("a"), Some(1), "b"), StampState::Older);
        assert_eq!(stamp_state(Some("a"), Some(2), "a"), StampState::Current);
        assert_eq!(stamp_state(Some("a"), Some(2), "b"), StampState::Changed);
        assert_eq!(stamp_state(None, Some(2), "b"), StampState::Changed);
    }
}
