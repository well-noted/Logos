//! The `resource` extension's primitives: the files NetLogo 7 bundles in a
//! model file, which the host reads with the model ([`crate::Model::set_resources`]). What
//! each primitive does is the extension's documentation and the answers NetLogo 7.0.4 gives
//! (`crates/logos-native-bridge/tests/resource.rs`); its message is from research into its
//! source (no code taken).

use crate::code::Node;
use crate::eval::{Env, Machine, Result};
use crate::value::Value;

use super::Prim;
use super::exchange::failed;

/// A `resource:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceOp {
    Get,
    List,
}

const NAMES: &[(&str, ResourceOp)] = &[
    ("resource:get", ResourceOp::Get),
    ("resource:list", ResourceOp::List),
];

impl ResourceOp {
    /// The `resource:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<ResourceOp> {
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

impl Machine<'_> {
    pub(super) fn eval_resource(
        &mut self,
        op: ResourceOp,
        args: &[Node],
        env: Env,
    ) -> Result<Value> {
        let prim = Prim::Resource(op);
        Ok(match op {
            // A resource's data as stored: text as text, anything else in Base64. NetLogo
            // run headless says so in English; its window says it in the user's language.
            ResourceOp::Get => {
                let name = self.string_arg(prim, args, 0, env)?;
                match self.io.resources.iter().find(|(n, _)| **n == *name) {
                    Some((_, data)) => Value::string(data),
                    None => return Err(failed(format!("Resource \"{name}\" does not exist."))),
                }
            }
            ResourceOp::List => Value::list(
                self.io
                    .resources
                    .iter()
                    .map(|(n, _)| Value::string(n))
                    .collect(),
            ),
        })
    }
}
