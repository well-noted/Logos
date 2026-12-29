use super::*;

// Invented values only: no real place, site or person.
const RAW: &str = "site,x,y,keeper,count\nAlpha Hollow,523417.82,3712345.1,Quill Marrowby,7\nBeta Rise,524980.33,3713877.65,Ottilie Fenwright,12\n";

fn folder(class: &str, extra: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("data/private")).unwrap();
    std::fs::write(d.path().join("data/private/sites.csv"), RAW).unwrap();
    std::fs::write(
        d.path().join("data/sites.csv.dictionary.toml"),
        format!(
            "description = \"Invented sites\"\n[sensitivity]\nclass = \"{class}\"\n{extra}\n\
             [[column]]\nname = \"count\"\nsensitivity = \"public\"\n"
        ),
    )
    .unwrap();
    d
}

#[test]
fn numbers_normalize_and_threshold() {
    assert_eq!(
        number_tokens("x=-0523417.8200, 12, 2026-12-01"),
        vec!["523417.82", "2026"]
    );
    assert_eq!(number_tokens("0.000012 and 34.5000"), vec!["0.000012"]);
    assert_eq!(number_tokens("1.2.3"), Vec::<String>::new());
    // Not inside a hash or base 64; next to a short unit, yes.
    assert_eq!(
        number_tokens("sha 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"),
        Vec::<String>::new()
    );
    assert_eq!(number_tokens("523417mE"), vec!["523417"]);
}

/// A tree check reads prose and code, where a short number or a common word is not a leak of the column it also appears in:
/// only a distinctive value counts there, and every value still counts in a data file; the egress scan counts every value.
#[test]
fn the_tree_check_counts_only_distinctive_values_outside_data_files() {
    let raw = "id,place,code,x\n4,Canalside,1100,523417.82\n7,Markerplace,9999,1\n5,Ridgeline Settlement,2,3712345.1\n6,Hollowfieldsouth,1234567,7.5\n";
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("data/private")).unwrap();
    std::fs::write(d.path().join("data/private/sites.csv"), raw).unwrap();
    std::fs::write(
        d.path().join("data/sites.csv.dictionary.toml"),
        "description = \"Invented\"\n[sensitivity]\nclass = \"site-location\"\n",
    )
    .unwrap();
    let p = ProtectedInputs::of_model_folder(d.path());
    assert!(p.has_fingerprints());
    // Short and common values: a one-word text of six letters, a four-digit number.
    assert!(
        p.hits_in_tree("docs/a.md", "the canalside of 1100 and 2")
            .is_empty()
    );
    assert!(!p.hits("docs/a.md", "the canalside of 1100").is_empty());
    // The same words in a data file count.
    assert!(!p.hits_in_tree("data/out.csv", "canalside,1100").is_empty());
    assert!(
        !p.hits_in_tree("examples/m/dustbowl-data/out.txt", "1100")
            .is_empty()
    );
    // ... but not a no-data marker, even where the set holds one.
    assert!(p.hits_in_tree("data/out.csv", "-9999,-9999").is_empty());
    // Distinctive values count anywhere: a long number that is not round, two words.
    // A single word of letters does not, however long.
    assert!(
        p.hits_in_tree("docs/a.md", "the hollowfieldsouth")
            .is_empty()
    );
    for text in [
        "at 523417.82 east",
        "code 1234567",
        "the Ridgeline Settlement",
    ] {
        assert!(!p.hits_in_tree("docs/a.md", text).is_empty(), "{text}");
        assert!(!p.hits_in_tree("src/a.rs", text).is_empty(), "{text}");
    }
    // The helpers' limits.
    assert!(
        !distinctive_number("1100")
            && !distinctive_number("12345")
            && !distinctive_number("390.05")
    );
    assert!(!distinctive_number("5000000") && !distinctive_number("500000"));
    assert!(distinctive_number("123456") && distinctive_number("3712345.1"));
    assert!(is_no_data_marker("9999") && !is_no_data_marker("9998") && !is_no_data_marker("99"));
    assert!(!distinctive_text("canalside") && !distinctive_text("featurecollection"));
    assert!(distinctive_text("ridgeline settlement") && distinctive_text("site 12"));
    assert!(is_data_file("a/b/out.CSV") && is_data_file("x/dustbowl-data/f.txt"));
    assert!(
        !is_data_file("docs/a.md") && !is_data_file("src/data.rs") && !is_data_file("docs/f.txt")
    );
}

#[test]
fn a_site_location_dataset_is_fingerprinted_and_found() {
    let d = folder("site-location", "");
    let p = ProtectedInputs::of_model_folder(d.path());
    assert!(p.refusals().is_empty(), "{:?}", p.refusals());
    assert!(p.contains_protected_inputs());
    let hits = p.hits(
        "info.md",
        "The camp at 523417.82 / 3712345.10 near alpha  HOLLOW.",
    );
    let names: Vec<_> = hits.iter().map(|h| (h.name, h.column.as_str())).collect();
    assert!(names.contains(&(rules::PROTECTED_NUMBER, "x")));
    assert!(names.contains(&(rules::PROTECTED_NUMBER, "y")));
    assert!(names.contains(&(rules::PROTECTED_TEXT, "site")));
    // A public column's values are not fingerprinted; short numbers never are.
    assert!(p.hits("a.txt", "count 7 and 12").is_empty());
    // Never the value in what a finding says.
    for h in &hits {
        let s = h.to_string();
        assert!(
            !s.contains("5234") && !s.to_lowercase().contains("hollow"),
            "{s}"
        );
    }
    assert!(!format!("{p:?}").contains("5234"));
}

#[test]
fn public_and_unreviewed_datasets_have_no_fingerprints() {
    for class in ["public", "unreviewed"] {
        let d = folder(class, "");
        let p = ProtectedInputs::of_model_folder(d.path());
        assert!(!p.has_fingerprints() && !p.contains_protected_inputs());
        assert!(p.recording_refusals().is_empty());
    }
    // Unreviewed is refused for anything that goes out, not for a recording.
    let d = folder("unreviewed", "");
    let names: Vec<_> = ProtectedInputs::of_model_folder(d.path())
        .refusals()
        .iter()
        .map(|r| r.name)
        .collect();
    assert_eq!(names, vec![rules::UNREVIEWED]);
    assert!(
        ProtectedInputs::of_model_folder(folder("public", "").path())
            .refusals()
            .is_empty()
    );
}

#[test]
fn refusals_withdrawn_restricted_and_community() {
    let rule = |class: &str, extra: &str| -> Vec<&'static str> {
        let d = folder(class, extra);
        ProtectedInputs::of_model_folder(d.path())
            .refusals()
            .iter()
            .map(|r| r.name)
            .collect()
    };
    assert_eq!(rule("public", "withdrawn = true"), vec![rules::WITHDRAWN]);
    assert_eq!(rule("restricted", ""), vec![rules::RESTRICTED]);
    assert_eq!(
        rule("community-controlled", ""),
        vec![rules::COMMUNITY_WITHOUT_PERMISSION]
    );
    assert_eq!(
        rule(
            "community-controlled",
            "permission = \"recorded\"\nauthority = \"An invented council\"\ncare_statement = \"Invented.\""
        ),
        Vec::<&str>::new()
    );
    assert_eq!(rule("secret-ish", ""), vec![rules::UNKNOWN_CLASS]);
}

#[test]
fn a_protected_dataset_without_a_raw_file_is_refused() {
    let d = folder("personal", "");
    std::fs::remove_file(d.path().join("data/private/sites.csv")).unwrap();
    let p = ProtectedInputs::of_model_folder(d.path());
    assert_eq!(p.refusals()[0].name, rules::SOURCE_MISSING);
    // A recording's outputs are scanned, so it cannot go on without the fingerprints either.
    assert_eq!(p.recording_refusals()[0].name, rules::SOURCE_MISSING);
}

