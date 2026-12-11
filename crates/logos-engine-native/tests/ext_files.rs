//! The file primitives against NetLogo 7.0.4's answers (recorded 2026-12-03 through its bridge;
//! tables in `ext_recorded/`): reading with `file-read-line` as Java's `readLine`, `file-read` errors
//! with their line and character and the file closed after one, the end of the file after a
//! value or a line, writing through a buffer of 8192 bytes that is lost if the file is never
//! closed, a file that is read or written and not both, `file-delete` of an open file, texts for a
//! file that is not there, and files in Latin-1 or UTF-16.
//!
//! Not matched: where NetLogo says the line and character of a value it cannot read when blank
//! lines come before the value at the start of the file, or after a `file-read-characters` that
//! ended a line, and a lone half of a character outside the basic plane (Java's strings hold
//! halves, ours don't).

mod common;

mod read {
    include!("ext_recorded/files_read.rs");
}
mod more {
    include!("ext_recorded/files_more.rs");
}
mod tokens {
    include!("ext_recorded/files_tokens.rs");
}
mod pos {
    include!("ext_recorded/files_pos.rs");
}

macro_rules! suite {
    ($(#[$meta:meta])* $name:ident, $m:ident, $known:expr) => {
        #[test]
        $(#[$meta])*
        fn $name() {
            common::ext_cases::run(
                $m::EXT,
                $m::EXTRA,
                $m::SETUP,
                $m::INPUT_FILES,
                $m::CASES,
                $m::FILES,
                $known,
                $m::PERCASE,
            );
        }
    };
}

suite!(
    #[cfg_attr(
        not(windows),
        ignore = "the answers were recorded on Windows (backslash paths, CRLF line ends): they differ on other systems"
    )]
    files_read,
    read,
    &["fl027", "fl028"]
);
suite!(
    #[cfg_attr(
        not(windows),
        ignore = "the answers were recorded on Windows (backslash paths, CRLF line ends): they differ on other systems"
    )]
    files_more,
    more,
    &["rel", "emptyname", "emptyname2", "blanks2", "chars"]
);
suite!(files_tokens, tokens, &[]);
suite!(files_positions, pos, &[]);
