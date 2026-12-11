//! The library makes the Dust Bowl model's recording of the same ten years with soil conservation, byte for byte, as the files shipped
//! beside the model (`reference/conservation` in the real-place Dust Bowl example). The reference line gives the switches to set, the steps and
//! the seed, so the recording is the same each time and a switch is recorded as true or false. The shipped recording has every step of
//! the run as frames (`--recording --frames`); made without frames, the run's grids and counts are the same bytes, so reading the frames
//! does not change the run.

use std::path::{Path, PathBuf};

fn files_under(dir: &Path, base: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            files_under(&p, base, out);
        } else {
            out.push(p.strip_prefix(base).unwrap().to_path_buf());
        }
    }
}

fn text_of(p: &Path) -> String {
    std::fs::read_to_string(p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        .replace("\r\n", "\n")
}

#[test]
fn the_library_makes_the_shipped_conservation_recording_exactly() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let folder = root.join("examples/dustbowl-real-place");
    if !folder.is_dir() {
        eprintln!("skipped: the Dust Bowl example is not in this tree");
        return;
    }
    let model = folder.join("Dust-Bowl-real-place-native.nlogox");
    let shipped = folder.join("reference/conservation");
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("recording");
    let said =
        logos_landscape_record::record_frames(model.to_str().unwrap(), &out, 1, &[], false, true)
            .expect("the recording is made");
    assert!(said.contains("soil conservation"), "{said}");
    let (mut made, mut have) = (Vec::new(), Vec::new());
    files_under(&out, &out, &mut made);
    files_under(&shipped, &shipped, &mut have);
    // The data dictionary beside the grids is written by hand, not by the recorder.
    have.retain(|f| !f.to_string_lossy().ends_with(".dictionary.toml"));
    let fix = "make it again with: logos landscape export examples/dustbowl-real-place/Dust-Bowl-real-place-native.nlogox examples/dustbowl-real-place/reference/conservation --recording --frames --force";
    assert_eq!(made, have, "the same files; {fix}");
    for f in &made {
        assert_eq!(
            text_of(&out.join(f)),
            text_of(&shipped.join(f)),
            "{} differs; {fix}",
            f.display()
        );
    }
    // What the recording says it is: switches as true and false, the seed, the ten years.
    let j: serde_json::Value = serde_json::from_str(&text_of(&out.join("recording.json"))).unwrap();
    assert_eq!(j["set"]["soil-conservation?"], true);
    assert_eq!(j["settings"]["shelterbelts?"], true);
    assert_eq!(j["seed"], 1935);
    assert_eq!(j["steps"], 120);
}

/// Without frames, the same run writes the same grids and counts: the frames' reporters only read (`sort patches`, `sort turtles`,
/// the counts, the shown globals and the haze), so they draw none of the model's random numbers.
#[test]
fn reading_frames_does_not_change_the_run() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let folder = root.join("examples/dustbowl-real-place");
    if !folder.is_dir() {
        eprintln!("skipped: the Dust Bowl example is not in this tree");
        return;
    }
    let model = folder.join("Dust-Bowl-real-place-native.nlogox");
    let shipped = folder.join("reference/conservation");
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("plain");
    logos_landscape_record::record(model.to_str().unwrap(), &out, 1, &[], false)
        .expect("the recording is made");
    let mut made = Vec::new();
    files_under(&out, &out, &mut made);
    assert!(made.iter().all(|f| !f.starts_with("frames")), "{made:?}");
    for f in made.iter().filter(|f| f.starts_with("grids")) {
        assert_eq!(
            text_of(&out.join(f)),
            text_of(&shipped.join(f)),
            "{} differs with frames read",
            f.display()
        );
    }
    let plain: serde_json::Value =
        serde_json::from_str(&text_of(&out.join("recording.json"))).unwrap();
    let mut with: serde_json::Value =
        serde_json::from_str(&text_of(&shipped.join("recording.json"))).unwrap();
    assert!(with.get("frames").is_some());
    with.as_object_mut().unwrap().remove("frames");
    assert_eq!(plain, with, "the same recording but for its frames");
    // The last frame is the end of the run: the same values as the grid.
    let last = text_of(&shipped.join("frames/tint-0.txt"));
    let lines: Vec<&str> = last.lines().collect();
    assert_eq!(
        lines.len(),
        121,
        "after setup and after each of the 120 months"
    );
    let grid = text_of(&shipped.join("grids/tint-0.asc"));
    let cells: Vec<&str> = grid.lines().skip(6).flat_map(|l| l.split(' ')).collect();
    let end: Vec<&str> = lines[120].split(' ').collect();
    assert_eq!(end, cells);
    let steps: serde_json::Value =
        serde_json::from_str(&text_of(&shipped.join("frames/steps.json"))).unwrap();
    assert_eq!(steps.as_array().unwrap().len(), 121);
    assert_eq!(steps[120]["counts"][0]["part"], with["counts"][0]["part"]);
    assert_eq!(steps[0]["tick"], 0.0);
}
