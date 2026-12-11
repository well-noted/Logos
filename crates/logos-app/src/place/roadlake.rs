//! Connecting a place's roads and lakes to its model.
//!
//! The import writes `data/road-distance.asc` (the straight-line distance in meters from each
//! patch's center to the nearest OpenStreetMap road) and `data/lakes.asc` (1 on a patch whose
//! center is in a lake or pond, else 0), both already on the world's patches. This module makes
//! the model read them with plain NetLogo (`file-open`, `file-read`: no extension, so NetLogo
//! 7.0.4 and Logos read the same numbers): the patch variables `road-distance`, `road?` and
//! `lake?`, the procedures `load-roads` and `load-lakes`, and their calls in `setup` after
//! `load-elevation`. It also adds the OpenStreetMap credit to the model's Info. One undoable
//! edit; running it again changes nothing. The import job calls [`apply`] when the files are
//! written (`connect_roads_lakes_in_model` in `commands/landscape.rs`).

use std::path::Path;

use logos_nlogox::Nlogox;

use crate::place::elevmodel::{WIPES, code_part, has_word, join};

pub const ROADS_FILE: &str = "road-distance.asc";
pub const LAKES_FILE: &str = "lakes.asc";

/// What a model's folder holds of the two layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Held {
    pub roads: bool,
    pub lakes: bool,
}

pub fn held(folder: &Path) -> Held {
    let data = folder.join("data");
    Held {
        roads: data.join(ROADS_FILE).is_file(),
        lakes: data.join(LAKES_FILE).is_file(),
    }
}

/// The edit as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub code: String,
    pub in_setup: bool,
    pub note: Option<String>,
}

const CALL_COMMENT: &str = "; Written by Logos: reads the OpenStreetMap layer from data/. Keep it after clear-all, setup-place and load-elevation.";

const HEADER_HELPER: &str = r#"
; The number on the next header line of the open ESRI ASCII grid ("ncols 106").
to-report logos-asc-header
  let line file-read-line
  report read-from-string substring line (position " " line + 1) length line
end
"#;

