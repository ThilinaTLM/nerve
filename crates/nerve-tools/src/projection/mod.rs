//! What the model is shown of a tool result: the same candidates, budgets and views as
//! `packages/tools/src/result-projection` of the TypeScript server.

mod candidates;
mod measure;
mod process_output;
mod profiles;
mod projector;
mod strategies;
mod user;
mod values;

use nerve_contracts::{
    AgentProjectionSnapshot, AgentResultProfileId, AgentResultStrategyId, ExactContinuation,
    ProjectionCount, ValidatedToolArtifact,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use candidates::{format_web_fetch_text, web_fetch_fits_inline};
pub use process_output::{
    Page, ProcessOutput, ProcessOutputError, ProcessTextInput, ProjectedText, RecoveryText,
    process_footer, process_output, process_text,
};
pub use projector::{fits_inline, project};
pub use user::user_projection;

/// A block of a model-visible result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Block {
    Text {
        text: String,
    },
    Image {
        data: String,
        #[serde(rename = "mimeType")]
        mime_type: String,
    },
}

impl Block {
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text { text: text.into() }
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text { text } => Some(text),
            Self::Image { .. } => None,
        }
    }
}

/// How a call ended, as far as its projection cares.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Completed,
    Failed,
    Denied,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DenialSource {
    User,
    Policy,
}

/// What a projection is built from.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Context {
    pub tool_name: String,
    pub args: Value,
    pub result: Value,
    pub status: Status,
    pub phase: Option<String>,
    pub error: Option<String>,
    pub error_details: Option<Value>,
    pub denial_source: Option<DenialSource>,
    pub validated_artifacts: Vec<ValidatedToolArtifact>,
    pub complete_payload: Option<ValidatedToolArtifact>,
}

/// The view a tool's definition asks for (`agentResult`).
#[derive(Debug, Clone, Copy)]
pub struct Policy {
    /// `None` for `web_fetch`, whose profile depends on the result.
    profile: Option<AgentResultProfileId>,
    overflow: AgentResultStrategyId,
    builder: candidates::Builder,
}

impl Policy {
    /// The policy of a tool: the built-in one by name, else what its definition records
    /// (extension tools: a list of results, or prose). `None` for an unknown tool.
    pub fn resolve(tool_name: &str, agent_result: Option<&Value>) -> Option<Self> {
        if let Some(policy) = Self::builtin(tool_name) {
            return Some(policy);
        }
        let agent_result = agent_result?;
        let field = |name: &str| agent_result.get(name).cloned();
        let profile: AgentResultProfileId = serde_json::from_value(field("profile")?).ok()?;
        let overflow: AgentResultStrategyId = serde_json::from_value(field("overflow")?).ok()?;
        let builder = match profile {
            AgentResultProfileId::SearchSummaries => candidates::Builder::Search,
            _ => candidates::Builder::Text,
        };
        Some(Self {
            profile: Some(profile),
            overflow,
            builder,
        })
    }

    fn builtin(tool_name: &str) -> Option<Self> {
        use AgentResultProfileId as P;
        use AgentResultStrategyId as S;
        use candidates::Builder as B;
        let (profile, overflow, builder) = match tool_name {
            "read" => (P::SourceText, S::ContinuationAware, B::Source),
            "edit" | "write" => (P::MutationAcknowledgement, S::Head, B::FileMutation),
            "grep" => (P::SearchMatches, S::ItemAware, B::Grep),
            "find" | "ls" => (P::FileListing, S::ItemAware, B::Listing),
            "bash" => (P::ProcessOutput, S::HeadTail, B::Process),
            "python_exec" | "quick_script" => (P::ScriptOutput, S::HeadTail, B::Process),
            "web_fetch" => {
                return Some(Self {
                    profile: None,
                    overflow: S::ArtifactIndex,
                    builder: B::WebFetch,
                });
            }
            "ask_user" | "plan_present" => (P::HumanResponse, S::ContinuationAware, B::Human),
            "async_bash" => (P::ProcessOutput, S::Head, B::Text),
            "subagent_prompt" | "subagent_stop" => (P::LifecycleState, S::ItemAware, B::Text),
            "subagent_status" => (P::DelegationReport, S::Head, B::Text),
            _ => return None,
        };
        Some(Self {
            profile: Some(profile),
            overflow,
            builder,
        })
    }
}

/// The model's blocks and the record of how they were reduced.
#[derive(Debug, Clone)]
pub struct ProjectedResult {
    pub blocks: Vec<Block>,
    pub snapshot: AgentProjectionSnapshot,
}

/// A unit of an item-aware view (a match, an entry, a result).
#[derive(Debug, Clone)]
struct Item {
    blocks: Vec<Block>,
}

/// A result before it is fitted into its budget.
#[derive(Debug, Clone, Default)]
struct Candidate {
    blocks: Vec<Block>,
    /// Kept whole above a reduced view.
    status: Vec<Block>,
    /// Line-oriented text that head/tail views cut.
    body: Option<String>,
    items: Vec<Item>,
    noun: Option<String>,
    guidance: Option<String>,
    continuation: Vec<ExactContinuation>,
    counts: Vec<ProjectionCount>,
    artifacts: Vec<ValidatedToolArtifact>,
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
