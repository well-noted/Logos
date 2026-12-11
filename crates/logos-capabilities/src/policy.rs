//! The approval policy: one decision for every client, from a capability's categories
//! and the session's mode.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Actor, Category, Channel, Session};

/// How much a session may do without asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Every change, run and spend asks first. The default.
    #[default]
    AskBeforeEveryChange,
    /// Edits inside the project apply at once as undoable steps; runs, experiments, spending
    /// and network access ask first (runs and experiments do not when `run_freely` is set).
    AskBeforeRunningOrSpending,
    /// Only reads; everything else is refused.
    ReadOnly,
}

/// What happens to a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    /// The user must approve it first (an approval card in the app).
    Ask,
    Refuse,
}

/// The user's answer to an approval request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Approval {
    /// This call only.
    Approve,
    /// This call, and everything else this session asks until it disconnects, except
    /// spending and network access, which always ask.
    AllowSession,
    /// This call, and every call of the same sort (its categories) for the rest of the
    /// session; with `remember`, also for this client and project in later sessions, until
    /// the user revokes it. Spending and network access are never allowed this way.
    AllowSort {
        remember: bool,
    },
    Reject,
}

impl Category {
    /// Whether a scoped approval ("for this session", "this sort") may cover this category.
    /// Spending money and reaching other hosts ask every time.
    pub fn can_be_allowed_in_advance(self) -> bool {
        !matches!(self, Category::Spend | Category::Network)
    }
}

/// What a session may do, beyond its actor and channel.
#[derive(Debug, Clone, Default)]
pub struct Permissions {
    pub mode: Mode,
    /// For a session without the app to ask (`logos serve`): the categories its token
    /// grants. Anything else is refused, since no one can approve it.
    pub granted: Option<Vec<Category>>,
    /// The user allowed everything for the rest of this session (except spending and
    /// network access).
    pub allow_all: bool,
    /// Categories the user allowed for this session, or remembered for this client and
    /// project.
    pub allowed: Vec<Category>,
    /// Running model code and starting experiments need no approval. Independent of the
    /// mode, which says whether edits do; spending and network access still ask.
    pub run_freely: bool,
    /// For an MCP client: the id of the local agent whose key it gave, when the user marked
    /// it as running its model on this computer. A project whose data may go
    /// only to local providers gives data to such a client, under its grants.
    pub local: Option<String>,
}

impl Permissions {
    /// Records a scoped approval for the categories of the call it answered.
    pub fn grant(&mut self, approval: Approval, categories: &[Category]) {
        match approval {
            Approval::AllowSession => self.allow_all = true,
            Approval::AllowSort { .. } => {
                for c in categories {
                    if c.can_be_allowed_in_advance()
                        && *c != Category::Read
                        && !self.allowed.contains(c)
                    {
                        self.allowed.push(*c);
                    }
                }
            }
            Approval::Approve | Approval::Reject => {}
        }
    }

    /// Whether the user already allowed every category of a call.
    fn covers(&self, categories: &[Category]) -> bool {
        categories.iter().all(|c| {
            *c == Category::Read
                || (c.can_be_allowed_in_advance() && (self.allow_all || self.allowed.contains(c)))
        })
    }
}

/// The decision for a call with `categories` in `session`.
pub fn decide(session: &Session, categories: &[Category]) -> Decision {
    let p = &session.permissions;
    // Reading is always allowed; what a session may read is limited by its folder.
    if categories.iter().all(|c| *c == Category::Read) {
        return Decision::Allow;
    }
    // The user's own actions in the app are the user's to make.
    if session.actor == Actor::User && session.channel == Channel::App {
        return Decision::Allow;
    }
    if let Some(granted) = &p.granted {
        return if categories.iter().all(|c| granted.contains(c)) {
            Decision::Allow
        } else {
            Decision::Refuse
        };
    }
    if p.mode == Mode::ReadOnly {
        return Decision::Refuse;
    }
    if p.covers(categories) {
        return Decision::Allow;
    }
    // Edits are free in the mode that says so, runs when the user chose to run freely.
    let edits_free = p.mode == Mode::AskBeforeRunningOrSpending;
    let free = categories.iter().all(|c| match c {
        Category::Read => true,
        Category::Edit => edits_free,
        Category::Run | Category::Experiment => p.run_freely,
        Category::Spend | Category::Network => false,
    });
    if free { Decision::Allow } else { Decision::Ask }
}
