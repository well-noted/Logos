//! Protected data in published packages, with invented data only: no real place, site or
//! person. A raw value of a site-location dataset in the Info, the code, a CSV or a notebook fails the package without printing the
//! value; the coarsened derivative passes and the package lists the datasets; a withdrawn dataset blocks the package.

use std::path::Path;

use logos_publish::protected::vocabulary::{CARE_CITATION, CARE_WORDS, LAND_ACK_FILE};
use logos_publish::{Form, Options, build};

const DATE: &str = "2026-12-01";

/// Invented sites, coordinates and keepers.
const RAW: &str = "site,x,y,keeper\nAlpha Hollow,523417.82,3712345.1,Quill Marrowby\nBeta Rise,524980.33,3713877.65,Ottilie Fenwright\n";
/// The same, coarsened to the 10 km grid and pseudonymized.
const DERIVED: &str = "site,x,y\np-1a2b3c4d5e6f,525000,3715000\np-9f8e7d6c5b4a,525000,3715000\n";

fn model(code_extra: &str, info_extra: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\"><code><![CDATA[globals [ home ]\nto setup\n  clear-all\n  set home 0{code_extra}\n  reset-ticks\nend\nto go\n  tick\nend\n]]></code><widgets></widgets><info><![CDATA[{ACK}\n\nThe data follow the {CARE_WORDS} ({CARE_CITATION}).\n\n## WHAT IS IT?\n\nInvented camps on an invented plain.{info_extra}\n]]></info></model>\n"
    )
}

/// An invented land acknowledgement (the Info carries it before "What is it?", with the CARE citation).
const ACK: &str = "An invented acknowledgement of an invented plain.";

const PROJECT: &str = "[project]\nmodel = \"Camps.nlogox\"\n\n[[files]]\npath = \"data/sites.derived.csv\"\nrole = \"input\"\ndictionary = \"data/sites.derived.dictionary.toml\"\n\n[[authors]]\nname = \"Ada Lovelace\"\n\n[publication]\ntitle = \"Invented camps\"\ndescription = \"Camps on an invented plain.\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\n";

/// A project whose model reads the coarsened derivative of a site-location dataset kept under `data/private/`.
fn project(model_text: &str, sensitivity_extra: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    std::fs::create_dir_all(p.join("data/private")).unwrap();
    std::fs::create_dir_all(p.join("src")).unwrap();
    std::fs::write(p.join(LAND_ACK_FILE), format!("{ACK}\n")).unwrap();
    for (name, text) in [
        ("Camps.nlogox", model_text),
        ("logos.toml", PROJECT),
        ("data/private/sites.csv", RAW),
        ("data/sites.derived.csv", DERIVED),
        (
            "data/sites.derived.dictionary.toml",
            "description = \"The invented camps, coarsened\"\n[sensitivity]\nclass = \"public\"\n\n[[column]]\nname = \"x\"\ntransform = \"coarsen\"\ngrid_km = 10.0\n",
        ),
    ] {
        std::fs::write(p.join(name), text).unwrap();
    }
    std::fs::write(
        p.join("data/private/sites.dictionary.toml"),
        format!("description = \"Invented camps\"\n[sensitivity]\nclass = \"site-location\"\nindigenous = false\n{sensitivity_extra}\n"),
    )
    .unwrap();
    dir
}

fn options(dir: &Path) -> Options {
    Options {
        form: Form::Comses,
        results: Vec::new(),
        out: dir.join("packages"),
        date: Some(DATE.into()),
        secrets: Vec::new(),
        runs: Vec::new(),
    }
}

fn refused(dir: &Path) -> String {
    let e = build(dir, &options(dir)).unwrap_err();
    for raw in ["523417", "3712345", "Marrowby", "Hollow"] {
        assert!(!e.contains(raw), "the refusal shows a value: {e}");
    }
    // Nothing of the refused package is left.
    let left: Vec<_> = std::fs::read_dir(dir.join("packages"))
        .map(|d| d.filter_map(Result::ok).map(|e| e.file_name()).collect())
        .unwrap_or_default();
    assert!(
        left.iter().all(|n| n.to_string_lossy().starts_with('.')),
        "{left:?}"
    );
    e
}

#[test]
fn the_coarsened_derivative_publishes_with_its_datasets_listed() {
    let dir = project(&model("", ""), "");
    let built = build(dir.path(), &options(dir.path())).unwrap();
    let p = &built.packages[0];
    let list = std::fs::read_to_string(p.dir.join("datasets.toml")).unwrap();
    assert!(list.contains("contains_protected_inputs = true"), "{list}");
    assert!(
        list.contains("file = \"data/private/sites.csv\"")
            && list.contains("class = \"site-location\""),
        "{list}"
    );
    assert!(list.contains("file = \"data/sites.derived.csv\"") && list.contains("\"x:coarsen\""));
    assert!(p.files.iter().any(|f| f.path == "datasets.toml"));
    // The raw file never goes in.
    assert!(!p.files.iter().any(|f| f.path.contains("private")));
}

