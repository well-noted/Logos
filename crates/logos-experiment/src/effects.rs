//! Swept values that can't change a run: a swept variable whose every use
//! in the code sits in a branch of an `if` or `ifelse` that the other swept variables' values
//! rule out (`intensification-return` inside `if crowding-limit > 1 [ ... ]` when
//! `crowding-limit` is 1), or that the code never uses. The runs that differ only in such a
//! variable's value repeat one another, so they can be left out.
//!
//! The reading is cautious: a condition is judged only when it compares variables the
//! experiment fixes or sweeps with literals (`=`, `!=`, `<`, `>`, `<=`, `>=`, `not`, `and`,
//! `or`, parentheses, a switch on its own); anything else counts as possibly true, so a use is
//! only ruled out when its branch surely isn't taken.

use logos_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};
use serde::Serialize;

use crate::behaviorspace::Experiment;

/// The file in a results folder that records the findings and whether their repeats were left
/// out.
pub const RECORD_FILE: &str = "ineffective.json";

/// A swept variable with no effect under some settings of the others.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub variable: String,
    /// The other swept variables' values under which it has no effect; empty when the code
    /// never uses it.
    pub when: Vec<(String, String)>,
    /// The code that rules its uses out: each condition, as written.
    pub code: Vec<String>,
    /// Runs (by number, repetitions counted) that repeat another: the same settings but this
    /// variable's value, which isn't its first.
    pub repeats: Vec<u64>,
}

/// The findings for `experiment`, given the model's code and its included files.
pub fn ineffective(sources: &[&str], experiment: &Experiment) -> Vec<Finding> {
    let swept: Vec<&crate::behaviorspace::Variable> = experiment
        .variables
        .iter()
        .filter(|v| v.values.len() > 1)
        .collect();
    if swept.is_empty() || !experiment.sub_experiments.is_empty() {
        return Vec::new();
    }
    let trees: Vec<SyntaxNode> = sources
        .iter()
        .map(|s| logos_syntax::parse(s).syntax())
        .collect();
    // The experiment's own commands use variables too (`random-seed (1000 + replicate)`).
    let commands = [
        experiment.setup.as_str(),
        experiment.go.as_str(),
        experiment.exit_condition.as_str(),
        experiment.run_metrics_condition.as_str(),
    ]
    .join("\n")
        + "\n"
        + &experiment.metrics.join("\n");
    let runs = experiment.runs();
    let mut out = Vec::new();
    for x in &swept {
        // BehaviorSpace seeds each run from `random-seed`, which the code needn't name.
        if mentions(&commands, &x.name) || x.name.eq_ignore_ascii_case(crate::classroom::SEED) {
            continue;
        }
        let mut uses: Vec<Vec<Guard>> = Vec::new();
        for t in &trees {
            for body in t.descendants().filter(|n| n.kind() == SyntaxKind::BODY) {
                walk(&body, &x.name, &mut Vec::new(), &mut uses);
            }
        }
        // The swept variables the uses' conditions read, and every combination of theirs.
        let mut readers: Vec<&crate::behaviorspace::Variable> = Vec::new();
        for g in uses.iter().flatten() {
            for name in g.names() {
                if let Some(v) = swept.iter().find(|v| v.name.eq_ignore_ascii_case(&name))
                    && !v.name.eq_ignore_ascii_case(&x.name)
                    && !readers.iter().any(|r| r.name == v.name)
                {
                    readers.push(v);
                }
            }
        }
        let count: usize = readers.iter().map(|v| v.values.len()).product();
        if count > 4096 {
            continue;
        }
        for i in 0..count {
            let mut k = i;
            let when: Vec<(String, String)> = readers
                .iter()
                .map(|v| {
                    let value = v.values[k % v.values.len()].clone();
                    k /= v.values.len();
                    (v.name.clone(), value)
                })
                .collect();
            let known = |name: &str| -> Option<Value> {
                when.iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case(name))
                    .map(|(_, v)| v.as_str())
                    .or_else(|| {
                        experiment
                            .variables
                            .iter()
                            .find(|v| v.values.len() == 1 && v.name.eq_ignore_ascii_case(name))
                            .map(|v| v.values[0].as_str())
                    })
                    .map(Value::of_literal)
            };
            let dead = |u: &Vec<Guard>| u.iter().any(|g| g.eval(&known) == Some(!g.taken));
            if !uses.iter().all(dead) {
                continue;
            }
            let mut code: Vec<String> = Vec::new();
            for u in &uses {
                if let Some(g) = u.iter().find(|g| g.eval(&known) == Some(!g.taken)) {
                    let text = g.describe();
                    if !code.contains(&text) {
                        code.push(text);
                    }
                }
            }
            let repeats: Vec<u64> = runs
                .iter()
                .filter(|r| {
                    let get = |name: &str| {
                        r.values
                            .iter()
                            .find(|(n, _)| n.eq_ignore_ascii_case(name))
                            .map(|(_, v)| v.as_str())
                    };
                    when.iter().all(|(n, v)| get(n) == Some(v.as_str()))
                        && get(&x.name) != Some(x.values[0].as_str())
                })
                .map(|r| r.run_number)
                .collect();
            if !repeats.is_empty() {
                out.push(Finding {
                    variable: x.name.clone(),
                    when,
                    code,
                    repeats,
                });
            }
        }
    }
    out
}

