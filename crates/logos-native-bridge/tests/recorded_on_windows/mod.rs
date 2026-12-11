//! NetLogo's answers were recorded on Windows. Elsewhere, the parts of an answer that only the
//! platform changes are written as Java writes them on this system: the operating system's
//! wording of an error, the separators in a path Java printed, and a written file's line ends.
//! Nothing else in an answer changes, and on Windows nothing does.

// Each test target uses some of these.
#![allow(dead_code)]

use serde_json::Value as Json;

/// The operating system's words in Java's errors, Windows's and this system's.
#[cfg(not(windows))]
const WORDING: &[(&str, &str)] = &[
    (
        "CreateProcess error=2, The system cannot find the file specified",
        "error=2, No such file or directory",
    ),
    (
        "(The system cannot find the file specified)",
        "(No such file or directory)",
    ),
    ("Connection refused: connect", "Connection refused"),
];

/// A recorded answer as NetLogo would give it on this system. `roots` are where the paths
/// Java printed begin (a folder's placeholder such as `DATA`, or a drive such as `C:`): the
/// backslashes after one, to the path's end, are the separators Windows wrote.
pub fn here(answer: Json, roots: &[&str]) -> Json {
    #[cfg(windows)]
    {
        let _ = roots;
        answer
    }
    #[cfg(not(windows))]
    match answer {
        Json::String(s) => {
            let mut s = roots.iter().fold(s, |s, root| slashes_after(&s, root));
            for (windows, here) in WORDING {
                s = s.replace(windows, here);
            }
            Json::String(s)
        }
        Json::Array(items) => Json::Array(items.into_iter().map(|i| here(i, roots)).collect()),
        Json::Object(map) => {
            Json::Object(map.into_iter().map(|(k, v)| (k, here(v, roots))).collect())
        }
        other => other,
    }
}

/// A recorded text file as Java writes it on this system: its lines end with the system's
/// line separator.
pub fn text_file(text: Json) -> Json {
    #[cfg(windows)]
    {
        text
    }
    #[cfg(not(windows))]
    match text {
        Json::String(s) => Json::String(s.replace("\r\n", "\n")),
        other => other,
    }
}

/// `s` with the backslashes in each path that begins with `root` as slashes. A path ends at
/// white space, a bracket or a quote.
#[cfg(not(windows))]
fn slashes_after(s: &str, root: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find(root) {
        let (before, path) = rest.split_at(at + root.len());
        out.push_str(before);
        let end = path
            .find(|c: char| c.is_whitespace() || matches!(c, ')' | '\'' | '"'))
            .unwrap_or(path.len());
        out.push_str(&path[..end].replace('\\', "/"));
        rest = &path[end..];
    }
    out.push_str(rest);
    out
}
