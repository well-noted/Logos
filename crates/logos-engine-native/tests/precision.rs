//! `precision` gives NetLogo 7.0.4's numbers (`precision` in `src/prims/math.rs`), against
//! `tests/data/precision_netlogo.tsv`: 11,130 cases recorded from NetLogo headless as a black
//! box, numbers from 10^-25 to 10^15 with -5 to 25 places. Rounding `x * 10^places` in doubles
//! parted from NetLogo in the last digit where the product came to a half: CA Continuous
//! (`precision` of values near 10^7 with 9 places) is one.

mod common;

use common::{blank, with_big_stack};
use logos_engine_native::Value;

#[test]
fn precision_is_netlogos() {
    with_big_stack(|| {
        let mut m = blank("");
        let mut checked = 0;
        let mut differ = Vec::new();
        for line in include_str!("data/precision_netlogo.tsv")
            .lines()
            .filter(|l| !l.starts_with('#'))
        {
            let f: Vec<&str> = line.split('\t').collect();
            let x: f64 = f[0].parse().unwrap();
            let want: f64 = f[2].parse().unwrap();
            let literal = f[0].replace('e', "E");
            let got = match m.report(&format!("precision {literal} {}", f[1])) {
                Ok(Value::Number(n)) => n,
                other => panic!("{line}: {other:?}"),
            };
            // Compare as numbers: NetLogo can't print a negative zero apart from zero.
            if got != want {
                differ.push(format!("{x} {}: NetLogo {want}, native {got}", f[1]));
            }
            checked += 1;
        }
        assert_eq!(checked, 11130);
        assert!(
            differ.is_empty(),
            "{} differ:\n{}",
            differ.len(),
            differ[..differ.len().min(15)].join("\n")
        );
    });
}
