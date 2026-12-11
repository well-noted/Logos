//! Parses the code of every model and `.nls` file under the folders given and prints each file
//! where a declaration comes after a procedure (`Keyword GLOBALS cannot be used in this context.`
//! or `TO or TO-REPORT expected`, as NetLogo 7.0.4 refuses them), and a count. For checking a
//! library against the rule before relying on it:
//!
//! ```text
//! cargo run --release -p logos-syntax --example scan_declarations -- <folder>...
//! ```

use std::path::{Path, PathBuf};

use logos_nlogox::Nlogox;
use logos_syntax::parse;

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for e in read.flatten() {
        let p = e.path();
        if p.is_dir() {
            if !matches!(
                p.file_name().and_then(|n| n.to_str()),
                Some("target" | "node_modules" | ".git")
            ) {
                files(&p, out);
            }
        } else if matches!(
            p.extension().and_then(|x| x.to_str()),
            Some("nlogox" | "nlogo" | "nls")
        ) {
            out.push(p);
        }
    }
}

/// The code of a file: a `.nlogox`'s code section, a `.nlogo`'s first section, a `.nls` as it is.
fn code(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    match path.extension()?.to_str()? {
        "nlogox" => Nlogox::parse(text).ok()?.code().ok(),
        "nlogo" => Some(text.split("@#$#@#$#@").next()?.to_owned()),
        _ => Some(text),
    }
}

fn main() {
    let mut all = Vec::new();
    for dir in std::env::args().skip(1) {
        files(Path::new(&dir), &mut all);
    }
    let (mut parsed, mut hits) = (0, 0);
    for path in &all {
        let Some(code) = code(path) else {
            println!("{}: no code section read", path.display());
            continue;
        };
        parsed += 1;
        let errors = parse(&code).errors;
        for e in errors.iter().filter(|e| {
            e.message.starts_with("Keyword ")
                && e.message.ends_with("cannot be used in this context.")
                || e.message == "TO or TO-REPORT expected"
        }) {
            hits += 1;
            println!(
                "{}: {} at {}..{}",
                path.display(),
                e.message,
                e.span.start,
                e.span.end
            );
        }
    }
    println!(
        "{} files found, {parsed} parsed, {hits} misplaced declarations",
        all.len()
    );
}
