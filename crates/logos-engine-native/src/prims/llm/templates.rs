//! Prompt templates: the fields of a template file and the values put in its placeholders.

use super::*;

/// A template variable's value as text: numbers as Java writes doubles (`1.0`), as the
/// extension substitutes them (NetLogo 7.0.4).
pub(super) fn template_value(world: &crate::world::World, v: &Value) -> String {
    match v {
        Value::Number(n) => java_double(*n),
        Value::String(s) => s.to_string(),
        other => dump(world, other, false),
    }
}

/// Puts each variable's value in place of `{name}`; a placeholder with no variable stays.
pub(super) fn render(template: &str, vars: &[(String, String)]) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let name = &after[..close];
                match vars.iter().find(|(k, _)| k == name) {
                    Some((_, v)) => out.push_str(v),
                    None => {
                        out.push('{');
                        out.push_str(name);
                        out.push('}');
                    }
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// The top-level fields of a template file: YAML's plain, quoted and block (`|`, `>`) values,
/// which is what the extension's templates use.
pub(super) fn yaml(text: &str) -> Vec<(String, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        if line.trim().is_empty() || line.trim_start().starts_with('#') || line.starts_with(' ') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        let field = if let Some(style) = value.strip_prefix(['|', '>']) {
            let folded = value.starts_with('>');
            let mut block = Vec::new();
            while i < lines.len() && (lines[i].starts_with(' ') || lines[i].trim().is_empty()) {
                block.push(lines[i]);
                i += 1;
            }
            while block.last().is_some_and(|l| l.trim().is_empty()) {
                block.pop();
            }
            let indent = block
                .iter()
                .filter(|l| !l.trim().is_empty())
                .map(|l| l.len() - l.trim_start().len())
                .min()
                .unwrap_or(0);
            let body: Vec<&str> = block
                .iter()
                .map(|l| if l.len() >= indent { &l[indent..] } else { "" })
                .collect();
            let mut s = if folded {
                body.join(" ")
            } else {
                body.join("\n")
            };
            if !style.starts_with('-') && !s.is_empty() {
                s.push('\n');
            }
            s
        } else if let Some(q) = value.strip_prefix('"').and_then(|v| v.rsplit_once('"')) {
            unescape(q.0)
        } else if let Some(q) = value.strip_prefix('\'').and_then(|v| v.rsplit_once('\'')) {
            q.0.replace("''", "'")
        } else {
            value.split(" #").next().unwrap_or(value).trim().to_owned()
        };
        out.push((key.trim().to_owned(), field));
    }
    out
}

pub(super) fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}