#[test]
fn a_raw_value_in_the_info_fails_the_package() {
    let dir = project(
        &model("", "\n\nThe first camp is at 523417.82, 3712345.1."),
        "",
    );
    let e = refused(dir.path());
    assert!(
        e.contains("protected-number") && e.contains(".nlogox"),
        "{e}"
    );
}

#[test]
fn a_raw_value_in_the_code_fails_the_package() {
    let dir = project(&model("\n  set home 3712345.1", ""), "");
    let e = refused(dir.path());
    assert!(
        e.contains("protected-number") && e.contains("Camps.nlogox"),
        "{e}"
    );
}

#[test]
fn a_raw_name_in_a_csv_fails_the_package() {
    let dir = project(&model("", ""), "");
    std::fs::write(
        dir.path().join("data/sites.derived.csv"),
        format!("{DERIVED}p-000000000000,525000,3715000,Quill Marrowby\n"),
    )
    .unwrap();
    let e = refused(dir.path());
    assert!(
        e.contains("protected-text")
            && e.contains("sites.derived.csv")
            && e.contains("column keeper"),
        "{e}"
    );
}

#[test]
fn a_raw_value_in_a_notebook_fails_the_package() {
    let dir = project(&model("", ""), "");
    std::fs::create_dir_all(dir.path().join("notebooks")).unwrap();
    std::fs::write(
        dir.path().join("notebooks/look.ipynb"),
        r#"{"cells":[{"cell_type":"code","source":["camp = (524980.33, 3713877.65)\n"]}],"nbformat":4}"#,
    )
    .unwrap();
    let toml = format!("{PROJECT}\n[[files]]\npath = \"notebooks/look.ipynb\"\nrole = \"input\"\n");
    std::fs::write(dir.path().join("logos.toml"), toml).unwrap();
    let e = refused(dir.path());
    assert!(
        e.contains("protected-number") && e.contains("look.ipynb"),
        "{e}"
    );
}

#[test]
fn a_withdrawn_dataset_blocks_the_package() {
    let dir = project(
        &model("", ""),
        "withdrawn = true\nwithdrawn_on = \"2026-11-30\"",
    );
    let e = refused(dir.path());
    assert!(e.contains("dataset-withdrawn"), "{e}");
}

#[test]
fn a_community_controlled_dataset_needs_recorded_permission() {
    let dir = project(&model("", ""), "");
    let dict = dir.path().join("data/private/sites.dictionary.toml");
    std::fs::write(
        &dict,
        "[sensitivity]\nclass = \"community-controlled\"\npermission = \"pending\"\n",
    )
    .unwrap();
    assert!(refused(dir.path()).contains("community-controlled-without-permission"));
    std::fs::write(
        &dict,
        "[sensitivity]\nclass = \"community-controlled\"\npermission = \"recorded\"\nauthority = \"An invented council\"\ncare_statement = \"Invented for a test.\"\n",
    )
    .unwrap();
    build(dir.path(), &options(dir.path())).unwrap();
}

/// An unreviewed dataset (no class) refuses the package.
#[test]
fn an_unreviewed_dataset_refuses_the_package() {
    let dir = project(&model("", ""), "");
    std::fs::write(
        dir.path().join("data/sites.derived.dictionary.toml"),
        "description = \"The invented camps, coarsened\"\n",
    )
    .unwrap();
    assert!(refused(dir.path()).contains("dataset-unreviewed"));
}

/// Beside protected inputs, a file the scan cannot read (a spreadsheet) refuses the package.
#[test]
fn an_unscannable_file_refuses_the_package() {
    let dir = project(&model("", ""), "");
    std::fs::write(
        dir.path().join("data/camps.xlsx"),
        b"PK\x03\x04\x14\x00not read",
    )
    .unwrap();
    let toml = format!("{PROJECT}\n[[files]]\npath = \"data/camps.xlsx\"\nrole = \"input\"\n");
    std::fs::write(dir.path().join("logos.toml"), toml).unwrap();
    let e = refused(dir.path());
    assert!(
        e.contains("file-unscannable") && e.contains("camps.xlsx"),
        "{e}"
    );
}

/// An RO-Crate made from protected inputs converts only against the project it was made from.
#[test]
fn a_protected_ro_crate_converts_only_against_its_project() {
    let dir = project(&model("", ""), "");
    let mut o = options(dir.path());
    o.form = Form::RoCrate;
    let built = build(dir.path(), &o).unwrap();
    let crate_dir = &built.packages[0].dir;
    assert!(crate_dir.join("datasets.toml").is_file());
    let out = dir.path().join("converted");
    let e = logos_publish::convert_to_comses(crate_dir, &out).unwrap_err();
    assert!(e.contains("has data inputs"), "{e}");
    // Deleting its datasets.toml does not make it public.
    std::fs::remove_file(crate_dir.join("datasets.toml")).unwrap();
    let e = logos_publish::convert_to_comses(crate_dir, &out).unwrap_err();
    assert!(e.contains("has data inputs") && !e.contains("  "), "{e}");
    // A raw value put into the RO-Crate afterwards is caught against the project.
    std::fs::write(
        crate_dir.join("model/data/sites.derived.csv"),
        format!("{DERIVED}x,523417.82,0\n"),
    )
    .unwrap();
    let e = logos_publish::convert_to_comses_from(crate_dir, &out, Some(dir.path())).unwrap_err();
    assert!(
        e.contains("protected-number") && !e.contains("523417"),
        "{e}"
    );
    std::fs::write(crate_dir.join("model/data/sites.derived.csv"), DERIVED).unwrap();
    let c = logos_publish::convert_to_comses_from(crate_dir, &out, Some(dir.path())).unwrap();
    assert!(c.packages[0].dir.join("datasets.toml").is_file());
}

