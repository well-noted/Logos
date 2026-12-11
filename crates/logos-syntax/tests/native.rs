//! Native blocks (`src/native.rs`): the view the native engine compiles has the native half live
//! and the plain half blank, keeps every line and offset where the file has it, and trusts only
//! a block that is whole and unedited.

use logos_syntax::native::{block, view};

const NATIVE: &str = "landscape:wind-step (list 1 2)\nlet account landscape:last-wind";
const PLAIN: &str = "; the plain version\nwind-erosion 1 2\nset account last-wind-list";

fn code_with(block: &str) -> String {
    format!("globals [ a ]\n\nto step\n{block}  show 1\nend\n")
}

#[test]
fn an_intact_block_runs_its_native_half_and_blanks_the_plain_one() {
    let code = code_with(&block("landscape", NATIVE, PLAIN));
    let v = view(&code);
    assert_eq!(v.blocks.len(), 1);
    assert!(v.blocks[0].native, "{:?}", v.blocks);
    assert_eq!(v.blocks[0].feature, "landscape");
    assert_eq!(v.blocks[0].line, 4);
    let text = v.code.as_ref();
    assert!(
        text.contains("  landscape:wind-step (list 1 2)\n"),
        "{text}"
    );
    assert!(
        text.contains("  let account landscape:last-wind\n"),
        "{text}"
    );
    assert!(!text.contains("wind-erosion"), "{text}");
    assert!(!text.contains("the plain version"), "{text}");
    assert!(text.contains("  show 1\nend\n"), "{text}");
}

#[test]
fn the_view_keeps_every_line_and_offset_where_the_file_has_them() {
    // A native line that is a comment, an empty one, and text outside ASCII.
    let native = "; note: é\n\n  landscape:use-era-set \"a\"";
    let plain = "set x \"β\"";
    let code = code_with(&block("landscape", native, plain));
    let v = view(&code);
    assert!(v.blocks[0].native);
    let text = v.code.as_ref();
    assert_eq!(text.lines().count(), code.lines().count());
    for (a, b) in text.lines().zip(code.lines()) {
        assert_eq!(
            a.encode_utf16().count(),
            b.encode_utf16().count(),
            "{a:?} against {b:?}"
        );
    }
    // Outside the block nothing changes, and the native lines sit under their own columns.
    assert!(text.starts_with("globals [ a ]\n\nto step\n"));
    assert!(text.contains("  ; note: é\n"), "{text}");
}

#[test]
fn a_block_edited_after_it_was_written_is_left_alone() {
    let code = code_with(&block("landscape", NATIVE, PLAIN));
    for edited in [
        code.replace("wind-erosion 1 2", "wind-erosion 1 3"),
        code.replace("(list 1 2)", "(list 1 3)"),
    ] {
        let v = view(&edited);
        assert!(!v.blocks[0].native);
        assert!(
            v.blocks[0].why.as_deref().unwrap().contains("hash"),
            "{:?}",
            v.blocks
        );
        assert_eq!(v.code.as_ref(), edited, "the code is as it was");
    }
}

#[test]
fn an_unclosed_block_or_one_with_odd_lines_is_not_used() {
    let whole = block("landscape", NATIVE, PLAIN);
    let unclosed = whole.replace("; --- @logos:end ---\n", "");
    let owned = code_with(&unclosed);
    let v = view(&owned);
    assert!(!v.blocks[0].native);
    assert!(v.blocks[0].why.as_deref().unwrap().contains("no end"));
    // A block with no hash line.
    let no_hash: String = whole
        .lines()
        .filter(|l| !l.starts_with("; sha256"))
        .map(|l| format!("{l}\n"))
        .collect();
    let owned = code_with(&no_hash);
    assert!(!view(&owned).blocks[0].native);
}

#[test]
fn a_block_that_changes_the_includes_or_holds_another_block_is_refused() {
    let owned1 = code_with(&block("landscape", "__includes [ \"x.nls\" ]", "show 1"));
    let v = view(&owned1);
    assert!(!v.blocks[0].native);
    assert!(v.blocks[0].why.as_deref().unwrap().contains("__includes"));
    let owned2 = code_with(&block("landscape", "show 1", "__includes [ \"y.nls\" ]"));
    let v = view(&owned2);
    assert!(!v.blocks[0].native);
    // A disabled block inside the plain half.
    let inner = "; --- @logos:disabled fetch ---\n; sha256 00\n; --- @logos:end ---";
    let owned3 = code_with(&block("landscape", "show 1", inner));
    let v = view(&owned3);
    assert!(!v.blocks[0].native, "{:?}", v.blocks);
}

#[test]
fn several_blocks_and_crlf_files() {
    let a = block("landscape", "landscape:load-world", "setup-plain");
    let b = block(
        "multiplex",
        "multiplex:remove-group \"r\" \"g\"",
        "plain-remove",
    );
    let code = format!("to a\n{a}end\n\nto b\n{b}end\n").replace('\n', "\r\n");
    let v = view(&code);
    assert_eq!(v.blocks.len(), 2);
    assert!(v.blocks.iter().all(|b| b.native), "{:?}", v.blocks);
    let text = v.code.as_ref();
    assert_eq!(text.len(), code.len());
    assert!(text.contains("  landscape:load-world\r\n"), "{text:?}");
    assert!(
        text.contains("  multiplex:remove-group \"r\" \"g\"\r\n"),
        "{text:?}"
    );
    assert!(!text.contains("setup-plain") && !text.contains("plain-remove"));
    assert_eq!(text.matches("\r\n").count(), code.matches("\r\n").count());
}

#[test]
fn code_with_no_block_is_returned_as_it_is() {
    let code = "to setup\n  clear-all\nend\n";
    let v = view(code);
    assert!(matches!(v.code, std::borrow::Cow::Borrowed(_)));
    assert!(v.blocks.is_empty());
}

#[test]
fn an_empty_half_is_a_block_too() {
    // Nothing for NetLogo (the plain half is empty) and nothing native (the whole file is plain).
    let only_plain = block("landscape", "", "plain-one\nplain-two");
    let v = view(&only_plain);
    assert!(v.blocks[0].native);
    assert!(v.code.trim().is_empty(), "{:?}", v.code);
    let only_native = block("landscape", "native-one", "");
    let v = view(&only_native);
    assert!(v.blocks[0].native);
    assert_eq!(v.code.trim(), "native-one");
}

#[test]
fn the_plain_half_is_ordinary_code_for_the_parser_and_the_view_is_too() {
    // What NetLogo (and Logos's parser, on the file's own text) sees compiles without the native
    // lines; what the engine sees has no plain lines.
    let code = code_with(&block("landscape", "show \"native\"", "show \"plain\""));
    let file_errors = logos_syntax::parse(&code).errors;
    assert!(file_errors.is_empty(), "{file_errors:?}");
    let v = view(&code);
    assert!(logos_syntax::parse(&v.code).errors.is_empty());
    assert!(v.code.contains("show \"native\"") && !v.code.contains("show \"plain\""));
}
