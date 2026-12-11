//! The `sr` (Simple R) extension's primitives: R code run by the R on the
//! system's path, in a process of its own ([`super::external`]) that runs the engine's own
//! script (`sr.R`). What each primitive does is the extension's documentation and the answers
//! NetLogo 7.0.4 with its bundled extension gives (`crates/logos-native-bridge/tests/sr.rs`);
//! facts from research into the extension's source and into the rjson package it converts
//! values with (no code taken) say so where they are used.
//!
//! R's values come back as rjson writes them and NetLogo reads them: numbers to 15 significant
//! digits, NA, NaN and the infinities as text, a factor as its labels, a vector or list as a
//! list (a single value as itself), and one with names as a list of names with their values.
//! NetLogo's values go to R as rjson reads the JSON NetLogo's extension writes: a list of single
//! values of one kind as a vector, another list as a list, an agent as a list of its variables
//! by name, and nobody as NULL. What the R code prints goes to the model's output, line by line,
//! before the primitive that ran it is done.

use std::path::PathBuf;

use crate::code::Node;
use crate::eval::{Env, Error, Machine, Result};
use crate::value::{Agent, Value};

use super::Prim;
use super::exchange::{self, failed};
use super::external::{self, Failure, Process, Start};
use super::json::Json;

/// An `sr:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SrOp {
    Setup,
    Run,
    RunResult,
    Set,
    SetList,
    SetNamedList,
    SetDataFrame,
    SetAgent,
    SetAgentDataFrame,
    SetPlotDevice,
    RHome,
    ShowConsole,
    EnableDebug,
}

const NAMES: &[(&str, SrOp)] = &[
    ("sr:setup", SrOp::Setup),
    ("sr:run", SrOp::Run),
    ("sr:runresult", SrOp::RunResult),
    ("sr:set", SrOp::Set),
    ("sr:set-list", SrOp::SetList),
    ("sr:set-named-list", SrOp::SetNamedList),
    ("sr:set-data-frame", SrOp::SetDataFrame),
    ("sr:set-agent", SrOp::SetAgent),
    ("sr:set-agent-data-frame", SrOp::SetAgentDataFrame),
    ("sr:set-plot-device", SrOp::SetPlotDevice),
    ("sr:r-home", SrOp::RHome),
    ("sr:show-console", SrOp::ShowConsole),
    ("sr:__enable-debug", SrOp::EnableDebug),
];

impl SrOp {
    /// The `sr:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<SrOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| *n)
            .expect("every op has a name")
    }
}

/// The engine's script, which R runs.
const SCRIPT: &str = include_str!("sr.R");

/// The extension's name in its messages.
const LONG_NAME: &str = "SimpleR Extension";

/// A request's failure as the extension reports it.
fn failure(f: Failure) -> Error {
    match f {
        Failure::Halted => Error::Halted,
        Failure::Busy => failed(format!(
            "{LONG_NAME} is not responding. You can wait to see if it finishes what it's doing or restart it using sr:setup"
        )),
        Failure::Ended => {
            failed("Unable to read child process output. Try running the command again")
        }
    }
}

/// A double as NetLogo reads it from rjson's JSON: written to 15 significant digits, rounded
/// half to even as C's printf rounds, and read back (research into rjson's source, and
/// its answers for 110,008 doubles); zero without its sign, as rjson writes negative zero as
/// `-0`, which NetLogo reads as a whole number.
fn rjson(n: f64) -> f64 {
    if n == 0.0 {
        0.0
    } else if n.is_finite() {
        format!("{n:.14e}").parse().unwrap_or(n)
    } else {
        n
    }
}

/// A kind of single value, as R's vectors hold them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Number,
    Text,
    Logical,
}

/// An R value as rjson reads JSON, simplifying (research into rjson, and its answers): an
/// array of single values of one kind is a vector, and a vector of one value is that value;
/// another array is a list; an object is a list with names.
#[derive(Debug, Clone, PartialEq)]
enum R {
    Null,
    One(Kind, String),
    Vector(Kind, Vec<String>),
    List(Vec<R>),
    Named(Vec<(String, R)>),
}

