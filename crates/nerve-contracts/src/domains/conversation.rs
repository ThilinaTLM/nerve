#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(transparent)]
pub struct ConversationListResult(pub ::std::vec::Vec<ConversationSummary>);
newtype!(ConversationListResult, ::std::vec::Vec<ConversationSummary>);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationGetSnapshotParams {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationGetHistoryParams {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[serde(
        rename = "beforeEventId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub before_event_id: ::std::option::Option<::std::string::String>,
    #[contract(int, range(gt = 0))]
    pub limit: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(transparent)]
pub struct ConversationGetHistoryResult(pub ::std::vec::Vec<ConversationEvent>);
newtype!(
    ConversationGetHistoryResult,
    ::std::vec::Vec<ConversationEvent>
);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationGetEventsSinceParams {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub sequence: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(transparent)]
pub struct ConversationGetEventsSinceResult(pub ::std::vec::Vec<ConversationEvent>);
newtype!(
    ConversationGetEventsSinceResult,
    ::std::vec::Vec<ConversationEvent>
);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(transparent)]
pub struct ConversationGetTreeResult(pub ::std::vec::Vec<EventTreeNode>);
newtype!(ConversationGetTreeResult, ::std::vec::Vec<EventTreeNode>);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationForkParams {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[serde(rename = "eventId")]
    pub event_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationSelectHeadParams {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[serde(rename = "eventId")]
    pub event_id: ::std::option::Option<::std::string::String>,
}

pub type ConversationGetTreeParams = ConversationGetSnapshotParams;

pub type ConversationContinueParams = ConversationGetSnapshotParams;

pub type ConversationContinueResult = ProjectDeleteResult;

pub type ConversationStopParams = ConversationGetSnapshotParams;

pub type ConversationStopResult = ProjectDeleteResult;

pub type ConversationUpdateResult = ProjectDeleteResult;

pub type ConversationDeleteParams = ConversationGetSnapshotParams;

pub type ConversationDeleteResult = ProjectDeleteResult;

pub type ConversationCompactParams = ConversationGetSnapshotParams;

pub type ConversationCompactResult = ProjectDeleteResult;

pub type ConversationGetUsageParams = ConversationGetSnapshotParams;

pub type ConversationForcePushParams = ConversationGetSnapshotParams;

pub type ConversationForcePushResult = ProjectDeleteResult;

pub type ConversationRetryResponseParams = ConversationGetSnapshotParams;

pub type ConversationRetryResponseResult = ProjectDeleteResult;

pub type ConversationCancelCompactionParams = ConversationGetSnapshotParams;

pub type ConversationCancelCompactionResult = ProjectDeleteResult;

pub type ConversationSelectHeadResult = ProjectDeleteResult;

pub type ConversationConfigureResult = ProjectDeleteResult;

pub type ConversationPauseParams = ConversationGetSnapshotParams;

pub type ConversationPauseResult = ProjectDeleteResult;

pub type ConversationResumeParams = ConversationGetSnapshotParams;

pub type ConversationResumeResult = ProjectDeleteResult;