/// The runs to keep when the repeats are left out: one row per combination of the swept
/// variables (repetitions aside), each a list of literals in `names`' order.
pub fn kept_rows(experiment: &Experiment, findings: &[Finding]) -> (Vec<String>, Vec<Vec<String>>) {
    let mut once = experiment.clone();
    once.repetitions = 1;
    let names: Vec<String> = experiment
        .variables
        .iter()
        .filter(|v| v.values.len() > 1)
        .map(|v| v.name.clone())
        .collect();
    let left: Vec<Vec<(String, String)>> = findings
        .iter()
        .flat_map(|f| {
            experiment
                .runs()
                .into_iter()
                .filter(|r| f.repeats.contains(&r.run_number))
                .map(|r| r.values)
                .collect::<Vec<_>>()
        })
        .collect();
    let rows = once
        .runs()
        .into_iter()
        .filter(|r| !left.contains(&r.values))
        .map(|r| {
            names
                .iter()
                .map(|n| {
                    r.values
                        .iter()
                        .find(|(m, _)| m == n)
                        .map(|(_, v)| v.clone())
                        .unwrap_or_default()
                })
                .collect()
        })
        .collect();
    (names, rows)
}

/// Whether `text` uses `name` as a word (NetLogo names are case-insensitive).
fn mentions(text: &str, name: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let name = name.to_ascii_lowercase();
    let word = |c: char| c.is_alphanumeric() || "-_?!.%*<>=+/:'".contains(c);
    lower.match_indices(&name).any(|(i, _)| {
        let before = lower[..i].chars().next_back();
        let after = lower[i + name.len()..].chars().next();
        !before.is_some_and(word) && !after.is_some_and(word)
    })
}

/// The condition of an `if` or `ifelse` around a use, and which branch the use is in.
#[derive(Debug, Clone)]
struct Guard {
    keyword: String,
    tokens: Vec<String>,
    taken: bool,
}

impl Guard {
    fn names(&self) -> Vec<String> {
        self.tokens
            .iter()
            .filter(|t| t.chars().next().is_some_and(|c| c.is_alphabetic()))
            .cloned()
            .collect()
    }

    fn describe(&self) -> String {
        let cond = self.tokens.join(" ").replace("( ", "(").replace(" )", ")");
        if self.taken {
            format!("{} {cond} [ ... ]", self.keyword)
        } else {
            format!("{} {cond} [ ... ] [ ... ] (the second block)", self.keyword)
        }
    }

