//! Activity entries: every write and every refusal, with its actor. Secret
//! values never appear in them; capabilities don't return any.

use std::time::{SystemTime, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::read::NoParams;
use crate::{Actor, CallError, Capability, Category, Context};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Done,
    /// Refused by the policy or the AI switch.
    Refused,
    /// The user rejected the approval card.
    Rejected,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEntry {
    /// Milliseconds since 1970-01-01 UTC.
    pub time_ms: u64,
    /// `user`, `assistant`, `notebook` or a client's name.
    pub actor: String,
    pub capability: String,
    pub summary: String,
    pub outcome: Outcome,
}

impl ActivityEntry {
    pub fn new(actor: &Actor, capability: &str, summary: &str, outcome: Outcome) -> ActivityEntry {
        ActivityEntry {
            time_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
            actor: actor.label(),
            capability: capability.into(),
            summary: summary.into(),
            outcome,
        }
    }
}

pub struct ActivityRead;

impl Capability for ActivityRead {
    const NAME: &'static str = "activity.read";
    const DESCRIPTION: &'static str = "Lists recent writes and refusals by every actor (user, assistant, notebook, clients), newest last.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = NoParams;
    type Output = Vec<ActivityEntry>;

    fn call(cx: &Context, _: NoParams) -> Result<Vec<ActivityEntry>, CallError> {
        Ok(cx.host.activity())
    }
}
