//! Warnings: code NetLogo compiles and runs that is still likely a mistake, shown beside the
//! compile errors ([`crate::diagnostics`]): a breed standing in for NetLogo's own
//! patches or observer ([`logos_syntax::stand_in`]).

use std::ops::Range;

use logos_syntax::stand_in::{stand_in, stand_in_warning};
use logos_syntax::{SyntaxKind, lex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// Byte range in the source: the breed's name in its declaration.
    pub range: Range<usize>,
    pub message: String,
}

/// The warnings for `source`, in order.
pub fn warnings(source: &str) -> Vec<Warning> {
    let (tokens, _) = lex(source);
    let tokens: Vec<_> = tokens
        .into_iter()
        .filter(|t| !matches!(t.kind, SyntaxKind::WHITESPACE | SyntaxKind::COMMENT))
        .collect();
    let word = |i: usize| -> Option<String> {
        let t = tokens.get(i)?;
        (t.kind == SyntaxKind::IDENT).then(|| source[t.span.clone()].to_ascii_lowercase())
    };
    let mut out = Vec::new();
    let mut in_procedure = false;
    for i in 0..tokens.len() {
        match word(i).as_deref() {
            Some("to" | "to-report") => in_procedure = true,
            Some("end") => in_procedure = false,
            Some("breed")
                if !in_procedure
                    && tokens.get(i + 1).map(|t| t.kind) == Some(SyntaxKind::L_BRACKET) =>
            {
                // `breed [ plural singular ]`: either name may say what it stands for.
                let names: Vec<_> = tokens[i + 2..]
                    .iter()
                    .take_while(|t| t.kind == SyntaxKind::IDENT)
                    .take(2)
                    .collect();
                let Some(plural) = names.first() else {
                    continue;
                };
                if let Some(s) = names.iter().find_map(|t| stand_in(&source[t.span.clone()])) {
                    let breed = &source[plural.span.clone()];
                    out.push(Warning {
                        range: plural.span.clone(),
                        message: stand_in_warning(breed, s),
                    });
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breeds_standing_in_for_the_patches_or_the_observer() {
        let source = "breed [ homesteads homestead ]\n\
                      breed [ patches-2 patch ]  ; breed [ observer observer-2 ]\n\
                      BREED [observer observer-2]\n\
                      to go ask homesteads [ set breed homesteads ] end\n";
        let w = warnings(source);
        assert_eq!(w.len(), 2, "{w:?}");
        assert_eq!(&source[w[0].range.clone()], "patches-2");
        assert!(
            w[0].message.contains("NetLogo's own patches"),
            "{}",
            w[0].message
        );
        assert!(w[0].message.contains("`patches-2-own` to `patches-own`"));
        assert_eq!(&source[w[1].range.clone()], "observer");
        assert!(w[1].message.contains("globals"), "{}", w[1].message);
    }
}
