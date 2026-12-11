//! Compiling a piece of NetLogo code written in a widget (a plot's or a pen's setup and update
//! commands) against the model's code, so the editor can show a compile error at the field.
//!
//! The piece goes into a throwaway procedure after the model's code and the whole text goes to
//! the engine's check, which is what opening the model does. NetLogo compiles plot code as
//! observer commands; a procedure body also accepts turtle, patch and link commands, so a
//! command only those contexts have is not refused here.

use logos_protocol::ModelError;
use serde::Serialize;

/// What the check found: nothing, or the first problem with where it is in the piece.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnippetCheck {
    pub ok: bool,
    pub message: Option<String>,
    /// UTF-16 offsets into the piece; the whole piece when the error is elsewhere.
    pub start: usize,
    pub end: usize,
    /// The error is in the model's own code, not in the piece.
    pub in_model: bool,
}

const HEAD: &str = "\n\nto __logos-snippet\n";
const TAIL: &str = "\nend\n";

/// The model's code with the piece after it, and the UTF-16 offset where the piece starts.
pub fn source_with(code: &str, snippet: &str) -> (String, usize) {
    let prefix = format!("{code}{HEAD}");
    let at = prefix.encode_utf16().count();
    (format!("{prefix}{snippet}{TAIL}"), at)
}

/// Reads the engine's answer for a piece that started at `at` and has `len` UTF-16 units.
pub fn read_errors(errors: &[ModelError], at: usize, len: usize) -> SnippetCheck {
    let Some(e) = errors.first() else {
        return SnippetCheck {
            ok: true,
            message: None,
            start: 0,
            end: 0,
            in_model: false,
        };
    };
    let (start, end) = (e.span.start as usize, e.span.end as usize);
    if e.span.file.is_some() || start < at {
        return SnippetCheck {
            ok: false,
            message: Some(e.message.clone()),
            start: 0,
            end: 0,
            in_model: true,
        };
    }
    SnippetCheck {
        ok: false,
        message: Some(e.message.clone()),
        start: (start - at).min(len),
        end: (end - at).min(len),
        in_model: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use logos_protocol::SourceSpan;

    fn err(start: u64, end: u64, file: Option<&str>) -> ModelError {
        ModelError {
            message: "Nothing named X has been defined.".into(),
            span: SourceSpan {
                start,
                end,
                file: file.map(str::to_owned),
            },
        }
    }

    #[test]
    fn the_piece_goes_after_the_code_and_offsets_count_utf16() {
        let (text, at) = source_with("globals [ é😀 ]", "plot 1");
        assert!(text.ends_with("to __logos-snippet\nplot 1\nend\n"));
        let units: Vec<u16> = text.encode_utf16().collect();
        assert_eq!(String::from_utf16(&units[at..at + 6]).unwrap(), "plot 1");
    }

    #[test]
    fn errors_are_placed_in_the_piece() {
        let ok = read_errors(&[], 10, 4);
        assert!(ok.ok);
        let c = read_errors(&[err(15, 18, None)], 10, 20);
        assert_eq!((c.ok, c.start, c.end, c.in_model), (false, 5, 8, false));
        // An error past the piece's end (a missing `end`) is held to the piece.
        let c = read_errors(&[err(40, 50, None)], 10, 20);
        assert_eq!((c.start, c.end), (20, 20));
    }

    #[test]
    fn an_error_in_the_models_code_is_not_the_pieces() {
        assert!(read_errors(&[err(3, 4, None)], 10, 20).in_model);
        assert!(read_errors(&[err(15, 16, Some("inc.nls"))], 10, 20).in_model);
    }
}