#[test]
fn planted_leaks_fail_and_the_coarsened_derivative_passes() {
    let d = folder("site-location", "");
    let p = ProtectedInputs::of_model_folder(d.path());
    let info = "## WHAT IS IT?\n\nThe camp is at 523417.82, 3712345.1.\n";
    let nlogox = "<model><code><![CDATA[to setup\n  set home-x 523417.82\nend\n]]></code><info><![CDATA[## WHAT IS IT?\n]]></info></model>";
    let csv = "id,x,y\n1,523417.82,3712345.1\n";
    let notebook =
        r#"{"cells":[{"cell_type":"code","source":["sites = [(523417.82, 3712345.1)]\n"]}]}"#;
    for (file, text) in [
        ("info.md", info),
        ("Sites.nlogox", nlogox),
        ("data/leak.csv", csv),
        ("look.ipynb", notebook),
    ] {
        let hits = p.scan(file, text.as_bytes());
        assert!(
            hits.iter()
                .any(|h| h.name == rules::PROTECTED_NUMBER && h.file == file),
            "{file}: {hits:?}"
        );
    }
    // Coarsened to the 10 km grid (the cell's centre, (floor(v / 10000) + 0.5) * 10000) and pseudonymized: it passes.
    let derived =
        "site,x,y,count\np-1a2b3c4d5e6f,525000,3715000,7\np-9f8e7d6c5b4a,525000,3715000,12\n";
    assert!(
        p.scan("data/sites.derived.csv", derived.as_bytes())
            .is_empty()
    );
    // A picture is not text: it cannot be scanned (the provenance flag and the acknowledgement text are what travel with it).
    assert!(
        p.scan("info/map.png", b"\x89PNG\r\n\x1a\n\xff\xfe")
            .is_empty()
    );
}

#[test]
fn a_stem_dictionary_names_its_data_file_and_not_the_derived_one() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("data")).unwrap();
    std::fs::write(d.path().join("data/sites.csv"), RAW).unwrap();
    std::fs::write(d.path().join("data/sites.derived.csv"), "x\n525000\n").unwrap();
    std::fs::write(
        d.path().join("data/sites.dictionary.toml"),
        "[sensitivity]\nclass = \"site-location\"\n",
    )
    .unwrap();
    std::fs::write(
        d.path().join("data/sites.derived.dictionary.toml"),
        "[sensitivity]\nclass = \"public\"\ntransforms = [{ column = \"x\", transform = \"coarsen\" }]\n",
    )
    .unwrap();
    let p = ProtectedInputs::of_model_folder(d.path());
    let files: Vec<_> = p
        .datasets()
        .iter()
        .map(|e| (e.file.as_str(), e.class.as_str()))
        .collect();
    assert_eq!(
        files,
        // In the dictionaries' name order: `sites.derived.dictionary.toml` before `sites.dictionary.toml`.
        vec![
            ("data/sites.derived.csv", "public"),
            ("data/sites.csv", "site-location")
        ]
    );
    assert_eq!(p.datasets()[0].transforms, vec!["x:coarsen"]);
    assert!(!p.hits("a", "Beta Rise").is_empty());
}

fn refusal_names(d: &Path) -> Vec<&'static str> {
    ProtectedInputs::of_model_folder(d)
        .refusals()
        .iter()
        .map(|r| r.name)
        .collect()
}

/// The one strictness table, in this order (a copy of `logos-project`'s `sensitivity.rs`; change both or neither).
#[test]
fn the_strictness_order_is_pinned() {
    assert_eq!(
        vocabulary::BY_STRICTNESS,
        [
            "public",
            "unreviewed",
            "personal",
            "site-location",
            "community-controlled",
            "restricted"
        ]
    );
    assert!(strictness("no-such-class") > strictness("restricted"));
}

/// A key of the wrong type is an unreadable dictionary, never a safe default.
#[test]
fn mistyped_keys_refuse_the_dataset() {
    for extra in [
        "withdrawn = \"true\"",
        "indigenous = \"yes\"",
        "permission = 1",
        "authority = true",
        "answer = true",
    ] {
        let d = folder("public", extra);
        assert_eq!(
            refusal_names(d.path()),
            vec![rules::DICTIONARY_UNREADABLE],
            "{extra}"
        );
    }
    for text in [
        "[sensitivity]\nclass = 1\n",
        "sensitivity = \"site-location\"\n",
        "column = \"x\"\n[sensitivity]\nclass = \"public\"\n",
        "[sensitivity]\nclass = \"public\"\n[[column]]\nname = \"x\"\nsensitivity = 3\n",
        "[sensitivity]\nclass = \"public\"\n[[column]]\nsensitivity = \"public\"\n",
        "[sensitivity]\nclass = \"public\"\n[columns.x]\nsensitivity = \"site-location\"\n",
        "[sensitivity\nclass = \"public\"\n",
    ] {
        assert!(parse_dictionary(text).is_err(), "{text}");
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("x.csv"), "x\n1\n").unwrap();
        std::fs::write(d.path().join("x.csv.dictionary.toml"), text).unwrap();
        assert_eq!(refusal_names(d.path()), vec![rules::DICTIONARY_UNREADABLE]);
    }
    let e = parse_dictionary("[sensitivity]\nwithdrawn = \"523417.82\"\n").unwrap_err();
    assert!(!e.contains("523417"), "{e}");
}

/// The older answer with no class is gated as restricted, and says what to set.
#[test]
fn a_legacy_answer_without_a_class_is_restricted() {
    for answer in ["yes", "Unsure"] {
        let s = parse_dictionary(&format!("[sensitivity]\nanswer = \"{answer}\"\n")).unwrap();
        assert_eq!((s.class.as_str(), s.class_not_set), ("restricted", true));
    }
    let s = parse_dictionary("[sensitivity]\nanswer = \"no\"\n").unwrap();
    assert_eq!(s.class, "unreviewed");
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("sites.csv"), RAW).unwrap();
    std::fs::write(
        d.path().join("sites.dictionary.toml"),
        "[sensitivity]\nanswer = \"yes\"\n",
    )
    .unwrap();
    let p = ProtectedInputs::of_model_folder(d.path());
    let names: Vec<_> = p.refusals().iter().map(|r| r.name).collect();
    assert_eq!(names, vec![rules::CLASS_NOT_SET, rules::RESTRICTED]);
    assert!(p.contains_protected_inputs() && p.has_fingerprints());
}

/// A site-location file with one community-controlled column keeps the site-location fingerprints and needs the
/// community-controlled conditions.
#[test]
fn every_class_present_is_gated() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("sites.csv"), RAW).unwrap();
    let dict = |extra: &str| {
        format!(
            "[sensitivity]\nclass = \"site-location\"\n{extra}\n[[column]]\nname = \"count\"\nsensitivity = \"community-controlled\"\n"
        )
    };
    std::fs::write(d.path().join("sites.dictionary.toml"), dict("")).unwrap();
    assert_eq!(
        refusal_names(d.path()),
        vec![rules::COMMUNITY_WITHOUT_PERMISSION]
    );
    std::fs::write(
        d.path().join("sites.dictionary.toml"),
        dict("permission = \"recorded\"\nauthority = \"An invented council\"\ncare_statement = \"Invented.\""),
    )
    .unwrap();
    let p = ProtectedInputs::of_model_folder(d.path());
    assert!(p.refusals().is_empty(), "{:?}", p.refusals());
    assert_eq!(p.datasets()[0].class, "community-controlled");
    assert!(!p.hits("x", "at 523417.82").is_empty());
    assert!(!p.hits("x", "Alpha Hollow").is_empty());
}