fn r_value(json: &Json) -> R {
    match json {
        Json::Null => R::Null,
        Json::Bool(b) => R::One(Kind::Logical, (if *b { "TRUE" } else { "FALSE" }).into()),
        Json::Number(n) => R::One(Kind::Number, r_number(*n)),
        Json::String(s) => R::One(Kind::Text, r_string(s)),
        Json::Object(members) => R::Named(
            members
                .iter()
                .map(|(name, v)| (name.clone(), r_value(v)))
                .collect(),
        ),
        Json::Array(items) => {
            let values: Vec<R> = items.iter().map(r_value).collect();
            let kind = match values.first() {
                Some(R::One(kind, _)) => Some(*kind),
                _ => None,
            };
            match kind {
                Some(kind)
                    if values
                        .iter()
                        .all(|v| matches!(v, R::One(k, _) if *k == kind)) =>
                {
                    let mut literals: Vec<String> = values
                        .into_iter()
                        .map(|v| match v {
                            R::One(_, literal) => literal,
                            _ => unreachable!("checked to be single values"),
                        })
                        .collect();
                    if literals.len() == 1 {
                        R::One(kind, literals.pop().expect("one value"))
                    } else {
                        R::Vector(kind, literals)
                    }
                }
                _ => R::List(values),
            }
        }
    }
}

/// A double as R code that makes it exactly: a whole number in decimal, another in
/// hexadecimal, which R reads exactly (its decimal reading is off in the last place for some
/// numbers of extreme size), and one too small for that in decimal.
fn r_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
        return format!("{}", n as i64);
    }
    if n.abs() < f64::MIN_POSITIVE {
        return format!("{n:e}");
    }
    let bits = n.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i64 - 1023;
    let mantissa = bits & ((1 << 52) - 1);
    format!(
        "{}0x1.{mantissa:013x}p{exponent:+}",
        if n < 0.0 { "-" } else { "" }
    )
}

/// Text as an R string, all of it in ASCII: quotes, backslashes and line breaks escaped, and
/// every other character outside printable ASCII as a Unicode escape. rjson reads text only up
/// to a NUL, which R's strings can't hold.
fn r_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\0' => break,
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ' '..='~' => out.push(c),
            c if (c as u32) < 0x10000 => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push_str(&format!("\\U{{{:x}}}", c as u32)),
        }
    }
    out.push('"');
    out
}

/// R code that makes the value.
fn r_code(value: &R, out: &mut String) {
    match value {
        R::Null => out.push_str("NULL"),
        R::One(_, literal) => out.push_str(literal),
        // A long vector of numbers is read from one string, much faster than as R code.
        R::Vector(Kind::Number, literals) if literals.len() > 64 => {
            out.push_str("as.numeric(strsplit(\"");
            out.push_str(&literals.join(","));
            out.push_str("\", \",\", fixed = TRUE)[[1]])");
        }
        R::Vector(_, literals) => {
            out.push_str("c(");
            out.push_str(&literals.join(", "));
            out.push(')');
        }
        R::List(values) => {
            out.push_str("list(");
            for (i, v) in values.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                r_code(v, out);
            }
            out.push(')');
        }
        R::Named(members) if members.is_empty() => out.push_str("list()"),
        R::Named(members) => {
            out.push_str("structure(list(");
            for (i, (_, v)) in members.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                r_code(v, out);
            }
            out.push_str("), names = c(");
            for (i, (name, _)) in members.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&r_string(name));
            }
            out.push_str("))");
        }
    }
}

/// JSON as R code that makes what rjson makes of it.
fn r_of(json: &Json) -> String {
    let mut out = String::new();
    r_code(&r_value(json), &mut out);
    out
}

