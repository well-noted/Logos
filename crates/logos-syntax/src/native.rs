//! Native blocks: code that holds two versions of a region, one for NetLogo and one for Logos's
//! native engine (the fallback mechanism by which the
//! Hohokam and Dust Bowl models run in pure NetLogo when loaded there).
//!
//! The file is NetLogo-first: its live code is plain NetLogo 7.0.4, so NetLogo opens and runs it.
//! A region that Logos has a native version of (a call of the `landscape` or `multiplex`
//! extension, which no NetLogo has) is a block in comments NetLogo ignores:
//!
//! ```text
//! ; --- @logos:native landscape ---
//! ; sha256 <64 hex digits>
//! ; landscape:wind-step (list ...)       <- the native lines, each held as a comment
//! ; --- @logos:plain ---
//! wind-erosion (30 - days) speed ...      <- the plain NetLogo lines, live
//! ; --- @logos:end ---
//! ```
//!
//! The hash covers every line between its own line and the end line, so a block with either half
//! edited since it was written is not trusted. [`view`] is what the native engine compiles: each
//! intact block with the native lines live and the plain lines blank. The text keeps the length
//! of the code and every line where it was (the block's own lines and the plain lines become
//! spaces, and the `; ` before a native line becomes two spaces), so an error's position in the
//! compiled text is its position in the file the editor shows, counted in UTF-16 units as the
//! editor counts. (Byte offsets keep their places only while the blanked half is ASCII, as the
//! shipped files' are: a multi-byte character blanked to one space per UTF-16 unit is shorter in
//! bytes, which moves the byte offsets in the engine's own parse messages after it.) The file
//! itself is never rewritten.
//!
//! A block is used only when it is closed, its hash matches, it holds exactly one `@logos:plain`
//! line and no other `@logos:` line, and neither half declares `__includes` (the files a model
//! includes are chosen from the file's own text before any block is read). Any other block is
//! left as it is, so the plain code runs, and [`View::blocks`] says why.

use std::borrow::Cow;

use sha2::{Digest, Sha256};

/// The tag of a native block's first line.
pub const NATIVE_TAG: &str = "@logos:native";
/// The tag of the line between the two halves.
pub const PLAIN_TAG: &str = "@logos:plain";
/// The tag of the line that ends a block (the same line ends the export's other blocks).
pub const END_TAG: &str = "@logos:end";

const HASH_PREFIX: &str = "; sha256 ";

/// A `; --- @logos:<tag> <argument> ---` line's tag and argument.
fn marker(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim().strip_prefix(';')?.trim_start();
    let rest = rest.strip_prefix("---")?.trim();
    let rest = rest.strip_suffix("---")?.trim();
    let (tag, arg) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    tag.starts_with("@logos:").then_some((tag, arg.trim()))
}

fn hash_of(inner: &[&str]) -> String {
    let text: Vec<&str> = inner.iter().map(|l| l.trim_end()).collect();
    Sha256::digest(text.join("\n").as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A native block for `feature`: `native` and `plain` are whole lines of code. `native` is held
/// as comments and `plain` is live. Either may be empty.
pub fn block(feature: &str, native: &str, plain: &str) -> String {
    let mut inner: Vec<String> = native
        .lines()
        .map(|l| {
            if l.is_empty() {
                ";".to_owned()
            } else {
                format!("; {l}")
            }
        })
        .collect();
    inner.push(format!("; --- {PLAIN_TAG} ---"));
    inner.extend(plain.lines().map(str::to_owned));
    let refs: Vec<&str> = inner.iter().map(String::as_str).collect();
    let mut out = format!(
        "; --- {NATIVE_TAG} {feature} ---\n{HASH_PREFIX}{}\n",
        hash_of(&refs)
    );
    for l in &inner {
        out.push_str(l);
        out.push('\n');
    }
    out.push_str(&format!("; --- {END_TAG} ---\n"));
    out
}

/// A native block found in code and what [`view`] did with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub feature: String,
    /// The line the block starts on, from 1.
    pub line: usize,
    /// Whether the engine runs the native half.
    pub native: bool,
    /// Why the plain half runs, when it does.
    pub why: Option<String>,
}

/// The code the native engine compiles, and what became of each block.
#[derive(Debug, Clone)]
pub struct View<'a> {
    pub code: Cow<'a, str>,
    pub blocks: Vec<Block>,
}

