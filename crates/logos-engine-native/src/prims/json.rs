//! JSON for the `table` extension's `table:from-json`, `table:from-json-file` and
//! `table:to-json`. What it reads and writes is what NetLogo 7.0.4 reads and
//! writes (`crates/logos-native-bridge/tests/data.rs`), written from those recordings and the
//! JSON specification: numbers as Java writes doubles (`1.0`, `1.0E20`), text with `<`, `>`,
//! `&`, `=` and `'` written as Unicode escapes, and reading that forgives what NetLogo
//! forgives: names and text without quotes, text in single quotes, `=` or `=>` after a name,
//! `;` between items, and comments (`#`, `//`, `/* */`).

use crate::dump::java_double;

/// A JSON value. An object keeps its members in order, a name given twice among them.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// What the value is, in the words NetLogo's messages use ("NUMBER", "BEGIN_OBJECT").
    pub(super) fn kind(&self) -> &'static str {
        match self {
            Json::Null => "NULL",
            Json::Bool(_) => "BOOLEAN",
            Json::Number(_) => "NUMBER",
            Json::String(_) => "STRING",
            Json::Array(_) => "BEGIN_ARRAY",
            Json::Object(_) => "BEGIN_OBJECT",
        }
    }
}

/// A value read from JSON, with where it starts (a column, counted from 1 on its line, and its
/// line), for messages.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Read {
    pub value: Json,
    pub line: usize,
    pub column: usize,
    /// Each item of an array, where it starts.
    pub items: Vec<(usize, usize)>,
}

/// Reads one JSON value from text: the value and where its items start, or what is wrong
/// with the text and where.
pub(super) fn read(text: &str) -> Result<Read, String> {
    let mut r = Reader {
        chars: text.chars().collect(),
        at: 0,
    };
    r.space()?;
    let (line, column) = r.place();
    let mut items = Vec::new();
    let value = r.value(&mut items, true)?;
    r.space()?;
    if r.at < r.chars.len() {
        // What follows the value: Gson, not lenient there, refuses it at the character after.
        let (line, column) = r.place();
        return Err(format!(
            "Use JsonReader.setLenient(true) to accept malformed JSON at line {line} column {}",
            column + 1
        ));
    }
    Ok(Read {
        value,
        line,
        column,
        items,
    })
}

struct Reader {
    chars: Vec<char>,
    at: usize,
}

impl Reader {
    /// The line and column (both from 1) of the next character.
    fn place(&self) -> (usize, usize) {
        let before = &self.chars[..self.at.min(self.chars.len())];
        let line = 1 + before.iter().filter(|c| **c == '\n').count();
        let start = before.iter().rposition(|c| *c == '\n').map_or(0, |i| i + 1);
        (line, self.at - start + 1)
    }