/// Grouping separators, scientific notation, UTF-16, NULs, base 64, Latin-1.
#[test]
fn other_forms_of_a_value_are_found() {
    let d = folder("site-location", "");
    let p = ProtectedInputs::of_model_folder(d.path());
    let found = |file: &str, bytes: &[u8]| -> bool {
        p.scan(file, bytes)
            .iter()
            .any(|h| h.name == rules::PROTECTED_NUMBER && h.column == "x")
    };
    for text in [
        "523,417.82",
        "523_417.82",
        "523 417.82",
        "12 523 417.82 9",
        "5.2341782e5",
        "5.23417820E+05",
        "52341782e-2",
        "0.52341782e6",
        "5\u{0}2\u{0}3\u{0}4\u{0}1\u{0}7.82",
    ] {
        assert!(found("a.md", text.as_bytes()), "{text}");
    }
    let utf16 = |little: bool, mark: bool| -> Vec<u8> {
        let mut b: Vec<u8> = if mark {
            if little {
                vec![0xff, 0xfe]
            } else {
                vec![0xfe, 0xff]
            }
        } else {
            Vec::new()
        };
        for u in "x,y\n523417.82,1\n".encode_utf16() {
            b.extend(if little {
                u.to_le_bytes()
            } else {
                u.to_be_bytes()
            });
        }
        b
    };
    for (little, mark) in [(true, true), (false, true), (true, false), (false, false)] {
        assert!(found("data/u.csv", &utf16(little, mark)), "{little} {mark}");
    }
    // Base 64 of a text that holds the value, inside a text.
    let b64 = |s: &str| -> String {
        const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for c in s.as_bytes().chunks(3) {
            let n = (u32::from(c[0]) << 16)
                | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
                | u32::from(*c.get(2).unwrap_or(&0));
            for k in 0..=c.len() {
                out.push(A[((n >> (18 - 6 * k)) & 63) as usize] as char);
            }
        }
        out
    };
    let embedded = format!(
        "<img src=\"data:text/csv;base64,{}\">",
        b64("camp,x\nsomewhere quite ordinary,523417.82\n")
    );
    assert!(found("page.html", embedded.as_bytes()));
    // Latin-1 with an accent.
    let mut latin1 = b"Caf\xe9 at ".to_vec();
    latin1.extend(b"523417.82\n");
    assert!(found("notes.txt", &latin1));
    // Normal numbers next to the value do not hide it, and grouped digits that are not the value find nothing.
    assert!(!found("a.md", b"100,200,300 and 1_234"));
}

/// Beside protected inputs, a file that cannot be scanned is a finding; pictures need the acknowledgement text instead.
#[test]
fn unscannable_files_are_refused_beside_protected_inputs() {
    let d = folder("site-location", "");
    let p = ProtectedInputs::of_model_folder(d.path());
    for (file, bytes) in [
        ("data/sites.zip", b"PK\x03\x04\x14\x00rest".as_slice()),
        ("data/sites.csv.gz", b"\x1f\x8b\x08\x00rest".as_slice()),
        ("data/sites.xlsx", b"PK\x03\x04\x14\x00rest".as_slice()),
        ("data/sites.parquet", b"PAR1\x15\x04rest".as_slice()),
        ("data/sites.bin", b"\x00\x01\x02\xff\xfe\x80\x81".as_slice()),
        (
            "info/map.png",
            b"PK\x03\x04 a zip called a picture".as_slice(),
        ),
        (
            "data/sites.csv",
            b"\x1f\x8b\x08\x00 a gzip called a CSV".as_slice(),
        ),
    ] {
        let hits = p.scan(file, bytes);
        assert_eq!(hits.len(), 1, "{file}");
        assert_eq!(
            (hits[0].name, hits[0].file.as_str()),
            (rules::FILE_UNSCANNABLE, file)
        );
    }
    assert!(
        p.scan("info/map.png", b"\x89PNG\r\n\x1a\n\x00\xff")
            .is_empty()
    );
    assert!(is_media("info/map.png") && !is_media("data/a.csv"));
    // With public inputs only, nothing is refused: the output is what it always was.
    let public = ProtectedInputs::of_model_folder(folder("public", "").path());
    assert!(public.scan("data/sites.zip", b"PK\x03\x04").is_empty());
}
/// Hidden folders and folders that only hold a manifest are searched; build outputs, installed packages and
/// git's store are not, nor the folders `excluded`.
#[test]
fn which_folders_are_searched() {
    for (sub, marker, searched) in [
        (".hidden", None, true),
        ("old-package", Some("manifest-sha256.txt"), true),
        ("old-crate", Some("ro-crate-metadata.json"), true),
        ("target", None, false),
        ("node_modules", None, false),
        (".git", None, false),
    ] {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join(sub);
        std::fs::create_dir_all(&f).unwrap();
        if let Some(m) = marker {
            std::fs::write(f.join(m), "x").unwrap();
        }
        std::fs::write(f.join("sites.csv"), RAW).unwrap();
        std::fs::write(
            f.join("sites.dictionary.toml"),
            "[sensitivity]\nclass = \"site-location\"\n",
        )
        .unwrap();
        let p = ProtectedInputs::of_model_folder(d.path());
        assert_eq!(p.datasets().len(), usize::from(searched), "{sub}");
        assert!(p.refusals().is_empty(), "{sub}: {:?}", p.refusals());
        let without =
            ProtectedInputs::of_model_folder_excluding(d.path(), std::slice::from_ref(&f));
        assert!(without.datasets().is_empty(), "{sub}");
    }
}

/// A folder deeper than the search goes is a finding, not a silent skip.
#[test]
fn a_folder_too_deep_is_a_finding() {
    let d = tempfile::tempdir().unwrap();
    let mut deep = d.path().to_path_buf();
    for _ in 0..MAX_TREE_DEPTH + 1 {
        deep.push("a");
    }
    std::fs::create_dir_all(&deep).unwrap();
    let p = ProtectedInputs::of_model_folder(d.path());
    assert_eq!(refusal_names(d.path()), vec![rules::FOLDER_TOO_DEEP]);
    assert_eq!(p.incomplete()[0].name, rules::FOLDER_TOO_DEEP);
    assert!(fingerprints_for_tree(d.path()).is_err());
}

/// A folder that cannot be read is a finding, not a silent skip.
#[cfg(unix)]
#[test]
fn an_unreadable_folder_is_a_finding() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let locked = d.path().join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads anything; the check means nothing then.
    if std::fs::read_dir(&locked).is_ok() {
        return;
    }
    let names = refusal_names(d.path());
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(names, vec![rules::FOLDER_UNREADABLE]);
}

/// The one resolver: file form, stem form and folder form.
#[test]
fn the_resolver_covers_files_stems_and_folders() {
    let d = tempfile::tempdir().unwrap();
    let runs = d.path().join("data/fitness-runs/2026");
    std::fs::create_dir_all(&runs).unwrap();
    std::fs::write(runs.join("a.csv"), RAW).unwrap();
    std::fs::write(
        d.path().join("data/fitness-runs/b.txt"),
        "camp at 524980.33\n",
    )
    .unwrap();
    std::fs::write(
        d.path().join("data/fitness-runs.dictionary.toml"),
        "[sensitivity]\nclass = \"site-location\"\n",
    )
    .unwrap();
    let p = ProtectedInputs::of_model_folder(d.path());
    assert!(p.refusals().is_empty(), "{:?}", p.refusals());
    assert_eq!(p.datasets()[0].file, "data/fitness-runs/");
    let hits = p.hits("x", "at 523417.82 and 524980.33");
    let files: BTreeSet<_> = hits.iter().map(|h| h.dataset.as_str()).collect();
    assert_eq!(
        files,
        BTreeSet::from(["data/fitness-runs/2026/a.csv", "data/fitness-runs/b.txt"])
    );
    let mut found = Vec::new();
    let rel = |v: Vec<PathBuf>| -> Vec<String> {
        v.iter()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .collect()
    };
    std::fs::write(d.path().join("data/sites.csv"), "x\n").unwrap();
    std::fs::write(d.path().join("data/sites.geojson"), "{}").unwrap();
    std::fs::write(d.path().join("data/sites.derived.csv"), "x\n").unwrap();
    assert_eq!(
        rel(covered_by(d.path(), Path::new("data"), "sites", &mut found)),
        vec!["data/sites.csv", "data/sites.geojson"]
    );
    assert_eq!(
        rel(covered_by(
            d.path(),
            Path::new("data"),
            "sites.csv",
            &mut found
        )),
        vec!["data/sites.csv"]
    );
    assert!(found.is_empty());
}

