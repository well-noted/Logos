//! NetLogo's values and another language's, as the `py` and `sr` extensions pass them both
//! ways. Both extensions convert through the library NetLogo's language
//! extensions share; what it does is from research into its source (no code taken) and
//! NetLogo's recorded answers (`crates/logos-native-bridge/tests/py.rs` and `tests/sr.rs`).
//!
//! A value goes to the language as JSON: a number, text, true or false; a list without its
//! nobodies; an agent as an object of its variables, by their names in NetLogo's order (an
//! agentset in one as its name, an agent as its name and number, nobody left out); an agentset
//! as a list of its agents in order. An answer comes back from JSON: null as nobody, an array
//! as a list, an object as a list of its names with their values, and the extension's error
//! for a number that isn't finite.

use crate::eval::{Error, Machine, Result};
use crate::value::{Agent, AgentSet, Value};

use super::json::Json;
use super::lists::agent_order;

/// An error of an extension, which NetLogo shows with this prefix.
pub(super) fn failed(message: impl Into<String>) -> Error {
    Error::runtime(format!("Extension exception: {}", message.into()))
}

/// What an answer reports: its value, or its error as the extension reports it.
pub(super) fn answer(json: Json) -> Result<Json> {
    match json {
        Json::Object(mut members) => match members.pop() {
            Some((name, Json::String(message))) if name == "error" => Err(failed(message)),
            Some((name, value)) if name == "value" => Ok(value),
            _ => Ok(Json::Null),
        },
        _ => Ok(Json::Null),
    }
}

/// A language's answer as a NetLogo value, each number first as `round` makes it; the
/// extension's errors, which name it, for a number that isn't finite (the first in the value's
/// order).
pub(super) fn value_of(json: Json, long_name: &str, round: fn(f64) -> f64) -> Result<Value> {
    Ok(match json {
        Json::Null => Value::Nobody,
        Json::Bool(b) => Value::Boolean(b),
        Json::Number(n) => {
            let n = round(n);
            if n.is_nan() {
                return Err(failed(format!(
                    "{long_name} reported a non-numeric value from a mathematical operation."
                )));
            }
            if n.is_infinite() {
                return Err(failed(format!(
                    "{long_name} reported a number too large for NetLogo."
                )));
            }
            Value::Number(n)
        }
        Json::String(s) => Value::string(&s),
        Json::Array(items) => Value::list(
            items
                .into_iter()
                .map(|item| value_of(item, long_name, round))
                .collect::<Result<Vec<_>>>()?,
        ),
        Json::Object(members) => Value::list(
            members
                .into_iter()
                .map(|(name, v)| {
                    Ok(Value::list(vec![
                        Value::string(&name),
                        value_of(v, long_name, round)?,
                    ]))
                })
                .collect::<Result<Vec<_>>>()?,
        ),
    })
}

/// The agent a value is, if it is one.
fn agent_of(value: &Value) -> Option<Agent> {
    match value {
        Value::Turtle(w) => Some(Agent::Turtle(*w)),
        Value::Patch(p) => Some(Agent::Patch(*p)),
        Value::Link(k) => Some(Agent::Link(*k)),
        _ => None,
    }
}

