//! What the check of a submission may run: the open model's own code, and plain values.
//!
//! A submission says how to make its runs and snapshots again: the setup and go code, the
//! buttons pressed, the settings and the monitors' reporters. All of it is text from the
//! student's file, and an experiment runs every piece of it as code, the settings too
//! (`set name value`). So none of it is run as it stands: [`OwnCode`] gives the open model's own
//! text in its place, or a plain value written out again, or why the check doesn't run it.

use std::path::Path;

use logos_experiment::classroom::{LockedValue, LogEvent, Preset, SEED, Snapshot, same_literal};
use logos_nlogox::WidgetData;
use logos_nlogox::widgets::{AgentKind, netlogo_string};
use logos_syntax::SyntaxKind;

use super::SubmittedRun;

/// The extensions that run no text as code. A model that uses another one may: `py:run`,
/// `sr:run`, `ls:ask` and their like take code as a string.
const RUN_NO_TEXT: &[&str] = &[
    "array",
    "bitmap",
    "csv",
    "gis",
    "landscape",
    "matrix",
    "multiplex",
    "nw",
    "palette",
    "profiler",
    "rnd",
    "sound",
    "table",
    "time",
    "vid",
    "view2.5d",
];

/// The open model's code and settings, which a submission's are held against.
pub struct OwnCode {
    /// The code of the observer's buttons.
    buttons: Vec<String>,
    /// The monitors' reporters.
    monitors: Vec<String>,
    settings: Vec<Setting>,
    /// Every value the instructor's presets give a setting, as NetLogo literals.
    presets: Vec<(String, String)>,
    /// What in the model may run text as code (`run`, say), if anything does.
    runs_text: Option<String>,
}

/// A global variable of the model's interface.
struct Setting {
    name: String,
    kind: Kind,
    /// The values the model itself gives it: the widget's own, and a chooser's choices.
    own: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Number,
    Switch,
    Chooser,
    Text,
    /// An input box for commands or a reporter.
    Code,
}

impl OwnCode {
    /// Of the model `text` in the folder `dir`, with the instructor's `presets` and the files that
    /// go beside the model, `beside`: an included file is one of them, or isn't there.
    pub fn of(text: &str, dir: &Path, beside: &[String], presets: &[Preset]) -> OwnCode {
        let mut own = OwnCode {
            buttons: Vec::new(),
            monitors: Vec::new(),
            settings: Vec::new(),
            presets: Vec::new(),
            runs_text: None,
        };
        for p in presets {
            let mut give = |name: &str, value: &str| {
                own.presets.push((name.to_owned(), value.trim().to_owned()));
            };
            for l in &p.locked {
                give(&l.name, &l.value);
            }
            for v in &p.parameters {
                v.values.iter().for_each(|x| give(&v.name, x));
            }
            for c in &p.choices {
                give(&c.name, &c.value);
                c.values.iter().for_each(|x| give(&c.name, x));
            }
        }
        let Ok(n) = logos_nlogox::Nlogox::parse(text.to_owned()) else {
            return own;
        };
        let mut code = vec![n.code().unwrap_or_default()];
        for w in n.typed_widgets() {
            let (name, kind, values) = match w.data {
                WidgetData::Button {
                    source, agent_kind, ..
                } => {
                    code.push(source.clone());
                    if agent_kind == AgentKind::Observer {
                        own.buttons.push(source.trim().to_owned());
                    }
                    continue;
                }
                WidgetData::Monitor { source, .. } => {
                    code.push(source.clone());
                    own.monitors.push(source.trim().to_owned());
                    continue;
                }
                WidgetData::Plot {
                    setup,
                    update,
                    pens,
                    ..
                } => {
                    code.extend([setup, update]);
                    code.extend(pens.into_iter().flat_map(|p| [p.setup, p.update]));
                    continue;
                }
                WidgetData::Slider {
                    variable,
                    min,
                    max,
                    step,
                    value,
                    ..
                } => {
                    code.extend([min, max, step]);
                    let value = logos_protocol::display::number(value);
                    (variable, Kind::Number, vec![value])
                }
                WidgetData::Switch { variable, on } => {
                    (variable, Kind::Switch, vec![on.to_string()])
                }
                WidgetData::Chooser {
                    variable, choices, ..
                } => (
                    variable,
                    Kind::Chooser,
                    choices.into_iter().map(|c| c.code).collect(),
                ),
                WidgetData::Input {
                    variable,
                    input_type,
                    value,
                    ..
                } => match input_type.as_str() {
                    "number" | "color" => (variable, Kind::Number, vec![value.trim().to_owned()]),
                    "string" => (variable, Kind::Text, vec![netlogo_string(&value)]),
                    _ => (variable, Kind::Code, vec![netlogo_string(&value)]),
                },
                _ => continue,
            };
            own.settings.push(Setting {
                name,
                kind,
                own: values,
            });
        }
        for f in beside
            .iter()
            .filter(|f| f.to_ascii_lowercase().ends_with(".nls"))
        {
            match std::fs::read_to_string(dir.join(f)) {
                Ok(t) => code.push(t),
                Err(_) => own.runs_text = Some(f.clone()),
            }
        }
        // A native block's code is in comments, for NetLogo: it is read as the native engine has it.
        let native = |c: &str| runs_text(&logos_syntax::native::view(c).code, beside);
        if let Some(word) = code
            .iter()
            .find_map(|c| runs_text(c, beside).or_else(|| native(c)))
        {
            own.runs_text = Some(word);
        }
        own
    }