/// Media is decided by magic bytes, never by name, and text hidden in a picture is still found.
#[test]
fn media_is_decided_by_magic_bytes() {
    for magic in [
        b"\x89PNG\r\n\x1a\n\x00\xff".as_slice(),
        b"\xff\xd8\xff\xe0\x00\x10",
        b"GIF89a\x01\x00\xff",
        b"RIFF\x10\x00\x00\x00WEBPVP8 \xff",
        b"\x00\x00\x00\x18ftypmp42\xff",
        b"OggS\x00\x02\xff",
        b"wOF2\x00\x01\xff",
        b"\x00\x01\x00\x00\x00\x0e\xff\x80",
    ] {
        assert_eq!(
            content_of("anything.bin", magic),
            Content::Media,
            "{magic:?}"
        );
    }
    // A Latin-1 CSV called a picture is not a picture.
    let mut fake = b"x,y\n523417.82,1\nCaf\xe9\n".to_vec();
    assert_eq!(content_of("map.png", &fake), Content::Unscannable);
    fake.insert(0, 0xff);
    assert_eq!(content_of("photo.jpg", &fake), Content::Unscannable);
    assert_eq!(
        content_of("doc.pdf", b"%PDF-1.7 rest"),
        Content::Unscannable
    );
    // A UTF-8 text called a picture is read as text.
    assert!(matches!(
        content_of("map.png", b"x,y\n1,2\n"),
        Content::Text(_)
    ));
    // Text hidden after a real magic is found.
    let d = folder("site-location", "");
    let p = ProtectedInputs::of_model_folder(d.path());
    let mut gif = b"GIF89a\x01\x00\xff\xfe".to_vec();
    gif.extend(b"camp list follows: 523417.82, 3712345.1\x00\xff");
    let hits = p.scan("info/map.gif", &gif);
    assert!(
        hits.iter().any(|h| h.name == rules::PROTECTED_NUMBER),
        "{hits:?}"
    );
}

/// An empty class is refused as an unknown one is (the shared gate case `class-empty`).
#[test]
fn an_empty_class_is_an_error() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("x.csv"), "x\n1\n").unwrap();
    std::fs::write(
        d.path().join("x.csv.dictionary.toml"),
        "[sensitivity]\nclass = \"\"\n",
    )
    .unwrap();
    assert_eq!(refusal_names(d.path()), vec![rules::UNKNOWN_CLASS]);
    assert!(
        parse_dictionary(
            "[sensitivity]\nclass = \"public\"\n[[column]]\nname = \"x\"\nsensitivity = \"\"\n"
        )
        .is_err()
    );
}

/// NFKC on both sides, so a decomposed diacritic or a full-width digit is the same value.
#[test]
fn unicode_forms_are_the_same_value() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("people.csv"),
        "name,x\n\u{c9}lodie Marrowby,1\n",
    )
    .unwrap();
    std::fs::write(
        d.path().join("people.dictionary.toml"),
        "[sensitivity]\nclass = \"personal\"\n",
    )
    .unwrap();
    let p = ProtectedInputs::of_model_folder(d.path());
    assert!(!p.hits("a", "E\u{301}lodie MARROWBY").is_empty());
    assert!(!p.hits("a", "\u{c9}lodie marrowby").is_empty());
    let q = folder("site-location", "");
    let q = ProtectedInputs::of_model_folder(q.path());
    assert!(!q.hits("a", "\u{ff15}23417.82").is_empty());
}

/// The stable API the tree check calls: a tree's set, the scan of a text, and the error when the set cannot be complete.
#[test]
fn the_tree_api_builds_and_scans() {
    let d = tempfile::tempdir().unwrap();
    let m = d.path().join("examples/camps");
    std::fs::create_dir_all(m.join("data/private")).unwrap();
    std::fs::write(m.join("data/private/sites.csv"), RAW).unwrap();
    std::fs::write(
        m.join("data/sites.dictionary.toml"),
        "[sensitivity]\nclass = \"site-location\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(d.path().join("target/debug")).unwrap();
    std::fs::write(
        d.path().join("target/debug/x.dictionary.toml"),
        "[sensitivity]\nclass = \"personal\"\n",
    )
    .unwrap();
    let set = fingerprints_for_tree(d.path()).unwrap();
    assert_eq!(set.datasets().len(), 1);
    assert_eq!(
        set.datasets()[0].file,
        "examples/camps/data/private/sites.csv"
    );
    let hits = scan_text(&set, "# Notes\n\nThe camp is at 524980.33.\n");
    assert_eq!(
        (hits[0].name, hits[0].line, hits[0].column.as_str()),
        (rules::PROTECTED_NUMBER, 3, "x")
    );
    assert!(scan_text(&set, "nothing here 12").is_empty());
    std::fs::remove_file(m.join("data/private/sites.csv")).unwrap();
    let e = fingerprints_for_tree(d.path()).unwrap_err();
    assert_eq!(e.findings[0].name, rules::SOURCE_MISSING);
    assert!(e.to_string().contains("protected-source-missing"));
}

/// The Info rule for an exported page: the acknowledgement, its place, and the CARE citation.
#[test]
fn g4_needs_the_acknowledgement_and_care() {
    let d = tempfile::tempdir().unwrap();
    let names = |info: &str| -> Vec<&'static str> {
        g4_findings(d.path(), info).iter().map(|r| r.name).collect()
    };
    assert_eq!(
        names("## WHAT IS IT?"),
        vec![rules::G4_NO_ACKNOWLEDGEMENT, rules::G4_NO_CARE]
    );
    std::fs::create_dir_all(d.path().join("src")).unwrap();
    std::fs::write(
        d.path().join(vocabulary::LAND_ACK_FILE),
        "An invented acknowledgement.\n",
    )
    .unwrap();
    let care = format!("{} ({})", vocabulary::CARE_WORDS, vocabulary::CARE_CITATION);
    assert_eq!(
        names(&format!(
            "## WHAT IS IT?\n\nAn invented acknowledgement.\n{care}"
        )),
        vec![rules::G4_ACKNOWLEDGEMENT_LATE]
    );
    assert_eq!(
        names("An invented acknowledgement.\n## WHAT IS IT?"),
        vec![rules::G4_NO_CARE]
    );
    assert!(
        names(&format!(
            "An invented acknowledgement.\n\n## WHAT IS IT?\n\n{care}"
        ))
        .is_empty()
    );
}

#[test]
fn fingerprint_hits_reports_rules_only() {
    let d = folder("site-location", "");
    let hits = fingerprint_hits(d.path(), "ok\nQuill Marrowby lives here\n");
    assert_eq!(hits.len(), 1);
    assert_eq!(
        (hits[0].name, hits[0].line, hits[0].column.as_str()),
        (rules::PROTECTED_TEXT, 2, "keeper")
    );
}

/// The upload writes `class = "unreviewed"` with `answer = "yes"`; it is gated as restricted too.
#[test]
fn r3_an_unreviewed_class_with_a_yes_answer_is_restricted() {
    for answer in ["yes", "unsure"] {
        let s = parse_dictionary(&format!(
            "[sensitivity]\nclass = \"unreviewed\"\nanswer = \"{answer}\"\n"
        ))
        .unwrap();
        assert_eq!(s.class, "restricted", "{answer}");
        assert!(s.class_not_set);
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("sites.csv"), RAW).unwrap();
    std::fs::write(
        d.path().join("sites.dictionary.toml"),
        "[sensitivity]\nclass = \"unreviewed\"\nanswer = \"yes\"\n",
    )
    .unwrap();
    let p = ProtectedInputs::of_model_folder(d.path());
    let names: Vec<_> = p.recording_refusals().iter().map(|r| r.name).collect();
    assert!(names.contains(&"dataset-restricted"), "{names:?}");
    assert!(p.needs_g4());
}

