//! Differential fuzz: the numbers in logarithm and square root messages, and zero from
//! `precision`.
//! Every answer is NetLogo 7.0.4's, recorded by running the program through its bridge (an
//! error is the message, with the bridge's "Runtime error: " put on compile errors trimmed; inside
//! `carefully`, the `error-message`, or "no error"), so no NetLogo is needed here. The code runs
//! from the observer.

mod common;

use common::blank;
use logos_engine_native::Model;

const CODE: &str = r#"globals [ res ]
turtles-own [ val ]
patches-own [ pv ]
to setup
  crt 2 [ setxy 1 1 ]
end"#;

/// The error of a program that doesn't compile (or fails the first time it runs).
fn typed(m: &mut Model, code: &str) -> Result<(), String> {
    m.run(code).map(|_| ()).map_err(|e| {
        let text = e.to_string();
        // A syntax error says where it is: " (at 58..61)".
        match text.rsplit_once(" (at ") {
            Some((message, place)) if place.ends_with(')') => message.to_owned(),
            _ => text,
        }
    })
}

fn all_errors(m: &mut Model, table: &[(&str, &str)]) {
    let mut wrong = Vec::new();
    for (code, expected) in table {
        match typed(m, code) {
            Err(got) if got == *expected => {}
            other => wrong.push(format!(
                "{code}\n    NetLogo: {expected}\n    here:    {other:?}"
            )),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Zero from `precision` is +0, whatever it was rounded from; `ln -0` still says "-0".
const LOGS: &[(&str, &str)] = &[
    (
        "set res (ln (precision -0 3))",
        "Can't take logarithm of 0.",
    ),
    ("set res (ln (0 * -1))", "Can't take logarithm of -0."),
    ("set res (ln (round -0.4))", "Can't take logarithm of 0."),
    ("set res (ln (-0.0))", "Can't take logarithm of -0."),
    ("set res (ln (- 0))", "Can't take logarithm of -0."),
    (
        "set res (log 2 (- 0))",
        "-0 isn't a valid base for a logarithm.",
    ),
    (
        "set res (ln (precision -0.0001 2))",
        "Can't take logarithm of 0.",
    ),
    ("set res (ln -0)", "Can't take logarithm of -0."),
    (
        "set res (ln (precision (- 0) 3))",
        "Can't take logarithm of 0.",
    ),
    (
        "set res (ln (precision (0 * -1) 3))",
        "Can't take logarithm of 0.",
    ),
    (
        "set res (ln (precision (0 * -1) 0))",
        "Can't take logarithm of 0.",
    ),
    (
        "set res (ln (precision -0.0001 3))",
        "Can't take logarithm of 0.",
    ),
    ("set res (ln (abs (- 0)))", "Can't take logarithm of -0."),
    ("set res (ln (round (- 0)))", "Can't take logarithm of 0."),
    ("set res (ln (int (- 0)))", "Can't take logarithm of 0."),
    ("set res (ln (floor (- 0)))", "Can't take logarithm of -0."),
    ("set res (ln (ceiling -0.3))", "Can't take logarithm of -0."),
    (
        "set res (ln (ceiling (- 0)))",
        "Can't take logarithm of -0.",
    ),
    ("set res (ln (sqrt (- 0)))", "Can't take logarithm of -0."),
    ("set res (ln ((- 0) + 0))", "Can't take logarithm of 0."),
    ("set res (ln ((- 0) * 5))", "Can't take logarithm of -0."),
    ("set res (ln (0 * -1))", "Can't take logarithm of -0."),
    ("set res (ln (0 - 0))", "Can't take logarithm of 0."),
    ("set res (ln (-1 * 0))", "Can't take logarithm of -0."),
    (
        "set res (ln (min (list (- 0))))",
        "Can't take logarithm of -0.",
    ),
    (
        "set res (ln (sum (list (- 0))))",
        "Can't take logarithm of 0.",
    ),
    (
        "set res (ln (item 0 (list (- 0))))",
        "Can't take logarithm of -0.",
    ),
    (
        "set res (ln (first (sort (list (- 0) 0))))",
        "Can't take logarithm of -0.",
    ),
    ("set res (ln (-0 * 1))", "Can't take logarithm of -0."),
    (
        "set res (ln (random-float (- 0)))",
        "Can't take logarithm of -0.",
    ),
    (
        "set res (ln (random 1 * -1))",
        "Can't take logarithm of -0.",
    ),
    (
        "set res (ln (precision -3 -1))",
        "Can't take logarithm of 0.",
    ),
    (
        "set res (min (list \"q\" false))",
        "Can't find the minimum of a list with no numbers: [q false]",
    ),
    (
        "set res (max (list \"a b\" (list \"c\" 1)))",
        "Can't find the maximum of a list with no numbers: [a b [c 1]]",
    ),
    (
        "set res (median (list \"q\" (list \"x\")))",
        "Can't find the median of a list with no numbers: [q [x]].",
    ),
    (
        "set res (variance (list \"q\"))",
        "Can't find the variance of a list without at least two numbers: [q].",
    ),
    (
        "set res (standard-deviation (list \"q\" \"r\"))",
        "Can't find the standard deviation of a list without at least two numbers: [q r]",
    ),
];

/// The same messages for numbers of every size, as Java's `DecimalFormat` writes them.
const BIG: &[(&str, &str)] = &[
    (
        "carefully [ set res (ln (0 - 1e12)) ] [ set res error-message ]",
        "Can't take logarithm of -1,000,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1e12)) ] [ set res error-message ]",
        "The square root of -1,000,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1234567890123.4567)) ] [ set res error-message ]",
        "Can't take logarithm of -1,234,567,890,123.457.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1234567890123.4567)) ] [ set res error-message ]",
        "The square root of -1,234,567,890,123.457 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 999999999999.9996)) ] [ set res error-message ]",
        "Can't take logarithm of -1,000,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 999999999999.9996)) ] [ set res error-message ]",
        "The square root of -1,000,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 12345678901234.567)) ] [ set res error-message ]",
        "Can't take logarithm of -12,345,678,901,234.566.",
    ),
    (
        "carefully [ set res (sqrt (0 - 12345678901234.567)) ] [ set res error-message ]",
        "The square root of -12,345,678,901,234.566 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1e13)) ] [ set res error-message ]",
        "Can't take logarithm of -10,000,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1e13)) ] [ set res error-message ]",
        "The square root of -10,000,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 9999999999999.9995)) ] [ set res error-message ]",
        "Can't take logarithm of -10,000,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 9999999999999.9995)) ] [ set res error-message ]",
        "The square root of -10,000,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 123456789012345.67)) ] [ set res error-message ]",
        "Can't take logarithm of -123,456,789,012,345.67.",
    ),
    (
        "carefully [ set res (sqrt (0 - 123456789012345.67)) ] [ set res error-message ]",
        "The square root of -123,456,789,012,345.67 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1234567890123456.7)) ] [ set res error-message ]",
        "Can't take logarithm of -1,234,567,890,123,456.8.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1234567890123456.7)) ] [ set res error-message ]",
        "The square root of -1,234,567,890,123,456.8 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 4503599627370496.5)) ] [ set res error-message ]",
        "Can't take logarithm of -4,503,599,627,370,496.",
    ),
    (
        "carefully [ set res (sqrt (0 - 4503599627370496.5)) ] [ set res error-message ]",
        "The square root of -4,503,599,627,370,496 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 9007199254740992)) ] [ set res error-message ]",
        "Can't take logarithm of -9,007,199,254,740,992.",
    ),
    (
        "carefully [ set res (sqrt (0 - 9007199254740992)) ] [ set res error-message ]",
        "The square root of -9,007,199,254,740,992 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 9007199254740994)) ] [ set res error-message ]",
        "9007199254740994 is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (sqrt (0 - 9007199254740994)) ] [ set res error-message ]",
        "9007199254740994 is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (ln (0 - 18014398509481984)) ] [ set res error-message ]",
        "18014398509481984 is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (sqrt (0 - 18014398509481984)) ] [ set res error-message ]",
        "18014398509481984 is too large to be represented exactly as an integer in NetLogo",
    ),
    (
        "carefully [ set res (ln (0 - 1e17)) ] [ set res error-message ]",
        "Can't take logarithm of -100,000,000,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1e17)) ] [ set res error-message ]",
        "The square root of -100,000,000,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1.2345678901234567e19)) ] [ set res error-message ]",
        "Can't take logarithm of -12,345,678,901,234,567,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1.2345678901234567e19)) ] [ set res error-message ]",
        "The square root of -12,345,678,901,234,567,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 9.2233720368547758e18)) ] [ set res error-message ]",
        "Can't take logarithm of -9,223,372,036,854,776,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 9.2233720368547758e18)) ] [ set res error-message ]",
        "The square root of -9,223,372,036,854,776,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 2.3058430092136940e18)) ] [ set res error-message ]",
        "Can't take logarithm of -2,305,843,009,213,694,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 2.3058430092136940e18)) ] [ set res error-message ]",
        "The square root of -2,305,843,009,213,694,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1e22)) ] [ set res error-message ]",
        "Can't take logarithm of -10,000,000,000,000,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1e22)) ] [ set res error-message ]",
        "The square root of -10,000,000,000,000,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1e23)) ] [ set res error-message ]",
        "Can't take logarithm of -99,999,999,999,999,990,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1e23)) ] [ set res error-message ]",
        "The square root of -99,999,999,999,999,990,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1.2e25)) ] [ set res error-message ]",
        "Can't take logarithm of -12,000,000,000,000,000,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1.2e25)) ] [ set res error-message ]",
        "The square root of -12,000,000,000,000,000,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 9.7e25)) ] [ set res error-message ]",
        "Can't take logarithm of -97,000,000,000,000,000,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 9.7e25)) ] [ set res error-message ]",
        "The square root of -97,000,000,000,000,000,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 2e26)) ] [ set res error-message ]",
        "Can't take logarithm of -200,000,000,000,000,000,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 2e26)) ] [ set res error-message ]",
        "The square root of -200,000,000,000,000,000,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1.5e27)) ] [ set res error-message ]",
        "Can't take logarithm of -1,500,000,000,000,000,000,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1.5e27)) ] [ set res error-message ]",
        "The square root of -1,500,000,000,000,000,000,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1e30)) ] [ set res error-message ]",
        "Can't take logarithm of -1,000,000,000,000,000,000,000,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1e30)) ] [ set res error-message ]",
        "The square root of -1,000,000,000,000,000,000,000,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1e100)) ] [ set res error-message ]",
        "Can't take logarithm of -10,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1e100)) ] [ set res error-message ]",
        "The square root of -10,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1.7976931348623157e308)) ] [ set res error-message ]",
        "Can't take logarithm of -179,769,313,486,231,570,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1.7976931348623157e308)) ] [ set res error-message ]",
        "The square root of -179,769,313,486,231,570,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 0.0005)) ] [ set res error-message ]",
        "Can't take logarithm of -0.",
    ),
    (
        "carefully [ set res (sqrt (0 - 0.0005)) ] [ set res error-message ]",
        "The square root of -0 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 0.0015)) ] [ set res error-message ]",
        "Can't take logarithm of -0.002.",
    ),
    (
        "carefully [ set res (sqrt (0 - 0.0015)) ] [ set res error-message ]",
        "The square root of -0.002 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 0.0125)) ] [ set res error-message ]",
        "Can't take logarithm of -0.013.",
    ),
    (
        "carefully [ set res (sqrt (0 - 0.0125)) ] [ set res error-message ]",
        "The square root of -0.013 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1234.5675)) ] [ set res error-message ]",
        "Can't take logarithm of -1,234.568.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1234.5675)) ] [ set res error-message ]",
        "The square root of -1,234.568 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1234.5665)) ] [ set res error-message ]",
        "Can't take logarithm of -1,234.566.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1234.5665)) ] [ set res error-message ]",
        "The square root of -1,234.566 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 0.1)) ] [ set res error-message ]",
        "Can't take logarithm of -0.1.",
    ),
    (
        "carefully [ set res (sqrt (0 - 0.1)) ] [ set res error-message ]",
        "The square root of -0.1 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 99999.9995)) ] [ set res error-message ]",
        "Can't take logarithm of -100,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 99999.9995)) ] [ set res error-message ]",
        "The square root of -100,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 123456789.1234)) ] [ set res error-message ]",
        "Can't take logarithm of -123,456,789.123.",
    ),
    (
        "carefully [ set res (sqrt (0 - 123456789.1234)) ] [ set res error-message ]",
        "The square root of -123,456,789.123 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 4.99999999999e12)) ] [ set res error-message ]",
        "Can't take logarithm of -4,999,999,999,990.",
    ),
    (
        "carefully [ set res (sqrt (0 - 4.99999999999e12)) ] [ set res error-message ]",
        "The square root of -4,999,999,999,990 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 2e15)) ] [ set res error-message ]",
        "Can't take logarithm of -2,000,000,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 2e15)) ] [ set res error-message ]",
        "The square root of -2,000,000,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 3.7e15)) ] [ set res error-message ]",
        "Can't take logarithm of -3,700,000,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 3.7e15)) ] [ set res error-message ]",
        "The square root of -3,700,000,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1.1259e15)) ] [ set res error-message ]",
        "Can't take logarithm of -1,125,900,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1.1259e15)) ] [ set res error-message ]",
        "The square root of -1,125,900,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 6.606115254007317e21)) ] [ set res error-message ]",
        "Can't take logarithm of -6,606,115,254,007,317,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 6.606115254007317e21)) ] [ set res error-message ]",
        "The square root of -6,606,115,254,007,317,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 815674209009.1271)) ] [ set res error-message ]",
        "Can't take logarithm of -815,674,209,009.127.",
    ),
    (
        "carefully [ set res (sqrt (0 - 815674209009.1271)) ] [ set res error-message ]",
        "The square root of -815,674,209,009.127 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 68682852707.87216)) ] [ set res error-message ]",
        "Can't take logarithm of -68,682,852,707.872.",
    ),
    (
        "carefully [ set res (sqrt (0 - 68682852707.87216)) ] [ set res error-message ]",
        "The square root of -68,682,852,707.872 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 8563133084704.01)) ] [ set res error-message ]",
        "Can't take logarithm of -8,563,133,084,704.01.",
    ),
    (
        "carefully [ set res (sqrt (0 - 8563133084704.01)) ] [ set res error-message ]",
        "The square root of -8,563,133,084,704.01 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 949021045298.4822)) ] [ set res error-message ]",
        "Can't take logarithm of -949,021,045,298.482.",
    ),
    (
        "carefully [ set res (sqrt (0 - 949021045298.4822)) ] [ set res error-message ]",
        "The square root of -949,021,045,298.482 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 91.08104425755604)) ] [ set res error-message ]",
        "Can't take logarithm of -91.081.",
    ),
    (
        "carefully [ set res (sqrt (0 - 91.08104425755604)) ] [ set res error-message ]",
        "The square root of -91.081 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 4.346140200060765e17)) ] [ set res error-message ]",
        "Can't take logarithm of -434,614,020,006,076,480.",
    ),
    (
        "carefully [ set res (sqrt (0 - 4.346140200060765e17)) ] [ set res error-message ]",
        "The square root of -434,614,020,006,076,480 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 44.26821253402886)) ] [ set res error-message ]",
        "Can't take logarithm of -44.268.",
    ),
    (
        "carefully [ set res (sqrt (0 - 44.26821253402886)) ] [ set res error-message ]",
        "The square root of -44.268 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 61654706913.529076)) ] [ set res error-message ]",
        "Can't take logarithm of -61,654,706,913.529.",
    ),
    (
        "carefully [ set res (sqrt (0 - 61654706913.529076)) ] [ set res error-message ]",
        "The square root of -61,654,706,913.529 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 7580653.451014818)) ] [ set res error-message ]",
        "Can't take logarithm of -7,580,653.451.",
    ),
    (
        "carefully [ set res (sqrt (0 - 7580653.451014818)) ] [ set res error-message ]",
        "The square root of -7,580,653.451 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 3.5153412940999927e22)) ] [ set res error-message ]",
        "Can't take logarithm of -35,153,412,940,999,927,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 3.5153412940999927e22)) ] [ set res error-message ]",
        "The square root of -35,153,412,940,999,927,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 2436437911222.3438)) ] [ set res error-message ]",
        "Can't take logarithm of -2,436,437,911,222.344.",
    ),
    (
        "carefully [ set res (sqrt (0 - 2436437911222.3438)) ] [ set res error-message ]",
        "The square root of -2,436,437,911,222.344 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1.6473856214352448e24)) ] [ set res error-message ]",
        "Can't take logarithm of -1,647,385,621,435,244,800,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1.6473856214352448e24)) ] [ set res error-message ]",
        "The square root of -1,647,385,621,435,244,800,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 2.1402930929524273)) ] [ set res error-message ]",
        "Can't take logarithm of -2.14.",
    ),
    (
        "carefully [ set res (sqrt (0 - 2.1402930929524273)) ] [ set res error-message ]",
        "The square root of -2.14 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 97510356071.78827)) ] [ set res error-message ]",
        "Can't take logarithm of -97,510,356,071.788.",
    ),
    (
        "carefully [ set res (sqrt (0 - 97510356071.78827)) ] [ set res error-message ]",
        "The square root of -97,510,356,071.788 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 2885.1074424560607)) ] [ set res error-message ]",
        "Can't take logarithm of -2,885.107.",
    ),
    (
        "carefully [ set res (sqrt (0 - 2885.1074424560607)) ] [ set res error-message ]",
        "The square root of -2,885.107 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 9641143901957496.0)) ] [ set res error-message ]",
        "Can't take logarithm of -9,641,143,901,957,496.",
    ),
    (
        "carefully [ set res (sqrt (0 - 9641143901957496.0)) ] [ set res error-message ]",
        "The square root of -9,641,143,901,957,496 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 88516.69888931216)) ] [ set res error-message ]",
        "Can't take logarithm of -88,516.699.",
    ),
    (
        "carefully [ set res (sqrt (0 - 88516.69888931216)) ] [ set res error-message ]",
        "The square root of -88,516.699 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 3.822862309614582e16)) ] [ set res error-message ]",
        "Can't take logarithm of -38,228,623,096,145,824.",
    ),
    (
        "carefully [ set res (sqrt (0 - 3.822862309614582e16)) ] [ set res error-message ]",
        "The square root of -38,228,623,096,145,824 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 58530112198.372955)) ] [ set res error-message ]",
        "Can't take logarithm of -58,530,112,198.373.",
    ),
    (
        "carefully [ set res (sqrt (0 - 58530112198.372955)) ] [ set res error-message ]",
        "The square root of -58,530,112,198.373 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 6631571761094150.0)) ] [ set res error-message ]",
        "Can't take logarithm of -6,631,571,761,094,150.",
    ),
    (
        "carefully [ set res (sqrt (0 - 6631571761094150.0)) ] [ set res error-message ]",
        "The square root of -6,631,571,761,094,150 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 946878400979.1992)) ] [ set res error-message ]",
        "Can't take logarithm of -946,878,400,979.199.",
    ),
    (
        "carefully [ set res (sqrt (0 - 946878400979.1992)) ] [ set res error-message ]",
        "The square root of -946,878,400,979.199 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 2.7719113953342933e22)) ] [ set res error-message ]",
        "Can't take logarithm of -27,719,113,953,342,933,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 2.7719113953342933e22)) ] [ set res error-message ]",
        "The square root of -27,719,113,953,342,933,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 368910.008068481)) ] [ set res error-message ]",
        "Can't take logarithm of -368,910.008.",
    ),
    (
        "carefully [ set res (sqrt (0 - 368910.008068481)) ] [ set res error-message ]",
        "The square root of -368,910.008 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 473416040460470.6)) ] [ set res error-message ]",
        "Can't take logarithm of -473,416,040,460,470.6.",
    ),
    (
        "carefully [ set res (sqrt (0 - 473416040460470.6)) ] [ set res error-message ]",
        "The square root of -473,416,040,460,470.6 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 337430.74505497323)) ] [ set res error-message ]",
        "Can't take logarithm of -337,430.745.",
    ),
    (
        "carefully [ set res (sqrt (0 - 337430.74505497323)) ] [ set res error-message ]",
        "The square root of -337,430.745 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 37122319069.251625)) ] [ set res error-message ]",
        "Can't take logarithm of -37,122,319,069.252.",
    ),
    (
        "carefully [ set res (sqrt (0 - 37122319069.251625)) ] [ set res error-message ]",
        "The square root of -37,122,319,069.252 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 636381055490.2317)) ] [ set res error-message ]",
        "Can't take logarithm of -636,381,055,490.232.",
    ),
    (
        "carefully [ set res (sqrt (0 - 636381055490.2317)) ] [ set res error-message ]",
        "The square root of -636,381,055,490.232 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 4.041071754650787e19)) ] [ set res error-message ]",
        "Can't take logarithm of -40,410,717,546,507,870,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 4.041071754650787e19)) ] [ set res error-message ]",
        "The square root of -40,410,717,546,507,870,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 41981.62215699722)) ] [ set res error-message ]",
        "Can't take logarithm of -41,981.622.",
    ),
    (
        "carefully [ set res (sqrt (0 - 41981.62215699722)) ] [ set res error-message ]",
        "The square root of -41,981.622 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 5.326706679670351e20)) ] [ set res error-message ]",
        "Can't take logarithm of -532,670,667,967,035,100,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 5.326706679670351e20)) ] [ set res error-message ]",
        "The square root of -532,670,667,967,035,100,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 26629591.608864475)) ] [ set res error-message ]",
        "Can't take logarithm of -26,629,591.609.",
    ),
    (
        "carefully [ set res (sqrt (0 - 26629591.608864475)) ] [ set res error-message ]",
        "The square root of -26,629,591.609 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 734202220726.8184)) ] [ set res error-message ]",
        "Can't take logarithm of -734,202,220,726.818.",
    ),
    (
        "carefully [ set res (sqrt (0 - 734202220726.8184)) ] [ set res error-message ]",
        "The square root of -734,202,220,726.818 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 3.3056365234844085)) ] [ set res error-message ]",
        "Can't take logarithm of -3.306.",
    ),
    (
        "carefully [ set res (sqrt (0 - 3.3056365234844085)) ] [ set res error-message ]",
        "The square root of -3.306 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 9.542984290034734e21)) ] [ set res error-message ]",
        "Can't take logarithm of -9,542,984,290,034,734,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 9.542984290034734e21)) ] [ set res error-message ]",
        "The square root of -9,542,984,290,034,734,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 8.603928004493167)) ] [ set res error-message ]",
        "Can't take logarithm of -8.604.",
    ),
    (
        "carefully [ set res (sqrt (0 - 8.603928004493167)) ] [ set res error-message ]",
        "The square root of -8.604 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 5.9415935135606275e23)) ] [ set res error-message ]",
        "Can't take logarithm of -594,159,351,356,062,750,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 5.9415935135606275e23)) ] [ set res error-message ]",
        "The square root of -594,159,351,356,062,750,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 4295660282.576745)) ] [ set res error-message ]",
        "Can't take logarithm of -4,295,660,282.577.",
    ),
    (
        "carefully [ set res (sqrt (0 - 4295660282.576745)) ] [ set res error-message ]",
        "The square root of -4,295,660,282.577 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 8.571106859160256e24)) ] [ set res error-message ]",
        "Can't take logarithm of -8,571,106,859,160,256,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 8.571106859160256e24)) ] [ set res error-message ]",
        "The square root of -8,571,106,859,160,256,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 142.05440682904737)) ] [ set res error-message ]",
        "Can't take logarithm of -142.054.",
    ),
    (
        "carefully [ set res (sqrt (0 - 142.05440682904737)) ] [ set res error-message ]",
        "The square root of -142.054 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 6.613417279695116e16)) ] [ set res error-message ]",
        "Can't take logarithm of -66,134,172,796,951,160.",
    ),
    (
        "carefully [ set res (sqrt (0 - 6.613417279695116e16)) ] [ set res error-message ]",
        "The square root of -66,134,172,796,951,160 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 2071.185013663975)) ] [ set res error-message ]",
        "Can't take logarithm of -2,071.185.",
    ),
    (
        "carefully [ set res (sqrt (0 - 2071.185013663975)) ] [ set res error-message ]",
        "The square root of -2,071.185 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 9.366897876377691e24)) ] [ set res error-message ]",
        "Can't take logarithm of -9,366,897,876,377,691,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 9.366897876377691e24)) ] [ set res error-message ]",
        "The square root of -9,366,897,876,377,691,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 409943.63174771075)) ] [ set res error-message ]",
        "Can't take logarithm of -409,943.632.",
    ),
    (
        "carefully [ set res (sqrt (0 - 409943.63174771075)) ] [ set res error-message ]",
        "The square root of -409,943.632 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 9.034399827735992e18)) ] [ set res error-message ]",
        "Can't take logarithm of -9,034,399,827,735,992,300.",
    ),
    (
        "carefully [ set res (sqrt (0 - 9.034399827735992e18)) ] [ set res error-message ]",
        "The square root of -9,034,399,827,735,992,300 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 79.80427132290957)) ] [ set res error-message ]",
        "Can't take logarithm of -79.804.",
    ),
    (
        "carefully [ set res (sqrt (0 - 79.80427132290957)) ] [ set res error-message ]",
        "The square root of -79.804 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 6.307870341357458e21)) ] [ set res error-message ]",
        "Can't take logarithm of -6,307,870,341,357,458,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 6.307870341357458e21)) ] [ set res error-message ]",
        "The square root of -6,307,870,341,357,458,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 8.737248872688221)) ] [ set res error-message ]",
        "Can't take logarithm of -8.737.",
    ),
    (
        "carefully [ set res (sqrt (0 - 8.737248872688221)) ] [ set res error-message ]",
        "The square root of -8.737 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 4896790165545.058)) ] [ set res error-message ]",
        "Can't take logarithm of -4,896,790,165,545.058.",
    ),
    (
        "carefully [ set res (sqrt (0 - 4896790165545.058)) ] [ set res error-message ]",
        "The square root of -4,896,790,165,545.058 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 287635053.74391735)) ] [ set res error-message ]",
        "Can't take logarithm of -287,635,053.744.",
    ),
    (
        "carefully [ set res (sqrt (0 - 287635053.74391735)) ] [ set res error-message ]",
        "The square root of -287,635,053.744 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 649744784283361.9)) ] [ set res error-message ]",
        "Can't take logarithm of -649,744,784,283,361.9.",
    ),
    (
        "carefully [ set res (sqrt (0 - 649744784283361.9)) ] [ set res error-message ]",
        "The square root of -649,744,784,283,361.9 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 405963573963.26013)) ] [ set res error-message ]",
        "Can't take logarithm of -405,963,573,963.26.",
    ),
    (
        "carefully [ set res (sqrt (0 - 405963573963.26013)) ] [ set res error-message ]",
        "The square root of -405,963,573,963.26 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 5.90629633388415e19)) ] [ set res error-message ]",
        "Can't take logarithm of -59,062,963,338,841,500,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 5.90629633388415e19)) ] [ set res error-message ]",
        "The square root of -59,062,963,338,841,500,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 71736.92478621005)) ] [ set res error-message ]",
        "Can't take logarithm of -71,736.925.",
    ),
    (
        "carefully [ set res (sqrt (0 - 71736.92478621005)) ] [ set res error-message ]",
        "The square root of -71,736.925 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 2597299979544.8975)) ] [ set res error-message ]",
        "Can't take logarithm of -2,597,299,979,544.897.",
    ),
    (
        "carefully [ set res (sqrt (0 - 2597299979544.8975)) ] [ set res error-message ]",
        "The square root of -2,597,299,979,544.897 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 664125191673.4967)) ] [ set res error-message ]",
        "Can't take logarithm of -664,125,191,673.497.",
    ),
    (
        "carefully [ set res (sqrt (0 - 664125191673.4967)) ] [ set res error-message ]",
        "The square root of -664,125,191,673.497 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 7.202571286139876e25)) ] [ set res error-message ]",
        "Can't take logarithm of -72,025,712,861,398,760,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 7.202571286139876e25)) ] [ set res error-message ]",
        "The square root of -72,025,712,861,398,760,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 2.4537651798215463)) ] [ set res error-message ]",
        "Can't take logarithm of -2.454.",
    ),
    (
        "carefully [ set res (sqrt (0 - 2.4537651798215463)) ] [ set res error-message ]",
        "The square root of -2.454 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1.7286240896604355e22)) ] [ set res error-message ]",
        "Can't take logarithm of -17,286,240,896,604,355,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1.7286240896604355e22)) ] [ set res error-message ]",
        "The square root of -17,286,240,896,604,355,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 128643834692.2616)) ] [ set res error-message ]",
        "Can't take logarithm of -128,643,834,692.262.",
    ),
    (
        "carefully [ set res (sqrt (0 - 128643834692.2616)) ] [ set res error-message ]",
        "The square root of -128,643,834,692.262 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 6.345641986239671e18)) ] [ set res error-message ]",
        "Can't take logarithm of -6,345,641,986,239,671,300.",
    ),
    (
        "carefully [ set res (sqrt (0 - 6.345641986239671e18)) ] [ set res error-message ]",
        "The square root of -6,345,641,986,239,671,300 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 5100985.913415982)) ] [ set res error-message ]",
        "Can't take logarithm of -5,100,985.913.",
    ),
    (
        "carefully [ set res (sqrt (0 - 5100985.913415982)) ] [ set res error-message ]",
        "The square root of -5,100,985.913 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 231066117064.18167)) ] [ set res error-message ]",
        "Can't take logarithm of -231,066,117,064.182.",
    ),
    (
        "carefully [ set res (sqrt (0 - 231066117064.18167)) ] [ set res error-message ]",
        "The square root of -231,066,117,064.182 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 821497.9875401241)) ] [ set res error-message ]",
        "Can't take logarithm of -821,497.988.",
    ),
    (
        "carefully [ set res (sqrt (0 - 821497.9875401241)) ] [ set res error-message ]",
        "The square root of -821,497.988 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 854586353051319.0)) ] [ set res error-message ]",
        "Can't take logarithm of -854,586,353,051,319.",
    ),
    (
        "carefully [ set res (sqrt (0 - 854586353051319.0)) ] [ set res error-message ]",
        "The square root of -854,586,353,051,319 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 9831704375.03591)) ] [ set res error-message ]",
        "Can't take logarithm of -9,831,704,375.036.",
    ),
    (
        "carefully [ set res (sqrt (0 - 9831704375.03591)) ] [ set res error-message ]",
        "The square root of -9,831,704,375.036 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 9.548187063597089e23)) ] [ set res error-message ]",
        "Can't take logarithm of -954,818,706,359,708,900,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 9.548187063597089e23)) ] [ set res error-message ]",
        "The square root of -954,818,706,359,708,900,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1959675.4872753301)) ] [ set res error-message ]",
        "Can't take logarithm of -1,959,675.487.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1959675.4872753301)) ] [ set res error-message ]",
        "The square root of -1,959,675.487 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 435697864996.7969)) ] [ set res error-message ]",
        "Can't take logarithm of -435,697,864,996.797.",
    ),
    (
        "carefully [ set res (sqrt (0 - 435697864996.7969)) ] [ set res error-message ]",
        "The square root of -435,697,864,996.797 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 86026.05073048266)) ] [ set res error-message ]",
        "Can't take logarithm of -86,026.051.",
    ),
    (
        "carefully [ set res (sqrt (0 - 86026.05073048266)) ] [ set res error-message ]",
        "The square root of -86,026.051 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 2270821676242308.0)) ] [ set res error-message ]",
        "Can't take logarithm of -2,270,821,676,242,308.",
    ),
    (
        "carefully [ set res (sqrt (0 - 2270821676242308.0)) ] [ set res error-message ]",
        "The square root of -2,270,821,676,242,308 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 97840681.27719678)) ] [ set res error-message ]",
        "Can't take logarithm of -97,840,681.277.",
    ),
    (
        "carefully [ set res (sqrt (0 - 97840681.27719678)) ] [ set res error-message ]",
        "The square root of -97,840,681.277 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 9.641182090293101e20)) ] [ set res error-message ]",
        "Can't take logarithm of -964,118,209,029,310,100,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 9.641182090293101e20)) ] [ set res error-message ]",
        "The square root of -964,118,209,029,310,100,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 53113.820513063656)) ] [ set res error-message ]",
        "Can't take logarithm of -53,113.821.",
    ),
    (
        "carefully [ set res (sqrt (0 - 53113.820513063656)) ] [ set res error-message ]",
        "The square root of -53,113.821 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 523072743143219.2)) ] [ set res error-message ]",
        "Can't take logarithm of -523,072,743,143,219.2.",
    ),
    (
        "carefully [ set res (sqrt (0 - 523072743143219.2)) ] [ set res error-message ]",
        "The square root of -523,072,743,143,219.2 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 201304314.5783295)) ] [ set res error-message ]",
        "Can't take logarithm of -201,304,314.578.",
    ),
    (
        "carefully [ set res (sqrt (0 - 201304314.5783295)) ] [ set res error-message ]",
        "The square root of -201,304,314.578 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 9.638342951346683e25)) ] [ set res error-message ]",
        "Can't take logarithm of -96,383,429,513,466,830,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 9.638342951346683e25)) ] [ set res error-message ]",
        "The square root of -96,383,429,513,466,830,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 881.019040976695)) ] [ set res error-message ]",
        "Can't take logarithm of -881.019.",
    ),
    (
        "carefully [ set res (sqrt (0 - 881.019040976695)) ] [ set res error-message ]",
        "The square root of -881.019 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1.8022367464509466e18)) ] [ set res error-message ]",
        "Can't take logarithm of -1,802,236,746,450,946,560.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1.8022367464509466e18)) ] [ set res error-message ]",
        "The square root of -1,802,236,746,450,946,560 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 563660985.2598388)) ] [ set res error-message ]",
        "Can't take logarithm of -563,660,985.26.",
    ),
    (
        "carefully [ set res (sqrt (0 - 563660985.2598388)) ] [ set res error-message ]",
        "The square root of -563,660,985.26 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 8.806481260995719e21)) ] [ set res error-message ]",
        "Can't take logarithm of -8,806,481,260,995,719,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 8.806481260995719e21)) ] [ set res error-message ]",
        "The square root of -8,806,481,260,995,719,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1567979135172.0925)) ] [ set res error-message ]",
        "Can't take logarithm of -1,567,979,135,172.093.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1567979135172.0925)) ] [ set res error-message ]",
        "The square root of -1,567,979,135,172.093 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 797408282906.7776)) ] [ set res error-message ]",
        "Can't take logarithm of -797,408,282,906.778.",
    ),
    (
        "carefully [ set res (sqrt (0 - 797408282906.7776)) ] [ set res error-message ]",
        "The square root of -797,408,282,906.778 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 783674.8627955405)) ] [ set res error-message ]",
        "Can't take logarithm of -783,674.863.",
    ),
    (
        "carefully [ set res (sqrt (0 - 783674.8627955405)) ] [ set res error-message ]",
        "The square root of -783,674.863 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 6.033828976305023e18)) ] [ set res error-message ]",
        "Can't take logarithm of -6,033,828,976,305,023,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 6.033828976305023e18)) ] [ set res error-message ]",
        "The square root of -6,033,828,976,305,023,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 85170.92364811651)) ] [ set res error-message ]",
        "Can't take logarithm of -85,170.924.",
    ),
    (
        "carefully [ set res (sqrt (0 - 85170.92364811651)) ] [ set res error-message ]",
        "The square root of -85,170.924 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 7.927727258418571e19)) ] [ set res error-message ]",
        "Can't take logarithm of -79,277,272,584,185,710,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 7.927727258418571e19)) ] [ set res error-message ]",
        "The square root of -79,277,272,584,185,710,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 961196.8841477692)) ] [ set res error-message ]",
        "Can't take logarithm of -961,196.884.",
    ),
    (
        "carefully [ set res (sqrt (0 - 961196.8841477692)) ] [ set res error-message ]",
        "The square root of -961,196.884 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 68472293437.11171)) ] [ set res error-message ]",
        "Can't take logarithm of -68,472,293,437.112.",
    ),
    (
        "carefully [ set res (sqrt (0 - 68472293437.11171)) ] [ set res error-message ]",
        "The square root of -68,472,293,437.112 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 5268734610996.529)) ] [ set res error-message ]",
        "Can't take logarithm of -5,268,734,610,996.529.",
    ),
    (
        "carefully [ set res (sqrt (0 - 5268734610996.529)) ] [ set res error-message ]",
        "The square root of -5,268,734,610,996.529 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 3.256230592229547e18)) ] [ set res error-message ]",
        "Can't take logarithm of -3,256,230,592,229,547,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 3.256230592229547e18)) ] [ set res error-message ]",
        "The square root of -3,256,230,592,229,547,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 516645089.9835218)) ] [ set res error-message ]",
        "Can't take logarithm of -516,645,089.984.",
    ),
    (
        "carefully [ set res (sqrt (0 - 516645089.9835218)) ] [ set res error-message ]",
        "The square root of -516,645,089.984 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 6.826932497790032e21)) ] [ set res error-message ]",
        "Can't take logarithm of -6,826,932,497,790,032,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 6.826932497790032e21)) ] [ set res error-message ]",
        "The square root of -6,826,932,497,790,032,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 41309605722.49299)) ] [ set res error-message ]",
        "Can't take logarithm of -41,309,605,722.493.",
    ),
    (
        "carefully [ set res (sqrt (0 - 41309605722.49299)) ] [ set res error-message ]",
        "The square root of -41,309,605,722.493 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 4.110236515406118e23)) ] [ set res error-message ]",
        "Can't take logarithm of -411,023,651,540,611,800,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 4.110236515406118e23)) ] [ set res error-message ]",
        "The square root of -411,023,651,540,611,800,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 415.04063628688385)) ] [ set res error-message ]",
        "Can't take logarithm of -415.041.",
    ),
    (
        "carefully [ set res (sqrt (0 - 415.04063628688385)) ] [ set res error-message ]",
        "The square root of -415.041 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 8.829201272150451e24)) ] [ set res error-message ]",
        "Can't take logarithm of -8,829,201,272,150,451,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 8.829201272150451e24)) ] [ set res error-message ]",
        "The square root of -8,829,201,272,150,451,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 978509.9694717468)) ] [ set res error-message ]",
        "Can't take logarithm of -978,509.969.",
    ),
    (
        "carefully [ set res (sqrt (0 - 978509.9694717468)) ] [ set res error-message ]",
        "The square root of -978,509.969 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 5663254874026208.0)) ] [ set res error-message ]",
        "Can't take logarithm of -5,663,254,874,026,208.",
    ),
    (
        "carefully [ set res (sqrt (0 - 5663254874026208.0)) ] [ set res error-message ]",
        "The square root of -5,663,254,874,026,208 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 278787.8778052199)) ] [ set res error-message ]",
        "Can't take logarithm of -278,787.878.",
    ),
    (
        "carefully [ set res (sqrt (0 - 278787.8778052199)) ] [ set res error-message ]",
        "The square root of -278,787.878 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 9.436435220276513e25)) ] [ set res error-message ]",
        "Can't take logarithm of -94,364,352,202,765,130,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 9.436435220276513e25)) ] [ set res error-message ]",
        "The square root of -94,364,352,202,765,130,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 35.45723782649861)) ] [ set res error-message ]",
        "Can't take logarithm of -35.457.",
    ),
    (
        "carefully [ set res (sqrt (0 - 35.45723782649861)) ] [ set res error-message ]",
        "The square root of -35.457 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 7.477178283316824e23)) ] [ set res error-message ]",
        "Can't take logarithm of -747,717,828,331,682,400,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 7.477178283316824e23)) ] [ set res error-message ]",
        "The square root of -747,717,828,331,682,400,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 2546440791718.841)) ] [ set res error-message ]",
        "Can't take logarithm of -2,546,440,791,718.841.",
    ),
    (
        "carefully [ set res (sqrt (0 - 2546440791718.841)) ] [ set res error-message ]",
        "The square root of -2,546,440,791,718.841 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 9.426023335960564e23)) ] [ set res error-message ]",
        "Can't take logarithm of -942,602,333,596,056,400,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 9.426023335960564e23)) ] [ set res error-message ]",
        "The square root of -942,602,333,596,056,400,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 372399485.56842935)) ] [ set res error-message ]",
        "Can't take logarithm of -372,399,485.568.",
    ),
    (
        "carefully [ set res (sqrt (0 - 372399485.56842935)) ] [ set res error-message ]",
        "The square root of -372,399,485.568 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 7.972342713208148e18)) ] [ set res error-message ]",
        "Can't take logarithm of -7,972,342,713,208,148,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 7.972342713208148e18)) ] [ set res error-message ]",
        "The square root of -7,972,342,713,208,148,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 7.483730271191533)) ] [ set res error-message ]",
        "Can't take logarithm of -7.484.",
    ),
    (
        "carefully [ set res (sqrt (0 - 7.483730271191533)) ] [ set res error-message ]",
        "The square root of -7.484 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 2.7603897112623423e24)) ] [ set res error-message ]",
        "Can't take logarithm of -2,760,389,711,262,342,300,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 2.7603897112623423e24)) ] [ set res error-message ]",
        "The square root of -2,760,389,711,262,342,300,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 661.6646370672088)) ] [ set res error-message ]",
        "Can't take logarithm of -661.665.",
    ),
    (
        "carefully [ set res (sqrt (0 - 661.6646370672088)) ] [ set res error-message ]",
        "The square root of -661.665 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 2971343478791224.0)) ] [ set res error-message ]",
        "Can't take logarithm of -2,971,343,478,791,224.",
    ),
    (
        "carefully [ set res (sqrt (0 - 2971343478791224.0)) ] [ set res error-message ]",
        "The square root of -2,971,343,478,791,224 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 6.677786458031543)) ] [ set res error-message ]",
        "Can't take logarithm of -6.678.",
    ),
    (
        "carefully [ set res (sqrt (0 - 6.677786458031543)) ] [ set res error-message ]",
        "The square root of -6.678 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 9.87821553829513e17)) ] [ set res error-message ]",
        "Can't take logarithm of -987,821,553,829,512,960.",
    ),
    (
        "carefully [ set res (sqrt (0 - 9.87821553829513e17)) ] [ set res error-message ]",
        "The square root of -987,821,553,829,512,960 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 249.17093402690216)) ] [ set res error-message ]",
        "Can't take logarithm of -249.171.",
    ),
    (
        "carefully [ set res (sqrt (0 - 249.17093402690216)) ] [ set res error-message ]",
        "The square root of -249.171 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1997459507406931.5)) ] [ set res error-message ]",
        "Can't take logarithm of -1,997,459,507,406,931.5.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1997459507406931.5)) ] [ set res error-message ]",
        "The square root of -1,997,459,507,406,931.5 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 534395680.3830272)) ] [ set res error-message ]",
        "Can't take logarithm of -534,395,680.383.",
    ),
    (
        "carefully [ set res (sqrt (0 - 534395680.3830272)) ] [ set res error-message ]",
        "The square root of -534,395,680.383 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 1.320917954589485e24)) ] [ set res error-message ]",
        "Can't take logarithm of -1,320,917,954,589,485,000,000,000.",
    ),
    (
        "carefully [ set res (sqrt (0 - 1.320917954589485e24)) ] [ set res error-message ]",
        "The square root of -1,320,917,954,589,485,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 41598985301.15855)) ] [ set res error-message ]",
        "Can't take logarithm of -41,598,985,301.159.",
    ),
    (
        "carefully [ set res (sqrt (0 - 41598985301.15855)) ] [ set res error-message ]",
        "The square root of -41,598,985,301.159 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 6.506145556627161e16)) ] [ set res error-message ]",
        "Can't take logarithm of -65,061,455,566,271,608.",
    ),
    (
        "carefully [ set res (sqrt (0 - 6.506145556627161e16)) ] [ set res error-message ]",
        "The square root of -65,061,455,566,271,608 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln (0 - 314061.76869730424)) ] [ set res error-message ]",
        "Can't take logarithm of -314,061.769.",
    ),
    (
        "carefully [ set res (sqrt (0 - 314061.76869730424)) ] [ set res error-message ]",
        "The square root of -314,061.769 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln -10062918795531.439) ] [ set res error-message ]",
        "Can't take logarithm of -10,062,918,795,531.44.",
    ),
    (
        "carefully [ set res (sqrt -2.8823037615171174E17) ] [ set res error-message ]",
        "The square root of -288,230,376,151,711,740 is an imaginary number.",
    ),
    (
        "carefully [ set res (ln -12345678901234.567) ] [ set res error-message ]",
        "Can't take logarithm of -12,345,678,901,234.566.",
    ),
    (
        "carefully [ set res (log 2 -10062918795531.439) ] [ set res error-message ]",
        "-10,062,918,795,531.44 isn't a valid base for a logarithm.",
    ),
    (
        "carefully [ set res (log -10062918795531.439 2) ] [ set res error-message ]",
        "Can't take logarithm of -10,062,918,795,531.44.",
    ),
    (
        "carefully [ set res (sqrt -1.0E13) ] [ set res error-message ]",
        "The square root of -10,000,000,000,000 is an imaginary number.",
    ),
    (
        "carefully [ set res (sqrt -9999999999999.9) ] [ set res error-message ]",
        "The square root of -9,999,999,999,999.9 is an imaginary number.",
    ),
];

#[test]
fn the_numbers_in_the_messages_are_netlogos() {
    let mut m = blank(CODE);
    m.run("setup").unwrap();
    all_errors(&mut m, LOGS);
    all_errors(&mut m, BIG);
}
