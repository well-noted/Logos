//! Connecting a place's downloaded elevation to its model.
//!
//! The import writes `data/elevation.asc` already on the world's patches (north up, row 0 the
//! top row, resampled to the patch size) and the `relief` layer in `logos.toml`. This module
//! makes the model read it: a patch variable `elevation`, a procedure `load-elevation` that reads
//! the file with plain NetLogo (`file-open`, `file-read`: no extension, so NetLogo 7.0.4 and Logos
//! read the same numbers on either engine), and a call to it in `setup`. One undoable edit;
//! running it again changes nothing.

use std::path::Path;

use logos_nlogox::Nlogox;
use serde::Serialize;

use crate::place::modelplace;
use crate::session::{AppError, AppResult, Sessions};

/// What the connect did, for the page's words.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Connected {
    /// The model's text changed.
    pub changed: bool,
    /// `load-elevation` is called in `setup`; false where the model has no setup it could find, and
    /// the author adds the call.
    pub in_setup: bool,
    /// Words for the page when the user has something to do: no safe place to call `load-elevation`
    /// was found, or the setup clears or resizes the patches after the call.
    pub note: Option<String>,
}

/// The edit as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub code: String,
    pub in_setup: bool,
    pub note: Option<String>,
}

const PROC: &str = "load-elevation";

/// The part of a line that is code (a `;` starts a comment, unless inside a string).
pub(crate) fn code_part(line: &str) -> &str {
    let mut in_str = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_str = !in_str,
            ';' if !in_str => return &line[..i],
            _ => {}
        }
    }
    line
}

pub(crate) fn has_word(line: &str, word: &str) -> bool {
    code_part(line)
        .split(|c: char| c.is_whitespace() || "[]()".contains(c))
        .any(|w| w.eq_ignore_ascii_case(word))
}

pub(crate) fn join(lines: Vec<String>, like: &str) -> String {
    lines.join("\n") + if like.ends_with('\n') { "\n" } else { "" }
}

/// What a setup does to the patches after a line: these words wipe patch variables or change the world.
pub(crate) const WIPES: [&str; 7] = [
    "clear-all",
    "ca",
    "clear-patches",
    "cp",
    "resize-world",
    "set-patch-size",
    "import-world",
];

const CALL_COMMENT: &str = "; Written by Logos: reads data/elevation.asc into `elevation`. Keep it after clear-all and setup-place, and before anything that uses elevation. If your setup clears or resizes the patches after this line, call load-elevation again after that.";

/// Puts `load-elevation` in `to setup`, after `setup-place` or else after the first `clear-all`.
/// Returns the code and a note for the user where the call could not be placed safely.
fn call_in_setup(code: &str) -> (String, bool, Option<String>) {
    let no_setup = "No `setup` procedure was found, so `load-elevation` is not called yet. Add the line `load-elevation` to your setup, after clear-all and before anything that uses elevation.";
    let lines: Vec<&str> = code.lines().collect();
    let Some(start) = lines.iter().position(|l| {
        let c = code_part(l).trim().to_ascii_lowercase();
        c == "to setup" || c.starts_with("to setup ")
    }) else {
        return (code.to_string(), false, Some(no_setup.into()));
    };
    let Some(end) =
        (start + 1..lines.len()).find(|&i| code_part(lines[i]).trim().eq_ignore_ascii_case("end"))
    else {
        return (code.to_string(), false, Some(no_setup.into()));
    };
    let body = &lines[start + 1..end];
    let at = |word: &str| body.iter().position(|l| has_word(l, word));
    let existing = at(PROC);
    let anchor = existing.or_else(|| at("setup-place").or_else(|| at("clear-all")));
    let Some(i) = anchor else {
        return (
            code.to_string(),
            false,
            Some("Your `setup` has no clear-all or setup-place line to put `load-elevation` after, so it is not called yet. Add the line `load-elevation` to your setup, after the line that makes your patches and before anything that uses elevation.".into()),
        );
    };
    let wiped = body[i + 1..]
        .iter()
        .find(|l| WIPES.iter().any(|w| has_word(l, w)));
    let note = wiped.map(|l| {
        format!(
            "Your setup has `{}` after the line that calls `load-elevation`; that line may clear the elevation. Call `load-elevation` again after it.",
            code_part(l).trim()
        )
    });
    if existing.is_some() {
        return (code.to_string(), true, note);
    }
    let indent: String = body[i].chars().take_while(|c| c.is_whitespace()).collect();
    let mut out: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    out.insert(start + 1 + i + 1, format!("{indent}{PROC} {CALL_COMMENT}"));
    (join(out, code), true, note)
}

