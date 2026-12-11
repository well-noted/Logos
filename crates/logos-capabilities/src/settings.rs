//! The AI switches and the provider settings shared by the assistant and the LLM
//! bridge, including decision APIs. Keys are never here: each provider names
//! the secret that holds its key, and the value stays in the credential store.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The user's AI settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AiSettings {
    /// The assistant and agent connections. Off: hidden, no provider calls of Logos's
    /// own, assistant and MCP sessions refused in the app. Never blocks terminal commands.
    pub ai_features: bool,
    /// The LLM bridge, decision APIs, recording and the call log; usable while
    /// `ai_features` is off. Models always run as written.
    pub gabm_features: bool,
    pub providers: Vec<ProviderConfig>,
    /// How the assistant sends PDFs; native where the provider takes
    /// them until the user chooses.
    #[serde(default)]
    pub pdfs: PdfSetting,
}

impl Default for AiSettings {
    /// Both switches start on until the first-time walkthrough asks the user.
    fn default() -> AiSettings {
        AiSettings {
            ai_features: true,
            gabm_features: true,
            providers: Vec::new(),
            pdfs: PdfSetting::default(),
        }
    }
}

/// How a PDF attached to an assistant message is sent. Text costs less but can
/// lose figures and layout, which may carry information.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum PdfSetting {
    /// As the PDF itself where the provider takes PDFs and the file is within its limits, else
    /// as text.
    #[default]
    Native,
    /// Always as extracted text with page markers.
    Text,
    /// The chip on each attached PDF lets the user choose, defaulting to native.
    Ask,
}

impl PdfSetting {
    /// The setting as written in the settings file (`native`, `text` or `ask`); anything else,
    /// such as a choice written by another version, is the default.
    pub fn parse(s: &str) -> PdfSetting {
        match s {
            "text" => PdfSetting::Text,
            "ask" => PdfSetting::Ask,
            _ => PdfSetting::Native,
        }
    }
}

/// A provider Logos or a model can call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderKind {
    /// Anthropic's Messages API.
    Anthropic,
    /// OpenAI's API, or any endpoint compatible with it.
    Openai,
    /// A local or remote Ollama server.
    Ollama,
    /// Jev, TypeSafe AI's decision model.
    Jev,
    /// OpenAI's Decisions API.
    OpenaiDecisions,
    /// Microsoft-Decision-1 in Microsoft Foundry.
    MicrosoftDecision,
}

impl ProviderKind {
    pub const ALL: [ProviderKind; 6] = [
        ProviderKind::Anthropic,
        ProviderKind::Openai,
        ProviderKind::Ollama,
        ProviderKind::Jev,
        ProviderKind::OpenaiDecisions,
        ProviderKind::MicrosoftDecision,
    ];

    /// A decision API: answers a situation with a probability for each option defined in
    /// advance, instead of text. Only models use these, so they belong to GABM.
    pub fn is_decision(self) -> bool {
        matches!(
            self,
            ProviderKind::Jev | ProviderKind::OpenaiDecisions | ProviderKind::MicrosoftDecision
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            ProviderKind::Anthropic => "Anthropic",
            ProviderKind::Openai => "OpenAI or a compatible endpoint",
            ProviderKind::Ollama => "Ollama",
            ProviderKind::Jev => "Jev (TypeSafe AI)",
            ProviderKind::OpenaiDecisions => "OpenAI Decisions API",
            ProviderKind::MicrosoftDecision => "Microsoft-Decision-1 (Microsoft Foundry)",
        }
    }

    /// The secret that holds the key unless the user names another; `None` for providers
    /// that need no key (a local Ollama).
    pub fn default_key_name(self) -> Option<&'static str> {
        match self {
            ProviderKind::Anthropic => Some("ANTHROPIC_API_KEY"),
            ProviderKind::Openai | ProviderKind::OpenaiDecisions => Some("OPENAI_API_KEY"),
            ProviderKind::Ollama => None,
            ProviderKind::Jev => Some("JEV_API_KEY"),
            ProviderKind::MicrosoftDecision => Some("MICROSOFT_FOUNDRY_KEY"),
        }
    }

    /// Whether the provider needs an endpoint the user gives: Ollama's address, a Foundry
    /// deployment. The others have a default endpoint, which an endpoint here replaces.
    pub fn needs_endpoint(self) -> bool {
        matches!(self, ProviderKind::Ollama | ProviderKind::MicrosoftDecision)
    }
}

/// One provider's settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    pub kind: ProviderKind,
    /// The model to use, for example a model name or a pinned model version.
    #[serde(default)]
    pub model: Option<String>,
    /// The address to send requests to: Ollama's address, a Foundry endpoint, or another
    /// OpenAI-compatible server. Empty: the provider's own.
    #[serde(default)]
    pub endpoint: Option<String>,
    /// The secret holding the key, set in the credential store at user scope. Empty: the
    /// kind's default name.
    #[serde(default)]
    pub key_name: Option<String>,
    /// For an OpenAI-compatible endpoint that is not OpenAI's own: whether it takes PDFs as
    /// `file` parts. Off until the user says so, since many servers don't and
    /// fail the request; OpenAI's own endpoint always takes them.
    #[serde(default)]
    pub takes_pdfs: bool,
}

impl ProviderConfig {
    pub fn key_name(&self) -> Option<String> {
        self.key_name
            .clone()
            .filter(|k| !k.is_empty())
            .or_else(|| self.kind.default_key_name().map(String::from))
    }
}

/// Manual or Auto approval of one kind of change by the assistant on the flowchart.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Approve {
    /// A chart edit waits on the canvas with approve and dismiss buttons; Build code and Fill
    /// in show an approval card in the chat.
    #[default]
    Manual,
    /// The change is made at once as an undoable step, outlined on the canvas for a moment
    /// and listed in the chat. For Build code and Fill in, a card the chat's mode asks for is
    /// still shown.
    Auto,
}

/// One choice for every kind of change, or a choice for each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ApprovalChoice {
    #[default]
    Manual,
    Auto,
    ByKind,
}

/// How the assistant's changes on the flowchart are approved: the user's setting in
/// Settings, kept as `chartAssistant` in the app settings. The default is Manual for every
/// kind.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct ChartApproval {
    pub choice: ApprovalChoice,
    /// For `byKind`: the choice for each kind of change; a kind left out is Manual.
    pub kinds: std::collections::BTreeMap<logos_project::flow::proposal::ChangeKind, Approve>,
}

impl ChartApproval {
    /// The approval one kind of change needs.
    pub fn of(&self, kind: logos_project::flow::proposal::ChangeKind) -> Approve {
        match self.choice {
            ApprovalChoice::Manual => Approve::Manual,
            ApprovalChoice::Auto => Approve::Auto,
            ApprovalChoice::ByKind => self.kinds.get(&kind).copied().unwrap_or_default(),
        }
    }
}
