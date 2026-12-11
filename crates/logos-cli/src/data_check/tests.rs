use super::*;

/// A folder with the given (relative path, text) files.
fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (p, text) in files {
        let path = dir.path().join(p);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn all_text(r: &Report) -> String {
    r.lines.join("\n")
}

const PUBLIC: &str = "[sensitivity]\nclass = \"public\"\n";
const SITES: &str = "[sensitivity]\nclass = \"site-location\"\nindigenous = true\n\
                         permission = \"pending\"\n";

#[test]
fn reports_each_dataset_and_passes_when_nothing_is_an_error() {
    let dir = folder(&[
        ("a.dictionary.toml", PUBLIC),
        (
            "b.dictionary.toml",
            "derived_from = \"sites.csv\"\n[sensitivity]\nclass = \"public\"\nindigenous = false\n",
        ),
    ]);
    let r = check_dir(dir.path(), &Options::default()).unwrap();
    assert_eq!((r.datasets, r.errors), (2, 0));
    let text = all_text(&r);
    assert!(text.contains("a.dictionary.toml: class public, indigenous not said"));
    assert!(text.contains("derived from sites.csv"));
    let r = check_dir(
        dir.path(),
        &Options {
            exportable: true,
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(r.errors, 0);
}

#[test]
fn no_table_is_unreviewed_a_warning_and_an_error_when_exportable() {
    let dir = folder(&[("a.dictionary.toml", "description = \"x\"\n")]);
    let r = check_dir(dir.path(), &Options::default()).unwrap();
    assert_eq!((r.errors, r.warnings), (0, 1));
    assert!(all_text(&r).contains("class unreviewed"));
    let r = check_dir(
        dir.path(),
        &Options {
            exportable: true,
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(r.errors, 1);
}

#[test]
fn raw_site_locations_are_refused_only_where_things_are_exported() {
    let dir = folder(&[("sites.dictionary.toml", SITES)]);
    let r = check_dir(dir.path(), &Options::default()).unwrap();
    assert_eq!(r.errors, 0);
    assert!(r.warnings >= 1); // Indigenous without recorded permission.
    let r = check_dir(
        dir.path(),
        &Options {
            exportable: true,
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(r.errors, 1);
    assert!(all_text(&r).contains("raw site-location values"));
}

#[test]
fn a_stricter_column_makes_the_dataset_stricter() {
    let dir = folder(&[(
        "p.dictionary.toml",
        "[sensitivity]\nclass = \"public\"\n[[column]]\nname = \"who\"\nsensitivity = \"personal\"\n",
    )]);
    let r = check_dir(
        dir.path(),
        &Options {
            exportable: true,
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(r.errors, 1);
    assert!(all_text(&r).contains("class personal (a column is stricter than the file)"));
}

#[test]
fn community_controlled_needs_permission_authority_and_care_statement() {
    let partial = "[sensitivity]\nclass = \"community-controlled\"\npermission = \"recorded\"\n\
                       authority = \"A Council\"\n";
    let full = format!("{partial}care_statement = \"shared benefit\"\n");
    let dir = folder(&[("a.dictionary.toml", partial), ("b.dictionary.toml", &full)]);
    let exp = Options {
        exportable: true,
        ..Options::default()
    };
    let r = check_dir(dir.path(), &exp).unwrap();
    assert_eq!(r.errors, 1);
    assert!(all_text(&r).contains("needs care_statement"));
    let r = check_dir(dir.path(), &Options::default()).unwrap();
    assert_eq!(r.errors, 0);
    assert_eq!(r.warnings, 1);
}

#[test]
fn restricted_and_withdrawn_are_refused() {
    let dir = folder(&[
        (
            "r.dictionary.toml",
            "[sensitivity]\nclass = \"restricted\"\n",
        ),
        (
            "w.dictionary.toml",
            "[sensitivity]\nclass = \"public\"\nwithdrawn = true\nwithdrawn_on = \"2026-11-30\"\n",
        ),
    ]);
    let r = check_dir(dir.path(), &Options::default()).unwrap();
    assert_eq!(r.errors, 1); // withdrawn, always
    assert!(all_text(&r).contains("withdrew this dataset on 2026-11-30"));
    let r = check_dir(
        dir.path(),
        &Options {
            exportable: true,
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(r.errors, 2);
}

#[test]
fn a_private_folder_is_not_exported_but_still_listed() {
    let dir = folder(&[("data/private/sites.dictionary.toml", SITES)]);
    let r = check_dir(
        dir.path(),
        &Options {
            exportable: true,
            cluster: true,
        },
    )
    .unwrap();
    assert_eq!(r.errors, 0);
    assert!(all_text(&r).contains("in a private folder"));
    assert!(!r.cluster[0].may_go);
}

#[test]
fn a_bad_dictionary_is_an_error() {
    let dir = folder(&[("a.dictionary.toml", "[sensitivity]\nclass = \"secret\"\n")]);
    let r = check_dir(dir.path(), &Options::default()).unwrap();
    assert_eq!(r.errors, 1);
    assert!(all_text(&r).contains("sensitivity.class"));
}

/// An empty `class = ""` is an unknown class and an error, not `unreviewed`
/// (only a missing `class` is), with or without `--exportable`.
#[test]
fn an_empty_class_is_an_error_not_unreviewed() {
    for text in [
        "[sensitivity]\nclass = \"\"\n",
        "[sensitivity]\nclass = \" \"\n",
    ] {
        let dir = folder(&[("a.csv.dictionary.toml", text)]);
        for exportable in [false, true] {
            let options = Options {
                exportable,
                ..Options::default()
            };
            let r = check_dir(dir.path(), &options).unwrap();
            assert_eq!(r.errors, 1, "{text:?} exportable={exportable}");
            let out = all_text(&r);
            assert!(out.contains("sensitivity.class"), "{out}");
            assert!(!out.contains("class unreviewed"), "{out}");
        }
    }
}

#[test]
fn the_cluster_list_follows_class_and_cluster_rule() {
    let dir = folder(&[
        ("pub.dictionary.toml", PUBLIC),
        (
            "nocluster.dictionary.toml",
            "[sensitivity]\nclass = \"public\"\ncluster = \"no\"\n",
        ),
        ("unrev.dictionary.toml", "description = \"x\"\n"),
        (
            "raw.dictionary.toml",
            "[sensitivity]\nclass = \"site-location\"\ncluster = \"transformed-only\"\n",
        ),
        (
            "raw.derived.dictionary.toml",
            "derived_from = \"raw.csv\"\n[sensitivity]\nclass = \"public\"\ncluster = \"transformed-only\"\n",
        ),
        (
            "yes.dictionary.toml",
            "[sensitivity]\nclass = \"personal\"\ncluster = \"yes\"\n",
        ),
        (
            "ok.dictionary.toml",
            "[sensitivity]\nclass = \"unreviewed\"\ncluster = \"yes\"\n",
        ),
        (
            "rest.dictionary.toml",
            "[sensitivity]\nclass = \"restricted\"\ncluster = \"yes\"\n",
        ),
        (
            "wd.dictionary.toml",
            "[sensitivity]\nclass = \"public\"\nwithdrawn = true\n",
        ),
    ]);
    let r = check_dir(
        dir.path(),
        &Options {
            cluster: true,
            ..Options::default()
        },
    )
    .unwrap();
    let may = |n: &str| {
        r.cluster
            .iter()
            .find(|v| v.dataset == n)
            .unwrap_or_else(|| panic!("{n}"))
            .may_go
    };
    assert!(may("pub.dictionary.toml"));
    assert!(!may("nocluster.dictionary.toml"));
    assert!(!may("unrev.dictionary.toml"));
    assert!(!may("raw.dictionary.toml"));
    assert!(may("raw.derived.dictionary.toml"));
    assert!(!may("yes.dictionary.toml"));
    assert!(may("ok.dictionary.toml"));
    assert!(!may("rest.dictionary.toml"));
    assert!(!may("wd.dictionary.toml"));
}

#[test]
fn data_values_are_never_printed() {
    let dir = folder(&[
        (
            "sites.dictionary.toml",
            "description = \"CANARY-DESC\"\n[sensitivity]\nclass = \"site-location\"\nnote = \"CANARY-NOTE\"\n",
        ),
        (
            "sites.csv",
            "name,x,y\nCANARY-VALUE,432101.55321,3701234.99876\n",
        ),
    ]);
    let r = check_dir(
        dir.path(),
        &Options {
            exportable: true,
            cluster: true,
        },
    )
    .unwrap();
    let mut everything = all_text(&r);
    for v in &r.cluster {
        everything.push_str(&v.reason);
    }
    assert!(!everything.contains("CANARY"));
    assert!(!everything.contains("432101"));
}

#[test]
fn run_exits_with_an_error_only_when_something_is_one() {
    let dir = folder(&[("a.dictionary.toml", PUBLIC)]);
    let d = dir.path().to_str().unwrap();
    assert!(run(&[d, "--cluster"]).is_ok());
    let bad = folder(&[("a.dictionary.toml", "[sensitivity]\nwithdrawn = true\n")]);
    assert!(run(&[bad.path().to_str().unwrap()]).is_err());
    assert!(run(&[]).is_err());
    assert!(run(&[d, "--bogus"]).is_err());
}

const MIXED: &str = "[sensitivity]
class = \"site-location\"
permission = \"recorded\"
        authority = \"A Council\"
care_statement = \"shared benefit\"
        [[column]]
name = \"who\"
sensitivity = \"community-controlled\"
";

#[test]
fn every_class_present_is_tested_not_only_the_strictest() {
    // A site-location file with one community-controlled column and every community
    // condition met: the raw site-location rule still blocks it.
    let dir = folder(&[("m.dictionary.toml", MIXED)]);
    let exp = Options {
        exportable: true,
        ..Options::default()
    };
    let r = check_dir(dir.path(), &exp).unwrap();
    assert_eq!(r.errors, 1, "{}", all_text(&r));
    assert!(all_text(&r).contains("raw site-location values"));
    assert!(all_text(&r).contains("classes present: site-location, community-controlled"));
    // And the community conditions are tested too, when they are not met.
    let bare = MIXED.replace(
        "permission = \"recorded\"
",
        "",
    );
    let dir = folder(&[("m.dictionary.toml", &bare)]);
    let r = check_dir(dir.path(), &exp).unwrap();
    assert_eq!(r.errors, 2, "{}", all_text(&r));
    assert!(all_text(&r).contains("community-controlled data needs permission"));
}

#[test]
fn the_cluster_rules_look_at_every_class_present() {
    let dir = folder(&[
        (
            "a.dictionary.toml",
            "[sensitivity]
class = \"public\"
cluster = \"yes\"
                 [[column]]
name = \"x\"
sensitivity = \"personal\"
",
        ),
        (
            "b.dictionary.toml",
            "[sensitivity]
class = \"public\"
                 [[column]]
name = \"x\"
sensitivity = \"site-location\"
",
        ),
        (
            "c.dictionary.toml",
            "[sensitivity]
class = \"public\"
cluster = \"yes\"
                 [[column]]
name = \"x\"
sensitivity = \"restricted\"
",
        ),
    ]);
    let r = check_dir(
        dir.path(),
        &Options {
            cluster: true,
            ..Options::default()
        },
    )
    .unwrap();
    assert!(r.cluster.iter().all(|v| !v.may_go), "{:?}", r.cluster);
}

#[test]
fn a_legacy_yes_answer_without_a_class_fails_closed_and_says_what_to_set() {
    for answer in ["yes", "unsure"] {
        let dir = folder(&[(
            "a.dictionary.toml",
            &format!(
                "[sensitivity]
answer = \"{answer}\"
"
            ),
        )]);
        let r = check_dir(
            dir.path(),
            &Options {
                cluster: true,
                ..Options::default()
            },
        )
        .unwrap();
        assert!(
            all_text(&r).contains("class restricted"),
            "{}",
            all_text(&r)
        );
        assert!(all_text(&r).contains("set [sensitivity] class"));
        assert!(!r.cluster[0].may_go);
        let exp = Options {
            exportable: true,
            ..Options::default()
        };
        assert_eq!(check_dir(dir.path(), &exp).unwrap().errors, 1);
    }
    // What the upload writes: unreviewed with a note; refused when exportable, and the
    // check says what to set.
    let dir = folder(&[(
        "a.dictionary.toml",
        "[sensitivity]
class = \"unreviewed\"
answer = \"yes\"
note = \"n\"
",
    )]);
    let r = check_dir(dir.path(), &Options::default()).unwrap();
    assert_eq!((r.errors, r.warnings), (0, 1));
    assert!(all_text(&r).contains("class restricted"));
    assert!(all_text(&r).contains("set [sensitivity] class"));
    let exp = Options {
        exportable: true,
        ..Options::default()
    };
    assert_eq!(check_dir(dir.path(), &exp).unwrap().errors, 1);
}

#[test]
fn a_mistyped_key_fails_closed_and_so_does_a_value_below_the_minimums() {
    for bad in [
        "[sensitivity]
class = 1
",
        "[sensitivity]
withdrawn = \"true\"
",
        "[sensitivity]
indigenous = \"yes\"
",
        "[[column]]
name = \"x\"
grid_km = 0.5
",
        "[[column]]
name = \"x\"
min_cell = 1
",
        "[sensitivity
",
    ] {
        let dir = folder(&[("a.dictionary.toml", bad)]);
        let r = check_dir(dir.path(), &Options::default()).unwrap();
        assert_eq!(r.errors, 1, "{bad}: {}", all_text(&r));
    }
}

/// Exactly what the upload writes for the answer "yes" (see `dataadd.rs`): the check reads
/// it back as restricted, so it is refused wherever things are exported, packaged or copied.
#[test]
fn what_the_upload_writes_for_yes_is_gated_as_restricted() {
    let written = "description = \"d\"
[sensitivity]
class = \"unreviewed\"
answer = \"yes\"
                       note = \"The person adding this file said it may involve sites.\"
";
    let dir = folder(&[("up.dictionary.toml", written)]);
    let r = check_dir(
        dir.path(),
        &Options {
            cluster: true,
            exportable: true,
        },
    )
    .unwrap();
    assert!(all_text(&r).contains("up.dictionary.toml: class restricted"));
    assert!(all_text(&r).contains("set [sensitivity] class"));
    assert_eq!(r.errors, 1);
    assert!(!r.cluster[0].may_go);
    assert!(r.cluster[0].reason.contains("restricted"));
}