/// A dataset delivered as an RO-Crate under `data/` is searched; only a package Logos wrote is skipped.
#[test]
fn r3_an_ro_crate_dataset_is_searched_and_a_written_package_is_not() {
    let d = tempfile::tempdir().unwrap();
    let crate_dir = d.path().join("data/survey");
    std::fs::create_dir_all(&crate_dir).unwrap();
    std::fs::write(crate_dir.join("ro-crate-metadata.json"), "{}").unwrap();
    std::fs::write(crate_dir.join("manifest-sha256.txt"), "x").unwrap();
    std::fs::write(crate_dir.join("sites.csv"), RAW).unwrap();
    std::fs::write(
        crate_dir.join("sites.dictionary.toml"),
        "[sensitivity]\nclass = \"site-location\"\nwithdrawn = true\n",
    )
    .unwrap();
    let p = ProtectedInputs::of_model_folder(d.path());
    let names: Vec<_> = p.refusals().iter().map(|r| r.name).collect();
    assert!(names.contains(&"dataset-withdrawn"), "{names:?}");
    // A package this tool wrote (its README's own sentence, its manifest and its project file) is not searched.
    let pkg = d.path().join("packages/m-1.0.0-ro-crate");
    std::fs::create_dir_all(pkg.join("model")).unwrap();
    std::fs::create_dir_all(pkg.join("docs")).unwrap();
    std::fs::write(pkg.join("manifest-sha256.txt"), "x").unwrap();
    std::fs::write(pkg.join("ro-crate-metadata.json"), "{}").unwrap();
    std::fs::write(pkg.join("model/logos.toml"), "[project]\n").unwrap();
    std::fs::write(
        pkg.join("docs/README.md"),
        "# M 1.0.0\n\nA NetLogo 7.0.4 model, packaged with its results and their evidence on 2026-12-02.\n",
    )
    .unwrap();
    std::fs::write(
        pkg.join("model/x.dictionary.toml"),
        "[sensitivity]\nclass = \"personal\"\n",
    )
    .unwrap();
    // Recorded by the packager (the marks alone do not make it the model's own).
    seal(&pkg, "manifest-sha256.txt");
    record_own_package(d.path(), &pkg).unwrap();
    let q = ProtectedInputs::of_model_folder(d.path());
    assert_eq!(q.datasets().len(), 1, "{:?}", q.datasets());
}

/// A symlink in the folder searched is a finding naming it, never a silent skip.
#[cfg(unix)]
#[test]
fn r3_a_symlink_is_a_finding() {
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("sites.csv"), RAW).unwrap();
    std::fs::write(
        outside.path().join("sites.dictionary.toml"),
        "[sensitivity]\nclass = \"site-location\"\n",
    )
    .unwrap();
    for (link, target) in [
        (
            "sites.dictionary.toml",
            outside.path().join("sites.dictionary.toml"),
        ),
        ("linked-folder", outside.path().to_path_buf()),
    ] {
        let d = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(&target, d.path().join(link)).unwrap();
        let p = ProtectedInputs::of_model_folder(d.path());
        assert!(
            p.refusals()
                .iter()
                .any(|r| r.name == "symlink" && r.file == link),
            "{link}: {:?}",
            p.refusals()
        );
    }
    // A symlinked raw file beside a dictionary.
    let d = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path().join("sites.csv"), d.path().join("sites.csv"))
        .unwrap();
    std::fs::write(
        d.path().join("sites.dictionary.toml"),
        "[sensitivity]\nclass = \"site-location\"\n",
    )
    .unwrap();
    let p = ProtectedInputs::of_model_folder(d.path());
    assert!(
        p.refusals().iter().any(|r| r.name == "symlink"),
        "{:?}",
        p.refusals()
    );
}

/// A note beside the dictionary does not hide the raw file under `data/private/`.
#[test]
fn r3_every_covered_file_is_fingerprinted() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("data/private")).unwrap();
    std::fs::write(d.path().join("data/private/sites.csv"), RAW).unwrap();
    std::fs::write(
        d.path().join("data/sites.md"),
        "Notes on the invented sites.\n",
    )
    .unwrap();
    std::fs::write(
        d.path().join("data/sites.dictionary.toml"),
        "[sensitivity]\nclass = \"site-location\"\n",
    )
    .unwrap();
    let p = ProtectedInputs::of_model_folder(d.path());
    assert!(
        !p.hits("x", "camp at 523417.82").is_empty(),
        "{:?}",
        p.refusals()
    );
}

/// A Latin-1 text file whose first bytes look like a media magic is text; a value on a short line hidden
/// in a real picture is found.
#[test]
fn r3_text_before_magic_and_short_lines_in_media() {
    for start in [b"true".as_slice(), b"RIFF", b"OTTO"] {
        let mut csv = start.to_vec();
        csv.extend(b",x\n523417.82,1\nCaf\xe9\n");
        assert!(
            matches!(content_of("data/x.csv", &csv), Content::Text(_)),
            "{start:?}"
        );
    }
    let d = folder("site-location", "");
    let p = ProtectedInputs::of_model_folder(d.path());
    let mut gif = b"GIF89a\x01\x00\xff\xfe".to_vec();
    gif.extend(b"\n523417.82,1\n\xff\x00");
    assert!(
        p.scan("info/map.gif", &gif)
            .iter()
            .any(|h| h.name == rules::PROTECTED_NUMBER),
        "a value on a short line inside a picture"
    );
}

/// A package of another study, as `package.rs` writes one, with dictionaries inside it (withdrawn, personal).
fn foreign_package(at: &Path) {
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
        let f = at.join(name);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }
}

/// Another study's package placed under `data/` is data, whatever its manifest, project file and README
/// say: its dictionaries are read. Only a package this tool wrote inside the model's own output folder, or a folder
/// `excluded`, is left out.
#[test]
fn r4_a_foreign_package_under_data_is_read_as_data() {
    let d = tempfile::tempdir().unwrap();
    let other = d.path().join("data/other-study");
    foreign_package(&other);
    assert!(written_package(&other), "it looks like one of ours");
    let p = ProtectedInputs::of_model_folder(d.path());
    let names: Vec<_> = p.refusals().iter().map(|r| r.name).collect();
    assert!(names.contains(&rules::WITHDRAWN), "{names:?}");
    assert_eq!(p.datasets().len(), 2, "{:?}", p.datasets());
    assert!(p.contains_protected_inputs());
    assert!(
        p.datasets()
            .iter()
            .all(|e| e.file.starts_with("data/other-study/")),
        "{:?}",
        p.datasets()
    );
    // The same package in the model's own output folder, made from this model, is not read, and neither is one in a folder
    // `excluded`.
    let own = tempfile::tempdir().unwrap();
    foreign_package(&own.path().join("packages/m-1.0.0"));
    let mine = own.path().join("packages/m-1.0.0");
    seal(&mine, "manifest-sha256.txt");
    assert!(!own_package(own.path(), &mine), "no ledger line yet");
    record_own_package(own.path(), &mine).unwrap();
    assert!(own_package(own.path(), &mine));
    let q = ProtectedInputs::of_model_folder(own.path());
    assert!(q.refusals().is_empty() && q.datasets().is_empty());
    let q = ProtectedInputs::of_model_folder_excluding(d.path(), std::slice::from_ref(&other));
    assert!(q.datasets().is_empty() && q.refusals().is_empty());
    // A folder of the output folder that is not a package of ours is searched like any.
    let plain = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(plain.path().join("packages/notes")).unwrap();
    std::fs::write(
        plain.path().join("packages/notes/x.dictionary.toml"),
        "[sensitivity]\nclass = \"restricted\"\n",
    )
    .unwrap();
    assert!(
        !ProtectedInputs::of_model_folder(plain.path())
            .refusals()
            .is_empty()
    );
}

/// A link that hides nothing changes nothing for a model of public data; a link that is a dictionary, or that
/// leads out of the tree (or into a folder the search leaves out) to dictionaries, is a finding.
#[cfg(unix)]
#[test]
fn r4_links_matter_only_when_they_hide_dictionaries() {
    use std::os::unix::fs::symlink;
    let public = "[sensitivity]\nclass = \"public\"\n";
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("data/v1")).unwrap();
    std::fs::write(d.path().join("data/v1/a.csv"), "a,b\n1,2\n").unwrap();
    std::fs::write(d.path().join("data/v1/a.csv.dictionary.toml"), public).unwrap();
    let before = ProtectedInputs::of_model_folder(d.path());
    symlink("v1", d.path().join("data/latest")).unwrap();
    let empty = tempfile::tempdir().unwrap();
    std::fs::write(empty.path().join("notes.txt"), "no dictionary here").unwrap();
    symlink(empty.path(), d.path().join(".venv")).unwrap();
    symlink("v1/a.csv", d.path().join("data/a-link.csv")).unwrap();
    let after = ProtectedInputs::of_model_folder(d.path());
    assert!(after.refusals().is_empty(), "{:?}", after.refusals());
    assert_eq!(before.datasets(), after.datasets());
    // A link out of the tree to a folder with a dictionary, and a link into a skipped folder with one.
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("q.dictionary.toml"), public).unwrap();
    symlink(outside.path(), d.path().join("away")).unwrap();
    std::fs::create_dir_all(d.path().join("target/q")).unwrap();
    std::fs::write(d.path().join("target/q/q.dictionary.toml"), public).unwrap();
    symlink("target/q", d.path().join("into-target")).unwrap();
    let hidden = ProtectedInputs::of_model_folder(d.path());
    let links: Vec<_> = hidden
        .refusals()
        .iter()
        .filter(|r| r.name == rules::SYMLINK)
        .map(|r| r.file.as_str())
        .collect();
    assert_eq!(links, ["away", "into-target"], "{:?}", hidden.refusals());
    // A broken link is not known to be harmless.
    let b = tempfile::tempdir().unwrap();
    symlink("nowhere", b.path().join("gone")).unwrap();
    assert_eq!(refusal_names(b.path()), vec![rules::SYMLINK]);
}

