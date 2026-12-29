//! `logos data protect` on a synthetic file (invented coordinates and names).

use std::process::Command;

const DICTIONARY: &str = r#"
[sensitivity]
class = "site-location"

[[column]]
name = "id"
transform = "pseudonymize"

[[column]]
name = "lon"
unit = "degrees"
transform = "coarsen"
grid_km = 10

[[column]]
name = "lat"
unit = "degrees"
transform = "coarsen"
grid_km = 10

[[column]]
name = "kind"
sensitivity = "public"
"#;

const DATA: &str = "id,lon,lat,kind\n\
INVENTED-SITE-001,-101.234567,35.765432,sherd\n\
INVENTED-SITE-002,-101.230011,35.761199,sherd\n";

fn logos(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_logos"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

#[test]
fn protect_writes_the_derivative_beside_data_private() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("logos.toml"), "").unwrap();
    let private = dir.path().join("data/private");
    std::fs::create_dir_all(&private).unwrap();
    std::fs::write(private.join("sites.csv"), DATA).unwrap();
    std::fs::write(private.join("sites.dictionary.toml"), DICTIONARY).unwrap();
    let out = logos(
        dir.path(),
        &[
            "data",
            "protect",
            "data/private/sites.csv",
            "--dictionary",
            "data/private/sites.dictionary.toml",
        ],
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stdout}\n{stderr}");
    assert!(stdout.contains("class public"), "{stdout}");
    let csv = std::fs::read_to_string(dir.path().join("data/sites.derived.csv")).unwrap();
    let dict =
        std::fs::read_to_string(dir.path().join("data/sites.derived.dictionary.toml")).unwrap();
    assert_eq!(csv.lines().count(), 3);
    let rows: Vec<&str> = csv.lines().skip(1).collect();
    // Both points are in one 10 km cell: the same coordinates.
    assert_eq!(
        rows[0].split_once(',').unwrap().1,
        rows[1].split_once(',').unwrap().1
    );
    assert_eq!(
        std::fs::read_to_string(private.join("sites.csv")).unwrap(),
        DATA
    );
    assert_eq!(
        std::fs::read(private.join("pseudonym.key")).unwrap().len(),
        32
    );
    for raw in [
        "INVENTED-SITE",
        "101.234567",
        "35.765432",
        "101.230011",
        "35.761199",
    ] {
        assert!(!csv.contains(raw) && !dict.contains(raw), "{raw}");
        assert!(!stdout.contains(raw) && !stderr.contains(raw), "{raw}");
    }
}

#[test]
fn protect_errors_name_the_row_not_the_value() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("logos.toml"), "").unwrap();
    std::fs::write(
        dir.path().join("sites.csv"),
        "id,lon,lat,kind\nINVENTED-SITE-003,Hidden-Valley-Spring,35.7,wall\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("sites.dictionary.toml"), DICTIONARY).unwrap();
    let out = logos(
        dir.path(),
        &[
            "data",
            "protect",
            "sites.csv",
            "--dictionary",
            "sites.dictionary.toml",
        ],
    );
    assert!(!out.status.success());
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(all.contains("row 1") && all.contains("`lon`"), "{all}");
    for raw in ["Hidden-Valley-Spring", "INVENTED-SITE-003", "35.7"] {
        assert!(!all.contains(raw), "{raw} in {all}");
    }
    assert!(!dir.path().join("sites.derived.csv").exists());
}

#[test]
fn protect_of_a_bare_file_name_in_data_private_writes_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("logos.toml"), "").unwrap();
    let private = dir.path().join("data/private");
    std::fs::create_dir_all(&private).unwrap();
    std::fs::write(private.join("sites.csv"), DATA).unwrap();
    std::fs::write(private.join("sites.dictionary.toml"), DICTIONARY).unwrap();
    let out = logos(
        &private,
        &[
            "data",
            "protect",
            "sites.csv",
            "--dictionary",
            "sites.dictionary.toml",
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(dir.path().join("data/sites.derived.csv").is_file());
    assert!(!private.join("sites.derived.csv").exists());
}