const ROADS: &str = r#"
; Written by Logos: how far each patch is from the nearest road, in meters (the straight line from the
; patch's center to the road as OpenStreetMap draws it), read from data/road-distance.asc. `road?` is true
; where a road runs within half a patch of the center. A patch with no data holds -9999. Plain NetLogo
; (file-open, file-read), so NetLogo 7.0.4 and Logos read the same numbers. Data (c) OpenStreetMap
; contributors, ODbL: see data/ATTRIBUTION.md.
to load-roads
  if not file-exists? "data/road-distance.asc" [
    error "data/road-distance.asc is not in this model's folder. Get the roads again."
  ]
  file-open "data/road-distance.asc"
  let ncols logos-asc-header
  let nrows logos-asc-header
  let west logos-asc-header
  let south logos-asc-header
  let cell logos-asc-header
  let nodata logos-asc-header
  if ncols != world-width or nrows != world-height [
    file-close
    error (word "data/road-distance.asc is " ncols " by " nrows " cells, but this world is " world-width " by " world-height " patches. Get the roads again for this world.")
  ]
  let r max-pycor
  while [ r >= min-pycor ] [
    let c min-pxcor
    while [ c <= max-pxcor ] [
      let v file-read
      ask patch c r [
        set road-distance ifelse-value (v = nodata) [ -9999 ] [ v ]
        set road? (v != nodata and v <= cell / 2)
      ]
      set c c + 1
    ]
    set r r - 1
  ]
  file-close
  ; Written by Logos: draws the roads gray on the 2D view. Delete this line to color the patches yourself.
  ask patches with [ road? ] [ set pcolor gray ]
end
"#;

const LAKES: &str = r#"
; Written by Logos: which patches are lake, pond or reservoir water (`lake?` is true there), read from
; data/lakes.asc: a patch is water when its center is inside a water body of OpenStreetMap (an island is
; not). Plain NetLogo (file-open, file-read). Data (c) OpenStreetMap contributors, ODbL: see
; data/ATTRIBUTION.md.
to load-lakes
  if not file-exists? "data/lakes.asc" [
    error "data/lakes.asc is not in this model's folder. Get the lakes again."
  ]
  file-open "data/lakes.asc"
  let ncols logos-asc-header
  let nrows logos-asc-header
  let west logos-asc-header
  let south logos-asc-header
  let cell logos-asc-header
  let nodata logos-asc-header
  if ncols != world-width or nrows != world-height [
    file-close
    error (word "data/lakes.asc is " ncols " by " nrows " cells, but this world is " world-width " by " world-height " patches. Get the lakes again for this world.")
  ]
  let r max-pycor
  while [ r >= min-pycor ] [
    let c min-pxcor
    while [ c <= max-pxcor ] [
      let v file-read
      ask patch c r [ set lake? (v != nodata and v = 1) ]
      set c c + 1
    ]
    set r r - 1
  ]
  file-close
  ; Written by Logos: draws the water blue on the 2D view. Delete this line to color the patches yourself.
  ask patches with [ lake? ] [ set pcolor blue ]
end
"#;

fn defines(code: &str, kind: &str, name: &str) -> bool {
    code.lines().any(|l| {
        let c = code_part(l).trim().to_ascii_lowercase();
        c == format!("{kind} {name}") || c.starts_with(&format!("{kind} {name} "))
    })
}

/// Puts `proc` in `to setup`: where it already is, else after the first of `after` that the
/// setup calls, else after `setup-place`, else after the first `clear-all`.
fn call_in_setup(code: &str, proc: &str, after: &[&str]) -> (String, bool, Option<String>) {
    let no_setup = format!(
        "No `setup` procedure was found, so `{proc}` is not called yet. Add the line `{proc}` to your setup, after clear-all and after the lines that make your patches."
    );
    let lines: Vec<&str> = code.lines().collect();
    let Some(start) = lines.iter().position(|l| {
        let c = code_part(l).trim().to_ascii_lowercase();
        c == "to setup" || c.starts_with("to setup ")
    }) else {
        return (code.to_string(), false, Some(no_setup));
    };
    let Some(end) =
        (start + 1..lines.len()).find(|&i| code_part(lines[i]).trim().eq_ignore_ascii_case("end"))
    else {
        return (code.to_string(), false, Some(no_setup));
    };
    let body = &lines[start + 1..end];
    let at = |word: &str| body.iter().position(|l| has_word(l, word));
    let existing = at(proc);
    let anchor = existing
        .or_else(|| after.iter().find_map(|w| at(w)))
        .or_else(|| at("setup-place").or_else(|| at("clear-all")));
    let Some(i) = anchor else {
        return (
            code.to_string(),
            false,
            Some(format!(
                "Your `setup` has no clear-all or setup-place line to put `{proc}` after, so it is not called yet. Add the line `{proc}` to your setup, after the line that makes your patches."
            )),
        );
    };
    let wiped = body[i + 1..]
        .iter()
        .find(|l| WIPES.iter().any(|w| has_word(l, w)));
    let note = wiped.map(|l| {
        format!(
            "Your setup has `{}` after the line that calls `{proc}`; that line may clear what it read. Call `{proc}` again after it.",
            code_part(l).trim()
        )
    });
    if existing.is_some() {
        return (code.to_string(), true, note);
    }
    let indent: String = body[i].chars().take_while(|c| c.is_whitespace()).collect();
    let mut out: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    out.insert(start + 1 + i + 1, format!("{indent}{proc} {CALL_COMMENT}"));
    (join(out, code), true, note)
}

/// The model's code with the wanted layers connected, and whether setup calls them.
pub fn connect_code(code: &str, want: Held) -> Edit {
    let mut vars: Vec<&str> = Vec::new();
    if want.roads {
        vars.extend(["road-distance", "road?"]);
    }
    if want.lakes {
        vars.push("lake?");
    }
    if vars.is_empty() {
        return Edit {
            code: code.to_string(),
            in_setup: false,
            note: None,
        };
    }
    let mut out =
        logos_capabilities::behavior::ensure_breed_and_own(code, "patches", "patch", &vars);
    let add = |out: &mut String, text: &str| {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(text);
    };
    if !defines(&out, "to-report", "logos-asc-header") {
        add(&mut out, HEADER_HELPER);
    }
    if want.roads && !defines(&out, "to", "load-roads") {
        add(&mut out, ROADS);
    }
    if want.lakes && !defines(&out, "to", "load-lakes") {
        add(&mut out, LAKES);
    }
    let (mut in_setup, mut note) = (true, None);
    if want.roads {
        let (c, ok, n) = call_in_setup(&out, "load-roads", &["load-elevation"]);
        out = c;
        in_setup = in_setup && ok;
        note = note.or(n);
    }
    if want.lakes {
        let (c, ok, n) = call_in_setup(&out, "load-lakes", &["load-roads", "load-elevation"]);
        out = c;
        in_setup = in_setup && ok;
        note = note.or(n);
    }
    Edit {
        code: out,
        in_setup,
        note,
    }
}

const INFO_HEADING: &str = "## Roads and lakes";
const CREDIT: &str = "\u{a9} OpenStreetMap contributors. The data is available under the Open Database License (https://www.openstreetmap.org/copyright). A database made from it that is shared must be offered under the same license.";

/// The Info text with a section for the layers (once), and the "water is not part of this world" sentence made true.
pub fn info_with(info: &str, want: Held) -> String {
    if (!want.roads && !want.lakes) || info.contains(INFO_HEADING) {
        return info.to_string();
    }
    let mut s = String::from(INFO_HEADING);
    s.push_str("\n\n");
    if want.roads {
        s.push_str("* **Roads**: `road-distance`, the distance in meters from the patch's center to the nearest road (roads a vehicle can use, down to tracks; roads up to about 5 km beyond the edge count), and `road?`, true where a road runs within half a patch of the center. The roads are drawn gray.\n");
    }
    if want.lakes {
        s.push_str("* **Lakes**: `lake?`, true where the patch's center is in a lake, pond or reservoir. The lakes are drawn blue.\n");
    }
    s.push_str(&format!(
        "\nData: {CREDIT} The files are in the model's `data` folder, with `ATTRIBUTION.md`.\n"
    ));
    let mut out = info.replace(
        "Water and land cover are not part of this world yet.",
        "Land cover is not part of this world yet.",
    );
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push('\n');
    out.push_str(&s);
    out
}

/// Applies both edits to one model. Returns the code edit's result.
pub fn apply(n: &mut Nlogox, want: Held) -> Result<Edit, String> {
    let code = n.code().map_err(|e| e.to_string())?;
    let edit = connect_code(&code, want);
    if edit.code != code {
        n.set_code(&edit.code).map_err(|e| e.to_string())?;
    }
    let info = n.info().map_err(|e| e.to_string())?;
    let updated = info_with(&info, want);
    if updated != info {
        n.set_info(&updated).map_err(|e| e.to_string())?;
    }
    Ok(edit)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: Held = Held {
        roads: true,
        lakes: true,
    };
    const MODEL: &str = "extensions [ gis ]\npatches-own [ elevation ]\nto setup\n  clear-all\n  setup-place\n  load-elevation\n  reset-ticks\nend\nto setup-place\nend\nto load-elevation\nend\n";

    fn setup_body(code: &str) -> Vec<&str> {
        let lines: Vec<&str> = code.lines().collect();
        let s = lines
            .iter()
            .position(|l| l.starts_with("to setup"))
            .unwrap();
        let e = (s..lines.len()).find(|&i| lines[i] == "end").unwrap();
        lines[s + 1..e].to_vec()
    }

    fn at(body: &[&str], w: &str) -> usize {
        body.iter().position(|l| l.trim().starts_with(w)).unwrap()
    }

    #[test]
    fn roads_and_lakes_are_declared_defined_and_called_after_the_elevation() {
        let e = connect_code(MODEL, BOTH);
        assert!(e.in_setup && e.note.is_none(), "{:?}", e.note);
        for v in ["road-distance", "road?", "lake?"] {
            assert!(e.code.contains(v), "{v}");
        }
        assert!(e.code.contains("to load-roads") && e.code.contains("to load-lakes"));
        assert_eq!(e.code.matches("to-report logos-asc-header").count(), 1);
        let body = setup_body(&e.code);
        assert!(at(&body, "load-elevation") < at(&body, "load-roads"));
        assert!(at(&body, "load-roads") < at(&body, "load-lakes"));
        assert!(at(&body, "load-lakes") < at(&body, "reset-ticks"));
    }

    #[test]
    fn running_it_again_changes_nothing_and_a_missing_layer_adds_nothing() {
        let once = connect_code(MODEL, BOTH).code;
        assert_eq!(connect_code(&once, BOTH).code, once);
        let lakes = connect_code(
            MODEL,
            Held {
                roads: false,
                lakes: true,
            },
        );
        assert!(lakes.code.contains("to load-lakes") && !lakes.code.contains("load-roads"));
        // The roads come later: they go before the lakes' call.
        let later = connect_code(&lakes.code, BOTH).code;
        let body = setup_body(&later);
        assert!(
            at(&body, "load-roads") < at(&body, "load-lakes"),
            "{body:?}"
        );
    }

    #[test]
    fn the_helper_is_not_written_twice_and_a_setup_that_wipes_is_told() {
        let with_helper = format!("{MODEL}\nto-report logos-asc-header\n  report 0\nend\n");
        let e = connect_code(&with_helper, BOTH);
        assert_eq!(e.code.matches("to-report logos-asc-header").count(), 1);
        let wipes = MODEL.replace("  reset-ticks\n", "  clear-patches\n");
        assert!(
            connect_code(&wipes, BOTH)
                .note
                .unwrap()
                .contains("clear-patches")
        );
        let none = connect_code("to go\nend\n", BOTH);
        assert!(!none.in_setup && none.note.unwrap().contains("No `setup`"));
    }

    #[test]
    fn the_info_names_the_layers_and_the_credit_once() {
        let info = "## Name\n\nA blank world.\n\nThe world holds real land data:\n\n* **Elevation**\n\nWater and land cover are not part of this world yet.";
        let out = info_with(info, BOTH);
        assert!(out.contains("## Roads and lakes") && out.contains("OpenStreetMap contributors"));
        assert!(out.contains("Land cover is not part of this world yet."));
        assert_eq!(info_with(&out, BOTH), out);
        let none = Held {
            roads: false,
            lakes: false,
        };
        assert_eq!(info_with(info, none), info);
    }
}
