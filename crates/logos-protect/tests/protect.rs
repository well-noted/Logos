//! The pipeline on synthetic data (invented coordinates and names, nothing real).

use logos_protect::table::{parse, write};
use logos_protect::{
    Class, Origin, ProtectError, PseudonymKey, derived_dictionary, parse_dictionary, protect,
    protect_file,
};

const DICTIONARY: &str = r#"
description = "Invented survey points for tests"
source = "made up for the logos-protect tests"
license = "CC0-1.0"

[sensitivity]
class = "site-location"
indigenous = true
authority = "An invented council"
permission = "recorded"
care_statement = "test only"

[[column]]
name = "site_id"
transform = "pseudonymize"

[[column]]
name = "x"
unit = "m"
transform = "coarsen"
grid_km = 10

[[column]]
name = "y"
unit = "m"
transform = "coarsen"
grid_km = 10

[[column]]
name = "finder"
sensitivity = "personal"
transform = "drop"

[[column]]
name = "kind"
sensitivity = "public"
description = "what was seen"
"#;

const DATA: &str = "site_id,x,y,finder,kind\n\
SITE-ALPHA-0001,412345.678,3712345.912,Invented Person One,sherd\n\
SITE-ALPHA-0002,412399.111,3712001.004,Invented Person Two,sherd\n\
SITE-BRAVO-0003,-7321.5551,-15.2500001,Invented Person One,wall\n\
SITE-BRAVO-0004,20000.000,30000.000,Invented Person Three,hearth\n";

const RAW_VALUES: &[&str] = &[
    "SITE-ALPHA-0001",
    "SITE-ALPHA-0002",
    "SITE-BRAVO-0003",
    "SITE-BRAVO-0004",
    "412345.678",
    "3712345.912",
    "412399.111",
    "3712001.004",
    "7321.5551",
    "15.2500001",
    "Invented Person One",
    "Invented Person Two",
    "Invented Person Three",
];

fn key(b: u8) -> PseudonymKey {
    PseudonymKey::from_bytes([b; 32])
}

#[test]
fn transforms_columns_and_leaks_no_raw_value() {
    let spec = parse_dictionary(DICTIONARY).unwrap();
    let table = parse(DATA, ',').unwrap();
    let d = protect(&table, &spec, Some(&key(7))).unwrap();
    assert_eq!(d.table.header, ["site_id", "x", "y", "kind"]);
    assert_eq!(d.table.rows.len(), 4);
    assert_eq!(d.table.rows[0][1], "415000");
    assert_eq!(d.table.rows[0][2], "3715000");
    // Two points in one cell, one output.
    assert_eq!(d.table.rows[0][1..3], d.table.rows[1][1..3]);
    assert_eq!(d.table.rows[2][1..3], ["-5000", "-5000"]);
    // On the edge: closed below.
    assert_eq!(d.table.rows[3][1..3], ["25000", "35000"]);
    assert!(d.table.rows[0][0].starts_with("p-") && d.table.rows[0][0].len() == 14);
    assert_ne!(d.table.rows[0][0], d.table.rows[1][0]);
    assert_eq!(d.class, Class::Public);

    let csv = write(&d.table, ',');
    let dict = derived_dictionary(
        &spec,
        &d,
        &Origin {
            file_name: "points.csv",
            sha256: "abc",
            date: "2026-12-01",
            format: "csv",
        },
    );
    for raw in RAW_VALUES {
        assert!(!csv.contains(raw), "{raw} in the derived file");
        assert!(!dict.contains(raw), "{raw} in the derived dictionary");
    }
    let parsed = parse_dictionary(&dict).unwrap();
    assert_eq!(parsed.class, Class::Public);
    // The derived dictionary declares no transforms of its own (running it again is a copy).
    assert!(
        parsed
            .columns
            .iter()
            .all(|c| c.transform == logos_protect::Transform::None)
    );
    let doc: toml_edit::DocumentMut = dict.parse().unwrap();
    assert_eq!(doc["derived_from"]["file"].as_str(), Some("points.csv"));
    assert_eq!(doc["derived_on"].as_str(), Some("2026-12-01"));
    assert_eq!(doc["sensitivity"]["indigenous"].as_bool(), Some(true));
    assert_eq!(
        doc["sensitivity"]["authority"].as_str(),
        Some("An invented council")
    );
    assert_eq!(doc["transforms"].as_array_of_tables().unwrap().len(), 4);
    assert_eq!(doc["suppressed_cells"].as_integer(), Some(0));
}

