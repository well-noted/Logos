//! `cargo xtask check-encoding`: text files must be UTF-8 without a byte-order mark and free
//! of mis-encoded text: UTF-8 read as Windows-1252 and saved again (a check mark becomes three Latin letters), which is
//! what PowerShell's `Set-Content` does without `-Encoding utf8NoBOM`. A test runs the check
//! on the repository, so `cargo test` fails when such a file is committed.

use std::path::{Path, PathBuf};

/// Extensions of the text files checked.
const TEXT: &[&str] = &[
    "rs", "ts", "tsx", "js", "css", "html", "md", "toml", "json", "py", "nls", "java", "txt", "sh",
    "ps1", "yml", "yaml",
];

/// Windows-1252's characters for bytes 0x80-0x9F; the five it leaves undefined stay as the C1
/// control characters, as Windows' decoder writes them.
const CP1252_80: [char; 32] = [
    '\u{20AC}', '\u{81}', '\u{201A}', '\u{192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{2C6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8D}', '\u{17D}', '\u{8F}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{2DC}', '\u{2122}', '\u{161}', '\u{203A}', '\u{153}', '\u{9D}', '\u{17E}', '\u{178}',
];

/// The byte a character stands for when UTF-8 was read as Windows-1252.
fn byte_of(c: char) -> Option<u8> {
    let n = c as u32;
    if let Some(i) = CP1252_80.iter().position(|&x| x == c) {
        return Some(0x80 + i as u8);
    }
    (n <= 0xFF && !(0x80..=0x9F).contains(&n)).then_some(n as u8)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Problem {
    pub path: PathBuf,
    pub line: usize,
    pub what: String,
}

/// Mis-encoded runs in one file's text: a UTF-8 lead byte's character followed by continuation
/// bytes' characters that together decode as UTF-8.
pub fn problems_in(path: &Path, text: &str) -> Vec<Problem> {
    let mut out = Vec::new();
    if text.starts_with('\u{FEFF}') {
        out.push(Problem {
            path: path.into(),
            line: 1,
            what: "starts with a byte-order mark".into(),
        });
    }
    for (i, line) in text.lines().enumerate() {
        let chars: Vec<char> = line.chars().collect();
        let mut k = 0;
        while k < chars.len() {
            let lead = byte_of(chars[k]).filter(|b| (0xC2..=0xF4).contains(b));
            if let Some(lead) = lead {
                let need = if lead >= 0xF0 {
                    3
                } else if lead >= 0xE0 {
                    2
                } else {
                    1
                };
                let bytes: Option<Vec<u8>> = chars.get(k + 1..k + 1 + need).and_then(|cs| {
                    cs.iter()
                        .map(|&c| byte_of(c).filter(|b| (0x80..=0xBF).contains(b)))
                        .collect()
                });
                if let Some(rest) = bytes {
                    let mut all = vec![lead];
                    all.extend(rest);
                    if let Ok(s) = std::str::from_utf8(&all) {
                        let seen: String = chars[k..k + 1 + need].iter().collect();
                        out.push(Problem {
                            path: path.into(),
                            line: i + 1,
                            what: format!("{seen:?} should be {s:?}"),
                        });
                        k += 1 + need;
                        continue;
                    }
                }
            }
            if ('\u{80}'..='\u{9F}').contains(&chars[k]) {
                out.push(Problem {
                    path: path.into(),
                    line: i + 1,
                    what: format!("control character U+{:04X}", chars[k] as u32),
                });
            }
            k += 1;
        }
    }
    out
}

/// Folders a tree without git leaves out: what builds and installs write.
const UNTRACKED: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    "dist",
    "dist-test",
    ".gradle",
];

/// The files git tracks under `root` with a text extension; where `root` isn't a git checkout
/// (a copy of the tree written without git), every file outside [`UNTRACKED`].
fn tracked(root: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let is_text = |p: &Path| {
        p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| TEXT.contains(&e))
    };
    if !root.join(".git").exists() {
        let mut files = Vec::new();
        let walk = walkdir::WalkDir::new(root).into_iter().filter_entry(|e| {
            !(e.file_type().is_dir() && UNTRACKED.iter().any(|u| e.file_name() == *u))
        });
        for entry in walk {
            let entry = entry?;
            if entry.file_type().is_file() && is_text(entry.path()) {
                files.push(entry.path().strip_prefix(root)?.to_path_buf());
            }
        }
        files.sort();
        return Ok(files);
    }
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z"])
        .output()?;
    anyhow::ensure!(out.status.success(), "git ls-files failed");
    Ok(String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .filter(|p| is_text(p))
        .collect())
}

pub fn check(root: &Path) -> anyhow::Result<Vec<Problem>> {
    let mut all = Vec::new();
    for rel in tracked(root)? {
        let Ok(bytes) = std::fs::read(root.join(&rel)) else {
            continue;
        };
        match String::from_utf8(bytes) {
            Ok(text) => all.extend(problems_in(&rel, &text)),
            Err(_) => all.push(Problem {
                path: rel,
                line: 0,
                what: "isn't UTF-8".into(),
            }),
        }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whats(text: &str) -> Vec<String> {
        problems_in(Path::new("x"), text)
            .into_iter()
            .map(|p| p.what)
            .collect()
    }

    #[test]
    fn finds_mis_encoded_text() {
        // ✓, … and ● as they look after a round trip through Windows-1252, written with escapes
        // so this file passes its own check.
        let fixed = |t: &str| -> Vec<String> {
            problems_in(Path::new("x"), t)
                .into_iter()
                .map(|p| p.what.rsplit(" should be ").next().unwrap().to_owned())
                .collect()
        };
        assert_eq!(fixed("a \u{e2}\u{153}\u{201c} b"), vec!["\"✓\""]);
        assert_eq!(fixed("x \u{e2}\u{20ac}\u{a6}"), vec!["\"…\""]);
        assert_eq!(fixed("\u{e2}\u{2014}\u{8f} running"), vec!["\"●\""]);
        assert_eq!(whats("\u{FEFF}ok"), vec!["starts with a byte-order mark"]);
        assert_eq!(whats("stray \u{9D}"), vec!["control character U+009D"]);
    }

    #[test]
    fn leaves_real_text_alone() {
        assert!(whats("café, naïve, Zoë, 0.155 → 0.2, ✓ ✕ … ● — “quotes”, Ångström, ü").is_empty());
    }

    /// The repository's own files.
    #[test]
    fn repository_text_is_clean() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let problems = check(&root).unwrap();
        assert!(
            problems.is_empty(),
            "mis-encoded text (run `cargo xtask check-encoding`):\n{}",
            problems
                .iter()
                .map(|p| format!("{}:{}: {}", p.path.display(), p.line, p.what))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}