    fn error(&self, what: &str) -> String {
        let (line, column) = self.place();
        format!("{what} at line {line} column {column}")
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    /// Skips white space and comments.
    fn space(&mut self) -> Result<(), String> {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\n' | '\r') => self.at += 1,
                Some('#') => self.line_comment(),
                Some('/') if self.chars.get(self.at + 1) == Some(&'/') => self.line_comment(),
                Some('/') if self.chars.get(self.at + 1) == Some(&'*') => {
                    self.at += 2;
                    loop {
                        match self.peek() {
                            None => return Err(self.error("Unterminated comment")),
                            Some('*') if self.chars.get(self.at + 1) == Some(&'/') => {
                                self.at += 2;
                                break;
                            }
                            Some(_) => self.at += 1,
                        }
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    fn line_comment(&mut self) {
        while let Some(c) = self.peek() {
            self.at += 1;
            if c == '\n' {
                break;
            }
        }
    }

    /// The next value. At the top (`top`), an array's items' places go to `items`.
    fn value(&mut self, items: &mut Vec<(usize, usize)>, top: bool) -> Result<Json, String> {
        self.space()?;
        match self.peek() {
            None => Err(self.error("End of input")),
            Some('{') => {
                self.at += 1;
                let mut members = Vec::new();
                loop {
                    self.space()?;
                    match self.peek() {
                        Some('}') => {
                            self.at += 1;
                            return Ok(Json::Object(members));
                        }
                        None => return Err(self.error("End of input")),
                        _ => {}
                    }
                    let name = match self.peek() {
                        Some(q @ ('"' | '\'')) => {
                            self.at += 1;
                            self.string(q)?
                        }
                        Some(c) if !is_delimiter(c) => self.literal(),
                        _ => return Err(self.error("Expected name")),
                    };
                    self.space()?;
                    match self.peek() {
                        Some(':') => self.at += 1,
                        Some('=') => {
                            self.at += 1;
                            if self.peek() == Some('>') {
                                self.at += 1;
                            }
                        }
                        None => return Err(self.error("End of input")),
                        _ => return Err(self.error("Expected ':'")),
                    }
                    let value = self.value(&mut Vec::new(), false)?;
                    members.push((name, value));
                    self.space()?;
                    match self.peek() {
                        Some(',' | ';') => self.at += 1,
                        Some('}') => {}
                        None => return Err(self.error("End of input")),
                        _ => return Err(self.error("Unterminated object")),
                    }
                }
            }
            Some('[') => {
                self.at += 1;
                let mut values = Vec::new();
                // An item left out (`[1,,2]`) is null.
                let mut expecting = true;
                loop {
                    self.space()?;
                    match self.peek() {
                        Some(']') => {
                            self.at += 1;
                            return Ok(Json::Array(values));
                        }
                        Some(',' | ';') => {
                            self.at += 1;
                            if expecting {
                                values.push(Json::Null);
                            }
                            expecting = true;
                        }
                        None => return Err(self.error("End of input")),
                        Some(_) if !expecting => {
                            return Err(self.error("Unterminated array"));
                        }
                        Some(_) => {
                            if top {
                                let (line, column) = self.place();
                                items.push((line, column));
                            }
                            values.push(self.value(&mut Vec::new(), false)?);
                            expecting = false;
                        }
                    }
                }
            }
            Some(q @ ('"' | '\'')) => {
                self.at += 1;
                Ok(Json::String(self.string(q)?))
            }
            Some(c) if is_delimiter(c) => Err(self.error("Expected value")),
            Some(_) => {
                let word = self.literal();
                Ok(literal(&word))
            }
        }
    }

    /// Text up to the closing quote `q`, with JSON's escapes.
    fn string(&mut self, q: char) -> Result<String, String> {
        let mut out = String::new();
        loop {
            let Some(c) = self.peek() else {
                return Err(self.error("Unterminated string"));
            };
            self.at += 1;
            match c {
                c if c == q => return Ok(out),
                '\\' => {
                    let Some(e) = self.peek() else {
                        return Err(self.error("Unterminated escape sequence"));
                    };
                    self.at += 1;
                    match e {
                        'u' => {
                            let hex: String = self.chars.iter().skip(self.at).take(4).collect();
                            let code = (hex.len() == 4)
                                .then(|| u32::from_str_radix(&hex, 16).ok())
                                .flatten()
                                .ok_or_else(|| self.error("Malformed Unicode escape"))?;
                            self.at += 4;
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                        't' => out.push('\t'),
                        'b' => out.push('\u{8}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        'f' => out.push('\u{c}'),
                        '\n' | '\'' | '"' | '\\' | '/' => out.push(e),
                        _ => return Err(self.error("Invalid escape sequence")),
                    }
                }
                c => out.push(c),
            }
        }
    }

    /// A word without quotes: a number, `true`, `false`, `null` or text.
    fn literal(&mut self) -> String {
        let start = self.at;
        while self.peek().is_some_and(|c| !is_delimiter(c)) {
            self.at += 1;
        }
        self.chars[start..self.at].iter().collect()
    }
}

/// The characters that end a word without quotes.
fn is_delimiter(c: char) -> bool {
    matches!(
        c,
        ' ' | '\t' | '\n' | '\r' | '/' | '\\' | ';' | '#' | '=' | '{' | '}' | '[' | ']' | ':' | ','
    )
}

/// A word without quotes as a value: `true`, `false` and `null` in either case, a number as
/// JSON writes one, or else the word as text.
fn literal(word: &str) -> Json {
    match word.to_ascii_lowercase().as_str() {
        "true" => return Json::Bool(true),
        "false" => return Json::Bool(false),
        "null" => return Json::Null,
        _ => {}
    }
    let number = word
        .strip_prefix('-')
        .unwrap_or(word)
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_digit())
        && word
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E'));
    match word.parse::<f64>() {
        Ok(n) if number => Json::Number(n),
        _ => Json::String(word.to_owned()),
    }
}

/// Text as JSON writes it, in quotes, as NetLogo writes it: `"`, `\` and the control
/// characters escaped, and also `<`, `>`, `&`, `=`, `'` and the line and paragraph separators
/// as Unicode escapes with lower-case hex digits.
pub(super) fn quoted(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{c}' => out.push_str("\\f"),
            '<' | '>' | '&' | '=' | '\'' | '\u{2028}' | '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A number as JSON from NetLogo writes it: as Java writes a double.
pub(super) fn number(n: f64) -> String {
    java_double(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_netlogo_forgives() {
        let read = read("{a: 1, 'b': 'two', c = [x, 2]; # a comment\n d: [1,,2]}").unwrap();
        assert_eq!(
            read.value,
            Json::Object(vec![
                ("a".into(), Json::Number(1.0)),
                ("b".into(), Json::String("two".into())),
                (
                    "c".into(),
                    Json::Array(vec![Json::String("x".into()), Json::Number(2.0)])
                ),
                (
                    "d".into(),
                    Json::Array(vec![Json::Number(1.0), Json::Null, Json::Number(2.0)])
                ),
            ])
        );
    }

    #[test]
    fn says_where_the_text_goes_wrong() {
        assert_eq!(
            read("{\"a\": }").unwrap_err(),
            "Expected value at line 1 column 7"
        );
        assert_eq!(
            read("{\"a\": 1").unwrap_err(),
            "End of input at line 1 column 8"
        );
    }

    #[test]
    fn writes_text_as_netlogo_does() {
        assert_eq!(
            quoted("<a & b='c'> = d"),
            "\"\\u003ca \\u0026 b\\u003d\\u0027c\\u0027\\u003e \\u003d d\""
        );
        assert_eq!(
            quoted("say \"hi\"\n\tok \\"),
            "\"say \\\"hi\\\"\\n\\tok \\\\\""
        );
    }
}