/// A package with protected inputs needs the acknowledgement text in its Info.
#[test]
fn a_package_with_protected_inputs_needs_g4() {
    let dir = project(&model("", ""), "");
    std::fs::remove_file(dir.path().join(LAND_ACK_FILE)).unwrap();
    assert!(refused(dir.path()).contains("info-g4-no-acknowledgement"));
    let dir = project(&model("", "").replace(CARE_CITATION, "a citation"), "");
    assert!(refused(dir.path()).contains("info-g4-no-care-citation"));
}

/// A picture called a picture without a picture's bytes is refused beside protected inputs; a real one passes beside
/// the acknowledgement text.
#[test]
fn media_in_a_package_is_decided_by_its_bytes() {
    let dir = project(&model("", ""), "");
    std::fs::create_dir_all(dir.path().join("info")).unwrap();
    std::fs::write(
        dir.path().join("info/map.png"),
        b"x,y\n523417.82,1\nCaf\xe9\n",
    )
    .unwrap();
    let toml = format!("{PROJECT}\n[[files]]\npath = \"info/map.png\"\nrole = \"input\"\n");
    std::fs::write(dir.path().join("logos.toml"), &toml).unwrap();
    assert!(refused(dir.path()).contains("file-unscannable"));
    std::fs::write(
        dir.path().join("info/map.png"),
        b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\xff",
    )
    .unwrap();
    build(dir.path(), &options(dir.path())).unwrap();
}

/// The copy in protected.rs of the strictness table is logos-project's, in the same order.
#[test]
fn the_strictness_copy_is_logos_projects() {
    let theirs: Vec<&str> = logos_project::sensitivity::STRICTNESS_ORDER
        .iter()
        .map(|c| c.as_str())
        .collect();
    assert_eq!(
        logos_publish::protected::vocabulary::BY_STRICTNESS.to_vec(),
        theirs
    );
}

/// The sentence that marks a package this tool wrote is in the README `package.rs` writes, and a package written into
/// the project folder is not read back as data.
#[test]
fn a_written_package_is_recognized_and_skipped() {
    let dir = project(&model("", ""), "");
    let built = build(dir.path(), &options(dir.path())).unwrap();
    let p = &built.packages[0];
    let readme = std::fs::read_to_string(p.dir.join("docs/README.md")).unwrap();
    assert!(readme.contains(logos_publish::protected::PACKAGE_README_MARK));
    assert!(logos_publish::protected::written_package(&p.dir));
    let inputs = logos_publish::protected::ProtectedInputs::of_model_folder(dir.path());
    assert!(
        inputs
            .datasets()
            .iter()
            .all(|d| !d.file.starts_with("packages/")),
        "{:?}",
        inputs.datasets()
    );
}

/// Another study's published package placed under `data/` as an input is data: the package of this model is
/// refused for its withdrawn dictionary, however much the folder looks like a package this tool wrote.
#[test]
fn a_foreign_package_under_data_is_read_and_refuses_the_package() {
    let dir = project(&model("", ""), "");
    let other = dir.path().join("data/other-study");
    for (name, text) in [
        ("manifest-sha256.txt", "x"),
        ("ro-crate-metadata.json", "{}"),
        ("model/logos.toml", "[project]\n"),
        (
            "docs/README.md",
            "# Other 1.0.0\n\nA NetLogo 7.0.4 model, packaged with its results and their evidence on 2026-12-02.\n",
        ),
        ("datasets.toml", "contains_protected_inputs = true\n"),
        ("model/people.csv", "name,year\nQuill Marrowby,1987\n"),
        (
            "model/people.dictionary.toml",
            "[sensitivity]\nclass = \"personal\"\n",
        ),
        ("model/old.csv", "a,b\n1,2\n"),
        (
            "model/old.dictionary.toml",
            "[sensitivity]\nclass = \"public\"\nwithdrawn = true\n",
        ),
    ] {
        let f = other.join(name);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }
    assert!(logos_publish::protected::written_package(&other));
    let e = refused(dir.path());
    assert!(
        e.contains("dataset-withdrawn") && e.contains("data/other-study/model/old.dictionary.toml"),
        "{e}"
    );
    // Its dictionaries are read for the datasets list too (the personal one is a dataset of this model).
    let inputs = logos_publish::protected::ProtectedInputs::of_model_folder(dir.path());
    assert!(
        inputs
            .datasets()
            .iter()
            .any(|d| d.file.starts_with("data/other-study/") && d.class == "personal"),
        "{:?}",
        inputs.datasets()
    );
}
