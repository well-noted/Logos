//! The `sample` and `sample-scala` extensions' primitives: the examples
//! NetLogo ships for writing extensions, in Java and in Scala. What each primitive does is the
//! extensions' tests and the answers NetLogo 7.0.4 gives
//! (`crates/logos-native-bridge/tests/samples.rs`); how `create-red-turtles` makes its turtles
//! is from research into its source (no code taken).

use crate::code::{Node, Stmt};
use crate::eval::{Env, Exec, Flow, Machine, Result};
use crate::value::{Agent, BreedId, Value};

use super::Prim;
use super::exchange::failed;

/// A `sample:` or `sample-scala:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleOp {
    FirstNIntegers,
    MyList,
    ScalaFirstNIntegers,
    ScalaMyList,
    CreateRedTurtles,
}

const NAMES: &[(&str, SampleOp)] = &[
    ("sample:first-n-integers", SampleOp::FirstNIntegers),
    ("sample:my-list", SampleOp::MyList),
    (
        "sample-scala:first-n-integers",
        SampleOp::ScalaFirstNIntegers,
    ),
    ("sample-scala:my-list", SampleOp::ScalaMyList),
    (
        "sample-scala:create-red-turtles",
        SampleOp::CreateRedTurtles,
    ),
];

impl SampleOp {
    /// The primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<SampleOp> {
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

/// A number's whole part as Java's `intValue` takes it: toward zero, 0 for NaN, and the
/// largest or smallest `int` beyond them.
fn int_value(n: f64) -> i32 {
    n as i32
}

impl Machine<'_> {
    pub(super) fn exec_sample(&mut self, op: SampleOp, args: &[Node], env: Env) -> Exec {
        let prim = Prim::Sample(op);
        match op {
            // n turtles of no breed, red, at the origin, facing north, made without drawing
            // a number; then the commands run in each, in the order `ask` gives.
            SampleOp::CreateRedTurtles => {
                let n = int_value(self.number_arg(prim, args, 0, env)?).max(0);
                let made: Vec<Agent> = (0..n)
                    .map(|_| {
                        Agent::Turtle(self.world.create_turtle(
                            BreedId::TURTLES,
                            Value::Number(15.0),
                            0.0,
                            (0.0, 0.0),
                        ))
                    })
                    .collect();
                let block: &[Stmt] = match args.get(1) {
                    Some(Node::Commands(block)) => block,
                    _ => &[],
                };
                self.ask_members(made, block, env)?;
                Ok(Flow::Next)
            }
            _ => unreachable!("{op:?} is a reporter"),
        }
    }

    pub(super) fn eval_sample(&mut self, op: SampleOp, args: &[Node], env: Env) -> Result<Value> {
        let prim = Prim::Sample(op);
        Ok(match op {
            SampleOp::FirstNIntegers | SampleOp::ScalaFirstNIntegers => {
                let n = int_value(self.number_arg(prim, args, 0, env)?);
                if n < 0 {
                    return Err(failed("input must be positive"));
                }
                Value::list((0..n).map(|i| Value::Number(f64::from(i))).collect())
            }
            SampleOp::MyList | SampleOp::ScalaMyList => Value::list(
                (0..args.len())
                    .map(|i| self.arg(args, i, env))
                    .collect::<Result<_>>()?,
            ),
            SampleOp::CreateRedTurtles => unreachable!("{op:?} is a command"),
        })
    }
}