/// The procedure `connect_code` appends: plain NetLogo, no extension.
const PROCEDURE: &str = r#"
; Written by Logos: the real heights of this place (meters above sea level), one for each patch,
; read from data/elevation.asc, which the place's download wrote on this world's patches. Plain
; NetLogo (file-open, file-read), so NetLogo 7.0.4 and Logos read the same numbers. A patch with no
; data holds -9999.
to load-elevation
  if not file-exists? "data/elevation.asc" [
    error "data/elevation.asc is not in this model's folder. Get the elevation again."
  ]
  file-open "data/elevation.asc"
  let ncols logos-asc-header
  let nrows logos-asc-header
  let west logos-asc-header
  let south logos-asc-header
  let cell logos-asc-header
  let nodata logos-asc-header
  if ncols != world-width or nrows != world-height [
    file-close
    error (word "data/elevation.asc is " ncols " by " nrows " cells, but this world is " world-width " by " world-height " patches. Get the elevation again for this world.")
  ]
  let r max-pycor
  while [ r >= min-pycor ] [
    let c min-pxcor
    while [ c <= max-pxcor ] [
      let v file-read
      ask patch c r [ set elevation ifelse-value (v = nodata) [ -9999 ] [ v ] ]
      set c c + 1
    ]
    set r r - 1
  ]
  file-close
  ; Written by Logos: shades the 2D view by height (dark is low, light is high). Delete these lines to color the patches yourself.
  let known patches with [ elevation > -9999 ]
  if any? known [
    let lo min [ elevation ] of known
    let hi max [ elevation ] of known
    ask patches [ set pcolor ifelse-value (elevation > -9999) [ scale-color green elevation (lo - 1) (hi + 1) ] [ black ] ]
  ]
end

; The number on the next header line of the open ESRI ASCII grid ("ncols 106").
to-report logos-asc-header
  let line file-read-line
  report read-from-string substring line (position " " line + 1) length line
end
"#;

/// The model's code with the elevation connected, and whether setup calls it.
pub fn connect_code(code: &str) -> Edit {
    let mut out = logos_capabilities::behavior::ensure_breed_and_own(
        code,
        "patches",
        "patch",
        &["elevation"],
    );
    let defined = code.lines().any(|l| {
        let c = code_part(l).trim().to_ascii_lowercase();
        c == format!("to {PROC}") || c.starts_with(&format!("to {PROC} "))
    });
    if !defined {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        // A roads or lakes connect may have written the grid-header helper already: once only.
        let has_helper = code.lines().any(|l| {
            code_part(l)
                .trim()
                .to_ascii_lowercase()
                .starts_with("to-report logos-asc-header")
        });
        match PROCEDURE.find(
            "
; The number on the next header line",
        ) {
            Some(i) if has_helper => out.push_str(&PROCEDURE[..i]),
            _ => out.push_str(PROCEDURE),
        }
    }
    let (code, in_setup, note) = call_in_setup(&out);
    Edit {
        code,
        in_setup,
        note,
    }
}

/// Checks the folder has what the line reads.
fn facts(folder: &Path) -> Result<(), String> {
    if !folder.join("data").join("elevation.asc").is_file() {
        return Err(
            "This model's folder has no elevation yet (data/elevation.asc). Get the elevation first."
                .into(),
        );
    }
    modelplace::place_info(folder)
        .ok_or("This model has no place yet, so the elevation has no patches to go to.")?;
    Ok(())
}

/// Whether a model's code already says anything about `elevation` (outside comments): then the author has their own way of reading it.
fn code_mentions_elevation(code: &str) -> bool {
    code.lines()
        .any(|l| has_word(l, "elevation") || has_word(l, PROC))
}