    /// The condition's value, if the values known decide it.
    fn eval(&self, known: &dyn Fn(&str) -> Option<Value>) -> Option<bool> {
        let mut p = Cond {
            t: &self.tokens,
            i: 0,
            known,
        };
        let v = p.or();
        if p.i != self.tokens.len() {
            return None;
        }
        match v {
            Value::Bool(b) => Some(b),
            _ => None,
        }
    }
}

/// Collects `x`'s uses in `node`, each with the guards around it.
fn walk(node: &SyntaxNode, x: &str, guards: &mut Vec<Guard>, uses: &mut Vec<Vec<Guard>>) {
    let children: Vec<SyntaxElement> = node
        .children_with_tokens()
        .filter(|c| !c.kind().is_trivia())
        .collect();
    let bracket = |e: &SyntaxElement| e.kind() == SyntaxKind::BRACKET_GROUP;
    let mut i = 0;
    while i < children.len() {
        match &children[i] {
            SyntaxElement::Token(t) if t.kind() == SyntaxKind::IDENT => {
                let word = t.text().to_ascii_lowercase();
                if word == x.to_ascii_lowercase() {
                    uses.push(guards.clone());
                } else if matches!(word.as_str(), "if" | "ifelse" | "ifelse-value") {
                    let mut j = i + 1;
                    while j < children.len() && !bracket(&children[j]) {
                        j += 1;
                    }
                    if j < children.len() {
                        // The condition itself, at this level.
                        for c in &children[i + 1..j] {
                            visit(c, x, guards, uses);
                        }
                        let tokens = flatten(&children[i + 1..j]);
                        let mut guard = |taken: bool, block: &SyntaxElement| {
                            guards.push(Guard {
                                keyword: word.clone(),
                                tokens: tokens.clone(),
                                taken,
                            });
                            if let SyntaxElement::Node(n) = block {
                                walk(n, x, guards, uses);
                            }
                            guards.pop();
                        };
                        guard(true, &children[j]);
                        if word != "if" && j + 1 < children.len() && bracket(&children[j + 1]) {
                            guard(false, &children[j + 1]);
                            i = j + 2;
                        } else {
                            i = j + 1;
                        }
                        continue;
                    }
                }
            }
            SyntaxElement::Node(n) => walk(n, x, guards, uses),
            _ => {}
        }
        i += 1;
    }
}

fn visit(e: &SyntaxElement, x: &str, guards: &mut Vec<Guard>, uses: &mut Vec<Vec<Guard>>) {
    match e {
        SyntaxElement::Token(t) => {
            if t.kind() == SyntaxKind::IDENT && t.text().eq_ignore_ascii_case(x) {
                uses.push(guards.clone());
            }
        }
        SyntaxElement::Node(n) => walk(n, x, guards, uses),
    }
}

/// The tokens of a condition, parentheses included, without whitespace and comments.
fn flatten(elements: &[SyntaxElement]) -> Vec<String> {
    let mut out = Vec::new();
    for e in elements {
        match e {
            SyntaxElement::Token(t) if !t.kind().is_trivia() => out.push(t.text().to_owned()),
            SyntaxElement::Token(_) => {}
            SyntaxElement::Node(n) => out.extend(
                n.descendants_with_tokens()
                    .filter_map(|d| d.into_token())
                    .filter(|t| !t.kind().is_trivia())
                    .map(|t| t.text().to_owned()),
            ),
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Num(f64),
    Str(String),
    Bool(bool),
    Unknown,
}

impl Value {
    fn of_literal(s: &str) -> Value {
        let t = s.trim();
        if let Ok(n) = t.parse::<f64>() {
            Value::Num(n)
        } else if t.eq_ignore_ascii_case("true") {
            Value::Bool(true)
        } else if t.eq_ignore_ascii_case("false") {
            Value::Bool(false)
        } else if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
            Value::Str(t[1..t.len() - 1].to_owned())
        } else {
            Value::Unknown
        }
    }
}

/// A small reader of conditions over known values.
struct Cond<'a> {
    t: &'a [String],
    i: usize,
    known: &'a dyn Fn(&str) -> Option<Value>,
}

