#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(PlanReviewStatus {
    Pending = "pending",
    Accepted = "accepted",
    AcceptedInNewChat = "accepted_in_new_chat",
    ChangesRequested = "changes_requested",
    Discarded = "discarded",
    ForceExited = "force_exited",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PlanReviewRecord {
    #[contract(starts_with = "tool_")]
    #[serde(rename = "toolCallId")]
    pub tool_call_id: ::std::string::String,
    #[contract(starts_with = "agent_")]
    #[serde(rename = "agentId")]
    pub agent_id: ::std::string::String,
    #[contract(starts_with = "conv_")]
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(regex = "^[a-z0-9][a-z0-9._-]{0,79}$", len(min = 1, max = 80))]
    pub slug: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub title: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub summary: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(rename = "planPath")]
    pub plan_path: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub content: ::std::option::Option<::std::string::String>,
    pub status: PlanReviewStatus,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub feedback: ::std::option::Option<::std::string::String>,
    #[contract(datetime)]
    #[serde(rename = "requestedAt")]
    pub requested_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(
        rename = "resolvedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub resolved_at: ::std::option::Option<::std::string::String>,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ResolvePlanReviewRequest {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub feedback: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "implementationModel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub implementation_model: ::std::option::Option<ModelSelection>,
    #[serde(
        rename = "implementationThinkingLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub implementation_thinking_level: ::std::option::Option<ThinkingLevel>,
    #[serde(
        rename = "compactBeforeImplementation",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub compact_before_implementation: ::std::option::Option<bool>,
}
