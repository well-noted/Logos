//! The text side of the `csv` extension: reading and writing CSV as NetLogo 7.0.4's extension does.
//! It is built on Apache Commons CSV's default format with a chosen delimiter, so this follows
//! that library's reading (its lexer, line counting and error texts) and its minimal quoting,
//! as recorded from NetLogo 7.0.4 (`tests/csv_format.rs`); `prims/data.rs` calls it.

use crate::value::Value;

/// What Java says when the delimiter text given is no good, as the error text NetLogo shows.
pub(super) const EMPTY_DELIMITER: &str =
    "java.lang.StringIndexOutOfBoundsException: String index out of range: 0";

/// The delimiter character of the text given (its first character), or the exception NetLogo
/// raises for it: Commons CSV refuses a line break or the quote as the delimiter.
pub(super) fn delimiter_of(text: &str) -> Result<char, String> {
    let Some(c) = text.chars().next() else {
        return Err(EMPTY_DELIMITER.to_string());
    };
    if c == '\n' || c == '\r' {
        return Err(
            "java.lang.IllegalArgumentException: The delimiter cannot be a line break".into(),
        );
    }
    if c == '"' {
        return Err(
            "java.lang.IllegalArgumentException: The quoteChar character and the delimiter cannot be the same ('\"')"
                .into(),
        );
    }
    Ok(c)
}

const CR: i32 = '\r' as i32;
const LF: i32 = '\n' as i32;
const EOF: i32 = -1;
const UNDEFINED: i32 = -2;

/// Commons CSV's `ExtendedBufferedReader`: characters with one of look-ahead, the last one
/// read and a count of the line ends read (which its error texts quote).
struct Reader {
    chars: Vec<char>,
    pos: usize,
    last: i32,
    eol_counter: u64,
}

impl Reader {
    fn new(text: &str) -> Reader {
        Reader {
            chars: text.chars().collect(),
            pos: 0,
            last: UNDEFINED,
            eol_counter: 0,
        }
    }

    fn read(&mut self) -> i32 {
        let current = match self.chars.get(self.pos) {
            Some(&c) => {
                self.pos += 1;
                c as i32
            }
            None => EOF,
        };
        if current == CR
            || (current == LF && self.last != CR)
            || (current == EOF && self.last != CR && self.last != LF && self.last != EOF)
        {
            self.eol_counter += 1;
        }
        self.last = current;
        current
    }

    fn look_ahead(&self) -> i32 {
        self.chars.get(self.pos).map_or(EOF, |&c| c as i32)
    }

    fn line_number(&self) -> u64 {
        if self.last == CR || self.last == LF || self.last == UNDEFINED || self.last == EOF {
            self.eol_counter
        } else {
            self.eol_counter + 1
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Invalid,
    Token,
    Eof,
    EoRecord,
}

struct Token {
    kind: Kind,
    content: String,
    ready: bool,
}

struct Lexer {
    reader: Reader,
    delimiter: i32,
}

impl Lexer {
    fn is_start_of_line(c: i32) -> bool {
        c == LF || c == CR || c == UNDEFINED
    }

    fn read_end_of_line(&mut self, mut c: i32) -> bool {
        if c == CR && self.reader.look_ahead() == LF {
            c = self.reader.read();
        }
        c == LF || c == CR
    }

    fn is_whitespace(&self, c: i32) -> bool {
        c != self.delimiter && c >= 0 && char::from_u32(c as u32).is_some_and(java_whitespace)
    }

    fn next_token(&mut self) -> Result<Token, String> {
        let mut token = Token {
            kind: Kind::Invalid,
            content: String::new(),
            ready: false,
        };
        let mut last = self.reader.last;
        let mut c = self.reader.read();
        let mut eol = self.read_end_of_line(c);
        // Empty lines are skipped.
        while eol && Self::is_start_of_line(last) {
            last = c;
            c = self.reader.read();
            eol = self.read_end_of_line(c);
            if c == EOF {
                token.kind = Kind::Eof;
                return Ok(token);
            }
        }
        if last == EOF || (last != self.delimiter && c == EOF) {
            token.kind = Kind::Eof;
            return Ok(token);
        }
        while token.kind == Kind::Invalid {
            if c == self.delimiter {
                token.kind = Kind::Token;
            } else if eol {
                token.kind = Kind::EoRecord;
            } else if c == '"' as i32 {
                self.encapsulated(&mut token)?;
            } else if c == EOF {
                token.kind = Kind::Eof;
                token.ready = true;
            } else {
                self.simple(&mut token, c);
            }
        }
        Ok(token)
    }

    fn simple(&mut self, token: &mut Token, mut c: i32) {
        loop {
            if self.read_end_of_line(c) {
                token.kind = Kind::EoRecord;
                break;
            }
            if c == EOF {
                token.kind = Kind::Eof;
                token.ready = true;
                break;
            }
            if c == self.delimiter {
                token.kind = Kind::Token;
                break;
            }
            token
                .content
                .push(char::from_u32(c as u32).unwrap_or('\u{FFFD}'));
            c = self.reader.read();
        }
    }

    fn encapsulated(&mut self, token: &mut Token) -> Result<(), String> {
        let start_line = self.reader.line_number();
        loop {
            let c = self.reader.read();
            if c == '"' as i32 {
                if self.reader.look_ahead() == '"' as i32 {
                    self.reader.read();
                    token.content.push('"');
                } else {
                    loop {
                        let c = self.reader.read();
                        if c == self.delimiter {
                            token.kind = Kind::Token;
                            return Ok(());
                        }
                        if c == EOF {
                            token.kind = Kind::Eof;
                            token.ready = true;
                            return Ok(());
                        }
                        if self.read_end_of_line(c) {
                            token.kind = Kind::EoRecord;
                            return Ok(());
                        }
                        if !self.is_whitespace(c) {
                            return Err(format!(
                                "java.lang.RuntimeException: java.io.IOException: (line {}) invalid char between encapsulated token and delimiter",
                                self.reader.line_number()
                            ));
                        }
                    }
                }
            } else if c == EOF {
                return Err(format!(
                    "java.lang.RuntimeException: java.io.IOException: (startline {start_line}) EOF reached before encapsulated token finished"
                ));
            } else {
                token
                    .content
                    .push(char::from_u32(c as u32).unwrap_or('\u{FFFD}'));
            }
        }
    }
}

/// Java's `Character.isWhitespace`.
fn java_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{B}' | '\u{C}' | '\r' | '\u{1C}'..='\u{1F}'
    ) || (c.is_whitespace() && !matches!(c, '\u{A0}' | '\u{2007}' | '\u{202F}'))
}