impl Cond<'_> {
    fn peek(&self) -> Option<String> {
        self.t.get(self.i).map(|s| s.to_ascii_lowercase())
    }

    fn or(&mut self) -> Value {
        let mut v = self.and();
        while self.peek().as_deref() == Some("or") {
            self.i += 1;
            let w = self.and();
            v = match (v, w) {
                (Value::Bool(true), _) | (_, Value::Bool(true)) => Value::Bool(true),
                (Value::Bool(false), Value::Bool(false)) => Value::Bool(false),
                _ => Value::Unknown,
            };
        }
        v
    }

    fn and(&mut self) -> Value {
        let mut v = self.not();
        while self.peek().as_deref() == Some("and") {
            self.i += 1;
            let w = self.not();
            v = match (v, w) {
                (Value::Bool(false), _) | (_, Value::Bool(false)) => Value::Bool(false),
                (Value::Bool(true), Value::Bool(true)) => Value::Bool(true),
                _ => Value::Unknown,
            };
        }
        v
    }

    fn not(&mut self) -> Value {
        if self.peek().as_deref() == Some("not") {
            self.i += 1;
            return match self.not() {
                Value::Bool(b) => Value::Bool(!b),
                _ => Value::Unknown,
            };
        }
        self.compare()
    }

    fn compare(&mut self) -> Value {
        let a = self.atom();
        let Some(op) = self.peek() else { return a };
        if !matches!(op.as_str(), "=" | "!=" | "<" | ">" | "<=" | ">=") {
            return a;
        }
        self.i += 1;
        let b = self.atom();
        use std::cmp::Ordering::*;
        let ord = match (&a, &b) {
            (Value::Num(x), Value::Num(y)) => x.partial_cmp(y),
            (Value::Str(x), Value::Str(y)) => Some(x.cmp(y)),
            (Value::Bool(x), Value::Bool(y)) if matches!(op.as_str(), "=" | "!=") => Some(x.cmp(y)),
            _ => None,
        };
        match (ord, op.as_str()) {
            (None, _) => Value::Unknown,
            (Some(o), "=") => Value::Bool(o == Equal),
            (Some(o), "!=") => Value::Bool(o != Equal),
            (Some(o), "<") => Value::Bool(o == Less),
            (Some(o), ">") => Value::Bool(o == Greater),
            (Some(o), "<=") => Value::Bool(o != Greater),
            (Some(o), _) => Value::Bool(o != Less),
        }
    }

    fn atom(&mut self) -> Value {
        let Some(tok) = self.t.get(self.i).cloned() else {
            return Value::Unknown;
        };
        self.i += 1;
        if tok == "(" {
            let v = self.or();
            if self.peek().as_deref() == Some(")") {
                self.i += 1;
                return v;
            }
            // Something this reader doesn't follow: stop here, undecided.
            self.i = self.t.len() + 1;
            return Value::Unknown;
        }
        match Value::of_literal(&tok) {
            Value::Unknown if tok.chars().next().is_some_and(|c| c.is_alphabetic()) => {
                (self.known)(&tok).unwrap_or(Value::Unknown)
            }
            v => v,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::behaviorspace::find_experiment_full;

    const CODE: &str = r#"
globals [ harvest ]
to go
  if crowding-limit > 1 [
    set harvest harvest * (1 + intensification-return)
  ]
  ifelse policy = "open" [ set harvest harvest + 1 ] [ set harvest harvest - quota ]
  if fertility > 0.5 and not drought? [ set harvest harvest + bonus ]
end
"#;

    fn experiment(values: &str) -> Experiment {
        let xml = format!(
            r#"<experiments><experiment name="E" repetitions="2" sequentialRunOrder="true" runMetricsEveryStep="false">
  <setup>setup</setup><go>go</go><metrics><metric>harvest</metric></metrics>
  <constants>{values}</constants></experiment></experiments>"#
        );
        find_experiment_full(&xml, "E").unwrap()
    }

    fn set(name: &str, values: &[&str]) -> String {
        let vs: String = values
            .iter()
            .map(|v| format!("<value value=\"{}\"></value>", v.replace('"', "&quot;")))
            .collect();
        format!("<enumeratedValueSet variable=\"{name}\">{vs}</enumeratedValueSet>")
    }

    /// `intensification-return` does nothing when `crowding-limit` is 1.
    #[test]
    fn a_value_inside_a_branch_the_others_rule_out_has_no_effect() {
        let e = experiment(
            &(set("crowding-limit", &["1", "2", "3"])
                + &set("intensification-return", &["0.1", "0.2", "0.3"])),
        );
        let f = ineffective(&[CODE], &e);
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(f[0].variable, "intensification-return");
        assert_eq!(f[0].when, [("crowding-limit".to_string(), "1".to_string())]);
        assert_eq!(f[0].code, ["if crowding-limit > 1 [ ... ]"]);
        // crowding-limit 1 with 0.2 and 0.3, twice each: runs 3-6.
        assert_eq!(f[0].repeats, [3, 4, 5, 6]);
        let (names, rows) = kept_rows(&e, &f);
        assert_eq!(names, ["crowding-limit", "intensification-return"]);
        assert_eq!(rows.len(), 9 - 2);
        assert!(!rows.contains(&vec!["1".to_string(), "0.2".to_string()]));
    }

    /// A sweep's seeds (`random-seed` 1 to N) change every run though the code never names
    /// the variable.
    #[test]
    fn the_seed_is_never_without_effect() {
        let e = experiment(&set("random-seed", &["1", "2", "3"]));
        assert!(ineffective(&[CODE], &e).is_empty());
    }

    #[test]
    fn the_second_block_of_ifelse_and_combined_conditions() {
        let e =
            experiment(&(set("policy", &["\"open\"", "\"closed\""]) + &set("quota", &["1", "2"])));
        let f = ineffective(&[CODE], &e);
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(f[0].variable, "quota");
        assert_eq!(f[0].when, [("policy".to_string(), "\"open\"".to_string())]);
        assert_eq!(
            f[0].code,
            ["ifelse policy = \"open\" [ ... ] [ ... ] (the second block)"]
        );
        // A condition on a variable the experiment doesn't set can't be decided.
        let e = experiment(&set("fertility", &["0.2", "0.8"]));
        assert!(ineffective(&[CODE], &e).is_empty());
        // drought? on: the bonus never matters, whatever the fertility.
        let e = experiment(
            &(set("fertility", &["0.8"])
                + &set("bonus", &["1", "2"])
                + &set("drought?", &["true", "false"])),
        );
        let f = ineffective(&[CODE], &e);
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(f[0].variable, "bonus");
        assert_eq!(f[0].when, [("drought?".to_string(), "true".to_string())]);
    }

    #[test]
    fn a_variable_the_code_never_uses_repeats_everywhere() {
        let e =
            experiment(&(set("unused-knob", &["1", "2"]) + &set("crowding-limit", &["1", "2"])));
        let f = ineffective(&[CODE], &e);
        let unused = f.iter().find(|x| x.variable == "unused-knob").unwrap();
        assert!(unused.when.is_empty() && unused.code.is_empty());
        assert_eq!(unused.repeats.len(), 4);
        // A variable the experiment's own commands use counts as used.
        let mut e = e;
        e.setup = "random-seed unused-knob\nsetup".into();
        assert!(
            ineffective(&[CODE], &e)
                .iter()
                .all(|x| x.variable != "unused-knob")
        );
    }
}