/// Opening a model whose folder holds a downloaded elevation (`data/elevation.asc` and the place) that its code never reads
/// (the download was stopped partway, or the model was made by another version): connects it as `connect` does. Returns
/// `None` and changes nothing for a model whose code already mentions `elevation`, or whose folder has none.
pub fn connect_if_pending(sessions: &Sessions, id: u64) -> AppResult<Option<Connected>> {
    let path = sessions.get(id)?.path.clone();
    let Some(folder) = path.parent().filter(|d| d.is_dir() && path.is_absolute()) else {
        return Ok(None);
    };
    if facts(folder).is_err() {
        return Ok(None);
    }
    let code = sessions.get(id)?.code();
    let pending = !code_mentions_elevation(&code);
    if !pending {
        return Ok(None);
    }
    connect(sessions, id).map(Some)
}

/// Connects the open model's elevation (see the module note). The model must be saved.
pub fn connect(sessions: &Sessions, id: u64) -> AppResult<Connected> {
    let path = sessions.get(id)?.path.clone();
    let folder = path
        .parent()
        .filter(|d| d.is_dir() && path.is_absolute())
        .ok_or_else(|| AppError::new("Save the model first: the elevation is a file beside it."))?
        .to_owned();
    facts(&folder).map_err(AppError::new)?;
    let mut in_setup = false;
    let mut note = None;
    let (before, after) = sessions.edit_as(id, "user", &mut |n: &mut Nlogox| {
        let code = n.code().map_err(|e| e.to_string())?;
        let edit = connect_code(&code);
        in_setup = edit.in_setup;
        note = edit.note.clone();
        if edit.code != code {
            n.set_code(&edit.code).map_err(|e| e.to_string())?;
        }
        Ok("Connected the place's elevation to the model".to_owned())
    })?;
    Ok(Connected {
        changed: before != after,
        in_setup,
        note,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_that_never_reads_the_elevation_is_pending_and_one_that_does_is_not() {
        assert!(!code_mentions_elevation(NEW));
        assert!(!code_mentions_elevation(
            "to setup\n  clear-all ; elevation later\nend\n"
        ));
        assert!(code_mentions_elevation(
            "patches-own [ elevation ]\nto setup\nend\n"
        ));
        assert!(code_mentions_elevation(&connect_code(NEW).code));
    }

    const NEW: &str = "extensions [ gis ]\n; @logos:view3d-extent 0 3 0 2\n\nto setup\n  clear-all\n  setup-place\n  reset-ticks\nend\n\nto setup-place\n  gis:load-coordinate-system \"data/place.prj\"\nend\n\nto go\n  tick\nend\n";
    const BLANK: &str = "to setup\n  clear-all\n  reset-ticks\nend\n";

    #[test]
    fn a_new_place_model_gets_the_variable_the_procedure_and_the_call() {
        let e = connect_code(NEW);
        assert!(e.in_setup && e.note.is_none());
        let c = e.code;
        assert!(c.contains("patches-own [ elevation ]"), "{c}");
        assert!(c.contains("to load-elevation"));
        assert!(c.contains("file-open \"data/elevation.asc\""), "{c}");
        assert!(!c.contains("gis:apply-raster"), "{c}");
        let setup: Vec<&str> = c.lines().skip_while(|l| *l != "to setup").take(6).collect();
        assert_eq!(setup[2], "  setup-place");
        assert!(
            setup[3].starts_with("  load-elevation ; Written by Logos"),
            "{}",
            setup[3]
        );
        assert_eq!(c.matches("extensions").count(), 1, "{c}");
        assert!(!c.contains("gis:load-dataset"), "{c}");
    }

    #[test]
    fn it_is_idempotent() {
        let a = connect_code(NEW);
        let b = connect_code(&a.code);
        assert!(b.in_setup);
        assert_eq!(a, b);
    }

    #[test]
    fn an_open_model_keeps_its_variables_and_extensions() {
        let code = "extensions [ csv ]\npatches-own [ grass ]\nto setup\n  clear-all\n  reset-ticks\nend\n";
        let e = connect_code(code);
        assert!(e.in_setup);
        let c = e.code;
        assert_eq!(
            c.to_ascii_lowercase().matches("patches-own").count(),
            1,
            "{c}"
        );
        assert!(c.contains("extensions [ csv ]"), "{c}");
        assert!(!c.contains("load-coordinate-system"));
        assert!(c.contains("  clear-all\n  load-elevation ;"), "{c}");
    }

    #[test]
    fn a_model_without_setup_is_changed_and_the_user_is_told() {
        let e = connect_code("to go\n  tick\nend\n");
        assert!(!e.in_setup);
        assert!(
            e.note
                .as_deref()
                .unwrap()
                .contains("Add the line `load-elevation`")
        );
        assert!(!e.code.contains("extensions") && e.code.contains("to load-elevation"));
        let none = connect_code("to setup\n  reset-ticks\nend\n");
        assert!(!none.in_setup && none.note.is_some());
        assert!(none.code.contains("to load-elevation"));
    }

    #[test]
    fn a_setup_that_wipes_patches_after_the_call_is_told() {
        let e = connect_code("to setup\n  clear-all\n  clear-patches\n  reset-ticks\nend\n");
        assert!(e.in_setup);
        assert!(
            e.note.as_deref().unwrap().contains("clear-patches"),
            "{:?}",
            e.note
        );
        assert!(e.code.contains("load-elevation ; Written by Logos"));
        assert!(e.code.contains("call load-elevation again"));
    }

    fn model(code: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n    <view x=\"210\" wrappingAllowedX=\"false\" y=\"10\" frameRate=\"30.0\" minPycor=\"0\" height=\"26\" showTickCounter=\"true\" patchSize=\"13.0\" fontSize=\"10\" wrappingAllowedY=\"false\" width=\"39\" tickCounterLabel=\"ticks\" maxPycor=\"1\" updateMode=\"1\" maxPxcor=\"2\" minPxcor=\"0\"></view>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n"
        )
    }

    /// 3 by 2 patches of 90 m: the north row is 10 11 12, the south row 20 21 22.
    const ASC: &str = "ncols 3\nnrows 2\nxllcorner 500000\nyllcorner 4000000\ncellsize 90\nNODATA_value -9999\n10 11 12\n20 21 22\n";
    /// The same land at twice the resolution: 6 by 4 cells of 45 m, values that differ between neighbors.
    const FINE: &str = "ncols 6\nnrows 4\nxllcorner 500000\nyllcorner 4000000\ncellsize 45\nNODATA_value -9999\n1.5 2.5 3.5 4.5 5.5 6.5\n7.25 8.25 9.25 10.25 11.25 12.25\n13.125 14.125 15.125 16.125 17.125 18.125\n19.0625 20.0625 21.0625 22.0625 23.0625 24.0625\n";

    #[test]
    fn the_equation_panel_lists_elevation_and_the_slope_equation_applies() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.nlogox");
        let code = connect_code(BLANK).code;
        let text = model(&code);
        let state = logos_capabilities::equation::read_state(&path, &text).unwrap();
        assert!(
            state.patch_variables.contains(&"elevation".to_string()),
            "{:?}",
            state.patch_variables
        );
        let params = logos_capabilities::equation::EquationParams {
            model: None,
            equation: "slope".into(),
            inputs: Default::default(),
            result: None,
            procedure: None,
            arguments: Default::default(),
            call_in_setup: false,
        };
        logos_capabilities::equation::preview_for(&path, &text, &params).unwrap();
    }

    #[test]
    fn the_connected_model_reads_the_file_north_up_and_slope_runs_on_it() {
        use logos_engine_native::{Interface, Model, Topology, Value};
        use std::sync::Arc;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("data")).unwrap();
        std::fs::write(dir.path().join("data/elevation.asc"), ASC).unwrap();
        let base = "extensions [ landscape ]\npatches-own [ slope ]\nto setup\n  clear-all\n  reset-ticks\nend\n";
        let e = connect_code(base);
        assert!(e.in_setup);
        let code = e.code;
        let language = Arc::new(
            logos_syntax::Language::from_table(&logos_syntax::builtin::with_extensions(
                logos_syntax::builtin::table(),
            ))
            .unwrap(),
        );
        let interface = Interface {
            globals: Vec::new(),
            plots: Vec::new(),
        };
        let topology = Topology::new((0, 2), (0, 1), false, false).unwrap();
        let mut m = Model::new(language, &[code.as_str()], &interface, topology, 0).unwrap();
        m.set_directory(dir.path());
        m.run("setup").unwrap();
        // North up: the top row (pycor 1) is the file's first row.
        let cells = [
            (0, 1, 10.0),
            (1, 1, 11.0),
            (2, 1, 12.0),
            (0, 0, 20.0),
            (1, 0, 21.0),
            (2, 0, 22.0),
        ];
        for (x, y, v) in cells {
            assert_eq!(
                m.report(&format!("[ elevation ] of patch {x} {y}"))
                    .unwrap(),
                Value::Number(v),
                "patch {x} {y}"
            );
        }
        m.run("landscape:set-cell-size 90 landscape:set-edge-estimates true landscape:slope elevation slope")
            .unwrap();
        match m.report("[ slope ] of patch 1 0").unwrap() {
            Value::Number(v) => assert!(v.is_finite() && v > 0.0, "{v}"),
            other => panic!("{other:?}"),
        }
    }

    /// The per-patch `elevation` of the connected model (3 by 2 patches) on one bridge, in the
    /// order of `sort patches`, for a raster file.
    fn through_bridge(
        bridge: &logos_bridge_client::Bridge,
        asc: &str,
        tag: &str,
    ) -> Result<Vec<f64>, String> {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("data")).unwrap();
        std::fs::write(dir.path().join("data/elevation.asc"), asc).unwrap();
        let code = connect_code(BLANK).code;
        let file = dir.path().join("m.nlogox");
        std::fs::write(&file, model(&code)).unwrap();
        let opened = bridge.open(&file).unwrap();
        assert!(opened.compiled, "{tag}: {:?}", opened.errors);
        bridge
            .command(opened.workspace, "setup")
            .map_err(|e| e.to_string())?;
        let r = bridge
            .observe(
                opened.workspace,
                &["map [ p -> [ elevation ] of p ] sort patches"],
            )
            .unwrap();
        match r.values.into_iter().next().unwrap() {
            Ok(logos_protocol::NlValue::List(items)) => Ok(items
                .into_iter()
                .map(|v| match v {
                    logos_protocol::NlValue::Number(n) => n,
                    other => panic!("{tag}: {other:?}"),
                })
                .collect()),
            other => panic!("{tag}: {other:?}"),
        }
    }

    fn both(asc: &str, tag: &str) -> (Result<Vec<f64>, String>, Result<Vec<f64>, String>) {
        use logos_bridge_client::{BridgeConfig, find_bridge_jar, find_netlogo_home};
        let native = logos_native_bridge::start().unwrap();
        let home = find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
        let jar = find_bridge_jar().expect("the bridge jar (LOGOS_BRIDGE_JAR)");
        let netlogo = logos_bridge_client::Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar))
            .expect("NetLogo's bridge");
        let ours = through_bridge(&native, asc, tag);
        let theirs = through_bridge(&netlogo, asc, tag);
        let _ = netlogo.shutdown();
        (ours, theirs)
    }

    /// Needs NetLogo 7.0.4 and `LOGOS_BRIDGE_JAR`:
    /// `cargo test -p logos-app elevmodel -- --ignored --test-threads=1 --nocapture`
    #[test]
    #[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
    fn netlogo_and_logos_read_the_same_elevation_when_the_world_is_the_rasters_size() {
        let (ours, theirs) = both(ASC, "same size");
        let (ours, theirs) = (ours.unwrap(), theirs.unwrap());
        println!("logos   {ours:?}\nnetlogo {theirs:?}");
        assert_eq!(ours.len(), 6);
        for (a, b) in ours.iter().zip(&theirs) {
            assert_eq!(a.to_bits(), b.to_bits(), "{ours:?} against {theirs:?}");
        }
    }

    /// The world is 3 by 2 and the file 6 by 4: neither engine guesses. Both stop setup with the
    /// same words, which say what to do.
    #[test]
    #[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
    fn netlogo_and_logos_with_a_raster_of_another_size_both_say_so() {
        let (ours, theirs) = both(FINE, "other size");
        let want = "data/elevation.asc is 6 by 4 cells, but this world is 3 by 2 patches";
        for (who, got) in [("logos", ours), ("netlogo", theirs)] {
            let message = got.expect_err(who);
            assert!(message.contains(want), "{who}: {message}");
        }
    }
}