impl Machine<'_> {
    pub(super) fn exec_sr(&mut self, op: SrOp, args: &[Node], env: Env) -> Result<()> {
        let prim = Prim::Sr(op);
        match op {
            SrOp::Setup => self.sr_setup(),
            SrOp::Run => {
                let code = self.sr_strings(prim, args, env)?;
                self.sr_ask(&format!("list(kind = \"run\", code = {})", r_string(&code)))
                    .map(|_| ())
            }
            SrOp::Set => {
                let name = self.string_arg(prim, args, 0, env)?;
                let value = self.arg(args, 1, env)?;
                self.sr_process()?;
                // Nobody leaves the value out of the extension's message, which R reads as
                // NULL (research into the extension's source).
                let json = if value == Value::Nobody {
                    Json::Null
                } else {
                    self.exchange(&value, "R")?
                };
                self.sr_set(&name, &json)
            }
            SrOp::SetList => {
                let name = self.string_arg(prim, args, 0, env)?;
                let values = (1..args.len())
                    .map(|i| self.arg(args, i, env))
                    .collect::<Result<Vec<_>>>()?;
                self.sr_process()?;
                let json = self.exchange(&Value::list(values), "R")?;
                self.sr_set(&name, &json)
            }
            SrOp::SetNamedList | SrOp::SetDataFrame => {
                let name = self.string_arg(prim, args, 0, env)?;
                let (names, values) = self.sr_pairs(prim, args, env)?;
                self.sr_process()?;
                let names = Json::Array(names.into_iter().map(Json::String).collect());
                if op == SrOp::SetNamedList {
                    let values = self.exchange(&Value::list(values), "R")?;
                    self.sr_named(&name, &values, &names)
                } else {
                    // A column is a list, or a value alone in one.
                    let columns = values
                        .into_iter()
                        .map(|v| match v {
                            Value::List(_) => v,
                            other => Value::list(vec![other]),
                        })
                        .collect();
                    let columns = self.exchange(&Value::list(columns), "R")?;
                    self.sr_frame(&name, &columns, &names)
                }
            }
            SrOp::SetAgent | SrOp::SetAgentDataFrame => {
                let name = self.string_arg(prim, args, 0, env)?;
                let (columns, names, one) = self.sr_agents(prim, args, env)?;
                self.sr_process()?;
                let names = Json::Array(names.into_iter().map(Json::String).collect());
                if op == SrOp::SetAgent {
                    // One agent's values, or each variable's values of every agent.
                    let values = if one {
                        Json::Array(columns.into_iter().flatten().collect())
                    } else {
                        Json::Array(columns.into_iter().map(Json::Array).collect())
                    };
                    self.sr_named(&name, &values, &names)
                } else {
                    let columns = Json::Array(columns.into_iter().map(Json::Array).collect());
                    self.sr_frame(&name, &columns, &names)
                }
            }
            // The extension opens R's console and its window for plots only in NetLogo's
            // window; run headless, as here, they do nothing, with R started or not.
            // Debugging prints NetLogo's own messages, which the engine's script doesn't have.
            SrOp::SetPlotDevice | SrOp::ShowConsole | SrOp::EnableDebug => Ok(()),
            _ => unreachable!("{op:?} is a reporter"),
        }
    }

    pub(super) fn eval_sr(&mut self, op: SrOp, args: &[Node], env: Env) -> Result<Value> {
        let prim = Prim::Sr(op);
        let code = match op {
            SrOp::RunResult => self.sr_strings(prim, args, env)?,
            SrOp::RHome => "R.home()".into(),
            _ => unreachable!("{op:?} is a command"),
        };
        let answer = self.sr_ask(&format!(
            "list(kind = \"eval\", code = {})",
            r_string(&code)
        ))?;
        exchange::value_of(answer, LONG_NAME, rjson)
    }

    /// The inputs, each a string, as lines of code.
    fn sr_strings(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<String> {
        let lines = (0..args.len())
            .map(|i| self.string_arg(prim, args, i, env).map(|s| s.to_string()))
            .collect::<Result<Vec<_>>>()?;
        Ok(lines.join("\n"))
    }

    /// The names and values that follow the variable's name: each value with a name before it.
    fn sr_pairs(
        &mut self,
        prim: Prim,
        args: &[Node],
        env: Env,
    ) -> Result<(Vec<String>, Vec<Value>)> {
        if args.len().is_multiple_of(2) {
            return Err(failed("Each value must have a name."));
        }
        let mut names = Vec::new();
        let mut values = Vec::new();
        for i in (1..args.len()).step_by(2) {
            names.push(self.string_arg(prim, args, i, env)?.to_string());
            values.push(self.arg(args, i + 1, env)?);
        }
        Ok((names, values))
    }

    /// The agent or agentset input and the variables named after it: each variable's values,
    /// of the agent or of each agent in the set's order, as the extension gives them (an
    /// agentset by its name, an agent by its name and number, nobody left out: research into
    /// the extension's source); the names as given; and whether it was one agent.
    #[allow(clippy::type_complexity)]
    fn sr_agents(
        &mut self,
        prim: Prim,
        args: &[Node],
        env: Env,
    ) -> Result<(Vec<Vec<Json>>, Vec<String>, bool)> {
        let target = self.arg(args, 1, env)?;
        let names = (2..args.len())
            .map(|i| self.string_arg(prim, args, i, env).map(|s| s.to_string()))
            .collect::<Result<Vec<_>>>()?;
        let (agents, one) = match &target {
            Value::Turtle(w) => (vec![Agent::Turtle(*w)], true),
            Value::Patch(p) => (vec![Agent::Patch(*p)], true),
            Value::Link(k) => (vec![Agent::Link(*k)], true),
            Value::AgentSet(set) => (self.world.members(set), false),
            other => return Err(self.type_error(prim, "an agent or agentset", other)),
        };
        let mut columns = vec![Vec::new(); names.len()];
        for agent in agents {
            for (column, name) in columns.iter_mut().zip(&names) {
                let value = self.agent_variable(agent, name).ok_or_else(|| {
                    failed(format!(
                        "{} has no variable {}",
                        crate::dump::dump(self.world, &exchange::agent_value(agent), false),
                        name.to_uppercase()
                    ))
                })?;
                if let Some(json) = self.exchange_variable(&value, "R")? {
                    column.push(json);
                }
            }
        }
        Ok((columns, names, one))
    }

    fn sr_process(&mut self) -> Result<&mut Process> {
        self.io.sr.as_deref_mut().ok_or_else(|| {
            failed(
                "R process has not been started. Please run sr:setup first before any other SimpleR extension primitive",
            )
        })
    }

    /// `sr:setup`: starts `Rscript` from the system's path, in the model's folder (the user's
    /// home when it has none). It takes the place of the R already running once it has started.
    fn sr_setup(&mut self) -> Result<()> {
        // NetLogo first tries the path its SimpleR menu saved, which the native engine doesn't
        // have, then `Rscript` (research into the extension's source).
        let runs = external::command("Rscript")
            .arg("--version")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !runs {
            return Err(failed(format!(
                "We couldn't find an R executable file to run.  Please make sure R is installed on your system.  Then you can tell the {LONG_NAME} where it's located by opening the SimplerR Extension menu and selecting Configure to choose the location yourself or putting making sure Rscript is available on your PATH.\n"
            )));
        }
        let folder = self
            .io
            .directory
            .clone()
            .filter(|d| d.is_dir())
            .unwrap_or_else(|| {
                PathBuf::from(
                    std::env::var("USERPROFILE")
                        .or_else(|_| std::env::var("HOME"))
                        .unwrap_or_default(),
                )
            });
        // The script comes in an environment variable, which a short expression reads: no
        // file to write, and nothing in it for the command line to quote.
        let started = Process::start(
            "Rscript",
            &[],
            &["-e", "eval(parse(text = Sys.getenv('LOGOS_SR_SCRIPT')))"],
            &[("LOGOS_SR_SCRIPT", SCRIPT)],
            &folder,
            &self.io.halt,
        );
        match started {
            Ok((process, _)) => {
                self.io.sr = Some(Box::new(process));
                Ok(())
            }
            Err(Start::Halted) => Err(Error::Halted),
            Err(Start::Spawn(_) | Start::Ended(_)) => Err(failed(format!(
                "The {LONG_NAME} didn't want to start.  Make sure you are using version 4 of R.  You can also try to manually install the rjson package is installed for use by R: `install.packages(\"rjson\", repos = \"http://cran.us.r-project.org\", quiet = TRUE)`."
            ))),
        }
    }

    fn sr_set(&mut self, name: &str, value: &Json) -> Result<()> {
        self.sr_ask(&format!(
            "list(kind = \"set\", name = {}, value = {})",
            r_string(name),
            r_of(value)
        ))
        .map(|_| ())
    }

    fn sr_named(&mut self, name: &str, values: &Json, names: &Json) -> Result<()> {
        self.sr_ask(&format!(
            "list(kind = \"named\", name = {}, values = {}, names = {})",
            r_string(name),
            r_of(values),
            r_of(names)
        ))
        .map(|_| ())
    }

    fn sr_frame(&mut self, name: &str, columns: &Json, names: &Json) -> Result<()> {
        self.sr_ask(&format!(
            "list(kind = \"frame\", name = {}, columns = {}, names = {})",
            r_string(name),
            r_of(columns),
            r_of(names)
        ))
        .map(|_| ())
    }

    /// Sends a request to R and reports its value; R's error as the extension reports it.
    fn sr_ask(&mut self, request: &str) -> Result<Json> {
        self.sr_process()?;
        let mut process = self.io.sr.take().expect("an R");
        let answer = process.ask(self.io, request);
        self.io.sr = Some(process);
        exchange::answer(answer.map_err(failure)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_as_rjson_writes() {
        // Ties at the fifteenth digit go to the even digit, as C's printf rounds them.
        assert_eq!(rjson(878054165299544.5), 878054165299544.0);
        assert_eq!(rjson(-649167519228116.5), -649167519228116.0);
        assert_eq!(rjson(6897011155832815.0), 6897011155832820.0);
        assert_eq!(rjson(2.0 / 3.0), 0.666666666666667);
        assert_eq!(rjson(-0.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(rjson(f64::MAX), f64::INFINITY);
        assert_eq!(rjson(5e-324), 5e-324);
    }

    #[test]
    fn reads_json_as_rjson_does() {
        let json = |text: &str| external::parse(text).unwrap();
        assert_eq!(r_of(&json("[1,2,3]")), "c(1, 2, 3)");
        assert_eq!(r_of(&json("[1]")), "1");
        assert_eq!(r_of(&json("[[1],[2]]")), "c(1, 2)");
        assert_eq!(r_of(&json("[1,[2,3]]")), "list(1, c(2, 3))");
        assert_eq!(r_of(&json("[true,1]")), "list(TRUE, 1)");
        assert_eq!(r_of(&json("[]")), "list()");
        assert_eq!(r_of(&json("[null]")), "list(NULL)");
        assert_eq!(r_of(&json("{}")), "list()");
        assert_eq!(
            r_of(&json("{\"a\":1,\"HIDDEN?\":false}")),
            "structure(list(1, FALSE), names = c(\"a\", \"HIDDEN?\"))"
        );
        assert_eq!(
            r_of(&json("\"a\\\"b\\u00e9\\ud83d\\ude03\"")),
            "\"a\\\"b\\u{e9}\\U{1f603}\""
        );
        assert_eq!(r_number(0.1), "0x1.999999999999ap-4");
        assert_eq!(r_number(-2.5), "-0x1.4000000000000p+1");
        assert_eq!(r_number(1e20), "0x1.5af1d78b58c40p+66");
        assert_eq!(r_number(-0.0), "0");
        assert_eq!(r_number(5e-324), "5e-324");
    }
}
