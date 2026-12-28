//! The rain in the model: the generated `rain.nls` and the code edit that includes it.
//!
//! The fetched rain (`data/series/rain-monthly.csv`) is a series layer named `rain` in the
//! model's `logos.toml`. The generated `rain.nls` reads the file itself with plain NetLogo
//! (`file-open`, `file-read-line`; no extension, so NetLogo 7.0.4 and the native engine both run it
//! and give the same numbers), by the rules of logos-geo `place::yearvalue` (the reader of the
//! `landscape:series-total` primitive). It gives the model readable names for it:
//! `logos-rain-of-year`, `logos-set-rain` (sets the patch variable `rain` to a year's rain, mm per
//! year), `logos-rain-first-year`, `logos-rain-last-year` and `logos-rain-series`. A year with a
//! month not recorded is an error that names the month: the rain is never silently zero.
//! Reading draws no random numbers.

use crate::behavior::{add_nls_include, ensure_breed_and_own};

pub const NLS_FILE: &str = "rain.nls";
/// The layer's name in `logos.toml`.
pub const LAYER: &str = "rain";
/// The patch variable the rain fills.
pub const PATCH_VAR: &str = "rain";

/// The generated NetLogo file.
pub fn generate_nls() -> String {
    include_str!("rain.nls.txt").to_string()
}

/// Adds `__includes [ "rain.nls" ]` and the patch variable `rain` to `code`; code that has them is
/// returned as it is. No extension: `rain.nls` is plain NetLogo, so the model runs on NetLogo
/// 7.0.4 and on the native engine.
pub fn include_in_code(code: &str) -> String {
    let with_include = add_nls_include(code, NLS_FILE);
    ensure_breed_and_own(&with_include, "patches", "patch", &[PATCH_VAR])
}

/// The line setup gets so `rain` is not 0 until the author calls a reporter: every patch takes the series' last year.
const SETUP_CALL: &str = "logos-set-rain logos-rain-last-year";
const SETUP_COMMENT: &str = "; Written by Logos: every patch gets the rain of this year, one value for the whole place (the series is for the area, not a map). Change the year here; go follows the years (see logos-set-rain-for-tick).";

/// The line `go` gets so the rain follows the series: each tick takes the next year, and the first year again after the last.
const GO_CALL: &str = "logos-set-rain-for-tick";
const GO_COMMENT: &str = "; Written by Logos: each tick the rain takes the next year of the series, so the monitor and the plot show the years. Delete this line to keep one year.";

fn code_part(l: &str) -> String {
    l.split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

/// Puts `call` (with its comment) in procedure `to <name>`, before the first line that starts with one of `before` (else at its
/// end). `None` when the procedure is missing; the flag is true when it already holds `marker`.
fn insert_call(
    code: &str,
    name: &str,
    before: &[&str],
    marker: &str,
    call: &str,
    comment: &str,
) -> Option<(String, bool)> {
    let lines: Vec<&str> = code.lines().collect();
    let start = lines.iter().position(|l| {
        let c = code_part(l);
        c == format!("to {name}") || c.starts_with(&format!("to {name} "))
    })?;
    let end = (start + 1..lines.len()).find(|&i| code_part(lines[i]) == "end")?;
    if lines[start + 1..end]
        .iter()
        .any(|l| code_part(l).contains(marker))
    {
        return Some((code.to_string(), true));
    }
    let at = lines[start + 1..end]
        .iter()
        .position(|l| {
            let c = code_part(l);
            before
                .iter()
                .any(|b| c == *b || c.starts_with(&format!("{b} ")))
        })
        .map_or(end, |i| start + 1 + i);
    let indent: String = lines
        .get(start + 1)
        .map(|l| l.chars().take_while(|c| c.is_whitespace()).collect())
        .filter(|i: &String| !i.is_empty())
        .unwrap_or_else(|| "  ".to_string());
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    out.insert(at, format!("{indent}{call} {comment}"));
    let mut text = out.join("\n");
    if code.ends_with('\n') {
        text.push('\n');
    }
    Some((text, false))
}

/// Calls `logos-set-rain` in `to setup` (before `reset-ticks`, else at its end) so the patch variable `rain` holds a year's rain once
/// setup has run, and `logos-set-rain-for-tick` in `to go` (before `tick`) so the rain follows the series' years as the model runs.
/// Code that already calls them is returned as it is; code with no `setup` is returned as it is. The flag says whether setup calls it.
pub fn call_in_setup(code: &str) -> (String, bool) {
    let Some((with_setup, _)) = insert_call(
        code,
        "setup",
        &["reset-ticks"],
        "logos-set-rain",
        SETUP_CALL,
        SETUP_COMMENT,
    ) else {
        return (code.to_string(), false);
    };
    let with_go = insert_call(
        &with_setup,
        "go",
        &["tick", "tick-advance"],
        "logos-set-rain",
        GO_CALL,
        GO_COMMENT,
    )
    .map_or(with_setup, |(c, _)| c);
    (with_go, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_gets_the_rain_call_once_before_reset_ticks() {
        let (c, yes) = call_in_setup("to setup\n  clear-all\n  reset-ticks\nend\n");
        assert!(yes);
        assert!(
            c.contains("  clear-all\n  logos-set-rain logos-rain-last-year ;"),
            "{c}"
        );
        assert!(c.find("logos-set-rain").unwrap() < c.find("reset-ticks").unwrap());
        assert_eq!(call_in_setup(&c).0, c);
        let (none, no) = call_in_setup("to go\n  tick\nend\n");
        assert!(!no && none == "to go\n  tick\nend\n");
    }

    #[test]
    fn the_include_is_added_once() {
        let once = include_in_code("to setup\n  clear-all\nend\n");
        assert!(!once.contains("extensions"), "{once}");
        assert!(once.contains("__includes [ \"rain.nls\" ]"), "{once}");
        assert!(once.contains("patches-own"), "{once}");
        assert_eq!(include_in_code(&once), once);
    }

    #[test]
    fn an_extension_line_is_left_as_it_is() {
        let out = include_in_code("extensions [ csv ]\nto setup\nend\n");
        assert!(out.contains("extensions [ csv ]\n"), "{out}");
        assert!(!out.contains("landscape"), "{out}");
    }

    #[test]
    fn the_generated_file_uses_no_extension() {
        let nls = generate_nls();
        assert!(
            !nls.contains("landscape:") && !nls.contains("gis:"),
            "{nls}"
        );
    }
}