#[test]
fn pseudonyms_stable_per_key_different_across_keys() {
    let spec = parse_dictionary(DICTIONARY).unwrap();
    let table = parse(DATA, ',').unwrap();
    let a = protect(&table, &spec, Some(&key(7))).unwrap();
    let a2 = protect(&table, &spec, Some(&key(7))).unwrap();
    let b = protect(&table, &spec, Some(&key(8))).unwrap();
    assert_eq!(a, a2);
    for r in 0..4 {
        assert_ne!(a.table.rows[r][0], b.table.rows[r][0]);
    }
    assert!(matches!(
        protect(&table, &spec, None),
        Err(ProtectError::Key(_))
    ));
}

#[test]
fn errors_never_carry_the_value() {
    let spec = parse_dictionary(DICTIONARY).unwrap();
    for bad in [
        "Secret-Place-Name-42",
        "NaN",
        "inf",
        "-infinity",
        "1e400",
        "9.99e300",
    ] {
        let data =
            format!("site_id,x,y,finder,kind\nSITE-ALPHA-0001,{bad},5.5,Invented Person,sherd\n");
        let table = parse(&data, ',').unwrap();
        let e = protect(&table, &spec, Some(&key(1))).unwrap_err();
        let msg = e.to_string();
        assert!(msg.contains("row 1") && msg.contains("`x`"), "{msg}");
        for leak in [bad, "SITE-ALPHA-0001", "Invented Person", "5.5"] {
            assert!(!msg.contains(leak), "{leak} in `{msg}`");
            assert!(!format!("{e:?}").contains(leak), "{leak} in {e:?}");
        }
    }
}

#[test]
fn class_of_what_is_left() {
    // `kind` without its own sensitivity takes the file's class: the derivative stays
    // site-location.
    let dict = DICTIONARY.replace("sensitivity = \"public\"\n", "");
    let spec = parse_dictionary(&dict).unwrap();
    let d = protect(&parse(DATA, ',').unwrap(), &spec, Some(&key(1))).unwrap();
    assert_eq!(d.class, Class::SiteLocation);
    // A column the dictionary doesn't describe takes the file's class too.
    let data = DATA.replace("kind\n", "kind,extra\n").replace('\n', ",e\n");
    let data = data.replacen("kind,extra,e\n", "kind,extra\n", 1);
    let spec = parse_dictionary(DICTIONARY).unwrap();
    let d = protect(&parse(&data, ',').unwrap(), &spec, Some(&key(1))).unwrap();
    assert_eq!(d.class, Class::SiteLocation);
    // Unreviewed and community-controlled sources never give a public derivative.
    for (class, want) in [
        ("unreviewed", Class::Unreviewed),
        ("community-controlled", Class::CommunityControlled),
        ("personal", Class::Public),
    ] {
        let dict = DICTIONARY.replace("\"site-location\"", &format!("\"{class}\""));
        let spec = parse_dictionary(&dict).unwrap();
        let d = protect(&parse(DATA, ',').unwrap(), &spec, Some(&key(1))).unwrap();
        assert_eq!(d.class, want, "{class}");
    }
}

#[test]
fn refusals() {
    let table = parse(DATA, ',').unwrap();
    for dict in [
        DICTIONARY.replace("\"site-location\"", "\"restricted\""),
        DICTIONARY.replace("indigenous = true", "indigenous = true\nwithdrawn = true"),
        // A kept restricted column.
        DICTIONARY.replace("sensitivity = \"public\"", "sensitivity = \"restricted\""),
        // A transformed column the file doesn't have (a misspelt name would leave it raw).
        DICTIONARY.replace("name = \"x\"", "name = \"X\""),
    ] {
        let spec = parse_dictionary(&dict).unwrap();
        assert!(protect(&table, &spec, Some(&key(1))).is_err(), "{dict}");
    }
    // Two header columns of one name.
    let spec = parse_dictionary(DICTIONARY).unwrap();
    let dup = parse("site_id,x,y,finder,x\na,1,2,b,3\n", ',').unwrap();
    assert!(protect(&dup, &spec, Some(&key(1))).is_err());
}

const AGG_DICTIONARY: &str = r#"
[sensitivity]
class = "personal"