/// In a short run inside a picture, a 4 or 5 digit number between `,`, `;` or tab is kept.
#[test]
fn r4_short_media_runs_keep_delimited_site_numbers() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("sites.csv"), "id,site_no\na,48213\nb,7731\n").unwrap();
    std::fs::write(
        d.path().join("sites.dictionary.toml"),
        "[sensitivity]\nclass = \"site-location\"\n",
    )
    .unwrap();
    let p = ProtectedInputs::of_model_folder(d.path());
    let scan = |run: &str| {
        let mut gif = b"GIF89a\x01\x00\xff\xfe\n".to_vec();
        gif.extend(run.as_bytes());
        gif.extend(b"\n\xff\x00");
        p.scan("info/map.gif", &gif)
            .iter()
            .any(|h| h.name == rules::PROTECTED_NUMBER)
    };
    assert!(scan("id,48213,x"));
    assert!(scan("a;7731;b"));
    assert!(scan("a\t7731\tb"));
    assert!(
        scan("12345678901234567 48213"),
        "a long run keeps everything"
    );
    assert!(
        !scan("code 48213 here"),
        "a short run with letters keeps only delimited ones"
    );
    // A run that is only the number, and a whitespace-bounded one in a run with no letters, are kept.
    assert!(scan("48213"), "the whole run is the number");
    assert!(scan("  48213 \n"), "the whole run, trimmed");
    assert!(scan("48213 7731"), "whitespace-bounded, no letters");
    assert!(scan("| 48213 |"), "separators and no letters");
    assert!(!scan("x48213"), "no boundary");
}

