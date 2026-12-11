//! Numbers written as NetLogo 7.0.4 writes them (`dump::number`, `java_double` in
//! `src/dump.rs`), against `tests/data/number_text_netlogo.tsv`: 20,271 numbers recorded from
//! NetLogo headless as a black box (random bit patterns and values, exact binary ties, every
//! power of two, small subnormals, d × 10^n, whole numbers past 2^53, round numbers from
//! 10^20 to 10^25).
//!
//! What the engine does not match is listed here, so that a change in either direction
//! shows: nothing at present; the four numbers between 2^84 and 2^85 whose 17th digit Java
//! leaves down are matched (measured on Java 17).

use logos_engine_native::dump::number;

const NOT_MATCHED: [&str; 0] = [];

#[test]
fn numbers_are_written_as_netlogo_writes_them() {
    let data = include_str!("data/number_text_netlogo.tsv");
    let mut checked = 0;
    let mut differ = Vec::new();
    for line in data.lines().filter(|l| !l.starts_with('#')) {
        let (repr, want) = line.split_once('\t').expect("two columns");
        let x: f64 = repr.parse().expect("a number");
        let flipped = match want.strip_prefix('-') {
            Some(w) => w.to_owned(),
            None => format!("-{want}"),
        };
        for (x, want) in [(x, want.to_owned()), (-x, flipped)] {
            let got = number(x);
            if got != want {
                differ.push(format!("{repr}: NetLogo {want}, native {got}"));
            }
        }
        checked += 1;
    }
    assert_eq!(checked, 20271);
    let unexpected: Vec<&String> = differ
        .iter()
        .filter(|d| !NOT_MATCHED.iter().any(|n| d.starts_with(&format!("{n}:"))))
        .collect();
    assert!(
        unexpected.is_empty(),
        "{} differ, first:
{}",
        unexpected.len(),
        unexpected
            .iter()
            .take(15)
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(
                "
"
            )
    );
    assert_eq!(
        differ.len(),
        2 * NOT_MATCHED.len(),
        "a number listed as not matched now matches:\n{}",
        differ.join("\n")
    );
}

#[test]
fn ties_whole_numbers_and_powers_of_two() {
    for (x, want) in [
        (141.20571899414062, "141.20571899414062"),
        (9.754348754882812, "9.754348754882812"),
        (2.842170943040401e-14, "2.8421709430404007E-14"),
        (5.703712459035042e16, "5.7037124590350416E16"),
        (1.0731463084578751e18, "1.07314630845787507E18"),
        (9.136825239359298e18, "9.1368252393592975E18"),
        (4.73e21, "4.729999999999999E21"),
        (1e23, "9.999999999999999E22"),
        // Halfway decimals Java 17 takes, and 17th digits it leaves down.
        (8.388608e29, "8.388608E29"),
        (1.024e26, "1.024E26"),
        (-2.6046755652574406e25, "-2.6046755652574405E25"),
        // Digits exactly halfway above the double, which read back as the double above it (the
        // text Java 17 writes for 3.1415899999999997E20 * 2^31).
        (6.746513153720319e29, "6.74651315372032E29"),
        (-6.746513153720319e29, "-6.74651315372032E29"),
        (1.3493026307440639e30, "1.349302630744064E30"),
        (2.1207168988573696e25, "2.1207168988573695E25"),
        (0.1, "0.1"),
        (1e7, "10000000"),
        (1.5e-5, "1.5E-5"),
        (123.0, "123"),
    ] {
        assert_eq!(number(x), want);
    }
}

#[test]
fn subnormals_are_written_as_java_writes_them() {
    let data = include_str!("data/number_text_subnormals.tsv");
    let mut checked = 0;
    let mut differ = Vec::new();
    for line in data.lines().filter(|l| !l.starts_with('#')) {
        let (k, want) = line.split_once('\t').expect("two columns");
        let x = f64::from_bits(k.parse().expect("a whole number"));
        if number(x) != want {
            differ.push(format!("{k}: Java {want}, native {}", number(x)));
        }
        if number(-x) != format!("-{want}") {
            differ.push(format!("-{k}: Java -{want}, native {}", number(-x)));
        }
        checked += 1;
    }
    assert_eq!(checked, 5040);
    assert!(
        differ.is_empty(),
        "{} differ:
{}",
        differ.len(),
        differ.join(
            "
"
        )
    );
}
