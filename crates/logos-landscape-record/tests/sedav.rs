//! The library makes S'edav Va'aki's usual-year fingerprints the same, byte for byte, as the file shipped beside the model
//! (`logos landscape fingerprint` calls this `fingerprint_recording`). The recording itself does not ship: the model reads restricted
//! data. Where that data is absent the test says so and skips.

use std::path::PathBuf;

#[test]
fn the_library_makes_the_shipped_fingerprints_exactly() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let model = root.join("examples/sedav-vaaki-world");
    for needed in ["data/relief/elevation.asc", "data/feature-labels.csv"] {
        if !model.join(needed).is_file() {
            eprintln!(
                "skipped: {needed} (restricted S'edav data, local reading only) is not in this tree, so the fingerprints cannot be replayed here"
            );
            return;
        }
    }
    let made = logos_landscape_record::fingerprint_recording(
        model.to_str().unwrap(),
        1,
        &[(
            "river-flow".to_owned(),
            logos_landscape_record::SetValue::Number(8.0),
        )],
    )
    .expect("the fingerprints are made");
    assert!(made.contains("A usual year"), "{made}");
    let shipped = std::fs::read_to_string(model.join("reference/usual-year/fingerprints.json"))
        .expect("fingerprints.json is shipped")
        .replace("\r\n", "\n");
    assert_eq!(made, shipped, "fingerprints.json differs from a fresh run");
}

/// The recording itself is refused for this model (restricted inputs), so a recording cannot be made by this route and shipped.
#[test]
fn the_recording_of_the_restricted_world_is_refused() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let model = root.join("examples/sedav-vaaki-world");
    if !model.join("data/relief/elevation.asc").is_file() {
        eprintln!("skipped: the restricted S'edav data is not in this tree");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let err = logos_landscape_record::record(
        model.to_str().unwrap(),
        &tmp.path().join("r"),
        1,
        &[],
        false,
    )
    .expect_err("a model with restricted data has no recording");
    assert!(err.contains("restricted"), "{err}");
}