/// The records of CSV text, as NetLogo's csv extension gets them from Commons CSV: empty lines
/// are no record; a quote opens a field only at its start; text after a closing quote may be
/// white space only. `first_only` reads one record and no more (`csv:from-row` leaves the rest of
/// the text unread). Errors are the exception texts NetLogo shows.
pub(super) fn records(
    text: &str,
    delimiter: char,
    first_only: bool,
) -> Result<Vec<Vec<Value>>, String> {
    let mut lexer = Lexer {
        reader: Reader::new(text),
        delimiter: delimiter as i32,
    };
    let mut out = Vec::new();
    loop {
        let mut record: Vec<Value> = Vec::new();
        loop {
            let token = lexer.next_token()?;
            match token.kind {
                Kind::Token => record.push(csv_value(&token.content)),
                Kind::EoRecord => {
                    record.push(csv_value(&token.content));
                    break;
                }
                Kind::Eof => {
                    if token.ready {
                        record.push(csv_value(&token.content));
                    }
                    break;
                }
                Kind::Invalid => {
                    return Err(
                        "java.lang.RuntimeException: java.io.IOException: invalid parse sequence"
                            .into(),
                    );
                }
            }
        }
        if record.is_empty() {
            break;
        }
        out.push(record);
        if first_only {
            break;
        }
    }
    Ok(out)
}

/// A field read as NetLogo's csv extension reads it: true or false (in any case), a number
/// when the whole text is one (digits with an optional minus sign, a point, and an exponent;
/// no plus sign, no spaces; a whole number must be exactly representable, so `9007199254740993`
/// stays text; an overflowing `1e400` stays text), else the text as it is (NetLogo 7.0.4).
/// Quotes make no difference.
pub(super) fn csv_value(f: &str) -> Value {
    if f.eq_ignore_ascii_case("true") {
        return Value::Boolean(true);
    }
    if f.eq_ignore_ascii_case("false") {
        return Value::Boolean(false);
    }
    match number_of(f) {
        Some(n) => Value::Number(n),
        None => Value::string(f),
    }
}

fn number_of(f: &str) -> Option<f64> {
    let b = f.as_bytes();
    let mut i = 0;
    if b.first() == Some(&b'-') {
        i = 1;
    }
    let digits = |from: usize| b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let int = digits(i);
    let mut j = i + int;
    let mut frac = 0;
    let mut point = false;
    if b.get(j) == Some(&b'.') {
        point = true;
        frac = digits(j + 1);
        j += 1 + frac;
    }
    if int == 0 && frac == 0 {
        return None;
    }
    let mut exp = false;
    if matches!(b.get(j), Some(b'e' | b'E')) {
        let mut k = j + 1;
        if matches!(b.get(k), Some(b'+' | b'-')) {
            k += 1;
        }
        let e = digits(k);
        if e == 0 {
            return None;
        }
        j = k + e;
        exp = true;
    }
    if j != b.len() {
        return None;
    }
    if !point && !exp {
        // A whole number: it must be exactly a double (its size at most 2^53).
        let t = f[i..].trim_start_matches('0');
        let n = if t.is_empty() {
            0
        } else if t.len() > 16 {
            return None;
        } else {
            t.parse::<u64>().ok()?
        };
        if n > 9007199254740992 {
            return None;
        }
        let n = n as f64;
        return Some(if i == 1 && n != 0.0 { -n } else { n });
    }
    let n: f64 = f.parse().ok()?;
    n.is_finite().then_some(n)
}

/// One value of a row written as NetLogo's csv extension writes it (Commons CSV's minimal
/// quoting): quoted when empty and first in its row; when first in its row and its first
/// character is not a letter or digit; when its first character is `#` or below (`!`, a space,
/// a tab, a line break, ...); when it holds the delimiter, a quote or a line break; when its last
/// character is a space or below. Quotes inside are doubled.
pub(super) fn print_value(text: &str, delimiter: char, new_record: bool, out: &mut String) {
    let quote = match text.chars().next() {
        None => new_record,
        Some(c) => {
            let first_odd =
                new_record && (c < '0' || (c > '9' && c < 'A') || (c > 'Z' && c < 'a') || c > 'z');
            if first_odd || c <= '#' {
                true
            } else {
                text.chars()
                    .any(|c| c == '\n' || c == '\r' || c == '"' || c == delimiter)
                    || text.chars().next_back().is_some_and(|c| c <= ' ')
            }
        }
    };
    if quote {
        out.push('"');
        for c in text.chars() {
            if c == '"' {
                out.push('"');
            }
            out.push(c);
        }
        out.push('"');
    } else {
        out.push_str(text);
    }
}
