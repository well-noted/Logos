//! The Interface tab's background, chosen per model: a comment line in the model's code,
//! `; @interface-background #rrggbb` (the alternate spelling `; @logos:background` is also read).
//! It travels in the `.nlogox` (the code is part of the file), NetLogo keeps and ignores it, and
//! it needs no file beside the model. The first valid line
//! counts. Setting a color changes that line in place or adds one at the end of the code;
//! clearing removes every such line.

/// The tag, as written after the semicolon. The background is written with this spelling.
pub const TAG: &str = "@interface-background";

/// The alternate spelling: still read (and replaced by [`TAG`] when the color is set), never
/// written.
pub const LEGACY_TAG: &str = "@logos:background";

/// The color a line declares (`#rrggbb`, lower case), or `None` when the line isn't a
/// background declaration or its color isn't a six-digit hex color.
fn declared(line: &str) -> Option<Option<String>> {
    let t = line.trim_start();
    if !t.starts_with(';') {
        return None;
    }
    let after_semicolon = t.trim_start_matches(';').trim_start();
    let rest = after_semicolon
        .strip_prefix(TAG)
        .or_else(|| after_semicolon.strip_prefix(LEGACY_TAG))?;
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    Some(valid(rest.trim()))
}

/// `#rrggbb` in lower case, for a six-digit hex color with its `#`.
pub fn valid(color: &str) -> Option<String> {
    let hex = color.strip_prefix('#')?;
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| format!("#{}", hex.to_ascii_lowercase()))
}

/// The background the code declares: the first line with a valid color.
pub fn parse(code: &str) -> Option<String> {
    code.lines().find_map(|l| declared(l).flatten())
}

/// The code with its background declarations taken out (every line that carries the tag, valid
/// or not), for telling whether the code NetLogo compiles changed.
pub fn strip(code: &str) -> String {
    if !code.lines().any(|l| declared(l).is_some()) {
        return code.to_owned();
    }
    code.split_inclusive('\n')
        .filter(|l| declared(l).is_none())
        .collect()
}

/// The code with its background set to `color` (`#rrggbb`), or with the declarations removed
/// for `None`. Setting changes the first declaration in place and drops any others; without
/// one, a line goes at the end of the code. `Err` for a color that isn't `#rrggbb`.
pub fn set(code: &str, color: Option<&str>) -> Result<String, String> {
    let eol = if code.contains("\r\n") { "\r\n" } else { "\n" };
    let Some(color) = color else {
        let out = strip(code);
        // A declaration that was the last line takes the blank line setting it added along.
        if code.lines().last().is_some_and(|l| declared(l).is_some()) {
            let kept = out.trim_end();
            return Ok(if kept.is_empty() {
                String::new()
            } else {
                format!("{kept}{eol}")
            });
        }
        return Ok(out);
    };
    let color = valid(color).ok_or_else(|| format!("{color} isn't a color; use #rrggbb"))?;
    let line = format!("; {TAG} {color}");
    let mut out = String::with_capacity(code.len() + line.len() + 2);
    let mut placed = false;
    for l in code.split_inclusive('\n') {
        if declared(l).is_none() {
            out.push_str(l);
        } else if !placed {
            placed = true;
            let ending = &l[l.trim_end_matches(['\r', '\n']).len()..];
            out.push_str(&line);
            out.push_str(ending);
        }
    }
    if !placed {
        if !out.is_empty() {
            if !out.ends_with('\n') {
                out.push_str(eol);
            }
            // A blank line apart from the code above.
            if !out.ends_with("\n\n") && !out.ends_with("\r\n\r\n") {
                out.push_str(eol);
            }
        }
        out.push_str(&line);
        out.push_str(eol);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_first_valid_line() {
        assert_eq!(parse("to go\nend\n"), None);
        assert_eq!(
            parse("; @interface-background #FFEEDD\nto go\nend\n"),
            Some("#ffeedd".into())
        );
        assert_eq!(
            parse(";; @interface-background  #102030  \n"),
            Some("#102030".into())
        );
        // Not valid: skipped, and a later valid one counts.
        assert_eq!(
            parse(
                "; @interface-background red\n; @interface-background #abc\n; @interface-background #0a0b0c\n"
            ),
            Some("#0a0b0c".into())
        );
        // Another tag, or a line that is code, doesn't count.
        assert_eq!(parse("; @interface-backgrounds #000000\n"), None);
        assert_eq!(parse("show \"; @interface-background #000000\"\n"), None);
        assert_eq!(parse("to go ; @interface-background #000000\nend\n"), None);
    }

    #[test]
    fn setting_adds_a_line_at_the_end_and_clearing_takes_it_off() {
        let code = "to go\n  tick\nend\n";
        let set1 = set(code, Some("#E0F0FF")).unwrap();
        assert_eq!(
            set1,
            "to go\n  tick\nend\n\n; @interface-background #e0f0ff\n"
        );
        assert_eq!(parse(&set1), Some("#e0f0ff".into()));
        // Changing it changes the line in place.
        let set2 = set(&set1, Some("#102030")).unwrap();
        assert_eq!(
            set2,
            "to go\n  tick\nend\n\n; @interface-background #102030\n"
        );
        // Clearing gives the code back as it was, blank line and all.
        assert_eq!(set(&set2, None).unwrap(), code);
        assert_eq!(strip(&set2), "to go\n  tick\nend\n\n");
        assert_eq!(parse(&set(&set2, None).unwrap()), None);
    }

    #[test]
    fn keeps_the_codes_line_endings_and_a_missing_final_one() {
        let crlf = set("to go\r\nend\r\n", Some("#ffffff")).unwrap();
        assert_eq!(
            crlf,
            "to go\r\nend\r\n\r\n; @interface-background #ffffff\r\n"
        );
        let none = set("to go\nend", Some("#ffffff")).unwrap();
        assert_eq!(none, "to go\nend\n\n; @interface-background #ffffff\n");
        assert_eq!(
            set("", Some("#ffffff")).unwrap(),
            "; @interface-background #ffffff\n"
        );
        // A replaced line keeps its own ending, and duplicates go.
        let two = "; @interface-background #111111\r\nto go\r\nend\r\n; @interface-background #222222\r\n";
        assert_eq!(
            set(two, Some("#333333")).unwrap(),
            "; @interface-background #333333\r\nto go\r\nend\r\n"
        );
    }

    #[test]
    fn refuses_what_is_not_a_color() {
        for bad in ["red", "#fff", "#12345g", "123456", "#1234567", ""] {
            assert!(set("to go\nend\n", Some(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn strip_leaves_other_code_alone() {
        let code = "; a comment\nto go\n  tick ; @interface-background #000000\nend\n";
        assert_eq!(strip(code), code);
        assert_eq!(strip("; @interface-background nope\nx\n"), "x\n");
    }
}

#[cfg(test)]
mod legacy_spelling {
    use super::*;

    #[test]
    fn the_older_tag_is_read_and_the_neutral_one_is_written() {
        assert_eq!(
            parse("; @logos:background #FFEEDD\nto go\nend\n").as_deref(),
            Some("#ffeedd")
        );
        assert_eq!(
            parse("; @interface-background #FFEEDD\n").as_deref(),
            Some("#ffeedd")
        );
        assert_eq!(strip("; @logos:background #123456\nx\n"), "x\n");
        // Changing the color replaces a line in the alternate spelling with the [`TAG`] spelling.
        assert_eq!(
            set("; @logos:background #111111\nto go\n", Some("#222222")).unwrap(),
            "; @interface-background #222222\nto go\n"
        );
        assert_eq!(parse("; @logos:backgrounds #000000\n"), None);
    }
}