    /// The snapshot with the open model's code and plain values only, or why it isn't run again.
    pub fn snapshot(&self, s: &Snapshot) -> Result<Snapshot, String> {
        let setup = self
            .command(&s.setup, "setup")
            .ok_or("its setup code isn't in the open model")?;
        let go = self
            .command(&s.go, "go")
            .ok_or("its go code isn't in the open model")?;
        let settings = s
            .settings
            .iter()
            .map(|l| self.setting(&l.name, &l.value))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .map(|(name, value)| LockedValue { name, value })
            .collect();
        let mut log = Vec::new();
        for e in &s.log {
            let (name, value) = match e.kind.as_str() {
                "set" => self.setting(&e.name, &e.value)?,
                "press" => {
                    let source = self.buttons.iter().find(|b| **b == e.value.trim());
                    let source = source.ok_or_else(|| {
                        format!("the button {} isn't in the open model", short(&e.name))
                    })?;
                    (e.name.clone(), source.clone())
                }
                _ => return Err(format!("{} isn't a setting or a button", short(&e.name))),
            };
            log.push(LogEvent {
                name,
                value,
                ..e.clone()
            });
        }
        let mut monitors = s.monitors.clone();
        for m in &mut monitors {
            let reporter = m.reporter.trim();
            m.reporter = self
                .monitors
                .iter()
                .find(|r| *r == reporter)
                .cloned()
                .ok_or_else(|| {
                    format!("the monitor {} isn't in the open model", short(&m.label))
                })?;
        }
        Ok(Snapshot {
            setup,
            go,
            settings,
            log,
            monitors,
            ..s.clone()
        })
    }

    /// The run with plain values and the open model's own only, or why it isn't run again.
    pub fn run(&self, r: &SubmittedRun) -> Result<SubmittedRun, String> {
        let settings = r
            .settings
            .iter()
            .map(|(name, value)| {
                if name.eq_ignore_ascii_case(SEED) {
                    return is_number(value.trim())
                        .then(|| (SEED.to_owned(), value.trim().to_owned()))
                        .ok_or_else(|| "its seed isn't a number".to_owned());
                }
                self.setting(name, value)
            })
            .collect::<Result<_, _>>()?;
        Ok(SubmittedRun {
            settings,
            ..r.clone()
        })
    }

    /// The model's own text for `code`: a button's, or the procedure `name`, which the check of an
    /// experiment's runs calls as well.
    fn command(&self, code: &str, name: &str) -> Option<String> {
        let code = code.trim();
        if code == name {
            return Some(name.to_owned());
        }
        self.buttons.iter().find(|b| *b == code).cloned()
    }

    /// The setting `name` and its value `literal`, both as this model or this file writes them.
    fn setting(&self, name: &str, literal: &str) -> Result<(String, String), String> {
        let literal = literal.trim();
        let widget = self
            .settings
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(name.trim()));
        let presets = || {
            self.presets
                .iter()
                .filter(|(n, _)| n.eq_ignore_ascii_case(name.trim()))
        };
        let own_name = match (widget, presets().next()) {
            (Some(s), _) => s.name.clone(),
            (None, Some((n, _))) => n.clone(),
            (None, None) => {
                return Err(format!("{} isn't a setting of the open model", short(name)));
            }
        };
        let text = string_literal(literal);
        let same = |own: &&String| {
            same_literal(own, literal) || text.is_some() && string_literal(own) == text
        };
        let own = widget
            .into_iter()
            .flat_map(|s| &s.own)
            .chain(presets().map(|(_, v)| v))
            .find(same);
        if let Some(own) = own {
            return Ok((own_name, own.clone()));
        }
        let wrong = |what: &str| Err(format!("{own_name} has a value {what} can't have"));
        let value = match widget.map(|s| s.kind) {
            Some(Kind::Number) if is_number(literal) => literal.to_owned(),
            Some(Kind::Number) => return wrong("its slider or number box"),
            Some(Kind::Switch) if matches!(literal, "true" | "false") => literal.to_owned(),
            Some(Kind::Switch) => return wrong("its switch"),
            Some(Kind::Chooser) => return wrong("its chooser"),
            Some(Kind::Code) => {
                return Err(format!(
                    "{own_name} is an input box for code, and the code in it isn't the open model's"
                ));
            }
            Some(Kind::Text) => match (text, &self.runs_text) {
                (Some(t), None) => t,
                (Some(_), Some(word)) => {
                    return Err(format!(
                        "{own_name} has text that isn't the open model's, and the model may run \
                         text as code (`{}`)",
                        short(word)
                    ));
                }
                (None, _) => return wrong("its input box"),
            },
            None if is_number(literal) || matches!(literal, "true" | "false") => literal.to_owned(),
            None => {
                return Err(format!(
                    "{own_name} has a value that isn't the open model's"
                ));
            }
        };
        Ok((own_name, value))
    }
}