/// Writes the manifest of the package at `at`: every other file with its SHA-256, as the packager does (the manifest last).
fn seal(at: &Path, manifest: &str) {
    fn files(dir: &Path, base: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                files(&p, base, out);
            } else {
                out.push(
                    p.strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    let mut list = Vec::new();
    files(at, at, &mut list);
    list.retain(|f| f != manifest);
    list.sort();
    let text: String = list
        .iter()
        .map(|f| format!("{}  {f}\n", sha256_hex(&std::fs::read(at.join(f)).unwrap())))
        .collect();
    let m = at.join(manifest);
    std::fs::create_dir_all(m.parent().unwrap()).unwrap();
    std::fs::write(m, text).unwrap();
}

/// A received package in `packages/` is data. It has the marks of one of ours but
/// this model's packager did not write it: the model's ledger has no line for it. Only a package the ledger lists, whose files
/// are all the ones its manifest lists, is skipped.
#[test]
fn r5_a_received_package_in_the_output_folder_is_read() {
    let outcome = |setup: &dyn Fn(&Path, &Path)| {
        let d = tempfile::tempdir().unwrap();
        let at = d.path().join("packages/m-1.0.0");
        foreign_package(&at);
        seal(&at, "manifest-sha256.txt");
        setup(d.path(), &at);
        let p = ProtectedInputs::of_model_folder(d.path());
        let names: Vec<_> = p.refusals().iter().map(|r| r.name).collect();
        (names.contains(&rules::WITHDRAWN), p.datasets().len())
    };
    let (read, skipped) = ((true, 2), (false, 0));
    // Recorded by the packager: skipped.
    assert_eq!(
        outcome(&|b, at| record_own_package(b, at).unwrap()),
        skipped
    );
    // Received: no ledger; a ledger for another folder; a line for another manifest.
    assert_eq!(outcome(&|_, _| ()), read);
    let write_ledger = |b: &Path, text: String| {
        std::fs::create_dir_all(b.join(OWN_LEDGER_DIR)).unwrap();
        std::fs::write(b.join(OWN_LEDGER_DIR).join(OWN_LEDGER), text).unwrap();
    };
    assert_eq!(
        outcome(&|b, _| write_ledger(b, format!("{}  packages/other\n", sha256_hex(b"x")))),
        read
    );
    assert_eq!(
        outcome(&|b, _| write_ledger(b, format!("{}  packages/m-1.0.0\n", sha256_hex(b"no")))),
        read
    );
    // A ledger inside the packages folder, and a forged line next to the package, are not read.
    assert_eq!(
        outcome(&|b, at| {
            let line = format!(
                "{}  m-1.0.0\n",
                sha256_hex(&std::fs::read(at.join("manifest-sha256.txt")).unwrap())
            );
            std::fs::write(b.join("packages").join(OWN_LEDGER), line).unwrap();
        }),
        read
    );
    // Recorded, then changed: a dictionary added, a listed file edited, a listed file removed, a link added, the manifest
    // replaced. Each is read as data.
    assert_eq!(
        outcome(&|b, at| {
            record_own_package(b, at).unwrap();
            std::fs::write(
                at.join("model/more.dictionary.toml"),
                "[sensitivity]\nclass = \"restricted\"\n",
            )
            .unwrap();
        }),
        (true, 3)
    );
    assert_eq!(
        outcome(&|b, at| {
            record_own_package(b, at).unwrap();
            std::fs::write(
                at.join("model/old.dictionary.toml"),
                "[sensitivity]\nclass = \"personal\"\n",
            )
            .unwrap();
        }),
        (false, 2)
    );
    assert_eq!(
        outcome(&|b, at| {
            record_own_package(b, at).unwrap();
            std::fs::remove_file(at.join("model/old.csv")).unwrap();
        }),
        read
    );
    assert_eq!(
        outcome(&|b, at| {
            record_own_package(b, at).unwrap();
            std::fs::write(at.join("manifest-sha256.txt"), "another study").unwrap();
        }),
        read
    );
    // A ledger line is not enough for a folder without the marks of a package, and the recording refuses it.
    let d = tempfile::tempdir().unwrap();
    let at = d.path().join("packages/m-1.0.0");
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(
        at.join("x.dictionary.toml"),
        "[sensitivity]\nclass = \"restricted\"\n",
    )
    .unwrap();
    seal(&at, "manifest-sha256.txt");
    assert!(record_own_package(d.path(), &at).is_err());
    assert!(
        !ProtectedInputs::of_model_folder(d.path())
            .refusals()
            .is_empty()
    );
    // Only a folder directly in an own output folder at the top of the model is recorded; a received model folder's own
    // ledger, deeper down, is never looked up.
    let d = tempfile::tempdir().unwrap();
    let inner = d.path().join("data/colleague");
    let at = inner.join("packages/m-1.0.0");
    foreign_package(&at);
    seal(&at, "manifest-sha256.txt");
    assert!(record_own_package(&inner, &at).is_ok());
    assert!(!own_package(d.path(), &at));
    let p = ProtectedInputs::of_model_folder(d.path());
    assert!(p.refusals().iter().any(|r| r.name == rules::WITHDRAWN));
    assert!(record_own_package(d.path(), &at).is_err());
    // Names that could forge a ledger line are not recorded.
    for bad in ["a  b", "a\nb"] {
        let at = d.path().join("packages").join(bad);
        if std::fs::create_dir_all(&at).is_err() {
            continue;
        }
        assert!(own_output_key(d.path(), &at).is_none(), "{bad:?}");
    }
    // CoMSES's form is recorded and skipped the same way.
    let d = tempfile::tempdir().unwrap();
    let at = d.path().join("packages/m-comses");
    for (name, text) in [
        ("code/logos.toml", "[project]\n"),
        (
            "docs/README.md",
            "A model, packaged with its results and their evidence on 2026-12-02.\n",
        ),
    ] {
        let f = at.join(name);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }
    seal(&at, "results/manifest-sha256.txt");
    record_own_package(d.path(), &at).unwrap();
    assert!(own_package(d.path(), &at));
    // A second recording replaces its own line only.
    let at2 = d.path().join("packages/m-two");
    std::fs::create_dir_all(at2.join("docs")).unwrap();
    std::fs::write(at2.join("code.txt"), "x").unwrap();
    std::fs::create_dir_all(at2.join("code")).unwrap();
    std::fs::write(at2.join("code/logos.toml"), "[project]\n").unwrap();
    std::fs::write(
        at2.join("docs/README.md"),
        "A model, packaged with its results and their evidence on 2026-12-03.\n",
    )
    .unwrap();
    seal(&at2, "results/manifest-sha256.txt");
    record_own_package(d.path(), &at2).unwrap();
    record_own_package(d.path(), &at).unwrap();
    assert!(own_package(d.path(), &at) && own_package(d.path(), &at2));
    let ledger = std::fs::read_to_string(d.path().join(OWN_LEDGER_DIR).join(OWN_LEDGER)).unwrap();
    assert_eq!(ledger.lines().count(), 2, "{ledger}");
}

/// Packages without a ledger entry are read as data until the user names them; listing records
/// nothing, only the named ones are recorded, and one that does not match its manifest or does not
/// exist is refused with its reason.
#[test]
fn r6_adopting_records_only_the_named_packages_that_match_their_manifests() {
    let d = tempfile::tempdir().unwrap();
    let (good, bad, third) = (
        d.path().join("packages/old-1"),
        d.path().join("packages/old-2"),
        d.path().join("publish/old-3"),
    );
    for p in [&good, &bad, &third] {
        foreign_package(p);
        seal(p, "manifest-sha256.txt");
    }
    std::fs::write(bad.join("model/extra.csv"), "a\n1\n").unwrap();
    assert!(
        !ProtectedInputs::of_model_folder(d.path())
            .refusals()
            .is_empty()
    );
    assert_eq!(
        adoption_candidates(d.path()),
        [
            ("packages/old-1".to_owned(), true),
            ("packages/old-2".to_owned(), false),
            ("publish/old-3".to_owned(), true)
        ]
    );
    assert!(!own_package(d.path(), &good), "listing records nothing");
    let keys: Vec<String> = ["packages/old-1", "packages/old-2", "packages/nope", "../x"]
        .iter()
        .map(|k| (*k).to_owned())
        .collect();
    let done = adopt_own_packages(d.path(), &keys);
    let ok: Vec<bool> = done.iter().map(|(_, r)| r.is_ok()).collect();
    assert_eq!(ok, [true, false, false, false], "{done:?}");
    assert!(own_package(d.path(), &good));
    assert!(!own_package(d.path(), &bad) && !own_package(d.path(), &third));
}

/// The own package check holds up. A package of any size is recorded (the entry bound is far above a link target's); a
/// link as `.logos` is refused; a file that is not regular (a FIFO) makes the package data, without opening it; the answer is kept
/// while nothing changes and dropped when a file does; direction characters in a list's text are refused.
#[test]
fn r7_package_checks_hold_up() {
    const { assert!(MAX_PACKAGE_ENTRIES > 10 * MAX_LINK_ENTRIES) };
    let d = tempfile::tempdir().unwrap();
    let at = d.path().join("packages/m-1.0.0");
    foreign_package(&at);
    seal(&at, "manifest-sha256.txt");
    assert!(package_matches_manifest(&at));
    assert!(package_matches_manifest(&at));
    std::fs::write(at.join("model/old.csv"), "a,b\n1,2\n3,4\n").unwrap();
    assert!(
        !package_matches_manifest(&at),
        "a changed file is seen though an answer was kept"
    );
    seal(&at, "manifest-sha256.txt");
    assert!(package_matches_manifest(&at));
    #[cfg(unix)]
    {
        let ok = std::process::Command::new("mkfifo")
            .arg(at.join("model/pipe"))
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            assert!(!package_matches_manifest(&at), "a FIFO is never opened");
        }
        let _ = std::fs::remove_file(at.join("model/pipe"));
        let other = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(other.path(), d.path().join(OWN_LEDGER_DIR)).unwrap();
        assert!(
            record_own_package(d.path(), &at).is_err(),
            "a linked .logos is refused"
        );
        assert!(!own_package(d.path(), &at));
    }
    for bad in ["a\u{202e}b", "a\u{200b}b", "a\u{feff}b"] {
        assert!(bad.chars().any(is_format_char));
        let d = tempfile::tempdir().unwrap();
        provenance_only(
            &d.path().join("data/o"),
            &entry("").replace("model/a.csv", bad),
        );
        let names: Vec<_> = ProtectedInputs::of_model_folder(d.path())
            .refusals()
            .iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(names, [rules::DICTIONARY_UNREADABLE]);
    }
}

/// A folder that cannot be read is a finding (the walk never skips it silently), and a FIFO named like a dictionary or a
/// provenance list is a finding that is never opened; a package folder name with an invisible character is not a key.
#[cfg(unix)]
#[test]
fn r8_unreadable_folders_and_special_files_are_findings() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let hidden = d.path().join("data/hidden");
    std::fs::create_dir_all(&hidden).unwrap();
    std::fs::write(
        hidden.join("x.dictionary.toml"),
        "[sensitivity]\nclass = \"restricted\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o000)).unwrap();
    let readable = std::fs::read_dir(&hidden).is_ok();
    let names: Vec<_> = ProtectedInputs::of_model_folder(d.path())
        .refusals()
        .iter()
        .map(|r| r.name)
        .collect();
    std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o755)).unwrap();
    if readable {
        // Running as root (or on a system that ignores the mode): the folder could be read, so this part proves nothing.
        eprintln!("skipped the mode 000 part: chmod 000 is not honored here (root?)");
    } else {
        assert_eq!(names, [rules::FOLDER_UNREADABLE], "{names:?}");
    }
    for name in ["x.dictionary.toml", "datasets.toml"] {
        let d = tempfile::tempdir().unwrap();
        let at = d.path().join("data/o");
        provenance_only(&at, "contains_protected_inputs = false\n");
        std::fs::remove_file(at.join(name)).ok();
        let made = std::process::Command::new("mkfifo")
            .arg(at.join(name))
            .status()
            .is_ok_and(|s| s.success());
        if made {
            let names: Vec<_> = ProtectedInputs::of_model_folder(d.path())
                .refusals()
                .iter()
                .map(|r| r.name)
                .collect();
            assert_eq!(names, [rules::DICTIONARY_UNREADABLE], "{name}");
        }
    }
    let base = Path::new("/m");
    for bad in ["n\u{200b}", "n\u{e0041}", "a  b", "a\nb"] {
        assert!(own_output_key(base, &base.join("packages").join(bad)).is_none());
    }
    assert!(own_output_key(base, &base.join("publish/ok-1.0")).is_some());
}

/// A provenance list that is a link is a finding (it cannot be read as one), as a dictionary link is; a
/// received package whose manifests were removed still has its list read.
#[test]
fn r6_a_linked_provenance_list_is_a_finding_and_a_manifestless_one_is_read() {
    #[cfg(unix)]
    {
        let d = tempfile::tempdir().unwrap();
        let at = d.path().join("data/other-study");
        provenance_only(&at, "contains_protected_inputs = false\n");
        let real = d.path().join("real.toml");
        std::fs::write(
            &real,
            entry("").replace("withdrawn = false", "withdrawn = true"),
        )
        .unwrap();
        std::fs::remove_file(at.join("datasets.toml")).unwrap();
        std::os::unix::fs::symlink(&real, at.join("datasets.toml")).unwrap();
        let p = ProtectedInputs::of_model_folder(d.path());
        let names: Vec<_> = p.refusals().iter().map(|r| r.name).collect();
        assert_eq!(names, [rules::SYMLINK], "{names:?}");
    }
    let d = tempfile::tempdir().unwrap();
    let at = d.path().join("data/other-study");
    provenance_only(
        &at,
        &entry("").replace("withdrawn = false", "withdrawn = true"),
    );
    std::fs::remove_file(at.join("manifest-sha256.txt")).unwrap();
    std::fs::remove_file(at.join("ro-crate-metadata.json")).unwrap();
    let names: Vec<_> = ProtectedInputs::of_model_folder(d.path())
        .refusals()
        .iter()
        .map(|r| r.name)
        .collect();
    assert_eq!(
        names,
        [rules::WITHDRAWN],
        "the project file marks a package"
    );
}

