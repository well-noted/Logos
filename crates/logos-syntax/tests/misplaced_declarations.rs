//! A declaration after a procedure is an error at its keyword. The messages and spans were
//! recorded from NetLogo 7.0.4 by opening one small model for each case, in the code tab and in an
//! included file (the same text, the same message; only its behavior was observed):
//!
//! - `globals`, `extensions`, `__includes`, `turtles-own`, `patches-own`, `links-own`,
//!   `directed-link-breed`, `undirected-link-breed` and any `<breed>-own` (declared or not): `Keyword
//!   <NAME> cannot be used in this context.`, with the name as written, in capitals, at the
//!   keyword, whether or not a bracket follows it, whether the procedure has an `end` or not, and
//!   after a comment or between procedures;
//! - a plain `breed`: `TO or TO-REPORT expected`, at the keyword.
//!
//! The same declarations before the first procedure are fine.

use logos_syntax::parse;

/// The errors of a source, as (message, the text the error points at).
fn errors(src: &str) -> Vec<(String, String)> {
    parse(src)
        .errors
        .into_iter()
        .map(|e| (e.message.to_string(), src[e.span].to_owned()))
        .collect()
}

fn first(src: &str) -> (String, String) {
    errors(src).into_iter().next().unwrap_or_default()
}

const PROC: &str = "to foo\n  print 1\nend\n";

fn keyword_error(name: &str) -> (String, String) {
    (
        format!(
            "Keyword {} cannot be used in this context.",
            name.to_uppercase()
        ),
        name.to_owned(),
    )
}

#[test]
fn a_declaration_after_a_procedure_is_refused_at_its_keyword() {
    for (keyword, line) in [
        ("globals", "globals [ x ]"),
        ("extensions", "extensions [ csv ]"),
        ("__includes", "__includes [ \"other.nls\" ]"),
        ("turtles-own", "turtles-own [ a ]"),
        ("patches-own", "patches-own [ b ]"),
        ("links-own", "links-own [ c ]"),
        (
            "directed-link-breed",
            "directed-link-breed [ dlinks dlink ]",
        ),
        (
            "undirected-link-breed",
            "undirected-link-breed [ ulinks ulink ]",
        ),
        ("wolves-own", "wolves-own [ w ]"),
        ("zebras-own", "zebras-own [ x ]"),
    ] {
        // In the code tab, and the same text as an included file.
        for src in [
            format!("{PROC}{line}\n"),
            format!("breed [ wolves wolf ]\n{PROC}{line}\n"),
        ] {
            assert_eq!(first(&src), keyword_error(keyword), "{src}");
        }
    }
}

#[test]
fn a_plain_breed_after_a_procedure_wants_a_procedure() {
    for line in ["breed [ wolves wolf ]", "breed [ wolves ]", "breed"] {
        assert_eq!(
            first(&format!("{PROC}{line}\n")),
            ("TO or TO-REPORT expected".to_owned(), "breed".to_owned()),
            "{line}"
        );
    }
    // After a second procedure, too.
    let src = format!("{PROC}to bar\n  print 2\nend\nbreed [ wolves wolf ]\n");
    assert_eq!(first(&src).0, "TO or TO-REPORT expected");
}

#[test]
fn the_keyword_is_the_error_in_every_place_a_procedure_can_come_before_it() {
    // After a reporter, after a comment, in capitals, without a bracket, and with a procedure
    // that has no `end`.
    for src in [
        "to-report foo\n  report 1\nend\nglobals [ x ]\n".to_owned(),
        format!("{PROC}; hi\nglobals [ x ]\n"),
        format!("{PROC}GLOBALS [ x ]\n"),
        format!("{PROC}globals\n"),
        format!("{PROC}globals x\n"),
        "to foo\n  print 1\nglobals [ x ]\n".to_owned(),
        format!("{PROC}globals [ x ]\nto bar\n  print 2\nend\n"),
        format!("{PROC}globals [ x ]\nturtles-own [ a ]\n"),
    ] {
        let (message, at) = first(&src);
        assert_eq!(
            message, "Keyword GLOBALS cannot be used in this context.",
            "{src}"
        );
        assert_eq!(at.to_ascii_lowercase(), "globals", "{src}");
    }
    // A declaration inside the body of a procedure.
    let (message, at) = first("to foo\n  print 1\n  globals [ x ]\nend\n");
    assert_eq!(message, "Keyword GLOBALS cannot be used in this context.");
    assert_eq!(at, "globals");
}

#[test]
fn the_spans_are_the_keywords_where_netlogo_puts_them() {
    // Recorded: the keyword's offsets in the file's own text.
    let src = format!("{PROC}globals [ x ]\n");
    let e = &parse(&src).errors[0];
    assert_eq!((e.span.start, e.span.end), (21, 28));
    let src = format!("{PROC}; hi\nglobals [ x ]\n");
    let e = &parse(&src).errors[0];
    assert_eq!((e.span.start, e.span.end), (26, 33));
    let src = format!("breed [ wolves wolf ]\n{PROC}wolves-own [ w ]\n");
    let e = &parse(&src).errors[0];
    assert_eq!((e.span.start, e.span.end), (43, 53));
}

#[test]
fn the_same_declarations_before_the_first_procedure_are_fine() {
    let src = format!(
        "extensions [ csv ]\nbreed [ wolves wolf ]\ndirected-link-breed [ dlinks dlink ]\nundirected-link-breed [ ulinks ulink ]\nglobals [ x ]\nturtles-own [ a ]\npatches-own [ b ]\nlinks-own [ c ]\nwolves-own [ w ]\n{PROC}"
    );
    assert!(errors(&src).is_empty(), "{:?}", errors(&src));
    // And a source of procedures only, or with nothing after them.
    assert!(errors(PROC).is_empty());
}