/// What in `code` may run text as code: `run`, `runresult`, a primitive of an extension not known
/// to run none, or an included file the check can't read.
fn runs_text(code: &str, beside: &[String]) -> Option<String> {
    let (tokens, _) = logos_syntax::lexer::lex(code);
    let mut including = false;
    for t in tokens {
        let text = &code[t.span];
        if including && t.kind == SyntaxKind::STRING {
            let file = text.trim_matches('"').replace('\\', "/");
            if !beside.iter().any(|b| b.replace('\\', "/") == file) {
                return Some(file);
            }
        }
        if matches!(
            t.kind,
            SyntaxKind::STRING | SyntaxKind::COMMENT | SyntaxKind::WHITESPACE
        ) {
            continue;
        }
        let word = text.to_ascii_lowercase();
        if word == "run" || word == "runresult" {
            return Some(word);
        }
        if let Some((extension, primitive)) = word.split_once(':')
            && !extension.is_empty()
            && !primitive.is_empty()
            && !RUN_NO_TEXT.contains(&extension)
        {
            return Some(word);
        }
        including = word == "__includes" || including && word != "]";
    }
    None
}

/// Whether `text` is a number alone: digits with a point, a sign and an exponent at most.
fn is_number(text: &str) -> bool {
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let text = text.strip_prefix('-').unwrap_or(text);
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((m, e)) => (m, Some(e.strip_prefix(['-', '+']).unwrap_or(e))),
        None => (text, None),
    };
    let (whole, part) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    digits(whole)
        && digits(part)
        && !(whole.is_empty() && part.is_empty())
        && exponent.is_none_or(|e| !e.is_empty() && digits(e))
}

/// `literal`, one string and nothing after it, written out again; `None` for anything else.
fn string_literal(literal: &str) -> Option<String> {
    let inside = literal.strip_prefix('"')?.strip_suffix('"')?;
    let mut text = String::new();
    let mut chars = inside.chars();
    while let Some(c) = chars.next() {
        text.push(match c {
            '"' => return None,
            '\\' => match chars.next()? {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                c @ ('\\' | '"') => c,
                _ => return None,
            },
            // The app writes a line break in an input box's text as it is.
            '\n' | '\r' | '\t' => c,
            c if c.is_control() => return None,
            c => c,
        });
    }
    Some(netlogo_string(&text))
}

/// A name from the student's file, for a message: on one line, and not at any length.
fn short(name: &str) -> String {
    let line = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= 60 {
        return line;
    }
    line.chars().take(60).chain(['…']).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_a_number_alone() {
        for ok in ["5", "-5", "0.25", ".5", "5.", "1e-7", "1E+21"] {
            assert!(is_number(ok), "{ok}");
        }
        for no in [
            "", "-", ".", "e5", "1e", "5 crt 1", "5\ncrt 1", "inf", "NaN", "1d", "--5", "5 ",
        ] {
            assert!(!is_number(no), "{no:?}");
        }
    }

    #[test]
    fn a_string_is_one_literal_and_nothing_after_it() {
        for (literal, written) in [
            (r#""greedy""#, r#""greedy""#),
            ("\"two\nlines\"", r#""two\nlines""#),
            (r#""a \"quote\" \\""#, r#""a \"quote\" \\""#),
        ] {
            assert_eq!(string_literal(literal).as_deref(), Some(written));
        }
        for no in [
            r#""a" crt 1 set x "b""#,
            r#""a\" crt 1"#,
            r#""a\""#,
            "greedy",
            r#"""#,
            "",
        ] {
            assert_eq!(string_literal(no), None, "{no}");
        }
    }

    #[test]
    fn what_may_run_text_is_found_outside_comments_and_strings() {
        let beside = ["src/a.nls".to_owned()];
        let found = |code: &str| runs_text(code, &beside);
        assert_eq!(found("to go ; run it\n print \"run\" tick end"), None);
        assert_eq!(found("extensions [ table ] to go table:clear t end"), None);
        assert_eq!(found("to go RUN code end").as_deref(), Some("run"));
        assert_eq!(found("to go py:run code end").as_deref(), Some("py:run"));
        assert_eq!(
            found("to go other:thing code end").as_deref(),
            Some("other:thing")
        );
        assert_eq!(found("__includes [ \"src/a.nls\" ] to go end"), None);
        assert_eq!(
            found("__includes [ \"C:/b.nls\" ] to go end").as_deref(),
            Some("C:/b.nls")
        );
    }
}