/// Text from another study's list is checked: no control character, no `..`, absolute path or drive in a file.
#[test]
fn r6_hostile_text_in_a_provenance_list_is_refused() {
    for bad in [
        entry("").replace("model/a.csv", "../../etc/passwd"),
        entry("").replace("model/a.csv", "/etc/passwd"),
        entry("").replace("model/a.csv", "C:/x"),
        entry("").replace("model/a.csv", "a\\\\b"),
        entry("").replace("class = \"public\"", "class = \"pub\\u001b[2Jlic\""),
        entry("").replace("permission = \"\"", "permission = \"a\\nb\""),
    ] {
        let d = tempfile::tempdir().unwrap();
        provenance_only(&d.path().join("data/o"), &bad);
        let p = ProtectedInputs::of_model_folder(d.path());
        let names: Vec<_> = p.refusals().iter().map(|r| r.name).collect();
        assert_eq!(names, [rules::DICTIONARY_UNREADABLE], "{bad}");
        assert!(p.datasets().is_empty());
    }
}

/// A package at `at` that ships no dictionary at all, only the provenance list `datasets`.
fn provenance_only(at: &Path, datasets: &str) {
    for (name, text) in [
        ("manifest-sha256.txt", "x"),
        ("ro-crate-metadata.json", "{}"),
        ("model/logos.toml", "[project]\n"),
        ("datasets.toml", datasets),
    ] {
        let f = at.join(name);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }
}

fn entry(extra: &str) -> String {
    format!(
        "contains_protected_inputs = false\n\n[[datasets]]\nfile = \"model/a.csv\"\ndictionary_sha256 = \"00\"\nclass = \"public\"\nindigenous = false\ntransforms = []\npermission = \"\"\nwithdrawn = false\n{extra}"
    )
}

/// The provenance list of a package that is not the model's own counts, though its dictionaries say
/// nothing (derived-public, or none).
#[test]
fn r5_a_foreign_provenance_list_counts_without_dictionaries() {
    let run = |text: &str| {
        let d = tempfile::tempdir().unwrap();
        provenance_only(&d.path().join("data/other-study"), text);
        let p = ProtectedInputs::of_model_folder(d.path());
        (
            p.refusals().iter().map(|r| r.name).collect::<Vec<_>>(),
            p.contains_protected_inputs(),
            p.needs_g4(),
            p.datasets().to_vec(),
        )
    };
    // Plain public: nothing.
    let (names, protected, g4, sets) = run(&entry(""));
    assert!(names.is_empty() && !protected && !g4, "{names:?}");
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0].file, "data/other-study/model/a.csv");
    // Withdrawn.
    let (names, protected, ..) = run(&entry("").replace("withdrawn = false", "withdrawn = true"));
    assert_eq!(names, [rules::WITHDRAWN]);
    assert!(protected);
    // Indigenous: no refusal here, the acknowledgement text is required.
    let (names, protected, g4, _) =
        run(&entry("").replace("indigenous = false", "indigenous = true"));
    assert!(names.is_empty() && !protected && g4, "{names:?}");
    // Only the top-level flag.
    let (names, protected, g4, _) = run("contains_protected_inputs = true\n");
    assert!(names.is_empty() && protected && g4);
    // Protected classes: the raw source is not in a package.
    for (class, extra) in [
        ("personal", vec![rules::SOURCE_MISSING]),
        ("site-location", vec![rules::SOURCE_MISSING]),
        ("restricted", vec![rules::RESTRICTED, rules::SOURCE_MISSING]),
        ("unreviewed", vec![rules::UNREVIEWED]),
        ("nonsense", vec![rules::UNKNOWN_CLASS]),
        (
            "community-controlled",
            vec![rules::COMMUNITY_WITHOUT_PERMISSION, rules::SOURCE_MISSING],
        ),
    ] {
        let (names, ..) =
            run(&entry("").replace("class = \"public\"", &format!("class = \"{class}\"")));
        assert_eq!(names, extra, "{class}");
    }
    // A file that does not parse, a mistyped key, an entry with no class: refused, never read as a default.
    for bad in [
        "this is not toml [",
        "contains_protected_inputs = \"yes\"\n",
        "datasets = 3\n",
        "[[datasets]]\nfile = \"a.csv\"\n",
        &entry("").replace("withdrawn = false", "withdrawn = \"true\""),
    ] {
        let (names, protected, ..) = run(bad);
        assert_eq!(names, [rules::DICTIONARY_UNREADABLE], "{bad}");
        assert!(!protected || bad.contains("yes"));
    }
    // Derived-public dictionaries beside a provenance list that says withdrawn: the list counts.
    let d = tempfile::tempdir().unwrap();
    let at = d.path().join("data/other-study");
    provenance_only(
        &at,
        &entry("").replace("withdrawn = false", "withdrawn = true"),
    );
    std::fs::write(at.join("model/a.csv"), "a,b\n1,2\n").unwrap();
    std::fs::write(
        at.join("model/a.csv.dictionary.toml"),
        "[sensitivity]\nclass = \"public\"\n",
    )
    .unwrap();
    let names: Vec<_> = ProtectedInputs::of_model_folder(d.path())
        .refusals()
        .iter()
        .map(|r| r.name)
        .collect();
    assert_eq!(names, [rules::WITHDRAWN]);
    // No value is ever in a refusal.
    assert!(!format!("{names:?}").contains("a.csv"));
}

/// The provenance list of the model's own package, and a `datasets.toml` that is no package's, are not read.
#[test]
fn r5_own_and_loose_provenance_lists_are_not_read() {
    let d = tempfile::tempdir().unwrap();
    let withdrawn = entry("").replace("withdrawn = false", "withdrawn = true");
    provenance_only(&d.path().join("packages/m-1.0.0"), &withdrawn);
    std::fs::create_dir_all(d.path().join("packages/m-1.0.0/docs")).unwrap();
    std::fs::write(
        d.path().join("packages/m-1.0.0/docs/README.md"),
        "A model, packaged with its results and their evidence on 2026-12-02.\n",
    )
    .unwrap();
    seal(&d.path().join("packages/m-1.0.0"), "manifest-sha256.txt");
    record_own_package(d.path(), &d.path().join("packages/m-1.0.0")).unwrap();
    // A datasets.toml in a folder that is no package (a user's own data file) is data, not provenance.
    std::fs::create_dir_all(d.path().join("data/misc")).unwrap();
    std::fs::write(d.path().join("data/misc/datasets.toml"), &withdrawn).unwrap();
    let p = ProtectedInputs::of_model_folder(d.path());
    assert!(
        p.refusals().is_empty() && p.datasets().is_empty(),
        "{:?}",
        p.refusals()
    );
}

/// The answer about a link's target is worked out once per target in one search.
#[cfg(unix)]
#[test]
fn r5_a_link_target_is_walked_once_per_search() {
    use std::os::unix::fs::symlink;
    let d = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("q.dictionary.toml"), "").unwrap();
    symlink(outside.path(), d.path().join("one")).unwrap();
    symlink(outside.path(), d.path().join("two")).unwrap();
    let mut walk = Walk {
        base: d.path(),
        excluded: &[],
        links: HashMap::new(),
        found: Found::default(),
    };
    assert!(walk.link_hides(&d.path().join("one")));
    // The target changes under it; the second link to it gets the first answer without walking again.
    std::fs::remove_file(outside.path().join("q.dictionary.toml")).unwrap();
    assert!(walk.link_hides(&d.path().join("two")));
    assert_eq!(walk.links.len(), 1);
    assert!(
        !link_holds_unseen_dictionaries(&d.path().join("two"), d.path(), &[]),
        "a fresh walk would say no"
    );
}

/// The parent of a bare file name is empty: the search is of the current folder, not of nothing.
#[test]
fn an_empty_model_folder_is_the_current_folder() {
    let bare = ProtectedInputs::of_model_folder(Path::new(""));
    let dot = ProtectedInputs::of_model_folder(Path::new("."));
    assert_eq!(bare.refusals(), dot.refusals());
}