[[column]]
name = "household"
transform = "drop"

[[column]]
name = "x"
unit = "m"
transform = "coarsen"
grid_km = 1

[[column]]
name = "people"
transform = "aggregate"
min_cell = 3

[[column]]
name = "village"
sensitivity = "public"
"#;

fn agg_data(rows_a: usize, rows_b: usize) -> String {
    let mut s = String::from("household,x,people,village\n");
    for i in 0..rows_a {
        s.push_str(&format!("HH-A-{i:04},1{i}0.25,{},north\n", i + 2));
    }
    for i in 0..rows_b {
        s.push_str(&format!("HH-B-{i:04},5{i}0.75,{},south\n", i + 1));
    }
    s
}

#[test]
fn aggregate_suppression_is_exact_at_min_cell() {
    let spec = parse_dictionary(AGG_DICTIONARY).unwrap();
    // A has min_cell - 1 = 2 rows: suppressed. B has min_cell = 3 rows: kept.
    let t = parse(&agg_data(2, 3), ',').unwrap();
    let d = protect(&t, &spec, None).unwrap();
    assert_eq!(d.table.header, ["x", "village", "people", "count"]);
    assert_eq!(d.table.rows, [["500", "south", "6", "3"]]);
    assert_eq!((d.suppressed_cells, d.suppressed_rows), (1, 2));
    assert_eq!(d.class, Class::Public);
    // Both at min_cell: nothing suppressed, groups in key order.
    let d = protect(&parse(&agg_data(3, 3), ',').unwrap(), &spec, None).unwrap();
    assert_eq!(
        d.table.rows,
        [["500", "north", "9", "3"], ["500", "south", "6", "3"]]
    );
    assert_eq!((d.suppressed_cells, d.suppressed_rows), (0, 0));
    // Both below: everything suppressed, only the counts remain.
    let d = protect(&parse(&agg_data(1, 2), ',').unwrap(), &spec, None).unwrap();
    assert!(d.table.rows.is_empty());
    assert_eq!((d.suppressed_cells, d.suppressed_rows), (2, 3));
    let csv = write(&d.table, ',');
    for raw in [
        "HH-A-0000",
        "HH-B-0000",
        "HH-B-0001",
        "100.25",
        "500.75",
        "510.75",
    ] {
        assert!(!csv.contains(raw));
    }
    // A non-number in an aggregated column is an error without the value.
    let bad = agg_data(3, 3).replace(",2,north", ",lots-of-people,north");
    let e = protect(&parse(&bad, ',').unwrap(), &spec, None).unwrap_err();
    assert!(!e.to_string().contains("lots-of-people"));
}

#[test]
fn files_written_raw_untouched_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    let private = dir.path().join("data/private");
    std::fs::create_dir_all(&private).unwrap();
    let src = private.join("points.csv");
    let dict = private.join("points.dictionary.toml");
    std::fs::write(&src, DATA).unwrap();
    std::fs::write(&dict, DICTIONARY).unwrap();
    let key_path = private.join("pseudonym.key");
    let out = dir.path().join("data");
    let w = protect_file(&src, &dict, &out, Some(&key_path), "2026-12-01").unwrap();
    assert_eq!(w.data, out.join("points.derived.csv"));
    assert_eq!(w.dictionary, out.join("points.derived.dictionary.toml"));
    assert_eq!(std::fs::read_to_string(&src).unwrap(), DATA);
    assert_eq!(std::fs::read_to_string(&dict).unwrap(), DICTIONARY);
    assert_eq!(std::fs::read(&key_path).unwrap().len(), 32);
    let first = (
        std::fs::read(&w.data).unwrap(),
        std::fs::read(&w.dictionary).unwrap(),
    );
    // Run again: the same bytes (same key, same date).
    let w2 = protect_file(&src, &dict, &out, Some(&key_path), "2026-12-01").unwrap();
    assert_eq!(first.0, std::fs::read(&w2.data).unwrap());
    assert_eq!(first.1, std::fs::read(&w2.dictionary).unwrap());
    let all = format!(
        "{}{}",
        String::from_utf8(first.0).unwrap(),
        String::from_utf8(first.1).unwrap()
    );
    for raw in RAW_VALUES {
        assert!(!all.contains(raw), "{raw}");
    }
    let key_bytes = std::fs::read(&key_path).unwrap();
    let key_hex: String = key_bytes.iter().map(|b| format!("{b:02x}")).collect();
    assert!(!all.contains(&key_hex[..16]));
    let sha = logos_protect::protect::sha256_hex(DATA.as_bytes());
    assert!(all.contains(&sha));
    // Nothing else was written beside the raw file but the key.
    let mut names: Vec<_> = std::fs::read_dir(&private)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["points.csv", "points.dictionary.toml", "pseudonym.key"]
    );
    // The derived file can't be written over the source.
    let clash = private.join("p.csv");
    std::fs::write(&clash, "a\n1\n").unwrap();
    let clash_dict = private.join("p.derived.dictionary.toml");
    std::fs::write(&clash_dict, "").unwrap();
    assert!(matches!(
        protect_file(&clash, &clash_dict, &private, None, "2026-12-01"),
        Err(ProtectError::Refused(_))
    ));
    assert_eq!(std::fs::read_to_string(&clash_dict).unwrap(), "");
}

