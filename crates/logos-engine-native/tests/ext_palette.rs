//! `palette:scheme-colors` against NetLogo 7.0.4 (recorded 2026-12-03): the count of colors is
//! checked before the scheme's kind and name. (A count past the scheme's tables makes NetLogo
//! raise a Java NullPointerException; those cases are left out, they are uncaught there.)

mod common;

mod rec {
    include!("ext_recorded/palette_schemes.rs");
}

#[test]
fn scheme_colors() {
    common::ext_cases::run(
        rec::EXT,
        rec::EXTRA,
        rec::SETUP,
        rec::INPUT_FILES,
        rec::CASES,
        rec::FILES,
        &["sc5", "sc35", "sc65"],
        rec::PERCASE,
    );
}

/// `palette:scale-scheme` with the scheme written in the code gives what it gives from the tree,
/// with a color of its own for each agent that changes it, and errors for a scheme there isn't
/// and for inputs that aren't numbers.
#[cfg(feature = "jit")]
#[test]
fn a_color_scheme_written_in_the_code_is_the_one_looked_up() {
    const CODE: &str = "extensions [ palette ]
        patches-own [ warmth ]
        to-report scaled [ v lo hi ] report palette:scale-scheme \"Divergent\" \"Spectral\" 9 v lo hi end
        to paint ask patches [ set warmth pxcor * 3 + pycor
          set pcolor palette:scale-scheme \"Divergent\" \"Spectral\" 9 warmth 20 -20 ]
          ask patches with [ pxcor = 1 ] [ set pcolor replace-item 0 pcolor (pycor mod 5) ] end
        to-report painted report [ pcolor ] of patches end
        to-report small report palette:scale-scheme \"Divergent\" \"Spectral\" 2 1 0 9 end
        to-report large report palette:scale-scheme \"Divergent\" \"Spectral\" 40 1 0 9 end
        to-report unknown report palette:scale-scheme \"Divergent\" \"Nothing\" 9 1 0 9 end
        to-report late report palette:scale-scheme \"Divergent\" \"Nothing\" 9 (item 0 [ \"a\" ]) 0 9 end";
    let found = |jit: bool| -> Vec<String> {
        let mut m = common::ext_cases::model(CODE);
        m.set_jit(jit).unwrap();
        let mut found = Vec::new();
        for _ in 0..40 {
            m.run("random-seed 3 paint").unwrap();
            for ask in [
                "painted",
                "map [ v -> scaled v 0 9 ] [ -1 0 0.5 1 4.5 8.99 9 10 ]",
                "map [ v -> scaled v 9 0 ] [ -1 0 0.5 1 4.5 8.99 9 10 ]",
                "scaled 1 1 1",
                "scaled \"a\" 0 9",
                "scaled 1 nobody 9",
                "scaled 1 0 true",
                "small",
                "large",
                "unknown",
                "late",
            ] {
                found.push(match m.report(ask) {
                    Ok(v) => format!("{ask}: {v:?}"),
                    Err(e) => format!("{ask}: error {e}"),
                });
            }
        }
        found
    };
    let expected = found(false);
    assert_eq!(
        expected.iter().filter(|a| a.contains("error")).count(),
        7 * 40
    );
    assert_eq!(found(true), expected);
}