impl Machine<'_> {
    /// A NetLogo value as the extensions give it to the language (named in the errors).
    pub(super) fn exchange(&self, value: &Value, language: &str) -> Result<Json> {
        Ok(match value {
            Value::Number(n) => Json::Number(*n),
            Value::Boolean(b) => Json::Bool(*b),
            Value::String(s) => Json::String(s.to_string()),
            Value::List(items) => Json::Array(
                items
                    .iter()
                    .filter(|v| **v != Value::Nobody)
                    .map(|v| self.exchange(v, language))
                    .collect::<Result<_>>()?,
            ),
            Value::Nobody => Json::Null,
            Value::Turtle(_) | Value::Patch(_) | Value::Link(_) => {
                let agent = agent_of(value).expect("an agent");
                self.exchange_agent(agent, language)?
            }
            Value::AgentSet(set) => {
                let mut agents = self.world.members(set);
                agents.sort_by(agent_order);
                Json::Array(
                    agents
                        .into_iter()
                        .map(|a| self.exchange_agent(a, language))
                        .collect::<Result<_>>()?,
                )
            }
            other => {
                return Err(failed(format!(
                    "{language} can't be given {}",
                    crate::dump::dump(self.world, other, true)
                )));
            }
        })
    }

    /// A value of an agent's variable as the extensions give it: an agentset as its name, an
    /// agent as its name and number, nothing for nobody, and anything else as
    /// [`Machine::exchange`] gives it.
    pub(super) fn exchange_variable(&self, value: &Value, language: &str) -> Result<Option<Json>> {
        Ok(match value {
            Value::Nobody => None,
            Value::AgentSet(set) => Some(Json::String(self.agentset_name(set, language)?)),
            Value::Turtle(_) | Value::Patch(_) | Value::Link(_) => {
                Some(Json::String(self.agent_name(value)))
            }
            other => Some(self.exchange(other, language)?),
        })
    }

    /// An agent as an object of its variables, by their names in NetLogo's order.
    fn exchange_agent(&self, agent: Agent, language: &str) -> Result<Json> {
        let mut members = Vec::new();
        for (name, value) in self.agent_variables(agent)? {
            if let Some(json) = self.exchange_variable(&value, language)? {
                members.push((name, json));
            }
        }
        Ok(Json::Object(members))
    }

    /// An agent's variables, by their names in NetLogo's order, with their values.
    pub(super) fn agent_variables(&self, agent: Agent) -> Result<Vec<(String, Value)>> {
        let world = &*self.world;
        let dead = || failed("That agent is dead.");
        Ok(match agent {
            Agent::Turtle(w) => {
                let breed = world.turtle_breed(w).ok_or_else(dead)?;
                world
                    .turtle_var_names(breed)
                    .into_iter()
                    .map(|name| {
                        let var = world.turtle_var(breed, name).expect("a turtle variable");
                        Ok((
                            name.to_owned(),
                            world.get_turtle(w, var).map_err(|_| dead())?,
                        ))
                    })
                    .collect::<Result<_>>()?
            }
            Agent::Patch(p) => world
                .patch_var_names()
                .into_iter()
                .map(|name| {
                    let var = world.patch_var(name).expect("a patch variable");
                    (name.to_owned(), world.get_patch(p, var))
                })
                .collect(),
            Agent::Link(k) => world
                .link_var_names(k.breed)
                .into_iter()
                .map(|name| {
                    let var = world.link_var(k.breed, name).expect("a link variable");
                    Ok((name.to_owned(), world.get_link(k, var).map_err(|_| dead())?))
                })
                .collect::<Result<_>>()?,
            Agent::Observer => Vec::new(),
        })
    }

    /// One of an agent's variables by name, in any case: `None` when it has none of that name.
    pub(super) fn agent_variable(&self, agent: Agent, name: &str) -> Option<Value> {
        let world = &*self.world;
        match agent {
            Agent::Turtle(w) => {
                let breed = world.turtle_breed(w)?;
                let var = world.turtle_var(breed, name)?;
                world.get_turtle(w, var).ok()
            }
            Agent::Patch(p) => Some(world.get_patch(p, world.patch_var(name)?)),
            Agent::Link(k) => world.get_link(k, world.link_var(k.breed, name)?).ok(),
            Agent::Observer => None,
        }
    }

    /// An agent's name and number, as an agent's variable gives it: "goat 1", "patch 0 0",
    /// "link 0 1", the dead ones too. A dead turtle is "turtle -1": NetLogo names its breed,
    /// which the engine doesn't keep.
    pub(super) fn agent_name(&self, agent: &Value) -> String {
        let world = &*self.world;
        match agent {
            Value::Turtle(w) if !world.turtle_alive(*w) => "turtle -1".into(),
            Value::Link(k) => format!(
                "{} {} {}",
                world.layout().breed(k.breed).singular.to_lowercase(),
                k.end1.0,
                k.end2.0
            ),
            other => crate::dump::dump(world, other, false)
                .trim_start_matches('(')
                .trim_end_matches(')')
                .to_owned(),
        }
    }

    /// An agentset's name, as an agent's variable gives it: the breed's (or the world's set's),
    /// upper case. NetLogo fails on another agentset, with an error of its own that `carefully`
    /// doesn't catch.
    fn agentset_name(&self, set: &AgentSet, language: &str) -> Result<String> {
        let layout = self.world.layout();
        match set {
            AgentSet::Turtles => Ok("TURTLES".into()),
            AgentSet::Patches => Ok("PATCHES".into()),
            AgentSet::Links => Ok("LINKS".into()),
            AgentSet::TurtleBreed(b) | AgentSet::LinkBreed(b) => {
                Ok(layout.breed(*b).name.to_uppercase())
            }
            _ => Err(failed(format!(
                "{language} can't be given an agent whose variable holds an agentset that isn't a breed"
            ))),
        }
    }
}

/// The value of an agent.
pub(super) fn agent_value(agent: Agent) -> Value {
    match agent {
        Agent::Turtle(w) => Value::Turtle(w),
        Agent::Patch(p) => Value::Patch(p),
        Agent::Link(k) => Value::Link(k),
        Agent::Observer => Value::Nobody,
    }
}