#[test]
fn worked_example_by_cell() {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/synthetic");
    let spec = parse_dictionary(
        &std::fs::read_to_string(here.join("sites-by-cell.dictionary.toml")).unwrap(),
    )
    .unwrap();
    let data = std::fs::read_to_string(here.join("sites.csv")).unwrap();
    let d = protect(&parse(&data, ',').unwrap(), &spec, None).unwrap();
    assert_eq!(d.table.header, ["x", "y", "sherds", "count"]);
    assert_eq!(
        d.table.rows,
        [["15000", "5000", "31", "5"], ["25000", "35000", "30", "5"]]
    );
    assert_eq!((d.suppressed_cells, d.suppressed_rows), (1, 2));
    assert_eq!(d.class, Class::Public);
}

/// Every way `protect` and `protect_file` can fail, on data whose every cell is a distinct
/// sentinel: no error's Display or Debug form carries any cell value.
#[test]
fn no_value_appears_in_any_error() {
    let sentinels: Vec<String> = (0..40).map(|i| format!("SENTINEL{i:03}VALUE")).collect();
    let cell = |i: usize| sentinels[i].clone();
    let row = |a: usize| {
        format!(
            "{},{},{},{},{}",
            cell(a),
            cell(a + 1),
            cell(a + 2),
            cell(a + 3),
            cell(a + 4)
        )
    };
    let header = "site_id,x,y,finder,kind";
    let mut cases: Vec<(String, String)> = Vec::new();
    // Not a number in a coarsened column.
    cases.push((DICTIONARY.into(), format!("{header}\n{}\n", row(0))));
    // A ragged row, an unclosed quote, a stray quote.
    cases.push((
        DICTIONARY.into(),
        format!("{header}\n{},{}\n", row(5), cell(10)),
    ));
    cases.push((DICTIONARY.into(), format!("{header}\n\"{}\n", cell(11))));
    cases.push((
        DICTIONARY.into(),
        format!("{header}\n{}\"x,1,2,3,4\n", cell(12)),
    ));
    // Not a number in an aggregated column.
    cases.push((
        AGG_DICTIONARY.into(),
        format!(
            "household,x,people,village\n{},5.5,{},{}\n",
            cell(13),
            cell(14),
            cell(15)
        ),
    ));
    // A coarsened column the file lacks, two header columns of one name, a kept restricted
    // column, restricted and withdrawn files, a legacy yes answer.
    cases.push((
        DICTIONARY.replace("name = \"x\"", "name = \"X\""),
        format!("{header}\n{}\n", row(16)),
    ));
    cases.push((
        DICTIONARY.into(),
        format!("site_id,x,y,finder,x\n{}\n", row(21)),
    ));
    cases.push((
        DICTIONARY.replace("sensitivity = \"public\"", "sensitivity = \"restricted\""),
        format!("{header}\n{},1,2,{},{}\n", cell(26), cell(27), cell(28)),
    ));
    cases.push((
        DICTIONARY.replace("\"site-location\"", "\"restricted\""),
        format!("{header}\n{},1,2,{},{}\n", cell(29), cell(30), cell(31)),
    ));
    cases.push((
        DICTIONARY.replace("indigenous = true", "indigenous = true\nwithdrawn = true"),
        format!("{header}\n{},1,2,{},{}\n", cell(32), cell(33), cell(34)),
    ));
    cases.push((
        DICTIONARY.replace("class = \"site-location\"", "answer = \"yes\""),
        format!("{header}\n{},1,2,{},{}\n", cell(35), cell(36), cell(37)),
    ));
    let dir = tempfile::tempdir().unwrap();
    let mut errors = Vec::new();
    for (i, (dict, data)) in cases.iter().enumerate() {
        // The library, on the parsed table (where the table parses).
        if let Ok(table) = parse(data, ',') {
            let spec = parse_dictionary(dict).unwrap();
            errors.push(protect(&table, &spec, Some(&key(3))).unwrap_err());
        }
        // The file form, which also reads, parses and makes the key.
        let src = dir.path().join(format!("case{i}.csv"));
        let dic = dir.path().join(format!("case{i}.dictionary.toml"));
        std::fs::write(&src, data).unwrap();
        std::fs::write(&dic, dict).unwrap();
        let key_path = dir.path().join("pseudonym.key");
        errors.push(
            protect_file(
                &src,
                &dic,
                &dir.path().join("out"),
                Some(&key_path),
                "2026-12-01",
            )
            .unwrap_err(),
        );
    }
    // A damaged key file.
    let src = dir.path().join("keyed.csv");
    let dic = dir.path().join("keyed.dictionary.toml");
    std::fs::write(
        &src,
        format!("{header}\n{},1,2,{},{}\n", cell(38), cell(39), cell(0)),
    )
    .unwrap();
    std::fs::write(&dic, DICTIONARY).unwrap();
    let short = dir.path().join("short.key");
    std::fs::write(&short, &cell(1).as_bytes()[..10]).unwrap();
    errors.push(
        protect_file(
            &src,
            &dic,
            &dir.path().join("out"),
            Some(&short),
            "2026-12-01",
        )
        .unwrap_err(),
    );
    assert_eq!(
        errors.len(),
        2 * cases.len() - 3 + 1,
        "every case failed (3 tables do not parse)"
    );
    for e in &errors {
        let shown = format!("{e} {e:?}");
        for s in &sentinels {
            assert!(!shown.contains(s.as_str()), "{s} in {shown}");
            // Nor a recognisable piece of one.
            assert!(!shown.contains("SENTINEL"), "{shown}");
        }
    }
    assert!(
        !dir.path().join("out").exists(),
        "nothing written on failure"
    );
}

