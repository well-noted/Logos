//! `logos --version` names the version and the commit the program was built from.

use std::process::Command;

// The build script's commit logic, included to test `pick_commit` (the script runs it for real).
#[allow(dead_code)]
mod build_commit {
    include!("../build_commit.rs");

    #[test]
    fn env_wins_and_is_cut_to_12() {
        let full = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(
            pick_commit(Some(full), Some("aaaaaaaaaaaaaaaa"), true, None),
            "0123456789ab"
        );
        assert_eq!(pick_commit(Some(" abc123 "), None, false, None), "abc123");
    }

    #[test]
    fn git_gives_12_chars_and_the_dirty_flag() {
        let full = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(
            pick_commit(None, Some(full), false, Some("ffffffff")),
            "0123456789ab"
        );
        assert_eq!(
            pick_commit(None, Some(full), true, None),
            "0123456789ab-dirty"
        );
    }

    #[test]
    fn a_tarball_without_git_uses_the_export_subst_file() {
        let full = "fedcba9876543210fedcba9876543210fedcba98
";
        assert_eq!(pick_commit(None, None, false, Some(full)), "fedcba987654");
    }

    #[test]
    fn nothing_known_is_unknown_and_never_an_error() {
        // A checkout's file still holds the literal `$Format:%H$`.
        assert_eq!(
            pick_commit(
                None,
                None,
                false,
                Some(
                    "$Format:%H$
"
                )
            ),
            "unknown"
        );
        assert_eq!(pick_commit(None, Some("not hex"), false, None), "unknown");
        assert_eq!(pick_commit(Some("  "), None, false, None), "unknown");
    }
}

fn logos(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_logos"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn version_prints_the_version_and_the_commit() {
    let want_prefix = format!("logos {} (", env!("CARGO_PKG_VERSION"));
    for flag in ["--version", "-V", "version"] {
        let out = logos(&[flag]);
        assert!(out.status.success(), "{flag} failed");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let line = stdout.trim_end();
        assert!(
            line.starts_with(&want_prefix) && line.ends_with(')') && !line.contains('\n'),
            "{flag} printed {line:?}"
        );
        let commit = &line[want_prefix.len()..line.len() - 1];
        assert!(
            commit == "unknown"
                || commit
                    .strip_suffix("-dirty")
                    .unwrap_or(commit)
                    .chars()
                    .all(|c| c.is_ascii_hexdigit()),
            "the commit in {line:?} is not a short commit id"
        );
        assert_eq!(commit, env!("LOGOS_COMMIT"));
    }
}

#[test]
fn the_release_version_is_0_1_0() {
    // The installer's file name carries the same number (docs/installer.md).
    assert_eq!(env!("CARGO_PKG_VERSION"), "0.1.0");
}

#[test]
fn usage_lists_version() {
    let out = logos(&["help"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("logos --version"));
}

#[test]
fn the_replay_manifest_records_the_same_build() {
    // `logos --version` prints "logos <build id>"; the replay manifest's logosVersion is that id.
    let out = logos(&["--version"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        stdout.trim_end().strip_prefix("logos ").unwrap(),
        logos_experiment::replies::build_id()
    );
}