/// A line with each UTF-16 unit of it replaced by a space.
fn blank(line: &str) -> String {
    " ".repeat(line.encode_utf16().count())
}

fn content(line: &str) -> &str {
    line.trim_end_matches(['\n', '\r'])
}

/// Where the plain half starts among the lines after the hash line, or why the block can't be
/// used. `inner` is every line between the first line and the end line.
fn check(inner: &[&str], closed: bool) -> Result<usize, String> {
    if !closed {
        return Err("it has no end line".into());
    }
    let Some(hash) = inner
        .first()
        .and_then(|l| l.trim_end().strip_prefix(HASH_PREFIX))
    else {
        return Err("it has no hash line".into());
    };
    let rest = &inner[1..];
    if hash != hash_of(rest) {
        return Err("it was edited after it was written (its hash differs)".into());
    }
    let mut plain_at = None;
    for (i, l) in rest.iter().enumerate() {
        match marker(l) {
            Some((PLAIN_TAG, _)) if plain_at.is_none() => plain_at = Some(i),
            Some((PLAIN_TAG, _)) => return Err("it has two plain lines".into()),
            Some(_) => return Err("it holds another block's line".into()),
            None => {}
        }
    }
    let Some(plain_at) = plain_at else {
        return Err("it has no plain line".into());
    };
    if rest.iter().any(|l| {
        l.trim_start_matches(';')
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("__includes")
    }) {
        return Err("it declares __includes, which a block can't change".into());
    }
    Ok(plain_at)
}

/// The code with each intact native block's native half live and its plain half blank.
pub fn view(code: &str) -> View<'_> {
    if !code.contains(NATIVE_TAG) {
        return View {
            code: Cow::Borrowed(code),
            blocks: Vec::new(),
        };
    }
    let lines: Vec<&str> = code.split_inclusive('\n').collect();
    let mut out = String::with_capacity(code.len());
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let Some((NATIVE_TAG, feature)) = marker(content(lines[i])) else {
            out.push_str(lines[i]);
            i += 1;
            continue;
        };
        // The block runs to the first end line (or the end of the code).
        let mut end = i + 1;
        let mut closed = false;
        while end < lines.len() {
            if marker(content(lines[end])).is_some_and(|(t, _)| t == END_TAG) {
                closed = true;
                break;
            }
            end += 1;
        }
        let inner: Vec<&str> = lines[i + 1..end].iter().map(|l| content(l)).collect();
        let last = if closed { end } else { lines.len() - 1 };
        let checked = check(&inner, closed);
        match checked {
            Ok(plain_at) => {
                // The hash line is `i + 1`; the plain half's line is `plain_at` lines after it.
                let plain_line = i + 2 + plain_at;
                for (k, line) in lines.iter().enumerate().take(last + 1).skip(i) {
                    let text = content(line);
                    if k > i + 1 && k < plain_line {
                        // A native line: its `; ` becomes spaces.
                        let rest = text.strip_prefix(';').unwrap_or(text);
                        match rest.strip_prefix(' ') {
                            Some(r) => {
                                out.push_str("  ");
                                out.push_str(r);
                            }
                            None => {
                                out.push(' ');
                                out.push_str(rest);
                            }
                        }
                    } else {
                        out.push_str(&blank(text));
                    }
                    out.push_str(&line[text.len()..]);
                }
                blocks.push(Block {
                    feature: feature.to_owned(),
                    line: i + 1,
                    native: true,
                    why: None,
                });
            }
            Err(why) => {
                for line in &lines[i..=last] {
                    out.push_str(line);
                }
                blocks.push(Block {
                    feature: feature.to_owned(),
                    line: i + 1,
                    native: false,
                    why: Some(why),
                });
            }
        }
        i = last + 1;
    }
    View {
        code: Cow::Owned(out),
        blocks,
    }
}