/// A dataset with ANY column of class `restricted` is refused, whatever that
/// column's transform (dropped too) and whatever the file's class (public too).
#[test]
fn any_restricted_column_refuses_the_dataset() {
    let table = parse(DATA, ',').unwrap();
    let restricted_finder =
        DICTIONARY.replace("sensitivity = \"personal\"", "sensitivity = \"restricted\"");
    let mut dicts = vec![
        // Dropped.
        restricted_finder.clone(),
        // Dropped, in a file whose own class is public.
        restricted_finder.replace("class = \"site-location\"", "class = \"public\""),
        // Pseudonymized, coarsened, aggregated, kept.
        restricted_finder.replace("transform = \"drop\"", "transform = \"pseudonymize\""),
        restricted_finder.replace("transform = \"drop\"", "transform = \"none\""),
        DICTIONARY.replace(
            "name = \"x\"\nunit = \"m\"",
            "name = \"x\"\nsensitivity = \"restricted\"\nunit = \"m\"",
        ),
        DICTIONARY.replace(
            "name = \"kind\"\nsensitivity = \"public\"",
            "name = \"kind\"\nsensitivity = \"restricted\"\ntransform = \"aggregate\"",
        ),
    ];
    // A restricted column the dictionary describes but the file doesn't have.
    dicts.push(format!(
        "{DICTIONARY}\n[[column]]\nname = \"absent\"\nsensitivity = \"restricted\"\n"
    ));
    for dict in &dicts {
        let spec = parse_dictionary(dict).unwrap();
        let e = protect(&table, &spec, Some(&key(1))).unwrap_err();
        assert!(matches!(e, ProtectError::Refused(_)), "{e} for\n{dict}");
        assert!(e.to_string().contains("restricted"), "{e}");
    }
    // Without the restricted column the same file goes through.
    assert!(
        protect(
            &table,
            &parse_dictionary(DICTIONARY).unwrap(),
            Some(&key(1))
        )
        .is_ok()
    );
}
